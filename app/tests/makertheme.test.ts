// Ship maker theme (src/lib/makerTheme.ts; docs/plans/specs/maker-theme.md): the maker from the
// ship class (the fixture the Rust LAN projection reads too), every maker's style exactly as the
// reference sheet gives it, the hysteresis, the PC's LAN word, and readable accents in light and
// dark. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import {
  CARDS,
  DEMO_CLASS,
  DEMO_NAME,
  INK,
  INK_TOKENS,
  MAKER_CSS_VARS,
  MAKER_DATA_KEYS,
  MAKER_IDS,
  MAKER_STYLES,
  MIN_CONTRAST,
  SURFACES,
  activeMaker,
  contrast,
  darkAccent,
  glassInk,
  glassSurfaces,
  keepMaker,
  lightAccent,
  makerCssVars,
  makerOfClass,
  makerRootState,
  mixHex,
  nextKept,
  onAccent,
  parseRemoteMaker,
  resolveSeen,
  seenShip,
  type KeptMaker,
  type MakerBorder,
  type MakerSeen,
} from '../src/lib/makerTheme.ts';

const read = (rel: string) => readFileSync(new URL(rel, import.meta.url), 'utf8');
const fixture = JSON.parse(readFileSync(new URL('./fixtures/maker-classes.json', import.meta.url), 'utf8')) as { cases: [string, string | null][] };

test('the maker comes from the class prefix, the same table as the PC', () => {
  for (const [cls, want] of fixture.cases) assert.equal(makerOfClass(cls), want, cls);
  assert.equal(makerOfClass(null), null);
  assert.equal(makerOfClass(undefined), null);
  assert.equal(makerOfClass('   '), null);
});

test('every maker has the sheet values exactly', () => {
  const want: Record<string, [string, number, string, string | null]> = {
    aegis: ['rail', 1, '#6EDFF3', null],
    anvil: ['brackets', 1.5, '#5FFAEE', null],
    drake: ['brackets-dots', 2.5, '#E59A3C', '#C47412'],
    esperia: ['round', 2, '#FC7057', null],
    gatac: ['hex-top', 1, '#776EFF', null],
    kruger: ['rounded', 2, '#95FDDC', null],
    mirai: ['slant', 1, '#3AC2EE', null],
    origin: ['round', 1, '#92C7FB', null],
    rsi: ['notched', 2, '#C3E4FF', null],
    misc: ['round', 3, '#F1D256', null],
  };
  assert.deepEqual([...MAKER_IDS].sort(), Object.keys(want).sort());
  for (const id of MAKER_IDS) {
    const s = MAKER_STYLES[id];
    assert.deepEqual([s.border, s.weight, s.color, s.glass], want[id], id);
    assert.equal(s.id, id);
  }
  assert.equal(MAKER_STYLES.drake.glassAlpha, 0.3);
  assert.equal(makerCssVars(MAKER_STYLES.drake)['--maker-glass'], 'rgb(196 116 18 / 0.3)');
  assert.equal(makerCssVars(MAKER_STYLES.aegis)['--maker-glass'], 'transparent');
  assert.equal(makerCssVars(MAKER_STYLES.misc)['--maker-weight'], '3px');
  assert.equal(makerCssVars(MAKER_STYLES.anvil)['--maker-weight'], '1.5px');
});

test('demo classes name each maker, other and an unknown prefix', () => {
  for (const id of MAKER_IDS) assert.equal(makerOfClass(DEMO_CLASS[id]), id);
  assert.equal(makerOfClass(DEMO_CLASS.other), 'other');
  assert.equal(makerOfClass(DEMO_CLASS.unknown), 'other');
});

test('the ship seen: the frame first, else the context only while seated', () => {
  assert.equal(seenShip('DRAK_Corsair', null), 'drake');
  assert.equal(seenShip(null, { mode: 'pilot', ship: 'AEGS_Gladius' }), 'aegis');
  assert.equal(seenShip(null, { mode: 'crew', ship: 'RSI_Perseus' }), 'rsi');
  assert.equal(seenShip(null, { mode: 'onfoot', ship: 'AEGS_Gladius' }), null);
  assert.equal(seenShip(null, { mode: 'eva', ship: null }), null);
  assert.equal(seenShip(null, null), null);
});

