/**
 * Telemetry relay (experimental; docs/plans/specs/telemetry-relay.md): the Settings card's,
 * the join dialog's and the Live telemetry indicator's logic, kept out of the components so node
 * can test it. Plain sentences only; the backend (contract/relay.ts) decides what is sent.
 */
import type { RelayBlock, RelayGroup, RelayGroupInfo, RelayGroups, RelayLinkCheck, RelayPendingLink, RelayPreview, RelayAsk, RelayLeave, RelayOnStart, RelayPublisher, RelayStatus } from './contract/relay';
import type { StatusTone } from './format';

/**
 * Sharing with a relay is part of this build (`RelayStatus.available`; no shipped build since 2.3
 * has it). Fails closed: no status yet, or one without the field, counts as not available, so no
 * relay control or relay sentence shows until the backend said it may.
 */
export function relayAvailable(s: Pick<RelayStatus, 'available'> | null | undefined): boolean {
  return s?.available === true;
}

/** The Settings card's anchor (Settings → Advanced → Experimental → Share with a relay). */
export const RELAY_SECTION = 'telemetry-relay';

export const RELAY_GROUPS: RelayGroup[] = ['ship', 'pilot', 'flight', 'location', 'crime', 'contract'];

export const GROUP_LABEL: Record<RelayGroup, string> = {
  ship: 'Ship',
  pilot: 'Pilot',
  flight: 'Flight',
  location: 'Location',
  crime: 'CrimeStat',
  contract: 'Tracked contract',
};

export const GROUP_HINT: Record<RelayGroup, string> = {
  ship: 'Your ship type and name, hull, shields, power and fuel.',
  pilot: 'Your health, oxygen, heart rate and seat. While See my team is on, also whether you are down, incapacitated or dead.',
  flight: 'Speed, boost, master mode, landed and landing gear.',
  location: 'The star system and the zone you are in. Needs "Read Game.log events" on.',
  crime: 'Your CrimeStat.',
  contract: 'The name of the contract you track.',
};

/** Sentence for a group that sends nothing in this version. */
export const NOT_SENDING_YET = 'Nothing is sent for this yet.';

/** Shown before the first enable (and kept short while on). */
export const RELAY_WARNING = "The relay's operator and everyone in the room can read everything you send, and see your Discord user id and server nickname.";

/** What a join link does, in the dialog. */
export const JOIN_ONLY_FILLS = 'Accepting only fills in the address and room. It does not turn on sharing or choose any data.';

/** Why nothing is sent, one sentence each. */
export const BLOCK_TEXT: Record<RelayBlock, string> = {
  telemetry_off: 'Live telemetry is off: turn it on in Settings > Add-ons > Plugins.',
  not_live: 'The game is not streaming: open the Live telemetry page while you play.',
  relay_off: 'Sharing is off.',
  no_address: 'Enter the relay address.',
  no_room: 'Enter the room.',
  no_groups: 'Choose at least one kind of data to send.',
  no_door: 'Enter the room password, or join from an invite link.',
  signed_out: 'Sign in to this relay.',
};

/** The app's own reason (starorg_relay `OTHER_ROOM_REASON`), not words of the relay. */
const OTHER_ROOM = 'another room has this name now';
/** Closes 4410 and 4402, in the app's own words (starorg_share `final_reason`): whole sentences, and a retry seldom helps. */
const OVER: readonly string[] = ['The room has ended.', 'The relay needs a new permission for this room. Ask who runs it.'];

export interface PublisherView {
  tone: StatusTone;
  /** A few words, for a badge. */
  label: string;
  /** One plain sentence. */
  sentence: string;
  /** The state waits for the user: show Retry. */
  retry: boolean;
  /** The state needs a new sign-in. */
  signIn: boolean;
}

