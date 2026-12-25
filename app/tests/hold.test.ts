// A cockpit control's press: tap, hold, arm, tap on / hold off, every cancel, keys, the clamp
// (lib/cockpit/hold.ts; docs/plans/specs/telemetry-interactive-cockpit.md, stage 1.5).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { COMPAT_MS, GATE_STALE_MS, gateStep, idleGate, type GateInput, type GatePass, type GateState, ARMED_FOR_MS, ARM_MS, HOLD_LAP_MS, HoldDriver, MAX_HOLD_MS, OFF_HOLD_MS, OWED_MS, SLOP_PX, TAP_MAX_MS, beyondSlop, holdLine, holdMs, holdProgress, holdStep, idleHold, isPrimaryPress, keyEvent, nextDue, type HoldClock, type HoldEvent, type HoldMode, type HoldResult, type HoldSend, type HoldState } from '../src/lib/cockpit/hold.ts';

/** Run events from idle; returns every result. */
function run(mode: HoldMode, evs: HoldEvent[]): HoldResult[] {
  let s: HoldState = idleHold(mode);
  return evs.map((e) => {
    const r = holdStep(s, e);
    s = r.state;
    return r;
  });
}
const sent = (rs: HoldResult[]) => rs.map((r) => r.send).filter((x) => x !== null);
const notes = (rs: HoldResult[]) => rs.map((r) => r.note).filter((x) => x !== null);
const down = (now: number, by: 'pointer' | 'key' = 'pointer'): HoldEvent => ({ kind: 'down', by, now });
const up = (now: number, by: 'pointer' | 'key' = 'pointer'): HoldEvent => ({ kind: 'up', by, now });
const tick = (now: number): HoldEvent => ({ kind: 'tick', now });
/** The browser's own click that ends a pointer gesture (detail 1), and an assistive one (detail 0). */
const click = (now: number): HoldEvent => ({ kind: 'click', assistive: false, now });
const aclick = (now: number): HoldEvent => ({ kind: 'click', assistive: true, now });
const rect = { left: 100, top: 100, right: 200, bottom: 144 };

test('the numbers: 350 ms tap, 10 s hold, 1 s arm, 3 s armed, 600 ms off, 12 px slop', () => {
  assert.equal(TAP_MAX_MS, 350);
  assert.equal(MAX_HOLD_MS, 10_000);
  assert.equal(ARM_MS, 1000);
  assert.equal(ARMED_FOR_MS, 3000);
  assert.equal(OFF_HOLD_MS, 600);
  assert.equal(SLOP_PX, 12);
});

test('tap: release sends a tap, however long it was held', () => {
  assert.deepEqual(sent(run('tap', [down(0), up(80)])), [{ kind: 'tap' }]);
  assert.deepEqual(sent(run('tap', [down(0), tick(5000), up(20_000)])), [{ kind: 'tap' }]);
  // Nothing timed and no ring for a plain control.
  const r = run('tap', [down(0)]);
  assert.equal(nextDue(r[0]!.state), null);
  assert.equal(holdProgress(r[0]!.state, 500), 0);
  assert.equal(holdLine(r[0]!.state, 500), null);
});

