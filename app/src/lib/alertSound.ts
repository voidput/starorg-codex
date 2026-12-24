/**
 * Alert sounds, playback in the webview (live telemetry, experimental; docs/plans/specs/alert-sounds.md).
 * Plays the steps `soundPlan.ts` resolved: built-in tones made with WebAudio oscillators
 * (alertTones.ts: no file, nothing comes from the game), the user's own sound files, recorded
 * callouts of a voice pack bundled with the app (`app/src/assets/voice/`, local files served by
 * the app itself; nothing is fetched from the internet), and speech through the Web Speech API
 * with this computer's own voices only (`localService`): a voice that would send the text to an
 * online service is never used, and with no local voice nothing is spoken (docs/privacy.md). A
 * voice pack line that cannot load or decode is spoken by this computer's voice instead; when
 * that cannot speak either and the alert has no tone or file of its own, the step's fallback
 * tone plays (an alert is never silent for want of a voice).
 *
 * - **No Tauri here.** Own files come through an injected loader (`setFileLoader`): the app's
 *   reads the library by id through one narrow command; a paired device's would fetch it from
 *   the PC. A decoded file is kept (a few, least recently used out) so a repeat plays at once.
 * - **Limiter.** Everything goes through one compressor before the speakers, so a loud own
 *   file or two sounds at once never clip. The queue (telemetryAlerts.ts) already plays one
 *   alert at a time and lets a critical one cut in (`stopAll`).
 * - **`stopAll` stops everything**: every tone and file still sounding (not only the newest), a
 *   file still loading or decoding (it never starts), and a callout waiting for its tone or file
 *   to end (never spoken). Mute and a critical alert cutting in rely on that.
 * - **Own files and pack lines never run past the cap** (`MAX_FILE_MS`, the library's 10 s): a decoded sound
 *   longer than that is refused (its tone plays instead, with a note), and every file is
 *   stopped at the cap anyway. The library reads the length from the file's headers at import;
 *   the decoded length here is the one that binds.
 * - **Keeping the audio running.** Browsers may start a context suspended (no gesture yet),
 *   and the OS can suspend or interrupt it later (a headset switched, the window minimised).
 *   Every play first awaits `ensureRunning` (a resume, at most `RESUME_WAIT_MS`), and
 *   `keepAudioAlive` resumes it again on a tap or key, on window focus, on a visibility change
 *   and whenever the context itself leaves `running`. An audio device change makes a fresh
 *   context once nothing plays (`refreshContext`); it is kept only when it runs, so a phone that
 *   needs a tap never loses the context it has. The app's windows also get WebView2's
 *   `--autoplay-policy=no-user-gesture-required` (display.rs `WEBVIEW_BROWSER_ARGS`).
 *   A context left `running` on its own is resumed a few times a second at most
 *   (`AUTO_RESUME_MAX`), so a platform that suspends it again at once cannot loop. `rest`
 *   suspends it once nothing sounds (the main window with no stream, idle in the tray) and
 *   keeps the keep-alive from waking it until the next play or preview.
 * - **Speech quirks.** Each utterance stays referenced until it ends (Chromium can drop one that
 *   is collected while queued, and its words are never spoken), and an engine still
 *   `speaking` long after everything asked of it should be over is cancelled before the next
 *   words (`SPEECH_STUCK_MS`), so one stuck utterance never silences the rest of a session.
 *   Words asked for in the same task as a `cancel` (a cut-in, Mute, that reset) go to the
 *   engine one task later: Chromium can drop a `speak` that follows `cancel` at once.
 * - **Entry points.** `playSteps` is what plays an alert (the queue, Test, previews): it awaits
 *   `ensureRunning` first. `playTone`, `playFile` and `playVoice` play one piece on the context
 *   as it is and do not resume it; call `ensureRunning` (or `unlock` from a click) before them.
 */
import { noteFreqs, toneMs, tonePattern, type TonePattern } from './alertTones.ts';
import { FILE_GAIN, TONE_GAIN, VOICE_GAIN, type SoundStep } from './soundPlan.ts';

export type { TonePattern };

