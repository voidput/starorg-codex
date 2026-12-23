// Alert audio that stays running (alertSound.ts) against a fake WebAudio whose context can be
// suspended, interrupted and replaced: a play resumes a suspended context before it plays, the
// context resumes itself when the OS suspends it, an audio device change swaps in a fresh
// context only once nothing plays, and speech survives a stuck engine and a throttled timer.
// Its own file: the module keeps one context per page, so these start from a clean one.
import { test } from 'node:test';
import assert from 'node:assert/strict';

type Listener = () => void;
const sources: FakeSource[] = [];
const contexts: FakeContext[] = [];

class FakeParam {
  value = 0;
  setValueAtTime() {}
  linearRampToValueAtTime() {}
}
class FakeNode {
  connect() {}
  disconnect() {}
}
class FakeSource extends FakeNode {
  ended: Listener[] = [];
  started = false;
  stopped = 0;
  buffer: unknown = null;
  type = 'sine';
  frequency = new FakeParam();
  constructor() {
    super();
    sources.push(this);
  }
  addEventListener(t: string, f: Listener) {
    if (t === 'ended') this.ended.push(f);
  }
  start() {
    this.started = true;
  }
  stop(at?: number) {
    if (at === undefined) this.stopped++;
  }
  /** The browser says it finished. */
  end() {
    for (const f of this.ended) f();
  }
}

/** How a new context starts, and what resume() does. */
let initialState = 'suspended';
let resumeWorks = true;
let resumeHangs = false;

class FakeContext {
  state: string = initialState;
  currentTime = 0;
  destination = new FakeNode();
  resumes = 0;
  closed = false;
  private listeners: Listener[] = [];
  constructor() {
    contexts.push(this);
  }
  addEventListener(t: string, f: Listener) {
    if (t === 'statechange') this.listeners.push(f);
  }
  set(state: string) {
    this.state = state;
    for (const f of this.listeners) f();
  }
  resume() {
    this.resumes++;
    if (resumeHangs) return new Promise<void>(() => {});
    return Promise.resolve().then(() => {
      if (resumeWorks && this.state !== 'running' && this.state !== 'closed') this.set('running');
    });
  }
  close() {
    this.closed = true;
    this.set('closed');
    return Promise.resolve();
  }
  createDynamicsCompressor() {
    return Object.assign(new FakeNode(), { threshold: new FakeParam(), knee: new FakeParam(), ratio: new FakeParam(), attack: new FakeParam(), release: new FakeParam() });
  }
  createGain() {
    return Object.assign(new FakeNode(), { gain: new FakeParam() });
  }
  createOscillator() {
    return new FakeSource();
  }
  createBufferSource() {
    return new FakeSource();
  }
  async decodeAudioData() {
    return { duration: 1 };
  }
}

type Utt = { text: string; onend: (() => void) | null; onerror: (() => void) | null };
const spoken: Utt[] = [];
let cancels = 0;
const synth = {
  speaking: false,
  pending: false,
  paused: false,
  getVoices: () => [{ localService: true, lang: 'en-US' }],
  speak: (u: Utt) => spoken.push(u),
  cancel: () => {
    cancels++;
    synth.speaking = false;
  },
  resume: () => {
    synth.paused = false;
  },
  addEventListener: () => {},
};
const g = globalThis as Record<string, unknown>;
g.AudioContext = FakeContext;
g.speechSynthesis = synth;
g.SpeechSynthesisUtterance = class {
  text: string;
  voice: unknown = null;
  rate = 1;
  volume = 1;
  onend: (() => void) | null = null;
  onerror: (() => void) | null = null;
  constructor(t: string) {
    this.text = t;
  }
};
let clock = 1000;
performance.now = () => clock;

const { RESUME_WAIT_MS, SPEECH_STUCK_MS, canPlay, deviceChanged, ensureRunning, onAudioState, playSteps, playFile, setFileLoader, speak, stopAll, unlock } = await import('../src/lib/alertSound.ts');

