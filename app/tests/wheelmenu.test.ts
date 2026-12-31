// The wheel menu (src/lib/designer/wheelMenu.ts): reading, limits, imports, the actions of every
// ring, the editor's changes and what a ring shows. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readFileSync, readdirSync, statSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { MENU_DEPTH, MENU_SLICES, SAMPLE_PAGES, addSlice, countSlices, isGroup, menuLayout, menuName, moveSlice, patchSlice, placedAt, putInto, removeSlice, ringAt, setSlice, sliceAt, takeOut, walkSlices, withPages, wrapSlice } from '../src/lib/designer/wheelMenu.ts';
import { wheelHook } from '../src/lib/designer/wheelHook.ts';
import { PANEL_FORMAT, buttonsOf, parsePanel, signalsOf, type Panel, type PanelParse, type Slice, type WheelMenuEl } from '../src/lib/designer/panel.ts';
import { canSave, editorIssues } from '../src/lib/designer/editor.ts';
import { touchIssues } from '../src/lib/designer/shapes.ts';
import { wheelTouch } from '../src/lib/designer/wheel.ts';
import { OFF_HOLD_ACTIONS } from '../src/lib/cockpit/offHold.ts';
import wheels from '../src/lib/designer/builtins/panels/wheels.ts';

const SRC = resolve(dirname(fileURLToPath(import.meta.url)), '../src');
const doc = (el: object) => ({ format: PANEL_FORMAT, version: 1, name: 'Test', size: { default: [8, 8], min: [2, 2], max: [24, 12] }, elements: [{ at: [0, 0, 24, 24], ...el }] });
const menu = (items: unknown[], more: object = {}) => doc({ kind: 'wheel_menu', items, ...more });
function ok(r: PanelParse): Extract<PanelParse, { ok: true }> {
  assert.ok(r.ok, r.ok ? '' : r.error);
  return r as Extract<PanelParse, { ok: true }>;
}
const sends = (p: Panel) => [...new Set(buttonsOf(p).map((b) => b.action))].sort();
const act = (label: string, action = 'v_lights') => ({ label, action });
const group = (label: string, ...items: unknown[]) => ({ label, items });
const read = (items: unknown[], opts: Parameters<typeof parsePanel>[1] = { source: 'stored' }) => {
  const r = ok(parsePanel(menu(items), opts));
  return { r, el: r.panel.elements[0] as WheelMenuEl | undefined, codes: r.issues.map((i) => `${i.path} ${i.code}`) };
};
const labels = (l: readonly Slice[]): string => l.map((s) => s.label + (isGroup(s) ? `(${labels(s.items)})` : '')).join(' ');

const NESTED = [act('Lights'), { label: 'Main', page: 'Main' }, group('Ship', act('Gear', 'v_toggle_landing_system'), group('Tools', act('Ping', 'v_invoke_ping'), { label: 'Back', go: 'back' })), { label: 'All', go: 'overview' }];

test('a menu of every kind of slice reads without an issue and is written as it came', () => {
  const { r, el } = read(NESTED);
  assert.deepEqual(r.issues, []);
  assert.deepEqual(el!.items, NESTED);
  assert.deepEqual(ok(parsePanel(JSON.parse(JSON.stringify(r.panel)), { source: 'stored' })).panel, r.panel);
});

test('two rings below the first; a third goes, the rest stays', () => {
  assert.equal(MENU_DEPTH, 2);
  const deep = read([act('A'), act('B'), group('1', act('C'), group('2', act('D'), group('3', act('E'))))]);
  assert.equal(labels(deep.el!.items), 'A B 1(C 2(D))');
  assert.ok(deep.codes.some((c) => c.endsWith('too_deep')), deep.codes.join());
  // Thousands deep: no crash, nothing of it kept.
  let bomb: unknown = act('X');
  for (let i = 0; i < 3000; i++) bomb = group('g', bomb);
  assert.equal(labels(read([act('A'), act('B'), bomb]).el!.items), 'A B');
});

test('12 slices a ring, 64 in all', () => {
  const many = (n: number) => Array.from({ length: n }, (_, i) => act(`K${i}`));
  assert.equal(read(many(20)).el!.items.length, 12);
  const wide = read(Array.from({ length: 12 }, (_, i) => group(`G${i}`, ...many(12))));
  assert.ok(countSlices(wide.el!.items) <= MENU_SLICES, String(countSlices(wide.el!.items)));
  assert.ok(wide.codes.some((c) => c.endsWith('too_many')));
});

