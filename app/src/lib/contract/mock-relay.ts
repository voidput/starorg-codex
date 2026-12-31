/**
 * The telemetry relay in the in-browser mock: the same behaviour as the Rust mock
 * (app/src-tauri/src/contract/mock_relay.rs over crate::relay::fake), seeded from its
 * samples. No socket, no browser, no keyring: settings and the "kept" sign-in live in memory,
 * the sign-in returns the synthetic "Test Pilot", and the mock's synthetic telemetry stream is
 * never shared (it is not the game), so the connection stays off and `blocked_by` names
 * `not_live` once everything else is set. No JSON import here, so node can load it.
 *
 * `relay_status_sharing` (a Rust sample of a host sharing a live stream) is kept for the
 * Settings screen to show the "sharing" state with `?relay=sharing`, and each other connection
 * state with `?relay=<state>` ([`RELAY_DEMO_STATES`]; add `&telemetry=on` to see the card).
 *
 * `?relay=unavailable` is a build without the relay (the Rust sample `relay_status_unavailable`):
 * `available: false`, every change refused with `not-implemented`, every link refused, no
 * pending link. The window then shows no relay control.
 */
import type * as T from './types';
import type * as R from './relay';
import { HELP_OFF } from '../designer/team.ts';
import { relaySlotHandlers, type RelayPluginDemo } from './mock-relay-slot.ts';

export interface RelayMockData {
  /** The Rust mock's status with everything off (the groups and their fields). */
  status: R.RelayStatus;
  /** A Rust status while sharing (stand-ins), for `?relay=sharing`. */
  sharing?: R.RelayStatus;
  /** Answer `relay_status` with `sharing` until a setting changes (`?relay=sharing`). */
  demoSharing?: boolean;
  /**
   * Answer `relay_status` with `sharing` in this state until a setting changes, so the browser
   * dev mode shows each one (`?relay=<state>`, see [`RELAY_DEMO_STATES`]).
   */
  demo?: string | null;
  /** The plugin is off at start, as in a new install (default: on). */
  pluginOff?: boolean;
  /** The Rust mock's made-up teammates (`relay_team`), answered while See my team is on. */
  team?: R.RelayTeam;
  /** A join link waiting as if it had opened the app (`?relaylink=1`: [`DEMO_JOIN_LINK`]). */
  pendingLink?: string | null;
  /** The status of a build without the relay; used with `demo: 'unavailable'`. */
  unavailable?: R.RelayStatus;
}

/** The text every refused command carries in a build without the relay (as `crate::relay::NOT_AVAILABLE`). */
export const RELAY_NOT_AVAILABLE = 'Sharing with a relay is not available in this version.';

/** A synthetic join link for the browser mock's `?relaylink=1`. */
export const DEMO_JOIN_LINK = 'starorg-codex://relay/join?v=1&relay=https%3A%2F%2Frelay.example.org&room=alpha&invite=0123456789abcdef0123456789abcdef';

/** The `?relay=` values the browser mock shows (with `?telemetry=on` for the Settings card). */
export const RELAY_DEMO_STATES = [
  'sharing',
  'connecting',
  'waiting',
  'needs_sign_in',
  'replaced',
  'refused',
  'unreachable',
  'signing_in',
  'blocked',
  'other_relay',
  'ready',
  'signed_out',
  'sign_in_refused',
  'waiting_game',
  'was_on',
  'ask',
  'ask_checking',
  'ask_unreachable',
  'ask_closed',
  'ask_game_back',
  'room_open',
  'room_other',
  'room_gone',
  'room_old',
  'room_refused',
  'counting',
  'stayed',
  'left',
] as const;

/** The room the reconnect demos name. */
const ASK_ROOM = 'test125';

/** The question of the `ask*` demos. */
function demoAsk(s: R.RelayStatus, check: R.RelayAskCheck, why: R.RelayAskWhy = 'launch'): R.RelayAsk {
  return {
    why,
    check,
    room: ASK_ROOM,
    host: s.host ?? 'relay.example.org',
    share: true,
    team: true,
    reason: check === 'unreachable' ? 'cannot reach the relay (connection failed)' : null,
    signed_in: true,
    online: check === 'open' ? 3 : null,
    retry_in_s: null,
    refused: false,
  };
}

