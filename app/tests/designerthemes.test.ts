// Themes (lib/designer/viewer.ts `pageLook`, themes.ts, screenChoice.ts; docs/plans/specs/
// v2-panel-designer.md 5.2): what beats what, where the choice is kept, what a copy takes, and the
// built-in themes themselves: every check, apart for the colour-blind too, and unlike each other.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { BUILTIN_LOOKS, THEME_IDS, checkLook, colourDistance, parseColour, parseLook, type Look } from '../src/lib/designer/look.ts';
import { GALLERY_THEME_KEY, SAMPLE_MAKER, THEME_MAKER, VIEW_DESIGN_KEY, VIEW_THEME_KEY, inTheme, makerLook, pageLook, parseTheme, themeThere } from '../src/lib/designer/viewer.ts';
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
  assert.ok(makerLook(SAMPLE_MAKER), 'a preview shows one');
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
  assert.equal(inTheme(d, null, {}), d);
  const c = inTheme(duplicateDesign(d, 'c', 'C'), 'conduit', {});
  assert.deepEqual(c.hints, { shape: 'wide', look: 'conduit' });
  assert.ok(!('look' in c.pages[0]!));
  assert.equal(pageLook(c, 0, {}, 'drake'), L.conduit);
  const m = inTheme(d, THEME_MAKER, {});
  assert.equal(pageLook(m, 0, {}, 'drake'), L['maker-drake']);
  assert.equal(pageLook(m, 0, {}, null), L.ops);
  assert.equal(JSON.stringify(d), before, 'the design itself never changes');
  assert.deepEqual(parseDesign(JSON.parse(JSON.stringify(c)))!.design, c);
});

test('a copy made under a theme that is gone is what was shown: the design as it is', () => {
  const d = newDesign('d', 'D', 'wide', 'ops');
  d.pages[0]!.look = 'phosphor';
  for (const gone of ['look-7', '__proto__', 'constructor']) {
    assert.equal(themeThere(gone, {}), null);
    assert.equal(inTheme(d, gone, {}), d, gone);
  }
  const mine = { ...L.conduit!, name: 'Mine' };
  const c = inTheme(d, 'look-7', { 'look-7': mine });
  assert.equal(c.hints.look, 'look-7');
  assert.equal(pageLook(c, 0, { 'look-7': mine }), mine);
});

