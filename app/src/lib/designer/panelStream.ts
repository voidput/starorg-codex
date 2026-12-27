/**
 * The event stream of the panel overlay page (docs/plans/specs/v2-panel-designer.md 7) and of the
 * overlay design page (designOverlay.ts): a plain `EventSource` on `/p/<slot>/events` (no contract client in the bundle), reconnecting the way
 * the preset overlay page does (lib/overlay/stream.ts `reconnectDelay`, silence after 35 s). Read
 * only: it sends nothing but GETs.
 */
import { SILENCE_MS, reconnectDelay, type EventSourceLike, type StreamDeps } from '../overlay/stream.ts';

/** What every page of the player's own panels and overlay designs hears about its stream. */
export interface StreamLife {
  connected(on: boolean): void;
  /** Still no stream after a try to reconnect (the app quit, the source was removed). */
  gone(): void;
  /** Any event: the app is alive (it sends a `beat` every second). */
  alive(): void;
}

export interface PanelStreamHandlers extends StreamLife {
  source(raw: unknown): void;
  state(link: string): void;
  values(raw: unknown): void;
  /** The teammates, only for a source with its Teammates switch on. */
  team(raw: unknown): void;
}

export function openPanelStream(url: string, h: PanelStreamHandlers, deps: StreamDeps): { stop(): void } {
  return openEventStream(url, h, deps, {
    hello: (v) => h.source((v as { source?: unknown } | null)?.source),
    config: (v) => h.source(v),
    state: (v) => h.state(String((v as { link?: unknown } | null)?.link ?? 'idle')),
    values: (v) => h.values(v),
    team: (v) => h.team(v),
  });
}

const CLOSED = 2;

/** A page's event stream: `events` by name with their parsed data (null for data that is no JSON), and a `beat`. */
export function openEventStream(url: string, h: StreamLife, deps: StreamDeps, events: Readonly<Record<string, (v: unknown) => void>>): { stop(): void } {
  let src: EventSourceLike | null = null;
  let silence: unknown = null;
  let retry: unknown = null;
  let attempts = 0;
  let stopped = false;
  let live = false;
  const setLive = (on: boolean) => {
    if (live !== on) {
      live = on;
      h.connected(on);
    }
  };
  /** The stream broke; a second time without an event in between, the page gives up its source. */
  const lost = () => {
    if (live) setLive(false);
    else h.gone();
  };
  const arm = () => {
    if (silence !== null) deps.clearTimeout(silence);
    silence = deps.setTimeout(() => {
      lost();
      restart();
    }, SILENCE_MS);
  };
  const restart = () => {
    if (stopped) return;
    src?.close();
    src = null;
    if (silence !== null) deps.clearTimeout(silence);
    silence = null;
    if (retry !== null) return;
    retry = deps.setTimeout(() => {
      retry = null;
      connect();
    }, reconnectDelay(attempts++));
  };
  const parse = (d: string): unknown => {
    try {
      return JSON.parse(d);
    } catch {
      return null;
    }
  };
  const connect = () => {
    if (stopped) return;
    const s = deps.open(url);
    src = s;
    arm();
    const on = (name: string, f: (v: unknown) => void) =>
      s.addEventListener(name, (e) => {
        attempts = 0;
        setLive(true);
        h.alive();
        arm();
        f(parse(e.data));
      });
    for (const [name, f] of Object.entries(events)) on(name, f);
    on('beat', () => {});
    s.onerror = () => {
      lost();
      if (s.readyState === CLOSED) restart();
    };
  };
  connect();
  return {
    stop() {
      stopped = true;
      src?.close();
      if (silence !== null) deps.clearTimeout(silence);
      if (retry !== null) deps.clearTimeout(retry);
    },
  };
}
