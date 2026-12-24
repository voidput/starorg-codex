// Undo and redo of the designer's editors (lib/designer/history.ts): 50 steps, typing in one field is one step.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { HISTORY_STEPS, canRedo, canUndo, record, redo, seal, startHistory, undo } from '../src/lib/designer/history.ts';

test('record, undo and redo walk the states; a new step clears redo', () => {
  let h = startHistory(0);
  assert.equal(canUndo(h), false);
  h = record(h, 1);
  h = record(h, 2);
  h = undo(h);
  assert.equal(h.now, 1);
  assert.equal(canRedo(h), true);
  h = redo(h);
  assert.equal(h.now, 2);
  h = undo(undo(h));
  assert.equal(h.now, 0);
  assert.equal(undo(h), h, 'nothing to undo: unchanged');
  h = record(h, 9);
  assert.equal(canRedo(h), false);
  assert.equal(record(h, 9), h, 'the same state is no step');
});

test('at least 50 steps are kept; the oldest fall off past the cap', () => {
  let h = startHistory(0);
  for (let i = 1; i <= 60; i++) h = record(h, i);
  assert.equal(HISTORY_STEPS, 50);
  assert.equal(h.past.length, 50);
  let n = 0;
  while (canUndo(h)) {
    h = undo(h);
    n++;
  }
  assert.equal(n, 50);
  assert.equal(h.now, 10);
});

test('typing in one field joins one step until sealed or another field', () => {
  let h = startHistory('');
  h = record(h, 'a', 'name');
  h = record(h, 'ab', 'name');
  h = record(h, 'abc', 'name');
  assert.equal(h.past.length, 1);
  assert.equal(undo(h).now, '');
  h = seal(h);
  h = record(h, 'abcd', 'name');
  assert.equal(h.past.length, 2);
  h = record(h, 'x', 'title');
  assert.equal(h.past.length, 3);
});
