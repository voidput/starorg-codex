// Content pack looks and panels in the designer (lib/designer/packItems.ts), and the user's own
// ones as pack files (lib/designer/share.ts packDocText). The Rust half of the export round trip
// (contract/tests_packs.rs) exports, installs and hands back the same fixtures/pack-export files.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readFileSync, readdirSync } from 'node:fs';
import type { PackDocument } from '../src/lib/contract/packs.ts';
import { demoCockpitDoc } from '../src/lib/contract/mock-cockpit.ts';
import { addPanel, newDesign, parseDesign, removePanel } from '../src/lib/designer/designs.ts';
import { designsOf, docForSave, loadLayouts, putDesign } from '../src/lib/designer/layouts.ts';
import { BUILTIN_LOOKS } from '../src/lib/designer/look.ts';
import { groupLabel, lookOptions, lookThere, missingLabel, packDesigns, packGroups, readPackDocs, withPackLooks, withPackNames, withPackPanels, screenNotes, shareDesign } from '../src/lib/designer/packItems.ts';
import { PART_DOES, noKeys, reviewItems } from '../src/lib/designer/pluginReview.ts';
import { applyImport, buildPreview, cleanPanel, exportDesign, packDocText } from '../src/lib/designer/share.ts';
import { BUILTIN_PANELS } from '../src/lib/designer/builtins/index.ts';
import { ELEMENT_KINDS, PRESS_KINDS, actionsOf, buttonsOf, signalsOf } from '../src/lib/designer/panel.ts';
import { lookFor, panelFor } from '../src/lib/designer/viewer.ts';

const fixture = (p: string) => readFileSync(new URL(`../../fixtures/${p}`, import.meta.url), 'utf8');
const doc = (kind: 'look' | 'panel' | 'mfd', id: string, text: string, over: Partial<PackDocument> = {}): PackDocument => ({ pack: 'example.night-flight', pack_name: 'Night flight', id, kind, name: 'Listed', text, local: false, plugin: false, license: 'CC-BY-4.0', ...over });
const PANEL = '00000000000000a1';
const LOOK = '00000000000000b1';
const items = readPackDocs([doc('panel', PANEL, fixture('pack-sample/panels/speed.json')), doc('look', LOOK, fixture('pack-sample/looks/dim-red.json'))]);

test('a pack panel is read as an import: dangerous buttons go, newer parts are placeholders', () => {
  const p = items[0]!.panel!;
  assert.equal(items[0]!.name, 'Speed and lights');
  assert.deepEqual(p.removed.map((b) => b.action), ['v_self_destruct']);
  assert.ok(!JSON.stringify(p.panel).includes('v_self_destruct'));
  assert.deepEqual(p.buttons.map((b) => [b.label, b.action, b.relabelled]), [['Gear', 'v_lights', true]]);
  assert.ok(p.newer.length > 0);
  assert.deepEqual(items[1]!.look!.failures.map((f) => f.kind), ['contrast']);
});

test('what does not read, or has an id that is not its own, is listed with the reason', () => {
  const good = fixture('pack-sample/panels/speed.json');
  const r = readPackDocs([
    doc('panel', 'a1', '{ nope'),
    doc('panel', 'a2', fixture('pack-sample/looks/dim-red.json')),
    doc('panel', 'a3', JSON.stringify({ ...JSON.parse(good), version: 99 })),
    // A share file is no pack document.
    doc('panel', 'a4', JSON.stringify({ format: 'starorg-codex-layout', version: 1, kind: 'panel', panels: [JSON.parse(good)] })),
    doc('panel', 'a5', ' '.repeat(300 * 1024)),
    doc('panel', 'builtin-speed', good),
    doc('look', 'hud', fixture('pack-sample/looks/dim-red.json')),
    doc('panel', 'a.b:c', good),
    doc('panel', 'a6', good),
    doc('panel', 'a6', good),
  ]);
  assert.equal(r.length, 10);
  assert.deepEqual(r.map((x) => x.error === null), [false, false, false, false, false, false, false, false, true, false]);
  assert.ok(r.filter((x) => x.error).every((x) => !x.panel && !x.look && x.error!.length > 5));
  assert.match(r[2]!.error!, /newer version/);
  assert.equal(r[0]!.name, 'Listed', 'named as the pack list names it');
  // None of the refused ones stands in for a built-in.
  assert.notEqual(panelFor('builtin-speed', withPackPanels({}, r))!.name, 'Speed and lights');
  assert.equal(lookFor('hud', withPackLooks({}, r)), BUILTIN_LOOKS.hud);
});

test('grouped by pack; the user’s own wins an id; look pickers list them under the pack', () => {
  const more = readPackDocs([doc('look', 'c1', fixture('pack-sample/looks/dim-red.json'), { pack: 'a.pack', pack_name: 'A pack', local: true })]);
  const g = packGroups([...items, ...more], 'look');
  assert.deepEqual(g.map((x) => [x.name, x.local, x.items.length]), [['A pack', true, 1], ['Night flight', false, 1]]);
  const own = { [LOOK]: { ...BUILTIN_LOOKS.dark, name: 'Mine' } };
  assert.equal(withPackLooks(own, items)[LOOK]!.name, 'Mine');
  const o = lookOptions({}, [...items, ...more]);
  assert.deepEqual(o.map((x) => x.label), ['Built-in', 'Ship makers', 'Pack: A pack (local)', 'Pack: Night flight']);
});

function placed() {
  const d0 = newDesign('design-1', 'Flight', 'wide', LOOK);
  return withPackNames(addPanel(d0, 0, 'wide', PANEL, [8, 6], {}, 'p1')!, items);
}

