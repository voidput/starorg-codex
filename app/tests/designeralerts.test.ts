// What the ready-made screens say on a default install and with alerts switched off: never "Not on this
// ship" for an alert, never "All clear" while nobody watches for the worst, and which switch is off.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { BUILTIN_PANELS } from '../src/lib/designer/builtins/index.ts';
import { PARTLY_WORDS, bannerOf, bannerSilent } from '../src/lib/designer/instruments.ts';
import { buttonNow, keyFace } from '../src/lib/designer/keys.ts';
import { elementsFor, walk, type BannerEl, type Panel } from '../src/lib/designer/panel.ts';
import { PREVIEW_T, sampleValues } from '../src/lib/designer/viewer.ts';
import { MISSING_WORD, SILENT_SHORT, readSignal, toRuleValues, whyMissing, whySilent } from '../src/lib/designer/values.ts';
import type { SignalWire, TelemetrySignals } from '../src/lib/contract/telemetry.ts';

const NA: SignalWire = { special: 'na' };
const off: SignalWire = { active: false, value: null };
const LOG_ALERT = /^alert\.(leaving_armistice|session_\w+|qt_arrived|corpse|refinery_done|contract_ready)$/;

/** In a ship, nothing wrong; `more` over it. */
function values(more: Record<string, SignalWire> = {}): TelemetrySignals {
  const s = sampleValues('ship', PREVIEW_T);
  const v: Record<string, SignalWire> = { ...s.values };
  for (const id of Object.keys(v)) if (id.startsWith('alert.') && typeof v[id] === 'object' && v[id] && 'active' in v[id]) v[id] = off;
  v['alert.active.count'] = 0;
  v['alert.active.severity'] = { key: 'none', on: null, pending: false, caution: false };
  return { ...s, values: { ...v, ...more } };
}
/** A default install: Game.log is not read, so nothing publishes these. */
function fresh(): TelemetrySignals {
  const s = values();
  return { ...s, values: Object.fromEntries(Object.entries(s.values).map(([id, v]) => [id, /^(game\.log|mission)\./.test(id) || LOG_ALERT.test(id) ? null : v])) };
}
function bannersOf(p: Panel): BannerEl[] {
  const out: BannerEl[] = [];
  walk(p.elements, '', (e) => void (e.kind === 'banner' && out.push(e)));
  return out;
}
const view = (b: BannerEl, s: TelemetrySignals) => bannerOf(b.items, toRuleValues(s), s);

test('an alert switched off says so; a value the ship lacks reads as before', () => {
  const s = values({ 'alert.missile_incoming': NA, 'alert.active.count': NA, 'control.vtol': NA });
  assert.deepEqual(readSignal(s, 'alert.missile_incoming'), { t: 'alert_off' });
  assert.deepEqual(readSignal(s, 'alert.active.count'), { t: 'alert_off' });
  assert.equal(whyMissing({ t: 'alert_off' }), 'Alert switched off');
  assert.deepEqual(readSignal(s, 'control.vtol'), { t: 'na' });
  assert.equal(whyMissing({ t: 'na' }), 'Not on this ship');
  assert.equal(whyMissing({ t: 'na' }, 'control.vtol'), 'Not on this ship');
  assert.equal(whyMissing({ t: 'na' }, 'game.perf.fps'), 'Not available now');
  assert.equal(whySilent(['alert.missile_incoming'], ['alert.missile_incoming'], s), 'Alert switched off');
  assert.equal(whySilent(['control.vtol'], ['control.vtol'], s), 'Not on this ship');
  assert.equal(whySilent(['control.vtol', 'ship.hull'], ['control.vtol', 'ship.hull'], s), null);
});

test('keys: an alert that is off never reads as the ship lacking it', () => {
  const s = values({ 'alert.missile_incoming': NA });
  const f = keyFace({ label: 'Decoy', action: 'v_weapon_countermeasure_decoy_launch', r: { t: 'alert_off' }, def: undefined });
  assert.deepEqual([f.look, f.word, f.note], ['plain', '', 'Alert switched off']);
  const when = { signal: 'alert.missile_incoming', is: true } as const;
  const same = buttonNow({ action: 'a', states: [{ when, label: 'Now' }] }, 'Decoy', s, toRuleValues(s));
  assert.deepEqual([same.face.look, same.face.note, same.lost?.t], ['plain', 'Alert switched off', 'alert_off']);
  const other = buttonNow({ action: 'a', states: [{ when, label: 'Now', action: 'b' }] }, 'Decoy', s, toRuleValues(s));
  assert.equal(other.face.look, 'unknown');
  assert.equal(whyMissing(other.lost!), 'Alert switched off');
});

test('every ready-made warning line: clear on a quiet default install, and the missile on a missile', () => {
  let missiles = 0;
  for (const [id, p] of Object.entries(BUILTIN_PANELS)) for (const b of bannersOf(p)) {
    assert.equal(view(b, fresh()).t, 'calm', id);
    if (!JSON.stringify(b.items).includes('alert.missile_incoming')) continue;
    missiles++;
    const v = view(b, { ...fresh(), values: { ...fresh().values, 'alert.missile_incoming': { active: true, value: null } } });
    assert.ok(v.t === 'on' && /^Missile in/.test(v.item.text), id);
  }
  assert.ok(missiles >= 3);
});

