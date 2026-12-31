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

/** The panel's own keys: held to switch off, plain taps, dangerous, and the call for help. */
const KEYS = {
  ...PANEL,
  elements: [
    { kind: 'button', at: [0, 0, 24, 5], action: 'v_power_set_shields_off', label: 'Shields' },
    { kind: 'button', at: [0, 5, 24, 5], action: 'v_power_toggle_shields', label: 'Toggle' },
    { kind: 'button', at: [0, 10, 24, 4], action: 'v_lights', label: 'Lights' },
    { kind: 'button', at: [0, 14, 24, 4], action: 'v_self_destruct', label: 'Destruct' },
    { kind: 'help', at: [0, 18, 24, 6] },
  ],
};

(async () => {
  const browser = await chromium.launch({ executablePath: process.env.CHROME_BIN || '/usr/bin/chromium' });
  const errors = [];
  const open = async (input, extra = '&telemetry=triggers', reducedMotion = 'reduce', { panel = PANEL, touchOnly = false } = {}) => {
    const ctx = await browser.newContext({ viewport: { width: 1600, height: 900 }, hasTouch: true, reducedMotion });
    const p = await ctx.newPage();
    p.setDefaultTimeout(10000);
    p.on('pageerror', (e) => errors.push(String(e)));
    await p.route('**/mock-cockpit.ts*', async (r) => {
      const res = await r.fetch();
      const src = await res.text();
      const text = src.replace(/(panels:\s*\{\s*["']panel-demo0001["']:\s*)landing\b/, (_, a) => `${a}${JSON.stringify(panel)}`);
      if (text === src) throw new Error('the demo panel was not found in mock-cockpit.ts');
      await r.fulfill({ response: res, body: text });
    });
    await p.addInitScript((i) => {
      localStorage.setItem('starorg.cockpit.display.design', 'design-demo0001');
      localStorage.setItem('starorg.cockpit.display.input', i);
    }, input);
    // An engine that reports a finger as touch events only (WebKitGTK may).
    if (touchOnly) await p.addInitScript(() => ['pointerdown', 'pointermove', 'pointerup', 'pointercancel'].forEach((k) => window.addEventListener(k, (e) => e.pointerType === 'touch' && e.stopImmediatePropagation(), true)));
    await p.goto(`${base}/?window=display&backend=mock&state=ready&theme=dark&designer=demo${extra}`);
    await p.locator('.cp-gauge, .cp-lamps, .cp-key').first().waitFor({ state: 'attached', timeout: 20000 });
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
  // By keyboard on low ones: what it does never stands over the reading.
  for (const size of [900, 300]) {
    await p.setViewportSize({ width: 1600, height: size });
    await p.waitForTimeout(300);
    for (const name of ['Both', 'Held', 'Lamp', 'Danger']) {
      await p.keyboard.press('Tab');
      await key(p, name).focus();
      await p.waitForTimeout(60);
      const r = await key(p, name).evaluate((e) => {
        const s = e.querySelector('.cp-press-say');
        const shown = !!s && getComputedStyle(s).display !== 'none';
        return { h: Math.round(e.getBoundingClientRect().height), say: shown ? Math.round(s.getBoundingClientRect().height) : 0 };
      });
      ok(`focus on ${name}, ${r.h} px high`, r.h > 100 ? r.say > 0 && r.say < r.h / 2 : r.say === 0, `words ${r.say} px`);
    }
  }
  await p.setViewportSize({ width: 1600, height: 900 });
  await p.locator('body').click({ position: { x: 2, y: 2 } });
  await p.waitForTimeout(300);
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
  // All pages opens over the page while a finger, or the mouse, still holds a key there.
  const allPages = () => p.evaluate(() => document.querySelector('button[title="All pages"]').click());
  is('held while All pages opens over it', await press('Held', 200, { mid: async () => (await allPages(), await p.waitForTimeout(900)) }), '');
  await allPages();
  ok('and it is said before', /not_in_this_game|Not in this game/i.test(await key(p, 'Half').getAttribute('aria-label')) && (await key(p, 'Half').locator('[data-out]').count()) === 1, await key(p, 'Half').getAttribute('aria-label'));
  is('its other action still works', await press('Half', 60), 'v_lights');
  is('dangerous: a tap sends nothing', await press('Danger', 60), '');
  is('dangerous: 0.7 s sends nothing', await press('Danger', 700), '');
  is('dangerous: slid off when armed, nothing', await press('Danger', 1200, { slide: true }), '');
  is('dangerous: armed and let go, confirmed, once', await press('Danger', 1200, { mid: () => shot('armed') }), 'v_self_destruct!');

  // A second key during a press is no press: neither its going down nor its release counts.
  const n1 = (await sent()).length;
  await key(p, 'Both').focus();
  await p.keyboard.down('Space');
  await p.waitForTimeout(500);
  await p.keyboard.down('Enter');
  await p.waitForTimeout(40);
  await p.keyboard.up('Enter');
  await p.waitForTimeout(300);
  const early = (await sent()).length - n1;
  await p.keyboard.up('Space');
  await p.waitForTimeout(250);
  is('Space held, Enter in between: the hold of Space only', `${early} ${(await sent()).slice(n1).join()}`, '0 v_invoke_ping');
  // The ping reports no state: while its answer is waited for, the indicator takes no press.
  await p.waitForTimeout(4000);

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

  // A finger that swipes between the design's two pages, begun on an indicator.
  const pages = await open('touch');
  const swiper = async (pages, find) => {
    const cdp = await pages.ctx.newCDPSession(pages.p);
    const at = async () => (await pages.p.getByRole('tab', { selected: true }).innerText()).trim();
    const swipe = async (name, dx, ms, { wait = 0, called = false, log = pages.sent } = {}) => {
      const n = (await log()).length;
      const b = await find(name).boundingBox();
      const [x, y] = [b.x + b.width - 14, b.y + b.height / 2];
      await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x, y }] });
      if (wait) await pages.p.waitForTimeout(wait);
      // Drift only once the hold has done its work, however busy the PC is.
      if (called) for (let i = 0; i < 80 && (await log()).length === n; i++) await pages.p.waitForTimeout(50);
      const move = (i, steps) => cdp.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [{ x: x + (dx * i) / steps, y }] });
      const end = () => cdp.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
      // A quick one goes out in one go: a wait for each answer makes it slower than a fling on a busy PC.
      if (ms < 100) await Promise.all([move(1, 3), move(2, 3), move(3, 3), end()]);
      else {
        for (let i = 1; i <= 8; i++) {
          await move(i, 8);
          await pages.p.waitForTimeout(ms / 8);
        }
        await end();
      }
      await pages.p.waitForTimeout(350);
      const r = { page: await at(), got: (await log()).slice(n).join(), asks: await pages.p.getByRole('alertdialog').or(pages.p.getByRole('dialog')).count(), width: b.width };
      if (r.asks) await pages.p.keyboard.press('Escape');
      if (r.page !== 'Flight') await pages.p.getByRole('tab', { name: 'Flight' }).click();
      await pages.p.waitForTimeout(1500);
      return r;
    };
    return { at, swipe };
  };
  const { at, swipe } = await swiper(pages, (name) => key(pages.p, name));
  ok('two pages, on the first', (await at()) === 'Flight', await at());
  const both = (what, r, page, got) => ok(what, r.page === page && r.got === got, `page ${r.page}, sent "${r.got}"`);
  for (const [name, kind] of [['Lamp', 'tap'], ['Both', 'tap and hold'], ['Held', 'hold only'], ['Danger', 'dangerous']]) {
    both(`quick swipe on ${kind}: the page, nothing sent`, await swipe(name, -110, 60), 'Systems', '');
    both(`20 px on ${kind}: neither`, await swipe(name, -20, 60), 'Flight', '');
  }
  both('a slow swipe past the hold time: nothing sent', await swipe('Both', -150, 1000), 'Flight', '');
  both('held to ready, then drifted: the hold, and the page stays', await swipe('Both', -120, 60, { called: true }), 'Flight', 'v_invoke_ping');
  both('armed, then drifted off: nothing, and the page stays', await swipe('Danger', -400, 60, { wait: 1150 }), 'Flight', '');
  both('a finger held in place: the hold', await swipe('Both', -4, 60, { called: true }), 'Flight', 'v_invoke_ping');
  await pages.ctx.close();

  // The same over the panel's own keys, with pointer events and with touch events only (there the
  // viewer has no swipe, so the page stays).
  for (const touchOnly of [false, true]) {
    const k = await open('touch', undefined, undefined, { panel: KEYS, touchOnly });
    const s = await swiper(k, (name) => k.p.locator('.cp-key button', { hasText: new RegExp(name, 'i') }).first());
    const how = touchOnly ? ' (touch events only)' : '';
    const next = touchOnly ? 'Flight' : 'Systems';
    const plain = (what, r, page, got, asks = 0) => ok(what + how, r.page === page && r.got === got && r.asks === asks, `page ${r.page}, sent "${r.got}", asked ${r.asks}`);
    ok(`the four keys can be pressed${how}`, (await k.p.locator('.cp-key button:not([aria-disabled])').count()) === 4, (await k.p.locator('.cp-key button').evaluateAll((l) => l.map((e) => e.title))).join(' | '));
    for (const [name, kind] of [['Shields', 'a key held to switch off'], ['Toggle', 'a held toggle'], ['Lights', 'a tap key'], ['Destruct', 'a dangerous key']]) {
      plain(`quick swipe on ${kind}: nothing sent`, await s.swipe(name, -110, 60), next, '');
      const slow = await s.swipe(name, -330, 1000);
      ok(`the slow drag stays inside the key${how}`, slow.width > 344, `${Math.round(slow.width)} px wide`);
      plain(`slow drag inside ${kind}: nothing sent`, slow, next, '');
    }
    plain('held to ready, then drifted: the hold, and the page stays', await s.swipe('Shields', -330, 300, { called: true }), 'Flight', 'v_power_set_shields_off');
    plain('held in place: the hold', await s.swipe('Toggle', -4, 60, { called: true }), 'Flight', 'v_power_toggle_shields');
    plain('a tap on a held key: nothing', await s.swipe('Shields', 0, 60), 'Flight', '');
    plain('a tap on a tap key: sent once', await s.swipe('Lights', 0, 60), 'Flight', 'v_lights');
    plain('a tap on a dangerous key: it asks', await s.swipe('Destruct', 0, 60), 'Flight', '', 1);
    // WebKitGTK: a drag after a long touch comes as mouse events too, with a click at its end.
    const late = await k.p.locator('.cp-key button', { hasText: /lights/i }).first().evaluate(async (el) => {
      const n = window.__mockTriggers.length;
      const b = el.getBoundingClientRect();
      const y = b.top + b.height / 2;
      const go = async (dx) => {
        const fire = (type, x) => {
          const t = new Touch({ identifier: 7, target: el, clientX: x, clientY: y });
          const held = type === 'touchend' ? [] : [t];
          el.dispatchEvent(new TouchEvent(type, { bubbles: true, cancelable: true, touches: held, targetTouches: held, changedTouches: [t] }));
        };
        fire('touchstart', b.right - 14);
        fire('touchmove', b.right - 14 + dx);
        fire('touchend', b.right - 14 + dx);
        el.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true, detail: 1, clientX: b.right - 14 + dx, clientY: y }));
        await new Promise((r) => setTimeout(r, 400));
        return window.__mockTriggers.length - n;
      };
      return [await go(-200), await go(0)].join();
    });
    ok(`a click that follows a drag presses nothing, one after a tap does${how}`, late === '0,1', late);
    if (!touchOnly) {
      // The call for help is held too: it goes to the team, not to the game.
      const helped = (help) =>
        k.p.evaluate(async (help) => {
          const { team } = await import('/src/lib/stores/team.svelte.ts');
          const { relayApi } = await import('/src/lib/contract/relay.ts');
          window.__calls ??= [];
          // The part reads its team anew whenever its page comes back: it then reads this one.
          window.__team ??= await relayApi.team();
          const mine = { ...window.__team, help };
          relayApi.team = async () => mine;
          team.call = async (on) => (window.__calls.push(on ? 'call' : 'end'), null);
          team.feed = { ...team.feed, state: 'ok', at: Date.now(), team: mine };
        }, help);
      const h = await swiper(k, () => k.p.locator('.cp-tm-key'));
      const log = () => k.p.evaluate(() => [...(window.__calls ?? [])]);
      const help = async (what, left_s, page, got, dx, ms, called = false) => {
        await helped({ ready: true, left_s });
        const free = await k.p.locator('button.cp-tm-key:not([aria-disabled])').waitFor({ timeout: 5000 }).then(() => true, () => false);
        await k.p.waitForTimeout(100);
        plain(what, await h.swipe('', dx, ms, { called, log }), page, free ? got : 'the key to be free');
      };
      await help('quick swipe on the call for help: nothing', null, 'Systems', '', -110, 60);
      await help('slow drag inside it: nothing', null, 'Systems', '', -330, 1000);
      await help('held until it called, then drifted: one call, the page stays', null, 'Flight', 'call', -330, 300, true);
      await help('quick swipe on a running call: it goes on', 300, 'Systems', '', -110, 60);
      await help('a tap on a running call: taken back', 300, 'Flight', 'end', 0, 60);
    }
    await k.ctx.close();
  }

  // The built-in cockpit's strip of pages on a paired phone: its held gauges the same.
  {
    const ctx = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true, reducedMotion: 'reduce' });
    const d = await ctx.newPage();
    d.on('pageerror', (e) => errors.push(String(e)));
    await d.goto(`${base}/remote.html?backend=mock&state=ready&theme=dark&telemetry=triggers&actions=ready`);
    const g = d.locator('#td-panel-cockpit button.cb-hold.cb-overlay:not([aria-disabled])').first();
    await g.waitFor();
    await d.waitForTimeout(2500);
    await g.scrollIntoViewIfNeeded();
    const cdp = await ctx.newCDPSession(d);
    const go = async (dx, ms, wait = 0) => {
      const b = await g.boundingBox();
      const [x, y] = [b.x + b.width - 14, b.y + b.height / 2];
      await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x, y }] });
      if (wait) await d.waitForTimeout(wait);
      for (let i = 1; i <= 8; i++) {
        await cdp.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [{ x: x + (dx * i) / 8, y }] });
        await d.waitForTimeout(ms / 8);
      }
      await cdp.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
      await d.waitForTimeout(120);
      const said = await g.innerText();
      const busy = (await g.getAttribute('aria-busy')) === 'true';
      const page = await d.evaluate(() => document.querySelector('[role="tab"][aria-selected="true"]')?.id);
      const r = { sent: busy || /sent|sending|waiting|no change/i.test(said), inside: -dx < b.width - 14, page, said: said.replace(/\s+/g, ' ') };
      await d.waitForTimeout(2500);
      return r;
    };
    const slow = await go(-120, 1000);
    ok('built-in cockpit, slow drag inside a held gauge: nothing sent', slow.inside && !slow.sent && slow.page === 'td-tab-cockpit', JSON.stringify(slow));
    const held = await go(-120, 200, 750);
    ok('built-in cockpit, held to ready, then drifted: the hold, and the page stays', held.sent && held.page === 'td-tab-cockpit', JSON.stringify(held));
    await ctx.close();
  }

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
    // No ready-made panel presses: the gear of the Landing screen does for this check.
    await d.route('**/builtins/panels/flight.ts*', async (r) => {
      const res = await r.fetch();
      const src = await res.text();
      const text = src.replace(/map:\s*GEAR,/, "map: GEAR, press: { tap: 'v_toggle_landing_system' },");
      if (text === src) throw new Error('the gear was not found in flight.ts');
      await r.fulfill({ response: res, body: text });
    });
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