test('holdable: a tap under 350 ms, else clamp(elapsed, 350, 10000), and it sends itself at 10 s', () => {
  assert.deepEqual(sent(run('holdable', [down(0), up(349)])), [{ kind: 'tap' }]);
  assert.deepEqual(sent(run('holdable', [down(0), up(350)])), [{ kind: 'hold', ms: 350 }]);
  assert.deepEqual(sent(run('holdable', [down(1000), up(3400)])), [{ kind: 'hold', ms: 2400 }]);
  assert.equal(holdMs(10), 350);
  assert.equal(holdMs(12_345), 10_000);
  assert.equal(holdMs(1234.6), 1235);
  // At 10 s the hold sends itself; the release after it sends nothing more.
  const r = run('holdable', [down(0), tick(TAP_MAX_MS), tick(MAX_HOLD_MS), up(MAX_HOLD_MS + 800)]);
  assert.deepEqual(sent(r), [{ kind: 'hold', ms: MAX_HOLD_MS }]);
  assert.equal(r[3]!.state.phase, 'idle');
  // Without a tick in between, a late release is still capped.
  assert.deepEqual(sent(run('holdable', [down(0), up(25_000)])), [{ kind: 'hold', ms: MAX_HOLD_MS }]);
  // The ring and "Holding" come after the tap window, the ring counts out of 10 s.
  const h = run('holdable', [down(0), tick(TAP_MAX_MS)]);
  assert.deepEqual(notes(h), ['holding']);
  assert.equal(nextDue(h[0]!.state), TAP_MAX_MS);
  assert.equal(nextDue(h[1]!.state), MAX_HOLD_MS);
  // The ring goes round every 2 s (a 1-3 s hold still fills it; its full track is drawn too).
  assert.equal(HOLD_LAP_MS, 2000);
  assert.equal(holdProgress(h[1]!.state, 900), 0.45);
  assert.equal(holdProgress(h[1]!.state, 5000), 0.5);
  assert.equal(holdLine(h[1]!.state, 2300), 'Hold 2.3 s');
});

test('arm: 1 s to arm, release while armed sends confirmed, early release says "Hold to arm", armed lapses after 3 s', () => {
  const early = run('arm', [down(0), up(999)]);
  assert.deepEqual(sent(early), []);
  assert.deepEqual(notes(early), ['holding', 'hold_to_arm']);
  const ok = run('arm', [down(0), tick(ARM_MS), up(1500)]);
  assert.deepEqual(sent(ok), [{ kind: 'confirmed' }]);
  assert.deepEqual(notes(ok), ['holding', 'armed']);
  assert.equal(ok[1]!.state.phase, 'armed');
  // Armed by the time of the release even when no tick ran.
  assert.deepEqual(sent(run('arm', [down(0), up(ARM_MS)])), [{ kind: 'confirmed' }]);
  // Lapses: 3 s armed, then nothing is sent, the release included.
  const lapsed = run('arm', [down(0), tick(ARM_MS), tick(ARM_MS + ARMED_FOR_MS), up(ARM_MS + ARMED_FOR_MS + 10)]);
  assert.deepEqual(sent(lapsed), []);
  assert.equal(lapsed[2]!.note, 'expired');
  assert.deepEqual(sent(run('arm', [down(0), up(ARM_MS + ARMED_FOR_MS)])), [], 'a release just at the lapse sends nothing');
  assert.deepEqual(sent(run('arm', [down(0), up(ARM_MS + ARMED_FOR_MS - 1)])), [{ kind: 'confirmed' }]);
  // Never a hold_ms: arming has no hold send at all, however long.
  assert.ok(!sent(run('arm', [down(0), up(20_000)])).some((s) => s.kind === 'hold'));
  // The timer, the ring (from the start, full while armed) and the line.
  const s0 = run('arm', [down(0)])[0]!.state;
  assert.equal(nextDue(s0), ARM_MS);
  assert.equal(holdProgress(s0, 500), 0.5);
  assert.equal(holdProgress(s0, 500, true), 0.5);
  assert.equal(holdProgress(s0, 400, true), 0.25, 'reduced motion: four steps');
  assert.equal(holdLine(s0, 400), 'Hold 0.6 s to arm');
  assert.equal(nextDue(ok[1]!.state), ARM_MS + ARMED_FOR_MS);
  assert.equal(holdProgress(ok[1]!.state, 2000), 1);
  assert.equal(holdLine(ok[1]!.state, 2000), 'Release to send');
});

