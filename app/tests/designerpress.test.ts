// Indicators that press (docs/plans/specs/cockpit-controls.md): what the parser takes and leaves out,
// that every action a press can send is listed and stripped, and that one press sends at most one action.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { ARM_MS, COMPAT_MS, OFF_HOLD_MS, TAP_MAX_MS, holdStep, idleHold, type HoldEvent } from '../src/lib/cockpit/hold.ts';
import { dragFrom, dragTo, isDragClick } from '../src/lib/cockpit/swipePage.ts';
import { changeKind, editorIssues, canSave } from '../src/lib/designer/editor.ts';
import { DANGEROUS_ACTIONS, MAX_LAMPS, PANEL_FORMAT, PANEL_VERSION, PRESS_KINDS, actionsOf, buttonsOf, isPressPath, parsePanel, signalsOf, toStored, type Panel, type PanelParse } from '../src/lib/designer/panel.ts';
import { pressDoes, pressPlan, pressReading, pressSends, type PressPlan } from '../src/lib/designer/press.ts';
import { BUILTIN_DESIGNS } from '../src/lib/designer/builtins/designs.ts';
import { BUILTIN_OVERLAYS } from '../src/lib/designer/builtins/overlays.ts';
import { BUILTIN_PANELS } from '../src/lib/designer/builtins/index.ts';
import { touchIssues } from '../src/lib/designer/shapes.ts';
import { swipeStep } from '../src/lib/designer/viewer.ts';
import { buildPreview, exportPanel, readShareText } from '../src/lib/designer/share.ts';
import { mockSignals } from '../src/lib/contract/mock-signals.ts';

const at = [0, 0, 24, 24];
const doc = (elements: unknown[]) => ({ format: PANEL_FORMAT, version: 1, name: 'P', size: { default: [8, 6], min: [6, 4], max: [24, 12] }, elements });
function ok(r: PanelParse): Extract<PanelParse, { ok: true }> {
  assert.ok(r.ok, r.ok ? '' : r.error);
  return r as Extract<PanelParse, { ok: true }>;
}
const stored = (e: unknown[]) => ok(parsePanel(doc(e), { source: 'stored' }));
const imported = (e: unknown[]) => ok(parsePanel(doc(e), { source: 'import' }));
const lamp = (press?: unknown) => ({ kind: 'lamp', at, signal: 'control.gear', label: 'Gear', ...(press === undefined ? {} : { press }) });
const first = (r: { panel: Panel }) => r.panel.elements[0] as unknown as { kind: string; press?: unknown; items?: { press?: unknown }[] };
const BAD = DANGEROUS_ACTIONS[0]!;

test('a press is kept on every kind that has one, and on no other', () => {
  const extra: Record<string, unknown> = { steps: { steps: [{ label: 'A', when: { signal: 'game.running', is: true } }] }, levels: { items: [{ signal: 'ship.hull' }] } };
  const signal: Record<string, string> = { lamp: 'control.gear', compass: 'ship.heading', tape: 'ship.heading', shield: 'ship.shields', timer: 'ship.quantum.eta' };
  const press = { tap: 'v_lights', hold: 'v_starmap', enabled: { when: { signal: 'game.running', is: true }, reason: 'No game' } };
  let seen = 0;
  for (const kind of PRESS_KINDS) {
    const r = parsePanel(doc([{ kind, at, signal: signal[kind] ?? 'ship.hull', ...(extra[kind] as object), press }]), { source: 'stored' });
    if (!r.ok || !r.panel.elements.length) continue; // needs other fields: the guide's own round trip covers it
    seen++;
    assert.deepEqual(first(r).press, press, kind);
  }
  assert.ok(seen >= 8, `${seen}`);
  for (const e of [{ kind: 'text', at, text: 'Hi', press }, { kind: 'button', at, action: 'v_lights', press }, { kind: 'frame', at, press }]) assert.equal(first(stored([e])).press, undefined, e.kind);
  assert.equal(PANEL_VERSION, 1);
});