/** The connection, as a badge and a sentence. */
export function publisherView(p: RelayPublisher): PublisherView {
  switch (p.state) {
    case 'off':
      return { tone: 'muted', label: 'Not sharing', sentence: 'Nothing is being sent.', retry: false, signIn: false };
    case 'connecting':
      return { tone: 'info', label: 'Connecting', sentence: 'Connecting to the relay.', retry: false, signIn: false };
    case 'waiting':
      return { tone: 'info', label: 'Waiting', sentence: "In the room's lobby: waiting for someone in the room to let you in.", retry: false, signIn: false };
    case 'connected':
      return { tone: 'success', label: `Sharing to ${p.room}`, sentence: `Sharing to the room ${p.room}${p.member ? ` as ${p.member}` : ''}.`, retry: false, signIn: false };
    case 'needs_sign_in':
      return { tone: 'warning', label: 'Sign in again', sentence: 'The relay needs you to sign in again. Nothing is sent until you do.', retry: false, signIn: true };
    case 'replaced':
      return { tone: 'warning', label: 'Replaced', sentence: 'Another connection with your account and name took over. Nothing is sent from here until you retry.', retry: true, signIn: false };
    case 'refused':
      return { tone: 'destructive', label: 'Refused', sentence: OVER.includes(p.reason) ? p.reason : p.reason === OTHER_ROOM ? 'The relay refused the connection: another room has this name now. Check the room, then retry.' : `The relay refused the connection. The relay says: ${p.reason}. Check the room and its password, then retry.`, retry: true, signIn: false };
    case 'unreachable':
      return { tone: 'warning', label: 'Cannot reach the relay', sentence: `Cannot reach the relay: ${p.reason}. Trying again in ${p.retry_in_s} s.`, retry: true, signIn: false };
  }
}

/** Shown with the See my team switch: what it does and who sees the user. */
export const TEAM_NOTE =
  "Shows your teammates in the panel parts Party, Fleet list, Called target and Need help. It connects to your relay's room while the game streams, also without sharing: then nothing of your game is sent, but everyone in the room sees you there, with your Discord user id and server nickname. Teammates' data stays in memory and is gone when you stop.";
/** The one thing that is sent more with it (shown only while sharing). */
export const TEAM_LIFE_NOTE = 'While you share Pilot, your team also sees when you are down, incapacitated or dead.';

type TeamStatus = Pick<RelayStatus, 'publisher' | 'blocked_by' | 'team'>;

/** The connection is there to see the team alone: nothing is sent over it. */
const viewOnly = (s: Pick<RelayStatus, 'team'>): boolean => s.team?.mode === 'view';

/** The connection as sharing sees it: one that only receives is no sharing, its trouble is. */
function sharingState(s: Pick<RelayStatus, 'publisher' | 'team'>): RelayPublisher {
  return viewOnly(s) && ['connecting', 'waiting', 'connected'].includes(s.publisher.state) ? { state: 'off' } : s.publisher;
}

/** See my team's own line under its switch; null while it is off. */
export function teamStatus(s: TeamStatus): { tone: StatusTone; label: string; sentence: string } | null {
  if (!s.team?.on) return null;
  const p = s.publisher;
  if (s.team.link === 'unsupported') return { tone: 'warning', label: 'Not from this relay', sentence: 'This relay does not send teammates to an app that shares. Stop sharing to see your team.' };
  if (p.state === 'waiting' || p.state === 'refused' || p.state === 'unreachable' || p.state === 'needs_sign_in' || p.state === 'replaced') {
    const v = publisherView(p);
    return { tone: v.tone, label: v.label, sentence: v.sentence };
  }
  if (s.team.link === 'live') return { tone: 'success', label: viewOnly(s) ? 'Seeing your team, not sharing' : 'Seeing your team', sentence: viewOnly(s) ? 'Connected to your room. Nothing of your game is sent.' : 'Connected to your room.' };
  if (s.team.link === 'lost') return { tone: 'warning', label: 'Link lost', sentence: 'The link to your room is lost. Connecting again by itself.' };
  if (s.team.link === 'connecting' || p.state === 'connecting') return { tone: 'info', label: 'Connecting', sentence: 'Connecting to your room.' };
  // Neither sharing nor a kind of data is needed to see the team. What the user fills in comes first.
  const left = (Array.isArray(s.blocked_by) ? s.blocked_by : []).filter((b) => b !== 'relay_off' && b !== 'no_groups');
  const block = setupBlock(left) ?? left[0];
  return { tone: 'warning', label: 'Not connected', sentence: block ? BLOCK_TEXT[block] : 'Not connected to your room yet.' };
}

