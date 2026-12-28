// Looks (lib/designer/look.ts; docs/plans/specs/v2-panel-designer.md 5.2): tokens, parse by
// allowlist, contrast and tone checks, CSS variables, and the overlay's three themes as looks.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { BUILTIN_LOOKS, COLOUR_TOKENS, LOOK_FORMAT, SURFACE_FLOOR, VARIANTS, checkLook, colourDistance, contrastRatio, depthOf, lookToCssVars, mixColours, parseColour, parseLook, type Look } from '../src/lib/designer/look.ts';

const RLO = String.fromCharCode(0x202e);

function ok(v: unknown): Look {
  const r = parseLook(v);
  assert.ok(r.ok, r.ok ? '' : r.error);
  return (r as { look: Look }).look;
}

test('contrast ratio: WCAG 2 figures, see-through colours drawn over what is under them', () => {
  assert.equal(contrastRatio('#ffffff', '#000000'), 21);
  assert.equal(contrastRatio('#000000', '#000000'), 1);
  assert.equal(Math.round(contrastRatio('#767676', '#ffffff') * 100) / 100, 4.54);
  // White at half opacity on black reads as mid grey.
  assert.ok(Math.abs(contrastRatio('#ffffff80', '#000000') - contrastRatio('#808080', '#000000')) < 0.05);
  // A see-through background over a known backdrop.
  assert.equal(contrastRatio('#ffffff', '#00000000', '#ffffff'), 1);
  assert.equal(contrastRatio('nope', '#000000'), 1);
  assert.deepEqual(parseColour('#AbCdEf'), [0xab, 0xcd, 0xef, 1]);
  assert.equal(parseColour('red'), null);
  assert.equal(parseColour('#fff'), null);
});

test('the overlay themes become three built-in looks with the same colour values (app/src/overlay.css)', () => {
  const css = readFileSync(new URL('../src/overlay.css', import.meta.url), 'utf8');
  const rule = (sel: string) => {
    const i = css.indexOf(`${sel} {`);
    assert.ok(i >= 0, sel);
    return css.slice(i, css.indexOf('}', i));
  };
  const val = (body: string, name: string) => new RegExp(`${name}:\\s*([^;]+);`).exec(body)?.[1]?.trim();
  const rgba = (s: string) => {
    const m = /rgba\((\d+),\s*(\d+),\s*(\d+),\s*([\d.]+)\)/.exec(s)!;
    return `#${[m[1], m[2], m[3]].map((n) => Number(n).toString(16).padStart(2, '0')).join('')}${Math.round(Number(m[4]) * 255).toString(16).padStart(2, '0')}`;
  };
  const root = rule('.ov-root');
  const graphic = rule(".ov-root[data-style='graphic']");
  const themes = { dark: rule(".ov-root[data-theme='dark']"), light: rule(".ov-root[data-theme='light']") };
  const gTheme = { dark: rule(".ov-root[data-style='graphic'][data-theme='dark']"), light: rule(".ov-root[data-style='graphic'][data-theme='light']") };
  // Later and more specific rules win, as in the cascade.
  const resolve = (name: string, theme: 'hud' | 'dark' | 'light') => (theme !== 'hud' && val(gTheme[theme], name)) || val(graphic, name) || (theme !== 'hud' && val(themes[theme], name)) || val(root, name);
  for (const theme of ['hud', 'dark', 'light'] as const) {
    const c = BUILTIN_LOOKS[theme].colour;
    assert.equal(c.text, resolve('--ov-text', theme), `${theme} text`);
    assert.equal(c.heading, resolve('--ov-text', theme), `${theme} heading`);
    assert.equal(c.muted, resolve('--ov-dim', theme), `${theme} muted`);
    assert.equal(c.accent, resolve('--ov-accent', theme), `${theme} accent`);
    assert.equal(c.ok, resolve('--ov-good', theme), `${theme} ok`);
    assert.equal(c.warn, resolve('--ov-warn', theme), `${theme} warn`);
    assert.equal(c.danger, resolve('--ov-danger', theme), `${theme} danger`);
    assert.equal(c.on_accent, resolve('--ovg-ink', theme), `${theme} on_accent`);
    assert.equal(c.edge, rgba(resolve('--ovg-edge', theme)!), `${theme} edge`);
    assert.equal(c.track, rgba(resolve('--ovg-track', theme)!), `${theme} track`);
    const plate = resolve('--ov-plate-rgb', theme)!.split(',').map((n) => Number(n).toString(16).padStart(2, '0')).join('');
    const alpha = Math.round(Number(resolve('--ovg-a', theme)) * 255).toString(16).padStart(2, '0');
    assert.equal(c.surface, `#${plate}${alpha}`, `${theme} surface`);
    assert.equal(c.bg, `#${plate}00`, `${theme} bg: see-through`);
  }
});