test('no press: the document is what it was, byte for byte', () => {
  const plain = [lamp(), { kind: 'lamps', at, items: [{ signal: 'control.gear', label: 'Gear' }] }];
  for (const e of plain) assert.ok(!JSON.stringify(toStored(stored([e]).panel)).includes('press'));
  const p = stored([lamp({ tap: 'v_lights' })]).panel;
  assert.deepEqual(first(stored(toStored(p).elements as unknown[])).press, { tap: 'v_lights' });
});

test('an invalid or empty press goes and is said; the indicator stays and can be saved', () => {
  for (const press of [{}, [], 'v_lights', 7, null, { tap: 'No Such!' }, { hold: 5 }, { tap: '', hold: {} }, { enabled: { when: { signal: 'game.running', is: true } } }]) {
    const r = stored([lamp(press)]);
    assert.equal(first(r).kind, 'lamp');
    assert.equal(first(r).press, undefined, JSON.stringify(press));
    assert.ok(r.issues.some((i) => i.path.includes('.press')), JSON.stringify(press));
    assert.ok(!editorIssues(doc([lamp(press)]) as unknown as Panel).some((x) => x.blocking), JSON.stringify(press));
  }
  // One half bad: the other is kept.
  assert.deepEqual(first(stored([lamp({ tap: 'No!', hold: 'v_lights' })])).press, { hold: 'v_lights' });
  // An unreadable rule holds it shut, never open.
  const shut = first(stored([lamp({ tap: 'v_lights', enabled: 'x' })])).press as { enabled: { when: unknown } };
  assert.deepEqual(shut.enabled.when, { signal: 'game.running', is: 'never' });
  assert.ok(canSave(editorIssues(doc([lamp({ tap: 'v_lights', enabled: 'x' })]) as unknown as Panel)));
});

test('dangerous: only ever the tap, alone; gone from every place on an import, and listed', () => {
  assert.deepEqual(first(stored([lamp({ tap: BAD })])).press, { tap: BAD });
  assert.deepEqual(first(stored([lamp({ tap: BAD, hold: 'v_lights' })])).press, { tap: BAD });
  assert.equal(first(stored([lamp({ hold: BAD })])).press, undefined);
  assert.deepEqual(first(stored([lamp({ tap: 'v_lights', hold: BAD })])).press, { tap: 'v_lights' });
  const items = [
    { signal: 'control.gear', label: 'Gear', press: { tap: BAD, hold: 'v_lights' } },
    { signal: 'control.lights', label: 'Lights', press: { tap: 'v_lights', hold: BAD } },
    { signal: 'control.lights', press: { hold: BAD } },
  ];
  for (const wrap of [(e: unknown) => [e], (e: unknown) => [{ kind: 'stack', at, cases: [{ when: { signal: 'game.running', is: true }, elements: [e] }], else: [e] }]]) {
    for (const e of [lamp({ tap: BAD, hold: BAD }), { kind: 'lamps', at, items }]) {
      const r = imported(wrap(e));
      assert.ok(!JSON.stringify(r.panel).includes(BAD));
      assert.ok(r.removed.length >= 2 && r.removed.every((x) => x.action === BAD && x.dangerous));
      assert.ok(!buttonsOf(r.panel).some((b) => b.dangerous));
    }
  }
  assert.deepEqual(imported([{ kind: 'lamps', at, items }]).removed.map((x) => x.path), ['elements.0.items.0.press.tap', 'elements.0.items.1.press.hold', 'elements.0.items.2.press.hold']);
});

test('every action is listed, for a tap, a hold and each lamp; its rule is read as a signal', () => {
  const press = { tap: 'v_lights', hold: 'v_starmap', enabled: { when: { signal: 'game.on_foot', is: false } } };
  const p = stored([{ kind: 'lamps', at: [0, 0, 24, 12], items: [{ signal: 'control.gear', label: 'Gear', press }, { signal: 'control.lights' }] }, { ...lamp({ hold: 'v_toggle_landing_system' }), at: [0, 12, 24, 12] }]).panel;
  assert.deepEqual(
    p.elements.flatMap((e, i) => actionsOf(e, `elements.${i}`)).map((b) => [b.path, b.label, b.action]),
    [['elements.0.items.0.press.tap', 'Gear: tap', 'v_lights'], ['elements.0.items.0.press.hold', 'Gear: hold', 'v_starmap'], ['elements.1.press.hold', 'Gear: hold', 'v_toggle_landing_system']],
  );
  assert.ok(signalsOf(p).includes('game.on_foot'));
  // A file from outside shows them before it is used.
  const file = readShareText(exportPanel(p, 'test').text);
  assert.ok(file.ok);
  const seen = file.ok && buildPreview(file.doc);
  assert.ok(seen && seen.ok && seen.preview.panels[0]!.buttons.some((b) => b.action === 'v_starmap'));
});