test('tap on, hold off: a tap under 600 ms, the off action once held 600 ms', () => {
  assert.deepEqual(sent(run('tap_on_hold_off', [down(0), up(599)])), [{ kind: 'tap' }]);
  const off = run('tap_on_hold_off', [down(0), tick(TAP_MAX_MS), tick(OFF_HOLD_MS), up(2000)]);
  assert.deepEqual(sent(off), [{ kind: 'off' }]);
  assert.deepEqual(notes(off), ['holding', 'ready_off']);
  assert.deepEqual(sent(run('tap_on_hold_off', [down(0), up(OFF_HOLD_MS)])), [{ kind: 'off' }], 'no tick needed');
  assert.equal(holdLine(off[2]!.state, 700), 'Release to switch off');
  assert.equal(nextDue(off[2]!.state), null, 'nothing more to time once ready');
  // Sliding off after it was ready still sends nothing.
  assert.deepEqual(sent(run('tap_on_hold_off', [down(0), tick(OFF_HOLD_MS), { kind: 'move', x: 300, y: 120, rect, now: 700 }, up(800)])), []);
});

test('every cancel sends nothing, and the rest of the gesture does nothing', () => {
  const reasons = ['pointercancel', 'lostpointercapture', 'blur', 'hidden', 'escape', 'disabled'] as const;
  for (const mode of ['tap', 'holdable', 'arm', 'tap_on_hold_off'] as const) {
    for (const reason of reasons) {
      const r = run(mode, [down(0), tick(ARM_MS), { kind: 'cancel', reason, now: 1200 }, up(1300), click(1301)]);
      assert.deepEqual(sent(r), [], `${mode} ${reason}`);
      assert.equal(r[2]!.note, 'cancelled', `${mode} ${reason}`);
      assert.equal(r[2]!.state.phase, 'idle');
    }
    // Moved more than 12 px outside: cancelled; back inside does not bring it back.
    const moved = run(mode, [down(0), { kind: 'move', x: 150, y: 144 + SLOP_PX, rect, now: 50 }, { kind: 'move', x: 150, y: 144 + SLOP_PX + 1, rect, now: 60 }, { kind: 'move', x: 150, y: 120, rect, now: 70 }, up(80)]);
    assert.equal(moved[1]!.note, null, `${mode}: 12 px out is still inside`);
    assert.equal(moved[2]!.note, 'cancelled', mode);
    assert.deepEqual(sent(moved), [], mode);
  }
  // A cancel while idle says nothing.
  assert.equal(holdStep(idleHold('tap'), { kind: 'cancel', reason: 'blur', now: 0 }).note, null);
  assert.equal(beyondSlop(87, 120, rect), true);
  assert.equal(beyondSlop(88, 120, rect), false);
  assert.equal(beyondSlop(212, 156, rect), false);
});

test('keys: Space or Enter press and release, repeats swallowed, Escape cancels, a key up never ends a pointer press', () => {
  const k = (type: 'keydown' | 'keyup', key: string, repeat = false) => keyEvent({ type, key, repeat }, 5);
  assert.deepEqual(k('keydown', ' '), { event: { kind: 'down', by: 'key', now: 5 }, prevent: true });
  assert.deepEqual(k('keydown', 'Enter'), { event: { kind: 'down', by: 'key', now: 5 }, prevent: true });
  assert.deepEqual(k('keydown', 'Enter', true), { event: null, prevent: true }, 'a repeat presses nothing');
  assert.deepEqual(k('keyup', ' '), { event: { kind: 'up', by: 'key', now: 5 }, prevent: true });
  assert.deepEqual(k('keydown', 'Escape'), { event: { kind: 'cancel', reason: 'escape', now: 5 }, prevent: false });
  assert.deepEqual(k('keydown', 'Tab'), { event: null, prevent: false });
  // A keyboard arm: held 1 s, released.
  assert.deepEqual(sent(run('arm', [down(0, 'key'), down(500, 'key'), up(1200, 'key')])), [{ kind: 'confirmed' }], 'a second down while pressed changes nothing');
  // A key up does not release a pointer press, nor a pointer up a key press.
  assert.deepEqual(sent(run('tap', [down(0, 'pointer'), up(50, 'key')])), []);
  assert.deepEqual(sent(run('tap', [down(0, 'key'), up(50, 'pointer')])), []);
  // A key press ignores pointer moves.
  assert.deepEqual(sent(run('tap', [down(0, 'key'), { kind: 'move', x: 0, y: 0, rect, now: 10 }, up(50, 'key')])), [{ kind: 'tap' }]);
  assert.equal(isPrimaryPress({ button: 0 }), true);
  assert.equal(isPrimaryPress({ button: 2 }), false);
  assert.equal(isPrimaryPress({ button: 0, isPrimary: false }), false, 'a second finger');
});

