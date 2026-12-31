/**
 * "Starting up" in one line for Review: how the app starts, and what comes with the game
 * (tests/startupchain.test.ts).
 */
import type { AutoTrigger } from '../../lib/displayAutoOpen.ts';

export interface StartupChain {
  withPc: boolean;
  /** Null: the window shows. */
  minimized: 'tray' | 'taskbar' | null;
  /** The displays that open with the game; null: none do. */
  displays: {
    /** A set's name; null: what was opened last. */
    set: string | null;
    /** What shows where: "Pocket on screen 3". */
    lines: readonly string[];
    trigger: AutoTrigger;
    close: boolean;
  } | null;
  /** The screen of the overlay over the game ("the main screen"); null: it is off. */
  overlay: string | null;
}

export function startupChain(c: StartupChain): string {
  const start = [c.withPc ? 'Starts with your PC' : 'Starts when you open it', ...(c.minimized ? [`minimized to the ${c.minimized}`] : [])].join(', ');
  const out = [`${start}.`];
  const d = c.displays;
  if (d) {
    const when = d.trigger === 'start' ? 'As soon as the game starts' : 'When you are in the game on a server';
    const lines = d.lines.length ? ` (${d.lines.join(', ')})` : '';
    out.push(`${when}: ${d.set ?? 'what you opened last'} opens${lines}${d.close ? ' and closes with the game' : ''}.`);
  }
  if (c.overlay) out.push(`The overlay shows on ${c.overlay} while the game runs.`);
  return out.join(' ');
}