test('hostile: thousands of lamps with junk presses never throw and stay capped', () => {
  const items = Array.from({ length: 2000 }, (_, i) => ({ signal: 'control.gear', press: [{ tap: BAD }, { tap: { a: 1 } }, 'x', { hold: 'v_lights' }][i % 4] }));
  const r = imported([{ kind: 'lamps', at, items }]);
  assert.ok(first(r).items!.length <= MAX_LAMPS);
  assert.ok(!JSON.stringify(r.panel).includes(BAD));
  const proto = parsePanel(JSON.parse(`{"format":"${PANEL_FORMAT}","version":1,"name":"P","size":{"default":[8,6],"min":[6,4],"max":[24,12]},"elements":[{"kind":"lamp","at":[0,0,24,24],"signal":"control.gear","press":{"__proto__":{"tap":"v_lights"}}}]}`), { source: 'import' });
  assert.equal(first(ok(proto)).press, undefined);
});

// ---- One press, one action ------------------------------------------------------------------------

const plan = (p: { tap?: string; hold?: string }, risky: string[] = []) => pressPlan(p, { dangerous: (a) => DANGEROUS_ACTIONS.includes(a), risky: (a) => (risky.includes(a) ? 'Switch off' : null) });
/** A press run through the real hold machine as the component drives it: everything it would send. */
function run(p: PressPlan, ms: number, end: 'up' | 'off' | 'escape' = 'up'): { action: string; armed: boolean }[] {
  const rect = { left: 0, top: 0, right: 100, bottom: 100 };
  const sent: { action: string; armed: boolean }[] = [];
  let hs = idleHold(p.mode);
  const step = (event: { kind: HoldEvent['kind'] } & Record<string, unknown>, now: number) => {
    const r = holdStep(hs, { ...event, now } as HoldEvent);
    hs = r.state;
    const s = r.send && pressSends(p, r.send, now);
    if (s) sent.push(s);
  };
  step({ kind: 'down', by: 'pointer' }, 0);
  for (let t = 50; t < ms; t += 50) step({ kind: 'tick' }, t);
  if (end === 'off') step({ kind: 'move', x: 400, y: 400, rect }, ms);
  if (end === 'escape') step({ kind: 'cancel', reason: 'escape' }, ms);
  step({ kind: 'up', by: 'pointer' }, ms);
  step({ kind: 'click', assistive: false }, ms + 1); // the browser's own click after it
  return sent;
}

test('tap and hold: one press never sends both, whenever it is let go', () => {
  const both = plan({ tap: 'v_lights', hold: 'v_starmap' })!;
  for (let ms = 10; ms <= 5000; ms += 10) {
    const sent = run(both, ms);
    assert.ok(sent.length <= 1, `${ms} ms sent ${sent.length}`);
    if (ms < TAP_MAX_MS) assert.equal(sent[0]?.action, 'v_lights', `${ms}`);
    else if (ms < OFF_HOLD_MS) assert.equal(sent.length, 0, `${ms}`);
  }
  assert.equal(run(both, OFF_HOLD_MS + 50)[0]?.action, 'v_starmap');
  for (const p of [both, plan({ tap: 'v_lights' })!, plan({ hold: 'v_lights' })!, plan({ tap: BAD })!]) for (const ms of [100, 700, 1200]) for (const end of ['off', 'escape'] as const) assert.deepEqual(run(p, ms, end), [], `${p.mode} ${ms} ${end}`);
});

