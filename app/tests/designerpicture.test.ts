/** What `design_picture` is a picture of (lib/designer/picturePlan.ts). The drawing itself: scripts/render-design-drafts.cjs. */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import type { DesignPicture } from '../src/lib/contract/designDrafts.ts';
import { EXAMPLE } from '../scripts/gen-design-guide.ts';
import { PICTURE_MAX_SIDE, PictureError, cssForPicture, pictureScale, planPicture } from '../src/lib/designer/picturePlan.ts';
import { SHAPES } from '../src/lib/designer/shapes.ts';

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

test('the CSS inside loads nothing', () => {
  const css = cssForPicture(`@import "https://x.example/a.css"; .a{background:url(https://x.example/b.png)} .b{mask:url("/c.svg") center} .c{background:url('data:image/png;base64,AA')} .d{filter:url(#glow)}`);
  assert.equal(css.trim(), `.a{background:none} .b{mask:none center} .c{background:url('data:image/png;base64,AA')} .d{filter:url(#glow)}`);
});
