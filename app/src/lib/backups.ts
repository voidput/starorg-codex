/**
 * Backups page timeline: what changed the game text on one channel, newest first, each backup
 * attached to the apply (or restore, removal, "Back up now") that made it.
 *
 * Built in the frontend from two lists the app already has:
 *  - `list_backups` (on disk, survives restarts): every backup says why it was made
 *    (`pre-existing` = first apply, `before-apply`, `before-restore`, `manual`);
 *  - `activity` (this app session only, newest 500 lines): apply / remove / restore / hook lines;
 *  - plus the channel's `last_apply` (kept with the applied file), so the newest apply always
 *    shows its result after a restart.
 * A backup is made just before the write it protects, so it is joined with the first matching
 * line logged within `JOIN_WINDOW_MS` after it. Lines that match no backup become entries of
 * their own; runs that changed nothing (up to date, skipped, failed, launch checks) are `noop`.
 *
 * Pure: types only plus `messages.ts`, so `node --test` loads it without a bundler.
 */
import type { BackupList, BackupView, LastApply, LogEntry } from './contract/types';
import { logText } from './messages.ts';

export type TimelineKind = 'apply' | 'restore' | 'remove' | 'manual' | 'setup' | 'noop';
export type TimelineFilter = 'all' | 'backups' | 'applies';

export interface TimelineEvent {
  /** Stable key for the list and for expand state. */
  key: string;
  kind: TimelineKind;
  /** ISO time of the event (the log line, or the backup when there is no line). */
  time: string;
  title: string;
  /** One plain line under the title, or null. */
  detail: string | null;
  /** A warning to show in warning tone, or null. */
  warn: string | null;
  /** Who started it: you (the app), the launch hook, or not known. */
  by: 'you' | 'hook' | null;
  /** The backup made first, when there is one. */
  backup: BackupView | null;
  /** For a restore: the backup that was put back, when it is still kept. */
  restored: BackupView | null;
  /** The Activity line behind the entry, when there is one (raw text for Developer mode). */
  log: LogEntry | null;
  failed: boolean;
}

/** A backup is joined with a log line logged at most this long after it (apply reads, builds, writes). */
export const JOIN_WINDOW_MS = 10 * 60 * 1000;
/** Log and backup clocks may differ by a moment (backup stamp is taken before the write starts). */
const SKEW_MS = 5000;

type LineKind = 'apply' | 'remove' | 'restore' | 'manual' | 'setup' | 'noop' | null;

interface Line {
  e: LogEntry;
  kind: LineKind;
  /** The result word for noop lines: what happened instead of a write. */
  outcome: 'up-to-date' | 'skipped' | 'failed' | 'dry-run' | 'check' | null;
  used: boolean;
}

const ms = (iso: string) => {
  const t = Date.parse(iso);
  return Number.isNaN(t) ? 0 : t;
};

/** The result words the desktop app writes after "{channel}: " (ApplyResult, kebab-case). */
const RESULTS: ReadonlySet<string> = new Set(['applied', 'up-to-date', 'skipped', 'failed', 'dry-run', 'needs-setup', 'needs-decision', 'removed', 'restored', 'nothing-to-do']);

