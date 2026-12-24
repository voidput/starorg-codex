// What previews and the Cockpit viewer draw (lib/designer/viewer.ts), and the four looks of our
// own (look.ts): each passes checkLook and between them they cover the token ranges of 5.2.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { CONTEXT_LABEL, SAMPLE_CONTEXTS, VIEW_PAGE_KEY, lookFor, pageLook, panelFor, parseInputChoice, pickDesign, sampleValues, screenInput, stepPage, swipeStep } from '../src/lib/designer/viewer.ts';
import { BUILTIN_LOOKS, BUILTIN_LOOK_IDS, FRAMES, checkLook, contrastRatio, parseLook } from '../src/lib/designer/look.ts';
import { BUILTIN_PANELS } from '../src/lib/designer/builtins/index.ts';
import { newDesign } from '../src/lib/designer/designs.ts';
import { SIGNALS } from '../src/lib/designer/signals.ts';

test('refs: user panels and looks first, built-ins next, the hud look for anything else', () => {
  const mine = { ...BUILTIN_PANELS['builtin-g']!, name: 'Mine' };
  assert.equal(panelFor('p-1', { 'p-1': { panel: mine } }), mine);
  assert.equal(panelFor('builtin-speed', {}), BUILTIN_PANELS['builtin-speed']);
  assert.equal(panelFor('constructor', {}), null);
  assert.equal(lookFor('ops', {}), BUILTIN_LOOKS.ops);
  assert.equal(lookFor('__proto__', {}), BUILTIN_LOOKS.hud);
  const d = newDesign('d', 'D', 'wide', 'conduit');
  d.pages[0]!.look = 'phosphor';
  assert.equal(pageLook(d, 0, {}), BUILTIN_LOOKS.phosphor);
  assert.equal(pageLook(d, 5, {}), BUILTIN_LOOKS.conduit);
});

test('sample data: synthetic, never an identity signal, every context labelled', () => {
  const s = sampleValues('ship', 12);
  for (const id of Object.keys(s.values)) assert.ok(!SIGNALS.find((d) => d.id === id)?.identity, id);
  assert.ok(typeof s.values['ship.speed'] === 'number');
  assert.deepEqual(sampleValues('foot', 1).values['ship.speed'], { special: 'no_ship' });
  for (const c of SAMPLE_CONTEXTS) assert.ok(CONTEXT_LABEL[c]);
});

test('the design a window shows, its input kind, page steps and swipes', () => {
  const a = newDesign('a', 'A', 'wide', 'hud');
  const b = newDesign('b', 'B', 'tall', 'hud');
  assert.equal(pickDesign([a, b], 'b'), b);
  assert.equal(pickDesign([a, b], 'gone'), a);
  assert.equal(pickDesign([], null), null);
  assert.equal(screenInput(null, true), 'touch');
  assert.equal(screenInput('view', true), 'view');
  assert.equal(screenInput('hover', false), 'pointer');
  assert.equal(parseInputChoice('touch'), 'touch');
  assert.equal(parseInputChoice('x'), null);
  assert.equal(stepPage(0, -1, 3), 0);
  assert.equal(stepPage(2, 1, 3), 2);
  assert.equal(swipeStep(-200, 10, 800, 500), 1);
  assert.equal(swipeStep(60, 0, 800, 120), -1);
  assert.equal(swipeStep(-200, 180, 800, 100), 0, 'mostly vertical: a scroll');
  assert.equal(swipeStep(-20, 0, 800, 100), 0);
});

