/*
 * Sizing in the designers with a real mouse: a panel by its side and corner (its neighbours make
 * room), an overlay part, and the canvas itself (docs/telemetry-designer.md).
 * Run: serve the app (npx vite --host 127.0.0.1 --port N --strictPort), then
 *   PLAYWRIGHT_CORE=... BASE_URL=http://127.0.0.1:N [RENDER_DIR=folder] node scripts/check-designer-resize.cjs
 */
const path = require('node:path');
const { chromium } = require(process.env.PLAYWRIGHT_CORE || 'playwright-core');
const base = process.env.BASE_URL || 'http://127.0.0.1:5173';
const out = process.env.RENDER_DIR;
let bad = 0;
const ok = (what, yes, note = '') => {
  if (!yes) bad++;
  console.log(`${yes ? 'ok' : 'NOT OK'}  ${what}${note ? `  (${note})` : ''}`);
};

(async () => {
  const browser = await chromium.launch({ executablePath: process.env.CHROME_BIN || '/usr/bin/chromium' });
  const ctx = await browser.newContext({ viewport: { width: 1600, height: 1000 }, reducedMotion: 'reduce' });
  const p = await ctx.newPage();
  p.setDefaultTimeout(8000);
  const errors = [];
  p.on('pageerror', (e) => errors.push(String(e)));
  const open = async (tab, edit) => {
    await p.goto(`${base}?state=ready&telemetry=on&screen=tele-designer&dtab=${tab}&designer=demo&dedit=${edit}&theme=dark&delay=0`);
    await p.locator('.dz-shell').waitFor({ timeout: 20000 });
    await p.waitForTimeout(400);
  };
  const shot = (name) => (out ? p.screenshot({ path: path.join(out, `${name}.png`) }) : null);
  const drag = async (loc, dx, dy, mid) => {
    const b = await loc.boundingBox();
    const [x, y] = [b.x + b.width / 2, b.y + b.height / 2];
    await p.mouse.move(x, y);
    await p.mouse.down();
    await p.mouse.move(x + dx / 2, y + dy / 2, { steps: 4 });
    await p.mouse.move(x + dx, y + dy, { steps: 4 });
    if (mid) await mid();
    await p.mouse.up();
    await p.waitForTimeout(150);
  };
  const boxes = () => p.locator('.dz-overlay .dz-el').evaluateAll((els) => els.map((e) => ['left', 'top', 'width', 'height'].map((k) => Math.round(parseFloat(e.style[k]) * 100) / 100)));
  const overlap = (bs) => bs.some((a, i) => bs.slice(i + 1).some((b) => a[0] < b[0] + b[2] - 0.05 && b[0] < a[0] + a[2] - 0.05 && a[1] < b[1] + b[3] - 0.05 && b[1] < a[1] + a[3] - 0.05));

  await open('screens', 'design-demo0001');
  const cell = (await p.locator('.dz-overlay').boundingBox()).width / 24;
  const n = (await boxes()).length;
  let changed = 0;
  for (let i = 0; i < n; i++) {
    await p.locator('.dz-overlay .dz-el').nth(i).click();
    if (i === 0) ok('eight grips on the chosen panel', (await p.locator('.dz-grip').count()) === 8);
    const before = await boxes();
    const left = before[i][0] + before[i][2] > 99;
    await drag(p.locator(`.dz-grip[data-grip="${left ? '-1' : '1'},0"]`), (left ? -2.2 : 2.2) * cell, 0, i === 0 ? () => shot('resize-ghost') : null);
    const after = await boxes();
    if (after[i][2] > before[i][2] + 1) changed++;
    ok(`panel ${i + 1}: nothing overlaps after sizing`, !overlap(after), `${before[i][2]} % wide to ${after[i][2]} %`);
  }
  ok('sizing a side makes a panel wider', changed > 0, `${changed} of ${n}`);
  const h0 = (await p.locator('.dz-tile').first().boundingBox()).height;
  // Let go far outside the canvas: the drag ends there, and moving on with no button held sizes nothing.
  await p.locator('.dz-grip[data-grip="0,1"]').first().waitFor();
  await drag(p.locator('.dz-grip[data-grip="0,1"]').first(), 0, 700);
  const ghosts = await p.locator('.dz-ghost').count();
  await p.mouse.move(700, 500, { steps: 4 });
  ok('a drag let go outside the canvas ends', ghosts === 0 && (await p.locator('.dz-ghost').count()) === 0 && (await p.locator('.dz-grips:not([data-dragging])').count()) === 1, '');
  await drag(p.locator('[data-stage-grip]'), 0, -120);
  const h1 = (await p.locator('.dz-tile').first().boundingBox()).height;
  ok('the bar under the canvas makes it lower', h1 < h0 - 40, `${Math.round(h0)} to ${Math.round(h1)} px`);
  await p.locator('[data-stage-grip]').dblclick();
  await p.locator('[data-stage-wide]').click();
  await p.waitForTimeout(200);
  const w = await p.locator('.dz-tile').first().boundingBox();
  ok('the wide canvas is larger', w.width > 24 * cell + 40, `${Math.round(24 * cell)} to ${Math.round(w.width)} px wide`);
  await shot('screen-wide');
  await p.reload();
  await p.locator('.dz-shell').waitFor();
  ok('the choice is kept', (await p.locator('.dz-shell[data-wide]').count()) === 1);
  await p.locator('[data-stage-wide]').click();

  await open('overlays', 'builtin-overlay-flight-strip');
  if (await p.locator('.oc-part').count()) {
    const part = p.locator('.oc-part').first();
    await part.click();
    const b0 = await part.boundingBox();
    await drag(part.locator('.oc-handle').nth(3), 60, 0);
    const b1 = await part.boundingBox();
    ok('an overlay part is sized by its side', Math.abs(b1.width - b0.width) > 20, `${Math.round(b0.width)} to ${Math.round(b1.width)} px`);
    const a0 = (await p.locator('[data-overlay-canvas]').boundingBox()).width;
    await p.locator('[data-stage-wide]').click();
    await p.waitForTimeout(200);
    const a1 = (await p.locator('[data-overlay-canvas]').boundingBox()).width;
    ok('its wide canvas is larger', a1 > a0 + 40, `${Math.round(a0)} to ${Math.round(a1)} px`);
    await shot('overlay-wide');
  } else ok('the overlay editor opens', false, 'no parts found');
  ok('no page errors', !errors.length, errors.slice(0, 2).join(' | '));
  await browser.close();
  console.log(bad ? `${bad} failed` : 'All passed');
  process.exit(bad ? 1 : 0);
})().catch((e) => {
  console.error(e);
  process.exit(1);
});
