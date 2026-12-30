// The built-in panels' seats (lib/designer/builtins/panels, `needs.seat`; lib/designer/seat.ts):
// every key that presses something in a vehicle is for a seat, so a new key panel cannot forget
// it, and what anyone aboard can read stays for every seat.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { PANEL_GROUPS } from '../src/lib/designer/builtins/index.ts';
import { walk, type ElementKind, type Panel } from '../src/lib/designer/panel.ts';
import { SEATED } from '../src/lib/designer/seat.ts';

const KEYS: readonly ElementKind[] = ['button', 'toggle', 'selector', 'stepper', 'wheel'];
const all = PANEL_GROUPS.flatMap((g) => Object.entries(g.panels).map(([id, p]) => ({ group: g.id, id, p })));
const hasKey = (p: Panel) => {
  let n = 0;
  for (const els of [p.elements, ...Object.values(p.shapes ?? {}).map((x) => x?.elements ?? [])]) walk(els, '', (e) => KEYS.includes(e.kind) && n++);
  return n > 0;
};
/** Key panels without needs, for a reason: on foot (the emotes, mobiGlas, helmet), nothing in a vehicle. */
const KEYS_ANYWHERE = new Set(['builtin-foot-actions', 'builtin-emotes', 'builtin-emotes-all', 'builtin-emote-wheel']);

test('every built-in key panel shown in a vehicle is for a seat', () => {
  const keyed = all.filter((x) => hasKey(x.p));
  assert.ok(keyed.length >= 25, `${keyed.length} key panels`);
  for (const { id, p } of keyed) {
    if (!p.needs) {
      assert.ok(KEYS_ANYWHERE.has(id), `${id}: keys without needs; give it a seat (or list it here, saying why)`);
      continue;
    }
    if (p.needs.context.some((c) => SEATED.includes(c))) assert.ok(p.needs.seat?.length, `${id}: keys in a vehicle need a seat`);
  }
});

test('a seat need speaks for itself: no own words that would hide it', () => {
  for (const { id, p } of all) if (p.needs?.seat) assert.equal(p.needs.empty, undefined, `${id}: "${p.needs.empty}" would replace "Pilot seat only"`);
});

test('the seat table: pilot keys and instruments, guns and tool heads for a pilot or a gunner, ship state for every seat', () => {
  const seats = Object.fromEntries(all.filter((x) => x.p.needs?.seat).map((x) => [x.id, x.p.needs!.seat!.join('+')]));
  for (const id of ['builtin-guns', 'builtin-gun-list', 'builtin-gunner-actions', 'builtin-mining-controls', 'builtin-salvage-controls']) assert.equal(seats[id], 'pilot+gunner', id);
  for (const id of ['builtin-flight-keys', 'builtin-flight-live', 'builtin-speed', 'builtin-landing', 'builtin-switches', 'builtin-combat-actions', 'builtin-jump-check', 'builtin-drive-large', 'builtin-ship-wheel', 'builtin-hover']) assert.equal(seats[id], 'pilot', id);
  for (const id of ['builtin-hull', 'builtin-shields', 'builtin-shields-large', 'builtin-fuel', 'builtin-lamps', 'builtin-threats', 'builtin-quantum', 'builtin-jump-large', 'builtin-jump-view', 'builtin-alert-line', 'builtin-ship-notes'])
    assert.equal(seats[id], undefined, `${id}: read-only, every seat`);
  // Untouched groups: the team, Navigation, Game.log, missions, timers, status and on foot.
  for (const { group, id } of all) if (['team', 'nav', 'gamelog', 'missions', 'timers', 'status', 'foot'].includes(group)) assert.equal(seats[id], undefined, id);
});
