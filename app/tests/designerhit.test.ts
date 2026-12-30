// "Flash on a hit" on a panel (lib/designer/hitPart.ts): the cockpit's damage tracker fed from the
// signals. What it flashes is tests/damageflash.test.ts; here is what counts as a new baseline.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import type { TelemetrySignals } from '../src/lib/contract/telemetry.ts';
import { HIT_GAP_MS, HIT_SHOWN_MS, HIT_SIGNALS, HitPart, NO_HIT, hitBlink, hitTone } from '../src/lib/designer/hitPart.ts';
import { signalDef } from '../src/lib/designer/signals.ts';
import { signalsOf, walk } from '../src/lib/designer/panel.ts';
import { BUILTIN_PANELS } from '../src/lib/designer/builtins/index.ts';
import type { Element, Panel } from '../src/lib/designer/panel.ts';

const word = (key: string) => ({ key, on: null, pending: false, caution: false });
const sig = (ship = 'TEST_Ship', mode = 'pilot', link = 'streaming') => ({ version: 1, seq: 1, at_ms: 0, values: { 'ship.class': ship, 'game.mode': word(mode), 'game.link': word(link) } }) as TelemetrySignals;

function rig(signal = 'ship.hull') {
  let t = 1000;
  const h = new HitPart(() => t);
  const push = (level: number | null, o: { values?: TelemetrySignals; stale?: boolean; after?: number } = {}) => {
    t += o.after ?? 200;
    return h.of(0, { signal, level, values: o.values ?? sig(), stale: o.stale ?? false, now: t });
  };
  return push;
}

test('a fall of 3 points shows the part lost; less, a rise and the first reading show nothing', () => {
  const push = rig();
  assert.equal(push(0.8).n, 0);
  assert.equal(push(0.78).n, 0);
  assert.equal(push(0.95).n, 0);
  assert.deepEqual(push(0.6), { loss: { from: 0.95, to: 0.6 }, n: 1, flicker: 0, critical: false });
  // Drawn again with nothing new: the same flash, not another.
  assert.equal(push(0.6).n, 1);
  assert.equal(push(0.4).n, 2);
});

test('another ship, seat or link state, old values, no value and a pause are baselines', () => {
  const start: [string, Parameters<ReturnType<typeof rig>>[1]][] = [
    ['ship', { values: sig('TEST_Other') }],
    ['seat', { values: sig('TEST_Ship', 'crew') }],
    ['link', { values: sig('TEST_Ship', 'pilot', 'connecting') }],
    ['stale', { stale: true }],
    ['pause', { after: HIT_GAP_MS + 1 }],
  ];
  for (const [name, o] of start) {
    const push = rig();
    push(0.9);
    const v = push(0.1, o);
    assert.deepEqual([v.n, v.flicker], [0, 0], name);
    // The hull is low all the same: its tone says so.
    assert.equal(v.critical, true, name);
  }
  const push = rig();
  push(0.9);
  push(null);
  assert.equal(push(0.2).n, 0);
  // Back from old values: the first fresh reading too.
  push(0.9);
  push(0.9, { stale: true });
  assert.equal(push(0.3).n, 0);
  assert.equal(push(0.2).n, 1);
});

test('only the hull blinks, once under 25 %, and stays critical until 30 %', () => {
  const push = rig();
  push(0.3);
  let v = push(0.24);
  assert.deepEqual([v.flicker, v.critical, hitBlink(v)], [1, true, 'a']);
  v = push(0.28);
  assert.deepEqual([v.critical, hitTone(v, 'warn')], [true, 'danger']);
  v = push(0.3, { after: 2500 });
  assert.deepEqual([v.critical, hitTone(v, 'warn')], [false, 'warn']);
  assert.equal(hitBlink(push(0.2)), 'b');
  const shield = rig('ship.shield');
  shield(0.9);
  v = shield(0.1);
  assert.deepEqual([v.n, v.flicker, v.critical], [1, 0, false]);
  assert.equal(hitBlink(NO_HIT), undefined);
});

test('it reads three plain signals, and the built-in hull and shield levels have it on', () => {
  for (const id of HIT_SIGNALS) assert.equal(signalDef(id)?.identity, false, id);
  let on = 0;
  for (const [id, p] of Object.entries(BUILTIN_PANELS)) {
    const seen: Element[] = [];
    for (const els of [p.elements, ...Object.values(p.shapes ?? {}).map((s) => s!.elements)]) walk(els, '', (e) => seen.push(e));
    for (const e of seen) {
      if (e.kind !== 'bar' && e.kind !== 'gauge' && e.kind !== 'levels') continue;
      const reads = e.kind === 'levels' ? e.items.map((i) => i.signal) : [e.signal];
      const off = e.kind === 'gauge' && e.label === 'Shields off';
      const due = !off && reads.some((s) => s === 'ship.hull' || s === 'ship.shield');
      assert.equal(!!e.hit, due, `${id}: ${e.kind} ${reads.join(', ')}`);
      if (due) on++;
    }
    if (seen.some((e) => 'hit' in e && e.hit)) for (const s of HIT_SIGNALS) assert.ok(signalsOf(p as Panel).includes(s), `${id} reads ${s}`);
  }
  assert.ok(on >= 8);
});

test('without motion the part lost is drawn still, and goes again after a time', () => {
  const css = readFileSync(new URL('../src/components/designer/instruments.css', import.meta.url), 'utf8');
  const shown = /:is\(\.cp-lost, \.cp-lost-arc:not\(\[data-glow\]\)\) \{\s*opacity: 1;/;
  assert.match(css, new RegExp(`\\.cp\\[data-motion='none'\\] ${shown.source}`), 'a look without motion');
  const reduced = css.split('@media (prefers-reduced-motion: reduce)').slice(1);
  assert.ok(reduced.some((x) => shown.test(x.split('\n}')[0]!)), 'reduced motion');
  assert.ok(HIT_SHOWN_MS >= 500 && HIT_SHOWN_MS <= 3000);
  for (const f of ['HitMark', 'HitArc']) assert.match(readFileSync(new URL(`../src/components/designer/elements/${f}.svelte`, import.meta.url), 'utf8'), /\{#if [^}]*shown\.on/, f);
});
