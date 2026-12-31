// The custom panel renderer's static rules (components/designer; docs/plans/specs/v2-panel-designer.md
// 1, 4, 5.2): styled only through the look's variables, no new way to press, one poller, every
// element kind drawn, every special value worded.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { ELEMENT_KINDS } from '../src/lib/designer/panel.ts';

const dir = new URL('../src/components/designer/', import.meta.url);
const read = (p: string) => readFileSync(new URL(p, dir), 'utf8');
const elements = readdirSync(new URL('elements/', dir)).filter((f) => f.endsWith('.svelte'));
const CSS = ['customPanel.css', 'controls.css', 'press.css', 'instruments.css', 'team.css', 'jumpView.css'];
const all = [read('CustomPanel.svelte'), read('PanelBody.svelte'), ...CSS.map(read), ...elements.map((f) => read(`elements/${f}`))].join('\n');

test('styles come only from the look: no app theme colour in the renderer', () => {
  assert.doesNotMatch(all, /var\(--color-/);
  assert.doesNotMatch(all, /\b(text|bg|border)-(muted|foreground|primary|warning|destructive|success|card|background)\b/);
  const css = CSS.map(read).join('\n');
  // Every colour in the stylesheet is a look variable (or transparent / the mask's black).
  for (const m of css.matchAll(/#[0-9a-f]{3,8}\b/gi)) assert.equal(m[0], '#000', m[0]);
});

test('no new way to press: buttons are the existing ActionButton, an indicator\'s press the same gate; nothing calls a trigger', () => {
  const key = read('elements/ControlKey.svelte');
  assert.match(key, /import ActionButton from '@\/components\/telemetry\/controls\/ActionButton.svelte'/);
  const press = read('elements/PressKey.svelte');
  assert.doesNotMatch(all.replace(press, ''), /telemetryApi|\.trigger\(|controls\.(tap|arm)\(|invoke\(/);
  // An indicator's press carries two actions, so it is no ActionButton: it takes the same hold machine and controls store, and sends in one place.
  assert.match(press, /new HoldPress\(/);
  assert.doesNotMatch(press, /telemetryApi|\.trigger\(|invoke\(|setInterval/);
  assert.equal(press.match(/controls\.(tap|arm)\(/g)!.length, 2);
  assert.match(press, /\{#if !pressable\}\s*<span class="cp-press" data-still/);
  // The one component that holds ActionButton is ControlKey; a preview and a view-only screen draw KeyStill.
  for (const f of elements) if (f !== 'ControlKey.svelte') assert.doesNotMatch(read(`elements/${f}`), /<ActionButton/, f);
  assert.match(read('elements/ButtonElement.svelte'), /\{#if preview \|\| !pressable\}\s*<KeyStill(?:(?!ControlKey)[\s\S])*\{:else\}\s*<ControlKey/);
  assert.match(read('elements/ControlsElement.svelte'), /const live = \$derived\(pressable && !preview\);/);
  assert.match(read('elements/ControlsElement.svelte'), /\{#if live\}\s*<ControlKey(?:(?!<ControlKey)[\s\S])*\{:else\}\s*<KeyStill/);
  assert.doesNotMatch(read('elements/KeyStill.svelte'), /controls\.svelte|<button/);
});

test('one poller: panels hold the signal store; no element reads on its own', () => {
  assert.match(read('CustomPanel.svelte'), /return signals\.hold\(\)/);
  assert.doesNotMatch(all, /setInterval|telemetry_signals/);
  for (const f of elements) assert.doesNotMatch(read(`elements/${f}`), /signals\.svelte/, f);
});

test('every element kind and the placeholder have a drawing', () => {
  const p = read('PanelBody.svelte');
  for (const k of ELEMENT_KINDS) if (k !== 'stack') assert.match(p, new RegExp(`e\\.kind === '${k}'`), k);
  assert.match(p, /PlaceholderElement/);
  const m = read('elements/MissingFace.svelte');
  for (const w of ['no_data', 'no_ship', "'na'", 'unknown_signal', 'identity']) assert.ok(m.includes(w), w);
  assert.match(read('elements/LampFace.svelte'), /UNKNOWN/);
  assert.match(read('customPanel.css'), /prefers-reduced-motion/);
});

test('cheap beside a running game: motion that means something, from one set of timings; dash and clip levels step, only transforms slide', () => {
  const css = CSS.map(read).join('\n').replace(/\/\*[\s\S]*?\*\//g, '');
  // The timings are set in one place, and one switch turns them all to none (ui-ux-redesign.md 3.4).
  const cp = read('customPanel.css');
  for (const t of ['--panel-ease', '--panel-follow', '--panel-fast', '--panel-base', '--panel-tick', '--panel-step', '--panel-slow', '--panel-flash', '--panel-pulse']) assert.match(cp, new RegExp(`\\.cp \\{[^}]*${t}:`), t);
  assert.match(cp, /--panel-tick: 160ms;/);
  assert.match(cp, /--panel-step: steps\(3, end\);/);
  for (const off of [/\.cp\[data-motion='none'\] \{([^}]*)\}/, /@media \(prefers-reduced-motion: reduce\) \{\s*\.cp \{([^}]*)\}/]) {
    const body = off.exec(cp)?.[1] ?? '';
    for (const t of ['--panel-fast', '--panel-base', '--panel-tick', '--panel-slow', '--panel-flash']) assert.match(body, new RegExp(`${t}: 0ms`), `${off} ${t}`);
  }
  // Nothing that lays the page out again, and no glow or blur on the move (a box-shadow or a filter repaints all it covers).
  const CHEAP = /^(transform|opacity|stroke-dashoffset|stroke-dasharray|clip-path|color|background-color|border-color|fill|stroke)$/;
  /** What follows a live value: it repaints its instrument on every frame, so only a seen change (lib/designer/glide.ts) slides. */
  const LIVE = /^(stroke-dashoffset|stroke-dasharray|clip-path)$/;
  let n = 0;
  for (const m of css.matchAll(/([^{}]+)\{([^{}]*?\btransition:\s*([^;]+);[^{}]*)\}/g)) {
    const [, sel, body, value] = m as unknown as [string, string, string, string];
    if (/^none/.test(value)) continue;
    n++;
    for (const part of value.split(/,(?![^(]*\))/)) {
      const [prop, ...rest] = part.trim().split(/\s+/);
      assert.match(prop!, CHEAP, `${sel.trim()}: ${prop}`);
      assert.ok(rest.length && rest.every((x) => !/^\d/.test(x)), `${sel.trim()}: ${part} takes its timing from --panel-*`);
      assert.match(rest[0]!, /^var\(--panel-/, `${sel.trim()}: ${part}`);
      // A value following its readings moves at an even speed, not in a surge and a stop per reading.
      if (rest[0] === 'var(--panel-base)') assert.equal(rest[1], 'var(--panel-follow)', `${sel.trim()}: ${part}`);
      if (LIVE.test(prop!)) for (const s of sel.split(',')) assert.match(s, /\[data-glide\]/, `${s.trim()}: ${prop} slides on a seen change only`);
      // A dash or clip level repaints its shape on every frame it moves: on a 5 Hz feed a 200 ms
      // linear slide never stops painting, so it steps (3 jumps in 160 ms) instead; only a
      // transform, which moves a layer without painting, slides evenly (ui-ux-redesign.md 3.4).
      if (LIVE.test(prop!)) assert.deepEqual(rest, ['var(--panel-tick)', 'var(--panel-step)'], `${sel.trim()}: ${part} steps`);
      // A transform that follows a value moves as a layer of its own; a key moves only under a finger.
      if (prop === 'transform' && !/cp-key|cp-knob|cp-step-lit/.test(sel)) assert.match(body, /will-change: transform/, sel.trim());
    }
  }
  assert.ok(n >= 15, `only ${n} transitions`);
  // No endless motion but the existing marks of a key on its way and a new call: a danger message
  // swells three beats (adding a ring, never dimming its tone), then ends: its resting look holds.
  for (const m of css.matchAll(/([^{}]+)\{[^{}]*?\banimation:[^;]*\binfinite\b[^{}]*\}/g)) assert.match(m[1]!, /cp-key\[data-look='moving'\]|cp-tm\[data-fresh\]/, m[1]!.trim());
  assert.match(read('instruments.css'), /\.cp-banner\[data-tone='danger'\]::before \{[^}]*animation: cp-swell var\(--panel-pulse\) var\(--panel-ease\) 3 backwards;/);
  assert.match(read('instruments.css'), /@keyframes cp-swell \{[^]*?100% \{\s*opacity: 0;/);
  // A layer moves as a layer of its own only while it slides (`[data-glide]`), never all the time.
  for (const m of css.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
    if (!/will-change: transform/.test(m[2]!)) continue;
    for (const sel of m[1]!.split(',')) assert.match(sel, /\[data-glide\]|cp-needle|cp-step-lit/, `${sel.trim()}: will-change only while it glides`);
  }
  assert.match(read('CustomPanel.svelte'), /live \? signals\.live : /);
});

test('an element never takes a class of the panel around it: the panel body grid stays the panel body', () => {
  // PanelBody's own frame: a class an element also used was styled by both (the `body` element
  // called itself `cp-body` and its rule made every panel's grid centre its elements at 5x5 px).
  const structural = [...read('PanelBody.svelte').matchAll(/class="([^"{]+)"|'(cp(?:-[a-z]+)*)'/g)].flatMap((m) => (m[1] ?? m[2]!).split(/\s+/)).filter((c) => c !== 'cp-sr');
  for (const c of ['cp', 'cp-body', 'cp-head', 'cp-title', 'cp-el', 'cp-empty']) assert.ok(structural.includes(c), c);
  for (const f of elements) {
    const own = [...read(`elements/${f}`).matchAll(/class="([^"{]+)"/g)].flatMap((m) => m[1]!.split(/\s+/));
    for (const c of own) assert.ok(!structural.includes(c) || ['cp-nodata', 'cp-stale'].includes(c), `${f}: class ${c} is PanelBody's`);
  }
  // Every rule that reaches `.cp-body` keeps it the panel's 24 by 24 grid: nothing centres, packs
  // or resizes the elements in it (an ordinary panel's elements keep their cells and classes).
  for (const name of CSS) {
    for (const m of read(name).replace(/\/\*[\s\S]*?\*\//g, '').matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
      if (!m[1]!.split(',').some((sel) => /\.cp-body(?![\w-])\s*$/.test(sel.trim()))) continue;
      assert.doesNotMatch(m[2]!, /\b(place-items|align-content|justify-items|justify-content|align-items|display:\s*(?!grid))\b/, `${name}: ${m[1]!.trim()}`);
    }
  }
  // The body figure has its own names.
  const doll = read('elements/BodyElement.svelte');
  assert.match(doll, /class="cp-doll"/);
  assert.doesNotMatch(doll, /cp-body/);
  assert.match(read('instruments.css'), /^\.cp-doll \{/m);
});

test('a level that empties or fills from empty moves: its cap and its arc stay drawn at 0 (scripts/render-motion.cjs)', () => {
  // A cap drawn only above 0 came back at the new level at once while its fill slid up from the start.
  assert.match(read('elements/TeamBar.svelte'), /<\/span>\s*<span class="cp-tm-cap" data-glide=\{glide\}/);
  assert.doesNotMatch(read('elements/TeamBar.svelte'), /\{#if v\.level > 0\}<span class="cp-tm-cap"/);
  const meter = readFileSync(new URL('../overlay/OverlayMeter.svelte', dir), 'utf8');
  assert.match(meter, /\{#if known\}<div class="ovg-mclip"/);
  // A ring or arc dropped at 0 vanished instead of sliding there; the gauge's pip fades on the start.
  const gauge = read('elements/GaugeElement.svelte');
  assert.match(gauge, /\{:else if level !== null\}\s*(<!--[^>]*-->\s*)?<path class="cp-gauge-fill"/);
  // The pip is empty at the start, or at the middle of a bipolar gauge (GaugeElement `tipEmpty`).
  assert.match(gauge, /data-empty=\{tipEmpty \|\| undefined\}/);
  assert.match(gauge, /const tipEmpty = \$derived\(level === null \|\| \(bipolar \? Math\.abs\(level - 0\.5\) < 0\.01 : level <= 0\)\)/);
  assert.match(read('customPanel.css'), /\.cp-gauge-pip\[data-empty\] \{\s*opacity: 0;/);
  assert.match(read('elements/LevelsElement.svelte'), /\{#if x\.level !== null\}<path class="cp-ring-fill"/);
  assert.match(read('elements/ProgressElement.svelte'), /\{#if p\.share !== null\}<path class="cp-ring-fill"/);
});

test("the jump view's trace goes on from the reading after its loop stood still, and opens where the reading is (scripts/render-motion.cjs)", () => {
  const j = read('elements/JumpViewElement.svelte');
  assert.match(j, /let drawn = \$state\(untrack\(\(\) => target\)\);/);
  assert.match(j, /if \(!running\) \{\s*const t = target;\s*untrack\(\(\) => \(drawn = t\)\);\s*return;\s*\}/);
});
