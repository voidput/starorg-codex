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
 * - Browsers start audio only after a user gesture: `unlock()` runs on the click that picks
 *   sound, on Test, and on any tap of the display window; later sounds play once the context
 *   runs.
 */
import { noteFreqs, toneMs, tonePattern, type TonePattern } from './alertTones.ts';
import { FILE_GAIN, TONE_GAIN, VOICE_GAIN, type SoundStep } from './soundPlan.ts';

export type { TonePattern };

/** The longest own sound that plays, ms (the library's cap, `sound_library::MAX_DURATION_MS`). */
export const MAX_FILE_MS = 10_000;
/** What a decoder may add to a file's own length (padding, resampling), ms. */
const DECODE_SLACK_MS = 500;

let ctx: AudioContext | null = null;
let bus: AudioNode | null = null;
/** Every tone and file still sounding. */
const live = new Set<{ stop: () => void }>();
/** Callouts waiting for their tone or file to end. */
const speechTimers = new Set<ReturnType<typeof setTimeout>>();
/** Bumped by `stopAll`: a file that was loading when it changed never starts. */
let generation = 0;
const stateListeners = new Set<(running: boolean) => void>();

function audio(): AudioContext | null {
  if (ctx) return ctx;
  const AC = (globalThis as { AudioContext?: typeof AudioContext }).AudioContext;
  if (!AC) return null;
  try {
    ctx = new AC();
    const c = ctx;
    c.addEventListener?.('statechange', () => {
      for (const l of stateListeners) l(c.state === 'running');
    });
  } catch {
    ctx = null;
  }
  return ctx;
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
  ended.addEventListener('ended', () => live.delete(h));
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

/** Call from a click: lets later alerts make a sound. */
export function unlock(): void {
  warmVoices();
  const c = audio();
  if (c && c.state === 'suspended') void c.resume().catch(() => {});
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
  try {
    globalThis.speechSynthesis?.cancel();
  } catch {
    /* no speech here */
  }
}

/** Play a pattern at peak `gain`; returns how long it lasts (ms), 0 when nothing could play. */
export function playTone(p: TonePattern, gain = TONE_GAIN): number {
  const c = audio();
  if (!c || c.state !== 'running' || gain <= 0) return 0;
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
  return toneMs(p);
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

async function decode(c: AudioContext, id: string): Promise<AudioBuffer> {
  const hit = decoded.get(id);
  if (hit) {
    decoded.delete(id);
    decoded.set(id, hit);
    return hit;
  }
  if (!loader) throw new Error('no sound loader');
  const bytes = await loader(id);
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
  const c = audio();
  if (!c || c.state !== 'running') return 0;
  const gen = generation;
  const buf = await decode(c, id);
  if (gen !== generation) return 0;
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
  return ms;
}

// ---- Voice pack lines ------------------------------------------------------------------------

/** Where a voice pack's line is served (the bundled file's URL), or null when this build has none. */
export type VoiceUrl = (pack: string, rule: string) => string | null;

let voiceUrl: VoiceUrl | null = null;

/** Set where voice pack lines come from (voiceAssets.ts sets the bundled files). */
export function setVoiceUrl(f: VoiceUrl | null): void {
  voiceUrl = f;
}

/**
 * Play pack line `pack`/`rule` at `gain`, not before `notBefore` (a `performance.now()` time;
 * loading counts toward the wait); resolves to the ms it plays (at most `MAX_FILE_MS`), 0 only
 * when `stopAll` ran while it loaded; rejects when there is no such file, no running audio or it
 * cannot play (the caller speaks the words instead). Decoded lines share the own files' cache.
 */
export async function playVoice(pack: string, rule: string, gain: number, notBefore = 0): Promise<number> {
  const c = audio();
  if (!c || c.state !== 'running') throw new Error('audio is not running');
  const url = voiceUrl?.(pack, rule);
  if (!url) throw new Error('no such voice line');
  const gen = generation;
  const key = `voice:${pack}/${rule}`;
  let buf = decoded.get(key);
  if (buf) {
    decoded.delete(key);
  } else {
    const res = await fetch(url);
    if (!res.ok) throw new Error(`voice line ${res.status}`);
    buf = await c.decodeAudioData(await res.arrayBuffer());
    if (buf.duration * 1000 > MAX_FILE_MS + DECODE_SLACK_MS) throw new Error(`longer than ${MAX_FILE_MS / 1000} s`);
  }
  decoded.set(key, buf);
  while (decoded.size > DECODED_MAX) decoded.delete(decoded.keys().next().value!);
  if (gen !== generation) return 0;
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
  return ms;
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

/** A voice of this computer (never an online one), or null. */
function localVoice(): SpeechSynthesisVoice | null {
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

/** Speak `text` with a local voice after `delayMs` at `volume` (0..1); false when there is none. */
export function speak(text: string, delayMs = 0, volume = 1): boolean {
  const voice = localVoice();
  const synth = globalThis.speechSynthesis;
  if (!voice || !synth) return false;
  const u = new SpeechSynthesisUtterance(text);
  u.voice = voice;
  u.rate = 1.05;
  u.volume = Math.min(1, Math.max(0, volume));
  // Kept, so `stopAll` (Mute, a critical alert cutting in) also drops a callout still waiting.
  const t = setTimeout(() => {
    speechTimers.delete(t);
    synth.speak(u);
  }, delayMs);
  speechTimers.add(t);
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
  const gen = generation;
  const start = performance.now();
  const stopped = (): Played => ({ ms: 0, fileFailed, voiceEndMs: null, toneInstead: false });
  for (const s of steps) {
    // Stopped while a file loaded: nothing more of this alert.
    if (gen !== generation) return stopped();
    if (s.kind === 'tone') {
      const p = tonePattern(s.tone, severity);
      ms = p ? playTone(p, s.gain) : 0;
    } else if (s.kind === 'file') {
      try {
        ms = await playFile(s.file, s.gain);
      } catch (e) {
        if (gen !== generation) return stopped();
        fileFailed = e instanceof Error ? e.message || e.name : String(e);
        const p = tonePattern(s.fallback, severity);
        ms = p ? playTone(p, TONE_GAIN * Math.min(1, s.gain / FILE_GAIN)) : 0;
      }
    } else if (s.kind === 'speech') {
      const delay = ms ? ms + 80 : 0;
      if (s.voice) {
        try {
          const lineMs = await playVoice(s.voice.pack, s.voice.rule, VOICE_GAIN * s.volume, start + delay);
          if (gen !== generation) return stopped();
          // Its real start: after the tone, or later when the line took longer to load.
          if (lineMs > 0) voiceEndMs = Math.round(Math.max(delay, performance.now() - start)) + lineMs;
          continue;
        } catch {
          if (gen !== generation) return stopped();
          // No such line or it cannot decode: this computer's voice says the words.
        }
      }
      if (speak(s.text, delay, s.volume) || !s.fallback) continue;
      // No voice here at all: the stand-in tone, so the alert is not silent.
      const p = tonePattern(s.fallback, severity);
      ms = p ? playTone(p, s.fallbackGain ?? TONE_GAIN) : 0;
      toneInstead = ms > 0;
    }
  }
  return { ms, fileFailed, voiceEndMs, toneInstead };
}
