// Alert sounds (live telemetry, experimental; docs/plans/specs/alert-sounds.md): the pure
// resolution in src/lib/soundPlan.ts and the tone set in src/lib/alertTones.ts, against the Rust
// side's shared cases and samples. Synthetic data only. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { noteFreqs, TONE_IDS, TONE_LABELS, TONES, toneMs } from '../src/lib/alertTones.ts';
import { choiceKey, choiceLabel, hasSound, migratedSounds, parseChoiceKey, planEvent, planOfAlert, planRule, playbackSteps, playsHere, prefsOf, ruleChoice, soundOwner, withEventChoice, withRuleChoice, type SoundChoice, type SoundPlan } from '../src/lib/soundPlan.ts';
import type { TelemetryAlert, TelemetryAlerts } from '../src/lib/contract/telemetry.ts';
import { DISPLAY_AUDIO_KEY, DISPLAY_SLOTS, lowestSlot, readDisplayAudio, writeDisplayAudio } from '../src/lib/display.ts';

const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));
const fixture = JSON.parse(readFileSync(new URL('../../fixtures/alert-sound-plans.json', import.meta.url), 'utf8'));

test('the shared cases resolve as on the Rust side', () => {
  assert.ok(fixture.cases.length >= 10);
  for (const c of fixture.cases) {
    const s = migratedSounds(!!c.sounds.speech);
    for (const sev of ['info', 'warn', 'critical'] as const) if (c.sounds[sev]) s[sev] = parseChoiceKey(c.sounds[sev])!;
    for (const [k, v] of Object.entries(c.sounds.rules ?? {})) s.rules[k] = parseChoiceKey(v as string)!;
    for (const [k, v] of Object.entries(c.sounds.events ?? {})) s.events[k] = parseChoiceKey(v as string)!;
    if (c.sounds.voice) s.voice = c.sounds.voice;
    const packs = c.packs ?? { packs: {} };
    const got = c.rule ? planRule(s, c.rule[0], c.rule[1], c.rule[2], c.rule[3], c.rule[4], packs) : planEvent(s, c.event[0], c.event[1], packs);
    assert.deepEqual(got, c.plan, c.name);
  }
});

test('the tones: the Rust ids, all different, short, the old three unchanged', () => {
  const view = samples.telemetry_alerts as TelemetryAlerts;
  assert.deepEqual(TONE_IDS, view.tones);
  assert.ok(TONE_IDS.length >= 8 && TONE_IDS.length <= 10);
  for (const id of TONE_IDS) {
    assert.ok(TONE_LABELS[id], id);
    assert.ok(toneMs(TONES[id]!) <= 800, `${id} is short`);
  }
  const shapes = new Set(TONE_IDS.map((id) => JSON.stringify([TONES[id]!.wave, noteFreqs(TONES[id]!), TONES[id]!.beepMs, TONES[id]!.sweepTo ?? 0])));
  assert.equal(shapes.size, TONE_IDS.length, 'no two tones alike');
  assert.deepEqual(TONES.info, { freq: 880, beeps: 1, beepMs: 140, gapMs: 0, wave: 'sine' });
  assert.deepEqual(TONES.warn, { freq: 660, beeps: 2, beepMs: 130, gapMs: 90, wave: 'triangle' });
  assert.deepEqual(TONES.critical, { freq: 990, beeps: 3, beepMs: 110, gapMs: 60, wave: 'square' });
  assert.deepEqual(noteFreqs(TONES.siren!), [700, 1000, 700, 1000]);
});

