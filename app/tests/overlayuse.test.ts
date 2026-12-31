// Overlay designs in the app: saving with copies of a pack's items (lib/designer/overlayUse.ts),
// sharing and importing (share.ts), a content pack's overlay (packItems.ts), who plays alerts.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, writeFileSync } from 'node:fs';
import { BUILTIN_OVERLAYS } from '../src/lib/designer/builtins/overlays.ts';
import { BUILTIN_PANELS } from '../src/lib/designer/builtins/index.ts';
import { emptyLayouts, putOverlayDesign, restoreOverlayDesign } from '../src/lib/designer/layouts.ts';
import { BUILTIN_LOOKS } from '../src/lib/designer/look.ts';
import { OVERLAY_SLOTS, blankOverlay, type OverlayDesign } from '../src/lib/designer/overlayDesigns.ts';
import { hasTeamParts, otherSounds, overlaysUsing, pageNow, withOwnItems } from '../src/lib/designer/overlayUse.ts';
import { packGroups, readPackDocs, shareOverlay, type PackItem } from '../src/lib/designer/packItems.ts';
import type { Panel } from '../src/lib/designer/panel.ts';
import { applyImport, buildPreview, encodeShareCode, minify, readShareText, readShared } from '../src/lib/designer/share.ts';

const panel = (name: string, more: object[] = []): Panel => ({ format: 'starorg-codex-panel', version: 1, name, size: { default: [6, 4], min: [2, 2], max: [24, 12] }, elements: [{ kind: 'readout', at: [0, 0, 24, 12], signal: 'ship.speed' }, ...more] }) as unknown as Panel;
const look = (name: string) => ({ ...structuredClone(BUILTIN_LOOKS.ops!), name });
const rect = { x: 0, y: 0, w: 0.2, h: 0.2, effect: 'fade' as const };
const design = (more: Partial<OverlayDesign> = {}): OverlayDesign => ({
  ...blankOverlay('overlay-2', 'Mine'),
  look: 'look-p',
  crime_stat: true,
  sound: true,
  pages: [{ id: 'fly', name: 'Fly', look: 'phosphor', parts: [{ id: 'a', panel: 'pack-panel', ...rect }, { id: 'b', panel: 'builtin-speed', ...rect, show: { signal: 'game.in_ship', is: true } }, { id: 'c', panel: 'mine', ...rect }, { id: 'd', alerts: true, ...rect }] }, { id: 'foot', name: 'Foot', parts: [] }],
  logic: { on: true, rules: [{ when: { signal: 'game.on_foot', is: true }, page: 'foot' }], default: 'fly', wait_ms: 500 },
  ...more,
});
const item = (o: Partial<PackItem>): PackItem => ({ ref: 'pack-panel', kind: 'panel', pack: 'p', packName: 'Night', name: 'Speedy', local: false, license: 'MIT', panel: null, look: null, screen: null, overlay: null, error: null, ...o });

test('a save copies what is a pack’s into yours and names the copies; the rest stays as it is', () => {
  const l = emptyLayouts();
  l.panels.mine = { panel: panel('Speedy'), issues: [], newer: [] };
  const from = { panels: { ...l.panels, 'pack-panel': { panel: panel('Speedy') } }, looks: { 'look-p': look('Dim') } };
  const r = withOwnItems(l, l, design(), from);
  assert.deepEqual(r.copied, ['Speedy', 'Dim']);
  const [pid] = Object.keys(r.parts.panels).filter((k) => k !== 'mine');
  const [lid] = Object.keys(r.parts.looks);
  assert.deepEqual(r.design.pages[0]!.parts.map((p) => p.panel), [pid, 'builtin-speed', 'mine', undefined]);
  assert.equal(r.design.look, lid);
  assert.equal(r.design.pages[0]!.look, 'phosphor');
  assert.equal(r.parts.panels[pid!]!.panel.name, 'Speedy (copy)');
  const again = withOwnItems({ ...l, ...r.parts } as typeof l, r.parts, r.design, from);
  assert.equal(again.design, r.design, 'nothing to copy a second time');
  // The pack's items added again, in this overlay or another: the copies of the first save are used.
  const later = withOwnItems({ ...l, ...r.parts } as typeof l, r.parts, design(), from);
  assert.deepEqual([later.copied, later.design.look, later.design.pages[0]!.parts[0]!.panel], [[], lid, pid]);
  assert.deepEqual([Object.keys(later.parts.panels), Object.keys(later.parts.looks)], [Object.keys(r.parts.panels), Object.keys(r.parts.looks)]);
  // Changed since: it is the player's own now, so a new copy.
  const changed = structuredClone(r.parts);
  changed.panels[pid!]!.panel.size.default = [7, 4];
  assert.deepEqual(withOwnItems({ ...l, ...changed } as typeof l, changed, design(), from).copied, ['Speedy']);
});