test('an assistive click (no press before it) passes on; the click that ends a gesture does not', () => {
  assert.deepEqual(sent(run('arm', [aclick(0)])), [{ kind: 'click' }]);
  assert.deepEqual(sent(run('tap', [down(0), up(50), click(51)])), [{ kind: 'tap' }]);
  assert.deepEqual(sent(run('arm', [down(0), up(300), click(301)])), [], 'an early release is not a click');
  // A pointer's click is never sent on its own, however late it comes.
  assert.deepEqual(sent(run('tap', [down(0), up(50), click(50 + 5000)])), [{ kind: 'tap' }]);
  // Even a click with detail 0 right after a press is the press's own (a webview without detail).
  assert.deepEqual(sent(run('tap', [down(0), up(50), aclick(50 + OWED_MS - 1)])), [{ kind: 'tap' }]);
  assert.deepEqual(sent(run('tap', [down(0), up(50), aclick(50 + OWED_MS)])), [{ kind: 'tap' }, { kind: 'click' }], 'a press whose click never came');
  // Once that click came, the next assistive click is one again.
  assert.deepEqual(sent(run('tap', [down(0), up(50), click(51), aclick(9000)])), [{ kind: 'tap' }, { kind: 'click' }]);
  // A pointer click (detail > 0) with no press before it is never assistive.
  assert.deepEqual(sent(run('arm', [click(0)])), []);
});

test('a late release after a cancel, the armed lapse or the 10 s hold sends nothing more', () => {
  const reasons = ['pointercancel', 'lostpointercapture', 'blur', 'hidden', 'escape', 'disabled', 'changed'] as const;
  for (const mode of ['tap', 'holdable', 'arm', 'tap_on_hold_off'] as const) {
    for (const reason of reasons) {
      for (const c of [click, aclick]) {
        const r = run(mode, [down(0), { kind: 'cancel', reason, now: 100 }, up(1300), c(1301)]);
        assert.deepEqual(sent(r), [], `${mode} ${reason} ${c === click ? 'click' : 'detail 0'}`);
      }
    }
    // Slid off, held on 1.3 s more, released: the click still belongs to the gesture.
    const moved = run(mode, [down(0), { kind: 'move', x: 400, y: 120, rect, now: 50 }, up(1350), click(1351)]);
    assert.deepEqual(sent(moved), [], `${mode} slid off`);
  }
  // Armed, lapsed, released late.
  assert.deepEqual(sent(run('arm', [down(0), tick(ARM_MS), tick(ARM_MS + ARMED_FOR_MS), up(5200), click(5201)])), []);
  assert.deepEqual(sent(run('arm', [down(0), tick(ARM_MS), tick(ARM_MS + ARMED_FOR_MS), up(5200), aclick(5201)])), []);
  // The 10 s hold sent itself; the late release and its click send nothing more.
  assert.deepEqual(sent(run('holdable', [down(0), tick(TAP_MAX_MS), tick(MAX_HOLD_MS), up(11_200), click(11_201)])), [{ kind: 'hold', ms: MAX_HOLD_MS }]);
});

