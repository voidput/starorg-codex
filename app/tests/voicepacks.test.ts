// Voice packs (docs/plans/specs/alert-sounds.md "Voice packs"): the bundled index, the picker's
// groups, the Test line, the default against the Rust constant, the playback step, a rule's own
// recorded voice (its Sound menu, resolution, fallback) and the no-silent stand-in tone. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { CATEGORY_LABEL, DEFAULT_VOICE, effectiveVoice, hasLine, sampleLine, SYSTEM_VOICE, voiceCredits, voiceGroups, voicePack, VOICE_PACKS } from '../src/lib/voicePacks.ts';
import { choiceKey, choiceLabel, DEFAULT_PREFS, migratedSounds, packLabel, packUnavailable, parseChoiceKey, planRule, playbackSteps, ruleVoiceGroups, toneInstead, toneInsteadText, voiceComboTone, withEventChoice, withRuleChoice } from '../src/lib/soundPlan.ts';
import type { TelemetryAlerts } from '../src/lib/contract/telemetry.ts';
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

test('a rule\'s Sound menu lists only the packs with a line for it, grouped as the Callout voice picker', () => {
  const g = ruleVoiceGroups('missile_incoming');
  assert.deepEqual(g.map((x) => x.label), ['Normal male', 'Normal female', 'Funny', 'Rude']);
  assert.deepEqual(g.flatMap((x) => x.packs.map((p) => p.id)), ['male', 'female', 'sedona', 'butler', 'gremlin', 'narrator', 'pirate', 'santa', 'surfer', 'rude']);
  // A rule only the full packs speak: The Butler and the other partial packs are not offered.
  const cold = ruleVoiceGroups('body_cold').flatMap((x) => x.packs.map((p) => p.id));
  assert.ok(cold.includes('santa') && !cold.includes('butler'));
  for (const id of cold) assert.ok(hasLine(id, 'body_cold'), id);
  // A rule no pack has a line for: no group at all.
  assert.deepEqual(ruleVoiceGroups('session_join'), []);
  // Explicit packs are marked, as in the picker.
  assert.equal(packLabel(voicePack('rude')!), 'Angry Al (explicit language)');
  assert.equal(packLabel(voicePack('santa')!), 'Santa');
  assert.equal(choiceLabel({ kind: 'voice', pack: 'santa' }), 'Santa');
  assert.equal(choiceLabel({ kind: 'tone_voice', tone: 'siren', pack: 'rude' }), 'Siren + Angry Al (explicit language)');
  assert.equal(choiceLabel({ kind: 'voice', pack: 'gone_pack' }), 'missing voice');
});

test('the tone of the "tone, then recorded voice" entries follows what the rule plays', () => {
  assert.equal(voiceComboTone(null, { kind: 'tone', tone: 'warn' }, 'warn'), 'warn');
  assert.equal(voiceComboTone({ kind: 'tone_speech', tone: 'siren' }, { kind: 'tone', tone: 'warn' }, 'warn'), 'siren');
  assert.equal(voiceComboTone({ kind: 'tone_voice', tone: 'chime', pack: 'santa' }, { kind: 'tone', tone: 'warn' }, 'warn'), 'chime');
  assert.equal(voiceComboTone({ kind: 'voice', pack: 'santa' }, { kind: 'silent' }, 'critical'), 'critical', 'no tone anywhere: the severity\'s');
});

test('a rule\'s own pack plays its line whatever the callout voice; no line or gone: the default', () => {
  const s = { ...migratedSounds(true), voice: 'butler' };
  const santa = withRuleChoice(s, 'body_cold', { kind: 'voice', pack: 'santa' });
  const p = planRule(santa, 'body_cold', 'warn', true, 'Getting cold', 'Body cold')!;
  assert.deepEqual(p, { tone: null, speech: 'Getting cold', file: null, fallback_tone: 'warn', voice: { pack: 'santa', rule: 'body_cold' } });
  const combo = withRuleChoice(s, 'body_cold', { kind: 'tone_voice', tone: 'pulse', pack: 'santa' });
  assert.equal(planRule(combo, 'body_cold', 'warn', true, 'Getting cold', 'x')!.tone, 'pulse');
  const dflt = planRule(s, 'body_cold', 'warn', true, 'Getting cold', 'x');
  for (const pack of ['butler', 'gone_pack']) {
    const own = withRuleChoice(s, 'body_cold', { kind: 'voice', pack });
    assert.ok(packUnavailable(own.rules.body_cold!, 'body_cold'), pack);
    assert.deepEqual(planRule(own, 'body_cold', 'warn', true, 'Getting cold', 'x'), dflt, `${pack}: the default`);
  }
  assert.equal(packUnavailable({ kind: 'voice', pack: 'santa' }, 'body_cold'), false);
  // Keys round-trip; malformed ones are refused.
  for (const c of [{ kind: 'voice', pack: 'santa' }, { kind: 'tone_voice', tone: 'siren', pack: 'santa' }] as const) assert.deepEqual(parseChoiceKey(choiceKey(c)), c);
  for (const bad of ['voice:', 'voice:a:b', 'tone_voice:siren', 'tone_voice::santa', 'tone_voice:siren:santa:x']) assert.equal(parseChoiceKey(bad), null, bad);
});