test('storage blocked: Cockpit view is still handed the theme, and a display says it kept its own', () => {
  const read = (f: string) => readFileSync(new URL(`../src/${f}`, import.meta.url), 'utf8').replaceAll('\r\n', '\n');
  assert.match(read('lib/designer/show.ts'), /app\.viewNext = \{ id, full, theme \};/);
  assert.match(read('components/screens/CockpitViewScreen.svelte'), /let theme = \$state\(next \? next\.theme : readTheme\('main'\)\);/);
  const store = read('lib/stores/displays.svelte.ts');
  assert.match(store, /return this\.themes\[slot\] === theme;/);
  assert.match(store, /if \(!ok\) toast\('error', `\$\{displayName\(slot\)\}: theme not changed`, THEME_NOT_KEPT\);/);
  assert.match(read('components/telemetry/displays/OpenNow.svelte'), /displays\.pickTheme\(/);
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

/** The three common colour-vision deficiencies (Machado, Oliveira and Fernandes 2009, full strength). */
const CVD: Record<string, number[][]> = {
  deutan: [[0.367322, 0.860646, -0.227968], [0.280085, 0.672501, 0.047413], [-0.01182, 0.04294, 0.968881]],
  protan: [[0.152286, 1.052583, -0.204868], [0.114503, 0.786281, 0.099216], [-0.003882, -0.048116, 1.051998]],
  tritan: [[1.255528, -0.076749, -0.178779], [-0.078411, 0.930809, 0.147602], [0.004733, 0.691367, 0.3039]],
};
const seenAs = (hex: string, m: number[][]): string => {
  const c = parseColour(hex)!.slice(0, 3).map((v) => (v / 255 <= 0.04045 ? v / 255 / 12.92 : ((v / 255 + 0.055) / 1.055) ** 2.4));
  const un = (v: number) => Math.round(255 * Math.min(1, Math.max(0, v <= 0.0031308 ? v * 12.92 : 1.055 * v ** (1 / 2.4) - 0.055)));
  return `#${m.map((r) => un(r[0]! * c[0]! + r[1]! * c[1]! + r[2]! * c[2]!).toString(16).padStart(2, '0')).join('')}`;
};

test('the built-in themes: every check, a clean round trip, figures and keys large enough', () => {
  assert.ok(THEME_IDS.length >= 8);
  assert.ok(THEME_IDS.filter((id) => (L[id]!.palette?.accents.length ?? 0) >= 3).length >= 5);
  for (const id of THEME_IDS) {
    const l = L[id]!;
    assert.deepEqual(checkLook(l), [], id);
    const r = parseLook(JSON.parse(JSON.stringify(l)));
    assert.ok(r.ok && r.issues.length === 0, id);
    assert.deepEqual((r as { look: Look }).look, l, id);
    assert.ok(l.type.label_size >= 11 && l.type.value_size >= 20, id);
  }
});

test('the states of every theme stay apart for the colour-blind', () => {
  for (const id of THEME_IDS) {
    const c = L[id]!.colour;
    for (const [kind, m] of Object.entries(CVD))
      for (const [a, b] of [['ok', 'warn'], ['ok', 'danger'], ['warn', 'danger']] as const)
        assert.ok(colourDistance(seenAs(c[a], m), seenAs(c[b], m)) >= 18, `${id} ${kind}: ${a} and ${b}`);
  }
});

test('no accent of a theme passes for a state, for the colour-blind too', () => {
  // Every accent holds. One that could not without spoiling its theme would be named here: beside
  // the levels the mark (ToneMark.svelte) is what tells a state, whatever the colours do.
  const CANNOT: readonly string[] = [];
  for (const id of THEME_IDS) {
    const c = L[id]!.colour;
    for (const a of L[id]!.palette!.accents)
      for (const [kind, m] of Object.entries(CVD))
        for (const t of ['ok', 'warn', 'danger'] as const) {
          const far = colourDistance(seenAs(a, m), seenAs(c[t], m));
          assert.ok(far >= 12 || CANNOT.includes(`${id} ${a}`), `${id} ${kind}: ${a} and ${t}, ${Math.round(far)}`);
        }
  }
});

test('a level in caution or warning carries a mark, not its colour alone', () => {
  const read = (f: string) => readFileSync(new URL(`../src/components/designer/elements/${f}.svelte`, import.meta.url), 'utf8').replaceAll('\r\n', '\n');
  // Rings with their names, the list beside or without them, and columns; rings side by side are gauges, which say the word.
  assert.equal(read('LevelsElement').match(/<ToneMark tone=\{x\.tone\} \/>/g)?.length, 3);
  assert.match(read('GaugeElement'), /cp-tone-word">\{TONE_WORD\[tone\]\}/);
  assert.match(read('BarElement'), /\{:else if word\}<ToneMark \{tone\} \/>/);
  assert.match(read('ProgressElement'), /<ToneMark tone=\{t\} \/>/);
});

test('no two themes share a shape and a palette', () => {
  const form = (l: Look) => [l.frame.frame, l.shape.corner, l.frame.rail, l.frame.title_at, l.type.face, l.variants.button, l.variants.gauge, l.effects.backdrop].join(' ');
  assert.equal(new Set(THEME_IDS.map((id) => form(L[id]!))).size, THEME_IDS.length);
  for (const f of ['tab', 'band']) assert.ok(THEME_IDS.some((id) => L[id]!.frame.frame === f), f);
  const light = THEME_IDS.filter((id) => Math.max(...parseColour(L[id]!.colour.bg)!.slice(0, 3)) > 128);
  assert.equal(light.length, 1, 'one light one');
});

test('the ready-made cockpits: themes that suit them, not one for all, and none turns with the ship', () => {
  const used = BUILTIN_DESIGNS.map((b) => b.design.hints.look);
  assert.ok(used.every((id) => THEME_IDS.includes(id)));
  assert.ok(new Set(used).size >= 7);
  assert.ok(!BUILTIN_DESIGNS.some((b) => b.design.hints.follow_maker), "ship maker's colours are the player's choice");
  assert.ok(L[BUILTIN_DESIGNS.find((b) => b.design.id === 'builtin-design-dashboard')!.design.hints.look]!.palette!.accents.length >= 3);
  // Nobody asked for a bright screen in a dark room.
  for (const id of used) assert.ok(Math.max(...parseColour(L[id]!.colour.bg)!.slice(0, 3)) < 64, id);
});
