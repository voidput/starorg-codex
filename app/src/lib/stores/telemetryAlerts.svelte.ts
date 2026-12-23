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
 * Who plays (soundPlan.ts `playsHere`): the display window while it is open and "Play sounds in
 * the display window" is on, else the main window; never both. Both windows read the settings
 * again the moment either changes them (`telemetry-alerts` event from configure, mute and a
 * deleted sound), so the owner and Mute agree across windows at once: no polling. The quick Mute
 * sends the switch alone (`muteAlerts`), so it never writes a window's older copy of the rest.
 * Mute, "critical only" and the volumes act on the sound only: toasts and the panel stay.
 */
import { api, toContractError } from '@/lib/contract/client';
import { windowLabel } from '@/lib/display';
import { telemetryApi, type TelemetryAlert, type TelemetryAlerts, type TelemetryAlertSettings, type TelemetrySoundLibrary, type TelemetrySoundSettings } from '@/lib/contract/telemetry';
import { AlertAudioQueue, mergeRecent } from '@/lib/telemetryAlerts';
import { topFired, type FrameFire } from '@/lib/alertFrame';
import { DEFAULT_PREFS, playbackSteps, planOfAlert, playsHere, prefsOf, type Silence } from '@/lib/soundPlan';
import { sampleLine } from '@/lib/voicePacks';
import { canPlay, forgetFile, onAudioState, playSteps, prepare, setFileLoader, stopAll, unlock } from '@/lib/alertSound';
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
  /** This is the display window. */
  inDisplay = $state(false);
  /** This window's audio runs (browsers start it only after a tap). */
  audioRunning = $state(false);
  /** The most severe alert of the last event that fired one, numbered (the display window's
   *  edge frame, AlertFrame.svelte); sound-only ones and alerts with notifications off are not. */
  fire = $state.raw<FrameFire | null>(null);

  settings = $derived(this.view?.settings ?? null);
  sounds = $derived(this.view?.settings.sounds ?? null);
  /** The quick Mute button's state: sound is on and muted. */
  muted = $derived(!!this.view && this.view.settings.notifications === 'in_app_sound' && this.view.settings.sounds.muted);
  /** The display window plays the sounds but its audio waits for a tap (the bar says so). */
  needsTap = $derived(this.inDisplay && !this.audioRunning && !!this.view && this.view.settings.notifications === 'in_app_sound' && !this.view.settings.sounds.muted && this.view.settings.sounds.display);

  private queue = new AlertAudioQueue();
  private timer: ReturnType<typeof setTimeout> | null = null;
  private toastOf = new Map<string, number>();
  private watching = false;
  private followingAlerts = false;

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

  /** Read the settings again whenever another window's command changed them. Once. */
  private followAlerts(): void {
    if (this.followingAlerts || typeof window === 'undefined') return;
    this.followingAlerts = true;
    const me = windowLabel(window.location.search);
    void api
      .onTelemetryAlerts((e) => {
        if (e.from !== me) void this.refresh();
      })
      .catch(() => {});
  }

  /** The main window follows whether the display window is open (who plays) and the settings. Once. */
  watch(): void {
    if (this.watching || typeof window === 'undefined') return;
    this.watching = true;
    this.followAlerts();
    if (this.inDisplay) return;
    telemetryApi
      .displayStatus()
      .then((d) => (this.displayOpen = d.open))
      .catch(() => {});
    void api.onTelemetryDisplay((d) => (this.displayOpen = d.open)).catch(() => {});
  }

  /**
   * The display window: read the settings now and on every change, follow whether its audio
   * runs, and let a tap anywhere start it (browsers need a gesture). Returns the stop.
   */
  followInDisplay(): () => void {
    this.inDisplay = true;
    void this.load();
    prepare();
    this.audioRunning = canPlay();
    const offAudio = onAudioState((r) => (this.audioRunning = r));
    const tap = () => unlock();
    window.addEventListener('pointerdown', tap, { capture: true });
    return () => {
      offAudio();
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

  /**
   * The quick Mute button (Live telemetry page, display window bar); toasts stay. Sends the switch
   * alone: the backend changes only that, from what is saved now.
   */
  async toggleMute(): Promise<void> {
    const s = this.view?.settings;
    if (!s) return;
    unlock();
    this.busy = true;
    try {
      this.takeView(await telemetryApi.muteAlerts(!s.sounds.muted));
    } catch (e) {
      toast('error', 'Could not change Mute', toContractError(e).message);
    } finally {
      this.busy = false;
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
    const top = this.view?.settings.notifications === 'off' ? null : topFired(fired);
    if (top) this.fire = { ...top, seq: (this.fire?.seq ?? 0) + 1 };
    if (!quiet) {
      const listed = fired.filter((a) => !a.sound_only);
      if (listed.length) this.recent = mergeRecent(this.recent, listed, this.view?.recent_max ?? 50);
    }
    this.deliver(fired, quiet, false);
  }

  /** Whether this window plays (one owner; see the file doc). `quiet`: the display window. */
  private plays(quiet: boolean): boolean {
    return playsHere(this.view?.settings.sounds.display ?? null, quiet, this.displayOpen);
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
    const now = Date.now();
    const n = this.queue.next(now);
    if (n) {
      // Before the settings are read: full volume (the alert carries its plan).
      const sounds = this.view?.settings.sounds;
      const { steps } = playbackSteps(planOfAlert(n.alert), n.alert.severity, sounds ? prefsOf(sounds) : DEFAULT_PREFS);
      if (steps.length) {
        if (n.preempt) stopAll();
        void playSteps(steps, n.alert.severity).then((p) => {
          if (p.fileFailed) this.fileProblem = `An own sound could not play (${p.fileFailed}); its tone played instead.`;
          // The real length (an own file's) holds the next alert back, not the guess.
          this.queue.played(n.alert, now, p.ms, p.voiceEndMs, p.toneInstead);
          this.schedule();
        });
      }
    }
    this.schedule();
  }

  /** Wake `pump` when the queue may start something. */
  private schedule(): void {
    if (this.timer) clearTimeout(this.timer);
    this.timer = null;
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
    const base = s ? prefsOf(s) : DEFAULT_PREFS;
    const { steps } = playbackSteps({ tone: null, speech: null, file: id, fallback_tone: 'info', voice: null }, 'critical', { ...base, muted: false, critical_only: false });
    stopAll();
    const p = await playSteps(steps);
    this.fileProblem = p.fileFailed ? `This sound could not play here (${p.fileFailed}).` : null;
  }

  /**
   * The callout voice's Test: a line pack `voice` really has (its missile stage 3 when it has
   * one), or a sample sentence in this computer's voice, at this window's spoken-callout volume.
   * Returns why nothing played, or null.
   */
  async previewVoice(voice: string): Promise<string | null> {
    unlock();
    const s = this.view?.settings.sounds;
    const base = s ? prefsOf(s) : DEFAULT_PREFS;
    const line = sampleLine(voice);
    const plan = { tone: null, speech: line?.text ?? 'Missile inbound', file: null, fallback_tone: 'critical', voice: line ? { pack: voice, rule: line.rule } : null };
    const { steps, silence } = playbackSteps(plan, 'critical', { ...base, muted: false, critical_only: false });
    if (silence === 'volume') return 'The volume is at 0.';
    stopAll();
    const p = await playSteps(steps);
    if (p.toneInstead) return line ? 'The recorded line could not play here and this computer has no speech voice, so a tone played.' : 'This computer has no speech voice, so a tone played instead.';
    if (line && p.voiceEndMs === null && canPlay()) return 'The recorded line could not play here; this computer\'s voice spoke it.';
    if (!canPlay()) return 'Sound has not started in this window yet: try again.';
    return null;
  }
}

export const telemetryAlerts = new TelemetryAlertsState();