/** The sharing sample turned into one demo state; null for an unknown name. */
export function demoStatus(sharing: R.RelayStatus, state: string): R.RelayStatus | null {
  const s = structuredClone(sharing);
  const off = (blocked: R.RelayBlock[]): R.RelayStatus => ({ ...s, publisher: { state: 'off' }, frames_sent: 0, blocked_by: blocked, preview: null });
  switch (state) {
    case 'sharing':
      return s;
    case 'connecting':
    case 'waiting':
    case 'needs_sign_in':
    case 'replaced':
      return { ...s, publisher: { state } };
    case 'refused':
      return { ...s, publisher: { state: 'refused', reason: 'wrong room password' } };
    case 'unreachable':
      return { ...s, publisher: { state: 'unreachable', reason: 'the relay did not answer', retry_in_s: 8 } };
    case 'signing_in':
      return { ...off(['signed_out']), sign_in: { ...s.sign_in, signed_in: false, name: null, expires: null, token_relay: null, in_progress: true } };
    case 'blocked':
      return { ...off(['not_live', 'no_door']), door: null };
    case 'other_relay':
      return { ...off(['signed_out']), sign_in: { ...s.sign_in, signed_in: false, name: null, expires: null, token_relay: 'https://relay.example.net' } };
    // Set up, not started.
    case 'ready':
      return { ...off(['relay_off']), settings: { ...s.settings, enabled: false } };
    // Left on in 1.x: switched off by the update, asked once.
    case 'was_on':
      return { ...off(['relay_off']), settings: { ...s.settings, enabled: false }, was_on: true };
    case 'signed_out':
      return { ...off(['signed_out']), sign_in: { ...s.sign_in, signed_in: false, name: null, expires: null, token_relay: null } };
    case 'sign_in_refused':
      return { ...off(['signed_out']), sign_in: { ...s.sign_in, signed_in: false, name: null, expires: null, token_relay: null, error: 'the sign-in was not allowed in the browser: try again, or ask who runs the relay' } };
    case 'waiting_game':
      return off(['not_live']);
    // After a relaunch: both switches off, the room filled in, the question asked.
    case 'ask':
    case 'ask_checking':
    case 'ask_unreachable':
    case 'ask_game_back': {
      const check: R.RelayAskCheck = state === 'ask_checking' ? 'checking' : state === 'ask_unreachable' ? 'unreachable' : 'answers';
      const base = off(['relay_off']);
      return { ...base, settings: { ...s.settings, room: ASK_ROOM, enabled: false, team: false }, ask: demoAsk(s, check, state === 'ask_game_back' ? 'game_back' : 'launch') };
    }
    // Reconnected, and the relay refused the room.
    // A relay with room ids answered `GET /rooms` (room_old: an older relay, as `ask`).
    case 'room_open':
    case 'room_other':
    case 'room_gone':
    case 'room_old': {
      const check: R.RelayAskCheck = state === 'room_open' ? 'open' : state === 'room_other' ? 'other_room' : state === 'room_gone' ? 'not_listed' : 'answers';
      const base = off(['relay_off']);
      return { ...base, settings: { ...s.settings, room: ASK_ROOM, enabled: false, team: false }, ask: demoAsk(s, check) };
    }
    // After Reconnect the relay refused the room from last time (close 4409).
    case 'room_refused':
      return { ...s, settings: { ...s.settings, room: ASK_ROOM, team: true }, publisher: { state: 'refused', reason: 'another room has this name now' }, ask: { ...demoAsk(s, 'other_room'), share: false, team: false, refused: true } };
    case 'ask_closed':
      return { ...s, settings: { ...s.settings, room: ASK_ROOM, team: true }, publisher: { state: 'refused', reason: 'wrong room or password' }, ask: { ...demoAsk(s, 'closed'), share: false, team: false } };
    // The game is closed: the clock counts down.
    case 'counting':
      return { ...off(['not_live']), settings: { ...s.settings, room: ASK_ROOM, team: true }, leave: { state: 'counting', left_s: 7 * 60 - 20, after_min: 10 } };
    case 'stayed':
      return { ...off(['not_live']), settings: { ...s.settings, room: ASK_ROOM, team: true }, leave: { state: 'stayed' } };
    case 'left':
      return { ...off(['relay_off', 'not_live']), settings: { ...s.settings, room: ASK_ROOM, enabled: false, team: false }, leave: { state: 'left', after_min: 10 } };
    default:
      return null;
  }
}

export interface RelayMockCtx {
  fail(code: T.ErrorCode, message: string): never;
  log(message: string): void;
  /** Live telemetry's switch. */
  telemetryOn(): boolean;
  /** The relay is a plugin the user installs (`?relayplugin=`): which demo, and its package's state now. */
  slot?: { demo: RelayPluginDemo; state(): string };
  /** Something changed: the Plugins row follows. */
  changed?(): void;
}