test('hysteresis: the last maker stays on foot and in a station until another ship', () => {
  let kept: MakerSeen | null = null;
  const walk: [MakerSeen | null, MakerSeen | null][] = [
    [null, null], // no ship yet: the normal theme
    ['drake', 'drake'], // into a Cutlass
    [null, 'drake'], // out on foot: kept, no flash
    [null, 'drake'], // at a station
    ['drake', 'drake'], // back in
    ['other', 'other'], // a Crusader: the normal theme
    [null, 'other'],
    ['aegis', 'aegis'],
  ];
  for (const [seen, want] of walk) {
    kept = keepMaker(kept, seen);
    assert.equal(kept, want);
  }
});

test('the theme shows only on Auto with a styled maker', () => {
  assert.equal(activeMaker('auto', 'mirai'), 'mirai');
  assert.equal(activeMaker('default', 'mirai'), null);
  assert.equal(activeMaker(undefined, 'mirai'), null);
  assert.equal(activeMaker('auto', 'other'), null);
  assert.equal(activeMaker('auto', null), null);
});

test("the PC's LAN word: null is Default, none keeps, a maker or other is seen", () => {
  assert.deepEqual(parseRemoteMaker(undefined), { mode: 'default', seen: null });
  assert.deepEqual(parseRemoteMaker(null), { mode: 'default', seen: null });
  assert.deepEqual(parseRemoteMaker('none'), { mode: 'auto', seen: null });
  assert.deepEqual(parseRemoteMaker('gatac'), { mode: 'auto', seen: 'gatac' });
  assert.deepEqual(parseRemoteMaker('other'), { mode: 'auto', seen: 'other' });
  assert.deepEqual(parseRemoteMaker('<script>'), { mode: 'auto', seen: null });
});

test('accents read at 4.5:1 on every surface, light and dark, with readable text on them', () => {
  for (const id of MAKER_IDS) {
    const { color } = MAKER_STYLES[id];
    const dark = darkAccent(color);
    const light = lightAccent(color);
    for (const s of SURFACES.dark) assert.ok(contrast(dark, s) >= MIN_CONTRAST, `${id} dark on ${s}: ${contrast(dark, s).toFixed(2)}`);
    for (const s of SURFACES.light) assert.ok(contrast(light, s) >= MIN_CONTRAST, `${id} light on ${s}: ${contrast(light, s).toFixed(2)}`);
    assert.ok(contrast(dark, onAccent(dark)) >= MIN_CONTRAST, `${id} text on dark accent`);
    assert.ok(contrast(light, onAccent(light)) >= MIN_CONTRAST, `${id} text on light accent`);
  }
  // The HUD colours are kept on dark where they read already.
  assert.equal(darkAccent('#E59A3C'), '#E59A3C');
  // RSI's pale blue is darkened on light, keeping its hue (blue the largest channel).
  const rsi = lightAccent('#C3E4FF');
  assert.notEqual(rsi, '#C3E4FF');
  assert.ok(parseInt(rsi.slice(5, 7), 16) >= parseInt(rsi.slice(1, 3), 16));
});

test('demo names go with the demo classes', () => {
  for (const k of Object.keys(DEMO_CLASS)) assert.ok(DEMO_NAME[k as keyof typeof DEMO_NAME], k);
  assert.notEqual(DEMO_NAME.drake, 'Mock Gladius');
});

test('hysteresis ends with the stream: no frame, or a new session even without a null frame between', () => {
  let st: KeptMaker = { kept: null, session: null };
  st = nextKept(st, 'drake', true, 1);
  assert.deepEqual(st, { kept: 'drake', session: 1 });
  st = nextKept(st, null, true, 1); // on foot: kept
  assert.equal(st.kept, 'drake');
  // Another channel: the store clears and sets the frame in one event, so live never drops.
  st = nextKept(st, null, true, 2);
  assert.deepEqual(st, { kept: null, session: 2 });
  st = nextKept(st, 'gatac', true, 2);
  assert.equal(st.kept, 'gatac');
  st = nextKept(st, 'gatac', false, 2); // the stream stopped
  assert.deepEqual(st, { kept: null, session: null });
  // The new session's first frame already has a ship: it shows at once.
  assert.deepEqual(nextKept({ kept: 'drake', session: 3 }, 'rsi', true, 4), { kept: 'rsi', session: 4 });
});

