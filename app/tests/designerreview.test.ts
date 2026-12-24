// Review fixes to the panel designer's pure libraries (panel.ts, rules.ts, look.ts, text.ts):
// each case failed before its fix.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { MAX_REPORT, PANEL_FORMAT, PANEL_MAX_TEXT, buttonsOf, cleanText, isRelabelled, parsePanel, type PanelParse } from '../src/lib/designer/panel.ts';
import { evalRule, validateRule } from '../src/lib/designer/rules.ts';
import { BUILTIN_LOOKS, LOOK_FORMAT, lookToCssVars, parseLook, type Look } from '../src/lib/designer/look.ts';

const doc = (elements: unknown[], extra: Record<string, unknown> = {}) => ({ format: PANEL_FORMAT, version: 1, name: 'T', size: { default: [8, 6] }, elements, ...extra });
function ok(r: PanelParse) {
  assert.ok(r.ok, r.ok ? '' : r.error);
  return r as Extract<PanelParse, { ok: true }>;
}
const cp = (n: number) => String.fromCodePoint(n);

test('4: newer and identity lists are capped, deduped, and list only what is in the output', () => {
  const items = Array.from({ length: 16 }, (_, i) => ({ signal: `ship.nope_${i}` }));
  const els = Array.from({ length: 48 }, (_, i) => ({ kind: 'lamps', at: [i % 24, Math.floor(i / 24), 1, 1], items }));
  const r = ok(parsePanel(doc(els)));
  assert.ok(r.newer.length <= MAX_REPORT + 1, String(r.newer.length));
  assert.deepEqual(r.newer.at(-1), { path: '', what: 'more', name: '', count: 48 * 16 - MAX_REPORT });
  // Dropped for overlap: what it named is not listed.
  const d = ok(parsePanel(doc([{ kind: 'readout', at: [0, 0, 4, 4], signal: 'ship.speed' }, { kind: 'readout', at: [0, 0, 4, 4], signal: 'identity.handle' }, { kind: 'readout', at: [8, 0, 4, 4], signal: 'ship.not_yet' }])));
  assert.deepEqual(d.identity, []);
  assert.deepEqual(d.newer.map((n) => n.name), ['ship.not_yet']);
});

test('4: a full stack dropped for overlap does not block the elements after it', () => {
  const kids = Array.from({ length: 47 }, (_, i) => ({ kind: 'text', at: [i % 24, Math.floor(i / 24), 1, 1], text: 'x' }));
  const r = ok(parsePanel(doc([{ kind: 'readout', at: [0, 0, 4, 4], signal: 'ship.speed' }, { kind: 'stack', at: [0, 0, 24, 24], cases: [{ when: { signal: 'ship.speed', above: 1 }, elements: kids }] }, { kind: 'readout', at: [4, 0, 4, 4], signal: 'ship.g' }])));
  assert.deepEqual(r.panel.elements.map((e) => e.kind), ['readout', 'readout']);
});

test('5: tones, stack cases and shape keys stop at the scan cap; the size guard refuses unread', () => {
  const t0 = Date.now();
  const tones = ok(parsePanel(doc([{ kind: 'readout', at: [0, 0, 4, 4], signal: 'ship.speed', tones: Array(1_000_000).fill({}) }])));
  assert.ok(tones.issues.length <= MAX_REPORT + 1, String(tones.issues.length));
  const cases = ok(parsePanel(doc([{ kind: 'stack', at: [0, 0, 4, 4], cases: Array(1_000_000).fill(7) }])));
  assert.ok(cases.issues.length <= MAX_REPORT + 1);
  const shapes: Record<string, unknown> = {};
  for (let i = 0; i < 1000; i++) shapes[`${cp(0x202e)}bad${i}`] = {};
  const s = ok(parsePanel(doc([], { shapes })));
  const shapeIssues = s.issues.filter((i) => i.path.startsWith('shapes'));
  assert.equal(shapeIssues.length, 5);
  for (const i of shapeIssues) assert.ok(!i.path.includes(cp(0x202e)), i.path);
  assert.ok(Date.now() - t0 < 5000, 'bounded work');
  const big = parsePanel(doc([]), { textLength: PANEL_MAX_TEXT + 1 });
  assert.equal(big.ok, false);
  assert.equal(parseLook(BUILTIN_LOOKS.hud, { textLength: 10_000_000 }).ok, false);
});

