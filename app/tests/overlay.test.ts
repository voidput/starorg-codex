// The stream overlay page (docs/plans/specs/obs-overlay.md): URL options against the shared
// fixture (Rust runs the same one), the widgets' items, alert cards, the page's own reconnect
// loop and build reload, and source checks (no contract client, no command, no store but its
// own, no markup injection, no OBS API, no costly CSS), plus the bundle budget when a build is
// there. Synthetic values only. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { gzipSync } from 'node:zlib';
import { parseOptions, overlayIdOf } from '../src/lib/overlay/options.ts';
import { overlayBarItems, overlayBarTitle, overlayBarExtras, overlayMissionView, overlaySessionItems, SESSION_IDS } from '../src/lib/overlay/items.ts';
import { addCard, liveCards, MAX_CARDS, type Card } from '../src/lib/overlay/cards.ts';
import { fitScale, overlayShapeKey, type ShapeInput } from '../src/lib/overlay/fit.ts';
import { openOverlayStream, reconnectDelay, shouldReload, SILENCE_MS, type EventSourceLike } from '../src/lib/overlay/stream.ts';
import { dash, dashMid, faceArcs, faceHits, makerFrame, newShip, nextMaker, nextPeak, polar, qtRing, shieldFaces, showLowMark, speedFull, systemChips, levelTone, framePos } from '../src/lib/overlay/graphic.ts';
import { makerOfClass } from '../src/lib/makerTheme.ts';
import type { BarData } from '../src/lib/overlay/types.ts';
import { AnswerOrder, PendingNumbers, cosmeticNumber, cosmeticsValid, CORNER_OPTIONS, emptyApplies, footApplies, NUMBER_FIELDS, overlayBadge, overlayUrl, PRIVACY_SWITCHES, THEME_OPTIONS, STALE_OPTIONS } from '../src/lib/overlayCard.ts';
import { COSMETIC_RANGE, CORNERS, STALE, THEMES } from '../src/lib/overlay/options.ts';
import { createOverlayMock, overlayMockFor, OVERLAY_NOT_AVAILABLE, OVERLAY_SETTING_REFUSED } from '../src/lib/contract/mock-overlay.ts';
import type { OverlayStatus } from '../src/lib/contract/overlay.ts';
import { overlaySteps, soundAlert } from '../src/lib/overlay/sound.ts';
import type { AlertData } from '../src/lib/overlay/types.ts';
import { allowSpeech, canSpeak } from '../src/lib/alertSound.ts';
import { obsPortValue, obsSourceName } from '../src/lib/overlayCard.ts';
import { OBS_SOURCE_PREFIX } from '../src/lib/contract/mock-overlay.ts';

const fixture = JSON.parse(readFileSync(new URL('../../fixtures/overlay-url-options.json', import.meta.url), 'utf8'));

test('URL options follow the shared fixture', () => {
  for (const c of fixture.cases) assert.deepEqual(parseOptions(c.url, fixture.saved), c.want, c.name);
});

test('the overlay id comes from the exact path', () => {
  assert.equal(overlayIdOf('/o/ship-bar'), 'ship-bar');
  assert.equal(overlayIdOf('/o/custom-3'), 'custom-3');
  for (const p of ['/o/', '/o/ship-bar/', '/o/../x', '/x/ship-bar', '/o/a/b']) assert.equal(overlayIdOf(p), null, p);
});

const ship: BarData = { mode: 'ship', class: 'Arrow', seat_pilot: true, speed: 212, g: 2.3, hull: 0.25, shield: 0.6, hydrogen: 0.5, quantum_fuel: 0.1, qt_state: 'traveling', qt_eta_s: 95, health: 0.8, oxygen: 0.9, shield_faces: [0.9, 0.5, 0.05, 1], shield_off: false, qt_spool: 1, systems: { pwr: 'nominal', shld: 'major' } };

test('bar items: the glance bar marks, G and H2 added, QT only while travelling', () => {
  const items = overlayBarItems(ship, false);
  assert.deepEqual(items.map((i) => i.id), ['speed', 'g', 'hull', 'shield', 'hydrogen', 'quantum_fuel', 'qt']);
  const by = Object.fromEntries(items.map((i) => [i.id, i]));
  assert.equal(by.speed!.text, '212 m/s');
  assert.equal(by.g!.text, '2.3');
  assert.equal(by.hull!.low, true);
  assert.equal(by.hull!.text, '25% LOW');
  assert.equal(by.shield!.low, false);
  assert.equal(by.quantum_fuel!.low, true);
  assert.equal(by.qt!.text, '1:35');
  assert.equal(overlayBarItems({ ...ship, qt_state: 'idle' }, false).some((i) => i.id === 'qt'), false);
  // Off the pilot seat: fuel unknown, no bar.
  const gunner = overlayBarItems({ ...ship, seat_pilot: false, hydrogen: null, quantum_fuel: null }, false);
  assert.equal(gunner.find((i) => i.id === 'hydrogen')!.text, 'unknown');
  assert.equal(gunner.find((i) => i.id === 'hydrogen')!.bar, null);
  // On foot: hidden unless shown; away: nothing.
  const foot: BarData = { ...ship, mode: 'foot', class: null };
  assert.deepEqual(overlayBarItems(foot, false), []);
  assert.deepEqual(overlayBarItems(foot, true).map((i) => i.id), ['health', 'oxygen']);
  assert.deepEqual(overlayBarItems({ ...ship, mode: 'away' }, true), []);
  assert.deepEqual(overlayBarItems(null, true), []);
});

test('a part of the bar keeps only its own items, and nothing on foot', () => {
  assert.deepEqual(overlayBarItems(ship, false, 'shields').map((i) => i.id), ['shield']);
  assert.deepEqual(overlayBarItems(ship, false, 'hull_fuel').map((i) => i.id), ['hull', 'hydrogen', 'quantum_fuel']);
  assert.deepEqual(overlayBarItems(ship, false, 'speed').map((i) => i.id), ['speed', 'g', 'qt']);
  assert.deepEqual(overlayBarItems({ ...ship, mode: 'foot' }, true, 'hull_fuel'), []);
});

