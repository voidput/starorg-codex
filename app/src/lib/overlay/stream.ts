/**
 * The overlay page's event stream (docs/plans/specs/obs-overlay.md, "Reconnect and invisible
 * while waiting"): a plain `EventSource` on `/o/<id>/events`, not the app's Transport, so no
 * contract client is in the bundle. The page owns reconnection: when the source closes for good
 * (a 503 over the cap, a 404 for a removed custom overlay, a 403) or nothing arrives for 35 s,
 * it opens a new one after 2 s, backing off to 10 s. Read only: it sends nothing but GETs.
 */
import type { AlertData, BarData, Hello, Link, MissionData, OverlayConfig, SessionData } from './types';

/** First wait before a new source; doubles to {@link RECONNECT_MAX_MS}. */
export const RECONNECT_MS = 2000;
export const RECONNECT_MAX_MS = 10_000;
/** Nothing (not even the 15 s `beat`) for this long: the stream is dead. */
export const SILENCE_MS = 35_000;

export interface StreamHandlers {
  hello(h: Hello): void;
  config(c: OverlayConfig): void;
  state(link: Link): void;
  bar(b: BarData): void;
  alert(a: AlertData): void;
  mission(m: MissionData): void;
  session(s: SessionData): void;
  /** Connected (an event arrived on this source) or not. */
  connected(on: boolean): void;
}

/** What the stream needs from the page (tests pass stand-ins). */
export interface StreamDeps {
  open(url: string): EventSourceLike;
  setTimeout(f: () => void, ms: number): unknown;
  clearTimeout(t: unknown): void;
}

export interface EventSourceLike {
  readonly readyState: number;
  onerror: ((e: unknown) => void) | null;
  addEventListener(name: string, f: (e: { data: string }) => void): void;
  close(): void;
}

const CLOSED = 2;
const EVENTS = ['hello', 'config', 'state', 'bar', 'alert', 'mission', 'session', 'beat'] as const;

/** The wait before attempt `n` (0-based): 2 s, 4 s, 8 s, then 10 s. */
export function reconnectDelay(n: number): number {
  return Math.min(RECONNECT_MAX_MS, RECONNECT_MS * 2 ** Math.max(0, n));
}

/** Opens the stream and keeps it open until `stop()`. */
export function openOverlayStream(url: string, h: StreamHandlers, deps: StreamDeps): { stop(): void } {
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
  const arm = () => {
    if (silence !== null) deps.clearTimeout(silence);
    silence = deps.setTimeout(() => restart(), SILENCE_MS);
  };
  const restart = () => {
    if (stopped) return;
    src?.close();
    src = null;
    setLive(false);
    if (silence !== null) deps.clearTimeout(silence);
    silence = null;
    if (retry !== null) return;
    retry = deps.setTimeout(() => {
      retry = null;
      connect();
    }, reconnectDelay(attempts++));
  };
  const on = (name: (typeof EVENTS)[number], data: string) => {
    let v: unknown;
    try {
      v = JSON.parse(data);
    } catch {
      return;
    }
    attempts = 0;
    setLive(true);
    arm();
    switch (name) {
      case 'hello':
        h.hello(v as Hello);
        break;
      case 'config':
        h.config(v as OverlayConfig);
        break;
      case 'state':
        h.state((v as { link: Link }).link);
        break;
      case 'bar':
        h.bar(v as BarData);
        break;
      case 'alert':
        h.alert(v as AlertData);
        break;
      case 'mission':
        h.mission(v as MissionData);
        break;
      case 'session':
        h.session(v as SessionData);
        break;
      case 'beat':
        break;
    }
  };
  const connect = () => {
    if (stopped) return;
    const s = deps.open(url);
    src = s;
    for (const name of EVENTS) s.addEventListener(name, (e) => on(name, e.data));
    s.onerror = () => {
      // The browser retries a dropped connection itself; a refused one (non-200) closes for good.
      setLive(false);
      if (s.readyState === CLOSED) restart();
    };
    arm();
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

/** The browser's own pieces. */
export function browserDeps(): StreamDeps {
  return {
    open: (url) => new EventSource(url) as unknown as EventSourceLike,
    setTimeout: (f, ms) => window.setTimeout(f, ms),
    clearTimeout: (t) => window.clearTimeout(t as number),
  };
}

/**
 * Reload once when the app was updated under an open page (`hello.build` differs from the first
 * one this page saw). Guarded per build in sessionStorage, so a page never reloads twice for the
 * same build.
 */
export function shouldReload(first: string | null, now: string, storage: Pick<Storage, 'getItem' | 'setItem'> | null): boolean {
  if (first === null || first === now) return false;
  const key = 'overlay-reloaded-for';
  try {
    if (storage?.getItem(key) === now) return false;
    storage?.setItem(key, now);
  } catch {
    return false;
  }
  return true;
}
