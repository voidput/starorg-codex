/**
 * Live telemetry alerts (experimental): the Notifications choice, the rules, the sounds and the
 * recent alerts, shared by Settings > Advanced > Experimental, the Live telemetry screen's Alerts
 * panel and the display window.
 *
 * The backend evaluates the rules only while a stream runs and Notifications is not Off, and
 * sends what fired with the frame (the telemetry store hands it to `take`), each with its sound
 * plan (docs/plans/specs/alert-sounds.md). Alerts are rare, so the recent list is a raw state
 * replaced only when one fires: frames never re-render it. Each alert is a toast (one per rule:
 * a newer one replaces it) in the main window, and its sound goes through one queue
 * (telemetryAlerts.ts), so two never talk at once. A Game.log event's sound (`sound_only`) is
 * a sound only: no toast, no Alerts panel entry.
 *
 * Who plays (soundPlan.ts `soundOwner`): the display window while it is open and "Play sounds in
 * the display window" is on, else the main window; never both. Mute, "critical only" and the
 * volumes act on the sound only: toasts and the panel stay.
 */
import { api, toContractError } from '@/lib/contract/client';
import { telemetryApi, type TelemetryAlert, type TelemetryAlerts, type TelemetryAlertSettings, type TelemetrySoundLibrary, type TelemetrySoundSettings } from '@/lib/contract/telemetry';
import { AlertAudioQueue, mergeRecent } from '@/lib/telemetryAlerts';
import { playbackSteps, planOfAlert, prefsOf, soundOwner, type Silence } from '@/lib/soundPlan';
import { forgetFile, playSteps, setFileLoader, stopAll, unlock } from '@/lib/alertSound';
import { dismiss, toast } from './toast.svelte';

const TOAST_MS = { info: 5000, warn: 8000, critical: 12_000 } as const;

/** Base64 to bytes (the library command's answer). */
function bytesOf(b64: string): ArrayBuffer {
  const bin = atob(b64);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out.buffer;
}

class TelemetryAlertsState {
  view = $state.raw<TelemetryAlerts | null>(null);
  /** Newest first. */
  recent = $state.raw<TelemetryAlert[]>([]);
  busy = $state(false);
  /** The user's own sounds (loaded with the Sounds part of the settings). */
  library = $state.raw<TelemetrySoundLibrary | null>(null);
  /** The last own file that could not play (its severity's tone played instead), for a note. */
  fileProblem = $state<string | null>(null);
  /** Why the last Test played nothing, for a note next to it. */
  testSilence = $state<{ rule: string; why: Silence } | null>(null);
  /** The display window is open (the main window's view of it). */
  displayOpen = $state(false);

  settings = $derived(this.view?.settings ?? null);
  sounds = $derived(this.view?.settings.sounds ?? null);
  /** The quick Mute button's state: sound is on and muted. */
  muted = $derived(!!this.view && this.view.settings.notifications === 'in_app_sound' && this.view.settings.sounds.muted);

  private queue = new AlertAudioQueue();
  private timer: ReturnType<typeof setTimeout> | null = null;
  private toastOf = new Map<string, number>();
  private watching = false;

  constructor() {
    setFileLoader(async (id) => bytesOf((await telemetryApi.soundData(id)).data));
  }

  private takeView(v: TelemetryAlerts): TelemetryAlerts {
    this.view = v;
    this.recent = v.recent;
    if (v.settings.notifications !== 'in_app_sound' || v.settings.sounds.muted) {
      this.queue.clear();
      stopAll();
    }
    return v;
  }

  /**
   * The main window follows whether the display window is open (who plays) and reads the
   * settings again when it gets the focus back (the display window may have muted). Once.
   */
  watch(): void {
    if (this.watching || typeof window === 'undefined') return;
    this.watching = true;
    telemetryApi
      .displayStatus()
      .then((d) => (this.displayOpen = d.open))
      .catch(() => {});
    void api.onTelemetryDisplay((d) => (this.displayOpen = d.open)).catch(() => {});
    window.addEventListener('focus', () => {
      if (this.view) void this.refresh();
    });
  }

  /**
   * The display window: read the settings now and every few seconds (the main window may change
   * them), and let a tap anywhere start audio (browsers need a gesture). Returns the stop.
   */
  followInDisplay(): () => void {
    void this.load();
    const tick = setInterval(() => void this.refresh(), 5000);
    const tap = () => unlock();
    window.addEventListener('pointerdown', tap, { capture: true });
    return () => {
      clearInterval(tick);
      window.removeEventListener('pointerdown', tap, { capture: true });
    };
  }

  async load(): Promise<TelemetryAlerts | null> {
    this.watch();
    try {
      return this.takeView(await telemetryApi.alerts());
    } catch (e) {
      toast('error', 'Could not read the alert settings', toContractError(e).message);
      return null;
    }
  }

  /** Read the view again without a toast on failure (the Now tab's "Holding now" poll). */
  async refresh(): Promise<void> {
    try {
      this.takeView(await telemetryApi.alerts());
    } catch {
      // the next poll tries again; a failure here says nothing new
    }
  }

  /** Save the choice and every override (throws, so the caller can show the reason inline). */
  async save(next: TelemetryAlertSettings): Promise<TelemetryAlerts> {
    this.busy = true;
    // The click that picks sound is the gesture that lets the webview play it.
    if (next.notifications === 'in_app_sound') unlock();
    try {
      return this.takeView(await telemetryApi.configureAlerts(next));
    } catch (e) {
      void this.load();
      throw e;
    } finally {
      this.busy = false;
    }
  }