test('graphic: four shield faces sit on their own side of the ship, other counts read F1..Fn, a bubble is one ring', () => {
  assert.deepEqual(faceArcs(1), [{ start: 0, end: 360, mid: 0, label: 'ALL' }]);
  const four = faceArcs(4);
  assert.deepEqual(four.map((a) => [a.label, a.mid]), [['Front', 0], ['Back', 180], ['Left', 270], ['Right', 90]]);
  assert.ok(polar(50, 50, 40, four[2]!.mid)[0] < 50, 'the third face is drawn on the left');
  assert.deepEqual(faceArcs(2).map((a) => [a.label, a.mid]), [['F1', 0], ['F2', 180]]);
  for (const a of four) assert.ok(a.end - a.start < 90 && a.end > a.start, 'a gap between faces');
  assert.deepEqual(faceArcs(0), []);
  // No face sent: the total as a bubble; emitters off: no level at all.
  assert.deepEqual(shieldFaces({ shield: 0.4, shield_faces: [], shield_off: false }).faces, [0.4]);
  assert.deepEqual(shieldFaces({ shield: 0.4, shield_faces: [0.5, 0.3], shield_off: true }), { faces: [null, null], total: null, off: true });
  assert.equal(shieldFaces({ shield: 0.4, shield_faces: Array(12).fill(1), shield_off: false }).faces.length, 8);
  // An old page's bar without the graphic keys reads as the total alone.
  assert.deepEqual(shieldFaces({ shield: 0.4 } as BarData).faces, [0.4]);
});

test('graphic: a face fills from its middle; a bubble ring from the top', () => {
  // pathLength 100: no dash, a gap of half the empty part, the fill, then the rest empty.
  assert.equal(dashMid(0.5), '0 25.0 50.0 100');
  assert.equal(dashMid(0.05), '0 47.5 5.0 100', 'a weak face is a short stroke in its middle');
  assert.equal(dashMid(1), '0 0.0 100.0 100');
  assert.equal(dashMid(null), '0 50.0 0.0 100');
  assert.equal(dashMid(3), '0 0.0 100.0 100', 'clamped');
  assert.equal(dash(0.25), '25.0 100');
});

test('graphic: the hull low notch only near the low mark', () => {
  assert.equal(showLowMark(0.82, 0.3), false, 'a healthy hull draws no red mark');
  assert.equal(showLowMark(0.45, 0.3), true);
  assert.equal(showLowMark(0.1, 0.3), true);
  assert.equal(showLowMark(null, 0.3), false);
});

test('graphic: a face that drops flashes; tones by the low mark', () => {
  assert.deepEqual(faceHits([0.9, 0.5], [0.85, 0.49]), [true, false]);
  assert.deepEqual(faceHits([0.9], [0.5, 0.5]), [false, false], 'another face count is no hit');
  assert.deepEqual(faceHits([null], [0.1]), [false]);
  assert.equal(levelTone(0.05, 0.1), 'danger');
  assert.equal(levelTone(0.3, 0.1), 'warn');
  assert.equal(levelTone(0.8, 0.1), 'ok');
  assert.equal(levelTone(null, 0.1), 'off');
});

test('graphic: relative speed scale, quantum ring, system chips', () => {
  assert.equal(speedFull(0), 300);
  assert.equal(speedFull(1234), 1300);
  assert.equal(nextPeak(200, -450), 450);
  assert.equal(nextPeak(200, null), 200);
  // The speed scale restarts for a new ship: another class, or boarding (elements get no class).
  assert.equal(newShip(null, { mode: 'ship', class: null }), true);
  assert.equal(newShip({ mode: 'ship', class: 'Arrow' }, { mode: 'ship', class: 'Arrow' }), false);
  assert.equal(newShip({ mode: 'ship', class: 'Arrow' }, { mode: 'ship', class: 'Gladius' }), true);
  assert.equal(newShip({ mode: 'foot', class: null }, { mode: 'ship', class: null }), true);
  assert.equal(newShip({ mode: 'ship', class: null }, { mode: 'ship', class: null }), false);
  assert.deepEqual(qtRing(ship), { fill: 1, word: 'QT', eta: '1:35' });
  assert.deepEqual(qtRing({ qt_state: 'aligning', qt_spool: 0.4, qt_eta_s: null }), { fill: 0.4, word: 'ALIGN', eta: null });
  // The spool fill is cut to whole percent: never a full ring before the spool is done.
  assert.equal(qtRing({ qt_state: 'idle', qt_spool: 0.996, qt_eta_s: null })!.fill, 0.99);
  assert.equal(qtRing({ qt_state: 'aligning', qt_spool: 1, qt_eta_s: null })!.fill, 1);
  assert.equal(qtRing({ qt_state: 'aligning', qt_spool: 0.29, qt_eta_s: null })!.fill, 0.29);
  assert.equal(qtRing({ qt_state: 'idle', qt_spool: 0, qt_eta_s: null }), null);
  assert.equal(qtRing({ qt_state: 'off', qt_spool: 1, qt_eta_s: null }), null);
  assert.deepEqual(
    systemChips(ship).map((c) => [c.key, c.tone]),
    [
      ['pwr', 'ok'],
      ['shld', 'danger'],
    ],
  );
  assert.deepEqual(systemChips({ systems: { radr: 'major' } as never }), [], 'only the served lamps');
  assert.deepEqual(systemChips({} as BarData), []);
});

