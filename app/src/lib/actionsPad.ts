/**
 * The presses of the PC's telemetry display window (a cockpit's keys) and of the LAN view's paired
 * page (its Actions page, ActionsPad.svelte; docs/plans/specs/telemetry-display-window.md, telemetry-lan-view.md). Pure
 * helpers and the page's way to the game, so node tests can run them (tests/actionspad.test.ts).
 *
 * - Two transports: `local` (the display window) calls the app's own commands
 *   through `telemetryApi` (`actions`, `trigger`), handed in by the display window only;
 *   `remote` (a paired device) the PC's signed LAN API (lib/remote/transport.ts `actions`).
 * - The gate: on the PC "Allow game actions" (`gameActionsOn`, the same function the Live
 *   telemetry screen's Actions tab reads) and, stricter than that tab, a live stream connected
 *   to a game (`localReady`, as lan/actions.rs `readiness` decides for a device). Both press
 *   through the same command (`telemetryApi.trigger`) and its gate in Rust. On a device the PC says
 *   (`/api/me`).
 * - Dangerous actions (self destruct, eject...): on the PC the Actions page asks every time,
 *   with the same dialog as the Actions tab (`dangerConfirm`, `needsConfirm`); the cockpit's own
 *   buttons arm them with a 1 s hold instead and send the confirmation on release (stage 1.5,
 *   `controls.arm`; the dialog stays their non-timed path). A device never gets them (the PC
 *   names them as `pc_only`) and never sends a confirmation.
 * - On the Actions page one tap is one press: never a hold or a repeat. A hold (`holdMs`) comes
 *   only from the PC: the Actions tab's Hold button or a cockpit button held (holdable actions).
 */
import type { LinkStatus, TelemetryActions, TelemetrySettings, TelemetryTriggerRequest, TelemetryTriggerResult } from './contract/telemetry';
import { actionWords, needsConfirm, pressWord } from './telemetry.ts';
import { pressFeedback, readyText, type ActionsReady, type PressResult, type RemoteActionsApi } from './remote/actions.ts';

/** The actions the page offers: names and categories; `pc_only` named only (a device);
 *  `confirm` the dangerous ones that ask first (the PC). */
export interface PadList {
  actions: { action_name: string; category: string }[];
  pc_only: string[];
  confirm: string[];
  /** The PC: the actions the game lets you hold (the Actions tab's Hold button, a cockpit button held). */
  holdable?: string[];
  /** The PC: where the list came from (`game`, `mock`, `none`). */
  source?: string;
  /** The PC: the game did not answer (the list may still hold actions). */
  error?: string | null;
}

/** A press's answer: a device's, or the PC's own asking for the confirmation it needs. */
export type PadPress = PressResult | { kind: 'confirm' };

/** The page's way to the game. */
export interface ActionsTransport {
  kind: 'local' | 'remote';
  /** `null`: not ready (the reason comes with the next readiness). Throws when the list could
   *  not be read. */
  list(): Promise<PadList | null>;
  /** One press; `confirmed` only after the dialog or a cockpit button's armed release (local);
   *  `holdMs` only from the Actions tab's Hold button or a cockpit button held (local; a device
   *  never holds). Never throws. */
  press(action: string, confirmed: boolean, holdMs?: number | null): Promise<PadPress>;
}

/** Game actions are on, the game is read, and it lists no action: not spawned yet, or the game
 *  was started before "Metrics + actions" was chosen (it reads USER.cfg at start only). */
export const NO_ACTIONS_YET = 'The game lists its actions once you have spawned. If you turned game actions on while the game was running, restart the game.';

/** "Allow game actions": Live telemetry on and "Metrics + actions" chosen. The Live telemetry
 *  screen's Actions tab and the display window both read this. */
export function gameActionsOn(s: Pick<TelemetrySettings, 'enabled' | 'triggers'> | null | undefined): boolean {
  return !!s?.enabled && !!s.triggers;
}

/**
 * Whether a press from the display window can go through now, in the order the page explains
 * it (lan/actions.rs `readiness` without the device's own switch): "Allow game actions", then
 * a live stream connected to the game (not stopped, not a replay).
 */
