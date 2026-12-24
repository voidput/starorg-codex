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
}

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
   * Sharing with a relay is part of this build (the app's `relay` cargo feature; on in every
   * shipped build). False: every other field is empty, commands that change something fail with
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
}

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

/** `not_available`: a build without the relay refuses every link. */
export type RelayLinkRefusalReason = 'not_a_join_link' | 'unsupported_version' | 'missing' | 'duplicate' | 'bad_relay' | 'bad_room' | 'bad_invite' | 'not_available';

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
};