/**
 * The card's status line: the connection when it runs, else why nothing is sent (the first
 * thing to fix, in the backend's order). `blocked` is null while the relay is off.
 */
export function statusSentence(s: Pick<RelayStatus, 'publisher' | 'blocked_by' | 'settings' | 'team'>): { view: PublisherView; blocked: RelayBlock[] } {
  const publisher = sharingState(s);
  const view = publisherView(publisher);
  const blocked = Array.isArray(s.blocked_by) ? s.blocked_by.filter((b) => b !== 'relay_off') : [];
  if (publisher.state !== 'off' || !s.settings.enabled) return { view, blocked: publisher.state === 'off' ? blocked : [] };
  return { view: { ...view, sentence: blocked.length ? `Nothing is sent yet. ${BLOCK_TEXT[blocked[0]!]}` : view.sentence }, blocked };
}

/** What the user fills in before sharing can send (not the game or the switch itself). */
const SETUP_BLOCKS: ReadonlySet<RelayBlock> = new Set<RelayBlock>(['no_address', 'no_room', 'no_door', 'signed_out', 'no_groups']);

/** The first thing to fill in before Start sharing (backend order), or null when all is there. */
export function setupBlock(blocked: RelayBlock[] | null | undefined): RelayBlock | null {
  return (Array.isArray(blocked) ? blocked.find((b) => SETUP_BLOCKS.has(b)) : undefined) ?? null;
}

/**
 * The user has to sign in (again): no sign-in for this relay, or the relay no longer takes the
 * one kept here (`needs_sign_in`; the kept one still names its account then). Not while the
 * keyring is read.
 */
export function signInNeeded(s: Pick<RelayStatus, 'sign_in'> & Partial<Pick<RelayStatus, 'publisher'>>): boolean {
  if (s.publisher?.state === 'needs_sign_in') return true;
  return !s.sign_in.signed_in && !s.sign_in.checking;
}

/** The relay's parts show: it is in this build and its plugin is on. Fails closed, as [`relayAvailable`]. */
export function relayOn(s: Pick<RelayStatus, 'available' | 'plugin'> | null | undefined): boolean {
  return relayAvailable(s) && s?.plugin === true;
}

/** A setup block in a few words, for "Still needed: …" under Start sharing. */
export const NEED_WORD: Record<RelayBlock, string> = {
  telemetry_off: 'Live telemetry on',
  not_live: 'the game streaming',
  relay_off: 'sharing on',
  no_address: 'relay address',
  no_room: 'room',
  no_door: 'room password or invite',
  signed_out: 'sign-in',
  no_groups: 'at least one kind of data',
};

/** Everything to fill in before Start sharing (backend order), not the game or the switch itself. */
export function setupNeeds(blocked: RelayBlock[] | null | undefined): RelayBlock[] {
  return Array.isArray(blocked) ? blocked.filter((b) => SETUP_BLOCKS.has(b)) : [];
}

/** "Still needed: relay address, room." for the drawer's footer; null when nothing is missing. */
export function needsText(blocked: RelayBlock[] | null | undefined): string | null {
  const n = setupNeeds(blocked);
  return n.length ? `Still needed: ${n.map((b) => NEED_WORD[b]).join(', ')}.` : null;
}

/**
 * The toast for a Sign out the backend answered with an error. With the relay in this build, the
 * backend answers an error only after it signed out and stopped sharing: the sign-in could not be
 * removed from the keyring or the app folder, or the sign-out mark could not be saved (then a
 * keyring this session cannot reach may still hold it). The message says which. Only "not
 * available" is no sign-out.
 */
