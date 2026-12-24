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
const all = [read('CustomPanel.svelte'), read('PanelBody.svelte'), read('customPanel.css'), ...elements.map((f) => read(`elements/${f}`))].join('\n');

test('styles come only from the look: no app theme colour in the renderer', () => {
  assert.doesNotMatch(all, /var\(--color-/);
  assert.doesNotMatch(all, /\b(text|bg|border)-(muted|foreground|primary|warning|destructive|success|card|background)\b/);
  const css = read('customPanel.css');
  // Every colour in the stylesheet is a look variable (or transparent / the mask's black).
  for (const m of css.matchAll(/#[0-9a-f]{3,8}\b/gi)) assert.equal(m[0], '#000', m[0]);
});

test('no new way to press: buttons are the existing ActionButton; nothing calls a trigger', () => {
  assert.match(read('elements/ButtonElement.svelte'), /import ActionButton from '@\/components\/telemetry\/controls\/ActionButton.svelte'/);
  assert.doesNotMatch(all, /telemetryApi|\.trigger\(|controls\.tap\(|invoke\(/);
  assert.match(read('elements/ButtonElement.svelte'), /if \(!pressable \|\| preview\) return;\s*return controls\.hold\(\)/);
  // A preview drawing presses nothing and reads no control state: no ActionButton in its branch.
  assert.match(read('elements/ButtonElement.svelte'), /\{#if preview\}(?:(?!ActionButton)[\s\S])*\{:else if pressable\}/);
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
