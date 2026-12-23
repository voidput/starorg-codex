// Alert sound playback (alertSound.ts) against a fake WebAudio: stopAll stops everything, a file
// still loading never starts after it, a waiting callout is dropped, and an own file never plays
// past the cap (docs/plans/specs/alert-sounds.md).
import { test } from 'node:test';
import assert from 'node:assert/strict';

type Node = { onended: (() => void) | null; stopped: number; stopAt: number | null; started: boolean };
const sources: Node[] = [];
let decodedSeconds = 1;

class FakeParam {
  value = 0;
  setValueAtTime() {}
  linearRampToValueAtTime() {}
}
class FakeNode {
  connect() {}
  disconnect() {}
}
class FakeSource extends FakeNode implements Node {
  onended: (() => void) | null = null;
  stopped = 0;
  stopAt: number | null = null;
  started = false;
  buffer: unknown = null;
  type = 'sine';
  frequency = new FakeParam();
  constructor() {
    super();
    sources.push(this);
  }
  addEventListener(_t: string, f: () => void) {
    this.onended = f;
  }
  start() {
    this.started = true;
  }
  stop(at?: number) {
    if (at !== undefined) this.stopAt = at;
    else this.stopped++;
  }
}
let ctxState = 'running';
class FakeContext {
  get state() {
    return ctxState;
  }
  currentTime = 0;
  destination = new FakeNode();
  addEventListener() {}
  resume() {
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
    return { duration: decodedSeconds };
  }
}
const spoken: string[] = [];
(globalThis as Record<string, unknown>).AudioContext = FakeContext;
(globalThis as Record<string, unknown>).SpeechSynthesisUtterance = class {
  text: string;
  voice: unknown = null;
  rate = 1;
  volume = 1;
  constructor(t: string) {
    this.text = t;
  }
};
const voiceListeners: (() => void)[] = [];
(globalThis as Record<string, unknown>).speechSynthesis = {
  getVoices: () => [{ localService: true, lang: 'en-US' }],
  speak: (u: { text: string }) => spoken.push(u.text),
  cancel: () => {},
  addEventListener: (t: string, f: () => void) => t === 'voiceschanged' && voiceListeners.push(f),
};
/** The browser's voice list changes (as `voiceschanged` reports it). */
const voicesNow = (list: unknown[]) => {
  (globalThis as unknown as { speechSynthesis: { getVoices: () => unknown[] } }).speechSynthesis.getVoices = () => list;
  for (const f of voiceListeners) f();
};

const { MAX_FILE_MS, playFile, playSteps, playTone, setFileLoader, setVoiceUrl, stopAll, warmVoices } = await import('../src/lib/alertSound.ts');
const { tonePattern } = await import('../src/lib/alertTones.ts');

const tick = (ms = 0) => new Promise((r) => setTimeout(r, ms));

test('stopAll stops every sound still playing, not only the newest', async () => {
  sources.length = 0;
  setFileLoader(async () => new ArrayBuffer(8));
  decodedSeconds = 8;
  await playFile('aaaaaaaaaaaaaaaa', 0.5);
  playTone(tonePattern('warn', 'warn')!, 0.1);
  const before = sources.length;
  assert.ok(before >= 2);
  stopAll();
  assert.ok(
    sources.every((s) => s.stopped > 0),
    'the 8 s file started first is stopped too',
  );
});

test('a file still loading when stopAll runs never starts', async () => {
  sources.length = 0;
  let release!: () => void;
  setFileLoader(() => new Promise((r) => (release = () => r(new ArrayBuffer(8)))));
  decodedSeconds = 2;
  const p = playFile('bbbbbbbbbbbbbbbb', 0.5);
  await tick();
  stopAll(); // a critical alert cuts in, or Mute
  release();
  assert.equal(await p, 0);
  assert.equal(sources.length, 0, 'no source was made');
});

test('a callout waiting for its file is dropped by stopAll', async () => {
  spoken.length = 0;
  setFileLoader(async () => new ArrayBuffer(8));
  decodedSeconds = 0.05;
  await playSteps([
    { kind: 'file', file: 'cccccccccccccccc', gain: 0.5, fallback: 'warn' },
    { kind: 'speech', text: 'Hull low', volume: 1 },
  ]);
  stopAll();
  await tick(250);
  assert.deepEqual(spoken, [], 'never spoken after Mute');
});

