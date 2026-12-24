// Home: the one "what to do now" box per channel state, other-channel row buttons, and Recent
// activity lines in plain words. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { activityLine, appliedBadge, homeBoxes, otherAction, recentLines, whenText } from '../src/lib/home.ts';
import { statusView } from '../src/lib/format.ts';
import type { ChannelSummary, LogEntry } from '../src/lib/contract/types.ts';

const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));
const base: ChannelSummary = {
  ...structuredClone(samples.overview_first_run.installs[0].channels[0]),
  foreign_file: false,
  foreign_tool: null,
  set_up: true,
  status: { state: 'applied' },
};
base.applied_build = structuredClone(base.build);
const ch = (over: Partial<ChannelSummary>): ChannelSummary => ({ ...structuredClone(base), ...over });

test('applied channel: nothing to do', () => {
  const b = homeBoxes(ch({}));
  assert.equal(b.length, 1);
  assert.equal(b[0]!.kind, 'ok');
  assert.match(b[0]!.body, /Apply to LIVE/);
  assert.equal(b[0]!.buttons.length, 0);
});

const items = (b: { items?: { text: string; notes: string[] }[] }) => (b.items ?? []).map((i) => i.text);

test('game updated: one re-apply button, both builds named in words', () => {
  const c = ch({ status: { state: 'stale', reasons: ['build'] }, applied_build: { ...base.build, change: 13_150_002 } });
  const [b] = homeBoxes(c);
  assert.equal(b!.kind, 'stale');
  assert.equal(b!.title, `Re-apply: the game updated to build ${base.build.change}`);
  assert.equal(items(b!).length, 1);
  assert.match(items(b!)[0]!, new RegExp(`updated to 4\\.10\\.0 \\(build ${base.build.change}\\); your text was made for 4\\.10\\.0 \\(build 13150002\\)`));
  assert.equal(b!.body, 'The game shows the old text until you re-apply.');
  assert.deepEqual(b!.buttons.map((x) => x.action), ['apply']);
  assert.equal(appliedBadge(c)?.label, 'Made for another build');
});

test('stale for settings: "your changes", one line per change', () => {
  const [b] = homeBoxes(ch({ status: { state: 'stale', reasons: ['profile', 'overrides'] } }));
  assert.equal(b!.title, 'Re-apply to use your changes');
  assert.deepEqual(items(b!), ['You changed your enhancement settings.', 'You changed your own text edits.']);
  assert.equal(b!.body, 'The game shows the old text until you re-apply.');
});

test('an app update alone: not "your changes"; what is new under it', () => {
  const stale_detail = {
    build_was: base.build.change,
    build_now: base.build.change,
    game_was: '4.10.0',
    game_now: '4.10.0',
    game_files_unread: false,
    output_version_was: 19,
    output_version_now: 20,
    whats_new: ['[BP Owned] on contract titles when you own every blueprint', 'Carried by: which enemies carry an item'],
    whats_new_more: 0,
    patches: null,
    owned_was: null,
    owned_now: 0,
  };
  const [b] = homeBoxes(ch({ status: { state: 'stale', reasons: ['enhancer update'] }, stale_detail }));
  assert.equal(b!.title, 'Re-apply: this version writes new text');
  assert.doesNotMatch(b!.title, /your changes/);
  assert.equal(b!.items![0]!.text, 'This app version writes different text (text version 20; yours is version 19). New since then:');
  assert.deepEqual(b!.items![0]!.notes, stale_detail.whats_new);
  assert.doesNotMatch(JSON.stringify(b), /improved enhancements/);
});

test('only the WHERE TO GET lines missing: says they were not ready, not that something changed', () => {
  const c = ch({ status: { state: 'stale', reasons: ['where to get'] } });
  const [b] = homeBoxes(c);
  assert.equal(b!.kind, 'stale');
  assert.equal(b!.title, 'Re-apply to add the WHERE TO GET lines');
  assert.doesNotMatch(b!.body, /Changed since/);
  assert.match(items(b!)[0]!, /not ready/);
  assert.match(b!.body, /rest of your text is in place/);
  assert.deepEqual(b!.buttons.map((x) => x.action), ['apply']);
  const v = statusView(c.status, true);
  assert.equal(v.label, 'Re-apply needed');
  assert.doesNotMatch(v.hint, /Changed since/);
  assert.match(v.hint, /WHERE TO GET lines were not ready/);
  // With another reason, the change is named as before.
  assert.match(statusView({ state: 'stale', reasons: ['where to get', 'profile'] }, true).hint, /Changed since the last apply: WHERE TO GET lines, your settings/);
});

