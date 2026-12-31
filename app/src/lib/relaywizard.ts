/**
 * The "Set up relay sharing" wizard's step logic (components/settings/RelayWizard.svelte,
 * docs/user-guide.md "Share with a relay"): which steps there are, which one is done, whether
 * Next is allowed and the plain sentence saying what is missing. Pure, so node can test it
 * (tests/relaywizard.test.ts).
 *
 * Five fixed steps: relay, room, sign-in, what to send, review. Each step saves through the
 * relay store when the user clicks Next; nothing here turns sharing on. Only the review step's
 * "Turn on sharing" does that (in the component). The sign-in step is skipped forward when the
 * user is already signed in to this relay.
 */
import type { RelayGroup, RelayGroupInfo, RelayGroups, RelayStatus } from './contract/relay';
import { GROUP_LABEL, signInNeeded } from './relay.ts';

export type WizardStep = 'relay' | 'room' | 'sign_in' | 'groups' | 'review';

export const WIZARD_STEPS: readonly WizardStep[] = ['relay', 'room', 'sign_in', 'groups', 'review'];

export const STEP_TITLE: Record<WizardStep, string> = {
  relay: 'Relay',
  room: 'Room',
  sign_in: 'Sign in',
  groups: 'What to send',
  review: 'Review',
};

/** What the user typed or switched and has not saved yet (Back keeps it). */
export interface WizardDraft {
  address: string;
  room: string;
  /** Never prefilled; cleared once saved. */
  password: string;
  member: string;
  groups: RelayGroups;
}

/** The parts of the relay status the step logic reads. */
export type WizardStatus = Pick<RelayStatus, 'settings' | 'origin' | 'host' | 'address_error' | 'door' | 'sign_in' | 'groups'> & Partial<Pick<RelayStatus, 'publisher'>>;

const ALL_OFF: RelayGroups = { ship: false, pilot: false, flight: false, location: false, crime: false, contract: false, shard: false };

/** The draft as the wizard opens: what is saved (every group off unless the user turned it on before), no password. */
export function initialDraft(s: Pick<RelayStatus, 'settings'> | null): WizardDraft {
  return {
    address: s?.settings.address ?? '',
    room: s?.settings.room ?? '',
    password: '',
    member: s?.settings.member_name ?? '',
    groups: { ...ALL_OFF, ...(s?.settings.groups ?? {}) },
  };
}

/** "Step 2 of 5: Room". */
export function stepLabel(step: WizardStep): string {
  return `Step ${WIZARD_STEPS.indexOf(step) + 1} of ${WIZARD_STEPS.length}: ${STEP_TITLE[step]}`;
}

/** The groups that would really send with these switches (on, sends data, and what it needs is on too). */
export function sendingGroups(info: RelayGroupInfo[] | null | undefined, on: RelayGroups): RelayGroup[] {
  if (!Array.isArray(info)) return [];
  return info.filter((g) => !!on[g.group] && g.sends_data && (g.requires === null || !!on[g.requires])).map((g) => g.group);
}

/** The draft relay and room are the saved ones, so a kept password or invite still belongs to them. */
export function doorKept(s: WizardStatus, d: WizardDraft): boolean {
  return !!s.door && d.room.trim() === s.settings.room && d.address.trim() === s.settings.address;
}

/**
 * The saved relay and room are in the draft, and whether a password or invite is kept for them
 * is not known yet: the backend is reading the keyring for another caller (`sign_in.checking`,
 * maybe behind an unlock prompt). Neither "kept" nor "missing" can be said then.
 */
export function doorChecking(s: WizardStatus, d: WizardDraft): boolean {
  return !!s.sign_in.checking && !s.door && d.room.trim() === s.settings.room && d.address.trim() === s.settings.address;
}

/** A pasted `starorg-codex://` join link rather than an address (the address field sends it to the link check). */
export function looksLikeJoinLink(text: string): boolean {
  return /^starorg-codex:/i.test(text.trim());
}

/**
 * Why Next is not allowed yet on this step, as one plain sentence; null when it is. Reads the
 * draft (what is typed) and the saved status (what the backend accepted).
 */
export function missingFor(step: WizardStep, s: WizardStatus | null, d: WizardDraft): string | null {
  if (!s) return 'Reading the relay settings…';
  switch (step) {
    case 'relay':
      if (!d.address.trim()) return 'Enter the relay address, or paste a join link to fill it in.';
      if (looksLikeJoinLink(d.address)) return 'This is a join link: check it below instead of using it as the address.';
      return null;
    case 'room':
      if (!s.origin) return 'Go back and enter a relay address that works first.';
      if (!d.room.trim()) return 'Enter the room name.';
      if (!d.password && doorChecking(s, d)) return 'Checking for a kept room password or invite: answer the keyring\'s unlock prompt if one is open.';
      if (!d.password && !doorKept(s, d)) return 'Enter the room password, or go back and use a join link with an invite.';
      return null;
    case 'sign_in':
      if (s.sign_in.in_progress) return 'Finish signing in in your browser, or cancel it.';
      if (s.sign_in.checking) return 'Checking the sign-in: answer the keyring\'s unlock prompt if one is open.';
      if (s.sign_in.signed_in && signInNeeded(s)) return 'Your sign-in has ended. Sign in again, with Discord or a pasted token.';
      if (!s.sign_in.signed_in) return 'Sign in to this relay, with Discord or a pasted token.';
      return null;
    case 'groups':
      if (!sendingGroups(s.groups, d.groups).length) return 'Turn on at least one kind of data to send.';
      return null;
    case 'review':
      return null;
  }
}

