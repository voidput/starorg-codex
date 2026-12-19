// Unit tests for the Backups timeline: joining backups with Activity lines and the channel's last apply.
// Run: npm test (node --test, type stripping; no bundler, no browser).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { buildTimeline, classifyLine, filterTimeline, groupByDay, retention, timelineCounts, warningFrom } from '../src/lib/backups.ts';
import type { BackupView, Build, LogEntry } from '../src/lib/contract/types.ts';

const NOW: Build = { branch: 'sc-alpha-4.10.0', game_version: '4.10.0', change: 13165946, version: '4.10.200.58746' };
const OLD: Build = { branch: 'sc-alpha-4.9.1', game_version: '4.9.1', change: 13002118, version: '4.9.141.51240' };

const bk = (id: string, created: string, reason: BackupView['reason'], extra: Partial<BackupView> = {}): BackupView => ({
  id,
  created,
  reason,
  pinned: reason === 'pre-existing',
  build: NOW,
  existed: true,
  size: 11_204_331,
  origin: 'ours',
  foreign_tool: null,
  ...extra,
});
let n = 0;
const line = (time: string, job: LogEntry['job'], channel: string | null, message: string, level: LogEntry['level'] = 'info'): LogEntry => ({ id: ++n, time, level, job, channel, message });

// The mock's "ready" LIVE history.
const backups = [
  bk('b2', '2026-11-14T19:41:10Z', 'before-apply'),
  bk('b1', '2026-11-09T08:11:58Z', 'pre-existing', { origin: 'foreign', foreign_tool: 'Text Tool', build: OLD }),
];
const log = [
  line('2026-11-09T08:04:10Z', null, null, 'Set up LIVE, HOTFIX (skipped: PTU)'),
  line('2026-11-09T08:12:00Z', 'apply', 'LIVE', 'Applied: 11,102 strings changed, 0 warning(s)'),
  line('2026-11-09T08:12:40Z', 'apply', 'HOTFIX', 'Applied: 10,980 strings changed, 0 warning(s)'),
  line('2026-11-13T20:01:10Z', 'hook', 'LIVE', 'prelaunch: LIVE is up to date (0.2 s, no apply)'),
  line('2026-11-13T23:48:02Z', 'hook', 'LIVE', 'postexit: 2 new blueprints for Pilot_A from Game.log; re-applied'),
  line('2026-11-14T19:41:12Z', 'apply', 'LIVE', 'Applied: 11,254 strings changed, 1 warning(s): syn-moved-key target changed', 'warn'),
  line('2026-11-14T20:20:00Z', 'apply', 'PTU', 'PTU is not set up. Run setup for this channel first.', 'error'),
];
const lastApply = { time: '2026-11-14T19:41:12Z', result: 'applied' as const, changed: 11_254, warnings: 1, dropped: 0, duration_ms: 1830 };

test('each backup is attached to the apply logged right after it, newest first', () => {
  const tl = buildTimeline({ channel: 'LIVE', backups, log, lastApply });
  assert.deepEqual(
    tl.map((e) => [e.kind, e.title, e.backup?.id ?? null]),
    [
      ['apply', 'Applied StarOrg text', 'b2'],
      ['apply', 'Re-applied after the game closed', null],
      ['noop', 'Launch check: nothing applied', null],
      ['apply', 'First apply on LIVE', 'b1'],
      ['setup', 'StarOrg Codex set up for LIVE', null],
    ],
  );
  assert.equal(tl[0]!.detail, '11,254 texts changed');
  assert.equal(tl[0]!.warn, 'A text fix no longer matches the game text');
  assert.equal(tl[1]!.by, 'hook');
  assert.equal(tl[1]!.detail, '2 new blueprints for Pilot_A from Game.log');
  assert.equal(tl[3]!.detail, '11,102 texts changed');
  // Other channels' lines never show.
  assert.ok(tl.every((e) => !e.log || e.log.channel === 'LIVE' || e.log.channel === null));
});

