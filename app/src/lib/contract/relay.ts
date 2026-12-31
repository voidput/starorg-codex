/**
 * Telemetry relay: types mirrored from app/src-tauri/src/contract/relay.rs (and the
 * starorg-relay shapes it re-exports) plus the client calls. Re-exported by types.ts.
 *
 * Off by default. Nothing is sent unless Live telemetry streams the game, the relay switch is
 * on, a valid address, a room with its password or invite and a sign-in to that relay are
 * there, and at least one data group that sends something is on (`blocked_by` says what is
 * missing). The client token and the room password or invite stay in the OS keyring: this
 * side only ever sees `{signed_in, name, expires}`. A `starorg-codex://relay/join` link only
 * prefills a dialog: `relay_accept_join` (after the user confirmed) saves its address and
 * room and keeps its invite; it turns nothing on and never signs in.
 */
import { call } from './client';
import type { TelemetryJson } from './telemetry';

/** Event name of `RelayEvent`. */
export const RELAY_EVENT = 'relay';

/** Event name of "a join link is waiting" (no payload): a `starorg-codex://relay/join` link
 *  reached the app (the window was brought to the front). Fetch it with
 *  `relayApi.pendingLink()` and open the confirm dialog. */
export const RELAY_LINK_EVENT = 'relay-link';

/** Event name of "the reconnect question or the leave clock changed" (no payload): read
 *  `relayApi.status()` again. */
export const RELAY_ASK_EVENT = 'relay-ask';

/** Event name of "the team changed" (no payload, at most five times a second): ask with
 *  `relayApi.team()`. */
export const RELAY_TEAM_EVENT = 'relay-team';

export type RelayGroup = 'ship' | 'pilot' | 'flight' | 'location' | 'crime' | 'contract';

/** The data group switches (every one off by default). */
export interface RelayGroups {
  ship: boolean;
  pilot: boolean;
  flight: boolean;
  location: boolean;
  crime: boolean;
  contract: boolean;
}

/** `config.toml` `[relay]`. */
export interface RelaySettings {
  enabled: boolean;
  /** As saved: `https://host[:port]`; '' for none. */
  address: string;
  /** '' for none. */
  room: string;
  /** null: the sign-in's name. */
  member_name: string | null;
  groups: RelayGroups;
  /** See my team: receive the room's teammates (off by default, apart from sharing). */
  team: boolean;
  /** "When the app starts": ask before reconnecting to the last room (default), or reconnect by itself. */
  on_start: RelayOnStart;
  /** Leave the room once the game has been closed this many minutes (5 to 15); null: never. */
  leave_after_min: number | null;
}

export type RelayOnStart = 'ask' | 'reconnect';

/** Why the app asks: the app was started again, or the game came back after the app left the room. */
export type RelayAskWhy = 'launch' | 'game_back';

/**
 * What was checked without joining: only whether the relay server answers (a room cannot be
 * asked about without joining it). `closed`: after Reconnect the relay refused the room.
 */
/**
 * `open`, `other_room`, `not_listed` and `sign_in` come from `GET /rooms` on a relay with room
 * ids (unreleased relay side: the shapes may still change); older relays give `answers`.
 */
export type RelayAskCheck = 'checking' | 'answers' | 'unreachable' | 'closed' | 'open' | 'other_room' | 'not_listed' | 'sign_in';

/** "Reconnect?" after a launch, or after the game came back. */
export interface RelayAsk {
  why: RelayAskWhy;
  check: RelayAskCheck;
  room: string;
  host: string;
  /** What Reconnect turns on again. */
  share: boolean;
  team: boolean;
  /** Why the relay could not be reached. */
  reason: string | null;
  /** A sign-in for this relay is kept on this PC (nothing sent to find out). */
  signed_in: boolean;
  /** Accounts in the room (`check: open`). */
  online: number | null;
  /** The relay asked to wait this long before it is asked again (Retry-After). */
  retry_in_s: number | null;
  /** `other_room` came from the relay refusing the room from last time (close 4409). */
  refused: boolean;
}

