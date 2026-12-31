// The look editor's model (lib/designer/lookEdit.ts): token edits, failures beside their tokens,
// figures, Save blocked on a failure, and a sample page with every element kind and tone.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import '../src/lib/designer/wheelMenu.ts';
import { LOOK_SAMPLE_PANELS, alphaOf, contrastFigures, failureWords, failuresByToken, lookSaveBlocked, setToken, withAlpha } from '../src/lib/designer/lookEdit.ts';
import { BUILTIN_LOOKS, checkLook } from '../src/lib/designer/look.ts';
import { ELEMENT_KINDS, parsePanel, walk } from '../src/lib/designer/panel.ts';

test('a token edit changes only its group; the original is untouched', () => {
  const l = setToken(BUILTIN_LOOKS.dark, 'colour', 'muted', '#333333');
  assert.equal(l.colour.muted, '#333333');
  assert.equal(BUILTIN_LOOKS.dark.colour.muted, '#c9ced6');
  assert.equal(l.shape, BUILTIN_LOOKS.dark.shape);
  assert.equal(setToken(l, 'type', 'caps', false).type.caps, false);
});

test('failures sit beside both tokens of a pair; Save waits for them', () => {
  const bad = setToken(setToken(BUILTIN_LOOKS.dark, 'colour', 'muted', '#20242a'), 'colour', 'warn', BUILTIN_LOOKS.dark.colour.danger);
  const f = checkLook(bad);
  const by = failuresByToken(f);
  assert.ok(by.muted?.some((w) => /Muted text on panel surface/.test(w)));
  assert.ok(by.surface?.length);
  assert.ok(by.warn?.some((w) => /too alike/.test(w)) && by.danger?.length);
  assert.equal(lookSaveBlocked(bad), true);
  assert.equal(lookSaveBlocked(BUILTIN_LOOKS.conduit), false);
  assert.match(failureWords({ kind: 'floor', token: 'surface', alpha: 0.4, need: 0.6 }), /40 %/);
});

test('the figures name each checked pair and agree with checkLook on pass or fail', () => {
  const figs = contrastFigures(BUILTIN_LOOKS.ops);
  assert.equal(figs.length, 7);
  assert.ok(figs.every((x) => x.ok && x.ratio >= x.need));
  const bad = setToken(BUILTIN_LOOKS.ops, 'colour', 'on_accent', BUILTIN_LOOKS.ops.colour.accent);
  assert.equal(contrastFigures(bad).find((x) => x.fg === 'on_accent')!.ok, false);
});

test('alpha helpers', () => {
  assert.equal(withAlpha('#112233', 1), '#112233');
  assert.equal(withAlpha('#112233ff', 0.5), '#11223380');
  assert.ok(Math.abs(alphaOf('#11223380') - 0.5) < 0.01);
});

test('the sample page: every element kind, every tone, valid with no issue', () => {
  const kinds = new Set<string>();
  const tones = new Set<string>();
  for (const { panel } of LOOK_SAMPLE_PANELS) {
    const r = parsePanel(panel, { source: 'stored' });
    assert.ok(r.ok && r.issues.length === 0 && r.newer.length === 0, `${panel.name}: ${JSON.stringify(r.ok ? r.issues : r)}`);
    walk(panel.elements, '', (e) => {
      kinds.add(e.kind);
      if ('tones' in e) for (const t of e.tones ?? []) tones.add(t.tone);
    });
  }
  assert.deepEqual([...ELEMENT_KINDS].filter((k) => !kinds.has(k)), []);
  assert.deepEqual([...tones].sort(), ['danger', 'dim', 'ok', 'warn']);
});
