// The heading strip and the planet radar (lib/designer/nav.ts), and where `nav.*` may be read.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import type { SignalWire, TelemetrySignals } from '../src/lib/contract/telemetry.ts';
import { RADAR_NOTE_MIN_H, RADAR_SIGNALS, STRIP_SIGNALS, bearingWords, climbText, etaText, radarAt, radarLabels, radarOf, radarRange, spokenRadar, spokenStrip, missingWords, navGone, ownNavTitle, stepWords, stripOf, stripPlace, stripTicks, turnText } from '../src/lib/designer/nav.ts';
import { readValues } from '../src/lib/designer/panelOverlay.ts';
import { signalDef, SIGNALS } from '../src/lib/designer/signals.ts';
import { surfaceReport } from '../src/lib/designer/surfaces.ts';
import { readSignal, readingText, toRuleValues, whySilent } from '../src/lib/designer/values.ts';
import { sampleValues } from '../src/lib/designer/viewer.ts';
import { parsePanel, signalsOf, type Panel } from '../src/lib/designer/panel.ts';
import { BUILTIN_PANELS } from '../src/lib/designer/builtins/index.ts';

const NA = { special: 'na' } as const;
const state = (key: string): SignalWire => ({ key, on: null, pending: false, caution: false });
/** Flying to a made-up place 12 km off, the position read a while ago. */
const WAY: Record<string, SignalWire> = {
  'nav.step': state('fly'), 'nav.quality': state('estimate'), 'nav.dest': 'Synthetic Outpost', 'nav.dest.body': 'Synthetic Moon',
  'nav.distance': 12_300, 'nav.bearing': 350, 'nav.turn': -20, 'nav.eta': 247, 'nav.altitude_diff': -420, 'nav.heading': 10,
  'nav.near1.name': 'Synthetic Cave', 'nav.near1.distance': 900, 'nav.near1.bearing': 100,
  'nav.near2.name': 'Synthetic Wreck', 'nav.near2.distance': 4000, 'nav.near2.bearing': 190,
  'nav.near3.name': NA, 'nav.near3.distance': NA, 'nav.near3.bearing': NA,
};
const of = (v: Record<string, SignalWire>): TelemetrySignals => ({ version: 5, seq: 1, at_ms: 1, values: v });

test('the signals of both parts are in the catalogue', () => {
  for (const id of [...STRIP_SIGNALS, ...RADAR_SIGNALS]) assert.equal(signalDef(id)?.family, 'nav', id);
  const keys = signalDef('nav.step')!.kind;
  assert.ok(keys.t === 'state');
  // Every step either has words or is the one with a way to follow.
  if (keys.t === 'state') for (const k of keys.keys) assert.equal(stepWords(k, null, null) === null, k === 'fly', k);
});

test('the strip: turn, distance, time and height, "≈" once the position is worked out', () => {
  const v = stripOf(of(WAY));
  assert.deepEqual(v, { t: 'way', dest: 'Synthetic Outpost', head: 'Turn left ≈20°', turn: -20, heading: 10, distance: '≈12.3 km', eta: '≈4 min', climb: '≈420 m lower', approx: true });
  assert.equal(spokenStrip(v), 'Synthetic Outpost, Turn left about 20°, about 12.3 km, about 4 min to go, about 420 m lower');
  const fix = stripOf(of({ ...WAY, 'nav.quality': state('fix') }));
  assert.ok(!JSON.stringify(fix).includes('≈'));
});

test('the strip without Live telemetry: the compass bearing, no turn and no time', () => {
  const v = stripOf(of({ ...WAY, 'nav.quality': state('fix'), 'nav.turn': NA, 'nav.eta': NA, 'nav.heading': NA }));
  assert.ok(v.t === 'way');
  if (v.t === 'way') assert.deepEqual([v.head, v.eta, v.turn, v.heading], ['Fly 350° (north)', null, null, null]);
});

