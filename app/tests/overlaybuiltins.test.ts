// The ready-made stream overlays (lib/designer/builtins/overlays.ts): each reads as an import with
// nothing left out, names only what this build has, and its preview shows something.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { BUILTIN_OVERLAYS } from '../src/lib/designer/builtins/overlays.ts';
import { BUILTIN_PANELS } from '../src/lib/designer/builtins/index.ts';
import { isBuiltinLookId } from '../src/lib/designer/look.ts';
import { overlayLookRefs, overlayPanelRefs, parseOverlay, safePx } from '../src/lib/designer/overlayDesigns.ts';
import { overlaySample, pageNow, partShows, sampleRules } from '../src/lib/designer/overlayUse.ts';
import { buttonsOf } from '../src/lib/designer/panel.ts';
import { ruleSignals, type Rule } from '../src/lib/designer/rules.ts';
import { signalDef } from '../src/lib/designer/signals.ts';
import { PREVIEW_T } from '../src/lib/designer/viewer.ts';

test('the six of the spec and Navigation for the game overlay, each with an id and a name of its own', () => {
  assert.deepEqual(BUILTIN_OVERLAYS.map((b) => b.design.name), ['Flight strip', 'Combat corners', 'Quantum banner', 'Mining', 'Mission tracker', 'Navigation', 'Quiet']);
  assert.equal(new Set(BUILTIN_OVERLAYS.map((b) => b.design.id)).size, 7);
});

test('Navigation: only the Navigation parts, and it says a stream leaves them out', () => {
  const b = BUILTIN_OVERLAYS.find((x) => x.design.name === 'Navigation')!;
  assert.deepEqual(overlayPanelRefs(b.design), ['builtin-nav-strip', 'builtin-nav-radar']);
  assert.match(b.about, /Show my position over the game/);
  assert.match(b.about, /a stream leaves both parts out/);
});

for (const b of BUILTIN_OVERLAYS) {
  const d = b.design;
  test(`${d.name}: valid, inside the safe margin, nothing over another, privacy off`, () => {
    const r = parseOverlay(JSON.parse(JSON.stringify(d)))!;
    assert.deepEqual(r.issues, []);
    assert.deepEqual(r.design, d);
    assert.deepEqual([d.crime_stat, d.sound], [false, false]);
    assert.ok(overlayPanelRefs(d).every((p) => Object.hasOwn(BUILTIN_PANELS, p)), overlayPanelRefs(d).join());
    assert.ok(overlayLookRefs(d).every(isBuiltinLookId));
    // Nothing presses on a stream: a panel of keys would be a row of lamps called "Button".
    for (const p of overlayPanelRefs(d)) assert.deepEqual(buttonsOf(BUILTIN_PANELS[p]!), [], p);
    const m = safePx(d) - 1;
    const rules: Rule[] = (d.logic?.rules ?? []).map((x) => x.when);
    for (const pg of d.pages) {
      pg.parts.forEach((p, i) => {
        assert.ok(p.x * d.w >= m && p.y * d.h >= m && (1 - p.x - p.w) * d.w >= m && (1 - p.y - p.h) * d.h >= m, `${pg.name} ${p.id}`);
        for (const q of pg.parts.slice(i + 1)) assert.ok(p.x + p.w <= q.x || q.x + q.w <= p.x || p.y + p.h <= q.y || q.y + q.h <= p.y, `${p.id} over ${q.id}`);
        if (p.show) rules.push(p.show);
      });
    }
    for (const id of rules.flatMap((x) => ruleSignals(x))) assert.ok(signalDef(id) && !signalDef(id)!.identity, id);
  });

  test(`${d.name}: its preview shows a panel`, () => {
    const v = sampleRules(overlaySample(b.sample, PREVIEW_T, b.alerts));
    for (const a of b.alerts ?? []) assert.equal(v[a], true, a);
    assert.ok(d.pages[pageNow(d, v)]!.parts.some((p) => p.panel && partShows(p, v)));
  });
}

test('Quiet: nothing at all but the empty alerts while nothing happens', () => {
  const d = BUILTIN_OVERLAYS.find((b) => b.design.name === 'Quiet')!.design;
  const v = sampleRules(overlaySample('ship', PREVIEW_T));
  assert.deepEqual(d.pages[0]!.parts.filter((p) => partShows(p, v)).map((p) => p.id), ['alerts']);
});