test('no "All clear" while the alert of a most serious message is off; a lesser one changes nothing', () => {
  for (const [id, p] of Object.entries(BUILTIN_PANELS)) for (const b of bannersOf(p)) {
    if (!JSON.stringify(b.items).includes('alert.missile_incoming')) continue;
    const s = values({ 'alert.missile_incoming': NA });
    assert.deepEqual(view(b, s), { t: 'partly' }, id);
    // What still holds is still said.
    const hull = b.items.find((x) => JSON.stringify(x.when).includes('hull_critical'));
    if (hull) assert.equal(view(b, values({ 'alert.missile_incoming': NA, 'alert.hull_critical': { active: true, value: null } })).t, 'on', id);
  }
  const threats = bannersOf(BUILTIN_PANELS['builtin-threats'] ?? Object.values(BUILTIN_PANELS).find((p) => JSON.stringify(p).includes('No threats'))!)[0]!;
  assert.equal(view(threats, values({ 'alert.proximity_warning': NA })).t, 'calm');
  // All of them off: said as a whole.
  const all = Object.fromEntries(threats.items.map((x) => [(x.when as { signal: string }).signal, NA]));
  assert.deepEqual(view(threats, values(all)), { t: 'missing', r: { t: 'alert_off' } });
  // One path of two is enough to be unsure.
  const two = [{ when: { any: [{ signal: 'alert.missile_locked', is: true }, { signal: 'alert.missile_lock', is: true }] }, text: 'x', tone: 'danger' as const }];
  const s = values({ 'alert.missile_lock': NA });
  assert.deepEqual(bannerOf(two, toRuleValues(s), s), { t: 'partly' });
  assert.equal(PARTLY_WORDS, 'Some alerts are off');
});

test('values of a switch that is off name the switch, only while frames come in', () => {
  const s = fresh();
  assert.deepEqual(readSignal(s, 'mission.tracked.present'), { t: 'needs_missions' });
  assert.deepEqual(readSignal(s, 'alert.contract_ready'), { t: 'needs_missions' });
  for (const id of ['game.log.place', 'game.log.watch1.active', 'alert.refinery_done', 'alert.session_dropped']) assert.deepEqual(readSignal(s, id), { t: 'needs_log' }, id);
  for (const id of ['alert.you_died', 'ship.hull']) assert.notEqual(readSignal(s, id).t, 'needs_log', id);
  const none = { ...s, values: { ...s.values, 'game.link': { key: 'connecting', on: null, pending: false, caution: false }, 'ship.hull': null } };
  for (const id of ['mission.tracked.present', 'game.log.place', 'alert.refinery_done', 'ship.hull']) assert.deepEqual(readSignal(none, id), { t: 'no_data' }, id);
  // A recording has neither: Rust sends N/A.
  assert.equal(whySilent(['mission.active.count'], ['mission.active.count'], values({ 'mission.active.count': NA })), 'Not available now');
  assert.equal(whySilent(['alert.refinery_done'], ['alert.refinery_done'], values({ 'alert.refinery_done': NA })), 'Not available now');
});

test('the ready-made panels that need Game.log or Missions say which switch', () => {
  const s = fresh();
  const line = (id: string) => {
    const p = BUILTIN_PANELS[id]!;
    const ids: string[] = [];
    for (const e of elementsFor(p, toRuleValues(s))) {
      if ('signal' in e && e.signal) ids.push(e.signal);
      if ('items' in e) for (const i of e.items) if ('signal' in i) ids.push(i.signal);
      // Never a claim about what was not read.
      assert.ok(!(e.kind === 'text' && e.text.startsWith('No notice')), id);
    }
    return whySilent(ids, ids, s);
  };
  for (const id of ['builtin-tracker-large', 'builtin-cooldowns', 'builtin-session-large', 'builtin-link', 'builtin-contract']) assert.equal(line(id), 'Turn on Missions in Settings', id);
  for (const id of ['builtin-refinery', 'builtin-log-session', 'builtin-log-events']) assert.equal(line(id), 'Turn on Read Game.log events', id);
  for (const w of [MISSING_WORD.alert_off, MISSING_WORD.needs_log, MISSING_WORD.needs_missions]) assert.ok(SILENT_SHORT[w], w);
});

test('the four elements take their words from one place', () => {
  const read = (f: string) => readFileSync(new URL(`../src/components/designer/${f}`, import.meta.url), 'utf8');
  for (const f of ['elements/BannerElement.svelte', 'elements/ButtonElement.svelte', 'elements/ControlsElement.svelte', 'PanelBody.svelte']) {
    assert.ok(!read(f).includes('Not on this ship'), f);
    assert.match(read(f), /whyMissing|whySilent/, f);
  }
});

test('a warning with nothing to say draws nothing, until it is needed', () => {
  const threats = bannersOf(BUILTIN_PANELS['builtin-threats']!)[0]!;
  const silent = (b: BannerEl, s: TelemetrySignals) => bannerSilent(b, toRuleValues(s), s);
  assert.equal(threats.calm, undefined);
  assert.equal(silent(threats, values()), true);
  assert.equal(silent(threats, values({ 'alert.hit_warning': { active: true, value: null } })), false, 'needed: drawn');
  // Nothing known is not quiet: the message says why it cannot tell.
  assert.equal(silent(threats, { ...values(), values: {} }), false);
  // Calm words a player gave their own message are kept and drawn.
  assert.equal(silent({ ...threats, calm: 'No threats' }, values()), false);
});
