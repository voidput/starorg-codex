/**
 * Alert sounds on a paired device (LAN view; docs/plans/specs/alert-sounds.md, "Paired
 * devices"; app/src-tauri/src/lan/sounds.rs). Pure, so node tests can run it; the page is
 * RemoteApp.svelte, the controls RemoteDevice.svelte.
 *
 * - **Preferences** are this device's own (`SoundPrefs`, localStorage): on or off (off until the
 *   player turns it on), Mute, Critical only and three volumes. The PC never sees them; they go
 *   with the pairing (`forgetSound`). What an alert plays (its plan) is the PC's choice.
 * - **Own sound files** come from the PC by library id only (`isSoundId`). Anything else a plan
 *   or a voice names (a content pack's sound) is refused here, before a request: packs stay on
 *   the PC and the device speaks or plays the tone instead.
 * - **`AlertGate`**: an alert is taken once and only while it is news. The PC stamps each event's
 *   alerts with its clock (`sent_ms`); `/api/me` gives the difference between the clocks. An alert
 *   that comes late (a phone that slept, a stalled Wi-Fi) is dropped whole: no sound, banner or
 *   edge. The same alert twice plays once, also with this page open in two tabs or reloaded.
 */
import type { TelemetryAlert } from '../contract/telemetry';
import { isMissile } from '../telemetryAlerts.ts';
import type { PlaybackPrefs } from '../soundPlan.ts';

type Store = Pick<Storage, 'getItem' | 'setItem' | 'removeItem'>;

export const SOUND_KEY = 'codex-lan-sound';
export const PLAYED_KEY = 'codex-lan-played';
/** An alert older than this when it arrives is no news; a missile's sooner. */
export const ALERT_OLD_MS = 10_000;
export const MISSILE_OLD_MS = 5_000;
/** How many alerts are remembered as taken. */
export const SEEN_MAX = 32;
/** A `me` round trip longer than this says too little about the PC's clock. */
export const CLOCK_TRIP_MS = 2_000;
/** An own sound that has not come by then plays its tone instead. */
export const SOUND_FETCH_MS = 3_000;

export interface SoundPrefs extends PlaybackPrefs {
  on: boolean;
}

export const SOUND_OFF: Readonly<SoundPrefs> = { on: false, volume: 100, tone_volume: 100, speech_volume: 100, muted: false, critical_only: false };

/** What was stored, each value checked on its own; anything unreadable is the default. */
export function parseSound(text: string | null | undefined): SoundPrefs {
  let v: Record<string, unknown> = {};
  try {
    const p: unknown = JSON.parse(text ?? '');
    if (p && typeof p === 'object') v = p as Record<string, unknown>;
  } catch {
    /* the defaults */
  }
  const pct = (x: unknown) => (typeof x === 'number' && Number.isFinite(x) ? Math.round(Math.min(100, Math.max(0, x))) : 100);
  return {
    on: v.on === true,
    volume: pct(v.volume),
    tone_volume: pct(v.tone_volume),
    speech_volume: pct(v.speech_volume),
    muted: v.muted === true,
    critical_only: v.critical_only === true,
  };
}

export function loadSound(s: Store | null): SoundPrefs {
  try {
    return parseSound(s?.getItem(SOUND_KEY));
  } catch {
    return { ...SOUND_OFF };
  }
}

export function saveSound(s: Store | null, p: SoundPrefs): void {
  try {
    s?.setItem(SOUND_KEY, JSON.stringify(p));
  } catch {
    /* kept while the page is open only */
  }
}

/** The pairing ended: this device's sound choices and what it played go with it. */
export function forgetSound(s: Store | null): void {
  try {
    s?.removeItem(SOUND_KEY);
    s?.removeItem(PLAYED_KEY);
  } catch {
    /* nothing was kept */
  }
}

/** A sound library id (`valid_file_id` in starorg_core::telemetry::sounds). */
export function isSoundId(id: string): boolean {
  return /^[0-9a-f]{16}$/.test(id);
}

/** The PC's clock minus this device's (ms), from a request sent at `sent` and answered at `got`
 *  with the PC's time; null when the answer says no time or took too long to tell. */
export function clockAhead(pcNow: unknown, sent: number, got: number): number | null {
  if (typeof pcNow !== 'number' || !Number.isFinite(pcNow)) return null;
  const trip = got - sent;
  return trip < 0 || trip > CLOCK_TRIP_MS ? null : Math.round(pcNow - (sent + got) / 2);
}

export class AlertGate {
  /** The PC's clock minus this device's; null: not known, so no alert is called old. */
  ahead: number | null = null;
  private seen: string[] = [];
  private readonly storage: Store | null;

  constructor(storage: Store | null) {
    this.storage = storage;
  }

  private old(a: TelemetryAlert, sent: number | null, now: number): boolean {
    if (sent === null || this.ahead === null) return false;
    return now + this.ahead - sent > (isMissile(a.rule) ? MISSILE_OLD_MS : ALERT_OLD_MS);
  }

  /** The alerts of one event that are news to this page. */
  take(fired: readonly TelemetryAlert[], sent: number | null, now: number): TelemetryAlert[] {
    return fired.filter((a) => {
      if (this.old(a, sent, now)) return false;
      if (sent === null) return true;
      const key = `${sent}:${a.rule}`;
      if (this.seen.includes(key)) return false;
      this.seen = [...this.seen, key].slice(-SEEN_MAX);
      return true;
    });
  }

  /** Of those, the ones no page of this browser has played yet; they count as played now. Only
   *  what this page `plays` counts: a muted tab never takes an alert from one that is not. */
  claim(list: readonly TelemetryAlert[], sent: number | null, plays: (a: TelemetryAlert) => boolean = () => true): TelemetryAlert[] {
    const fired = list.filter(plays);
    if (sent === null || !fired.length) return fired;
    try {
      const v: unknown = JSON.parse(this.storage?.getItem(PLAYED_KEY) ?? '[]');
      const played = Array.isArray(v) ? v.filter((x): x is string => typeof x === 'string') : [];
      const mine = fired.filter((a) => !played.includes(`${sent}:${a.rule}`));
      if (mine.length) this.storage?.setItem(PLAYED_KEY, JSON.stringify([...played, ...mine.map((a) => `${sent}:${a.rule}`)].slice(-SEEN_MAX)));
      return mine;
    } catch {
      return fired;
    }
  }
}
