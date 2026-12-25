// Themes (lib/designer/viewer.ts `pageLook`, themes.ts, screenChoice.ts; docs/plans/specs/
// v2-panel-designer.md 5.2): what beats what, where the choice is kept, what a copy takes, and the
// built-in themes themselves: every check, apart for the colour-blind too, and unlike each other.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { BUILTIN_LOOKS, THEME_IDS, checkLook, colourDistance, parseColour, parseLook, type Look } from '../src/lib/designer/look.ts';
import { GALLERY_THEME_KEY, THEME_MAKER, VIEW_DESIGN_KEY, VIEW_THEME_KEY, inTheme, pageLook, parseTheme, sampleMaker } from '../src/lib/designer/viewer.ts';
import { readTheme, swatch, themeGroups, themeName, writeTheme } from '../src/lib/designer/themes.ts';
import { duplicateDesign, newDesign, parseDesign } from '../src/lib/designer/designs.ts';
import { BUILTIN_DESIGNS } from '../src/lib/designer/builtins/designs.ts';
import { REMOTE_THEME_KEY } from '../src/lib/remote/screens.ts';

const L = BUILTIN_LOOKS;

test('the theme the player picked beats the page, the ship maker and the design, in that order', () => {
  const d = newDesign('d', 'D', 'wide', 'conduit');
  d.hints.follow_maker = true;
  d.pages.push({ ...structuredClone(d.pages[0]!), id: 'own', look: 'phosphor' });
  assert.equal(pageLook(d, 0, {}, 'drake', 'ops'), L.ops, 'over the maker');
  assert.equal(pageLook(d, 1, {}, 'drake', 'ops'), L.ops, "over the page's own look: a theme is the whole cockpit");
  assert.equal(pageLook(d, 1, {}, 'drake'), L.phosphor);
  assert.equal(pageLook(d, 0, {}, 'drake'), L['maker-drake']);
  assert.equal(pageLook(d, 0, {}, null), L.conduit);
  const mine = { ...L.ops!, name: 'Mine' };
  assert.equal(pageLook(d, 0, { mine }, 'drake', 'mine'), mine, "the player's own look");
});

test("ship maker's colours: also on a design that does not follow it; without a ship the design's own", () => {
  const d = newDesign('d', 'D', 'wide', 'ops');
  d.pages[0]!.look = 'phosphor';
  assert.equal(pageLook(d, 0, {}, 'drake', THEME_MAKER), L['maker-drake']);
  assert.equal(pageLook(d, 0, {}, null, THEME_MAKER), L.phosphor);
  assert.equal(pageLook(d, 0, {}, 'other', THEME_MAKER), L.phosphor, 'a maker with no look');
  assert.ok(sampleMaker());
});

test('a theme that is gone leaves each cockpit its own look', () => {
  const d = newDesign('d', 'D', 'wide', 'ops');
  assert.equal(pageLook(d, 0, {}, null, 'look-7'), L.ops);
  assert.equal(pageLook(d, 0, {}, null, '__proto__'), L.ops);
  d.hints.follow_maker = true;
  assert.equal(pageLook(d, 0, {}, 'drake', 'look-7'), L['maker-drake']);
  assert.equal(themeName('look-7', {}), 'Missing look');
});

test('a copy takes the theme it was shown in, on every page; without one it is unchanged', () => {
  const d = newDesign('d', 'D', 'wide', 'ops');
  d.hints.follow_maker = true;
  d.pages[0]!.look = 'phosphor';
  const before = JSON.stringify(d);
  assert.equal(inTheme(d, null), d);
  const c = inTheme(duplicateDesign(d, 'c', 'C'), 'conduit');
  assert.deepEqual(c.hints, { shape: 'wide', look: 'conduit' });
  assert.ok(!('look' in c.pages[0]!));
  assert.equal(pageLook(c, 0, {}, 'drake'), L.conduit);
  const m = inTheme(d, THEME_MAKER);
  assert.equal(pageLook(m, 0, {}, 'drake'), L['maker-drake']);
  assert.equal(pageLook(m, 0, {}, null), L.ops);
  assert.equal(JSON.stringify(d), before, 'the design itself never changes');
  assert.deepEqual(parseDesign(JSON.parse(JSON.stringify(c)))!.design, c);
});

test('the choice is kept beside the screen, a key for each place', () => {
  const kept = new Map<string, string>();
  const g = globalThis as { localStorage?: unknown };
  const was = Object.getOwnPropertyDescriptor(globalThis, 'localStorage');
  Object.defineProperty(globalThis, 'localStorage', { configurable: true, value: { getItem: (k: string) => kept.get(k) ?? null, setItem: (k: string, v: string) => void kept.set(k, v), removeItem: (k: string) => void kept.delete(k) } });
  try {
    assert.equal(readTheme('display'), null);
    writeTheme('display', 'ops');
    writeTheme('display2', THEME_MAKER);
    assert.deepEqual([readTheme('display'), readTheme('display2'), readTheme('main')], ['ops', THEME_MAKER, null], 'two displays differ');
    writeTheme('display', null);
    assert.equal(kept.has(VIEW_THEME_KEY('display')), false);
    kept.set(VIEW_THEME_KEY('main'), 'x'.repeat(5000));
    assert.equal(readTheme('main'), null);
  } finally {
    if (was) Object.defineProperty(globalThis, 'localStorage', was);
    else delete g.localStorage;
  }
  assert.equal(parseTheme(''), null);
  assert.equal(new Set([VIEW_THEME_KEY('main'), VIEW_DESIGN_KEY('main'), GALLERY_THEME_KEY, REMOTE_THEME_KEY]).size, 4);
});

test('the picker: themes first, no ship makers, the own looks last, colours beside each', () => {
  const mine = { ...L.ops!, name: 'Mine' };
  const g = themeGroups({ mine });
  const all = g.flatMap((x) => x.items);
  assert.deepEqual(g.at(-1)!.items.map((x) => x.name), ['Mine']);
  assert.ok(!all.some((x) => x.id.startsWith('maker-')));
  assert.equal(new Set(all.map((x) => x.id)).size, all.length);
  for (const x of all) assert.ok(swatch(x.look).colours.length >= 1 && swatch(x.look).colours.every((c) => parseColour(c)), x.id);
  assert.equal(themeName(null, {}), "Each cockpit's own");
});
