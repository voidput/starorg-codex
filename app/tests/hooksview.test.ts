// Launch hooks card: state words, which buttons show (an old block can only be removed), and the
// error toast after hooks_edit wrote some scripts and failed for others.
// Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { hookActions, hookView, hooksChanged, hooksFailure, isOldBlock } from '../src/lib/hooksview.ts';
import type { HookState, HooksStatus } from '../src/lib/contract/types.ts';

const OLD: HookState = { state: 'broken', why: 'written before version 0.3: remove it and install the hook again' };
const hs = (pre: HookState, post: HookState): HooksStatus => ({
  supported: true,
  cli_on_path: true,
  scripts: [
    { kind: 'prelaunch', path: '/p/sc-prelaunch.sh', is_link: false, status: pre },
    { kind: 'postexit', path: '/p/sc-postexit.sh', is_link: false, status: post },
  ],
});

test('old block: no Install or Update button, Remove stays', () => {
  assert.ok(isOldBlock(OLD));
  assert.deepEqual(hookActions(hs(OLD, { state: 'current' })), { installed: true, primary: null, removeFirst: true });
  assert.deepEqual(hookActions(hs(OLD, { state: 'absent' })), { installed: true, primary: null, removeFirst: true });
  assert.equal(hookView(OLD).label, 'Old block');
});

test('other states: install, update, up to date', () => {
  assert.deepEqual(hookActions(hs({ state: 'absent' }, { state: 'absent' })), { installed: false, primary: 'install', removeFirst: false });
  assert.deepEqual(hookActions(hs({ state: 'outdated' }, { state: 'current' })), { installed: true, primary: 'update', removeFirst: false });
  assert.deepEqual(hookActions(hs({ state: 'current' }, { state: 'current' })), { installed: true, primary: null, removeFirst: false });
  const broken: HookState = { state: 'broken', why: 'markers repeated' };
  assert.equal(isOldBlock(broken), false);
  assert.equal(hookView(broken).label, 'Broken');
  assert.equal(hookActions(hs(broken, { state: 'absent' })).primary, 'update');
});

test('no script: the hint does not promise to create it', () => {
  const hint = hookView({ state: 'missing' }).hint;
  assert.doesNotMatch(hint, /creat/i);
  assert.match(hint, /LUG Helper/);
});

test('failed edit: "not changed" only when nothing was written; the detail is shown', () => {
  const before = hs({ state: 'absent' }, { state: 'missing' });
  const after = hs({ state: 'current' }, { state: 'missing' });
  assert.equal(hooksChanged(before, after), true);
  assert.equal(hooksChanged(before, hs({ state: 'absent' }, { state: 'missing' })), false);
  assert.equal(hooksChanged(before, null), false);
  const t = hooksFailure(true, 'Some hook scripts were not changed.', 'sc-postexit.sh: /p/sc-postexit.sh not found');
  assert.equal(t.title, 'Launch hooks partly changed');
  assert.equal(t.detail, 'Some hook scripts were not changed.\nsc-postexit.sh: /p/sc-postexit.sh not found');
  assert.equal(hooksFailure(false, 'No Wine prefix found.', null).title, 'Launch hooks not changed');
  assert.equal(hooksFailure(false, 'No Wine prefix found.', null).detail, 'No Wine prefix found.');
});
