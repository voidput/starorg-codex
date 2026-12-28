/** Which tiles a request draws: panels at real tile sizes, designs on real screens. Pure. */
import { BUILTIN_DESIGNS } from '../../src/lib/designer/builtins/designs.ts';
import { PANEL_GROUPS } from '../../src/lib/designer/builtins/index.ts';
import { pageHeight, surfaceScale } from '../../src/lib/designer/fit.ts';
import { BUILTIN_LOOK_IDS } from '../../src/lib/designer/look.ts';
import { cellBox, type FitScreen } from '../../src/lib/designer/phoneFit.ts';
import type { InputKind } from '../../src/lib/designer/shapes.ts';
import type { FollowPage } from '../../src/lib/followPage.ts';
import type { SampleName } from './samples.ts';

export interface Job {
  /** Panel ids, group ids or `all`. */
  panels: string[];
  /** Design ids (with or without `builtin-design-`) or `all`. */
  designs: string[];
  /** Look ids or `all`; empty: hud for panels, a design's own for designs. */
  looks: string[];
  /** Frame ids (`strip`, `wide`...); empty: all. */
  frames: string[];
  /** Sample names; `auto`: what the panel or the page is for. */
  samples: string[];
  input: InputKind | null;
  /** Behind the tiles: `dark` (default), `light`. */
  backdrops?: ('dark' | 'light')[];
  /** One more sheet per screen with every page of the chosen designs, to see the set as one. */
  overview?: boolean;
  /** The sizes a panel alone is drawn at (`CELLS`); default `full`. */
  cells?: CellSet;
  /**
   * Instead of `cells`: these sizes of each panel named, `[cols, rows]`, on every screen chosen
   * (all when none), and no other panel. To check sizes found elsewhere (lib/designer/phoneFit.ts).
   */
  at?: Readonly<Record<string, readonly (readonly [number, number])[]>>;
  /** More screens by id, for `at` only (an upright phone with page tabs: 390 by 784; a page with a message line). */
  screens?: Readonly<Record<string, FitScreen>>;
}

/**
 * The sizes of a panel alone, per screen:
 * - `full`: its usual (default) and its smallest size on every screen but an upright phone, its largest
 *   on a wide one, and the whole width of an upright phone;
 * - `every`: `full` and its usual and smallest size on an upright phone as well. A phone held upright
 *   draws a design's tall arrangement in 390 px, a column 15 px: a size in cells made for a
 *   1080 px screen is a third of that there (8 columns: 120 px). Not clean: what to do there is open;
 * - `lean`: the matrix before `full` (usual on wide, strip, tall and column, smallest on desk, those two
 *   extras), about half the tiles;
 * - `default`: its usual size only, on the screens of `full` (for the states of the game: N/A, no ship, old).
 */
export const CELLS = ['full', 'every', 'lean', 'default'] as const;
export type CellSet = (typeof CELLS)[number];

type Size = { default: readonly [number, number]; min: readonly [number, number]; max: readonly [number, number] };
type Cell = [frame: string, word: string, size: readonly [number, number]];

/** The panel sizes a grid gives (cockpit/grid.ts clampToRange: inside its range and the 24 by 12 page). */
export function panelCells(s: Size, set: CellSet): Cell[] {
  const g = (v: readonly [number, number]): [number, number] => [Math.max(1, Math.min(24, v[0])), Math.max(1, Math.min(12, v[1]))];
  const [def, min] = [g(s.default), g(s.min)];
  // Half its usual height, never under its smallest (a grid holds no panel under that).
  const fullWidth: Cell = ['phone-up', 'full width', g([Math.min(24, s.max[0]), Math.min(s.max[1], Math.max(2, s.min[1], Math.ceil(s.default[1] / 2)))])];
  // Its largest, at most 16 by 8 (two of them side by side), never under its smallest.
  const largest: Cell = ['wide', 'largest', g([Math.max(s.min[0], Math.min(16, s.max[0])), Math.max(s.min[1], Math.min(8, s.max[1]))])];
  if (set === 'lean') return [['wide', 'default', def], ['strip', 'default', def], ['desk', 'smallest', min], ['tall', 'default', def], ['column', 'default', def], fullWidth, largest];
  const both = (f: string): Cell[] => (set === 'default' || (min[0] === def[0] && min[1] === def[1]) ? [[f, 'default', def]] : [[f, 'default', def], [f, 'smallest', min]]);
  const out = Object.keys(FRAMES).filter((f) => set === 'every' || f !== 'phone-up').flatMap(both);
  return set === 'default' ? out : [...out, fullWidth, largest];
}

