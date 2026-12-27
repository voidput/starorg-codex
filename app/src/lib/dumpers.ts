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
