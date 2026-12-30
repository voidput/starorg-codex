// All emotes on a panel (lib/designer/emotesPart.ts): the list, the grid of 44 px keys, the pages
// and what the part says while there is no list. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { EMOTES_CATEGORY, PAGER_W, SAMPLE_EMOTES, emoteKeyWidth, emoteStep, emotesFit, emotesOf, emotesPage, emotesWait } from '../src/lib/designer/emotesPart.ts';
import { TOUCH_GAP_PX, TOUCH_MIN_PX } from '../src/lib/designer/shapes.ts';
import { actionsOf, parsePanel, signalsOf } from '../src/lib/designer/panel.ts';

const names = SAMPLE_EMOTES.map((e) => e.label);

test('the list: the game\'s own category by name, without "Emote:", each once', () => {
  assert.equal(emotesOf(null), null);
  const act = (action_name: string, category: string) => ({ action_name, category });
  const got = emotesOf({ actions: [act('emote_wave', EMOTES_CATEGORY), act('emote_agree', EMOTES_CATEGORY), act('v_eject', 'seat_general')], pc_only: [] })!;
  assert.deepEqual(got, [{ action: 'emote_agree', label: 'Agree' }, { action: 'emote_wave', label: 'Wave' }]);
  // A device: what the PC keeps to itself is there too (its key does not press), and no other action.
  assert.deepEqual(emotesOf({ actions: [act('emote_wave', EMOTES_CATEGORY)], pc_only: ['emote_rude', 'v_eject', 'emote_wave'] })!.map((e) => e.action), ['emote_rude', 'emote_wave']);
  assert.deepEqual(emotesOf({ actions: [], pc_only: [] }), []);
});

test('at every size the keys are 44 px, 8 px apart, and every emote is on one page', () => {
  for (const wide of [1, 1.25]) for (let w = 160; w <= 1920; w += 37) for (let h = 44; h <= 700; h += 23) {
    const f = emotesFit(names, w, h, wide);
    const at = `${w}x${h}`;
    const [kw, kh] = [f.pager === 'beside' ? w - PAGER_W - TOUCH_GAP_PX : w, f.pager === 'under' ? h - TOUCH_MIN_PX - TOUCH_GAP_PX : h];
    const each = (room: number, n: number) => (room - (n - 1) * TOUCH_GAP_PX) / n;
    assert.ok(each(kw, f.cols) >= Math.min(TOUCH_MIN_PX, kw), `${at}: width`);
    if (h >= 2 * TOUCH_MIN_PX + TOUCH_GAP_PX || f.pager !== 'under') assert.ok(each(kh, f.rows) >= TOUCH_MIN_PX, `${at}: height ${each(kh, f.rows)}`);
    assert.ok(f.per * f.pages >= names.length && f.per * (f.pages - 1) < names.length, `${at}: pages`);
    assert.equal(f.pager === null, f.pages === 1, at);
  }
});

test('all on one page where they fit; a low strip keeps its pager beside the keys', () => {
  assert.deepEqual(emotesFit(['Wave', 'Nod'], 600, 200), { cols: 2, rows: 1, per: 2, pages: 1, pager: null });
  assert.equal(emotesFit(names, 1200, 60).pager, 'beside');
  assert.equal(emotesFit(names, 380, 240).pager, 'under');
  // A long name makes the keys wider.
  assert.ok(emoteKeyWidth(['Threatening']) > emoteKeyWidth(['Wave']));
  assert.equal(emoteKeyWidth(['Nod']), TOUCH_MIN_PX);
});

test('a kept page stays while it is there; arrows stop at the ends', () => {
  assert.equal(emotesPage(3, 5), 3);
  assert.equal(emotesPage(3, 2), 1);
  assert.equal(emotesPage(3, 0), 0);
  assert.equal(emoteStep(0, 6, 3, 'ArrowRight'), 1);
  assert.equal(emoteStep(1, 6, 3, 'ArrowDown'), 4);
  assert.equal(emoteStep(4, 6, 3, 'ArrowUp'), 1);
  assert.equal(emoteStep(4, 6, 3, 'ArrowDown'), null);
  assert.equal(emoteStep(0, 6, 3, 'ArrowLeft'), null);
  assert.equal(emoteStep(2, 6, 3, 'End'), 5);
  assert.equal(emoteStep(2, 6, 3, 'Enter'), null);
});

test('without a list it says what it waits for', () => {
  const says = (ready: Parameters<typeof emotesWait>[0]['ready'], read = false, error = false) => emotesWait({ ready, read, error });
  assert.match(says('game_actions_off'), /Allow game actions/);
  assert.match(says('device_off'), /this device/);
  assert.match(says('not_running'), /the game/);
  assert.match(says('ok'), /^Reading/);
  assert.match(says('ok', false, true), /could not be read/);
  assert.match(says('ok', true), /spawned/);
});

test('the element binds nothing and names no action', () => {
  const p = parsePanel({ format: 'starorg-codex-panel', version: 1, name: 'x', size: { default: [12, 6], min: [8, 3], max: [24, 12] }, elements: [{ kind: 'emotes', at: [0, 0, 24, 24], action: 'v_eject' }] });
  assert.ok(p.panel);
  assert.deepEqual(p.panel.elements, [{ kind: 'emotes', at: [0, 0, 24, 24] }]);
  assert.deepEqual(actionsOf(p.panel), []);
  assert.deepEqual(signalsOf(p.panel), []);
});
