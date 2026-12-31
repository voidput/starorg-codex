/**
 * The paired page's transport (LAN view; docs/plans/specs/telemetry-lan-view.md): the same
 * `Transport` the window uses, over signed HTTP to the PC instead of Tauri's IPC.
 *
 * - Only the read-only views in [`REMOTE_SERVED`] are called; every other command is refused
 *   here with `not-implemented`, before anything is sent (the PC has no route for them either).
 * - Every request carries `Authorization: CodexLan sid=..,n=..,mac=..` (protocol.ts). One
 *   request at a time, so the counter the PC checks only ever goes up.
 * - A session opens with a one-time challenge from the PC (`/api/session/challenge`), so a
 *   captured open cannot be sent again.
 * - A `401` on a request opens a new session once and retries. Only a `401` from
 *   `/api/session` itself (the PC no longer knows this device's key: removed on the PC) runs
 *   `onUnpaired`, and the page forgets its key and goes back to pairing; a request refused
 *   twice is an error, never a reason to forget the key.
 * - `onTelemetry` reads `GET /api/events` as a stream (fetch, so the request can be signed)
 *   and reconnects after a drop, after 1, 2, 5, then every 10 s (`reconnectDelay`); `onLink`
 *   hears when the stream is up and when it dropped, for the page's reconnect banner.
 * - `onTelemetryStatus` fires while the stream is up: 1 s after it comes up, then every
 *   [`STATUS_POLL_MS`], so the page reads the status again (`lan_note`, set by the PC just
 *   after the stream opened or later) and the PC sees the page is still there (it drops a
 *   stream whose page sent nothing for 90 s, `STREAM_IDLE` in app/src-tauri/src/lan.rs).
 * - No jobs, no relay, no other window, no alert-settings or LAN events: those subscriptions
 *   never fire. Alerts that come with an event also go to `onAlerts` (the page's banner).
 * - Game actions (stage 5) are not `call`able: `call('telemetry_trigger')` is refused here like
 *   every unserved command. Only the Actions page presses, through `actions` (`me`, `list`,
 *   `press`), and the PC answers those only for a device it allows to press.
 * - Screen designs: `screens` (`list`, `one`), and while a screen is open (`screens.want`) a read
 *   of `telemetry_signals` asks the PC for that screen's signals only (`/api/c/cockpit_signals`).
 *   The PC answers both only while its switch for this device is on, and leaves out what a device
 *   may not see (app/src-tauri/src/lan/screens.rs). `actions.me` carries the screen the PC set for
 *   this device; a `me` event on the stream says it changed (`onMe`: ask now, not in 4 s).
 * - `sound(id)` reads one of the user's own alert sounds (`/api/c/alert_sound`, lib/remote/sound.ts):
 *   a library id only, in the body; the PC answers only one its sound choices name now
 *   (app/src-tauri/src/lan/sounds.rs).
 */
import type { Transport } from '../contract/client';
import type { TelemetryAlert, TelemetryEvent } from '../contract/telemetry';
import { parseReady, type PressResult, type RemoteActionList, type RemoteActionsApi, type RemotePressAnswer } from './actions.ts';
import { SOUND_FETCH_MS, clockAhead, isSoundId } from './sound.ts';
import { parsePcScreen, parseScreens, type RemoteScreensApi } from './screens.ts';
import type { AppError, ErrorCode } from '../contract/types';
import { unhex, utf8 } from './hmac.ts';
import { authorization, newNonce, openMac, sessionKey, type Paired } from './protocol.ts';
import { reconnectDelay } from './view.ts';

const JSON_POST = { method: 'POST', headers: { 'Content-Type': 'application/json' } } as const;

/** Same list as `REMOTE_SERVED` in app/src-tauri/src/lan/project.rs (a Rust test compares them). */
export const REMOTE_SERVED = [
  'telemetry_status',
  'telemetry_missions',
  'telemetry_mission_cooldowns',
  'telemetry_sessions',
  'telemetry_usage',
  'telemetry_history',
  'telemetry_control_states',
] as const;

const NOT_HERE = 'Not available on a paired device.';

