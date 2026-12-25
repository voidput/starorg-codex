/**
 * The ready-made screen designs (docs/plans/specs/v2-panel-designer.md, "Adding built-ins"): one
 * file per design under ./designs, found through ./designs.gen.ts (`node scripts/gen-builtins.ts`).
 * Read-only: Cockpit view opens one as it is, Duplicate makes the player's own copy.
 */
import type { Design } from '../designs.ts';
import type { BuiltinDesign } from './_designs.ts';
import { DESIGN_FILES } from './designs.gen.ts';

export const BUILTIN_DESIGNS: readonly BuiltinDesign[] = [...DESIGN_FILES].sort((a, b) => a.order - b.order);

export function builtinDesignOf(id: string | null | undefined): Design | null {
  return BUILTIN_DESIGNS.find((b) => b.design.id === id)?.design ?? null;
}
