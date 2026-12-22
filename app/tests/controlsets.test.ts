// Control sets, the control context, the default quick bars and the cockpit document
// (lib/cockpit/controlSets.ts, lib/cockpit/store.ts; docs/plans/specs/telemetry-interactive-cockpit.md 2.2, 2.5, 5).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { BAR_IDLE_MS, BAR_MAX, BAR_SETS, DEFAULT_SETS, SET_ACTIONS, SET_GROUPS, SET_WORD_OF, cellsOf, controlContext, setSwitchWait, setsOf, unknownCategories } from '../src/lib/cockpit/controlSets.ts';
import { COCKPIT_DOC_KEY, addAction, barOf, emptyDoc, hasOwnSet, loadDoc, moveDown, moveUp, parseDoc, removeAt, saveDoc, setOf, validActionId, withSet, withSetStored } from '../src/lib/cockpit/store.ts';
import type { TelemetryContext } from '../src/lib/contract/telemetry.ts';

interface MapFile {
  groups: { id: string; actions: Record<string, unknown> }[];
  stateless: string[];
}
const map = JSON.parse(readFileSync(new URL('../../crates/starorg-telemetry/data/action_state_map.json', import.meta.url), 'utf8')) as MapFile;
const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8')) as { telemetry_actions: { dangerous: string[] } };

test('every group of the action-state map is in a set (Flight, Combat or Ship)', () => {
  const inSets = new Set(Object.values(SET_GROUPS).flat());
  const missing = map.groups.map((g) => g.id).filter((g) => !inSets.has(g));
  assert.deepEqual(missing, [], 'add these groups to SET_GROUPS');
  // And no set names a group the map lacks.
  const ids = new Set(map.groups.map((g) => g.id));
  for (const g of inSets) assert.ok(ids.has(g), g);
});

test('set membership: group first, category second, everything in All', () => {
  assert.deepEqual(setsOf('gear', 'spaceship_general'), ['flight', 'all'], 'the group wins over the category');
  assert.deepEqual(setsOf('power_shields', 'x'), ['combat', 'ship', 'all']);
  assert.deepEqual(setsOf('master', 'x'), ['flight', 'combat', 'all']);
  assert.deepEqual(setsOf(null, 'spaceship_radar'), ['combat', 'all']);
  assert.deepEqual(setsOf(null, 'spaceship_operator_modes'), ['ship', 'all']);
  assert.deepEqual(setsOf(null, 'player'), ['all']);
  assert.deepEqual(unknownCategories([{ category: 'player' }, { category: 'spaceship_hud' }, { category: 'player' }]), ['player']);
});

test('set actions: the map\'s active_when actions of master and operator, as segmented rows', () => {
  for (const g of map.groups) {
    const setActs = Object.entries(g.actions)
      .filter(([, v]) => v && typeof v === 'object' && typeof (v as { active_when?: unknown }).active_when === 'string')
      .map(([a]) => a);
    if (!setActs.length) continue;
    assert.deepEqual([...(SET_ACTIONS[g.id] ?? [])].sort(), setActs.sort(), g.id);
    for (const a of setActs) assert.ok(SET_WORD_OF[a], a);
  }
  assert.deepEqual(cellsOf(['v_lights', 'v_master_mode_set_nav', 'v_toggle_landing_system', 'v_master_mode_set_scm', 'v_set_flight_mode']), [
    { kind: 'one', action: 'v_lights' },
    { kind: 'row', group: 'master', actions: ['v_master_mode_set_nav', 'v_master_mode_set_scm'] },
    { kind: 'one', action: 'v_toggle_landing_system' },
    { kind: 'one', action: 'v_set_flight_mode' },
  ]);
});

test('control context: foot, mining, salvage, combat, ground, flight', () => {
  const c = (mode: TelemetryContext['mode'], vehicle_type: string | null = null) => ({ mode, vehicle_type });
  const s = (operator_mode: string | null, quantum: string | null = null) => ({ actor: { operator_mode } as never, ship: { vehicle_type: null, quantum: quantum ? { state: quantum } : null } as never });
  assert.equal(controlContext(null, null), null);
  assert.equal(controlContext(c('menu'), null), null);
  assert.equal(controlContext(c('onfoot'), s(null)), 'foot');
  assert.equal(controlContext(c('eva'), s(null)), 'foot');
  assert.equal(controlContext(c('pilot'), s('mining')), 'mining');
  assert.equal(controlContext(c('pilot'), s('salvage')), 'salvage');
  assert.equal(controlContext(c('pilot'), s('guns')), 'combat');
  assert.equal(controlContext(c('pilot'), s('missile')), 'combat');
  assert.equal(controlContext(c('gunner'), s(null)), 'combat');
  assert.equal(controlContext(c('pilot', 'ground'), s('flight')), 'ground');
  assert.equal(controlContext(c('pilot', 'boat'), s(null)), 'ground');
  assert.equal(controlContext(c('pilot', 'ship'), s('flight', 'traveling')), 'flight', 'quantum counts as flight');
  assert.equal(controlContext(c('crew'), s(null)), 'flight');
});