test('a slice does exactly one thing; an empty group and a wheel of one go', () => {
  const odd = read([act('A'), act('B'), { label: 'Two', action: 'v_lights', page: 'Main' }, { label: 'None' }, { label: 'Odd', go: 'elsewhere' }, group('Empty'), { action: 'v_lights' }]);
  assert.equal(labels(odd.el!.items), 'A B');
  assert.equal(read([act('A')]).el, undefined);
  for (const items of [null, 'x', { length: 9 }]) assert.equal(ok(parsePanel(doc({ kind: 'wheel_menu', items }), { source: 'stored' })).panel.elements.length, 0);
});

test('actions and signals of every ring are found, with their path', () => {
  const { r } = read([...NESTED, group('Lit', { ...act('Gear'), when: { signal: 'control.gear', is: 'DOWN' } })]);
  assert.deepEqual(sends(r.panel), ['v_invoke_ping', 'v_lights', 'v_toggle_landing_system']);
  const b = buttonsOf(r.panel, { dangerous: ['v_invoke_ping'] });
  assert.equal(b.length, 4);
  assert.deepEqual(b.filter((x) => x.dangerous).map((x) => x.label), ['Ping']);
  assert.ok(JSON.stringify(b).includes('items.2.items.1.items.0'));
  assert.ok([...signalsOf(r.panel)].includes('control.gear'));
});

test('a hostile import: dangerous actions go at every level, unknown keys never come along', () => {
  const bad = [act('Safe'), act('Safe 2'), act('Eject', 'v_eject'), group('Ship', act('Self', 'v_self_destruct'), group('Deep', act('Boom', 'v_self_destruct'), { ...act('Ok'), onclick: 'x', __proto__x: 1 })), group('Only', act('Self', 'v_self_destruct'))];
  const dangerous = ['v_eject', 'v_self_destruct'];
  const { r, el } = read(bad, { source: 'import', dangerous });
  assert.equal(labels(el!.items), 'Safe Safe 2 Ship(Deep(Ok))');
  assert.ok(!sends(r.panel).some((a) => dangerous.includes(a)));
  assert.ok(!JSON.stringify(r.panel).includes('onclick'));
});

test('an old wheel stays a wheel, byte for byte; a menu without its code is not guessed at', () => {
  for (const id of ['builtin-emote-wheel', 'builtin-ship-wheel'] as const) {
    const el = wheels.panels[id].elements[0]!;
    const back = ok(parsePanel(doc(el), { source: 'stored' })).panel.elements[0]!;
    assert.equal(back.kind, 'wheel');
    assert.deepEqual((back as { items: unknown }).items, (el as { items: unknown }).items);
    const again = ok(parsePanel(JSON.parse(JSON.stringify(ok(parsePanel(doc(el), { source: 'stored' })).panel)), { source: 'stored' })).panel;
    assert.equal(JSON.stringify(again.elements[0]), JSON.stringify(back));
  }
  // An old wheel does not take the new slices.
  const mixed = ok(parsePanel(doc({ kind: 'wheel', items: [act('A'), act('B'), { label: 'P', page: 'Main' }, group('G', act('C'))] }), { source: 'stored' }));
  assert.equal((mixed.panel.elements[0] as { items: unknown[] }).items.length, 2);
  // What the overlay pages (and older versions) see: no slice, no action.
  const code = wheelHook.code;
  wheelHook.code = null;
  try {
    const r = ok(parsePanel(menu(NESTED), { source: 'stored' }));
    assert.deepEqual(sends(r.panel), []);
    assert.ok(!r.panel.elements.some((e) => e.kind === 'wheel_menu'));
  } finally {
    wheelHook.code = code;
  }
});

test("the editor's changes keep the limits and never lose a slice", () => {
  const list = read(NESTED).el!.items;
  const n = countSlices(list);
  assert.equal(labels(putInto(list, [0], 2)!), 'Main Ship(Gear Tools(Ping Back) Lights) All');
  assert.equal(labels(takeOut(list, [2, 1, 0])!), 'Lights Main Ship(Gear Tools(Back) Ping) All');
  assert.equal(labels(takeOut(list, [2, 0])!), 'Lights Main Ship(Tools(Ping Back)) Gear All');
  assert.equal(takeOut(list, [0]), null);
  assert.equal(labels(wrapSlice(list, [0], 'New')!), 'New(Lights) Main Ship(Gear Tools(Ping Back)) All');
  // A group that already holds one cannot go into another, nor a slice of the last ring open a further one.
  assert.equal(wrapSlice(list, [2], 'Too deep'), null);
  assert.equal(wrapSlice(list, [2, 1, 0], 'Too deep'), null);
  assert.equal(labels(moveSlice(list, [1], 1)!), 'Lights Ship(Gear Tools(Ping Back)) Main All');
  assert.equal(moveSlice(list, [0], -1), null);
  assert.equal(labels(removeSlice(list, [2, 1])!), 'Lights Main Ship(Gear) All');
  assert.equal(labels(removeSlice(removeSlice(list, [2, 1])!, [2, 0])!), 'Lights Main All', 'an empty group goes');
  assert.equal(labels(setSlice(list, [2, 0], act('X'))!), 'Lights Main Ship(X Tools(Ping Back)) All');
  let full: Slice[] = [...list];
  for (let i = 0; i < 20; i++) full = addSlice(full, [], act(`N${i}`)) ?? full;
  assert.equal(full.length, 12);
  assert.equal(countSlices(list), n, 'the list given is not changed');
  assert.equal(sliceAt(list, [2, 1, 0])!.label, 'Ping');
  assert.deepEqual(ringAt(list, [2, 9]).path, [2]);
});

