// Signal values for drawing (lib/designer/values.ts) and the refcounted poller
// (lib/designer/poller.ts): the wire encoding read back, the rule adapter elementsFor reads,
// tones, formats, staleness, and the poller's hold / hidden / release rules.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { GLIDE_HOLD_MS, Glide, HIT_FROM, HIT_HOLD_MS, Hit, RISE_HOLD_MS, Rise, Scroll, Swap, Turn, unwrap } from '../src/lib/designer/glide.ts';
import { MISSING_WORD, decodeWire, formatNumber, isStale, levelOf, readSignal, readingText, ruleValue, sameWire, toRuleValues, toneFor, type Reading } from '../src/lib/designer/values.ts';
import { Poller } from '../src/lib/designer/poller.ts';
import { elementsFor, parsePanel } from '../src/lib/designer/panel.ts';
import { signalDef } from '../src/lib/designer/signals.ts';
import type { TelemetrySignals } from '../src/lib/contract/telemetry.ts';

const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));
const SAMPLE: TelemetrySignals = samples.telemetry_signals;

test('the Rust sample decodes: every special value stays distinct', () => {
  assert.deepEqual(readSignal(SAMPLE, 'control.gear'), { t: 'state', key: 'DOWN', on: true, pending: false, caution: true });
  assert.deepEqual(readSignal(SAMPLE, 'control.lights'), { t: 'no_ship' });
  assert.deepEqual(readSignal(SAMPLE, 'control.vtol'), { t: 'na' });
  assert.deepEqual(readSignal(SAMPLE, 'control.door_locks'), { t: 'no_data' });
  assert.deepEqual(readSignal(SAMPLE, 'ship.shield.faces'), { t: 'ratios', v: [0.82, 0.5] });
  assert.deepEqual(readSignal(SAMPLE, 'alert.qt_arrived'), { t: 'pulse', count: 1 });
  assert.deepEqual(readSignal(SAMPLE, 'alert.hull_half'), { t: 'alert', active: false, value: null });
  assert.deepEqual(readSignal(SAMPLE, 'ship.nope'), { t: 'unknown_signal' });
  assert.deepEqual(readSignal(SAMPLE, 'identity.balance'), { t: 'identity' });
  assert.deepEqual(readSignal(null, 'ship.speed'), { t: 'no_data' });
  const words = new Set(Object.values(MISSING_WORD));
  for (const w of ['NO DATA', 'NO SHIP', 'N/A']) assert.ok(words.has(w));
});

test('the wallet balance never reaches a panel (canary)', () => {
  assert.ok(!JSON.stringify(SAMPLE).includes('987654321'), 'not in the Rust sample');
  const forged: TelemetrySignals = { ...SAMPLE, values: { ...SAMPLE.values, 'identity.balance': 987654321, 'identity.handle': 'Synthetic_Pilot' } };
  const rv = toRuleValues(forged);
  assert.ok(!('identity.balance' in rv) && !('identity.handle' in rv));
  assert.deepEqual(readSignal(forged, 'identity.balance'), { t: 'identity' });
  const p = parsePanel({ format: 'starorg-codex-panel', version: 1, name: 'x', size: { default: [6, 4] }, elements: [{ kind: 'readout', at: [0, 0, 24, 24], signal: 'identity.balance' }] }, { source: 'stored' });
  assert.ok(p.ok);
  if (!p.ok) return;
  const els = elementsFor(p.panel, rv);
  assert.equal(els.length, 1);
  const r = readSignal(forged, (els[0] as { signal: string }).signal);
  assert.equal(readingText(r, undefined), 'Not shown here');
});

