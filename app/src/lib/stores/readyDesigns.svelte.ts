/**
 * The ready-made cockpits that lists offer. One that is nothing but team parts is left out while the
 * relay plugin is not installed; where it is chosen already it stays (`keep`).
 */
import { BUILTIN_DESIGNS } from '@/lib/designer/builtins/designs';
import { offeredDesigns } from '@/lib/designer/partConditions';
import { panelFor } from '@/lib/designer/viewer';
import { partNeeds } from './partNeeds.svelte';

export const readyDesigns = (keep?: string | null) => offeredDesigns(BUILTIN_DESIGNS, (r) => panelFor(r, {}), partNeeds.met, keep);
