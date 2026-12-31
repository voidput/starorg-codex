/**
 * The game overlay's page in words (docs/plans/specs/game-overlay.md, Status texts), apart so node
 * can test it: why nothing shows and what the player does about it, and the monitor list.
 */
import type { ArrangeEnd, GameOverlayPrefs, GameOverlayStatus } from './contract/gameOverlay';
import type { StatusTone } from './format';
import { monitorLabel, monitorName, monitorPixels, monitorSize, type MonitorInfo } from './display.ts';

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
  if (s.state === 'arrange') {
    const left = s.arrange?.idle_left_s ?? null;
    if (s.arrange?.phase === 'starting') return { tone: 'info', label: 'Opening', text: 'The window is on its way.' };
    return { tone: 'info', label: 'Building', text: `${where}. Save or Cancel on the bar.${left === null ? '' : ` It ends in ${left} s without input.`}` };
  }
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
      return { tone: 'info', label: 'Waiting', text: 'Another window is in front of the game. It comes back with the game.' };
    case 'opening':
      return { tone: 'info', label: 'Opening', text: 'The window is on its way.' };
    case 'hidden':
      return { tone: 'info', label: 'Hidden by you', text: 'Until you show it again, or the game stops.', step: 'show' };
    case 'nothing-to-show':
      return { tone: 'success', label: 'On', text: 'No part of this overlay shows right now.' };
    case 'page-failed':
      return { tone: 'destructive', label: 'Stopped', text: "The overlay's page stopped three times. The app is fine.", step: 'retry' };
    case 'stopped':
      return { tone: 'destructive', label: 'Stopped', text: 'The game overlay stopped because of a fault. Restart the app to bring it back.' };
    case 'error':
      return { tone: 'destructive', label: 'Not opened', text: `Could not open the window: ${s.error ?? 'no reason was given'}`, step: 'retry' };
  }
}

/**
 * The Build on screen button of one overlay (ArrangeButton.svelte; it was Arrange on screen, the
 * code keeps that name). `slot` null: not saved yet.
 */
export function arrangeButton(s: GameOverlayStatus | null, slot: string | null): { label: string; stops: boolean; off: string | null } {
  if (s?.arrange && s.arrange.slot === slot) return { label: 'Stop building', stops: true, off: null };
  const label = slot !== null && s?.arrange_draft === slot ? 'Build on screen (continue)' : 'Build on screen';
  return { label, stops: false, off: s?.arrange ? 'Another overlay is being built on screen' : null };
}

const PAGE_STOPPED = "The overlay's page stopped. The app is fine.";
const ENDED: Readonly<Record<ArrangeEnd, string | null>> = {
  saved: null,
  cancel: null,
  esc: null,
  editor: null,
  stopped: null,
  flag: 'Your show and hide command ended it.',
  'switch-off': 'The game overlay was turned off.',
  settings: 'The overlay or the monitor was changed in the app.',
  'monitor-gone': 'The monitors changed.',
  'design-gone': 'The overlay is not there any more.',
  idle: 'There was no input for two minutes.',
  'page-quiet': PAGE_STOPPED,
  'page-ended': PAGE_STOPPED,
  'window-gone': 'The desktop closed its window.',
  error: 'The window could not be shown, or could not take the mouse.',
};

/** What the app says when arranging ended; null: the player did it, and nothing is left to offer. */
export function arrangeEnded(why: ArrangeEnd, draft: boolean): string | null {
  const text = Object.hasOwn(ENDED, why) ? ENDED[why] : null;
  if (!draft) return text;
  return `${text ?? 'You did not save.'} What you changed is kept until you close the app.`;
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
  return `The main monitor (now ${monitorName(m, i)}, ${monitorSize(m)})`;
}

/** The monitors to pick from; one that is chosen and not connected stays in the list. */
export function monitorOptions(p: GameOverlayPrefs, list: readonly MonitorInfo[], canPlace = true): { options: { id: string; label: string }[]; value: string } {
  const main = list.findIndex((m) => m.primary);
  const options = [{ id: MAIN, label: mainLabel(list[main], main) }, ...list.map((m, i) => ({ id: String(i), label: monitorLabel(m, i, list, canPlace) }))];
  if (p.monitor_x === null || p.monitor_y === null) return { options, value: MAIN };
  const at = chosenMonitor(p, list);
  if (at !== null) return { options, value: String(at) };
  return { options: [...options, { id: GONE, label: `${monitorName({ name: p.monitor_name })} (not connected)` }], value: GONE };
}