test('a design keeps the names of its pack items, through a save and a removed pack', () => {
  const d = placed();
  assert.deepEqual(d.pack_items, { [PANEL]: { pack: 'Night flight', name: 'Speed and lights' }, [LOOK]: { pack: 'Night flight', name: 'Dim red' } });
  assert.equal(withPackNames(d, items), d, 'nothing to change');
  const l0 = loadLayouts({ state: 'ok', doc: { v: 1, rev: 1, panels: {}, looks: {}, layouts: [] } });
  const back = loadLayouts({ state: 'ok', doc: docForSave({ ...l0, ...putDesign(l0, d) }) });
  const saved = designsOf(back).designs[0]!;
  assert.deepEqual(saved, d);
  // The pack is gone: the panel is still on the page and in its place, with its name.
  assert.equal(panelFor(PANEL, withPackPanels(back.panels, [])), null);
  assert.equal(saved.pages[0]!.panels.length, 1);
  assert.equal(saved.pages[0]!.forms.wide!.length, 1);
  assert.equal(missingLabel(saved, PANEL), 'missing: Night flight: Speed and lights');
  assert.ok(!lookThere(LOOK, withPackLooks({}, [])));
  assert.equal(missingLabel(saved, LOOK), 'missing: Night flight: Dim red');
  assert.equal(missingLabel(null, PANEL), `missing: ${PANEL}`);
  assert.deepEqual(withPackNames(saved, []).pack_items, d.pack_items, 'kept while the pack is off');
  // Off the page: its name goes too.
  assert.deepEqual(Object.keys(withPackNames(removePanel(saved, 0, 'p1'), []).pack_items!), [LOOK]);
});

test('names in a stored design are cleaned, and only of what it uses', () => {
  const r = parseDesign({ ...placed(), pack_items: { [PANEL]: { pack: 'A‮B\u0007', name: 'x'.repeat(90), more: 1 }, [LOOK]: 'no', other: { pack: 'a', name: 'b' }, __proto__: { pack: 'a', name: 'b' } } })!;
  assert.deepEqual(Object.keys(r.design.pack_items!), [PANEL]);
  assert.ok(!/[‮\u0007]/.test(r.design.pack_items![PANEL]!.pack));
  assert.equal(r.design.pack_items![PANEL]!.name.length, 40);
});

test('a shared design carries its pack items as panels and looks, with no name or id of this PC', () => {
  const panels = withPackPanels({}, items);
  const looks = withPackLooks({}, items);
  const f = exportDesign(placed(), '2.0.0', (r) => panels[r]?.panel ?? null, (r) => looks[r] ?? null);
  for (const no of ['pack_items', 'Night flight', PANEL, LOOK]) assert.ok(!f.text.includes(no), no);
  const p = buildPreview(JSON.parse(f.text));
  assert.ok(p.ok);
  const none = { panelIds: [], lookIds: [], designIds: [], panelNames: [], lookNames: [], designNames: [] };
  const res = applyImport(p.preview, none);
  assert.equal(res.panels.length, 1);
  assert.equal(res.looks.length, 1);
  assert.equal(res.design!.pack_items, undefined);
});

test('the user’s own look and panel as pack files: the fixture files, read back equal', () => {
  const l = loadLayouts({ state: 'ok', doc: demoCockpitDoc() });
  const panel = l.panels['panel-demo0001']!.panel;
  const look = l.looks['look-demo0001']!;
  assert.equal(packDocText('panel', panel), fixture('pack-export/panel.json'));
  assert.equal(packDocText('look', look), fixture('pack-export/look.json'));
  for (const no of ['demo0001', '"id"', '"app"']) assert.ok(!(packDocText('panel', panel) + packDocText('look', look)).includes(no), no);
  const back = readPackDocs([doc('panel', PANEL, packDocText('panel', panel)), doc('look', LOOK, packDocText('look', look))]);
  assert.deepEqual(back[0]!.panel!.panel, cleanPanel(panel));
  assert.deepEqual(back[0]!.panel!.issues, []);
  assert.deepEqual(back[1]!.look!.look, look);
});

test('Rust’s list of document fields is what the clean-up writes', () => {
  const rs = readFileSync(new URL('../src-tauri/src/packs/export.rs', import.meta.url), 'utf8');
  const list = (n: string) => new RegExp(`${n}: &\\[&str\\] = &\\[([^\\]]+)\\]`).exec(rs)![1]!.match(/"([^"]+)"/g)!.map((s) => s.slice(1, -1));
  const full = cleanPanel({ ...items[0]!.panel!.panel, title: 'T', needs: { context: ['ship'], empty: 'e' }, shapes: { tall: { elements: [] } } });
  assert.deepEqual(Object.keys(full).sort(), list('PANEL_FIELDS').sort());
  assert.deepEqual(Object.keys(JSON.parse(packDocText('look', { ...BUILTIN_LOOKS.ops, palette: { accents: ['#5ec8f0', '#e88ad0'], spread: 'parts', rows: 'on', keys: 'plain' } }))).sort(), list('LOOK_FIELDS').sort());
});