const tick = (ms = 0) => new Promise((r) => setTimeout(r, ms));
const tone = [{ kind: 'tone' as const, tone: 'warn', gain: 0.5 }];

test('Test on a suspended context resumes it and plays (it played nothing before)', async () => {
  // The context is made outside a gesture (the first alert after launch): suspended.
  initialState = 'suspended';
  sources.length = 0;
  const p = await playSteps(tone, 'warn');
  assert.equal(contexts.length, 1);
  assert.equal(contexts[0]!.state, 'running', 'resumed before playing');
  assert.ok(p.ms > 0, 'the tone played');
  assert.ok(
    sources.some((s) => s.started),
    'a tone source started',
  );
  assert.equal(canPlay(), true);
});

test('the OS suspends or interrupts the context: it resumes on its own', async () => {
  const c = contexts[0]!;
  const seen: boolean[] = [];
  const off = onAudioState((r) => seen.push(r));
  try {
    for (const state of ['suspended', 'interrupted']) {
      const before = c.resumes;
      c.set(state);
      await tick();
      assert.ok(c.resumes > before, `${state}: resume asked`);
      assert.equal(c.state, 'running', `${state}: running again`);
    }
    assert.deepEqual(seen, [false, true, false, true], 'the windows hear both changes');
  } finally {
    off();
  }
});

test('a resume that hangs holds a play back at most RESUME_WAIT_MS; the words are still spoken', async () => {
  const c = contexts[0]!;
  resumeHangs = true;
  c.state = 'interrupted';
  spoken.length = 0;
  sources.length = 0;
  const t0 = Date.now();
  try {
    const p = await playSteps([{ kind: 'speech', text: 'Shields down', volume: 1 }], 'critical');
    const waited = Date.now() - t0;
    assert.ok(waited >= RESUME_WAIT_MS - 20 && waited < RESUME_WAIT_MS + 400, `waited ${waited} ms`);
    assert.equal(p.ms, 0);
    assert.deepEqual(
      spoken.map((u) => u.text),
      ['Shields down'],
      'speech needs no audio context',
    );
  } finally {
    resumeHangs = false;
    await ensureRunning();
  }
  assert.equal(c.state, 'running');
});

test('a tap resumes any state but running, not only suspended', async () => {
  const c = contexts[0]!;
  c.state = 'interrupted';
  const before = c.resumes;
  unlock();
  assert.equal(c.resumes, before + 1, 'resume() runs inside the click');
  await tick();
  assert.equal(c.state, 'running');
});

test('an audio device change waits for the clip playing, then swaps in a fresh context', async () => {
  initialState = 'running';
  stopAll();
  sources.length = 0;
  setFileLoader(async () => new ArrayBuffer(8));
  const old = contexts[contexts.length - 1]!;
  await playFile('aaaaaaaaaaaaaaaa', 0.5);
  const clip = sources[0]!;
  const count = contexts.length;
  deviceChanged();
  await tick();
  assert.equal(contexts.length, count, 'no new context while the clip plays');
  assert.equal(clip.stopped, 0, 'the clip is not cut');
  clip.end();
  await tick();
  assert.equal(contexts.length, count + 1, 'a fresh context once it ended');
  const fresh = contexts[contexts.length - 1]!;
  assert.equal(old.closed, true, 'the old one is closed');
  assert.equal(fresh.state, 'running');
  sources.length = 0;
  await playSteps(tone, 'warn');
  assert.ok(sources.some((s) => s.started));
  stopAll();
});

