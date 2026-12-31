// "Open the display when the game starts" (src/lib/displayAutoOpen.ts): the pure rules, fed one
// read at a time as the main window does; "in the world"; the background hold and its reasons
// (src/lib/streamHolds.ts); the check interval; the saved choices. Synthetic reads only.
// Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { autoWhat, parseAutoWhat,
  AUTO_OPEN_START,
  CHECK_EVERY_DEFAULT,
  DISPLAY_AUTO_CLOSE_KEY,
  DISPLAY_AUTO_EVERY_KEY,
  DISPLAY_AUTO_OPEN_KEY,
  DISPLAY_AUTO_TRIGGER_KEY,
  HANDOVER_MS,
  HIDDEN_READ_MS,
  SERVER_SETTLE_MS,
  SHARD_WAIT_MS,
  autoHoldFailed,
  autoOpenFailed,
  autoOpenStep,
  autoSwitchOn,
  backgroundNote,
  onServer,
  parseAutoSwitch,
  parseCheckEvery,
  parseTrigger,
  statusReadEveryMs,
  type AutoOpenAction,
  type AutoOpenReading,
  type AutoOpenState,
} from '../src/lib/displayAutoOpen.ts';
import { StreamHolds, countsAsUserStop, liveStartNeeded } from '../src/lib/streamHolds.ts';

const base: AutoOpenReading = { openOn: true, closeOn: false, trigger: 'start', telemetry: true, running: false, displayOpen: false, replay: false, inWorld: false, gamelogOn: false, shard: false, userStops: 0, now: 0 };

/** Feed reads in order (each 1 s after the last unless `now` is given); the actions per read. */
function run(reads: Partial<AutoOpenReading>[], start: AutoOpenState = AUTO_OPEN_START, from = 0): { actions: AutoOpenAction[][]; state: AutoOpenState } {
  let state = start;
  let now = from;
  const actions: AutoOpenAction[][] = [];
  for (const r of reads) {
    now = r.now ?? now + 1000;
    const out = autoOpenStep(state, { ...base, ...r, now });
    state = out.state;
    actions.push(out.actions);
  }
  return { actions, state };
}
const flat = (a: AutoOpenAction[][]) => a.map((x) => x.join('+') || '-');
const step = (s: AutoOpenState, r: Partial<AutoOpenReading>) => autoOpenStep(s, { ...base, ...r });

// ---- "As soon as the game starts" -------------------------------------------------------------

test('start: no game at app start: nothing, then the start opens once', () => {
  assert.deepEqual(flat(run([{}, {}, { running: true }, { running: true }, { running: true }]).actions), ['-', '-', 'open', '-', '-']);
});

test('start: app starts while the game already runs: opens once', () => {
  assert.deepEqual(flat(run([{ running: true }, { running: true }, { running: true, displayOpen: true }]).actions), ['open', '-', '-']);
});

test('start: switch or Live telemetry off as the game starts: no open, none later that session', () => {
  assert.deepEqual(flat(run([{}, { running: true, openOn: false }, { running: true }]).actions), ['-', '-', '-']);
  assert.deepEqual(flat(run([{}, { running: true, telemetry: false }, { running: true }]).actions), ['-', '-', '-']);
});

test('start: display already open: no second open, and not ours to close', () => {
  assert.deepEqual(flat(run([{ displayOpen: true }, { running: true, displayOpen: true }, { displayOpen: true, closeOn: true }]).actions), ['-', '-', '-']);
});

test('start: closed by hand: not reopened until the game stops and starts again', () => {
  const r = run([{}, { running: true }, { running: true, displayOpen: true }, { running: true }, { running: true }]);
  assert.deepEqual(flat(r.actions), ['-', 'open', '-', '-', '-']);
  assert.equal(r.state.closedByHand, true);
  assert.deepEqual(flat(run([{}, { running: true }], r.state, 10_000).actions), ['-', 'open']);
});

test('start: the open answer arriving late does not open twice', () => {
  assert.deepEqual(flat(run([{}, { running: true }, { running: true }, { running: true, displayOpen: true }]).actions), ['-', 'open', '-', '-']);
});

test('close on exit: only a display these rules opened, only when the game process ends', () => {
  const o = run([{}, { running: true, closeOn: true }, { running: true, closeOn: true, displayOpen: true }]);
  assert.deepEqual(step(o.state, { closeOn: true, displayOpen: true, now: 9000 }).actions, ['close']);
  assert.deepEqual(step(o.state, { closeOn: false, displayOpen: true, now: 9000 }).actions, []);
  const byHand = run([{}, { running: true, openOn: false, displayOpen: true }]);
  assert.deepEqual(step(byHand.state, { closeOn: true, displayOpen: true, now: 9000 }).actions, []);
  // A server disconnect (game still running, off the server) closes nothing.
  assert.deepEqual(step(o.state, { closeOn: true, running: true, displayOpen: true, now: 9000 }).actions, []);
});