export function signOutFailure(e: { code: string; message: string }): { tone: 'warning' | 'error'; title: string; detail: string } {
  if (e.code === 'not-implemented') return { tone: 'error', title: 'Not signed out', detail: e.message };
  return { tone: 'warning', title: 'Signed out, but the sign-in may still be on this computer', detail: e.message };
}

/**
 * The sign-in and the room's password or invite are not known yet: the backend is reading the
 * keyring for another step (`sign_in.checking`; an unlock prompt may be open). Nothing may say
 * "not signed in" or "no password" meanwhile.
 */
export function keyringChecking(s: Pick<RelayStatus, 'sign_in'> | null | undefined): boolean {
  return !!s?.sign_in.checking;
}

/**
 * The drawer's three steps, each done or not: join (address, room, password or invite), sign in,
 * data chosen. `null`: not known while the keyring is being read ([`keyringChecking`]).
 */
export function relaySteps(s: (Pick<RelayStatus, 'origin' | 'settings' | 'door' | 'sign_in' | 'groups'> & Partial<Pick<RelayStatus, 'publisher'>>) | null): { join: boolean | null; signIn: boolean | null; data: boolean } {
  if (!s) return { join: false, signIn: false, data: false };
  const checking = keyringChecking(s);
  const placed = !!s.origin && !!s.settings.room;
  return {
    join: placed && !!s.door ? true : placed && checking ? null : false,
    signIn: s.sign_in.signed_in ? !signInNeeded(s) : checking ? null : false,
    data: Array.isArray(s.groups) && s.groups.some((g) => g.sends),
  };
}

/**
 * The relay host live data goes to while sharing is on with at least one kind of data chosen,
 * else null (nothing leaves the PC through the relay). For Settings' privacy lines.
 */
export function relaySendsTo(s: Pick<RelayStatus, 'available' | 'settings' | 'groups' | 'host'> | null | undefined): string | null {
  if (!relayAvailable(s) || !s?.settings.enabled || !Array.isArray(s.groups) || !s.groups.some((g) => g.sends)) return null;
  return s.host || 'your relay';
}

/**
 * Which privacy note the Live telemetry page shows: `local` (nothing leaves this PC; also every
 * build without the relay), `sharing` (the chosen data goes to the relay) or `nothing_chosen`
 * (sharing is on but no kind of data is chosen).
 */
export function sharingNote(s: Pick<RelayStatus, 'available' | 'settings' | 'groups'> | null | undefined): 'local' | 'sharing' | 'nothing_chosen' {
  if (!relayAvailable(s) || !s?.settings.enabled) return 'local';
  return Array.isArray(s.groups) && s.groups.some((g) => g.sends) ? 'sharing' : 'nothing_chosen';
}

/** The answers a reconnect question offers, in order (the first one is the main action). */
export type AskAction = 'reconnect' | 'not_now' | 'dismiss' | 'try_again';

export const ASK_LABEL: Record<AskAction, string> = {
  reconnect: 'Reconnect',
  not_now: 'Not now',
  dismiss: 'Dismiss',
  try_again: 'Try again',
};

/** What Reconnect turns on again, in words. */
function askWhat(a: Pick<RelayAsk, 'share' | 'team'>): string {
  if (a.share && a.team) return 'sharing and See my team, with the same kinds of data';
  if (a.share) return 'sharing, with the same kinds of data';
  return 'See my team';
}

export interface AskView {
  tone: StatusTone;
  title: string;
  detail: string;
  /** In order of the buttons. */
  actions: AskAction[];
  /** The main action (a filled button, the toast's button); none when no answer is safe by default. */
  primary: AskAction | null;
  labels: Record<AskAction, string>;
}

/**
 * The reconnect question as the Live telemetry page and the toast show it. It says only what was
 * checked. An older relay is asked only whether it answers, so then it never says the room is
 * open. A relay with room ids lists the account's own open rooms (`GET /rooms`): open with the id
 * from last time, another room of that name now, or not listed. A room refused after Reconnect
 * reads as closed, or (close 4409) as another room of that name.
 */