/** What a log line says happened to the game text. Covers the desktop app's lines and the hook lines. */
export function classifyLine(e: LogEntry, channel: string): Pick<Line, 'kind' | 'outcome'> {
  const m = e.message;
  const low = m.toLowerCase();
  const none = { kind: null, outcome: null } as const;
  if (e.channel === null) {
    const s = /^Set up (.+?) \(skipped/.exec(m);
    if (s && s[1]!.split(/,\s*/).includes(channel)) return { kind: 'setup', outcome: null };
    return none;
  }
  if (e.channel !== channel) return none;
  if (/\bdry[- ]run\b/.test(low)) return none;
  if (e.job === null && /^backed up\b/.test(low)) return { kind: 'manual', outcome: null };
  // Desktop lines are "{channel}: {result}[ (reason)][ with N warnings: …]": judge on the result
  // word alone, since a reason or a warning's text can say "skipped" or "failed".
  const tok = /^[^:\s]+:\s*([a-z-]+)\b/.exec(m)?.[1];
  const res = tok && RESULTS.has(tok) ? tok : null;
  if (res && e.job && e.job !== 'hook') {
    if (res === 'dry-run') return none;
    if (e.level === 'error' || res === 'failed' || res === 'needs-setup') return { kind: 'noop', outcome: 'failed' };
    if (res === 'skipped' || res === 'needs-decision') return { kind: 'noop', outcome: 'skipped' };
    if (res === 'nothing-to-do' || res === 'up-to-date') return { kind: 'noop', outcome: e.job === 'apply' ? 'up-to-date' : 'skipped' };
    if (e.job === 'apply' || e.job === 'remove' || e.job === 'restore') return { kind: e.job, outcome: null };
  }
  if (e.job === 'remove') {
    if (e.level === 'error' || /\bfailed\b/.test(low)) return { kind: 'noop', outcome: 'failed' };
    if (/\b(nothing-to-do|skipped|needs-decision)\b/.test(low)) return { kind: 'noop', outcome: 'skipped' };
    return { kind: 'remove', outcome: null };
  }
  if (e.job === 'restore') {
    if (e.level === 'error' || /\bfailed\b/.test(low)) return { kind: 'noop', outcome: 'failed' };
    if (/\b(nothing-to-do|skipped|needs-decision)\b/.test(low)) return { kind: 'noop', outcome: 'skipped' };
    return { kind: 'restore', outcome: null };
  }
  if (e.job === 'apply') {
    if (e.level === 'error' || /\bfailed\b|not set up|needs-setup/.test(low)) return { kind: 'noop', outcome: 'failed' };
    if (/\bskipped\b|stopped|needs-decision/.test(low)) return { kind: 'noop', outcome: 'skipped' };
    if (/up[- ]to[- ]date|nothing-to-do/.test(low)) return { kind: 'noop', outcome: 'up-to-date' };
    if (/\bapplied\b/.test(low)) return { kind: 'apply', outcome: null };
    return none;
  }
  if (e.job === 'hook') {
    if (/no apply|skipped|up to date|nothing applied/.test(low)) return { kind: 'noop', outcome: 'check' };
    if (/re-?applied|\bapplied\b/.test(low)) return { kind: 'apply', outcome: null };
    return { kind: 'noop', outcome: 'check' };
  }
  return none;
}

/** The message names this backup id as a whole word ("X" must not match "X-2"). */
function namesId(m: string, id: string): boolean {
  for (let i = m.indexOf(id); i >= 0; i = m.indexOf(id, i + 1)) {
    const before = i === 0 ? '' : m[i - 1]!;
    const after = m[i + id.length] ?? '';
    if (!/[\w-]/.test(before) && !/[\w-]/.test(after)) return true;
  }
  return false;
}

const plural = (n: number, one: string, many = `${one}s`) => `${n.toLocaleString('en-US')} ${n === 1 ? one : many}`;

/** "11,254 strings changed" (mock) / nothing (desktop): the count, when the line says it. */
function changedFrom(m: string): number | null {
  const c = /([\d,]+)\s+(?:strings|texts)\s+changed/i.exec(m);
  return c ? Number(c[1]!.replace(/,/g, '')) : null;
}

/** "with 1 warning: …" / "1 warning(s): …": the warning in plain words, or null. */
export function warningFrom(m: string): string | null {
  const w = /(\d+)\s+warning(?:\(s\)|s)?/i.exec(m);
  const n = w ? Number(w[1]) : 0;
  if (!n) return null;
  if (/target[- ]?(?:text )?changed|no longer matches/i.test(m)) return n === 1 ? 'A text fix no longer matches the game text' : `${plural(n, 'warning')}, a text fix no longer matches the game text`;
  return plural(n, 'warning');
}

/** The hook line after its prefix, in plain words ("2 new blueprints for … from Game.log"). */
function hookDetail(m: string): string {
  const t = logText(m).text.replace(/^(Before launch|After the game closed):\s*/, '');
  return t.replace(/;\s*re-?applied\.?$/i, '').replace(/^./, (c) => c.toUpperCase());
}

function noopTitle(l: Line): string {
  const job = l.e.job;
  switch (l.outcome) {
    case 'check':
      return /^postexit/.test(l.e.message) ? 'After the game closed: nothing applied' : 'Launch check: nothing applied';
    case 'up-to-date':
      return 'Apply: already up to date, nothing written';
    case 'skipped':
      return job === 'remove' ? 'Remove: nothing changed' : job === 'restore' ? 'Restore: nothing changed' : 'Apply skipped: nothing written';
    case 'failed':
      return job === 'remove' ? 'Remove failed' : job === 'restore' ? 'Restore failed' : 'Apply failed: nothing written';
    default:
      return 'Nothing changed';
  }
}

/** The part of a desktop line after "LIVE: result", e.g. the reason in brackets. */
function reasonOf(m: string): string | null {
  const r = /\(([^)]+)\)\s*$/.exec(m);
  const up = (t: string) => t.replace(/^./, (c) => c.toUpperCase());
  if (r) return up(r[1]!);
  const colon = /^[^:]+:\s*(.+)$/.exec(m);
  return colon && !/^[a-z-]+$/.test(colon[1]!) ? up(colon[1]!) : null;
}

