/** "Referenced by": the field path in words, and the mock's lookup as in the Rust one. */
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { fieldPath, places } from '../src/lib/backlinks.ts';

test('a pointer reads as fields, list places from 1', () => {
  assert.equal(fieldPath('/_RecordValue_/Components/3/loadout'), 'Components 4 > loadout');
  assert.equal(fieldPath('/_RecordValue_/a~1b/0/c~0d'), 'a/b 1 > c~d');
  assert.equal(fieldPath(null), '');
});

test('references, file links and plain ids count; the record itself does not', () => {
  const v = { _RecordId_: 'aa', _RecordValue_: { Maker: { _ref: 'BB', name: 'x' }, 'a/b': [{ _RecordPath_: 'p', _RecordId_: 'bb' }, 3, 'bb'] } };
  assert.deepEqual(places(v, 'bb'), { pointer: '/_RecordValue_/Maker', places: 3 });
  assert.deepEqual(places(v, 'aa'), { pointer: null, places: 0 });
  assert.deepEqual(places({ 'a/b': ['bb'] }, 'bb'), { pointer: '/a~1b/0', places: 1 });
});
