/**
 * The words of the global keys and the key the player presses to choose one
 * (app/src-tauri/src/hotkeys/combo.rs has the same names and rules and the last word).
 */
import type { HotkeyAction, HotkeysStatus } from '@/lib/contract/hotkeys';

export const HOTKEY_LABELS: Record<HotkeyAction, { label: string; hint: string }> = {
  'overlay-toggle': { label: 'Show or hide the overlay', hint: 'While the game runs and the game overlay is on. It never turns the overlay on.' },
  'overlay-build': { label: 'Build on screen', hint: 'Opens the chosen overlay for editing over the game. Press it again to stop; what you changed is kept.' },
  'overlay-editor': { label: 'Open the overlay editor', hint: 'Brings this window to the front with the chosen overlay open.' },
};

/** The page's `code`: a key without a character of its own. */
const NAMED: Record<string, string> = {
  Space: 'Space', Insert: 'Insert', Delete: 'Delete', Home: 'Home', End: 'End', PageUp: 'PageUp', PageDown: 'PageDown',
  ArrowUp: 'Up', ArrowDown: 'Down', ArrowLeft: 'Left', ArrowRight: 'Right', Pause: 'Pause', ScrollLock: 'ScrollLock',
  Minus: 'Minus', Equal: 'Equal', Comma: 'Comma', Period: 'Period', Slash: 'Slash',
};
const MODIFIERS = new Set(['Control', 'Alt', 'AltGraph', 'Shift', 'Meta', 'OS', 'Super', 'Hyper']);

export interface PressedKey {
  key: string;
  code: string;
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
  metaKey: boolean;
}

/** What a press chooses: a key, none yet (a modifier alone), or why not. */
export type Pressed = { kind: 'key'; key: string } | { kind: 'wait' } | { kind: 'bad'; why: string };

function keyName(e: PressedKey): string | null {
  // The letter on the key in the player's layout; with Alt some layouts give another character.
  if (/^[a-z]$/i.test(e.key)) return e.key.toUpperCase();
  const letter = /^Key([A-Z])$/.exec(e.code) ?? /^Digit([0-9])$/.exec(e.code);
  if (letter) return letter[1];
  if (/^F([1-9]|1[0-9]|2[0-4])$/.test(e.code)) return e.code;
  return NAMED[e.code] ?? null;
}

export function pressedKey(e: PressedKey): Pressed {
  if (MODIFIERS.has(e.key)) return { kind: 'wait' };
  const name = keyName(e);
  if (!name) return { kind: 'bad', why: 'The app cannot use this key.' };
  const spare = /^F(1[3-9]|2[0-4])$/.test(name) || name === 'Pause' || name === 'ScrollLock';
  if (!e.ctrlKey && !e.altKey && !e.metaKey && !spare) return { kind: 'bad', why: 'Hold Ctrl, Alt or Super with it: alone the key belongs to the game.' };
  const mods = [e.ctrlKey && 'Ctrl', e.altKey && 'Alt', e.shiftKey && 'Shift', e.metaKey && 'Super'].filter(Boolean);
  return { kind: 'key', key: [...mods, name].join('+') };
}

/** The badge beside the switch. */
export function hotkeysLine(s: HotkeysStatus): { tone: 'success' | 'warning' | 'muted'; label: string } {
  if (s.state === 'failed') return { tone: 'warning', label: 'Not working' };
  if (!s.enabled) return { tone: 'muted', label: 'Off' };
  if (s.state === 'starting') return { tone: 'muted', label: s.route === 'portal' ? 'Waiting for your desktop' : 'Starting' };
  return s.rows.some((r) => r.error) ? { tone: 'warning', label: 'One key is taken' } : { tone: 'success', label: 'On' };
}
