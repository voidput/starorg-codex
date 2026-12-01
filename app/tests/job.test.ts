// Job progress wording (src/lib/job.ts). Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { elapsedText, jobAria } from '../src/lib/job.ts';

test('elapsed time reads as minutes and seconds', () => {
  assert.equal(elapsedText(0), '0:00');
  assert.equal(elapsedText(7_900), '0:07');
  assert.equal(elapsedText(65_000), '1:05');
  assert.equal(elapsedText(3_725_000), '1:02:05');
  assert.equal(elapsedText(-5), '0:00');
});

test('the bar is announced with its step and detail', () => {
  const job = { label: 'Reading mining data', step: 4, steps: 5 };
  assert.equal(jobAria(job), 'Reading mining data, step 4 of 5');
  assert.equal(jobAria({ ...job, detail: 'bodies: reading the game files (2 read)' }), 'Reading mining data, step 4 of 5, bodies: reading the game files (2 read)');
  assert.equal(jobAria({ ...job, detail: null }), 'Reading mining data, step 4 of 5');
});