export function askView(a: RelayAsk | null | undefined): AskView | null {
  if (!a) return null;
  const room = `Room \u201c${a.room}\u201d`;
  const signIn = a.signed_in ? '' : ' Sign in again first: no sign-in for this relay is kept on this PC.';
  const back = a.why === 'game_back' ? 'The game is running again. ' : '';
  const v = (tone: StatusTone, title: string, detail: string, actions: AskAction[], primary: AskAction | null = actions[0] ?? null, labels: Partial<Record<AskAction, string>> = {}): AskView => ({
    tone,
    title,
    detail,
    actions,
    primary,
    labels: { ...ASK_LABEL, ...labels },
  });
  switch (a.check) {
    case 'checking':
      return v('info', `${back}${room} was on when the app last closed.`, `Checking whether ${a.host} answers. Nothing joins the room until you choose.`, ['not_now'], null);
    case 'answers':
      return v('info', `${back}${room}: reconnect?`, `${a.host} answers. Whether the room is still open shows only once you join. Reconnect turns on ${askWhat(a)}.${signIn}`, ['reconnect', 'not_now']);
    case 'open': {
      const n = a.online ?? 0;
      return v('info', `${back}${room} is open, ${n} online. Reconnect?`, `${a.host} lists it among your open rooms. Reconnect turns on ${askWhat(a)}.`, ['reconnect', 'not_now']);
    }
    case 'other_room':
      return a.refused
        ? v(
            'warning',
            `A different room uses the name \u201c${a.room}\u201d now.`,
            `${a.host} did not let you back in: the room you were in has closed, and another room has its name. Nothing is sent. Join it only if you know it is yours; Dismiss stops sharing and See my team.`,
            ['dismiss', 'reconnect'],
            null,
            { reconnect: 'Join the new room' },
          )
        : v(
            'warning',
            `${back}A different room uses the name \u201c${a.room}\u201d now.`,
            `The room you were in has closed, and ${a.host} lists another room of that name. Joining puts you in that other room, with whoever runs it. Nothing joins until you choose.`,
            ['not_now', 'reconnect'],
            null,
            { reconnect: 'Join the new room' },
          );
    case 'not_listed':
      return v('warning', `${room} is closed, or you are no longer in it.`, `${a.host} does not list it among your open rooms. Nothing was tried and nothing is sent.`, ['dismiss']);
    case 'sign_in':
      return v('warning', `${back}${room}: sign in again to check.`, `${a.host} did not take the sign-in kept on this PC, so whether the room is open is not known. Sign in again in the relay settings, then Try again.`, ['try_again', 'not_now'], null);
    case 'unreachable': {
      const wait = a.retry_in_s ? ` The relay asks to wait: try again in ${a.retry_in_s} s.` : '';
      return v('warning', `Cannot reach ${a.host}.`, `${a.reason ? `${sentenceCase(a.reason)}. ` : ''}${room} was not joined.${wait}`, ['try_again', 'not_now']);
    }
    case 'closed':
      return v('warning', `${room} has closed.`, 'The relay did not let you back in: the room is gone or its password changed. Nothing is sent.', ['dismiss']);
  }
}

/** What a toast for the question stands for: one per question and check result (not while checking). */
export function askToastKey(a: RelayAsk | null | undefined): string | null {
  return a && a.check !== 'checking' ? `${a.why}:${a.room}:${a.check}` : null;
}

function sentenceCase(t: string): string {
  return t ? t[0]!.toUpperCase() + t.slice(1) : t;
}

/** Minutes left, rounded up ("in 1 min" until the very end). */
export function minutesLeft(seconds: number): number {
  return Math.max(1, Math.ceil(seconds / 60));
}

