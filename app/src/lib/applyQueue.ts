/**
 * "Apply when game closes" and "Always apply automatically when needed" (spec
 * docs/plans/specs/apply-on-game-close.md): which channel to apply to by itself, and when. Pure
 * (types only), so `node --test` loads it; the app store feeds it every status read
 * ({@link feedQueue}) and runs what it returns through the same apply as the button.
 *
 * - **Queue** (per channel, in memory only: an app restart forgets it). Clicking Apply while the
 *   game of the channel runs queues it; clicking again, or any writing action by hand on that
 *   channel (Apply, Remove, Undo, Restore), cancels it. When the game has been gone for
 *   {@link EXIT_SETTLE_MS} (two status reads apart, so a game that comes straight back does not
 *   count) the apply runs once: whatever it does, the queue is used up. Nothing to apply then:
 *   it says so (toast and Activity) and writes nothing.
 * - **Always** (Settings > Game, off by default): a set-up channel whose status is stale (the
 *   header says "Re-apply needed" or "Game updated") is applied when its game closes, at app
 *   start (the first status read with the settings known) and when the launcher updated the game
 *   while the app runs (once the game files have stayed the same for {@link UPDATE_SETTLE_MS}).
 *   Never while the game runs, never over another tool's file, and at most once per
 *   {@link attemptKey} (channel, game build, change set) while the app runs, so a failing apply
 *   cannot loop. A skip (a safety check that passes: the launcher installs, the channel lock is
 *   held, the game came back) is not an attempt ({@link ApplyQueue.settled}): the next trigger
 *   (a discrete event, never a timer) tries again.
 * - One apply at a time: nothing is returned while a job runs; the rest waits for the next read.
 */
import type { ApplyResult, AutoApply, AutoApplyNoteKind, ChannelSummary } from './contract/types';

/** The game must be gone this long before the apply (a restart or a crash report window). */
export const EXIT_SETTLE_MS = 5_000;
/** After a launcher update, the game files must stay the same this long. */
export const UPDATE_SETTLE_MS = 20_000;
/** Remembered attempt keys (oldest dropped first). */
export const MAX_TRIED = 64;
/** The stale reason the backend leaves when only the WHERE TO GET lines are not ready yet. */
export const STALE_OBTAIN = 'where to get';

export interface InstallView {
  id: string;
  channels: ChannelSummary[];
}

/** What the store does next. */
export type Decision =
  | { kind: 'apply'; install: string; channel: string; trigger: AutoApply; queued: boolean; key: string }
  /**
   * An automatic apply that does not run: one Activity line (`log`, through `note_auto_apply`)
   * and, when `toast`, a message.
   */
  | { kind: 'note'; install: string; channel: string; trigger: AutoApply; tone: 'info' | 'warning'; title: string; detail: string; log: AutoApplyNoteKind; toast: boolean };

export interface StepInput {
  now: number;
  installs: InstallView[];
  /** Settings > Game > "Always apply automatically when needed". */
  auto: boolean;
  /** The settings are read: the app-start check waits for them. */
  ready: boolean;
  /** A job or an apply runs: decide nothing now (the next read does). */
  busy: boolean;
}

interface Track {
  running: boolean;
  /** When the game was first seen gone (waiting for the settle); null = not waiting. */
  closedAt: number | null;
  /** Build and Data.p4k time: a change means the launcher updated the game. */
  files: string;
  filesSince: number;
  updatePending: boolean;
}

interface Due {
  trigger: AutoApply;
  queued: boolean;
}

export const channelKey = (install: string, channel: string) => `${install}/${channel}`;

const filesKey = (c: ChannelSummary) => `${c.build.change ?? ''}|${c.build.version ?? ''}|${c.p4k_time ?? ''}`;

/** Only the WHERE TO GET lines are left for later (the apply itself succeeded). */
const onlyObtain = (c: ChannelSummary) => c.status.state === 'stale' && c.status.reasons.length === 1 && c.status.reasons[0] === STALE_OBTAIN;

