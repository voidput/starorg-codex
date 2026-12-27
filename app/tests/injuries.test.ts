// Injuries from Game.log in the cockpit (src/lib/injuries.ts, docs/plans/specs/telemetry-injuries.md):
// short words, tones, worst first, the age line and the screen reader's sentence. Synthetic values
// only. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { injuriesSpoken, injuryShort, injuryTone, injuryWord, reportedText, worstFirst } from '../src/lib/injuries.ts';
import type { GameLogInjury } from '../src/lib/contract/telemetry.ts';

const NOW = 1_798_000_000_000;
const row = (part: string, severity: string, tier: number | null, agoS: number, extra: Partial<GameLogInjury> = {}): GameLogInjury => ({
  part,
  part_text: part.replace('_', ' '),
  severity,
  severity_text: severity,
  tier,
  first_ms: NOW - agoS * 1000,
  last_ms: NOW - agoS * 1000,
  ...extra,
});

test('a part reads in short capitals with its tier; an unknown part in its own words', () => {
  assert.equal(injuryShort(row('torso', 'severe', 1, 0)), 'TORSO T1');
  assert.equal(injuryShort(row('left_arm', 'minor', 3, 0)), 'L ARM T3');
  assert.equal(injuryShort(row('right_leg', 'moderate', null, 0)), 'R LEG');
  assert.equal(injuryShort(row('other', 'severe', 2, 0, { part_text: 'Tail' })), 'TAIL T2');
});

test('severe is danger, moderate and an unknown word warn, minor has no tone; the word is always there too', () => {
  assert.equal(injuryTone('severe'), 'danger');
  assert.equal(injuryTone('moderate'), 'warn');
  assert.equal(injuryTone('other'), 'warn');
  assert.equal(injuryTone('minor'), null);
  assert.equal(injuryWord(row('head', 'minor', 3, 0)), 'minor');
  assert.equal(injuryWord(row('head', 'other', 2, 0, { severity_text: 'Critical' })), 'critical');
});

test('worst first: severity, then the lower tier, then the newest; not a list reads as none', () => {
  const list = [row('left_arm', 'minor', 3, 10), row('torso', 'moderate', 2, 50), row('head', 'severe', 1, 90), row('right_leg', 'moderate', 2, 5)];
  assert.deepEqual(worstFirst(list).map((i) => i.part), ['head', 'right_leg', 'torso', 'left_arm']);
  assert.deepEqual(worstFirst(null), []);
  assert.deepEqual(worstFirst(undefined), []);
});

test('the age is the newest notice, in minutes; the spoken line names every part', () => {
  const list = [row('torso', 'severe', 1, 300), row('left_arm', 'minor', 3, 125)];
  assert.equal(reportedText(list, NOW), '2 min ago');
  assert.equal(reportedText([row('head', 'minor', 3, 20)], NOW), 'just now');
  assert.equal(reportedText([row('head', 'minor', 3, 0, { last_ms: null })], NOW), null);
  assert.equal(injuriesSpoken(list, NOW), 'Injuries, last reported 2 min ago: torso severe, tier 1; left arm minor, tier 3');
});

test('the cockpit shows the line only with injuries, from Game.log, and not in a replay', () => {
  const cockpit = readFileSync(new URL('../src/components/telemetry/Cockpit.svelte', import.meta.url), 'utf8');
  assert.match(cockpit, /\{#if injuryList\.length\}\{@render injuryLine\(\)\}/);
  assert.match(cockpit, /from Game\.log/);
  const screen = readFileSync(new URL('../src/components/screens/TelemetryScreen.svelte', import.meta.url), 'utf8');
  assert.match(screen, /injuries=\{gamelogOn && !inReplay \?/);
});
