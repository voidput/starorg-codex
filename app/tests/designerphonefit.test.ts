// Whether a panel reads where a page puts it, and what to widen it to (lib/designer/phoneFit.ts): the
// cell maths of DesignPage, the verdicts, and every built-in panel on a 390x844 phone held upright,
// pinned to what the browser measured (scripts/render-builtins.cjs --cells every, 2026-12-27).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { collides } from '../src/lib/cockpit/grid.ts';
import { BUILTIN_DESIGNS } from '../src/lib/designer/builtins/designs.ts';
import { BUILTIN_PANELS } from '../src/lib/designer/builtins/index.ts';
import { pageArrangement, rangesFor } from '../src/lib/designer/designs.ts';
import { BUILTIN_LOOKS } from '../src/lib/designer/look.ts';
import type { Panel } from '../src/lib/designer/panel.ts';
import { FIT_CLASSES, FIT_SCREENS, REFERENCE_SCREEN, UPRIGHT_PHONE, cellBox, fitClass, loadMeasured, pageFit, panelFit, panelHash, readsIn, textHash, typeFactor, type FitClass, type FitPanel, type Place } from '../src/lib/designer/phoneFit.ts';
import { FRAMES, tilePx } from '../scripts/render/plan.ts';

const custom = (min: [number, number], def: [number, number], max: [number, number], elements: FitPanel['elements'] = []): FitPanel => ({ size: { min, default: def, max }, elements });

test('a box is the cells DesignPage draws: the same as the render check draws a tile', () => {
  for (const fr of Object.values(FRAMES)) {
    for (let c = 1; c <= 24; c++) for (let r = 1; r <= 12; r++) assert.deepEqual(cellBox(fr, c, r), tilePx(fr, c, r, fr.input), `${fr.w}x${fr.h} ${c}x${r}`);
  }
  // An upright phone: (378 - 23 * 8) / 24 = 8.1 px a column, (832 - 11 * 8) / 12 = 62 a row.
  assert.deepEqual(cellBox(UPRIGHT_PHONE, 8, 3), { w: 121, h: 202, scale: 1 });
  assert.deepEqual(cellBox(UPRIGHT_PHONE, 24, 12), { w: 378, h: 832, scale: 1 });
  // Lying down its page keeps 640 px: 27 px a column, 45 a row.
  assert.deepEqual(cellBox(REFERENCE_SCREEN, 8, 3), { w: 272, h: 151, scale: 1 });
  // A pointer leaves 6 px between cells; a 1080p monitor draws type 1.5 times as large.
  assert.deepEqual(cellBox({ w: 1920, h: 1080, input: 'pointer' }, 24, 12), { w: 1908, h: 1068, scale: 1.5 });
});

test('the known boxes: its smallest size lying down, and the whole upright width at half its usual height', () => {
  assert.deepEqual(readsIn(custom([8, 3], [10, 4], [24, 8])).map(({ w, h }) => [w, h]), [[272, 151], [378, 202]]);
  // Never under its smallest height, never over its largest width.
  assert.deepEqual(readsIn(custom([6, 4], [8, 6], [12, 8])).map(({ w, h }) => [w, h]), [[202, 204], [185, 272]]);
});

test('8 of 24 columns on an upright phone is too narrow: widen to 18, the height stays', () => {
  const p = custom([8, 3], [10, 4], [24, 8]);
  assert.deepEqual(panelFit(p, [8, 3]), { fits: false, box: { w: 121, h: 202 }, need: { w: 272, h: 151 }, reason: 'too-narrow', widen: [18, 3], by: 'rule' });
  assert.equal(panelFit(p, [18, 3]).fits, true);
  assert.equal(panelFit(p, [17, 3]).fits, false);
  // Wider than it has to be, it still reads; the suggestion is never narrower than it is.
  assert.deepEqual(panelFit(p, [20, 2]).widen, [20, 3]);
});