/** The game-closed clock as the status line shows it; `stay`: offer Stay connected. */
export function leaveView(l: RelayLeave | null | undefined): { tone: StatusTone; label: string; sentence: string; stay: boolean } | null {
  if (!l) return null;
  switch (l.state) {
    case 'counting':
      return { tone: 'warning', label: 'Game closed', sentence: `Game closed. Leaving the room in ${minutesLeft(l.left_s)} min.`, stay: true };
    case 'stayed':
      return { tone: 'info', label: 'Game closed', sentence: 'Game closed. You stay in the room until you stop sharing.', stay: false };
    case 'left':
      return { tone: 'muted', label: 'Left the room', sentence: `Left the room: the game was closed for ${l.after_min} minutes.`, stay: false };
  }
}

/** "When the app starts". */
export const ON_START_OPTIONS: { id: RelayOnStart; label: string }[] = [
  { id: 'ask', label: 'Ask before reconnecting to the last room' },
  { id: 'reconnect', label: 'Reconnect by myself' },
];
export const ON_START_HINT = 'If you were in a room when the app closed. Asking checks only that the relay answers; nothing joins the room until you choose.';

/** "Leave the room when the game has been closed for": 5, 10, 15 minutes or never; a hand-edited value in range shows as its own choice. */
export function leaveOptions(current: number | null): { id: string; label: string }[] {
  const base = [5, 10, 15];
  const mins = current !== null && !base.includes(current) ? [...base, current].sort((a, b) => a - b) : base;
  return [...mins.map((m) => ({ id: String(m), label: `${m} minutes` })), { id: 'never', label: 'Never' }];
}
export const LEAVE_HINT = 'Sharing and See my team stop then, as with Stop sharing; you stay signed in. When the game starts again, the app asks before it reconnects.';

/** Docked beside the page from this width of the screen's area (px), else over it with a dimmed page. */
export const DRAWER_DOCK_MIN = 1100;
/** The drawer's width (px); never wider than the area. */
export const DRAWER_WIDTH = 440;

export function drawerMode(areaWidth: number): 'dock' | 'overlay' {
  return areaWidth >= DRAWER_DOCK_MIN ? 'dock' : 'overlay';
}

/** The Live telemetry strip's indicator: only while sharing or See my team is on (and in this build). */
export function indicatorView(s: Pick<RelayStatus, 'available' | 'publisher' | 'blocked_by' | 'settings' | 'team'> | null): { tone: StatusTone; label: string; hint: string } | null {
  if (!s || !relayAvailable(s)) return null;
  if (!s.settings.enabled) {
    const t = teamStatus(s);
    return t && { tone: t.tone, label: t.tone === 'success' ? t.label : `Team: ${t.label.toLowerCase()}`, hint: t.sentence };
  }
  const { view, blocked } = statusSentence(s);
  if (sharingState(s).state === 'off') return { tone: blocked.length ? 'warning' : 'muted', label: 'Relay: not sharing', hint: view.sentence };
  if (s.publisher.state === 'connected') return { tone: 'success', label: `Sharing to ${s.publisher.room}`, hint: view.sentence };
  return { tone: view.tone, label: `Relay: ${view.label.toLowerCase()}`, hint: view.sentence };
}

export interface GroupRow {
  group: RelayGroup;
  label: string;
  hint: string;
  on: boolean;
  /** Sends nothing in this version: the switch is disabled. */
  disabled: boolean;
  /** Under the hint: the dependency or "nothing yet". */
  note: string | null;
  /** The note is a problem (on, but sends nothing because of the dependency). */
  warn: boolean;
  fields: string[];
}

/** One row per group, with the dependency spelled out (flight needs ship). */
export function groupRows(groups: RelayGroupInfo[] | null | undefined, on: RelayGroups): GroupRow[] {
  if (!Array.isArray(groups)) return [];
  return groups.map((g) => {
    const isOn = !!on[g.group];
    let note: string | null = null;
    let warn = false;
    if (!g.sends_data) note = NOT_SENDING_YET;
    else if (g.requires) {
      const need = GROUP_LABEL[g.requires];
      if (isOn && !on[g.requires]) {
        note = `Sends nothing until ${need} is on too.`;
        warn = true;
      } else note = `Sends only together with ${need}.`;
    }
    return {
      group: g.group,
      label: GROUP_LABEL[g.group] ?? g.group,
      hint: GROUP_HINT[g.group] ?? '',
      on: isOn,
      disabled: !g.sends_data,
      note,
      warn,
      fields: Array.isArray(g.fields) ? g.fields : [],
    };
  });
}

