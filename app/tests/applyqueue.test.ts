// "Apply when game closes" and "Always apply automatically when needed" (spec
// docs/plans/specs/apply-on-game-close.md): the pure state machine the app store feeds every
// status read. The channel summaries come from the contract samples; the game "runs" by its
// game_running flag, as the mock backends set it. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { ApplyQueue, EXIT_SETTLE_MS, UPDATE_SETTLE_MS, attemptKey, autoTitle, feedQueue, notDoneTail, queueRefusal, queuedToast, type Decision, type InstallView } from '../src/lib/applyQueue.ts';
import type { ApplyState, ChannelSummary } from '../src/lib/contract/types.ts';

const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));
const base: ChannelSummary = {
  ...structuredClone(samples.overview_first_run.installs[0].channels[0]),
  channel: 'LIVE',
  set_up: true,
  game_running: false,
  foreign_file: false,
  foreign_tool: null,
  status: { state: 'applied' },
  change_key: 'k1',
};
const INST = 'inst-1';

/** A one-install world whose channels the test edits between reads. */
function world(...over: Partial<ChannelSummary>[]) {
  const channels = (over.length ? over : [{}]).map((o) => ({ ...structuredClone(base), ...o }));
  const installs: InstallView[] = [{ id: INST, channels }];
  const ch = (name = 'LIVE') => channels.find((c) => c.channel === name)!;
  return { installs, ch };
}

const STALE: ApplyState = { state: 'stale', reasons: ['profile'] };
const UPDATED: ApplyState = { state: 'stale', reasons: ['build'] };

function stepper(q: ApplyQueue, installs: InstallView[], opts: { auto?: boolean; ready?: boolean; busy?: boolean } = {}) {
  let now = 1_000_000;
  return (advance = 0, over: { auto?: boolean; busy?: boolean } = {}): Decision[] => {
    now += advance;
    return q.step({ now, installs, auto: over.auto ?? opts.auto ?? false, ready: opts.ready ?? true, busy: over.busy ?? opts.busy ?? false });
  };
}

/** Apply decisions without their attempt key (asserted on its own where it matters). */
const applies = (d: Decision[]) => d.filter((x) => x.kind === 'apply').map(({ key: _k, ...rest }) => rest);

test('queued while the game runs: applies once after the game has been gone a few seconds', () => {
  const { installs, ch } = world({ game_running: true, status: STALE });
  const q = new ApplyQueue();
  const step = stepper(q, installs);
  assert.deepEqual(step(), []);
  assert.equal(q.toggle(INST, 'LIVE'), true);
  assert.equal(q.isQueued(INST, 'LIVE'), true);
  assert.ok(q.armed(false), 'a queue: watch the game closely');
  assert.deepEqual(step(5_000), [], 'still running');
  ch().game_running = false;
  assert.deepEqual(step(5_000), [], 'just closed: waits for the settle');
  assert.ok(q.waiting());
  const d = step(EXIT_SETTLE_MS);
  assert.deepEqual(applies(d), [{ kind: 'apply', install: INST, channel: 'LIVE', trigger: 'game-closed', queued: true }]);
  assert.equal(d.length, 1);
  assert.equal(q.isQueued(INST, 'LIVE'), false, 'used up');
  assert.deepEqual(step(60_000), [], 'once');
});

test('a game that comes straight back does not count as closed', () => {
  const { installs, ch } = world({ game_running: true, status: STALE });
  const q = new ApplyQueue();
  const step = stepper(q, installs);
  step();
  q.toggle(INST, 'LIVE');
  ch().game_running = false;
  step(3_000);
  ch().game_running = true;
  assert.deepEqual(step(3_000), []);
  assert.deepEqual(step(EXIT_SETTLE_MS * 3), [], 'running again: no apply');
  assert.ok(q.isQueued(INST, 'LIVE'), 'still queued');
});

test('cancel: clicking again or any Apply by hand drops the queue', () => {
  const { installs, ch } = world({ game_running: true, status: STALE });
  const q = new ApplyQueue();
  const step = stepper(q, installs);
  step();
  q.toggle(INST, 'LIVE');
  assert.equal(q.toggle(INST, 'LIVE'), false, 'second click cancels');
  ch().game_running = false;
  step(1_000);
  assert.deepEqual(step(EXIT_SETTLE_MS), []);

  // Manual apply wins: queued, the game closes, the person applies by hand before the settle.
  ch().game_running = true;
  step(1_000);
  q.toggle(INST, 'LIVE');
  ch().game_running = false;
  step(1_000);
  q.manual(INST, 'LIVE');
  assert.deepEqual(step(EXIT_SETTLE_MS), [], 'the manual apply cancelled it');
});

