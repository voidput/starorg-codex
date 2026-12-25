/**
 * The built-in panels (docs/plans/specs/v2-panel-designer.md 4 and "Adding built-ins"): one file
 * per group under ./panels, found through ./panels.gen.ts, which `node scripts/gen-builtins.ts`
 * writes from the folder: this file is not edited to add one. Read-only; Duplicate makes an
 * editable copy. tests/designerbuiltins.test.ts checks every one.
 */
import type { Panel } from '../panel.ts';
import type { PanelGroup } from './_panels.ts';
import { PANEL_FILES } from './panels.gen.ts';

/** The groups in the order the lists show them, those with a panel. */
export const PANEL_GROUPS: readonly PanelGroup[] = [...PANEL_FILES].sort((a, b) => a.order - b.order).filter((g) => Object.keys(g.panels).length > 0);

/** Id to panel, group by group. */
export const BUILTIN_PANELS: Readonly<Record<string, Panel>> = Object.assign({}, ...PANEL_GROUPS.map((g) => g.panels));
