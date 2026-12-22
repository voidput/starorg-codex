// Live telemetry tabs (src/lib/telemetry.ts): the remembered tab, arrow-key stepping, which
// "Not active" rows each tab shows, the tab badges (counts and "new" dots) and the glance bar.
// Synthetic values only. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { SECTION_TAB, TELEMETRY_TABS, otherPageBadge, glanceItems, lastEventSeq, parseTab, rowsForTab, sectionPlan, stepTab, tabBadges, type TelemetryTab } from '../src/lib/telemetry.ts';

test('parseTab keeps a known id and falls back to now', () => {
  assert.equal(parseTab('missions'), 'missions');
  assert.equal(parseTab('recordings'), 'recordings');
  assert.equal(parseTab(null), 'now');
  assert.equal(parseTab(undefined), 'now');
  assert.equal(parseTab('history'), 'now');
  assert.equal(parseTab('__proto__'), 'now');
});

test('six tabs in the mock order', () => {
  assert.deepEqual(TELEMETRY_TABS.map((t) => t.label), ['Now', 'Actions', 'Missions', 'Session', 'Stats', 'Recordings']);
});

test('stepTab wraps both ways', () => {
  assert.equal(stepTab('now', 1), 'actions');
  assert.equal(stepTab('now', -1), 'recordings');
  assert.equal(stepTab('recordings', 1), 'now');
  assert.equal(stepTab('events', -2), 'actions');
});

test('every section lives on one tab, and rowsForTab filters the Not active rows', () => {
  const plan = sectionPlan({ alertsOn: false, alertCount: 0, connected: false, replay: false, hasFrame: false, historySamples: 0, gamelogOn: false, missionsOn: false, recordOn: false, recordingCount: 0, recordingNow: false, recordError: false });
  const all = plan.rows.map((r) => r.id).sort();
  assert.deepEqual(all, Object.keys(SECTION_TAB).sort());
  assert.deepEqual(rowsForTab(plan.rows, 'now').map((r) => r.id), ['alerts', 'history']);
  assert.deepEqual(rowsForTab(plan.rows, 'events').map((r) => r.id), ['gamelog']);
  assert.deepEqual(rowsForTab(plan.rows, 'recordings').map((r) => r.id), ['recordings', 'raw']);
  assert.deepEqual(rowsForTab(plan.rows, 'stats'), []);
  assert.deepEqual(rowsForTab(null, 'now'), []);
  // Game.log on, Missions off: the Session tab says Missions is off (its cards need it).
  const noMissions = sectionPlan({ alertsOn: false, alertCount: 0, connected: false, replay: false, hasFrame: false, historySamples: 0, gamelogOn: true, missionsOn: false, recordOn: false, recordingCount: 0, recordingNow: false, recordError: false });
  assert.deepEqual(rowsForTab(noMissions.rows, 'events').map((r) => r.id), ['missions']);
  assert.deepEqual(rowsForTab(noMissions.rows, 'missions').map((r) => r.id), ['missions']);
});

const base = { tab: 'now' as TelemetryTab, warnings: 0, events: null, eventsSeen: null, openContracts: null, openSeen: 0, recordings: 0, recordingNow: false, recordError: false };

test('lastEventSeq', () => {
  assert.equal(lastEventSeq(null), null);
  assert.equal(lastEventSeq([]), null);
  assert.equal(lastEventSeq([{ seq: 4 }, { seq: 9 }, { seq: 7 }]), 9);
});

test('no badges when nothing is on', () => {
  const b = tabBadges(base);
  for (const t of TELEMETRY_TABS) {
    assert.equal(b[t.id].dot, null, t.id);
    assert.equal(b[t.id].count, null, t.id);
  }
});

test('cockpit warnings put a dot on Now only while another tab is shown', () => {
  assert.equal(tabBadges({ ...base, warnings: 2 }).now.dot, null);
  const b = tabBadges({ ...base, tab: 'events', warnings: 2 });
  assert.equal(b.now.dot, 'destructive');
  assert.equal(b.now.hint, '2 warnings in the cockpit');
});

