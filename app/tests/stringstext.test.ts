// Strings grid Text column: word diff, display pieces, excerpt. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { excerptStart, firstChange, markHits, sliceFrom, textLines, tokens, toPieces, wordDiff, type Piece } from '../src/lib/stringsText.ts';

const join = (ps: Piece[]) => ps.map((p) => p.t).join('');
const ops = (ps: Piece[], op: string) => ps.filter((p) => p.op === op).map((p) => p.t);

test('tokens keep escapes and tags whole', () => {
  assert.deepEqual(tokens('A b\\nC <EM4>x</EM4>'), ['A', ' ', 'b', '\\n', 'C', ' ', '<EM4>', 'x', '</EM4>']);
  assert.deepEqual(tokens(''), []);
});

test('an appended stats block is one addition; the original has no removal', () => {
  const d = wordDiff('Sample hull 1.\\nSecond line.', 'Sample hull 1.\\nSecond line.\\n\\n--- STATS ---');
  assert.deepEqual(
    d.before.map((s) => s.op),
    ['same'],
  );
  assert.equal(d.after.at(-1)!.op, 'add');
  assert.equal(d.after.at(-1)!.t, '\\n\\n--- STATS ---');
});

test('a replaced word is struck in the original and marked in the result', () => {
  const d = wordDiff('Sample Cooler 1', 'Sample Cooler 1 (keep spare)');
  assert.deepEqual(d.after.map((s) => s.op), ['same', 'add']);
  const r = wordDiff('Reward: 100 aUEC', 'Reward: 250 aUEC');
  assert.deepEqual(r.before, [{ t: 'Reward: ', op: 'same' }, { t: '100', op: 'del' }, { t: ' aUEC', op: 'same' }]);
  assert.deepEqual(r.after, [{ t: 'Reward: ', op: 'same' }, { t: '250', op: 'add' }, { t: ' aUEC', op: 'same' }]);
});

test('a lone space between two changed words joins them', () => {
  const d = wordDiff('one two three four', 'one six seven four');
  assert.deepEqual(d.after.map((s) => [s.op, s.t]), [['same', 'one '], ['add', 'six seven'], ['same', ' four']]);
  assert.deepEqual(d.before.map((s) => [s.op, s.t]), [['same', 'one '], ['del', 'two three'], ['same', ' four']]);
});

test('very long middles fall back to one replace', () => {
  const a = Array.from({ length: 400 }, (_, i) => `a${i}`).join(' ');
  const b = Array.from({ length: 400 }, (_, i) => `b${i}`).join(' ');
  const d = wordDiff(a, b);
  assert.equal(d.before.length, 1);
  assert.equal(d.before[0]!.op, 'del');
  assert.equal(d.after[0]!.op, 'add');
});

test('pieces drop tags, carry emphasis and split line breaks', () => {
  const ps = toPieces([
    { t: 'Title <EM4>[B', op: 'same' },
    { t: 'P]</EM4>\\nNext', op: 'add' },
  ]);
  assert.deepEqual(
    ps.map((p) => [p.t, p.op, p.em, p.nl]),
    [
      ['Title ', 'same', null, false],
      ['[B', 'same', 4, false],
      ['P]', 'add', 4, false],
      ['↵', 'add', null, true],
      ['Next', 'add', null, false],
    ],
  );
});

test('search hits split pieces and ignore line breaks', () => {
  const ps = markHits(toPieces([{ t: 'Sample hull\\nhull two', op: 'same' }]), 'HULL');
  assert.deepEqual(
    ps.map((p) => [p.t, p.hit]),
    [
      ['Sample ', false],
      ['hull', true],
      ['↵', false],
      ['hull', true],
      [' two', false],
    ],
  );
  assert.equal(markHits(ps, '  '), ps);
});

test('slice and first change use plain offsets', () => {
  const ps = toPieces([
    { t: 'abc ', op: 'same' },
    { t: 'def', op: 'add' },
  ]);
  assert.equal(firstChange(ps), 4);
  assert.equal(join(sliceFrom(ps, 2)), 'c def');
  assert.equal(firstChange(toPieces([{ t: 'x', op: 'same' }])), -1);
});

test('the excerpt starts at a word about 24 characters before a far change', () => {
  const plain = 'word '.repeat(30);
  assert.equal(excerptStart(plain, 20, 70), 0);
  assert.equal(excerptStart(plain, -1, 70), 0);
  const s = excerptStart(plain, 120, 70);
  assert.ok(s > 0 && s <= 96 && plain[s - 1] === ' ');
});

test('text lines: unchanged, changed and excerpted', () => {
  const u = textLines('Same text', 'Same text');
  assert.equal(u.changed, false);
  assert.deepEqual(u.was, []);
  assert.equal(join(u.now), 'Same text');

  const long = 'Synthetic hull 72. A test ship description that goes on for quite a while.\\nSecond line.';
  const c = textLines(long, `${long}\\n\\n--- STATS ---\\nRole: Test Fighter`, { cols: 40 });
  assert.equal(c.changed, true);
  assert.equal(c.cut, true);
  assert.deepEqual(ops(c.now, 'add').join(''), '↵↵--- STATS ---↵Role: Test Fighter');
  // Both lines start at the same word.
  assert.equal(c.now[0]!.t.split(' ')[0], c.was[0]!.t.split(' ')[0]);
  assert.equal(ops(c.was, 'del').length, 0);

  const full = textLines(long, `${long} more`, { cols: 40, excerpt: false });
  assert.equal(full.cut, false);
  assert.ok(join(full.now).startsWith('Synthetic'));
});