test('each other step says what to do', () => {
  const head = (step: string, more: Record<string, SignalWire> = {}) => {
    const v = stripOf(of({ ...WAY, 'nav.step': state(step), ...more }));
    return v.t === 'words' ? [v.head, v.note] : v.t;
  };
  assert.deepEqual(head('pick'), ['Pick a destination', 'On the Navigation page of the app']);
  assert.equal(head('locate')[0], 'Type /showlocation');
  assert.deepEqual(head('travel'), ['Go to Synthetic Moon', 'Then type /showlocation. For Synthetic Outpost']);
  assert.deepEqual(head('again'), ['Type /showlocation again', 'Synthetic Outpost, ≈12.3 km']);
  assert.deepEqual(head('arrived'), ['You are there', 'Synthetic Outpost']);
});

test('hidden until the player shows it: absent from the answer is not "no data"', () => {
  const hidden = of({ 'game.link': state('streaming'), 'ship.speed': 3 });
  assert.deepEqual(stripOf(hidden), { t: 'missing', r: { t: 'hidden' } });
  assert.deepEqual(missingWords({ t: 'hidden' }), { head: 'Position is hidden', note: 'Settings > Add-ons > Plugins > Navigation' });
  assert.deepEqual(radarOf(hidden), { t: 'missing', r: { t: 'hidden' } });
  assert.deepEqual(stripOf(null), { t: 'missing', r: { t: 'no_data' } });
  assert.equal(whySilent(['nav.distance'], ['nav.distance'], hidden), 'Position is hidden');
  assert.equal(readingText(readSignal(hidden, 'nav.distance'), signalDef('nav.distance')), 'Position is hidden');
});

test('a readout of an estimate says "≈" too; heading and speed are read, not estimated', () => {
  const words = (id: string) => readingText(readSignal(of({ ...WAY, 'nav.speed': 200 }), id), signalDef(id));
  assert.equal(words('nav.distance'), '≈12.3 km');
  assert.equal(words('nav.near1.distance'), '≈900 m');
  assert.equal(words('nav.heading'), '010°');
  assert.ok(!words('nav.speed').includes('≈'));
  assert.equal(toRuleValues(of(WAY))['nav.distance'], 12_300, 'a rule may read it where it is shown');
});

test('over the game the hint names its own switch; over the live game a hidden part draws nothing, "No fix yet" still shows', () => {
  const hidden = of({ 'game.link': state('streaming'), 'ship.speed': 3 });
  assert.deepEqual(missingWords({ t: 'hidden' }, 'game'), { head: 'Position is hidden', note: 'Settings > Add-ons > Plugins > Navigation: Show my position over the game' });
  assert.deepEqual(missingWords({ t: 'no_data' }, 'game').note, '', 'no switch is the reason');
  const kinds = ['nav_strip', 'nav_radar'] as const;
  for (const k of kinds) {
    assert.ok(navGone(k, hidden, true), `${k}: hidden, live over the game`);
    assert.ok(!navGone(k, hidden, false), `${k}: the editor, Build on screen, a Preview, the cockpit, a device`);
    assert.ok(navGone(k, null, true), `${k}: nothing heard yet`);
  }
  // No destination: the way goes, the radar stays while there is a fix.
  const noDest = (quality: string) => of({ 'nav.step': state('pick'), 'nav.quality': state(quality), 'nav.dest': { special: 'na' } as SignalWire });
  assert.ok(navGone('nav_strip', noDest('fix'), true));
  assert.ok(!navGone('nav_radar', noDest('fix'), true) && !navGone('nav_radar', noDest('estimate'), true));
  assert.ok(navGone('nav_radar', noDest('none'), true), 'no fix at all');
  assert.ok(!navGone('nav_strip', noDest('fix'), false), 'elsewhere it says "Pick a destination"');
  // A destination and no fix yet: the way stays with its instruction, the radar goes.
  const noFix = of({ 'nav.step': state('locate'), 'nav.quality': state('none'), 'nav.dest': 'Synthetic Outpost' });
  assert.ok(!navGone('nav_strip', noFix, true) && navGone('nav_radar', noFix, true));
  assert.equal((stripOf(noFix) as { note: string }).note, 'No fix yet: type it in the game’s chat');
  assert.ok(!navGone('nav_strip', of(WAY), true) && !navGone('nav_radar', of(WAY), true), 'a way and a fix: both draw');
  // Like a quiet part: no title and no plate when it draws nothing, unless the player titled it.
  const ready = Object.values(BUILTIN_PANELS).filter((p) => p.elements.every((e) => e.kind === 'nav_strip' || e.kind === 'nav_radar'));
  assert.equal(ready.length, 3);
  for (const p of ready) assert.ok(!ownNavTitle(p.title), p.name);
  assert.ok(ownNavTitle('My way home') && !ownNavTitle(undefined) && !ownNavTitle(''));
  const src = (f: string) => readFileSync(new URL(`../src/${f}`, import.meta.url), 'utf8');
  assert.match(src('GameOverlayApp.svelte'), /game=\{madeUp \? 'made_up' : 'live'\}/);
  assert.ok(!src('DesignOverlayApp.svelte').includes('game='), 'the OBS page is not over the game');
  const body = src('components/designer/PanelBody.svelte');
  assert.match(body, /live=\{game === 'live' && !preview\}/);
  assert.match(body, /isBare\(panel\) \|\| \(navAway && !ownNavTitle\(panel\.title\)\)/);
});

