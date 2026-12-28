// Patch repos on the Patches screen (spec patch-repos, Screens): grouping by origin, the
// overridden words, the review's sections and guards, the Add dialog's address check, and the
// start-up order (notice once, a check from the next start on; nothing with the switch off). Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import {
  addCancel,
  addConfirm,
  addFetch,
  addFlow,
  addNext,
  addressProblem,
  canonicalAddress,
  checkBlocked,
  countLine,
  domId,
  isStale,
  repoStatus,
  groupPatches,
  guardWord,
  offByDefault,
  overriddenHint,
  tokenProblem,
  overriddenLabel,
  reviewSections,
  startPatchRepos,
} from '../src/lib/patchrepos.ts';
import type { PatchRepoView, PatchView, RepoDiffView, RepoReview } from '../src/lib/contract/types.ts';

const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));

const row = (id: string, origin: PatchView['origin'], repo: string | null = null, extra: Partial<PatchView> = {}): PatchView => ({
  id,
  title: id,
  description: '',
  keys: 1,
  origin,
  state: 'applies',
  enabled: true,
  repo,
  replaces_builtin: false,
  default_on: true,
  overridden_by: [],
  ...extra,
});

const repo = (key: string, extra: Partial<PatchRepoView> = {}): PatchRepoView => ({
  key,
  official: key === 'official',
  heading: key === 'official' ? 'Official StarOrg Codex patches' : key,
  url: `https://github.com/${key}`,
  declared_name: null,
  description: '',
  enabled: true,
  published: true,
  pin: null,
  candidate: null,
  checked_at: null,
  error: null,
  skipped: [],
  patches: 0,
  config_error: null,
  ...extra,
});

test('groups in the order built-in, official, each added repo, own', () => {
  const patches = [
    row('mine', 'user'),
    row('b/c/x', 'repo', 'b/c'),
    row('fix', 'built-in'),
    row('name-fixes', 'repo', 'official', { replaces_builtin: true }),
    row('official/pure', 'repo', 'official'),
    row('a/z/y', 'repo', 'a/z'),
  ];
  const repos = [repo('official'), repo('b/c'), repo('a/z'), repo('d/e'), repo('https://gitlab.com/x', { config_error: 'only github.com' })];
  const g = groupPatches(patches, repos);
  assert.deepEqual(
    g.map((x) => x.id),
    ['built-in', 'official', 'b/c', 'a/z', 'd/e', 'own'],
    'list order of the added repos; an empty repo keeps its header; an ignored entry has no group',
  );
  assert.deepEqual(g[1]!.patches.map((p) => p.id), ['name-fixes', 'official/pure'], 'the copy that replaces a built-in sits under Official');
  assert.deepEqual(g[4]!.patches, []);
  assert.equal(g[1]!.repo?.official, true);
  assert.equal(g[5]!.kind, 'own');
});

test('the built-in group shows only with rows; own always', () => {
  const g = groupPatches([], [repo('official')]);
  assert.deepEqual(g.map((x) => x.id), ['official', 'own']);
  assert.deepEqual(groupPatches(null as unknown as PatchView[], null as unknown as PatchRepoView[]).map((x) => x.id), ['own']);
});

test('a repo patch whose repo is not listed keeps a group of its own', () => {
  const g = groupPatches([row('gone/r/x', 'repo', 'gone/r')], [repo('official')]);
  assert.deepEqual(g.map((x) => x.id), ['official', 'gone/r', 'own']);
});

test('overridden names the taker by title, and the badge stays neutral words', () => {
  const taker = row('mine', 'user', null, { title: 'My fix' });
  const p = row('official/x', 'repo', 'official', { state: 'overridden', overridden_by: ['mine'] });
  assert.equal(overriddenLabel(p, [p, taker]), 'Overridden by My fix');
  assert.match(overriddenHint(p)!, /^mine writes the same key and comes later in the order/);
  const two = { ...p, overridden_by: ['mine', 'a/b/x'] };
  assert.equal(overriddenLabel(two, [two, taker]), 'Overridden by My fix +1');
  assert.equal(overriddenLabel(row('y', 'built-in'), []), null);
});

test('an opt-in patch that is off reads off by default', () => {
  assert.equal(offByDefault(row('official/p', 'repo', 'official', { default_on: false, enabled: false })), true);
  assert.equal(offByDefault(row('official/p', 'repo', 'official', { default_on: false, enabled: true })), false);
  assert.equal(offByDefault(row('fix', 'built-in', null, { enabled: false })), false);
});

const diff = (extra: Partial<RepoDiffView>): RepoDiffView => ({ changed: 0, new: 0, removed: 0, patches: [], defaults: [], unreadable: [], ...extra });

