/**
 * The one wording for cached game data a screen cannot show: not read yet, or read but not
 * usable by this version ("outdated": another version of StarOrg Codex read it into the shared
 * cache, say; Store::refused on the Rust side). Every cached-data screen uses these, so the
 * two cases read the same everywhere. Pure, so node can test it.
 */

/** The empty screen's title. */
export function gameDataTitle(channel: string, outdated: boolean): string {
  return outdated ? `Game data of ${channel} needs reading again for this version` : `Game data of ${channel} not read yet`;
}

/** What an outdated screen says first, before what reading does. */
export const OUTDATED_BODY =
  'It is cached, but this version cannot use it: most often another version of StarOrg Codex read it (the installed app or its game-launch hook, say). Activity says why.';

/** A one-line note's lead ("not read yet" or "needs reading again for this version"). */
export function gameDataLead(outdated: boolean): string {
  return outdated ? 'needs reading again for this version' : 'not read yet';
}
