/**
 * The step / tab map of the Designer (UI redesign, docs/plans/specs/ui-ux-redesign.md), plain so the
 * node tests can load it (tests/designerflow.test.ts). The steps strip is the first level, the tab
 * row under it the second: it shows only the tabs of the open step. Show has no Designer tabs: it
 * opens the Cockpits page.
 */
export type FlowStep = 'make' | 'arrange' | 'show';
export type DesignerTab = 'panels' | 'looks' | 'screens' | 'overlays' | 'notifications';
/** The steps that have Designer tabs. */
export type TabStep = Exclude<FlowStep, 'show'>;

/** The tabs of each step, in the order the tab row shows them. The first one opens by default. */
export const STEP_TABS: Record<TabStep, readonly DesignerTab[]> = {
  make: ['panels', 'looks', 'notifications'],
  arrange: ['screens', 'overlays'],
};

/** The tab last open in each step: what a step opens when it is picked again. */
export type LastTabs = Record<TabStep, DesignerTab>;
export const FIRST_TABS: LastTabs = { make: 'panels', arrange: 'screens' };

/** The step a Designer tab belongs to. */
export const stepOfTab = (t: DesignerTab): TabStep => (STEP_TABS.arrange.includes(t) ? 'arrange' : 'make');

/** The tabs the tab row shows while `t` is open: the tabs of its step. */
export const tabsOfStep = (s: TabStep): readonly DesignerTab[] => STEP_TABS[s];

/** The tab a step opens: the one last open in it, else its first. */
export function tabForStep(s: TabStep, last: Partial<LastTabs> = {}): DesignerTab {
  const t = last[s];
  return t && STEP_TABS[s].includes(t) ? t : FIRST_TABS[s];
}

/** A `?dtab=` value as a tab, or null for none or an unknown one. */
export function parseTab(v: string | null | undefined): DesignerTab | null {
  return v === 'panels' || v === 'looks' || v === 'screens' || v === 'overlays' || v === 'notifications' ? v : null;
}

/**
 * The tab the Designer opens on, first match wins: the steps strip asked for one on the way here;
 * `designer.editNext` (Screens > Edit) names a design, in Overlays when it is a new overlay slot, else
 * in Screens; the `?dtab=` deep link; Panels.
 */
export function startTab(o: { ask?: DesignerTab | null; editNext?: string | null; newOverlay?: boolean; dtab?: string | null }): DesignerTab {
  if (o.ask) return o.ask;
  if (o.editNext) return o.newOverlay ? 'overlays' : 'screens';
  return parseTab(o.dtab) ?? 'panels';
}