test('a press begun while the control was inert owes its click: released once free, nothing is sent', () => {
  for (const mode of ['tap', 'holdable', 'arm', 'tap_on_hold_off'] as const) {
    for (const by of ['pointer', 'key'] as const) {
      // A key's click never comes (its default is prevented), so only a pointer owes one.
      for (const c of by === 'pointer' ? [click, aclick] : [click]) {
        // `touch`: the press the control ignored (pending, stale, actions off); then it frees up.
        const r = run(mode, [{ kind: 'touch', by, now: 0 }, up(1500, by), c(1501)]);
        assert.deepEqual(sent(r), [], `${mode} ${by}`);
      }
    }
  }
  // A real assistive click after that one is passed on again.
  assert.deepEqual(sent(run('tap_on_hold_off', [{ kind: 'touch', by: 'pointer', now: 0 }, click(1501), aclick(3000)])), [{ kind: 'click' }]);
});

test('a press whose click never comes does not swallow the next one', () => {
  const off = (by: 'pointer' | 'key') => run('tap_on_hold_off', [down(0, by), tick(OFF_HOLD_MS), up(800, by)]).at(-1)!.state;
  // Held by a key: nothing is owed after its release.
  assert.deepEqual([off('key').owed, nextDue(off('key'))], [false, null]);
  // Held by a finger: the click that follows is that hold's, once; without one the debt ends by itself.
  assert.deepEqual([off('pointer').owed, nextDue(off('pointer'))], [true, 800 + OWED_MS]);
  assert.equal(holdStep(off('pointer'), click(810)).state.owed, false);
  assert.equal(holdStep(off('pointer'), tick(800 + OWED_MS)).state.owed, false);
  // A new press that is not the machine's own ends it at once.
  assert.equal(holdStep(off('pointer'), { kind: 'free', now: 900 }).state.owed, false);
  // Let go only after the press ended by itself: the time runs from the release, not from the end.
  const late = run('holdable', [down(0), tick(MAX_HOLD_MS), up(30_000)]).at(-1)!.state;
  assert.equal(nextDue(late), 30_000 + OWED_MS);
  assert.equal(run('tap', [down(0), { kind: 'cancel', reason: 'escape', now: 50 }, tick(9000)]).at(-1)!.state.owed, true, 'the finger is still down');
  assert.equal(run('tap', [down(0), { kind: 'cancel', reason: 'pointercancel', now: 50 }, tick(50 + OWED_MS)]).at(-1)!.state.owed, false, 'no release comes');
});

test('keys: an early release of a dangerous control opens the PC\'s dialog (a non-timed path)', () => {
  // A key has no brush-by risk: let go early and the dialog asks instead of "Hold to arm".
  assert.deepEqual(sent(run('arm', [down(0, 'key'), up(200, 'key')])), [{ kind: 'click' }]);
  // A pointer let go early still sends nothing.
  assert.deepEqual(sent(run('arm', [down(0), up(200)])), []);
});

test('the driver: an injectable clock, one timer, results only when something is sent or said', () => {
  let now = 0;
  const timers = new Map<number, { at: number; fn: () => void }>();
  let id = 0;
  const clock: HoldClock = {
    now: () => now,
    set: (fn, ms) => {
      timers.set(++id, { at: now + ms, fn });
      return id;
    },
    clear: (h) => void timers.delete(h as number),
  };
  const advance = (to: number) => {
    for (;;) {
      const next = [...timers.entries()].sort((a, b) => a[1].at - b[1].at)[0];
      if (!next || next[1].at > to) break;
      timers.delete(next[0]);
      now = next[1].at;
      next[1].fn();
    }
    now = to;
  };
  const out: HoldResult[] = [];
  const d = new HoldDriver('arm', (r) => out.push(r), clock);
  d.dispatch({ kind: 'down', by: 'pointer' });
  assert.equal(timers.size, 1, 'one timer');
  advance(ARM_MS);
  assert.equal(d.state.phase, 'armed');
  advance(ARM_MS + ARMED_FOR_MS);
  assert.equal(d.state.phase, 'idle');
  assert.deepEqual(out.map((r) => r.note), ['holding', 'armed', 'expired']);
  assert.equal(timers.size, 0, 'no timer left once idle');
  // The mode is read at the press; a change mid-press waits.
  d.setMode('holdable');
  d.dispatch({ kind: 'down', by: 'pointer' });
  d.setMode('tap');
  assert.equal(d.state.mode, 'holdable');
  advance(now + MAX_HOLD_MS);
  assert.deepEqual(out.at(-1)!.send, { kind: 'hold', ms: MAX_HOLD_MS }, 'auto-release at 10 s');
  d.setMode('tap');
  assert.equal(d.state.mode, 'tap');
  // Disposed mid-press: cancelled, no timer left.
  d.setMode('arm');
  d.dispatch({ kind: 'down', by: 'pointer' });
  d.dispose();
  assert.equal(out.at(-1)!.note, 'cancelled');
  assert.equal(timers.size, 0);
});