  /** Save the sounds part only. */
  async saveSounds(next: TelemetrySoundSettings): Promise<TelemetryAlerts | null> {
    const s = this.view?.settings;
    if (!s) return null;
    return this.save({ ...s, sounds: next });
  }

  /** The quick Mute button (Live telemetry page, display window bar); toasts stay. */
  async toggleMute(): Promise<void> {
    const s = this.view?.settings;
    if (!s) return;
    unlock();
    try {
      await this.save({ ...s, sounds: { ...s.sounds, muted: !s.sounds.muted } });
    } catch (e) {
      toast('error', 'Could not change Mute', toContractError(e).message);
    }
  }

  /**
   * A test alert of one rule (or `event:<kind>`): toast and sound as a real one, ignoring the
   * cooldown, through this window's volume, mute and "critical only".
   */
  async test(rule: string): Promise<void> {
    unlock();
    this.testSilence = null;
    try {
      const a = await telemetryApi.testAlert({ rule });
      const sounds = this.view?.settings.sounds;
      if (sounds) {
        const { silence } = playbackSteps(planOfAlert(a), a.severity, prefsOf(sounds));
        if (silence && silence !== 'no-plan') this.testSilence = { rule, why: silence };
      }
      this.deliver([a], false, true);
    } catch (e) {
      toast('error', 'No test alert', toContractError(e).message);
    }
  }

  /** Alerts that came with a frame; `quiet` in the display window (sound only, if it plays). */
  take(fired: readonly TelemetryAlert[], quiet = false): void {
    if (fired.length === 0) return;
    if (!quiet) {
      const listed = fired.filter((a) => !a.sound_only);
      if (listed.length) this.recent = mergeRecent(this.recent, listed, this.view?.recent_max ?? 50);
    }
    this.deliver(fired, quiet, false);
  }

  /** Whether this window plays (one owner; see the file doc). */
  private plays(quiet: boolean): boolean {
    const s = this.view?.settings.sounds;
    if (!s) return !quiet;
    const owner = soundOwner(s.display, quiet ? true : this.displayOpen);
    return owner === (quiet ? 'display' : 'main');
  }

  private deliver(list: readonly TelemetryAlert[], quiet: boolean, test: boolean): void {
    // The backend sends alerts only while notifications are on; a choice just switched off wins.
    if (this.view && this.view.settings.notifications === 'off') return;
    const play = test ? !quiet : this.plays(quiet);
    for (const a of list) {
      if (!quiet && !a.sound_only) {
        const old = this.toastOf.get(a.rule);
        if (old !== undefined) dismiss(old);
        this.toastOf.set(a.rule, toast(a.severity === 'info' ? 'info' : 'warning', a.text, a.severity === 'critical' ? 'Critical alert' : null, undefined, TOAST_MS[a.severity]));
      }
      if (play) this.queue.submit(a, Date.now());
    }
    this.pump();
  }

  private pump(): void {
    if (this.timer) clearTimeout(this.timer);
    this.timer = null;
    const now = Date.now();
    const n = this.queue.next(now);
    const sounds = this.view?.settings.sounds;
    if (n && sounds) {
      const { steps } = playbackSteps(planOfAlert(n.alert), n.alert.severity, prefsOf(sounds));
      if (steps.length) {
        if (n.preempt) stopAll();
        void playSteps(steps, n.alert.severity).then((p) => {
          if (p.fileFailed) this.fileProblem = `An own sound could not play (${p.fileFailed}); its tone played instead.`;
        });
      }
    }
    const at = this.queue.wakeAt(Date.now());
    if (at !== null) this.timer = setTimeout(() => this.pump(), Math.max(50, at - Date.now()));
  }

  // ---- The sound library ----------------------------------------------------------------

  async loadLibrary(): Promise<void> {
    try {
      this.library = await telemetryApi.sounds();
    } catch (e) {
      toast('error', 'Could not read your sounds', toContractError(e).message);
    }
  }

  /** Pick a file (the native dialog) and copy it in; the reason inline when refused. */
  async importSound(): Promise<string | null> {
    try {
      this.library = await telemetryApi.importSound();
      return null;
    } catch (e) {
      const err = toContractError(e);
      return err.code === 'cancelled' ? null : err.message;
    }
  }

  async renameSound(id: string, name: string): Promise<string | null> {
    try {
      this.library = await telemetryApi.renameSound({ id, name });
      return null;
    } catch (e) {
      return toContractError(e).message;
    }
  }

  /** Delete a sound; choices naming it fall back (read again). */
  async deleteSound(id: string): Promise<string | null> {
    try {
      this.library = await telemetryApi.deleteSound(id);
      forgetFile(id);
      await this.refresh();
      return null;
    } catch (e) {
      return toContractError(e).message;
    }
  }

  /** Play one library sound now (the library's play button), at this window's tone volume. */
  async preview(id: string): Promise<void> {
    unlock();
    const s = this.view?.settings.sounds;
    const base = s ? prefsOf(s) : { volume: 100, tone_volume: 100, speech_volume: 100, muted: false, critical_only: false };
    const { steps } = playbackSteps({ tone: null, speech: null, file: id, fallback_tone: 'info' }, 'critical', { ...base, muted: false, critical_only: false });
    stopAll();
    const p = await playSteps(steps);
    this.fileProblem = p.fileFailed ? `This sound could not play here (${p.fileFailed}).` : null;
  }
}

export const telemetryAlerts = new TelemetryAlertsState();
