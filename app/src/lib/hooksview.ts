/** Launch hooks card (Settings > Game): what each script's state means and which buttons to offer. Pure; tested in tests/hooksview.test.ts. */
import type { HookState, HooksStatus } from './contract/types.ts';
import type { StatusTone } from './format.ts';

/** A block from before version 0.3 (starorg_core::hooks::OLD_BLOCK): the backend only removes it. */
export const isOldBlock = (s: HookState): boolean => s.state === 'broken' && s.why.startsWith('written before version 0.3');

export function hookView(s: HookState): { tone: StatusTone; label: string; hint: string } {
  switch (s.state) {
    case 'absent':
      return { tone: 'muted', label: 'Not installed', hint: 'The script exists; our block is not in it.' };
    case 'current':
      return { tone: 'success', label: 'Installed', hint: 'Our block is in the script and up to date.' };
    case 'outdated':
      return { tone: 'warning', label: 'Outdated', hint: 'Our block is from an older version. Update it.' };
    case 'broken':
      // An old block may still run: not Broken.
      return isOldBlock(s) ? { tone: 'warning', label: 'Old block', hint: s.why } : { tone: 'destructive', label: 'Broken', hint: s.why };
    case 'missing':
      return { tone: 'muted', label: 'No script', hint: 'The LUG Helper has not made this script yet. Hooks are added to a script that exists.' };
  }
}

/** The buttons: `primary` is the Install/Update button (null when up to date, or when an old block must go first). */
export function hookActions(hs: HooksStatus | null): { installed: boolean; primary: 'install' | 'update' | null; removeFirst: boolean } {
  const scripts = hs?.scripts ?? [];
  // A broken block counts as installed: Remove is the way out.
  const installed = scripts.some((s) => ['current', 'outdated', 'broken'].includes(s.status.state));
  const removeFirst = scripts.some((s) => isOldBlock(s.status));
  const needsUpdate = !hs || scripts.some((s) => s.status.state !== 'current');
  const primary = removeFirst || !needsUpdate ? null : installed ? 'update' : 'install';
  return { installed, primary, removeFirst };
}

/** True when any script's state differs between the two reads (the backend wrote something). */
export function hooksChanged(before: HooksStatus | null, after: HooksStatus | null): boolean {
  if (!before || !after) return false;
  const key = (h: HooksStatus) => JSON.stringify(h.scripts.map((s) => [s.kind, s.status]));
  return key(before) !== key(after);
}

/** The error toast after install/remove failed: hooks_edit writes the scripts it can and returns an error for the rest. */
export function hooksFailure(changed: boolean, message: string, detail: string | null): { title: string; detail: string } {
  return {
    title: changed ? 'Launch hooks partly changed' : 'Launch hooks not changed',
    detail: [message, detail].filter((x) => x && x.trim()).join('\n'),
  };
}
