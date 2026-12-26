// The cockpit's "Ship model" card (docs/plans/specs/cockpit-ship-model.md): which record the
// current ship maps to, what the card does with its detail steps, the problem texts, the pixel
// ratio cap and the auto-rotate rules. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import {
  cappedPixelRatio,
  exportGuard,
  isModelExport,
  retryingOnce,
  SHIP_MODEL_MAX_PIXEL_RATIO,
  SHIP_MODEL_OPEN_KEY,
  shipModelFailure,
  shipModelPlan,
  shipModelProblem,
  shipModelViewKey,
  shipModelWhat,
  shouldSpin,
  spinAngle,
  SPIN_PERIOD_MS,
  startSpin,
  type SpinState,
} from '../src/lib/shipmodel.ts';
import { loadOpen } from '../src/lib/cardopen.ts';
import type { AssetModelInfo, AssetModelLod } from '../src/lib/contract/assets.ts';

const GIB = 1024 ** 3;

test('the frame class wins, the entity id is dropped, the context is the fallback', () => {
  assert.equal(shipModelWhat('AEGS_Gladius_9876543210', 'ANVL_Arrow'), 'AEGS_Gladius');
  assert.equal(shipModelWhat('AEGS_Gladius', null), 'AEGS_Gladius');
  assert.equal(shipModelWhat(null, 'ANVL_Arrow'), 'ANVL_Arrow');
  assert.equal(shipModelWhat(undefined, '  RSI_Constellation_Andromeda  '), 'RSI_Constellation_Andromeda');
  assert.equal(shipModelWhat('', 'MISC_Prospector'), 'MISC_Prospector');
  // The live sample's ship.
  const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));
  const ev = samples.telemetry_event_frame;
  assert.equal(shipModelWhat(ev.frame.snapshot.ship.class_name, ev.context.ship), 'MOCK_Gladius');
});

test('an unknown ship maps to nothing', () => {
  assert.equal(shipModelWhat(null, null), null);
  assert.equal(shipModelWhat(undefined, undefined), null);
  assert.equal(shipModelWhat('', '   '), null);
  // No manufacturer prefix, odd characters, a path, a GUID, far too long.
  assert.equal(shipModelWhat('Gladius', null), null);
  assert.equal(shipModelWhat('AEGS Gladius', null), null);
  assert.equal(shipModelWhat('../AEGS_Gladius', null), null);
  assert.equal(shipModelWhat('51000000-0000-4000-8000-000000000003', null), null);
  assert.equal(shipModelWhat(`AEGS_${'x'.repeat(100)}`, null), null);
  assert.equal(shipModelWhat('_Gladius', null), null);
  assert.equal(shipModelWhat('AEGS_', null), null);
  // An unusable frame class still falls back to a usable context ship.
  assert.equal(shipModelWhat('Gladius', 'AEGS_Gladius'), 'AEGS_Gladius');
});

const step = (lod: number, o: Partial<AssetModelLod> = {}): AssetModelLod => ({ lod, uses: lod, need: GIB, fit: 'ok', cached: false, bytes: null, triangles: null, ...o });
const info = (lods: AssetModelLod[], o: Partial<AssetModelInfo> = {}): Pick<AssetModelInfo, 'lods' | 'available' | 'max_bytes'> => ({ lods, available: [], max_bytes: 512 * 1024 * 1024, ...o });

test('the card uses the lightest slider step: from the cache at once, else on Load', () => {
  // Nothing known yet: LOD 3 is the lightest step (LOD 4 only when known to be lighter).
  const fresh = info([0, 1, 2, 3, 4].map((l) => step(l)));
  assert.deepEqual(shipModelPlan(fresh), { kind: 'load', lod: 3, step: fresh.lods[3], ask: false });
  const cached = info([0, 1, 2, 3, 4].map((l) => step(l, l === 3 ? { cached: true, bytes: 4_000_000, triangles: 86_000 } : {})));
  assert.deepEqual(shipModelPlan(cached), { kind: 'show', lod: 3, step: cached.lods[3] });
  // LOD 4 known and lighter: the card takes it.
  const four = info(
    [0, 1, 2, 3, 4].map((l) => step(l, { cached: l >= 3, bytes: 1000, triangles: l === 4 ? 10 : 100 })),
    { available: [0, 1, 2, 3, 4] },
  );
  assert.equal(shipModelPlan(four).lod, 4);
  assert.equal(shipModelPlan(four).kind, 'show');
});