test('review sections: new, changed, removed; a dropped guard is named', () => {
  const d = diff({
    changed: 1,
    new: 1,
    removed: 1,
    patches: [
      { id: 'gone', title: 'Gone', kind: 'removed', builds: 'any build', default_on: true, fields: [], entries: [] },
      {
        id: 'fix',
        title: 'Fix',
        kind: 'changed',
        builds: 'any build',
        default_on: true,
        fields: [],
        entries: [{ entry: 'loc:0', key: 'k', op: 'set', fields: [{ field: 'expect_sha256', old: 'aa', new: null }] }],
      },
      { id: 'new', title: 'New', kind: 'new', builds: 'any build', default_on: false, fields: [], entries: [] },
    ],
  });
  assert.equal(countLine(d), '1 changed, 1 new, 1 removed');
  assert.deepEqual(reviewSections(d).map((s) => s.id), ['new', 'changed', 'removed']);
  assert.deepEqual(reviewSections(diff({})), []);
  const f = d.patches[1]!.entries[0]!.fields[0]!;
  assert.equal(guardWord(f, 'changed'), 'dropped');
  assert.equal(guardWord({ field: 'expect_sha256', old: null, new: 'bb' }, 'changed'), 'added');
  assert.equal(guardWord({ field: 'expect_sha256', old: 'aa', new: 'bb' }, 'changed'), 'changed');
  assert.equal(guardWord({ field: 'expect_sha256', old: null, new: 'bb' }, 'new'), 'yes');
});

test('the sample review carries a default change and every section the dialog shows', () => {
  const r = samples.review_patch_repo as RepoReview;
  assert.ok(r.commit.length === 40);
  assert.ok(Array.isArray(r.diff.defaults));
  assert.ok(reviewSections(r.diff).length > 0);
  assert.match(countLine(r.diff), /^\d+ changed, \d+ new, \d+ removed$/);
});

test('the Add dialog refuses bad and official addresses before any request', () => {
  assert.equal(addressProblem('https://github.com/SomeOrg/their-patches.git'), null);
  assert.equal(addressProblem('https://github.com/a/b/'), null);
  assert.match(addressProblem('')!, /Type the address/);
  assert.match(addressProblem('http://github.com/a/b')!, /Only addresses like/);
  assert.match(addressProblem('https://gitlab.com/a/b')!, /Only addresses like/);
  assert.match(addressProblem('https://github.com/a/..')!, /Only addresses like/);
  assert.match(addressProblem('https://github.com/voidput/starorg-codex-patches')!, /official repository/);
  assert.equal(canonicalAddress(' https://github.com/SomeOrg/Their-Patches.git '), 'https://github.com/someorg/their-patches');
  // GitHub has no name ending in .git: one `.git` is stripped, a second refuses the address.
  assert.match(addressProblem('https://github.com/a/x.git.git')!, /Only addresses like/);
  assert.equal(addressProblem('https://github.com/a/x.gitx'), null);
});

test('DOM ids of groups and rows stay apart where the ids differ', () => {
  const ids = ['o/a.b', 'o/a_b', 'o/a-b', 'o_a.b', 'official/x', 'x'];
  const dom = ids.map((i) => domId('group', i));
  assert.equal(new Set(dom).size, ids.length, dom.join(' '));
  for (const d of dom) assert.match(d, /^[A-Za-z0-9_-]+$/);
  assert.equal(domId('skip', 'plain-id'), 'skip-plain-id');
});

test('header status: no "from —" when the pin has no date', () => {
  const date = (iso: string) => `D(${iso})`;
  const pin = { commit: 'c'.repeat(40), date: '' };
  assert.equal(repoStatus(repo('a/b', { pin, patches: 3 }), date), 'Downloaded version · 3 patches');
  assert.equal(repoStatus(repo('a/b', { pin: { ...pin, date: '2026-11-20T10:00:00Z' }, patches: 1 }), date), 'Version from D(2026-11-20T10:00:00Z) · 1 patch');
  assert.equal(repoStatus(repo('a/b'), date), 'Not reviewed yet');
  assert.equal(repoStatus(repo('official', { published: false }), date), 'Not published yet');
});

test('why Check now is off: review first for an unreviewed repo, and while the screen checks', () => {
  const s = { download: true, checking: false, rateLimitedUntil: null };
  const pin = { commit: 'c'.repeat(40), date: '' };
  // Added from the command line: off and never reviewed; its switch is off too.
  assert.equal(checkBlocked(repo('cli/added', { enabled: false }), s), 'Review it first.');
  assert.equal(checkBlocked(repo('a/b', { enabled: false, pin }), s), 'Switch it on to check it.');
  assert.equal(checkBlocked(repo('a/b', { pin }), s), null);
  assert.match(checkBlocked(repo('a/b', { pin }), { ...s, checking: true })!, /being checked/);
  assert.match(checkBlocked(repo('a/b', { pin }), { ...s, rateLimitedUntil: '14:32' })!, /until 14:32/);
  assert.match(checkBlocked(repo('a/b', { pin }), { ...s, download: false })!, /Downloading is off/);
  assert.equal(checkBlocked(repo('official', { pin }), s), null);
});

