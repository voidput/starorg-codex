/**
 * Writes app/src/lib/designer/builtins/phonefit.gen.ts: what the browser draws of every built-in
 * panel on an upright phone (lib/designer/phoneFit.ts `MeasuredFit`), by the render check itself
 * (scripts/render-builtins.cjs, its `--at` sizes): per type class (`FIT_CLASSES`: every look of it)
 * and screen (`FIT_SCREENS`), every box from 1 column and 1 row to the panel's largest (or the
 * largest a built-in design gives it on the phone; 24 by 12 at most), and which have no finding in
 * the samples `auto` and `low`.
 *
 *   node scripts/gen-phone-fit.ts --stale         only the panels changed since the table was made (their
 *                                                 hash or box range differs; all of them where the
 *                                                 render check, render/inspect.ts, changed), new ones too; removed ones
 *                                                 go; every other entry is kept byte for byte: about a
 *                                                 minute a panel
 *   node scripts/gen-phone-fit.ts --only <id,id>  those panels only, the rest kept
 *   node scripts/gen-phone-fit.ts [--keep <folder>]  every panel (from app/; 85 min with the game running;
 *                                                 --keep saves each class and screen done, and a second
 *                                                 run reuses them)
 *   node scripts/gen-phone-fit.ts --grid [class]  every box drawn, no search: says where reading is
 *                                                 not monotone in the columns or the rows (default
 *                                                 class: normal, its first look, sample auto)
 *
 * Every box is drawn, not searched: reading is not monotone (on 2026-12-27, in Clean with the auto
 * sample, of 18836 boxes 190 read where a wider one at that height does not and 126 where a higher
 * one does not, in 50 panels: a tile's own shape picks another form of the panel). Each look and sample after the first draws only the boxes that
 * still read. tests/designerphonefit.test.ts fails with the panels whose hash (`panelHash`) no longer
 * matches: run --stale after changing a built-in panel (until then the app answers them by the rule).
 * Erasable TypeScript only, so plain `node` runs it.
 */
import { readFileSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { BUILTIN_DESIGNS } from '../src/lib/designer/builtins/designs.ts';
import { BUILTIN_PANELS } from '../src/lib/designer/builtins/index.ts';
import { pageArrangement } from '../src/lib/designer/designs.ts';
import { FIT_CLASSES, FIT_SCREENS, panelHash, textHash, type FitClass, type MeasuredFit } from '../src/lib/designer/phoneFit.ts';

const { openRenderer } = createRequire(import.meta.url)('./render-builtins.cjs');
const OUT = resolve(dirname(fileURLToPath(import.meta.url)), '../src/lib/designer/builtins/phonefit.gen.ts');
/** What the render check counts as a fault: a table drawn with another check is stale as a whole. */
const CHECK = textHash(readFileSync(resolve(dirname(fileURLToPath(import.meta.url)), 'render/inspect.ts'), 'utf8'));
const SAMPLES = ['auto', 'low'];
// Named as phones: the render check holds a hand-held screen's type to 9.5 px, not 11.
const SCREEN_IDS = FIT_SCREENS.map((s, i) => (i ? `phone-up-${s.h}${s.line ? '-line' : ''}` : 'phone-up'));
const PER_SHEET = 12;

type Box = readonly [number, number];
type Renderer = { sheets: (job: unknown) => Promise<Sheet[]>; draw: (s: Sheet) => Promise<{ findings: { tile: string }[] }>; close: () => Promise<void>; errors: string[] };
type Sheet = { name: string; tiles: { id: string; title: string }[] };

const range = (n: number) => Array.from({ length: n }, (_, i) => i + 1);
/** The largest box a built-in design gives each panel on an upright phone (some go past a panel's own largest). */
const PLACED = new Map<string, [number, number]>();
for (const b of BUILTIN_DESIGNS) {
  for (const pg of b.design.pages) {
    for (const it of pageArrangement(pg, 378, 832)?.items ?? []) {
      const ref = pg.panels.find((x) => x.id === it.p)?.panel ?? '';
      const was = PLACED.get(ref) ?? [0, 0];
      PLACED.set(ref, [Math.max(was[0], it.w), Math.max(was[1], it.h)]);
    }
  }
}
const bounds = (id: string) => [Math.min(24, Math.max(BUILTIN_PANELS[id]!.size.max[0], PLACED.get(id)?.[0] ?? 0)), Math.min(12, Math.max(BUILTIN_PANELS[id]!.size.max[1], PLACED.get(id)?.[1] ?? 0))] as const;

/** The boxes of `ask` (per panel) that have a finding in any look of `looks` and any sample, on screen `s`. */
async function faults(r: Renderer, ask: Record<string, Box[]>, looks: readonly string[], samples: readonly string[], s: number): Promise<Set<string>> {
  const at = Object.fromEntries(Object.entries(ask).filter(([, v]) => v.length));
  const bad = new Set<string>();
  if (!Object.keys(at).length) return bad;
  const screens = Object.fromEntries(FIT_SCREENS.map((x, i) => [SCREEN_IDS[i], x]));
  const sheets = await r.sheets({ panels: ['all'], designs: [], looks: [...looks], frames: [SCREEN_IDS[s]], samples: [...samples], input: null, at, screens });
  // A dozen tiles a sheet, as the render check draws: hundreds at once leave some still settling
  // when they are measured, and they show faults a tile alone does not have.
  const parts = sheets.flatMap((sh) => Array.from({ length: Math.ceil(sh.tiles.length / PER_SHEET) }, (_, i) => ({ ...sh, tiles: sh.tiles.slice(i * PER_SHEET, (i + 1) * PER_SHEET) })));
  for (const sheet of parts) {
    const id = sheet.tiles[0]!.id;
    for (const f of (await r.draw(sheet)).findings) {
      const m = /asked (\d+)x(\d+)/.exec(f.tile);
      if (m) bad.add(`${id} ${m[1]}x${m[2]}`);
    }
  }
  // A ResizeObserver that settles a frame late is no fault of a panel.
  const errors = r.errors.filter((e) => !/ResizeObserver loop/.test(e));
  if (errors.length) throw new Error(`page errors: ${errors.join('; ')}`);
  return bad;
}

/**
 * Per panel, per row count, the column counts that read (bits), every box drawn: in each look of the
 * class and each sample in turn, only the boxes that have read so far (a finding anywhere is enough).
 */
async function reading(r: Renderer, k: FitClass, s: number, ids: readonly string[]): Promise<Record<string, number[]>> {
  let ask: Record<string, Box[]> = {};
  for (const id of ids) {
    const [C, R] = bounds(id);
    ask[id] = range(C).flatMap((c) => range(R).map((row) => [c, row] as const));
  }
  for (const look of FIT_CLASSES[k].looks) {
    for (const sample of SAMPLES) {
      const n = Object.values(ask).reduce((a, v) => a + v.length, 0);
      const bad = await faults(r, ask, [look], [sample], s);
      ask = Object.fromEntries(Object.entries(ask).map(([id, v]) => [id, v.filter(([c, row]) => !bad.has(`${id} ${c}x${row}`))]));
      process.stdout.write(`  ${k} screen ${s} ${look} ${sample}: ${n} boxes, ${bad.size} with a finding\n`);
    }
  }
  const out: Record<string, number[]> = {};
  for (const id of ids) {
    out[id] = range(bounds(id)[1]).map(() => 0);
    for (const [c, row] of ask[id] ?? []) out[id]![row - 1]! |= 1 << (c - 1);
  }
  return out;
}

/** Every box drawn: where a wider or a higher box reads less than a smaller one. */
async function grid(r: Renderer, k: FitClass) {
  const ask: Record<string, Box[]> = {};
  for (const id of Object.keys(BUILTIN_PANELS)) {
    const [C, R] = bounds(id);
    ask[id] = range(C).flatMap((c) => range(R).map((row) => [c, row] as const));
  }
  const looks = process.argv.includes('--all-looks') ? FIT_CLASSES[k].looks : [FIT_CLASSES[k].looks[0]];
  const bad = await faults(r, ask, looks, ['auto'], 0);
  let cols = 0;
  let rows = 0;
  let boxes = 0;
  for (const [id, list] of Object.entries(ask)) {
    for (const [c, row] of list) {
      boxes++;
      const ok = (cc: number, rr: number) => !bad.has(`${id} ${cc}x${rr}`);
      if (ok(c, row) && list.some(([c2, r2]) => r2 === row && c2 > c && !ok(c2, r2))) (cols++, console.log(`not monotone in columns: ${id} ${c}x${row} reads, wider does not`));
      if (ok(c, row) && list.some(([c2, r2]) => c2 === c && r2 > row && !ok(c2, r2))) (rows++, console.log(`not monotone in rows: ${id} ${c}x${row} reads, higher does not`));
    }
  }
  console.log(`${boxes} boxes in ${looks.join(', ')}: ${bad.size} with a finding; ${cols} read where a wider one at that height does not, ${rows} where a higher one at that width does not`);
}

/** A part kept by an earlier run (--keep), or null when there is none: read outright, never asked for first. */
function partOf(file: string): Record<string, number[]> | null {
  try {
    return JSON.parse(readFileSync(file, 'utf8')) as Record<string, number[]>;
  } catch (e) {
    if ((e as NodeJS.ErrnoException).code === 'ENOENT') return null;
    throw e;
  }
}

async function main() {
  const t0 = Date.now();
  const r: Renderer = await openRenderer();
  try {
    const g = process.argv.indexOf('--grid');
    if (g > 0) return await grid(r, (process.argv[g + 1] && !process.argv[g + 1]!.startsWith('--') ? process.argv[g + 1] : 'normal') as FitClass);
    const ki = process.argv.indexOf('--keep');
    const keep = ki > 0 ? process.argv[ki + 1] : null;
    // Which panels to draw: all; or --only <ids>; or --stale, those whose hash or box range no
    // longer matches the table (and new ones). Every other entry is written back as it was.
    const all = Object.keys(BUILTIN_PANELS).sort();
    // Read without asking first whether it is there: a missing table is null, any other fault stops the run.
    const was = await (import(OUT) as Promise<{ PHONE_FIT: MeasuredFit }>).then(
      (m) => m.PHONE_FIT,
      (e: NodeJS.ErrnoException) => {
        if (e.code === 'ERR_MODULE_NOT_FOUND') return null;
        throw e;
      },
    );
    const oi = process.argv.indexOf('--only');
    const only = oi > 0 ? (process.argv[oi + 1] ?? '').split(',').map((x) => x.trim()).filter(Boolean) : null;
    for (const id of only ?? []) if (!BUILTIN_PANELS[id]) throw new Error(`no built-in panel ${id}`);
    if (only && !only.length) throw new Error('--only wants panel ids, comma separated');
    if (only && was && was.check !== CHECK) throw new Error('the render check (render/inspect.ts) changed since the table was drawn: every panel is stale, run --stale or without options');
    const stale = (id: string) => {
      if (was?.check !== CHECK) return true;
      const e = was?.panels[id];
      return !e || e.hash !== panelHash(BUILTIN_PANELS[id]!) || e.cols !== bounds(id)[0] || Object.values(e.reads).some((v) => v!.some((rows) => rows.length !== bounds(id)[1]));
    };
    const ids = only ?? (process.argv.includes('--stale') ? all.filter(stale) : all);
    if ((only || process.argv.includes('--stale')) && !was) throw new Error(`${OUT} is missing: run without --only or --stale`);
    console.log(ids.length === all.length ? `all ${ids.length} panels` : `${ids.length} panels: ${ids.join(', ') || 'none'}`);
    const reads: Record<string, Partial<Record<FitClass, number[][]>>> = {};
    for (const k of Object.keys(FIT_CLASSES) as FitClass[]) {
      for (let s = 0; s < FIT_SCREENS.length && ids.length; s++) {
        // A part done is kept (--keep <folder>), so a run stopped half way goes on from there.
        const part = keep ? resolve(keep, `phonefit-${k}-${s}.json`) : null;
        const kept = part ? partOf(part) : null;
        const f = kept ?? (await reading(r, k, s, ids));
        if (part && !kept) writeFileSync(part, JSON.stringify(f));
        for (const [id, rows] of Object.entries(f)) ((reads[id] ??= {})[k] ??= [])[s] = rows;
      }
    }
    const entry = (id: string) => (ids.includes(id) ? { hash: panelHash(BUILTIN_PANELS[id]!), cols: bounds(id)[0], reads: reads[id]! } : was!.panels[id]!);
    const panels = Object.fromEntries(all.map((id) => [id, entry(id)]));
    const body = Object.entries(panels).map(([id, p]) => `    ${JSON.stringify(id)}: { hash: '${p.hash}', cols: ${p.cols}, reads: ${JSON.stringify(p.reads)} },`).join('\n');
    writeFileSync(
      OUT,
      `/** GENERATED by app/scripts/gen-phone-fit.ts from the browser's drawing of every built-in panel: do not edit by hand. */\nimport type { MeasuredFit } from '../phoneFit.ts';\n\nexport const PHONE_FIT: MeasuredFit = {\n  samples: ${JSON.stringify(SAMPLES)},\n  check: '${CHECK}',\n  panels: {\n${body}\n  },\n};\n`,
    );
    console.log(`${OUT}: ${ids.length} of ${all.length} panels drawn in ${Math.round((Date.now() - t0) / 1000)} s`);
  } finally {
    await r.close();
    console.log(`${Math.round((Date.now() - t0) / 1000)} s`);
  }
}

await main();
