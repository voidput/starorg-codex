/**
 * The three steps of Overlays & screens (UI redesign, docs/plans/specs/ui-ux-redesign.md): make a
 * panel or a look, arrange panels on a screen or an overlay, show it somewhere. The strip above
 * those pages (components/shell/FlowStrip.svelte) reads the Designer's open tab from here and asks
 * for one through `ask`; `last` keeps the tab last open in each step. The step / tab map is plain
 * code in ./flow.ts.
 */
import { FIRST_TABS, type DesignerTab, type LastTabs } from '@/lib/designer/flow';

export { STEP_TABS, FIRST_TABS, stepOfTab, tabsOfStep, tabForStep, parseTab, startTab } from '@/lib/designer/flow';
export type { FlowStep, DesignerTab, TabStep, LastTabs } from '@/lib/designer/flow';

export const flow = $state<{ tab: DesignerTab; ask: DesignerTab | null; last: LastTabs; /** The live view of a draft is open: the strip gives it its place. */ live: boolean }>({ tab: 'panels', ask: null, last: { ...FIRST_TABS }, live: false });
