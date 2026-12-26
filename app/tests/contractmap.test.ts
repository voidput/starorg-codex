// The place of an open contract as map links (lib/designer/contractMap.ts): names in the Missions
// panel, none on a cockpit's key, nothing about the player in a link. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { NO_CONTRACT, NO_LAB_DATA, NO_PLACE, mapKeys, mapLinks } from '../src/lib/designer/contractMap.ts';
import { actionsOf, parsePanel, signalsOf, walk, type Element, type Panel } from '../src/lib/designer/panel.ts';
import { surfaceReport } from '../src/lib/designer/surfaces.ts';
import { BUILTIN_PANELS } from '../src/lib/designer/builtins/index.ts';
import type { ActiveMission, MissionsView } from '../src/lib/contract/telemetry.ts';

const read = (p: string) => readFileSync(new URL(p, import.meta.url), 'utf8');
const samples = JSON.parse(read('../src/lib/contract/samples.gen.json')) as { telemetry_missions_joined: MissionsView };
const tracked = samples.telemetry_missions_joined.active.find((m) => m.tracked)!;
const view = (map: ActiveMission['map'], on: boolean | null = true) => ({ active: [{ ...tracked, map, tracked: on }] });
const place = (n: number) => ({ name: `Mock Place ${n}`, record: `Mock_${n}`, system: 'Stanton' });

test('the backend sample: the step names a place, the link has its system and record only', () => {
  assert.deepEqual(mapLinks(tracked.map), [{ name: 'Mock Harbor', system: 'Stanton', target: { kind: 'place', system: 'Stanton', record: 'Mock1_Harbor' } }]);
});

test('places in order, else the system, else nothing', () => {
  assert.deepEqual(mapLinks({ places: [place(1), place(2)], system: null }).map((l) => l.name), ['Mock Place 1', 'Mock Place 2']);
  assert.deepEqual(mapLinks({ places: [], system: 'Pyro' }), [{ name: null, system: 'Pyro', target: { kind: 'system', system: 'Pyro' } }]);
  assert.deepEqual(mapLinks({ places: [], system: null }), []);
  assert.deepEqual(mapLinks(undefined), []);
});

test('the cockpit keys: the tracked contract only, and never a name', () => {
  const words = (map: ActiveMission['map']) => mapKeys(view(map), 'LIVE').keys.map((k) => k.label);
  assert.deepEqual(words({ places: [place(1)], system: null }), ['Open on map']);
  assert.deepEqual(words({ places: [place(1), place(2), place(3)], system: null }), ['Place 1', 'Place 2', 'Place 3']);
  assert.deepEqual(words({ places: [], system: 'Pyro' }), ['Open system map']);
  for (const map of [{ places: [place(1), place(2)], system: null }, { places: [], system: 'Pyro' }]) {
    for (const k of mapKeys(view(map), 'PTU').keys) {
      assert.ok(k.says.startsWith(k.label), 'the visible words lead the spoken ones');
      assert.ok(!/Mock|Pyro|Stanton/.test(k.label + k.says), k.says);
    }
  }
});

test('without a key it says why', () => {
  const map = { places: [place(1)], system: null };
  for (const v of [null, { active: [] }, view(map, false), view(map, null)]) assert.deepEqual(mapKeys(v, 'LIVE'), { keys: [], note: NO_CONTRACT });
  assert.equal(mapKeys(view(undefined), 'LIVE').note, NO_PLACE);
  for (const ch of ['EPTU', '', null]) assert.equal(mapKeys(view(map), ch).note, NO_LAB_DATA);
});

test('the ready-made panel: every shape has the key, no action, plain signals, off the stream', () => {
  const panel = (BUILTIN_PANELS as Record<string, Panel>)['builtin-current-contract']!;
  const r = parsePanel(JSON.parse(JSON.stringify(panel)));
  assert.ok(r.ok && r.issues.length === 0);
  for (const els of [panel.elements, ...['strip', 'tall', 'column'].map((s) => panel.shapes![s as 'strip']!.elements)]) {
    let n = 0;
    walk(els as Element[], '', (e) => {
      if (e.kind === 'map') n++;
      assert.deepEqual(actionsOf(e), []);
    });
    assert.equal(n, 1);
  }
  assert.ok(signalsOf(panel).every((id) => id.startsWith('mission.')));
  const why = (s: string) => surfaceReport(panel).find((x) => x.surface === s)!.reasons.join(' ');
  assert.match(why('overlay'), /map key is left out/);
  assert.match(why('device'), /works on the PC only/);
});

test('only the windows of the PC offer the map, and the display may open it', () => {
  const load = '@/lib/stores/contractMap.svelte';
  assert.ok(read('../src/App.svelte').includes(load) && read('../src/DisplayApp.svelte').includes(load));
  assert.ok(!read('../src/RemoteApp.svelte').includes(load));
  assert.ok((JSON.parse(read('../src-tauri/display-commands.json')) as { commands: string[] }).commands.includes('open_lab'));
});