test('a step already in the cache shows at once, even when it is not the lightest', () => {
  // Only LOD 1 was exported in the Explorer: the card shows it, no export.
  const one = info([0, 1, 2, 3, 4].map((l) => step(l, l === 1 ? { cached: true, bytes: 9_000_000, triangles: 400_000 } : {})));
  assert.deepEqual(shipModelPlan(one), { kind: 'show', lod: 1, step: one.lods[1] });
  // Several cached: the lightest of them.
  const two = info([0, 1, 2, 3, 4].map((l) => step(l, l === 0 || l === 2 ? { cached: true, bytes: 9_000_000 } : {})));
  assert.equal(shipModelPlan(two).lod, 2);
  assert.equal(shipModelPlan(two).kind, 'show');
  // A cached step too large for the viewer does not count; the lightest step still loads.
  const big = info([0, 1, 2, 3, 4].map((l) => step(l, l === 0 ? { cached: true, bytes: 900 * 1024 * 1024 } : {})));
  assert.deepEqual(shipModelPlan(big), { kind: 'load', lod: 3, step: big.lods[3], ask: false });
  // LOD 4 is not a slider step unless known lighter: cached LOD 4 alone is not shown.
  const four = info([0, 1, 2, 3, 4].map((l) => step(l, l === 4 ? { cached: true, bytes: 1000 } : {})));
  assert.equal(shipModelPlan(four).kind, 'load');
});

test('low memory asks, over the limit or too large loads nothing', () => {
  const low = info([0, 1, 2, 3, 4].map((l) => step(l, { fit: 'low-free' })));
  assert.deepEqual(shipModelPlan(low), { kind: 'load', lod: 3, step: low.lods[3], ask: true });
  const over = info([0, 1, 2, 3, 4].map((l) => step(l, { fit: 'over-limit' })));
  assert.deepEqual(shipModelPlan(over), { kind: 'none', lod: 3, step: over.lods[3], why: 'refused' });
  const big = info([0, 1, 2, 3, 4].map((l) => step(l, { cached: true, bytes: 900 * 1024 * 1024 })));
  assert.deepEqual(shipModelPlan(big), { kind: 'none', lod: 3, step: big.lods[3], why: 'too-big' });
  assert.deepEqual(shipModelPlan(info([])), { kind: 'none', lod: 3, step: null, why: 'empty' });
});

test('problem texts: no record and no entity read as no model; others pass through', () => {
  assert.match(shipModelProblem('not-found', 'no record "MOCK_Gladius"'), /No model for this ship/);
  assert.match(shipModelProblem('invalid', 'X is not an entity (EntityClassDefinition); only entities have models'), /No model for this ship/);
  assert.match(shipModelProblem('dev-disabled', 'Developer tools is off'), /Developer tools/);
  assert.equal(shipModelProblem('internal', 'boom'), 'boom');
  assert.equal(shipModelProblem(null, 'boom'), 'boom');
});

test('closed by default, then remembered', () => {
  const m = new Map<string, string>();
  const s = { getItem: (k: string) => m.get(k) ?? null, setItem: (k: string, v: string) => void m.set(k, v) };
  assert.equal(loadOpen(s, SHIP_MODEL_OPEN_KEY, false), false);
  m.set(SHIP_MODEL_OPEN_KEY, '1');
  assert.equal(loadOpen(s, SHIP_MODEL_OPEN_KEY, false), true);
  assert.equal(loadOpen(null, SHIP_MODEL_OPEN_KEY, false), false);
});