/** The game is closed and the app leaves the room soon, the user chose to stay, or it has left. */
export type RelayLeave =
  | { state: 'counting'; left_s: number; after_min: number }
  | { state: 'stayed' }
  | { state: 'left'; after_min: number };

export type RelayAnswer = 'reconnect' | 'not_now' | 'dismiss' | 'try_again' | 'stay_connected';

export interface RelaySettingsRequest {
  settings: RelaySettings;
  /** The room password: null keeps the saved one (or the invite), '' removes it, other text replaces it. */
  password: string | null;
}

export type RelayDoorKind = 'password' | 'invite';

/** The sign-in from the token's claims; never the token. */
export interface RelaySignIn {
  signed_in: boolean;
  name: string | null;
  /** Unix seconds. */
  expires: number | null;
  /** The relay origin a kept token belongs to (also when it is not the one in Settings). */
  token_relay: string | null;
  /** A browser sign-in is waiting. */
  in_progress: boolean;
  /** The keyring is being read for another step now (it may show an unlock prompt): the sign-in and room door are not known yet. */
  checking: boolean;
  /** Why the last sign-in or renewal failed. */
  error: string | null;
}

/** Why nothing is sent now, in the order the user would fix them. */
export type RelayBlock = 'telemetry_off' | 'not_live' | 'relay_off' | 'no_address' | 'no_room' | 'no_groups' | 'no_door' | 'signed_out';

export interface RelayGroupInfo {
  group: RelayGroup;
  on: boolean;
  /** Really sends now (on, sends data in this version, and what it needs is on too). */
  sends: boolean;
  /** False for crime and contract: they send nothing yet, even when on. */
  sends_data: boolean;
  /** Sends only together with this group (flight needs ship). */
  requires: RelayGroup | null;
  /** Every field it sends, as `<kind>:<dotted path>`. */
  fields: string[];
}

/** The next messages as they would leave the PC (same filter). */
export interface RelayPreview {
  frame: { [k: string]: TelemetryJson } | null;
  signals: { [k: string]: TelemetryJson } | null;
  session: { [k: string]: TelemetryJson } | null;
}

export type RelayPublisherState = 'off' | 'connecting' | 'waiting' | 'connected' | 'needs_sign_in' | 'replaced' | 'refused' | 'unreachable';

/** The connection to the relay. */
export type RelayPublisher =
  | { state: 'off' }
  | { state: 'connecting' }
  | { state: 'waiting' }
  | { state: 'connected'; room: string; member: string | null; members: number | null }
  | { state: 'needs_sign_in' }
  | { state: 'replaced' }
  | { state: 'refused'; reason: string }
  | { state: 'unreachable'; reason: string; retry_in_s: number };

export interface RelayStatus {
  /**
   * Sharing with a relay is part of this build (the app's `relay` cargo feature; in no
   * shipped build since 2.3). False: every other field is empty, commands that change something fail with
   * `not-implemented`, and the window shows no relay control at all.
   */
  available: boolean;
  /** The Telemetry relay plugin is on (its switch in the Plugins list). Off: only `settings`, `host` and `was_on` are filled and no relay part shows. */
  plugin: boolean;
  /** Sharing was on before an update and was switched off for it: ask once whether to start it again. Gone with the next change of the settings. */
  was_on: boolean;
  settings: RelaySettings;
  /** Why the saved address cannot be used (null when it can, or when it is empty). */
  address_error: string | null;
  origin: string | null;
  host: string | null;
  /** A password or invite for this relay and room is kept (never the value). */
  door: RelayDoorKind | null;
  sign_in: RelaySignIn;
  /** Live telemetry's own switch. */
  telemetry_on: boolean;
  /** A live stream of the game is connected (never the mock or a replay). */
  live: boolean;
  publisher: RelayPublisher;
  frames_sent: number;
  /** Empty while sharing. */
  blocked_by: RelayBlock[];
  groups: RelayGroupInfo[];
  /** null before any live data. */
  preview: RelayPreview | null;
  never_sent: string[];
  /** See my team; never a count or a name. */
  team: RelayTeamStatus;
  /** The reconnect question; null: nothing to ask. */
  ask: RelayAsk | null;
  /** The game-closed clock; null: none. */
  leave: RelayLeave | null;
}

