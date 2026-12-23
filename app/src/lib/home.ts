/**
 * Home: the one "what to do now" box of the current channel, the buttons of the other channel
 * rows, and Recent activity lines in plain words. Pure (types only), so `node --test` loads it.
 */
import type { ChannelSummary, LogEntry, LogLevel } from './contract/types';
import { foreignBefore, foreignBeforeApply, foreignOf } from './foreign.ts';
import { logText, OBTAIN_MISSING, onlyObtainMissing, staleWords } from './messages.ts';
import { buildText, sameBuild } from './format.ts';

export type BoxTone = 'ok' | 'warn' | 'setup' | 'info' | 'error';
/** What a box button does; the screen maps each to an app action. */
export type BoxAction = 'apply' | 'replace' | 'setup' | 'backups' | 'refresh' | 'find-game' | 'queue' | 'unqueue';

export interface BoxButton {
  action: BoxAction;
  label: string;
  /** Writes to the game: disabled while writing is blocked (game running, a job). */
  writes: boolean;
}

export interface HomeBox {
  kind: 'loading' | 'no-install' | 'running' | 'setup' | 'interrupted' | 'foreign' | 'stale' | 'not-applied' | 'build-error' | 'ok';
  tone: BoxTone;
  title: string;
  body: string;
  /** A second sentence (another tool: how to stop the two tools fighting). */
  note?: string;
  /** Technical detail, for Developer mode only. */
  detail?: string;
  buttons: BoxButton[];
}

export const LOADING_BOX: HomeBox = {
  kind: 'loading',
  tone: 'info',
  title: 'Looking for Star Citizen',
  body: 'Checking your install and its game channels. This takes a moment.',
  buttons: [],
};

export const NO_INSTALL_BOX: HomeBox = {
  kind: 'no-install',
  tone: 'setup',
  title: 'No Star Citizen install found',
  body: 'Looked in the LUG Helper config, default Wine prefixes, Lutris and the RSI Launcher logs. Point StarOrg Codex at your game folder to start.',
  buttons: [{ action: 'find-game', label: 'Find my game', writes: false }],
};

/**
 * Every condition of the channel that asks something of the player, most urgent first. The
 * first is the box; the rest show under it as short lines with their own buttons. Never empty:
 * with nothing to do it says so. `queued`: "Apply when game closes" is on for this channel (the
 * header's toggle; the running box offers the same toggle).
 */
export function homeBoxes(ch: ChannelSummary, queued = false): HomeBox[] {
  const out: HomeBox[] = [];
  const fc = foreignOf(ch);
  const name = ch.channel;
  if (ch.game_running) {
    out.push({
      kind: 'running',
      tone: 'warn',
      title: queued ? `Applies when ${name} closes` : `Close the game to make changes`,
      body: queued
        ? `Star Citizen is running on ${name}. Apply runs once the game has closed, with the same checks and backup as a click; Activity says what it did.`
        : `Star Citizen is running on ${name}. Close it to apply, remove or restore; StarOrg Codex notices when it has closed.`,
      // Another tool's file: not queued (only Apply by hand, with its confirm, replaces it).
      buttons: !ch.set_up ? [] : queued ? [{ action: 'unqueue', label: 'Cancel apply when game closes', writes: false }] : fc ? [] : [{ action: 'queue', label: 'Apply when game closes', writes: false }],
    });
  }
  if (!ch.set_up) {
    out.push({
      kind: 'setup',
      tone: 'setup',
      title: `Set up ${name}`,
      body: 'Pick a preset and apply. A backup of the game file is made first, and setup asks before anything is written.',
      buttons: [{ action: 'setup', label: `Set up ${name}`, writes: false }],
    });
  }
  if (ch.interrupted_apply) {
    out.push({
      kind: 'interrupted',
      tone: 'warn',
      title: 'The last apply did not finish',
      body: 'It was interrupted. Apply again to make sure the game text matches your settings; the file from before is in Backups.',
      buttons: [
        ...(ch.set_up ? [{ action: 'apply' as const, label: 'Apply again', writes: true }] : []),
        { action: 'backups', label: 'Open Backups', writes: false },
      ],
    });
  }
  if (fc) {
    const t = ch.set_up ? foreignBeforeApply(fc) : foreignBefore(fc);
    out.push({
      kind: 'foreign',
      tone: 'info',
      title: t.title,
      body: t.body,
      note: t.stop,
      buttons: ch.set_up ? [{ action: 'replace', label: fc.tool ? `Replace ${fc.tool}'s file with ours` : "Replace the other tool's file with ours", writes: true }] : [],
    });
  }
  if (ch.set_up && !fc && ch.status.state === 'stale') {
    const build = ch.status.reasons.includes('build');
    out.push(
      build
        ? {
            kind: 'stale',
            tone: 'warn',
            title: ch.build.change ? `Re-apply for build ${ch.build.change}` : 'Re-apply for the new game version',
            body: `Your text was made for ${ch.applied_build ? buildText(ch.applied_build) : 'an older version'}. Until you re-apply, items added in the update show stock text.`,
            buttons: [{ action: 'apply', label: 'Re-apply now', writes: true }],
          }
        : onlyObtainMissing(ch.status.reasons)
          ? {
              kind: 'stale',
              tone: 'warn',
              title: 'Re-apply to add the WHERE TO GET lines',
              body: `${OBTAIN_MISSING} The rest of your text is in place; re-apply to add them.`,
              buttons: [{ action: 'apply', label: 'Re-apply now', writes: true }],
            }
          : {
              kind: 'stale',
              tone: 'warn',
              title: 'Re-apply to use your changes',
              body: `Changed since the last apply: ${staleWords(ch.status.reasons)}. The game shows the old text until you re-apply.`,
              buttons: [{ action: 'apply', label: 'Re-apply now', writes: true }],
            },
    );
  }
  if (ch.set_up && !fc && ch.status.state === 'not-applied' && !ch.interrupted_apply) {
    out.push({
      kind: 'not-applied',
      tone: 'setup',
      title: `Apply to ${name}`,
      body: 'The game shows its stock text. Apply to put your enhancements and edits in place; a backup is made first.',
      buttons: [{ action: 'apply', label: `Apply to ${name}`, writes: true }],
    });
  }
  if (ch.build_error) {
    out.push({
      kind: 'build-error',
      tone: 'warn',
      title: 'Could not read the game version',
      body: 'If the launcher is updating the game, wait until it is done, then check again.',
      detail: ch.build_error,
      buttons: [{ action: 'refresh', label: 'Check again', writes: false }],
    });
  }
  if (!out.length) {
    out.push({
      kind: 'ok',
      tone: 'ok',
      title: 'Nothing to do',
      body: `Changed your settings? Use Apply to ${name} at the top right.`,
      buttons: [],
    });
  }
  return out;
}