test('toRuleValues gives the scalars rules compare; missing values are absent', () => {
  const rv = toRuleValues(SAMPLE);
  assert.equal(rv['control.gear'], 'DOWN');
  assert.equal(rv['ship.speed'], 212);
  assert.equal(rv['game.in_ship'], true);
  assert.equal(rv['alert.hull_half'], false);
  assert.equal(rv['alert.qt_arrived'], 1);
  for (const id of ['control.lights', 'control.vtol', 'control.door_locks', 'ship.shield.faces']) assert.ok(!(id in rv), id);
  assert.equal(Object.getPrototypeOf(rv), null);
  // elementsFor reads it: a stack on the gear.
  const p = parsePanel({ format: 'starorg-codex-panel', version: 1, name: 's', size: { default: [6, 4] }, elements: [{ kind: 'stack', at: [0, 0, 24, 24], cases: [{ when: { signal: 'control.gear', is: 'DOWN' }, elements: [{ kind: 'text', at: [0, 0, 24, 24], text: 'Gear down' }] }], else: [{ kind: 'text', at: [0, 0, 24, 24], text: 'Up' }] }] }, { source: 'stored' });
  assert.ok(p.ok);
  if (p.ok) assert.deepEqual(elementsFor(p.panel, rv).map((e) => (e as { text: string }).text), ['Gear down']);
  assert.deepEqual(Object.keys(toRuleValues(null)), []);
});

test('hostile wire values never throw and read as bad or N/A', () => {
  for (const w of [{}, { special: 'x' }, { key: 5 }, [1, 'x'], NaN, Infinity] as unknown[]) {
    const r = decodeWire(w as never);
    assert.ok(['bad', 'na'].includes(r.t), JSON.stringify(w));
  }
  assert.deepEqual(Object.keys(toRuleValues({ version: 1, seq: 1, at_ms: 0, values: JSON.parse('{"__proto__": 1, "constructor": "x"}') })), []);
});

test('tones: element rules first, else the signal default; never colour alone', () => {
  const hull = signalDef('ship.hull');
  const t = [{ below: 0.3, tone: 'danger' as const }, { below: 0.5, tone: 'warn' as const }];
  assert.equal(toneFor({ t: 'number', v: 0.2 }, t, hull), 'danger');
  assert.equal(toneFor({ t: 'number', v: 0.4 }, t, hull), 'warn');
  assert.equal(toneFor({ t: 'number', v: 0.9 }, t, hull), null);
  assert.equal(toneFor({ t: 'no_data' }, t, hull), null);
  assert.equal(toneFor({ t: 'state', key: 'major', on: null, pending: false, caution: false }, undefined, signalDef('ship.lamp.pwr')), 'danger');
  assert.equal(toneFor({ t: 'state', key: 'DOWN', on: true, pending: false, caution: true }, undefined, signalDef('control.gear')), 'warn');
  assert.equal(toneFor({ t: 'alert', active: true, value: null }, undefined, signalDef('alert.hull_critical')), 'danger');
});

test('formats and levels', () => {
  const d = (id: string) => signalDef(id);
  assert.equal(formatNumber(0.82, d('ship.hull'), undefined), '82%');
  assert.equal(formatNumber(7, d('ship.heading'), undefined), '007°');
  assert.equal(formatNumber(12345, d('ship.altitude'), 'distance'), '12.3 km');
  assert.equal(formatNumber(1_250_000, d('ship.altitude'), 'distance'), '1,250 km', 'an orbit stays in km');
  assert.equal(formatNumber(24_000_000, d('ship.quantum.distance'), 'distance'), '24.0 Mm');
  assert.equal(formatNumber(12_600_000_000, d('ship.quantum.distance'), 'distance'), '12.6 Gm');
  assert.equal(formatNumber(95, d('ship.quantum.eta'), 'duration'), '1:35');
  assert.equal(formatNumber(10_000 + 65_000, d('mission.tracked.ends_at'), 'duration', 10_000), '1:05');
  assert.equal(formatNumber(-1500, undefined, 'credits_delta'), '−1,500');
  assert.equal(levelOf({ t: 'number', v: 0.5 }, d('ship.hull')), 0.5);
  assert.equal(levelOf({ t: 'number', v: 300 }, d('ship.speed')), null, 'no range');
  const lamp: Reading = { t: 'state', key: 'DOWN', on: true, pending: false, caution: true };
  assert.equal(readingText(lamp, d('control.gear'), { map: { DOWN: 'Gear down' } }), 'Gear down');
  assert.equal(readingText({ t: 'no_ship' }, d('ship.speed')), 'NO SHIP');
});