/**
 * A panel's tile on a screen as the page draws it (DesignPage, DesignViewer): 6 px around the page,
 * the page's 24 columns and 12 rows of `pageHeight` (a phone lying down scrolls), 8 px between
 * cells on a touch screen and 6 with a pointer; a one-page design, so no tabs.
 */
export function tilePx(fr: { w: number; h: number }, cw: number, ch: number, input: InputKind): { w: number; h: number; scale: number } {
  const gap = input === 'touch' ? 8 : 6;
  const tall = pageHeight(fr.w, fr.h);
  const span = (room: number, n: number, k: number) => Math.round(((room - (n - 1) * gap) / n) * k + (k - 1) * gap);
  return { w: span(fr.w - 12, 24, cw), h: span(tall - 12, 12, ch), scale: surfaceScale(fr.w - 12, tall - 12) };
}

export interface Tile {
  title: string;
  kind: 'panel' | 'design';
  id: string;
  page: number;
  look: string | null;
  w: number;
  h: number;
  scale: number;
  sample: SampleName;
  input: InputKind;
}
export interface SheetPlan {
  name: string;
  /** How much the real size is shrunk on the sheet. */
  zoom: number;
  /** What lies behind the tiles; dark when not given. */
  backdrop?: 'light';
  width: number;
  tiles: Tile[];
}

/** The screens: 5.4's five shapes at their usual size, and the hand-held ones. */
export const FRAMES: Readonly<Record<string, { w: number; h: number; input: InputKind }>> = {
  strip: { w: 2560, h: 720, input: 'touch' },
  wide: { w: 1920, h: 1080, input: 'pointer' },
  desk: { w: 1024, h: 768, input: 'touch' },
  tall: { w: 1080, h: 1920, input: 'pointer' },
  column: { w: 720, h: 2560, input: 'touch' },
  phone: { w: 844, h: 390, input: 'touch' },
  'phone-up': { w: 390, h: 844, input: 'touch' },
  'tablet-up': { w: 768, h: 1024, input: 'touch' },
};

/** Room the viewer's page tabs take above a page. */
export const TABS_PX = 60;

const SAMPLE_OF: Readonly<Record<FollowPage, SampleName>> = { foot: 'foot', ship: 'ship', ground: 'ground', quantum: 'quantum', mining: 'mining', salvage: 'salvage' };

const want = (list: string[], ...names: string[]) => list.includes('all') || names.some((n) => list.includes(n));

function unknown(list: string[], known: readonly string[], what: string): void {
  for (const x of list) if (x !== 'all' && !known.includes(x)) throw new Error(`no ${what} "${x}"`);
}