function startDeps(seenBefore: boolean) {
  const calls: string[] = [];
  let seen = seenBefore;
  return {
    calls,
    deps: {
      seen: () => seen,
      markSeen: () => {
        seen = true;
        calls.push('mark');
      },
      notify: () => calls.push('notice'),
      check: () => {
        calls.push('check');
        return Promise.resolve();
      },
    },
  };
}

test('at start: the notice once, and no check on the start that shows it', () => {
  const a = startDeps(false);
  startPatchRepos(true, false, a.deps);
  assert.deepEqual(a.calls, ['mark', 'notice'], 'nothing is asked while the notice is new');
  startPatchRepos(true, false, a.deps);
  assert.deepEqual(a.calls, ['mark', 'notice', 'check'], 'shown once; the next start checks');
  startPatchRepos(true, false, a.deps);
  assert.deepEqual(a.calls, ['mark', 'notice', 'check', 'check']);
});

test('at start with the switch off: no notice and no check', () => {
  const a = startDeps(false);
  startPatchRepos(false, false, a.deps);
  assert.deepEqual(a.calls, []);
});

test('on a first run the wizard names the switch: no notice, no check yet', () => {
  const a = startDeps(false);
  startPatchRepos(true, true, a.deps);
  assert.deepEqual(a.calls, ['mark']);
});

test('a failed start check is swallowed', async () => {
  startPatchRepos(true, false, { seen: () => true, markSeen: () => {}, notify: () => {}, check: () => Promise.reject(new Error('offline')) });
  await new Promise((r) => setTimeout(r, 0));
});

function fakeAddApi() {
  const calls: string[] = [];
  const review = { ...(samples.preview_patch_repo as RepoReview), key: 'someorg/pack' };
  return {
    calls,
    api: {
      previewPatchRepo: async (req: { url: string; token: string | null }) => (calls.push(`preview ${req.url}${req.token ? ' with token' : ''}`), review),
      reviewPatchRepo: async (req: { key: string }) => (calls.push(`review ${req.key}`), review),
      cancelPatchRepoPreview: async (req: { key: string }) => (calls.push(`cancel ${req.key}`), null),
      addPatchRepo: async (req: { key: string; commit: string }) => (calls.push(`add ${req.key} ${req.commit}`), samples.list_patch_repos),
    },
    review,
  };
}

test('add flow: a bad address requests nothing; Fetch, then Cancel deletes what was fetched', async () => {
  const { api, calls } = fakeAddApi();
  const f = addFlow(false);
  f.url = 'https://gitlab.com/a/b';
  addNext(f);
  assert.equal(f.step, 'address');
  assert.match(f.problem!, /Only addresses like/);
  f.url = 'https://github.com/SomeOrg/pack';
  addNext(f);
  assert.equal(f.step, 'notice');
  assert.deepEqual(calls, [], 'no request before Fetch');
  await addFetch(f, api, null);
  assert.equal(f.step, 'review');
  assert.deepEqual(calls, ['preview https://github.com/SomeOrg/pack']);
  await addCancel(f, api);
  assert.deepEqual(calls, ['preview https://github.com/SomeOrg/pack', 'cancel someorg/pack']);
  await addCancel(f, api);
  assert.equal(calls.length, 2, 'cancelled once');
});

test('add flow: a private repository needs a fine-grained token, sent with Fetch and then forgotten', async () => {
  const { api, calls } = fakeAddApi();
  const f = addFlow(false);
  f.url = 'https://github.com/someorg/pack';
  f.private = true;
  addNext(f);
  assert.equal(f.step, 'address');
  assert.match(f.problem!, /Paste/);
  for (const bad of [`ghp_${'a'.repeat(36)}`, 'ssh-ed25519 AAAA', 'github_pat_short', `github_pat_${'a'.repeat(20)} x`]) {
    assert.ok(tokenProblem(bad), bad);
    assert.ok(!tokenProblem(bad)!.includes(bad), 'the message never repeats it');
  }
  assert.match(tokenProblem('ssh-ed25519 AAAA')!, /SSH key/);
  f.token = ` github_pat_${'a'.repeat(40)} `;
  addNext(f);
  assert.equal(f.step, 'notice');
  await addFetch(f, api, null);
  assert.deepEqual(calls, ['preview https://github.com/someorg/pack with token']);
  assert.equal(f.token, '');
  // Unticked: no token goes along.
  const g = addFlow(false);
  Object.assign(g, { url: f.url, token: 'left over', private: false });
  addNext(g);
  await addFetch(g, api, null);
  assert.equal(calls.at(-1), 'preview https://github.com/someorg/pack');
});

