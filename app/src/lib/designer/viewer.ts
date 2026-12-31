/**
 * What the designer's previews and the Cockpit viewer draw (docs/plans/specs/v2-panel-designer.md
 * 5.1 sample data, 5.4 screens): panel and look references resolved, the sample values, the
 * design a window shows and the input kind of its screen. Pure; node tests
 * (tests/designerviewer.test.ts).
 *
 * - A panel ref is a built-in id (`builtin-...`), a user panel id or a content pack item's id (the
 *   caller passes the user's with the packs', packItems.ts); a look ref a user look id or
 *   a built-in look id (a user id is never a built-in's: ids are made with a prefix).
 * - Sample data is the browser mock's synthetic values (lib/contract/mock-signals.ts): no game
 *   data and no player data, identity signals never in it. A context picks what the player does.
 * - The design a window shows and its input kind are kept per window in localStorage, never in a
 *   design (a shared design carries no assumption about the other person's screen).
 */
import type { TelemetrySignals } from '../contract/telemetry.ts';
import { mockSignals, type MockSignalStep } from '../contract/mock-signals.ts';
import { samplePcValues } from './pcValues.ts';
import { sampleServerValues } from './serverValues.ts';
import { samplePluginValues } from './pluginValues.ts';
import { builtinDesignOf } from './builtins/designs.ts';
import { BUILTIN_PANELS } from './builtins/index.ts';
import type { Design } from './designs.ts';
import { BUILTIN_LOOKS, isBuiltinLookId, type Look } from './look.ts';
import type { Panel } from './panel.ts';
import { inInstrument } from './instrumentStyle.ts';
import { readSignal } from './values.ts';
import { lookMakerOf, type LookMakerId } from './makers.ts';
import type { DisplaySlot } from '../display.ts';
import { INPUT_KINDS, inputKindOf, type InputKind } from './shapes.ts';

export function panelFor(ref: string, user: Readonly<Record<string, { panel: Panel }>>): Panel | null {
  if (Object.hasOwn(user, ref)) return user[ref]!.panel;
  if (Object.hasOwn(BUILTIN_PANELS, ref)) return BUILTIN_PANELS[ref]!;
  return null;
}

export function lookFor(ref: string | undefined, user: Readonly<Record<string, Look>>): Look {
  if (ref && Object.hasOwn(user, ref)) return user[ref]!;
  if (ref && isBuiltinLookId(ref)) return BUILTIN_LOOKS[ref];
  return BUILTIN_LOOKS.hud;
}

/** The maker of the ship seen; `other`: a ship whose maker has no style. */
export type MakerSeen = LookMakerId | 'other';

/** The built-in look of a ship maker, when there is one (`maker-<id>`, ./makers.ts). */
export function makerLook(seen: MakerSeen | null): Look | null {
  const id = `maker-${seen}`;
  return seen && isBuiltinLookId(id) ? BUILTIN_LOOKS[id]! : null;
}

/** A theme choice that is no look's id: the colours of the ship being flown. */
export const THEME_MAKER = 'maker';

/** A theme choice that can be drawn: `maker` or a look that is there; null for none and for a look that is gone. */
export const themeThere = (theme: string | null, user: Readonly<Record<string, Look>>): string | null =>
  theme && (theme === THEME_MAKER || Object.hasOwn(user, theme) || isBuiltinLookId(theme)) ? theme : null;

/**
 * The look a page is drawn in. In this order:
 * 1. `theme`, picked by the player for the place the cockpit shows in: a look for every page, or
 *    `maker`, the look of the ship being flown. It beats what the design says.
 * 2. The page's own look.
 * 3. On a design that follows the ship's maker, the look of the ship being flown.
 * 4. The design's look.
 * A step with nothing to give (no theme picked, a look that is gone, no ship or one whose maker has
 * no look) leaves it to the next.
 */
function themeLook(d: Design, pageIndex: number, user: Readonly<Record<string, Look>>, maker: MakerSeen | null = null, theme: string | null = null): Look {
  const picked = themeThere(theme, user);
  if (picked && picked !== THEME_MAKER) return lookFor(picked, user);
  if (picked) {
    const flown = makerLook(maker);
    if (flown) return flown;
  }
  const own = d.pages[pageIndex]?.look;
  return own ? lookFor(own, user) : ((d.hints.follow_maker ? makerLook(maker) : null) ?? lookFor(d.hints.look, user));
}

/** The look of a page (`themeLook`'s order), with the design's own instruments over it when it has any. */
export const pageLook = (d: Design, pageIndex: number, user: Readonly<Record<string, Look>>, maker: MakerSeen | null = null, theme: string | null = null): Look =>
  inInstrument(themeLook(d, pageIndex, user, maker, theme), d.hints.instrument);

/** A design with the theme it is shown in as its own, for a copy: no page keeps another look. A theme that is gone shows nothing (`pageLook`), so it changes nothing. */
export function inTheme(d: Design, theme: string | null, user: Readonly<Record<string, Look>>): Design {
  if (!themeThere(theme, user)) return d;
  const { follow_maker: _, ...hints } = d.hints;
  const pages = d.pages.map(({ look: _own, ...p }) => p);
  return { ...d, hints: theme === THEME_MAKER ? { ...hints, follow_maker: true } : { ...hints, look: theme! }, pages };
}

/** A theme choice as it is kept: a look's id or `maker`; null for none. A look that is gone is found out where it is drawn. */
export const parseTheme = (v: unknown): string | null => (typeof v === 'string' && v.length > 0 && v.length <= 200 ? v : null);