type H<A, Rs> = (args: A) => Rs | Promise<Rs>;
export interface RelayHandlers {
  relay_status: H<Record<string, never>, R.RelayStatus>;
  set_relay_settings: H<{ req: R.RelaySettingsRequest }, R.RelayStatus>;
  relay_sign_in: H<Record<string, never>, R.RelayStatus>;
  relay_cancel_sign_in: H<Record<string, never>, R.RelayStatus>;
  relay_paste_token: H<{ req: R.RelayTokenRequest }, R.RelayStatus>;
  relay_sign_out: H<Record<string, never>, R.RelayStatus>;
  relay_retry: H<Record<string, never>, R.RelayStatus>;
  relay_parse_link: H<{ req: R.RelayLinkRequest }, R.RelayLinkCheck>;
  relay_accept_join: H<{ req: R.RelayLinkRequest }, R.RelayStatus>;
  relay_pending_link: H<Record<string, never>, R.RelayPendingLink | null>;
  relay_dismiss_link: H<Record<string, never>, null>;
  relay_team: H<Record<string, never>, R.RelayTeam>;
  relay_need_help: H<{ req: { on: boolean } }, R.RelayTeam>;
  relay_answer: H<{ req: { answer: R.RelayAnswer } }, R.RelayStatus>;
  relay_slot: H<Record<string, never>, R.RelaySlot>;
  relay_slot_answer: H<{ req: { answer: R.RelaySlotAnswer } }, R.RelaySlot>;
  relay_forget_saved: H<Record<string, never>, R.RelaySlot>;
  relay_check_address: H<Record<string, never>, R.RelayAddressNeed>;
  relay_confirm_address: H<{ req: R.RelayAddressNeed }, R.RelayStatus>;
}

const GROUPS: R.RelayGroup[] = ['ship', 'pilot', 'flight', 'location', 'crime', 'contract'];
const HIDDEN = new RegExp('[\\u00AD\\u0600-\\u0605\\u061C\\u06DD\\u070F\\u180E\\u200B-\\u200F\\u2028-\\u202E\\u2060-\\u206F\\uFEFF]');
// eslint-disable-next-line no-control-regex
const CONTROL = /[\u0000-\u001F\u007F-\u009F]/;

/** `display_label`: 1 to 32 bytes, no control or hidden format characters. */
export function label(input: string): string | null {
  const s = input.trim();
  const bytes = new TextEncoder().encode(s).length;
  return s && bytes <= 32 && !CONTROL.test(s) && !HIDDEN.test(s) ? s : null;
}

type Addr = { origin: string; host: string };

/** `RelayAddress::parse_setting` / `parse_link_origin` in short: the origin, or why not. */
export function parseAddress(input: string, link = false): Addr | { error: string } {
  const s = input.trim();
  if (!s) return { error: 'enter the relay address' };
  let u: URL;
  try {
    u = new URL(s);
  } catch {
    return { error: 'this is not a web address' };
  }
  const secure = link ? ['https:'] : ['https:', 'wss:'];
  const plain = link ? ['http:'] : ['http:', 'ws:'];
  if (![...secure, ...plain].includes(u.protocol)) return { error: 'the address must start with wss:// or https://' };
  if (u.username || u.password) return { error: 'the address must not contain a user name or password' };
  if (u.pathname !== '/' && u.pathname !== '') return { error: "enter the relay's address only, without a path (for example wss://relay.example.org)" };
  if (u.search) return { error: 'the address must not contain a query (?...)' };
  if (u.hash) return { error: 'the address must not contain a fragment (#...)' };
  if (!u.hostname) return { error: 'the address has no host' };
  const loopback = u.hostname === 'localhost' || u.hostname === '127.0.0.1' || u.hostname === '[::1]';
  const isPlain = plain.includes(u.protocol);
  if (isPlain && !loopback) return { error: 'an unencrypted address (ws:// or http://) is only allowed for this computer' };
  const port = u.port ? `:${u.port}` : '';
  const host = u.hostname.toLowerCase();
  return { origin: `${isPlain ? 'http' : 'https'}://${host}${port}`, host };
}

const refusal = (reason: R.RelayLinkRefusalReason, message: string): R.RelayLinkCheck => ({ join: null, refused: { reason, message } });