test('choices: select keys round-trip, labels read plainly, settings patch cleanly', () => {
  const all: SoundChoice[] = [{ kind: 'silent' }, { kind: 'speech' }, { kind: 'tone', tone: 'siren' }, { kind: 'tone_speech', tone: 'chime' }, { kind: 'file', file: '0123456789abcdef' }];
  for (const c of all) assert.deepEqual(parseChoiceKey(choiceKey(c)), c);
  for (const bad of ['', 'tone', 'tone:', 'loud:x', 'file:']) assert.equal(parseChoiceKey(bad), null, bad);
  assert.equal(choiceLabel({ kind: 'tone_speech', tone: 'chime' }), 'Chime + spoken');
  assert.equal(choiceLabel({ kind: 'file', file: 'a' }, { a: 'Klaxon' }), 'Own: Klaxon');
  assert.equal(choiceLabel({ kind: 'file', file: 'b' }), 'Own: missing sound');
  const s = migratedSounds(false);
  assert.deepEqual(ruleChoice(s, 'hull_half', 'warn', true), { choice: { kind: 'tone', tone: 'warn' }, own: false });
  assert.deepEqual(ruleChoice(s, 'session_join', 'info', false), { choice: { kind: 'silent' }, own: false });
  const own = withRuleChoice(s, 'hull_half', { kind: 'speech' });
  assert.equal(ruleChoice(own, 'hull_half', 'warn', true).own, true);
  assert.deepEqual(withRuleChoice(own, 'hull_half', null).rules, {}, 'Default drops it');
  const ev = withEventChoice(s, 'qt_route', { kind: 'tone', tone: 'rise' });
  assert.deepEqual(withEventChoice(ev, 'qt_route', { kind: 'silent' }).events, {}, 'silent is no entry');
});

const plan = (p: Partial<SoundPlan>): SoundPlan => ({ tone: null, speech: null, file: null, fallback_tone: 'warn', voice: null, ...p });

test('playback: volumes scale, mute and critical-only silence the sound only, files fall back', () => {
  const s = migratedSounds(false);
  const full = playbackSteps(plan({ tone: 'warn', speech: 'Hull half' }), 'warn', prefsOf(s));
  assert.deepEqual(full.steps, [
    { kind: 'tone', tone: 'warn', gain: 0.18 },
    { kind: 'speech', text: 'Hull half', volume: 1 },
  ], '100 % plays at the level tones always had');
  const half = playbackSteps(plan({ tone: 'warn', speech: 'x' }), 'warn', { ...prefsOf(s), volume: 50, speech_volume: 50 });
  assert.ok(Math.abs((half.steps[0] as { gain: number }).gain - 0.09) < 1e-9);
  assert.equal((half.steps[1] as { volume: number }).volume, 0.25);
  assert.deepEqual(playbackSteps(plan({ tone: 'warn' }), 'critical', { ...prefsOf(s), muted: true }), { steps: [], silence: 'muted' });
  assert.equal(playbackSteps(plan({ tone: 'warn' }), 'warn', { ...prefsOf(s), critical_only: true }).silence, 'critical-only');
  assert.equal(playbackSteps(plan({ tone: 'critical' }), 'critical', { ...prefsOf(s), critical_only: true }).steps.length, 1);
  assert.equal(playbackSteps(plan({ tone: 'warn' }), 'warn', { ...prefsOf(s), volume: 0 }).silence, 'volume');
  assert.equal(playbackSteps(null, 'critical', prefsOf(s)).silence, 'no-plan');
  const f = playbackSteps(plan({ file: '0123456789abcdef' }), 'warn', prefsOf(s)).steps[0]!;
  assert.equal(f.kind, 'file');
  assert.equal((f as { fallback: string }).fallback, 'warn');
  // Tone volume 0 with speech: only the words.
  assert.deepEqual(playbackSteps(plan({ tone: 'warn', speech: 'x' }), 'warn', { ...prefsOf(s), tone_volume: 0 }).steps.map((x) => x.kind), ['speech']);
});

test('an older alert without a plan still plays its tone; a silent one queues nothing', () => {
  const a = { severity: 'warn', plan: null, sound: 'warn', speech: null } as Pick<TelemetryAlert, 'plan' | 'sound' | 'speech' | 'severity'>;
  assert.deepEqual(planOfAlert(a), plan({ tone: 'warn' }));
  assert.equal(hasSound({ plan: null, sound: null, speech: null }), false);
  assert.equal(hasSound({ plan: plan({ file: 'x' }), sound: null, speech: null }), true, 'a file-only plan has no tone or speech');
});

