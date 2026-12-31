// What the main window asks when a cockpit's switch wants something on (src/lib/switchAsk.ts).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { switchAsk } from '../src/lib/switchAsk.ts';

test('each question says what starts', () => {
  assert.match(switchAsk('stream_overlay').lines.join(' '), /serves the pages of your stream overlay on this PC/);
  const b = (keys: boolean | null) => switchAsk('plugin_bridge', { name: 'Telemetry bridge', keys }).lines.join(' ');
  assert.match(b(false), /any program on this PC can read your live telemetry/);
  assert.doesNotMatch(b(false), /key/);
  assert.match(b(true), /press the game keys you approved/);
  assert.match(b(null), /could not be read/);
  assert.match(switchAsk('plugin_dumpers', { name: "Dumper's Repo" }).lines.join(' '), /blueprints you own.*dumpers-repo\.com.*does not run/);
  const nav = switchAsk('plugin_nav', { name: 'Navigation', description: 'Shows where you are.' });
  assert.deepEqual([nav.title, nav.confirm, nav.lines[1]], ['Turn on Navigation?', 'Turn on', 'Shows where you are.']);
});

test('the main window only asks: nothing in App.svelte turns anything on', () => {
  const app = readFileSync(new URL('../src/App.svelte', import.meta.url), 'utf8');
  assert.match(app, /onSwitchAsk\(\(a\) => void switchAsks\.open\(a\)\)/);
  assert.match(app, /<SwitchAskDialog \/>/);
  assert.doesNotMatch(app, /pluginSwitch/);
});