export interface TimelineInput {
  channel: string;
  backups: BackupView[];
  log: LogEntry[];
  lastApply?: LastApply | null;
  /** Date and time in words, for "Restored the backup from …". */
  fmt?: (iso: string) => string;
}

/** The timeline, newest first. */
export function buildTimeline({ channel, backups, log, lastApply = null, fmt = (s) => s }: TimelineInput): TimelineEvent[] {
  const lines: Line[] = [...log]
    .map((e) => ({ e, ...classifyLine(e, channel), used: false }))
    .filter((l) => l.kind !== null)
    .sort((a, b) => ms(a.e.time) - ms(b.e.time) || a.e.id - b.e.id);
  const byId = new Map(backups.map((b) => [b.id, b]));
  const out: TimelineEvent[] = [];

  const take = (b: BackupView, kinds: LineKind[], idIn = false): Line | null => {
    const t = ms(b.created);
    const hit = lines.find(
      (l) => !l.used && kinds.includes(l.kind) && ms(l.e.time) >= t - SKEW_MS && ms(l.e.time) <= t + JOIN_WINDOW_MS && (!idIn || l.e.message.includes(b.id)),
    );
    if (hit) hit.used = true;
    return hit ?? null;
  };

  const fromLine = (l: Line, backup: BackupView | null): TimelineEvent => {
    const m = l.e.message;
    const base: TimelineEvent = {
      key: `log-${l.e.id}-${l.e.time}`,
      kind: l.kind as TimelineKind,
      time: l.e.time,
      title: '',
      detail: null,
      warn: null,
      by: l.e.job === 'hook' ? 'hook' : 'you',
      backup,
      restored: null,
      log: l.e,
      failed: l.outcome === 'failed',
    };
    switch (l.kind) {
      case 'apply': {
        const n = changedFrom(m);
        base.warn = warningFrom(m);
        if (l.e.job === 'hook') {
          base.title = /^prelaunch/.test(m) ? 'Applied before the game started' : 'Re-applied after the game closed';
          base.detail = hookDetail(m);
        } else {
          base.title = backup?.reason === 'pre-existing' ? `First apply on ${channel}` : 'Applied StarOrg text';
          base.detail = n != null ? `${plural(n, 'text')} changed` : null;
        }
        return base;
      }
      case 'remove':
        return { ...base, title: 'Removed StarOrg changes', detail: 'The game shows its stock text' };
      case 'restore': {
        const restored = backups.find((b) => b !== backup && namesId(m, b.id)) ?? null;
        return {
          ...base,
          restored,
          title: restored ? `Restored the backup from ${fmt(restored.created)}` : 'Restored a backup',
        };
      }
      case 'manual':
        return { ...base, title: 'Backed up by you' };
      case 'setup':
        return { ...base, key: `setup-${l.e.id}`, by: 'you', title: `StarOrg Codex set up for ${channel}` };
      default:
        return { ...base, title: noopTitle(l), detail: l.e.job === 'hook' ? hookDetail(m) : reasonOf(m) };
    }
  };

  // Backups oldest first, so each takes the earliest line after it.
  for (const b of [...backups].sort((x, y) => ms(x.created) - ms(y.created))) {
    let l: Line | null = null;
    if (b.reason === 'before-restore') l = take(b, ['restore']);
    else if (b.reason === 'manual') l = take(b, ['manual'], true) ?? take(b, ['remove']);
    else l = take(b, ['apply', 'remove']);
    if (l) {
      out.push({ ...fromLine(l, b), key: `bk-${b.id}` });
      continue;
    }
    const ev: TimelineEvent = {
      key: `bk-${b.id}`,
      kind: 'apply',
      time: b.created,
      title: 'Applied StarOrg text',
      detail: null,
      warn: null,
      by: null,
      backup: b,
      restored: null,
      log: null,
      failed: false,
    };
    if (b.reason === 'pre-existing') ev.title = `First apply on ${channel}`;
    else if (b.reason === 'before-restore') Object.assign(ev, { kind: 'restore', title: 'Restored a backup' });
    else if (b.reason === 'manual') Object.assign(ev, { kind: 'manual', title: 'Backed up by you', by: 'you' });
    out.push(ev);
  }
  // A "Backed up" line whose backup is gone (deleted since) has nothing left to show.
  for (const l of lines) if (!l.used && l.kind !== 'manual') out.push(fromLine(l, null));

  // The kept result of the newest apply: fills the count of its entry, or adds it when the
  // session log no longer has it (after a restart).
  if (lastApply && lastApply.result === 'applied') {
    const t = ms(lastApply.time);
    const near = (e: TimelineEvent) => {
      const d = ms(e.time) - t;
      // A backup is stamped before the write, a log line after it.
      return e.kind === 'apply' && d >= -JOIN_WINDOW_MS && d <= SKEW_MS;
    };
    const hit = out.filter(near).sort((a, b) => Math.abs(ms(a.time) - t) - Math.abs(ms(b.time) - t))[0];
    const detail = `${plural(lastApply.changed, 'text')} changed`;
    const warn = lastApply.warnings ? plural(lastApply.warnings, 'warning') : null;
    if (hit) {
      hit.detail ??= detail;
      hit.warn ??= warn;
    } else {
      out.push({
        key: `last-${lastApply.time}`,
        kind: 'apply',
        time: lastApply.time,
        title: 'Applied StarOrg text',
        detail,
        warn,
        by: null,
        backup: null,
        restored: null,
        log: null,
        failed: false,
      });
    }
  }

  return out.sort((a, b) => ms(b.time) - ms(a.time) || (b.log?.id ?? 0) - (a.log?.id ?? 0));
}