// ---- The gate: one physical press counted once, whatever the engine sends --------------------

/** Feed raw inputs through the gate into the machine (mode `mode`); returns what was sent. */
function physical(mode: HoldMode, evs: (GateInput | { kind: 'click'; detail: number; now: number })[]): { sent: HoldSend[]; passes: GatePass[] } {
  let g: GateState = idleGate();
  let s: HoldState = idleHold(mode);
  const out: HoldSend[] = [];
  const passes: GatePass[] = [];
  for (const e of evs) {
    let ev: HoldEvent | null = null;
    if (e.kind === 'click') ev = { kind: 'click', assistive: e.detail === 0, now: e.now };
    else {
      const r = gateStep(g, e);
      g = r.state;
      passes.push(r.pass);
      if (r.pass === 'down') ev = { kind: 'down', by: 'pointer', now: e.now };
      else if (r.pass === 'up') ev = { kind: 'up', by: 'pointer', now: e.now };
      else if (r.pass === 'cancel') ev = { kind: 'cancel', reason: 'pointercancel', now: e.now };
    }
    if (!ev) continue;
    const r = holdStep(s, ev);
    s = r.state;
    if (r.send) out.push(r.send);
  }
  return { sent: out, passes };
}
const pd = (now: number, pointerType = 'mouse'): GateInput => ({ kind: 'pointerdown', pointerType, now });
const pu = (now: number, pointerType = 'mouse'): GateInput => ({ kind: 'pointerup', pointerType, now });
const ts = (now: number, id = 7, only = true): GateInput => ({ kind: 'touchstart', id, only, now });
const te = (now: number, id = 7): GateInput => ({ kind: 'touchend', ids: [id], now });
const tc = (now: number, id = 7): GateInput => ({ kind: 'touchcancel', ids: [id], now });
const clk = (now: number, detail = 1) => ({ kind: 'click' as const, detail, now });

test('gate: a mouse click (pointerdown, pointerup, click) sends one tap', () => {
  assert.deepEqual(physical('tap', [pd(0), pu(90), clk(92)]).sent, [{ kind: 'tap' }]);
});

test('gate: touch events alone, then the compatibility mouse events and click at the release, send once', () => {
  // WebKitGTK: touchstart, touchend, then pointerdown/pointerup "mouse" and a click.
  assert.deepEqual(physical('tap', [ts(0), te(120), pd(125), pu(126), clk(127)]).sent, [{ kind: 'tap' }]);
  // Held 1.2 s to arm, released: one confirmed send, the compatibility copy sends nothing more.
  assert.deepEqual(physical('arm', [ts(0), te(1200), pd(1210), pu(1211), clk(1212)]).sent, [{ kind: 'confirmed' }]);
  // Let go early: nothing, and its compatibility copy does not press either.
  assert.deepEqual(physical('arm', [ts(0), te(300), pd(305), pu(306), clk(307)]).sent, []);
  // A hold for off by touch alone.
  assert.deepEqual(physical('tap_on_hold_off', [ts(0), te(800), pd(805), pu(806), clk(807)]).sent, [{ kind: 'off' }]);
});