/** As the host finds it (game_overlay/host.rs `screen`): name and place, else the only one of that name. */
export function chosenMonitor(p: GameOverlayPrefs, list: readonly MonitorInfo[]): number | null {
  if (p.monitor_x === null || p.monitor_y === null) return null;
  const at = list.findIndex((m) => m.name === p.monitor_name && Math.round(m.x) === p.monitor_x && Math.round(m.y) === p.monitor_y);
  if (at >= 0) return at;
  const named = p.monitor_name === null ? [] : list.flatMap((m, i) => (m.name === p.monitor_name ? [i] : []));
  return named.length === 1 ? named[0]! : null;
}

/** The pixels of the monitor the overlay shows on: the main one while none is chosen, or the chosen one is not connected. */
export function gameScreen(p: GameOverlayPrefs | null, list: readonly MonitorInfo[]): { w: number; h: number } | null {
  const at = p ? chosenMonitor(p, list) : null;
  const m = at !== null ? list[at] : list.find((x) => x.primary);
  const px = m ? monitorPixels(m) : null;
  return px && px.w > 0 && px.h > 0 ? px : null;
}

/** The settings of a pick from [`monitorOptions`]; null: nothing changes. */
export function pickMonitor(id: string, list: readonly MonitorInfo[]): Pick<GameOverlayPrefs, 'monitor_name' | 'monitor_x' | 'monitor_y'> | null {
  if (id === MAIN) return { monitor_name: null, monitor_x: null, monitor_y: null };
  const m = id === GONE ? undefined : list[Number(id)];
  return m ? { monitor_name: m.name, monitor_x: Math.round(m.x), monitor_y: Math.round(m.y) } : null;
}

/** A rectangle as fractions of the monitor: x, y, width, height. */
export type ScreenRect = [number, number, number, number];

/** The canvas and the monitor have one shape (within a hundredth), so neither choice moves anything. */
export function sameShape(canvas: { w: number; h: number }, monitor: { w: number; h: number }): boolean {
  const a = canvas.w / canvas.h;
  const b = monitor.w / monitor.h;
  return Math.abs(a - b) / b < 0.01;
}

/**
 * The small picture of "On a wider or taller screen": where the overlay's block and its parts land
 * on the monitor, as fractions of it. Only a picture: the host places the window
 * (game_overlay/fit.rs), and this follows the same rule for one page.
 */
export function screenPicture(
  monitor: { w: number; h: number },
  canvas: { w: number; h: number },
  parts: readonly { x: number; y: number; w: number; h: number }[],
  p: Pick<GameOverlayPrefs, 'fit' | 'anchor' | 'scale'>,
): { block: ScreenRect; parts: ScreenRect[] } {
  const { w: mw, h: mh } = monitor;
  const { w: dw, h: dh } = canvas;
  let k = Math.min(mw / dw, mh / dh) * p.scale;
  for (const r of parts) k = Math.min(k, mw / (r.w * dw), mh / (r.h * dh));
  const [rw, rh] = p.fit === 'keep' ? [Math.min(dw * k, mw), Math.min(dh * k, mh)] : [mw, mh];
  const [ax, ay] = ANCHOR_AT[p.anchor];
  const [rx, ry] = [(mw - rw) * ax, (mh - rh) * ay];
  const along = (at: number, len: number, room: number, size: number) => Math.min(1, Math.max(0, len < 1 ? at / (1 - len) : 0.5)) * (room - size);
  return {
    block: [rx / mw, ry / mh, rw / mw, rh / mh],
    parts: parts.map((r) => {
      const [pw, ph] = [r.w * dw * k, r.h * dh * k];
      return [(rx + along(r.x, r.w, rw, pw)) / mw, (ry + along(r.y, r.h, rh, ph)) / mh, pw / mw, ph / mh];
    }),
  };
}

const ANCHOR_AT: Record<GameOverlayPrefs['anchor'], [number, number]> = {
  'top-left': [0, 0],
  top: [0.5, 0],
  'top-right': [1, 0],
  left: [0, 0.5],
  center: [0.5, 0.5],
  right: [1, 0.5],
  'bottom-left': [0, 1],
  bottom: [0.5, 1],
  'bottom-right': [1, 1],
};