export type RelayTeamLink = 'off' | 'connecting' | 'live' | 'lost' | 'unsupported';

export interface RelayTeamStatus {
  on: boolean;
  /** What the connection is for: `view` only receives, `pub_recv` shares and receives. */
  mode: 'off' | 'view' | 'pub_recv';
  /** `unsupported`: this relay cannot send to a connection that shares. */
  link: RelayTeamLink;
}

/** A teammate's row: `not_shared` neither ship nor pilot data, `waiting` nothing yet, `stale` 15 s without a word, `left` gone for less than a minute. */
export type RelayTeamRow = 'ship' | 'foot' | 'not_shared' | 'waiting' | 'stale' | 'left';
/** `downed` and `dead` by the game's own word; `down`: health reads 0 and the game did not say which. */
export type RelayLife = 'downed' | 'down' | 'dead';

/** A call for help still running, by the relay's clock. */
export interface RelayHelp {
  age_s: number;
  left_s: number;
  place: string | null;
  system: string | null;
}

/** One teammate. null is "not known" or "not shared", never 0; hull, shield, fuel, health and oxygen are 0 to 1. Names and places are other people's text: draw them as text only. */
export interface RelayTeamMember {
  name: string;
  me: boolean;
  host: boolean;
  row: RelayTeamRow;
  life: RelayLife | null;
  life_age_s: number | null;
  stale_s: number | null;
  shared: { ship: boolean; pilot: boolean; flight: boolean; location: boolean };
  ship_class: string | null;
  ship: string | null;
  hull: number | null;
  shield: number | null;
  fuel_h: number | null;
  fuel_q: number | null;
  health: number | null;
  oxygen: number | null;
  place: string | null;
  system: string | null;
  armistice: boolean | null;
  help: RelayHelp | null;
  /** The id of the member's squad (one of `RelayTeam.squads`); absent on a stream and from older builds. */
  squad?: string | null;
  /** The squad's lead, one a squad at most. */
  lead?: boolean;
}

/** One of the room's squads, from the relay's shared `squads` topic (docs/plans/specs/relay-squads.md). */
export interface RelayTeamSquad {
  id: string;
  name: string;
  type: 'command' | 'flight' | 'ground' | 'support' | 'logistics';
  /** The id of the squad it reports to; null at the top. */
  parent: string | null;
  depth: number;
  /** Its members in the room, also those beyond the rows handed on; null: not known. */
  members?: number | null;
  /** Its lead, when in the room. */
  lead?: string | null;
}

/** The room's priority target. */
export interface RelayTeamTarget {
  id: string;
  status: 'hostile' | 'friendly' | 'priority' | 'neutral' | null;
  by: string | null;
  age_s: number;
}

/** `relay_team`: teammate data, in memory only. Never store, log or send it on. Ages are seconds at the moment of the answer. */
export interface RelayTeam {
  link: RelayTeamLink;
  /** The own name in the room; null while only receiving. */
  me: string | null;
  /** Members in the room, 64 at most. */
  count: number;
  /** At most 12, in party order. */
  members: RelayTeamMember[];
  /** Indexes into `members`, in fleet order (worst hull first). */
  fleet: number[];
  target: RelayTeamTarget | null;
  /** At most 16, in the order of the relay's Fleet view; absent or empty: the room has none (and on a stream). */
  squads?: RelayTeamSquad[];
  /** The own squad's id. */
  my_squad?: string | null;
  /** The Need help key: whether a press would go out now, the seconds the own call still runs, the names it carries, and why a press would not call (null while it would; absent from older builds). */
  help: { ready: boolean; left_s: number | null; place: string | null; system: string | null; why_off?: RelayHelpOff | null };
}