test('6: relabelled compares NFKC words, not ASCII leftovers', () => {
  assert.equal(isRelabelled('Ｌｉｇｈｔｓ', 'v_lights'), false, 'fullwidth is the same word');
  assert.equal(isRelabelled('Lights!', 'v_lights'), false);
  assert.equal(isRelabelled('灯', 'v_lights'), true);
  assert.equal(isRelabelled('灯', 'v_9'), true);
  assert.equal(isRelabelled('灯', '___'), true, 'an action whose words are empty matches no label');
  const r = ok(parsePanel(doc([{ kind: 'button', at: [0, 0, 4, 4], action: 'v_lights', label: 'Ｓｅｌｆ ｄｅｓｔｒｕｃｔ' }])));
  assert.equal(buttonsOf(r.panel)[0]!.relabelled, true);
});

test('8, 9: one cleaner for every text: no lone surrogate, hidden or look-alike characters', () => {
  const look = parseLook({ format: LOOK_FORMAT, version: 1, name: `a${cp(0xd800)}b` });
  assert.ok(look.ok);
  if (look.ok) assert.equal(look.look.name, 'ab');
  for (const n of [0xad, 0x34f, 0x115f, 0x1160, 0x3164, 0xffa0, 0x180e, 0x2800, 0x206a, 0x206f, 0xfe0f, 0xe0041, 0xe007f, 0x2064]) {
    assert.equal(cleanText(`a${cp(n)}b`, 20)?.text.replace(' ', ''), 'ab', n.toString(16));
  }
  assert.equal(cleanText('ＡＢＣ', 20)?.text, 'ABC', 'NFKC');
  const marks = cleanText(`e${'́'.repeat(30)}`, 20)!.text;
  assert.equal(Array.from(marks).length, 3, 'combining runs cut to 2');
  assert.equal(cleanText('x'.repeat(50) + cp(0x1f600), 50)?.text.length, 50, 'never half a pair');
  assert.equal(validateRule({ signal: 'control.gear', is: `DO${cp(0xad)}WN` }).ok, false, 'a rule word the cleaner changes is refused');
  assert.equal(validateRule({ signal: 'control.gear', is: 'DOWN' }).ok, true);
});

test('11: -0, own signal, Object names as map keys, unparsed input, issue paths', () => {
  const r = ok(parsePanel(doc([{ kind: 'readout', at: [-0, -0, 4, 4], signal: 'ship.speed', map: { constructor: 'x', toString: 'y', DOWN: 'Down' } }])));
  assert.ok(Object.is(r.panel.elements[0]!.at[0], 0));
  const el = r.panel.elements[0] as { map?: Record<string, string> };
  assert.deepEqual(Object.keys(el.map ?? {}), ['DOWN']);
  const rule = validateRule({ signal: 'ship.speed', above: -0 });
  assert.ok(rule.ok && Object.is((rule.rule as { above: number }).above, 0));
  const inherited = Object.create({ signal: 'ship.speed' });
  inherited.above = 1;
  assert.equal(validateRule(inherited).ok, false, 'an inherited signal is not a field');
  for (const bad of [{ all: 5 }, { any: 'x' }, null, 7, { signal: 3, is: 1 }, { signal: 'ship.speed', between: 3 }, { all: [{ all: [{ all: [{ all: [{ all: [{ signal: 'a.b', is: 1 }] }] }] }] }] }]) {
    assert.equal(evalRule(bad as never, { 'ship.speed': 5 }), false, JSON.stringify(bad));
  }
  assert.doesNotThrow(() => lookToCssVars({} as Look));
  const vars = lookToCssVars({ ...BUILTIN_LOOKS.hud, variants: { ...BUILTIN_LOOKS.hud.variants, evil: 'x' } as never });
  assert.ok(!('--look-evil-variant' in vars));
  const t = ok(parsePanel(doc([{ kind: 'text', at: [0, 0, 4, 4], text: 5 }], { title: 7, name: 9 })));
  assert.equal(t.issues.filter((i) => i.path === 'elements.0.text').length, 1, 'one issue for a bad text');
  assert.ok(t.issues.some((i) => i.path === 'title'), JSON.stringify(t.issues));
  assert.ok(t.issues.some((i) => i.path === 'name' && i.code === 'bad_value'));
});
