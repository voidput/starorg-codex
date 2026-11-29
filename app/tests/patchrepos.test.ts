// Patch repos on the Patches screen (spec patch-repos, Screens): grouping by origin, the
// overridden words, the review's sections and guards, the Add dialog's address check, and the
// start-up order (notice once, then a check; nothing with the switch off). Run: npm test.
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
  countLine,
  groupPatches,
  guardWord,
  offByDefault,
  overriddenHint,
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

test('at start: the notice once, before the first check', () => {
  const a = startDeps(false);
  startPatchRepos(true, false, a.deps);
  assert.deepEqual(a.calls, ['mark', 'notice', 'check']);
  startPatchRepos(true, false, a.deps);
  assert.deepEqual(a.calls, ['mark', 'notice', 'check', 'check'], 'shown once');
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
      previewPatchRepo: async (req: { url: string }) => (calls.push(`preview ${req.url}`), review),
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
  const failing = { ...api, previewPatchRepo: async () => Promise.reject(new Error('Turn on "Download patches from patch repositories" under Settings -> Network first.')) };
  f.url = 'https://github.com/a/b';
  addNext(f);
  await addFetch(f, failing, null);
  assert.equal(f.step, 'notice');
  assert.match(f.problem!, /Settings -> Network/);
  assert.equal(f.fetched, null);
});