test('stale: an old good read, or the link says so', () => {
  assert.equal(isStale(SAMPLE, null, 10), false);
  assert.equal(isStale(SAMPLE, 1000, 2500), false);
  assert.equal(isStale(SAMPLE, 1000, 3500), true);
  const st: TelemetrySignals = { ...SAMPLE, values: { ...SAMPLE.values, 'game.link': { key: 'stale', on: null, pending: false, caution: false } } };
  assert.equal(isStale(st, 1000, 1100), true);
});

function fakeDeps(read: () => Promise<number>) {
  const timers = new Map<number, { fn: () => void; ms: number }>();
  let id = 0;
  let hidden = false;
  const vis = new Set<() => void>();
  return {
    timers,
    setHidden(h: boolean) {
      hidden = h;
      for (const f of vis) f();
    },
    visCount: () => vis.size,
    deps: {
      read,
      everyMs: 200,
      setTimer: (fn: () => void, ms: number) => (timers.set(++id, { fn, ms }), id),
      clearTimer: (t: unknown) => void timers.delete(t as number),
      hidden: () => hidden,
      onVisible: (fn: () => void) => (vis.add(fn), () => vis.delete(fn)),
    },
    async fire() {
      const all = [...timers.entries()];
      timers.clear();
      for (const [, t] of all) t.fn();
      await new Promise((r) => setImmediate(r));
    },
  };
}

test('poller: reads only while held, at 5 Hz, one release per holder', async () => {
  let n = 0;
  const got: number[] = [];
  const f = fakeDeps(async () => ++n);
  const p = new Poller(f.deps, (v) => got.push(v), () => {});
  assert.equal(f.timers.size, 0, 'nothing before a holder');
  const a = p.hold();
  const b = p.hold();
  assert.equal(f.timers.size, 1, 'one timer for two holders');
  await f.fire();
  assert.deepEqual(got, [1]);
  assert.equal([...f.timers.values()][0]!.ms, 200);
  a();
  a();
  assert.equal(p.holders, 1, 'a second release does nothing');
  await f.fire();
  assert.deepEqual(got, [1, 2]);
  b();
  assert.equal(f.timers.size, 0, 'stopped with the last holder');
  assert.equal(f.visCount(), 0);
  await f.fire();
  assert.equal(p.reads, 2);
});

test('poller: hidden pauses, visible reads at once; errors are reported and it goes on', async () => {
  let fail = true;
  const errs: unknown[] = [];
  const got: number[] = [];
  const f = fakeDeps(async () => {
    if (fail) throw new Error('x');
    return 7;
  });
  const p = new Poller(f.deps, (v) => got.push(v), (e) => errs.push(e));
  const r = p.hold();
  await f.fire();
  assert.equal(errs.length, 1);
  assert.equal(f.timers.size, 1, 'goes on after a failure');
  f.setHidden(true);
  await f.fire();
  assert.equal(p.reads, 1, 'no read while hidden');
  assert.equal(f.timers.size, 0, 'no timer while hidden');
  fail = false;
  f.setHidden(false);
  assert.equal(f.timers.size, 1);
  assert.equal([...f.timers.values()][0]!.ms, 0, 'at once when shown');
  await f.fire();
  assert.deepEqual(got, [7]);
  r();
});