/** The longest own sound that plays, ms (the library's cap, `sound_library::MAX_DURATION_MS`). */
export const MAX_FILE_MS = 10_000;
/** What a decoder may add to a file's own length (padding, resampling), ms. */
const DECODE_SLACK_MS = 500;
/** How long a play waits for a suspended context to start, ms (then it goes on without it). */
export const RESUME_WAIT_MS = 300;
/** A voice pack line that has not loaded and decoded by then is spoken by this computer's voice, ms. */
export const VOICE_LOAD_MS = 3000;
/** Speech still going this long after all words asked of it should be over is stuck, ms. */
export const SPEECH_STUCK_MS = 10_000;
/** Words held for their tone whose timer fires this late (a hidden window's throttled timer) are dropped, ms. */
export const SPEECH_LATE_MS = 10_000;
/** At most this many automatic resumes (a `statechange` away from running) per `AUTO_RESUME_WINDOW_MS`. */
export const AUTO_RESUME_MAX = 3;
export const AUTO_RESUME_WINDOW_MS = 1000;
/** `devicechange` comes in bursts (one per endpoint): one swap after it settles, ms. */
export const DEVICE_SETTLE_MS = 250;
/** A voice line that failed or took too long is not waited for again for this long, ms. */
export const VOICE_RETRY_MS = 60_000;

let ctx: AudioContext | null = null;
let bus: AudioNode | null = null;
/** Every tone and file still sounding. */
const live = new Set<{ stop: () => void }>();
/** Callouts waiting for their tone or file to end. */
const speechTimers = new Set<ReturnType<typeof setTimeout>>();
/** Bumped by `stopAll`: a file that was loading when it changed never starts. */
let generation = 0;
const stateListeners = new Set<(running: boolean) => void>();
/** The audio output device changed: make a fresh context once nothing plays. */
let stale = false;
let refreshing: Promise<void> | null = null;
let deviceTimer: ReturnType<typeof setTimeout> | null = null;
/** `rest` asked for quiet: suspended once nothing sounds, and nothing but a play wakes it. */
let resting = false;
/** When the automatic resumes of the current window happened (`Date.now()`). */
let autoResumes: number[] = [];

function AC(): typeof AudioContext | undefined {
  return (globalThis as { AudioContext?: typeof AudioContext }).AudioContext;
}

function notify(): void {
  const running = ctx?.state === 'running';
  for (const l of stateListeners) l(running);
}

/** Follow a context: tell the listeners, and resume it whenever it leaves `running` on its own. */
function attach(c: AudioContext): void {
  c.addEventListener?.('statechange', () => {
    if (c !== ctx) return;
    notify();
    // The OS suspended or interrupted it (a device switch, a call): try again at once, a few
    // times a second at most; past that a tap, focus or the next play tries again.
    if (c.state === 'running' || c.state === 'closed' || resting) return;
    const now = Date.now();
    autoResumes = autoResumes.filter((t) => now - t < AUTO_RESUME_WINDOW_MS);
    if (autoResumes.length >= AUTO_RESUME_MAX) return;
    autoResumes.push(now);
    void resumeWithin(c, 0);
  });
}

function audio(): AudioContext | null {
  if (ctx && ctx.state !== 'closed') return ctx;
  const Ctor = AC();
  if (!Ctor) return null;
  try {
    ctx = new Ctor();
    bus = null;
    attach(ctx);
  } catch {
    ctx = null;
  }
  return ctx;
}

/** Ask `c` to resume; settles when it did (or failed), or after `ms` at most. */
function resumeWithin(c: AudioContext, ms: number): Promise<void> {
  return new Promise<void>((done) => {
    const t = ms > 0 ? setTimeout(done, ms) : null;
    let p: Promise<void> | undefined;
    try {
      p = c.resume();
    } catch {
      p = undefined;
    }
    void Promise.resolve(p)
      .catch(() => {})
      .then(() => {
        if (t !== null) clearTimeout(t);
        done();
      });
  });
}

/**
 * Make sure the audio runs before something plays: resume a context in any state but `running`
 * (suspended before a gesture, `interrupted` by the OS), make a new one for a closed one, and
 * swap in a fresh one after a device change when nothing plays. Waits at most `waitMs` for the
 * resume; true when the audio runs now.
 */
export async function ensureRunning(waitMs = RESUME_WAIT_MS): Promise<boolean> {
  resting = false;
  const c = audio();
  if (!c) return false;
  const until = Date.now() + waitMs;
  // Called from a click: resume() runs before the first await, inside the gesture.
  if (c.state !== 'running') await resumeWithin(c, waitMs);
  // A device change still waiting: the fresh context, in what is left of the wait.
  const left = until - Date.now();
  if (stale && live.size === 0 && left > 0) await refreshContext(left);
  return ctx?.state === 'running';
}