test("go: 'pages' gives a slice for every page, once, in the order of the tabs", () => {
  const seen: number[] = [];
  const shown = withPages([{ label: 'Pages', go: 'pages' }, { label: 'All', go: 'overview' }], SAMPLE_PAGES);
  assert.equal(labels(shown), 'Flight Combat(Combat Guns Shields) Quantum On foot Missions All');
  walkSlices(shown, (s) => placedAt(s) !== undefined && seen.push(placedAt(s)!));
  assert.deepEqual(seen.sort(), SAMPLE_PAGES.map((_, i) => i));
  // In the last ring no further one: the pages under a page follow it.
  const deep = withPages([group('A', group('B', { label: 'Pages', go: 'pages' }))] as Slice[], SAMPLE_PAGES);
  walkSlices(deep, (_s, _p, d) => assert.ok(d <= MENU_DEPTH));
});

test('no slice under 44 px while "More" can help, and More goes through all of them', () => {
  const names = Array.from({ length: 12 }, (_, i) => menuName(act(`Key ${i}`)));
  assert.equal(menuLayout(names, 420, 420).pages, 1);
  let paged = 0;
  for (const [w, h] of [[180, 180], [200, 160], [320, 90], [90, 320], [240, 240], [600, 60]] as const) {
    const first = menuLayout(names, w, h, { inside: true });
    if (first.pages > 1) paged++;
    const seen = new Set<number>();
    for (let page = 0; page < first.pages; page++) {
      const l = menuLayout(names, w, h, { inside: true, page });
      assert.ok(wheelTouch(l.form) >= 44, `${w}x${h} page ${page}: ${wheelTouch(l.form)}`);
      assert.ok(l.pages === 1 || l.cells.some((c) => c.t === 'more'));
      l.cells.forEach((c) => c.t === 'slice' && seen.add(c.i));
    }
    assert.equal(seen.size, 12, `${w}x${h}`);
  }
  assert.ok(paged > 0);
  // Far from square: rows, with Back as the first key.
  const rows = menuLayout(names.slice(0, 4), 600, 60, { inside: true });
  assert.notEqual(rows.form.form, 'ring');
  assert.equal(rows.cells[0]!.t, 'back');
});

test('the first ring keeps two slices, whichever way one would leave it', () => {
  const two = read([act('A'), group('G', act('B'))]).el!.items;
  assert.equal(removeSlice(two, [0]), null);
  assert.equal(putInto(two, [0], 1), null);
  assert.equal(removeSlice(two, [1, 0]), null, 'the group would go with its last slice');
  assert.equal(labels(takeOut(two, [1, 0])!), 'A B');
});

test("go: 'pages' written again and again is spread out once", () => {
  const pages = Array.from({ length: 24 }, (_, i) => ({ id: `p${i}`, name: `Page ${i}` }));
  const again = Array.from({ length: 12 }, () => ({ label: 'Pages', go: 'pages' }) as Slice);
  assert.equal(withPages(again, pages).length, 24 + 11);
  assert.equal(countSlices(withPages([group('A', ...again), group('B', ...again)] as Slice[], pages)), 2 + 24 + 23);
});

test('the search lays out a few screenfuls, however many slices, and finds the page of each', () => {
  for (const n of [12, 24, 35, 288]) {
    const names = Array.from({ length: n }, (_, i) => menuName({ label: `Page ${i}`, page: `Page ${i}` }));
    for (const [w, h] of [[150, 150], [60, 60], [200, 160], [390, 180], [420, 420], [900, 70]] as const)
      for (const inside of [false, true])
        for (const wide of [1, 1.35]) {
          const o = { inside, wide, label: true };
          const l = menuLayout(names, w, h, o);
          const what = `${n} in ${w}x${h}${inside ? ' inside' : ''}`;
          assert.ok(l.laid <= 4, `${what}: ${l.laid} laid out`);
          const last = menuLayout(names, w, h, { ...o, page: l.pages - 1 });
          assert.ok(last.laid <= 5, what);
          assert.ok(last.cells.some((c) => c.t === 'slice' && c.i === n - 1), what);
          assert.equal(last.page, Math.floor((n - 1) / l.per), what);
        }
  }
});

