// The review fixes of step U4: nothing unread is lost on save, unknown elements keep their kind
// and fields, ids dedupe without collisions, a clock stepping back, the store's save flow, and
// the windows' wiring (display stream in design mode, the press dialog in Cockpit view).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { docForSave, loadLayouts, panelIdsInUse, putPanel } from '../src/lib/designer/layouts.ts';
import { parsePanel, toStored } from '../src/lib/designer/panel.ts';
import { parseDesign, parseDesigns } from '../src/lib/designer/designs.ts';
import { followStep, startFollow, type PageLogic } from '../src/lib/designer/pageLogic.ts';
import { DesignerConflict, itemChange } from '../src/lib/designer/saveFlow.ts';
import { cleanPanel } from '../src/lib/designer/share.ts';
import { BUILTIN_PANELS } from '../src/lib/designer/builtins/index.ts';
import type { CockpitLayoutsView } from '../src/lib/contract/cockpit.ts';

const src = (p: string) => readFileSync(new URL(p, import.meta.url), 'utf8');

const newerPanel = { format: 'starorg-codex-panel', version: 2, name: 'From the future', size: { default: [4, 4] }, elements: [] };
const brokenLook = { format: 'starorg-codex-look', version: 'x' };
const withUnknown = {
  format: 'starorg-codex-panel',
  version: 1,
  name: 'Mixed',
  size: { default: [8, 6] },
  elements: [
    { kind: 'readout', at: [0, 0, 12, 12], signal: 'ship.speed' },
    { kind: 'radar_scope', at: [12, 0, 12, 12], range_km: 30, colours: ['#fff'] },
  ],
};

const view = (): CockpitLayoutsView => ({ state: 'ok', doc: { v: 1, rev: 3, panels: { future: newerPanel, mixed: withUnknown, ok: BUILTIN_PANELS['builtin-speed'] }, looks: { broken: brokenLook }, layouts: [] } as never });

test('items this version cannot read are kept and written back unchanged by any save', () => {
  const l = loadLayouts(view());
  assert.deepEqual(l.dropped.map((d) => [d.kind, d.id, d.newer]), [['panel', 'future', true], ['look', 'broken', false]]);
  assert.ok(panelIdsInUse(l).includes('future'), 'their ids are taken');
  // An unrelated save keeps them.
  const doc = docForSave({ ...putPanel(l, 'new-one', BUILTIN_PANELS['builtin-g']!), rev: l.rev });
  assert.deepEqual(doc.panels.future, newerPanel);
  assert.deepEqual(doc.looks.broken, brokenLook);
  assert.ok(doc.panels['new-one']);
});

test('an element of a kind this version lacks keeps its name and its fields through save and reload', () => {
  const l = loadLayouts(view());
  const el = l.panels.mixed!.panel.elements[1]!;
  assert.equal(el.kind, 'placeholder');
  const again = loadLayouts({ state: 'ok', doc: docForSave(l) });
  const back = docForSave(again).panels.mixed as unknown as typeof withUnknown;
  assert.deepEqual(back.elements[1], withUnknown.elements[1], 'its own fields, as it came');
  assert.deepEqual(again.panels.mixed!.newer.map((n) => n.name), ['radar_scope']);
  // Moved by the editor: the new place is written with the old fields.
  const p = again.panels.mixed!.panel;
  const moved = { ...p, elements: [p.elements[0]!, { ...p.elements[1]!, at: [12, 12, 12, 12] as [number, number, number, number] }] };
  assert.deepEqual((toStored(moved).elements[1] as unknown as { at: number[]; range_km: number }).at, [12, 12, 12, 12]);
  // A shared file carries the kind and the place only (no field this build cannot check).
  assert.deepEqual(cleanPanel(p).elements[1], { kind: 'radar_scope', at: [12, 0, 12, 12] });
  // An import never keeps the raw fields.
  const imp = parsePanel(withUnknown);
  assert.ok(imp.ok && !('raw' in imp.panel.elements[1]!));
});