test('an own file never plays past the cap', async () => {
  sources.length = 0;
  setFileLoader(async () => new ArrayBuffer(8));
  decodedSeconds = 9.9;
  assert.equal(await playFile('dddddddddddddddd', 0.5), 9900);
  assert.equal(sources[0]!.stopAt, 9.9, 'stopped at its end, at most the cap');
  // A file whose headers lied: decoded far longer than the cap, refused (its tone plays).
  decodedSeconds = 240;
  await assert.rejects(playFile('eeeeeeeeeeeeeeee', 0.5), /longer than 10 s/);
  const played = await playSteps([{ kind: 'file', file: 'eeeeeeeeeeeeeeee', gain: 0.5, fallback: 'warn' }], 'warn');
  assert.match(played.fileFailed ?? '', /longer than/);
  assert.ok(played.ms > 0 && played.ms < MAX_FILE_MS, 'the fallback tone played');
  stopAll();
});

test('a voice line falls back to this computer\'s voice when the audio is not running', async () => {
  spoken.length = 0;
  setVoiceUrl(() => 'data:,x');
  ctxState = 'suspended';
  try {
    const p = await playSteps([{ kind: 'speech', text: 'Missile inbound', volume: 1, voice: { pack: 'sedona', rule: 'missile_incoming' } }], 'critical');
    assert.equal(p.voiceEndMs, null);
    await tick(20);
    assert.deepEqual(spoken, ['Missile inbound'], 'spoken, not silent');
  } finally {
    ctxState = 'running';
    setVoiceUrl(null);
  }
});

test('a voice line that plays is not spoken, and its end counts its loading time', async () => {
  spoken.length = 0;
  sources.length = 0;
  decodedSeconds = 1.2;
  const realFetch = globalThis.fetch;
  globalThis.fetch = (async () => {
    await tick(60);
    return { ok: true, status: 200, arrayBuffer: async () => new ArrayBuffer(8) };
  }) as unknown as typeof fetch;
  setVoiceUrl(() => 'voice/sedona/missile_locked.ogg');
  try {
    const p = await playSteps([{ kind: 'speech', text: 'Missile locked', volume: 1, voice: { pack: 'sedona', rule: 'missile_locked' } }], 'warn');
    assert.ok(sources.some((s) => s.started), 'the line started');
    assert.ok(p.voiceEndMs !== null && p.voiceEndMs >= 1200 + 50, `ends after loading plus its length (${p.voiceEndMs})`);
    await tick(20);
    assert.deepEqual(spoken, []);
  } finally {
    globalThis.fetch = realFetch;
    setVoiceUrl(null);
    stopAll();
  }
});

test('no speech voice and no recorded line: the stand-in tone plays, never silence', async () => {
  warmVoices();
  voicesNow([]);
  spoken.length = 0;
  sources.length = 0;
  setVoiceUrl(null);
  try {
    // A pack line that is not there, then no voice of this computer: the fallback tone.
    const p = await playSteps([{ kind: 'speech', text: 'Hull half', volume: 1, voice: { pack: 'butler', rule: 'hull_half' }, fallback: 'warn', fallbackGain: 0.18 }], 'warn');
    assert.equal(p.toneInstead, true);
    assert.ok(p.ms > 0 && sources.length > 0, 'a tone sounded');
    assert.deepEqual(spoken, []);
    // Without a fallback (a tone already played before the words), nothing more.
    sources.length = 0;
    const q = await playSteps([{ kind: 'speech', text: 'Hull half', volume: 1 }], 'warn');
    assert.equal(q.toneInstead, false);
    assert.equal(sources.length, 0);
  } finally {
    voicesNow([{ localService: true, lang: 'en-US' }]);
    stopAll();
  }
});

test('a voice that loads late still speaks the first alert: the list is warmed and kept', async () => {
  spoken.length = 0;
  sources.length = 0;
  warmVoices();
  voicesNow([{ localService: true, lang: 'en-US' }]);
  // WebView2 answers an empty list now and then; the voice seen before still speaks.
  (globalThis as unknown as { speechSynthesis: { getVoices: () => unknown[] } }).speechSynthesis.getVoices = () => [];
  try {
    const p = await playSteps([{ kind: 'speech', text: 'Fuel low', volume: 1, fallback: 'warn', fallbackGain: 0.18 }], 'warn');
    assert.equal(p.toneInstead, false);
    await tick(20);
    assert.deepEqual(spoken, ['Fuel low']);
  } finally {
    voicesNow([{ localService: true, lang: 'en-US' }]);
  }
});

test('a speech voice here: the words are spoken and the fallback stays unused', async () => {
  spoken.length = 0;
  sources.length = 0;
  const p = await playSteps([{ kind: 'speech', text: 'Shields down', volume: 1, fallback: 'critical', fallbackGain: 0.18 }], 'critical');
  assert.equal(p.toneInstead, false);
  assert.equal(sources.length, 0);
  await tick(20);
  assert.deepEqual(spoken, ['Shields down']);
});
