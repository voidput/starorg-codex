/** Every screen a display can show, in the order each list has them: yours, ready-made, then pack by pack. */
import { BUILTIN_DESIGNS } from './builtins/designs';
import type { Design } from './designs';
import { packGroups, type PackItem } from './packItems';

export interface ScreenGroup {
  key: string;
  label: string;
  screens: { id: string; name: string }[];
}

export function screenGroups(mine: readonly Pick<Design, 'id' | 'name'>[], packItems: readonly PackItem[]): ScreenGroup[] {
  return [
    { key: 'yours', label: 'Yours', screens: mine.map((d) => ({ id: d.id, name: d.name })) },
    { key: 'ready', label: 'Ready-made', screens: BUILTIN_DESIGNS.map((b) => ({ id: b.design.id, name: b.design.name })) },
    ...packGroups(packItems, 'screen').map((g) => ({
      key: `pack:${g.local ? 'l' : 'i'}:${g.pack}`,
      label: `Pack: ${g.name}`,
      // One that does not read cannot be shown; a ref twice in a pack is listed once.
      screens: [...new Map(g.items.filter((it) => it.screen).map((it) => [it.ref, { id: it.ref, name: it.name }])).values()],
    })),
  ].filter((g) => g.screens.length);
}
