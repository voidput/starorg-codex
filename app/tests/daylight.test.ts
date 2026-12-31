import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { createNavMock } from '../src/lib/contract/mock-nav.ts';
import type { NavDaylight, NavRow } from '../src/lib/contract/nav.ts';
import { GUIDE, arrivedPlace, bearingText, correctionText, fixText, groups, isPaste, leftText, localTime, metres, span, spotAt, ticks } from '../src/lib/daylight.ts';
import { openRequestOf } from '../src/lib/openlink.ts';
import { isScreen, navGroups, navItems } from '../src/lib/nav.ts';

const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8')) as { nav_daylight: NavDaylight; nav_daylight_places: NavDaylight };
const v = samples.nav_daylight;
const DAY = v.day_ms;

test('the page says what Rust said at that moment, in its order', () => {
  for (const x of [v, samples.nav_daylight_places]) {
    const g = groups(x, x.at_ms);
    assert.deepEqual([...g.light, ...g.dark].map((s) => [s.name, s.light, s.rise_ms, s.set_ms]), x.rows.map((r) => [r.name, r.light, r.rise_ms, r.set_ms]));
  }
});

test('it goes on by itself: light turns to dark at sunset, and a day later all is the same', () => {
  const r = v.rows.find((x) => x.light)!;
  assert.ok(spotAt(r, r.set_ms! - 1000, DAY).light);
  const after = spotAt(r, r.set_ms! + 1000, DAY);
  assert.ok(!after.light);
  assert.equal(after.at, r.rise_ms);
  const later = spotAt(r, v.at_ms + 7 * DAY, DAY);
  assert.equal(later.left, spotAt(r, v.at_ms, DAY).left);
  assert.equal(localTime(r, v.at_ms, v.at_ms + 7 * DAY, DAY), localTime(r, v.at_ms, v.at_ms, DAY));
});

test('the bar covers half a day in one or two parts', () => {
  for (const r of v.rows) {
    const { lit, light } = spotAt(r, v.at_ms, DAY);
    assert.equal(lit.length, light ? 2 : 1);
    assert.ok(Math.abs(lit.reduce((n, [a, b]) => n + b - a, 0) - 0.5) < 0.01);
  }
});

test('words', () => {
  assert.deepEqual([span(59_000), span(36 * 60_000 + 59_000), span(3_600_000), span(DAY)], ['under 1 min', '36 min', '1 h', '2 h 28 min']);
  const pole = { ...v.rows[0]!, rise_ms: null, set_ms: null } as NavRow;
  assert.equal(leftText(spotAt({ ...pole, light: true }, 0, DAY)), 'Always light');
  assert.equal(leftText(spotAt({ ...pole, light: false }, 0, DAY)), 'Always dark');
  assert.deepEqual(groups(null, 0), { light: [], dark: [] });
  assert.ok(ticks(v.at_ms, DAY).length >= 3 && ticks(v.at_ms, 50 * 3_600_000).length < 30);
});

test('Navigation shows in the Game data group while it is on, with Live telemetry off too', () => {
  const game = (nav: boolean) => navGroups(false, false, { devices: false, nav, without: [] }).find((g) => g.id === 'data')?.items.at(-1)?.id;
  assert.equal(game(true), 'nav');
  assert.equal(game(false), 'timers');
  assert.ok(isScreen('nav') && !navItems(true, true).some((i) => i.id === 'nav'));
});

test('the mock: refused while off', () => {
  const fail = (c: string, m: string): never => { throw new Error(`${c}: ${m}`); };
  const req = { body: 'Nyx1', what: 'regions', text: 'desert' };
  assert.throws(() => createNavMock(samples, null, fail).handlers.nav_daylight({ req }), /is off/);
  assert.equal(createNavMock(samples, 'on', fail).handlers.nav_daylight({ req }).total, 1);
});

test('the one box tells a link and a position from a search', () => {
  const link = `starorg-codex://nav/go?v=1&body=Nyx1&loc=1,2,3&n=${'%20a'.repeat(79)}`;
  assert.ok(isPaste(link) && isPaste('Coordinates: x:-1.5 y:2 z:3'));
  assert.ok(!isPaste('desert') && !isPaste('x: y: z:') && !isPaste(''));
  assert.deepEqual(openRequestOf({ screen: 'navigation', q: link }), { screen: 'nav', q: link }, 'a long link arrives whole');
  assert.deepEqual([metres(850), metres(4200), metres(1_240_000)], ['850 m', '4.2 km', '1,240 km']);
  assert.deepEqual([bearingText(74), bearingText(359.7), bearingText(null)], ['bearing 074 (east)', 'bearing 000 (north)', '']);
});

test('the guidance page: the age of the position, a correction, every clipboard state', () => {
  assert.equal(fixText(0, 'fix', 20_400), 'Position read 20 s ago');
  assert.equal(fixText(0, 'estimate', 185_000), 'Position read 3 min ago, worked out since from your heading and speed');
  assert.match(fixText(5000, 'poor', 0), /^Position read 0 s ago, too old/);
  assert.deepEqual([correctionText(0.14), correctionText(-0.342)], ['0.14° further round', '0.34° back']);
  assert.deepEqual(Object.keys(GUIDE.clipboard).sort(), ['missing', 'off', 'reading', 'waiting']);
});

test('the mock guides: a destination, a line, then "I am here"', () => {
  const fail = (c: string, m: string): never => { throw new Error(`${c}: ${m}`); };
  const h = createNavMock(samples, 'on', fail).handlers;
  const dest = { body: 'Nyx1', name: 'Somewhere', loc: [1, 2, 3] as [number, number, number] };
  assert.equal(h.nav_live().step, 'pick');
  assert.equal(h.nav_go({ req: { dest } }).step, 'locate');
  assert.throws(() => h.nav_here({ req: dest }), /Stand still/);
  assert.equal(h.nav_fix({ req: { text: 'x:1 y:2 z:3', body: 'Nyx1' } }).step, 'fly');
  assert.equal(h.nav_here({ req: dest }).corrections.length, 1);
  assert.equal(h.nav_forget({ req: { correction: 'Nyx1' } }).corrections.length, 0);
  assert.equal(h.nav_forget({ req: { correction: null } }).you, null);
});

test('I am here stays for the place just arrived at, and for no other', () => {
  const dest = { body: 'Nyx1', name: 'Synthetic Outpost', loc: [1, 2, 3] as [number, number, number] };
  assert.equal(arrivedPlace({ dest: null, arrived: 'Synthetic Outpost' }, dest), dest);
  assert.equal(arrivedPlace({ dest: null, arrived: 'Another' }, dest), null);
  assert.equal(arrivedPlace({ dest: null, arrived: null }, dest), null, 'ended by hand');
  assert.equal(arrivedPlace({ dest, arrived: null }, dest), null, 'still on the way');
  assert.equal(arrivedPlace({ dest: null, arrived: 'Synthetic Outpost' }, null), null);
});