test('a stream never draws it, whatever its event holds', () => {
  const v = readValues({ values: { ...WAY, 'ship.speed': 212 } }, 1, 5);
  assert.deepEqual(Object.keys(v.values), ['ship.speed']);
  assert.deepEqual(stripOf(v), { t: 'missing', r: { t: 'hidden' } });
});

test('each surface is told how it shows the position, and that a stream does not', () => {
  const p: Panel = { format: 'starorg-codex-panel', version: 1, name: 'N', size: { default: [8, 6] }, elements: [{ kind: 'nav_strip', at: [0, 0, 24, 12] }, { kind: 'nav_radar', at: [0, 12, 24, 12] }] } as Panel;
  const by = Object.fromEntries(surfaceReport(p).map((r) => [r.surface, r.reasons.join(' ')]));
  assert.match(by.main!, /Show my position on this PC's cockpit/);
  assert.match(by.display!, /Show my position on this PC's cockpit/);
  assert.match(by.device!, /Show my position on paired devices/);
  assert.match(by.overlay!, /never goes to a stream/);
  assert.ok(!Object.values(by).join(' ').includes('who you are'));
  assert.deepEqual(new Set(signalsOf(p)), new Set([...STRIP_SIGNALS, ...RADAR_SIGNALS]));
});

test('a figure that may be an estimate reads the quality too, so it keeps its "≈" where only read ids are served', () => {
  const one = (signal: string): Panel => ({ format: 'starorg-codex-panel', version: 1, name: 'N', size: { default: [8, 6] }, elements: [{ kind: 'readout', at: [0, 0, 24, 24], signal }] }) as Panel;
  for (const id of ['nav.distance', 'nav.turn', 'nav.eta', 'nav.altitude_diff', 'nav.near2.bearing']) {
    const ids = signalsOf(one(id));
    assert.deepEqual(ids, [id, 'nav.quality'], id);
    // As a device or the game overlay serves it: only those ids.
    const served = of(Object.fromEntries(ids.map((x) => [x, WAY[x]!])));
    assert.equal(readSignal(served, id).t, 'number', id);
    assert.ok((readSignal(served, id) as { approx?: boolean }).approx, id);
  }
  assert.deepEqual(signalsOf(one('nav.fix_age')), ['nav.fix_age']);
  assert.deepEqual(signalsOf(one('ship.speed')), ['ship.speed']);
});

test('an imported panel that binds the position is no refused identity', () => {
  const r = parsePanel({ format: 'starorg-codex-panel', version: 1, name: 'N', size: { default: [8, 6] }, elements: [{ kind: 'nav_strip', at: [0, 0, 24, 12], evil: 1 }, { kind: 'readout', at: [0, 12, 24, 12], signal: 'nav.distance' }] });
  assert.ok(r.ok);
  if (r.ok) assert.deepEqual([r.identity, r.issues, r.panel.elements[0]], [[], [], { kind: 'nav_strip', at: [0, 0, 24, 12] }]);
});

test('the radar: heading up, the destination first, an arrow when it is beyond the range', () => {
  const v = radarOf(of(WAY));
  assert.ok(v.t === 'radar');
  if (v.t !== 'radar') return;
  assert.deepEqual([v.headingUp, v.north, v.note], [true, 350, null]);
  assert.deepEqual(v.spots.map((s) => [s.name, Math.round(s.angle), s.beyond]), [['Synthetic Outpost', 340, false], ['Synthetic Cave', 90, false], ['Synthetic Wreck', 180, false]]);
  assert.equal(v.rings[1]!.text, '20.0 km');
  const far = radarOf(of({ ...WAY, 'nav.distance': 800_000, 'nav.heading': NA }));
  assert.ok(far.t === 'radar');
  if (far.t !== 'radar') return;
  assert.deepEqual([far.headingUp, far.north, far.rings[1]!.text], [false, 0, '5,000 m']);
  assert.deepEqual([far.spots[0]!.beyond, far.spots[0]!.r, far.spots[0]!.angle], [true, 1, 350]);
  assert.match(spokenRadar(v), /^Synthetic Outpost about 12.3 km, left 20°; Synthetic Cave about 900 m, right 90°/);
  assert.match(spokenRadar(far), /Synthetic Cave about 900 m, 100° \(east\)/);
});

test('a radar too low for its note says the note in words, so an old estimate never looks fresh', () => {
  const again = radarOf(of({ ...WAY, 'nav.step': state('again'), 'nav.quality': state('poor') }));
  assert.ok(again.t === 'radar' && again.note === 'Type /showlocation again' && again.approx);
  assert.deepEqual(radarAt(again, RADAR_NOTE_MIN_H - 1), { t: 'words', head: 'Type /showlocation again', note: '' });
  assert.equal(radarAt(again, RADAR_NOTE_MIN_H), again);
  const travel = radarOf(of({ ...WAY, 'nav.step': state('travel'), 'nav.distance': NA, 'nav.bearing': NA }));
  assert.ok(travel.t === 'radar' && travel.note);
  assert.equal(radarAt(travel, 60).t, 'words');
  // Flying on an estimate there is no note: the radar stays, its rings dashed (NavRadarElement).
  const fly = radarOf(of(WAY));
  assert.equal(radarAt(fly, 40), fly);
  assert.ok(fly.t === 'radar' && fly.approx);
});

test('the radar without a reading asks for one, a destination or not', () => {
  for (const step of ['pick', 'locate']) {
    const v = radarOf(of({ 'nav.step': state(step), 'nav.quality': state('none') }));
    assert.ok(v.t === 'words' && v.head === 'Type /showlocation', step);
  }
});

test('radar names never overlap and stay inside', () => {
  const spots = Array.from({ length: 7 }, (_, i) => ({ dest: i === 0, name: `Synthetic place number ${i}`, distance: 100, text: '', angle: 80 + i * 4, r: 0.5, beyond: false }));
  const got = radarLabels(spots, 300, 12);
  assert.equal(got[0]!.i, 0);
  assert.ok(got.length < spots.length && got.length > 1);
  for (const l of got) {
    const w = l.text.length * 12 * 0.6;
    assert.ok(l.side === 'start' ? l.x + w <= 301 : l.x - w >= -1, l.text);
  }
});

test('words and scales', () => {
  assert.deepEqual([turnText(2), turnText(-3), turnText(4), turnText(-179.6)], ['Straight ahead', 'Straight ahead', 'Turn right 4°', 'Turn left 180°']);
  assert.deepEqual([etaText(41.2), etaText(60), etaText(3599), etaText(3900), etaText(7200)], ['41 s', '1 min', '1 h', '1 h 5 min', '2 h']);
  assert.deepEqual([climbText(5), climbText(1500), climbText(-40)], ['Same height', '1,500 m higher', '40 m lower']);
  assert.deepEqual([bearingWords(359.8), bearingWords(-90), bearingWords(44)], ['000° (north)', '270° (west)', '044° (north-east)']);
  assert.deepEqual([radarRange(0), radarRange(1001), radarRange(9e9)], [1000, 2000, 5_000_000]);
  assert.deepEqual([stripPlace(0), stripPlace(-170), stripPlace(170)], [{ at: 0.5, end: null }, { at: 0.03, end: 'left' }, { at: 0.97, end: 'right' }]);
  const t = stripTicks(0);
  assert.deepEqual([t.length, t.find((x) => x.label === 'N')!.at, t[0]!.deg], [9, 0.5, 300]);
});

test('the sample way draws both parts in a ship and on foot', () => {
  for (const c of ['ship', 'foot'] as const) {
    assert.equal(stripOf(sampleValues(c, 12)).t, 'way');
    assert.equal(radarOf(sampleValues(c, 12)).t, 'radar');
  }
});

test('six places around the pilot; the PC drops both parts from a stream', () => {
  assert.equal(SIGNALS.filter((s) => /^nav\.near\d\.name$/.test(s.id)).length, 6);
  // The Rust side drops both parts from a stream overlay.
  const rs = readFileSync(new URL('../src-tauri/src/designer/panel_overlay.rs', import.meta.url), 'utf8');
  assert.match(rs, /"map" \| "nav_strip" \| "nav_radar" \| "daylight" => \{?\s*return None/);
});

test('the way to a place, words only: no fix, an old fix, on the way, arrived, hidden', () => {
  const way = BUILTIN_PANELS['builtin-nav-way'];
  assert.ok(way);
  assert.deepEqual(way!.elements, [{ kind: 'nav_strip', at: [0, 0, 24, 24], plain: true }]);
  const read = (more: Record<string, SignalWire>) => stripOf(of({ ...WAY, ...more }));
  // No fix yet: what to type, and where.
  assert.deepEqual(read({ 'nav.step': state('locate'), 'nav.quality': state('none'), 'nav.distance': NA }), { t: 'words', head: 'Type /showlocation', note: 'No fix yet: type it in the game’s chat' });
  // The fix is too old to follow: the last distance, marked "≈".
  assert.deepEqual(read({ 'nav.step': state('again'), 'nav.quality': state('poor') }), { t: 'words', head: 'Type /showlocation again', note: 'Synthetic Outpost, ≈12.3 km', tone: 'warn' });
  // On the way: destination, turn, distance and time to go.
  const on = read({});
  assert.ok(on.t === 'way');
  if (on.t === 'way') assert.deepEqual([on.dest, on.head, on.distance, on.eta], ['Synthetic Outpost', 'Turn left ≈20°', '≈12.3 km', '≈4 min']);
  assert.deepEqual(read({ 'nav.step': state('arrived'), 'nav.quality': state('fix') }), { t: 'words', head: 'You are there', note: 'Synthetic Outpost', tone: 'ok' });
  // Not shown here: the answer has no nav.* at all.
  assert.deepEqual(stripOf(of({ 'game.link': state('streaming') })), { t: 'missing', r: { t: 'hidden' } });
  // An option the panel file keeps; a wrong one is an issue, not a crash.
  const p = (plain: unknown) => parsePanel({ format: 'starorg-codex-panel', version: 1, name: 'N', size: { default: [8, 3] }, elements: [{ kind: 'nav_strip', at: [0, 0, 24, 24], plain }] });
  const ok = p(true);
  assert.ok(ok.ok && ok.panel.elements[0]!.kind === 'nav_strip' && (ok.panel.elements[0] as { plain?: boolean }).plain === true);
  const bad = p('yes');
  assert.ok(bad.ok && bad.issues.some((i) => i.code === 'bad_value'));
});

test('over the game the position has its own switch, and the PC keeps the parts only there', () => {
  const toml = readFileSync(new URL('../src-tauri/src/plugins/nav/plugin.toml', import.meta.url), 'utf8');
  assert.match(toml, /\[settings\.overlay\]\ntype = "bool"\nlabel = "Show my position over the game"[\s\S]*?default = false/);
  const rs = readFileSync(new URL('../src-tauri/src/designer/panel_overlay.rs', import.meta.url), 'utf8');
  assert.match(rs, /"nav_strip" \| "nav_radar" \| "daylight" if cx\.position =>/);
  const p: Panel = { format: 'starorg-codex-panel', version: 1, name: 'N', size: { default: [8, 6] }, elements: [{ kind: 'nav_strip', at: [0, 0, 24, 24] }] } as Panel;
  const overlay = surfaceReport(p).find((r) => r.surface === 'overlay')!;
  assert.match(overlay.reasons.join(' '), /Show my position over the game/);
});