/** A field as `<kind>:<path>` split for display. */
export function fieldParts(f: string): { kind: string; path: string } {
  const i = f.indexOf(':');
  return i < 0 ? { kind: '', path: f } : { kind: f.slice(0, i), path: f.slice(i + 1) };
}

/** The "Next frame" block: each message that would go out, or the sentence why nothing would. */
export function previewBlocks(preview: RelayPreview | null | undefined, anySends: boolean): { empty: string } | { blocks: { kind: string; json: string }[] } {
  if (!anySends) return { empty: 'Nothing: no group is on.' };
  const blocks = preview ? (['frame', 'signals', 'session'] as const).filter((k) => preview[k] !== null && preview[k] !== undefined).map((k) => ({ kind: k, json: JSON.stringify(preview[k], null, 2) })) : [];
  if (!blocks.length) return { empty: 'Nothing yet: no live data from the game.' };
  return { blocks };
}

/** "until 3 Jan 2027, 14:05" for a sign-in's expiry (unix seconds). */
export function expiryText(expires: number | null | undefined, now = Date.now()): string | null {
  if (!expires) return null;
  const ms = expires * 1000;
  if (ms <= now) return 'expired';
  const d = new Date(ms);
  return `until ${d.toLocaleString(undefined, { day: 'numeric', month: 'short', year: 'numeric', hour: '2-digit', minute: '2-digit' })}`;
}

export type JoinModel =
  | { kind: 'refused'; message: string }
  | { kind: 'join'; host: string; relay: string; room: string; hasInvite: boolean; inviteText: string; replaces: string | null; replaceText: string | null; turnsSharingOff: boolean; pauseText: string | null; pluginText: string | null; sendsText: string };

/** In the dialog when sharing is on and the link names another relay or room. */
/** In the dialog while the plugin is off. */
export const JOIN_PLUGIN_ON = 'The Telemetry relay is off in Settings. Accepting also turns it on. It does not start sharing.';
export const JOIN_TURNS_OFF = 'Sharing is on now. Accepting turns it off, so nothing is sent to this room until you turn sharing on again.';

/** The confirm dialog's content from `relay_parse_link`. A refused link shows the reason only. */
export function joinModel(check: RelayLinkCheck): JoinModel {
  if (!check.join) {
    const m = check.refused?.message ?? 'this is not a Star Org Codex relay join link';
    return { kind: 'refused', message: `This link cannot be used: ${m}.` };
  }
  const j = check.join;
  const sends = Array.isArray(j.sends) ? j.sends : [];
  return {
    kind: 'join',
    host: j.host,
    relay: j.relay,
    room: j.room,
    hasInvite: j.has_invite,
    inviteText: j.has_invite ? 'Includes an invite to the room, so no password is needed. It is kept on this computer.' : 'No invite: you will need the room password.',
    replaces: j.replaces,
    replaceText: j.replaces ? `This replaces the relay you have now (${j.replaces}).` : null,
    turnsSharingOff: !!j.turns_sharing_off,
    pauseText: j.turns_sharing_off ? JOIN_TURNS_OFF : null,
    pluginText: j.turns_plugin_on ? JOIN_PLUGIN_ON : null,
    sendsText: sends.length ? `Once you turn sharing on, these are sent: ${sends.map((g) => GROUP_LABEL[g] ?? g).join(', ')}. The link changes none of them.` : 'No data is chosen. You pick what to send yourself.',
  };
}

/** The text pasted in "Join from a link": trimmed; anything else the backend refuses with a reason. */
export function cleanLink(text: string): string {
  return text.trim();
}