test('one apply at a time: nothing while a job runs; it waits for the next read', () => {
  const { installs, ch } = world({ game_running: true, status: STALE });
  const q = new ApplyQueue();
  const step = stepper(q, installs);
  step();
  q.toggle(INST, 'LIVE');
  ch().game_running = false;
  step(1_000);
  assert.deepEqual(step(EXIT_SETTLE_MS, { busy: true }), [], 'busy: later');
  assert.equal(applies(step(1_000)).length, 1, 'then it runs');
});

test('queued but nothing to apply: says so and writes nothing; another tool: asks for Apply by hand', () => {
  const { installs, ch } = world({ game_running: true, status: { state: 'applied' } }, { channel: 'PTU', game_running: true, status: { state: 'changed-by-another-tool', tool: 'Other' }, foreign_file: true });
  const q = new ApplyQueue();
  const step = stepper(q, installs);
  step();
  q.toggle(INST, 'LIVE');
  q.toggle(INST, 'PTU');
  ch().game_running = false;
  ch('PTU').game_running = false;
  step(1_000);
  const d = step(EXIT_SETTLE_MS);
  assert.equal(applies(d).length, 0);
  assert.deepEqual(
    d.map((x) => (x.kind === 'note' ? [x.channel, x.tone, x.title, x.log, x.toast] : null)),
    [
      ['LIVE', 'info', 'Nothing to apply on LIVE', 'nothing-to-apply', true],
      ['PTU', 'warning', 'Not applied to PTU', 'another-tool', true],
    ],
    'a toast and an Activity line each (note_auto_apply)',
  );
});

test('setting off: never automatic, whatever happens', () => {
  const { installs, ch } = world({ game_running: true, status: UPDATED });
  const q = new ApplyQueue();
  const step = stepper(q, installs, { auto: false });
  step();
  ch().game_running = false;
  step(1_000);
  assert.deepEqual(step(EXIT_SETTLE_MS), [], 'game closed');
  ch().p4k_time = '2026-12-21T10:00:00Z';
  step(1_000);
  assert.deepEqual(step(UPDATE_SETTLE_MS), [], 'game updated');
  const fresh = new ApplyQueue();
  assert.deepEqual(stepper(fresh, installs, { auto: false })(), [], 'app start');
  assert.equal(q.armed(false), false);
});

test('always: at app start (once the settings are read), only stale set-up channels with the game closed', () => {
  const { installs } = world({ status: STALE }, { channel: 'PTU', status: { state: 'applied' } }, { channel: 'HOTFIX', status: STALE, game_running: true }, { channel: 'TECH', status: STALE, set_up: false });
  const q = new ApplyQueue();
  let now = 0;
  assert.deepEqual(q.step({ now, installs, auto: true, ready: false, busy: false }), [], 'settings not read yet');
  const d = q.step({ now: (now += 1_000), installs, auto: true, ready: true, busy: false });
  assert.deepEqual(applies(d), [{ kind: 'apply', install: INST, channel: 'LIVE', trigger: 'app-start', queued: false }]);
  assert.equal(d.length, 1);
  assert.deepEqual(q.step({ now: (now += 1_000), installs, auto: true, ready: true, busy: false }), [], 'once');
});

test('always: at game close when a re-apply is needed', () => {
  const { installs, ch } = world({ game_running: true, status: UPDATED });
  const q = new ApplyQueue();
  const step = stepper(q, installs, { auto: true });
  assert.deepEqual(step(), [], 'running at start: nothing');
  assert.ok(q.armed(true));
  ch().game_running = false;
  step(2_000);
  assert.deepEqual(applies(step(EXIT_SETTLE_MS)), [{ kind: 'apply', install: INST, channel: 'LIVE', trigger: 'game-closed', queued: false }]);
});

