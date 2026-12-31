/**
 * "Open the display when the game starts" on Cockpits > Display settings: the telemetry display
 * opens by itself, once per game session. Pure rules, unit-tested in
 * tests/displayautoopen.test.ts; the main window runs them (lib/stores/displayAutoOpen.svelte.ts)
 * on every change of what they read.
 *
 * - "Open it": **When I am in the game on a server** (the default) or **As soon as the game
 *   starts** (the game process appears).
 * - A game session is from the game process appearing (or the first read, when the app starts
 *   while the game runs) to it ending. At most one open per session; none when the switch or
 *   Live telemetry was off as it began, none while the display is open, none after the user
 *   closed the display by hand in that session.
 * - On a server needs a stream, which otherwise runs only while the Live telemetry page or the
 *   display holds it: the main window holds one in the background ("hold") while it waits, and
 *   lets go ("release") once the display has had time to join, when the wait ends, or when the
 *   game ends. Never during a replay; a Stop by the user ends the wait for that session.
 * - "Close it when the game closes" closes only a display these rules opened, and only when the
 *   game process ends (a server disconnect is not the game closing).
 * - "Check for the game every" 5 / 10 / 30 / 60 s: how often the main window looks for the game
 *   process while waiting for it (`statusReadEveryMs`).
 */

/** "Open the display when the game starts" (localStorage, '1' on, '0' off). Off by default. */
export const DISPLAY_AUTO_OPEN_KEY = 'starorg.telemetry.display.autoOpen';
/** "Close it when the game closes" (localStorage, '1' on, '0' off). Off by default. */
export const DISPLAY_AUTO_CLOSE_KEY = 'starorg.telemetry.display.autoClose';
/** "Open it": 'server' (default) or 'start' (localStorage). */
export const DISPLAY_AUTO_TRIGGER_KEY = 'starorg.telemetry.display.autoTrigger';
/** "Check for the game every", seconds (localStorage): 5, 10, 30 or 60; default 10. */
export const DISPLAY_AUTO_EVERY_KEY = 'starorg.telemetry.display.autoEvery';

/** What it opens (localStorage): 'last', or 'set:<id>', a display set. Absent: what was opened last. */
export const DISPLAY_AUTO_WHAT_KEY = 'starorg.telemetry.display.autoWhat';

export type AutoWhatSaved = 'last' | `set:${string}`;
/** The saved choice; anything that is not a set's id is what was opened last. */
export const parseAutoWhat = (v: string | null | undefined): AutoWhatSaved => (v && /^set:[a-z0-9-]{1,40}$/.test(v) ? (v as AutoWhatSaved) : 'last');

export type AutoWhat<S> = { kind: 'last' } | { kind: 'set'; set: S } | { kind: 'gone' };
/** What opens now. `gone`: the set was deleted since, so what was opened last opens. */
export function autoWhat<S extends { id: string }>(saved: AutoWhatSaved, sets: readonly S[]): AutoWhat<S> {
  if (saved === 'last') return { kind: 'last' };
  const set = sets.find((s) => `set:${s.id}` === saved);
  return set ? { kind: 'set', set } : { kind: 'gone' };
}

/** A saved switch, or null when none is saved (the `storage` event's value). */
export const parseAutoSwitch = (v: string | null | undefined): boolean | null => (v === '1' ? true : v === '0' ? false : null);

/** Whether a switch is on (`store` is localStorage): only a saved '1'. */
export function autoSwitchOn(store: Pick<Storage, 'getItem'>, key: string): boolean {
  return parseAutoSwitch(store.getItem(key)) === true;
}

export type AutoTrigger = 'server' | 'start';
export const AUTO_TRIGGERS = ['server', 'start'] as const satisfies readonly AutoTrigger[];
export const AUTO_TRIGGER_LABELS: Record<AutoTrigger, string> = { server: 'When I am in the game on a server', start: 'As soon as the game starts' };
/** A saved trigger; anything else is the default, on a server. */
export const parseTrigger = (v: string | null | undefined): AutoTrigger => (v === 'start' ? 'start' : 'server');

export const CHECK_EVERY_S = [5, 10, 30, 60] as const;
export type CheckEvery = (typeof CHECK_EVERY_S)[number];
export const CHECK_EVERY_DEFAULT: CheckEvery = 10;
/** A saved interval in seconds; anything but 5, 10, 30 or 60 is the default (10). */
export function parseCheckEvery(v: string | null | undefined): CheckEvery {
  if (v == null || !/^\d+$/.test(v)) return CHECK_EVERY_DEFAULT;
  const n = Number(v);
  return (CHECK_EVERY_S as readonly number[]).includes(n) ? (n as CheckEvery) : CHECK_EVERY_DEFAULT;
}