/**
 * One id per (channel, game build, change set): the backend's change key (game files, settings,
 * patches, edits) when it sends one, the game files and the stale reasons otherwise, and the
 * last apply's time (a success starts a new set). Not when only the WHERE TO GET lines are
 * stale: an apply that leaves them for later (the datasets not ready) would make a new key at
 * every success and re-apply at every game close; this way it gets one more try per change set.
 */
export function attemptKey(install: string, c: ChannelSummary): string {
  const reasons = c.status.state === 'stale' ? [...c.status.reasons].sort().join(',') : c.status.state;
  const last = onlyObtain(c) ? '' : (c.last_apply?.time ?? '');
  return [channelKey(install, c.channel), filesKey(c), c.change_key ?? '', reasons, last].join('|');
}

const isForeign = (c: ChannelSummary) => c.foreign_file || c.status.state === 'changed-by-another-tool';

/** In words, for the header line, toasts and Activity ("game closed"). */
export const TRIGGER_WORDS: Record<AutoApply, string> = {
  'game-closed': 'game closed',
  'app-start': 'app started',
  'game-updated': 'game updated',
};

export class ApplyQueue {
  private queued = new Set<string>();
  private track = new Map<string, Track>();
  private due = new Map<string, Due>();
  private tried: string[] = [];
  private started = false;

  /** Queued for when its game closes: still waiting, or the game is gone and it waits its turn. */
  isQueued(install: string, channel: string): boolean {
    const k = channelKey(install, channel);
    return this.queued.has(k) || !!this.due.get(k)?.queued;
  }

  /** Channels queued now, as keys (those due with a queue included: the UI keeps showing them). */
  queuedKeys(): string[] {
    const out = [...this.queued];
    for (const [k, d] of this.due) if (d.queued && !out.includes(k)) out.push(k);
    return out;
  }

  /** Queue or un-queue; returns whether it is queued now. Only while the game runs (the store checks). */
  toggle(install: string, channel: string): boolean {
    const k = channelKey(install, channel);
    if (this.isQueued(install, channel)) {
      this.queued.delete(k);
      const d = this.due.get(k);
      // Due with a queue: the queue goes; what "Always" added for the same exit stays.
      if (d?.queued) this.due.set(k, { ...d, queued: false });
      return false;
    }
    this.queued.add(k);
    return true;
  }

  cancel(install: string, channel: string): void {
    const k = channelKey(install, channel);
    this.queued.delete(k);
    this.due.delete(k);
  }

  /**
   * A writing action by hand on this channel (Apply, Remove, Undo, Restore): it wins. The queue,
   * anything due for it, and a game exit or update still settling are dropped, so nothing
   * automatic runs right after it over what the person just did.
   */
  manual(install: string, channel: string): void {
    this.cancel(install, channel);
    const t = this.track.get(channelKey(install, channel));
    if (t) {
      t.closedAt = null;
      t.updatePending = false;
    }
  }

  /** Something waits on a status read soon (a game exit settling, an update settling, a due apply). */
  waiting(): boolean {
    if (this.due.size) return true;
    for (const t of this.track.values()) if (t.closedAt !== null || t.updatePending) return true;
    return false;
  }

  /** A queue exists, or "always" is on with a game running: watch the game closely. */
  armed(auto: boolean): boolean {
    if (this.queued.size) return true;
    if (!auto) return false;
    for (const t of this.track.values()) if (t.running) return true;
    return false;
  }

  /** Was this attempt key tried already? */
  wasTried(key: string): boolean {
    return this.tried.includes(key);
  }

  /**
   * What an apply this queue started did. A skip (`skipped`: a safety check stopped it before
   * anything was written) or an apply that never started (`null`: the app was busy) is not an
   * attempt: the key is forgotten, so the next trigger tries again. Anything else (applied,
   * failed, needs a decision, an error) keeps it: not tried again for the same change set.
   */
  settled(key: string, result: ApplyResult | 'error' | null): void {
    if (result === 'skipped' || result === null) this.tried = this.tried.filter((k) => k !== key);
  }