test('a design says when its team parts stay off the stream', () => {
  const panelOf = (ref: string) => BUILTIN_PANELS[ref] ?? null;
  const team = Object.keys(BUILTIN_PANELS).find((id) => BUILTIN_PANELS[id]!.elements.some((e) => e.kind === 'party'))!;
  const with1 = (id: string) => design({ pages: [{ id: 'a', name: 'A', parts: [{ id: 'a', panel: id, ...rect }] }] });
  assert.equal(hasTeamParts(with1(team), panelOf), true);
  assert.equal(hasTeamParts(with1('builtin-speed'), panelOf), false);
  assert.equal(hasTeamParts(with1('nowhere'), panelOf), false);
});

test('shared: its panels and looks as indexes, without the CrimeStat and sound switches; imported with both off', async () => {
  const user = { mine: { panel: panel('Mine') } };
  const items = [item({ panel: { panel: panel('Speedy') } as PackItem['panel'] })];
  const f = shareOverlay(design(), '2.1.0', user, { 'look-p': look('Dim') }, items);
  const doc = JSON.parse(f.text);
  assert.deepEqual([doc.kind, doc.panels.length, doc.looks.length, doc.overlays.length], ['overlay', 2, 1, 1]);
  assert.ok(!f.text.includes('crime_stat') && !f.text.includes('"sound"') && !f.text.includes('overlay-2'));
  assert.deepEqual(f.packs.map((p) => p.items), [['panel "Speedy"']]);
  assert.deepEqual(JSON.parse(f.without!.text).overlays[0].pages[0].parts.map((p: { id: string }) => p.id), ['b', 'c', 'd']);
  // Turned on by hand in the file: still off.
  doc.overlays[0].crime_stat = doc.overlays[0].sound = true;
  const code = await encodeShareCode(minify({ fileName: '', text: JSON.stringify(doc) }));
  const back = await readShared(code!);
  assert.ok(back.ok);
  const p = buildPreview((back as { doc: Record<string, unknown> }).doc);
  assert.ok(p.ok);
  if (!p.ok) return;
  assert.deepEqual([p.preview.kind, p.preview.name, p.preview.overlay!.pages[0]!.parts], ['overlay', 'Mine', ['Speedy', 'Speed', 'Mine', 'Alerts in words']]);
  const r = applyImport(p.preview, { panelIds: [], lookIds: [], designIds: [], panelNames: ['Mine'], lookNames: [], designNames: [], overlayNames: ['Mine'] });
  const o = r.overlay!;
  assert.deepEqual([o.name, o.crime_stat, o.sound, o.w], ['Mine (imported)', false, false, 1920]);
  assert.deepEqual(o.pages[0]!.parts.map((x) => x.panel), [r.panels[0]!.id, 'builtin-speed', r.panels[1]!.id, undefined]);
  assert.equal(o.look, r.looks[0]!.id);
  assert.deepEqual(o.logic, design().logic);
});

test('an import’s dangerous buttons go, an unknown panel is named, a look of nobody becomes the HUD look', () => {
  const bad = panel('Boom', [{ kind: 'button', at: [0, 12, 12, 12], action: 'v_self_destruct' }]);
  const doc = { format: 'starorg-codex-layout', version: 1, kind: 'overlay', name: 'x', panels: [bad], looks: [], overlays: [{ ...design(), look: 'gone', pages: [{ id: 'a', name: 'A', parts: [{ id: 'a', panel: 'u0', ...rect }, { id: 'b', panel: 'panel-99', ...rect }] }] }] };
  const r = readShareText(JSON.stringify(doc));
  assert.ok(r.ok);
  const p = buildPreview((r as { doc: Record<string, unknown> }).doc);
  assert.ok(p.ok && p.preview.panels[0]!.removed.length === 1);
  if (!p.ok) return;
  assert.deepEqual(p.preview.overlay!.missing, ['panel-99']);
  assert.equal(applyImport(p.preview, { panelIds: [], lookIds: [], designIds: [], panelNames: [], lookNames: [], designNames: [] }).overlay!.look, 'hud');
  for (const overlays of [[], [{ kind: 'mfd' }], 'x', undefined]) assert.ok(!buildPreview({ format: 'starorg-codex-layout', version: 1, kind: 'overlay', overlays }).ok);
});