test('pixel ratio is capped', () => {
  assert.equal(SHIP_MODEL_MAX_PIXEL_RATIO, 1.5);
  assert.equal(cappedPixelRatio(1), 1);
  assert.equal(cappedPixelRatio(1.25), 1.25);
  assert.equal(cappedPixelRatio(2), 1.5);
  assert.equal(cappedPixelRatio(3, 2), 2);
  assert.equal(cappedPixelRatio(0), 1);
  assert.equal(cappedPixelRatio(NaN), 1);
  assert.equal(cappedPixelRatio(null), 1);
});

test('auto-rotate: never with reduced motion, only while shown and seen', () => {
  const on: SpinState = { shown: true, reduced: false, pageVisible: true, onScreen: true, paused: false };
  assert.equal(shouldSpin(on), true);
  assert.equal(shouldSpin({ ...on, reduced: true }), false);
  assert.equal(shouldSpin({ ...on, shown: false }), false);
  assert.equal(shouldSpin({ ...on, pageVisible: false }), false);
  assert.equal(shouldSpin({ ...on, onScreen: false }), false);
  assert.equal(shouldSpin({ ...on, paused: true }), false);
});

test('spin angle: one turn per period, long frames clamped', () => {
  assert.ok(Math.abs(spinAngle(16) - (16 / SPIN_PERIOD_MS) * 2 * Math.PI) < 1e-12);
  assert.equal(spinAngle(0), 0);
  assert.equal(spinAngle(-5), 0);
  assert.equal(spinAngle(5000), spinAngle(100));
});