/**
 * Quiet: suspend the context once nothing sounds (a clip playing finishes first), so a window
 * with no stream keeps no audio output open. The next `ensureRunning` (a play, a preview, a
 * click on Test) resumes it; the keep-alive does not.
 */
export function rest(): void {
  resting = true;
  if (live.size === 0) suspendIfResting();
}

function suspendIfResting(): void {
  const c = ctx;
  if (!resting || !c || c.state !== 'running') return;
  void Promise.resolve(c.suspend?.()).catch(() => {});
}

/**
 * The audio device changed (a headset plugged in or out): a context made before can keep
 * playing to the device that is gone, or stop. A fresh context replaces it once nothing sounds (a clip playing finishes
 * first), and only when the fresh one runs or the old one did not: a phone page that needs a tap
 * keeps the context it has rather than one that waits for another tap.
 */
export function deviceChanged(): void {
  if (!ctx) return;
  stale = true;
  if (deviceTimer) return;
  deviceTimer = setTimeout(() => {
    deviceTimer = null;
    if (stale && live.size === 0) void refreshContext();
  }, DEVICE_SETTLE_MS);
}

function refreshContext(waitMs = RESUME_WAIT_MS): Promise<void> {
  if (refreshing) return refreshing;
  refreshing = (async () => {
    stale = false;
    const old = ctx;
    const Ctor = AC();
    if (!old || !Ctor) return;
    let fresh: AudioContext;
    try {
      fresh = new Ctor();
    } catch {
      return;
    }
    await resumeWithin(fresh, waitMs);
    const keepOld = (fresh.state !== 'running' && old.state === 'running') || ctx !== old || live.size > 0;
    if (keepOld) {
      // Something started meanwhile and a fresh one would run: try again once it is over.
      if (ctx === old && live.size > 0 && fresh.state === 'running') stale = true;
      void Promise.resolve(fresh.close?.()).catch(() => {});
      return;
    }
    ctx = fresh;
    bus = null;
    attach(fresh);
    void Promise.resolve(old.close?.()).catch(() => {});
    notify();
    if (resting) suspendIfResting();
  })().finally(() => {
    refreshing = null;
  });
  return refreshing;
}

/** Make the audio context now (it stays suspended until a gesture), so its state can be shown; warm the speech voices. */
export function prepare(): void {
  audio();
  warmVoices();
}

/** Follow whether sound can play (the context runs); returns the stop. */
export function onAudioState(cb: (running: boolean) => void): () => void {
  stateListeners.add(cb);
  return () => stateListeners.delete(cb);
}

function track(h: { stop: () => void }, ended: Pick<AudioScheduledSourceNode, 'addEventListener'>): void {
  live.add(h);
  ended.addEventListener('ended', () => {
    live.delete(h);
    if (live.size > 0) return;
    // A device change waited for this clip: the fresh context now; or quiet was asked for.
    if (stale) void refreshContext();
    else suspendIfResting();
  });
}

/** The limiter every sound goes through (created once). */
function out(c: AudioContext): AudioNode {
  if (bus) return bus;
  try {
    const comp = c.createDynamicsCompressor();
    comp.threshold.value = -6;
    comp.knee.value = 0;
    comp.ratio.value = 20;
    comp.attack.value = 0.003;
    comp.release.value = 0.1;
    comp.connect(c.destination);
    bus = comp;
  } catch {
    bus = c.destination;
  }
  return bus;
}

/** Call from a click or key: lets later alerts make a sound (resumes the context in any state but running). */
export function unlock(): void {
  warmVoices();
  void ensureRunning();
}

/** What `keepAudioAlive` needs from its page. */
export interface KeepAlive {
  /** Whether this page plays sound now (a gesture makes the context only then); default yes. */
  wants?: () => boolean;
  /** Called on focus and visibility changes: a queue whose timer a hidden window held back runs now. */
  onWake?: () => void;
}

/**
 * Keep this page's audio running: a tap or key resumes it (and makes it, while `wants`), and
 * so do window focus, a visibility change and an audio device change (a fresh context, see
 * `deviceChanged`). Returns the stop.
 */
