// Every built-in panel, screen design and look (lib/designer/builtins; docs/plans/specs/
// v2-panel-designer.md, "Adding built-ins"), found through the generated lists, so a new file is
// checked without a change here. What only a browser can see (cut words, words over each other,
// type under 11 px) is scripts/render-builtins.cjs --strict.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { LISTS, generate, outFile } from '../scripts/gen-builtins.ts';
import { pageHeight } from '../src/lib/designer/fit.ts';
import { BUILTIN_DESIGNS } from '../src/lib/designer/builtins/designs.ts';
import { BUILTIN_OVERLAYS } from '../src/lib/designer/builtins/overlays.ts';
import { BUILTIN_PANELS, PANEL_GROUPS } from '../src/lib/designer/builtins/index.ts';
import { LOOK_FILES } from '../src/lib/designer/builtins/looks.gen.ts';
import { PANEL_FILES } from '../src/lib/designer/builtins/panels.gen.ts';
import { PAGE_ROWS, designLookRefs, pageWithout, parseDesign } from '../src/lib/designer/designs.ts';
import { BUILTIN_LOOKS, checkLook, colourDistance, isBuiltinLookId, parseLook } from '../src/lib/designer/look.ts';
import { buttonsOf, isBare, isPcOnly, parsePanel, signalsOf, walk, type Panel } from '../src/lib/designer/panel.ts';
import { ruleSignals } from '../src/lib/designer/rules.ts';
import { SHAPES, touchIssues } from '../src/lib/designer/shapes.ts';
import { isPcId } from '../src/lib/designer/pcValues.ts';
import { signalDef } from '../src/lib/designer/signals.ts';
import { FULL_ACTIONS } from '../src/lib/contract/mock-actions.ts';
import { LOOK_MAKERS, LOOK_MAKER_IDS, lookMakerOf } from '../src/lib/designer/makers.ts';
import { makerLook } from '../src/lib/designer/builtins/_looks.ts';
import { FRAMES, TABS_PX } from '../scripts/render/plan.ts';

const ACTIONS = new Set(Object.values(FULL_ACTIONS).flat());
/** The ids a saved design may name: never renamed, never removed. */
/**
 * The panels that may read this PC's own values (lib/designer/pcValues.ts), and which: they say "Not
 * shown here" anywhere else, so a new one is a decision, never a side effect.
 */
const PC_PANELS: Readonly<Record<string, readonly string[]>> = {
  'builtin-place': ['pc.place', 'pc.destination'],
  // Contracts and history (`logbook`): no signal at all.
  'builtin-contract-steps': [],
  'builtin-contracts-open': [],
  'builtin-cooldown-list': [],
  'builtin-sessions': [],
  'builtin-totals': [],
  'builtin-qt-climb': ['pc.qt.floor', 'pc.qt.body', 'pc.qt.air', 'pc.qt.min', 'pc.qt.read'],
};
/** The panel of the server the player is on (serverValues.ts): on their own screens only, too, but it keeps its place on a phone, and no design has it. */
const SERVER_PANELS: Readonly<Record<string, readonly string[]>> = {
  'builtin-server-info': ['pc.region', 'pc.shard.number', 'pc.server.time', 'pc.channel', 'pc.queue.eta'],
};
/** The designs made for this PC's screens, the only ones that may hold them. */
const PC_DESIGNS = ['builtin-design-dashboard', 'builtin-design-quantum', 'builtin-design-missions', 'builtin-design-everywhere'];
const KEPT = ['builtin-speed', 'builtin-heading', 'builtin-altitude', 'builtin-g', 'builtin-fuel', 'builtin-hull', 'builtin-shields', 'builtin-quantum', 'builtin-countermeasures', 'builtin-power', 'builtin-lamps', 'builtin-gear-lights', 'builtin-assists', 'builtin-vitals', 'builtin-alerts', 'builtin-tracker'];

test('the generated lists are the files in the folders', () => {
  for (const l of LISTS) assert.equal(readFileSync(outFile(l), 'utf8'), generate(l), `run \`node scripts/gen-builtins.ts\` in app/ (${l.dir})`);
});

