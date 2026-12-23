// Stale statuses in words: the app's `staleExplain` (lib/messages) says exactly what the CLI's
// `status` says (core `apply::explain_stale`) for every case of contract/stale.gen.json, which
// the Rust test `stale_words_match_the_committed_file` writes from the core. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { OWN_REASONS, staleExplain } from '../src/lib/messages.ts';
import type { StaleDetail } from '../src/lib/contract/types.ts';

interface Case {
  reasons: string[];
  detail: StaleDetail;
  expected: { title: string; lines: { reason: string; text: string; notes: string[] }[]; closing: string };
}
const cases: Case[] = JSON.parse(readFileSync(new URL('../src/lib/contract/stale.gen.json', import.meta.url), 'utf8'));

test('the app words every stale case as the CLI does', () => {
  assert.ok(cases.length >= 15);
  for (const c of cases) assert.deepEqual(staleExplain(c.reasons, c.detail), c.expected, c.reasons.join(', '));
});

test('"your changes" only when the player changed something', () => {
  for (const c of cases) {
    const own = c.reasons.some((r) => OWN_REASONS.includes(r));
    assert.equal(c.expected.title === 'Re-apply to use your changes', own, c.reasons.join(', '));
  }
});

test('no detail (an older backend): the words without numbers', () => {
  const t = staleExplain(['enhancer update', 'owned blueprints', 'patches'], null);
  assert.equal(t.title, 'Re-apply: this version writes new text');
  assert.deepEqual(
    t.lines.map((l) => l.text),
    [
      'This app version writes different text.',
      'Your owned blueprints changed, so the [Owned], [Missing] and [BP Owned] tags may change.',
      'The text fixes (patches) changed: updated, added, removed or switched on or off.',
    ],
  );
  assert.doesNotMatch(JSON.stringify(t), /\d/);
  assert.equal(t.closing, 'The game shows the old text until you re-apply.');
  // The summary's builds still name the build.
  const b = staleExplain(['build'], null, { build_was: 1, build_now: 2, game_was: '4.10.0', game_now: '4.10.1' });
  assert.equal(b.title, 'Re-apply: the game updated to build 2');
});

test('rollback or unknown build: not called an update', () => {
  assert.equal(staleExplain(['build'], null, { build_was: 5, build_now: 2 }).title, 'Re-apply: the game build is now 2');
  assert.equal(staleExplain(['build'], null).title, 'Re-apply: the game build changed');
});

test('notes under a line are unique (list keys)', () => {
  for (const c of cases) for (const l of c.expected.lines) assert.equal(new Set(l.notes).size, l.notes.length, l.text);
});
