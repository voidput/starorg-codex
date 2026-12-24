/** Cockpit > Joysticks: the words of every state, its place in the sidebar, and the mock (synthetic sticks). */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { createJoysticksMock } from '../src/lib/contract/mock-joysticks.ts';
import type { JoystickSlots } from '../src/lib/contract/joysticks.ts';
import { TEXT, bindsText, blockLines, headline, rowState, saveAction, sources, stickName } from '../src/lib/joysticks.ts';
import { findNav, isCockpitScreen, isScreen, navGroups, navItems, parentOf, parseOpenBranches } from '../src/lib/nav.ts';

const read = (p: string) => readFileSync(new URL(p, import.meta.url), 'utf8');
const scenes = JSON.parse(read('../src/lib/contract/samples.gen.json')).joystick_slots_scenes as Record<string, JoystickSlots>;
const said = (v: JoystickSlots) => [headline(v).title, ...headline(v).lines, ...blockLines(v), ...sources(v).known, ...sources(v).guessed, ...v.rows.map((r) => rowState(r).label)];

test('every state has a headline and says what to do', () => {
  for (const [name, v] of Object.entries(scenes)) {
    const h = headline(v);
    assert.ok(h.title && !/undefined|\[object/.test(said(v).join(' ')), name);
    assert.ok(h.lines.length > 0 && h.lines.every((l) => /^([A-Z]|js\d).*[.:]$/.test(l)), `${name}: ${h.lines.join(' ')}`);
    for (const r of v.rows) assert.ok(rowState(r).label, `${name} js${r.slot}: words, not colour alone`);
    for (const s of said(v)) assert.ok(!/[–—]/.test(s) || s.includes('saved —'), s);
  }
  assert.equal(headline(scenes.same!).title, 'Your sticks are where you saved them');
  assert.match(headline(scenes.strays!).lines[0]!, /^js7 has 12 binds and no stick\./);
  assert.equal(bindsText(scenes.nofile!.rows[0]!.binds), 'Unknown');
  assert.ok(sources(scenes.twins!).guessed.some((g) => g.includes('trade places')));
  assert.match(headline(scenes.missing!).title, /missing: Example Grip Right$/);
  assert.match(headline(scenes.duplicate!).title, /^Example Grip Left, Example Grip Right and Example Rudder Pedals are there more than once$/);
  assert.match(headline(scenes.new!).title, /Example Throttle$/);
});

test('console lines only when sticks moved and nothing is in the way; else what to do', () => {
  const swap = Object.entries(scenes).filter(([, v]) => v.commands.length);
  assert.deepEqual(swap.map(([n]) => n).sort(), ['moved', 'ring']);
  for (const [n, v] of swap) {
    assert.equal(blockLines(v).length, 0, n);
    assert.ok(v.commands.every((c) => /^pp_resortdevices joystick \d+ \d+$/.test(c)));
  }
  for (const n of ['twins', 'closed', 'justmoved', 'fewbinds', 'unclear']) assert.ok(blockLines(scenes[n]!).length > 0, n);
  // The game's old file is no news while the game is closed.
  assert.equal(blockLines({ ...scenes.closed!, blocks: ['game_not_running', 'controls_older'] }).length, 1);
  assert.match(TEXT.saves, /The game saves this change/);
  assert.match(TEXT.after, /only when your binds feel right/);
});

test('replacing a saved order asks; the first save and the one after a swap do not', () => {
  assert.deepEqual(saveAction(scenes.none!), { can: true, ask: false, label: TEXT.save });
  assert.equal(saveAction(scenes.followed!).ask, false);
  for (const n of ['moved', 'missing', 'duplicate', 'new', 'bindsmoved']) assert.equal(saveAction(scenes[n]!).ask, true, n);
  for (const n of ['justmoved', 'nolog', 'nofile', 'oldlog']) assert.equal(saveAction(scenes[n]!).can, false, n);
});

test('two sticks with one name show the start of their product id', () => {
  const rows = structuredClone(scenes.same!.rows);
  assert.equal(stickName(rows[0]!.now!, rows), 'Example Grip Left');
  rows[1]!.now!.name = rows[0]!.now!.name;
  assert.equal(stickName(rows[0]!.now!, rows), 'Example Grip Left (00011D50)');
});

test('in the sidebar while on: under Devices, else on its own, with or without Live telemetry', () => {
  const cockpit = (telemetry: boolean | null, devices: boolean, joysticks: boolean) =>
    navGroups(false, telemetry, { devices, joysticks, without: [] })
      .find((g) => g.label === 'Cockpit')
      ?.items.map((i) => (i.children?.some((c) => c.id === 'joysticks') ? `${i.id}>joysticks` : i.id));
  assert.equal(cockpit(true, true, true)?.at(-1), 'devices>joysticks');
  assert.equal(cockpit(true, false, true)?.at(-1), 'joysticks');
  assert.deepEqual(cockpit(false, false, true), ['telemetry', 'joysticks']);
  assert.equal(cockpit(true, true, false)?.at(-1), 'devices');
  assert.ok(!navItems(true, true, { devices: true, without: [] }).some((i) => i.id === 'joysticks'));
  assert.equal(cockpit(null, true, true), undefined, 'not known yet: nothing drawn');
  // An old link opens it with the plugin off too; it needs no Live telemetry.
  assert.ok(isScreen('joysticks') && !isCockpitScreen('joysticks'));
  assert.equal(findNav('joysticks').label, 'Joysticks');
  assert.equal(parentOf('joysticks'), 'devices');
  assert.deepEqual(parseOpenBranches('["devices","home"]'), ['devices']);
});

test('the mock: off until asked for, and a save shows the saved order', () => {
  const fail = (code: string, message: string): never => {
    throw new Error(`${code}: ${message}`);
  };
  const channel = scenes.none!.channel;
  assert.throws(() => createJoysticksMock(scenes, null, fail).handlers.joystick_slots({ req: { channel } }), /is off/);
  const m = createJoysticksMock(scenes, 'none', fail);
  const v = m.handlers.joystick_slots({ req: { channel } });
  assert.equal(v.state, 'no_saved_order');
  assert.throws(() => m.handlers.joystick_slots_save({ req: { channel, stamp: 'x' } }), /^Error: stale/);
  assert.equal(m.handlers.joystick_slots_save({ req: { channel, stamp: v.stamp } }).state, 'matches');
});

test('the page reads when it is shown or a session starts, and never on a repeating timer', () => {
  const page = read('../src/components/screens/JoysticksScreen.svelte');
  assert.ok(!page.includes('setInterval'));
  assert.match(page, /onfocus=\{onShow\}/);
  assert.match(page, /game_running/);
  // Stick names go to this page only: no other screen, store or the remote page asks for them.
  assert.ok(!read('../src/lib/contract/lan.ts').includes('oystick'));
});