/**
 * The maker a screen follows after one more reading: the ship's while in one; on foot or between
 * seats the last one stays, so the colours do not flash; with the stream gone it is forgotten.
 */
export function nextMaker(kept: MakerSeen | null, sig: TelemetrySignals | null): MakerSeen | null {
  const link = readSignal(sig, 'game.link');
  if (link.t !== 'state' || link.key === 'off' || link.key === 'ended') return null;
  const cls = readSignal(sig, 'ship.class');
  return (cls.t === 'text' ? lookMakerOf(cls.v) : null) ?? kept;
}

export const SAMPLE_CONTEXTS: readonly MockSignalStep[] = ['ship', 'foot', 'ground', 'quantum', 'mining', 'salvage'];
export const CONTEXT_LABEL: Readonly<Record<MockSignalStep, string>> = { ship: 'In a ship', foot: 'On foot', ground: 'Ground vehicle', quantum: 'Quantum travel', mining: 'Mining', salvage: 'Salvage' };

/** Sample values at `t` seconds for a context (synthetic, moving on slow waves). */
export function sampleValues(step: MockSignalStep, t: number, now = 1_767_000_000_000): TelemetrySignals {
  const s = mockSignals({ streaming: true, replay: false, t, step, lights: true, gear: step === 'ground', shields: true, now, seq: Math.floor(t * 5), position: true });
  s.pc_values = samplePcValues();
  s.server_values = sampleServerValues();
  // Read when drawn: what the plugins declare may come in after the sample was made.
  return Object.defineProperty(s, 'plugin_values', { enumerable: true, get: samplePluginValues });
}

/** The moment the ready-made previews and the contact sheets draw: mid-flight and mid-jump, nothing low. */
export const PREVIEW_T = 19;

/** The maker a preview in the ship maker's colours stands in for: the sample ship has none of the real ones. */
export const SAMPLE_MAKER: MakerSeen = 'drake';

/** A display's name in the keys below: the first keeps `display`, from when there was one. */
export const viewWin = (slot: DisplaySlot): string => (slot === 1 ? 'display' : `display-${slot}`);
/** localStorage keys, per window (`main`, `display`, `display-2` and so on: `viewWin`). */
export const VIEW_DESIGN_KEY = (win: string) => `starorg.cockpit.${win}.design`;
/** "<pack>: <screen>" of a pack's screen chosen for the window: what is missing once the pack is gone. */
export const VIEW_NAME_KEY = (win: string) => `starorg.cockpit.${win}.design.name`;
/** '1' once a screen was picked for that window (before 2.2 also for a display's own pages, which stored no design). */
export const VIEW_CHOSEN_KEY = (win: string) => `starorg.cockpit.${win}.chosen`;
/** The theme picked for that window (`pageLook`); absent: each cockpit's own look. Beside the screen, never in a design. */
export const VIEW_THEME_KEY = (win: string) => `starorg.cockpit.${win}.theme`;
/**
 * '0': the parts for place, destination and climb height are hidden on that window ("Hidden on this
 * window"); absent or '1': shown. Per window, never in a design, a set or a pack. The main window has
 * one for both its cockpits (`main` and `live`).
 */
export const VIEW_PLACES_KEY = (win: string) => `starorg.cockpit.${win === 'live' ? 'main' : win}.places`;
/** Whether a kept `VIEW_PLACES_KEY` shows them; nothing kept (or no storage): shown. */
export const placesShown = (kept: string | null): boolean => kept !== '0';
/** The theme picked above the gallery on Cockpits, which what is opened there starts with. */
export const GALLERY_THEME_KEY = 'starorg.cockpit.gallery.theme';
export const VIEW_INPUT_KEY = (win: string) => `starorg.cockpit.${win}.input`;
/** The page shown, per window and per design (a design switch never lands on another design's page). */
export const VIEW_PAGE_KEY = (win: string, design: string) => `starorg.cockpit.${win}.page.${design}`;

/** The design to show: the saved one if it still exists (yours, or a ready-made one), else your first; null with none. */
export function pickDesign(designs: readonly Design[], saved: string | null): Design | null {
  return designs.find((d) => d.id === saved) ?? builtinDesignOf(saved) ?? designs[0] ?? null;
}

/** A screen's input kind: set by hand for this window (`saved`), else found by itself. */
export function screenInput(saved: string | null, coarsePointer: boolean): InputKind {
  return inputKindOf({ coarsePointer, overlay: false, chosen: saved });
}

export const parseInputChoice = (v: string | null): InputKind | null => ((INPUT_KINDS as readonly (string | null)[]).includes(v) ? (v as InputKind) : null);

/** The page `step` away, clamped to the ends. */
export function stepPage(i: number, step: number, n: number): number {
  if (n <= 0) return 0;
  return Math.max(0, Math.min(n - 1, i + Math.trunc(step)));
}

/** A swipe (pointer moved `dx` px across `width` in `ms`): a page step, or 0. */
export function swipeStep(dx: number, dy: number, width: number, ms: number): number {
  if (!(width > 0) || Math.abs(dx) < Math.abs(dy) * 1.5) return 0;
  const far = Math.abs(dx) > Math.max(48, width * 0.2);
  const quick = Math.abs(dx) > 32 && ms < 300;
  return far || quick ? (dx < 0 ? 1 : -1) : 0;
}