test('the four looks of our own pass checkLook, round-trip, and cover the token ranges', () => {
  const own = ['phosphor', 'ops', 'bulkhead', 'conduit'] as const;
  assert.deepEqual(BUILTIN_LOOK_IDS.slice(3), [...own]);
  for (const id of own) {
    const l = BUILTIN_LOOKS[id];
    assert.deepEqual(checkLook(l), [], id);
    const r = parseLook(JSON.parse(JSON.stringify(l)));
    assert.ok(r.ok && r.issues.length === 0, id);
    assert.ok(contrastRatio(l.colour.text, l.colour.surface) >= 7, `${id}: body text well over the floor`);
  }
  const looks = own.map((id) => BUILTIN_LOOKS[id]);
  // Every frame but none is used by a built-in; each backdrop and corner; the rail with colours and marks.
  const frames = new Set([...looks, BUILTIN_LOOKS.hud].map((l) => l.frame.frame));
  for (const f of FRAMES.filter((f) => f !== 'none')) assert.ok(frames.has(f), f);
  assert.deepEqual(new Set(looks.map((l) => l.effects.backdrop)), new Set(['grid', 'dots', 'none']));
  assert.deepEqual(new Set(looks.map((l) => l.shape.corner)), new Set(['square', 'cut', 'round']));
  const rail = BUILTIN_LOOKS.conduit;
  assert.equal(rail.frame.title_at, 'bar');
  assert.equal(rail.frame.rail_marks, 'on');
  assert.ok(rail.frame.rail_colors.length >= 3);
  assert.equal(rail.variants.button, 'pill');
  assert.equal(rail.variants.gauge, 'segments');
  assert.equal(rail.variants.readout, 'row');
  assert.equal(BUILTIN_LOOKS.phosphor.frame.frame_marks, 'corners');
  assert.equal(BUILTIN_LOOKS.bulkhead.frame.edge_double, 'on');
  assert.equal(BUILTIN_LOOKS.bulkhead.effects.glow_on, 'edges');
  assert.ok(BUILTIN_LOOKS.bulkhead.effects.glow > 0.5);
  // Every variant of every element kind is used by some built-in look.
  const all = Object.values(BUILTIN_LOOKS);
  const used = (k: keyof (typeof BUILTIN_LOOKS)['hud']['variants']) => new Set(all.map((l) => l.variants[k]));
  assert.equal(used('gauge').size, 3);
  assert.equal(used('readout').size, 3);
  assert.equal(used('button').size, 3);
  assert.equal(used('bar').size, 2);
  assert.equal(used('lamp').size, 2);
  assert.equal(used('tape').size, 2);
  // One hue: the phosphor look's tones differ by strength (lightness), and keep their words.
  const hue = (hex: string) => {
    const [r, g, b] = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255);
    const mx = Math.max(r!, g!, b!);
    const mn = Math.min(r!, g!, b!);
    if (mx === mn) return null;
    const d = mx - mn;
    const h = mx === r ? ((g! - b!) / d) % 6 : mx === g ? (b! - r!) / d + 2 : (r! - g!) / d + 4;
    return Math.round(h * 60 + 360) % 360;
  };
  // Conduit keeps to its own palette: a teal band and slate and teal rail blocks (one rust
  // marker), never an amber band with pastel blocks.
  const c = BUILTIN_LOOKS.conduit;
  const ch = hue(c.colour.accent)!;
  assert.ok(ch > 150 && ch < 200, `conduit accent teal (${ch})`);
  const warmOrPastel = c.frame.rail_colors.filter((x) => {
    const h = hue(x);
    return h !== null && (h < 60 || h > 250);
  });
  assert.ok(warmOrPastel.length <= 1, 'one warm marker block at most');
  const p = BUILTIN_LOOKS.phosphor.colour;
  for (const t of [p.ok, p.warn, p.danger, p.text, p.accent]) {
    const h = hue(t);
    assert.ok(h === null || (h > 120 && h < 160), `${t} is green (${h})`);
  }
});

test('no look of our own reuses an overlay theme colour for colour', () => {
  const overlay = new Set(['hud', 'dark', 'light'].flatMap((k) => Object.values(BUILTIN_LOOKS[k as 'hud'].colour)));
  for (const id of ['phosphor', 'ops', 'bulkhead', 'conduit'] as const) {
    const shared = Object.values(BUILTIN_LOOKS[id].colour).filter((c) => overlay.has(c));
    assert.deepEqual(shared, [], id);
  }
});

test('the page shown is kept per window and per design', () => {
  assert.notEqual(VIEW_PAGE_KEY('main', 'a'), VIEW_PAGE_KEY('main', 'b'));
  assert.notEqual(VIEW_PAGE_KEY('main', 'a'), VIEW_PAGE_KEY('display', 'a'));
});