test('a fresh context that would need a tap is dropped: the running one stays (a phone keeps its sound)', async () => {
  const cur = contexts[contexts.length - 1]!;
  assert.equal(cur.state, 'running');
  initialState = 'suspended';
  resumeWorks = false;
  try {
    const count = contexts.length;
    deviceChanged();
    await tick(RESUME_WAIT_MS + 50);
    assert.equal(contexts.length, count + 1, 'one was tried');
    assert.equal(contexts[contexts.length - 1]!.closed, true, 'and closed');
    assert.equal(cur.closed, false, 'the running one is kept');
    assert.equal(canPlay(), true);
  } finally {
    resumeWorks = true;
    initialState = 'running';
  }
});

test('an utterance stays referenced until it ends or fails', async () => {
  const { speakingCount } = await import('../src/lib/alertSound.ts');
  stopAll();
  spoken.length = 0;
  assert.equal(speak('Fuel low'), true);
  assert.equal(speak('Hull half'), true);
  assert.equal(speakingCount(), 2);
  spoken[0]!.onend!();
  assert.equal(speakingCount(), 1, 'the first ended');
  spoken[1]!.onerror!();
  assert.equal(speakingCount(), 0, 'the second failed');
});

test('an engine stuck speaking is cancelled before the next words; one that is just busy is not', () => {
  stopAll();
  cancels = 0;
  spoken.length = 0;
  speak('Missile locked');
  synth.speaking = true;
  // Busy with words just asked for: queued behind them, no cancel.
  clock += 500;
  speak('Shields low');
  assert.equal(cancels, 0);
  // Still "speaking" long after everything asked should be over: stuck.
  clock += 75 * 40 + SPEECH_STUCK_MS + 1000;
  speak('Missile inbound');
  assert.equal(cancels, 1, 'reset first');
  assert.equal(spoken[spoken.length - 1]!.text, 'Missile inbound', 'then spoken');
  synth.speaking = false;
});

test('words after a tone start when the tone ends, not when a throttled timer fires; Mute still drops them', async () => {
  stopAll();
  spoken.length = 0;
  const tone = new FakeSource();
  // A hidden window: the 600 ms timer would fire a minute late. The tone's end comes on time.
  speak('Quantum ready', 600, 1, tone);
  tone.end();
  assert.deepEqual(
    spoken.map((u) => u.text),
    ['Quantum ready'],
  );
  // Waiting for its tone when Mute comes: the tone's end (stop fires it) speaks nothing.
  spoken.length = 0;
  const tone2 = new FakeSource();
  speak('Hull low', 600, 1, tone2);
  stopAll();
  tone2.end();
  await tick(650);
  assert.deepEqual(spoken, []);
});

test('a voice line whose fetch hangs falls through to this computer\'s voice instead of playing late', async () => {
  const { VOICE_LOAD_MS, setVoiceUrl } = await import('../src/lib/alertSound.ts');
  stopAll();
  spoken.length = 0;
  sources.length = 0;
  const realFetch = globalThis.fetch;
  let aborted = false;
  globalThis.fetch = ((_u: string, init?: { signal?: AbortSignal }) =>
    new Promise((_r, reject) => {
      init?.signal?.addEventListener('abort', () => {
        aborted = true;
        reject(new Error('aborted'));
      });
    })) as unknown as typeof fetch;
  setVoiceUrl(() => 'voice/sedona/missile_incoming.ogg');
  const t0 = Date.now();
  try {
    const p = await playSteps([{ kind: 'speech', text: 'Missile inbound', volume: 1, voice: { pack: 'sedona', rule: 'missile_incoming' } }], 'critical');
    const waited = Date.now() - t0;
    assert.ok(waited >= VOICE_LOAD_MS - 50 && waited < VOICE_LOAD_MS + 500, `gave up after ${waited} ms`);
    assert.equal(p.voiceEndMs, null);
    assert.equal(aborted, true, 'the fetch is aborted');
    assert.deepEqual(
      spoken.map((u) => u.text),
      ['Missile inbound'],
    );
    assert.equal(
      sources.some((s) => s.started),
      false,
      'no line starts late',
    );
  } finally {
    globalThis.fetch = realFetch;
    setVoiceUrl(null);
  }
});
