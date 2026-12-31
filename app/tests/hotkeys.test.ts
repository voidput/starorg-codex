import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { HOTKEY_LABELS, hotkeysLine, pressedKey, type PressedKey } from '../src/lib/hotkeys.ts';
import type { HotkeysStatus } from '../src/lib/contract/hotkeys.ts';

const src = (f: string) => readFileSync(new URL(f, import.meta.url), 'utf8');
const samples = JSON.parse(src('../src/lib/contract/samples.gen.json'));
const press = (key: string, code: string, mods = ''): PressedKey => ({
  key, code, ctrlKey: mods.includes('c'), altKey: mods.includes('a'), shiftKey: mods.includes('s'), metaKey: mods.includes('m'),
});

test('a press becomes the key the app stores', () => {
  const key = (e: PressedKey) => { const p = pressedKey(e); return p.kind === 'key' ? p.key : p.kind; };
  assert.equal(key(press('o', 'KeyO', 'ca')), 'Ctrl+Alt+O');
  assert.equal(key(press('A', 'KeyQ', 'cs')), 'Ctrl+Shift+A', 'the letter of the layout');
  assert.equal(key(press('ø', 'KeyO', 'ca')), 'Ctrl+Alt+O', 'Alt changed the character');
  assert.equal(key(press('!', 'Digit1', 'cs')), 'Ctrl+Shift+1');
  assert.equal(key(press('PageUp', 'PageUp', 'm')), 'Super+PageUp');
  assert.equal(key(press('F13', 'F13')), 'F13');
  assert.equal(key(press('Control', 'ControlLeft', 'c')), 'wait');
  for (const e of [press('o', 'KeyO'), press('O', 'KeyO', 's'), press('F1', 'F1'), press('Enter', 'Enter', 'c')]) assert.equal(key(e), 'bad', e.code);
});

test('every action has words, and every state a badge', () => {
  assert.deepEqual(Object.keys(HOTKEY_LABELS), samples.hotkey_actions);
  const labels = Object.fromEntries(Object.entries(samples.hotkeys_scenes as Record<string, HotkeysStatus>).map(([k, s]) => [k, hotkeysLine(s).label]));
  assert.deepEqual(labels, { none: 'Off', off: 'Off', on: 'On', taken: 'One key is taken', 'portal-off': 'Off', 'portal-asking': 'Waiting for your desktop', portal: 'On', failed: 'Not working' });
});

test('the event names are those of the app', () => {
  const c = src('../src/lib/contract/hotkeys.ts') + src('../src/lib/contract/client.ts');
  for (const n of [samples.hotkeys_event, samples.hotkey_event]) assert.equal(c.split(`'${n}'`).length - 1, 2, n);
});

test('a global key acts on the app only: it never presses a game action', () => {
  for (const f of ['../src/lib/stores/hotkeys.svelte.ts', '../src/components/settings/HotkeysCard.svelte']) assert.doesNotMatch(src(f), /controls|telemetryApi|\.press\(|\btap\(/, f);
});