export function keepAudioAlive(o: KeepAlive = {}): () => void {
  const w = (globalThis as { window?: Window }).window;
  if (!w?.addEventListener) return () => {};
  const d = (globalThis as { document?: Document }).document;
  const wants = o.wants ?? (() => true);
  const gesture = () => {
    if (wants() || (ctx && !resting)) unlock();
  };
  const wake = () => {
    if (wants() || (ctx && !resting)) void ensureRunning();
    o.onWake?.();
  };
  const devices = (globalThis as { navigator?: Navigator }).navigator?.mediaDevices;
  const cap = { capture: true } as const;
  w.addEventListener('pointerdown', gesture, cap);
  w.addEventListener('keydown', gesture, cap);
  w.addEventListener('focus', wake);
  d?.addEventListener?.('visibilitychange', wake);
  devices?.addEventListener?.('devicechange', deviceChanged);
  return () => {
    w.removeEventListener('pointerdown', gesture, cap);
    w.removeEventListener('keydown', gesture, cap);
    w.removeEventListener('focus', wake);
    d?.removeEventListener?.('visibilitychange', wake);
    devices?.removeEventListener?.('devicechange', deviceChanged);
  };
}

/** Whether a tone can play right now (the context exists and runs). */
export function canPlay(): boolean {
  return ctx?.state === 'running';
}

/** Stop everything: tones and files sounding or loading, callouts waiting or speaking. */
export function stopAll(): void {
  generation++;
  for (const h of [...live]) h.stop();
  live.clear();
  for (const t of speechTimers) clearTimeout(t);
  speechTimers.clear();
  const synth = globalThis.speechSynthesis;
  if (synth) cancelSpeech(synth);
  speechEndsBy = -Infinity;
}

/** Something that ends: a tone's last oscillator, a file's source. */
type Endable = Pick<AudioScheduledSourceNode, 'addEventListener'>;
/** The source of the step that just started (playSteps waits for its `ended` to speak). */
interface Started {
  ms: number;
  end: Endable | null;
}

/** Play a pattern at peak `gain`; returns how long it lasts (ms), 0 when nothing could play. */
export function playTone(p: TonePattern, gain = TONE_GAIN): number {
  return startTone(p, gain).ms;
}

function startTone(p: TonePattern, gain: number): Started {
  const c = audio();
  if (!c || c.state !== 'running' || gain <= 0) return { ms: 0, end: null };
  const t0 = c.currentTime + 0.02;
  const nodes: OscillatorNode[] = [];
  const g = c.createGain();
  g.gain.value = 0;
  g.connect(out(c));
  const freqs = noteFreqs(p);
  for (let i = 0; i < p.beeps; i++) {
    const start = t0 + (i * (p.beepMs + p.gapMs)) / 1000;
    const end = start + p.beepMs / 1000;
    const o = c.createOscillator();
    o.type = p.wave;
    o.frequency.setValueAtTime(freqs[i]!, start);
    if (p.sweepTo) o.frequency.linearRampToValueAtTime(p.sweepTo, end);
    o.connect(g);
    // Short ramps: no click at either end.
    g.gain.setValueAtTime(0, start);
    g.gain.linearRampToValueAtTime(gain, start + 0.01);
    g.gain.setValueAtTime(gain, Math.max(start + 0.01, end - 0.02));
    g.gain.linearRampToValueAtTime(0, end);
    o.start(start);
    o.stop(end);
    nodes.push(o);
  }
  const h = {
    stop: () => {
      for (const o of nodes) {
        try {
          o.stop();
        } catch {
          /* already stopped */
        }
      }
      g.disconnect();
      live.delete(h);
    },
  };
  // The last beep's end is the tone's.
  const last = nodes[nodes.length - 1];
  if (last) track(h, last);
  return { ms: toneMs(p), end: last ?? null };
}

// ---- Own sound files ------------------------------------------------------------------------

/** Reads a library sound's bytes by id: the app's command, or a paired device's fetch. */
export type FileLoader = (id: string) => Promise<ArrayBuffer>;

let loader: FileLoader | null = null;
const decoded = new Map<string, AudioBuffer>();
const DECODED_MAX = 8;

/** Set where own files come from (none: a file plays its fallback tone). */
export function setFileLoader(l: FileLoader | null): void {
  loader = l;
  decoded.clear();
}

/** Forget a decoded file (deleted from the library). */
export function forgetFile(id: string): void {
  decoded.delete(id);
}

