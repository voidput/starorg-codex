import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { createNavMock } from '../src/lib/contract/mock-nav.ts';
import type { NavDaylight, NavRow } from '../src/lib/contract/nav.ts';
import { bearingText, groups, isPaste, leftText, localTime, metres, span, spotAt, ticks } from '../src/lib/daylight.ts';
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
  assert.equal(game(false), 'wikelo');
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
