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
import type { RelayStatus, RelayTeam, RelayTeamMember, RelayTeamSquad } from '../contract/relay.ts';
import { HELP_OFF } from '../contract/relay-words.ts';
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
  /** See my team's switch; not there in a window that cannot read it (a display). */
  see?: SeeTeam;
  /**
   * Over the game and on a stream (DesignOverlayView.svelte, PanelOverlayApp.svelte): an empty part
   * draws nothing, whatever its `hide_empty` says (`teamHidden`).
   */
  quiet?: boolean;
}
/** `plugin_off`: the relay's own switch in Settings is off, so See my team's does not show. */
export type SeeTeam = 'on' | 'off' | 'plugin_off';
export function seeTeam(s: Pick<RelayStatus, 'available' | 'plugin' | 'team'> | null | undefined): SeeTeam | undefined {
  if (!s?.available) return undefined;
  return !s.plugin ? 'plugin_off' : s.team?.on ? 'on' : 'off';
}
export const NO_TEAM: TeamFeed = { state: 'ok', team: null, at: 0 };

/** The key of the help part, where it may be pressed. */
export interface HelpHost {
  /** The user's own press: call, or take the call back. Resolves to a refusal in words, or null. */
  call(on: boolean): Promise<string | null>;
}
/** How long the key is held before it calls. */
export const HELP_HOLD_MS = 600;
/** A finger that went further than this from where it began is no press (as hold.ts `SLOP_PX`). */
export const HELP_SLOP_PX = 12;

export const TEAM_LABEL = { party: 'PARTY', fleet: 'FLEET', target: 'TARGET', help: 'NEED HELP', squad: 'MY SQUAD' } as const;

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
  /** The member's squad (docs/plans/specs/relay-squads.md); null: none, or the room has none. */
  squad: SquadView | null;
  lead: boolean;
}

// ---- Squads ---------------------------------------------------------------------------------------

export type SquadType = RelayTeamSquad['type'];
export const SQUAD_TYPES: readonly SquadType[] = ['command', 'flight', 'ground', 'support', 'logistics'];
/**
 * A type's colour: one of the look's own tokens. The word always goes with it, so colour is never
 * the only cue; the tones are used for what they are near (command warn, ground ok), not as a state.
 */
export const SQUAD_TOKEN: Readonly<Record<SquadType, string>> = { command: 'warn', flight: 'accent', ground: 'ok', support: 'heading', logistics: 'muted' };
export interface SquadView {
  id: string;
  name: string;
  type: SquadType;
  /** The type as a word: "command". */
  word: string;
  /** `var(--look-…)` of its type. */
  colour: string;
  /** The name of the squad it reports to. */
  parent: string | null;
}

/** The room's squads in the relay's order; whatever is not a squad is left out. */
export function squadsOf(t: RelayTeam | null): SquadView[] {
  const list = Array.isArray(t?.squads) ? t.squads : [];
  const ok = list.filter((q): q is RelayTeamSquad => !!q && typeof q === 'object' && typeof q.id === 'string' && !!words(q.name));
  const name = new Map(ok.map((q) => [q.id, q.name]));
  return ok.map((q) => {
    const type = SQUAD_TYPES.includes(q.type) ? q.type : 'flight';
    return { id: q.id, name: q.name, type, word: type, colour: `var(--look-${SQUAD_TOKEN[type]})`, parent: (typeof q.parent === 'string' && name.get(q.parent)) || null };
  });
}

/**
 * The squads are kept back: a stream gets teammates without them (overlay/panels.rs `stream_team`),
 * the key is not there at all. "My squad only" then lists nobody rather than the whole room.
 */
export const squadsWithheld = (t: RelayTeam | null): boolean => !!t && !Array.isArray(t.squads);
export const SQUADS_WITHHELD_TEXT = 'Not shown on a stream';

