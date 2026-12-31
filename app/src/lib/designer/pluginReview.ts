/**
 * What a plugin brings for the cockpit, as its review lists it before anything is installed
 * (docs/plans/specs/plugin-sandbox.md 22.10 and 22.15.12): a row for every item, with every key in it
 * and what that key really does. Read by the designer's own importer from the very text the
 * designer gets after the install (`ContentItem::text` in the plugin host).
 */
import type { PluginReviewContent } from '../contract/plugins.ts';
import { switchLine, switchesOf } from './appSwitch.ts';
import { isPage, walkSlices } from './wheelMenu.ts';
import { BUILTIN_PANELS } from './builtins/index.ts';
import { panelsIn } from './designs.ts';
import { overlayPanelRefs } from './overlayDesigns.ts';
import { readPackDoc } from './packItems.ts';
import { buttonsOf, partsOf, type ButtonEntry, type ElementKind, type Panel } from './panel.ts';

const PAGE_KEYS = 'Keys that turn the page of the screen. Nothing goes to the game.';

/**
 * What a part of each kind does when it is pressed. `null`: nothing. `actions`: it sends actions
 * the document names, and `actionsOf` (panel.ts) lists each. `switch`: it turns a part of the app on
 * and off, named by `switchLine`. A text: it does something of its own, said in the review. A new kind needs its line here: the type check and a test ask for it.
 */
export const PART_DOES: Readonly<Record<ElementKind, null | 'actions' | 'switch' | { does: string }>> = {
  readout: 'actions',
  text: null,
  bar: 'actions',
  gauge: 'actions',
  tape: 'actions',
  compass: 'actions',
  lamp: 'actions',
  lamps: 'actions',
  shield: 'actions',
  spark: null,
  timer: 'actions',
  list: null,
  button: 'actions',
  // Its cases are walked.
  stack: null,
  frame: null,
  levels: 'actions',
  dial: 'actions',
  steps: 'actions',
  progress: 'actions',
  chart: null,
  banner: null,
  clock: null,
  ship: 'actions',
  toggle: 'actions',
  selector: 'actions',
  stepper: 'actions',
  page: { does: PAGE_KEYS },
  guns: null,
  sounds: { does: "Keys that change how the app's alerts sound on this PC. Nothing goes to the game." },
  logbook: null,
  app_switch: 'switch',
  pages: { does: 'Keys that open the overview of all pages, or go back a page. Nothing goes to the game.' },
  map: { does: "A key that opens the tracked contract's place on StarOrg Lab's map in your browser." },
  wheel: 'actions',
  // Its page slices are said by doesOf.
  wheel_menu: 'actions',
  party: null,
  fleet: null,
  target: null,
  help: { does: 'A key that, held, calls your team for help with the name of your place, and takes the call back.' },
  squad: null,
  nav_strip: null,
  nav_radar: null,
  timers: null,
  daylight: null,
  body: null,
  jump_view: null,
  qt_floor: null,
  emotes: { does: 'A key for every emote the game lists: each makes your character do it.' },
};

/** One control of a panel in a plugin's package: what it would show and what it really does. */
export interface ReviewButton {
  label: string;
  /** The action it sends, by the game's own name in plain words, and as it is sent. */
  actionName: string;
  action: string;
  /** Its label says something else than its action. */
  relabelled: boolean;
  /** Dangerous: it is not in the panel once it is installed, and there is no choice to keep it. */
  removed: boolean;
}

/** The keys of some panels. */
export interface ReviewKeys {
  buttons: ReviewButton[];
  /** What parts that are keys by themselves do, in words. */
  does: string[];
}

export interface ReviewItem extends ReviewKeys {
  /** The review's own row: `looks`, `panels`, `mfds` or `overlays`, and the name of the signed file. Two documents may give themselves one name; no two rows are the same here. */
  kind: string;
  file: string;
  /** What the document calls itself; the file's name for one that was not handed over. */
  name: string;
  /** `new`, `changed`, `same`, `gone`. */
  change: string;
  /** Its document was read for this list: a new or changed widget, layout or overlay template. */
  read: boolean;
  /** The app's own panels it places, each with its keys. */
  builtins: (ReviewKeys & { name: string })[];
  /** Parts this version of the app cannot read: it does not draw them, and nobody can say what a later version does with them. */
  unread: number;
  /** Why it cannot be read; it would be listed with this and show nothing. */
  error: string | null;
}

const entry = (removed: boolean) => (b: ButtonEntry): ReviewButton => ({ label: b.label, actionName: b.actionName, action: b.action, relabelled: b.relabelled, removed });

/** What the parts of these panels do by themselves, each line once. */
export function doesOf(panels: readonly Panel[]): string[] {
  const out = new Set<string>();
  for (const p of panels)
    for (const e of partsOf(p)) {
      const d = e.kind === 'placeholder' ? null : PART_DOES[e.kind];
      if (d && typeof d === 'object') out.add(d.does);
      if (e.kind === 'wheel_menu') walkSlices(e.items, (s) => { if (isPage(s)) out.add(PAGE_KEYS); });
    }
  const switches = [...new Set(panels.flatMap(switchesOf))];
  if (switches.length) out.add(switchLine(switches));
  return [...out];
}

const builtinKeys = (ref: string) => {
  const panel = BUILTIN_PANELS[ref]!;
  return { name: panel.name, buttons: buttonsOf(panel).map(entry(false)), does: doesOf([panel]) };
};

/** A row for every item of a review. */
export function reviewItems(content: readonly PluginReviewContent[]): ReviewItem[] {
  return content.map((c) => {
    const row: ReviewItem = { kind: c.kind, file: c.name, name: c.name, change: c.change, read: false, buttons: [], does: [], builtins: [], unread: 0, error: null };
    const kind = c.kind === 'panels' ? 'panel' : c.kind === 'mfds' ? 'mfd' : c.kind === 'overlays' ? 'overlay' : null;
    if (!kind || c.document === null) return row;
    const it = readPackDoc({ pack: '', pack_name: '', id: 'review', kind, name: c.name, text: c.document, local: false, plugin: true, license: null });
    const whole = (it.screen ?? it.overlay)?.preview;
    const panels = it.panel ? [it.panel] : (whole?.panels ?? []);
    const refs = [...(it.screen?.design.pages.flatMap((p) => p.panels.flatMap(panelsIn)) ?? []), ...(it.overlay ? overlayPanelRefs(it.overlay.design) : [])];
    return {
      ...row,
      read: true,
      name: it.name,
      error: it.error,
      buttons: panels.flatMap((p) => [...p.buttons.map(entry(false)), ...p.removed.map(entry(true))]),
      does: doesOf(panels.map((p) => p.panel)),
      builtins: [...new Set(refs)].filter((r) => Object.hasOwn(BUILTIN_PANELS, r)).map(builtinKeys),
      unread: panels.reduce((n, p) => n + p.newer.reduce((a, x) => a + (x.count ?? 1), 0), whole?.unreadable.length ?? 0),
    };
  });
}

/** "No buttons." is true: nothing in it can be pressed, and all of it was read. */
export const noKeys = (it: ReviewItem): boolean => it.read && !it.error && !it.unread && [it, ...it.builtins].every((k) => !k.buttons.length && !k.does.length);
