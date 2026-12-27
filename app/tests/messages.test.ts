// Core apply warnings as sentences (lib/messages `warningText`) that say what the core means and
// keep the key, patch or line they are about. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { warningText } from '../src/lib/messages.ts';

test('a patch whose target changed is a sentence that names the patch', () => {
  const mock = warningText({ kind: 'patch-target-changed', detail: 'syn-moved-key: the target text changed in this build' });
  const core = warningText({ kind: 'patch', detail: 'syn-moved-key 0: TargetChanged the key moved' });
  for (const t of [mock, core]) assert.equal(t, 'A text fix no longer matches the game text, so it was left out. (patch syn-moved-key)');
});

test('a dropped value says whose it was and keeps the key', () => {
  assert.equal(warningText({ kind: 'dropped-edit', detail: 'item_NameX: override value dropped (variable-tokens)' }), 'Your text edit for item_NameX was left out: game variable missing.');
  assert.equal(warningText({ kind: 'dropped-edit', detail: 'item_DescX: generated value dropped (too-long)' }), "StarOrg's text for item_DescX was left out: too long.");
  assert.equal(warningText({ kind: 'dropped-edit', detail: 'new_key: added value dropped (in-stock)' }), 'new_key was not added: the game text already has it.');
  assert.doesNotMatch(warningText({ kind: 'dropped-edit', detail: 'k: generated value dropped (raw-loc-key)' }), /your/i);
});

test('other core warnings follow the core text', () => {
  assert.equal(warningText({ kind: 'key-collision', detail: 'item_a folds to the same key on lines [3, 9]; left out' }), 'The game text has item_a on more than one line ([3, 9]), so StarOrg does not change it.');
  assert.match(warningText({ kind: 'obtain-hints', detail: 'WHERE TO GET lines not ready yet; left for the next run' }), /not ready yet; the next apply adds them/);
  assert.match(warningText({ kind: 'obtain-hints', detail: 'the game data has no description keys (an older extraction); WHERE TO GET left out' }), /Read the game data again/);
  assert.equal(warningText({ kind: 'item-facts', detail: 'game-paints not built yet; left for the next run' }), 'Item facts are not ready yet; the next apply adds them.');
  assert.match(warningText({ kind: 'item-facts', detail: 'game-law: no such file' }), /^Some item facts were left out\./);
  assert.equal(warningText({ kind: 'launcher-running', detail: 'the RSI Launcher is running' }), 'The RSI Launcher is running.');
  assert.match(warningText({ kind: 'long-value', detail: 'item_DescX: 4100 bytes (game limit unknown, Q9)' }), /^item_DescX is 4100 bytes long\. The game's length limit is not known/);
  assert.match(warningText({ kind: 'override-ignored', detail: 'overrides.ini line 4: no such key' }), /\(overrides\.ini line 4: no such key\)$/);
  assert.match(warningText({ kind: 'profile-unknown-key', detail: 'profile.toml: enhance.foo is not known to this version and was ignored' }), /\(enhance\.foo\)$/);
});

test("another tool's file names the tool and says a copy is kept", () => {
  const t = warningText({ kind: 'foreign-file', detail: 'replacing a global.ini from Smart Citizen (kept as a backup); do not run two tools on one channel' });
  assert.equal(t, "Smart Citizen's text file was replaced; a copy is kept in Backups.");
  assert.match(warningText({ kind: 'foreign-file', detail: 'removed a global.ini from another tool (backed up)' }), /^Another tool's text file was removed/);
});

test('an unknown kind keeps its detail, names included', () => {
  assert.equal(warningText({ kind: 'something-new', detail: 'cargo-grid: the thing happened' }), 'Cargo-grid: the thing happened');
  assert.equal(warningText({ kind: 'something-new', detail: 'LIVE: plain words' }), 'LIVE: plain words');
});
