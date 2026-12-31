/*
 * Indicators that press, with a real mouse, finger and keyboard (docs/plans/specs/cockpit-controls.md):
 * a tap sends one action, a hold the other, sliding off nothing, a view-only screen nothing.
 * Run: serve the app (npx vite --host 127.0.0.1 --port N --strictPort), then
 *   PLAYWRIGHT_CORE=... BASE_URL=http://127.0.0.1:N [RENDER_DIR=folder] node scripts/check-press.cjs
 */
const path = require('node:path');
const { chromium } = require(process.env.PLAYWRIGHT_CORE || 'playwright-core');
const base = (process.env.BASE_URL || 'http://127.0.0.1:5173').replace(/\/$/, '');
const out = process.env.RENDER_DIR;
let bad = 0;
const ok = (what, yes, note = '') => {
  if (!yes) bad++;
  console.log(`${yes ? 'ok' : 'NOT OK'}  ${what}${note ? `  (${note})` : ''}`);
};

/** The demo design's own panel, with presses on it instead of its parts. */
const PANEL = {
  format: 'starorg-codex-panel',
  version: 1,
  name: 'Press',
  title: 'Press',
  size: { default: [6, 6], min: [4, 4], max: [12, 12] },
  elements: [
    { kind: 'lamp', at: [0, 0, 12, 12], signal: 'control.gear', label: 'Both', press: { tap: 'v_toggle_landing_system', hold: 'v_invoke_ping' } },
    { kind: 'gauge', at: [12, 0, 12, 12], signal: 'ship.hull', label: 'Held', press: { hold: 'v_lights' } },
    { kind: 'lamps', at: [0, 12, 12, 12], columns: 1, items: [
      { signal: 'control.gear', label: 'Half', press: { tap: 'v_lights', hold: 'v_not_in_this_game' } },
     { signal: 'control.lights', label: 'Lamp', press: { tap: 'v_lights' } }] },
    { kind: 'readout', at: [12, 12, 12, 12], signal: 'ship.speed', label: 'Danger', press: { tap: 'v_self_destruct' } },
  ],
};