test('not set up: setup box first, no apply', () => {
  const b = homeBoxes(ch({ set_up: false, status: { state: 'not-applied' }, applied_build: null }));
  assert.equal(b[0]!.kind, 'setup');
  assert.ok(!b.some((x) => x.buttons.some((y) => y.writes)));
});

test("other tool's file: replace button, never 'Matches the game'", () => {
  const c = ch({ foreign_file: true, foreign_tool: 'Smart Citizen', status: { state: 'changed-by-another-tool', tool: 'Smart Citizen' } });
  const b = homeBoxes(c);
  assert.equal(b[0]!.kind, 'foreign');
  assert.equal(b[0]!.buttons[0]!.action, 'replace');
  assert.match(b[0]!.buttons[0]!.label, /Smart Citizen's file/);
  assert.ok(b[0]!.note);
  assert.equal(appliedBadge(c)?.label, 'Not in use');
});

test('game running comes first; interrupted and build error stay listed', () => {
  const b = homeBoxes(ch({ game_running: true, interrupted_apply: true, build_error: 'Data.p4k: Branch record not found' }));
  assert.deepEqual(b.map((x) => x.kind), ['running', 'interrupted', 'build-error']);
  assert.deepEqual(b[1]!.buttons.map((x) => x.action), ['apply', 'backups']);
  // The raw reason is kept for Developer mode only, never in the body.
  assert.equal(b[2]!.detail, 'Data.p4k: Branch record not found');
  assert.ok(!b[2]!.body.includes('p4k'));
});

test('game running: the box offers "Apply when game closes", and says when it is queued', () => {
  const [b] = homeBoxes(ch({ game_running: true, status: { state: 'stale', reasons: ['profile'] } }));
  assert.deepEqual(b!.buttons, [{ action: 'queue', label: 'Apply when game closes', writes: false }]);
  const [q] = homeBoxes(ch({ game_running: true }), true);
  assert.equal(q!.title, 'Applies when LIVE closes');
  assert.deepEqual(q!.buttons.map((x) => x.action), ['unqueue']);
  assert.deepEqual(homeBoxes(ch({ game_running: true, set_up: false }))[0]!.buttons, [], 'not set up: nothing to queue');
  assert.deepEqual(homeBoxes(ch({ game_running: true, foreign_file: true, foreign_tool: 'Other' }))[0]!.buttons, [], "another tool's file: not queued");
});

test('game running and nothing to apply: nothing is asked', () => {
  const b = homeBoxes(ch({ game_running: true }));
  assert.deepEqual(b.map((x) => x.kind), ['ok']);
  assert.deepEqual(b[0]!.buttons, []);
  assert.match(b[0]!.body, /once LIVE has closed/);
  // A run that did not finish, or stock text, still waits for the game.
  assert.equal(homeBoxes(ch({ game_running: true, interrupted_apply: true }))[0]!.kind, 'running');
  assert.equal(homeBoxes(ch({ game_running: true, status: { state: 'not-applied' } }))[0]!.kind, 'running');
});

test('other channel rows', () => {
  assert.equal(otherAction(ch({ status: { state: 'stale', reasons: ['build'] } }))?.label, 'Re-apply');
  assert.equal(otherAction(ch({ set_up: false }))?.action, 'setup');
  assert.equal(otherAction(ch({})), null);
});

const e = (id: number, level: LogEntry['level'], job: LogEntry['job'], channel: string | null, message: string): LogEntry => ({ id, time: '2026-11-14T19:41:12Z', level, job, channel, message });

test('activity: mock apply lines in plain words', () => {
  const a = activityLine(e(1, 'warn', 'apply', 'LIVE', 'Applied: 11,254 strings changed, 1 warning(s): syn-moved-key target changed'));
  assert.equal(a.title, 'Applied 11,254 strings, 1 warning');
  assert.equal(a.meta, 'Apply · LIVE');
  assert.match(a.detail ?? '', /no longer matches the game text/);
  assert.ok(!a.title.includes('syn-'));
  assert.equal(activityLine(e(2, 'info', 'apply', 'LIVE', 'Applied: 11,102 strings changed, 0 warning(s)')).title, 'Applied 11,102 strings, no warnings');
  assert.equal(activityLine(e(2, 'info', 'apply', 'LIVE', 'Applied: 11,102 strings changed, 0 warning(s)')).tone, 'ok');
});

test('activity: core result lines lose the channel prefix', () => {
  const a = activityLine(e(1, 'warn', 'apply', 'HOTFIX', 'HOTFIX: applied with 2 warnings: launcher running (+1 more)'));
  assert.equal(a.title, 'Applied, 2 warnings');
  assert.equal(a.detail, 'Launcher running');
  assert.equal(activityLine(e(1, 'info', 'remove', 'LIVE', 'LIVE: removed')).title, 'Removed StarOrg changes');
  assert.equal(activityLine(e(1, 'info', 'restore', 'LIVE', 'LIVE: restored 0003-before-apply')).title, 'Restored a backup');
  assert.equal(activityLine(e(1, 'warn', 'apply', 'LIVE', 'LIVE: skipped (the game is running)')).detail, 'The game is running.');
});

test('activity: hook prefixes and long lines', () => {
  const a = activityLine(e(1, 'info', 'hook', 'LIVE', 'prelaunch: LIVE is up to date (0.2 s, no apply)'));
  assert.match(a.title, /^Before launch: /);
  assert.ok(a.raw);
  const b = activityLine(e(1, 'error', 'apply', 'PTU', 'PTU is not set up. Run setup for this channel first.'));
  assert.equal(b.title, 'PTU is not set up');
  assert.equal(b.detail, 'Run setup for this channel first.');
});

test('activity: the way out depends on the channel now', () => {
  const chans = [ch({ channel: 'PTU', set_up: false }), ch({ channel: 'HOTFIX', status: { state: 'stale', reasons: ['build'] } })];
  assert.equal(activityLine(e(1, 'error', 'apply', 'PTU', 'PTU is not set up. Run setup for this channel first.'), chans).action?.kind, 'setup');
  const hook = e(2, 'warn', 'hook', 'HOTFIX', 'prelaunch: HOTFIX game build changed (13150002 -> 13172004); data cache missing, apply skipped');
  assert.equal(activityLine(hook, chans).action?.label, 'Re-apply to HOTFIX');
  assert.equal(activityLine(e(3, 'info', 'apply', 'LIVE', 'LIVE: applied'), chans).action, null);
  assert.equal(activityLine(e(4, 'warn', 'apply', 'LIVE', 'LIVE: applied with 1 warning: x'), chans).action?.kind, 'activity');
});

test('recent lines: scope and limit', () => {
  const list = [e(5, 'info', 'apply', 'LIVE', 'LIVE: applied'), e(4, 'info', null, null, 'Saved diagnostics'), e(3, 'info', 'apply', 'HOTFIX', 'HOTFIX: applied'), e(2, 'info', 'apply', 'LIVE', 'LIVE: applied')];
  assert.deepEqual(recentLines(list, 'LIVE').map((l) => l.id), [5, 2]);
  assert.deepEqual(recentLines(list, null, 3).map((l) => l.id), [5, 4, 3]);
});

test('when: year only for other years', () => {
  const now = new Date('2026-12-19T12:00:00Z');
  assert.ok(!whenText('2026-11-14T19:41:12Z', now).includes('2026'));
  assert.ok(whenText('2025-11-14T19:41:12Z', now).includes('2025'));
});

test('activity: launch hook build change in words', () => {
  const a = activityLine(e(1, 'warn', 'hook', 'HOTFIX', 'prelaunch: HOTFIX game build changed (13150002 -> 13172004); data cache missing, apply skipped (time budget 20 s)'));
  assert.equal(a.title, 'Before launch: the game was updated, apply skipped');
  assert.equal(a.detail, 'Build 13150002 became 13172004. The game data was not read yet, so there was no time to re-apply.');
});
