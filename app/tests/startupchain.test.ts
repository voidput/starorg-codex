// "Starting up" in one line for Review.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { startupChain } from '../src/components/wizard/startupChain.ts';

test('the whole chain', () => {
  assert.equal(
    startupChain({ withPc: true, minimized: 'tray', displays: { set: 'My screens', lines: ['Full dashboard on screen 2', 'Pocket on screen 3'], trigger: 'server', close: true }, overlay: 'the main screen' }),
    'Starts with your PC, minimized to the tray. When you are in the game on a server: My screens opens (Full dashboard on screen 2, Pocket on screen 3) and closes with the game. The overlay shows on the main screen while the game runs.',
  );
});

test('the variants', () => {
  assert.equal(startupChain({ withPc: false, minimized: null, displays: null, overlay: null }), 'Starts when you open it.');
  assert.equal(startupChain({ withPc: false, minimized: 'taskbar', displays: null, overlay: 'screen 2' }), 'Starts when you open it, minimized to the taskbar. The overlay shows on screen 2 while the game runs.');
  assert.equal(startupChain({ withPc: true, minimized: null, displays: { set: null, lines: [], trigger: 'start', close: false }, overlay: null }), 'Starts with your PC. As soon as the game starts: what you opened last opens.');
});
