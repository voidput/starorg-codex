/**
 * The team parts of a panel (docs/plans/specs/relay-party-fleet.md 12): what each row says, from
 * the teammates the relay client hands on (`relay_team`). Pure, node tests
 * (tests/designerteam.test.ts).
 *
 * - Words, numbers and lamp shapes carry every state; a colour only repeats them.
 * - A value that is not shared is words, never 0 %. A real 0 reads "0%".
 * - The order is the client's own (the urgent first): nothing is sorted here.
 * - `aged`: seconds since the answer came, so times run on between two answers.
 */
import type { RelayTeam, RelayTeamMember } from '../contract/relay.ts';
import { MAX_TEAM_ROWS, type TeamSize, type Tone } from './panel.ts';

/**
 * What a part is given. `ok`: the team (null before the first answer); `absent`: a build without the
 * relay; `device`: a paired phone or tablet, which never gets teammates.
 */
export interface TeamFeed {
  state: 'ok' | 'absent' | 'device';
  team: RelayTeam | null;
  /** When `team` came, ms (the clock of `now`). */
  at: number;
}
export const NO_TEAM: TeamFeed = { state: 'ok', team: null, at: 0 };

/** The key of the help part, where it may be pressed. */
export interface HelpHost {
  /** The user's own press: call, or take the call back. Resolves to a refusal in words, or null. */
  call(on: boolean): Promise<string | null>;
}
/** How long the key is held before it calls. */
export const HELP_HOLD_MS = 600;

export const TEAM_LABEL = { party: 'PARTY', fleet: 'FLEET', target: 'TARGET', help: 'NEED HELP' } as const;

/** Hull: at this and under. */
export const HULL_WARN = 0.5;
export const HULL_DANGER = 0.25;
/** Health: at this and under (the alert rules' own limits). */
export const HEALTH_WARN = 0.5;
export const HEALTH_DANGER = 0.3;

export type LampShape = 'live' | 'stale' | 'dashed' | 'left' | 'down' | 'dead';
export type ValueId = 'hull' | 'shield' | 'health';

export interface TeamValue {
  id: ValueId;
  label: string;
  /** In compact rows. */
  short: string;
  /** 0 to 1; null: words instead of a bar. */
  level: number | null;
  /** "87%", or "not shared". */
  text: string;
  tone: Tone | null;
}
export interface TeamLife {
  state: 'downed' | 'down' | 'dead';
  word: string;
  /** Where the word has no room. */
  short: string;
  time: string;
  /** New enough for its edge to blink. */
  fresh: boolean;
}
export interface TeamRow {
  key: string;
  name: string;
  me: boolean;
  host: boolean;
  lamp: LampShape;
  /** The ship, "On foot" or "Ship not shared"; empty where there is nothing to say. */
  sub: string;
  values: TeamValue[];
  life: TeamLife | null;
  /** In place of the values: STALE 0:42, DISCONNECTED, Waiting for data. */
  note: string | null;
  help: boolean;
  place: string;
  /** The two fuels, "HYD 80%" and "QT 55%"; empty when not sent. */
  fuel: string[];
  /** The whole row in words, for a screen reader. */
  say: string;
}

const num = (v: unknown): v is number => typeof v === 'number' && Number.isFinite(v);
/** Text as drawn: a string, else nothing (the client has cleaned and cut it). */
const words = (v: unknown): string => (typeof v === 'string' ? v : '');

/** A share as whole percent. What is left never reads 0 %, what is missing never 100 %. */
export function percent(v: number): string {
  const x = Math.min(1, Math.max(0, v)) * 100;
  const r = Math.round(x);
  return `${x > 0 && r === 0 ? 1 : x < 100 && r === 100 ? 99 : r}%`;
}

/** Seconds as `m:ss`, then `h:mm`. */
export function sinceText(s: number): string {
  const t = Math.max(0, Math.floor(num(s) ? s : 0));
  const two = (n: number) => String(n).padStart(2, '0');
  return t < 3600 ? `${Math.floor(t / 60)}:${two(t % 60)}` : `${Math.floor(t / 3600)}:${two(Math.floor((t % 3600) / 60))}`;
}

