import type { DumpersStatus, DumpersSyncReport } from './contract/types';

/** The line under the sync key field. */
export function dumpersKeyText(s: DumpersStatus | null): string {
  if (!s) return 'Key status unknown';
  if (!s.key_set) return 'No key saved';
  return s.store === 'file' ? 'Key saved in a private file' : 'Key saved in the system keyring';
}

/** One "Sync now" in a line. */
export function dumpersReportText(r: DumpersSyncReport): string {
  const left = r.ambiguous.length + r.unknown.length;
  return `${r.added} added, ${r.already} already there${left ? `, ${left} to mark by hand` : ''}`;
}

/** What is sent, to whom and when: the plugin's page and its card on Blueprints say it the same way. */
export const DUMPERS_PRIVACY =
  "Sends your sync key, the app's name and version, and the names of the blueprints you own on LIVE (every character's) to dumpers-repo.com, a community site not run by StarOrg. Only when you press Sync now, or by itself after a new unlock if you turned that on; never a character id, account id or handle.";

/** One line for the status: the key, then the last upload or why it stopped. */
export function dumpersStatusText(s: DumpersStatus | null, when: (iso: string) => string): string {
  if (!s) return 'Status unknown';
  if (!s.key_set) return 'No key saved: nothing is sent';
  if (s.last_error) return `Key saved. The last upload stopped: ${s.last_error}`;
  return s.last_sync ? `Key saved. Last upload ${when(s.last_sync)}` : 'Key saved. Nothing uploaded yet';
}