test('the remote takes mode and ship from the PC word; a window from its setting and stream', () => {
  assert.deepEqual(resolveSeen(true, 'mirai', 'default', 'AEGS_Gladius', null), { mode: 'auto', seen: 'mirai' });
  assert.deepEqual(resolveSeen(true, null, 'auto', 'AEGS_Gladius', null), { mode: 'default', seen: null });
  assert.deepEqual(resolveSeen(true, 'none', 'default', null, null), { mode: 'auto', seen: null });
  assert.deepEqual(resolveSeen(false, 'mirai', 'auto', 'AEGS_Gladius', null), { mode: 'auto', seen: 'aegis' });
  assert.deepEqual(resolveSeen(false, undefined, 'default', null, { mode: 'pilot', ship: 'DRAK_Vulture' }), { mode: 'default', seen: 'drake' });
});

test('the root state names every key: clearing leaves nothing of any maker behind', () => {
  const off = makerRootState(null);
  assert.deepEqual(Object.keys(off.data).sort(), [...MAKER_DATA_KEYS].sort());
  for (const v of Object.values(off.data)) assert.equal(v, null);
  assert.deepEqual(Object.keys(off.vars).sort(), [...MAKER_CSS_VARS].sort());
  for (const v of Object.values(off.vars)) assert.equal(v, null);
  for (const id of MAKER_IDS) {
    const on = makerRootState(id);
    // Same keys as the cleared state: a switch from Drake to Aegis removes Drake's glass ink.
    assert.deepEqual(Object.keys(on.vars).sort(), [...MAKER_CSS_VARS].sort(), id);
    for (const k of Object.keys(makerCssVars(MAKER_STYLES[id]))) assert.ok(MAKER_CSS_VARS.includes(k), `${id} ${k}`);
    assert.equal(on.data.maker, id);
    assert.equal(on.data.makerBorder, MAKER_STYLES[id].border);
    assert.equal(on.data.makerGlass, id === 'drake' ? 'on' : null);
    assert.equal(on.vars['--maker-hud'], MAKER_STYLES[id].color);
    if (id !== 'drake') assert.equal(on.vars['--maker-ink-light-warning'], null, id);
  }
});