test('ours closed by hand and reopened by hand is no longer ours; a failed open forgets it was ours', () => {
  assert.equal(run([{}, { running: true }, { running: true, displayOpen: true }, { running: true }, { running: true, displayOpen: true }]).state.openedByUs, false);
  const o = run([{}, { running: true }]);
  assert.equal(o.state.openedByUs, true);
  assert.equal(autoOpenFailed(o.state).openedByUs, false);
});

// ---- "When I am in the game on a server" -----------------------------------------------------

const srv: Partial<AutoOpenReading> = { trigger: 'server' };
/** Waiting on a server with the hold taken (game started at 1 s). */
const waiting = () => run([{ ...srv, now: 0 }, { ...srv, running: true, now: 1000 }]).state;

test('a set of phones and tablets only: no display comes, so the background hold is let go and nothing opens twice', () => {
  const world = { ...srv, running: true, inWorld: true };
  const o = run([{ ...world, now: 2000 }, { ...world, now: 2000 + SERVER_SETTLE_MS }], waiting());
  assert.deepEqual(flat(o.actions), ['-', 'open']);
  const after = run([{ ...world, now: 9000 }, { ...world, now: 60_000 }], autoOpenFailed(o.state));
  assert.deepEqual(flat(after.actions), ['release', '-']);
  assert.equal(after.state.openedByUs, false);
  assert.match(readFileSync(new URL('../src/lib/stores/displayAutoOpen.svelte.ts', import.meta.url), 'utf8'), /if \(!opened\.length\) \{\s*st = autoOpenFailed\(st\);/);
});

test('server: the game starts: the main window holds the stream in the background, no open yet', () => {
  const r = run([{ ...srv }, { ...srv, running: true }, { ...srv, running: true }]);
  assert.deepEqual(flat(r.actions), ['-', 'hold', '-']);
  assert.equal(r.state.holding, true);
});

test('server: menu and loading (not in the world) never open', () => {
  const r = run([{ ...srv }, { ...srv, running: true }, ...Array.from({ length: 30 }, () => ({ ...srv, running: true, inWorld: false }))]);
  assert.ok(r.actions.every((a) => !a.includes('open')));
});

test('server: in the world for 2 s opens once, then the hold is let go after the hand-over', () => {
  const a = step(waiting(), { ...srv, running: true, inWorld: true, now: 3000 });
  assert.deepEqual(a.actions, []);
  assert.equal(a.recheckMs, SERVER_SETTLE_MS);
  const b = step(a.state, { ...srv, running: true, inWorld: true, now: 3000 + SERVER_SETTLE_MS });
  assert.deepEqual(b.actions, ['open']);
  const c = step(b.state, { ...srv, running: true, inWorld: true, now: 6000 });
  assert.deepEqual(c.actions, []);
  const d = step(c.state, { ...srv, running: true, inWorld: true, displayOpen: true, now: 7000 });
  assert.deepEqual(d.actions, []);
  assert.equal(d.recheckMs, HANDOVER_MS);
  const e = step(d.state, { ...srv, running: true, inWorld: true, displayOpen: true, now: 7000 + HANDOVER_MS });
  assert.deepEqual(e.actions, ['release']);
  assert.deepEqual(step(e.state, { ...srv, running: true, inWorld: true, displayOpen: true, now: 20_000 }).actions, []);
});

test('server: a blip shorter than 2 s does not open (the settle starts again)', () => {
  const r = run([{ ...srv, running: true, inWorld: true, now: 2000 }, { ...srv, running: true, inWorld: false, now: 3500 }, { ...srv, running: true, inWorld: true, now: 4000 }, { ...srv, running: true, inWorld: true, now: 5000 }], waiting());
  assert.ok(r.actions.every((a) => !a.includes('open')));
  assert.deepEqual(step(r.state, { ...srv, running: true, inWorld: true, now: 6000 }).actions, ['open']);
});

test('server: Game.log on and a shard named opens after 2 s; no shard: after 10 s more, then anyway', () => {
  const g = { ...srv, running: true, inWorld: true, gamelogOn: true };
  const a = step(waiting(), { ...g, now: 2000 });
  assert.equal(a.recheckMs, SERVER_SETTLE_MS + SHARD_WAIT_MS);
  assert.deepEqual(step(a.state, { ...g, now: 2000 + SERVER_SETTLE_MS }).actions, []);
  assert.deepEqual(step(a.state, { ...g, shard: true, now: 2000 + SERVER_SETTLE_MS }).actions, ['open']);
  assert.deepEqual(step(a.state, { ...g, now: 2000 + SERVER_SETTLE_MS + SHARD_WAIT_MS }).actions, ['open']);
});

test('server: a Stop by the user ends the wait for that session, until the next game start', () => {
  const r = run([{ ...srv, running: true, userStops: 1 }, { ...srv, running: true, userStops: 1, inWorld: true }, { ...srv, running: true, userStops: 1, inWorld: true }, { ...srv, running: true, userStops: 1, inWorld: true }], waiting(), 1000);
  assert.deepEqual(flat(r.actions), ['release', '-', '-', '-']);
  assert.equal(r.state.stoppedByUser, true);
  assert.deepEqual(flat(run([{ ...srv, userStops: 1 }, { ...srv, running: true, userStops: 1 }], r.state, 50_000).actions), ['-', 'hold']);
});

test('server: a restart (the cockpit Start, Back to live) is not a Stop: the wait goes on', () => {
  // The store does not count a restart's stop (countsAsUserStop), so userStops stays the same.
  assert.equal(countsAsUserStop({ streaming: true, replay: false, restart: true }), false);
  assert.equal(countsAsUserStop({ streaming: true, replay: false, restart: false }), true);
  assert.equal(countsAsUserStop({ streaming: false, replay: false, restart: false }), false);
  assert.equal(countsAsUserStop({ streaming: true, replay: true, restart: false }), false);
  const r = run([{ ...srv, running: true }, { ...srv, running: true, inWorld: true }, { ...srv, running: true, inWorld: true }, { ...srv, running: true, inWorld: true }], waiting(), 1000);
  assert.ok(r.actions.flat().includes('open'));
  assert.equal(r.state.stoppedByUser, false);
});

test('server: a replay drops the hold here (Rust gave the stream to the replay), and it is taken again after', () => {
  const r = run([{ ...srv, running: true, replay: true }, { ...srv, running: true, replay: true, inWorld: true }, { ...srv, running: true, replay: true, inWorld: true }, { ...srv, running: true, replay: true, inWorld: true }], waiting(), 1000);
  assert.deepEqual(flat(r.actions), ['drop', '-', '-', '-']);
  assert.equal(r.state.holding, false);
  // The replay stopped or ended: held again, and the wait goes on to an open.
  const after = run([{ ...srv, running: true }, { ...srv, running: true, inWorld: true }, { ...srv, running: true, inWorld: true }, { ...srv, running: true, inWorld: true }], r.state, 10_000);
  assert.deepEqual(flat(after.actions), ['hold', '-', '-', 'open']);
  // A replay from the start: no hold, no open.
  const rep = run([{ ...srv, replay: true }, { ...srv, running: true, replay: true }, { ...srv, running: true, replay: true, inWorld: true }, { ...srv, running: true, replay: true, inWorld: true }, { ...srv, running: true, replay: true, inWorld: true }]);
  assert.ok(rep.actions.every((a) => a.length === 0));
});

test('server: the display opened by hand while waiting: no second open, the hold let go after the hand-over', () => {
  const a = step(waiting(), { ...srv, running: true, displayOpen: true, now: 10_000 });
  assert.deepEqual(a.actions, []);
  assert.deepEqual(step(a.state, { ...srv, running: true, displayOpen: true, inWorld: true, now: 10_000 + HANDOVER_MS }).actions, ['release']);
});

test('server: the game exits while waiting: the hold is let go', () => {
  assert.deepEqual(flat(run([{ ...srv }, { ...srv, running: true }, { ...srv, running: true }, { ...srv }]).actions), ['-', 'hold', '-', 'release']);
});

test('server: the switch or Live telemetry turned off while waiting lets go', () => {
  assert.deepEqual(step(waiting(), { ...srv, running: true, openOn: false, now: 5000 }).actions, ['release']);
  assert.deepEqual(step(waiting(), { ...srv, running: true, telemetry: false, now: 5000 }).actions, ['release']);
});

test('server: "Open it" flipped to "As soon as the game starts" mid-wait: opens, and the hold goes', () => {
  assert.deepEqual(step(waiting(), { trigger: 'start', running: true, now: 5000 }).actions, ['open', 'release']);
});

test('server: a hold that gave no stream is not holding, and the next read asks again', () => {
  const failed = autoHoldFailed(waiting());
  assert.equal(failed.holding, false);
  assert.deepEqual(step(failed, { ...srv, running: true, now: 12_000 }).actions, ['hold']);
});

test('server: the feature off never starts a background stream', () => {
  for (const r of [{ openOn: false }, { telemetry: false }]) {
    const out = run([{ ...srv, ...r }, { ...srv, ...r, running: true }, { ...srv, ...r, running: true, inWorld: true }, { ...srv, ...r, running: true, inWorld: true }]);
    assert.ok(out.actions.every((a) => a.length === 0), JSON.stringify(r));
  }
  assert.ok(run([{}, { running: true }, { running: true, displayOpen: true }]).actions.flat().every((a) => a !== 'hold'));
});

test('server: hidden in the tray across two game sessions: both open, each once', () => {
  const g = { ...srv, inWorld: true };
  const r = run([
    { ...srv, now: 0 },
    { ...g, running: true, now: 1000 },
    { ...g, running: true, now: 2000 },
    { ...g, running: true, now: 5000 }, // open
    { ...g, running: true, displayOpen: true, now: 6000 },
    { ...g, running: true, now: 30_000 }, // the display closes with the game...
    { ...srv, now: 60_000 }, // ...whose end the hidden read sees
    { ...g, running: true, now: 90_000 },
    { ...g, running: true, now: 91_000 },
    { ...g, running: true, now: 94_000 },
  ]);
  assert.equal(r.actions.flat().filter((a) => a === 'open').length, 2);
  // The hidden read keeps going while the game runs, so the end above is seen at all.
  assert.equal(statusReadEveryMs({ openOn: true, closeOn: false, telemetry: true, running: true, hidden: true, holding: false, everyS: 10 }), HIDDEN_READ_MS);
});

// ---- In the world ----------------------------------------------------------------------------

test('onServer: connected, a frame and in the world; menu, loading and replays are not', () => {
  const ok = { link: 'connected', hasFrame: true, mode: 'onfoot', replay: false };
  assert.equal(onServer(ok), true);
  for (const mode of ['pilot', 'eva', 'gunner', 'crew']) assert.equal(onServer({ ...ok, mode }), true, mode);
  for (const mode of ['menu', 'loading', 'offline', null, undefined]) assert.equal(onServer({ ...ok, mode }), false, String(mode));
  assert.equal(onServer({ ...ok, link: 'connecting' }), false);
  assert.equal(onServer({ ...ok, link: 'game_not_running' }), false);
  assert.equal(onServer({ ...ok, hasFrame: false }), false);
  assert.equal(onServer({ ...ok, replay: true }), false);
});

test('backgroundNote: says where the live data goes, as the Live telemetry settings do', () => {
  assert.match(backgroundNote(null, false), /Nothing leaves this PC\.$/);
  assert.match(backgroundNote('relay.example.test', false), /goes to relay\.example\.test\.$/);
  assert.doesNotMatch(backgroundNote('relay.example.test', true), /Nothing leaves/);
  assert.match(backgroundNote(null, true), /LAN view is on/);
  assert.match(backgroundNote(null, false), /Record sessions and alerts use it too/);
});

// ---- The hold reasons ------------------------------------------------------------------------

test('StreamHolds: the view alone behaves as before (every release is sent)', () => {
  const h = new StreamHolds();
  assert.equal(h.release('view'), true); // never started: still sent, as before
  h.add('view');
  assert.equal(h.release('view'), true);
});

test('StreamHolds: the Live page leaving keeps the background wait; the wait ending keeps the page', () => {
  const h = new StreamHolds();
  h.add('view');
  h.add('background');
  assert.equal(h.release('view'), false);
  assert.equal(h.release('background'), true);
  const k = new StreamHolds();
  k.add('view');
  k.add('background');
  assert.equal(k.release('background'), false);
  assert.equal(k.release('view'), true);
});

test('StreamHolds: a stop keeps the reasons (Rust keeps the holds); a replay drop forgets one here', () => {
  const h = new StreamHolds();
  h.add('background');
  // stop() does not touch the reasons: the view leaving after a Stop still keeps the wait's hold.
  assert.equal(h.release('view'), false);
  h.drop('background');
  assert.equal(h.has('background'), false);
  assert.equal(h.release('view'), true);
});

test('StreamHolds: hand-over to the open Live page: the page close releases, not the wait ending', () => {
  const h = new StreamHolds();
  h.add('background'); // the background start; the page joined without starting
  h.handOver();
  assert.equal(h.release('background'), false);
  assert.equal(h.release('view'), true);
  const none = new StreamHolds();
  none.handOver(); // nothing held: nothing handed over
  assert.equal(none.has('view'), false);
});

// ---- Check interval ------------------------------------------------------------------------

test('statusReadEveryMs: the chosen interval while waiting for the game, visible or hidden', () => {
  const o = { openOn: true, closeOn: false, telemetry: true, running: false, hidden: false, holding: false, everyS: 5 as const };
  assert.equal(statusReadEveryMs(o), 5000);
  assert.equal(statusReadEveryMs({ ...o, hidden: true, everyS: 60 }), 60_000);
  assert.equal(statusReadEveryMs({ ...o, openOn: false }), null);
  assert.equal(statusReadEveryMs({ ...o, openOn: false, closeOn: true }), null);
  assert.equal(statusReadEveryMs({ ...o, telemetry: false }), null);
});

test('statusReadEveryMs: game running: watchStatus while visible; hidden every 30 s while the switch is on', () => {
  const o = { openOn: true, closeOn: false, telemetry: true, running: true, hidden: false, holding: false, everyS: 10 as const };
  assert.equal(statusReadEveryMs(o), null);
  assert.equal(statusReadEveryMs({ ...o, hidden: true }), HIDDEN_READ_MS);
  assert.equal(statusReadEveryMs({ ...o, hidden: true, openOn: false }), null);
  assert.equal(statusReadEveryMs({ ...o, hidden: true, openOn: false, holding: true }), HIDDEN_READ_MS);
  assert.equal(statusReadEveryMs({ ...o, hidden: false, holding: true }), null);
});

// ---- Saved choices -------------------------------------------------------------------------

test('saved choices: switches off by default; trigger on a server by default; interval 5/10/30/60 else 10', () => {
  const store = (v: string | null) => ({ getItem: () => v });
  assert.equal(autoSwitchOn(store(null), DISPLAY_AUTO_OPEN_KEY), false);
  assert.equal(autoSwitchOn(store('0'), DISPLAY_AUTO_OPEN_KEY), false);
  assert.equal(autoSwitchOn(store('1'), DISPLAY_AUTO_CLOSE_KEY), true);
  assert.equal(parseAutoSwitch('junk'), null);
  assert.equal(parseTrigger(null), 'server');
  assert.equal(parseTrigger('start'), 'start');
  assert.equal(parseTrigger('START'), 'server');
  for (const v of ['5', '10', '30', '60']) assert.equal(parseCheckEvery(v), Number(v));
  for (const v of [null, undefined, '', ' ', '0', '15', '-5', '5.0', '1e1', '10s', 'abc', '600']) assert.equal(parseCheckEvery(v), CHECK_EVERY_DEFAULT, String(v));
  assert.equal(CHECK_EVERY_DEFAULT, 10);
  assert.equal(new Set([DISPLAY_AUTO_OPEN_KEY, DISPLAY_AUTO_CLOSE_KEY, DISPLAY_AUTO_TRIGGER_KEY, DISPLAY_AUTO_EVERY_KEY]).size, 4);
});

test('the Live page joins a stream the display started, once; holding it already: nothing', () => {
  // The display started PTU alone: the Live page opening on PTU still asks (a join in Rust).
  assert.equal(liveStartNeeded({ target: 'i/PTU', streaming: 'i/PTU', holding: false }), true);
  // Holding it already (its own start): nothing; another channel or none streams: a start.
  assert.equal(liveStartNeeded({ target: 'i/PTU', streaming: 'i/PTU', holding: true }), false);
  assert.equal(liveStartNeeded({ target: 'i/PTU', streaming: 'i/LIVE', holding: true }), true);
  assert.equal(liveStartNeeded({ target: 'i/PTU', streaming: '', holding: true }), true);
  assert.equal(liveStartNeeded({ target: '', streaming: '', holding: false }), false);
});

test('what opens: the last thing, or a chosen set, and the last thing once that set is gone', () => {
  assert.equal(parseAutoWhat(null), 'last', 'as before the choice was there');
  for (const bad of ['', 'set:', 'set:A B', 'set:../x', 'other', `set:${'x'.repeat(41)}`]) assert.equal(parseAutoWhat(bad), 'last', bad);
  assert.equal(parseAutoWhat('set:set-2'), 'set:set-2');
  const sets = [{ id: 'set-1' }, { id: 'set-2' }];
  assert.deepEqual(autoWhat('last', sets), { kind: 'last' });
  assert.deepEqual(autoWhat('set:set-2', sets), { kind: 'set', set: sets[1] });
  assert.deepEqual(autoWhat('set:set-3', sets), { kind: 'gone' });
});
