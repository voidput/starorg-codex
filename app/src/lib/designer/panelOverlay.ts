/**
 * The panel overlay page's model (docs/plans/specs/v2-panel-designer.md 7): what its event stream
 * says, read without trust. The app (Rust, overlay/panels.rs) projects the panel by allowlist and
 * serves only the signals it reads; the page checks again here: the panel through `parsePanel`
 * (an import: a dangerous button would be removed, though none is ever sent), the look through
 * `parseLook` (or a built-in by id), the size within the source's ranges, values only for ids
 * of the catalogue's grammar and never identity class. Pure; node tests
 * (tests/designerpaneloverlay.test.ts).
 */
import type { SignalWire, TelemetrySignals } from '../contract/telemetry.ts';
import { BUILTIN_LOOKS, isBuiltinLookId, parseLook, type Look } from './look.ts';
import type { RelayTeam, RelayTeamMember } from '../contract/relay.ts';
import { MAX_TEAM_ROWS, hasTeamPart, parsePanel, type Panel } from './panel.ts';
import { NO_TEAM, SAMPLE_TEAM, type TeamFeed } from './team.ts';
import { cleanText } from './text.ts';
import { validSignalId } from './rules.ts';
import { isServerId } from './serverValues.ts';
import { isIdentitySignal } from './signals.ts';
import { isPositionSignal } from './values.ts';
import type { PanelStreamHandlers } from './panelStream.ts';

export interface PanelSourcePage {
  id: string;
  name: string;
  w: number;
  h: number;
  panel: Panel | null;
  look: Look;
}

type Raw = Record<string, unknown>;
const obj = (v: unknown): Raw | null => (v && typeof v === 'object' && !Array.isArray(v) ? (v as Raw) : null);
const num = (v: unknown, lo: number, hi: number, d: number) => (typeof v === 'number' && Number.isInteger(v) && v >= lo && v <= hi ? v : d);

/** The slot a page's path names (`/p/panel-3` gives `panel-3`), or null. */
export function slotOf(path: string): string | null {
  const m = /^\/p\/(panel-[1-8])\/?$/.exec(path);
  return m ? m[1]! : null;
}

/** A look as the app serves it: a built-in by its id, or a document; the HUD look for anything else. */
export function readLook(v: unknown): Look {
  const lk = obj(v);
  if (lk && isBuiltinLookId(lk.builtin)) return BUILTIN_LOOKS[lk.builtin];
  const r = lk?.doc ? parseLook(lk.doc) : null;
  return r?.ok ? r.look : BUILTIN_LOOKS.hud;
}

/** A `hello`'s `source` or a `config`, read; null when it is not one. */
export function readSource(v: unknown): PanelSourcePage | null {
  const o = obj(v);
  if (!o) return null;
  const id = typeof o.id === 'string' && /^panel-[1-8]$/.test(o.id) ? o.id : null;
  if (!id) return null;
  const p = parsePanel(o.panel, { source: 'import' });
  return {
    id,
    name: typeof o.name === 'string' ? o.name.slice(0, 40) : 'Panel overlay',
    w: num(o.w, 120, 3840, 480),
    h: num(o.h, 40, 2160, 360),
    panel: p.ok ? p.panel : null,
    look: readLook(o.look),
  };
}

/**
 * A `values` event as the signals answer the renderer reads: catalogue-shaped ids only, never
 * identity. `position`: the game overlay's window, the player's own screen, keeps `nav.*` (where the
 * player is); the app sends it there only with Navigation's "Show my position over the game" on
 * (game_overlay/desk.rs `AppSource::values`). That window alone also gets the block for the server
 * the player is on; anywhere else its ids are left out like any that is not served. A stream page
 * never passes it.
 */
export function readValues(v: unknown, seq: number, atMs: number, position = false): TelemetrySignals {
  const o = obj(obj(v)?.values) ?? {};
  const values: Record<string, SignalWire> = {};
  const server: Record<string, SignalWire> = {};
  for (const [k, x] of Object.entries(o).slice(0, 512)) {
    if (!validSignalId(k) || (isIdentitySignal(k) && !(position && isPositionSignal(k)))) continue;
    if (!isServerId(k)) values[k] = x as SignalWire;
    else if (position) server[k] = x as SignalWire;
  }
  return { version: 1, seq, at_ms: atMs, values, ...(position ? { server_values: server } : {}) };
}

const share = (v: unknown): number | null => (typeof v === 'number' && Number.isFinite(v) && v >= 0 && v <= 1 ? v : null);
const secs = (v: unknown): number | null => (typeof v === 'number' && Number.isFinite(v) && v >= 0 ? Math.min(Math.floor(v), 86_400) : null);
const said = (v: unknown, max = 64): string | null => cleanText(v, max)?.text ?? null;
const oneOf = <T extends string>(v: unknown, list: readonly T[]): T | null => (list.includes(v as T) ? (v as T) : null);