/** While the event stream is up, the page reads the status this often (see the header). */
export const STATUS_POLL_MS = 5000;
/** The first read after the stream came up: the PC sets `lan_note` just after it opened. */
export const STATUS_FIRST_MS = 1000;
/** After a `429` on the screens routes: how long nothing is asked, and how old the shown values may
 *  get meanwhile. */
const BACKOFF_MS = 1000;
const BACKOFF_SHOW_MS = 3000;

/** The event the status poll fires: not another window's (`windowLabel`), so the store reads. */
const FROM_PC = { from: 'pc' } as const;

/** The shape of the client's `ContractError` (`code`, `message`, `detail`), without a runtime
 *  import of the client, so node tests can load this file. */
export class RemoteError extends Error implements AppError {
  code: ErrorCode;
  detail: string | null = null;
  constructor(code: ErrorCode, message: string) {
    super(message);
    this.name = 'ContractError';
    this.code = code;
  }
}

/** Parse server-sent events out of a growing text buffer: the complete events and the rest. */
export function parseSse(buf: string): { events: { event: string; data: string }[]; rest: string } {
  const events: { event: string; data: string }[] = [];
  const norm = buf.replace(/\r\n?/g, '\n');
  const parts = norm.split('\n\n');
  const rest = parts.pop() ?? '';
  for (const block of parts) {
    let event = 'message';
    const data: string[] = [];
    for (const line of block.split('\n')) {
      if (line.startsWith(':')) continue;
      if (line.startsWith('event: ')) event = line.slice(7);
      else if (line.startsWith('data: ')) data.push(line.slice(6));
    }
    if (data.length) events.push({ event, data: data.join('\n') });
  }
  return { events, rest };
}

export interface RemoteOptions {
  /** `http://<ip>:<port>` (the page's own origin). */
  base: string;
  paired: Paired;
  /** This device was removed on the PC (or its key no longer works). */
  onUnpaired: () => void;
  /** The event stream is up (`true`) or dropped and waiting to try again (`false`). */
  onLink?: (up: boolean) => void;
  /** Alerts that came with an event, and when the PC sent it (its clock; null: not said). */
  onAlerts?: (alerts: TelemetryAlert[], sentMs: number | null) => void;
  /** The PC changed something for this device: ask `me` now (it says only that). */
  onMe?: () => void;
  fetch?: typeof fetch;
}

/** The PC's transport, with the Actions page's own three requests, the screens and own sounds. */
export type RemoteTransport = Transport & { actions: RemoteActionsApi; screens: RemoteScreensApi; sound(id: string): Promise<ArrayBuffer> };