(async () => {
  const browser = await chromium.launch({ executablePath: process.env.CHROME_BIN || '/usr/bin/chromium' });
  const errors = [];
  const open = async (input, extra = '&telemetry=triggers', reducedMotion = 'reduce') => {
    const ctx = await browser.newContext({ viewport: { width: 1600, height: 900 }, hasTouch: true, reducedMotion });
    const p = await ctx.newPage();
    p.setDefaultTimeout(10000);
    p.on('pageerror', (e) => errors.push(String(e)));
    await p.route('**/mock-cockpit.ts*', async (r) => {
      const res = await r.fetch();
      const src = await res.text();
      const text = src.replace(/(panels:\s*\{\s*["']panel-demo0001["']:\s*)landing\b/, (_, a) => `${a}${JSON.stringify(PANEL)}`);
      if (text === src) throw new Error('the demo panel was not found in mock-cockpit.ts');
      await r.fulfill({ response: res, body: text });
    });
    await p.addInitScript((i) => {
      localStorage.setItem('starorg.cockpit.display.design', 'design-demo0001');
      localStorage.setItem('starorg.cockpit.display.input', i);
    }, input);
    await p.goto(`${base}/?window=display&backend=mock&state=ready&theme=dark&designer=demo${extra}`);
    await p.locator('.cp-gauge, .cp-lamps').first().waitFor({ state: 'attached', timeout: 20000 });
    await p.waitForTimeout(900);
    return { ctx, p, sent: () => p.evaluate(() => (window.__mockTriggers ?? []).map((x) => x.action + (x.confirmed ? '!' : ''))) };
  };
  const key = (p, name) => p.locator(`button.cp-press[aria-label^="${name}"]`);
  const centre = async (loc) => {
    const b = await loc.boundingBox();
    return [b.x + b.width / 2, b.y + b.height / 2, b];
  };

  const { ctx, p, sent } = await open('pointer');
  const press = async (name, ms, { slide = false, mid } = {}) => {
    const n = (await sent()).length;
    const [x, y, b] = await centre(key(p, name));
    await p.mouse.move(x, y);
    await p.mouse.down();
    await p.waitForTimeout(ms);
    if (mid) await mid();
    if (slide) await p.mouse.move(b.x + b.width + 60, b.y + b.height + 60, { steps: 5 });
    await p.mouse.up();
    await p.waitForTimeout(250);
    const got = (await sent()).slice(n).join();
    await p.waitForTimeout(1500); // the wait between two presses of one action
    return got;
  };
  const shot = (name) => (out ? p.screenshot({ path: path.join(out, `${name}.png`) }) : null);
  ok('five indicators press', (await p.locator('button.cp-press').count()) === 5, (await p.locator('button.cp-press').evaluateAll((l) => l.map((e) => e.getAttribute('aria-label')))).join(' | '));
  await shot('rest');
  const is = (what, got, want) => ok(what, got === want, `sent "${got}"`);
  is('tap: the tap action, once', await press('Both', 60), 'v_toggle_landing_system');
  is('hold 0.8 s: the hold action, once', await press('Both', 800, { mid: () => shot('hold') }), 'v_invoke_ping');
  is('let go between tap and hold: nothing', await press('Both', 470), '');
  is('tap and slide off: nothing', await press('Both', 60, { slide: true }), '');
  is('hold and slide off: nothing', await press('Both', 800, { slide: true }), '');
  is('hold only: a tap sends nothing', await press('Held', 60), '');
  is('hold only: a hold sends it', await press('Held', 800), 'v_lights');
  is('a lamp of a grid: its tap', await press('Lamp', 60), 'v_lights');
  is('an action the game does not take: nothing', await press('Half', 800), '');
  ok('and it is said before', /not_in_this_game|Not in this game/i.test(await key(p, 'Half').getAttribute('aria-label')) && (await key(p, 'Half').locator('[data-out]').count()) === 1, await key(p, 'Half').getAttribute('aria-label'));
  is('its other action still works', await press('Half', 60), 'v_lights');
  is('dangerous: a tap sends nothing', await press('Danger', 60), '');
  is('dangerous: 0.7 s sends nothing', await press('Danger', 700), '');
  is('dangerous: slid off when armed, nothing', await press('Danger', 1200, { slide: true }), '');
  is('dangerous: armed and let go, confirmed, once', await press('Danger', 1200, { mid: () => shot('armed') }), 'v_self_destruct!');

  // Keyboard: Enter taps, held it does the hold; Escape takes it back.
  const byKey = async (name, ms, escape = false) => {
    const n = (await sent()).length;
    await p.keyboard.press('Tab');
    await key(p, name).focus();
    await p.keyboard.down('Enter');
    await p.waitForTimeout(ms);
    if (escape) await p.keyboard.press('Escape');
    await p.keyboard.up('Enter');
    await p.waitForTimeout(250);
    const got = (await sent()).slice(n).join();
    await p.waitForTimeout(1500);
    return got;
  };
  is('Enter: the tap action', await byKey('Both', 40), 'v_toggle_landing_system');
  await shot('focus');
  is('Enter held: the hold action', await byKey('Both', 800), 'v_invoke_ping');
  is('Enter held, then Escape: nothing', await byKey('Both', 800, true), '');
  // A click with no pointer behind it, as a screen reader makes.
  const n0 = (await sent()).length;
  await key(p, 'Danger').evaluate((e) => e.click());
  await p.waitForTimeout(300);
  ok('a screen reader on a dangerous one is asked first', (await sent()).length === n0 && (await p.getByRole('alertdialog').or(p.getByRole('dialog')).count()) === 1);
  await ctx.close();

  const touch = await open('touch');
  const [tx, ty] = await centre(key(touch.p, 'Lamp'));
  await touch.p.touchscreen.tap(tx, ty);
  await touch.p.waitForTimeout(300);
  is('a finger: its tap, once', (await touch.sent()).join(), 'v_lights');
  await touch.ctx.close();

  const view = await open('view');
  ok('view-only: no button and no mark', (await view.p.locator('.cp-press').count()) === 0);
  const [vx, vy] = await centre(view.p.locator('.cp-lamps li').first());
  await view.p.mouse.click(vx, vy);
  await view.p.mouse.down();
  await view.p.waitForTimeout(1200);
  await view.p.mouse.up();
  is('view-only: tap and hold send nothing', (await view.sent()).join(), '');
  await view.ctx.close();

  // Game actions switched off: the marks stay, dashed, and nothing is sent.
  const off = await open('pointer', '&telemetry=on');
  await key(off.p, 'Lamp').click({ force: true });
  is('game actions off: nothing', (await off.sent()).join(), '');
  ok('game actions off: said to a screen reader', (await key(off.p, 'Lamp').getAttribute('aria-disabled')) === 'true', await key(off.p, 'Lamp').getAttribute('aria-label'));
  await off.ctx.close();

  // A paired phone that may not press: drawn, dashed, and inert; allowed, one press is one action.
  for (const allowed of [false, true]) {
    const ctx = await browser.newContext({ viewport: { width: 1280, height: 800 }, hasTouch: true, reducedMotion: 'reduce' });
    const d = await ctx.newPage();
    d.on('pageerror', (e) => errors.push(String(e)));
    await d.goto(`${base}/remote.html?backend=mock&state=ready&theme=dark&telemetry=triggers&screens=1&view=screens&screen=builtin-design-landing${allowed ? '&actions=ready' : ''}`);
    const g = key(d, 'Gear').first();
    await g.waitFor();
    await d.waitForTimeout(900);
    const [gx, gy] = await centre(g);
    await d.touchscreen.tap(gx, gy);
    await d.waitForTimeout(400);
    // This page's mock keeps no list of presses: its answer on the indicator is the proof of one.
    const said = (await g.locator('.cp-press-say').allInnerTexts()).join();
    ok(allowed ? 'a paired device with actions: sent' : 'a paired device without actions: nothing sent', /^sent$/i.test(said) === allowed, `reads "${said}"`);
    if (!allowed) ok('and it says why', (await g.getAttribute('aria-disabled')) === 'true', await g.getAttribute('aria-label'));
    await ctx.close();
  }

  ok('no page errors', !errors.length, errors.slice(0, 2).join(' | '));
  await browser.close();
  console.log(bad ? `${bad} failed` : 'All passed');
  process.exit(bad ? 1 : 0);
})().catch((e) => {
  console.error(e);
  process.exit(1);
});