test('without any log (after a restart) backups still make the timeline, and the last apply fills the newest', () => {
  const tl = buildTimeline({ channel: 'LIVE', backups, log: [], lastApply });
  assert.deepEqual(
    tl.map((e) => [e.kind, e.title, e.backup?.id ?? null, e.detail]),
    [
      ['apply', 'Applied StarOrg text', 'b2', '11,254 texts changed'],
      ['apply', 'First apply on LIVE', 'b1', null],
    ],
  );
  assert.equal(tl[0]!.warn, '1 warning');
});

test('the last apply is its own entry when no backup was made for it (same file as the newest backup)', () => {
  const tl = buildTimeline({ channel: 'LIVE', backups: [backups[1]!], log: [], lastApply });
  assert.equal(tl[0]!.key, `last-${lastApply.time}`);
  assert.equal(tl[0]!.backup, null);
  assert.equal(tl[0]!.detail, '11,254 texts changed');
});

test('desktop app lines: restore names the backup put back; remove and failures', () => {
  const b = [bk('20261114-200000-before-restore', '2026-11-14T20:00:00Z', 'before-restore'), ...backups];
  const l = [
    line('2026-11-14T20:00:01Z', 'restore', 'LIVE', 'LIVE: restored b1'),
    line('2026-11-14T20:05:00Z', 'remove', 'LIVE', 'LIVE: removed'),
    line('2026-11-14T20:06:00Z', 'apply', 'LIVE', 'LIVE: failed (could not write the file)', 'error'),
    line('2026-11-14T20:07:00Z', 'apply', 'LIVE', 'LIVE: up-to-date'),
  ];
  const tl = buildTimeline({ channel: 'LIVE', backups: b, log: l, fmt: (s) => `<${s}>` });
  const restore = tl.find((e) => e.kind === 'restore')!;
  assert.equal(restore.title, 'Restored the backup from <2026-11-09T08:11:58Z>');
  assert.equal(restore.restored?.id, 'b1');
  assert.equal(restore.backup?.reason, 'before-restore');
  assert.equal(tl.find((e) => e.kind === 'remove')!.title, 'Removed StarOrg changes');
  const failed = tl.find((e) => e.failed)!;
  assert.equal(failed.kind, 'noop');
  assert.equal(failed.title, 'Apply failed: nothing written');
  assert.equal(failed.detail, 'Could not write the file');
  assert.ok(tl.some((e) => e.title === 'Apply: already up to date, nothing written'));
});

test('a backup made long before a line is not joined with it', () => {
  const tl = buildTimeline({ channel: 'LIVE', backups: [bk('x', '2026-11-14T10:00:00Z', 'before-apply')], log: [line('2026-11-14T12:00:00Z', 'apply', 'LIVE', 'LIVE: applied')] });
  assert.equal(tl.length, 2);
  assert.ok(tl.every((e) => !(e.backup && e.log)));
});

test('"Back up now" is joined by its id; a line whose backup was deleted is dropped; dry runs never show', () => {
  const m = bk('20261114-210000-manual', '2026-11-14T21:00:00Z', 'manual');
  const tl = buildTimeline({
    channel: 'LIVE',
    backups: [m],
    log: [
      line('2026-11-14T21:00:00Z', null, 'LIVE', `Backed up LIVE (${m.id})`),
      line('2026-11-14T21:30:00Z', null, 'LIVE', 'Backed up LIVE (gone-manual)'),
      line('2026-11-14T21:40:00Z', 'apply', 'LIVE', 'Dry run: 10 strings changed, 0 warning(s)'),
    ],
  });
  assert.equal(tl.length, 1);
  assert.equal(tl[0]!.kind, 'manual');
  assert.equal(tl[0]!.title, 'Backed up by you');
  assert.ok(tl[0]!.log);
});

test('filters, counts and runs that changed nothing', () => {
  const tl = buildTimeline({ channel: 'LIVE', backups, log, lastApply });
  assert.deepEqual(timelineCounts(tl, false), { all: 4, backups: 2, applies: 3 });
  assert.equal(timelineCounts(tl, true).all, 5);
  assert.deepEqual(
    filterTimeline(tl, 'backups', true).map((e) => e.backup?.id),
    ['b2', 'b1'],
  );
});