async function decode(c: AudioContext, id: string, load: FileLoader | null = loader): Promise<AudioBuffer> {
  const hit = decoded.get(id);
  if (hit) {
    decoded.delete(id);
    decoded.set(id, hit);
    return hit;
  }
  if (!load) throw new Error('no sound loader');
  const bytes = await load(id);
  // decodeAudioData detaches the buffer: give it a copy.
  const buf = await c.decodeAudioData(bytes.slice(0));
  // The decoded length binds, whatever the file's headers said at import.
  if (buf.duration * 1000 > MAX_FILE_MS + DECODE_SLACK_MS) throw new Error(`longer than ${MAX_FILE_MS / 1000} s`);
  decoded.set(id, buf);
  while (decoded.size > DECODED_MAX) decoded.delete(decoded.keys().next().value!);
  return buf;
}

/**
 * Play library file `id` at `gain`; resolves to how long it plays (ms, at most `MAX_FILE_MS`),
 * 0 when `stopAll` ran while it loaded (it never starts); rejects when it cannot play.
 */
export async function playFile(id: string, gain: number): Promise<number> {
  return (await startFile(id, gain)).ms;
}

/**
 * Play a content pack's sound (`key`: `pack:<pack>:<alert>`, bytes from `load`), decoded,
 * capped and stopped exactly like an own file (Settings -> Add-ons, a pack's Play button).
 */
export async function playPackSound(key: string, load: FileLoader, gain: number): Promise<number> {
  return (await startFile(key, gain, load)).ms;
}

async function startFile(id: string, gain: number, load: FileLoader | null = loader): Promise<Started> {
  const first = audio();
  if (!first || first.state !== 'running') return { ms: 0, end: null };
  const gen = generation;
  const buf = await decode(first, id, load);
  if (gen !== generation) return { ms: 0, end: null };
  // A fresh context may have replaced the one it decoded with (a device change): play on that.
  const c = audio() ?? first;
  const src = c.createBufferSource();
  src.buffer = buf;
  const g = c.createGain();
  g.gain.value = gain;
  src.connect(g);
  g.connect(out(c));
  const ms = Math.min(MAX_FILE_MS, Math.round(buf.duration * 1000));
  src.start();
  // Never past the cap, whatever was decoded.
  src.stop(c.currentTime + ms / 1000);
  const h = {
    stop: () => {
      try {
        src.stop();
      } catch {
        /* already stopped */
      }
      g.disconnect();
      live.delete(h);
    },
  };
  track(h, src);
  return { ms, end: src };
}

// ---- Voice pack lines ------------------------------------------------------------------------

/** Where a voice pack's line is served (the bundled file's URL), or null when this build has none. */
export type VoiceUrl = (pack: string, rule: string) => string | null;

let voiceUrl: VoiceUrl | null = null;

/** Set where voice pack lines come from (voiceAssets.ts sets the bundled files). */
export function setVoiceUrl(f: VoiceUrl | null): void {
  voiceUrl = f;
}

/** The bundled file's URL of a voice pack line, or null (Export a pack reads its bytes). */
export function voiceUrlFor(pack: string, rule: string): string | null {
  return voiceUrl?.(pack, rule) ?? null;
}

/**
 * Play pack line `pack`/`rule` at `gain`, not before `notBefore` (a `performance.now()` time;
 * loading counts toward the wait); resolves to the ms it plays (at most `MAX_FILE_MS`), 0 only
 * when `stopAll` ran while it loaded; rejects when there is no such file, no running audio or it
 * cannot play (the caller speaks the words instead). Decoded lines share the own files' cache.
 */
export async function playVoice(pack: string, rule: string, gain: number, notBefore = 0): Promise<number> {
  return (await startVoice(pack, rule, gain, notBefore)).ms;
}

/** Pack lines loading (one fetch per line, however many alerts wait for it). */
const voiceLoads = new Map<string, Promise<AudioBuffer>>();
/** Pack lines that failed or were too slow lately (when): the next alert speaks at once. */
const voiceFailed = new Map<string, number>();

/**
 * Fetch and decode a pack line, waiting at most `VOICE_LOAD_MS` (a hang never plays late). A
 * slow load is not cut off: it finishes and is kept, so a later alert plays it at once; until
 * then (or `VOICE_RETRY_MS` after a failure) alerts of that line go straight to the voice of
 * this computer instead of waiting again.
 */