const sinceSay = (s: number): string => {
  const t = Math.max(0, Math.floor(s));
  return t < 60 ? `${t} seconds` : t < 3600 ? `${Math.floor(t / 60)} min` : `${Math.floor(t / 3600)} h ${Math.floor((t % 3600) / 60)} min`;
};

export function toneOf(id: ValueId, v: number): Tone | null {
  if (id === 'shield') return null;
  const [warn, danger] = id === 'hull' ? [HULL_WARN, HULL_DANGER] : [HEALTH_WARN, HEALTH_DANGER];
  return v <= danger ? 'danger' : v <= warn ? 'warn' : 'ok';
}

const LABEL: Record<ValueId, [label: string, short: string, said: string]> = { hull: ['HULL', 'H', 'hull'], shield: ['SHLD', 'S', 'shield'], health: ['HEALTH', 'HP', 'health'] };

function value(id: ValueId, v: unknown, shared: boolean): TeamValue {
  const [label, short] = LABEL[id];
  if (!shared || !num(v)) return { id, label, short, level: null, text: shared ? 'no data' : 'not shared', tone: null };
  return { id, label, short, level: Math.min(1, Math.max(0, v)), text: percent(v), tone: toneOf(id, v) };
}

export const LIFE_WORD = { downed: ['INCAPACITATED', 'INCAP'], down: ['DOWN', 'DOWN'], dead: ['DEAD', 'DEAD'] } as const;
const LIFE_SAY = { downed: 'incapacitated', down: 'down', dead: 'dead' } as const;
/** How long the edge of a new life plate blinks. */
export const FRESH_S = 10;

export function teamRow(m: RelayTeamMember, i: number, aged = 0): TeamRow {
  const shared = m.shared ?? { ship: false, pilot: false, flight: false, location: false };
  const base = { key: `${i} ${words(m.name)}`, name: words(m.name) || 'Unnamed', me: m.me === true, host: m.host === true, help: !!m.help, place: words(m.place), fuel: [] as string[] };
  const who = `${base.name}${base.me ? ', you' : ''}${base.host ? ', host' : ''}${base.help ? ', called for help' : ''}`;
  const row = (x: Omit<TeamRow, keyof typeof base | 'say'>, say: string): TeamRow => ({ ...base, ...x, say: `${who}: ${say}` });

  if (m.row === 'left') return row({ lamp: 'left', sub: '', values: [], life: null, note: 'DISCONNECTED' }, 'disconnected');
  if (m.row === 'waiting') return row({ lamp: 'dashed', sub: '', values: [], life: null, note: 'Waiting for data' }, 'waiting for data');
  if (m.row === 'stale') {
    const s = (num(m.stale_s) ? m.stale_s : 0) + aged;
    return row({ lamp: 'stale', sub: '', values: [], life: null, note: `STALE ${sinceText(s)}` }, `no news for ${sinceSay(s)}`);
  }
  const ship = words(m.ship);
  const sub = m.row === 'ship' ? ship || 'In a ship' : m.row === 'foot' ? 'On foot' : 'Ship not shared';
  if (m.life === 'downed' || m.life === 'down' || m.life === 'dead') {
    const s = (num(m.life_age_s) ? m.life_age_s : 0) + aged;
    const [word, short] = LIFE_WORD[m.life];
    return row({ lamp: m.life === 'dead' ? 'dead' : 'down', sub, values: [], life: { state: m.life, word, short, time: sinceText(s), fresh: m.life !== 'dead' && s < FRESH_S }, note: null }, `${LIFE_SAY[m.life]} for ${sinceSay(s)}${base.place ? `, ${base.place}` : ''}`);
  }
  const values =
    m.row === 'ship' ? [value('hull', m.hull, shared.ship), value('shield', m.shield, shared.ship)]
    : m.row === 'foot' ? [value('health', m.health, shared.pilot)]
    : [value('hull', null, false), ...(shared.pilot ? [value('health', m.health, true)] : [value('shield', null, false)])];
  const fuel = m.row === 'ship' ? [num(m.fuel_h) ? `HYD ${percent(m.fuel_h)}` : '', num(m.fuel_q) ? `QT ${percent(m.fuel_q)}` : ''].filter(Boolean) : [];
  const said = values.map((v) => `${LABEL[v.id][2]} ${v.text}${v.tone === 'warn' ? ', caution' : v.tone === 'danger' ? ', warning' : ''}`);
  return { ...row({ lamp: m.row === 'not_shared' ? 'dashed' : 'live', sub, values, life: null, note: null }, [sub, ...said].join(', ')), fuel };
}