test('events: count, dot for newer than seen, worst tone, none on the Events tab', () => {
  const events = [
    { seq: 1, kind: 'spawned' as const },
    { seq: 2, kind: 'zone' as const },
    { seq: 3, kind: 'vehicle_destroyed' as const },
  ];
  // Never seen yet: count only.
  let b = tabBadges({ ...base, events, eventsSeen: null });
  assert.equal(b.events.count, '3');
  assert.equal(b.events.dot, null);
  // Seen up to 1: two new, the destroyed one makes it a warning.
  b = tabBadges({ ...base, events, eventsSeen: 1 });
  assert.equal(b.events.dot, 'warning');
  assert.equal(b.events.hint, '2 new since you last looked');
  // Only a zone change new: info.
  b = tabBadges({ ...base, events: events.slice(0, 2), eventsSeen: 1 });
  assert.equal(b.events.dot, 'info');
  // On the Events tab: no dot.
  b = tabBadges({ ...base, tab: 'events', events, eventsSeen: 1 });
  assert.equal(b.events.dot, null);
  // All seen.
  b = tabBadges({ ...base, events, eventsSeen: 3 });
  assert.equal(b.events.dot, null);
});

test('missions: "N open", hot, dot when more than last seen', () => {
  let b = tabBadges({ ...base, openContracts: 0 });
  assert.equal(b.missions.count, null);
  assert.equal(b.missions.hot, false);
  b = tabBadges({ ...base, openContracts: 2, openSeen: 1 });
  assert.equal(b.missions.count, '2 open');
  assert.equal(b.missions.hot, true);
  assert.equal(b.missions.dot, 'info');
  b = tabBadges({ ...base, tab: 'missions', openContracts: 2, openSeen: 1 });
  assert.equal(b.missions.dot, null);
  b = tabBadges({ ...base, openContracts: 1, openSeen: 2 });
  assert.equal(b.missions.dot, null);
  assert.equal(b.missions.hint, '1 open contract');
});

test('recordings: count, and a dot while recording or after an error', () => {
  assert.equal(tabBadges({ ...base, recordings: 2 }).recordings.count, '2');
  assert.equal(tabBadges({ ...base, recordingNow: true }).recordings.hint, 'Recording this session');
  assert.equal(tabBadges({ ...base, recordError: true, recordingNow: true }).recordings.hint, 'Recording stopped with an error');
});

test('glanceItems: ship, on foot, none', () => {
  assert.deepEqual(glanceItems(null), { title: null, place: null, crimeStat: null, items: [] });
  const foot = glanceItems({ ship: null, vitals: { health: 25, oxygen: 0.9 } } as never);
  assert.equal(foot.title, 'On foot');
  assert.deepEqual(foot.items.map((i) => [i.label, i.text, i.low]), [['Health', '25%', true], ['Oxygen', '90%', false]]);
  const ship = glanceItems({ ship: { name: 'Mock_Ship_1234567', speed: 191.4, hull: 0.76, shield: 0.05, quantum_fuel: 0.82 }, vitals: { health: 81, oxygen: 0.71 } } as never);
  assert.equal(ship.title, 'Mock_Ship');
  assert.deepEqual(ship.items.map((i) => i.text), ['191 m/s', '76%', '5%', '81%', '82%', '71%']);
  assert.equal(ship.items.find((i) => i.label === 'Shields')!.low, true);
  assert.deepEqual(ship.items.filter((i) => i.optional).map((i) => i.label), ['Quantum fuel', 'Oxygen']);
  assert.equal(ship.place, null);
  assert.equal(ship.crimeStat, null);
});