/** "Sharing with <host> was on before the update. Start it again?"; null when there is nothing to ask. */
export function wasOnText(s: Pick<RelayStatus, 'was_on' | 'settings' | 'host'> | null | undefined): string | null {
  return s?.was_on && !s.settings.enabled ? `Sharing with ${s.host ?? 'your relay'} was on before the update. Start it again?` : null;
}

/** The same while the plugin is off: turning it on comes first. */
export const WAS_ON_OFF = (host: string | null): string => `Sharing with ${host ?? 'your relay'} was on before the update. Turn the Telemetry relay on to start it again.`;

/** The pause between an answered join dialog and the next link's: a second click meant for the first never lands on it. */
export const JOIN_GAP_MS = 600;

/**
 * The join link in the confirm dialog, and the one that came while it was open. What the user
 * reads never changes under the pointer: a new link waits (the latest one only) until this one
 * is answered, then opens its own dialog after [`JOIN_GAP_MS`].
 */
export class JoinQueue<T> {
  private open: T | null = null;
  private next: T | null = null;
  private show: (j: T | null) => void;
  private later: (f: () => void) => void;

  constructor(show: (j: T | null) => void, later: (f: () => void) => void = (f) => void setTimeout(f, JOIN_GAP_MS)) {
    this.show = show;
    this.later = later;
  }

  /** A checked link arrived. */
  offer(j: T): void {
    if (this.open !== null || this.next !== null) {
      this.next = j;
      return;
    }
    this.open = j;
    this.show(j);
  }

  /** The dialog was answered (used, cancelled or closed). */
  done(): void {
    if (this.open === null) return;
    this.open = null;
    this.show(null);
    if (this.next === null) return;
    this.later(() => {
      const j = this.next;
      this.next = null;
      if (j !== null) this.offer(j);
    });
  }

  /** Another link waits for its own dialog. */
  get waiting(): boolean {
    return this.next !== null;
  }
}

/** Where join links that reached the app come from (`api.onRelayLink`, `relayApi.pendingLink`). */
export interface JoinLinkSource {
  pendingLink(): Promise<RelayPendingLink | null>;
  onRelayLink(cb: () => void): Promise<() => void>;
}

/**
 * Hand every join link that reaches the app to `open` (the confirm dialog): the one waiting
 * already (a cold start, where the event fired before the page loaded) and each one after it
 * (`relay-link`: a second start, or the OS opening the link while the app runs). Fetching
 * clears the waiting link, so the same link clicked again arrives again. Returns the stop
 * function. `open` only shows the dialog: nothing is saved before the user confirms.
 */
export function watchJoinLinks(src: JoinLinkSource, open: (p: RelayPendingLink) => void, fail: (e: unknown) => void = () => {}): () => void {
  let stopped = false;
  const fetch = async () => {
    try {
      const p = await src.pendingLink();
      if (p && !stopped) open(p);
    } catch (e) {
      if (!stopped) fail(e);
    }
  };
  const unlisten = src.onRelayLink(() => void fetch());
  // Listen first, then look: a link arriving in between is fetched by one of the two.
  void unlisten.then(() => fetch(), fail);
  return () => {
    stopped = true;
    void unlisten.then((u) => u()).catch(() => {});
  };
}

/**
 * Keeps a `relay_status` poll that was asked before a change from putting old settings back:
 * the store saves the whole `[relay]` table built from its last status, so a stale poll answer
 * followed by a second switch would undo the first one. Take a `ticket()` before asking; apply
 * the answer only if `fresh(ticket)`. Every change calls `begin()` before and `end()` after.
 */
export class StatusGate {
  private changes = 0;
  private running = 0;

  begin(): void {
    this.running++;
    this.changes++;
  }

  end(): void {
    this.running = Math.max(0, this.running - 1);
    this.changes++;
  }

  ticket(): number {
    return this.changes;
  }

  /** No change started or ended since `ticket`, and none runs now. */
  fresh(ticket: number): boolean {
    return this.running === 0 && ticket === this.changes;
  }
}