test('too low, both, and the whole width for a panel whose smallest is wider than the phone', () => {
  // Smallest 4 by 4: 204 px high lying down; two upright rows are 132.
  assert.deepEqual(panelFit(custom([4, 4], [6, 6], [24, 8]), [24, 2]), { fits: false, box: { w: 378, h: 132 }, need: { w: 132, h: 204 }, reason: 'too-low', widen: [24, 4], by: 'rule' });
  assert.equal(panelFit(custom([8, 4], [10, 6], [24, 8]), [8, 2]).reason, 'both');
  // Smallest 14 columns is 482 px lying down: only the whole width of the phone is known to read.
  const wide = panelFit(custom([14, 3], [16, 4], [24, 6]), [16, 3]);
  assert.deepEqual([wide.reason, wide.widen, wide.need], ['too-narrow', [24, 3], { w: 378, h: 202 }]);
});

test('a look with more type needs more room; none fits says so', () => {
  const t = (id: string) => BUILTIN_LOOKS[id]!.type;
  for (const id of ['clean', 'starorg', 'hud', 'dark', 'maker-mirai']) assert.deepEqual(typeFactor(t(id)), [1, 1], id);
  // Bulkhead's figures are Orbitron (1.22 wide), Beacon's 34 px high.
  assert.deepEqual(typeFactor(t('bulkhead')), [1.22, 1]);
  assert.deepEqual(typeFactor(t('beacon')).map((k) => Math.round(k * 100) / 100), [1.05, 1.42]);
  // 12 columns lying down are 412 px, 503 at 1.22: more than an upright phone has.
  const f = panelFit(custom([12, 3], [16, 4], [24, 6]), [12, 2], UPRIGHT_PHONE, t('bulkhead'));
  assert.deepEqual([f.fits, f.reason, f.widen], [false, 'none-fits', null]);
  assert.equal(panelFit(custom([12, 3], [16, 4], [24, 6]), [24, 3], UPRIGHT_PHONE, t('clean')).fits, true);
});

test('on a large screen a panel at its smallest reads; type drawn larger asks for that much more', () => {
  const p = custom([8, 3], [10, 4], [24, 8]);
  const f = panelFit(p, [8, 3], { w: 1920, h: 1080, input: 'pointer' });
  assert.deepEqual([f.fits, f.need], [true, { w: 408, h: 227 }]);
  assert.equal(panelFit(p, [8, 3], { w: 1024, h: 768, input: 'touch' }).fits, true);
});

test('in another arrangement of its own, its keys must keep 44 px', () => {
  // One key in its usual form; twelve stacked in its tall one, two inner rows each.
  const key = (y: number) => ({ kind: 'button', at: [0, y, 24, 2] });
  const p: FitPanel = { size: { min: [9, 4], default: [10, 5], max: [24, 8] }, elements: [key(0)], shapes: { tall: { elements: Array.from({ length: 12 }, (_, i) => key(2 * i)) } } };
  // 20 by 8 upright (314 by 552) is larger either way than its smallest lying down (307 by 204), but
  // tall: twelve keys of (552 - 44) / 12 - 8 = 34 px.
  assert.equal(panelFit(p, [20, 8]).fits, false);
  assert.equal(panelFit({ ...p, shapes: undefined }, [20, 8]).fits, true);
  // On a screen with a pointer the keys are not pressed: the box alone decides.
  assert.equal(panelFit(p, [20, 8], { ...UPRIGHT_PHONE, input: 'pointer' }).fits, true);
});

/**
 * The browser's verdicts on a 390x844 upright phone (`--cells every --samples auto,low`, looks Clean,
 * StarOrg, StarOrg instrument, Light and Hud: the normal class): the built-in panels with a cut name,
 * type under 9.5 px or a key under 44 px in any of them, at their usual size (first) and at their
 * smallest (second, where it differs from the usual).
 */