test('one window plays: the display while open and chosen, else the main window', () => {
  assert.equal(soundOwner(false, true), 'main');
  assert.equal(soundOwner(true, false), 'main', 'display closed: the main window');
  assert.equal(soundOwner(true, true), 'display');
  assert.equal(soundOwner(false, false), 'main');
});

test('exactly one window plays: every case of the display setting and window', () => {
  for (const display of [true, false]) {
    // Display open: the main window's view says so, and the display window plays only as itself.
    const main = playsHere(display, false, true);
    const disp = playsHere(display, true, true);
    assert.equal(Number(main) + Number(disp), 1, `display setting ${display}: one owner`);
    assert.equal(disp, display);
    // Display closed: the main window plays.
    assert.equal(playsHere(display, false, false), true);
  }
  // Settings not read yet: the main window plays (as before per-alert sounds), the display never.
  assert.equal(playsHere(null, false, true), true);
  assert.equal(playsHere(null, true, true), false);
});

test('several displays: whatever is open and whichever audio runs, exactly one window plays', () => {
  for (let bits = 0; bits < 2 ** DISPLAY_SLOTS.length; bits++) {
    const open = DISPLAY_SLOTS.filter((s) => bits & (1 << (s - 1)));
    for (const setting of [true, false, null]) {
      for (let a = 0; a < 3 ** DISPLAY_SLOTS.length; a++) {
        const audio = (s: number) => [true, false, null][Math.floor(a / 3 ** (s - 1)) % 3]!;
        const low = lowestSlot(open);
        const main = playsHere(setting, false, open.length > 0, audio(low ?? 1));
        const plays = open.filter((s) => playsHere(setting, true, false, audio(s), s === low));
        assert.equal(Number(main) + plays.length, 1, `open ${open}, setting ${setting}, audio ${a}`);
        assert.ok(plays.every((s) => s === low), 'only the lowest one');
      }
    }
  }
  // One that does not know yet whether a lower one is open stays silent.
  assert.equal(playsHere(true, true, false, true, false), false);
});

test('a display whose audio does not run hands its sounds to the main window: one owner, no gap', () => {
  for (const audio of [true, false, null]) {
    const main = playsHere(true, false, true, audio);
    const disp = playsHere(true, true, true, audio);
    assert.equal(Number(main) + Number(disp), 1, `display audio ${audio}: one owner`);
    // Running, or never said (an older display, storage blocked): the display, as before.
    assert.equal(disp, audio !== false, `display audio ${audio}`);
  }
  // The flip: the same value read by both windows moves the sound from one to the other.
  assert.deepEqual([playsHere(true, false, true, false), playsHere(true, true, true, false)], [true, false]);
  assert.deepEqual([playsHere(true, false, true, true), playsHere(true, true, true, true)], [false, true]);
  // "Play sounds in the display window" off, or the display closed: the main window, whatever its audio.
  for (const audio of [true, false, null]) {
    assert.equal(playsHere(false, false, true, audio), true);
    assert.equal(playsHere(false, true, true, audio), false);
    assert.equal(playsHere(true, false, false, audio), true);
  }
  assert.equal(soundOwner(true, true, false), 'main');
  assert.equal(soundOwner(true, true, true), 'display');
});

