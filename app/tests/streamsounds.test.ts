import test from 'node:test';
import assert from 'node:assert/strict';
import { migratedSounds, withRuleChoice } from '../src/lib/soundPlan.ts';
import { applyScope, forStream, isApart, linked, streamCount } from '../src/lib/streamSounds.ts';

const tone = (t: string) => ({ kind: 'tone', tone: t }) as const;
const base = () => withRuleChoice(migratedSounds(false), 'g_load', tone('siren'));

test('Both: the stream follows, and what was set apart stays', () => {
  const s = base();
  const a = applyScope(s, withRuleChoice(s, 'g_load', tone('ping')), 'both');
  assert.deepEqual(forStream(a).rules, { g_load: tone('ping') });
  assert.equal(streamCount(a), 0);
  const split = applyScope(a, withRuleChoice(forStream(a), 'g_load', tone('knock')), 'stream');
  const b = applyScope(split, withRuleChoice(split, 'g_load', tone('rise')), 'both');
  assert.deepEqual([b.rules.g_load, forStream(b).rules.g_load], [tone('rise'), tone('knock')]);
});

test('My sounds: the stream keeps playing what it played', () => {
  const s = base();
  for (const next of [
    withRuleChoice(s, 'g_load', tone('ping')),
    withRuleChoice(s, 'g_load', null),
    withRuleChoice(s, 'hull_half', { kind: 'silent' as const }),
    { ...s, warn: tone('chime') },
    { ...s, voice: 'butler' },
  ]) {
    const a = applyScope(s, next, 'pc');
    assert.equal(streamCount(a), 1);
    assert.deepEqual({ ...a, stream: null }, { ...next, stream: null }, 'the PC gets the edit');
    const { voice: was, ...before } = forStream(s);
    const { voice: now, ...after } = forStream(a);
    assert.deepEqual(after, before);
    assert.equal(now ?? 'system', was ?? 'system');
  }
  // A rule that followed its severity still follows the stream's severity.
  const a = applyScope(s, withRuleChoice(s, 'hull_half', tone('ping')), 'pc');
  assert.equal(a.stream.rules.hull_half, null);
  // Volumes and Mute are this PC's anyway.
  assert.equal(streamCount(applyScope(s, { ...s, volume: 20, muted: true }, 'pc')), 0);
});

test('Stream: this PC keeps its sounds; only the change is stored; Link again', () => {
  const s = base();
  let a = applyScope(s, withRuleChoice(forStream(s), 'g_load', null), 'stream');
  assert.deepEqual({ ...a, stream: null }, { ...s, stream: null });
  assert.deepEqual(a.stream.rules, { g_load: null });
  a = applyScope(a, { ...forStream(a), critical: tone('knock'), voice: 'santa' }, 'stream');
  assert.equal(streamCount(a), 3);
  assert.ok(isApart(a, 'rule:g_load') && isApart(a, 'critical') && isApart(a, 'voice') && !isApart(a, 'warn'));
  // A second edit replaces the first.
  a = applyScope(a, { ...forStream(a), critical: tone('fall') }, 'stream');
  assert.deepEqual(a.stream.critical, tone('fall'));
  a = linked(linked(a, 'rule:g_load'), 'voice');
  assert.equal(streamCount(a), 1);
  assert.deepEqual(linked(a, null), s);
});

test('A choice made equal on both sides follows again', () => {
  const s = base();
  const a = applyScope(s, withRuleChoice(s, 'g_load', tone('ping')), 'pc');
  assert.equal(streamCount(a), 1);
  assert.deepEqual(applyScope(a, withRuleChoice(a, 'g_load', tone('siren')), 'pc'), s);
  assert.deepEqual(applyScope(s, { ...forStream(s), voice: 'system' }, 'stream'), s);
});