function loadVoice(c: AudioContext, url: string, key: string): Promise<AudioBuffer> {
  const failedAt = voiceFailed.get(key);
  if (failedAt !== undefined && Date.now() - failedAt < VOICE_RETRY_MS) return Promise.reject(new Error('voice line failed lately'));
  if (voiceLoads.has(key)) return Promise.reject(new Error('voice line still loading'));
  const load = (async () => {
    const res = await fetch(url);
    if (!res.ok) throw new Error(`voice line ${res.status}`);
    const buf = await c.decodeAudioData(await res.arrayBuffer());
    if (buf.duration * 1000 > MAX_FILE_MS + DECODE_SLACK_MS) throw new Error(`longer than ${MAX_FILE_MS / 1000} s`);
    // Kept even when it came too late for this alert: the next one plays it at once.
    decoded.set(key, buf);
    while (decoded.size > DECODED_MAX) decoded.delete(decoded.keys().next().value!);
    voiceFailed.delete(key);
    return buf;
  })();
  voiceLoads.set(key, load);
  load.then(
    () => voiceLoads.delete(key),
    () => {
      voiceLoads.delete(key);
      voiceFailed.set(key, Date.now());
    },
  );
  return new Promise<AudioBuffer>((resolve, reject) => {
    const t = setTimeout(() => reject(new Error('voice line took too long')), VOICE_LOAD_MS);
    load.then(
      (b) => {
        clearTimeout(t);
        resolve(b);
      },
      (e) => {
        clearTimeout(t);
        reject(e);
      },
    );
  });
}

async function startVoice(pack: string, rule: string, gain: number, notBefore: number): Promise<Started> {
  const first = audio();
  if (!first || first.state !== 'running') throw new Error('audio is not running');
  const url = voiceUrl?.(pack, rule);
  const gen = generation;
  let buf: AudioBuffer;
  if (!url) {
    // A voice pack added in Settings -> Add-ons: its line through the file loader, as a pack
    // sound (the PC's windows only; elsewhere there is no loader and the words are spoken).
    // Only where the bundled lines are known (`voiceUrl` set) and this pack is not one of them.
    if (!voiceUrl || !loader || !/^[a-z0-9._-]{1,64}$/.test(pack) || !/^[a-z0-9_]{1,48}$/.test(rule)) throw new Error('no such voice line');
    buf = await decode(first, `pack:${pack}:${rule}`);
  } else {
    const key = `voice:${pack}/${rule}`;
    const hit = decoded.get(key);
    if (hit) {
      decoded.delete(key);
      decoded.set(key, hit);
      buf = hit;
    } else {
      buf = await loadVoice(first, url, key);
    }
  }
  if (gen !== generation) return { ms: 0, end: null };
  const c = audio() ?? first;
  const src = c.createBufferSource();
  src.buffer = buf;
  const g = c.createGain();
  g.gain.value = gain;
  src.connect(g);
  g.connect(out(c));
  const ms = Math.min(MAX_FILE_MS, Math.round(buf.duration * 1000));
  const t0 = c.currentTime + Math.max(0, notBefore - performance.now()) / 1000;
  src.start(t0);
  src.stop(t0 + ms / 1000);
  const h = {
    stop: () => {
      try {
        src.stop();
      } catch {
        /* already stopped */
      }
      g.disconnect();
      live.delete(h);
    },
  };
  track(h, src);
  return { ms, end: src };
}

// ---- Speech ---------------------------------------------------------------------------------

/** The last non-empty voice list seen (Chromium and WebView2 often list none until `voiceschanged`). */
let knownVoices: SpeechSynthesisVoice[] = [];
let warming = false;

function readVoices(): SpeechSynthesisVoice[] {
  try {
    const v = globalThis.speechSynthesis?.getVoices() ?? [];
    if (v.length) knownVoices = v;
  } catch {
    /* no speech here */
  }
  return knownVoices;
}

/**
 * Ask for this computer's voices early and keep the list current (`voiceschanged`), so the
 * first spoken alert of a session finds a voice that loads late instead of playing the stand-in
 * tone. Safe to call often (one listener). `prepare`, `unlock` and the LAN view page call it.
 */