test('always: a game update while the app runs, once the files stop changing', () => {
  const { installs, ch } = world({ status: { state: 'applied' } });
  const q = new ApplyQueue();
  const step = stepper(q, installs, { auto: true });
  step();
  // The launcher writes Data.p4k: a new time on each read.
  Object.assign(ch(), { p4k_time: '2026-12-21T10:00:00Z', status: UPDATED, change_key: 'k2' });
  assert.deepEqual(step(10_000), []);
  ch().p4k_time = '2026-12-21T10:00:20Z';
  assert.deepEqual(step(10_000), [], 'still changing');
  assert.deepEqual(step(UPDATE_SETTLE_MS - 1), [], 'not settled');
  assert.deepEqual(applies(step(1)), [{ kind: 'apply', install: INST, channel: 'LIVE', trigger: 'game-updated', queued: false }]);
});

test('always: one attempt per (channel, build, change set); a new change set may try again', () => {
  const { installs, ch } = world({ game_running: true, status: STALE });
  const q = new ApplyQueue();
  const step = stepper(q, installs, { auto: true });
  const cycle = () => {
    ch().game_running = true;
    step(1_000);
    ch().game_running = false;
    step(1_000);
    return applies(step(EXIT_SETTLE_MS));
  };
  step();
  assert.equal(cycle().length, 1, 'first close: tried');
  // The apply failed: still stale with the same key.
  assert.ok(q.wasTried(attemptKey(INST, ch())));
  assert.equal(cycle().length, 0, 'second close: not again');
  assert.equal(cycle().length, 0, 'nor the third');
  ch().change_key = 'k-new';
  assert.equal(cycle().length, 1, 'settings changed: a new set');
  ch().build = { ...ch().build, change: (ch().build.change ?? 0) + 1 };
  assert.equal(cycle().length, 1, 'a new build: a new set');
});

test('always never applies over another tool or while the game runs', () => {
  const { installs, ch } = world({ status: { state: 'changed-by-another-tool', tool: null }, foreign_file: true });
  const q = new ApplyQueue();
  const first = stepper(q, installs, { auto: true })();
  assert.equal(applies(first).length, 0, 'another tool: never');
  assert.deepEqual(
    first.map((x) => (x.kind === 'note' ? [x.log, x.toast] : null)),
    [['another-tool', false]],
    'one Activity line, no toast (the header says another tool)',
  );
  ch().status = STALE;
  ch().foreign_file = false;
  ch().game_running = true;
  const q2 = new ApplyQueue();
  assert.deepEqual(stepper(q2, installs, { auto: true })(), [], 'running: never');
});

test('attempt key: without a backend key, the stale reasons and the last apply time stand in', () => {
  const c = { ...structuredClone(base), change_key: null, status: STALE };
  const a = attemptKey(INST, c);
  assert.equal(attemptKey(INST, { ...c, status: { state: 'stale', reasons: ['profile'] } }), a);
  assert.notEqual(attemptKey(INST, { ...c, status: { state: 'stale', reasons: ['profile', 'overrides'] } }), a);
  assert.notEqual(attemptKey(INST, { ...c, last_apply: { time: '2026-12-21T09:00:00Z', result: 'applied', changed: 1, warnings: 0, dropped: 0, duration_ms: 1 } }), a);
});

test('toast words say why it ran', () => {
  assert.equal(autoTitle('Applied to LIVE', 'game-closed'), 'Applied to LIVE automatically (game closed)');
  assert.equal(autoTitle('Applied to LIVE with 2 warnings', 'app-start'), 'Applied to LIVE automatically (app started) with 2 warnings');
  assert.equal(autoTitle('Not applied to LIVE', 'game-updated'), 'Not applied to LIVE (automatic apply: game updated)');
});

// --- Review fixes (AOC-1 .. AOC-9) -------------------------------------------------------

/** Game runs, closes, settles: what the queue decides at the settle. */
function closeCycle(step: ReturnType<typeof stepper>, ch: () => ChannelSummary, busy = false): Decision[] {
  ch().game_running = true;
  step(1_000);
  ch().game_running = false;
  step(1_000);
  return step(EXIT_SETTLE_MS, { busy });
}