test('duplicate page and design ids are renamed to ids nobody has', () => {
  const page = (id: string) => ({ id, name: id, panels: [], forms: {} });
  const d = parseDesign({ kind: 'design', id: 'd', name: 'D', pages: [page('page-2'), page('page-2'), page('page-2-1'), page('page-2')] })!.design;
  const ids = d.pages.map((p) => p.id);
  assert.equal(new Set(ids).size, ids.length, ids.join(','));
  const ds = parseDesigns([{ kind: 'design', id: 'x', pages: [] }, { kind: 'design', id: 'x', pages: [] }, { kind: 'design', id: 'x-2', pages: [] }]).designs.map((x) => x.id);
  assert.equal(new Set(ds).size, 3, ds.join(','));
});

test('a clock stepping back restarts the wait instead of stalling it', () => {
  const logic: PageLogic = { on: true, rules: [{ when: { signal: 'game.on_foot', is: true }, page: 'b' }], default: 'a', wait_ms: 1000 };
  const v = { 'game.on_foot': true };
  let s = followStep(startFollow('a'), logic, v, ['a', 'b'], 10_000);
  s = followStep(s, logic, v, ['a', 'b'], 5_000);
  s = followStep(s, logic, v, ['a', 'b'], 6_000);
  assert.equal(s.shown, 'b');
});

test('the store save flow: saved once; stale and unchanged: redone on the new file; changed: conflict; force writes', async () => {
  const fresh = () => loadLayouts({ state: 'ok', doc: { v: 1, rev: 1, panels: {}, looks: {}, layouts: [] } });
  let data = fresh();
  const saves: string[][] = [];
  let staleOnce = false;
  const io = {
    data: () => data,
    save: async (next: ReturnType<typeof putPanel>) => {
      if (staleOnce) {
        staleOnce = false;
        data = { ...fresh(), rev: 2, panels: { theirs: { panel: BUILTIN_PANELS['builtin-g']!, issues: [], newer: [] } } };
        throw Object.assign(new Error('stale'), { code: 'stale' });
      }
      saves.push(Object.keys(next.panels).sort());
    },
  };
  const edit = (l: Parameters<typeof putPanel>[0]) => putPanel(l, 'mine', BUILTIN_PANELS['builtin-speed']!);
  await itemChange(io, edit);
  assert.deepEqual(saves, [['mine']]);
  staleOnce = true;
  await itemChange(io, edit, (l) => !l.panels.mine);
  assert.deepEqual(saves.at(-1), ['mine', 'theirs'], 'redone on the new file: theirs kept');
  staleOnce = true;
  data = fresh();
  await assert.rejects(itemChange(io, edit, () => false), DesignerConflict);
  staleOnce = true;
  data = fresh();
  await itemChange(io, edit, () => false, true);
  assert.deepEqual(saves.at(-1), ['mine', 'theirs'], 'force writes over');
  await assert.rejects(itemChange({ data: () => data, save: async () => Promise.reject(new Error('disk')) }, edit), /disk/);
});

test('design mode in the display window starts, joins and holds the stream and keeps the bar', () => {
  const shell = src('../src/components/telemetry/display/DisplayDesignShell.svelte');
  assert.match(shell, /joinStep\(joined, st\?\.streaming\)/);
  assert.match(shell, /displayStartStep\(/);
  assert.match(shell, /telemetry\.start\(/);
  const app = src('../src/DisplayApp.svelte');
  // It starts nothing until it is known that no draft goes on this display.
  assert.match(app, /<DisplayDesignShell bar=\{designBar\} canStart=\{started\}>/);
  assert.match(shell, /if \(!canStart\) return;\n\s*untrack\(\(\) => \{\n\s*const step = joinStep/);
  assert.match(shell, /const o = \{ canStart, enabled:/);
  assert.match(app, /\{#snippet designBar\(b: ShellBar\)\}\s*<!--[^>]*-->\s*<DisplayBar/);
  assert.match(app, /ondrag=\{\(\) => void startDragging\(\)\}/);
});

test('Cockpit view shows the press dialog and drops a question left open when it closes', () => {
  const s = src('../src/components/screens/CockpitViewScreen.svelte');
  assert.match(s, /<PressConfirm \/>/);
  assert.match(s, /controls\.configure\(\{ transport: localPad\(telemetryApi\)/);
  assert.match(s, /onDestroy\(\(\) => \{\s*controls\.confirmOpen = false;\s*controls\.confirm = null;/);
  assert.match(src('../src/components/screens/TelemetryScreen.svelte'), /controls\.confirm = null;/);
});
