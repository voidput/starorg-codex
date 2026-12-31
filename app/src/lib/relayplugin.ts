/**
 * The telemetry relay's row in the Plugins list (components/settings/RelayPluginRow.svelte): what
 * it offers in each state and the question before sharing starts. Everything comes from the
 * relay's own status, as on the Sharing page, so the two cannot disagree. Pure, so node can test
 * it (tests/relayplugin.test.ts).
 */
import type { RelayStatus } from './contract/relay';
import type { ConfirmText } from './plugins';
import { GROUP_LABEL, RELAY_WARNING, needsText, relaySteps, publisherView, setupBlock, signInNeeded, teamStatus } from './relay.ts';

export type RelayAction = 'set_up' | 'start' | 'stop' | 'retry' | 'sign_in' | 'cancel_sign_in' | 'change_address' | 'choose_data' | 'check_room' | 'sign_out';

export const ACTION_LABEL: Record<RelayAction, string> = {
  set_up: 'Set up',
  start: 'Start sharing',
  stop: 'Stop sharing',
  retry: 'Try again',
  sign_in: 'Sign in with Discord',
  cancel_sign_in: 'Cancel sign-in',
  change_address: 'Change address',
  choose_data: 'Choose what is sent',
  check_room: 'Check room and password',
  sign_out: 'Sign out',
};

type RowStatus = Pick<RelayStatus, 'settings' | 'origin' | 'host' | 'sign_in' | 'publisher' | 'blocked_by' | 'groups' | 'team'>;

/** The row's buttons, the next step first. `waiting`: a browser sign-in is under way. */
export function rowActions(s: RowStatus, waiting: boolean): RelayAction[] {
  const out: RelayAction[] = [];
  const block = setupBlock(s.blocked_by);
  const signIn = !!s.origin && signInNeeded(s);
  if (waiting) out.push('cancel_sign_in');
  // Everything else is there: the sign-in is the next step, not the whole setup.
  else if (signIn && (!block || block === 'signed_out')) out.push('sign_in');
  else if (block) out.push('set_up');
  const view = publisherView(s.publisher);
  if (s.publisher.state === 'refused') out.push('check_room');
  if (view.retry) out.push('retry');
  if (s.settings.enabled) out.push('stop');
  else if (!block && !signIn && !waiting) out.push('start');
  if (s.origin) out.push('change_address', 'choose_data');
  if (s.sign_in.signed_in) out.push('sign_out');
  return out;
}

/** The kinds of data that would be sent, in words; null when none is chosen. */
export function sentText(s: Pick<RelayStatus, 'groups'>): string | null {
  const on = Array.isArray(s.groups) ? s.groups.filter((g) => g.sends).map((g) => GROUP_LABEL[g.group] ?? g.group) : [];
  return on.length ? on.join(', ') : null;
}

/** The sign-in in a few words. The user's own name shows here only, never in the plugin list itself. */
export function signInText(s: Pick<RelayStatus, 'sign_in'> & Partial<Pick<RelayStatus, 'publisher'>>, waiting: boolean): string {
  if (waiting) return 'Waiting for you to finish in your browser';
  if (s.sign_in.checking) return 'Checking the keyring';
  if (!s.sign_in.signed_in) return 'Not signed in';
  const as = s.sign_in.name ? `as ${s.sign_in.name}` : 'yes';
  return signInNeeded(s) ? `${as}, ended: sign in again` : as;
}

/**
 * What the row adds to the plugin's own state line: what is missing while it is off, the relay's
 * own words for a refusal, and the connection when Live telemetry's state hides it.
 */
export function rowNote(s: RowStatus, hidden: boolean): string | null {
  if (s.publisher.state === 'refused') return `The relay says: ${s.publisher.reason}.`;
  if (!s.settings.enabled) {
    // The row's own line tells about See my team; here only when it is hidden.
    if (s.settings.team) return hidden ? (teamStatus(s)?.sentence ?? null) : null;
    return needsText(s.blocked_by) ?? 'Ready. Nothing is sent until you start sharing.';
  }
  if (hidden && s.publisher.state !== 'off') return publisherView(s.publisher).sentence;
  return null;
}

/** The page's collapsible parts in the order they are filled in. */
export type RelayPart = 'join' | 'sign_in' | 'data';

/** The first part that still needs something, or null. What the keyring has not told yet is not missing. */
export function firstNeeded(s: Parameters<typeof relaySteps>[0]): RelayPart | null {
  const d = relaySteps(s);
  return d.join === false ? 'join' : d.signIn === false ? 'sign_in' : !d.data ? 'data' : null;
}

/** One line for each closed part. */
export function partSummary(s: RowStatus & Pick<RelayStatus, 'door'>, waiting: boolean): Record<RelayPart, string> {
  const room = s.settings.room;
  const door = s.door || s.sign_in.checking ? '' : ', no password or invite yet';
  const sign = signInText(s, waiting);
  return {
    join: !s.host ? 'No relay address yet' : room ? `${s.host}, room ${room}${door}` : `${s.host}, no room yet`,
    sign_in: sign.startsWith('as ') ? `Signed in ${sign}` : sign,
    data: sentText(s) ?? 'Nothing chosen yet',
  };
}

/** Switching the plugin off while it shares. */
export function offConfirm(s: Pick<RelayStatus, 'host'>): ConfirmText {
  return {
    title: 'Turn off the Telemetry relay?',
    lines: [`Sharing with ${s.host ?? 'the relay'} stops at once.`, 'The address, room, sign-in and your choices are kept.'],
    confirm: 'Turn off',
  };
}

/** The question before sharing starts: what is sent, to whom, who reads it. */
export function startConfirm(s: Pick<RelayStatus, 'host' | 'groups' | 'settings'>): ConfirmText {
  return {
    title: `Start sharing with ${s.host ?? 'the relay'}?`,
    lines: [`Sent to the room ${s.settings.room} while the game streams: ${sentText(s) ?? 'nothing'}.`, RELAY_WARNING, 'You can stop at any time. Stopping keeps your sign-in.'],
    confirm: 'Start sharing',
  };
}