export function createRemoteTransport(o: RemoteOptions): RemoteTransport {
  const f = o.fetch ?? globalThis.fetch.bind(globalThis);
  const kd = unhex(o.paired.key) as Uint8Array;
  let session: { sid: string; ks: Uint8Array; n: number } | null = null;
  let queue: Promise<unknown> = Promise.resolve();
  let gone = false;

  // The status poll while the event stream is up.
  const statusListeners = new Set<(e: { from: string }) => void>();
  let pollFirst: ReturnType<typeof setTimeout> | null = null;
  let pollEvery: ReturnType<typeof setInterval> | null = null;
  const fireStatus = () => {
    for (const cb of statusListeners) cb(FROM_PC);
  };
  function polling(up: boolean) {
    if (pollFirst) clearTimeout(pollFirst);
    if (pollEvery) clearInterval(pollEvery);
    pollFirst = pollEvery = null;
    if (!up) return;
    pollFirst = setTimeout(fireStatus, STATUS_FIRST_MS);
    pollEvery = setInterval(fireStatus, STATUS_POLL_MS);
  }

  /** `false` only when the PC answers `/api/session` itself with `401`. */
  async function open(): Promise<boolean> {
    const c = await f(`${o.base}/api/session/challenge`, { ...JSON_POST, body: '{}' });
    if (c.status === 429) throw new RemoteError('busy', 'Too many tries: wait a minute.');
    if (!c.ok) throw new RemoteError('network-off', 'The PC did not answer.');
    const { challenge } = (await c.json()) as { challenge: string };
    const nonce = newNonce();
    const r = await f(`${o.base}/api/session`, {
      ...JSON_POST,
      body: JSON.stringify({ device: o.paired.device, nonce, challenge, mac: openMac(kd, nonce, challenge) }),
    });
    if (r.status === 401) return false;
    if (r.status === 429) throw new RemoteError('busy', 'Too many tries: wait a minute.');
    if (!r.ok) throw new RemoteError('network-off', 'The PC did not answer.');
    const v = (await r.json()) as { sid: string; server_nonce: string };
    session = { sid: v.sid, ks: sessionKey(kd, nonce, v.server_nonce), n: 0 };
    return true;
  }

  function unpaired(): never {
    if (!gone) {
      gone = true;
      o.onUnpaired();
    }
    throw new RemoteError('invalid', 'This device is no longer paired.');
  }

  /** One signed request, in turn with the others. */
  function signed(method: 'GET' | 'POST', path: string, body: string, init: RequestInit = {}): Promise<Response> {
    const run = async (): Promise<Response> => {
      for (let attempt = 0; attempt < 2; attempt++) {
        if (!session && !(await open())) unpaired();
        const s = session as { sid: string; ks: Uint8Array; n: number };
        s.n += 1;
        const headers: Record<string, string> = { Authorization: authorization(s.ks, method, path, s.sid, s.n, utf8(body)) };
        if (method === 'POST') headers['Content-Type'] = 'application/json';
        const r = await f(`${o.base}${path}`, { ...init, method, headers, body: method === 'POST' ? body : undefined });
        if (r.status !== 401) return r;
        session = null;
      }
      // Refused with a fresh session too, while the PC still opens sessions for this key: an
      // error, not an unpairing.
      throw new RemoteError('internal', 'The PC refused this request.');
    };
    const p = queue.then(run, run);
    queue = p.catch(() => {});
    return p;
  }

  async function errorOf(r: Response): Promise<{ error?: string; reason?: string }> {
    try {
      return (await r.json()) as { error?: string; reason?: string };
    } catch {
      return {};
    }
  }

  const actions: RemoteActionsApi = {
    async me() {
      // From when it is really sent: a request waits its turn behind the others.
      await queue;
      const sent = Date.now();
      const r = await signed('POST', '/api/me', '{}');
      const got = Date.now();
      if (!r.ok) throw new RemoteError('internal', 'The PC could not answer this.');
      const v = (await r.json()) as { name?: unknown; actions?: unknown; screens?: unknown; screen?: unknown; now_ms?: unknown };
      const ahead = clockAhead(v.now_ms, sent, got);
      const screen = v.screens === true ? parsePcScreen(v.screen) : null;
      return { name: typeof v.name === 'string' ? v.name : '', actions: parseReady(v.actions), ...(v.screens === true ? { screens: true as const } : {}), ...(screen ? { screen } : {}), ...(ahead !== null ? { ahead_ms: ahead } : {}) };
    },
    async list() {
      const r = await signed('POST', '/api/c/telemetry_actions', '{}');
      if (r.status === 403) return null;
      if (!r.ok) throw new RemoteError('internal', "The PC could not read the game's actions.");
      const v = (await r.json()) as Partial<RemoteActionList>;
      return { actions: Array.isArray(v.actions) ? v.actions : [], pc_only: Array.isArray(v.pc_only) ? v.pc_only : [] };
    },
    async press(action): Promise<PressResult> {
      try {
        const r = await signed('POST', '/api/c/telemetry_trigger', JSON.stringify({ action }));
        if (r.ok) return { kind: 'answer', answer: (await r.json()) as RemotePressAnswer };
        const e = await errorOf(r);
        if (r.status === 403 && e.error === 'actions_off') return { kind: 'off', reason: parseReady(e.reason) };
        if (r.status === 403 && e.error === 'pc_only') return { kind: 'pc_only' };
        if (r.status === 429 && (e.error === 'rate_limited' || e.error === 'in_flight')) return { kind: 'limited', inFlight: e.error === 'in_flight' };
        return { kind: 'failed' };
      } catch {
        // No answer, or one that is not JSON.
        return { kind: 'failed' };
      }
    },
  };

  /** The signals of the open screen; null: none is open, and none are read. */
  let wanted: readonly string[] | null = null;
  /** The last answer with values, numbered here (the PC does not say how often its values changed). */
  let last: { at: number; seq: number; key: string; v: Record<string, unknown> } | null = null;
  let seq = 0;
  let quietUntil = 0;
  /** The open screen's values. Told to slow down, the page sends nothing for a second and shows
   *  what it has; with nothing fresh to show it is an error, as any lost connection. */
  async function values(): Promise<unknown> {
    const held = () => (last && Date.now() - last.at < BACKOFF_SHOW_MS ? last.v : null);
    if (Date.now() < quietUntil) {
      const v = held();
      if (v) return v;
    }
    const ids = wanted;
    try {
      const v = (await ask('/api/c/cockpit_signals', { ids })) as Record<string, unknown>;
      const key = JSON.stringify([v.version, v.values]);
      if (key !== last?.key) seq += 1;
      const out = { ...v, seq };
      if (ids === wanted) last = { at: Date.now(), seq, key, v: out };
      return out;
    } catch (e) {
      if (!(e instanceof RemoteError) || e.code !== 'busy') throw e;
      quietUntil = Date.now() + BACKOFF_MS;
      const v = ids === wanted ? held() : null;
      if (v) return v;
      throw e;
    }
  }
  /** A screens request; over the rate (a quick tap back and forth) it waits and asks again. */
  async function askScreens(body: unknown): Promise<unknown> {
    for (let tries = 0; ; tries++) {
      try {
        return await ask('/api/c/cockpit_screens', body);
      } catch (e) {
        if (tries >= 3 || !(e instanceof RemoteError) || e.code !== 'busy') throw e;
        await new Promise((res) => setTimeout(res, BACKOFF_MS / 2));
      }
    }
  }
  async function ask(path: string, body: unknown): Promise<unknown> {
    const r = await signed('POST', path, JSON.stringify(body));
    if (r.status === 429) throw new RemoteError('busy', 'Too many tries: wait a minute.');
    if (r.status === 403) throw new RemoteError('invalid', 'Screens are off for this device on the PC.');
    if (r.status === 404) throw new RemoteError('not-found', 'This screen is no longer on the PC.');
    if (!r.ok) throw new RemoteError('internal', 'The PC could not answer this.');
    return r.json();
  }
  const screens: RemoteScreensApi = {
    list: async () => parseScreens(await askScreens({})),
    one: (id) => askScreens({ id }),
    header: () => askScreens({ header: true }),
    want(ids) {
      wanted = ids;
      last = null;
    },
  };

  /** Rejects when it is not the PC's to give, or does not come in time: its tone plays instead. */
  async function sound(id: string): Promise<ArrayBuffer> {
    if (!isSoundId(id)) throw new RemoteError('not-found', 'Not a sound of the PC.');
    const ctl = new AbortController();
    const read = async () => {
      const r = await signed('POST', '/api/c/alert_sound', JSON.stringify({ id }), { signal: ctl.signal });
      if (!r.ok) throw new RemoteError(r.status === 429 ? 'busy' : 'not-found', 'The PC did not send this sound.');
      return r.arrayBuffer();
    };
    // The time counts from now, also while the request waits its turn behind a stalled one.
    let t: ReturnType<typeof setTimeout> | undefined;
    const late = new Promise<never>((_, reject) => {
      t = setTimeout(() => {
        ctl.abort();
        reject(new RemoteError('network-off', 'The sound did not come in time.'));
      }, SOUND_FETCH_MS);
    });
    try {
      return await Promise.race([read(), late]);
    } finally {
      clearTimeout(t);
    }
  }

  return {
    kind: 'remote',
    actions,
    screens,
    sound,
    async call(cmd, args) {
      if (cmd === 'telemetry_signals' && wanted) return (await values()) as never;
      if (!(REMOTE_SERVED as readonly string[]).includes(cmd)) {
        throw new RemoteError('not-implemented', NOT_HERE);
      }
      const r = await signed('POST', `/api/c/${cmd}`, JSON.stringify(args ?? {}));
      if (r.status === 429) throw new RemoteError('busy', 'Too many tries: wait a minute.');
      if (!r.ok) throw new RemoteError('internal', 'The PC could not answer this.');
      return r.json();
    },
    async onJob() {
      return () => {};
    },
    async onTelemetry(cb: (e: TelemetryEvent) => void) {
      let stopped = false;
      let ctl: AbortController | null = null;
      let attempt = 0;
      const loop = async () => {
        while (!stopped && !gone) {
          ctl = new AbortController();
          try {
            const r = await signed('GET', '/api/events', '', { signal: ctl.signal });
            if (!r.ok || !r.body) throw new Error(String(r.status));
            attempt = 0;
            o.onLink?.(true);
            polling(true);
            const reader = r.body.getReader();
            const dec = new TextDecoder();
            let buf = '';
            for (;;) {
              const { done, value } = await reader.read();
              if (done) break;
              buf += dec.decode(value, { stream: true });
              const p = parseSse(buf);
              buf = p.rest;
              for (const e of p.events) {
                if (e.event === 'me') o.onMe?.();
                if (e.event !== 'telemetry') continue;
                try {
                  const ev = JSON.parse(e.data) as TelemetryEvent & { sent_ms?: unknown };
                  if (o.onAlerts && Array.isArray(ev.alerts) && ev.alerts.length) o.onAlerts(ev.alerts, typeof ev.sent_ms === 'number' ? ev.sent_ms : null);
                  cb(ev);
                } catch {
                  /* one bad event: the next one comes */
                }
              }
            }
          } catch {
            /* dropped: try again below */
          }
          polling(false);
          if (stopped || gone) break;
          o.onLink?.(false);
          await new Promise((res) => setTimeout(res, reconnectDelay(attempt++)));
        }
      };
      void loop();
      return () => {
        stopped = true;
        polling(false);
        ctl?.abort();
      };
    },
    async onTelemetryStatus(cb) {
      statusListeners.add(cb);
      return () => {
        statusListeners.delete(cb);
      };
    },
    async onTelemetryDisplay() {
      return () => {};
    },
    async onTelemetryAlerts() {
      return () => {};
    },
    async onRelay() {
      return () => {};
    },
    async onRelayLink() {
      return () => {};
    },
    async onRelayTeam() {
      return () => {};
    },
    async onRelayAsk() {
      return () => {};
    },
    async onOpenLink() {
      return () => {};
    },
    async onFleetLink() {
      return () => {};
    },
    async onPluginLink() {
      return () => {};
    },
    async onLan() {
      return () => {};
    },
    async onPlugins() {
      return () => {};
    },
    async onCockpitLayouts() {
      return () => {};
    },
    async onDesignDrafts() {
      return () => {};
    },
    async onDesignDraftComments() {
      return () => {};
    },
    async onDesignDraftDisplay() {
      return () => {};
    },
    async onPacks() {
      return () => {};
    },
    // The game overlay is a window of the PC: nothing of it on a paired screen.
    async onGameOverlay() {
      return () => {};
    },
    async onGameOverlayArrange() {
      return () => {};
    },
    async onGameOverlayPage() {
      return () => {};
    },
    async onHotkeys() {
      return () => {};
    },
    async onHotkey() {
      return () => {};
    },
    async onAppSwitchAsk() {
      return () => {};
    },
    // The timers are the PC's: a paired device does not ask for them.
    async onTimers() {
      return () => {};
    },
    async onTimerAlerts() {
      return () => {};
    },
  };
}

/** The paired page's transport before pairing: nothing is called, nothing fires. Set at once,
 *  so the client never falls back to its in-browser mock on a device. */
export function unpairedTransport(): Transport {
  const none = async () => () => {};
  return {
    kind: 'remote',
    async call() {
      throw new RemoteError('not-implemented', 'Pair this device with your PC first.');
    },
    onJob: none,
    onTelemetry: none,
    onTelemetryStatus: none,
    onTelemetryDisplay: none,
    onTelemetryAlerts: none,
    onRelay: none,
    onRelayLink: none,
    onRelayTeam: none,
    onRelayAsk: none,
    onOpenLink: none,
    onFleetLink: none,
    onPluginLink: none,
    onLan: none,
    onPlugins: none,
    onCockpitLayouts: none,
    onDesignDrafts: none,
    onDesignDraftComments: none,
    onDesignDraftDisplay: none,
    onPacks: none,
    onGameOverlay: none,
    onGameOverlayArrange: none,
    onGameOverlayPage: none,
    onHotkeys: none,
    onHotkey: none,
    onAppSwitchAsk: none,
    onTimers: none,
    onTimerAlerts: none,
  };
}