const FAULTS = {
  default: 'actions-wheel air altitude-wall assists body body-figure boost cooldowns countermeasures emote-wheel fleet flight-mode food-drink foot-more fuel g gear-lights header heading hull jump-check jump-progress link log-events log-session modes nav-light objectives operator-selector page-keys pages-wheel place power power-large quantum refinery reserve-bars reserve-rings scan-focus scan-hail session session-large shields ship-notes ship-status ship-wheel signals slim-arms slim-body slim-defence slim-flight slim-session slim-turret sounds speed speed-altitude-walls speed-wall switched-off trends vehicle vitals you',
  smallest: 'alerts alerts-large altitude-wall assists body-figure boost clocks cooldowns countermeasures defence drive-large emotes emotes-all fleet flight-keys flight-mode foot-line fuel gear-lights gun-list guns header heading hull jump-check jump-progress jump-view log-events log-session mining-controls nav-light nav-radar nav-strip nav-way objectives operator-selector performance power-large qt-climb quantum reserve-bars reserve-rings reserves-large scan-hail server-info session-large shield-chart shields ship-status ship-wheel signals slim-arms slim-body slim-defence slim-flight slim-landing slim-session slim-turret sounds speed speed-altitude-walls speed-wall switches switches-large timers timers-started trends vehicle vehicle-lamps vitals-large zone',
};
const faulty = (k: keyof typeof FAULTS) => new Set(FAULTS[k].split(' ').map((id) => `builtin-${id}`));

test('every built-in panel upright: never "reads" where the browser found a fault, and the verdicts as measured', () => {
  const reads: string[] = [];
  for (const [id, p] of Object.entries(BUILTIN_PANELS)) {
    const same = p.size.min[0] === p.size.default[0] && p.size.min[1] === p.size.default[1];
    for (const k of ['default', 'smallest'] as const) {
      if (k === 'smallest' && same) continue;
      const f = panelFit(p, k === 'default' ? p.size.default : p.size.min);
      if (faulty(k).has(id)) assert.equal(f.fits, false, `${id} ${k}: the browser found a fault`);
      if (f.fits) reads.push(`${id} ${k}`);
    }
    // The whole width at half its usual height: the browser found none there, and neither does this.
    assert.equal(panelFit(p, [Math.min(24, p.size.max[0]), Math.min(p.size.max[1], Math.max(2, p.size.min[1], Math.ceil(p.size.default[1] / 2)))]).fits, true, `${id} full width`);
  }
  // Of the 138 panels at their usual size, these three read by the rule; the browser draws more whole
  // (the rule's false alarms are the others, and every smallest the browser draws whole).
  assert.deepEqual(reads, ['builtin-alert-line default', 'builtin-foot-line default', 'builtin-party-strip default']);
  assert.equal(Object.keys(BUILTIN_PANELS).length, 138);
});

test('every suggested size is inside the panel\'s range and the page, no narrower, and reads by the rule, in every built-in look', () => {
  for (const look of Object.values(BUILTIN_LOOKS)) {
    for (const [id, p] of Object.entries(BUILTIN_PANELS)) {
      for (const at of [p.size.default, p.size.min]) {
        const f = panelFit(p, at, UPRIGHT_PHONE, look.type);
        if (f.fits) continue;
        if (!f.widen) {
          assert.equal(f.reason, 'none-fits');
          continue;
        }
        const [c, r] = f.widen;
        assert.ok(c >= Math.max(at[0], p.size.min[0]) && c <= Math.min(24, p.size.max[0]), `${id} ${c}`);
        assert.ok(r >= p.size.min[1] && r <= Math.min(12, p.size.max[1]), `${id} ${r}`);
        assert.equal(panelFit(p, f.widen, UPRIGHT_PHONE, look.type).fits, true, `${id} at ${f.widen}`);
        assert.notEqual(f.reason, 'none-fits');
      }
    }
  }
});