test('default bars: at most 16, never dangerous, only ids of the map or its stateless list', () => {
  const mapped = new Set(map.groups.flatMap((g) => Object.keys(g.actions)));
  const stateless = map.stateless.filter((s) => !s.endsWith('*'));
  const dangerous = new Set([...samples.telemetry_actions.dangerous, 'v_eject', 'v_emergency_exit', 'v_self_destruct', 'v_power_toggle', 'v_power_set_off', 'v_power_toggle_thrusters', 'v_power_set_thrusters_off', 'v_toggle_qdrive_engagement', 'v_jettison_volatile_cargo']);
  assert.ok(DEFAULT_SETS.default?.length, 'a default set');
  for (const [set, ids] of Object.entries(DEFAULT_SETS)) {
    assert.ok(BAR_SETS.includes(set as never), set);
    assert.ok(ids!.length <= BAR_MAX, set);
    assert.equal(new Set(ids).size, ids!.length, `${set}: no duplicates`);
    for (const a of ids!) {
      assert.ok(mapped.has(a) || stateless.includes(a), `${set}: ${a} is in the map`);
      assert.ok(!dangerous.has(a), `${set}: ${a} is dangerous`);
    }
  }
  // Flight: NAV, SCM, the modes, gear, lights, doors, locks, shields, weapons, gimbals, flight ready.
  for (const a of ['v_master_mode_set_nav', 'v_master_mode_set_scm', 'v_toggle_landing_system', 'v_lights', 'v_flightready']) assert.ok(DEFAULT_SETS.flight!.includes(a), a);
  assert.equal(DEFAULT_SETS.foot![0], 'toggle_flashlight');
  // On foot no ship button (it would read NO SHIP and make the bar scroll).
  assert.ok(DEFAULT_SETS.foot!.every((a) => !a.startsWith('v_') || a === 'v_starmap'), DEFAULT_SETS.foot!.join(','));
});

test('the cockpit document: checked and rebuilt, newer never written over', () => {
  assert.deepEqual(parseDoc(null).doc, emptyDoc());
  assert.deepEqual(parseDoc('not json').doc, emptyDoc());
  const hostile = JSON.stringify({
    v: 1,
    rev: 3,
    extra: 'dropped',
    bars: [
      { id: 'main', name: '<b>x</b>', sets: { default: ['v_lights', 'v_lights', 'BAD id', '<img>', 7, ...Array.from({ length: 40 }, (_, i) => `a_${i}`)], combat: 'nope', nonsense: ['v_lights'] }, icon: 'x' },
      { id: 'main', sets: { default: ['v_flightready'] } },
      { id: 'elsewhere', sets: {} },
    ],
  });
  const { doc, newer } = parseDoc(hostile);
  assert.equal(newer, false);
  assert.equal(doc.rev, 3);
  assert.equal(doc.bars.length, 1, 'one bar per surface, known surfaces only');
  const b = doc.bars[0]!;
  assert.equal(b.name, 'Main window', 'names are never read from the document');
  assert.equal(b.sets.default!.length, BAR_MAX);
  assert.equal(b.sets.default![0], 'v_lights');
  assert.ok(b.sets.default!.every(validActionId));
  assert.deepEqual(Object.keys(b.sets), ['default']);
  assert.ok(!('extra' in doc) && !('icon' in b));
  // A newer document: the built-ins, and it stays as it is.
  const store = new Map<string, string>([[COCKPIT_DOC_KEY, JSON.stringify({ v: 2, bars: [] })]]);
  const storage = { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => void store.set(k, v) };
  assert.equal(loadDoc(storage).newer, true);
  assert.equal(saveDoc(storage, emptyDoc()), false);
  assert.equal(JSON.parse(store.get(COCKPIT_DOC_KEY)!).v, 2);
  // Blocked storage: nothing thrown.
  assert.equal(saveDoc({ getItem: () => null, setItem: () => { throw new Error('blocked'); } }, emptyDoc()), false);
});

test('bars per surface: built-ins until edited, edits saved, reset back to the built-in', () => {
  const store = new Map<string, string>();
  const storage = { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => void store.set(k, v) };
  let doc = loadDoc(storage).doc;
  const main = barOf(doc, 'main');
  assert.deepEqual(setOf(main, 'default'), [...DEFAULT_SETS.default!]);
  assert.deepEqual(setOf(main, 'foot'), [...DEFAULT_SETS.foot!]);
  assert.equal(hasOwnSet(main, 'default'), false);
  doc = withSet(doc, 'main', 'default', ['v_lights', 'v_flightready']);
  assert.ok(saveDoc(storage, doc));
  doc = loadDoc(storage).doc;
  assert.equal(doc.rev, 1);
  assert.deepEqual(setOf(barOf(doc, 'main'), 'default'), ['v_lights', 'v_flightready']);
  // The display window's bar is its own.
  assert.deepEqual(setOf(barOf(doc, 'display'), 'default'), [...DEFAULT_SETS.default!]);
  doc = withSet(doc, 'main', 'default', null);
  assert.equal(hasOwnSet(barOf(doc, 'main'), 'default'), false);
  assert.equal(doc.rev, 2);
});