test('add flow: Add names the commit shown, and closing after Add cancels nothing', async () => {
  const { api, calls, review } = fakeAddApi();
  const f = addFlow(true);
  assert.equal(f.step, 'notice', 'a listed repo starts at the notice');
  await addFetch(f, api, 'someorg/pack');
  assert.ok(await addConfirm(f, api));
  await addCancel(f, api);
  assert.deepEqual(calls, ['review someorg/pack', `add someorg/pack ${review.commit}`]);
});

test('add flow: closing before Fetch cancels nothing; a failed Fetch shows why', async () => {
  const { api, calls } = fakeAddApi();
  const f = addFlow(false);
  await addCancel(f, api);
  assert.deepEqual(calls, []);
  const failing = { ...api, previewPatchRepo: async () => Promise.reject(new Error('Turn on "Download text fixes from patch repositories" under Settings > Online and privacy first.')) };
  f.url = 'https://github.com/a/b';
  addNext(f);
  await addFetch(f, failing, null);
  assert.equal(f.step, 'notice');
  assert.match(f.problem!, /Settings > Online and privacy/);
  assert.equal(f.fetched, null);
});

test('add flow: closing while Fetch runs deletes what it brings, once', async () => {
  const { api, calls } = fakeAddApi();
  let release!: () => void;
  const slow = { ...api, previewPatchRepo: (req: { url: string; token: string | null }) => new Promise<RepoReview>((r) => (release = () => r(api.previewPatchRepo(req) as unknown as RepoReview))) };
  const f = addFlow(false);
  f.url = 'https://github.com/someorg/pack';
  addNext(f);
  const fetching = addFetch(f, slow, null);
  await addCancel(f, api);
  assert.deepEqual(calls, [], 'nothing fetched yet, nothing to cancel');
  release();
  await fetching;
  assert.deepEqual(calls, ['preview https://github.com/someorg/pack', 'cancel someorg/pack']);
  assert.equal(f.review, null, 'the closed dialog shows nothing');
  assert.equal(f.fetched, null);
});

test('add flow: Add of a commit fetched again meanwhile shows the new review in place', async () => {
  const { api, calls, review } = fakeAddApi();
  const stale = Object.assign(new Error('The repository changed since you looked at it.'), { code: 'stale' });
  assert.ok(isStale(stale) && !isStale(new Error('x')) && !isStale(null));
  const newer = { ...review, commit: 'e'.repeat(40) };
  const f = addFlow(false);
  f.url = 'https://github.com/someorg/pack';
  addNext(f);
  await addFetch(f, api, null);
  const changed = { ...api, addPatchRepo: async () => Promise.reject(stale), reviewPatchRepo: async (req: { key: string }) => (calls.push(`review ${req.key}`), newer) };
  assert.equal(await addConfirm(f, changed), null);
  assert.equal(f.step, 'review');
  assert.equal(f.review?.commit, newer.commit);
  assert.match(f.note!, /changed since you looked/);
  assert.equal(f.problem, null);
  assert.equal(f.fetched, 'someorg/pack', 'Cancel still deletes it');
  // Nothing left to review: back to the notice, where Fetch asks again.
  const gone = { ...changed, reviewPatchRepo: async () => Promise.reject(new Error('someorg/pack is not in the list.')) };
  const before = calls.length;
  await addConfirm(f, gone);
  assert.equal(f.step, 'notice');
  assert.match(f.problem!, /not in the list/);
  assert.deepEqual(calls.slice(before), ['cancel someorg/pack'], 'what was fetched is deleted before it is forgotten');
  assert.equal(f.fetched, null);
});

test('add flow: a private repository that changed meanwhile goes back to the token, and what was fetched is deleted', async () => {
  const { api, calls } = fakeAddApi();
  const stale = Object.assign(new Error('The repository changed since you looked at it.'), { code: 'stale' });
  const f = addFlow(false);
  f.url = 'https://github.com/someorg/pack';
  f.private = true;
  f.token = `github_pat_${'a'.repeat(40)}`;
  addNext(f);
  await addFetch(f, api, null);
  const changed = { ...api, addPatchRepo: async () => Promise.reject(stale) };
  const before = calls.length;
  assert.equal(await addConfirm(f, changed), null);
  // The backend forgot the token at that failed Add: no review is asked for, the token is typed again.
  assert.deepEqual(calls.slice(before), ['cancel someorg/pack']);
  assert.equal(f.step, 'address');
  assert.equal(f.review, null);
  assert.equal(f.fetched, null);
  assert.match(f.problem!, /access token/);
});
