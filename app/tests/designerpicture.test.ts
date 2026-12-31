/** What `design_picture` is a picture of (lib/designer/picturePlan.ts). The drawing itself: scripts/render-design-drafts.cjs. */
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { test } from 'node:test';
import type { DesignPicture } from '../src/lib/contract/designDrafts.ts';
import { EXAMPLE } from '../scripts/gen-design-guide.ts';
import { PICTURE_MAX_SIDE, PictureError, cssForPicture, pictureSample, pictureScale, planPicture } from '../src/lib/designer/picturePlan.ts';
import { SHAPES } from '../src/lib/designer/shapes.ts';
import { usePluginSources } from '../src/lib/designer/pluginValues.ts';
import { signalDef } from '../src/lib/designer/signals.ts';
import { clockText, formatNumber, readSignal, readingText } from '../src/lib/designer/values.ts';
import { sampleValues } from '../src/lib/designer/viewer.ts';

const ask = (more: Partial<DesignPicture> = {}): DesignPicture => ({ id: 'x', shape: null, page: 1, width: 960, document: structuredClone(EXAMPLE) as never, ...more });

test('every shape is drawn whole, no side over the cap', () => {
  for (const shape of SHAPES) {
    for (const width of [320, 960, 1280, 99999, NaN]) {
      const p = planPicture(ask({ shape, width }), {}, {});
      assert.ok(p.w * p.scale <= PICTURE_MAX_SIDE + 1e-6 && p.h * p.scale <= PICTURE_MAX_SIDE + 1e-6, `${shape} ${width}`);
    }
  }
  assert.ok(readFileSync(new URL('../src/lib/contract/designDrafts.ts', import.meta.url), 'utf8').includes(`PICTURE_MAX_SIDE = ${PICTURE_MAX_SIDE};`));
  assert.equal(pictureScale(1920, 1080, 960), 0.5);
  assert.equal(pictureScale(640, 540, 960), 1, 'never drawn up');
});

test('its own shape by default; a page or a shape that is not there is told', () => {
  const p = planPicture(ask(), {}, {});
  assert.ok(p.what === 'design' && p.page === 0);
  for (const bad of [{ page: 9 }, { page: 0 }, { page: 1.5 }, { shape: 'round' }, { document: {} }]) assert.throws(() => planPicture(ask(bad as never), {}, {}), PictureError);
});

test("a clock of this PC does not give out its time zone, the player's own panel is not changed", () => {
  const doc = structuredClone(EXAMPLE) as any;
  doc.panels[0].elements[1] = { kind: 'clock', at: [14, 0, 10, 9] };
  const p = planPicture(ask({ document: { ...doc, kind: 'panel', panels: [doc.panels[0]] } }), {}, {});
  assert.ok(p.what === 'panel');
  const clock = p.panel.elements.find((e) => e.kind === 'clock') as { zone?: string; label?: string };
  assert.deepEqual([clock.zone, clock.label], ['utc', 'Local time']);
  const mine = { panel: structuredClone(p.panel) };
  (mine.panel.elements.find((e) => e.kind === 'clock') as { zone?: string }).zone = 'local';
  const d = structuredClone(EXAMPLE) as any;
  d.layouts[0].pages[0].panels[0].panel = 'panel-mine';
  const q = planPicture(ask({ document: d }), { 'panel-mine': mine }, {});
  assert.ok(q.what === 'design');
  assert.equal((q.panelOf('panel-mine')!.elements.find((e) => e.kind === 'clock') as { zone?: string }).zone, 'utc');
  assert.equal((mine.panel.elements.find((e) => e.kind === 'clock') as { zone?: string }).zone, 'local');
});

test('a time of day is the same in every time zone when the drawing asks for UTC', () => {
  const at = Date.UTC(2026, 11, 25, 21, 5, 9);
  const ends = signalDef('mission.tracked.ends_at');
  const was = process.env.TZ;
  const seen: string[][] = [];
  try {
    for (const tz of ['Asia/Tokyo', 'America/New_York']) {
      process.env.TZ = tz;
      const r = { t: 'number', v: at } as const;
      seen.push([readingText(r, ends, { utc: true }), readingText(r, ends, { format: 'clock', utc: true }), formatNumber(at, ends, undefined, at, true), clockText(at, 'utc', true), readingText(r, ends)]);
    }
  } finally {
    if (was === undefined) delete process.env.TZ;
    else process.env.TZ = was;
  }
  assert.deepEqual(seen, [
    ['21:05', '21:05', '21:05', '21:05:09', '06:05'],
    ['21:05', '21:05', '21:05', '21:05:09', '16:05'],
  ]);
});

