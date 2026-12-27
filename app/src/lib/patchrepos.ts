/**
 * Patch repos on the Patches screen (spec patch-repos, Screens): the list grouped by origin,
 * the words for an overridden patch, the review's sections and the start-up check. Imports
 * types only, so `node --test` can load it without a bundler (tests/patchrepos.test.ts).
 */
import type { PatchRepoView, PatchReposView, PatchView, RepoDiffView, RepoFieldChange, RepoPatchDiff, RepoReview } from './contract/types';

export type GroupKind = 'built-in' | 'official' | 'added' | 'own';

export interface PatchGroup {
  /** `built-in`, `own`, or the repo key. */
  id: string;
  kind: GroupKind;
  heading: string;
  /** The repo of a repo group (its header: switch, pin, Check now ...). */
  repo: PatchRepoView | null;
  patches: PatchView[];
}

/**
 * Built-in, Official, each added repo in list order, Own. A row with `replaces_builtin` sits
 * under Official. Repo groups show even when empty (their header holds the switch and Review);
 * the built-in group only when it has rows; Own always (it holds Add and Import). Config
 * entries that were ignored (`config_error`) have no group. A repo row whose repo is not in the
 * list (it was removed meanwhile) gets a group of its own at the end of the repos.
 */
export function groupPatches(patches: readonly PatchView[], repos: readonly PatchRepoView[]): PatchGroup[] {
  const rows = Array.isArray(patches) ? patches : [];
  const list = (Array.isArray(repos) ? repos : []).filter((r) => !r.config_error);
  const builtin = rows.filter((p) => p.origin === 'built-in');
  const own = rows.filter((p) => p.origin === 'user');
  const repoRows = rows.filter((p) => p.origin === 'repo');
  const out: PatchGroup[] = [];
  if (builtin.length) out.push({ id: 'built-in', kind: 'built-in', heading: 'Built-in', repo: null, patches: builtin });
  const official = list.filter((r) => r.official);
  const added = list.filter((r) => !r.official);
  for (const r of [...official, ...added]) {
    out.push({ id: r.key, kind: r.official ? 'official' : 'added', heading: r.heading, repo: r, patches: repoRows.filter((p) => p.repo === r.key) });
  }
  const known = new Set(list.map((r) => r.key));
  for (const key of [...new Set(repoRows.map((p) => p.repo ?? ''))].filter((k) => !known.has(k))) {
    out.push({ id: key, kind: key === 'official' ? 'official' : 'added', heading: key || 'Repository', repo: null, patches: repoRows.filter((p) => (p.repo ?? '') === key) });
  }
  out.push({ id: 'own', kind: 'own', heading: 'Your own patches', repo: null, patches: own });
  return out;
}

/** "Overridden by <title>" (the first taker by title when it is listed, else its id), with "+n" for more. */
export function overriddenLabel(p: PatchView, all: readonly PatchView[]): string | null {
  const by = Array.isArray(p.overridden_by) ? p.overridden_by : [];
  if (p.state !== 'overridden' || !by.length) return null;
  const name = (id: string) => all.find((x) => x.id === id)?.title ?? id;
  return `Overridden by ${name(by[0]!)}${by.length > 1 ? ` +${by.length - 1}` : ''}`;
}

/** The hint under an overridden badge: every taker by its id. */
export function overriddenHint(p: PatchView): string | null {
  const by = Array.isArray(p.overridden_by) ? p.overridden_by : [];
  if (p.state !== 'overridden' || !by.length) return null;
  return `${by.join(', ')} ${by.length > 1 ? 'write' : 'writes'} the same key and ${by.length > 1 ? 'come' : 'comes'} later in the order, so ${by.length > 1 ? 'they are' : 'it is'} used instead. Not a problem.`;
}