test('the built-in looks pass checkLook and parse as themselves', () => {
  for (const [k, l] of Object.entries(BUILTIN_LOOKS)) {
    assert.deepEqual(checkLook(l), [], k);
    assert.deepEqual(ok(JSON.parse(JSON.stringify(l))), l, k);
  }
});

test('a known bright backdrop shows what the outline must cover on a dark see-through look', () => {
  const f = checkLook(BUILTIN_LOOKS.hud, { backdrop: '#ffffff' });
  assert.ok(f.some((x) => x.kind === 'contrast' && x.fg === 'danger'));
  assert.deepEqual(checkLook(BUILTIN_LOOKS.light, { backdrop: '#ffffff' }), []);
});

test('checkLook names each failing pair: text, muted, on_accent, tones; 3:1 for large values', () => {
  const l = structuredClone(BUILTIN_LOOKS.hud);
  l.colour.surface = '#202020';
  l.colour.text = '#444444';
  l.colour.muted = '#3a3a3a';
  l.colour.on_accent = '#52d6fe';
  l.colour.danger = '#5a3030';
  const f = checkLook(l);
  const pairs = f.filter((x) => x.kind === 'contrast').map((x) => (x.kind === 'contrast' ? `${x.fg}/${x.bg}` : ''));
  assert.deepEqual(pairs, ['text/surface', 'muted/surface', 'on_accent/accent', 'danger/surface']);
  // A tone between 3 and 4.5 passes only when values are large.
  const t = structuredClone(BUILTIN_LOOKS.light);
  t.colour.warn = '#b07800';
  const r = contrastRatio(t.colour.warn, '#f8fafc');
  assert.ok(r >= 3 && r < 4.5, String(r));
  assert.ok(checkLook(t).some((x) => x.kind === 'contrast' && x.fg === 'warn'));
  t.type.value_size = 24;
  assert.ok(!checkLook(t).some((x) => x.kind === 'contrast' && x.fg === 'warn'));
});

test('tone colours must stay apart; a see-through surface keeps its floor unless lowered knowingly', () => {
  const l = structuredClone(BUILTIN_LOOKS.hud);
  l.colour.warn = '#ff6060';
  assert.ok(colourDistance(l.colour.warn, l.colour.danger) < 20);
  assert.deepEqual(checkLook(l).filter((x) => x.kind === 'tones').map((x) => (x.kind === 'tones' ? [x.a, x.b] : [])), [['warn', 'danger']]);
  const thin = structuredClone(BUILTIN_LOOKS.hud);
  thin.colour.surface = '#060e1840';
  assert.deepEqual(checkLook(thin).filter((x) => x.kind === 'floor').length, 1);
  assert.equal(lookToCssVars(thin)['--look-surface'], `rgba(6, 14, 24, ${Math.round((Math.ceil(SURFACE_FLOOR * 255) / 255) * 1000) / 1000})`);
  thin.floor = 'off';
  assert.deepEqual(checkLook(thin).filter((x) => x.kind === 'floor').length, 0);
  assert.equal(lookToCssVars(thin)['--look-surface'], 'rgba(6, 14, 24, 0.251)');
});

