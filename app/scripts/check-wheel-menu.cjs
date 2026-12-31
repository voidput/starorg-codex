/*
 * The wheel menu with a real mouse, finger and keyboard (docs/plans/specs/cockpit-controls.md "Wheel
 * menu"): groups open and send nothing, an action goes once and by the app's rules at every level,
 * the hub goes back, a page slice turns the page, a slide from the hub presses, a page swipe does not.
 * Run: serve the app (npx vite --host 127.0.0.1 --port N --strictPort), then
 *   PLAYWRIGHT_CORE=... BASE_URL=http://127.0.0.1:N [RENDER_DIR=folder] node scripts/check-wheel-menu.cjs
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
const is = (what, got, want) => ok(what, got === want, `"${got}"${got === want ? '' : `, not "${want}"`}`);

const WHEEL = {
  format: 'starorg-codex-panel',
  version: 1,
  name: 'Menu',
  size: { default: [8, 8], min: [2, 2], max: [24, 12] },
  elements: [
    {
      kind: 'wheel_menu',
      at: [0, 0, 24, 24],
      label: 'Menu',
      drag: true,
      items: [
        { label: 'Lights', action: 'v_lights', when: { signal: 'control.lights', is: 'ON' } },
        { label: 'Turret', page: 'Turret' },
        { label: 'Ship', icon: 'rocket', items: [
          { label: 'Gear', action: 'v_toggle_landing_system' },
          { label: 'Destruct', action: 'v_self_destruct' },
          { label: 'Shields', action: 'v_power_set_shields_off' },
          { label: 'Tools', icon: 'wrench', items: [{ label: 'Ping', action: 'v_invoke_ping' }, { label: 'Starmap', action: 'v_starmap' }] },
        ] },
        { label: 'Pages', icon: 'layers', items: [{ label: 'Pages', go: 'pages' }] },
        { label: 'All pages', go: 'overview' },
      ],
    },
  ],
};

(async () => {
  const browser = await chromium.launch({ executablePath: process.env.CHROME_BIN || '/usr/bin/chromium' });
  const errors = [];
  /** The groups demo with the wheel on every page, a readout beside it. `size`: the wheel's columns and rows. */
  const open = async ({ width = 1600, height = 900, input = 'pointer', extra = '&telemetry=triggers', panel = WHEEL, touchOnly = false, look = null, size = [12, 12], editor = false } = {}) => {
    const ctx = await browser.newContext({ viewport: { width, height }, hasTouch: true, reducedMotion: 'reduce' });
    const p = await ctx.newPage();
    const beside = JSON.stringify(size[0] === 24 ? [24, 12 - size[1]] : [24 - size[0], 12]);
    p.setDefaultTimeout(10000);
    p.on('pageerror', (e) => errors.push(String(e)));
    await p.route('**/mock-cockpit.ts*', async (r) => {
      const res = await r.fetch();
      const src = await res.text();
      let text = src
        .replace(/const keys = \{[\s\S]*?\n\s*\};/, `const keys = ${JSON.stringify(panel)};`)
        .replace(/fill\(0, \[[\s\S]*?\]\);/, `fill(0, [["builtin-speed", ${beside}], ["panel-keys0001", ${JSON.stringify(size)}]]);`)
        .replace(/d\.pages\[0\]\.panels\[1\]\.tabs = \[[\s\S]*?\];/, '')
        .replace(/\[\s*ref,\s*\[12, 8\]\s*\]/, `[ref, ${beside}]`)
        .replace(/(\[\s*["']panel-keys0001["'],\s*)\[8, 4\]/, `$1${JSON.stringify(size)}`);
      if (!text.includes('"wheel_menu"')) throw new Error('the page keys were not found in mock-cockpit.ts');
      if (look) text = text.replace(/(newDesign\(\s*["']design-groups01["'],\s*["']Whole cockpit["'],\s*["']wide["'],\s*)["']hud["']/, `$1${JSON.stringify(look)}`);
      await r.fulfill({ response: res, body: text });
    });
    await p.addInitScript((i) => {
      localStorage.setItem('starorg.cockpit.display.design', 'design-groups01');
      localStorage.setItem('starorg.cockpit.display.input', i);
    }, input);
    if (touchOnly) await p.addInitScript(() => ['pointerdown', 'pointermove', 'pointerup', 'pointercancel'].forEach((k) => window.addEventListener(k, (e) => e.pointerType === 'touch' && e.stopImmediatePropagation(), true)));
    if (editor) {
      await p.goto(`${base}/?state=ready&telemetry=triggers&screen=tele-designer&dtab=panels&designer=groups&dedit=panel-keys0001&theme=dark&delay=0`);
      await p.locator('.dz-overlay .dz-el').first().waitFor({ timeout: 20000 });
      return { ctx, p };
    }
    await p.goto(`${base}/?window=display&backend=mock&state=ready&theme=dark&designer=groups&context=ship${extra}`);
    await p.locator('.cp-wm .cp-wheel-slot').first().waitFor({ state: 'attached', timeout: 20000 });
    await p.waitForTimeout(700);
    const w = {
      ctx, p,
      sent: () => p.evaluate(() => (window.__mockTriggers ?? []).map((x) => x.action + (x.confirmed ? '!' : '')).join()),
      ring: () => p.locator('.cp-wm').getAttribute('data-ring'),
      names: () => p.locator('.cp-wm .cp-wheel-slot').evaluateAll((l) => l.map((e) => (e.querySelector('.cp-kf-label')?.textContent ?? '?').trim()).join()),
      key: (name) => p.locator('.cp-wm .cp-wheel-slot', { has: p.locator('.cp-kf-label', { hasText: new RegExp(`^${name}$`) }) }).locator('.ab-btn'),
      hub: () => p.locator('.cp-wm-hub'),
      page: () => p.locator('.dz-view [role=tablist][aria-label^="Pages of"] [aria-selected=true]').evaluate((e) => e.childNodes[0].textContent.trim()),
      shot: (name) => (out ? p.screenshot({ path: path.join(out, `${name}.png`) }) : null),
      /** The middle of a slice's room: on the slice, whatever its shape. */
      spot: async (name) => {
        const f = p.locator('.cp-wm .cp-wheel-slot', { has: p.locator('.cp-kf-label', { hasText: new RegExp(`^${name}$`) }) }).locator('.cp-kf');
        const b = await f.boundingBox();
        return [b.x + b.width / 2, b.y + b.height / 2];
      },
      centre: async () => {
        const b = await p.locator('.cp-wm-hub').boundingBox();
        return [b.x + b.width / 2, b.y + b.height / 2];
      },
    };
    return w;
  };
  const PAUSE = 450; // past the moment a new ring takes no press

  // ---- Mouse ----
  let w = await open();
  let { p } = w;
  await w.shot('wide-first');
  const click = async (name) => {
    await p.mouse.click(...(await w.spot(name)));
    await p.waitForTimeout(PAUSE);
  };
  is('the first ring', await w.names(), 'Lights,Turret,Ship,Pages,All pages');
  is('a group says that it opens', await w.key('Ship').getAttribute('aria-label'), 'Ship, opens 4');
  ok('and has its mark', (await p.locator('.cp-wm-opens').count()) === 2);
  await p.mouse.move(...(await w.spot('Ship')));
  await p.waitForTimeout(100);
  ok('the hub says what the slice under the pointer does', /Ship/.test(await w.hub().textContent()) && /OPENS 4/.test(await w.hub().textContent()), (await w.hub().textContent()).trim());
  await click('Ship');
  is('a click opens the group', await w.names(), 'Gear,Destruct,Shields,Tools');
  is('and sends nothing', await w.sent(), '');
  await w.shot('wide-group');
  await click('Tools');
  is('a ring below that', `${await w.ring()} ${await w.names()}`, '2.3 Ping,Starmap');
  await click('Ping');
  is('an action two rings down: once', await w.sent(), 'v_invoke_ping');
  is('and the ring stays open', await w.ring(), '2.3');
  await p.mouse.click(...(await w.centre()));
  await p.waitForTimeout(PAUSE);
  is('the hub goes one ring back', await w.ring(), '2');
  await click('Destruct');
  const dialog = p.getByRole('alertdialog').or(p.getByRole('dialog'));
  ok('a dangerous action inside a group asks', (await dialog.count()) > 0 && (await w.sent()) === 'v_invoke_ping', await w.sent());
  await p.waitForTimeout(8600);
  is('the wheel waits for the answer', await w.ring(), '2');
  await p.keyboard.press('Escape');
  await p.waitForTimeout(400);
  is('Cancel sends nothing, the ring is still open', `${await w.sent()} ${await w.ring()}`, 'v_invoke_ping 2');
  await click('Shields');
  is('a slice to be held: a click sends nothing', await w.sent(), 'v_invoke_ping');
  await p.mouse.move(...(await w.spot('Shields')));
  await p.mouse.down();
  await p.waitForTimeout(900);
  await p.mouse.up();
  await p.waitForTimeout(300);
  is('held 0.9 s it goes once', await w.sent(), 'v_invoke_ping,v_power_set_shields_off');
  await p.mouse.move(5, 5);
  await p.waitForTimeout(8600);
  is('eight seconds without a press: the first ring', await w.ring(), '');
  await p.mouse.dblclick(...(await w.spot('Ship')));
  await p.waitForTimeout(PAUSE);
  is('a double click opens a group and presses nothing in it', `${await w.ring()}|${await w.sent()}`, '2|v_invoke_ping,v_power_set_shields_off');
  await p.mouse.click(...(await w.centre()));
  await p.waitForTimeout(PAUSE);
  // Pages of the design.
  await click('Pages');
  is('every page, a page with pages under it as a group', await w.names(), 'Flight,Turret,Ground vehicle,On foot,Mining,Missions,Stats');
  await w.shot('wide-pages');
  await click('Flight');
  is('its ring: the page and those under it', await w.names(), 'Flight,Targets,Power,Landing');
  await click('Power');
  is('a page slice opens that page', await w.page(), 'Power');
  is('and the wheel is at its first ring', await w.ring(), '');
  await click('Turret');
  is('a page by its name', await w.page(), 'Turret');
  await click('All pages');
  ok('the overview opens', (await p.locator('[data-overview]').count()) === 1);
  is('none of it sent anything', await w.sent(), 'v_invoke_ping,v_power_set_shields_off');
  // A slide with the mouse from the hub.
  await p.keyboard.press('Escape');
  await p.waitForTimeout(300);
  const slide = async (to, up = true) => {
    await p.mouse.move(...(await w.centre()));
    await p.mouse.down();
    await p.mouse.move(...to, { steps: 8 });
    await p.waitForTimeout(60);
    if (up) await p.mouse.up();
    await p.waitForTimeout(PAUSE);
  };
  await slide(await w.spot('Lights'), false);
  ok('a slide marks the slice under it', (await p.locator('.cp-wheel-slot[data-over]').count()) === 1);
  await w.shot('wide-slide');
  await p.mouse.up();
  await p.waitForTimeout(300);
  is('let go on an action: once', await w.sent(), 'v_invoke_ping,v_power_set_shields_off,v_lights');
  await w.ctx.close();

  // ---- Keyboard ----
  w = await open();
  p = w.p;
  const focus = () => p.evaluate(() => (document.activeElement?.closest('.cp-wheel-slot')?.querySelector('.cp-kf-label')?.textContent ?? document.activeElement?.getAttribute('aria-label') ?? '').trim());
  await p.keyboard.press('Tab');
  await w.key('Lights').focus();
  await p.keyboard.press('ArrowRight');
  await p.keyboard.press('ArrowRight');
  is('arrows go round', await focus(), 'Ship');
  await p.keyboard.press('Enter');
  await p.waitForTimeout(PAUSE);
  is('Enter opens the group, the focus on its first slice', `${await w.ring()} ${await focus()}`, '2 Gear');
  await p.keyboard.press('ArrowLeft');
  await p.keyboard.press('Enter');
  await p.waitForTimeout(PAUSE);
  is('Enter goes a ring further', `${await w.ring()} ${await focus()}`, '2.3 Ping');
  await p.keyboard.press('Escape');
  await p.waitForTimeout(PAUSE);
  is('Escape goes back to the group', `${await w.ring()} ${await focus()}`, '2 Tools');
  await p.keyboard.press('Backspace');
  await p.waitForTimeout(PAUSE);
  is('and so does Backspace', `${await w.ring()} ${await focus()}`, ' Ship');
  is('nothing was sent on the way', await w.sent(), '');
  await p.keyboard.press('Home');
  await p.keyboard.press('Enter');
  await p.waitForTimeout(300);
  is('Enter on an action: once', await w.sent(), 'v_lights');
  ok('every key has a name', (await p.locator('.cp-wm button').evaluateAll((l) => l.every((b) => (b.getAttribute('aria-label') ?? b.textContent).trim().length > 1))));
  await w.shot('wide-keyboard');
  await w.ctx.close();

  // ---- A slide given up, and a second Enter ----
  w = await open();
  p = w.p;
  const half = async (to) => {
    await p.mouse.move(...(await w.centre()));
    await p.mouse.down();
    await p.mouse.move(...to, { steps: 8 });
    await p.waitForTimeout(60);
  };
  const let_go = async () => {
    const over = await p.locator('.cp-wheel-slot[data-over]').count();
    await p.mouse.up();
    await p.waitForTimeout(PAUSE);
    return over;
  };
  for (const [what, stop] of [
    ['the window loses the focus', () => p.evaluate(() => window.dispatchEvent(new Event('blur')))],
    ['Escape', () => p.keyboard.press('Escape')],
    // The browser tells of it with the pointer's next move.
    ['the pointer is lost', async () => {
      await p.evaluate(() => document.querySelector('.cp-wm-hub').releasePointerCapture(1));
      const [x, y] = await w.spot('Lights');
      await p.mouse.move(x + 3, y + 3);
    }],
  ]) {
    await half(await w.spot('Lights'));
    const before = await p.locator('.cp-wheel-slot[data-over]').count();
    await stop();
    await p.waitForTimeout(60);
    const over = await let_go();
    is(`first ring, ${what} during a slide: let go, nothing is pressed`, `${before} ${over} ${await w.ring()}|${await w.sent()}`, '1 0 |');
  }
  const at0 = await w.page();
  await w.key('Lights').focus();
  await half(await w.spot('Lights'));
  // The mouse button moved the focus: the page's keys work from any slice.
  await w.key('Lights').focus();
  await p.keyboard.press('PageDown');
  await p.waitForTimeout(200);
  const at1 = await w.page();
  await let_go();
  is('the page turned during a slide: nothing is pressed, the page stays', `${at1 !== at0} ${(await w.page()) === at1} ${await w.sent()}`, 'true true ');
  await p.mouse.click(...(await w.spot('Ship')));
  await p.waitForTimeout(PAUSE);
  is('the next press is one again', await w.ring(), '2');
  await half(await w.spot('Gear'));
  await p.keyboard.press('Escape');
  await let_go();
  is('Escape during a slide in a group gives up the slide only', `${await w.ring()}|${await w.sent()}`, '2|');
  await half(await w.spot('Gear'));
  await let_go();
  is('and the slide after it presses', await w.sent(), 'v_toggle_landing_system');
  await p.mouse.move(5, 5);
  await p.mouse.click(...(await w.centre()));
  await p.waitForTimeout(PAUSE);
  await w.key('Ship').focus();
  await p.keyboard.press('Enter');
  await p.waitForTimeout(60);
  await p.keyboard.press('Enter');
  await p.waitForTimeout(PAUSE);
  is('a second Enter right after the first presses nothing in the ring that came', `${await w.ring()}|${await w.sent()}`, '2|v_toggle_landing_system');
  await p.waitForTimeout(8600);
  is('the ring stays open under someone who is in it by keys', await w.ring(), '2');
  await p.keyboard.press('Escape');
  await p.waitForTimeout(PAUSE);
  ok('the first ring is announced', /First ring: 5 slices/.test(await p.locator('.cp-wm > [role=status]').textContent()));
  await w.ctx.close();

  // ---- A finger ----
  for (const touchOnly of [false, true]) {
    const how = touchOnly ? ' (touch events only)' : '';
    w = await open({ input: 'touch', touchOnly });
    p = w.p;
    const cdp = await w.ctx.newCDPSession(p);
    const drag = async (from, to, end = true) => {
      await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x: from[0], y: from[1] }] });
      for (let i = 1; i <= 8; i++) {
        await cdp.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [{ x: from[0] + ((to[0] - from[0]) * i) / 8, y: from[1] + ((to[1] - from[1]) * i) / 8 }] });
        await p.waitForTimeout(16);
      }
      if (end) await cdp.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
      await p.waitForTimeout(PAUSE);
    };
    const tap = async (at) => {
      await p.touchscreen.tap(...at);
      await p.waitForTimeout(PAUSE);
    };
    const start = await w.page();
    await tap(await w.spot('Ship'));
    is(`a tap opens a group${how}`, `${await w.ring()}|${await w.sent()}`, '2|');
    await tap(await w.centre());
    is(`a tap on the hub goes back${how}`, await w.ring(), '');
    await drag(await w.centre(), await w.spot('Ship'));
    is(`a slide onto a group opens it and sends nothing${how}`, `${await w.ring()}|${await w.sent()}|${await w.page()}`, `2||${start}`);
    await drag(await w.centre(), await w.spot('Destruct'));
    ok(`a slide onto a dangerous action asks${how}`, (await p.getByRole('alertdialog').or(p.getByRole('dialog')).count()) > 0 && (await w.sent()) === '', await w.sent());
    await p.keyboard.press('Escape');
    await p.waitForTimeout(400);
    await drag(await w.centre(), await w.spot('Shields'));
    ok(`a slide onto a slice to be held sends nothing and says so${how}`, (await w.sent()) === '' && /Hold/.test(await w.hub().textContent()), (await w.hub().textContent()).trim());
    const c = await w.centre();
    await drag(c, [c[0] + 700, c[1]]);
    is(`a slide past the wheel does nothing${how}`, `${await w.ring()}|${await w.sent()}|${await w.page()}`, `2||${start}`);
    // Out and back to the middle.
    const g = await w.spot('Gear');
    await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x: c[0], y: c[1] }] });
    for (const q of [[(c[0] + g[0]) / 2, (c[1] + g[1]) / 2], g, c]) {
      await cdp.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [{ x: q[0], y: q[1] }] });
      await p.waitForTimeout(30);
    }
    await cdp.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
    await p.waitForTimeout(PAUSE);
    is(`a slide back to the middle does nothing, not even Back${how}`, `${await w.ring()}|${await w.sent()}`, '2|');
    await drag(await w.centre(), await w.spot('Gear'));
    is(`a slide onto an action sends it once${how}`, `${await w.sent()}|${await w.page()}`, `v_toggle_landing_system|${start}`);
    // A second finger gives the slide up; the first one's lift is no press, no Back and no swipe.
    const c2 = await w.centre();
    const g2 = await w.spot('Gear');
    const point = (type, ...l) => cdp.send('Input.dispatchTouchEvent', { type, touchPoints: l.map(([x, y], id) => ({ x, y, id })) });
    await point('touchStart', c2);
    await point('touchMove', [(c2[0] + g2[0]) / 2, (c2[1] + g2[1]) / 2]);
    await point('touchMove', g2);
    await p.waitForTimeout(50);
    const set = await p.locator('.cp-wheel-slot[data-over]').count();
    await point('touchStart', g2, [c2[0], c2[1] + 4]);
    await p.waitForTimeout(50);
    const left = await p.locator('.cp-wheel-slot[data-over]').count();
    await point('touchEnd', [c2[0], c2[1] + 4]);
    await point('touchEnd');
    await p.waitForTimeout(PAUSE);
    is(`a second finger gives a slide up${how}`, `${set} ${left} ${await w.ring()}|${await w.sent()}|${await w.page()}`, `1 0 2|v_toggle_landing_system|${start}`);
    if (!touchOnly) {
      await tap(await w.centre());
      const from = await w.spot('Lights');
      await drag(from, [from[0] - 500, from[1]]);
      is('a page swipe over a slice turns the page and presses nothing', `${await w.sent()}|${(await w.page()) !== start}`, 'v_toggle_landing_system|true');
    }
    await w.ctx.close();
  }

  // ---- A screen that only shows ----
  w = await open({ extra: '&telemetry=on' });
  p = w.p;
  await p.mouse.click(...(await w.spot('Ship')));
  await p.waitForTimeout(PAUSE);
  is('no game actions: a group still opens', await w.ring(), '2');
  await p.mouse.click(...(await w.spot('Gear')));
  await p.waitForTimeout(300);
  is('and its actions send nothing', await w.sent(), '');
  await p.mouse.click(...(await w.centre()));
  await p.waitForTimeout(PAUSE);
  await p.mouse.click(...(await w.spot('Turret')));
  await p.waitForTimeout(300);
  is('a page slice works there', await w.page(), 'Turret');
  await w.ctx.close();

  // ---- Shapes: at least 44 px a slice, "More" where they would be smaller ----
  const many = structuredClone(WHEEL);
  many.elements[0].items = Array.from({ length: 12 }, (_, i) => ({ label: `P${i + 1}`, page: `P${i + 1}` }));
  for (const [name, o] of [
    ['strip', { width: 1920, height: 480, input: 'touch', size: [16, 12] }],
    ['phone', { width: 390, height: 844, input: 'touch', size: [24, 6] }],
    ['small-many', { width: 800, height: 480, input: 'touch', size: [4, 6], panel: many }],
  ]) {
    w = await open(o);
    p = w.p;
    const small = () => p.locator('.cp-wm .ab-btn').evaluateAll((l) => l.map((e) => { const r = e.getBoundingClientRect(); return Math.min(r.width, r.height); }).filter((x) => x < 43.5).length);
    is(`${name}: no slice under 44 px`, String(await small()), '0');
    ok(`${name}: ${await p.locator('.cp-wm').getAttribute('data-form')}`, true, await w.names());
    ok(`${name}: the group says that it opens`, name === 'small-many' || /Opens 4/.test(await w.key('Ship').textContent()));
    await w.shot(name);
    if (name === 'small-many') {
      const seen = new Set();
      for (let i = 0; i < 8; i++) {
        (await w.names()).split(',').forEach((n) => seen.add(n));
        if ((await w.key('More').count()) === 0) break;
        await p.touchscreen.tap(...(await w.spot('More')));
        await p.waitForTimeout(PAUSE);
      }
      is('More goes through every slice', String([...seen].filter((n) => /^P\d/.test(n)).length), '12');
    } else {
      await p.touchscreen.tap(...(await w.spot('Ship')));
      await p.waitForTimeout(PAUSE);
      is(`${name}: a group's ring, none under 44 px`, `${await w.ring()} ${await small()}`, '2 0');
      await w.shot(`${name}-group`);
    }
    await w.ctx.close();
  }

  // ---- The editor ----
  const e = await open({ width: 1600, height: 1000, editor: true });
  p = e.p;
  await p.locator('.dz-overlay .dz-el').first().click();
  const rows = () => p.locator('[data-slice]').evaluateAll((l) => l.map((x) => x.querySelector('span').textContent.replace(/^\d+\. /, '').trim()).join());
  const btn = (name) => p.getByRole('button', { name, exact: true });
  await p.locator('[data-slice]').first().waitFor();
  is('the editor lists the first ring', await rows(), 'Lights,Turret,Ship,Pages,All pages');
  await btn('Move Lights down').click();
  is('move', await rows(), 'Turret,Lights,Ship,Pages,All pages');
  await p.getByLabel('Put Lights into a group').selectOption({ label: 'Ship' });
  is('into a group', await rows(), 'Turret,Ship,Pages,All pages');
  await btn('Edit its 5 slices').click();
  is('the ring of that group', await rows(), 'Gear,Destruct,Shields,Tools,Lights');
  await p.locator('[data-slice="4"]').getByRole('button', { name: /^Take out of/ }).click();
  await btn('First ring').click();
  is('out again, after its group', await rows(), 'Turret,Ship,Lights,Pages,All pages');
  await p.locator('[data-slice="2"]').getByRole('button', { name: 'Put into a new group' }).click();
  is('a new group around it', await rows(), 'Turret,Ship,Group,Pages,All pages');
  ok('a group that holds more than one cannot become something else unasked', await p.locator('[data-slice="1"] select').evaluateAll((l) => [...l.find((x) => [...x.options].some((o) => o.value === 'group')).options].every((o) => o.disabled === (o.value !== 'group'))));
  await p.locator('[data-slice="2"]').getByLabel('Words').fill('');
  await p.waitForTimeout(200);
  ok('a group without its words holds Save back and says why', (await btn('Save').isDisabled()) && (await p.getByText(/Type its words/).count()) > 0);
  await p.locator('[data-slice="2"]').getByLabel('Words').fill('Group');
  await btn('Remove Turret').click();
  await p.getByRole('button', { name: /^Undo/ }).first().click();
  await p.waitForTimeout(200);
  // Undo lets go of the element.
  await p.locator('.dz-overlay .dz-el').first().click();
  is('undo', await rows(), 'Turret,Ship,Group,Pages,All pages');
  const again = p.locator('.cp-wm').last();
  await again.scrollIntoViewIfNeeded();
  const f = await again.locator('.cp-wheel-slot', { hasText: 'Ship' }).locator('.cp-kf').boundingBox();
  await p.mouse.click(f.x + f.width / 2, f.y + f.height / 2);
  await p.waitForTimeout(PAUSE);
  is('Try it opens a group', await again.getAttribute('data-ring'), '1');
  const g = await again.locator('.cp-wheel-slot', { hasText: 'Gear' }).locator('.cp-kf').boundingBox();
  await p.mouse.click(g.x + g.width / 2, g.y + g.height / 2);
  await p.waitForTimeout(300);
  is('and sends nothing', await p.evaluate(() => (window.__mockTriggers ?? []).length + ''), '0');
  if (out) await p.screenshot({ path: path.join(out, 'editor.png') });
  await e.ctx.close();

  ok('no page error', errors.length === 0, errors.join(' | '));
  await browser.close();
  console.log(bad ? `${bad} NOT OK` : 'all ok');
  process.exit(bad ? 1 : 0);
})();