/** The status beside a repo's heading: its pinned version (with its date when GitHub gave one) and patch count. */
export function repoStatus(repo: PatchRepoView, date: (iso: string) => string): string {
  if (!repo.published) return 'Not published yet';
  if (repo.pin) {
    const n = `${repo.patches} ${repo.patches === 1 ? 'patch' : 'patches'}`;
    return repo.pin.date ? `Version from ${date(repo.pin.date)} · ${n}` : `Downloaded version · ${n}`;
  }
  return repo.official ? 'Nothing downloaded yet' : 'Not reviewed yet';
}

export interface CheckState {
  /** The master switch. */
  download: boolean;
  /** The screen's own check is running. */
  checking: boolean;
  /** GitHub's request limit is used up until this time (already formatted), or null. */
  rateLimitedUntil: string | null;
}

/** Why Check now cannot be pressed for this repo, or null when it can. */
export function checkBlocked(repo: PatchRepoView, s: CheckState): string | null {
  if (!s.download) return 'Downloading is off (Settings > Online and privacy).';
  if (!repo.published) return 'The app does not ask for it yet.';
  // An added repo nobody reviewed cannot be switched on either: the way on is Review.
  if (!repo.official && !repo.pin) return 'Review it first.';
  if (!repo.enabled) return 'Switch it on to check it.';
  if (s.rateLimitedUntil) return `GitHub's request limit is used up until ${s.rateLimitedUntil}.`;
  if (s.checking) return 'The repositories are being checked.';
  return null;
}

/** An opt-in patch (off by default) that nobody switched on. */
export const offByDefault = (p: PatchView): boolean => p.origin === 'repo' && !p.default_on && !p.enabled;

/** "3 changed, 1 new, 1 removed". */
export function countLine(d: RepoDiffView): string {
  return `${d.changed} changed, ${d.new} new, ${d.removed} removed`;
}

export interface ReviewSection {
  id: 'new' | 'changed' | 'removed';
  title: string;
  patches: RepoPatchDiff[];
}

/** New, Changed, Removed, in that order; empty sections left out. */
export function reviewSections(d: RepoDiffView): ReviewSection[] {
  const ps = Array.isArray(d.patches) ? d.patches : [];
  const s: ReviewSection[] = [
    { id: 'new', title: 'New', patches: ps.filter((p) => p.kind === 'new') },
    { id: 'changed', title: 'Changed', patches: ps.filter((p) => p.kind === 'changed') },
    { id: 'removed', title: 'Removed', patches: ps.filter((p) => p.kind === 'removed') },
  ];
  return s.filter((x) => x.patches.length);
}

export type GuardWord = 'yes' | 'no' | 'changed' | 'dropped' | 'added';

/**
 * A change to `expect_sha256` as the review names it: a new entry has a guard (`yes`) or not
 * (`no`); a changed one gains it (`added`), changes it (`changed`) or loses it (`dropped`, which
 * the review highlights: the entry no longer checks the game's text before it writes).
 */
export function guardWord(f: RepoFieldChange, kind: RepoPatchDiff['kind']): GuardWord {
  if (kind === 'new') return f.new ? 'yes' : 'no';
  if (kind === 'removed') return f.old ? 'yes' : 'no';
  if (f.old && !f.new) return 'dropped';
  if (!f.old && f.new) return 'added';
  return 'changed';
}

/** A new entry of a new patch that has no guard at all lists no `expect_sha256` change: name it. */
export function hasGuardField(fields: readonly RepoFieldChange[]): boolean {
  return fields.some((f) => f.field === 'expect_sha256');
}

/** The official repository's key part of its address (`<owner>/<name>`). */
export const OFFICIAL_REPO = 'voidput/starorg-codex-patches';

/** The words for an address of the wrong shape; the backend says the same. */
export const ADDRESS_SHAPE = 'Only addresses like https://github.com/<owner>/<name> are accepted.';

/**
 * The Add dialog's address check, as core's `RepoAddr::parse` (the backend checks again): one
 * trailing `/` or `.git`, and a name that does not still end in `.git` (GitHub has none, and
 * the stored form would read back as another repository). The mocks use it too.
 */