export function localReady(o: { settings: Pick<TelemetrySettings, 'enabled' | 'triggers'> | null | undefined; streaming: boolean; link: Pick<LinkStatus, 'state'>; replay: boolean }): ActionsReady {
  if (!gameActionsOn(o.settings)) return 'game_actions_off';
  if (o.replay || !o.streaming || o.link.state !== 'connected') return 'not_running';
  return 'ready';
}

/**
 * Whether a press from the main window's Live telemetry page can go through now: "Allow game
 * actions" (as its Actions tab always read it), and no replay playing (a replay presses nothing).
 * Unlike the display it does not wait for the stream: the Rust gate answers then.
 */
export function mainReady(o: { settings: Pick<TelemetrySettings, 'enabled' | 'triggers'> | null | undefined; replay: boolean }): ActionsReady {
  if (!gameActionsOn(o.settings)) return 'game_actions_off';
  return o.replay ? 'not_running' : 'ready';
}

/**
 * Why every button is disabled, in the page's words for where it runs; null when they can be
 * pressed. One source for the Actions page and every quick bar. "Allow game actions" is the
 * "Metrics + actions" choice under Settings > Add-ons > Live telemetry, named so the player finds it; the
 * main window's own bar (`where: 'main'`) does not send the player to "the main window".
 */
export function padReadyText(r: ActionsReady, kind: ActionsTransport['kind'], where: 'main' | 'display' = 'display'): string | null {
  if (kind === 'remote') return readyText(r);
  switch (r) {
    case 'ready':
      return null;
    case 'game_actions_off':
      return where === 'main'
        ? 'Game actions are off ("Allow game actions"). Choose "Metrics + actions" under Settings > Add-ons > Live telemetry.'
        : 'Game actions are off ("Allow game actions"). In the main window, choose "Metrics + actions" under Settings > Add-ons > Live telemetry.';
    case 'not_running':
    case 'device_off':
      return 'The game is not running, or Live telemetry is not reading it. Start telemetry in the bar.';
  }
}

/** One press's answer on its button and in the status line. */
export function padFeedback(action: string, r: PadPress, kind: ActionsTransport['kind'] = 'remote'): { word: string; ok: boolean; text: string } {
  if (r.kind === 'confirm') return { word: 'Not sent', ok: false, text: `${actionWords(action)}: not sent, it needs a confirmation first.` };
  if (kind === 'local' && r.kind === 'failed') return { word: 'Not sent', ok: false, text: `${actionWords(action)}: not sent, the app did not answer.` };
  if (kind === 'local' && r.kind === 'off') return { word: 'Not sent', ok: false, text: `${actionWords(action)}: not sent. ${padReadyText(r.reason, 'local') ?? ''}`.trim() };
  return pressFeedback(action, r);
}

/** A press's answer as the button's word for 1.5 s (REFUSED, TOO SOON, UNSUPPORTED...): `ok` only for SENT. */
export function padWord(r: PadPress, knownIssue = false): { text: string; ok: boolean } {
  switch (r.kind) {
    case 'answer':
      return pressWord(r.answer, knownIssue);
    case 'confirm':
      return { text: 'NOT SENT', ok: false };
    case 'off':
      return { text: 'REFUSED', ok: false };
    case 'limited':
      return { text: r.inFlight ? 'BUSY' : 'TOO SOON', ok: false };
    case 'pc_only':
      return { text: 'PC ONLY', ok: false };
    case 'failed':
      return { text: 'NO ANSWER', ok: false };
  }
}

/** A press asks first: dangerous actions, every time, on the PC only (a device never has them). */
export function padNeedsConfirm(kind: ActionsTransport['kind'], action: string, list: Pick<PadList, 'confirm'> | null): boolean {
  return kind === 'local' && needsConfirm(action, list?.confirm ?? []);
}

/** A paired device's transport: the PC's signed API. No confirmation is ever sent. */
export function remotePad(api: RemoteActionsApi): ActionsTransport {
  return {
    kind: 'remote',
    list: async () => {
      const l = await api.list();
      return l ? { actions: l.actions, pc_only: l.pc_only, confirm: [] } : null;
    },
    press: (action) => api.press(action),
  };
}

/** The display window's transport: the app's own commands (`telemetryApi`), the same ones the
 *  Actions tab calls. */
