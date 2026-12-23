import type { ApplyState, BackupReason, Build, JobKind, PatchState, StringSource } from './contract/types';
import { OBTAIN_MISSING, onlyObtainMissing, staleWords } from './messages.ts';

/** Short build label: "4.10.0 · 13165946". */
export function buildLabel(b: Build): string {
  const v = b.game_version ?? 'unknown version';
  return b.change ? `${v} · ${b.change}` : v;
}

export function fmtDateTime(iso: string | null | undefined): string {
  if (!iso) return '—';
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  return d.toLocaleString(undefined, { year: 'numeric', month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' });
}

export function fmtDate(iso: string | null | undefined): string {
  if (!iso) return '—';
  const d = new Date(iso);
  return Number.isNaN(d.getTime()) ? iso : d.toLocaleDateString(undefined, { year: 'numeric', month: 'short', day: 'numeric' });
}

export const int = (n: number) => n.toLocaleString('en-US');

export type StatusTone = 'success' | 'warning' | 'info' | 'muted' | 'destructive';

/** Words and tone for a channel status (spec 9.4 Home): never colour alone (spec 9.6). */
export function statusView(s: ApplyState, setUp: boolean): { label: string; tone: StatusTone; hint: string } {
  if (!setUp && s.state !== 'changed-by-another-tool') return { label: 'Not set up', tone: 'muted', hint: 'Run setup to choose this channel.' };
  switch (s.state) {
    case 'applied':
      return { label: 'Applied', tone: 'success', hint: 'The game file matches your settings.' };
    case 'stale':
      return s.reasons.includes('build')
        ? { label: 'Game updated', tone: 'warning', hint: 'The game was patched; re-apply to match the new build.' }
        : onlyObtainMissing(s.reasons)
          ? { label: 'Re-apply needed', tone: 'warning', hint: `${OBTAIN_MISSING} Re-apply to add them.` }
          : { label: 'Re-apply needed', tone: 'warning', hint: `Changed since the last apply: ${staleWords(s.reasons)}.` };
    case 'changed-by-another-tool':
      return { label: s.tool ? `Changed by ${s.tool}` : 'Changed by another tool', tone: 'info', hint: 'A text file from another tool is in place.' };
    case 'not-applied':
      return { label: 'Not applied', tone: 'muted', hint: 'The game shows its stock text.' };
  }
}

export function fmtBytes(n: number | null | undefined): string {
  if (n == null) return '—';
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KiB`;
  return `${(n / 1024 / 1024).toFixed(1)} MiB`;
}

/**
 * Sizes for players, one unit family everywhere ("10.7 MB", "350 KB", "1.2 GB"); steps of 1024 as
 * `memory.ts` `gbText`, so a size and a memory figure on one screen agree.
 */
export function fmtSize(n: number | null | undefined): string {
  if (n == null || !Number.isFinite(n)) return '—';
  const K = 1024;
  if (n < K) return `${n} B`;
  const units = ['KB', 'MB', 'GB', 'TB'];
  let v = n / K;
  let i = 0;
  while (v >= K && i < units.length - 1) {
    v /= K;
    i++;
  }
  const s = v.toFixed(v < 10 ? 1 : 0);
  return `${s.endsWith('.0') ? s.slice(0, -2) : s} ${units[i]}`;
}

const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];

/** The one short date: "14 Nov" this year, "14 Nov 2025" before it (UTC, so it reads the same everywhere). */
export function fmtShortDate(iso: string | null | undefined, now: Date = new Date()): string {
  if (!iso) return '—';
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  const year = d.getUTCFullYear() === now.getUTCFullYear() ? '' : ` ${d.getUTCFullYear()}`;
  return `${d.getUTCDate()} ${MONTHS[d.getUTCMonth()]}${year}`;
}

/** A build with its parts named, for players: "4.10.0 (build 13165946)", "build 13165946", "4.10.0". */
export function buildText(b: Build | null | undefined): string {
  if (!b) return 'unknown version';
  const v = b.game_version ?? b.version;
  if (v && b.change) return `${v} (build ${b.change})`;
  if (v) return v;
  return b.change ? `build ${b.change}` : 'unknown version';
}

export const fmtMs = (ms: number) => (ms < 1000 ? `${ms} ms` : `${(ms / 1000).toFixed(1)} s`);

/** Same build = same change number and branch (addendum §1), never by ordering versions. */
export function sameBuild(a: Build | null | undefined, b: Build | null | undefined): boolean {
  if (!a || !b) return false;
  return a.change === b.change && a.branch === b.branch;
}

export interface ToneView {
  label: string;
  tone: StatusTone;
  hint: string;
  /** On, but not written on this build (the switch reads "On, skipped"). */
  skipped?: boolean;
}

/** Patch states in words (spec 4.5); mismatch states are warnings, never colour alone. */
export function patchStateView(s: PatchState, enabled: boolean): ToneView {
  if (!enabled && s !== 'retired') return { label: 'Off', tone: 'muted', hint: 'You turned this patch off.' };
  switch (s) {
    case 'applies':
      return { label: 'Applied', tone: 'success', hint: 'The stock text matches; the fix is written on apply.' };
    case 'not-needed':
      return { label: 'Not needed', tone: 'muted', hint: 'The game text already reads the way the patch would make it.', skipped: true };
    case 'nothing-to-add':
      return { label: 'Nothing to add', tone: 'muted', hint: 'The text the patch adds is already there.', skipped: true };
    case 'target-changed':
      return { label: 'Mismatch', tone: 'warning', hint: 'The stock text changed in this build; the patch is skipped and reported.', skipped: true };
    case 'missing':
      return { label: 'Key missing', tone: 'warning', hint: 'The key is not in this build.', skipped: true };
    case 'out-of-range':
      return { label: 'Other build', tone: 'muted', hint: 'Written for a different game version range.', skipped: true };
    case 'conflict':
      return { label: 'Conflict', tone: 'destructive', hint: 'Another patch changes the same key.', skipped: true };
    case 'disabled':
      return { label: 'Off', tone: 'muted', hint: 'You turned this patch off.' };
    case 'no-data':
      return { label: 'No data', tone: 'muted', hint: 'This game data source has no records of this kind, so nothing could be checked.', skipped: true };
    case 'retired':
      return { label: 'Retired', tone: 'muted', hint: 'Fixed upstream; kept for older builds.', skipped: true };
    case 'checking':
      return { label: 'Checking…', tone: 'muted', hint: 'Checking the patch against this build.' };
    case 'overridden':
      return { label: 'Overridden', tone: 'muted', hint: 'A patch later in the order (your own, or a repository listed after this one) changes the same key and is used instead.', skipped: true };
  }
}

export const SOURCE_LABEL: Record<StringSource, string> = { unmodified: 'Unmodified', enhanced: 'Enhanced', patched: 'Patched', edited: 'Edited' };
export const SOURCE_TONE: Record<StringSource, StatusTone> = { unmodified: 'muted', enhanced: 'success', patched: 'info', edited: 'info' };

export const CATEGORY_LABEL: Record<string, string> = {
  ships: 'Ships',
  components: 'Components',
  'ship-weapons': 'Ship weapons',
  missiles: 'Missiles',
  'fps-weapons': 'FPS weapons',
  missions: 'Missions',
  items: 'Items',
  ui: 'Interface',
};

export const JOB_LABEL: Record<JobKind, string> = {
  discover: 'Discover',
  extract: 'Game data',
  apply: 'Apply',
  remove: 'Remove',
  restore: 'Restore',
  import: 'Import',
  sync: 'StarOrg sync',
  dev: 'Developer',
  hook: 'Launch hook',
  mcp: 'MCP server',
  uex: 'UEX market data',
};

export const BACKUP_REASON: Record<BackupReason, string> = {
  'pre-existing': 'From before StarOrg Codex',
  'before-apply': 'Before an apply',
  'before-restore': 'Before a restore',
  manual: 'Backed up by you',
};