test('the cockpit mounts the card in the page layout only, with the mapped record', () => {
  const src = readFileSync(new URL('../src/components/telemetry/Cockpit.svelte', import.meta.url), 'utf8');
  assert.match(src, /shipModelWhat\(ship\?\.class_name, context\?\.ship\)/);
  assert.match(src, /\{#if layout === 'page'\}<ShipModelCard what=\{modelWhat\}/);
  const card = readFileSync(new URL('../src/components/telemetry/ShipModelCard.svelte', import.meta.url), 'utf8');
  // Closed by default; the view mounts only while open and is keyed on channel and ship.
  assert.match(card, /loadOpen\(store, SHIP_MODEL_OPEN_KEY, false\)/);
  assert.match(card, /\{#if open\}[\s\S]*\{#key shipModelViewKey\(tkey, what\)\}/);
  // The view gets the friendly name; aria-controls only points at the body while it exists.
  assert.match(card, /name=\{name \?\? what\}/);
  assert.match(card, /aria-controls=\{open \? 'ck-model-body' : undefined\}/);
  assert.match(card, /retryingOnce\(/);
  const view = readFileSync(new URL('../src/components/telemetry/ShipModelView.svelte', import.meta.url), 'utf8');
  assert.match(view, /scene\?\.dispose\(\)/);
  assert.match(view, /guard\?\.close\(\)/);
  assert.match(view, /startSpin\(/);
  assert.match(view, /new ModelScene\(host, theme\(\), cappedPixelRatio\(window\.devicePixelRatio\)\)/);
  assert.match(view, /prefers-reduced-motion: reduce/);
});

test('a failed view chunk is tried again; a loaded one is kept', async () => {
  let calls = 0;
  let fail = true;
  const load = retryingOnce(async () => {
    calls++;
    if (fail) throw new Error('chunk fetch failed');
    return 'view';
  });
  await assert.rejects(load(), /chunk fetch failed/);
  fail = false;
  assert.equal(await load(), 'view');
  assert.equal(await load(), 'view');
  assert.equal(calls, 2);
  // Concurrent calls share one pending import.
  let n = 0;
  const once = retryingOnce(async () => ++n);
  const [a, b] = await Promise.all([once(), once()]);
  assert.equal(a, 1);
  assert.equal(b, 1);
});

const run = (job: string) => ({ job, kind: 'dev' as const, phase: 'running' as const, label: 'Loading model AEGS_Gladius' });

test('export jobs: only a running model export counts', () => {
  assert.equal(isModelExport(run('j')), true);
  assert.equal(isModelExport({ ...run('j'), phase: 'done' }), false);
  assert.equal(isModelExport({ ...run('j'), kind: 'extract' }), false);
  assert.equal(isModelExport({ ...run('j'), label: 'Reading records' }), false);
});

test('closing the card or changing ship cancels the export, also when it is reported late', () => {
  const cancelled: string[] = [];
  // Reported first, then closed: cancelled on close.
  const a = exportGuard((j) => cancelled.push(j));
  a.seen(run('j1'));
  a.seen(run('j-other'));
  assert.deepEqual(cancelled, []);
  a.close();
  a.close();
  assert.deepEqual(cancelled, ['j1']);
  // Closed first (the view unmounted before the job's running event): cancelled when it shows up.
  cancelled.length = 0;
  const b = exportGuard((j) => cancelled.push(j));
  b.close();
  assert.equal(b.closed, true);
  b.seen({ ...run('ignored'), label: 'Reading records' });
  b.seen(run('j2'));
  assert.deepEqual(cancelled, ['j2']);
  // A load that finished: nothing to cancel, later events ignored.
  cancelled.length = 0;
  const c = exportGuard((j) => cancelled.push(j));
  c.seen(run('j3'));
  c.done();
  c.seen(run('j4'));
  c.close();
  assert.deepEqual(cancelled, []);
});

test('a failed load: the memory question, a problem, or nothing when cancelled', () => {
  assert.deepEqual(shipModelFailure('needs-decision', 'Only 2 GB free'), { kind: 'ask', text: 'Only 2 GB free' });
  assert.deepEqual(shipModelFailure('cancelled', 'x'), { kind: 'quiet' });
  assert.deepEqual(shipModelFailure('not-found', 'no record'), { kind: 'problem', text: "No model for this ship in this channel's game files." });
  assert.deepEqual(shipModelFailure(null, 'boom'), { kind: 'problem', text: 'boom' });
});

test('a new channel or ship remounts the view', () => {
  assert.equal(shipModelViewKey('i/LIVE', 'AEGS_Gladius'), shipModelViewKey('i/LIVE', 'AEGS_Gladius'));
  assert.notEqual(shipModelViewKey('i/LIVE', 'AEGS_Gladius'), shipModelViewKey('i/LIVE', 'ANVL_Arrow'));
  assert.notEqual(shipModelViewKey('i/LIVE', 'AEGS_Gladius'), shipModelViewKey('i/PTU', 'AEGS_Gladius'));
});

test('the spin loop turns once a frame and stops at once', () => {
  const queue = new Map<number, (t: number) => void>();
  let next = 1;
  const raf = (cb: (t: number) => void) => (queue.set(next, cb), next++);
  const caf = (id: number) => void queue.delete(id);
  const frame = (t: number) => {
    const cbs = [...queue.values()];
    queue.clear();
    for (const cb of cbs) cb(t);
  };
  const turns: number[] = [];
  const stop = startSpin((a) => turns.push(a), raf, caf, 1000);
  frame(1016);
  frame(1032);
  assert.equal(turns.length, 2);
  assert.ok(Math.abs(turns[0] - spinAngle(16)) < 1e-12);
  stop();
  assert.equal(queue.size, 0);
  frame(1048);
  assert.equal(turns.length, 2);
  // A frame already handed out when stopped does not turn or schedule another.
  const turns2: number[] = [];
  const held: ((t: number) => void)[] = [];
  const stop2 = startSpin((a) => turns2.push(a), (cb) => (held.push(cb), 1), () => {}, 0);
  stop2();
  held[0](16);
  assert.equal(turns2.length, 0);
  assert.equal(held.length, 1);
});