/** `parse_join_link`: the link's relay, room and invite, or the refusal. */
export function parseJoinLink(link: string): { relay: Addr; room: string; invite: string } | R.RelayLinkCheck {
  const s = link.trim();
  let u: URL;
  try {
    u = new URL(s);
  } catch {
    return refusal('not_a_join_link', 'this is not a Star Org Codex relay join link');
  }
  if (s.length > 2048 || u.protocol !== 'starorg-codex:' || u.hostname.toLowerCase() !== 'relay' || u.port || u.username || u.password || u.pathname !== '/join' || u.hash) {
    return refusal('not_a_join_link', 'this is not a Star Org Codex relay join link');
  }
  const names: Record<string, string> = { v: 'version', relay: 'relay address', room: 'room', invite: 'invite code' };
  const got: Record<string, string> = {};
  for (const [k, v] of u.searchParams) {
    if (!(k in names)) continue;
    if (k in got) return refusal('duplicate', `the link names the ${names[k]} twice`);
    got[k] = v;
  }
  if (got.v === undefined) return refusal('missing', 'the link has no version');
  if (got.v !== '1') return refusal('unsupported_version', 'this link needs a newer version of the app');
  if (got.relay === undefined) return refusal('missing', 'the link has no relay address');
  const relay = parseAddress(got.relay, true);
  if ('error' in relay) return refusal('bad_relay', `the relay address in the link is not usable: ${relay.error}`);
  if (got.room === undefined) return refusal('missing', 'the link has no room');
  const room = label(got.room);
  if (!room) return refusal('bad_room', 'the room name in the link is not usable');
  if (got.invite === undefined) return refusal('missing', 'the link has no invite code');
  if (!/^[0-9a-fA-F]{32}$/.test(got.invite)) return refusal('bad_invite', 'the invite code in the link is not usable');
  return { relay, room, invite: got.invite.toLowerCase() };
}

/** Whether `g` really sends with these switches (on, sends data, and what it needs is on). */
function sends(groups: R.RelayGroups, info: R.RelayGroupInfo): boolean {
  return groups[info.group] && info.sends_data && (info.requires === null || groups[info.requires]);
}

/** `relay_team` with nobody to show. */
function emptyTeam(): R.RelayTeam {
  return { link: 'off', me: null, count: 0, members: [], fleet: [], target: null, squads: [], my_squad: null, help: { ready: false, left_s: null, place: null, system: null, why_off: 'not_sharing' } };
}

