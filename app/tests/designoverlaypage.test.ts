// The overlay design page's model (lib/designer/designOverlay.ts) and its effects
// (lib/designer/partMotion.ts); its lists kept equal to the Rust projection's
// (app/src-tauri/src/designer/overlay_design.rs).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { gzipSync } from 'node:zlib';
import { EMPTY_DESIGN, designLook, designPage, designSlotOf, readCard, readDesignPage, type DesignPageView } from '../src/lib/designer/designOverlay.ts';
import { openDesignStream } from '../src/lib/designer/designStream.ts';
import { CANVAS_H, CANVAS_W, EFFECTS, MAX_OVERLAY_PAGES, MAX_PARTS, MIN_PART, OVERLAY_SLOTS, PART_SCALE } from '../src/lib/designer/overlayDesigns.ts';
import { MAX_LOGIC_RULES, WAIT_MS_DEFAULT, WAIT_MS_MAX } from '../src/lib/designer/pageLogic.ts';
import { BUILTIN_LOOKS } from '../src/lib/designer/look.ts';
import { partMotion } from '../src/lib/designer/partMotion.ts';
import type { AlertData } from '../src/lib/overlay/types.ts';

const rust = readFileSync(new URL('../src-tauri/src/designer/overlay_design.rs', import.meta.url), 'utf8');

test('slots, limits and effects are the Rust ones', () => {
  const words = (re: RegExp) => re.exec(rust)![1]!.match(/"([^"]+)"/g)!.map((s) => s.slice(1, -1));
  assert.deepEqual(words(/DESIGN_SLOTS: \[&str; 8\] = \[([^\]]+)\]/), [...OVERLAY_SLOTS]);
  assert.deepEqual(words(/EFFECTS: \[&str; 3\] = \[([^\]]+)\]/), [...EFFECTS]);
  const num = (name: string) => Number(new RegExp(`const ${name}: \\w+ = ([\\d_.]+);`).exec(rust)![1]!.replaceAll('_', ''));
  assert.deepEqual([num('MAX_PAGES'), num('MAX_PARTS'), num('MAX_LOGIC_RULES'), num('WAIT_MS_DEFAULT'), num('WAIT_MS_MAX'), num('MIN_PART')], [MAX_OVERLAY_PAGES, MAX_PARTS, MAX_LOGIC_RULES, WAIT_MS_DEFAULT, WAIT_MS_MAX, MIN_PART]);
  const pair = (name: string) => new RegExp(`${name}: \\(u64, u64\\) = \\((\\d+), (\\d+)\\)`).exec(rust)!.slice(1).map(Number);
  assert.deepEqual([pair('CANVAS_W'), pair('CANVAS_H')], [[...CANVAS_W], [...CANVAS_H]]);
  assert.deepEqual(/PART_SCALE: \(f64, f64\) = \(([\d.]+), ([\d.]+)\)/.exec(rust)!.slice(1).map(Number), [...PART_SCALE]);
});

const speed = { format: 'starorg-codex-panel', version: 1, name: 'P', size: { default: [8, 6] }, elements: [{ kind: 'readout', at: [0, 0, 24, 24], signal: 'ship.speed' }] };
const config = {
  id: 'overlay-1', name: 'S', w: 2560, h: 1440, look: { builtin: 'ops' }, follow_maker: true, sound: true, panels: [speed, { format: 'no' }],
  pages: [
    { id: 'a', parts: [{ id: 'x', panel: 0, x: 0.9, y: 0, w: 0.2, h: 0.2, effect: 'slide', scale: 0.85 }, { id: 'gone', panel: 1, x: 0, y: 0, w: 0.1, h: 0.1 }, { id: 'none', panel: 7, x: 0, y: 0, w: 0.1, h: 0.1 }, { id: 'c', alerts: true, x: 0, y: 0, w: 0.3, h: 0.3, scale: 99 }, { id: 'bad', panel: 0, x: '1', y: 0, w: 0.1, h: 0.1 }] },
    { id: 'b', look: { builtin: 'phosphor' }, parts: [] },
  ],
};

test('the page reads its slot, its design and its cards without trust', () => {
  assert.equal(designSlotOf('/d/overlay-8'), 'overlay-8');
  for (const p of ['/d/overlay-9', '/p/panel-1', '/d/overlay-1/x', '/']) assert.equal(designSlotOf(p), null, p);
  const d = readDesignPage(config)!;
  assert.deepEqual(d.pages[0]!.parts.map((p) => [p.id, p.panel?.name ?? null, p.x, p.effect, p.scale]), [['x', 'P', 0.8, 'slide', 0.85], ['c', null, 0, 'fade', 3]]);
  assert.equal(designLook(d, 'a', null), BUILTIN_LOOKS.ops);
  assert.equal(designLook(d, 'a', 'drake'), BUILTIN_LOOKS['maker-drake']);
  assert.equal(designLook(d, 'a', 'other'), BUILTIN_LOOKS.ops);
  assert.equal(designLook(d, 'b', 'drake'), BUILTIN_LOOKS.phosphor, 'a page look wins');
  for (const v of [null, {}, { id: 'panel-1' }, 5]) assert.equal(readDesignPage(v), null);
  assert.equal(readCard({ seq: 1, rule: 'r' }), null);
  assert.deepEqual(readCard({ seq: 1, rule: 'r', title: 'T', severity: 'x', ttl_ms: 1e9, evil: 1 }), { seq: 1, rule: 'r', severity: 'info', title: 'T', ttl_ms: 30_000 });
});

