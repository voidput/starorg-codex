// Live telemetry: the displayinfo line (docs/plans/specs/telemetry-displayinfo.md). The frame's
// game.debug values as the TS snapshot reads them, the "This PC" items, the note when frames
// carry none, and the hero while waiting with the line missing. Synthetic data only.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { shardShort, snapshotFromRaw, statusHero } from '../src/lib/telemetry.ts';
import { perfItems, perfMissingNote } from '../src/lib/session.ts';

test('the snapshot reads game.debug: none without the block, 0 is no value, never the server fps', () => {
  assert.equal(snapshotFromRaw({ actor: { state: {} } }).perf, null);
  assert.equal(snapshotFromRaw({ game: { state: 'GAME_STATE_IN_GAME' } }).perf, null);
  const p = snapshotFromRaw({ game: { debug: { fps: 59.94, frame_time_ms: 16.68, gpu_ms: 12.04, shard_id: 'test_euw1a_1_007', server: { fps: 30 } } } }).perf!;
  assert.deepEqual(p, { fps: 59.9, frame_time_ms: 16.7, gpu_ms: 12, shard_id: 'test_euw1a_1_007', shard_short: 'EUW1A · 007' });
  const zero = snapshotFromRaw({ game: { debug: { fps: 0, frame_time_ms: -1, gpu_ms: 1e31, shard_id: '', server: { fps: 30 } } } }).perf!;
  assert.deepEqual(zero, { fps: null, frame_time_ms: null, gpu_ms: null, shard_id: null, shard_short: null });
});

test('shardShort matches the Rust short form', () => {
  assert.equal(shardShort('ptu_use1b_13248297_020'), 'USE1B · 020');
  assert.equal(shardShort('pub_euw1a'), 'EUW1A');
  assert.equal(shardShort('solo'), 'SOLO');
});

test('perfItems: each value only when present; the shard only when Game.log names none', () => {
  assert.deepEqual(perfItems(null, null), []);
  const perf = { fps: 59.6, frame_time_ms: 16.75, gpu_ms: null, shard_id: 'test_use1b_1_001', shard_short: 'USE1B · 001' };
  const items = perfItems(perf, null);
  assert.deepEqual(
    items.map((i) => [i.id, i.label, i.text]),
    [
      ['fps', 'Your fps', '60 fps'],
      ['frame', 'Frame time', '16.8 ms'],
      ['shard', 'Shard', 'USE1B · 001'],
    ],
  );
  assert.ok(!items.some((i) => /server/i.test(i.label)), 'client fps is not the server fps');
  assert.deepEqual(
    perfItems(perf, 'test_use1b_1_002').map((i) => i.id),
    ['fps', 'frame'],
    'the Game.log shard wins',
  );
});

test('perfMissingNote: only when frames come without values, never for the user\'s own value', () => {
  assert.equal(perfMissingNote(true, true, 'set'), null);
  assert.equal(perfMissingNote(false, false, 'missing'), null);
  assert.equal(perfMissingNote(false, true, 'other'), null);
  assert.equal(perfMissingNote(false, true, null), null);
  assert.match(perfMissingNote(false, true, 'set')!, /next game start/);
  assert.match(perfMissingNote(false, true, 'missing')!, /Settings, then restart the game/);
  assert.match(perfMissingNote(false, true, 'no-file')!, /Settings/);
});

test('statusHero: a missing displayinfo line is named while waiting, with the Settings button', () => {
  const plain = statusHero('waiting', 'set', undefined, 'set')!;
  assert.equal(plain.action, null);
  for (const d of ['missing', 'no-file'] as const) {
    const h = statusHero('waiting', 'set', undefined, d)!;
    assert.equal(h.title, 'Waiting for the game');
    assert.equal(h.action, 'settings');
    assert.match(h.detail, /displayinfo/);
  }
  // The user's own value is theirs; the telemetry line missing still comes first.
  assert.equal(statusHero('waiting', 'set', undefined, 'other')!.action, null);
  assert.equal(statusHero('waiting', 'missing', undefined, 'missing')!.title, 'One line is missing in USER.cfg');
  // Other phases do not change.
  assert.equal(statusHero('no_frames', 'set', undefined, 'missing')!.action, null);
});
