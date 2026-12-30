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
 * Who plays (soundPlan.ts `playsHere`): the display window while it is open, "Play sounds in
 * the display window" is on and its audio runs, else the main window; never both. The display
 * writes whether its audio runs (display.ts `DISPLAY_AUDIO_KEY`) and the main window reads it
 * when an alert comes, so a display that waits for a tap (opened with the game, never focused)
 * hands its sounds to the main window instead of dropping them. With several displays open the
 * lowest one is the display that plays; the others follow which lower ones are open and stay
 * silent, also until they know.
 *
 * Both windows keep their audio running (alertSound.ts `keepAudioAlive`: a tap or key, focus,
 * visibility and device changes) and pump the queue again on focus and visibility, since a
 * hidden or minimised window's timers run late. Both windows read the settings
 * again the moment either changes them (`telemetry-alerts` event from configure, mute and a
 * deleted sound), so the owner and Mute agree across windows at once: no polling. The quick Mute
 * sends the switch alone (`muteAlerts`), so it never writes a window's older copy of the rest.
 * Mute, "critical only" and the volumes act on the sound only: toasts and the panel stay.
 */
import { api, toContractError } from '@/lib/contract/client';
import { DISPLAY_SLOTS, displaySlot, isDisplayWindow, lowestSlot, readDisplayAudio, windowLabel, writeDisplayAudio, type DisplaySlot } from '@/lib/display';
import { telemetryApi, type TelemetryAlert, type TelemetryAlerts, type TelemetryAlertSettings, type TelemetrySoundLibrary, type TelemetrySoundSettings } from '@/lib/contract/telemetry';
import { AlertAudioQueue, mergeRecent, silencedBy } from '@/lib/telemetryAlerts';
import { topFired, type NowFire } from '@/lib/alertFrame';
import { offerSounds, soundModeOf, type SoundMode } from '@/lib/designer/soundMode';
import { DEFAULT_PREFS, playbackSteps, planOfAlert, playsHere, prefsOf, type Silence } from '@/lib/soundPlan';
import { sampleLine } from '@/lib/voicePacks';
import { packsApi } from '@/lib/contract/packs';
import { parsePackFileId } from '@/lib/packSounds';
import { canPlay, ensureRunning, forgetFile, keepAudioAlive, onAudioState, playSteps, prepare, rest, setFileLoader, stopAll, unlock, warmVoices } from '@/lib/alertSound';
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
  /** The displays that are open: all of them in the main window, the lower ones in a display. */
  openDisplays = $state.raw<readonly DisplaySlot[]>([]);
  /** A display is open (the main window's view of it). */
  displayOpen = $derived(this.openDisplays.length > 0);
  /** Which display this is (1 in the main window). */
  private slot: DisplaySlot = typeof window === 'undefined' ? 1 : displaySlot(window.location.search);
  /** In a display: whether the lower ones have been asked yet. */
  private lowerKnown = $state(false);
  /** This display is the lowest open one, the one that plays. */
  private lowest = $derived(this.slot === 1 || (this.lowerKnown && this.openDisplays.length === 0));
  /** This is the display window. */
  inDisplay = $state(false);
  /** This window's audio runs (browsers start it only after a tap). */
  audioRunning = $state(false);
  /** The most severe alert of the last event that fired one, numbered (the display window's
   *  edge frame and its words, AlertFrame.svelte and AlertNow.svelte); sound-only ones and alerts with notifications off are not. */
  fire = $state.raw<NowFire | null>(null);

  settings = $derived(this.view?.settings ?? null);
  sounds = $derived(this.view?.settings.sounds ?? null);
  /** The quick Mute button's state: sound is on and muted. */
  muted = $derived(!!this.view && this.view.settings.notifications === 'in_app_sound' && this.view.settings.sounds.muted);
  /** The display window plays the sounds but its audio waits for a tap (the bar says so). */
  needsTap = $derived(this.inDisplay && this.lowest && !this.audioRunning && !!this.view && this.view.settings.notifications === 'in_app_sound' && !this.view.settings.sounds.muted && this.view.settings.sounds.display);

  private queue = new AlertAudioQueue();
  private timer: ReturnType<typeof setTimeout> | null = null;
  private toastOf = new Map<string, number>();
  private watching = false;
  private followingAlerts = false;

  constructor() {
    // Own library files by id; a content pack's sound (`pack:<pack>:<sound>`, Settings ->
    // Add-ons) by its pack and sound ids, through the same decode, cap and fallback.
    setFileLoader(async (id) => {
      const p = parsePackFileId(id);
      return bytesOf(p ? (await packsApi.soundData(p.pack, p.sound, null)).data : (await telemetryApi.soundData(id)).data);
    });
  }

  /** On, Critical only or Off, as a panel's `sounds` element shows it; null until read. */
  soundMode = $derived<SoundMode | null>(this.view ? soundModeOf(this.view.settings) : null);

  /** Whether this window may play sound (the choice is "In app + sound"). */
  private wantsSound(): boolean {
    return this.view?.settings.notifications === 'in_app_sound';
  }

  /** A stream (or replay) runs: the main window keeps its audio ready only then. */
  private streamActive = false;

  /**
   * The main window: a stream started or stopped. With sound chosen, the audio is made and
   * resumed when it starts (the first alert still awaits it itself); with no stream it rests
   * (suspended once nothing sounds), so the app idle in the tray keeps no audio output open.
   */
  setStreamActive(active: boolean): void {
    if (this.inDisplay || active === this.streamActive) return;
    this.streamActive = active;
    if (active && this.wantsSound()) void ensureRunning();
    else if (!active) rest();
  }

  /** The main window with no stream: back to rest after a Test, a preview or a setting. */
  private idleRest(): void {
    if (!this.inDisplay && !this.streamActive) rest();
  }

  private takeView(v: TelemetryAlerts): TelemetryAlerts {
    this.view = v;
    this.recent = v.recent;
    // Sound is chosen while a stream runs: start the audio now, not when the first alert comes.
    if (v.settings.notifications === 'in_app_sound' && this.streamActive && !this.inDisplay) void ensureRunning();
    // Mute stops everything; Notifications away from sound stops the rules' alerts only: a
    // timer alert has its own switch and ignores that choice (`followTimers`).
    const silenced = silencedBy(v.settings);
    if (silenced === 'all') {
      this.queue.clear();
      stopAll();
    } else if (silenced === 'rules' && this.queue.dropRules(Date.now())) stopAll();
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

  /** Follow which displays are open (who plays; a display needs only the lower ones) and the settings. Once. */
  watch(): void {
    if (this.watching || typeof window === 'undefined') return;
    this.watching = true;
    this.followAlerts();
    // From the address, not `inDisplay`: the bar's mute button asks before DisplayApp has set it.
    const mine = isDisplayWindow(window.location.search) ? DISPLAY_SLOTS.filter((s) => s < this.slot) : DISPLAY_SLOTS;
    if (!mine.length) return;
    // An event is newer than the answer to the first question: it wins.
    const heard = new Set<DisplaySlot>();
    const set = (slot: DisplaySlot, open: boolean) => {
      if (mine.includes(slot)) this.openDisplays = [...this.openDisplays.filter((s) => s !== slot), ...(open ? [slot] : [])];
    };
    void api
      .onTelemetryDisplay((d) => {
        heard.add(d.slot);
        set(d.slot, d.open);
      })
      .catch(() => {});
    void Promise.allSettled(mine.map((s) => telemetryApi.displayStatus(s).then((d) => !heard.has(s) && set(s, d.open)))).then(() => (this.lowerKnown = true));
  }

  /**
   * The main window, at start: warm the speech voices, read the settings, follow the display
   * and keep the audio running while a stream runs with sound chosen (a tap or key, focus,
   * visibility, a device change). No audio context at launch: `setStreamActive` and the first
   * alert make it. Returns the stop.
   */
  followInMain(): () => void {
    this.watch();
    warmVoices();
    void this.refresh();
    this.audioRunning = canPlay();
    const offAudio = onAudioState((r) => (this.audioRunning = r));
    const offAlive = keepAudioAlive({ wants: () => this.wantsSound() && this.streamActive, onWake: () => this.pump() });
    const offTimers = this.followTimers(false);
    return () => {
      offAudio();
      offAlive();
      offTimers();
    };
  }

  /**
   * The hangar and zone timers' alerts (contract/timers.rs): sent to every window as they come due,
   * with no stream and whatever Notifications says, since each timer has its own switch. Same
   * toast, queue and owner as a rule's alert. Returns the stop.
   */
  private followTimers(quiet: boolean): () => void {
    let stop: (() => void) | null = null;
    let gone = false;
    void api
      .onTimerAlerts((fired) => this.takeTimers(fired, quiet))
      .then((off) => (gone ? off() : (stop = off)))
      .catch(() => {});
    return () => {
      gone = true;
      stop?.();
    };
  }

  /** Timer alerts that came due; `quiet` in the display window (sound only, if it plays). */
  takeTimers(fired: readonly TelemetryAlert[], quiet = false): void {
    if (fired.length) this.deliver(fired, quiet, false, true);
  }

  /**
   * The display window: read the settings now and on every change, follow whether its audio
   * runs and tell the main window (`DISPLAY_AUDIO_KEY`), and let a tap anywhere start it
   * (browsers need a gesture). Returns the stop.
   */
  followInDisplay(): () => void {
    this.inDisplay = true;
    void this.load();
    prepare();
    let store: Storage | null = null;
    try {
      store = localStorage;
    } catch {
      /* storage blocked: the main window plays the sounds */
    }
    let told: boolean | null = null;
    const tell = (r: boolean) => {
      this.audioRunning = r;
      if (r === told) return;
      told = r;
      writeDisplayAudio(store, r, this.slot);
    };
    tell(canPlay());
    const offAudio = onAudioState(tell);
    const offAlive = keepAudioAlive({ onWake: () => this.pump() });
    const offTimers = this.followTimers(true);
    // Closing: the main window plays until a display says otherwise.
    const closing = () => writeDisplayAudio(store, false, this.slot);
    window.addEventListener('pagehide', closing);
    return () => {
      offAudio();
      offAlive();
      offTimers();
      window.removeEventListener('pagehide', closing);
      closing();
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
      this.idleRest();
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
    await this.quick('Could not change Mute', () => telemetryApi.muteAlerts(!s.sounds.muted));
  }

  /** A panel's On / Critical only / Off. Off is Mute: toasts stay, and what was chosen is kept. */
  async setSoundMode(m: SoundMode): Promise<void> {
    if (this.busy || !this.view) return;
    await this.quick('Could not change the alert sounds', () => (m === 'off' ? telemetryApi.muteAlerts(true) : telemetryApi.soundOn(m === 'critical')));
  }

  private async quick(failed: string, send: () => Promise<TelemetryAlerts>): Promise<void> {
    unlock();
    this.busy = true;
    try {
      this.takeView(await send());
    } catch (e) {
      toast('error', failed, toContractError(e).message);
    } finally {
      this.busy = false;
      this.idleRest();
    }
  }

  /**
   * A test alert of one rule (or `event:<kind>`): toast and sound as a real one, ignoring the
   * cooldown, through this window's volume, mute and "critical only".
   */
  async test(rule: string, timer = false): Promise<void> {
    unlock();
    this.testSilence = null;
    try {
      const a = await telemetryApi.testAlert({ rule });
      const sounds = this.view?.settings.sounds;
      if (sounds && a.pc_sound !== false) {
        const { silence } = playbackSteps(planOfAlert(a), a.severity, prefsOf(sounds));
        if (silence && silence !== 'no-plan') this.testSilence = { rule, why: silence };
      }
      this.deliver([a], false, true, timer);
    } catch (e) {
      toast('error', 'No test alert', toContractError(e).message);
    }
  }

  /** Alerts that came with a frame; `quiet` in the display window (sound only, if it plays). */
  take(fired: readonly TelemetryAlert[], quiet = false): void {
    if (fired.length === 0) return;
    const top = this.view?.settings.notifications === 'off' ? null : topFired(fired);
    if (top) this.fire = { ...top, seq: (this.fire?.seq ?? 0) + 1, at: Date.now() };
    if (!quiet) {
      const listed = fired.filter((a) => !a.sound_only);
      if (listed.length) this.recent = mergeRecent(this.recent, listed, this.view?.recent_max ?? 50);
    }
    this.deliver(fired, quiet, false);
  }

  /** Whether this window plays (one owner; see the file doc). `quiet`: the display window. */
  private plays(quiet: boolean): boolean {
    const displayAudio = quiet ? this.audioRunning : readDisplayAudio(typeof localStorage === 'undefined' ? null : localStorage, lowestSlot(this.openDisplays) ?? 1);
    return playsHere(this.view?.settings.sounds.display ?? null, quiet, this.displayOpen, displayAudio, this.lowest);
  }

  /** `timer`: a hangar or zone timer's alert, behind its own switch, not Notifications. */
  private deliver(list: readonly TelemetryAlert[], quiet: boolean, test: boolean, timer = false): void {
    // The backend sends alerts only while notifications are on; a choice just switched off wins.
    if (!timer && this.view && this.view.settings.notifications === 'off') return;
    const play = test ? !quiet : this.plays(quiet);
    // The display owns the sound but its audio does not run (the main window plays this one):
    // try to start it, so the next alert is its own again.
    if (quiet && !play && !test && this.lowest && this.view?.settings.sounds.display && !this.audioRunning) void ensureRunning();
    for (const a of list) {
      if (!quiet && !a.sound_only) {
        const old = this.toastOf.get(a.rule);
        if (old !== undefined) dismiss(old);
        this.toastOf.set(a.rule, toast(a.severity === 'info' ? 'info' : 'warning', a.text, a.severity === 'critical' ? 'Critical alert' : null, undefined, TOAST_MS[a.severity]));
      }
      // `pc_sound` false: the plan is for a paired device with its own sound on.
      if (play && a.pc_sound !== false) this.queue.submit(a, Date.now(), timer);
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
          this.queue.played(n.alert, now, p.ms, p.voiceEndMs, p.toneInstead, p.waitMs);
          this.schedule();
          this.idleRest();
        });
      }
    }
    this.schedule();
  }

  /** Wake `pump` when the queue may start something (focus and visibility wake it too: timers run late in a hidden window). */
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
    await ensureRunning();
    const s = this.view?.settings.sounds;
    const base = s ? prefsOf(s) : DEFAULT_PREFS;
    const { steps } = playbackSteps({ tone: null, speech: null, file: id, fallback_tone: 'info', voice: null }, 'critical', { ...base, muted: false, critical_only: false });
    stopAll();
    const p = await playSteps(steps);
    this.fileProblem = p.fileFailed ? `This sound could not play here (${p.fileFailed}).` : null;
    this.idleRest();
  }

  /**
   * The callout voice's Test: a line pack `voice` really has (its missile stage 3 when it has
   * one), or a sample sentence in this computer's voice, at this window's spoken-callout volume.
   * Returns why nothing played, or null.
   */
  /** `rule`: a line of a voice pack added in Settings -> Add-ons (bundled packs pick their own sample). */
  async previewVoice(voice: string, rule?: string | null): Promise<string | null> {
    unlock();
    // The click's resume finishes before the line plays (the first click after launch used to miss it).
    await ensureRunning();
    const s = this.view?.settings.sounds;
    const base = s ? prefsOf(s) : DEFAULT_PREFS;
    const line = rule ? { rule, text: 'Voice test' } : sampleLine(voice);
    const plan = { tone: null, speech: line?.text ?? 'Missile inbound', file: null, fallback_tone: 'critical', voice: line ? { pack: voice, rule: line.rule } : null };
    const { steps, silence } = playbackSteps(plan, 'critical', { ...base, muted: false, critical_only: false });
    if (silence === 'volume') return 'The volume is at 0.';
    stopAll();
    const p = await playSteps(steps);
    const running = canPlay();
    this.idleRest();
    if (p.toneInstead) return line ? 'The recorded line could not play here and this computer has no speech voice, so a tone played.' : 'This computer has no speech voice, so a tone played instead.';
    if (line && p.voiceEndMs === null && running) return 'The recorded line could not play here; this computer\'s voice spoke it.';
    if (!running) return 'Sound has not started in this window yet: try again.';
    return null;
  }
}

export const telemetryAlerts = new TelemetryAlertsState();

// A cockpit's Alert sounds element, in every window that has these settings.
offerSounds({
  get mode() {
    return telemetryAlerts.soundMode;
  },
  get busy() {
    return telemetryAlerts.busy;
  },
  set: (m) => void telemetryAlerts.setSoundMode(m),
  load: () => {
    if (!telemetryAlerts.view) void telemetryAlerts.load();
  },
});