const noOverlap = (page: Record<string, Place>) => {
  const items = Object.entries(page).map(([p, [x, y, w, h]]) => ({ p, x, y, w, h }));
  for (const a of items) {
    assert.ok(a.x >= 0 && a.y >= 0 && a.x + a.w <= 24 && a.y + a.h <= 12, `${a.p} inside the page`);
    for (const b of items) if (a !== b) assert.ok(!collides(a, b), `${a.p} over ${b.p}`);
  }
};

test('a page: the panels that do not read, and the widening done with the others pushed down', () => {
  const panels: Record<string, FitPanel> = { a: custom([8, 3], [8, 3], [24, 6]), b: custom([3, 2], [3, 2], [24, 6]), c: custom([12, 2], [24, 2], [24, 4]) };
  // a and b side by side in the top rows; c the whole width under them.
  const page: Record<string, Place> = { a: [0, 0, 8, 3], b: [8, 0, 8, 3], c: [0, 3, 24, 2] };
  const f = pageFit(page, (id) => panels[id] ?? null);
  assert.deepEqual(f.misfits.map((m) => [m.id, m.fit.reason, m.fit.widen]), [['a', 'too-narrow', [18, 3]]]);
  // a widens to 18 columns; b, in its way, goes down under it in its own column, c under b.
  assert.deepEqual(f.reflow, { a: [0, 0, 18, 3], b: [8, 3, 8, 3], c: [0, 6, 24, 2] });
  noOverlap(f.reflow!);
  // Nothing to widen; and no room when the page is full.
  assert.deepEqual(pageFit({ b: [0, 0, 8, 3] }, (id) => panels[id] ?? null), { misfits: [], reflow: null, why: 'nothing' });
  const full = pageFit({ a: [0, 0, 8, 6], b: [8, 0, 16, 6], c: [0, 6, 24, 4], d: [0, 10, 24, 2] }, (id) => panels[id] ?? (id === 'd' ? panels.b! : null));
  assert.deepEqual([full.reflow, full.why], [null, 'no-room']);
  // A place whose panel is not known is left as it is.
  assert.deepEqual(pageFit({ x: [0, 0, 2, 1] }, () => null).misfits, []);
});

test('the built-in designs upright: every re-flow keeps the page, the widened sizes and every other size', () => {
  const seen = { reflow: 0, 'no-room': 0, nothing: 0 };
  for (const b of BUILTIN_DESIGNS) {
    for (const pg of b.design.pages) {
      const tabs = b.design.pages.length > 1 ? 60 : 0;
      const screen = { ...UPRIGHT_PHONE, h: UPRIGHT_PHONE.h - tabs };
      const panelOf = (id: string): Panel | null => BUILTIN_PANELS[pg.panels.find((x) => x.id === id)?.panel ?? ''] ?? null;
      const a = pageArrangement(pg, 378, screen.h - 12, rangesFor(pg, (r) => BUILTIN_PANELS[r]?.size ?? null))!;
      // The whole page, and its top half alone (a page with room to push down into).
      for (const keep of [12, 6]) {
        const items = Object.fromEntries(a.items.filter((it) => it.y + it.h <= keep).map((it): [string, Place] => [it.p, [it.x, it.y, it.w, it.h]]));
        const f = pageFit(items, panelOf, screen);
        seen[f.reflow ? 'reflow' : f.why!]++;
        if (!f.reflow) continue;
        noOverlap(f.reflow);
        assert.deepEqual(Object.keys(f.reflow).sort(), Object.keys(items).sort());
        for (const [id, [, , w, h]] of Object.entries(f.reflow)) {
          const m = f.misfits.find((x) => x.id === id);
          assert.deepEqual([w, h], m?.fit.widen ?? items[id]!.slice(2), `${b.design.id} ${pg.id} ${id}`);
        }
      }
    }
  }
  assert.ok(seen.reflow > 0 && seen['no-room'] > 0, JSON.stringify(seen));
});