test('a content pack’s overlay: read-only under its own id, its panels never the user’s', () => {
  const text = shareOverlay(design(), '2.1.0', { mine: { panel: panel('Mine') } }, { 'look-p': look('Dim') }, []).text;
  const of = (id: string, t: string, kind: 'overlay' | 'mfd' = 'overlay') => ({ id, pack: 'p', pack_name: 'Night', kind, name: 'n', license: null, local: false, text: t }) as never;
  const [it, wrong] = readPackDocs([of('pk1', text), of('pk2', text, 'mfd')]);
  assert.deepEqual([it!.kind, it!.name, it!.error, it!.overlay!.design.id], ['overlay', 'Mine', null, 'pk1']);
  assert.deepEqual(it!.overlay!.design.pages[0]!.parts.map((p) => p.panel), ['builtin-speed', 'pk1-u0', undefined], 'the part whose panel was nowhere stayed behind');
  assert.ok(Object.hasOwn(it!.overlay!.panels, 'pk1-u0') && Object.hasOwn(it!.overlay!.looks, it!.overlay!.design.look));
  assert.match(wrong!.error!, /Not a screen document/);
  assert.equal(packGroups([it!], 'overlay').length, 1);
});

test('the file a pack is exported with: the fixture Rust reads, with the fields Rust lets out', () => {
  const at = new URL('../../fixtures/pack-export/overlay.json', import.meta.url);
  const text = shareOverlay(design({ name: 'My stream', follow_maker: true, instrument: 'blade' }), '2.1.0', { mine: { panel: panel('Mine') }, 'pack-panel': { panel: panel('Speedy') } }, { 'look-p': look('Dim') }, []).text;
  if (process.env.UPDATE_FIXTURES) writeFileSync(at, text);
  assert.equal(text, readFileSync(at, 'utf8'));
  const rs = readFileSync(new URL('../src-tauri/src/packs/export.rs', import.meta.url), 'utf8');
  const list = (n: string) => new RegExp(`${n}: &\\[&str\\] =\\s*&\\[([^\\]]+)\\]`).exec(rs)![1]!.match(/"([^"]+)"/g)!.map((x) => x.slice(1, -1));
  const file = JSON.parse(text);
  assert.deepEqual(Object.keys(file).sort(), list('OVERLAY_FIELDS').sort());
  assert.deepEqual(Object.keys(file.overlays[0]).sort(), list('STREAM_FIELDS').sort());
});

test('its preview page, who uses an item, and who plays alerts already', () => {
  const d = design();
  assert.equal(pageNow(d, { 'game.on_foot': true }), 1);
  assert.equal(pageNow({ ...d, logic: { ...d.logic!, on: false } }, { 'game.on_foot': true }), 0);
  assert.deepEqual(overlaysUsing([d], 'panel', 'mine').map((x) => x.name), ['Mine']);
  assert.deepEqual(overlaysUsing([d], 'look', 'phosphor', 'overlay-2'), []);
  const views = [{ name: 'Alerts', sound: { play: true }, widgets: { alerts: true } }, { name: 'Bar', sound: { play: true }, widgets: { alerts: false } }];
  assert.deepEqual(otherSounds('overlay-1', [d], views), ['Mine', 'Alerts']);
  assert.deepEqual(otherSounds('overlay-2', [d, design({ id: 'overlay-3', sound: false })], []), []);
});

test('the editor saves through the store’s conflict check and keeps the picture in memory', () => {
  const s = readFileSync(new URL('../src/components/designer/OverlayEditor.svelte', import.meta.url), 'utf8');
  assert.match(s, /designer\.change\(/);
  assert.match(s, /readAsDataURL/);
  assert.doesNotMatch(s, /localStorage|sessionStorage|fetch\(/);
  assert.ok(BUILTIN_OVERLAYS.every((b) => b.design.pages.every((p) => p.parts.every((x) => x.alerts || BUILTIN_PANELS[x.panel!]))));
});

test('undo of a delete never writes over an overlay that took the place since', () => {
  const back = blankOverlay('overlay-1', 'Old');
  const free = restoreOverlayDesign(emptyLayouts(), 'overlay-1', back);
  assert.equal(free.slot, 'overlay-1');
  const taken = restoreOverlayDesign(putOverlayDesign(emptyLayouts(), 'overlay-1', blankOverlay('overlay-1', 'New')), 'overlay-1', back);
  assert.equal(taken.slot, 'overlay-2');
  assert.equal(taken.parts.overlayDesigns!['overlay-1']!.name, 'New');
  assert.deepEqual([taken.parts.overlayDesigns!['overlay-2']!.name, taken.parts.overlayDesigns!['overlay-2']!.id], ['Old', 'overlay-2']);
  // Something this build cannot read counts as taken too.
  const l = emptyLayouts();
  l.unread.overlayDesigns['overlay-1'] = { version: 9 };
  assert.equal(restoreOverlayDesign(l, 'overlay-1', back).slot, 'overlay-2');
  let full = putOverlayDesign(emptyLayouts(), 'overlay-1', back);
  for (const s of OVERLAY_SLOTS) full = putOverlayDesign(full, s, blankOverlay(s, s));
  assert.throws(() => restoreOverlayDesign(full, 'overlay-1', back), /taken/);
});