/** Why Need help cannot call now (`HelpOff` in contract/relay.rs). */
export type RelayHelpOff = 'not_sharing' | 'blocked' | 'not_connected' | 'sign_in' | 'replaced' | 'refused' | 'unsupported' | 'no_plugin';

/** Payload of `RELAY_EVENT`. */
export interface RelayEvent {
  publisher: RelayPublisher;
  frames_sent: number;
}

export interface RelayTokenRequest {
  token: string;
}

export interface RelayLinkRequest {
  link: string;
}

/** A join link for the confirm dialog (never the invite code). */
export interface RelayJoinView {
  relay: string;
  host: string;
  room: string;
  has_invite: boolean;
  /** The groups that would send once sharing is on (the link changes none of them). */
  sends: RelayGroup[];
  /** The address in Settings now, when the link would replace a different one. */
  replaces: string | null;
  /** Sharing is on now and the link names another relay or room: accepting turns sharing off,
   *  so nothing goes to the new room until the user turns it on again. */
  turns_sharing_off: boolean;
  /** The Telemetry relay plugin is off: accepting turns it on (never sharing). */
  turns_plugin_on: boolean;
  signed_in: boolean;
}

/** `not_available`: a build without the relay refuses every link. `needs_plugin`: the Telemetry
 *  relay plugin has to be installed first; `plugin_not_ready`: it is, but may not run now. */
export type RelayLinkRefusalReason = 'not_a_join_link' | 'unsupported_version' | 'missing' | 'duplicate' | 'bad_relay' | 'bad_room' | 'bad_invite' | 'not_available' | 'needs_plugin' | 'plugin_not_ready';

export interface RelayLinkRefusal {
  reason: RelayLinkRefusalReason;
  message: string;
}

/** One of the two is set. */
export interface RelayLinkCheck {
  join: RelayJoinView | null;
  refused: RelayLinkRefusal | null;
}

/** `relay_pending_link`: the join link that opened the app. Show `check` (never the invite
 *  code); `link` goes back to `acceptJoin` only after the user clicked Join. */
export interface RelayPendingLink {
  link: string;
  check: RelayLinkCheck;
}

/** `relay_slot`: the relay as a plugin the user installs, and what 2.0 to 2.2 left on this PC. All false where the relay is built in or not there. */
export interface RelaySlot {
  slot: boolean;
  /** Show the note that the relay is a plugin now. Once. */
  note: boolean;
  /** Ask "Use your saved relay settings?". Once. `relay` is the host. */
  import: { relay: string; room: string } | null;
  /** Offer "Remove saved relay sign-in"; nobody looked into the keyring. */
  saved_sign_in: boolean;
  /** The sign-in of 2.0 to 2.2 could not be removed from the keyring. */
  left_in_keyring: boolean;
}

/** `use_saved` takes the settings and the sign-in over, never sharing or See my team; `forget_address` only after an uninstall. */
export type RelaySlotAnswer = 'note_seen' | 'use_saved' | 'start_fresh' | 'forget_address';

/** The saved relay is on the user's own network (`private`) or on this PC (`loopback`), and they have not allowed that yet. */
export interface RelayAddressNeed {
  origin: string;
  private: boolean;
  loopback: boolean;
}

export interface RelayCommandMap {
  relay_status: [Record<string, never>, RelayStatus];
  set_relay_settings: [{ req: RelaySettingsRequest }, RelayStatus];
  relay_sign_in: [Record<string, never>, RelayStatus];
  relay_cancel_sign_in: [Record<string, never>, RelayStatus];
  relay_paste_token: [{ req: RelayTokenRequest }, RelayStatus];
  relay_sign_out: [Record<string, never>, RelayStatus];
  relay_retry: [Record<string, never>, RelayStatus];
  relay_parse_link: [{ req: RelayLinkRequest }, RelayLinkCheck];
  relay_accept_join: [{ req: RelayLinkRequest }, RelayStatus];
  relay_pending_link: [Record<string, never>, RelayPendingLink | null];
  relay_dismiss_link: [Record<string, never>, null];
  relay_team: [Record<string, never>, RelayTeam];
  relay_need_help: [{ req: { on: boolean } }, RelayTeam];
  relay_answer: [{ req: { answer: RelayAnswer } }, RelayStatus];
  relay_slot: [Record<string, never>, RelaySlot];
  relay_slot_answer: [{ req: { answer: RelaySlotAnswer } }, RelaySlot];
  relay_forget_saved: [Record<string, never>, RelaySlot];
  relay_check_address: [Record<string, never>, RelayAddressNeed];
  relay_confirm_address: [{ req: RelayAddressNeed }, RelayStatus];
}

