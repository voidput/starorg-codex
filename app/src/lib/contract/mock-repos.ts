/**
 * Patch repos for the in-browser mock (mock.ts), like the Rust mock (mock_patch_repos.rs):
 * the official repo, published and pinned, with an opt-in patch and a copy that replaces the
 * built-in `syn-typo-cargo`; one added repo with a waiting update and a skipped file. Add,
 * review, accept and remove change this state. Seeded from samples.gen.json; nothing is
 * downloaded.
 *
 * URL switches: `?repos=off` (master switch off), `?repos=limited` (GitHub's request limit used
 * up until a fixed time), `?repos=unpublished` (the official repo has no id yet).
 */
import { ContractError } from './client';
import samples from './samples.gen.json';
import type * as T from './types';
import { OFFICIAL_REPO, addressProblem, canonicalAddress, tokenProblem } from '../patchrepos';

const S = samples as unknown as {
  list_patch_repos: T.PatchReposView;
  list_patches: T.PatchView[];
  review_patch_repo: T.RepoReview;
  preview_patch_repo: T.RepoReview;
};
const clone = <X>(x: X): X => structuredClone(x);
const fail = (code: T.ErrorCode, message: string): never => {
  throw new ContractError({ code, message, detail: null });
};

/** The built-in patch the official repo's copy replaces (as mock_patch_repos.rs). */
export const REPLACED = 'syn-typo-cargo';
const OFFICIAL = 'official';
const MAX_ADDED = 20;
const CHECKED = '2026-11-14T21:30:05Z';