test('graphic: the maker frame follows the served word, kept through no ship, gone when not served', () => {
  assert.equal(nextMaker('drake', undefined), null, 'not served (default accent): no maker');
  assert.equal(nextMaker(null, 'drake'), 'drake');
  assert.equal(nextMaker('drake', null), 'drake', 'no ship keeps the last one');
  assert.equal(nextMaker('drake', 'other'), 'other');
  assert.equal(makerFrame('other', 'hud'), null);
  assert.equal(makerFrame(null, 'hud'), null);
  const d = makerFrame('drake', 'hud')!;
  assert.equal(d.border, 'brackets-dots');
  assert.equal(d.line, '#E59A3C');
  assert.match(d.glass!, /^#C47412[0-9a-f]{2}$/);
  assert.notEqual(makerFrame('rsi', 'light')!.line, '#C3E4FF', 'darker on the light theme');
  assert.equal(framePos('bl'), 'left');
  assert.equal(framePos('tr'), 'right');
  assert.equal(framePos('bottom'), 'center');
});

test('maker of a ship class follows the shared fixture (Rust runs it too)', () => {
  const f = JSON.parse(readFileSync(new URL('./fixtures/maker-classes.json', import.meta.url), 'utf8')) as { cases: [string, string | null][] };
  for (const [cls, want] of f.cases) assert.equal(makerOfClass(cls), want, cls);
});

test('bar title is the class or the switched-on ship name; extras only when served', () => {
  assert.equal(overlayBarTitle(ship), 'Arrow');
  assert.equal(overlayBarTitle({ ...ship, ship_name: 'Lucky' }), 'Lucky');
  assert.equal(overlayBarTitle({ ...ship, class: null }), null);
  assert.deepEqual(overlayBarExtras(ship), []);
  assert.deepEqual(overlayBarExtras({ ...ship, place: 'Area18', qt_destination: 'Baijini Point', crime_stat: 2 }), ['Area18', 'QT to Baijini Point', 'CrimeStat 2']);
});

test('session items: pinned ids, unknown never 0, kills only when served, no wallet', () => {
  const s = { played_s: 3725, deaths: 0, ships_lost: null, missions_done: 3, missions_accepted: 4, earned: 55000, net: -1200, partial: false };
  const items = overlaySessionItems(s);
  assert.deepEqual(items.map((i) => i.id), ['played', 'deaths', 'ships_lost', 'earned', 'net', 'missions_done']);
  for (const i of items) assert.ok((SESSION_IDS as readonly string[]).includes(i.id));
  const by = Object.fromEntries(items.map((i) => [i.id, i.text]));
  assert.equal(by.deaths, '0');
  assert.equal(by.ships_lost, 'unknown');
  assert.equal(by.net, '−1,200 aUEC');
  assert.equal(by.earned, '55,000 aUEC');
  assert.ok(overlaySessionItems({ ...s, kills: 4 }).some((i) => i.id === 'kills'));
  // Earnings off: the keys are absent, so no row.
  const { earned: _e, net: _n, ...off } = s;
  assert.deepEqual(overlaySessionItems(off).map((i) => i.id), ['played', 'deaths', 'ships_lost', 'missions_done']);
  assert.equal(JSON.stringify(items).includes('balance'), false);
});

test('mission view: progress, time left, rewards; nothing tracked is null', () => {
  const now = 1_000_000;
  const v = overlayMissionView({ tracked: true, title: 'Contract', done: 2, total: 5, ends_at_ms: now + 95_000, reward_auec: 12500, blueprint_count: 1 }, now)!;
  assert.equal(v.title, 'Contract');
  assert.equal(v.progress, '2 / 5');
  assert.equal(v.left, '1:35');
  assert.equal(v.rewards, '12,500 aUEC · 1 blueprint');
  assert.equal(overlayMissionView({ tracked: true, ends_at_ms: now - 5 }, now)!.left, '0:00');
  assert.equal(overlayMissionView({ tracked: false }, now), null);
  assert.equal(overlayMissionView(null, now), null);
});

test('alert cards: at most 3, newest first, a repeat folds into "x2", expired ones leave', () => {
  const a = (seq: number, rule: string) => ({ seq, rule, severity: 'warn' as const, title: rule, ttl_ms: 6000 });
  let cards = addCard([], a(1, 'hull_low'), 0);
  cards = addCard(cards, a(2, 'hull_low'), 1000);
  assert.equal(cards.length, 1);
  assert.equal(cards[0]!.count, 2);
  assert.equal(cards[0]!.seq, 1, 'a folded card keeps its key');
  for (let i = 0; i < 5; i++) cards = addCard(cards, a(10 + i, `r${i}`), 2000 + i);
  assert.equal(cards.length, MAX_CARDS);
  assert.equal(cards[0]!.rule, 'r4');
  assert.equal(liveCards(cards, 2000 + 6000 + 10).length, 0);
  // A burst sent oldest first (as the app sends it) leaves the newest nearest the corner.
  let burst: Card[] = [];
  for (const seq of [21, 22, 23, 24, 25]) burst = addCard(burst, a(seq, `b${seq}`), 3000);
  assert.deepEqual(
    burst.map((c) => c.seq),
    [25, 24, 23],
  );
  // Outside the fold window a repeat is its own card.
  const later = addCard(addCard([], a(1, 'x'), 0), a(2, 'x'), 20_000);
  assert.equal(later.length, 2);
});

test('fit to the box: the asked scale when it fits, else the largest that does, never below half', () => {
  const root = () => {
    const el = { k: 0, style: { setProperty: (_: string, v: string) => (el.k = Number(v)) } };
    return el;
  };
  const run = (asked: number, limit: number) => {
    const el = root();
    const k = fitScale(el as unknown as HTMLElement, asked, () => el.k <= limit);
    assert.equal(el.k, k, 'the scale returned is the one set');
    return k;
  };
  assert.equal(run(1, 5), 1);
  const k = run(2, 1.3);
  assert.ok(k <= 1.3 && k > 1.25, `${k}`);
  assert.equal(run(2, 0.2), 1, 'never below half the asked scale');
});

test('fit: bars of the same shape keep one key (one measure), a shape change makes a new one', () => {
  const base: ShapeInput = { cosmetics: null, shape: 'row', many: false, drawn: true, border: null, bar: ship, mission: null, session: false, cards: 0 };
  const key = (b: Partial<BarData>) => overlayShapeKey({ ...base, bar: { ...ship, ...b } });
  const first = key({});
  // Ten bars that only move values: one key, so the page's fit effect does not run again.
  const keys = new Set(Array.from({ length: 10 }, (_, i) => key({ speed: 200 + i, hull: 0.25 - i / 100, shield_faces: [0.9 - i / 100, 0.5, 0.4, 0.3], g: 1 + i / 10 })));
  assert.deepEqual([...keys], [first]);
  // What changes the boxes does change it.
  assert.notEqual(key({ quantum_fuel: 0.5 }), first, 'a LOW tag goes');
  assert.notEqual(key({ qt_state: 'idle' }), first, 'the quantum ring goes');
  assert.notEqual(key({ speed: 1200 }), first, 'one more digit');
  assert.notEqual(key({ shield_faces: [0.5, 0.5] }), first, 'another face count');
  assert.notEqual(overlayShapeKey({ ...base, cards: 1 }), overlayShapeKey(base), 'an alert card');
  // The page's effect reads only the key (a new bar object would re-run it otherwise).
  const app = readFileSync(new URL('../src/OverlayApp.svelte', import.meta.url), 'utf8');
  const effect = app.slice(app.indexOf('$effect(() => {'), app.indexOf('</script>'));
  assert.ok(!/overlay\.(bar|mission|session|cards)/.test(effect), 'the fit effect reads no store value directly');
  assert.match(effect, /void shapeKey;/);
});

/** A stand-in browser: sources it opened and timers it set, run by hand. */
function fakeBrowser() {
  const sources: (EventSourceLike & { fire(name: string, data: string): void; fail(closed: boolean): void; closed: boolean })[] = [];
  let timers: { f: () => void; ms: number; id: number }[] = [];
  let next = 1;
  return {
    sources,
    timers: () => timers,
    deps: {
      open() {
        const ls = new Map<string, (e: { data: string }) => void>();
        const s = {
          readyState: 0,
          closed: false,
          onerror: null as ((e: unknown) => void) | null,
          addEventListener: (n: string, f: (e: { data: string }) => void) => void ls.set(n, f),
          close() {
            this.closed = true;
            this.readyState = 2;
          },
          fire: (n: string, data: string) => ls.get(n)?.({ data }),
          fail(closed: boolean) {
            if (closed) this.readyState = 2;
            this.onerror?.({});
          },
        };
        sources.push(s);
        return s;
      },
      setTimeout(f: () => void, ms: number) {
        const id = next++;
        timers.push({ f, ms, id });
        return id;
      },
      clearTimeout(id: unknown) {
        timers = timers.filter((t) => t.id !== id);
      },
    },
    /** Runs the earliest timer with this delay. */
    run(ms: number) {
      const t = timers.find((x) => x.ms === ms);
      assert.ok(t, `a ${ms} ms timer is set`);
      timers = timers.filter((x) => x !== t);
      t.f();
    },
  };
}

test('the page reconnects on its own: closed for good, silence, back off to 10 s', () => {
  const b = fakeBrowser();
  const seen: string[] = [];
  const h = {
    hello: () => seen.push('hello'),
    config: () => seen.push('config'),
    state: (l: string) => seen.push(`state:${l}`),
    bar: () => seen.push('bar'),
    alert: () => seen.push('alert'),
    mission: () => seen.push('mission'),
    session: () => seen.push('session'),
    connected: (on: boolean) => seen.push(on ? 'up' : 'down'),
  };
  const st = openOverlayStream('/o/ship-bar/events', h, b.deps);
  assert.equal(b.sources.length, 1);
  b.sources[0]!.fire('hello', '{"v":1,"build":"x","overlay":{"id":"ship-bar","widgets":["bar"],"cosmetics":{}}}');
  b.sources[0]!.fire('state', '{"link":"streaming"}');
  b.sources[0]!.fire('bar', 'not json');
  assert.deepEqual(seen, ['up', 'hello', 'state:streaming']);
  // A dropped connection the browser retries itself: no new source.
  b.sources[0]!.fail(false);
  assert.equal(b.sources.length, 1);
  // Closed for good (a 503 or 404): a new source after 2 s, then 4 s, 8 s, 10 s.
  b.sources[0]!.fail(true);
  b.run(reconnectDelay(0));
  assert.equal(b.sources.length, 2);
  b.sources[1]!.fail(true);
  b.run(4000);
  b.sources[2]!.fail(true);
  b.run(8000);
  b.sources[3]!.fail(true);
  b.run(10_000);
  assert.equal(b.sources.length, 5);
  // An event resets the back-off; 35 s of nothing (not even `beat`) restarts.
  b.sources[4]!.fire('beat', '{}');
  b.run(SILENCE_MS);
  assert.equal(b.sources[4]!.closed, true);
  b.run(2000);
  assert.equal(b.sources.length, 6);
  st.stop();
  assert.equal(b.sources[5]!.closed, true);
  assert.equal(b.timers().length, 0);
});

test('a new build reloads the page once, never twice for the same build', () => {
  const store = new Map<string, string>();
  const s = { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => void store.set(k, v) };
  assert.equal(shouldReload(null, 'a', s), false, 'the first hello sets the build');
  assert.equal(shouldReload('a', 'a', s), false);
  assert.equal(shouldReload('a', 'b', s), true);
  assert.equal(shouldReload('a', 'b', s), false, 'already reloaded for b');
  assert.equal(shouldReload('b', 'c', null), true);
});

// ---- Source checks -------------------------------------------------------------------------

const root = new URL('../src/', import.meta.url);
const read = (p: string) => readFileSync(new URL(p, root), 'utf8');
const OVERLAY_FILES = ['overlay.ts', 'OverlayApp.svelte', 'overlay.css', ...readdirSync(new URL('lib/overlay/', root)).map((f) => `lib/overlay/${f}`), ...readdirSync(new URL('components/overlay/', root)).map((f) => `components/overlay/${f}`)];

/** Every file the overlay entry reaches through relative and `@/` imports. */
function closure(): Set<string> {
  const seen = new Set<string>();
  const walk = (p: string) => {
    if (seen.has(p)) return;
    seen.add(p);
    const text = read(p);
    for (const m of text.matchAll(/(?:import|export)\s[^'"]*?from\s+'([^']+)'|import\s+'([^']+)'/g)) {
      const spec = m[1] ?? m[2]!;
      // Type-only imports are erased from the bundle.
      if (/^(import|export) type\s/.test(m[0])) continue;
      if (!spec.startsWith('.') && !spec.startsWith('@/')) continue;
      const base = spec.startsWith('@/') ? spec.slice(2) : new URL(spec, new URL(p, root)).pathname.slice(new URL(root).pathname.length);
      const cands = [base, `${base}.ts`, `${base}.svelte.ts`, `${base}/index.ts`];
      const hit = cands.find((c) => existsSync(new URL(c, root)) && statSync(new URL(c, root)).isFile());
      if (hit) walk(hit);
    }
  };
  walk('overlay.ts');
  return seen;
}

test('the overlay page reaches no contract client, command, Tauri API or other store', () => {
  const files = closure();
  for (const f of files) {
    assert.ok(!f.startsWith('lib/contract/'), `${f}: no contract code in the overlay`);
    assert.ok(!f.startsWith('lib/stores/'), `${f}: no app store in the overlay`);
    const t = read(f);
    assert.ok(!t.includes('@tauri-apps/'), `${f}: no Tauri API`);
    assert.ok(!/\binvoke\(|\bcall\(/.test(t), `${f}: no command`);
  }
  assert.ok(files.has('lib/overlay/state.svelte.ts'), 'its own store');
  assert.ok(files.has('lib/overlay/stream.ts'));
});

test('no markup injection, no OBS API, no write route, no fast timer', () => {
  for (const f of OVERLAY_FILES) {
    const t = read(f);
    assert.ok(!t.includes('{@html'), `${f}: text only`);
    assert.ok(!t.includes('obsstudio'), `${f}: no OBS API`);
    assert.ok(!/method:\s*'(POST|PUT|DELETE)'/.test(t), `${f}: GET only`);
    assert.ok(!t.includes('requestAnimationFrame'), `${f}: no frame loop`);
    for (const m of t.matchAll(/setInterval\([^,]+,\s*(\d+)\)/g)) assert.ok(Number(m[1]) >= 1000, `${f}: setInterval under 1 s`);
    assert.ok(!t.includes('localStorage'), `${f}: nothing kept beyond the page`);
  }
});

test('overlay CSS: transparent root, no filter, blur, infinite animation or size transition', () => {
  // Until nothing changes: one pass can leave a comment opener put together from two halves.
  const code = (f: string) => {
    let t = read(f);
    for (let prev = ''; prev !== t; ) {
      prev = t;
      t = t.replace(/\/\*[\s\S]*?\*\//g, '').replace(/<!--[\s\S]*?-->/g, '');
    }
    return t;
  };
  for (const f of OVERLAY_FILES.filter((x) => x.endsWith('.css') || x.endsWith('.svelte'))) {
    const t = code(f);
    assert.ok(!/(^|[^-])filter\s*:/.test(t), `${f}: no filter`);
    assert.ok(!/backdrop-filter|blur\(/.test(t), `${f}: no blur`);
    assert.ok(!/infinite/.test(t), `${f}: no infinite animation`);
    for (const m of t.matchAll(/transition\s*:\s*([^;]+);/g)) assert.ok(!/width|height|all/.test(m[1]!), `${f}: transition only on opacity and transform`);
  }
  const css = read('overlay.css');
  assert.match(css, /html,\s*body\s*\{\s*background: transparent !important;/);
  assert.ok(!css.includes('prefers-color-scheme'), 'the theme comes from the overlay, never the system');
  assert.ok(!read('overlay.ts').includes("app.css"), 'the app theme is not applied');
  // Motion is finite: every animation has a number of runs (the LOW pulse, the hit flash).
  for (const m of css.matchAll(/animation\s*:\s*([^;]+);/g)) assert.ok(m[1] === 'none !important' || /\s\d+$/.test(m[1]!.trim()), `finite animation: ${m[1]}`);
  assert.match(css, /\[data-anim='off'\]/, 'anim=off stops it');
  // The root's own fade (stale hide/dim) stops too, not only its descendants.
  assert.match(css, /\.ov-root\[data-anim='off'\],\s*\.ov-root\[data-anim='off'\] \*,/);
  assert.match(css, /\.ov-root,\s*\.ov-root \*,\s*\.ov-root \*::after \{ animation: none !important; transition: none !important; \}/);
  // The maker colour never replaces the state colours (fills, arcs, chips): frame lines only.
  assert.ok(!/\[data-maker\][^{]*\{[^}]*--ov-accent\s*:/.test(css), 'the maker accent does not set --ov-accent');
  assert.match(css, /prefers-reduced-motion: reduce/, 'reduced motion stops it');
  // Text at least 14 CSS px at scale 100.
  for (const m of css.matchAll(/font-size:\s*calc\((\d+)px \* var\(--ov-k\)\)/g)) assert.ok(Number(m[1]) >= 14, `font-size ${m[1]}px`);
});

test('the overlay entry is in the Vite build', () => {
  const vite = readFileSync(new URL('../vite.config.ts', import.meta.url), 'utf8');
  assert.match(vite, /overlay: fileURLToPath\(new URL\('\.\/overlay\.html'/);
  assert.match(readFileSync(new URL('../overlay.html', import.meta.url), 'utf8'), /src="\/src\/overlay\.ts"/);
});

test('bundle budget: the overlay closure is at most 120 KB gzip, fonts and voice lines excluded', (t) => {
  const dist = new URL('../dist/', import.meta.url);
  const man = new URL('remote-manifest.json', dist);
  const manPath = existsSync(man) ? man : new URL('.vite/remote-manifest.json', dist);
  if (!existsSync(manPath)) {
    // `npm run test:budget` builds first and sets OVERLAY_BUDGET, so a missing build fails there.
    assert.ok(!process.env.OVERLAY_BUDGET, 'no build to measure');
    return t.skip('no build (npm run build, or npm run test:budget)');
  }
  const m = JSON.parse(readFileSync(manPath, 'utf8')) as Record<string, { file: string; css?: string[]; imports?: string[]; assets?: string[] }>;
  const files = new Set<string>();
  const assets: string[] = [];
  const walk = (k: string) => {
    const e = m[k];
    if (!e || files.has(e.file)) return;
    files.add(e.file);
    for (const c of e.css ?? []) files.add(c);
    assets.push(...(e.assets ?? []));
    for (const i of e.imports ?? []) walk(i);
  };
  walk('overlay.html');
  assert.ok(files.size > 0, 'the manifest has the overlay entry');
  let total = 0;
  for (const f of files) total += gzipSync(readFileSync(new URL(f, dist))).length;
  assert.ok(total <= 120 * 1024, `overlay closure ${Math.round(total / 1024)} KB gzip`);
  // Alert sounds in the overlay play the bundled voice pack lines: they ride along as separate
  // files (served by exact route, fetched only when an alert plays one), outside the budget.
  assert.ok(assets.some((a) => a.endsWith('.ogg')), 'the voice lines are in the overlay closure');
  assert.ok(assets.every((a) => /\.(ogg|woff2?)$/.test(a)), `only voice lines and fonts as assets: ${assets.filter((a) => !/\.(ogg|woff2?)$/.test(a))}`);
});

test('the card waits for an OBS page while listening with none (the stream runs only while one is open)', () => {
  const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));
  const none = samples.overlay_status_no_page;
  assert.equal(none.state, 'listening');
  assert.equal(none.streams, 0);
  assert.deepEqual(overlayBadge(none), { tone: 'info', label: `Listening on 127.0.0.1:${none.port}, waiting for an OBS page` });
  const pages = samples.overlay_status;
  assert.ok(pages.streams > 0);
  assert.deepEqual(overlayBadge(pages), { tone: 'success', label: `Listening on 127.0.0.1:${pages.port}` });
  // No game channel outranks the wait, and the other states keep their words.
  assert.deepEqual(overlayBadge({ ...none, no_channel: true }), { tone: 'warning', label: `Listening on 127.0.0.1:${none.port}, no game channel` });
  assert.deepEqual(overlayBadge(samples.overlay_status_waiting), { tone: 'info', label: 'Waiting for Live telemetry' });
  assert.deepEqual(overlayBadge(samples.overlay_status_port_in_use), { tone: 'warning', label: 'Port in use' });
});

test('the in-browser mock: a shipped build has the overlay, off; `unavailable` is a build without it', () => {
  const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));
  const fail = (code: string, message: string): never => {
    throw new Error(`${code}: ${message}`);
  };
  for (const param of [null, 'bogus']) {
    const { sample, demo } = overlayMockFor(param, samples);
    const st = createOverlayMock(sample, fail, demo).handlers.overlay_status();
    assert.equal(st.available, true, String(param));
    assert.equal(st.enabled, false, String(param));
    assert.equal(st.state, 'off', String(param));
    assert.equal(st.streams, 0, String(param));
    assert.ok(st.views.every((v) => v.connected.pages === 0), String(param));
  }
  const { sample, demo } = overlayMockFor('unavailable', samples);
  assert.equal(demo, null);
  const h = createOverlayMock(sample, fail, demo).handlers;
  assert.equal(h.overlay_status().available, false);
  assert.throws(() => h.overlay_configure(), new RegExp(OVERLAY_NOT_AVAILABLE));
});

const samplesJson = () => JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));

test("cosmetics editor: the ranges are the app's own (views.rs), typed numbers are brought inside", () => {
  const rs = readFileSync(new URL('../src-tauri/src/overlay/views.rs', import.meta.url), 'utf8');
  const valid = /pub fn valid\(&self\) -> bool \{([\s\S]*?)\n {4}\}/.exec(rs)![1]!;
  assert.match(valid, new RegExp(`\\(${COSMETIC_RANGE.w[0]}\\.\\.=${COSMETIC_RANGE.w[1]}\\)\\.contains\\(&self\\.w\\)`));
  assert.match(valid, new RegExp(`\\(${COSMETIC_RANGE.h[0]}\\.\\.=${COSMETIC_RANGE.h[1]}\\)\\.contains\\(&self\\.h\\)`));
  assert.match(valid, new RegExp(`self\\.bg <= ${COSMETIC_RANGE.bg[1]}`));
  assert.equal(COSMETIC_RANGE.bg[0], 0, 'bg is a u8');
  assert.match(valid, new RegExp(`\\(${COSMETIC_RANGE.scale[0]}\\.\\.=${COSMETIC_RANGE.scale[1]}\\)\\.contains\\(&self\\.scale\\)`));
  // The choices are the enums the app accepts.
  const variants = (name: string) => [...new RegExp(`pub enum ${name} \\{([^}]*)\\}`).exec(rs)![1]!.matchAll(/(\w+),/g)].map((m) => m[1]!.toLowerCase());
  assert.deepEqual([...CORNERS], variants('Corner'));
  assert.deepEqual([...THEMES], variants('Theme'));
  assert.deepEqual([...STALE], variants('Stale'));
  assert.deepEqual(CORNER_OPTIONS.map((o) => o.id).sort(), [...CORNERS].sort());
  assert.deepEqual(THEME_OPTIONS.map(([t]) => t), [...THEMES]);
  assert.deepEqual(STALE_OPTIONS.map(([t]) => t), [...STALE]);
  assert.deepEqual(NUMBER_FIELDS.map((f) => f.key), ['w', 'h', 'bg', 'scale']);

  assert.deepEqual(cosmeticNumber('w', '1920'), { value: 1920, clamped: false });
  assert.deepEqual(cosmeticNumber('w', ' 120 '), { value: 120, clamped: false });
  assert.deepEqual(cosmeticNumber('w', '99999'), { value: 3840, clamped: true });
  assert.deepEqual(cosmeticNumber('w', '119'), { value: 120, clamped: true });
  assert.deepEqual(cosmeticNumber('h', '39'), { value: 40, clamped: true });
  assert.deepEqual(cosmeticNumber('h', '2161'), { value: 2160, clamped: true });
  assert.deepEqual(cosmeticNumber('bg', '-5'), { value: 0, clamped: true });
  assert.deepEqual(cosmeticNumber('bg', '100'), { value: 100, clamped: false });
  assert.deepEqual(cosmeticNumber('scale', '49'), { value: 50, clamped: true });
  assert.deepEqual(cosmeticNumber('scale', '150.4'), { value: 150, clamped: true });
  for (const bad of ['', 'abc', '1e3', '12px', '--1', '.']) assert.deepEqual(cosmeticNumber('w', bad), { value: null, clamped: false }, JSON.stringify(bad));
  assert.equal(cosmeticsValid({ w: 120, h: 2160, bg: 100, scale: 300 }), true);
  assert.equal(cosmeticsValid({ w: 119, h: 64, bg: 0, scale: 100 }), false);
  assert.equal(cosmeticsValid({ w: 1280, h: 64, bg: 0, scale: 100.5 }), false);
});

test('the URL with options is built as the app builds it (every Rust sample view)', () => {
  const s = samplesJson().overlay_status as OverlayStatus;
  assert.ok(s.views.length >= 9);
  for (const v of s.views) {
    assert.equal(overlayUrl(s.port, v.id, v.widgets, v.cosmetics, false), v.url, v.id);
    assert.equal(overlayUrl(s.port, v.id, v.widgets, v.cosmetics, true), v.url_with_options, v.id);
    // "On foot" and "No contract" show exactly where the URL carries them.
    assert.equal(footApplies(v.widgets), v.url_with_options.includes('&foot='), v.id);
    assert.equal(emptyApplies(v.widgets), v.url_with_options.includes('&empty='), v.id);
  }
});

test("the in-browser mock: a Look change saves, refuses out of range with the app's words, and Reset undoes it", () => {
  const fail = (code: string, message: string): never => {
    throw new Error(`${code}: ${message}`);
  };
  const { sample, demo } = overlayMockFor('on', samplesJson());
  const h = createOverlayMock(sample, fail, demo).handlers;
  const one = (st: OverlayStatus, id: string) => st.views.find((v) => v.id === id)!;
  const up = (cosmetics: Record<string, unknown>) => h.overlay_view_update({ req: { id: 'mission', widgets: null, cosmetics, privacy: null, alerts: null } as never });
  let st = up({ w: 640, h: 200, corner: 'tr', theme: 'dark', bg: 40, scale: 150, stale: 'dim', empty: 'show' });
  let v = one(st, 'mission');
  assert.equal(v.size, '640 x 200');
  assert.equal(v.changed, true);
  assert.equal(v.url_with_options, 'http://127.0.0.1:8768/o/mission?v=1&w=640&h=200&corner=tr&theme=dark&bg=40&scale=150&stale=dim&style=graphic&anim=on&empty=show');
  assert.equal(v.url, 'http://127.0.0.1:8768/o/mission');
  for (const bad of [{ w: 119 }, { h: 2161 }, { bg: 101 }, { scale: 301 }, { nope: 1 }]) {
    assert.throws(() => up(bad), (e: unknown) => e instanceof Error && e.message.includes(OVERLAY_SETTING_REFUSED), JSON.stringify(bad));
  }
  assert.equal(one(h.overlay_status(), 'mission').size, '640 x 200', 'a refused change keeps the saved values');
  st = h.overlay_view_reset({ req: { id: 'mission' } } as never);
  v = one(st, 'mission');
  assert.equal(v.size, '440 x 160');
  assert.equal(v.changed, false);
  assert.equal(v.cosmetics.empty, 'hide');
});

test('honest switches: no handle switch, rewards say blueprints only, Location says what turning it off hides', () => {
  assert.ok(!PRIVACY_SWITCHES.some((p) => p.key === 'own_handle'), 'nothing serves a handle (decision 21)');
  const rewards = PRIVACY_SWITCHES.find((p) => p.key === 'mission_rewards')!;
  assert.match(rewards.hint, /blueprint/);
  assert.match(rewards.hint, /aUEC reward is not shown/);
  assert.match(PRIVACY_SWITCHES.find((p) => p.key === 'location')!.hint, /Off: the mission tracker shows only "Contract"/);
  const card = readFileSync(new URL('../src/components/settings/OverlaySection.svelte', import.meta.url), 'utf8');
  assert.ok(!/own_handle|Your handle'/.test(card.replace(/\/\*[\s\S]*?\*\//g, '')), 'the card offers no handle switch');
  // The Rust side serves no handle and lists none in "Shows" or the warning line.
  const project = readFileSync(new URL('../src-tauri/src/overlay/project.rs', import.meta.url), 'utf8');
  assert.match(project, /reward_auec: None,\n {4}\}\)/, 'no aUEC reward source in the projection');
  assert.match(project, /pub const HANDLE_SERVED: bool = false;/);
});

test('the overlay store applies answers in request order: an older poll or change never overwrites a newer one', () => {
  const o = new AnswerOrder();
  const poll = o.next();
  const change = o.next();
  assert.equal(o.accept(change), true, 'the change answers first');
  assert.equal(o.accept(poll), false, 'the poll that left before it is dropped');
  const a = o.next();
  const b = o.next();
  assert.equal(o.accept(a), true, 'an older answer that lands first still shows');
  assert.equal(o.accept(b), true, 'then the newer one');
  assert.equal(o.accept(a), false);
  const store = readFileSync(new URL('../src/lib/stores/overlay.svelte.ts', import.meta.url), 'utf8');
  assert.match(store, /this\.apply\(await p, n\)/);
  assert.match(store, /this\.apply\(s, n\)/);
  assert.match(store, /if \(!this\.order\.accept\(n\)\) return;/);
});

test('the editor sends a number against the last one sent, so typing the old value back still saves', () => {
  const p = new PendingNumbers();
  assert.equal(p.shouldSend('ship-bar', 'w', 1280, 1280), false, 'unchanged');
  assert.equal(p.shouldSend('ship-bar', 'w', 1300, 1280), true);
  p.send('ship-bar', 'w', 1300);
  // Before the answer, the old value typed back is a change.
  assert.equal(p.shouldSend('ship-bar', 'w', 1280, 1280), true);
  assert.equal(p.shouldSend('ship-bar', 'w', 1300, 1280), false, 'the same value twice is sent once');
  assert.equal(p.shouldSend('mission', 'w', 1300, 1280), true, 'per overlay');
  p.send('ship-bar', 'w', 1280);
  p.settled('ship-bar', 'w', 1300);
  assert.equal(p.shouldSend('ship-bar', 'w', 1300, 1300), true, 'an older answer does not settle the newer value');
  p.settled('ship-bar', 'w', 1280);
  assert.equal(p.shouldSend('ship-bar', 'w', 1280, 1280), false, 'settled: back to the saved value');
  p.send('ship-bar', 'h', 99);
  p.clear('ship-bar');
  assert.equal(p.shouldSend('ship-bar', 'h', 64, 64), false, 'Reset clears what was pending');
});

test('the Look section is per overlay: keyed by id, notes cleared on Reset and on picking another', () => {
  const card = readFileSync(new URL('../src/components/settings/OverlaySection.svelte', import.meta.url), 'utf8');
  assert.match(card, /\{#key view\.id\}[\s\S]*<section[\s\S]*<\/section>\s*\{\/key\}/);
  assert.match(card, /onclick=\{\(\) => pick\(v\.id\)\}/);
  assert.match(card, /onclick=\{\(\) => resetView\(view\.id\)\}/);
  assert.match(card, /function clearNotes[\s\S]*numberNote = null;[\s\S]*lookError = null;/);
  assert.match(card, /lookError\.id === view\.id/);
  assert.match(card, /pending\.shouldSend\(id, key, value, saved\)/);
  assert.match(PRIVACY_SWITCHES.find((x) => x.key === 'location')!.hint, /"Player contract"/);
});

// ---- Alert sounds in the overlay -------------------------------------------------------------

const card = (over: Partial<AlertData> = {}): AlertData => ({ seq: 1, rule: 'shields_low', severity: 'warn', title: 'Shields low', ttl_ms: 6000, ...over });

test('overlay sounds: only a card with a sound plays, words never come from the stream, ids are checked', () => {
  assert.equal(soundAlert(card(), 1), null, 'no sound on the card: nothing');
  const a = soundAlert(card({ sound: { tone: 'siren', voice: null, fallback_tone: 'warn', spoken: true } }), 5)!;
  assert.equal(a.plan!.tone, 'siren');
  assert.equal(a.plan!.file, null, 'an own file never plays here');
  // The plan speaks: the card's own title marks it (never spoken; the line or the tone plays).
  assert.equal(a.plan!.speech, 'Shields low');
  assert.equal(a.at_ms, 5);
  assert.equal(soundAlert(card({ sound: { tone: '../x', voice: null, fallback_tone: 'warn', spoken: false } }), 1), null);
  assert.equal(soundAlert(card({ sound: { tone: 'warn', voice: null, fallback_tone: 'Bad Id', spoken: false } }), 1), null);
  const v = soundAlert(card({ sound: { tone: null, voice: { pack: 'butler', rule: 'shields_low' }, fallback_tone: 'warn', spoken: true } }), 1)!;
  assert.deepEqual(v.plan!.voice, { pack: 'butler', rule: 'shields_low' });
  const bad = soundAlert(card({ sound: { tone: 'warn', voice: { pack: 'a/b', rule: 'x' }, fallback_tone: 'warn', spoken: true } }), 1)!;
  assert.equal(bad.plan!.voice, null);
});

test('overlay sounds: full volume, and a spoken alert with no line has its stand-in tone', () => {
  const spoken = soundAlert(card({ severity: 'critical', sound: { tone: null, voice: null, fallback_tone: 'critical', spoken: true } }), 1)!;
  const steps = overlaySteps(spoken);
  assert.equal(steps.length, 1);
  const s = steps[0]!;
  assert.equal(s.kind, 'speech');
  if (s.kind === 'speech') {
    assert.equal(s.fallback, 'critical', 'the stand-in tone when nothing can speak');
    assert.equal(s.volume, 1);
  }
  const toned = overlaySteps(soundAlert(card({ sound: { tone: 'chime', voice: null, fallback_tone: 'warn', spoken: false } }), 1)!);
  assert.deepEqual(toned.map((x) => x.kind), ['tone']);
  // The overlay turns this computer's speech off: no voice is ever used there.
  allowSpeech(false);
  assert.equal(canSpeak(), false);
  allowSpeech(true);
});

test('overlay page: speech off, voice lines loaded, sounds only while the switch is on', () => {
  const app = read('OverlayApp.svelte');
  assert.match(app, /allowSpeech\(false\)/);
  assert.match(app, /overlay\.sound \? soundAlert\(a, now\) : null/);
  assert.match(app, /else player\.stop\(\)/);
  assert.match(read('overlay.ts'), /import '\.\/lib\/voiceAssets';/);
  const files = closure();
  for (const f of ['lib/alertSound.ts', 'lib/soundPlan.ts', 'lib/telemetryAlerts.ts', 'lib/overlay/sound.ts']) assert.ok(files.has(f), `reuses ${f}`);
});

test('the card: the sound switch, its notes, and Add to OBS with the by-hand steps', () => {
  const sec = readFileSync(new URL('../src/components/settings/OverlaySection.svelte', import.meta.url), 'utf8');
  const obs = readFileSync(new URL('../src/components/settings/OverlayObsSetup.svelte', import.meta.url), 'utf8');
  assert.match(sec, /label="Play alert sounds in the overlay"/);
  assert.match(sec, /Control audio via OBS/);
  assert.match(sec, /The app window on this PC plays the same sounds[\s\S]*Mute sounds/);
  assert.match(sec, /<OverlayObsSetup \{view\}/);
  assert.match(obs, /Add to OBS/);
  assert.match(obs, /Copy address/);
  assert.match(obs, /Tools<\/b> &gt; <b>WebSocket Server Settings/);
  assert.match(obs, /\{view\.cosmetics\.w\}[\s\S]*\{view\.cosmetics\.h\}/);
  assert.match(obs, /Tick <b>Control audio via OBS<\/b>/);
  assert.match(obs, /type="password"/);
  // The typed password leaves the field after every call and when another overlay is picked.
  assert.match(obs, /password = '';\n\s*await overlay\.addToObs/);
  assert.match(obs, /shownId = id;\n\s*password = '';/);
  assert.match(sec, /both play every alert/);
  assert.match(obs, /autocomplete="off"/);
  for (const t of [sec, obs]) assert.ok(!t.includes('\u2014'), 'no em dash');
  assert.equal(OBS_SOURCE_PREFIX, 'StarOrg Codex');
  assert.match(obs, /obsSourceName\(view\.id, view\.name\)/);
});

test('Add to OBS: the port is a whole number 1-65535', () => {
  assert.equal(obsPortValue('4455'), 4455);
  assert.equal(obsPortValue(' 4456 '), 4456);
  for (const bad of ['', '0', '65536', '44.5', '-1', 'abc', '123456']) assert.equal(obsPortValue(bad), null, bad);
});

test('the in-browser mock: Add to OBS creates, then updates; a build without the overlay refuses', () => {
  const samples = samplesJson();
  const fail = (code: string, message: string): never => {
    throw new Error(`${code}: ${message}`);
  };
  const { sample, demo } = overlayMockFor('on', samples);
  const h = createOverlayMock(sample, fail, demo).handlers;
  assert.equal(h.overlay_obs_info().port, 4455);
  const first = h.overlay_obs_add({ req: { id: 'alerts', port: 4455, password: 'x', remember: true } });
  assert.ok(first.created && first.info.password_saved);
  const again = h.overlay_obs_add({ req: { id: 'alerts', port: 4455, password: null, remember: true } });
  assert.ok(!again.created && again.message.includes('Updated'));
  // Another overlay gets its own source.
  const other = h.overlay_obs_add({ req: { id: 'ship-bar', port: 4455, password: null, remember: true } });
  assert.ok(other.created && other.source_name !== first.source_name, other.source_name);
  assert.equal(obsSourceName('my-1', '  A\tb\u0007 '), 'StarOrg Codex: A b');
  assert.equal(obsSourceName('my-1', ' '), 'StarOrg Codex: my-1');
  assert.equal([...obsSourceName('x', 'y'.repeat(200))].length, 15 + 64);
  assert.equal(h.overlay_obs_forget().password_saved, false);
  assert.throws(() => h.overlay_obs_add({ req: { id: 'alerts', port: 0, password: null, remember: false } }), /invalid/);
  const off = overlayMockFor('unavailable', samples);
  assert.throws(() => createOverlayMock(off.sample, fail, off.demo).handlers.overlay_obs_info(), new RegExp(OVERLAY_NOT_AVAILABLE));
  // The Rust samples carry the same name and no password.
  assert.equal(samples.overlay_obs_info.source_prefix, OBS_SOURCE_PREFIX);
  // The TS name matches the one Rust gave (`obs::source_name`).
  assert.equal(samples.overlay_obs_added.source_name, obsSourceName('alerts', 'Alert pop-ups'));
  assert.ok(!JSON.stringify(samples.overlay_obs_added).includes('password":"'));
});