/** Badge beside the applied build. */
export function appliedBadge(ch: ChannelSummary): { tone: 'success' | 'warning' | 'muted'; label: string; hint?: string } | null {
  if (!ch.applied_build) return null;
  const fc = foreignOf(ch);
  if (fc) return { tone: 'muted', label: 'Not in use', hint: `${fc.tool ?? 'Another tool'}'s file is in place of ours` };
  if (sameBuild(ch.applied_build, ch.build)) return { tone: 'success', label: 'Matches the game' };
  return { tone: 'warning', label: 'Made for another build', hint: 'Re-apply to match the build the game has now' };
}

/** The extra button of an other-channel row ("Re-apply" / "Set up"), or none. */
export function otherAction(o: ChannelSummary): { action: 'apply' | 'setup'; label: string } | null {
  if (!o.set_up) return { action: 'setup', label: 'Set up' };
  if (o.status.state === 'stale' && !foreignOf(o)) return { action: 'apply', label: 'Re-apply' };
  return null;
}

// Recent activity -----------------------------------------------------------------------

export type LineTone = 'ok' | 'info' | 'warn' | 'error';

export interface ActivityLine {
  id: number;
  tone: LineTone;
  /** One plain line. */
  title: string;
  /** "Apply · LIVE". */
  meta: string;
  /** More words, shown when the row is opened; null = nothing more to say. */
  detail: string | null;
  /** The raw log line when it differs (Developer mode). */
  raw: string | null;
  time: string;
  channel: string | null;
  /** The way out shown with the detail. */
  action: { kind: 'setup' | 'apply' | 'activity'; label: string } | null;
}