/** Entries the filter shows. `noop` and `setup` entries only show on "Everything", `noop` only when asked. */
export function filterTimeline(events: TimelineEvent[], filter: TimelineFilter, showNoop: boolean): TimelineEvent[] {
  return events.filter((e) => {
    if (e.kind === 'noop' && !showNoop) return false;
    if (filter === 'backups') return e.backup !== null;
    if (filter === 'applies') return e.kind === 'apply';
    return true;
  });
}

export function timelineCounts(events: TimelineEvent[], showNoop: boolean): Record<TimelineFilter, number> {
  return {
    all: filterTimeline(events, 'all', showNoop).length,
    backups: filterTimeline(events, 'backups', showNoop).length,
    applies: filterTimeline(events, 'applies', showNoop).length,
  };
}

export interface DayGroup<T> {
  day: string;
  items: T[];
}

/** Consecutive entries of one day under one heading (the list is already newest first). */
export function groupByDay<T extends { time: string }>(items: T[], dayOf: (iso: string) => string): DayGroup<T>[] {
  const out: DayGroup<T>[] = [];
  for (const it of items) {
    const d = dayOf(it.time);
    const last = out.at(-1);
    if (last && last.day === d) last.items.push(it);
    else out.push({ day: d, items: [it] });
  }
  return out;
}

/** What the retention rule keeps now: the newest N, the newest of each of the last builds, the pinned file. */
export function retention(list: Pick<BackupList, 'backups' | 'keep_newest' | 'keep_builds'>): {
  newest: number;
  keepNewest: number;
  builds: number;
  keepBuilds: number;
  pinned: boolean;
} {
  const loose = list.backups.filter((b) => !b.pinned);
  const builds = new Set(loose.map((b) => `${b.build.branch ?? ''}/${b.build.change ?? b.build.version ?? ''}`));
  return {
    newest: Math.min(loose.length, list.keep_newest),
    keepNewest: list.keep_newest,
    builds: Math.min(builds.size, list.keep_builds),
    keepBuilds: list.keep_builds,
    pinned: list.backups.some((b) => b.pinned),
  };
}