/** The own squad, when the room has it. */
export function mySquadOf(t: RelayTeam | null): SquadView | null {
  const id = t?.my_squad;
  return (typeof id === 'string' && squadsOf(t).find((q) => q.id === id)) || null;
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

export function teamRow(m: RelayTeamMember, i: number, aged = 0, squads: readonly SquadView[] = []): TeamRow {
  const shared = m.shared ?? { ship: false, pilot: false, flight: false, location: false };
  const squad = (typeof m.squad === 'string' && squads.find((q) => q.id === m.squad)) || null;
  const base = { key: `${i} ${words(m.name)}`, name: words(m.name) || 'Unnamed', me: m.me === true, host: m.host === true, help: !!m.help, place: words(m.place), fuel: [] as string[], squad, lead: !!squad && m.lead === true };
  const who = `${base.name}${base.me ? ', you' : ''}${base.host ? ', host' : ''}${squad ? `, ${squad.name} ${squad.word}${base.lead ? ' lead' : ''}` : ''}${base.help ? ', called for help' : ''}`;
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
/**
 * The room has more than the client hands on (12 at most, the urgent first): a number per squad
 * counted from those rows would be wrong, so it comes from the client (`squadSize`), or is left out.
 */
export const cutShort = (t: RelayTeam | null): boolean => !!t && num(t.count) && t.count > members(t).length;
/** What the relay client adds to a squad: its members in the whole room, and its lead's name. */
type CountedSquad = RelayTeamSquad & { members?: number | null; lead?: string | null };
const counted = (t: RelayTeam | null): CountedSquad[] => (Array.isArray(t?.squads) ? t.squads.filter((q) => !!q && typeof q === 'object') : []);
/** Members of squad `id` in a room cut short (null: those in none); null when the client did not count. */
function squadSize(t: RelayTeam | null, id: string | null): number | null {
  const all = counted(t);
  if (id !== null) {
    const n = all.find((q) => q.id === id)?.members;
    return num(n) ? n : null;
  }
  if (!num(t?.count) || !all.every((q) => num(q.members))) return null;
  return Math.max(0, t.count - all.reduce((n, q) => n + q.members!, 0));
}
/** The down and dead come first: the rows hold every one of them unless there is no other row. */
const allDownListed = (t: RelayTeam | null): boolean => !cutShort(t) || members(t).some((m) => !m.life);
const capOf = (max: number | undefined) => Math.min(MAX_TEAM_ROWS, Math.max(1, max ?? MAX_TEAM_ROWS));

/** Everyone, in the order given. */
export function partyRows(t: RelayTeam | null, aged = 0): TeamRow[] {
  const squads = squadsOf(t);
  return members(t).map((m, i) => teamRow(m, i, aged, squads));
}

/** Rows by squad, in the room's order of squads, those in none last; each squad keeps the order given. */
export function bySquad(rows: TeamRow[], squads: readonly SquadView[], mine: string | null = null): TeamRow[] {
  if (!squads.length) return rows;
  const rank = (r: TeamRow) => (r.squad ? (r.squad.id === mine ? -1 : squads.findIndex((q) => q.id === r.squad!.id)) : squads.length);
  return rows.map((r, i) => ({ r, i })).sort((a, b) => rank(a.r) - rank(b.r) || a.i - b.i).map((x) => x.r);
}

export interface SquadOpts {
  squads?: boolean;
  my_squad_first?: boolean;
  my_squad_only?: boolean;
  hide_me?: boolean;
}
export interface PartyGroup {
  key: string;
  /** null: "No squad". */
  squad: SquadView | null;
  mine: boolean;
  /** Members of it in the room (you too); null when the room has more than are handed on and the client did not count. */
  count: number | null;
  /** Its rows as listed (without you with `hide_me`). */
  rows: TeamRow[];
  /** Down, downed and dead among them; null as `count`, and when more may be down than are handed on. */
  down: number | null;
  dead: number | null;
}
const urgent = (r: TeamRow) => !!r.life;

/**
 * A party's rows under their squads; null where it draws flat: the option off, or a room without
 * squads. "My squad only" keeps one group (none when you are in no squad, and none on a stream,
 * which gets no squads: never the whole room in its place).
 */
export function partyGroups(all: TeamRow[], t: RelayTeam | null, o: SquadOpts): PartyGroup[] | null {
  if (o.my_squad_only && squadsWithheld(t)) return [];
  const squads = squadsOf(t);
  if (!squads.length || o.squads === false) return null;
  const mine = mySquadOf(t)?.id ?? null;
  const cut = cutShort(t);
  const groups = [...squads, null].map((q) => {
    const of = all.filter((r) => (r.squad?.id ?? null) === (q?.id ?? null));
    const rows = o.hide_me ? of.filter((r) => !r.me) : of;
    const count = cut ? squadSize(t, q?.id ?? null) : of.length;
    const n = (k: number) => (count !== null && allDownListed(t) ? k : null);
    const g: PartyGroup = { key: q?.id ?? '-', squad: q, mine: !!q && q.id === mine, count, rows, down: n(of.filter((r) => r.life?.state === 'down' || r.life?.state === 'downed').length), dead: n(of.filter((r) => r.life?.state === 'dead').length) };
    return { g, listed: of.length };
  });
  let out = groups.filter((x) => x.listed > 0 || x.g.mine).map((x) => x.g);
  if (o.my_squad_only) out = out.filter((g) => g.mine);
  else if (o.my_squad_first !== false) out = [...out.filter((g) => g.mine), ...out.filter((g) => !g.mine)];
  return out;
}

/** The one line of a squad folded for room: "Bravo · flight 5: 1 down"; "Bravo · flight" without its numbers. */
export function groupLine(g: PartyGroup): string {
  const n = g.count === null ? '' : ` ${g.count}`;
  const head = g.squad ? `${g.squad.name} · ${g.squad.word}${n}` : `No squad${n}`;
  const bad = [g.down ? `${g.down} down` : '', g.dead ? `${g.dead} dead` : ''].filter(Boolean).join(', ');
  return bad ? `${head}: ${bad}` : head;
}

export interface FitGroup {
  group: PartyGroup;
  /** Folded to its one line; its down and dead members stay listed under it. */
  folded: boolean;
  rows: TeamRow[];
}
/**
 * What of the groups fits in `h` px: a heading `headH` high, rows `rowH`, the "+N more" line
 * `lineH`, `gap` between them; at most `max` rows. Other squads fold first, from the last (their
 * down, downed and dead rows stay under the line); then rows of members who are well go from the
 * end, the other squads' first; then, still short, any row from the end; then whole groups.
 */
export function fitGroups(groups: PartyGroup[], i: { h: number; headH: number; rowH: number; lineH?: number; gap?: number; max?: number }): { groups: FitGroup[]; more: number } {
  const gap = i.gap ?? 0;
  const cap = capOf(i.max);
  const total = groups.reduce((n, g) => n + g.rows.length, 0);
  const fits = (gs: FitGroup[], more: boolean) => {
    const n = gs.reduce((k, g) => k + g.rows.length, 0);
    const px = gs.reduce((k, g) => k + i.headH + gap + g.rows.length * (i.rowH + gap), 0) + (more ? (i.lineH ?? i.rowH) + gap : 0);
    return n <= cap && (!(i.h > 0) || px <= i.h + gap);
  };
  let fit: FitGroup[] = groups.map((g) => ({ group: g, folded: false, rows: g.rows }));
  const shown = () => fit.reduce((k, g) => k + g.rows.length, 0) + fit.filter((g) => g.folded).reduce((k, g) => k + g.group.rows.length - g.rows.length, 0);
  if (fits(fit, false)) return { groups: fit, more: 0 };
  // Fold the other squads, the last first.
  for (let k = fit.length - 1; k >= 0 && !fits(fit, false); k--) {
    const g = fit[k]!;
    if (g.group.mine) continue;
    fit[k] = { group: g.group, folded: true, rows: g.group.rows.filter(urgent) };
  }
  if (fits(fit, false)) return { groups: fit, more: 0 };
  // Rows from the end, the urgent ones and your squad's last.
  const order = fit.map((_, k) => k).sort((a, b) => Number(fit[a]!.group.mine) - Number(fit[b]!.group.mine) || b - a);
  for (const pass of [false, true]) {
    for (const k of order) {
      while (!fits(fit, true)) {
        const rows = fit[k]!.rows;
        let at = rows.length - 1;
        if (!pass) while (at >= 0 && urgent(rows[at]!)) at--;
        if (at < 0) break;
        fit[k] = { ...fit[k]!, rows: rows.filter((_, n) => n !== at) };
      }
    }
  }
  // Whole groups from the end.
  while (fit.length > 1 && !fits(fit, true)) fit = fit.slice(0, -1);
  return { groups: fit, more: total - shown() };
}

/** A strip's chips: by squad (yours first with the option), only yours with the other (none on a stream); no headings. */
export function stripRows(all: TeamRow[], t: RelayTeam | null, o: SquadOpts): TeamRow[] {
  return partyGroups(all, t, o)?.flatMap((g) => g.rows) ?? listedRows({ kind: 'party', hide_me: o.hide_me }, all);
}

/** The head's count: "9", and "9 · ALPHA 4" with your squad (not when its number is not known). */
export function squadCount(count: string, t: RelayTeam | null, all: TeamRow[]): string {
  const q = mySquadOf(t);
  const n = !q ? null : cutShort(t) ? squadSize(t, q.id) : all.filter((r) => r.squad?.id === q.id).length;
  return q && count && n !== null ? `${count} · ${q.name.toUpperCase()} ${n}` : count;
}

/** The rows a party or fleet part lists: a party with `hide_me` leaves your own row out. */
export const listedRows = (el: { kind: string; hide_me?: boolean }, rows: TeamRow[]): TeamRow[] => (el.kind === 'party' && el.hide_me ? rows.filter((r) => !r.me) : rows);

/** The room's ships in the fleet's own order. `strip`: only those whose hull is known, three at most. */
export function fleetRows(t: RelayTeam | null, aged = 0, size: TeamSize = 'compact'): TeamRow[] {
  const all = members(t);
  const squads = squadsOf(t);
  const order = Array.isArray(t?.fleet) ? t.fleet.filter((i, n, a) => Number.isInteger(i) && !!all[i] && a.indexOf(i) === n) : [];
  const ships = order.filter((i) => all[i]!.row === 'ship' && (size !== 'strip' || num(all[i]!.hull)));
  // The three worst hulls stay the three worst; the list goes by squad.
  const rows = ships.slice(0, size === 'strip' ? 3 : MAX_TEAM_ROWS).map((i) => teamRow(all[i]!, i, aged, squads));
  return size === 'strip' ? rows : bySquad(rows, squads);
}

export interface SquadPartView {
  squad: SquadView;
  /** Its lead, when in the room (from an older client: among the members handed on). */
  lead: string | null;
  /**
   * In the room, without a life state, and down, downed or dead; null when the room has more than
   * are handed on (`cutShort`) and they are not known for all of it.
   */
  up: number | null;
  down: number | null;
  members: number | null;
}
/** The My squad part; null with no squad of yours. */
export function mySquadView(t: RelayTeam | null): SquadPartView | null {
  const q = mySquadOf(t);
  if (!q) return null;
  const of = members(t).filter((m) => m.squad === q.id && m.row !== 'left');
  const down = of.filter((m) => m.life === 'down' || m.life === 'downed' || m.life === 'dead').length;
  const lead = words(of.find((m) => m.lead === true)?.name) || words(counted(t).find((x) => x.id === q.id)?.lead) || null;
  const n = cutShort(t) ? squadSize(t, q.id) : of.length;
  if (n === null || !allDownListed(t)) return { squad: q, lead, up: null, down: null, members: n };
  return { squad: q, lead, up: Math.max(0, n - down), down, members: n };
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
  const squads = squadsOf(t);
  return members(t).flatMap((m, i) => {
    if (!m.help) return [];
    const left = m.help.left_s - aged;
    if (!(left > 0)) return [];
    const whole = Math.max(1, m.help.left_s + m.help.age_s);
    const squad = squads.find((q) => q.id === m.squad);
    const name = words(m.name) || 'Unnamed';
    // A stream gets the call without its place (overlay/panels.rs `stream_team`): kept back, not unknown.
    const withheld = !('place' in m.help) && !('system' in m.help);
    const place = words(m.help.place) || words(m.help.system) || (withheld ? '' : 'Place not known');
    return [{ key: `${i} ${words(m.name)}`, name: squad ? `${name} · ${squad.name}` : name, me: m.me === true, place, share: Math.min(1, left / whole), left: sinceText(left) }];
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

/** In a build without the relay (every shipped one since 2.3): the parts stay in a design and say this. */
export const TEAM_ABSENT = 'Needs the relay plugin, which is not installed';

/** No connection that brings teammates: the switch that is off, or that it is not connected. */
function notLinked(f: TeamFeed): string {
  if (f.see === 'off') return 'See my team is off. Turn it on in Relay settings';
  if (f.see === 'plugin_off') return 'The Telemetry relay is off. Turn it on in Settings';
  return f.see === 'on' || !f.team ? 'Not connected to your team' : 'Not connected to your team. Is See my team on?';
}

/** No squad of yours: the room seats you by your name in it, which only a connection that shares has (`me`). */
export const noSquadText = (t: RelayTeam | null): string => (t && t.me === null ? 'Start sharing to see your squad' : 'You are in no squad');

export type TeamPart = keyof typeof TEAM_LABEL;
/**
 * Why there is nothing to draw, in words; null while there is something. `o`: a party's squad
 * options ("My squad only" on a stream lists nobody).
 */
export function emptyText(part: TeamPart, f: TeamFeed, n: number, o: SquadOpts = {}): string | null {
  if (f.state === 'absent') return TEAM_ABSENT;
  if (f.state === 'device') return 'Not shown on this device';
  if (n > 0) return null;
  if (f.team?.help?.why_off === 'no_plugin') return HELP_OFF.no_plugin;
  const l = f.team?.link ?? 'off';
  if (l === 'unsupported') return 'This relay does not send teammates to an app that shares';
  if (l === 'connecting') return 'Connecting to your room';
  if (l === 'lost') return 'Waiting for your room';
  if (l === 'off' && part !== 'help') return notLinked(f);
  if ((part === 'squad' || (part === 'party' && o.my_squad_only)) && squadsWithheld(f.team)) return SQUADS_WITHHELD_TEXT;
  if (part === 'squad') return !squadsOf(f.team).length ? 'This room has no squads' : noSquadText(f.team);
  return { party: 'No teammates yet', fleet: 'No ships yet', target: 'No target called', help: 'No calls for help' }[part];
}

/**
 * Whether a team part draws nothing at all. `empty`: its `emptyText` (null: something to show);
 * `rows`: what a party or fleet lists. Elsewhere only an empty part with `hide_empty` goes. Over the
 * game and on a stream (`quiet`) a part goes while the room is not live (off, connecting, lost,
 * unsupported), while it has nothing to show, and a party or fleet that lists nobody but the
 * player. A help part with its key (`keyed`) always stays: the key is what it is there for.
 */
export function teamHidden(part: TeamPart, f: TeamFeed, empty: string | null, o: { hide_empty?: boolean; keyed?: boolean; rows?: readonly Pick<TeamRow, 'me' | 'lamp'>[] } = {}): boolean {
  if (o.keyed) return false;
  if (!f.quiet) return !!empty && o.hide_empty === true;
  if (empty !== null || f.state !== 'ok' || f.team?.link !== 'live') return true;
  return (part === 'party' || part === 'fleet') && !!o.rows && o.rows.every((r) => r.me || r.lamp === 'left');
}

/** "5", or "12 of 15" when the room has more than the client hands on. */
export function countText(t: RelayTeam | null, shown: number): string {
  const n = num(t?.count) ? t.count : shown;
  return n > MAX_TEAM_ROWS ? `${Math.min(shown, MAX_TEAM_ROWS)} of ${n}` : String(n);
}


export { HELP_OFF };

/** The key of the help part: its face, and what a press does. */
export function helpKey(t: RelayTeam | null, aged = 0): { state: 'ready' | 'calling' | 'off'; label: string; sub: string } {
  const h = t?.help;
  const left = num(h?.left_s) ? h.left_s - aged : 0;
  if (left > 0) return { state: 'calling', label: 'Cancel help', sub: `${sinceText(left)} left` };
  if (!h?.ready) return { state: 'off', label: 'Need help', sub: HELP_OFF[h?.why_off ?? 'not_sharing'] ?? HELP_OFF.not_sharing };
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
    who('Mara', { squad: 'bravo', lead: true, life: 'downed', life_age_s: 42, health: 0, place: 'Daymar', help: { age_s: 20, left_s: 100, place: 'Daymar', system: 'Stanton' } }),
    who('Ibis', { squad: 'bravo', life: 'down', life_age_s: 14, health: 0, place: 'Daymar' }),
    who('Orin', { squad: 'bravo', life: 'dead', life_age_s: 75, health: 0, place: 'Daymar' }),
    who('Test Pilot', { squad: 'alpha', me: true, row: 'ship', ship: 'RSI Perseus', hull: 0.87, shield: 1, fuel_h: 0.8, fuel_q: 0.55, health: 1, place: 'Area18' }),
    who('Juno', { squad: 'alpha', lead: true, host: true, row: 'ship', ship: 'Aegis Gladius', hull: 0.22, shield: 0, fuel_h: 0.31, fuel_q: 0.9, health: 1, place: 'Yela' }),
    who('Pax', { squad: 'alpha', health: 0.64, place: 'Lorville' }),
    who('Quill', { squad: 'alpha', row: 'not_shared', shared: { ship: false, pilot: false, flight: false, location: false } }),
    who('Sable', { squad: 'charlie', lead: true, row: 'stale', stale_s: 42 }),
    who('Vesper', { row: 'left' }),
  ],
  fleet: [4, 3, 0, 1, 2, 5, 6, 7, 8],
  target: { id: 'Example_Target', status: 'hostile', by: 'Juno', age_s: 130 },
  // Made up, as the relay's Fleet view orders them: Bravo reports to Alpha.
  squads: [
    { id: 'alpha', name: 'Alpha', type: 'command', parent: null, depth: 0 },
    { id: 'bravo', name: 'Bravo', type: 'flight', parent: 'alpha', depth: 1 },
    { id: 'charlie', name: 'Charlie', type: 'ground', parent: null, depth: 0 },
  ],
  my_squad: 'alpha',
  help: { ready: true, left_s: null, place: 'Area18', system: 'Stanton' },
};