test('ids: unique over all groups, of the layouts file, and the first sixteen stay', () => {
  const ids = PANEL_FILES.flatMap((g) => Object.keys(g.panels));
  assert.equal(new Set(ids).size, ids.length, 'an id in two groups');
  assert.equal(new Set(PANEL_FILES.map((g) => g.id)).size, PANEL_FILES.length);
  assert.equal(new Set(PANEL_FILES.map((g) => g.order)).size, PANEL_FILES.length);
  assert.deepEqual(Object.keys(BUILTIN_PANELS).sort(), [...ids].sort());
  for (const id of ids) assert.match(id, /^builtin-[a-z0-9-]{1,50}$/);
  for (const id of KEPT) assert.ok(Object.hasOwn(BUILTIN_PANELS, id), id);
  const names = Object.values(BUILTIN_PANELS).map((p) => p.name);
  assert.equal(new Set(names).size, names.length, 'two panels with one name');
});

/** A panel's body on a tile, without its title and padding (the largest any look takes). */
const inside = (w: number, h: number, bare = false) => ({ w: w - 24, h: h - (bare ? 4 : 44) });
/** The gap round a page's cells, and the page's own edge. */
const GAP = 8;

for (const g of PANEL_GROUPS) {
  for (const [id, panel] of Object.entries(g.panels)) {
    test(`panel ${id} parses as an import with zero issues and round-trips`, () => {
      const r = parsePanel(panel);
      assert.ok(r.ok, r.ok ? '' : r.error);
      if (!r.ok) return;
      // No overlap, no cut text, every signal of a kind its element draws.
      assert.deepEqual(r.issues, [], JSON.stringify(r.issues));
      assert.deepEqual(r.newer, []);
      assert.deepEqual(r.identity, [], 'names, places and the wallet never');
      assert.deepEqual(r.removed, [], 'a dangerous action');
      assert.deepEqual(r.panel, JSON.parse(JSON.stringify(panel)), 'parse keeps it as written');
      assert.ok(panel.elements.length > 0);
      const own = signalsOf(r.panel).filter(isPcId);
      assert.deepEqual([...own].sort(), [...(PC_PANELS[id] ?? SERVER_PANELS[id] ?? [])].sort(), 'this PC\'s own values, in the named panels only');
      for (const s of signalsOf(r.panel).filter((x) => !isPcId(x))) {
        const d = signalDef(s);
        assert.ok(d, `${s} is not in the catalogue`);
        assert.ok((!d!.identity || (g.id === 'nav' && d!.family === 'nav')) && d!.retired === null, s);
      }
      for (const b of buttonsOf(r.panel)) {
        assert.ok(ACTIONS.has(b.action), `${b.action} is not an action the game lists`);
        assert.ok(!b.dangerous, b.action);
      }
      // A button with a word of its own for the action shows both: keep to the action's words.
      const named = (p: Panel) => [p.elements, ...Object.values(p.shapes ?? {}).map((s) => s!.elements)];
      for (const list of named(r.panel)) {
        walk(list, '', (e) => {
          if ((e.kind === 'readout' || e.kind === 'bar' || e.kind === 'gauge' || e.kind === 'timer') && list.length > 1) assert.ok(e.label, `${id}: a ${e.kind} without a name (${e.signal})`);
        });
      }
    });

    test(`panel ${id}: buttons of 44 px at its default place on a tablet`, () => {
      const [w, h] = panel.size.default;
      assert.deepEqual(touchIssues(panel, inside((1024 / 24) * w - GAP, (768 / PAGE_ROWS) * Math.max(h, 3) - GAP, isBare(panel))), []);
    });
  }
}

test('designs: unique ids, names and places in the list', () => {
  const by = (f: (b: (typeof BUILTIN_DESIGNS)[number]) => unknown) => new Set(BUILTIN_DESIGNS.map(f)).size;
  assert.ok(BUILTIN_DESIGNS.length > 0);
  assert.equal(by((b) => b.design.id), BUILTIN_DESIGNS.length);
  assert.equal(by((b) => b.design.name), BUILTIN_DESIGNS.length);
  assert.equal(by((b) => b.order), BUILTIN_DESIGNS.length);
});