test('two windows edit their own bars over one storage: no event needed, both edits survive', () => {
  const store = new Map<string, string>();
  const storage = { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => void store.set(k, v) };
  // Both windows loaded the same document; neither hears of the other's save.
  let main = loadDoc(storage).doc;
  let display = loadDoc(storage).doc;
  main = withSetStored(storage, main, 'main', 'default', ['v_lights']);
  assert.ok(saveDoc(storage, main));
  display = withSetStored(storage, display, 'display', 'default', ['v_flightready']);
  assert.ok(saveDoc(storage, display));
  const doc = loadDoc(storage).doc;
  assert.deepEqual(setOf(barOf(doc, 'main'), 'default'), ['v_lights'], "the main window's edit is kept");
  assert.deepEqual(setOf(barOf(doc, 'display'), 'default'), ['v_flightready']);
  assert.equal(doc.rev, 2);
  // Storage with nothing readable: this window's copy is the base.
  const blocked = { getItem: () => { throw new Error('blocked'); }, setItem: () => {} };
  assert.deepEqual(setOf(barOf(withSetStored(blocked, doc, 'main', 'foot', ['v_lights']), 'main'), 'default'), ['v_lights']);
});

test('the bar editor takes the shown set only when it opens, never while open', () => {
  const ed = readFileSync(new URL('../src/components/telemetry/controls/QuickBarEditor.svelte', import.meta.url), 'utf8');
  assert.match(ed, /set = untrack\(\(\) => initialSet\);/, 'a context change does not switch the set being edited');
  assert.doesNotMatch(ed, /set = initialSet;/);
});

test('editing a set: move up, move down, remove, add (no duplicate, at most 16, game ids only)', () => {
  const l = ['a', 'b', 'c'];
  assert.deepEqual(moveUp(l, 1), ['b', 'a', 'c']);
  assert.deepEqual(moveUp(l, 0), l);
  assert.deepEqual(moveDown(l, 1), ['a', 'c', 'b']);
  assert.deepEqual(moveDown(l, 2), l);
  assert.deepEqual(removeAt(l, 1), ['a', 'c']);
  assert.deepEqual(addAction(l, 'd'), ['a', 'b', 'c', 'd']);
  assert.deepEqual(addAction(l, 'a'), l);
  assert.deepEqual(addAction(l, 'Not An Id'), l);
  const full = Array.from({ length: BAR_MAX }, (_, i) => `x_${i}`);
  assert.deepEqual(addAction(full, 'y'), full);
});

test('cells: a set action alone is a single button (it names its target, press.ts buttonView)', () => {
  assert.deepEqual(cellsOf(['v_lights', 'v_master_mode_set_scm']), [
    { kind: 'one', action: 'v_lights' },
    { kind: 'one', action: 'v_master_mode_set_scm' },
  ]);
  assert.deepEqual(cellsOf(['v_master_mode_set_nav', 'v_lights', 'v_master_mode_set_scm']), [
    { kind: 'row', group: 'master', actions: ['v_master_mode_set_nav', 'v_master_mode_set_scm'] },
    { kind: 'one', action: 'v_lights' },
  ]);
});

test('the set shown: at once the first time, then only after 10 s untouched, counted from the latest touch', () => {
  assert.equal(BAR_IDLE_MS, 10_000);
  assert.equal(setSwitchWait({ want: 'flight', shown: null, touchedAt: 0, now: 5, first: true }), 0);
  assert.equal(setSwitchWait({ want: 'flight', shown: 'flight', touchedAt: 0, now: 5, first: false }), null);
  // Touched 9 s before the change: 1 s to go...
  assert.equal(setSwitchWait({ want: 'combat', shown: 'flight', touchedAt: 1_000, now: 10_000, first: false }), 1_000);
  // ... a touch 0.5 s after the change starts the wait over: never under a finger.
  assert.equal(setSwitchWait({ want: 'combat', shown: 'flight', touchedAt: 10_500, now: 10_500, first: false }), BAR_IDLE_MS);
  assert.equal(setSwitchWait({ want: 'combat', shown: 'flight', touchedAt: 10_500, now: 11_000, first: false }), BAR_IDLE_MS - 500);
  // Untouched for long enough: at once.
  assert.equal(setSwitchWait({ want: 'combat', shown: 'flight', touchedAt: 0, now: 50_000, first: false }), 0);
  // The bar's effect reads the touch time reactively, so each touch re-arms the timer.
  const qb = readFileSync(new URL('../src/components/telemetry/controls/QuickBar.svelte', import.meta.url), 'utf8');
  assert.match(qb, /let touchedAt = \$state\(0\);/);
  assert.match(qb, /setSwitchWait\(\{ want, shown: untrack\(\(\) => shown\), touchedAt, now: Date\.now\(\), first: !started \}\)/);
});