/** While the window is hidden `app.watchStatus` stops reading the game: read this often while the game runs. */
export const HIDDEN_READ_MS = 30_000;

/**
 * How often the main window reads the game status itself (ms), or null to leave it to
 * `app.watchStatus` (60 s with no game, 10 s with one, nothing while hidden). With no game: the
 * chosen interval while the switch and Live telemetry are on, visible or hidden. With the game
 * running: nothing extra while visible; while hidden (`watchStatus` reads nothing then) every
 * 30 s while the switch is on, so the game's end is seen and the next start opens again.
 */
export function statusReadEveryMs(o: { openOn: boolean; closeOn: boolean; telemetry: boolean; running: boolean; hidden: boolean; holding: boolean; everyS: CheckEvery }): number | null {
  if (!o.telemetry) return null;
  if (!o.running) return o.openOn ? o.everyS * 1000 : null;
  return o.hidden && (o.openOn || o.closeOn || o.holding) ? HIDDEN_READ_MS : null;
}

/** Context modes in the world (not offline, loading or the menu). */
const IN_WORLD = ['onfoot', 'eva', 'pilot', 'gunner', 'crew'];

/**
 * "In the game": the link is connected, a frame came, and the debounced context puts the player
 * in the world (the menu and loading screens do not count). Never in a replay. The shard (with
 * Game.log events on) is a separate, softer wait in `autoOpenStep` (SHARD_WAIT_MS).
 */
export function onServer(i: { link: string; hasFrame: boolean; mode: string | null | undefined; replay: boolean }): boolean {
  if (i.replay || i.link !== 'connected' || !i.hasFrame) return false;
  return !!i.mode && IN_WORLD.includes(i.mode);
}

/** In the world must hold this long before the display opens. */
export const SERVER_SETTLE_MS = 2000;
/** With Game.log events on and no shard named yet: wait this much longer for it, then open anyway (Arena Commander may never name one). */
export const SHARD_WAIT_MS = 10_000;
/** The background hold is kept this long after the display opened, so the display joins the stream first. */
export const HANDOVER_MS = 5000;

/**
 * The line under "When I am in the game on a server": what reading the game in the background
 * means, from the same facts as the Live telemetry settings (relay sharing, LAN view).
 */
export function backgroundNote(relayHost: string | null, lanSharing: boolean): string {
  const where = relayHost ? `Relay sharing is on: the data you chose goes to ${relayHost}.` : lanSharing ? 'LAN view is on: paired devices on your network can view it.' : 'Nothing leaves this PC.';
  return `While the game runs, the app reads its local telemetry in the background to know, even with the Live telemetry page closed; Record sessions and alerts use it too. ${where}`;
}

/** What the main window remembers between reads. */
export interface AutoOpenState {
  /** The game at the last read; null before the first. */
  wasRunning: boolean | null;
  wasOpen: boolean;
  /** The user's Stop count at the last read (`telemetry.userStops`); null before the first. */
  stops: number | null;
  /** Waiting to open in this game session. */
  armed: boolean;
  /** Closed by hand while the game ran; cleared once the game stops. */
  closedByHand: boolean;
  /** The display (open or on its way) was opened by these rules. */
  openedByUs: boolean;
  /** The main window holds the stream for these rules. */
  holding: boolean;
  /** The user stopped the stream in this game session: no wait, no hold until the next start. */
  stoppedByUser: boolean;
  /** Since when "in the world" holds (ms); null while it does not. */
  inWorldSince: number | null;
  /** Since when the display is open (ms); null while closed. */
  openSince: number | null;
}

export const AUTO_OPEN_START: AutoOpenState = {
  wasRunning: null,
  wasOpen: false,
  stops: null,
  armed: false,
  closedByHand: false,
  openedByUs: false,
  holding: false,
  stoppedByUser: false,
  inWorldSince: null,
  openSince: null,
};

/** One read. */
export interface AutoOpenReading {
  openOn: boolean;
  closeOn: boolean;
  trigger: AutoTrigger;
  /** Live telemetry is on. */
  telemetry: boolean;
  /** The game process. */
  running: boolean;
  displayOpen: boolean;
  /** A recording plays. */
  replay: boolean;
  /** [`onServer`] now. */
  inWorld: boolean;
  /** Game.log events are on, and whether the log names the shard now. */
  gamelogOn: boolean;
  shard: boolean;
  /** How many times the user stopped the live stream in this window (a restart is not counted). */
  userStops: number;
  /** Now, ms. */
  now: number;
}

