// The jump view (lib/designer/jumpView.ts): the phase from the drive's signals, the words and the
// sentence, the portal per look, the shapes, the tunnel and the engage.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import type { SignalWire } from '../src/lib/contract/telemetry.ts';
import { ARRIVE_S, DESTINATIONS, ENGAGE_MS, JUMP_SIGNALS, JUMP_STYLES, JumpClock, JumpSpeed, PORTALS, destinationOf, engageFrame, follow, hotRun, hotShare, jumpNote, jumpSpeedText, jumpWords, moves, pathOf, phaseOf, pointAt, portalOf, shares, spokenDuration, spokenJump, streaksOf, tunnelRings, type JumpPhase } from '../src/lib/designer/jumpView.ts';
import { BEFORE_JUMP, CALIBRATED, SPOOLED } from '../src/lib/designer/builtins/_panels.ts';
import { LOOK_FILES as BUILTIN_LOOK_LIST } from '../src/lib/designer/builtins/looks.gen.ts';
import { LOOK_MAKER_IDS } from '../src/lib/designer/makers.ts';
import { BUILTIN_PANELS } from '../src/lib/designer/builtins/index.ts';
import { BUILTIN_DESIGNS } from '../src/lib/designer/builtins/designs.ts';
import { evalRule } from '../src/lib/designer/rules.ts';
import { toRuleValues } from '../src/lib/designer/values.ts';
import { parsePanel, signalsOf } from '../src/lib/designer/panel.ts';
import { signalDef } from '../src/lib/designer/signals.ts';

const state = (key: string): SignalWire => ({ key, on: null, pending: false, caution: false });
const sig = (v: Record<string, SignalWire>) => ({ contract_version: 1, ts: 0, values: v }) as never;
const drive = (key: string, more: Record<string, SignalWire> = {}) => sig({ 'ship.quantum.state': state(key), ...more });

test('the phase follows the drive: off, idle, spooling, calibrating, ready, in quantum, arriving, cooldown', () => {
  assert.deepEqual(phaseOf(null), { t: 'missing', r: { t: 'no_data' } });
  assert.equal(phaseOf(drive('off')).t, 'off');
  assert.equal(phaseOf(drive('idle', { 'ship.quantum.spool': 0, 'ship.quantum.calibration': 0 })).t, 'idle');
  assert.deepEqual(phaseOf(drive('idle', { 'ship.quantum.spool': 0.4, 'ship.quantum.calibration': 0 })), { t: 'spooling', spool: 0.4 });
  // A calibration reading left over while the drive rests and has not begun to spool is not "Calibrating".
  assert.equal(phaseOf(drive('idle', { 'ship.quantum.spool': 0, 'ship.quantum.calibration': 0.86 })).t, 'idle');
  assert.equal(phaseOf(drive('aligning', { 'ship.quantum.spool': 0, 'ship.quantum.calibration': 0.86 })).t, 'calibrating');
  // Some builds keep the drive idle through it, others say aligning: both count.
  assert.deepEqual(phaseOf(drive('aligning', { 'ship.quantum.spool': 1, 'ship.quantum.calibration': 0.6 })), { t: 'calibrating', spool: 1, cal: 0.6 });
  assert.equal(phaseOf(drive('idle', { 'ship.quantum.spool': 0.99, 'ship.quantum.calibration': 0.99 })).t, 'ready');
  const go = phaseOf(drive('traveling', { 'ship.quantum.eta': 72, 'ship.quantum.distance': 2.4e9, 'ship.quantum.progress': 0.3 }));
  assert.deepEqual(go, { t: 'traveling', eta: 72, distance: 2.4e9, progress: 0.3, near: 0 });
  const near = phaseOf(drive('traveling', { 'ship.quantum.eta': ARRIVE_S / 4 }));
  assert.ok(near.t === 'traveling' && near.near === 0.75 && near.distance === null && near.progress === null);
  // No time from the game: the last 5 % of the progress instead.
  const p = phaseOf(drive('traveling', { 'ship.quantum.progress': 0.975 }));
  assert.ok(p.t === 'traveling' && p.near === 0.5);
  assert.equal(phaseOf(drive('cooldown')).t, 'cooldown');
  // A state this build does not know is no picture.
  assert.equal(phaseOf(drive('warp')).t, 'missing');
  // Na figures count as none, not as zero.
  const na = phaseOf(drive('traveling', { 'ship.quantum.eta': { special: 'na' } as SignalWire }));
  assert.ok(na.t === 'traveling' && na.eta === null && na.near === 0);
});