// ---- The measured layer: builtins/phonefit.gen.ts, from scripts/gen-phone-fit.ts ----------------

const MEASURED = await loadMeasured();

test('the measured table matches every built-in panel as it is now', () => {
  const stale = Object.entries(BUILTIN_PANELS).filter(([id, p]) => MEASURED.panels[id]?.hash !== panelHash(p)).map(([id]) => id);
  // Until then the app stays right: a panel without a matching entry is answered by the rule.
  const check = textHash(readFileSync(new URL('../scripts/render/inspect.ts', import.meta.url), 'utf8'));
  assert.equal(MEASURED.check, check, 'the render check (scripts/render/inspect.ts) changed since builtins/phonefit.gen.ts was drawn, so every entry is stale. Run node scripts/gen-phone-fit.ts --stale (from app/; all 114 panels, about 85 minutes). Until then the app answers built-in panels from verdicts of the old check');
  const fix = 'Run node scripts/gen-phone-fit.ts --stale (from app/; draws only those panels, about half a minute to a minute each). Until then the app answers them by the rule, so it stays correct';
  assert.deepEqual(stale, [], `changed since builtins/phonefit.gen.ts was made: ${stale.join(', ')}. ${fix}.`);
  assert.deepEqual(Object.keys(MEASURED.panels).sort(), Object.keys(BUILTIN_PANELS).sort(), `a panel added or removed. ${fix}.`);
  for (const [id, e] of Object.entries(MEASURED.panels)) {
    for (const k of Object.keys(FIT_CLASSES) as FitClass[]) {
      assert.equal(e.reads[k]?.length, FIT_SCREENS.length, `${id} ${k}`);
      const p = BUILTIN_PANELS[id]!;
      assert.ok(e.cols >= Math.min(24, p.size.max[0]) && e.cols <= 24, `${id} cols`);
      for (const rows of e.reads[k]!) assert.ok(rows.length >= Math.min(12, p.size.max[1]) && rows.length <= 12, `${id} ${k} rows`);
    }
  }
});

test('type classes: each holds its looks, and a look takes the least class as large', () => {
  for (const [k, c] of Object.entries(FIT_CLASSES)) {
    for (const id of c.looks) {
      const [a, u] = typeFactor(BUILTIN_LOOKS[id]!.type);
      assert.ok(a <= c.factor[0] + 1e-9 && u <= c.factor[1] + 1e-9, `${id} in ${k}`);
    }
  }
  const t = (id: string) => BUILTIN_LOOKS[id]!.type;
  assert.deepEqual(['clean', 'hud', 'night', 'bulkhead', 'beacon', 'maker-gatac'].map((id) => fitClass(t(id))), ['normal', 'normal', 'normal', 'bulkhead', 'beacon', 'bulkhead']);
  // More type than any class: only the rule answers.
  assert.equal(fitClass({ face: 'orbitron', label_size: 13, value_size: 34 }), null);
});

test('measured: a fact for a built-in as it is; a changed copy, another screen or a larger look go to the rule', () => {
  const p = BUILTIN_PANELS['builtin-speed']!;
  const f = panelFit(p, p.size.default, UPRIGHT_PHONE, undefined, MEASURED);
  assert.equal(f.by, 'measured');
  const copy = { ...p, title: 'Speed!' };
  assert.equal(panelFit(copy, p.size.default, UPRIGHT_PHONE, undefined, MEASURED).by, 'rule');
  assert.equal(panelFit(p, p.size.default, { w: 414, h: 896, input: 'touch' }, undefined, MEASURED).by, 'rule');
  assert.equal(panelFit(p, p.size.default, UPRIGHT_PHONE, { face: 'orbitron', label_size: 13, value_size: 34 }, MEASURED).by, 'rule');
  // Without the table, the rule as before.
  assert.equal(panelFit(p, p.size.default).by, 'rule');
});