test('parseLook: unknown keys dropped, every token from its list or range, refused ones reported and defaulted', () => {
  const r = parseLook({
    format: LOOK_FORMAT,
    version: 1,
    name: `<style>body{}</style>${RLO}Mine`,
    script: 'alert(1)',
    colour: { text: '#FFFFFF', muted: '#ffffff80', bg: '#00000000', accent: 'url(x)', warn: 'red', extra: '#000000' },
    shape: { corner: 'blob', radius: 4.5, pad: 99, gap: 4 },
    type: { face: 'Comic Sans', label_size: 12, caps: 'yes' },
    effects: { glow: 2, scan: 0.5, backdrop: 'grid', motion: 'spin' },
    frame: { frame: 'elbow', title_at: 'bar', rail: 'left', rail_colors: ['#ff9900', '#cc99cc', 'url(x)', '#ffffff80', '#000000', '#111111', '#222222', '#333333'] },
    variants: { bar: 'segments', gauge: 'pie', button: 'pill' },
    floor: 'maybe',
  });
  assert.ok(r.ok);
  if (!r.ok) return;
  const d = BUILTIN_LOOKS.hud;
  assert.equal(r.look.name, '<style>body{}</style> Mine');
  assert.ok(!('script' in r.look));
  assert.ok(!('extra' in r.look.colour));
  assert.equal(r.look.colour.text, '#ffffff');
  assert.equal(r.look.colour.muted, d.colour.muted, 'text colours are never see-through');
  assert.equal(r.look.colour.bg, '#00000000');
  assert.equal(r.look.colour.accent, d.colour.accent);
  assert.equal(r.look.colour.warn, d.colour.warn);
  assert.deepEqual(r.look.shape, { ...d.shape, gap: 4 });
  assert.deepEqual(r.look.type, { ...d.type, label_size: 12 });
  assert.deepEqual(r.look.effects, { ...d.effects, scan: 0.5, backdrop: 'grid' });
  assert.deepEqual(r.look.frame.rail_colors, ['#ff9900', '#cc99cc', '#000000', '#111111']);
  assert.equal(r.look.frame.frame, 'elbow');
  assert.deepEqual(r.look.variants, { ...d.variants, bar: 'segments', button: 'pill' });
  assert.equal(r.look.floor, 'on');
  const bad = r.issues.map((i) => i.path);
  for (const p of ['colour.muted', 'colour.accent', 'colour.warn', 'shape.corner', 'shape.radius', 'shape.pad', 'type.face', 'type.caps', 'effects.glow', 'effects.motion', 'frame.rail_colors', 'variants.gauge', 'floor']) assert.ok(bad.includes(p), p);
  assert.deepEqual(parseLook({ format: LOOK_FORMAT, version: 2 }), { ok: false, error: 'made by a newer version', newer: true });
  assert.equal(parseLook({ format: 'x', version: 1 }).ok, false);
  assert.equal(parseLook(null).ok, false);
  assert.equal(ok({ format: LOOK_FORMAT, version: 1 }).name, 'Look');
});

test('lookToCssVars: every token as a flat --look-* property; effects off when the machine asks', () => {
  const l = structuredClone(BUILTIN_LOOKS.hud);
  l.effects = { glow: 0.6, glow_on: 'all', scan: 0.3, backdrop: 'dots', motion: 'slide' };
  l.frame.rail_colors = ['#ff9900', '#cc99cc'];
  const v = lookToCssVars(l);
  for (const t of COLOUR_TOKENS) assert.ok(v[`--look-${t.replace('_', '-')}`], t);
  for (const k of Object.keys(VARIANTS)) assert.ok(v[`--look-${k}-variant`], k);
  assert.equal(v['--look-surface'], 'rgba(6, 14, 24, 0.651)');
  assert.equal(v['--look-text'], '#eef8ff');
  assert.equal(v['--look-radius'], '3px');
  assert.equal(v['--look-caps'], 'uppercase');
  assert.equal(v['--look-glow'], '0.6');
  assert.equal(v['--look-rail-count'], '2');
  assert.equal(v['--look-rail-2'], '#cc99cc');
  assert.ok(Object.values(v).every((x) => typeof x === 'string' && !/[;{}]/.test(x)), 'no value can end a declaration');
  for (const env of [{ reducedMotion: true }, { performance: true }, { device: true }]) {
    const s = lookToCssVars(l, env);
    assert.equal(s['--look-glow'], '0');
    assert.equal(s['--look-scan'], '0');
    assert.equal(s['--look-motion'], 'none');
  }
  assert.equal(lookToCssVars(l, { performance: true })['--look-backdrop'], 'none');
  assert.equal(lookToCssVars(l, { device: true, deviceEffects: true })['--look-glow'], '0.6');
});