test('ready means the same as the panels\' rules: before the jump, spooled and calibrated', () => {
  for (const [spool, cal] of [[0.99, 0.99], [0.98, 0.99], [0.99, 0.5], [1, 1], [0, 0]] as const) {
    for (const key of ['idle', 'aligning', 'traveling']) {
      const v = drive(key, { 'ship.quantum.spool': spool, 'ship.quantum.calibration': cal });
      const rule = evalRule({ all: [BEFORE_JUMP, SPOOLED, CALIBRATED] }, toRuleValues(v));
      assert.equal(phaseOf(v).t === 'ready', rule === true, `${key} ${spool} ${cal}`);
    }
  }
});

test('words and a sentence for each phase', () => {
  const said = (p: JumpPhase) => spokenJump(p);
  assert.equal(said({ t: 'calibrating', spool: 1, cal: 0.6 }), 'Calibrating, 60 %');
  assert.equal(said({ t: 'ready' }), 'Ready to jump');
  assert.equal(said({ t: 'traveling', eta: 72, distance: null, progress: null, near: 0 }), 'In quantum, 1 min 12 s left');
  assert.equal(said({ t: 'traveling', eta: 72, distance: 2_400_000, progress: 0.5, near: 0 }), 'In quantum, 1 min 12 s left, 2,400 km to go, 50 % of the jump done');
  assert.equal(said({ t: 'traveling', eta: null, distance: null, progress: 0.99, near: 0.8 }), 'Arriving');
  assert.equal(said({ t: 'cooldown' }), 'Drive cooling down');
  assert.equal(said({ t: 'off' }), 'Quantum drive off');
  assert.deepEqual([spokenDuration(40), spokenDuration(60), spokenDuration(3720)], ['40 s', '1 min', '1 h 2 min']);
  assert.deepEqual(jumpWords({ t: 'traveling', eta: 72, distance: null, progress: 0.25, near: 0 }), { head: '1:12', label: 'Arrival in', note: '25% done' });
  assert.equal(jumpWords({ t: 'traveling', eta: null, distance: null, progress: null, near: 0 }).note, 'No arrival time from the game');
  assert.equal(jumpWords({ t: 'calibrating', spool: 0.5, cal: 0.2 }).note, 'Spool 50% · Calibration 20%');
  assert.equal(jumpWords({ t: 'ready' }).tone, 'ok');
});

test('a maker look gets its maker\'s portal, by name or by colour; every other look the ring; style wins', () => {
  for (const l of BUILTIN_LOOK_LIST) {
    const want = l.id.startsWith('maker-') ? l.id.slice('maker-'.length) : 'ring';
    assert.equal(portalOf(undefined, l.look), want, l.id);
    assert.equal(portalOf('auto', l.look), want, l.id);
  }
  const drake = BUILTIN_LOOK_LIST.find((l) => l.id === 'maker-drake')!.look;
  assert.equal(portalOf(undefined, { ...drake, name: 'My amber' }), 'drake', 'an edited copy keeps its maker by colour');
  assert.equal(portalOf('origin', drake), 'origin');
  assert.equal(portalOf('ring', drake), 'ring');
  assert.equal(portalOf(undefined, null), 'ring');
  assert.deepEqual([...JUMP_STYLES].sort(), ['auto', 'ring', ...LOOK_MAKER_IDS].sort());
  assert.equal(LOOK_MAKER_IDS.length, 17);
});