test('the glance bar: the CrimeStat chip and the warning count sit outside the clipped values, the quantum item drops under 760px', () => {
  const src = readFileSync(new URL('../src/components/telemetry/GlanceBar.svelte', import.meta.url), 'utf8');
  const clipped = src.indexOf('<span class="flex min-w-0 flex-1 items-center gap-x-4 overflow-hidden">');
  const end = src.indexOf('{/each}\n    </span>', clipped);
  assert.ok(clipped > 0 && end > clipped, 'the clipped values span');
  for (const marker of ['CrimeStat {g.crimeStat}', '{warnings} {warnings === 1']) {
    const at = src.indexOf(marker);
    assert.ok(at > end && at < src.lastIndexOf('Open cockpit'), `${marker} after the clipped span, before Open cockpit`);
  }
  assert.match(src, /it\.narrow && 'tele-glance-narrow'/);
  assert.match(src, /max-width: 760px\) \{\s*\.tele-glance-bar,\s*\.tele-glance-narrow \{\s*display: none;/);
});

test('glanceItems: a blind seat reads unknown speed and quantum fuel, as the cockpit', () => {
  const zero = { ship: { name: 'Mock_Ship', speed: 0, heading: 0, hull: 1, shield: 1, hydrogen_fuel: 0, quantum_fuel: 0 }, vitals: { health: 90, oxygen: 1 } } as never;
  const text = (g: ReturnType<typeof glanceItems>, id: string) => g.items.find((i) => i.id === id)!;
  const blind = glanceItems(zero, 'gunner');
  assert.equal(text(blind, 'speed').text, 'unknown');
  assert.deepEqual([text(blind, 'qfuel').text, text(blind, 'qfuel').low, text(blind, 'qfuel').bar], ['unknown', false, null]);
  const pilot = glanceItems(zero, 'pilot');
  assert.deepEqual([text(pilot, 'speed').text, text(pilot, 'qfuel').text, text(pilot, 'qfuel').low], ['0 m/s', '0%', true]);
  // Without a context (a replay) as the frame says.
  assert.equal(text(glanceItems(zero), 'speed').text, '0 m/s');
});

test('glanceItems: place name, quantum ETA only while traveling, CrimeStat only at 1 or more', () => {
  const base = { name: 'Mock_Ship', speed: 10, hull: 1, shield: 1, quantum_fuel: 0.5 };
  const place = { path: ['Mock System', 'Mock Planet', 'Mock Station'], name: 'Mock Station', jurisdiction: null, armistice: null };
  const traveling = glanceItems({ ship: { ...base, quantum: { state: 'traveling', spool: 1, calibration: 1, destination: null, eta_s: 42, distance_m: null } }, vitals: { health: 90, oxygen: 1 }, place, actor: { crime_stat: 2 } } as never);
  assert.equal(traveling.place, 'Mock Station');
  assert.equal(traveling.crimeStat, 2);
  const qt = traveling.items.find((i) => i.id === 'qt');
  assert.deepEqual([qt?.label, qt?.text], ['Quantum', '0:42']);
  // Dropped under 760px, so it never pushes Hull and Shields out; the others stay.
  assert.equal(qt?.narrow, true);
  assert.deepEqual(traveling.items.filter((i) => i.narrow).map((i) => i.id), ['qt']);
  assert.equal(new Set(traveling.items.map((i) => i.id)).size, traveling.items.length, 'ids are unique');
  const noEta = glanceItems({ ship: { ...base, quantum: { state: 'traveling', spool: 1, calibration: 1, destination: null, eta_s: null, distance_m: null } }, vitals: { health: 90, oxygen: 1 } } as never);
  assert.equal(noEta.items.find((i) => i.id === 'qt')?.text, 'traveling');
  for (const state of ['idle', 'aligning', 'cooldown'] as const) {
    const g = glanceItems({ ship: { ...base, quantum: { state, spool: 0.5, calibration: 0, destination: null, eta_s: 3, distance_m: null } }, vitals: { health: 90, oxygen: 1 }, actor: { crime_stat: 0 } } as never);
    assert.equal(g.items.some((i) => i.id === 'qt'), false, state);
    assert.equal(g.crimeStat, null, 'CrimeStat 0 shows nothing');
  }
});

test('the other page\'s dots show beside the tabs: new events and open contracts seen from Live', () => {
  assert.equal(otherPageBadge('live', tabBadges(base)), null);
  // On Live (tab Now): newer events and one more open contract than last seen.
  const events = [{ seq: 1, kind: 'spawned' as const }, { seq: 2, kind: 'vehicle_destroyed' as const }];
  const b = tabBadges({ ...base, events, eventsSeen: 1, openContracts: 2, openSeen: 1 });
  const o = otherPageBadge('live', b)!;
  assert.equal(o.page, 'missions');
  assert.equal(o.label, 'Missions & stats');
  assert.equal(o.dot, b.events.dot, 'the strongest dot');
  assert.match(o.hint, /^Missions: 2 open contracts, new since you last looked; Session: 1 new since you last looked$/);
  // Its own page's dots are not repeated: cockpit warnings on Live stay on Now (shown there anyway).
  assert.equal(otherPageBadge('live', tabBadges({ ...base, tab: 'actions', warnings: 1 })), null);
  // From Missions & stats, cockpit warnings point back to Live.
  const m = otherPageBadge('missions', tabBadges({ ...base, tab: 'missions', warnings: 1 }))!;
  assert.deepEqual([m.page, m.dot, m.hint], ['live', 'destructive', 'Now: 1 warning in the cockpit']);
  const tabs = readFileSync(new URL('../src/components/telemetry/TelemetryTabs.svelte', import.meta.url), 'utf8');
  // The link is outside the tab list (only tabs inside a tablist).
  assert.match(tabs, /<\/div>\s*\{#if other && onother\}/);
});