/** A finger pressed at x 180 of a 200 px indicator that goes to `dx` in `ms`, a move every 16 ms: what it sends, and the page step. */
function swipe(p: PressPlan, dx: number, ms: number, from = 0): { sent: string[]; step: number } {
  const rect = { left: 0, top: 0, right: 200, bottom: 100 };
  const sent: string[] = [];
  let hs = idleHold(p.mode);
  let took = false;
  const step = (event: { kind: HoldEvent['kind'] } & Record<string, unknown>, now: number) => {
    const r = holdStep(hs, { ...event, now } as HoldEvent);
    hs = r.state;
    took ||= hs.ready || hs.phase === 'armed';
    const s = r.send && pressSends(p, r.send, now);
    if (s) sent.push(s.action);
  };
  step({ kind: 'down', by: 'pointer' }, 0);
  for (let t = 16; t < from; t += 16) step({ kind: 'tick' }, t);
  for (let t = from + 16; t <= from + ms; t += 16) {
    const x = (dx * (t - from)) / ms;
    step({ kind: 'move', x: 180 + x, y: 50, rect, travel: Math.abs(x), still: true }, t);
  }
  step({ kind: 'move', x: 180 + dx, y: 50, rect, travel: Math.abs(dx), still: true }, from + ms);
  step({ kind: 'up', by: 'pointer' }, from + ms);
  return { sent, step: took ? 0 : swipeStep(dx, 0, 800, from + ms) };
}

test('a swipe that begins on an indicator turns the page or sends, never both', () => {
  const plans = { tap: plan({ tap: 'v_lights' })!, both: plan({ tap: 'v_lights', hold: 'v_starmap' })!, hold: plan({ hold: 'v_starmap' })!, dangerous: plan({ tap: BAD })! };
  for (const [name, p] of Object.entries(plans)) {
    for (const from of [0, 200, 400, 700, 1100]) for (const ms of [80, 150, 290, 700, 1500]) for (let dx = -170; dx <= 15; dx += 5) {
      const r = swipe(p, dx, ms, from);
      assert.ok(!(r.sent.length && r.step), `${name}: ${dx} px in ${ms} ms after ${from} ms sent ${r.sent} and turned the page`);
    }
    // The quick fling of the viewer: a page, nothing sent.
    assert.deepEqual(swipe(p, -120, 150), { sent: [], step: 1 }, name);
    // A slow drag that lasts past the hold's own time is a swipe too, not a hold.
    assert.deepEqual(swipe(p, -170, 1500), { sent: [], step: 1 }, name);
    // Below the viewer's 32 px nothing turns; past 12 px nothing is sent either.
    assert.deepEqual(swipe(p, -20, 150), { sent: [], step: 0 }, name);
  }
  // Held to ready in place, then drifting: the hold is sent, the page stays.
  assert.deepEqual(swipe(plans.both, -170, 200, 700), { sent: ['v_starmap'], step: 0 });
  assert.deepEqual(swipe(plans.dangerous, -170, 200, 1100), { sent: [BAD], step: 0 });
  // A small wobble is still a press.
  assert.deepEqual(swipe(plans.tap, -8, 100).sent, ['v_lights']);
});