test('measured: every built-in at its usual and smallest size upright, exactly as the browser drew it', () => {
  for (const [id, p] of Object.entries(BUILTIN_PANELS)) {
    const same = p.size.min[0] === p.size.default[0] && p.size.min[1] === p.size.default[1];
    for (const k of ['default', 'smallest'] as const) {
      if (k === 'smallest' && same) continue;
      const f = panelFit(p, k === 'default' ? p.size.default : p.size.min, UPRIGHT_PHONE, undefined, MEASURED);
      assert.deepEqual([f.by, f.fits], ['measured', !faulty(k).has(id)], `${id} ${k}`);
    }
  }
});

test('measured: every suggested size reads in the table, inside the range, no narrower', () => {
  for (const k of Object.keys(FIT_CLASSES) as FitClass[]) {
    const type = BUILTIN_LOOKS[FIT_CLASSES[k].looks[0]]!.type;
    for (const screen of FIT_SCREENS) {
      for (const [id, p] of Object.entries(BUILTIN_PANELS)) {
        for (const at of [p.size.default, p.size.min]) {
          const f = panelFit(p, at, screen, type, MEASURED);
          assert.equal(f.by, 'measured');
          if (f.fits || !f.widen) continue;
          const [c, r] = f.widen;
          assert.ok(c >= Math.max(at[0], p.size.min[0]) && c <= Math.min(24, p.size.max[0]) && r >= p.size.min[1] && r <= Math.min(12, p.size.max[1]), `${id} ${k} ${f.widen}`);
          assert.equal(panelFit(p, f.widen, screen, type, MEASURED).fits, true, `${id} ${k} at ${f.widen}`);
        }
      }
    }
  }
});

test('bundle budget: the measured table is a chunk of its own, never in a page\'s first load', (t) => {
  const man = new URL('../dist/remote-manifest.json', import.meta.url);
  const path = existsSync(man) ? man : new URL('../dist/.vite/remote-manifest.json', import.meta.url);
  if (!existsSync(path)) return t.skip('no build (npm run test:budget)');
  const m = JSON.parse(readFileSync(path, 'utf8')) as Record<string, { file: string; isEntry?: boolean; imports?: string[] }>;
  const first = new Set<string>();
  const walk = (k: string) => {
    if (first.has(k) || !m[k]) return;
    first.add(k);
    for (const i of m[k]!.imports ?? []) walk(i);
  };
  for (const [k, e] of Object.entries(m)) if (e.isEntry) walk(k);
  assert.ok(![...first].some((k) => k.includes('phonefit.gen')), 'the table is in a first load');
});

test('measured: the built-in designs\' own upright pages, which the browser draws without a fault, have no misfit', () => {
  const flags: string[] = [];
  let placed = 0;
  for (const b of BUILTIN_DESIGNS) {
    for (const pg of b.design.pages) {
      // A design of more than one page has its page tabs above: the page is 60 px lower.
      const screen = FIT_SCREENS[b.design.pages.length > 1 ? 2 : 0]!;
      const panelOf = (id: string): Panel | null => BUILTIN_PANELS[pg.panels.find((x) => x.id === id)?.panel ?? ''] ?? null;
      const a = pageArrangement(pg, screen.w - 12, screen.h - 12, rangesFor(pg, (r) => BUILTIN_PANELS[r]?.size ?? null))!;
      placed += a.items.length;
      const items = Object.fromEntries(a.items.map((it): [string, Place] => [it.p, [it.x, it.y, it.w, it.h]]));
      const f = pageFit(items, panelOf, screen, BUILTIN_LOOKS['clean']!.type, MEASURED);
      for (const m of f.misfits) flags.push(`${b.design.id} ${pg.id} ${m.id} ${m.at.join(',')} ${m.fit.by}`);
    }
  }
  assert.equal(placed, 314);
  // None: Navigation's Aboard page had Quantum at 10 by 4 under its page tabs, where a jump's last line is too small; it has five rows now.
  assert.deepEqual(flags, []);
});