test("the display's audio state goes through localStorage: written by the display, read by the main window", () => {
  const m = new Map<string, string>();
  const store = { getItem: (k: string) => m.get(k) ?? null, setItem: (k: string, v: string) => void m.set(k, v) };
  assert.equal(readDisplayAudio(store), null, 'never said');
  writeDisplayAudio(store, true);
  assert.equal(m.get(DISPLAY_AUDIO_KEY), '1');
  assert.equal(readDisplayAudio(store), true);
  writeDisplayAudio(store, false);
  assert.equal(readDisplayAudio(store), false);
  // Storage blocked: never throws, and the display stays the owner (as before).
  const blocked = {
    getItem: () => {
      throw new Error('blocked');
    },
    setItem: () => {
      throw new Error('blocked');
    },
  };
  writeDisplayAudio(blocked, true);
  assert.equal(readDisplayAudio(blocked), null);
  assert.equal(readDisplayAudio(null), null);
});

test('the store follows the owner rule, the settings event and the mute-only command', () => {
  const store = readFileSync(new URL('../src/lib/stores/telemetryAlerts.svelte.ts', import.meta.url), 'utf8');
  // The display decides on its own audio state, the main window on what the display last wrote.
  assert.match(store, /private plays\(quiet: boolean\): boolean \{\s*const displayAudio = quiet \? this\.audioRunning : readDisplayAudio\(/);
  assert.match(store, /return playsHere\(this\.view\?\.settings\.sounds\.display \?\? null, quiet, this\.displayOpen, displayAudio, this\.lowest\);/);
  // A display counts only the ones below it, also when its mute button asks before DisplayApp
  // has said this is a display: with itself counted, display 2 alone would never play.
  assert.match(store, /const mine = isDisplayWindow\(window\.location\.search\) \? DISPLAY_SLOTS\.filter\(\(s\) => s < this\.slot\) : DISPLAY_SLOTS;/);
  assert.match(store, /writeDisplayAudio\(store, r, this\.slot\)/, 'the display writes every change of its audio');
  // The main window holds no audio at launch: made when a stream starts or an alert needs it, rested without a stream.
  const main = store.slice(store.indexOf('followInMain(): () => void {'), store.indexOf('followInDisplay(): () => void {'));
  assert.doesNotMatch(main, /prepare\(\)/, 'no audio context at launch');
  assert.match(store, /else if \(!active\) rest\(\);/);
  const app = readFileSync(new URL('../src/App.svelte', import.meta.url), 'utf8');
  assert.match(app, /telemetryAlerts\.setStreamActive\(/);
  assert.match(store, /onTelemetryAlerts\(\(e\) => \{\s*if \(e\.from !== me\) void this\.refresh\(\);/);
  assert.doesNotMatch(store, /setInterval/, 'no polling: the settings event updates both windows');
  assert.match(store, /telemetryApi\.muteAlerts\(!s\.sounds\.muted\)/, 'Mute sends the switch alone');
  assert.doesNotMatch(store, /sounds: \{ \.\.\.s\.sounds, muted/, 'never the whole cached settings for Mute');
});

test('the Rust samples carry plans: a rule, an event sound, the library', () => {
  const t = samples.telemetry_alert_test as TelemetryAlert;
  assert.deepEqual(t.plan, { tone: 'warn', speech: null, file: null, fallback_tone: 'warn', voice: null });
  const e = samples.telemetry_alert_test_event as TelemetryAlert;
  assert.equal(e.sound_only, true);
  assert.equal(e.rule, 'event:qt_route');
  assert.deepEqual(e.plan, { tone: 'rise', speech: null, file: null, fallback_tone: 'info', voice: null });
  const on = samples.telemetry_alerts_configure as TelemetryAlerts;
  assert.equal(on.settings.sounds.critical.kind, 'file');
  assert.equal(on.settings.sounds.volume, 80);
  assert.ok(on.event_sounds.some((x) => x.kind === 'qt_route' && x.label));
  assert.ok(!on.event_sounds.some((x) => x.kind === 'refinery_done'), 'a rule watches it');
  const lib = samples.telemetry_sound_import as { files: { format: string; duration_ms: number }[]; max_files: number };
  assert.deepEqual([lib.files[0]!.format, lib.files[0]!.duration_ms, lib.max_files], ['wav', 300, 32]);
});