/**
 * A `team` event, field by field: the names, ships and values the team parts draw. Places are not
 * sent to a stream and are not read here either. Null when it is not one.
 */
export function readTeam(raw: unknown): RelayTeam | null {
  const o = obj(raw);
  if (!o || !Array.isArray(o.members)) return null;
  const members = o.members.slice(0, MAX_TEAM_ROWS).map((x): RelayTeamMember => {
    const m = obj(x) ?? {};
    const s = obj(m.shared) ?? {};
    const h = obj(m.help);
    return {
      name: said(m.name) ?? '',
      me: m.me === true,
      host: m.host === true,
      row: oneOf(m.row, ['ship', 'foot', 'not_shared', 'waiting', 'stale', 'left']) ?? 'waiting',
      life: oneOf(m.life, ['downed', 'down', 'dead']),
      life_age_s: secs(m.life_age_s),
      stale_s: secs(m.stale_s),
      shared: { ship: s.ship === true, pilot: s.pilot === true, flight: s.flight === true, location: false },
      ship_class: null,
      ship: said(m.ship),
      hull: share(m.hull),
      shield: share(m.shield),
      fuel_h: share(m.fuel_h),
      fuel_q: share(m.fuel_q),
      health: share(m.health),
      oxygen: share(m.oxygen),
      place: null,
      system: null,
      armistice: null,
      help: h ? { age_s: secs(h.age_s) ?? 0, left_s: secs(h.left_s) ?? 0, place: 'Place not shown', system: null } : null,
    };
  });
  const t = obj(o.target);
  const id = said(t?.id);
  return {
    link: oneOf(o.link, ['off', 'connecting', 'live', 'lost', 'unsupported']) ?? 'off',
    me: said(o.me),
    count: Math.max(members.length, secs(o.count) ?? 0),
    members,
    fleet: Array.isArray(o.fleet) ? o.fleet.slice(0, MAX_TEAM_ROWS).filter((i): i is number => Number.isInteger(i) && i >= 0 && i < members.length) : [],
    target: t && id ? { id, status: oneOf(t.status, ['hostile', 'friendly', 'priority', 'neutral']), by: said(t.by), age_s: secs(t.age_s) ?? 0 } : null,
    // The user's own key: never on a stream.
    help: { ready: false, left_s: null, place: null, system: null },
  };
}

/** Links that carry current values (`sample`: the overlay's made-up ones). */
export const LIVE_LINKS: readonly string[] = ['streaming', 'replay', 'sample'];
/** No event for this long (the app sends one a second): the values read STALE. */
export const QUIET_MS = 3000;

/** What the page draws. */
export interface PanelPageView {
  /** `null`: nothing at all. */
  source: PanelSourcePage | null;
  /** `null` while nothing streams: numbers never outlive the stream they came from. */
  values: TelemetrySignals | null;
  link: string;
  /** The teammates, gone with the values. */
  team: TeamFeed;
  /** When the last event came. */
  at: number;
}

export const EMPTY_PAGE: PanelPageView = { source: null, values: null, link: 'idle', team: NO_TEAM, at: 0 };

export function isStale(v: PanelPageView, now: number): boolean {
  return !v.values || now - v.at > QUIET_MS;
}

/**
 * The page's state over its event stream. On a stream the overlay's viewers see, an old number is
 * a wrong one: values go when the connection breaks or the link stops, and the whole panel goes
 * when a reconnect fails (the preset overlays draw nothing then too).
 */
export function panelPage(set: (v: PanelPageView) => void, clock: () => number): PanelStreamHandlers {
  let v = EMPTY_PAGE;
  let seq = 0;
  /** The overlay's Sample data: the made-up team, from the page itself. */
  const sampleTeam = (): TeamFeed => ({ state: 'ok', team: SAMPLE_TEAM, at: clock() });
  const put = (next: Partial<PanelPageView>) => set((v = { ...v, ...next }));
  return {
    source: (raw) => {
      const source = readSource(raw);
      if (source) put({ source, team: v.link === 'sample' && hasTeamPart(source.panel) ? sampleTeam() : NO_TEAM });
    },
    state: (link) => put({ link, team: link === 'sample' && hasTeamPart(v.source?.panel ?? null) ? sampleTeam() : NO_TEAM, ...(LIVE_LINKS.includes(link) ? {} : { values: null }) }),
    values: (raw) => {
      if (LIVE_LINKS.includes(v.link)) put({ values: readValues(raw, ++seq, clock()) });
    },
    team: (raw) => {
      if (!LIVE_LINKS.includes(v.link) || v.link === 'sample' || !hasTeamPart(v.source?.panel ?? null)) return;
      const team = readTeam(raw);
      put({ team: team ? { state: 'ok', team, at: clock() } : NO_TEAM });
    },
    connected: (on) => {
      if (!on) put({ values: null, link: 'idle', team: NO_TEAM });
    },
    gone: () => put({ source: null, values: null, link: 'idle', team: NO_TEAM }),
    alive: () => put({ at: clock() }),
  };
}