export function warmVoices(): void {
  // Listening already with a list in hand: `voiceschanged` keeps it current, no read per click.
  if (warming && knownVoices.length) return;
  readVoices();
  if (warming) return;
  const synth = globalThis.speechSynthesis;
  if (!synth?.addEventListener) return;
  warming = true;
  // The browser says the list changed: take it as it is now, even empty (a voice was removed).
  synth.addEventListener('voiceschanged', () => {
    try {
      knownVoices = synth.getVoices();
    } catch {
      knownVoices = [];
    }
  });
}

/** Whether this page may speak at all (the stream overlay never does: `allowSpeech(false)`). */
let speechAllowed = true;

/**
 * Turn this computer's speech off for this page (the stream overlay: the words can be an alert's
 * free text, and OBS's browser usually has no voice anyway). Spoken steps then play their voice
 * pack line, else their stand-in tone, as where no voice exists.
 */
export function allowSpeech(on: boolean): void {
  speechAllowed = on;
}

/** A voice of this computer (never an online one), or null. */
function localVoice(): SpeechSynthesisVoice | null {
  if (!speechAllowed) return null;
  try {
    const voices = readVoices();
    const local = voices.filter((v) => v.localService);
    const lang = navigator.language?.slice(0, 2);
    return local.find((v) => v.lang?.startsWith(lang)) ?? local.find((v) => v.lang?.startsWith('en')) ?? local[0] ?? null;
  } catch {
    return null;
  }
}

/** Whether speech can work here (a local voice exists). */
export function canSpeak(): boolean {
  return localVoice() !== null;
}

/** Utterances queued or speaking: referenced until they end (a collected one is never spoken in Chromium). */
const utterances = new Set<SpeechSynthesisUtterance>();
/** When everything this page asked the engine to say should be over (`performance.now()`). */
let speechEndsBy = -Infinity;

/** How many utterances are held until they end or fail. */
export function speakingCount(): number {
  return utterances.size;
}

/** Rough length of spoken `text`, ms (the queue's guess, telemetryAlerts.ts). */
function speechGuessMs(text: string): number {
  return 75 * text.length;
}

/** A `cancel` ran in this task: the next `speak` waits one task (Chromium drops it otherwise). */
let cancelledThisTask = false;

function cancelSpeech(synth: SpeechSynthesis): void {
  try {
    synth.cancel();
  } catch {
    /* no speech here */
  }
  utterances.clear();
  if (!cancelledThisTask) {
    cancelledThisTask = true;
    setTimeout(() => (cancelledThisTask = false), 0);
  }
}

/** Hand `u` to the engine (one task later right after a cancel); a stuck engine is reset first. */
function say(synth: SpeechSynthesis, u: SpeechSynthesisUtterance, text: string): void {
  const now = performance.now();
  try {
    // Still talking long after all it was asked should be over: stuck (a lost `end`), so
    // nothing after it would ever be spoken. Start over.
    if ((synth.speaking || synth.pending) && now > speechEndsBy + SPEECH_STUCK_MS) cancelSpeech(synth);
    if (synth.paused) synth.resume();
  } catch {
    /* an engine without these */
  }
  if (cancelledThisTask) {
    const gen = generation;
    const t = setTimeout(() => {
      speechTimers.delete(t);
      if (gen === generation) commitSpeech(synth, u, text);
    }, 0);
    speechTimers.add(t);
    return;
  }
  commitSpeech(synth, u, text);
}

function commitSpeech(synth: SpeechSynthesis, u: SpeechSynthesisUtterance, text: string): void {
  const now = performance.now();
  utterances.add(u);
  const done = () => {
    utterances.delete(u);
  };
  u.onend = done;
  u.onerror = done;
  speechEndsBy = Math.max(now, speechEndsBy) + speechGuessMs(text);
  synth.speak(u);
}

/**
 * Speak `text` with a local voice at `volume` (0..1) after `delayMs`, or as soon as `after`
 * (the tone or file before it) ends, whichever comes first: a hidden window's timer can fire
 * seconds or a minute late, an audio `ended` does not. Words that would come more than
 * `SPEECH_LATE_MS` late are dropped. False when there is no local voice.
 */