export function plan(job: Job): SheetPlan[] {
  const out: SheetPlan[] = [];
  const looks = job.looks.includes('all') ? [...BUILTIN_LOOK_IDS] : job.looks;
  const frames = (id: string) => !job.frames.length || job.frames.includes(id);
  unknown(looks, BUILTIN_LOOK_IDS, 'look');
  const screens = { ...(job.at ? job.screens : undefined), ...FRAMES };
  unknown(job.frames, Object.keys(screens), 'screen');
  unknown(job.panels, PANEL_GROUPS.flatMap((g) => [g.id, ...Object.keys(g.panels)]), 'panel or group');
  unknown(job.designs, BUILTIN_DESIGNS.flatMap((d) => [d.design.id, d.design.id.replace('builtin-design-', '')]), 'design');
  for (const g of PANEL_GROUPS) {
    for (const [id, p] of Object.entries(g.panels)) {
      if (!want(job.panels, g.id, id) || (job.at && !job.at[id]?.length)) continue;
      const own = SAMPLE_OF[p.needs?.context[0] ?? (g.id === 'foot' ? 'foot' : g.id === 'quantum' ? 'quantum' : g.id === 'mining' ? 'mining' : g.id === 'ground' ? 'ground' : 'ship')];
      const auto = g.id === 'quantum' || id.includes('jump') ? 'quantum' : g.id === 'mining' ? 'mining' : g.id === 'ground' ? 'ground' : g.id === 'combat' || /banner|ship-status/.test(id) ? 'ship' : own;
      const cells: Cell[] = job.at ? Object.keys(screens).flatMap((f) => job.at![id]!.map((c): Cell => [f, 'asked', c])) : panelCells(p.size, job.cells ?? 'full');
      for (const look of looks.length ? looks : ['hud']) {
        for (const s of job.samples) {
          const tiles: Tile[] = [];
          for (const [f, word, [cw, ch]] of cells) {
            if (!frames(f)) continue;
            const fr = screens[f]!;
            const input = job.input ?? fr.input;
            const { w, h, scale } = job.screens && Object.hasOwn(job.screens, f) && !Object.hasOwn(FRAMES, f) ? cellBox({ ...fr, input }, cw, ch) : tilePx(fr, cw, ch, input);
            const sample = (s === 'auto' ? auto : s) as SampleName;
            tiles.push({ title: `${f}, ${word} ${cw}x${ch}, ${sample}${looks.length > 1 ? `, ${look}` : ''}`, kind: 'panel', id, page: 0, look, w, h, scale, sample, input });
          }
          out.push({ name: `panel-${id.replace('builtin-', '')}-${s}${looks.length > 1 ? `-${look}` : ''}`, zoom: 0.7, width: 2400, tiles });
        }
      }
    }
  }
  for (const b of BUILTIN_DESIGNS) {
    const id = b.design.id;
    if (!want(job.designs, id, id.replace('builtin-design-', ''))) continue;
    b.design.pages.forEach((pg, page) => {
      for (const look of looks.length ? looks : [null]) {
        for (const s of job.samples) {
          const tiles: Tile[] = [];
          for (const [f, fr] of Object.entries(FRAMES)) {
            if (!frames(f)) continue;
            const sample = (s === 'auto' ? pageSample(b.sample, pg.id) : s) as SampleName;
            tiles.push({ title: `${f} ${fr.w}x${fr.h}${pageHeight(fr.w, fr.h - TABS_PX) > fr.h ? ' (scrolls)' : ''}, ${sample}`, kind: 'design', id, page, look, w: fr.w, h: pageHeight(fr.w, fr.h - (b.design.pages.length > 1 ? TABS_PX : 0)), scale: 1, sample, input: job.input ?? fr.input });
          }
          out.push({ name: `design-${id.replace('builtin-design-', '')}-${pg.id}-${s}${look ? `-${look}` : ''}`, zoom: 0.6, width: 2400, tiles });
        }
      }
    });
  }
  if (job.overview) for (const look of looks.length ? looks : [null]) out.push(...overview(job, frames, look));
  const drops = job.backdrops?.length ? job.backdrops : ['dark'];
  return out.flatMap((s) => drops.map((b): SheetPlan => (b === 'light' ? { ...s, name: `${s.name}-light`, backdrop: 'light' } : s)));
}

/** Every page of every chosen design on one screen, in the order of the ready-made list. */
function overview(job: Job, frames: (id: string) => boolean, look: string | null): SheetPlan[] {
  const out: SheetPlan[] = [];
  for (const [f, fr] of Object.entries(FRAMES)) {
    if (!frames(f)) continue;
    const tiles: Tile[] = BUILTIN_DESIGNS.filter((b) => want(job.designs, b.design.id, b.design.id.replace('builtin-design-', ''))).flatMap((b) =>
      b.design.pages.map((pg, page) => ({
        title: `${f}, ${b.design.name}${b.design.pages.length > 1 ? `: ${pg.name}` : ''}`, kind: 'design' as const, id: b.design.id, page, look, w: fr.w, h: pageHeight(fr.w, fr.h - (b.design.pages.length > 1 ? TABS_PX : 0)), scale: 1, sample: pageSample(b.sample, pg.id), input: job.input ?? fr.input,
      })),
    );
    // Four to a row on a lying screen, more of an upright one; never larger than life.
    const across = fr.w >= fr.h ? 4 : 8;
    if (tiles.length) out.push({ name: `overview-${f}${look ? `-${look}` : ''}`, zoom: Math.min(1, (3200 - 32 - 18 * across) / across / fr.w), width: 3200, tiles });
  }
  return out;
}

/** A page named after an activity shows it. */
function pageSample(fallback: FollowPage, page: string): SampleName {
  const by: Record<string, SampleName> = { foot: 'foot', ship: 'ship', flight: 'ship', combat: 'combat', quantum: 'quantum', ground: 'ground', mining: 'mining', salvage: 'salvage' };
  return by[page] ?? SAMPLE_OF[fallback];
}
