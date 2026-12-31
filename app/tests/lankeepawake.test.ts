// "Keep screen on" of the paired page (lib/remote/keepAwake.ts): the wake lock first, the
// silent video where there is none or it refuses, and the kept choice.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { KEEP_AWAKE_KEY, KeepAwake, SILENT_VIDEO, keepAwakeButton, readKeepAwake, writeKeepAwake, type VideoLike } from '../src/lib/remote/keepAwake.ts';

const video = (ok = true) => {
  const log: string[] = [];
  const v: VideoLike = {
    play: () => (ok ? (log.push('play'), Promise.resolve()) : Promise.reject(new Error('NotAllowedError'))),
    pause: () => void log.push('pause'),
    remove: () => void log.push('remove'),
  };
  return { v, log };
};

test('the wake lock is used where the browser has one', async () => {
  let released = 0;
  const { v, log } = video();
  const k = new KeepAwake({ wakeLock: { request: async () => ({ release: async () => void released++ }) }, video: () => v });
  assert.equal(await k.start(), true);
  assert.equal(k.how, 'lock');
  assert.deepEqual(log, []);
  await k.stop();
  assert.equal(k.how, 'off');
  assert.equal(released, 1);
});

test('plain http (no wake lock) and a refused lock fall back to the silent video', async () => {
  for (const wakeLock of [null, undefined, { request: () => Promise.reject(new Error('NotAllowedError')) }]) {
    const { v, log } = video();
    const k = new KeepAwake({ wakeLock, video: () => v });
    assert.equal(await k.start(), true);
    assert.equal(k.how, 'video');
    await k.stop();
    assert.deepEqual(log, ['play', 'pause', 'remove']);
    assert.equal(k.how, 'off');
  }
});

test('a browser that refuses both leaves it off and throws nothing', async () => {
  const k = new KeepAwake({ wakeLock: null, video: () => video(false).v });
  assert.equal(await k.start(), false);
  assert.equal(k.how, 'off');
  await k.stop();
});

test('starting twice holds one thing only', async () => {
  const made: string[][] = [];
  const k = new KeepAwake({ wakeLock: null, video: () => { const x = video(); made.push(x.log); return x.v; } });
  await k.start();
  await k.start();
  assert.deepEqual(made, [['play', 'pause', 'remove'], ['play']]);
});

test('the button, the kept choice and the video', () => {
  assert.deepEqual(keepAwakeButton('off'), { label: 'Keep screen on', pressed: false });
  for (const h of ['lock', 'video'] as const) assert.deepEqual(keepAwakeButton(h), { label: 'Screen stays on', pressed: true });
  const o: Record<string, string> = {};
  const store = { getItem: (k: string) => o[k] ?? null, setItem: (k: string, v: string) => void (o[k] = v), removeItem: (k: string) => void delete o[k] };
  assert.equal(readKeepAwake(store), false);
  writeKeepAwake(store, true);
  assert.equal(o[KEEP_AWAKE_KEY], '1');
  assert.equal(readKeepAwake(store), true);
  writeKeepAwake(store, false);
  assert.equal(readKeepAwake(store), false);
  assert.equal(readKeepAwake(null), false);
  // An MP4 written into the script: the page's policy allows media from data: only.
  assert.match(SILENT_VIDEO, /^data:video\/mp4;base64,[A-Za-z0-9+/]+=*$/);
  assert.equal(Buffer.from(SILENT_VIDEO.split(',')[1]!, 'base64').subarray(4, 8).toString(), 'ftyp');
  assert.match(readFileSync(new URL('../../crates/starorg-lan/src/reply.rs', import.meta.url), 'utf8'), /media-src data:;/);
  // Both bars of the paired page have the button.
  for (const f of ['RemoteBar', 'RemoteScreens']) assert.match(readFileSync(new URL(`../src/components/remote/${f}.svelte`, import.meta.url), 'utf8'), /<RemoteKeepAwake /);
});