export function speak(text: string, delayMs = 0, volume = 1, after: Endable | null = null): boolean {
  const voice = localVoice();
  const synth = globalThis.speechSynthesis;
  if (!voice || !synth) return false;
  const u = new SpeechSynthesisUtterance(text);
  u.voice = voice;
  u.rate = 1.05;
  u.volume = Math.min(1, Math.max(0, volume));
  if (delayMs <= 0) {
    say(synth, u, text);
    return true;
  }
  const gen = generation;
  const due = performance.now() + delayMs;
  let gone = false;
  const go = () => {
    if (gone) return;
    gone = true;
    clearTimeout(t);
    speechTimers.delete(t);
    // Mute or a critical alert cut in meanwhile, or the timer came far too late.
    if (gen !== generation || performance.now() - due > SPEECH_LATE_MS) return;
    say(synth, u, text);
  };
  // Kept, so `stopAll` (Mute, a critical alert cutting in) also drops a callout still waiting.
  const t = setTimeout(go, delayMs);
  speechTimers.add(t);
  after?.addEventListener('ended', go);
  return true;
}

// ---- Steps ----------------------------------------------------------------------------------

/**
 * What happened: how long the tone or file plays (ms), when an own file failed, why (its tone
 * played), when a voice pack line played, when it ends (ms from the start; null otherwise), and
 * whether a tone stood in for words nothing could speak.
 */
export interface Played {
  ms: number;
  fileFailed: string | null;
  voiceEndMs: number | null;
  toneInstead: boolean;
  /** How much later than planned it sounded (a resume, a voice line waited for in vain), ms: the queue adds it to the length. */
  waitMs: number;
}

/**
 * Play one alert's steps (soundPlan.ts `playbackSteps`): the tone or own file, then the speech
 * once it is over. An own file that cannot be read or decoded plays its fallback tone instead
 * and says why, so the caller can show it.
 */
export async function playSteps(steps: readonly SoundStep[], severity: 'info' | 'warn' | 'critical' = 'info'): Promise<Played> {
  let ms = 0;
  let fileFailed: string | null = null;
  let voiceEndMs: number | null = null;
  let toneInstead = false;
  let end: Endable | null = null;
  const gen = generation;
  const stopped = (): Played => ({ ms: 0, fileFailed, voiceEndMs: null, toneInstead: false, waitMs: 0 });
  const t0 = performance.now();
  // A suspended or interrupted context resumes first (at most RESUME_WAIT_MS); without it the
  // words are still spoken and a tone is simply not heard.
  await ensureRunning();
  if (gen !== generation) return stopped();
  const start = performance.now();
  let waitMs = Math.max(0, Math.round(start - t0));
  const tone = (name: string | null, gain: number): number => {
    const p = tonePattern(name, severity);
    const t = p ? startTone(p, gain) : { ms: 0, end: null };
    end = t.end;
    return t.ms;
  };
  for (const s of steps) {
    // Stopped while a file loaded: nothing more of this alert.
    if (gen !== generation) return stopped();
    if (s.kind === 'tone') {
      ms = tone(s.tone, s.gain);
    } else if (s.kind === 'file') {
      try {
        const f = await startFile(s.file, s.gain);
        ms = f.ms;
        end = f.end;
      } catch (e) {
        if (gen !== generation) return stopped();
        fileFailed = e instanceof Error ? e.message || e.name : String(e);
        ms = tone(s.fallback, TONE_GAIN * Math.min(1, s.gain / FILE_GAIN));
      }
    } else if (s.kind === 'speech') {
      const delay = ms ? ms + 80 : 0;
      if (s.voice) {
        try {
          const line = await startVoice(s.voice.pack, s.voice.rule, VOICE_GAIN * s.volume, start + delay);
          if (gen !== generation) return stopped();
          // Its real start: after the tone, or later when the line took longer to load.
          if (line.ms > 0) voiceEndMs = Math.round(Math.max(delay, performance.now() - start)) + line.ms;
          continue;
        } catch {
          if (gen !== generation) return stopped();
          // No such line, it cannot decode or took too long: this computer's voice says the words.
        }
      }
      // After the tone: whatever is left of its length (a slow line load already used some).
      const left = delay ? Math.max(0, start + delay - performance.now()) : 0;
      // A line waited for in vain pushes the words later than planned.
      waitMs += Math.max(0, Math.round(performance.now() - start - delay));
      if (speak(s.text, left, s.volume, left > 0 ? end : null) || !s.fallback) continue;
      // No voice here at all: the stand-in tone, so the alert is not silent.
      ms = tone(s.fallback, s.fallbackGain ?? TONE_GAIN);
      toneInstead = ms > 0;
    }
  }
  return { ms, fileFailed, voiceEndMs, toneInstead, waitMs };
}