/** `--name: #hex;` declarations of the first block that starts with `head {`. */
function cssBlock(css: string, head: string): Record<string, string> {
  const i = css.indexOf(`${head} {`);
  assert.ok(i >= 0, head);
  const body = css.slice(i, css.indexOf('}', i));
  return Object.fromEntries([...body.matchAll(/--([\w-]+):\s*(#[0-9a-fA-F]{6})\s*;/g)].map((m) => [m[1], m[2]!.toUpperCase()]));
}

test('INK and CARDS mirror app.css', () => {
  const css = read('../src/app.css');
  const dark = cssBlock(css, ':root');
  const light = cssBlock(css, ":root[data-theme='light']");
  const black = cssBlock(css, ":root[data-theme='dark'][data-palette='black']");
  for (const k of INK_TOKENS) {
    assert.equal(INK.dark[k], dark[k], `dark --${k}`);
    assert.equal(INK.light[k], light[k], `light --${k}`);
  }
  assert.deepEqual([...CARDS.light], [light.card]);
  assert.deepEqual([...CARDS.dark], [dark.card, black.card]);
});

test("text on Drake's amber glass reads at 4.5:1 in light and dark (it did not before glassInk)", () => {
  const drake = MAKER_STYLES.drake;
  assert.equal(glassSurfaces(drake, 'light')[0], mixHex('#FFFFFF', '#C47412', 0.3));
  assert.equal(glassSurfaces(drake, 'light')[0], '#EDD5B8');
  // The finding: the app's own tokens fail on the tint.
  assert.ok(contrast(INK.light.warning!, '#EDD5B8') < MIN_CONTRAST);
  assert.ok(contrast(INK.dark.destructive!, glassSurfaces(drake, 'dark')[0]!) < MIN_CONTRAST);
  for (const t of ['light', 'dark'] as const) {
    const ink = glassInk(drake, t);
    const on = [...glassSurfaces(drake, t), ...CARDS[t]];
    for (const k of [...INK_TOKENS, 'primary']) {
      for (const bg of on) assert.ok(contrast(ink[k]!, bg) >= MIN_CONTRAST, `${t} ${k} ${ink[k]} on ${bg}: ${contrast(ink[k]!, bg).toFixed(2)}`);
    }
    assert.ok(contrast(ink.primary!, ink['primary-foreground']!) >= MIN_CONTRAST, `${t} text on the accent`);
    // A token that reads already is kept as it is.
    assert.equal(ink.foreground, INK[t].foreground);
  }
  for (const id of MAKER_IDS) if (id !== 'drake') assert.deepEqual(glassInk(MAKER_STYLES[id], 'light'), {}, id);
});

// ---- maker-borders.css ----------------------------------------------------------------------

const bordersCss = read('../src/styles/maker-borders.css').replace(/\/\*[\s\S]*?\*\//g, '');
/** Top-level rules (selector, body); the @media wrapper is opened up. */
function rules(css: string): { sel: string; body: string }[] {
  const out: { sel: string; body: string }[] = [];
  const re = /([^{}]+)\{([^{}]*)\}/g;
  for (const m of css.matchAll(re)) {
    const sel = m[1]!.replace(/@media[^{]*\{/, '').trim();
    out.push({ sel, body: m[2]! });
  }
  return out;
}
/** A selector list split on its top-level commas (not those inside :is() or :not()). */
function splitTop(sel: string): string[] {
  const out: string[] = [];
  let depth = 0;
  let cur = '';
  for (const ch of sel) {
    if (ch === '(') depth++;
    if (ch === ')') depth--;
    if (ch === ',' && depth === 0) {
      out.push(cur);
      cur = '';
    } else cur += ch;
  }
  return [...out, cur];
}
const cssRules = rules(bordersCss.replace(/@media[^{]*\{/g, ''));

test('Default stays as it was: every maker rule needs data-maker or data-maker-border on <html>', () => {
  assert.ok(cssRules.length > 20);
  for (const { sel } of cssRules) {
    for (const part of splitTop(sel)) {
      const p = part.trim();
      assert.ok(p.startsWith(':root'), p);
      assert.match(p, /^:root(:root)*\[data-maker(-border|-glass)?[=\]]/, p);
    }
  }
  // The colour fade too: Auto without a styled ship moves nothing (it was gated on the setting).
  const fade = cssRules.filter((r) => /transition/.test(r.body));
  assert.ok(fade.length >= 1);
  for (const r of fade) assert.match(r.sel, /\[data-maker\]/);
});

test('every border has its rules, and the position-aware ones a rule per position', () => {
  const borders = new Set(MAKER_IDS.map((id) => MAKER_STYLES[id].border));
  for (const b of borders) assert.ok(cssRules.some((r) => r.sel.includes(`[data-maker-border='${b}']`)), b);
  const posAware: MakerBorder[] = ['rail', 'slant'];
  for (const b of posAware) {
    for (const pos of ['left', 'right']) assert.ok(cssRules.some((r) => r.sel.includes(`[data-maker-border='${b}']`) && r.sel.includes(`[data-maker-pos='${pos}']`) && /background/.test(r.body)), `${b} ${pos}`);
    assert.ok(cssRules.some((r) => r.sel.includes(`[data-maker-border='${b}']`) && r.sel.includes(`[data-maker-pos='center']`) && r.sel.includes(':not([data-maker-pos])') && /background/.test(r.body)), `${b} center`);
  }
  // Mirai's center is cut at all four corners (8 points), left and right at two (6 points).
  const clip = (pos: string) => cssRules.find((r) => r.sel.includes("[data-maker-border='slant']") && r.sel.includes(`[data-maker-pos='${pos}']`) && /clip-path/.test(r.body))!.body;
  const points = (body: string) => body.slice(body.indexOf('polygon(')).split(',').length;
  assert.equal(points(clip('center')), 8);
  assert.equal(points(clip('left')), 6);
  assert.equal(points(clip('right')), 6);
});

test("a card's fill is never cut, and LOW turns the frame red", () => {
  for (const r of cssRules) if (/clip-path/.test(r.body)) assert.match(r.sel, /:not\(\.maker-card\)/, r.sel);
  assert.ok(cssRules.some((r) => r.sel.includes('.maker-frame[data-low]') && /--c:\s*var\(--destructive\)/.test(r.body)));
  // No rule puts the element's own border back over the frame.
  for (const r of cssRules) if (/border-color/.test(r.body)) assert.match(r.body, /border-color:\s*transparent/);
});

test('the glass ink the CSS reads is the ink makerCssVars sets', () => {
  const used = new Set([...bordersCss.matchAll(/var\((--maker-ink-[\w-]+)\)/g)].map((m) => m[1]!));
  const set = Object.keys(makerCssVars(MAKER_STYLES.drake)).filter((k) => k.startsWith('--maker-ink-'));
  assert.deepEqual([...used].sort(), set.sort());
});

// ---- Cockpit buttons (docs/plans/specs/telemetry-interactive-cockpit.md, stage 1.5) ----------
// CockpitButton.svelte draws its press surface in the window's accent (`--primary`: the app's,
// or a ship maker's): the outline at 80% over the card and the ring, a lit control's inset second
// pixel and the busy dashed outline in the accent itself, a lit segment's fill at 20%; the
// corner badge and the reasons in the text tokens; an armed control a solid red plate with the
// page colour on it (`bg-destructive text-background`), the armed gauge a 15% red wash; the
// focus ring in the foreground colour, offset from the control.

const APP_PRIMARY = { dark: '#3CC8FF', light: '#0369A1' } as const;
const BACKGROUND = { dark: ['#020617', '#000000'], light: ['#EEF2F7'] } as const;

test('cockpit buttons: outlines and ring at 3:1, words at 4.5:1 on the card, in every accent, light and dark', () => {
  for (const t of ['dark', 'light'] as const) {
    const accents = [APP_PRIMARY[t], ...MAKER_IDS.map((id) => (t === 'dark' ? darkAccent(MAKER_STYLES[id].color) : lightAccent(MAKER_STYLES[id].color)))];
    for (const card of CARDS[t]) {
      for (const a of accents) {
        assert.ok(contrast(mixHex(card, a, 0.8), card) >= 3, `${t} outline ${a} at 80% on ${card}: ${contrast(mixHex(card, a, 0.8), card).toFixed(2)}`);
        assert.ok(contrast(a, card) >= 3, `${t} ring ${a} on ${card}`);
        const lit = mixHex(card, a, 0.2);
        assert.ok(contrast(INK[t].foreground!, lit) >= MIN_CONTRAST, `${t} segment text on ${a} at 20%: ${contrast(INK[t].foreground!, lit).toFixed(2)}`);
      }
      // The arming ring is red: an outline too.
      assert.ok(contrast(INK[t].destructive!, card) >= 3, `${t} arming ring on ${card}`);
      // The focus ring: full foreground, 2 px off the control, never the accent's look.
      assert.ok(contrast(INK[t].foreground!, card) >= 3, `${t} focus ring on ${card}`);
      // The Shields gauge held for off: a 15% red wash keeps its label and value readable.
      const wash = mixHex(card, INK[t].destructive!, 0.15);
      for (const k of ['foreground', 'muted-foreground']) assert.ok(contrast(INK[t][k]!, wash) >= MIN_CONTRAST, `${t} --${k} on the armed gauge's wash over ${card}: ${contrast(INK[t][k]!, wash).toFixed(2)}`);
      for (const k of ['foreground', 'muted-foreground', 'success', 'warning', 'destructive']) {
        assert.ok(contrast(INK[t][k]!, card) >= MIN_CONTRAST, `${t} --${k} on ${card}: ${contrast(INK[t][k]!, card).toFixed(2)}`);
      }
      // A lit lamp's tint (10%) under its word.
      for (const k of ['warning', 'destructive']) {
        const tint = mixHex(card, INK[t][k]!, 0.1);
        assert.ok(contrast(INK[t][k]!, tint) >= MIN_CONTRAST, `${t} --${k} word on its 10% tint over ${card}: ${contrast(INK[t][k]!, tint).toFixed(2)}`);
      }
    }
    // Armed: "RELEASE" in the page colour on the solid red plate.
    for (const bg of BACKGROUND[t]) assert.ok(contrast(bg, INK[t].destructive!) >= MIN_CONTRAST, `${t} armed plate text ${bg} on ${INK[t].destructive}: ${contrast(bg, INK[t].destructive!).toFixed(2)}`);
  }
});

test('the cockpit button tones the test reads are the ones in CockpitButton.svelte', () => {
  const src = read('../src/components/telemetry/controls/CockpitButton.svelte');
  for (const cls of ['border-primary/80', 'bg-destructive text-background', 'bg-primary/20 border-primary inset-ring-primary inset-ring', 'outline-primary border-transparent outline-2 -outline-offset-2 outline-dashed', 'focus-visible:ring-foreground focus-visible:ring-offset-card', 'border-destructive bg-destructive/15']) assert.ok(src.includes(cls), cls);
  assert.ok(read('../src/app.css').includes(`--background: ${BACKGROUND.light[0]!.toLowerCase()}`));
});
