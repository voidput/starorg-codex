/**
 * The game overlay's page in words (docs/plans/specs/game-overlay.md, Status texts), apart so node
 * can test it: why nothing shows and what the player does about it, and the monitor list.
 */
import type { GameOverlayPrefs, GameOverlayStatus } from './contract/gameOverlay';
import type { StatusTone } from './format';
import { monitorLabel, monitorPixels, type MonitorInfo } from './display.ts';

/** What the button beside the line does. */
export type StatusStep = 'retry' | 'check' | 'show';

export interface StatusLine {
  tone: StatusTone;
  label: string;
  text: string;
  step?: StatusStep;
}

const LIBRARY = 'Install gtk-layer-shell (Arch, Fedora) or libgtk-layer-shell0 (Debian, Ubuntu), then check again.';
const OR_RULE = ' Or let KWin keep the window on top, below.';

export function gameOverlayLine(s: GameOverlayStatus, names: { design: string | null; monitor: string | null }): StatusLine {
  const kde = s.route === 'kwin-rule';
  const where = `${names.design ?? 'Your overlay'}${names.monitor ? ` on ${names.monitor}` : ''}`;
  if (s.state === 'preview' && !s.reason) return { tone: 'info', label: 'Preview', text: `${names.design ?? 'Your overlay'} with made-up values${s.preview_left_s === null ? '' : `, ${s.preview_left_s} s left`}.` };
  switch (s.reason) {
    case null:
      return { tone: 'success', label: 'Showing', text: `${where}.` };
    case 'off':
      return { tone: 'muted', label: 'Off', text: 'Nothing is put over the game.' };
    case 'telemetry-off':
      return { tone: 'warning', label: 'Waiting', text: 'Live telemetry is off. Turn it on first.' };
    case 'no-design':
      return { tone: 'warning', label: 'No overlay chosen', text: 'Pick one below.' };
    case 'library-missing':
      return { tone: 'warning', label: 'Something is missing', text: `This desktop needs a small library for it. ${LIBRARY}${kde ? OR_RULE : ''}`, step: 'check' };
    case 'library-too-old':
      return { tone: 'warning', label: 'Something is too old', text: `gtk-layer-shell is older than 0.6. Update it, then check again.${kde ? OR_RULE : ''}`, step: 'check' };
    case 'desktop-cannot':
      return { tone: 'warning', label: 'Not on this desktop', text: 'This desktop cannot put a window over a fullscreen game. Use a phone, a second screen or OBS.' };
    case 'game-not-running':
      return { tone: 'info', label: 'Waiting for the game', text: 'It shows when the game runs. Preview shows it now.' };
    case 'game-not-in-front':
      return { tone: 'info', label: 'Waiting', text: 'The game is not in front.' };
    case 'opening':
      return { tone: 'info', label: 'Opening', text: 'The window is on its way.' };
    case 'hidden':
      return { tone: 'info', label: 'Hidden by you', text: 'Until you show it again, or the game stops.', step: 'show' };
    case 'nothing-to-show':
      return { tone: 'success', label: 'On', text: 'No part of this overlay shows right now.' };
    case 'page-failed':
      return { tone: 'destructive', label: 'Stopped', text: "The overlay's page stopped three times. The app is fine.", step: 'retry' };
    case 'error':
      return { tone: 'destructive', label: 'Not opened', text: `Could not open the window: ${s.error ?? 'no reason was given'}`, step: 'retry' };
  }
}

/** On Linux: how this desktop shows the window. Null elsewhere, and while it is not known. */
export function desktopLine(route: GameOverlayStatus['route']): string | null {
  if (route === 'layer-shell') return 'This desktop keeps the window over the game by itself (layer shell). No setting of yours is changed.';
  if (route === 'kwin-rule') return 'gtk-layer-shell is not here, so KWin needs a rule to keep the window over the game.';
  return null;
}

export const MAIN = 'main';
const GONE = 'gone';

/** "The main monitor", and which one that is now. */
function mainLabel(m: MonitorInfo | undefined, i: number): string {
  if (!m) return 'The main monitor';
  const { w, h } = monitorPixels(m);
  return `The main monitor (now ${m.name ?? `Monitor ${i + 1}`}, ${w} x ${h})`;
}

/** The monitors to pick from; one that is chosen and not connected stays in the list. */
export function monitorOptions(p: GameOverlayPrefs, list: readonly MonitorInfo[]): { options: { id: string; label: string }[]; value: string } {
  const main = list.findIndex((m) => m.primary);
  const options = [{ id: MAIN, label: mainLabel(list[main], main) }, ...list.map((m, i) => ({ id: String(i), label: monitorLabel(m, i) }))];
  if (p.monitor_x === null || p.monitor_y === null) return { options, value: MAIN };
  const at = chosenMonitor(p, list);
  if (at !== null) return { options, value: String(at) };
  return { options: [...options, { id: GONE, label: `${p.monitor_name ?? 'A monitor'} (not connected)` }], value: GONE };
}

/** As the host finds it (game_overlay/host.rs `screen`): name and place, else the only one of that name. */
export function chosenMonitor(p: GameOverlayPrefs, list: readonly MonitorInfo[]): number | null {
  if (p.monitor_x === null || p.monitor_y === null) return null;
  const at = list.findIndex((m) => m.name === p.monitor_name && Math.round(m.x) === p.monitor_x && Math.round(m.y) === p.monitor_y);
  if (at >= 0) return at;
  const named = p.monitor_name === null ? [] : list.flatMap((m, i) => (m.name === p.monitor_name ? [i] : []));
  return named.length === 1 ? named[0]! : null;
}

/** The settings of a pick from [`monitorOptions`]; null: nothing changes. */
export function pickMonitor(id: string, list: readonly MonitorInfo[]): Pick<GameOverlayPrefs, 'monitor_name' | 'monitor_x' | 'monitor_y'> | null {
  if (id === MAIN) return { monitor_name: null, monitor_x: null, monitor_y: null };
  const m = id === GONE ? undefined : list[Number(id)];
  return m ? { monitor_name: m.name, monitor_x: Math.round(m.x), monitor_y: Math.round(m.y) } : null;
}
