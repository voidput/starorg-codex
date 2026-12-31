/** Reads that never pile up (lib/oneAtATime.ts). */
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { oneAtATime } from '../src/lib/oneAtATime.ts';

test('a hundred calls while one read runs make one more, and each sees what was there when it called', async () => {
  let there = 0;
  let seen = -1;
  let reads = 0;
  let running = 0;
  const read = oneAtATime(async () => {
    assert.equal(++running, 1, 'never two at once');
    reads++;
    const v = there;
    await new Promise((r) => setTimeout(r, 5));
    seen = v;
    running--;
  });
  const first = read();
  const rest: Promise<void>[] = [];
  for (let i = 1; i <= 100; i++) {
    there = i;
    rest.push(read());
  }
  await first;
  assert.equal(seen, 0);
  await Promise.all(rest);
  assert.deepEqual([seen, reads], [100, 2]);
  await read();
  assert.equal(reads, 3, 'and it goes on after that');
});

test('a read that fails does not stop the next one', async () => {
  let n = 0;
  const read = oneAtATime(async () => {
    if (++n === 1) throw new Error('no');
  });
  const first = read();
  const second = read();
  await assert.rejects(first);
  await second;
  assert.equal(n, 2);
});