const members = (t: RelayTeam | null): RelayTeamMember[] => (t && Array.isArray(t.members) ? t.members.filter((m) => !!m && typeof m === 'object') : []);
const capOf = (max: number | undefined) => Math.min(MAX_TEAM_ROWS, Math.max(1, max ?? MAX_TEAM_ROWS));

/** Everyone, in the order given. */
export const partyRows = (t: RelayTeam | null, aged = 0): TeamRow[] => members(t).map((m, i) => teamRow(m, i, aged));

/** The rows a party or fleet part lists: a party with `hide_me` leaves your own row out. */
export const listedRows = (el: { kind: string; hide_me?: boolean }, rows: TeamRow[]): TeamRow[] => (el.kind === 'party' && el.hide_me ? rows.filter((r) => !r.me) : rows);

/** The room's ships in the fleet's own order. `strip`: only those whose hull is known, three at most. */
export function fleetRows(t: RelayTeam | null, aged = 0, size: TeamSize = 'compact'): TeamRow[] {
  const all = members(t);
  const order = Array.isArray(t?.fleet) ? t.fleet.filter((i, n, a) => Number.isInteger(i) && !!all[i] && a.indexOf(i) === n) : [];
  const ships = order.filter((i) => all[i]!.row === 'ship' && (size !== 'strip' || num(all[i]!.hull)));
  return ships.slice(0, size === 'strip' ? 3 : MAX_TEAM_ROWS).map((i) => teamRow(all[i]!, i, aged));
}

export interface HelpRow {
  key: string;
  name: string;
  me: boolean;
  place: string;
  /** What is left of the call, 0 to 1, and in words. */
  share: number;
  left: string;
}
export function helpRows(t: RelayTeam | null, aged = 0): HelpRow[] {
  return members(t).flatMap((m, i) => {
    if (!m.help) return [];
    const left = m.help.left_s - aged;
    if (!(left > 0)) return [];
    const whole = Math.max(1, m.help.left_s + m.help.age_s);
    return [{ key: `${i} ${words(m.name)}`, name: words(m.name) || 'Unnamed', me: m.me === true, place: words(m.help.place) || words(m.help.system) || 'Place not known', share: Math.min(1, left / whole), left: sinceText(left) }];
  });
}

export interface TargetView {
  id: string;
  status: string;
  hostile: boolean;
  by: string;
}
export function targetView(t: RelayTeam | null, aged = 0): TargetView | null {
  const x = t?.target;
  if (!x || !words(x.id)) return null;
  const age = sinceText((num(x.age_s) ? x.age_s : 0) + aged);
  return { id: words(x.id).replace(/_/g, ' '), status: words(x.status).toUpperCase(), hostile: x.status === 'hostile', by: words(x.by) ? `called by ${words(x.by)} ${age}` : `called ${age} ago` };
}

export interface LinkView {
  word: string;
  lamp: LampShape;
}
/** The lamp at the right of a header; null where there is nothing to be linked to. */
export function linkView(f: TeamFeed): LinkView | null {
  if (f.state !== 'ok') return null;
  const l = f.team?.link ?? 'off';
  return l === 'live' ? { word: 'LIVE', lamp: 'live' } : l === 'lost' ? { word: 'LINK LOST', lamp: 'left' } : l === 'connecting' ? { word: 'CONNECTING', lamp: 'stale' } : { word: 'OFF', lamp: 'dashed' };
}

export type TeamPart = keyof typeof TEAM_LABEL;
/** Why there is nothing to draw, in words; null while there is something. */
export function emptyText(part: TeamPart, f: TeamFeed, n: number): string | null {
  if (f.state === 'absent') return 'Not in this version';
  if (f.state === 'device') return 'Not shown on this device';
  if (n > 0) return null;
  const l = f.team?.link ?? 'off';
  if (l === 'unsupported') return 'This relay does not send teammates to an app that shares';
  if (l === 'connecting') return 'Connecting to your room';
  if (l === 'lost') return 'Waiting for your room';
  if (l === 'off' && part !== 'help') return 'Not connected to your team';
  return { party: 'No teammates yet', fleet: 'No ships yet', target: 'No target called', help: 'No calls for help' }[part];
}