/**
 * `hold`: start or join the stream for the background; `release`: let go of that hold;
 * `drop`: forget the hold here without telling Rust (a replay took the stream over).
 */
export type AutoOpenAction = 'open' | 'close' | 'hold' | 'release' | 'drop';

export interface AutoOpenOut {
  state: AutoOpenState;
  actions: AutoOpenAction[];
  /** Read again in this many ms even if nothing changes (the settle, the shard wait, the hand-over); null: no need. */
  recheckMs: number | null;
}

/** The next state and what to do for one read. A repeat read is harmless. */
export function autoOpenStep(prev: AutoOpenState, r: AutoOpenReading): AutoOpenOut {
  const s: AutoOpenState = { ...prev };
  const actions: AutoOpenAction[] = [];
  let recheck: number | null = null;
  const later = (ms: number) => (recheck = recheck === null ? ms : Math.min(recheck, ms));

  const started = r.running && prev.wasRunning !== true;
  const ended = prev.wasRunning === true && !r.running;

  // The display went from open to closed: by hand while the game runs (a close on game exit is ours).
  if (prev.wasOpen && !r.displayOpen) {
    if (r.running && prev.wasRunning === true) s.closedByHand = true;
    s.openedByUs = false;
  }
  s.openSince = r.displayOpen ? (prev.openSince ?? r.now) : null;

  if (started) {
    s.armed = r.openOn && r.telemetry && !r.displayOpen;
    s.closedByHand = false;
    s.stoppedByUser = false;
  }
  if (!r.running) {
    s.armed = false;
    s.closedByHand = false;
    s.stoppedByUser = false;
  }
  // A Stop the user pressed (recorded by the store, not guessed from the stream) while the game runs.
  if (prev.stops !== null && r.userStops !== prev.stops && r.running) s.stoppedByUser = true;
  s.stops = r.userStops;
  if (!r.openOn || !r.telemetry || r.displayOpen || s.closedByHand || s.stoppedByUser) s.armed = false;

  s.inWorldSince = s.armed && r.inWorld && !r.replay ? (prev.inWorldSince ?? r.now) : null;
  if (s.armed && r.running) {
    let open = r.trigger === 'start';
    if (!open && s.inWorldSince !== null) {
      const need = !r.gamelogOn || r.shard ? SERVER_SETTLE_MS : SERVER_SETTLE_MS + SHARD_WAIT_MS;
      const held = r.now - s.inWorldSince;
      if (held >= need) open = true;
      else later(need - held);
    }
    if (open) {
      actions.push('open');
      s.armed = false;
      s.openedByUs = true;
      s.inWorldSince = null;
    }
  }

  // The background hold: while waiting on a server, and while the display we opened is on its
  // way or joining (HANDOVER_MS after it opened). A replay takes the stream over in Rust (only
  // its window holds it): forget the hold here, and take it again once the replay ends.
  const opening = s.openedByUs && !r.displayOpen;
  const handover = r.displayOpen && s.openSince !== null && r.now - s.openSince < HANDOVER_MS;
  const keep = r.running && r.telemetry && r.openOn && r.trigger === 'server' && !s.stoppedByUser && (s.armed || (s.holding && (opening || handover)));
  if (r.replay) {
    if (s.holding) {
      actions.push('drop');
      s.holding = false;
    }
  } else if (keep && !s.holding) {
    actions.push('hold');
    s.holding = true;
  } else if (!keep && s.holding) {
    actions.push('release');
    s.holding = false;
  }
  if (s.holding && handover && s.openSince !== null) later(HANDOVER_MS - (r.now - s.openSince));

  if (ended && r.closeOn && r.displayOpen && s.openedByUs) {
    actions.push('close');
    s.openedByUs = false;
  }

  s.wasRunning = r.running;
  s.wasOpen = r.displayOpen;
  return { state: s, actions, recheckMs: recheck };
}

/** The open did not happen: the display is not ours (a later hand-opened one is never closed by these rules). */
export const autoOpenFailed = (s: AutoOpenState): AutoOpenState => ({ ...s, openedByUs: false });

/** The background start did not give a stream: not holding (the next read asks again). */
export const autoHoldFailed = (s: AutoOpenState): AutoOpenState => ({ ...s, holding: false });
