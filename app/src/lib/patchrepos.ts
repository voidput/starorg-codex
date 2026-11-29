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

/** The Add dialog's address check, as core's `RepoAddr::parse` (the backend checks again). */
export function addressProblem(url: string): string | null {
  const t = url.trim();
  if (!t) return 'Type the address of a GitHub repository.';
  const m = /^https:\/\/github\.com\/([A-Za-z0-9-]{1,39})\/([A-Za-z0-9._-]{1,100}?)(\.git)?\/?$/i.exec(t);
  if (!m || m[2] === '.' || m[2] === '..') return 'Only addresses like https://github.com/<owner>/<name> are accepted.';
  if (`${m[1]}/${m[2]}`.toLowerCase() === 'voidput/starorg-codex-patches') return 'It is already there as the official repository.';
  return null;
}

/** The address as it is stored: lower case, no `.git`, no trailing slash. */
export function canonicalAddress(url: string): string {
  return url.trim().replace(/\/$/, '').replace(/\.git$/i, '').toLowerCase();
}

/** The commands the Add dialog uses (the contract client, or a fake in tests). */
export interface AddApi {
  previewPatchRepo: (req: { url: string }) => Promise<RepoReview>;
  reviewPatchRepo: (req: { key: string }) => Promise<RepoReview>;
  cancelPatchRepoPreview: (req: { key: string }) => Promise<unknown>;
  addPatchRepo: (req: { key: string; commit: string }) => Promise<PatchReposView>;
}

export type AddStep = 'address' | 'notice' | 'review';

/** The Add dialog's state; the dialog holds it in `$state`, so the steps below are reactive. */
export interface AddFlow {
  step: AddStep;
  url: string;
  problem: string | null;
  busy: boolean;
  review: RepoReview | null;
  /** The key fetched and not added yet: closing the dialog deletes it. */
  fetched: string | null;
}

/** A new flow: at the address, or at the notice for a listed repo that was never reviewed. */
export function addFlow(reviewOnly: boolean): AddFlow {
  return { step: reviewOnly ? 'notice' : 'address', url: '', problem: null, busy: false, review: null, fetched: null };
}

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

/** Step 1 -> 2: the address is checked here; nothing is requested. */
export function addNext(f: AddFlow): void {
  f.problem = addressProblem(f.url);
  if (!f.problem) f.step = 'notice';
}

/** Step 2 -> 3: Fetch (the only step that makes a request). `key` reviews a listed repo. */
export async function addFetch(f: AddFlow, api: AddApi, key: string | null): Promise<void> {
  f.busy = true;
  f.problem = null;
  try {
    const r = key ? await api.reviewPatchRepo({ key }) : await api.previewPatchRepo({ url: f.url.trim() });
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
    f.problem = message(e);
    return null;
  } finally {
    f.busy = false;
  }
}

/** Cancel, or the dialog closed: what was fetched and not added is deleted. */
export async function addCancel(f: AddFlow, api: AddApi): Promise<void> {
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
 * At app start, once settings are read. With the master switch on: the one-time notice first
 * (an update from a version without patch repos sees it before the first request), then a
 * check of the repos that are due, in the background. On a first run the setup wizard names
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
  }
  void deps.check().catch(() => {});
}