test('always: a skip is not an attempt, the next game close tries again; a failure is', () => {
  const { installs, ch } = world({ game_running: true, status: STALE });
  const q = new ApplyQueue();
  const step = stepper(q, installs, { auto: true });
  step();
  const [first] = closeCycle(step, ch);
  assert.equal(first?.kind, 'apply');
  // The channel lock was held by a launch hook: skipped, nothing written, status still stale.
  q.settled((first as Extract<Decision, { kind: 'apply' }>).key, 'skipped');
  assert.equal(q.wasTried(attemptKey(INST, ch())), false);
  const [again] = closeCycle(step, ch);
  assert.equal(again?.kind, 'apply', 'tried again at the next close');
  q.settled((again as Extract<Decision, { kind: 'apply' }>).key, 'failed');
  assert.equal(applies(closeCycle(step, ch)).length, 0, 'a failure uses the attempt');
  assert.equal(applies(step(60_000)).length, 0, 'no timer retries: only a trigger');
});

test('always: an apply that never started (the app was busy) is not an attempt', () => {
  const { installs, ch } = world({ game_running: true, status: STALE });
  const q = new ApplyQueue();
  const step = stepper(q, installs, { auto: true });
  step();
  const [d] = closeCycle(step, ch);
  q.settled((d as Extract<Decision, { kind: 'apply' }>).key, null);
  assert.equal(applies(closeCycle(step, ch)).length, 1);
});

test('remove or restore by hand during the settle cancels the queue (any writing action wins)', () => {
  const { installs, ch } = world({ game_running: true, status: STALE });
  const q = new ApplyQueue();
  const step = stepper(q, installs);
  step();
  q.toggle(INST, 'LIVE');
  ch().game_running = false;
  step(1_000);
  // Remove changes by hand (the store calls manual() for every write with a target).
  q.manual(INST, 'LIVE');
  ch().status = { state: 'not-applied' };
  assert.deepEqual(step(8_000), [], 'the queued apply does not run over the removal');
  assert.equal(q.isQueued(INST, 'LIVE'), false);
});

test('always: an apply by hand during the settle also drops the pending automatic attempt', () => {
  const { installs, ch } = world({ game_running: true, status: STALE });
  const q = new ApplyQueue();
  const step = stepper(q, installs, { auto: true });
  step();
  q.toggle(INST, 'LIVE');
  ch().game_running = false;
  step(1_000);
  q.manual(INST, 'LIVE');
  // The manual apply failed: still stale with the same key.
  assert.deepEqual(step(EXIT_SETTLE_MS), []);
  assert.deepEqual(step(EXIT_SETTLE_MS), [], 'no automatic retry right after the manual apply');
  assert.equal(q.waiting(), false);
});

test('a queued apply that waits for a free moment still shows as queued and can be cancelled', () => {
  const { installs, ch } = world({ game_running: true, status: STALE });
  const q = new ApplyQueue();
  const step = stepper(q, installs);
  step();
  q.toggle(INST, 'LIVE');
  ch().game_running = false;
  step(1_000);
  assert.deepEqual(step(EXIT_SETTLE_MS, { busy: true }), [], 'a job runs');
  assert.equal(q.isQueued(INST, 'LIVE'), true, 'still shown as queued');
  assert.deepEqual(q.queuedKeys(), [`${INST}/LIVE`]);
  assert.equal(q.toggle(INST, 'LIVE'), false, 'a click cancels it');
  assert.deepEqual(step(1_000), [], 'and it does not run');
});

test('setting turned off after an entry became due: nothing automatic', () => {
  const { installs, ch } = world({ game_running: true, status: STALE });
  const q = new ApplyQueue();
  const step = stepper(q, installs, { auto: true });
  step();
  ch().game_running = false;
  step(1_000);
  assert.deepEqual(step(EXIT_SETTLE_MS, { busy: true }), [], 'due, but busy');
  assert.deepEqual(step(1_000, { auto: false }), [], 'switched off: dropped');
});

test('a queued entry whose game comes back after the settle but before its turn waits again', () => {
  const { installs, ch } = world({ game_running: true, status: STALE });
  const q = new ApplyQueue();
  const step = stepper(q, installs);
  step();
  q.toggle(INST, 'LIVE');
  ch().game_running = false;
  step(1_000);
  step(EXIT_SETTLE_MS, { busy: true });
  ch().game_running = true;
  assert.deepEqual(step(1_000), [], 'back: not applied');
  assert.equal(q.isQueued(INST, 'LIVE'), true, 'queued for the next exit');
  ch().game_running = false;
  step(1_000);
  assert.equal(applies(step(EXIT_SETTLE_MS)).length, 1);
});