test('wiring: a press gives its travel, and a hold that was ready keeps the page', () => {
  const read = (f: string) => readFileSync(new URL(`../src/${f}`, import.meta.url), 'utf8');
  assert.match(read('components/designer/elements/PressKey.svelte'), /swiped: true/);
  assert.match(read('components/designer/DesignViewer.svelte'), /\|\| e\.defaultPrevented\) return;/);
  // Held keys take it from the page they lie on: only the two page turners say so.
  for (const f of ['components/telemetry/controls/ActionButton.svelte', 'components/telemetry/controls/CockpitButton.svelte']) {
    assert.match(read(f), /const swiped = onSwipedPage\(\);/, f);
    assert.match(read(f), /new HoldPress\(\(\) => \(\{ swiped, /, f);
  }
  const files = readdirSync(new URL('../src/', import.meta.url), { recursive: true, encoding: 'utf8' }).filter((f) => f.endsWith('.svelte'));
  const turners = ['components/designer/DesignViewer.svelte', 'components/telemetry/display/DisplayPages.svelte'];
  assert.deepEqual(files.filter((f) => /\bsetSwipedPage\(\)/.test(read(f))).sort(), turners);
  // The header row and its small keys turn no page, but a drag along them must not end as a press either.
  assert.deepEqual(files.filter((f) => /\{@attach keepDragsQuiet\}/.test(read(f))).sort(), [...turners, 'components/designer/HeaderKeys.svelte', 'components/designer/HeaderRow.svelte'].sort());
  assert.deepEqual(files.filter((f) => /\bswipeStep\(|scroll-snap-type/.test(read(f))).sort(), turners, 'a new page turner sets it too');
  assert.deepEqual(files.filter((f) => /new HoldPress\(/.test(read(f))).length, 3, 'a new held control sets `swiped`');
});

test("a panel's held key: a swipe or a slow drag sends nothing, a ready hold keeps the page", () => {
  // ActionButton's machine: only the hold (`off`) sends, a tap is a hint.
  const go = (dx: number, ms: number, from = 0, still = true) => {
    const rect = { left: 0, top: 0, right: 349, bottom: 100 };
    let hs = idleHold('tap_on_hold_off');
    let took = false;
    const sent: string[] = [];
    const step = (event: { kind: HoldEvent['kind'] } & Record<string, unknown>, now: number) => {
      const r = holdStep(hs, { ...event, now } as HoldEvent);
      hs = r.state;
      took ||= hs.ready;
      if (r.send) sent.push(r.send.kind);
    };
    step({ kind: 'down', by: 'pointer' }, 0);
    for (let t = 16; t < from; t += 16) step({ kind: 'tick' }, t);
    for (let t = 16; t <= ms; t += 16) step({ kind: 'move', x: 335 + (dx * t) / ms, y: 50, rect, ...(still ? { travel: Math.abs((dx * t) / ms), still } : {}) }, from + t);
    step({ kind: 'up', by: 'pointer' }, from + ms);
    return { off: sent.includes('off'), step: took && still ? 0 : swipeStep(dx, 0, 800, from + ms) };
  };
  assert.deepEqual(go(-110, 60), { off: false, step: 1 });
  assert.deepEqual(go(-330, 1000), { off: false, step: 1 });
  assert.deepEqual(go(-330, 300, 750), { off: true, step: 0 });
  assert.deepEqual(go(-4, 60, 750), { off: true, step: 0 });
  // Without `swiped`, as it was: the switch went off and the page turned.
  assert.deepEqual(go(-330, 1000, 0, false), { off: true, step: 1 });
});

test('the click after a drag belongs to the drag', () => {
  const still = dragTo(dragFrom(100, 50), 108, 50);
  assert.equal(isDragClick(null, 1, 0), false);
  assert.equal(isDragClick({ ...still, ended: 10 }, 1, 20), false, 'a tap that wobbles');
  // Out and back again is a drag all the same.
  const far = { ...dragTo(dragTo(dragFrom(100, 50), 60, 50), 100, 50), ended: 1000 };
  assert.equal(isDragClick(far, 1, 1010), true);
  assert.equal(isDragClick(far, 1, 1000 + COMPAT_MS + 1), false, 'a later click of a mouse');
  assert.equal(isDragClick(far, 0, 1010), false, 'a key or a screen reader');
});

test('kept dangerous ones: a button and an indicator are told apart', () => {
  const p = stored([{ kind: 'button', at: [0, 0, 24, 12], action: BAD }, { ...lamp({ tap: BAD }), at: [0, 12, 24, 12] }]).panel;
  assert.deepEqual(buttonsOf(p).map((b) => isPressPath(b.path)), [false, true]);
});

test('hold alone: a tap sends nothing; a dangerous tap only by arming', () => {
  const hold = plan({ hold: 'v_starmap' })!;
  assert.deepEqual([run(hold, 100), run(hold, 700).map((x) => x.action)], [[], ['v_starmap']]);
  const arm = plan({ tap: BAD, hold: 'v_lights' })!;
  assert.deepEqual([arm.mode, arm.hold], ['arm', null]);
  assert.deepEqual([run(arm, 100), run(arm, ARM_MS - 50)], [[], []]);
  assert.deepEqual(run(arm, ARM_MS + 100), [{ action: BAD, armed: true }]);
  assert.equal(plan({ hold: BAD }), null);
  assert.equal(plan({}), null);
  assert.deepEqual(plan({ tap: 'v_lights', hold: BAD }), { mode: 'tap', tap: 'v_lights', hold: null });
});

test('the risky half of a switch is never tapped', () => {
  const alone = plan({ tap: 'v_power_toggle_shields' }, ['v_power_toggle_shields'])!;
  assert.deepEqual([run(alone, 100), run(alone, 700).map((x) => x.action)], [[], ['v_power_toggle_shields']]);
  const beside = plan({ tap: 'v_power_toggle_shields', hold: 'v_lights' }, ['v_power_toggle_shields'])!;
  assert.deepEqual([run(beside, 100), run(beside, 700).map((x) => x.action)], [[], ['v_lights']]);
});

test('spoken: the reading first, then what a press does', () => {
  const sig = mockSignals({ streaming: true, replay: false, t: 30, step: 'ship', lights: true, gear: true, shields: true, now: 1_760_000_000_000, seq: 1 });
  const e = stored([lamp({ tap: 'v_lights', hold: 'v_starmap' })]).panel.elements[0] as never;
  assert.match(pressReading(e, sig, {} as never, 0).text, /^Gear: \S/);
  assert.match(pressReading(e, null, {} as never, 0).text, /^Gear: \S/);
  assert.match(pressDoes(plan({ tap: 'v_lights', hold: 'v_starmap' })!), /^Press: .+\. Hold 0\.6 seconds: .+\.$/);
  assert.match(pressDoes(plan({ tap: BAD })!), /^Hold 1 second to arm, then let go: /);
});

test('the editor: a press goes with the element to another kind that has one, and small ones are said', () => {
  const p = stored([lamp({ tap: 'v_lights' })]).panel;
  const layer = { arr: 'default' } as never;
  const to = (k: string) => first({ panel: changeKind(p, layer, 0, k as never) });
  assert.deepEqual(to('readout').press, { tap: 'v_lights' });
  assert.equal(to('text').press, undefined);
  assert.equal(touchIssues(p as never, 40).length, 1);
  assert.equal(touchIssues(stored([lamp()]).panel as never, 40).length, 0);
  const grid = stored([{ kind: 'lamps', at, columns: 2, items: [{ signal: 'control.gear', press: { tap: 'v_lights' } }, { signal: 'control.lights' }] }]).panel;
  assert.deepEqual(touchIssues(grid as never, 80).map((x) => x.path), ['elements.0.items.0']);
});

/** The only ready-made panels with a press, made for the design Everywhere (builtins/panels/everywhere.ts). */
const PRESSING = ['builtin-press-ship', 'builtin-press-turret'];

test('no ready-made panel presses but the two made for Everywhere: a cockpit in use gains no live control in an update', () => {
  const presses = (id: string) => buttonsOf(BUILTIN_PANELS[id]!).filter((b) => isPressPath(b.path));
  for (const id of Object.keys(BUILTIN_PANELS)) if (!PRESSING.includes(id)) assert.deepEqual(presses(id), [], id);
  for (const id of PRESSING) {
    assert.ok(presses(id).length > 0, id);
    assert.deepEqual(presses(id).filter((b) => b.dangerous), [], `${id}: nothing dangerous`);
  }
});

test('those two are on no other ready-made design, no overlay and no wheel of one', () => {
  for (const b of BUILTIN_DESIGNS) assert.equal(PRESSING.some((id) => JSON.stringify(b.design).includes(id)), b.design.id === 'builtin-design-everywhere', b.design.id);
  for (const o of BUILTIN_OVERLAYS) assert.ok(!PRESSING.some((id) => JSON.stringify(o).includes(id)));
});

test('pages that take no press do not load it: only CustomPanel names PressKey', () => {
  const dir = new URL('../src/components/designer/', import.meta.url);
  const users = readdirSync(dir, { recursive: true }).filter((f) => /\.svelte$/.test(String(f)) && /import PressKey/.test(readFileSync(new URL(String(f), dir), 'utf8')));
  assert.deepEqual(users.map(String), ['CustomPanel.svelte']);
});