/** `https://github.com/<owner>/<name>` (optional `/` or `.git`) to its key, with the Add dialog's check (patchrepos.ts). */
function repoKey(url: string): string {
  const key = canonicalAddress(url).replace(/^https:\/\/github\.com\//, '');
  if (key === OFFICIAL_REPO) return OFFICIAL;
  const problem = addressProblem(url);
  return problem ? fail('invalid', problem) : key;
}

/** The patches a review brings, as Patches rows. */
function patchesOf(r: T.RepoReview): T.PatchView[] {
  return r.diff.patches
    .filter((p) => p.kind !== 'removed')
    .map((p) => ({ id: `${r.key}/${p.id}`, title: p.title, description: '', keys: p.entries.length, origin: 'repo', state: 'applies', enabled: p.default_on, repo: r.key, replaces_builtin: false, default_on: p.default_on, overridden_by: [] }));
}

/** The real backend's switch rule: `disabled` wins, an opt-in patch needs `enabled`. */
export function switchPatch(p: T.Profile, qid: string, defaultOn: boolean, on: boolean) {
  p.patches_enabled = p.patches_enabled.filter((x) => x !== qid);
  p.patches_disabled = p.patches_disabled.filter((x) => x !== qid);
  if (on && !defaultOn) p.patches_enabled.push(qid);
  else if (!on && defaultOn) p.patches_disabled.push(qid);
}

export function createRepoMock(params: URLSearchParams) {
  const repos: T.PatchRepoView[] = clone(S.list_patch_repos.repos);
  if (params.get('repos') === 'unpublished') Object.assign(repos[0]!, { published: false, pin: null, patches: 0, description: '' });
  const pinned = new Map<string, T.PatchView[]>();
  for (const p of S.list_patches.filter((x) => x.origin === 'repo' && !x.replaces_builtin)) {
    const key = p.repo!;
    pinned.set(key, [...(pinned.get(key) ?? []), { ...clone(p), enabled: p.default_on, state: 'applies' }]);
  }
  if (params.get('repos') === 'unpublished') pinned.delete(OFFICIAL);
  const waiting = new Map<string, T.RepoReview>([[S.review_patch_repo.key, clone(S.review_patch_repo)]]);
  const previews = new Map<string, T.RepoReview>();
  const withToken = new Set<string>();
  /** Whether a token was given (its shape checked as in Rust); the mock keeps no token. */
  const given = (token: string | null): boolean => {
    if (!token?.trim()) return false;
    const problem = tokenProblem(token);
    return problem ? fail('invalid', problem) : true;
  };
  const limited = params.get('repos') === 'limited' ? '2026-11-14T22:14:00Z' : null;
  const get = (key: string) => repos.find((r) => r.key === key) ?? fail('not-found', `${key} is not in the list.`);
  const view = (download: boolean): T.PatchReposView => ({ download, repos: clone(repos), rate_limited_until: limited });
  const on = (r: T.PatchRepoView) => r.enabled && r.pin !== null;

  return {
    view,
    /** The official copy of REPLACED is in use. */
    replaces: () => repos.some((r) => r.official && on(r)),
    /** Pinned patches of every repo that is on, with this profile's switches. */
    patches: (p: T.Profile): T.PatchView[] =>
      repos
        .filter(on)
        .flatMap((r) => pinned.get(r.key) ?? [])
        .map((x) => {
          const enabled = !p.patches_disabled.includes(x.id) && (p.patches_enabled.includes(x.id) || x.default_on);
          // Options switch as `<qid>#<option>` in the same lists, as in Rust.
          const options = (x.options ?? []).map((o) => {
            const q = `${x.id}#${o.id}`;
            return { ...o, enabled: !p.patches_disabled.includes(q) && (p.patches_enabled.includes(q) || o.default) };
          });
          return { ...clone(x), enabled, state: enabled ? x.state : 'disabled', options };
        }),
    find: (qid: string) => [...pinned.values()].flat().find((x) => x.id === qid) ?? null,
    setEnabled: (key: string, enabled: boolean) => {
      const r = get(key);
      if (enabled && !r.pin) fail('invalid', 'Review it first: it has no reviewed content yet.');
      r.enabled = enabled;
    },
    check: (key: string | null) => {
      for (const r of repos) if (r.enabled && (key === null || key === r.key)) Object.assign(r, { checked_at: CHECKED, error: null });
    },
    /** Test: the token's shape is checked as in Rust; nothing is asked or kept. */
    testToken: (key: string, token: string | null): string => {
      if (key === OFFICIAL) fail('invalid', 'The official repository is public.');
      const r = get(key);
      if (!given(token) && !r.private) fail('invalid', 'Paste the access token to test.');
      return `GitHub let the token read ${key}: newest commit 1a2b3c4 (2026-11-14).`;
    },
    setToken: (key: string, token: string | null) => {
      if (key === OFFICIAL) fail('invalid', 'The official repository is public.');
      get(key).private = given(token);
    },
    preview: (url: string, token: string | null): T.RepoReview => {
      const priv = given(token);
      const key = repoKey(url);
      if (key === OFFICIAL) fail('invalid', 'It is already there as the official repository.');
      if (repos.some((r) => r.key === key)) fail('invalid', `${key} is already in the list.`);
      if (repos.length > MAX_ADDED) fail('invalid', `At most ${MAX_ADDED} repositories can be added.`);
      const t = S.preview_patch_repo;
      const r: T.RepoReview = { ...clone(t), key, url: `https://github.com/${key}` };
      previews.set(key, r);
      if (priv) withToken.add(key);
      else withToken.delete(key);
      return clone(r);
    },
    cancel: (key: string) => {
      previews.delete(key);
      if (waiting.delete(key)) {
        const r = repos.find((x) => x.key === key);
        if (r) r.candidate = null;
      }
    },
    add: (key: string, commit: string) => {
      const p = previews.get(key);
      if (!p || p.commit !== commit) fail('stale', 'The repository changed since you looked at it.');
      previews.delete(key);
      const list = patchesOf(p!);
      pinned.set(key, list);
      repos.push({ key, official: false, heading: key, url: p!.url, declared_name: p!.declared_name, description: p!.description, enabled: false, private: withToken.has(key), published: true, pin: { commit: p!.commit, date: p!.date }, candidate: null, checked_at: CHECKED, error: null, load_error: null, skipped: [], patches: list.length, config_error: null });
    },
    review: (key: string): T.RepoReview => {
      if (key === OFFICIAL) fail('invalid', 'The official repository is always there; it can only be switched off.');
      return clone(waiting.get(key) ?? fail('not-found', `No update of ${key} is waiting.`));
    },
    accept: (key: string, commit: string) => {
      const r = get(key);
      const w = waiting.get(key);
      if (!w || w.commit !== commit) fail('stale', 'The update changed since you looked at it.');
      waiting.delete(key);
      const list = patchesOf(w!);
      pinned.set(key, list);
      Object.assign(r, { pin: { commit: w!.commit, date: w!.date }, candidate: null, skipped: clone(w!.diff.unreadable), patches: list.length });
    },
    remove: (key: string) => {
      if (key === OFFICIAL) fail('invalid', 'the official repository cannot be removed; switch it off instead');
      get(key);
      repos.splice(repos.findIndex((r) => r.key === key), 1);
      pinned.delete(key);
      waiting.delete(key);
    },
  };
}