test('poller: a read that never answers times out, reports, and polling goes on', async () => {
  const { PollTimeout } = await import('../src/lib/designer/poller.ts');
  let calls = 0;
  const errs: unknown[] = [];
  const got: number[] = [];
  const f = fakeDeps(() => (++calls === 1 ? new Promise<number>(() => {}) : Promise.resolve(5)));
  const p = new Poller({ ...f.deps, timeoutMs: 1000 }, (v) => got.push(v), (e) => errs.push(e));
  const r = p.hold();
  await f.fire(); // the first read starts and hangs; its timeout timer is set
  assert.deepEqual([...f.timers.values()].map((t) => t.ms), [1000]);
  await f.fire(); // the timeout fires
  assert.ok(errs[0] instanceof PollTimeout);
  assert.deepEqual([...f.timers.values()].map((t) => t.ms), [200], 'the next read is scheduled');
  await f.fire();
  assert.deepEqual(got, [5]);
  r();
});

test('a level slides only when its change is seen', () => {
  const g = new Glide();
  assert.equal(g.of(0, 0.5, 0), undefined, 'the first one is just drawn');
  assert.equal(g.of(0, 0.504, 200), undefined);
  assert.equal(g.of(0, 0.4, 400), true);
  assert.equal(g.of(0, 0.402, 460), true, 'a hair in the middle of a slide keeps it sliding: taking the transition away would snap it');
  assert.equal(g.of(0, 0.403, 400 + GLIDE_HOLD_MS), undefined, 'once the slide is over a hair is set');
  assert.equal(g.of(1, 0.9, 700), undefined, 'another part has its own past');
  assert.equal(g.of(0, null, 800), undefined);
  assert.equal(g.of(0, 0.9, 820), undefined, 'back from no data: nothing to slide from');
});

test('a heading turns the short way round, and only a seen turn slides', () => {
  assert.equal(unwrap(359, 1), 361);
  assert.equal(unwrap(1, 359), -1);
  assert.equal(unwrap(720, 10), 730);
  const t = new Turn();
  assert.deepEqual(t.of(350, 0), { deg: 350, glide: undefined }, 'the first one is just drawn');
  assert.deepEqual(t.of(10, 200), { deg: 370, glide: true }, 'through north: 20 degrees on, not 340 back');
  assert.deepEqual(t.of(10.1, 260), { deg: 370.1, glide: true }, 'a fraction in the middle of a turn keeps it turning');
  assert.deepEqual(t.of(10.2, 200 + GLIDE_HOLD_MS), { deg: 370.2, glide: undefined }, 'a fraction of a degree is set');
  assert.equal(t.of(null, 600), null);
  assert.deepEqual(t.of(90, 700), { deg: 90, glide: undefined }, 'back from no data: nothing to turn from');
});

test("a tape's scale slides under its mark, and is drawn anew after a jump", () => {
  const s = new Scroll();
  assert.deepEqual(s.of(1000, 200, undefined, 0), { anchor: 1000, at: 1000, shift: 0, glide: undefined });
  assert.deepEqual(s.of(1050, 200, undefined, 200), { anchor: 1000, at: 1050, shift: 0.25, glide: true }, 'the ticks stay, the strip moves');
  assert.deepEqual(s.of(1051, 200, undefined, 200 + GLIDE_HOLD_MS), { anchor: 1000, at: 1051, shift: 0.255, glide: undefined }, 'a hair: set, not slid');
  assert.deepEqual(s.of(1140, 200, undefined, 800), { anchor: 1000, at: 1140, shift: 0.7, glide: true });
  assert.deepEqual(s.of(1230, 200, undefined, 900), { anchor: 1230, at: 1230, shift: 0, glide: undefined }, 'a span from the anchor: drawn anew round it');
  assert.deepEqual(s.of(5000, 200, undefined, 1000), { anchor: 5000, at: 5000, shift: 0, glide: undefined }, 'a jump is not slid');
  const deg = new Scroll();
  deg.of(355, 90, 360);
  assert.deepEqual(deg.of(5, 90, 360), { anchor: 355, at: 365, shift: 10 / 90, glide: true }, 'through north the short way');
  assert.equal(deg.of(null, 90, 360), null);
});