test('review: a see-through surface over an opaque bg is measured over that bg', () => {
  const l = structuredClone(BUILTIN_LOOKS.dark);
  l.colour.bg = '#ffffff';
  l.colour.surface = '#00000000';
  l.colour.text = '#ffffff';
  l.colour.heading = '#ffffff';
  const f = checkLook(l);
  assert.ok(f.some((x) => x.kind === 'contrast' && x.fg === 'text'), JSON.stringify(f));
});

test('review: with a backdrop and floor on, the floored alpha is measured (as drawn)', () => {
  const l = structuredClone(BUILTIN_LOOKS.hud);
  l.colour.surface = '#06101a1a'; // 10 %: drawn at 60 %
  const fl = checkLook(l, { backdrop: '#ffffff' }).filter((x) => x.kind === 'contrast' && x.fg === 'text');
  // At 10 % over white, white text would fail badly; at the 60 % floor it reads.
  assert.deepEqual(fl, []);
});

test('review: floor off and a clear surface over a see-through bg: the worst of black and white', () => {
  const l = structuredClone(BUILTIN_LOOKS.hud);
  l.floor = 'off';
  l.colour.surface = '#06101a00';
  const f = checkLook(l);
  assert.ok(f.some((x) => x.kind === 'contrast' && x.fg === 'text'), 'white text over a white stream frame');
});