test("this PC's own values: only in the designs for its screens; where the player is, never in the arrangement an upright phone uses", () => {
  const with_ = BUILTIN_DESIGNS.filter((b) => b.design.pages.some((p) => p.panels.some((x) => x.panel in PC_PANELS))).map((b) => b.design.id);
  assert.deepEqual(with_.sort(), [...PC_DESIGNS].sort());
  for (const b of BUILTIN_DESIGNS) for (const p of b.design.pages) {
    const own = p.panels.filter((x) => (PC_PANELS[x.panel] ?? []).length > 0).map((x) => x.id);
    assert.ok(!(p.forms.tall ?? []).some((it) => own.includes(it.p)), `${b.design.id} ${p.id}`);
  }
  assert.deepEqual(BUILTIN_OVERLAYS.filter((o) => JSON.stringify(o).includes('pc.') || Object.keys(PC_PANELS).some((id) => JSON.stringify(o).includes(id))), []);
});

test("a paired device: the panels of this PC's own values are left out in every arrangement, and leave no hole", () => {
  const own = (ref: string) => isPcOnly(BUILTIN_PANELS[ref]!);
  assert.deepEqual(Object.keys(BUILTIN_PANELS).filter(own).sort(), Object.keys(PC_PANELS).sort());
  let held = 0;
  for (const b of BUILTIN_DESIGNS) for (const p of b.design.pages) {
    const to = pageWithout(p, own);
    if (!PC_DESIGNS.includes(b.design.id)) assert.equal(to, p);
    const gone = new Set(p.panels.filter((x) => own(x.panel)).map((x) => x.id));
    for (const s of SHAPES) {
      const [was, now] = [p.forms[s] ?? [], to.forms[s] ?? []];
      const at = `${b.design.id} ${p.id} ${s}`;
      held += was.length - now.length;
      assert.ok(!now.some((i) => gone.has(i.p)), at);
      const area = (l: typeof was) => l.reduce((n, i) => n + i.w * i.h, 0);
      assert.equal(area(now), area(was), `${at}: a hole`);
      const cells = new Set<string>();
      for (const i of now) for (let x = i.x; x < i.x + i.w; x++) for (let y = i.y; y < i.y + i.h; y++) {
        assert.ok(!cells.has(`${x},${y}`), `${at}: ${i.p} over another`);
        cells.add(`${x},${y}`);
      }
    }
  }
  assert.ok(held > 0);
});

for (const b of BUILTIN_DESIGNS) {
  const d = b.design;
  test(`design ${d.id} parses with zero issues; its panels and looks exist`, () => {
    const r = parseDesign(JSON.parse(JSON.stringify(d)))!;
    assert.deepEqual(r.issues, []);
    assert.deepEqual(r.design, JSON.parse(JSON.stringify(d)));
    assert.match(d.id, /^builtin-design-[a-z0-9-]{1,40}$/);
    assert.ok(b.about.length > 10 && b.about.length <= 120);
    for (const l of designLookRefs(d)) assert.ok(isBuiltinLookId(l), l);
    for (const p of d.pages) for (const x of p.panels) assert.ok(Object.hasOwn(BUILTIN_PANELS, x.panel), x.panel);
    for (const rule of d.logic?.rules ?? []) for (const s of ruleSignals(rule.when)) assert.ok(signalDef(s) && !signalDef(s)!.identity, s);
  });

  test(`design ${d.id}: every page drawn for all five shapes, no hole, no panel twice`, () => {
    for (const p of d.pages) {
      const refs = p.panels.map((x) => x.panel);
      assert.equal(new Set(refs).size, refs.length, `${p.id}: a panel twice`);
      const placed = new Set<string>();
      for (const s of SHAPES) {
        const items = p.forms[s] ?? [];
        assert.ok(items.length >= 2, `${p.id} ${s}: nothing drawn for it`);
        for (const it of items) placed.add(it.p);
        const area = items.reduce((a, it) => a + it.w * it.h, 0);
        assert.ok(area >= 24 * PAGE_ROWS * 0.96, `${p.id} ${s}: ${Math.round((100 * area) / (24 * PAGE_ROWS))} % of the screen used`);
      }
      assert.deepEqual([...placed].sort(), p.panels.map((x) => x.id).sort(), `${p.id}: a panel that shows nowhere`);
    }
  });

  test(`design ${d.id}: buttons of 44 px on every touch screen, a phone included`, () => {
    for (const [f, fr] of Object.entries(FRAMES)) {
      if (fr.input !== 'touch') continue;
      const shape = f === 'phone' ? 'desk' : f.endsWith('-up') ? 'tall' : (f as (typeof SHAPES)[number]);
      // A phone lying down keeps the page's height and scrolls (fit.ts `pageHeight`).
      const h = pageHeight(fr.w, fr.h - (d.pages.length > 1 ? TABS_PX : 0)) - 12;
      for (const p of d.pages) {
        for (const it of p.forms[shape] ?? []) {
          const panel = BUILTIN_PANELS[p.panels.find((x) => x.id === it.p)!.panel]!;
          const tile = inside(((fr.w - 12) / 24) * it.w - GAP, (h / PAGE_ROWS) * it.h - GAP, isBare(panel));
          assert.deepEqual(touchIssues(panel, tile).map((i) => `${f} ${p.id} ${it.p} ${i.path} ${i.w}x${i.h}`), []);
        }
      }
    }
  });
}