test('restore names the exact backup, not one whose id is a prefix', () => {
  const b = [bk('20261114-200000-manual', '2026-11-14T20:00:00Z', 'manual'), bk('20261114-200000-manual-2', '2026-11-14T20:00:00Z', 'manual')];
  const l = [line('2026-11-14T20:10:00Z', 'restore', 'LIVE', 'LIVE: restored 20261114-200000-manual-2')];
  const tl = buildTimeline({ channel: 'LIVE', backups: b, log: l });
  assert.equal(tl.find((e) => e.kind === 'restore')!.restored?.id, '20261114-200000-manual-2');
});

test('classifyLine reads hook and app wording', () => {
  const c = (m: string, job: LogEntry['job'] = 'apply', level: LogEntry['level'] = 'info') => classifyLine(line('2026-01-01T00:00:00Z', job, 'LIVE', m, level), 'LIVE');
  assert.deepEqual(c('LIVE: applied with 2 warnings: a (+1 more)'), { kind: 'apply', outcome: null });
  assert.deepEqual(c('Apply skipped: the game is running', 'apply', 'warn'), { kind: 'noop', outcome: 'skipped' });
  assert.deepEqual(c('LIVE: nothing-to-do', 'remove'), { kind: 'noop', outcome: 'skipped' });
  // The result word decides, not a warning's or reason's text.
  assert.deepEqual(c('LIVE: applied with 1 warning: skipped-lines e1: TargetChanged stock text differs', 'apply', 'warn'), { kind: 'apply', outcome: null });
  assert.deepEqual(c('LIVE: applied with 2 warnings: bad.toml: failed to parse (+1 more)', 'apply', 'warn'), { kind: 'apply', outcome: null });
  assert.deepEqual(c('LIVE: skipped (the game is running)', 'apply', 'warn'), { kind: 'noop', outcome: 'skipped' });
  assert.deepEqual(c('LIVE: needs-setup', 'apply', 'warn'), { kind: 'noop', outcome: 'failed' });
  assert.deepEqual(c('LIVE: dry-run'), { kind: null, outcome: null });
  assert.deepEqual(c('prelaunch: HOTFIX game build changed; apply skipped', 'hook'), { kind: 'noop', outcome: 'check' });
  assert.deepEqual(c('postexit: re-applied', 'hook'), { kind: 'apply', outcome: null });
  assert.deepEqual(classifyLine(line('2026-01-01T00:00:00Z', null, null, 'Set up HOTFIX (skipped: )'), 'LIVE'), { kind: null, outcome: null });
});

test('warningFrom', () => {
  assert.equal(warningFrom('LIVE: applied'), null);
  assert.equal(warningFrom('Applied: 3 strings changed, 0 warning(s)'), null);
  assert.equal(warningFrom('LIVE: applied with 1 warning: syn-x: the target text changed in this build'), 'A text fix no longer matches the game text');
  assert.equal(warningFrom('LIVE: applied with 3 warnings: cache (+2 more)'), '3 warnings');
  assert.equal(warningFrom('LIVE: applied with 1 warning: skipped-lines e1: TargetChanged stock text differs'), 'A text fix no longer matches the game text');
});

test('groupByDay keeps order and joins runs of one day', () => {
  const g = groupByDay(
    [{ time: '2026-11-14T10:00:00Z' }, { time: '2026-11-14T09:00:00Z' }, { time: '2026-11-13T09:00:00Z' }],
    (s) => s.slice(0, 10),
  );
  assert.deepEqual(
    g.map((x) => [x.day, x.items.length]),
    [
      ['2026-11-14', 2],
      ['2026-11-13', 1],
    ],
  );
});

test('retention counts what the rule keeps now', () => {
  const r = retention({ backups: [...backups, bk('b3', '2026-11-15T00:00:00Z', 'manual', { build: OLD })], keep_newest: 5, keep_builds: 3 });
  assert.deepEqual(r, { newest: 2, keepNewest: 5, builds: 2, keepBuilds: 3, pinned: true });
});