test('no silent alert: words with nothing before them carry the severity tone as a stand-in', () => {
  const s = { ...migratedSounds(false), warn: { kind: 'speech' } as const, voice: 'butler' };
  // Spoken alone, no Butler line: the speech step names the warn tone at the callouts' volume.
  const p = planRule(s, 'body_cold', 'warn', true, 'Getting cold', 'Body cold')!;
  const { steps } = playbackSteps(p, 'warn', { ...DEFAULT_PREFS, speech_volume: 50 });
  assert.deepEqual(steps, [{ kind: 'speech', text: 'Getting cold', volume: 0.5, fallback: 'warn', fallbackGain: 0.09 }]);
  // A tone already plays first: no stand-in.
  const t = planRule({ ...s, warn: { kind: 'tone_speech', tone: 'chime' } }, 'body_cold', 'warn', true, 'Getting cold', 'x')!;
  assert.equal((playbackSteps(t, 'warn', DEFAULT_PREFS).steps[1] as { fallback?: string }).fallback, undefined);
});

test('the Sounds hint counts the alerts that speak without a recorded line', () => {
  const rules = (JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8')).telemetry_alerts as TelemetryAlerts).rules;
  const butler = { ...migratedSounds(true), voice: 'butler' };
  const speaking = rules.filter((r) => r.enabled && r.sound !== null && r.speech);
  const want = speaking.filter((r) => !hasLine('butler', r.id)).length;
  assert.ok(want > 0);
  assert.deepEqual(toneInstead(butler, rules), { count: want, events: 0, pack: 'The Butler' });
  assert.equal(toneInsteadText(toneInstead(butler, rules)), `The Butler has no line for ${want} alerts and this computer has no speech voice: those play a tone instead.`);
  // This computer's voice: every speaking alert.
  assert.deepEqual(toneInstead({ ...butler, voice: null }, rules), { count: speaking.length, events: 0, pack: null });
  // A full pack per rule removes that rule from the count.
  const lacking = speaking.find((r) => !hasLine('butler', r.id) && hasLine('santa', r.id))!;
  const own = withRuleChoice(butler, lacking.id, { kind: 'voice', pack: 'santa' });
  assert.equal(toneInstead(own, rules)!.count, want - 1);
  // Tones only: nothing speaks, no count.
  assert.equal(toneInstead(migratedSounds(false), rules), null);
});

test('the hint counts spoken Game.log events and is never empty while something speaks', () => {
  const rules = (JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8')).telemetry_alerts as TelemetryAlerts).rules;
  // Severities tone only, one event spoken: the event counts (it never has a recorded line).
  const ev = withEventChoice(migratedSounds(false), 'qt_route', { kind: 'speech' });
  const t = toneInstead(ev, rules);
  assert.deepEqual(t, { count: 0, events: 1, pack: null });
  assert.equal(toneInsteadText(t), 'This computer has no speech voice, so 1 Game.log event set to speak plays a tone instead.');
  const both = toneInstead({ ...withEventChoice(ev, 'spawned', { kind: 'tone_speech', tone: 'rise' }), warn: { kind: 'speech' } }, rules)!;
  assert.equal(both.events, 2);
  assert.match(toneInsteadText(both), /^This computer has no speech voice, so \d+ alerts and 2 Game\.log events set to speak play a tone instead\.$/);
  assert.match(toneInsteadText({ ...both, pack: 'The Butler' }), /^The Butler has no line for \d+ alerts .* 2 Game\.log events set to speak play a tone too\.$/);
  // Nothing counts now (here: critical only and no critical rule speaks): still a plain line.
  assert.ok(toneInsteadText(null).includes('no speech voice'));
});

test('with "critical alerts only" the hint counts critical rules only, and no events', () => {
  const rules = (JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8')).telemetry_alerts as TelemetryAlerts).rules;
  const s = withEventChoice({ ...migratedSounds(true), voice: 'butler' }, 'qt_route', { kind: 'speech' });
  const all = toneInstead(s, rules)!;
  const crit = toneInstead({ ...s, critical_only: true }, rules);
  const want = rules.filter((r) => r.enabled && r.sound !== null && r.speech && r.severity === 'critical' && !hasLine('butler', r.id)).length;
  assert.ok(want > 0 && want < all.count);
  assert.deepEqual(crit, { count: want, events: 0, pack: 'The Butler' });
  // Only warn rules speak: nothing counts under critical only.
  const warnOnly = { ...migratedSounds(false), warn: { kind: 'speech' } as const, critical_only: true };
  assert.equal(toneInstead(warnOnly, rules), null);
});