test('depth: every look, saved ones too, gets a well, and its words keep their contrast in it', () => {
  const plate = (l: Look) => {
    const s = parseColour(l.colour.surface)!;
    const b = parseColour(l.colour.bg)!;
    // The surface as seen over its bg made opaque (as depthOf measures it).
    const bg = `#${b.slice(0, 3).map((v) => Math.round(v).toString(16).padStart(2, '0')).join('')}`;
    return mixColours(l.colour.surface.slice(0, 7), bg, s[3]);
  };
  const saved = { ...structuredClone(BUILTIN_LOOKS.hud), colour: { ...BUILTIN_LOOKS.hud.colour, surface: '#3a3f46', muted: '#a9b0b8' } };
  for (const l of [...Object.values(BUILTIN_LOOKS), saved]) {
    const d = depthOf(l);
    const v = lookToCssVars(l);
    assert.equal(v['--look-well'], d.well, l.name);
    assert.ok(d.wellAlpha >= 0 && d.wellAlpha <= 0.34, `${l.name}: ${d.wellAlpha}`);
    const p = plate(l);
    const shade = /rgba\((\d+), (\d+), (\d+)/.exec(d.well)!.slice(1).map(Number);
    const well = mixColours(`#${shade.map((x) => x.toString(16).padStart(2, '0')).join('')}`, p, d.wellAlpha);
    for (const ink of ['text', 'heading', 'muted'] as const) {
      const need = Math.min(4.5, contrastRatio(l.colour[ink], p)) - 0.02;
      assert.ok(contrastRatio(l.colour[ink], well) >= need, `${l.name}: ${ink} in a well ${contrastRatio(l.colour[ink], well).toFixed(2)} < ${need.toFixed(2)}`);
    }
  }
  // A light plate is shaded toward its ink, a dark one toward black.
  assert.match(depthOf(BUILTIN_LOOKS.light).well, /^rgba\(16, 22, 29,/);
  assert.match(depthOf(BUILTIN_LOOKS.starorg).well, /^rgba\(0, 0, 0,/);
});

test('keycap button variant and StarOrg Instrument built-in look parse cleanly and pass checkLook', () => {
  assert.deepEqual([...VARIANTS.button], ['flat', 'legend', 'pill', 'keycap']);
  const inst = BUILTIN_LOOKS['starorg-instrument'];
  assert.ok(inst, 'starorg-instrument exists');
  assert.equal(inst.variants.button, 'keycap');
  assert.deepEqual(checkLook(inst), []);
  const r = parseLook(JSON.parse(JSON.stringify(inst)));
  assert.ok(r.ok && r.issues.length === 0);
  assert.equal(lookToCssVars(inst)['--look-button-variant'], 'keycap');
  // Any other look may take it without changing the rest (StarOrg keeps flat keys: two themes never share a shape, designerthemes).
  const h = parseLook({ ...BUILTIN_LOOKS.hud, variants: { ...BUILTIN_LOOKS.hud.variants, button: 'keycap' } });
  assert.ok(h.ok && h.look.variants.button === 'keycap' && h.issues.length === 0);
});

test('keycap: the face is built from the key fill, so a lit or a dim lit key keeps its ink readable', () => {
  const css = readFileSync(new URL('../src/components/designer/controls.css', import.meta.url), 'utf8');
  const keycap = css.slice(css.indexOf('Tactile keycap'), css.indexOf('/* On: lit. */'));
  // No keycap rule paints a face of its own colour: every face is the key's fill.
  assert.match(keycap, /\.ab-btn::before \{[^}]*background: linear-gradient\(180deg, color-mix\(in srgb, var\(--key-fill\) 88%, var\(--look-text\) 12%\) 0%, var\(--key-fill\) 100%\)/);
  assert.doesNotMatch(keycap, /background: linear-gradient\([^;]*var\(--look-accent\)/);
  assert.doesNotMatch(keycap, /#000|#fff|rgba?\(/);
  // The lit key's halo follows the look's glow (none under reduced motion, in performance mode, over the game).
  assert.match(keycap, /0 0 calc\(var\(--look-glow\) \* 10px\)/);
  for (const [id, l] of Object.entries(BUILTIN_LOOKS)) {
    if (l.variants.button !== 'keycap') continue;
    const c = l.colour;
    const surface = c.surface.slice(0, 7);
    // On: the accent face (the top 12 % toward the text) under the on-accent ink; dim and on: the face 30 % accent, the text on it.
    for (const [fill, ink, what] of [[c.accent, c.on_accent, 'on'], [mixColours(c.accent, surface, 0.3), c.text, 'dim on']] as const) {
      for (const face of [fill, mixColours(c.text, fill, 0.12)]) assert.ok(contrastRatio(ink, face) >= 4.5, `${id} ${what}: ${contrastRatio(ink, face).toFixed(2)}`);
    }
  }
});

test('hazard stripes are one switch, off for every look: a solid tone mark unless --hazard-gap is set', () => {
  const files = ['components/designer/controls.css', 'components/designer/customPanel.css', 'components/designer/instruments.css', 'components/designer/jumpView.css', 'components/designer/team.css', 'overlay.css'];
  for (const f of files) {
    // Its comments say how to turn it on; the rules themselves never do.
    const css = readFileSync(new URL(`../src/${f}`, import.meta.url), 'utf8').replace(/\/\*[\s\S]*?\*\//g, '');
    // Nothing turns it on.
    assert.doesNotMatch(css, /--hazard-gap\s*:/, f);
    // Every stripe in a hazard tone falls back to that same tone (solid) while the switch is unset.
    for (const m of css.matchAll(/repeating-linear-gradient\(([^;]*)/g)) {
      const g = m[1]!;
      if (!/--look-danger|--ov-danger|--key-tone|--tone\b/.test(g)) continue;
      const tone = /var\((--look-danger|--ov-danger|--key-tone|--tone)\)/.exec(g)![1];
      assert.ok(g.includes(`var(--hazard-gap, var(${tone}))`), `${f}: ${g}`);
    }
  }
  for (const l of Object.values(BUILTIN_LOOKS)) assert.equal(lookToCssVars(l)['--hazard-gap'], undefined, l.name);
});
