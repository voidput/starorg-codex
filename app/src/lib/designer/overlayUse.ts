/**
 * Overlay designs on the app's side (docs/plans/specs/overlay-designer.md): what the previews show
 * of them, saving one with its own copies of a content pack's panels and looks (the overlay server
 * reads only the player's own items and the built-in ones), and which designs use an item. Pure;
 * node tests (tests/overlayuse.test.ts).
 */
import { inInstrument } from './instrumentStyle.ts';
import type { TelemetrySignals } from '../contract/telemetry.ts';
import type { MockSignalStep } from '../contract/mock-signals.ts';
import type { Card } from '../overlay/cards.ts';
import { BUILTIN_PANELS } from './builtins/index.ts';
import { copyName, freshId, isCopyName, sameJson } from './editor.ts';
import { lookIdsInUse, panelIdsInUse, putLook, putPanel, type LayoutsParts, type LoadedLayouts } from './layouts.ts';
import { isBuiltinLookId, type Look } from './look.ts';
import { overlayLookRefs, overlayPanelRefs, playsSound, renameRefs, type OverlayDesign, type OverlayPage } from './overlayDesigns.ts';
import { wantedPage } from './pageLogic.ts';
import { hasTeamPart, type Panel } from './panel.ts';
import { evalRule, type RuleValues } from './rules.ts';
import { toRuleValues } from './values.ts';
import { lookFor, makerLook, sampleValues, type MakerSeen } from './viewer.ts';

/** Made-up values for a moment of play, with these alerts on. */
export function overlaySample(step: MockSignalStep, t: number, alerts: readonly string[] = []): TelemetrySignals {
  // No plugin's values and no place: an overlay is not sent any. The server stays, as the team and
  // Navigation parts do: over the game it shows, and this may be a design for there.
  const { plugin_values: _own, pc_values: _here, ...s } = sampleValues(step, t);
  const values = { ...s.values };
  for (const id of alerts) if (Object.hasOwn(values, id)) values[id] = { active: true, value: null } as (typeof values)[string];
  return { ...s, values };
}

/** Made-up alert cards for a preview. */
export const SAMPLE_CARDS: readonly Card[] = [
  { seq: 2, rule: 'missile_incoming', severity: 'critical', title: 'Missile incoming', ttl_ms: 6000, count: 1, until: Infinity, shownAt: 0 },
  { seq: 1, rule: 'shields_low', severity: 'warn', title: 'Shields low', ttl_ms: 6000, count: 2, until: Infinity, shownAt: 0 },
];

/** The page the design's logic shows for these values (its index); the first without logic. */
export function pageNow(d: OverlayDesign, values: RuleValues): number {
  if (!d.logic?.on) return 0;
  const want = wantedPage(d.logic, values, d.pages.map((p) => p.id));
  return Math.max(0, d.pages.findIndex((p) => p.id === want));
}

/** Whether a part shows for these values. The app itself decides it for the stream; this is for previews. */
export const partShows = (p: OverlayPage['parts'][number], values: RuleValues): boolean => !p.show || evalRule(p.show, values);

export const sampleRules = (s: TelemetrySignals | null): RuleValues => toRuleValues(s);

/** The look a page is drawn in: its own, the maker's where the design follows it, the design's. */
export function overlayLook(d: OverlayDesign, pi: number, looks: Readonly<Record<string, Look>>, maker: MakerSeen | null = null): Look {
  const own = d.pages[pi]?.look;
  return inInstrument(own ? lookFor(own, looks) : ((d.follow_maker ? makerLook(maker) : null) ?? lookFor(d.look, looks)), d.instrument);
}

/** What another one offers to copy: the panels and looks that are not the player's (content packs'), by id. */
export interface Borrowed {
  panels: Readonly<Record<string, { panel: Panel }>>;
  looks: Readonly<Record<string, Look>>;
}

