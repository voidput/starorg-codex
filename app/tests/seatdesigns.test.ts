// The built-in screens in every seat (lib/designer/seat.ts, `needs.seat`): a page the screen shows
// a pilot, a gunner or a passenger may hold at most one panel that says "... seat only" there, so
// no seat gets a page of such lines. Pages come from the screen's page logic over a set of moments
// in a vehicle (flying, under attack, gear down, guns, quantum mode, travelling, mining, salvage,
// ground); a screen without page logic shows each page to every seat. Each shape's arrangement
// counts on its own. `SEAT_WALK=1` prints the table.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { BUILTIN_DESIGNS } from '../src/lib/designer/builtins/designs.ts';
import { BUILTIN_PANELS } from '../src/lib/designer/builtins/index.ts';
import { wantedPage } from '../src/lib/designer/pageLogic.ts';
import { SEATS, type Seat } from '../src/lib/designer/panel.ts';
import { outsideOf } from '../src/lib/designer/seat.ts';
import type { FollowPage } from '../src/lib/followPage.ts';
import type { Design } from '../src/lib/designer/designs.ts';

/** Moments in a vehicle: what the rules read, and the Follow context the panels are drawn in. */
const SHIP = { 'game.in_ship': true, 'game.on_foot': false, 'ship.vehicle_type': 'ship', 'control.gear': 'UP', 'control.master_mode': 'SCM', 'control.operator_mode': 'FLIGHT', 'ship.quantum.state': 'idle' };
const MOMENTS: readonly { name: string; context: FollowPage; v: Record<string, unknown> }[] = [
  { name: 'flying', context: 'ship', v: SHIP },
  { name: 'attacked', context: 'ship', v: { ...SHIP, 'alert.missile_incoming': true } },
  { name: 'gear down', context: 'ship', v: { ...SHIP, 'control.gear': 'DOWN' } },
  { name: 'guns', context: 'ship', v: { ...SHIP, 'control.operator_mode': 'GUNS' } },
  { name: 'quantum mode', context: 'ship', v: { ...SHIP, 'control.operator_mode': 'QUANTUM' } },
  { name: 'travelling', context: 'quantum', v: { ...SHIP, 'ship.quantum.state': 'traveling' } },
  { name: 'mining', context: 'mining', v: { ...SHIP, 'control.operator_mode': 'MINING' } },
  { name: 'salvage', context: 'salvage', v: { ...SHIP, 'control.operator_mode': 'SALVAGE' } },
  { name: 'ground', context: 'ground', v: { ...SHIP, 'ship.vehicle_type': 'ground' } },
];

interface Row { design: string; seat: Seat; page: string; shape: string; context: FollowPage; gated: string[] }

/** Every page a seat is shown, in every shape, with the panels that say "seat only" there. */
function seatWalk(designs: readonly Design[]): Row[] {
  const rows: Row[] = [];
  for (const d of designs) {
    const pages = d.pages.map((p) => p.id);
    for (const seat of SEATS) {
      const shown = new Map<string, FollowPage>();
      if (d.logic?.on) {
        for (const m of MOMENTS) {
          const id = wantedPage(d.logic, { ...m.v, 'game.mode': seat }, pages);
          if (!shown.has(id)) shown.set(id, m.context);
        }
      } else for (const id of pages) shown.set(id, 'ship');
      for (const [id, context] of shown) {
        const page = d.pages.find((p) => p.id === id)!;
        for (const [shape, form] of Object.entries(page.forms)) {
          const gated = (form ?? []).flatMap((f) => {
            const ref = page.panels.find((x) => x.id === f.p)?.panel;
            const panel = ref ? BUILTIN_PANELS[ref] : undefined;
            return panel && outsideOf(panel.needs, context, seat) === 'seat' ? [ref!] : [];
          });
          rows.push({ design: d.id, seat, page: id, shape, context, gated });
        }
      }
    }
  }
  return rows;
}

test('no built-in screen shows a seat a page of "seat only" lines: one at most', () => {
  const rows = seatWalk(BUILTIN_DESIGNS.map((b) => b.design));
  if (process.env.SEAT_WALK) {
    const worst = new Map<string, number>();
    for (const r of rows) {
      const k = `${r.design.replace('builtin-design-', '')} | ${r.seat} | ${r.page}`;
      worst.set(k, Math.max(worst.get(k) ?? 0, r.gated.length));
    }
    for (const [k, n] of worst) if (n) console.log(`${k} | ${n}`);
  }
  assert.ok(rows.length > 100, `${rows.length} rows`);
  const over = rows.filter((r) => r.gated.length > 1).map((r) => `${r.design} ${r.seat} ${r.page} (${r.shape}): ${r.gated.join(', ')}`);
  assert.deepEqual(over, []);
});

test('the dashboards send a passenger to the Passenger page, where nothing is for another seat', () => {
  for (const id of ['builtin-design-dashboard', 'builtin-design-dashboard-phone']) {
    const d = BUILTIN_DESIGNS.find((b) => b.design.id === id)!.design;
    for (const m of MOMENTS.slice(0, 6)) assert.equal(wantedPage(d.logic!, { ...m.v, 'game.mode': 'crew' }, d.pages.map((p) => p.id)), 'passenger', `${id} ${m.name}`);
    assert.equal(wantedPage(d.logic!, { ...SHIP, 'game.mode': 'pilot' }, d.pages.map((p) => p.id)), 'ship');
    const rows = seatWalk([d]).filter((r) => r.page === 'passenger');
    assert.ok(rows.length > 0);
    for (const r of rows) assert.deepEqual(r.gated, [], `${id} ${r.seat} ${r.shape}`);
  }
});

test("Combat: a gunner's page holds the gunner's keys, which leave the power to the pilot", () => {
  const d = BUILTIN_DESIGNS.find((b) => b.design.id === 'builtin-design-combat')!.design;
  const pages = d.pages.map((p) => p.id);
  assert.equal(wantedPage(d.logic!, { ...SHIP, 'game.mode': 'gunner' }, pages), 'gunner');
  assert.equal(wantedPage(d.logic!, { ...SHIP, 'game.mode': 'pilot' }, pages), 'combat');
  const refs = d.pages.find((p) => p.id === 'gunner')!.panels.map((x) => x.panel);
  assert.ok(refs.includes('builtin-gunner-actions') && !refs.includes('builtin-combat-actions') && !refs.includes('builtin-speed'));
  const keys = JSON.stringify(BUILTIN_PANELS['builtin-gunner-actions']);
  assert.ok(!keys.includes('v_power_'), keys);
});