test('every portal is a drawing inside the picture (47 round the middle) that the dot can trace end to end', () => {
  for (const [id, s] of Object.entries(PORTALS)) {
    assert.ok(s.line.length >= 1 && s.line.every((r) => r.length >= 2), id);
    for (const [x, y] of [...s.line, ...s.heavy, ...s.fine].flat()) assert.ok(Math.abs(x) <= 46 && Math.abs(y) <= 46, `${id} ${x} ${y}`);
    for (const [x, y, r] of s.dots) assert.ok(Math.hypot(x, y) + r <= 46, id);
    assert.match(pathOf(s.line), /^M-?[\d.]+ -?[\d.]+(L-?[\d.]+ -?[\d.]+|M-?[\d.]+ -?[\d.]+)+$/, id);
    assert.deepEqual(pointAt(s.line, 0), s.line[0]![0], id);
    assert.deepEqual(pointAt(s.line, 1), s.line.at(-1)!.at(-1), id);
    assert.deepEqual(shares(s.line, 1), s.line.map(() => 1), id);
    assert.deepEqual(shares(s.line, 0), s.line.map(() => 0), id);
    assert.ok(s.tunnel.speed > 0, id);
  }
  // A shape of several runs is drawn one run after the other.
  assert.deepEqual(shares(PORTALS.drake.line, 0.5), [1, 1, 0, 0]);
  // The quietest and the fastest.
  const speeds = Object.values(PORTALS).map((s) => s.tunnel.speed);
  assert.equal(PORTALS.mirai.tunnel.speed, Math.max(...speeds));
  assert.equal(PORTALS.origin.tunnel.speed, Math.min(...speeds));
});

test('the line cools behind the dot, and is all cool near the end', () => {
  assert.equal(hotShare(0), 0);
  assert.equal(hotShare(0.5), 0.1);
  assert.equal(hotShare(0.97), 0);
  assert.ok(hotShare(0.92) < 0.1 && hotShare(0.92) > 0);
  const h = hotRun(PORTALS.ring.line, 0.5)!;
  assert.equal(h.run, 0);
  assert.equal(h.to, 0.5);
  assert.ok(Math.abs(h.from - 0.4) < 0.01);
  assert.equal(hotRun(PORTALS.ring.line, 0.99), null);
});

test('the tunnel: rings from the middle out, evenly spread when still, each keeps its turn while it passes', () => {
  const still = tunnelRings(PORTALS.ring, 0);
  assert.equal(still.length, 6);
  assert.ok(still.every((r, i) => i === 0 || r.scale > still[i - 1]!.scale));
  assert.ok(still[0]!.scale < 0.2 && still.at(-1)!.scale > 1);
  const a = tunnelRings(PORTALS.origin, 0.1);
  const b = tunnelRings(PORTALS.origin, 0.2);
  // The same ring a little later: larger, the same turn (Origin's orbits each turned their own way).
  const grew = a.map((r) => b.find((x) => x.turn === r.turn && x.scale > r.scale));
  assert.ok(grew.filter(Boolean).length >= 5);
  assert.ok(tunnelRings(PORTALS.gatac, 0).some((r) => r.alt) && tunnelRings(PORTALS.gatac, 0).some((r) => !r.alt));
  assert.ok(tunnelRings(PORTALS.esperia, 0).every((r) => r.close >= 0 && r.close <= 1));
  // Grey's tube steps: only a few sizes.
  const sizes = new Set(Array.from({ length: 40 }, (_, i) => tunnelRings(PORTALS.greys, i / 97)[0]!.scale));
  assert.ok(sizes.size < 12);
  assert.equal(streaksOf(PORTALS.greys, 0).length, 0);
  assert.ok(streaksOf(PORTALS.crusader, 0).length > 0);
});