  private remember(key: string): void {
    if (this.tried.includes(key)) return;
    this.tried.push(key);
    if (this.tried.length > MAX_TRIED) this.tried.splice(0, this.tried.length - MAX_TRIED);
  }

  private addDue(k: string, trigger: AutoApply, queued: boolean): void {
    const d = this.due.get(k);
    this.due.set(k, { trigger: d?.trigger ?? trigger, queued: queued || !!d?.queued });
  }

  /** Read one status: follow the games and the game files, then say what to do now (at most one apply). */
  step(input: StepInput): Decision[] {
    const { now, installs, auto, ready } = input;
    const seen = new Set<string>();
    for (const inst of installs) {
      for (const c of inst.channels) {
        const k = channelKey(inst.id, c.channel);
        seen.add(k);
        const files = filesKey(c);
        let t = this.track.get(k);
        if (!t) {
          t = { running: c.game_running, closedAt: null, files, filesSince: now, updatePending: false };
          this.track.set(k, t);
        } else {
          if (c.game_running) t.closedAt = null;
          else if (t.running) t.closedAt = now;
          t.running = c.game_running;
          if (files !== t.files) {
            t.files = files;
            t.filesSince = now;
            if (this.started) t.updatePending = true;
          }
        }
        // Queued while the game ran, and it is gone without the exit being seen: settle too.
        if (this.queued.has(k) && !c.game_running && t.closedAt === null && !this.due.has(k)) t.closedAt = now;
        if (!c.game_running && t.closedAt !== null && now - t.closedAt >= EXIT_SETTLE_MS) {
          t.closedAt = null;
          const q = this.queued.delete(k);
          if (q || auto) this.addDue(k, 'game-closed', q);
        }
        if (t.updatePending && now - t.filesSince >= UPDATE_SETTLE_MS) {
          t.updatePending = false;
          if (auto && !c.game_running) this.addDue(k, 'game-updated', false);
        }
      }
    }
    for (const k of [...this.track.keys()]) if (!seen.has(k)) this.track.delete(k);
    if (ready && !this.started) {
      this.started = true;
      if (auto) for (const inst of installs) for (const c of inst.channels) if (c.set_up && !c.game_running) this.addDue(channelKey(inst.id, c.channel), 'app-start', false);
    }
    if (input.busy) return [];
    return this.pick(installs, auto);
  }

  private pick(installs: InstallView[], auto: boolean): Decision[] {
    const out: Decision[] = [];
    for (const [k, d] of [...this.due]) {
      const inst = installs.find((i) => i.channels.some((c) => channelKey(i.id, c.channel) === k));
      const c = inst?.channels.find((x) => channelKey(inst.id, x.channel) === k);
      this.due.delete(k);
      if (!inst || !c || !c.set_up) continue;
      if (c.game_running) {
        // Back before it ran: a queue waits for the next exit; "always" sees that exit anyway.
        if (d.queued) this.queued.add(k);
        continue;
      }
      const base = { install: inst.id, channel: c.channel, trigger: d.trigger };
      if (d.queued) {
        if (isForeign(c)) {
          out.push({ ...base, kind: 'note', tone: 'warning', title: `Not applied to ${c.channel}`, detail: `Another tool's text file is in place on ${c.channel}. Use Apply to choose whether to replace it.`, log: 'another-tool', toast: true });
          continue;
        }
        if (c.status.state === 'applied') {
          out.push({ ...base, kind: 'note', tone: 'info', title: `Nothing to apply on ${c.channel}`, detail: 'The game text already matches your settings; nothing was written.', log: 'nothing-to-apply', toast: true });
          continue;
        }
        const key = attemptKey(inst.id, c);
        this.remember(key);
        out.push({ ...base, kind: 'apply', queued: true, key });
        return out;
      }
      if (!auto) continue;
      const key = attemptKey(inst.id, c);
      if (isForeign(c)) {
        // The header already says another tool; one Activity line per key, no message.
        if (c.status.state !== 'applied' && !this.tried.includes(key)) {
          this.remember(key);
          out.push({ ...base, kind: 'note', tone: 'warning', title: `Not applied to ${c.channel}`, detail: `Another tool's text file is in place on ${c.channel}.`, log: 'another-tool', toast: false });
        }
        continue;
      }
      if (c.status.state !== 'stale') continue;
      if (this.tried.includes(key)) continue;
      this.remember(key);
      out.push({ ...base, kind: 'apply', queued: false, key });
      return out;
    }
    return out;
  }
}