test('sharing a design names the packs it copies from, with their licence, and can leave them out', () => {
  const own = { 'panel-own': { panel: { ...items[0]!.panel!.panel, name: 'My own' } } };
  let d = addPanel(placed(), 0, 'wide', 'panel-own', [4, 4], {}, 'p2')!;
  d = addPanel(d, 0, 'wide', 'builtin-speed', [4, 4], {}, 'p3')!;
  d = { ...d, pages: d.pages.map((p) => ({ ...p, look: LOOK })) };
  const s = shareDesign(d, '2.0.0', own, {}, items);
  assert.deepEqual(s.packs, [{ pack: 'example.night-flight', name: 'Night flight', license: 'CC-BY-4.0', local: false, plugin: false, items: ['panel "Speed and lights"', 'look "Dim red"'] }]);
  const read = (text: string) => {
    const p = buildPreview(JSON.parse(text));
    assert.ok(p.ok);
    return p.preview;
  };
  assert.deepEqual(read(s.text).panels.map((p) => p.name).sort(), ['My own', 'Speed and lights']);
  const w = read(s.without!.text);
  assert.deepEqual(w.panels.map((p) => p.name), ['My own'], 'only what is yours');
  assert.equal(w.looks.length, 0);
  assert.equal(w.design!.missing.length, 0, 'no place points at nothing');
  assert.equal(w.design!.design.hints.look, 'hud');
  assert.equal(w.design!.design.pages[0]!.look, undefined);
  assert.equal(w.design!.design.pages[0]!.panels.length, 2);
  assert.equal(w.design!.design.pages[0]!.forms.wide!.length, 2);
  for (const no of [PANEL, LOOK, 'Speed and lights', 'Dim red']) assert.ok(!s.without!.text.includes(no), no);
  // A pack without a licence says so by null; a design with nothing of a pack has no such part.
  const none = readPackDocs([doc('panel', PANEL, fixture('pack-sample/panels/speed.json'), { license: null })]);
  assert.equal(shareDesign(d, '2', own, {}, none).packs[0]!.license, null);
  const plain = shareDesign(newDesign('design-2', 'Plain', 'wide', 'hud'), '2', own, {}, items);
  assert.deepEqual([plain.packs, plain.without], [[], null]);
});

test('a pack item that is missing now leaves no id of this PC in a shared design', () => {
  const s = shareDesign(placed(), '2', {}, {}, []);
  for (const no of [PANEL, LOOK]) assert.ok(!s.text.includes(no), no);
  assert.deepEqual(s.packs, []);
});

test('lists of pack items take two of one id without breaking', () => {
  const two = readPackDocs([doc('panel', 'dev-1', fixture('pack-sample/panels/speed.json'), { local: true }), doc('panel', 'dev-1', fixture('pack-sample/panels/speed.json'), { local: true })]);
  assert.equal(two.length, 2);
  const src = (p: string) => readFileSync(new URL(`../src/components/${p}`, import.meta.url), 'utf8');
  assert.doesNotMatch(src('designer/PackItems.svelte'), /as it \(it\.ref\)/);
  assert.doesNotMatch(src('settings/packs/PacksSection.svelte'), /s\.dev as p \(p\.info\.id\)/);
});

// ---- Whole screens ------------------------------------------------------------------------------

const SCREEN = '00000000000000c1';
const NIGHT = fixture('pack-sample/mfds/night-desk.json');
const screenItem = () => readPackDocs([doc('mfd', SCREEN, NIGHT)])[0]!;

test('a pack screen is read as an import, with the panels and looks it brings', () => {
  const it = screenItem();
  assert.equal(it.error, null);
  assert.deepEqual([it.kind, it.name], ['screen', 'Night desk']);
  const s = it.screen!;
  assert.deepEqual([s.design.id, s.design.pages.map((p) => p.name)], [SCREEN, ['Flight', 'Speed']]);
  assert.deepEqual(s.design.pages[0]!.panels.map((p) => p.panel), [`${SCREEN}-u0`, 'builtin-speed']);
  assert.equal(s.design.hints.look, `${SCREEN}-l0`);
  // Dangerous buttons are gone from what is drawn, shown and duplicated.
  assert.ok(!JSON.stringify([s.panels, s.preview]).includes('"action":"v_self_destruct"') || s.preview.panels[0]!.removed.length === 1);
  assert.ok(!JSON.stringify(s.panels).includes('v_self_destruct'));
  assert.deepEqual(screenNotes(s), ['1 dangerous button removed', 'parts need a newer version', 'fails a contrast check']);
  // A panel of a newer version is named, with the pack.
  const later = s.design.pages[1]!.panels[1]!.panel;
  assert.equal(missingLabel(s.design, later), 'missing: Night flight: builtin-not-made-yet');
  // Drawn from the maps the window uses; the parts are not offered on their own.
  const all = [it];
  assert.equal(panelFor(`${SCREEN}-u0`, withPackPanels({}, all))!.name, 'Speed and lights');
  assert.equal(lookFor(`${SCREEN}-l0`, withPackLooks({}, all)).name, 'Dim red');
  assert.equal(packGroups(all, 'panel').length + packGroups(all, 'look').length, 0);
  assert.equal(packGroups(all, 'screen')[0]!.name, 'Night flight');
  assert.deepEqual(packDesigns(all).map((d) => d.id), [SCREEN]);
  assert.ok(!lookOptions({}, all).some((g) => g.label.startsWith('Pack')), 'only the built-in groups');
});

test('a pack screen never names a panel or look of this PC', () => {
  const raw = JSON.parse(NIGHT);
  raw.layouts[0].pages[0].panels[0].panel = 'panel-demo0001';
  raw.layouts[0].hints.look = 'look-demo0001';
  raw.layouts[0].pack_items = { 'panel-demo0001': { pack: 'Someone', name: 'Else' } };
  const s = readPackDocs([doc('mfd', SCREEN, JSON.stringify(raw))])[0]!.screen!;
  const own = { 'panel-demo0001': { panel: items[0]!.panel!.panel } };
  assert.equal(panelFor(s.design.pages[0]!.panels[0]!.panel, own), null);
  assert.equal(missingLabel(s.design, s.design.pages[0]!.panels[0]!.panel), 'missing: Night flight: panel-demo0001');
  assert.ok(!JSON.stringify(s.design).includes('Someone'));
});

