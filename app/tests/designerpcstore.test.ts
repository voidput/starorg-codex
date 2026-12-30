// Two stores over this PC's own values, compiled as the app does: the window's answer keeps them in
// cells of their own (lib/stores/signals.svelte.ts), and the "Place and destination" switch is kept
// per window and followed from another one (lib/stores/viewPlaces.svelte.ts).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, existsSync } from 'node:fs';
import { registerHooks, stripTypeScriptTypes } from 'node:module';
import { fileURLToPath } from 'node:url';
import { compileModule } from 'svelte/compiler';

const SRC = new URL('../src/', import.meta.url).href;
const STUBS: Record<string, string> = {
  '@/lib/contract/telemetry': 'export const telemetryApi = { signals: async () => globalThis.__answer() };',
  './pluginValues.svelte': 'export const pluginValues = { ensure() {}, changed() { globalThis.__changed = (globalThis.__changed ?? 0) + 1; } };',
};
registerHooks({
  resolve(spec, ctx, next) {
    if (Object.hasOwn(STUBS, spec)) return { url: `data:text/javascript,${encodeURIComponent(STUBS[spec]!)}`, shortCircuit: true };
    if (spec.startsWith('@/')) {
      const url = SRC + spec.slice(2);
      return next(existsSync(new URL(`${url}.ts`)) ? `${url}.ts` : url, ctx);
    }
    return next(spec, ctx);
  },
  load(url, ctx, next) {
    if (!url.endsWith('.svelte.ts')) return next(url, ctx);
    const file = fileURLToPath(url);
    const js = stripTypeScriptTypes(readFileSync(file, 'utf8'), { mode: 'transform' });
    return { format: 'module', shortCircuit: true, source: compileModule(js, { filename: file.replace(/\.ts$/, '.js'), generate: 'client' }).js.code };
  },
});

const answer = (seq: number, pc?: Record<string, unknown>) => ({ version: 1, seq, at_ms: Date.now(), values: { 'ship.speed': 1 }, ...(pc ? { pc_values: pc } : {}) });
const wait = async (ok: () => boolean) => {
  for (let i = 0; i < 200 && !ok(); i++) await new Promise((r) => setTimeout(r, 20));
  assert.ok(ok(), 'in time');
};

test("the answer's own block: a cell each, the same object while the ids stay, gone when the answer has none", async () => {
  const g = globalThis as Record<string, unknown>;
  let now: unknown = answer(1, { 'pc.place': 'Mock Station', 'pc.destination': null });
  g.__answer = () => now;
  const { signals } = await import(`${SRC}lib/stores/signals.svelte.ts`);
  const release = signals.hold();
  try {
    await wait(() => signals.live !== null);
    const first = signals.live;
    assert.deepEqual({ ...first.pc_values }, { 'pc.place': 'Mock Station', 'pc.destination': null });
    assert.ok(!('pc.place' in signals.liveRule) && !('pc.place' in first.values));
    now = answer(2, { 'pc.place': 'Mock Outpost', 'pc.destination': 'Mock Station' });
    await wait(() => signals.live.pc_values['pc.place'] === 'Mock Outpost');
    assert.equal(signals.live, first, 'the same object: only what changed is drawn again');
    assert.equal(first.pc_values['pc.destination'], 'Mock Station');
    now = answer(3);
    await wait(() => signals.live !== first);
    assert.equal(signals.live.pc_values, undefined);
    now = answer(4, {});
    await wait(() => signals.live.pc_values !== undefined);
    assert.deepEqual(Object.keys(signals.live.pc_values), [], 'an empty block is a block');
  } finally {
    release();
  }
});

test('the switch: on by default, kept per window, followed from another window, and on with storage blocked', async () => {
  const g = globalThis as Record<string, unknown>;
  const kept = new Map<string, string>();
  let blocked = false;
  const guard = <T>(f: () => T): T => {
    if (blocked) throw new Error('blocked');
    return f();
  };
  Object.defineProperty(g, 'localStorage', { configurable: true, value: { getItem: (k: string) => guard(() => kept.get(k) ?? null), setItem: (k: string, v: string) => guard(() => void kept.set(k, v)) } });
  const win = new EventTarget();
  g.window = win;
  const { viewPlaces } = await import(`${SRC}lib/stores/viewPlaces.svelte.ts`);
  const display = viewPlaces('display');
  assert.equal(display.on, true);
  assert.equal(viewPlaces('live'), viewPlaces('main'), "one for the main window's cockpits");
  assert.ok(display.set(false));
  assert.deepEqual([...kept], [['starorg.cockpit.display.places', '0']]);
  assert.deepEqual([viewPlaces('display').on, viewPlaces('display-2').on, viewPlaces('main').on], [false, true, true]);
  // Cockpits > Display settings, in another window.
  kept.set('starorg.cockpit.display-2.places', '0');
  win.dispatchEvent(Object.assign(new Event('storage'), { key: 'starorg.cockpit.display-2.places' }));
  assert.deepEqual([viewPlaces('display-2').on, viewPlaces('main').on], [false, true]);
  blocked = true;
  assert.equal(viewPlaces('display-3').on, true);
  assert.equal(viewPlaces('display-3').set(false), false, 'not kept, and says so');
  assert.equal(viewPlaces('display-3').on, false);
});