/** What the store knows at a status read (`feedQueue`). */
export interface StoreView {
  now: number;
  overview: { first_run: boolean; installs: { id: string; channels: ChannelSummary[] | null | undefined }[] } | null;
  /** The setup wizard is open: nothing automatic until it closes. */
  wizard: boolean;
  /** The settings are read (the app-start check waits for them). */
  settingsRead: boolean;
  auto: boolean;
  /** `write()` runs (an apply, remove, undo or restore). */
  busy: boolean;
  /** A job runs (a game data read, a download). */
  job: boolean;
}

/**
 * The store's glue, pure: feed one status read to the queue. Nothing before the first run is
 * over or while the wizard is open; a running write or job counts as busy (one apply at a time).
 */
export function feedQueue(q: ApplyQueue, v: StoreView): Decision[] {
  const o = v.overview;
  if (!o || o.first_run || v.wizard) return [];
  return q.step({
    now: v.now,
    installs: o.installs.map((i) => ({ id: i.id, channels: Array.isArray(i.channels) ? i.channels : [] })),
    auto: v.auto,
    ready: v.settingsRead,
    busy: v.busy || v.job,
  });
}

/**
 * Why the current channel cannot be queued ("Apply when game closes"), or null. Another tool's
 * file: only Apply by hand (with its confirm) replaces it, so it is not queued at all.
 */
export function queueRefusal(c: Pick<ChannelSummary, 'channel' | 'set_up' | 'foreign_file' | 'status'> | null): { title: string; detail: string } | null {
  if (!c || !c.set_up) return { title: 'Not set up', detail: 'Set up this channel first.' };
  if (isForeign(c as ChannelSummary)) return { title: `Not queued for ${c.channel}`, detail: `Another tool's text file is in place on ${c.channel}. Close the game, then use Apply to choose whether to replace it.` };
  return null;
}

/** Toast words when the queue is set: mentions unsaved edits that would not be included. */
export function queuedToast(channel: string, draftLabel: string | null): { title: string; detail: string } {
  const unsaved = draftLabel ? ` ${draftLabel} has unsaved changes: they are not included unless you save them before the game closes.` : '';
  return { title: `Will apply when ${channel} closes`, detail: `Click the button again to cancel. Activity says what happened.${unsaved}` };
}

/**
 * The detail's last sentence for an apply the app started that did not apply: a skip is tried
 * again at the next trigger only with "Always" on; anything else is not tried again.
 */
export function notDoneTail(result: ApplyResult | null, auto: boolean): string {
  if (result === 'skipped') return auto ? 'It is tried again at the next game close, app start or game update.' : 'Apply by hand, or queue it again.';
  return 'It is not tried again for these changes while the app runs.';
}

/** Toast words for an apply the app started: the outcome's title with why it ran. */
export function autoTitle(title: string, trigger: AutoApply): string {
  const why = TRIGGER_WORDS[trigger];
  return /^Applied to /.test(title) ? title.replace(/^Applied to (\S+)/, `Applied to $1 automatically (${why})`) : `${title} (automatic apply: ${why})`;
}
