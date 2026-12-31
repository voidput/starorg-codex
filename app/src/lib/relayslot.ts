/**
 * Words for the Telemetry relay as a plugin the user installs (docs/plans/specs/relay-plugin.md
 * section 6): the note after an update from 2.0 to 2.2, "Use your saved relay settings?", removing
 * a saved sign-in, the confirm for a relay on the user's own network, and a join link that came
 * before the plugin. The facts are the backend's (`relay_slot`, `relay_check_address`). Pure, so
 * node can test it (tests/relayslot.test.ts).
 */
import type { PluginList } from './contract/plugins';
import type { RelayAddressNeed, RelayLinkRefusalReason, RelaySlot } from './contract/relay';
import { RELAY_PLUGIN, sentence, type ConfirmText } from './plugins.ts';
import type { RelayPart } from './relayplugin.ts';
import type { WizardStep } from './relaywizard.ts';

export const RELAY_NOT_INSTALLED = "The telemetry relay sends the live data you choose to your team's room, off this PC. It is a plugin you install.";

export const NOTE_TITLE = 'The telemetry relay is now a plugin you install';
export const NOTE_TEXT = 'Sharing is off. Your relay address and room are kept.';

export const IMPORT_TITLE = 'Use your saved relay settings?';
/** What is taken over, and that nothing starts. */
export function importText(i: NonNullable<RelaySlot['import']>): string {
  const from = i.relay ? `${i.relay}${i.room ? `, room ${i.room}` : ''}` : 'your relay';
  return `Saved on this PC: ${from}. The sign-in and what you chose to send come with them. Sharing and See my team stay off until you start them.`;
}
export const IMPORT_YES = 'Use them';
export const IMPORT_NO = 'Start fresh';

/** An update of the plugin ends the connection and the consent. */
export const UPDATE_ENDS = 'Updating ends sharing and See my team. Start them again yourself afterwards.';

/** Removing the plugin: whatever is answered about what it saved. */
export const SECRETS_GO = 'The relay sign-in and room password are always removed.';
export const FORGET_ADDRESS = 'Also forget the relay address and room';

export const FORGET_SAVED: ConfirmText = {
  title: 'Remove the saved relay sign-in?',
  lines: [
    'The sign-in and the room password or invite kept on this PC are deleted, also those from version 2.0 to 2.2 of the app. Sharing and See my team stop.',
    'Nothing is sent to the relay. The address and room stay. To share again you sign in again.',
  ],
  confirm: 'Remove sign-in',
};
export const FORGET_SAVED_LABEL = 'Remove saved relay sign-in';
export const LEFT_IN_KEYRING = 'The old sign-in is still in the keyring: it could not be deleted. The app no longer uses it. Unlock the keyring and choose "Remove saved relay sign-in" to try again.';

/** The relay's own network needs one extra yes (sandbox spec, section 9). */
export function addressConfirm(n: Pick<RelayAddressNeed, 'origin' | 'private' | 'loopback'>): ConfirmText {
  const where = n.loopback && n.private ? 'on this PC and on your own network' : n.loopback ? 'on this PC' : 'on your own network';
  return {
    title: `Let the relay plugin connect ${where}?`,
    lines: [
      `The relay ${n.origin} is ${where}, not on the internet.`,
      'Allow this only when you or someone you trust runs that relay. It holds for this address only.',
    ],
    confirm: 'Allow this address',
  };
}

/** The checked address needs that confirm. */
export const needsAddressConfirm = (n: RelayAddressNeed | null | undefined): boolean => !!n && !!n.origin && (n.private || n.loopback);

/** The relay is a plugin the user installs in this build: its row has a package state. */
export function relaySlotBuild(list: PluginList | null | undefined): boolean {
  return !!relayPackage(list);
}

export function relayPackage(list: PluginList | null | undefined) {
  return (Array.isArray(list?.plugins) ? list.plugins.find((p) => p.id === RELAY_PLUGIN)?.package : null) ?? null;
}

/** The plugin is one to install and is not on this PC: the team parts say so. */
export function relayMissing(list: PluginList | null | undefined): boolean {
  const k = relayPackage(list);
  return !!k && !k.installed;
}

/** Where the page opens for what was a step of the setup wizard; null: the first missing part. */
export function partOfStep(at: WizardStep | 'missing'): RelayPart | null {
  return at === 'relay' || at === 'room' ? 'join' : at === 'sign_in' ? 'sign_in' : at === 'groups' ? 'data' : null;
}

/** A join link that needs the plugin first is kept this long, as the backend keeps one from the system. */
export const LINK_KEPT_MS = 10 * 60 * 1000;

export interface LinkNeeds {
  title: string;
  text: string;
  /** Offer Install. */
  install: boolean;
}

/** The dialog for a join link that is fine but waits for the plugin; null for any other refusal. */
export function linkNeeds(reason: RelayLinkRefusalReason | undefined, message = ''): LinkNeeds | null {
  if (reason === 'needs_plugin') return { title: 'This link needs the Telemetry relay plugin', text: 'Install the plugin first. The link is kept for 10 minutes and opens again once the plugin is installed. Nothing was changed.', install: true };
  if (reason === 'plugin_not_ready') return { title: 'The Telemetry relay plugin cannot run now', text: `${message ? `${sentence(message.replace(/^The Telemetry relay plugin cannot run now: /, ''))} ` : ''}This link needs the plugin. Nothing was changed.`, install: false };
  return null;
}