/** The unchanged copy of `it` among the player's own, by id. */
function copyOf<T extends { name: string }>(it: T, own: Readonly<Record<string, T>>): string | null {
  return Object.keys(own).find((id) => isCopyName(own[id]!.name, it.name) && sameJson({ ...own[id]!, name: it.name }, it)) ?? null;
}

/**
 * The design as it is saved: a panel or look of a content pack it names is copied into the player's
 * own, and the design names the copy. A copy an earlier save made and nobody changed since is used
 * again. `copied`: the names of the new ones.
 */
export function withOwnItems(l: LoadedLayouts, parts: LayoutsParts, d: OverlayDesign, from: Borrowed): { parts: LayoutsParts; design: OverlayDesign; copied: string[] } {
  let next = parts;
  const copied: string[] = [];
  const panels = new Map<string, string>();
  const looks = new Map<string, string>();
  const panelIds = [...panelIdsInUse(l), ...Object.keys(parts.panels)];
  const lookIds = [...lookIdsInUse(l), ...Object.keys(parts.looks)];
  for (const ref of overlayPanelRefs(d)) {
    if (Object.hasOwn(next.panels, ref) || Object.hasOwn(BUILTIN_PANELS, ref) || !Object.hasOwn(from.panels, ref)) continue;
    const p = structuredClone(from.panels[ref]!.panel) as Panel;
    const made = copyOf(p, Object.fromEntries(Object.entries(next.panels).map(([k, x]) => [k, x.panel])));
    if (made) {
      panels.set(ref, made);
      continue;
    }
    const id = freshId('panel', panelIds);
    panelIds.push(id);
    next = putPanel(next, id, { ...p, name: copyName(p.name, Object.values(next.panels).map((x) => x.panel.name)) });
    panels.set(ref, id);
    copied.push(p.name);
  }
  for (const ref of overlayLookRefs(d)) {
    if (Object.hasOwn(next.looks, ref) || isBuiltinLookId(ref) || !Object.hasOwn(from.looks, ref)) continue;
    const k = structuredClone(from.looks[ref]!) as Look;
    const made = copyOf(k, next.looks);
    if (made) {
      looks.set(ref, made);
      continue;
    }
    const id = freshId('look', lookIds);
    lookIds.push(id);
    next = putLook(next, id, { ...k, name: copyName(k.name, Object.values(next.looks).map((x) => x.name)) });
    looks.set(ref, id);
    copied.push(k.name);
  }
  return { parts: next, design: panels.size || looks.size ? renameRefs(d, panels, looks) : d, copied };
}

/** Said where a design goes to a stream: its team parts draw nothing there (overlay_design.rs has no Teammates switch). */
export const TEAM_OFF_STREAM = 'Its team parts show nothing on a stream, only over the game. To show your team on a stream, use the panel as an overlay of its own, with Show teammates on.';
/** A team part is on one of the design's pages. */
export const hasTeamParts = (d: OverlayDesign, panelOf: (ref: string) => Panel | null): boolean => overlayPanelRefs(d).some((r) => hasTeamPart(panelOf(r)));

/** Overlay designs that use a panel or a look, but for `except`. */
export function overlaysUsing(designs: readonly OverlayDesign[], kind: 'panel' | 'look', id: string, except: string | null = null): OverlayDesign[] {
  return designs.filter((d) => d.id !== except && (kind === 'panel' ? overlayPanelRefs(d) : overlayLookRefs(d)).includes(id));
}

/** Who else plays alert sounds on stream already: other overlay designs, and preset overlays with sound on. */
export function otherSounds(slot: string | null, designs: readonly OverlayDesign[], views: readonly { name: string; sound: { play: boolean }; widgets: { alerts: boolean } }[]): string[] {
  return [...designs.filter((d) => d.id !== slot && playsSound(d)).map((d) => d.name), ...views.filter((v) => v.sound.play && v.widgets.alerts).map((v) => v.name)];
}