/** "5", or "12 of 15" when the room has more than the client hands on. */
export function countText(t: RelayTeam | null, shown: number): string {
  const n = num(t?.count) ? t.count : shown;
  return n > MAX_TEAM_ROWS ? `${Math.min(shown, MAX_TEAM_ROWS)} of ${n}` : String(n);
}

/** The key of the help part: its face, and what a press does. */
export function helpKey(t: RelayTeam | null, aged = 0): { state: 'ready' | 'calling' | 'off'; label: string; sub: string } {
  const h = t?.help;
  const left = num(h?.left_s) ? h.left_s - aged : 0;
  if (left > 0) return { state: 'calling', label: 'Cancel help', sub: `${sinceText(left)} left` };
  if (!h?.ready) return { state: 'off', label: 'Need help', sub: 'Start sharing to call for help' };
  const place = words(h.place) || words(h.system);
  return { state: 'ready', label: 'Need help', sub: place ? `Hold: sends your place, ${place}` : 'Hold: your place is not known yet' };
}

/**
 * How many rows (or chips) fit, and how many go under "+n". `cols` is 1 for rows. `more` takes one
 * place in a strip and a line of its own (`lineH`) under rows.
 */
export function teamFit(i: { h: number; rowH: number; n: number; max?: number; cols?: number; lineH?: number; gap?: number }): { shown: number; more: number } {
  const cols = Math.max(1, i.cols ?? 1);
  const gap = i.gap ?? 0;
  const want = Math.min(i.n, capOf(i.max));
  const rows = (h: number) => Math.max(0, Math.floor((h + gap) / (i.rowH + gap)));
  if (!(i.h > 0)) return { shown: want, more: i.n - want };
  const room = Math.max(1, rows(i.h) * cols);
  if (room >= i.n && want === i.n) return { shown: i.n, more: 0 };
  const less = cols > 1 ? Math.max(1, room - 1) : Math.max(1, rows(i.h - (i.lineH ?? 0) - gap));
  const shown = Math.min(want, less);
  return { shown, more: i.n - shown };
}

const who = (name: string, x: Partial<RelayTeamMember>): RelayTeamMember => ({
  name, me: false, host: false, row: 'foot', life: null, life_age_s: null, stale_s: null, shared: { ship: true, pilot: true, flight: false, location: true }, ship_class: null, ship: null, hull: null, shield: null, fuel_h: null, fuel_q: null, health: null, oxygen: null, place: null, system: 'Stanton', armistice: null, help: null, ...x,
});
/** Made-up teammates for the designer, its previews and an overlay's sample data: every row state. */
export const SAMPLE_TEAM: RelayTeam = {
  link: 'live',
  me: 'Test Pilot',
  count: 9,
  members: [
    who('Mara', { life: 'downed', life_age_s: 42, health: 0, place: 'Daymar', help: { age_s: 20, left_s: 100, place: 'Daymar', system: 'Stanton' } }),
    who('Ibis', { life: 'down', life_age_s: 14, health: 0, place: 'Daymar' }),
    who('Orin', { life: 'dead', life_age_s: 75, health: 0, place: 'Daymar' }),
    who('Test Pilot', { me: true, row: 'ship', ship: 'RSI Perseus', hull: 0.87, shield: 1, fuel_h: 0.8, fuel_q: 0.55, health: 1, place: 'Area18' }),
    who('Juno', { host: true, row: 'ship', ship: 'Aegis Gladius', hull: 0.22, shield: 0, fuel_h: 0.31, fuel_q: 0.9, health: 1, place: 'Yela' }),
    who('Pax', { health: 0.64, place: 'Lorville' }),
    who('Quill', { row: 'not_shared', shared: { ship: false, pilot: false, flight: false, location: false } }),
    who('Sable', { row: 'stale', stale_s: 42 }),
    who('Vesper', { row: 'left' }),
  ],
  fleet: [4, 3, 0, 1, 2, 5, 6, 7, 8],
  target: { id: 'Example_Target', status: 'hostile', by: 'Juno', age_s: 130 },
  help: { ready: true, left_s: null, place: 'Area18', system: 'Stanton' },
};