export function addressProblem(url: string): string | null {
  const t = url.trim();
  if (!t) return 'Type the address of a GitHub repository.';
  const m = /^https:\/\/github\.com\/([A-Za-z0-9-]{1,39})\/([A-Za-z0-9._-]{1,100}?)(\.git)?\/?$/i.exec(t);
  if (!m || m[2] === '.' || m[2] === '..' || /\.git$/i.test(m[2]!)) return ADDRESS_SHAPE;
  if (`${m[1]}/${m[2]}`.toLowerCase() === OFFICIAL_REPO) return 'It is already there as the official repository.';
  return null;
}

/** The address as it is stored: lower case, no `.git`, no trailing slash. */
export function canonicalAddress(url: string): string {
  return url.trim().replace(/\/$/, '').replace(/\.git$/i, '').toLowerCase();
}

/**
 * A DOM id from a group or patch id (repo keys and qids hold `/`, `.` and `_`): letters,
 * digits and `-` stay, every other character becomes `_<hex>_`, so two ids never share one
 * (`o/a.b` and `o/a_b` stay apart).
 */
export function domId(prefix: string, id: string): string {
  return `${prefix}-${id.replace(/[^A-Za-z0-9-]/g, (c) => `_${c.codePointAt(0)!.toString(16)}_`)}`;
}

/** The commands the Add dialog uses (the contract client, or a fake in tests). */
export interface AddApi {
  previewPatchRepo: (req: { url: string; token: string | null }) => Promise<RepoReview>;
  reviewPatchRepo: (req: { key: string }) => Promise<RepoReview>;
  cancelPatchRepoPreview: (req: { key: string }) => Promise<unknown>;
  addPatchRepo: (req: { key: string; commit: string }) => Promise<PatchReposView>;
}

export type AddStep = 'address' | 'notice' | 'review';

/** The Add dialog's state; the dialog holds it in `$state`, so the steps below are reactive. */
export interface AddFlow {
  step: AddStep;
  url: string;
  /** "This repository is private": Fetch sends the token to the backend, which keeps it. */
  private: boolean;
  /** The access token as typed; emptied once Fetch worked or the dialog closed. */
  token: string;
  problem: string | null;
  /** Shown above the review: why it is shown again. */
  note: string | null;
  busy: boolean;
  review: RepoReview | null;
  /** The key fetched and not added yet: closing the dialog deletes it. */
  fetched: string | null;
  /** The dialog was closed (Cancel, Escape): a Fetch still running deletes what it brings. */
  closed: boolean;
}

/** A new flow: at the address, or at the notice for a listed repo that was never reviewed. */
export function addFlow(reviewOnly: boolean): AddFlow {
  return { step: reviewOnly ? 'notice' : 'address', url: '', private: false, token: '', problem: null, note: null, busy: false, review: null, fetched: null, closed: false };
}

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));
/** The backend's own signal that what was shown changed meanwhile (`ErrorCode::Stale`). */
export const isStale = (e: unknown): boolean => !!e && typeof e === 'object' && (e as { code?: unknown }).code === 'stale';

/** Why a typed access token cannot be used, as the backend checks it (`RepoToken::parse`), or null. */
export function tokenProblem(token: string): string | null {
  const t = token.trim();
  if (!t) return 'Paste the access token.';
  if (t.startsWith('ssh-') || t.includes('PRIVATE KEY')) return "That is an SSH key. GitHub's download addresses take only an access token.";
  return /^github_pat_[A-Za-z0-9_]{20,244}$/.test(t) ? null : 'Only a fine-grained access token is accepted (it starts with github_pat_). Other tokens can do more than read one repository.';
}

/** Step 1 -> 2: the address is checked here; nothing is requested. */
export function addNext(f: AddFlow): void {
  f.problem = addressProblem(f.url) ?? (f.private ? tokenProblem(f.token) : null);
  if (!f.problem) f.step = 'notice';
}