test('the engage: two dots meet, a spark, the portal rushes past, the tunnel comes up', () => {
  const at = (ms: number) => engageFrame(ms);
  assert.equal(at(0).dots, 0);
  assert.ok(at(300).dots! > 0.4 && at(300).spark === 0);
  assert.equal(at(500).dots, null);
  assert.ok(at(450).spark > 0.5);
  assert.ok(at(1000).rush > 1.5 && at(1000).rushOpacity < 0.6);
  assert.equal(at(ENGAGE_MS).tunnel, 1);
  assert.equal(at(0).tunnel, 0);
  // It plays once, when the drive goes into travel from before a jump; not when a panel opens mid-jump.
  const c = new JumpClock();
  assert.equal(c.note('traveling'), null);
  assert.equal(c.note('cooldown'), null);
  assert.equal(c.note('idle'), null);
  assert.equal(c.note('calibrating'), null);
  assert.equal(c.note('ready'), 'ready');
  assert.equal(c.note('ready'), null);
  assert.equal(c.note('traveling'), 'engage');
  assert.equal(c.note('traveling'), null);
  // Only calibrating and the jump move; idle, ready, cooldown and off are still pictures.
  assert.deepEqual(['off', 'idle', 'spooling', 'ready', 'cooldown'].map((t) => moves({ t } as JumpPhase)), [false, false, false, false, false]);
  assert.ok(moves({ t: 'calibrating', spool: 1, cal: 0.3 }) && moves({ t: 'traveling', eta: 1, distance: null, progress: null, near: 0.9 }));
  // The drawing follows a new reading in about a sixth of a second.
  assert.ok(follow(0, 1, 150) > 0.6 && follow(0, 1, 150) < 0.7);
  assert.equal(follow(0.999, 1, 33), 1);
});

test('the element: its fixed source, its style, and the ready-made panel on the Quantum design', () => {
  for (const id of JUMP_SIGNALS) assert.ok(signalDef(id), id);
  const doc = (el: object) => ({ format: 'starorg-codex-panel', version: 1, name: 'J', size: { default: [8, 8] }, elements: [{ kind: 'jump_view', at: [0, 0, 24, 24], ...el }] });
  const ok = parsePanel(doc({ style: 'banu' }));
  assert.ok(ok.ok && ok.issues.length === 0);
  assert.deepEqual(signalsOf(ok.panel).sort(), [...JUMP_SIGNALS].sort());
  const bad = parsePanel(doc({ style: 'warp' }));
  assert.ok(bad.ok && bad.issues.length === 1 && !('style' in bad.panel.elements[0]!));
  const p = BUILTIN_PANELS['builtin-jump-view']!;
  assert.equal(p.name, 'Jump view');
  const all = [p.elements, ...Object.values(p.shapes ?? {}).map((s) => s!.elements)];
  for (const els of all) {
    assert.ok(els.some((e) => e.kind === 'jump_view' && e.at[2] * e.at[3] >= 180), 'large in every shape');
    assert.ok(els.some((e) => e.kind === 'steps'), 'the phases with it');
  }
  const q = BUILTIN_DESIGNS.find((d) => d.design.id === 'builtin-design-quantum')!.design;
  assert.equal(q.pages[0]!.panels.find((x) => x.id === 'jump')?.panel, 'builtin-jump-view');
  // The panel it took the place of is still a built-in, unchanged in id.
  assert.ok(BUILTIN_PANELS['builtin-jump-large']);
});

test('an edited copy of a maker look from before its colour was measured keeps its portal', () => {
  const copy = (accent: string) => portalOf('auto', { name: 'Mine', colour: { accent } } as never);
  assert.equal(copy('#2fc7c0'), 'aopoa');
  assert.equal(copy('#b4d95f'), 'aopoa');
  assert.equal(copy('#010203'), 'ring');
});