test('a shield face is marked when it loses a seen share at once, not for how it opens, rises or returns', () => {
  const h = new Hit();
  let t = 0;
  const at = (v: number | null, dt = 1000) => h.of('front', v, (t += dt));
  assert.equal(at(0.4), 0, 'the first level is only noted');
  assert.equal(at(0.4 - HIT_FROM / 2), 0, 'a hair is no hit');
  assert.equal(at(0.2), 1, 'a hit');
  assert.equal(at(0.1, HIT_HOLD_MS - 1), 1, 'under fire: not marked again while the mark is fresh');
  assert.equal(at(0.02, HIT_HOLD_MS), 2);
  assert.equal(at(0.9), 2, 'recharging is not marked');
  assert.equal(at(null), 2, 'no reading');
  assert.equal(at(0.1), 2, 'back from no reading, lower: nothing to compare with');
  assert.equal(h.of('rear', 0.5, t), 0, 'each face counts for itself');
});

test('a lamp is marked once each time it turns worse, never for how it opens', () => {
  const r = new Rise();
  let t = 0;
  const at = (tone: string | null, dt = 10_000) => r.of(tone, (t += dt));
  assert.equal(at('danger'), 0, 'a page that opens on a warning does not flash');
  assert.equal(at('ok'), 0);
  assert.equal(at('warn'), 1);
  assert.equal(at('warn'), 1, 'still caution: no second mark');
  assert.equal(at('danger'), 2, 'caution to warning');
  assert.equal(at('warn'), 2, 'better is not marked');
  assert.equal(at(null), 2, 'no reading');
  assert.equal(at('warn'), 2, 'back from no reading to the same tone: no rise');
  assert.equal(at('danger'), 3);
});

test('a lamp hovering on a limit is washed once, not on every crossing', () => {
  const r = new Rise();
  let t = 0;
  const at = (tone: string | null, dt: number) => r.of(tone, (t += dt));
  assert.equal(at('ok', 0), 0);
  assert.equal(at('warn', 200), 1);
  for (let i = 0; i < 20; i++) {
    at('ok', 200);
    assert.equal(at('warn', 200), 1, 'a jitter across the limit at 5 Hz');
  }
  // Long at caution, a moment ok, caution again: it was that bad a moment ago.
  assert.equal(at('ok', 30_000), 1);
  assert.equal(at('warn', 500), 1);
  assert.equal(at('ok', 200), 1);
  assert.equal(at('warn', RISE_HOLD_MS + 1), 2, 'calm for longer than the hold: marked again');
  assert.equal(at('danger', 200), 3, 'worse than it has been: marked at once');
});

test('a message that changes fades over the one before, never when it is first drawn', () => {
  const s = new Swap<string>();
  assert.deepEqual(s.of('All quiet', 'a'), { n: 0, was: null }, 'a page opens without a fade');
  assert.deepEqual(s.of('All quiet', 'a2'), { n: 0, was: null }, 'the same words: nothing changes');
  assert.deepEqual(s.of('SHIELDS DOWN', 'b'), { n: 1, was: 'a2' });
  const again = s.of('SHIELDS DOWN', 'b');
  assert.equal(again.n, 1, 'redrawn with the same words: the fade is not started again');
  assert.deepEqual(s.of('All quiet', 'c'), { n: 2, was: 'b' });
});

test('the same value again is the same: plain ones and the little objects by content', () => {
  assert.ok(sameWire(1, 1) && sameWire(null, null) && sameWire([0.5, 1], [0.5, 1]));
  assert.ok(sameWire({ key: 'NAV', on: true } as never, { key: 'NAV', on: true } as never));
  assert.ok(!sameWire({ key: 'NAV', on: true } as never, { key: 'NAV', on: false } as never));
  assert.ok(!sameWire(null, 0) && !sameWire(undefined, null) && !sameWire([0.5], [0.6]) && !sameWire(1, '1'));
  assert.deepEqual([ruleValue(3), ruleValue({ key: 'DOWN' } as never), ruleValue(null), ruleValue([1])], [3, 'DOWN', undefined, undefined]);
});