test('a slice without its words holds Save back: read, it would go with all it holds', () => {
  const p = ok(parsePanel(menu([act('A'), act('B'), group('G', act('C'))]), { source: 'stored' })).panel;
  assert.ok(canSave(editorIssues(p)));
  const el = p.elements[0] as WheelMenuEl;
  for (const path of [[2], [2, 0]]) {
    const q = { ...p, elements: [{ ...el, items: patchSlice(el.items, path, { label: ' ' }) }] };
    const rows = editorIssues(q);
    assert.equal(canSave(rows), false, path.join());
    assert.ok(rows.some((r) => r.blocking && /Type its words/.test(r.text)), JSON.stringify(rows));
  }
  assert.ok(editorIssues({ ...p, elements: [{ ...el, items: el.items.slice(0, 1) }] }).some((r) => /at least two/.test(r.text)));
});

test('the editor warns of small slices in a ring below too', () => {
  const p = ok(parsePanel(menu([act('A'), act('B'), group('Many', ...Array.from({ length: 12 }, (_, i) => act(`K${i}`)))]), { source: 'stored' })).panel;
  const found = touchIssues(p, { w: 150, h: 150 } as never);
  assert.ok(found.some((i) => i.kind === 'small_button' && /More/.test(i.fix)), JSON.stringify(found));
});

test('the ready-made menus: clean, no dangerous action, none to be held, the old wheels as they were', () => {
  assert.deepEqual(Object.keys(wheels.panels), ['builtin-emote-wheel', 'builtin-ship-wheel', 'builtin-pages-wheel', 'builtin-actions-wheel']);
  for (const id of ['builtin-pages-wheel', 'builtin-actions-wheel'] as const) {
    const r = ok(parsePanel(wheels.panels[id], { source: 'stored' }));
    assert.deepEqual(r.issues, [], id);
    assert.deepEqual(buttonsOf(r.panel).filter((b) => b.dangerous), [], id);
    // Off keys are held by the app's rule (cockpit/offHold.ts): none here, a slide could not press it.
    assert.ok(!sends(r.panel).some((a) => OFF_HOLD_ACTIONS.includes(a)), id);
  }
});

test('every page of the app that reads panels brings the menu code, no overlay page does', () => {
  const file = (from: string, s: string) => {
    const p = s.startsWith('@/') ? resolve(SRC, s.slice(2)) : s.startsWith('.') ? resolve(dirname(from), s) : null;
    return p && ['', '.ts', '.svelte', '.svelte.ts', '/index.ts'].map((x) => p + x).find((x) => existsSync(x) && statSync(x).isFile());
  };
  const reach = (entry: string) => {
    const seen = new Set([entry]);
    for (const f of seen) {
      if (!/\.(ts|svelte)$/.test(f)) continue;
      const src = readFileSync(f, 'utf8').replace(/\/\*[\s\S]*?\*\//g, '');
      for (const m of src.matchAll(/^\s*(?:import|export)\s+(type\s+)?(?:([^'";]*?)\s+from\s+)?['"]([^'"]+)['"]/gm)) {
        if (m[1] || (m[2] && /^\{\s*type [^,}]+(,\s*type [^,}]+)*,?\s*\}$/.test(m[2]))) continue;
        const to = file(f, m[3]!);
        if (to) seen.add(to);
      }
    }
    return seen;
  };
  const CODE = resolve(SRC, 'lib/designer/wheelMenu.ts');
  const over = new Set<string>();
  for (const page of ['game-overlay', 'panel-overlay', 'design-overlay']) {
    const entry = resolve(SRC, readFileSync(resolve(SRC, `../${page}.html`), 'utf8').match(/src="\/src\/([^"]+)"/)![1]!);
    const all = reach(entry);
    assert.ok(all.size > 5, page);
    assert.ok(!all.has(CODE), `${page} reaches wheelMenu.ts`);
    all.forEach((f) => over.add(f));
  }
  const missing = (readdirSync(SRC, { recursive: true }) as string[])
    .filter((f) => /\.(ts|svelte)$/.test(f))
    .map((f) => resolve(SRC, f))
    .filter((f) => !over.has(f) && /\b(parsePanel|buttonsOf|actionsOf|signalsOf|touchIssues)\(/.test(readFileSync(f, 'utf8').replace(/\/\*[\s\S]*?\*\/|\/\/.*$/gm, '')))
    .filter((f) => !reach(f).has(CODE));
  assert.deepEqual(missing, []);
});
