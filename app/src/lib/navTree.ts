/**
 * A tree of links as disclosure navigation (the Settings rail and the main sidebar): the shown
 * nodes top to bottom, each with its parent, and what a key does. Pure; the components keep the
 * open branches and move the focus.
 */
export interface TreeItem {
  key: string;
  /** The node it sits under; null at the top. */
  parent: string | null;
  /** It has children, shown or not. */
  kids: boolean;
}

export type TreeStep = { focus: string } | { expand: string } | { collapse: string };

/**
 * A key on the node `cur`: Up and Down move over the shown nodes, wrapping; Home and End to the
 * first and last; Right opens a closed branch, or moves into an open one; Left closes an open
 * branch, or moves to the parent. Null for any other key, and where a key does nothing.
 */
export function stepTree(shown: readonly TreeItem[], cur: string, key: string): TreeStep | null {
  const n = shown.length;
  const i = shown.findIndex((x) => x.key === cur);
  if (!n || i < 0) return null;
  const item = shown[i]!;
  const next = shown[i + 1];
  const open = item.kids && next?.parent === item.key;
  switch (key) {
    case 'ArrowDown':
      return { focus: shown[(i + 1) % n]!.key };
    case 'ArrowUp':
      return { focus: shown[(i - 1 + n) % n]!.key };
    case 'Home':
      return { focus: shown[0]!.key };
    case 'End':
      return { focus: shown[n - 1]!.key };
    case 'ArrowRight':
      return !item.kids ? null : open ? { focus: next!.key } : { expand: item.key };
    case 'ArrowLeft':
      if (open) return { collapse: item.key };
      return item.parent !== null && shown.some((x) => x.key === item.parent) ? { focus: item.parent } : null;
    default:
      return null;
  }
}