test('gate: pointer events with pointerType touch and touch events both delivered send once', () => {
  // Pointer first (Chromium, WebKit with touch pointer events): the touch events are ignored.
  const r = physical('tap', [pd(0, 'touch'), ts(1), pu(100, 'touch'), te(101), clk(102)]);
  assert.deepEqual(r.sent, [{ kind: 'tap' }]);
  assert.deepEqual(r.passes, ['down', null, 'up', null]);
  // Touch first: the pointer copy is ignored.
  assert.deepEqual(physical('tap', [ts(0), pd(1, 'touch'), te(100), pu(101, 'touch'), clk(102)]).sent, [{ kind: 'tap' }]);
  // Held to arm with both: one confirmed.
  assert.deepEqual(physical('arm', [pd(0, 'touch'), ts(1), pu(1300, 'touch'), te(1301), clk(1302)]).sent, [{ kind: 'confirmed' }]);
  // A late touchstart copy after the pointer press ended is ignored too.
  assert.deepEqual(physical('tap', [pd(0, 'touch'), pu(100, 'touch'), ts(110), te(120), clk(130)]).sent, [{ kind: 'tap' }]);
});

test('gate: a cancelled touch sends nothing, and a dangerous action never sends without arming', () => {
  assert.deepEqual(physical('tap', [ts(0), tc(400)]).sent, []);
  assert.deepEqual(physical('arm', [ts(0), tc(1500)]).sent, []);
  // A compatibility click after a cancel only pays the owed click.
  assert.deepEqual(physical('arm', [ts(0), tc(1500), clk(1501)]).sent, []);
  // Never a confirmed send from a short press of either input.
  for (const evs of [[pd(0), pu(999), clk(1000)], [ts(0), te(999), clk(1000)], [pd(0, 'touch'), ts(1), pu(999, 'touch'), te(999), clk(1000)]]) assert.deepEqual(physical('arm', evs as GateInput[]).sent, []);
});

test('gate: a lost capture followed by its release in the same turn does not cancel; alone it does', () => {
  // WebKit may send lostpointercapture before pointerup: the release still resolves the press, once.
  assert.deepEqual(physical('tap', [pd(0), { kind: 'lost', now: 80 }, pu(80), { kind: 'settle', now: 81 }, clk(82)]).sent, [{ kind: 'tap' }]);
  assert.deepEqual(physical('arm', [pd(0), { kind: 'lost', now: 1200 }, pu(1200), { kind: 'settle', now: 1201 }, clk(1202)]).sent, [{ kind: 'confirmed' }]);
  // A capture lost with no release (a scroll took the pointer): cancelled at the settle; the late release sends nothing.
  const r = physical('tap', [pd(0), { kind: 'lost', now: 80 }, { kind: 'settle', now: 81 }, pu(900), clk(901)]);
  assert.deepEqual(r.sent, []);
  assert.deepEqual(r.passes, ['down', null, 'cancel', null]);
});

test('gate: a second finger, a stale press, the compatibility window', () => {
  // A second finger while the first presses: ignored; the first finger's release sends.
  assert.deepEqual(physical('tap', [ts(0, 1), ts(50, 2, false), te(60, 2), te(100, 1)]).sent, [{ kind: 'tap' }]);
  // A real mouse press after the compatibility window works again.
  assert.deepEqual(physical('tap', [ts(0), te(100), pd(100 + COMPAT_MS + 1), pu(100 + COMPAT_MS + 60), clk(100 + COMPAT_MS + 61)]).sent, [{ kind: 'tap' }, { kind: 'tap' }]);
  // A touch whose end never came: a new lone touch begins anew; a mouse press after GATE_STALE_MS does too.
  assert.deepEqual(gateStep({ ...idleGate(), owner: 'touch', touchId: 3, at: 0 }, ts(500, 4, true)).pass, 'down');
  assert.equal(gateStep({ ...idleGate(), owner: 'touch', touchId: 3, at: 0 }, pd(500)).pass, null);
  assert.equal(gateStep({ ...idleGate(), owner: 'touch', touchId: 3, at: 0 }, pd(GATE_STALE_MS + 1)).pass, 'down');
  // Moves pass only for the owner.
  assert.equal(gateStep({ ...idleGate(), owner: 'touch', touchId: 3, at: 0 }, { kind: 'touchmove', ids: [3], now: 5 }).pass, 'move');
  assert.equal(gateStep({ ...idleGate(), owner: 'touch', touchId: 3, at: 0 }, { kind: 'pointermove', pointerType: 'touch', now: 5 }).pass, null);
});

