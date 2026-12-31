/**
 * Global keys in the browser mock: `&hotkeys=<scene>` starts in one of the Rust samples' states
 * (`hotkeys_scenes`); without it they are off, asked of the system directly.
 */
import type { HotkeyAction, HotkeyCommandMap, HotkeysStatus } from './hotkeys';

type Handlers = { [K in keyof HotkeyCommandMap]: (a: HotkeyCommandMap[K][0]) => HotkeysStatus };

export function createHotkeysMock(scenes: Record<string, HotkeysStatus> | undefined, scene: string | null) {
  const first = scenes?.[scene ?? 'off'] ?? scenes?.off;
  let s: HotkeysStatus = first ? structuredClone(first) : { enabled: false, route: null, state: 'off', error: null, can_configure: false, rows: [] };
  const listeners = new Set<(s: HotkeysStatus) => void>();
  const runs = new Set<(a: HotkeyAction) => void>();
  const handlers: Handlers = {
    hotkeys_status: () => structuredClone(s),
    hotkeys_set: ({ req }) => {
      const enabled = req.enabled ?? s.enabled;
      const rows = s.rows.map((r) => {
        const k = req.keys?.[r.action];
        const key = k === undefined ? r.key : k === null ? r.default : k || null;
        return { ...r, key, error: null, shown: enabled && s.route === 'portal' ? key : null };
      });
      s = { ...s, enabled, state: enabled ? 'on' : 'off', error: null, can_configure: enabled && s.route === 'portal', rows };
      for (const l of listeners) l(structuredClone(s));
      return structuredClone(s);
    },
    hotkeys_configure: () => structuredClone(s),
  };
  return {
    handlers,
    onChange: (cb: (s: HotkeysStatus) => void) => (listeners.add(cb), () => void listeners.delete(cb)),
    onRun: (cb: (a: HotkeyAction) => void) => (runs.add(cb), () => void runs.delete(cb)),
  };
}