test('every element that writes a number passes the zone on, and none reads the local hours itself', () => {
  const dir = new URL('../src/components/designer/elements/', import.meta.url);
  let calls = 0;
  for (const f of readdirSync(dir)) {
    const text = readFileSync(new URL(f, dir), 'utf8');
    assert.doesNotMatch(text, /getHours|getMinutes|toLocale(Time|Date)?String\(\)|toLocaleTimeString|DateTimeFormat/, f);
    for (const [call] of text.matchAll(/(?:readingText|formatNumber)\((?:[^()]|\([^()]*\))*\)/g)) {
      calls++;
      assert.ok(/\butc\b/.test(call) || call.includes("'duration'"), `${f}: ${call}`);
    }
  }
  assert.ok(calls > 12, `${calls}`);
  assert.match(readFileSync(new URL('../src/components/designer/PictureHost.svelte', import.meta.url), 'utf8'), /drawInUtc\(\)/);
});

test('the CSS inside loads nothing', () => {
  const css = cssForPicture(`@import "https://x.example/a.css"; .a{background:url(https://x.example/b.png)} .b{mask:url("/c.svg") center} .c{background:url('data:image/png;base64,AA')} .d{filter:url(#glow)}`);
  assert.equal(css.trim(), `.a{background:none} .b{mask:none center} .c{background:url('data:image/png;base64,AA')} .d{filter:url(#glow)}`);
});

test('a stream overlay is drawn at its own size, its page asked for, a clock in UTC', () => {
  const clock = { format: 'starorg-codex-panel', version: 1, name: 'Time', size: { default: [6, 4] }, elements: [{ kind: 'clock', at: [0, 0, 24, 24] }] };
  const part = (id: string, panel: string) => ({ id, panel, x: 0, y: 0, w: 0.2, h: 0.2 });
  const doc = { format: 'starorg-codex-layout', version: 1, kind: 'overlay', name: 'x', panels: [clock], looks: [], overlays: [{ kind: 'overlay', name: 'x', w: 2560, h: 1440, look: 'ops', pages: [{ id: 'a', name: 'A', parts: [part('a', 'u0'), part('b', 'builtin-speed'), part('c', 'gone')] }] }] };
  const ask = { id: 'x', shape: null, page: 1, width: 960, document: doc as never };
  const p = planPicture(ask, {}, {});
  assert.ok(p.what === 'overlay');
  if (p.what !== 'overlay') return;
  assert.deepEqual([p.w, p.h, p.scale], [2560, 1440, 0.375]);
  assert.deepEqual(Object.keys(p.panels), ['u0', 'builtin-speed']);
  assert.equal((p.panels.u0!.panel.elements[0] as { zone?: string }).zone, 'utc');
  assert.throws(() => planPicture({ ...ask, page: 2 }, {}, {}), /the overlay has 1 page/);
});

test("a picture for the assistant has no plugin's words: its parts read \"Not shown here\"", () => {
  usePluginSources(() => [{ id: 'tools.starorg.private1', slug: 'p0011223344556677', name: 'Private plugin 1', installed: true, values: [{ name: 'mode', kind: { t: 'state', keys: ['MAKERS_WORD'] } }] }]);
  const id = 'plugin.p0011223344556677.mode';
  assert.ok(JSON.stringify(sampleValues('ship', 40)).includes('MAKERS_WORD'), 'the designer shows them');
  const s = pictureSample();
  assert.ok(!('plugin_values' in s) && !JSON.stringify(s).includes('MAKERS_WORD'));
  assert.equal(readSignal(s, id).t, 'not_here');
  usePluginSources(() => []);
});

test('a picture opens the tab asked for; one that no place has is told', () => {
  const doc = structuredClone(EXAMPLE) as any;
  doc.layouts[0].pages[0].panels[0].tabs = ['builtin-speed', 'builtin-fuel'];
  const tab = (n?: number) => {
    const p = planPicture(ask({ document: doc, ...(n ? { tab: n } : {}) }), {}, {});
    return p.what === 'design' ? p.tab : null;
  };
  assert.deepEqual([tab(), tab(1), tab(3)], [0, 0, 2]);
  assert.throws(() => tab(4), /3 tabs/);
  assert.throws(() => planPicture(ask({ tab: 2 }), {}, {}), /no place with tabs/);
});