test('a lone touch over a press whose end was lost restarts it: the new press has its own clock', () => {
  // Arm mode: touch 1 never ends, the machine arms; touch 2 (80 ms) must not send the confirmed action.
  const tick1 = { kind: 'tick' as const, now: 1000 };
  let g: GateState = idleGate();
  let s: HoldState = idleHold('arm');
  const out: (HoldSend | null)[] = [];
  const feed = (ev: HoldEvent) => {
    const r = holdStep(s, ev);
    s = r.state;
    out.push(r.send);
  };
  for (const [e, now] of [[ts(0, 1), 0], [ts(2000, 2, true), 2000], [te(2080, 2), 2080]] as const) {
    const r = gateStep(g, e);
    g = r.state;
    if (r.pass === 'down') feed({ kind: 'down', by: 'pointer', now });
    if (r.pass === 'up') feed({ kind: 'up', by: 'pointer', now });
    if (now === 0) feed(tick1);
  }
  assert.deepEqual(out.filter(Boolean), [], 'an 80 ms touch never sends a dangerous action');
  // Tap on, hold off: a stuck `ready` press, then a brief touch: a tap (on), never the off action.
  const r = physical('tap_on_hold_off', [ts(0, 1), ts(2000, 2, true), te(2080, 2)]);
  assert.deepEqual(r.sent, [{ kind: 'tap' }]);
  // The restart says the old press was cancelled; a key down over a pointer press is still ignored.
  const a = run('arm', [down(0), tick(1000), down(2000)]);
  assert.equal(a[2]!.state.at, 2000);
  assert.equal(a[2]!.state.phase, 'down');
  const k = run('arm', [down(0), down(500, 'key')]);
  assert.equal(k[1]!.state.by, 'pointer');
  assert.equal(k[1]!.state.at, 0);
});

test('touch events alone: a tap whose finger travelled (a pan or a page swipe) sends nothing, even inside the control', () => {
  // A 119 px cell, the finger 72 px left inside its rect while the strip scrolls: cancelled.
  const wide = { left: 0, top: 0, right: 119, bottom: 44 };
  const moves: HoldEvent[] = [];
  for (let i = 1; i <= 8; i++) moves.push({ kind: 'move', x: 110 - i * 9, y: 20, rect: wide, travel: i * 9, now: i * 10 });
  const rs = run('tap', [down(0), ...moves, up(100)]);
  assert.deepEqual(sent(rs), []);
  assert.ok(notes(rs).includes('cancelled'));
  // A small wobble (within 12 px of the start) still taps.
  assert.deepEqual(sent(run('tap', [down(0), { kind: 'move', x: 105, y: 22, rect: wide, travel: 6, now: 30 }, up(90)])), [{ kind: 'tap' }]);
  // A hold mode keeps its slop rule (its touch-action is none: no pan takes it).
  assert.deepEqual(sent(run('arm', [down(0), { kind: 'move', x: 60, y: 20, rect: wide, travel: 50, now: 30 }, tick(1000), up(1200)])), [{ kind: 'confirmed' }]);
  // A scroll while the tap is down cancels it.
  assert.deepEqual(sent(run('tap', [down(0), { kind: 'cancel', reason: 'scrolled', now: 40 }, up(90)])), []);
});