/** Step 2 -> 3: Fetch (the only step that makes a request). `key` reviews a listed repo. */
export async function addFetch(f: AddFlow, api: AddApi, key: string | null): Promise<void> {
  f.busy = true;
  f.problem = null;
  try {
    const r = key ? await api.reviewPatchRepo({ key }) : await api.previewPatchRepo({ url: f.url.trim(), token: f.private ? f.token.trim() : null });
    if (f.closed) {
      // Closed while it ran: what it fetched is not wanted.
      await api.cancelPatchRepoPreview({ key: r.key });
      return;
    }
    f.token = '';
    f.review = r;
    f.fetched = r.key;
    f.step = 'review';
  } catch (e) {
    f.problem = message(e);
  } finally {
    f.busy = false;
  }
}

/** Step 4: Add accepts the commit shown as the first pin (the repo stays off). */
export async function addConfirm(f: AddFlow, api: AddApi): Promise<PatchReposView | null> {
  if (!f.review) return null;
  f.busy = true;
  f.problem = null;
  try {
    const v = await api.addPatchRepo({ key: f.review.key, commit: f.review.commit });
    f.fetched = null;
    return v;
  } catch (e) {
    if (isStale(e) && f.private) {
      // The backend forgot the access token at this failed Add: what was fetched is
      // deleted, and the token is typed again at the address.
      await forgetFetched(f, api);
      f.review = null;
      f.step = 'address';
      f.problem = 'The repository changed since you looked at it. Paste the access token and press Fetch again.';
    } else if (isStale(e)) {
      // Fetched again meanwhile: nothing was added; show what the repository holds now.
      const key = f.review.key;
      f.review = null;
      try {
        f.review = await api.reviewPatchRepo({ key });
        f.note = 'The repository changed since you looked at it. This is what it holds now; nothing was added.';
      } catch (e2) {
        // Nothing to review any more: back to the notice, where Fetch asks again.
        await forgetFetched(f, api);
        f.step = 'notice';
        f.problem = message(e2);
      }
    } else {
      f.problem = message(e);
    }
    return null;
  } finally {
    f.busy = false;
  }
}

/** What was fetched and not added is deleted before the flow forgets it (no preview, and no
 * waiting access token, is left behind in the backend). */
async function forgetFetched(f: AddFlow, api: AddApi): Promise<void> {
  const key = f.fetched;
  f.fetched = null;
  if (key) await api.cancelPatchRepoPreview({ key }).catch(() => undefined);
}

/** Cancel, or the dialog closed: what was fetched and not added is deleted (also when Fetch is still running). */
export async function addCancel(f: AddFlow, api: AddApi): Promise<void> {
  f.closed = true;
  f.token = '';
  const key = f.fetched;
  f.fetched = null;
  if (key) await api.cancelPatchRepoPreview({ key });
}

export interface StartDeps {
  /** The notice was shown before. */
  seen: () => boolean;
  markSeen: () => void;
  /** Show the notice. */
  notify: () => void;
  /** check_patch_repos({ key: null, reason: 'start' }). */
  check: () => Promise<unknown>;
}

/**
 * At app start, once settings are read. With the master switch on: a check of the repos that
 * are due, in the background. The start that shows the one-time notice (an update from a
 * version without patch repos) asks nothing, so the person can switch downloads off before
 * the first request; the next start, or opening Patches, checks. On a first run the setup wizard names
 * the switch instead, so the notice is only marked as seen and nothing is asked before the
 * wizard is done (opening Patches checks). With the switch off nothing is asked.
 */
export function startPatchRepos(download: boolean, firstRun: boolean, deps: StartDeps): void {
  if (!download) return;
  if (firstRun) {
    deps.markSeen();
    return;
  }
  if (!deps.seen()) {
    deps.markSeen();
    deps.notify();
    return;
  }
  void deps.check().catch(() => {});
}