test('looks: every one passes checkLook, round-trips and has a note', () => {
  assert.equal(new Set(LOOK_FILES.map((l) => l.id)).size, LOOK_FILES.length);
  assert.equal(new Set(LOOK_FILES.map((l) => l.order)).size, LOOK_FILES.length);
  assert.equal(new Set(LOOK_FILES.map((l) => l.look.name)).size, LOOK_FILES.length);
  for (const { id, look, note } of LOOK_FILES) {
    assert.deepEqual(checkLook(look), [], id);
    assert.ok(note && note.length <= 60, id);
    const r = parseLook(JSON.parse(JSON.stringify(look)));
    assert.ok(r.ok && r.issues.length === 0, id);
    if (r.ok) assert.deepEqual(r.look, JSON.parse(JSON.stringify(look)), id);
    assert.equal(BUILTIN_LOOKS[id], look);
  }
});

test("the ship makers' looks: from the maker table, and their colour never reads as a tone", () => {
  for (const { id, look } of LOOK_FILES.filter((l) => l.id.startsWith('maker-'))) {
    assert.ok((LOOK_MAKER_IDS as readonly string[]).includes(id.slice(6)), id);
    for (const t of ['ok', 'warn', 'danger'] as const) assert.ok(colourDistance(look.colour.accent, look.colour[t]) >= 20, `${id}: its colour and ${t}`);
  }
});

test('seventeen makers: each gives a look that passes, and ships find theirs', () => {
  assert.equal(LOOK_MAKER_IDS.length, 17);
  assert.equal(new Set(LOOK_MAKER_IDS.map((id) => LOOK_MAKERS[id].color)).size, 17);
  const parts = BUILTIN_LOOKS['maker-drake']!;
  for (const id of LOOK_MAKER_IDS) {
    const { shape, type, effects, frame, variants } = parts;
    assert.deepEqual(checkLook(makerLook(id, 1, 'n', { shape, type, effects, frame, variants }).look), [], id);
  }
  for (const [cls, want] of [['AEGS_Synthetic', 'aegis'], ['CRUS_Synthetic', 'crusader'], ['XNAA_Synthetic', 'aopoa'], ['CNOU_Synthetic', 'consolidated'], ['GRIN_Synthetic', 'greycat'], ['TMBL_Synthetic', 'other'], ['', null]] as const) assert.equal(lookMakerOf(cls), want, cls);
});

test('the Missions page on a paired phone: the contract and the session share the room of the lists', () => {
  const page = BUILTIN_DESIGNS.find((b) => b.design.id === 'builtin-design-missions')!.design.pages[0]!;
  const to = pageWithout(page, (ref) => isPcOnly(BUILTIN_PANELS[ref]!));
  assert.deepEqual(to.forms.tall!.map((i) => [i.p, i.y, i.h]), [['tracker', 0, 5], ['session', 5, 7]]);
  assert.deepEqual(to.forms.wide!.map((i) => [i.p, i.x, i.w, i.h]), [['tracker', 0, 12, 6], ['session', 0, 12, 6], ['law', 12, 12, 12]]);
});