const JOB: Record<string, string> = {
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

/** Core apply results (kebab case) as the start of a sentence. */
const RESULT: Record<string, string> = {
  applied: 'Applied',
  'up-to-date': 'Already up to date',
  skipped: 'Apply skipped',
  failed: 'Failed',
  'dry-run': 'Preview made, nothing written',
  'needs-setup': 'Not set up yet',
  'needs-decision': 'Waiting for your choice',
  removed: 'Removed StarOrg changes',
  restored: 'Restored a backup',
  'nothing-to-do': 'Nothing to do',
};

const cap = (t: string) => (t ? t.charAt(0).toUpperCase() + t.slice(1) : t);
const plural = (n: number, w: string) => `${n} ${w}${n === 1 ? '' : 's'}`;

/** A warning detail in words: "syn-moved-key target changed" is a text fix that no longer fits. */
function warnDetail(d: string): string {
  if (/^[a-z0-9]+(?:-[a-z0-9]+)+ target changed$/.test(d.trim())) return 'A text fix no longer matches the game text, so it was left out. Everything else was applied.';
  return cap(d.trim());
}

/** Title and detail of one message, after the channel prefix is gone. */
function words(job: string | null, msg: string): { title: string; detail: string | null } {
  // Browser mock / older core: "Applied: 11,254 strings changed, 1 warning(s): detail".
  let m = /^(Applied|Dry run): ([\d,]+) strings changed, (\d+) warning\(s\)(?::\s*(.+))?$/.exec(msg);
  if (m) {
    const n = Number(m[3]);
    const verb = m[1] === 'Applied' ? 'Applied' : 'Preview:';
    return { title: `${verb} ${m[2]} strings, ${n ? plural(n, 'warning') : 'no warnings'}`, detail: m[4] ? warnDetail(m[4]) : null };
  }
  // Core: "applied", "skipped (reason)", "applied with 2 warnings: detail (+1 more)".
  m = /^([a-z]+(?:-[a-z]+)*)(?: \(([^)]*)\))?(?: with (\d+) warnings?: (.+?))?(?: \(\+(\d+) more\))?$/.exec(msg);
  if (m && (job === 'apply' || job === 'remove' || job === 'restore') && RESULT[m[1]!]) {
    const n = m[3] ? Number(m[3]) : 0;
    const title = n ? `${RESULT[m[1]!]}, ${plural(n, 'warning')}` : RESULT[m[1]!]!;
    const parts = [m[2] ? cap(m[2]) + '.' : null, m[4] ? warnDetail(m[4]) : null].filter(Boolean);
    return { title, detail: parts.length ? parts.join(' ') : null };
  }
  // "restored <backup id>": the id is technical.
  m = /^restored \S+$/.exec(msg);
  if (m && job === 'restore') return { title: RESULT.restored!, detail: null };
  const text = logText(msg).text;
  // Launch hook: "<ch> game build changed (A -> B); data cache missing, apply skipped (...)".
  m = /^((?:Before launch|After the game closed): )?(?:\S+ )?game build changed \((\d+) -> (\d+)\)(.*)$/.exec(text);
  if (m) {
    const skipped = /skipped/.test(m[4]!);
    const why = /cache missing/.test(m[4]!) ? ' The game data was not read yet, so there was no time to re-apply.' : '';
    return {
      title: `${m[1] ?? ''}${m[1] ? 'the game' : 'The game'} was updated${skipped ? ', apply skipped' : ''}`,
      detail: `Build ${m[2]} became ${m[3]}.${why}`,
    };
  }
  // Two sentences, or a long line: the first sentence (or clause) is the title, the rest the detail.
  const cut = /^(.{12,90}?)\. (.+)$/.exec(text) ?? (text.length > 64 ? /^(.{12,90}?); (.+)$/.exec(text) : null);
  if (cut) return { title: cut[1]!, detail: cap(cut[2]!) };
  return { title: cap(text.replace(/\.$/, '')), detail: null };
}

/**
 * One log entry as a Recent activity line. `channels` gives the state now, so a line can offer
 * the step that still helps (set up a channel that is still not set up, re-apply one that is
 * still stale); warnings and errors otherwise lead to Activity.
 */
export function activityLine(e: LogEntry, channels: Pick<ChannelSummary, 'channel' | 'set_up' | 'status'>[] = []): ActivityLine {
  let msg = e.message.trim();
  if (e.channel && msg.startsWith(`${e.channel}: `)) msg = msg.slice(e.channel.length + 2);
  const { title, detail } = words(e.job, msg);
  const tone: LineTone = e.level === 'error' ? 'error' : e.level === 'warn' ? 'warn' : e.job === 'apply' && /^Applied\b/.test(title) ? 'ok' : 'info';
  const ch = e.channel ? channels.find((c) => c.channel === e.channel) : undefined;
  let action: ActivityLine['action'] = null;
  if (e.level !== 'info') {
    if (ch && !ch.set_up && /not set up|needs-setup/i.test(e.message)) action = { kind: 'setup', label: `Set up ${ch.channel}` };
    else if (ch && ch.set_up && ch.status.state === 'stale' && (e.job === 'hook' || e.job === 'apply') && /skipped|build changed|updated/i.test(e.message))
      action = { kind: 'apply', label: `Re-apply to ${ch.channel}` };
    else action = { kind: 'activity', label: 'Open in Activity' };
  }
  const meta = [e.job ? JOB[e.job] ?? cap(e.job) : 'App', e.channel].filter(Boolean).join(' · ');
  return { id: e.id, tone, title, meta, detail, raw: msg === e.message && title === cap(msg.replace(/\.$/, '')) ? null : e.message, time: e.time, channel: e.channel, action };
}

/** The newest `n` lines of one channel (or all), newest first; entries come newest first. */
export function recentLines(entries: LogEntry[], scope: string | null, n = 5, channels: Pick<ChannelSummary, 'channel' | 'set_up' | 'status'>[] = []): ActivityLine[] {
  const out: ActivityLine[] = [];
  for (const e of entries) {
    if (scope && e.channel !== scope) continue;
    out.push(activityLine(e, channels));
    if (out.length >= n) break;
  }
  return out;
}

/** "Nov 14, 1:41 PM" this year, with the year before it. */
export function whenText(iso: string, now: Date = new Date()): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  const sameYear = d.getFullYear() === now.getFullYear();
  return d.toLocaleString(undefined, { ...(sameYear ? {} : { year: 'numeric' }), month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit' });
}

export const levelRank: Record<LogLevel, number> = { info: 0, warn: 1, error: 2 };