/** Same order as `RELAY_COMMAND_NAMES` in contract/relay.rs (a Rust test compares them). */
export const RELAY_COMMANDS = [
  'relay_status',
  'set_relay_settings',
  'relay_sign_in',
  'relay_cancel_sign_in',
  'relay_paste_token',
  'relay_sign_out',
  'relay_retry',
  'relay_parse_link',
  'relay_accept_join',
  'relay_pending_link',
  'relay_dismiss_link',
  'relay_team',
  'relay_need_help',
  'relay_answer',
  'relay_slot',
  'relay_slot_answer',
  'relay_forget_saved',
  'relay_check_address',
  'relay_confirm_address',
] as const satisfies readonly (keyof RelayCommandMap)[];

const none = {} as Record<string, never>;

export const relayApi = {
  status: () => call('relay_status', none),
  /** Saves `[relay]` (and the room password, kept in the keyring). Switching off forgets the sign-in. */
  setSettings: (req: RelaySettingsRequest) => call('set_relay_settings', { req }),
  /** The relay's Discord sign-in in the system browser; resolves when it is done (or cancelled: code `cancelled`). */
  signIn: () => call('relay_sign_in', none),
  cancelSignIn: () => call('relay_cancel_sign_in', none),
  /** The fallback: a client token copied from the relay's page. */
  pasteToken: (token: string) => call('relay_paste_token', { req: { token } }),
  signOut: () => call('relay_sign_out', none),
  retry: () => call('relay_retry', none),
  /** For the confirm dialog; changes nothing. */
  parseLink: (link: string) => call('relay_parse_link', { req: { link } }),
  /** Only after the user confirmed the dialog. Turns nothing on. */
  acceptJoin: (link: string) => call('relay_accept_join', { req: { link } }),
  /** The join link that opened the app, cleared; null when none is waiting (or it is older
   *  than 10 minutes). Call on mount and on `RELAY_LINK_EVENT`. Changes nothing else. */
  pendingLink: () => call('relay_pending_link', none),
  /** Forget a waiting link without fetching it. */
  dismissLink: () => call('relay_dismiss_link', none),
  /** The teammates now; empty while See my team is off. */
  team: () => call('relay_team', none),
  /** Only from the user's own press: call for help (your place by name goes to the room), or take it back. */
  needHelp: (on: boolean) => call('relay_need_help', { req: { on } }),
  /** The answer to the reconnect question (Reconnect, Not now, Dismiss, Try again), or Stay connected. */
  answer: (answer: RelayAnswer) => call('relay_answer', { req: { answer } }),
};

/** Where the relay is a plugin to install (contract/relay_slot.rs). Apart from [`relayApi`], which the cockpit windows load. */
export const relaySlotApi = {
  slot: () => call('relay_slot', none),
  answerSlot: (answer: RelaySlotAnswer) => call('relay_slot_answer', { req: { answer } }),
  /** "Remove saved relay sign-in": needs no plugin, ends sharing. */
  forgetSaved: () => call('relay_forget_saved', none),
  /** Looks the saved relay's name up; connects to nothing. */
  checkAddress: () => call('relay_check_address', none),
  /** Only after the user allowed exactly what `checkAddress` named. */
  confirmAddress: (need: RelayAddressNeed) => call('relay_confirm_address', { req: need }),
};
