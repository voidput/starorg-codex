// The built-in panels (lib/designer/builtins; docs/plans/specs/v2-panel-designer.md 4): each
// parses with zero issues as an import would (nothing stripped), binds only catalogue signals
// that are not identity class, and presses only actions the game lists.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { BUILTIN_PANELS } from '../src/lib/designer/builtins/index.ts';
import { buttonsOf, parsePanel, signalsOf } from '../src/lib/designer/panel.ts';
import { signalDef } from '../src/lib/designer/signals.ts';
import { FULL_ACTIONS } from '../src/lib/contract/mock-actions.ts';
import { touchIssues } from '../src/lib/designer/shapes.ts';

const ACTIONS = new Set(Object.values(FULL_ACTIONS).flat());
const ids = Object.keys(BUILTIN_PANELS);

test('at least 12 built-in panels, ids that fit the layouts file', () => {
  assert.ok(ids.length >= 12, String(ids.length));
  for (const id of ids) assert.match(id, /^[A-Za-z0-9_-]{1,64}$/);
});

for (const [id, panel] of Object.entries(BUILTIN_PANELS)) {
  test(`built-in ${id} parses with zero issues and round-trips`, () => {
    const r = parsePanel(panel);
    assert.ok(r.ok, r.ok ? '' : r.error);
    if (!r.ok) return;
    assert.deepEqual(r.issues, [], JSON.stringify(r.issues));
    assert.deepEqual(r.newer, []);
    assert.deepEqual(r.identity, []);
    assert.deepEqual(r.removed, []);
    assert.deepEqual(r.panel, JSON.parse(JSON.stringify(panel)), 'parse keeps it as written');
    for (const s of signalsOf(r.panel)) {
      const d = signalDef(s);
      assert.ok(d, `${s} is not in the catalogue`);
      assert.ok(!d!.identity && d!.retired === null, s);
    }
    for (const b of buttonsOf(r.panel)) {
      assert.ok(ACTIONS.has(b.action), `${b.action} is not an action the game lists`);
      assert.ok(!b.dangerous, b.action);
    }
    // Buttons reach 44 px at the panel's default size on a 60 px page cell.
    const [w, h] = r.panel.size.default;
    assert.deepEqual(touchIssues(r.panel, { w: w * 60, h: h * 60 }), []);
  });
}