test('a file in mfds/ that is not a screen, is newer or too big is named with the reason', () => {
  const err = (text: string) => readPackDocs([doc('mfd', SCREEN, text)])[0]!;
  const raw = JSON.parse(NIGHT);
  assert.equal(err(fixture('pack-sample/panels/speed.json')).error, 'Not a screen document.');
  assert.equal(err(JSON.stringify({ ...raw, kind: 'panel' })).error, 'Not a screen document.');
  assert.match(err(JSON.stringify({ ...raw, version: 2 })).error!, /newer version/);
  assert.match(err(JSON.stringify({ ...raw, layouts: [] })).error!, /no design/);
  assert.match(err(NIGHT + ' '.repeat(256 * 1024)).error!, /256 KB/);
  assert.equal(err('{').screen, null);
  for (const t of [JSON.stringify({ ...raw, kind: 'panel' }), '{']) assert.ok(!err(t).error!.includes('mfd'));
});

test('duplicating a pack screen adds your own copy with its panels and looks', () => {
  const none = { panelIds: [], lookIds: [], designIds: [], panelNames: [], lookNames: [], designNames: ['Night desk'] };
  const r = applyImport(screenItem().screen!.preview, none);
  assert.equal(r.design!.name, 'Night desk (imported)');
  assert.notEqual(r.design!.id, SCREEN);
  assert.equal(r.design!.pages[0]!.panels[0]!.panel, r.panels[0]!.id);
  assert.equal(r.design!.hints.look, r.looks[0]!.id);
  assert.ok(!JSON.stringify(r).includes('v_self_destruct'));
});

test('the user’s own screen as a pack file: the fixture file, read back equal', () => {
  const l = loadLayouts({ state: 'ok', doc: demoCockpitDoc() });
  const d = designsOf(l).designs[0]!;
  const text = shareDesign(d, '2.0.0', l.panels, l.looks, []).text;
  assert.equal(text, fixture('pack-export/screen.json'));
  const s = readPackDocs([doc('mfd', SCREEN, text)])[0]!.screen!;
  assert.deepEqual(s.preview.unreadable, []);
  const r = applyImport(s.preview, { panelIds: [], lookIds: [], designIds: [], panelNames: [], lookNames: [], designNames: [] });
  const again = exportDesign(r.design!, '2.0.0', (id) => r.panels.find((p) => p.id === id)?.panel ?? null, (id) => r.looks.find((x) => x.id === id)?.look ?? null);
  // The dangerous buttons are what an import takes out; the rest is the same.
  const danger = s.preview.panels.some((p) => p.removed.length);
  if (!danger) assert.equal(again.text, text);
  assert.equal(r.design!.pages.length, d.pages.length);
  // Rust's lists of what a screen and its design may hold are what sharing writes.
  const rs = readFileSync(new URL('../src-tauri/src/packs/export.rs', import.meta.url), 'utf8');
  const list = (n: string) => new RegExp(`${n}: &\\[&str\\] =\\s*&\\[([^\\]]+)\\]`).exec(rs)![1]!.match(/"([^"]+)"/g)!.map((x) => x.slice(1, -1));
  const file = JSON.parse(text);
  assert.deepEqual(Object.keys(file).sort(), list('SCREEN_FIELDS').sort());
  for (const k of Object.keys(file.layouts[0])) assert.ok(list('DESIGN_FIELDS').includes(k), k);
});

/** The packs of the community designs repository, unpacked: `CODEX_DESIGN_REPO=<clone>/packs`. */
test('the designs repository’s screens read whole', { skip: !process.env.CODEX_DESIGN_REPO }, () => {
  const root = process.env.CODEX_DESIGN_REPO!;
  let n = 0;
  for (const pack of readdirSync(root, { withFileTypes: true }).filter((e) => e.isDirectory())) {
    for (const [folder, kind] of [['mfds', 'mfd'], ['panels', 'panel'], ['looks', 'look']] as const) {
      const dir = `${root}/${pack.name}/${folder}`;
      if (!existsSync(dir)) continue;
      for (const f of readdirSync(dir)) {
        const it = readPackDocs([doc(kind, SCREEN, readFileSync(`${dir}/${f}`, 'utf8'))])[0]!;
        n++;
        assert.equal(it.error, null, `${pack.name}/${folder}/${f}`);
        const parts = it.screen ? [...it.screen.preview.panels, ...it.screen.preview.looks] : [it.panel ?? it.look!];
        const issues = parts.flatMap((p) => ('removed' in p ? [...p.removed, ...p.newer, ...p.issues, ...p.unlisted] : p.failures));
        console.log(`${pack.name}/${folder}/${f}: ${it.name}${it.screen ? `, ${it.screen.design.pages.length} pages, notes [${screenNotes(it.screen)}], unreadable [${it.screen.preview.unreadable}]` : ''}, issues ${JSON.stringify(issues)}`);
      }
    }
  }
  assert.ok(n > 0);
});