test('a file change before the first read with settings is not a game update', () => {
  const { installs, ch } = world({ status: STALE });
  const q = new ApplyQueue();
  let now = 0;
  q.step({ now, installs, auto: true, ready: false, busy: false });
  ch().p4k_time = '2026-12-21T10:00:00Z';
  q.step({ now: (now += 1_000), installs, auto: true, ready: false, busy: false });
  const d = q.step({ now: (now += 1_000), installs, auto: true, ready: true, busy: false });
  assert.deepEqual(applies(d).map((x) => x.trigger), ['app-start'], 'the app-start check, not a game update');
  assert.equal(q.waiting(), false, 'no update pending');
});

test('WHERE TO GET left for later: one more try per change set, not one per game close', () => {
  const { installs, ch } = world({ game_running: true, status: { state: 'stale', reasons: ['where to get'] } });
  const q = new ApplyQueue();
  const step = stepper(q, installs, { auto: true });
  step();
  assert.equal(applies(closeCycle(step, ch)).length, 1);
  // Applied, and the datasets are still not ready: a new last-apply time, the same reason.
  ch().last_apply = { time: '2026-12-21T11:00:00Z', result: 'applied', changed: 1, warnings: 0, dropped: 0, duration_ms: 1 };
  assert.equal(applies(closeCycle(step, ch)).length, 0, 'not again');
});

test('store glue: nothing before the first run is over, while the wizard is open, or while busy', () => {
  const { installs, ch } = world({ game_running: true, status: STALE });
  const view = (over: Partial<Parameters<typeof feedQueue>[1]> = {}) => ({ now: 0, overview: { first_run: false, installs }, wizard: false, settingsRead: true, auto: true, busy: false, job: false, ...over });
  assert.deepEqual(feedQueue(new ApplyQueue(), view({ overview: null })), []);
  assert.deepEqual(feedQueue(new ApplyQueue(), view({ overview: { first_run: true, installs } })), []);
  const q = new ApplyQueue();
  feedQueue(q, view());
  ch().game_running = false;
  feedQueue(q, view({ now: 1_000 }));
  assert.deepEqual(feedQueue(q, view({ now: 1_000 + EXIT_SETTLE_MS, wizard: true })), [], 'wizard open');
  assert.deepEqual(feedQueue(q, view({ now: 2_000 + EXIT_SETTLE_MS, job: true })), [], 'a job runs: busy');
  assert.deepEqual(feedQueue(q, view({ now: 3_000 + EXIT_SETTLE_MS, busy: true })), [], 'a write runs: busy');
  assert.equal(applies(feedQueue(q, view({ now: 4_000 + EXIT_SETTLE_MS }))).length, 1, 'then it runs');
  // An unchanged overview read again still counts (the settle is over two reads).
  const q2 = new ApplyQueue();
  q2.toggle(INST, 'LIVE');
  feedQueue(q2, view({ now: 10_000, auto: false }));
  assert.equal(applies(feedQueue(q2, view({ now: 10_000 + EXIT_SETTLE_MS, auto: false }))).length, 1);
});

test('queue words: another tool is not queued; unsaved edits are named; skip or failure tail', () => {
  assert.equal(queueRefusal({ channel: 'LIVE', set_up: true, foreign_file: false, status: { state: 'stale', reasons: ['profile'] } }), null);
  assert.match(queueRefusal({ channel: 'LIVE', set_up: true, foreign_file: true, status: { state: 'applied' } })!.detail, /Another tool's text file/);
  assert.ok(queueRefusal({ channel: 'LIVE', set_up: false, foreign_file: false, status: { state: 'not-applied' } }));
  assert.doesNotMatch(queuedToast('LIVE', null).detail, /unsaved/);
  assert.match(queuedToast('LIVE', 'Enhancements').detail, /Enhancements has unsaved changes/);
  assert.match(notDoneTail('skipped', true), /tried again at the next/);
  assert.match(notDoneTail('skipped', false), /queue it again/);
  assert.match(notDoneTail('failed', true), /not tried again .* while the app runs/);
});
