// Voice packs (docs/plans/specs/alert-sounds.md "Voice packs"): the bundled index, the picker's
// groups, the Test line, the default against the Rust constant, and the playback step. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { CATEGORY_LABEL, DEFAULT_VOICE, effectiveVoice, hasLine, sampleLine, SYSTEM_VOICE, voiceCredits, voiceGroups, voicePack, VOICE_PACKS } from '../src/lib/voicePacks.ts';
import { DEFAULT_PREFS, migratedSounds, planRule, playbackSteps } from '../src/lib/soundPlan.ts';
import { CREDITS } from '../src/lib/legal.ts';

const dir = new URL('../src/assets/voice/', import.meta.url);

test('the default matches Rust, is bundled and is never an explicit pack', () => {
  const rs = readFileSync(new URL('../../crates/starorg-core/src/telemetry/voice.rs', import.meta.url), 'utf8');
  assert.equal(rs.match(/pub const DEFAULT_VOICE: &str = "([a-z0-9_]+)";/)?.[1], DEFAULT_VOICE);
  assert.equal(rs.match(/pub const SYSTEM_VOICE: &str = "([a-z0-9_]+)";/)?.[1], SYSTEM_VOICE);
  // This computer's voice: nobody's callouts change on update, every pack is opt-in.
  assert.equal(DEFAULT_VOICE, SYSTEM_VOICE);
  assert.ok(!voicePack(DEFAULT_VOICE)?.explicit);
  assert.equal(effectiveVoice(null), DEFAULT_VOICE);
  assert.equal(effectiveVoice('gone'), DEFAULT_VOICE);
  assert.equal(effectiveVoice(SYSTEM_VOICE), SYSTEM_VOICE);
  assert.equal(effectiveVoice('butler'), 'butler');
});

test('the index lists every pack folder with exactly its lines', () => {
  const folders = readdirSync(dir, { withFileTypes: true }).filter((d) => d.isDirectory()).map((d) => d.name).sort();
  assert.deepEqual(VOICE_PACKS.map((p) => p.id), folders);
  for (const p of VOICE_PACKS) {
    const ogg = readdirSync(new URL(`${p.id}/`, dir)).filter((f) => f.endsWith('.ogg')).map((f) => f.slice(0, -4)).sort();
    assert.deepEqual(Object.keys(p.lines).sort(), ogg, p.id);
    assert.ok(p.category in CATEGORY_LABEL, p.id);
  }
});

test('the picker: groups in order, the Test line is one the pack has', () => {
  const g = voiceGroups();
  assert.deepEqual(g.map((x) => x.label), ['Normal male', 'Normal female', 'Funny', 'Rude']);
  assert.deepEqual(g[0]!.packs.map((p) => p.id), ['male']);
  assert.deepEqual(g[1]!.packs.map((p) => p.id), ['female', 'sedona']);
  assert.deepEqual(g[2]!.packs.map((p) => p.id), ['butler', 'gremlin', 'narrator', 'pirate', 'santa', 'surfer']);
  assert.deepEqual(g[3]!.packs.map((p) => p.id), ['rude']);
  assert.ok(g[3]!.packs.every((p) => p.explicit));
  for (const id of ['male', 'female', 'gremlin', 'narrator', 'santa', 'rude']) {
    for (const rule of ['missile_lock', 'missile_locked', 'missile_incoming']) assert.ok(hasLine(id, rule), `${id} ${rule}`);
  }
  for (const p of VOICE_PACKS) {
    const l = sampleLine(p.id)!;
    assert.ok(hasLine(p.id, l.rule), p.id);
    assert.equal(l.rule, 'missile_incoming');
  }
  assert.equal(sampleLine(SYSTEM_VOICE), null);
  assert.ok(CREDITS.some((c) => c.includes('ElevenLabs') && c.includes(voiceCredits())));
  assert.ok(voiceCredits().includes('Sedona'));
});

test('a pack line rides the speech step at the spoken-callouts volume; no line: plain speech', () => {
  const s = { ...migratedSounds(true), speech_volume: 50, voice: 'sedona' };
  const withLine = planRule(s, 'missile_incoming', 'critical', true, 'Missile inbound', 'Missile inbound')!;
  const { steps } = playbackSteps(withLine, 'critical', { ...DEFAULT_PREFS, speech_volume: 50 });
  assert.deepEqual(steps[1], { kind: 'speech', text: 'Missile inbound', volume: 0.5, voice: { pack: 'sedona', rule: 'missile_incoming' } });
  // The default (this computer's voice) has no lines: the words are spoken.
  const plain = planRule({ ...s, voice: null }, 'missile_incoming', 'critical', true, 'Missile inbound', 'Missile inbound')!;
  assert.equal(plain.voice, null);
  const noLine = planRule(s, 'missile_lock', 'warn', true, 'Lock warning', 'Lock warning')!;
  assert.deepEqual(playbackSteps(noLine, 'warn', DEFAULT_PREFS).steps[1], { kind: 'speech', text: 'Lock warning', volume: 1 });
  // Spoken callouts at 0: neither the line nor the words.
  assert.equal(playbackSteps(withLine, 'critical', { ...DEFAULT_PREFS, speech_volume: 0 }).steps.length, 1);
});