/** The step is complete in what is saved (for the stepper's marks and the review). */
export function stepDone(step: WizardStep, s: WizardStatus | null): boolean {
  if (!s) return false;
  switch (step) {
    case 'relay':
      return !!s.origin && !s.address_error;
    case 'room':
      return !!s.settings.room && !!s.door;
    case 'sign_in':
      return s.sign_in.signed_in && !signInNeeded(s);
    case 'groups':
      return sendingGroups(s.groups, s.settings.groups).length > 0;
    case 'review':
      return s.settings.enabled;
  }
}

/** The step after `step`: the sign-in is skipped when already signed in to this relay. Null after review. */
export function nextStep(step: WizardStep, s: WizardStatus | null): WizardStep | null {
  const i = WIZARD_STEPS.indexOf(step);
  let n = WIZARD_STEPS[i + 1] ?? null;
  if (n === 'sign_in' && s?.sign_in.signed_in && !signInNeeded(s) && !s.sign_in.in_progress) n = WIZARD_STEPS[i + 2] ?? null;
  return n;
}

/** Where "Set up" opens: the first step that is not done, else the review. */
export function firstMissingStep(s: WizardStatus | null): WizardStep {
  return WIZARD_STEPS.find((w) => w !== 'review' && !stepDone(w, s)) ?? 'review';
}

/** The step before `step` (Back); null on the first. Back never skips, so the sign-in can be seen and changed. */
export function prevStep(step: WizardStep): WizardStep | null {
  const i = WIZARD_STEPS.indexOf(step);
  return i > 0 ? WIZARD_STEPS[i - 1]! : null;
}

/** The relay is set up enough to say "Change relay setup": an address and a room are saved. */
export function isSetUp(s: Pick<RelayStatus, 'origin' | 'settings'> | null): boolean {
  return !!s?.origin && !!s.settings.room;
}

/** The entry button's words. */
export function entryLabel(s: Pick<RelayStatus, 'origin' | 'settings'> | null): string {
  return isSetUp(s) ? 'Change relay setup' : 'Set up relay sharing';
}

/** A review value while the keyring is being read (`sign_in.checking`): not known yet. */
export const KEYRING_CHECKING = 'Checking the keyring…';

export interface ReviewRow {
  label: string;
  value: string;
  /** The step that changes it. */
  step: WizardStep;
}

/** The review step's summary, from what is saved. */
export function reviewRows(s: WizardStatus): ReviewRow[] {
  const sending = sendingGroups(s.groups, s.settings.groups);
  // The sign-in and the door are not known while the keyring is read for another step.
  const checking = !!s.sign_in.checking;
  return [
    { label: 'Relay', value: s.host ?? 'Not set', step: 'relay' },
    { label: 'Room', value: s.settings.room || 'Not set', step: 'room' },
    {
      label: 'Entry',
      value: s.door === 'invite' ? 'Invite from a join link' : s.door === 'password' ? 'Room password, kept in your system keyring' : checking ? KEYRING_CHECKING : 'No password or invite',
      step: 'room',
    },
    { label: 'Your name in the room', value: s.settings.member_name ?? 'The name from your sign-in', step: 'room' },
    { label: 'Signed in as', value: s.sign_in.signed_in ? `${s.sign_in.name ?? 'unknown'}${signInNeeded(s) ? ' (ended: sign in again)' : ''}` : checking ? KEYRING_CHECKING : 'Not signed in', step: 'sign_in' },
    { label: 'Sent', value: sending.length ? sending.map((g) => GROUP_LABEL[g] ?? g).join(', ') : 'Nothing', step: 'groups' },
  ];
}

/** The final button's words: sharing may be on already when the setup is changed. */
export function finishLabel(enabled: boolean): string {
  return enabled ? 'Keep sharing on' : 'Turn on sharing';
}

/** Under the title: when anything is sent. Sharing may be on already when the setup is changed. */
export function sendsText(enabled: boolean): string {
  return enabled
    ? 'Sharing is on: a change you save counts at once. Another relay address turns sharing off until you turn it on again.'
    : 'Nothing is sent until you click Turn on sharing at the end.';
}

/**
 * The toast after closing the wizard before its end: what was kept and that nothing was turned
 * on. `before`: sharing was on when it opened (a new address may have turned it off).
 */
export function closeText(enabled: boolean, before = enabled): string {
  if (before && !enabled) return 'What you saved on the steps you finished is kept. The relay address changed, so sharing was turned off.';
  return enabled
    ? 'What you saved on the steps you finished is kept. Sharing was already on and stays on.'
    : 'What you saved on the steps you finished is kept. Sharing was not turned on.';
}

/** `?relay=wizard` in the browser mock opens the wizard at start. */
export function wizardFromUrl(search: string): boolean {
  return new URLSearchParams(search).get('relay') === 'wizard';
}