test('the destination: its kind from the drive, the plain marker without one, every drawing small enough', () => {
  assert.equal(destinationOf(drive('traveling')), null);
  assert.equal(destinationOf(drive('traveling', { 'ship.quantum.destination_kind': { special: 'na' } as SignalWire })), null);
  assert.equal(destinationOf(drive('traveling', { 'ship.quantum.destination_kind': state('toString') })), null);
  const kinds = signalDef('ship.quantum.destination_kind')!.kind;
  assert.ok(kinds.t === 'state');
  assert.deepEqual(Object.keys(DESTINATIONS), kinds.t === 'state' ? [...kinds.keys] : []);
  for (const k of Object.keys(DESTINATIONS) as (keyof typeof DESTINATIONS)[]) {
    assert.equal(destinationOf(drive('traveling', { 'ship.quantum.destination_kind': state(k) })), k);
    for (const [x, y] of [...DESTINATIONS[k].mark, ...DESTINATIONS[k].fine].flat()) assert.ok(Math.hypot(x, y) <= 21, `${k}: ${x}, ${y}`);
  }
});

test('the renderer only draws, and moves only with motion, on screen, in a visible window, at 30 frames', () => {
  const src = readFileSync(new URL('../src/components/designer/elements/JumpViewElement.svelte', import.meta.url), 'utf8');
  assert.match(src, /const running = \$derived\(!still && showPic && onScreen && pageShown && moves\(phase\)\);/);
  assert.match(src, /IntersectionObserver/);
  assert.match(src, /visibilitychange/);
  assert.match(src, /FRAME_MS/);
  assert.match(src, /cancelAnimationFrame/);
  assert.match(src, /aria-label=\{said\}/);
  const body = readFileSync(new URL('../src/components/designer/PanelBody.svelte', import.meta.url), 'utf8');
  assert.match(body, /const stillParts = \$derived\(vars\['--look-motion'\] === 'none' \|\| game !== null \|\| !!team\.quiet\);/);
  assert.match(body, /<JumpViewElement [^>]*still=\{stillParts\}/);
});

test('the speed of a jump from the signals: the cockpit\'s meter, marked est.', () => {
  let t = 10_000;
  const m = new JumpSpeed(() => t);
  const far = (d: number, eta: number | null = null) => drive('traveling', { 'ship.quantum.distance': d, ...(eta === null ? {} : { 'ship.quantum.eta': eta }) });
  assert.equal(m.push(drive('idle')), null);
  // Before two readings: the distance over the time left.
  assert.equal(jumpSpeedText(m.push(far(2.12e9, 10))), '212K km/s est.');
  for (let i = 1; i <= 10; i++) {
    t += 200;
    m.push(far(2.12e9 - i * 200 * 2.12e5, 10));
  }
  const v = m.push(far(2.12e9 - 10 * 200 * 2.12e5, 10));
  assert.ok(v && v.est && Math.abs(v.mps - 2.12e8) < 1e6, JSON.stringify(v));
  // The distance stands still: no speed, not an old one.
  for (let i = 0; i < 8; i++) {
    t += 1000;
    m.push(far(1e9));
  }
  assert.equal(jumpSpeedText(m.push(far(1e9))), '');
  t += 1000;
  assert.equal(m.push(drive('cooldown')), null);
  assert.equal(m.push(null), null);
});

test('the speed takes the place of a figure where the line is short, and never cuts one', () => {
  const note = '2.4 Gm · 30% done';
  const s = '212K km/s est.';
  assert.equal(jumpNote(note, s, 40), `${s} · ${note}`);
  assert.equal(jumpNote(note, s, 24), `${s} · 2.4 Gm`);
  assert.equal(jumpNote(note, s, 16), s);
  assert.equal(jumpNote(note, s, 10), note);
  assert.equal(jumpNote(note, '', 40), note);
  assert.equal(jumpNote('', s, 40), s);
});