export function localPad(api: { actions(): Promise<TelemetryActions>; trigger(req: TelemetryTriggerRequest): Promise<TelemetryTriggerResult> }): ActionsTransport {
  return {
    kind: 'local',
    list: async () => {
      const a = await api.actions();
      if (a.error && !a.actions.length) throw new Error(a.error);
      return {
        actions: a.actions.map((x) => ({ action_name: x.action_name, category: x.category })),
        pc_only: [],
        confirm: Array.isArray(a.dangerous) ? a.dangerous : [],
        holdable: a.actions.filter((x) => x.holdable).map((x) => x.action_name),
        source: a.source,
        error: a.error ?? null,
      };
    },
    press: async (action, confirmed, holdMs = null) => {
      try {
        const r = await api.trigger({ action, hold_ms: holdMs ?? null, confirmed });
        if (r.refused?.reason === 'needs_confirm') return { kind: 'confirm' };
        if (r.refused?.reason === 'disabled') return { kind: 'off', reason: 'game_actions_off' };
        return { kind: 'answer', answer: r };
      } catch {
        return { kind: 'failed' };
      }
    },
  };
}

// ---- The pad's groups (ActionsPad.svelte) -----------------------------------------------------

/** The on-foot actions, in the order the on-foot block shows them (the Cockpit page on foot and
 *  the Actions page's first group on foot): the ones the game lists. */
export const FOOT_ACTIONS: readonly string[] = ['mobiglas', 'toggle_flashlight', 'toggleEquipHelmet', 'v_starmap', 'visor_wipe', 'pc_pit_inventory'];

/** Categories that need a ship or a seat: on foot they fold into the "not now" line. */
export const SHIP_CATEGORY = /^(spaceship_|seat_|lights_controller$)/;

/** A group this large starts folded behind one button ("Emotes, 34"). */
export const BIG_GROUP = 16;

export interface PadGroup {
  /** The category, or `foot` for the on-foot block. */
  id: string;
  actions: string[];
  /** `big`: folded by default; `off`: nothing in it works here now (on foot, the ship's lights):
   *  one muted line at the end, opened on demand. */
  kind: 'main' | 'big' | 'off';
}

/**
 * The Actions page's groups, densest first: on foot the on-foot block leads (in a ship it follows
 * the groups that work now, one "On foot" group with Inventory, never a lone one); then the groups
 * that work now, in category order; then the big ones (emotes) folded; last the groups where
 * nothing works now (on foot the ship and seat categories; anywhere a group whose every action the
 * game reports N/A or does not list: `unavailable`), folded into one muted line. Every listed action stays reachable.
 */
export function padGroups(actions: readonly { action_name: string; category: string }[], o: { onFoot: boolean; unavailable: (action: string) => boolean }): PadGroup[] {
  const listed = new Set(actions.map((a) => a.action_name));
  const foot = FOOT_ACTIONS.filter((a) => listed.has(a));
  const by = new Map<string, string[]>();
  for (const a of [...actions].sort((x, y) => x.category.localeCompare(y.category) || x.action_name.localeCompare(y.action_name))) {
    if (foot.includes(a.action_name)) continue;
    by.set(a.category, [...(by.get(a.category) ?? []), a.action_name]);
  }
  const footGroup: PadGroup[] = foot.length ? [{ id: 'foot', actions: foot, kind: 'main' }] : [];
  const out: PadGroup[] = o.onFoot ? [...footGroup] : [];
  const big: PadGroup[] = [];
  const off: PadGroup[] = [];
  for (const [id, list] of by) {
    if ((o.onFoot && SHIP_CATEGORY.test(id)) || list.every((a) => o.unavailable(a))) off.push({ id, actions: list, kind: 'off' });
    else if (list.length >= BIG_GROUP || id === 'player_emotes') big.push({ id, actions: list, kind: 'big' });
    else out.push({ id, actions: list, kind: 'main' });
  }
  if (o.onFoot) return [...out, ...big, ...off];
  // In a ship: the ship's groups first, then "On foot" with the rest of its category after it.
  const more = out.filter((g) => g.id === 'player');
  return [...out.filter((g) => g.id !== 'player'), ...footGroup, ...more, ...big, ...off];
}