export function createRelayMock(data: RelayMockData, ctx: RelayMockCtx) {
  if (data.demo === 'unavailable' && data.unavailable) return createUnavailableRelayMock(data.unavailable, ctx);
  let demo = data.sharing ? (data.demo ? demoStatus(data.sharing, data.demo) : data.demoSharing ? data.sharing : null) : null;
  let settings: R.RelaySettings = structuredClone(data.status.settings);
  let plugin = !data.pluginOff;
  /** The kept door: for this origin and room only. Never the value here. */
  let door: { origin: string; room: string; kind: R.RelayDoorKind } | null = null;
  /** The kept sign-in: its relay and claims only. */
  let token: { origin: string; name: string; expires: number } | null = null;
  let signInError: string | null = null;
  const listeners = new Set<(e: R.RelayEvent) => void>();
  const linkListeners = new Set<() => void>();
  const teamListeners = new Set<() => void>();
  const askListeners = new Set<() => void>();
  /**
   * The game-closed clock, as the Rust host: the mock's stream is never the game, so it runs from
   * the click that turned sharing or See my team on (ms), until the time is up or Stay connected.
   */
  let leaveSince: number | null = null;
  let stayed = false;
  let leftAfter: number | null = null;
  /** The user's own call for help ends at (ms). */
  let helpUntil = 0;
  /** The join link "that opened the app": held only, like the Rust side (no expiry here). */
  let pending: string | null = data.pendingLink ?? null;
  const groupInfo = data.status.groups;

  function addr(): Addr | null {
    const a = parseAddress(settings.address);
    return 'error' in a ? null : a;
  }

  /** With the plugin off: what the settings say, no relay part. */
  function hidden(): R.RelayStatus {
    const a = addr();
    return { ...structuredClone(data.status), plugin: false, was_on: false, settings: { ...structuredClone(settings), enabled: false }, origin: a?.origin ?? null, host: a?.host ?? null, door: null, blocked_by: [], groups: [], preview: null, never_sent: [], ask: null, leave: null };
  }

  /** As the app: every command but an accepted link is refused while the plugin is off. */
  function needPlugin(): void {
    if (!plugin || !ready()) ctx.fail('invalid', 'The Telemetry relay is off. Turn it on in Settings > Add-ons > Plugins.');
  }

  function setPlugin(on: boolean): void {
    leaveDemo();
    settings = { ...settings, enabled: false };
    plugin = on;
    emit();
  }

  /** The plugin's package may run (always, where the relay is built in). */
  const ready = (): boolean => !ctx.slot || ctx.slot.state() === 'ready';

  function status(): R.RelayStatus {
    if (!plugin || !ready()) return hidden();
    const a = addr();
    const room = label(settings.room);
    const telemetryOn = ctx.telemetryOn();
    const groups = groupInfo.map((g) => ({ ...g, on: settings.groups[g.group], sends: sends(settings.groups, g) }));
    const blocked: R.RelayBlock[] = [];
    if (!telemetryOn) blocked.push('telemetry_off');
    blocked.push('not_live'); // the mock's stream is not the game
    if (!settings.enabled) blocked.push('relay_off');
    if (!a) blocked.push('no_address');
    if (!room) blocked.push('no_room');
    if (!groups.some((g) => g.sends)) blocked.push('no_groups');
    const haveDoor = !!(a && room && door && door.origin === a.origin && door.room === room);
    if (a && room && !haveDoor) blocked.push('no_door');
    const signed = !!(a && token && token.origin === a.origin);
    if (a && !signed) blocked.push('signed_out');
    const parsed = settings.address ? parseAddress(settings.address) : null;
    return {
      available: true,
      plugin: true,
      was_on: false,
      settings: structuredClone(settings),
      address_error: parsed && 'error' in parsed ? parsed.error : null,
      origin: a?.origin ?? null,
      host: a?.host ?? null,
      door: haveDoor ? door!.kind : null,
      sign_in: {
        signed_in: signed,
        name: signed ? token!.name : null,
        expires: signed ? token!.expires : null,
        token_relay: a && token ? token.origin : null,
        in_progress: false,
        checking: false,
        error: signInError,
      },
      telemetry_on: telemetryOn,
      live: false,
      publisher: { state: 'off' },
      frames_sent: 0,
      blocked_by: blocked,
      groups,
      preview: null,
      never_sent: [...data.status.never_sent],
      team: { on: settings.team, mode: 'off', link: 'off' },
      ask: null,
      leave: leaveState(),
    };
  }

  /** The clock's state; once the time is up the room is left as with Stop sharing. */
  function leaveState(): R.RelayLeave | null {
    const after = settings.leave_after_min;
    if (!(settings.enabled || settings.team)) return leftAfter !== null ? { state: 'left', after_min: leftAfter } : null;
    if (after === null || leaveSince === null) return null;
    if (stayed) return { state: 'stayed' };
    const left = Math.ceil((leaveSince + after * 60_000 - Date.now()) / 1000);
    if (left > 0) return { state: 'counting', left_s: left, after_min: after };
    settings = { ...settings, enabled: false, team: false };
    leaveSince = null;
    leftAfter = after;
    ctx.log(`Telemetry relay: left the room (the game was closed for ${after} minutes); the relay sign-in is kept`);
    return { state: 'left', after_min: after };
  }

  /** A switch turned on (or both off): the clock starts again from now (or stops). */
  function followSwitches(before: R.RelaySettings): void {
    const was = before.enabled || before.team;
    const now = settings.enabled || settings.team;
    if (now && !was) {
      leaveSince = Date.now();
      stayed = false;
      leftAfter = null;
    } else if (!now) {
      leaveSince = null;
      stayed = false;
    }
  }

  /** As the Rust host: sharing is on and the link names another relay or room. */
  function turnsSharingOff(j: { relay: Addr; room: string }): boolean {
    const a = addr();
    return settings.enabled && !(a && a.origin === j.relay.origin && label(settings.room) === label(j.room));
  }

  /** See my team on: the made-up teammates; off: nobody. */
  function team(): R.RelayTeam {
    const on = plugin && (demo ? demo.settings.team : settings.team);
    if (ctx.slot?.state() === 'not_installed') return { ...emptyTeam(), help: { ...emptyTeam().help, why_off: 'no_plugin' } };
    if (!on || !ready() || !data.team) return emptyTeam();
    const left = Math.ceil((helpUntil - Date.now()) / 1000);
    const t = structuredClone(data.team);
    return { ...t, help: { ...t.help, left_s: left > 0 ? left : null } };
  }

  function emit(): void {
    for (const cb of teamListeners) cb();
    for (const cb of listeners) cb({ publisher: { state: 'off' }, frames_sent: 0 });
    ctx.changed?.();
  }

  /** A change ends the demo; its password and sign-in stay, as they would in the app. */
  function leaveDemo(): void {
    if (!demo) return;
    settings = structuredClone(demo.settings);
    if (demo.origin && demo.door) door = { origin: demo.origin, room: demo.settings.room, kind: demo.door };
    if (demo.origin && demo.sign_in.signed_in) token = { origin: demo.origin, name: demo.sign_in.name ?? 'Test Pilot', expires: demo.sign_in.expires ?? 0 };
    demo = null;
  }

  function requireAddr(what: string): Addr {
    const a = addr();
    if (!a) ctx.fail('invalid', `Enter the relay address before ${what}.`);
    return a!;
  }

  const slotHandlers = relaySlotHandlers(
    ctx.slot
      ? {
          demo: ctx.slot.demo,
          state: ctx.slot.state,
          address: () => (demo ?? { settings }).settings.address,
          fill: (address, room) => {
            leaveDemo();
            settings = { ...settings, address, room, enabled: false, team: false, groups: { ...settings.groups, ship: true, flight: true } };
            door = { origin: address, room, kind: 'password' };
            token = { origin: address, name: 'Test Pilot', expires: 4102444800 };
            emit();
          },
          forget: () => {
            leaveDemo();
            settings = { ...settings, enabled: false, team: false };
            door = null;
            token = null;
            emit();
          },
          clearAddress: () => {
            leaveDemo();
            settings = { ...settings, address: '', room: '' };
            emit();
          },
          status: () => handlers.relay_status({}) as R.RelayStatus,
          fail: (c, m) => ctx.fail(c, m),
        }
      : null,
  );

  const handlers: RelayHandlers = {
    ...slotHandlers,
    relay_status: () => (demo && plugin && ready() ? structuredClone(demo) : status()),
    set_relay_settings: ({ req }) => {
      needPlugin();
      leaveDemo();
      const s = req.settings;
      let origin = '';
      if (s.address.trim()) {
        const a = parseAddress(s.address);
        if ('error' in a) ctx.fail('invalid', `Relay address: ${a.error}.`);
        else origin = a.origin;
      }
      let room = '';
      if (s.room.trim()) {
        const r = label(s.room);
        if (!r) ctx.fail('invalid', 'Room: 1 to 32 characters, without control or invisible characters.');
        room = r!;
      }
      let member: string | null = null;
      if (s.member_name && s.member_name.trim()) {
        member = label(s.member_name);
        if (!member) ctx.fail('invalid', 'Name in the room: 1 to 32 characters, without control or invisible characters.');
      }
      if (req.password && (!origin || !room)) ctx.fail('invalid', 'Enter the relay address and the room before the room password.');
      const groups = Object.fromEntries(GROUPS.map((g) => [g, !!s.groups[g]])) as unknown as R.RelayGroups;
      const before = settings;
      if (req.password === '') door = null;
      else if (req.password) {
        door = { origin, room, kind: 'password' };
        ctx.log('Telemetry relay: room password saved');
      }
      // As the app: another relay never starts by itself.
      const moved = before.enabled && !!before.address && before.address !== origin;
      settings = {
        enabled: s.enabled && !moved,
        address: origin,
        room,
        member_name: member,
        groups,
        team: !!s.team && !(before.team && before.address !== origin),
        on_start: s.on_start === 'reconnect' ? 'reconnect' : 'ask',
        leave_after_min: s.leave_after_min === null || s.leave_after_min === 0 ? null : Math.min(15, Math.max(5, Math.round(s.leave_after_min ?? 10))),
      };
      followSwitches(before);
      if (before.enabled && !settings.enabled) {
        ctx.log('Telemetry relay: sharing off; the relay sign-in is kept');
      } else if (!before.enabled && settings.enabled) {
        ctx.log(`Telemetry relay: sharing on (groups: ${GROUPS.filter((g) => groups[g]).join(', ')})`);
      }
      emit();
      return status();
    },
    relay_sign_in: () => {
      needPlugin();
      leaveDemo();
      const a = requireAddr('signing in');
      token = { origin: a.origin, name: 'Test Pilot', expires: 4102444800 };
      signInError = null;
      ctx.log(`Telemetry relay: signed in to ${a.host} as Test Pilot`);
      emit();
      return status();
    },
    relay_cancel_sign_in: () => {
      leaveDemo();
      emit();
      return status();
    },
    relay_paste_token: ({ req }) => {
      needPlugin();
      const a = requireAddr('the token');
      const t = req.token.trim().replace(/^Bearer\s+/, '');
      const parts = t.split('.');
      if (!t) ctx.fail('invalid', 'Token: the token is empty.');
      if (parts.length !== 3 || parts.some((p) => !/^[A-Za-z0-9_-]+$/.test(p))) ctx.fail('invalid', 'Token: this is not a relay client token.');
      let claims: { name?: string; exp?: number; typ?: string } = {};
      try {
        claims = JSON.parse(atob(parts[1].replace(/-/g, '+').replace(/_/g, '/')));
      } catch {
        ctx.fail('invalid', 'Token: this is not a relay client token.');
      }
      if (claims.typ !== undefined && claims.typ !== 'client') ctx.fail('invalid', 'Token: this is a browser session token, not a client token.');
      if (claims.exp && claims.exp * 1000 <= Date.now()) ctx.fail('invalid', "Token: it has expired; copy a new one from the relay's page.");
      token = { origin: a.origin, name: label(claims.name ?? '') ?? 'Test Pilot', expires: claims.exp ?? 0 };
      signInError = null;
      ctx.log(`Telemetry relay: token for ${a.host} saved`);
      return status();
    },
    relay_sign_out: () => {
      needPlugin();
      leaveDemo();
      token = null;
      settings = { ...settings, enabled: false };
      emit();
      ctx.log('Telemetry relay: signed out');
      return status();
    },
    relay_retry: () => (demo ? structuredClone(demo) : status()),
    relay_parse_link: ({ req }) => {
      const j = parseJoinLink(req.link);
      if ('refused' in j) return j;
      if (ctx.slot && !ready()) {
        return ctx.slot.state() === 'not_installed'
          ? refusal('needs_plugin', 'This link needs the Telemetry relay plugin. Install it in Settings > Add-ons > Plugins, then open the link again.')
          : refusal('plugin_not_ready', 'The Telemetry relay plugin cannot run now: Stopped by StarOrg: a security problem was found in this version.');
      }
      const a = addr();
      return {
        join: {
          relay: j.relay.origin,
          host: j.relay.host,
          room: j.room,
          has_invite: true,
          sends: groupInfo.filter((g) => sends(settings.groups, g)).map((g) => g.group),
          replaces: a && a.origin !== j.relay.origin ? a.origin : null,
          turns_sharing_off: turnsSharingOff(j),
          turns_plugin_on: !plugin,
          signed_in: !!(token && token.origin === j.relay.origin),
        },
        refused: null,
      };
    },
    relay_accept_join: ({ req }) => {
      const j = parseJoinLink(req.link);
      if ('refused' in j) ctx.fail('invalid', (j as R.RelayLinkCheck).refused!.message);
      const ok = j as { relay: Addr; room: string };
      const paused = turnsSharingOff(ok);
      const a = addr();
      const blind = !(a && a.origin === ok.relay.origin && label(settings.room) === label(ok.room));
      plugin = true;
      door = { origin: ok.relay.origin, room: ok.room, kind: 'invite' };
      // Only the address and the room: the groups and the sign-in stay as they are. The switch
      // is never turned on; it is turned off when the link moves sharing to another room.
      settings = { ...settings, address: ok.relay.origin, room: ok.room, enabled: paused ? false : settings.enabled, team: settings.team && !blind };
      ctx.log(
        paused
          ? `Telemetry relay: join link accepted for ${ok.relay.host}; sharing was turned off until you turn it on for the new room`
          : `Telemetry relay: join link accepted for ${ok.relay.host} (nothing was turned on)`,
      );
      return status();
    },
    relay_pending_link: () => {
      const link = pending;
      // As the app: it stays pending while the plugin is missing.
      if (link !== null && ctx.slot && !ready()) return { link, check: handlers.relay_parse_link({ req: { link } }) as R.RelayLinkCheck };
      pending = null;
      if (link === null) return null;
      return { link, check: handlers.relay_parse_link({ req: { link } }) as R.RelayLinkCheck };
    },
    relay_dismiss_link: () => {
      pending = null;
      return null;
    },
    relay_team: team,
    relay_need_help: ({ req }) => {
      needPlugin();
      const t = team();
      if (req.on && !t.help.ready) ctx.fail('invalid', `${HELP_OFF[t.help.why_off ?? 'not_sharing'] ?? HELP_OFF.not_sharing}.`);
      helpUntil = req.on ? Date.now() + 120_000 : 0;
      for (const cb of teamListeners) cb();
      return team();
    },
    // As the Rust host on a demo's question or clock (the plain mock never asks: its stream is
    // not the game, so nothing was ever on to ask about).
    relay_answer: ({ req }) => {
      needPlugin();
      if (!demo) {
        if (req.answer === 'reconnect') ctx.fail('invalid', 'There is nothing to reconnect to.');
        if (req.answer === 'stay_connected' && leaveSince !== null) stayed = true;
        if (req.answer === 'dismiss') leftAfter = null;
        for (const cb of askListeners) cb();
        return status();
      }
      const d = demo;
      const ask = d.ask;
      switch (req.answer) {
        case 'reconnect':
          if (!ask || ask.check === 'closed' || ask.check === 'not_listed') ctx.fail('invalid', 'There is nothing to reconnect to.');
          demo = { ...d, ask: null, leave: null, settings: { ...d.settings, enabled: d.settings.enabled || ask!.share, team: d.settings.team || ask!.team }, blocked_by: ['not_live'] };
          ctx.log(`Telemetry relay: reconnecting (${ask!.share && ask!.team ? 'sharing and See my team' : ask!.share ? 'sharing' : 'See my team'})`);
          break;
        case 'not_now':
          demo = { ...d, ask: null };
          ctx.log('Telemetry relay: not reconnected; asked again at the next start');
          break;
        case 'try_again':
          if (ask && ask.check !== 'closed' && !ask.refused) demo = { ...d, ask: { ...ask, check: 'answers', reason: null, retry_in_s: null } };
          break;
        case 'dismiss':
          demo = ask?.check === 'closed' || ask?.check === 'not_listed' || ask?.refused ? { ...d, ask: null, leave: null, publisher: { state: 'off' }, settings: { ...d.settings, enabled: false, team: false }, blocked_by: ['relay_off', 'not_live'] } : { ...d, ask: null, leave: null };
          break;
        case 'stay_connected':
          if (d.leave?.state === 'counting') demo = { ...d, leave: { state: 'stayed' } };
          ctx.log('Telemetry relay: staying in the room while the game is closed');
          break;
      }
      for (const cb of askListeners) cb();
      return structuredClone(demo!);
    },
  };

  return {
    /** The plugin's switch in the Plugins list. */
    setPlugin,
    handlers,
    onRelay(cb: (e: R.RelayEvent) => void): () => void {
      listeners.add(cb);
      return () => listeners.delete(cb);
    },
    /** Never fired by itself: a link cannot reach the browser mock (use `?relaylink=1`). */
    onRelayLink(cb: () => void): () => void {
      linkListeners.add(cb);
      return () => linkListeners.delete(cb);
    },
    onRelayTeam(cb: () => void): () => void {
      teamListeners.add(cb);
      return () => teamListeners.delete(cb);
    },
    onRelayAsk(cb: () => void): () => void {
      askListeners.add(cb);
      return () => askListeners.delete(cb);
    },
    /** For tests: a link "opens the app" while it runs (held, then the event; `null`: the
     *  event only, as for a link fetched already). */
    deliverLink(link: string | null): void {
      if (link !== null) pending = link;
      for (const cb of linkListeners) cb();
    },
  };
}