test('no number outlives its stream: parts go with the connection, the design after a failed reconnect', () => {
  let v: DesignPageView = EMPTY_DESIGN;
  const got: string[] = [];
  const cards: AlertData[] = [];
  const page = designPage((x) => (v = x), () => 5, { build: (b) => got.push(b), alert: (a) => cards.push(a) });
  page.alive();
  page.hello({ v: 1, build: 'b1', design: config });
  assert.deepEqual([got, v.design?.w, v.at], [['b1'], 2560, 5]);
  page.view({ page: 'a', parts: ['x', 3, 'c'], link: 'streaming', values: { 'ship.speed': 200, 'ship.class': 'DRAK_Cutlass_Black', 'identity.balance': 1 } });
  assert.deepEqual([v.parts, v.values?.values['ship.speed'], v.maker, Object.hasOwn(v.values!.values, 'identity.balance')], [['x', 'c'], 200, 'drake', false]);
  page.values({ values: { 'ship.speed': 201 } });
  assert.deepEqual([v.values?.values['ship.speed'], v.parts.length, v.maker], [201, 2, 'drake'], 'the maker stays between seats');
  page.alert({ seq: 4, rule: 'hull_critical', title: 'Hull critical', severity: 'critical', ttl_ms: 10_000 });
  page.alert('garbage');
  assert.equal(cards.length, 1);
  page.config('garbage');
  assert.equal(v.design?.id, 'overlay-1');
  page.view({ page: 'a', parts: [], link: 'idle', values: {} });
  assert.deepEqual([v.link, v.maker], ['idle', null]);
  page.view({ page: 'a', parts: ['x'], link: 'streaming', values: {} });
  page.connected(false);
  assert.deepEqual([v.parts, !!v.design], [[], true]);
  page.gone();
  assert.equal(v.design, null);
});

test('its stream hands every event on by name', () => {
  const listeners = new Map<string, (e: { data: string }) => void>();
  const got: string[] = [];
  const note = (n: string) => () => got.push(n);
  const st = openDesignStream('/d/overlay-1/events', { hello: note('hello'), config: note('config'), view: note('view'), values: note('values'), alert: note('alert'), connected: (on) => got.push(`on:${on}`), gone: note('gone'), alive: () => {} }, {
    open: () => ({ readyState: 1, onerror: null, addEventListener: (n: string, f: (e: { data: string }) => void) => listeners.set(n, f), close() {} }),
    setTimeout: () => 1,
    clearTimeout: () => {},
  } as never);
  for (const n of ['hello', 'config', 'view', 'values', 'alert', 'beat']) listeners.get(n)!({ data: '{}' });
  assert.deepEqual(got, ['on:true', 'hello', 'config', 'view', 'values', 'alert']);
  st.stop();
});

test('effects: 0.2 s, from the nearest edge, none for reduced motion', () => {
  const part = { x: 0, y: 0.4, w: 0.1, h: 0.2, effect: 'slide' as const };
  const m = partMotion(null as never, { part, w: 1000, h: 500, still: false });
  assert.equal(m.duration, 200);
  assert.match(m.css!(0, 1), /translate\(-100\.0px, 0\.0px\)/);
  assert.match(m.css!(1, 0), /translate\(0\.0px|translate\(-0\.0px/);
  assert.equal(partMotion(null as never, { part: { ...part, effect: 'none' }, w: 1, h: 1, still: false }).duration, 0);
  assert.equal(partMotion(null as never, { part, w: 1, h: 1, still: true }).duration, 0);
});

test('bundle budget: the design page is the panel overlay page and little more', (t) => {
  const dist = new URL('../dist/', import.meta.url);
  const at = new URL('remote-manifest.json', dist);
  if (!existsSync(at)) {
    assert.ok(!process.env.OVERLAY_BUDGET, 'no build to measure');
    return t.skip('no build (npm run test:budget)');
  }
  const m = JSON.parse(readFileSync(at, 'utf8')) as Record<string, { file: string; css?: string[]; imports?: string[]; assets?: string[] }>;
  const size = (entry: string) => {
    const files = new Set<string>();
    const walk = (k: string) => {
      const e = m[k];
      if (!e || files.has(e.file)) return;
      files.add(e.file);
      for (const c of e.css ?? []) files.add(c);
      for (const i of e.imports ?? []) walk(i);
    };
    walk(entry);
    assert.ok(files.size > 0, entry);
    return [...files].reduce((n, f) => n + gzipSync(readFileSync(new URL(f, dist))).length, 0);
  };
  const more = size('design-overlay.html') - size('panel-overlay.html');
  assert.ok(more <= 40 * 1024, `${Math.round(more / 1024)} KB gzip more than the panel overlay page`);
});
