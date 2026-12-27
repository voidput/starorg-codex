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
const CSS = ['customPanel.css', 'controls.css', 'instruments.css', 'team.css'];
const all = [read('CustomPanel.svelte'), read('PanelBody.svelte'), ...CSS.map(read), ...elements.map((f) => read(`elements/${f}`))].join('\n');

test('styles come only from the look: no app theme colour in the renderer', () => {
  assert.doesNotMatch(all, /var\(--color-/);
  assert.doesNotMatch(all, /\b(text|bg|border)-(muted|foreground|primary|warning|destructive|success|card|background)\b/);
  const css = CSS.map(read).join('\n');
  // Every colour in the stylesheet is a look variable (or transparent / the mask's black).
  for (const m of css.matchAll(/#[0-9a-f]{3,8}\b/gi)) assert.equal(m[0], '#000', m[0]);
});

test('no new way to press: buttons are the existing ActionButton; nothing calls a trigger', () => {
  const key = read('elements/ControlKey.svelte');
  assert.match(key, /import ActionButton from '@\/components\/telemetry\/controls\/ActionButton.svelte'/);
  assert.doesNotMatch(all, /telemetryApi|\.trigger\(|controls\.tap\(|invoke\(/);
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

test('cheap beside a running game: motion that means something, from one set of timings', () => {
  const css = CSS.map(read).join('\n').replace(/\/\*[\s\S]*?\*\//g, '');
  // The timings are set in one place, and one switch turns them all to none (ui-ux-redesign.md 3.4).
  const cp = read('customPanel.css');
  for (const t of ['--panel-ease', '--panel-follow', '--panel-fast', '--panel-base', '--panel-slow', '--panel-flash', '--panel-pulse']) assert.match(cp, new RegExp(`\\.cp \\{[^}]*${t}:`), t);
  for (const off of [/\.cp\[data-motion='none'\] \{([^}]*)\}/, /@media \(prefers-reduced-motion: reduce\) \{\s*\.cp \{([^}]*)\}/]) {
    const body = off.exec(cp)?.[1] ?? '';
    for (const t of ['--panel-fast', '--panel-base', '--panel-slow', '--panel-flash']) assert.match(body, new RegExp(`${t}: 0ms`), `${off} ${t}`);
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
      // A transform that follows a value moves as a layer of its own; a key moves only under a finger.
      if (prop === 'transform' && !/cp-key|cp-knob|cp-step-lit/.test(sel)) assert.match(body, /will-change: transform/, sel.trim());
    }
  }
  assert.ok(n >= 15, `only ${n} transitions`);
  // Every endless animation is the one slow breath of a warning message (and the existing marks of a key on its way and a new call).
  for (const m of css.matchAll(/([^{}]+)\{[^{}]*?\banimation:[^;]*\binfinite\b[^{}]*\}/g)) assert.match(m[1]!, /cp-banner\[data-tone='danger'\]::before|cp-key\[data-look='moving'\]|cp-tm\[data-fresh\]/, m[1]!.trim());
  assert.match(read('CustomPanel.svelte'), /live \? signals\.live : /);
});
