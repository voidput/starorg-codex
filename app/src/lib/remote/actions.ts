/**
 * Game actions on a paired device (LAN view stage 5; app/src-tauri/src/lan/actions.rs;
 * docs/plans/specs/telemetry-lan-view.md). Pure helpers and the shapes the PC answers, so node
 * tests can run them; the page is ActionsPad.svelte (shared with the PC's display window,
 * lib/actionsPad.ts `remotePad`).
 *
 * - The PC says whether this device's presses can go through (`POST /api/me`): `ready`, or why
 *   not. `device_off` (the device's own "Allow actions" is off on the PC): no Actions tab and no
 *   button at all. The other two show the tab with the reason and no button.
 * - One tap is one press: no hold, no repeat. The dangerous actions the app marks (self
 *   destruct, eject, power off...) are never pressed from a device: the PC leaves them out of
 *   the list (`pc_only` names them) and refuses them; a device's confirmation never counts.
 * - Each press shows its answer on its button for a moment (Sent, or Not sent and why).
 */
import type { PcScreen } from './screens.ts';
import type { TriggerableAction } from '../contract/telemetry';
import { actionWords, pressWord, triggerText } from '../telemetry.ts';

/** Why a press cannot go through now; `ready` when it can. */
export type ActionsReady = 'ready' | 'device_off' | 'game_actions_off' | 'not_running';

/** `POST /api/me`. */
export interface RemoteMe {
  /** This device's name on the PC (it may have been renamed there). */
  name: string;
  actions: ActionsReady;
  /** Only when the PC lets this device show screen designs. */
  screens?: true;
  /** With `screens`: the cockpit screen set for this device on the PC. */
  screen?: PcScreen;
  /** The PC's clock minus this device's, ms; left out when this answer could not tell. */
  ahead_ms?: number;
}

/** `POST /api/c/telemetry_actions`: names and categories only, of the actions a device may
 *  press; `pc_only`: the game's dangerous ones, pressed on the PC only. */
export interface RemoteActionList {
  actions: Pick<TriggerableAction, 'action_name' | 'category'>[];
  pc_only: string[];
}

/** A press's answer (`POST /api/c/telemetry_trigger`, 200). */
export interface RemotePressAnswer {
  action: string;
  outcome: { status: string; message: string } | null;
  refused: { reason: string; message: string } | null;
  error: string | null;
}

/** What a press came back with, as the page shows it. */
export type PressResult = { kind: 'answer'; answer: RemotePressAnswer } | { kind: 'off'; reason: ActionsReady } | { kind: 'limited'; inFlight: boolean } | { kind: 'pc_only' } | { kind: 'failed' };

/** The page's way to the PC (the signed transport, or the demo). */
export interface RemoteActionsApi {
  me(): Promise<RemoteMe>;
  /** `null`: not ready (the reason comes with the next `me`). Throws when the PC could not
   *  read the game's list. */
  list(): Promise<RemoteActionList | null>;
  /** One press. Never throws: a failure is `{ kind: 'failed' }`. */
  press(action: string): Promise<PressResult>;
}

export const READY_STATES: readonly ActionsReady[] = ['ready', 'device_off', 'game_actions_off', 'not_running'];

export function parseReady(v: unknown): ActionsReady {
  return (READY_STATES as readonly unknown[]).includes(v) ? (v as ActionsReady) : 'device_off';
}

/** The tab shows only for a device the PC allows to press. */
export function showActionsTab(r: ActionsReady | null): boolean {
  return r !== null && r !== 'device_off';
}

/** Why every button is disabled, in the page's words; null when they can be pressed. */
export function readyText(r: ActionsReady): string | null {
  switch (r) {
    case 'ready':
      return null;
    case 'device_off':
      return 'Actions are off for this device. They can be turned on for it on the PC, under LAN view.';
    case 'game_actions_off':
      return 'Game actions are off on the PC. Turn on "Allow game actions" in Live telemetry on the PC.';
    case 'not_running':
      return 'The game is not running, or Live telemetry is not reading it on the PC.';
  }
}

/** One press's answer on its button: a short word and whether it went through, and a line for
 *  the status area. */
export function pressFeedback(action: string, r: PressResult): { word: string; ok: boolean; text: string } {
  const name = actionWords(action);
  switch (r.kind) {
    case 'answer': {
      const w = pressWord(r.answer, false);
      const t = triggerText(r.answer);
      return { word: w.ok ? 'Sent' : 'Not sent', ok: w.ok, text: `${name}: ${t.ok ? 'sent.' : t.text}` };
    }
    case 'off':
      return { word: 'Not sent', ok: false, text: `${name}: not sent. ${readyText(r.reason) ?? ''}`.trim() };
    case 'limited':
      return { word: 'Not sent', ok: false, text: r.inFlight ? `${name}: not sent, the last press still waits for the game.` : `${name}: not sent, too many presses a second.` };
    case 'pc_only':
      return { word: 'Not sent', ok: false, text: `${name}: not sent. Dangerous actions are pressed on the PC only.` };
    case 'failed':
      return { word: 'Not sent', ok: false, text: `${name}: not sent, the PC did not answer.` };
  }
}

/** A demo PC for the in-browser mock (`?backend=mock&actions=...`): the given state, the given
 *  list, every press "sent". */
export function demoActionsApi(name: string, state: ActionsReady, list: RemoteActionList, screens = false): RemoteActionsApi {
  return {
    me: async () => ({ name, actions: state, ...(screens ? { screens: true as const } : {}) }),
    list: async () => (state === 'ready' ? list : null),
    press: async (action) => {
      // Renders count what a device sent (`window.__remoteSent`): one tap, one press.
      const w = globalThis as { __remoteSent?: string[] };
      (w.__remoteSent ??= []).push(action);
      return state === 'ready' ? { kind: 'answer', answer: { action, outcome: { status: 'OK', message: '' }, refused: null, error: null } } : { kind: 'off', reason: state };
    },
  };
}