/** A build without the relay: the same answers as the Rust host with `available: false`. */
function createUnavailableRelayMock(unavailable: R.RelayStatus, ctx: RelayMockCtx) {
  const st = (): R.RelayStatus => structuredClone(unavailable);
  const refuse = (): never => ctx.fail('not-implemented', RELAY_NOT_AVAILABLE);
  const handlers: RelayHandlers = {
    ...relaySlotHandlers(null),
    relay_status: st,
    set_relay_settings: refuse,
    relay_sign_in: refuse,
    relay_cancel_sign_in: st,
    relay_paste_token: refuse,
    relay_sign_out: refuse,
    relay_retry: st,
    relay_parse_link: () => ({ join: null, refused: { reason: 'not_available', message: RELAY_NOT_AVAILABLE } }),
    relay_accept_join: refuse,
    relay_pending_link: () => null,
    relay_dismiss_link: () => null,
    relay_team: refuse,
    relay_need_help: refuse,
    relay_answer: refuse,
  };
  return {
    setPlugin(_on: boolean): void {},
    handlers,
    onRelay(_cb: (e: R.RelayEvent) => void): () => void {
      return () => {};
    },
    onRelayLink(_cb: () => void): () => void {
      return () => {};
    },
    onRelayTeam(_cb: () => void): () => void {
      return () => {};
    },
    onRelayAsk(_cb: () => void): () => void {
      return () => {};
    },
    deliverLink(_link: string | null): void {},
  };
}