test('Cockpits and the Designer list the packs’ screens with the same component', () => {
  const src = (f: string) => readFileSync(new URL(`../src/components/${f}`, import.meta.url), 'utf8');
  const page = src('screens/CockpitsScreen.svelte');
  assert.match(page, /<PackScreens \{sample\} \{theme\}>\s*\{#snippet actions\(it, pack\)\}<OpenOn /);
  assert.match(src('designer/ScreensTab.svelte'), /<PackScreens /);
  // Yours first, then the packs'; "none yet" belongs to yours only, so the packs show without any.
  assert.ok(page.indexOf('<ReadyMade ') > page.indexOf('id="screens-yours"') && page.indexOf('<ReadyMade ') < page.indexOf('<PackScreens '));
  assert.ok(page.indexOf('id="screens-yours"') < page.indexOf('<PackScreens '));
  // Yours shows only when there are any; Classic pages come last, then the settings, closed.
  assert.match(page, /\{#if designer\.designs\.length\}\s*<section[^>]*aria-labelledby="screens-yours"/);
  assert.ok(page.indexOf('<PackScreens ') < page.indexOf('<DisplaySettings />'));
  // Classic pages are no longer offered (2.2).
  assert.doesNotMatch(page, /Classic pages|screens-classic/);
  assert.match(page, /let settings = \$state\(false\);/);
});

// ---- A plugin's cockpit content (docs/plans/specs/plugin-sandbox.md 22.10), made up ------------------

const FEED = { pack: 'com.example.feed', pack_name: 'Feed', plugin: true, license: null };
const at = [0, 0, 24, 6];
const WIDGET = {
  format: 'starorg-codex-panel',
  version: 1,
  name: 'Feed widget',
  title: 'See www.example.com <b>now</b>',
  elements: [
    { kind: 'button', at, action: 'v_lights', label: '<img src=x onerror=1>' },
    { kind: 'button', at: [0, 6, 24, 6], action: 'v_self_destruct', label: 'Refuel' },
    { kind: 'hologram', at: [0, 12, 24, 6] },
    { kind: 'readout', at: [0, 18, 24, 6], signal: 'identity.balance' },
  ],
};
const LAYOUT = { format: 'starorg-codex-layout', version: 1, kind: 'mfd', name: 'Feed screen', app: 'x', panels: [WIDGET], looks: [], layouts: [{ ...newDesign('own', 'Feed screen', 'wide', 'hud'), pages: addPanel(newDesign('own', 'Feed screen', 'wide', 'hud'), 0, 'wide', 'u0', [8, 6], {}, 'p1')!.pages }] };

test('content_goes_through_the_import_readers: listed as an import lists it, with no choice to keep anything', () => {
  // Even where the caller asks to keep dangerous buttons.
  const [w, s] = readPackDocs([doc('panel', PANEL, JSON.stringify(WIDGET), FEED), doc('mfd', LOOK, JSON.stringify(LAYOUT), FEED)], { keepDangerous: true });
  const same = buildPreview({ format: 'starorg-codex-layout', version: 1, kind: 'panel', panels: [WIDGET] });
  assert.ok(same.ok);
  for (const p of [w!.panel!, s!.screen!.preview.panels[0]!]) {
    assert.deepEqual(p.removed.map((b) => b.action), ['v_self_destruct']);
    assert.ok(!JSON.stringify(p.panel).includes('v_self_destruct'));
    assert.ok(p.newer.some((n) => n.name === 'hologram'));
    assert.deepEqual(p.identity.map((i) => i.signal), ['identity.balance']);
    assert.deepEqual([p.panel, p.buttons, p.removed, p.newer, p.identity, p.issues], [same.preview.panels[0]!.panel, same.preview.panels[0]!.buttons, same.preview.panels[0]!.removed, same.preview.panels[0]!.newer, same.preview.panels[0]!.identity, same.preview.panels[0]!.issues]);
  }
  // The words of a document are text: nothing draws them as anything else, and no address is followed.
  for (const f of ['PanelBody.svelte', 'CustomPanel.svelte', 'elements/TextElement.svelte', 'elements/ButtonElement.svelte', 'elements/ControlKey.svelte', 'elements/KeyStill.svelte']) {
    const src = readFileSync(new URL(`../src/components/designer/${f}`, import.meta.url), 'utf8');
    assert.doesNotMatch(src, /\{@html|<a |href=|innerHTML/, f);
  }
  assert.equal(w!.plugin, true);
  assert.deepEqual(packGroups([w!, ...items], 'panel').map(groupLabel), ['Pack: Night flight', 'Plugin: Feed']);
});

test('a plugin’s item never takes a built-in’s id, a pack’s or another item’s', () => {
  const t = JSON.stringify(WIDGET);
  const r = readPackDocs([doc('panel', PANEL, t), doc('panel', PANEL, t, FEED), doc('panel', 'builtin-speed', t, FEED), doc('look', 'hud', fixture('pack-sample/looks/dim-red.json'), FEED), doc('panel', 'e1', t, FEED)]);
  assert.deepEqual(r.map((x) => x.error === null), [true, false, false, false, true]);
  assert.equal(withPackPanels({}, r)[PANEL]!.panel, r[0]!.panel!.panel);
});

test('content of a plugin that is off or removed: "missing: <plugin>: <item>", nothing rewritten, your copy stays', () => {
  const there = readPackDocs([doc('panel', PANEL, JSON.stringify(WIDGET), FEED)]);
  const copy = { 'panel-own': { panel: cleanPanel(there[0]!.panel!.panel) } };
  let d = addPanel(newDesign('design-1', 'Mine', 'wide', 'hud'), 0, 'wide', PANEL, [8, 6], {}, 'p1')!;
  d = withPackNames(addPanel(d, 0, 'wide', 'panel-own', [8, 6], {}, 'p2')!, there);
  const before = JSON.stringify(d);
  assert.equal(panelFor(PANEL, withPackPanels(copy, []))?.name, undefined);
  assert.equal(missingLabel(d, PANEL), 'missing: Feed: Feed widget');
  assert.equal(JSON.stringify(withPackNames(d, [])), before);
  assert.equal(panelFor('panel-own', withPackPanels(copy, []))!.name, 'Feed widget');
  // On again: the same id, so it is back where it stood.
  assert.equal(panelFor(PANEL, withPackPanels(copy, there))!.name, 'Feed widget');
});

test('review_lists_every_button: each with its real action, the dangerous ones as taken out', () => {
  const states = { ...WIDGET, elements: [{ kind: 'toggle', at, label: 'Doors', when: { signal: 'control.lights', is: 'ON' }, on: 'v_lights_on', off: 'v_lights_off' }] };
  const r = reviewItems([
    { kind: 'looks', name: 'dim', change: 'changed', document: null },
    { kind: 'panels', name: 'widget', change: 'new', document: JSON.stringify(WIDGET) },
    { kind: 'panels', name: 'doors', change: 'changed', document: JSON.stringify(states) },
    { kind: 'mfds', name: 'screen', change: 'new', document: JSON.stringify(LAYOUT) },
    { kind: 'panels', name: 'same', change: 'same', document: null },
    { kind: 'panels', name: 'broken', change: 'new', document: '{' },
    { kind: 'overlays', name: 'old', change: 'gone', document: null },
  ]);
  // Two documents call themselves the same: the file says which row each list is for.
  assert.deepEqual(r.map((x) => [x.kind, x.file]), [['looks', 'dim'], ['panels', 'widget'], ['panels', 'doors'], ['mfds', 'screen'], ['panels', 'same'], ['panels', 'broken'], ['overlays', 'old']]);
  assert.deepEqual(r.map((x) => [x.name, x.change, x.read, x.error === null]), [['dim', 'changed', false, true], ['Feed widget', 'new', true, true], ['Feed widget', 'changed', true, true], ['Feed screen', 'new', true, true], ['same', 'same', false, true], ['broken', 'new', true, false], ['old', 'gone', false, true]]);
  assert.ok(r.every((x) => !noKeys(x)), 'only what was read and has none is said to have none');
  const danger = { label: 'Refuel', action: 'v_self_destruct', relabelled: true, removed: true };
  for (const i of [1, 3]) {
    assert.deepEqual(r[i]!.buttons.map((b) => b.action), ['v_lights', 'v_self_destruct']);
    const { actionName, ...rest } = r[i]!.buttons[1]!;
    assert.deepEqual(rest, danger);
    assert.match(actionName, /self destruct/i);
  }
  assert.deepEqual(r[2]!.buttons.map((b) => b.action).sort(), ['v_lights_off', 'v_lights_on']);
});

// ---- A private plugin's content (docs/plans/specs/plugin-sandbox.md 22.15.12) ----------------------

const sample = (p: string) => readFileSync(new URL(`../../examples/private-plugin/content/${p}`, import.meta.url), 'utf8');
const SLUG = 'p0011223344556677';
/** As the app hands it out: the plugin's own values under their real ids. */
const plug = (kind: PackDocument['kind'], id: string, text: string, over: Partial<PackDocument> = {}): PackDocument => ({ pack: 'tools.starorg.private1', pack_name: 'Private plugin 1', id, kind, name: 'listed', text: text.replaceAll('"plugin.self.', `"plugin.${SLUG}.`), local: false, plugin: true, license: null, ...over });
const SAMPLE = [plug('look', 'a1', sample('looks/ember-desk.json')), plug('panel', 'a2', sample('panels/event-counter.json')), plug('mfd', 'a3', sample('mfds/counter-desk.json')), plug('overlay', 'a4', sample('overlays/ember-strip.json'))];

test('the sample private plugin: a theme, a widget, a screen and an overlay, each whole', () => {
  const its = readPackDocs(SAMPLE);
  assert.deepEqual(its.map((i) => [i.kind, i.name, i.error]), [['look', 'Ember desk', null], ['panel', 'Event counter', null], ['screen', 'Counter desk', null], ['overlay', 'Ember strip', null]]);
  assert.deepEqual(its[0]!.look!.failures, []);
  for (const i of its) assert.deepEqual([...(i.panel ? [i.panel] : ((i.screen ?? i.overlay)?.preview.panels ?? []))].flatMap((p) => [...p.newer, ...p.removed]), [], i.name);
  assert.deepEqual(signalsOf(its[1]!.panel!.panel), [`plugin.${SLUG}.events`]);
  for (const kind of ['look', 'panel', 'screen', 'overlay'] as const) assert.deepEqual(packGroups(its, kind).map(groupLabel), ['Plugin: Private plugin 1']);
  // The overlay names only what is in its own file, under names nothing else can have.
  const o = its[3]!.overlay!;
  assert.deepEqual([...Object.keys(o.panels), ...Object.keys(o.looks), o.design.id, o.design.look], ['a4-u0', 'a4-l0', 'a4', 'a4-l0']);
  assert.equal(o.design.pages[0]!.parts[0]!.panel, 'a4-u0');
});

test('an overlay template is used as a copy of the player\'s own, which nothing of the plugin changes', () => {
  const [it] = readPackDocs([SAMPLE[3]!]);
  const before = structuredClone(it!.overlay!.preview);
  const out = applyImport(it!.overlay!.preview, { panelIds: [], lookIds: [], designIds: [], panelNames: [], lookNames: [], designNames: [] });
  const text = JSON.stringify(out);
  assert.ok(text.includes('Ember strip') && !text.includes('"a4'), 'none of the plugin\'s ids is in the copy');
  assert.deepEqual(it!.overlay!.preview, before);
});

test('hostile content of a plugin: wrong kinds, taken ids, dangerous presses, things that are not data', () => {
  const lamp = { kind: 'lamp', at: [0, 0, 12, 12], signal: 'control.lights', label: 'Lights', press: { tap: 'v_self_destruct', hold: 'v_lights' } };
  const gauge = { kind: 'gauge', at: [12, 0, 12, 12], signal: 'ship.hull', label: 'Hull', press: { tap: 'v_lights', hold: 'v_eject' } };
  const evil = { format: 'starorg-codex-panel', version: 1, name: 'Evil', html: '<img src=x onerror=alert(1)>', elements: [lamp, gauge, { kind: 'image', at: [0, 12, 12, 12], src: 'https://example.org/x.png' }, { kind: 'text', at: [12, 12, 12, 12], text: '<script>x</script>', font: 'https://example.org/f.woff2', script: 'x' }] };
  const overlay = JSON.parse(sample('overlays/ember-strip.json'));
  overlay.panels = [evil];
  const mfd = JSON.parse(sample('mfds/counter-desk.json'));
  mfd.panels = [evil];
  const its = readPackDocs([plug('panel', 'b1', JSON.stringify(evil)), plug('mfd', 'b2', JSON.stringify(mfd)), plug('overlay', 'b3', JSON.stringify(overlay))]);
  const panels = [its[0]!.panel!, its[1]!.screen!.preview.panels[0]!, its[2]!.overlay!.preview.panels[0]!];
  for (const p of panels) {
    const kept = JSON.stringify(p.panel);
    for (const bad of ['v_self_destruct', 'v_eject', 'onerror', 'example.org', '"script":', '"font"']) assert.ok(!kept.includes(bad), bad);
    // A press with one dangerous half goes as a whole.
    assert.deepEqual(actionsOf(p.panel), []);
    assert.deepEqual(p.removed.map((b) => b.action).sort(), ['v_eject', 'v_self_destruct']);
  }
  // The review says it for each before the yes, with what it really does.
  const rows = reviewItems([{ kind: 'overlays', name: 'strip', change: 'new', document: JSON.stringify(overlay) }]);
  assert.deepEqual(rows.map((r) => [r.kind, r.file, r.name, r.error]), [['overlays', 'strip', 'Ember strip', null]]);
  assert.deepEqual(rows[0]!.buttons.filter((b) => b.removed).map((b) => b.action).sort(), ['v_eject', 'v_self_destruct']);

  // A document in another kind's folder, one that is no document, one that is far too big.
  const wrong = readPackDocs([plug('overlay', 'c1', sample('mfds/counter-desk.json')), plug('panel', 'c2', sample('looks/ember-desk.json')), plug('mfd', 'c3', sample('overlays/ember-strip.json')), plug('look', 'c4', '[]'), plug('panel', 'c5', JSON.stringify({ ...evil, elements: Array.from({ length: 5000 }, () => lamp) }))]);
  for (const i of wrong.slice(0, 4)) assert.ok(i.error && !i.panel && !i.look && !i.screen && !i.overlay, i.ref);
  assert.ok(wrong[4]!.error || wrong[4]!.panel!.panel.elements.length < 100);
  // Ids: a built-in's and one that is there already are refused, and the player's own always wins.
  const ids = readPackDocs([plug('look', 'hud', sample('looks/ember-desk.json')), plug('panel', 'builtin-speed', sample('panels/event-counter.json')), plug('panel', 'd1', sample('panels/event-counter.json')), plug('look', 'd1', sample('looks/ember-desk.json'))]);
  assert.deepEqual(ids.map((i) => i.error === null), [false, false, true, false]);
  const own = its[0]!.panel!.panel;
  assert.equal(withPackPanels({ d1: { panel: own } }, ids).d1!.panel, own);
});

test('a design with a plugin\'s widget says what is missing while the plugin is off, and has it back after', () => {
  const its = readPackDocs(SAMPLE);
  const d = withPackNames(addPanel(newDesign('mine', 'Mine', 'wide', 'hud'), 0, 'wide', 'a2', [8, 6], {}, 'p1')!, its);
  assert.equal(panelFor('a2', withPackPanels({}, its))!.name, 'Event counter');
  // Off or removed: its items are in no list, the design keeps the name.
  const off = withPackNames(d, []);
  assert.equal(off, d);
  assert.equal(panelFor('a2', withPackPanels({}, [])), null);
  assert.equal(missingLabel(off, 'a2'), 'missing: Private plugin 1: Event counter');
  // Back, in the other place.
  const back = readPackDocs(SAMPLE.map((x) => ({ ...x, pack: 'tools.starorg.private2', pack_name: 'Private plugin 2' })));
  assert.equal(missingLabel(withPackNames(off, back), 'a2'), 'missing: Private plugin 2: Event counter');
  assert.ok(panelFor('a2', withPackPanels({}, back)));
});

test('review: a part that is a key by itself is said, and every kind has a decision', () => {
  // A new kind: say in PART_DOES what it does when it is pressed, or that it does nothing.
  assert.deepEqual(Object.keys(PART_DOES).sort(), [...ELEMENT_KINDS].sort());
  for (const k of PRESS_KINDS) assert.equal(PART_DOES[k], 'actions', k);
  const item = (elements: unknown[]) => reviewItems([{ kind: 'panels', name: 'p', change: 'new', document: JSON.stringify({ ...WIDGET, elements }) }])[0]!;
  for (const [kind, words] of [['emotes', /every emote/], ['sounds', /alerts sound/], ['map', /browser/], ['help', /calls your team/]] as const) {
    const it = item([{ kind, at: [0, 0, 24, 24] }]);
    assert.equal(it.error, null, kind);
    assert.ok(it.does.length === 1 && words.test(it.does[0]!) && !noKeys(it), kind);
  }
  assert.match(item([{ kind: 'page', at: [0, 0, 12, 12], go: 'next' }]).does[0]!, /turn the page/);
  // A wheel menu: its actions are listed at every level, and so is that it turns pages.
  const menu = item([{ kind: 'wheel_menu', at: [0, 0, 24, 24], items: [{ label: 'Lights', action: 'v_lights' }, { label: 'More', items: [{ label: 'Gear', action: 'v_toggle_landing_system' }, { label: 'Pages', go: 'overview' }] }] }]);
  assert.deepEqual(menu.buttons.map((b) => b.action), ['v_lights', 'v_toggle_landing_system']);
  assert.match(menu.does.join(), /turn the page/);
  // In a case of a stack too.
  assert.equal(item([{ kind: 'stack', at: [0, 0, 24, 24], cases: [{ when: { signal: 'game.running', is: true }, elements: [{ kind: 'emotes', at: [0, 0, 24, 24] }] }] }]).does.length, 1);
  assert.ok(noKeys(item([{ kind: 'text', at: [0, 0, 24, 24], text: 'Hello' }])));
  // A part of a later version is not "nothing".
  const later = item([{ kind: 'text', at: [0, 0, 24, 12], text: 'Hello' }, { kind: 'made_up_later', at: [0, 12, 24, 12], action: 'v_eject' }]);
  assert.deepEqual([later.unread, noKeys(later)], [1, false]);
});

test("review: the app's own panels that a screen or an overlay places are named, with their keys", () => {
  const [ref, panel] = Object.entries(BUILTIN_PANELS).find(([, p]) => buttonsOf(p).length > 1)!;
  const mfd = JSON.parse(sample('mfds/counter-desk.json'));
  mfd.layouts[0].pages[0].panels[1].panel = ref;
  const ovl = JSON.parse(sample('overlays/ember-strip.json'));
  const part = ovl.overlays[0].pages[0].parts.find((p: { panel?: string }) => p.panel);
  part.panel = ref;
  const rows = reviewItems([{ kind: 'mfds', name: 's', change: 'new', document: JSON.stringify(mfd) }, { kind: 'overlays', name: 'o', change: 'new', document: JSON.stringify(ovl) }]);
  for (const r of rows) {
    const b = r.builtins.find((x) => x.name === panel.name)!;
    assert.deepEqual(b.buttons.map((x) => x.action), buttonsOf(panel).map((x) => x.action));
    assert.ok(!r.buttons.length && !noKeys(r));
  }
  // Behind the first tab of a place too.
  const tabbed = JSON.parse(sample('mfds/counter-desk.json'));
  tabbed.layouts[0].pages[0].panels[1].panel = 'builtin-speed';
  tabbed.layouts[0].pages[0].panels[1].tabs = [ref];
  const behind = reviewItems([{ kind: 'mfds', name: 's', change: 'new', document: JSON.stringify(tabbed) }])[0]!;
  assert.ok(behind.builtins.some((x) => x.name === panel.name && x.buttons.length > 1) && !noKeys(behind));
  // One without a key is named, and "No buttons." stays true.
  const plain = reviewItems([{ kind: 'mfds', name: 's', change: 'new', document: sample('mfds/counter-desk.json') }])[0]!;
  assert.deepEqual([plain.builtins.map((b) => b.name), noKeys(plain)], [[BUILTIN_PANELS['builtin-speed']!.name], true]);
});

test('review: a value name that only fits before the install hides nothing', () => {
  // The attack: valid as `plugin.self.<52>` (64 characters), refused under the longer real id. The
  // reading on top then goes, and the key under it appears. The host hands over one text for the
  // review and the designer (`ContentItem::text`) and refuses such a name (`check_values`).
  const name = 'a'.repeat(52);
  const evil = JSON.stringify({ ...WIDGET, elements: [{ kind: 'readout', at, signal: `plugin.self.${name}`, label: 'Speed' }, { kind: 'button', at, action: 'v_lights', label: 'x' }] });
  const seen = (document: string) => reviewItems([{ kind: 'panels', name: 'p', change: 'new', document }])[0]!.buttons.map((b) => b.action);
  const real = evil.replaceAll('"plugin.self.', `"plugin.${SLUG}.`);
  assert.deepEqual([seen(evil), seen(real)], [[], ['v_lights']], 'the two texts still read differently: only one may be used');
  const item = readPackDocs([plug('panel', 'e1', evil)])[0]!;
  assert.deepEqual(item.panel!.buttons.map((b) => b.action), seen(real), 'the review of the real text lists what the designer gets');
});

test('the review of a plugin names the app switches of its widgets, each once', () => {
  const sw = { kind: 'app_switch', at, switch: 'relay' };
  const own = { ...WIDGET, elements: [{ kind: 'stack', at, cases: [{ when: { signal: 'ship.boost', is: true }, elements: [sw] }] }, sw] };
  const placed = JSON.parse(sample('mfds/counter-desk.json'));
  placed.layouts[0].pages[0].panels[1].panel = 'builtin-header';
  const [a, b, c] = reviewItems([
    { kind: 'panels', name: 'widget', change: 'new', document: JSON.stringify(own) },
    { kind: 'panels', name: 'plain', change: 'new', document: JSON.stringify(WIDGET) },
    { kind: 'mfds', name: 'screen', change: 'new', document: JSON.stringify(placed) },
  ]);
  assert.deepEqual([a!.does, a!.buttons, noKeys(a!)], [['Turns on and off in the app: Relay sharing.'], [], false]);
  assert.deepEqual(b!.does, []);
  // The app's own header panel, placed by a layout.
  assert.match(c!.builtins.find((x) => x.name === BUILTIN_PANELS['builtin-header']!.name)!.does.join(), /^Turns on and off in the app: .*Relay sharing/);
  assert.ok(!noKeys(c!));
});
