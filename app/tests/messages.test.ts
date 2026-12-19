// Core apply warnings as sentences (lib/messages `warningText`): no raw patch ids or codes reach
// a toast or the wizard's Apply step. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { warningText } from '../src/lib/messages.ts';

test('a patch whose target changed is a sentence, without the patch id', () => {
  const mock = warningText({ kind: 'patch-target-changed', detail: 'syn-moved-key: the target text changed in this build' });
  const core = warningText({ kind: 'patch', detail: 'syn-moved-key 0: TargetChanged the key moved' });
  for (const t of [mock, core]) {
    assert.match(t, /no longer matches the game text/);
    assert.doesNotMatch(t, /syn-moved-key/);
  }
});

test("another tool's file names the tool and says a copy is kept", () => {
  const t = warningText({ kind: 'foreign-file', detail: 'replacing a global.ini from Smart Citizen (kept as a backup); do not run two tools on one channel' });
  assert.equal(t, "Smart Citizen's text file was replaced; a copy is kept in Backups.");
  assert.match(warningText({ kind: 'foreign-file', detail: 'removed a global.ini from another tool (backed up)' }), /^Another tool's text file was removed/);
});

test('an unknown kind keeps its detail, without a leading code', () => {
  assert.equal(warningText({ kind: 'something-new', detail: 'some-code-id: the thing happened' }), 'The thing happened');
  assert.equal(warningText({ kind: 'something-new', detail: 'LIVE: plain words' }), 'LIVE: plain words');
});
