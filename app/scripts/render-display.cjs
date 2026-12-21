// Headless renders and touch checks of the telemetry display window (docs/plans/specs/
// telemetry-display-window.md) against `vite preview` on the mock backend: the Corsair Xeneon
// Edge lying down (2560x720) and upright (720x2560), 1920x540 and 1280x360, dark and light, with
// touch on. Never opens a window. The webview zoom Rust sets (display.rs `zoom_for`) is
// reproduced with a smaller viewport and a device scale factor: 2560x720 at zoom 1.5 is a
// 1707x480 page at DPR 1.5.
//
//   npm run build && npx vite preview --host 127.0.0.1 --port 4317
//   PLAYWRIGHT_CORE=/path/to/playwright-core [CHROMIUM_PATH=/path/to/chrome] node scripts/render-display.cjs [filter]
//
// `filter` is plain text, not a pattern: only renders whose tag (`2560x720-ship-dark`, `main`)
// contains it run.
//
// Writes PNGs to ../.tmp/renders/display (RENDER_DIR overrides) and exits non-zero when a check
// fails: horizontal overflow, a control under 44x44 CSS px or closer than 8 px to the next,
// text under 16 device px at the Edge sizes, a cockpit taller than the 2560x720 window in a
// ship, a context menu that is not prevented, tabs that do not follow a tap or a swipe, keys.
// `main` renders the main window's Live screen too (its "Open telemetry display" button).
// `mode` renders the three window modes (Windowed, Borderless, Fullscreen) at 2560x720 and
// 1280x360, dark and light, and checks what the bar shows in each (handle, Close, resize edges).
// `follow` renders the bar with "Follow what I'm doing" on; `follow-walk` (by name only, about a
// minute) walks the mock's contexts (`?context=walk`) and checks the page follows them: not on
// open, not after a page picked by hand, not within 10 s of a touch.
// The other renders are borderless (the Edge's mode).
const { chromium } = require(process.env.PLAYWRIGHT_CORE || 'playwright-core');
const fs = require('fs');
const path = require('path');
const OUT = (process.env.RENDER_DIR || path.resolve(__dirname, '../../.tmp/renders')) + '/display';
const BASE = process.env.BASE_URL || 'http://127.0.0.1:4317/';
const filter = process.argv[2] || '';
/** Whether a render's tag matches the command-line filter (a plain substring, never a pattern). */
const wanted = (tag) => !filter || tag.includes(filter);
fs.mkdirSync(OUT, { recursive: true });

/** Window size -> the page the zoomed webview shows (logical px / zoom) and the zoom. */
function zoomFor(w, h) {
  return Math.round(Math.min(3, Math.max(1, Math.min(w, h) / 480)) * 20) / 20;
}
const SIZES = [
  { id: '2560x720', w: 2560, h: 720, edge: true },
  { id: '720x2560', w: 720, h: 2560, edge: true },
  { id: '1920x540', w: 1920, h: 540 },
  { id: '1280x360', w: 1280, h: 360 },
];
const STATES = [
  { id: 'ship', q: '&telemetry=missions' },
  { id: 'menu', q: '&telemetry=missions&away=menu' },
  { id: 'busy', q: '&telemetry=missions&missions=busy', page: 'missions' },
  { id: 'quiet', q: '&telemetry=missions&missions=quiet', page: 'missions' },
  { id: 'session', q: '&telemetry=missions', page: 'session' },
  { id: 'nomissions', q: '&telemetry=on', page: 'missions' },
  { id: 'off', q: '' },
  // Alert sounds on: the bar's Mute button (docs/plans/specs/alert-sounds.md).
  { id: 'sound', q: '&telemetry=missions&alerts=muted' },
];

const failures = [];
const fail = (tag, msg) => {
  failures.push(`${tag}: ${msg}`);
  console.log(`FAIL ${tag}: ${msg}`);
};

/** Every visible control in the display: size and the gap to its nearest neighbour. */
const measureTargets = () => {
  const root = document.querySelector('.td-root');
  const shown = (el) => {
    if (el.closest('[inert]')) return false;
    const r = el.getBoundingClientRect();
    if (r.width === 0 || r.height === 0) return false;
    const cs = getComputedStyle(el);
    return cs.visibility !== 'hidden' && cs.display !== 'none' && r.bottom > 0 && r.right > 0 && r.top < innerHeight && r.left < innerWidth;
  };
  const els = [...root.querySelectorAll('button, [role="tab"], [role="button"], a[href], summary, select, input:not([type="hidden"])')].filter(shown);
  const rects = els.map((el) => ({ el, r: el.getBoundingClientRect() }));
  const name = (el) => (el.getAttribute('aria-label') || el.textContent || el.tagName).trim().replace(/\s+/g, ' ').slice(0, 40);
  const small = rects.filter(({ r }) => r.width < 43.5 || r.height < 43.5).map(({ el, r }) => `${name(el)} ${Math.round(r.width)}x${Math.round(r.height)}`);
  const close = [];
  for (let i = 0; i < rects.length; i++) {
    for (let j = i + 1; j < rects.length; j++) {
      const a = rects[i].r;
      const b = rects[j].r;
      if (rects[i].el.contains(rects[j].el) || rects[j].el.contains(rects[i].el)) continue;
      const dx = Math.max(0, Math.max(a.left, b.left) - Math.min(a.right, b.right));
      const dy = Math.max(0, Math.max(a.top, b.top) - Math.min(a.bottom, b.bottom));
      if (Math.max(dx, dy) < 7.5) close.push(`${name(rects[i].el)} / ${name(rects[j].el)} ${Math.round(Math.max(dx, dy))}px`);
    }
  }
  return { count: rects.length, small, close };
};

/** The smallest visible text, in CSS px, and where. */
const smallestText = () => {
  const root = document.querySelector('.td-root');
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  let min = Infinity;
  let where = '';
  for (let n = walker.nextNode(); n; n = walker.nextNode()) {
    if (!n.textContent.trim()) continue;
    const el = n.parentElement;
    if (!el || el.closest('[inert], .sr-only, [aria-hidden="true"]')) continue;
    const r = el.getBoundingClientRect();
    if (r.width === 0 || r.height === 0 || r.bottom <= 0 || r.top >= innerHeight || r.right <= 0 || r.left >= innerWidth) continue;
    const cs = getComputedStyle(el);
    if (cs.visibility === 'hidden' || cs.display === 'none') continue;
    const px = parseFloat(cs.fontSize);
    if (px < min) {
      min = px;
      where = n.textContent.trim().slice(0, 40);
    }
  }
  return { min, where, dpr: devicePixelRatio };
};

(async () => {
  const browser = await chromium.launch(process.env.CHROMIUM_PATH ? { executablePath: process.env.CHROMIUM_PATH } : {});
  for (const size of SIZES) {
    const zoom = zoomFor(size.w, size.h);
    const viewport = { width: Math.round(size.w / zoom), height: Math.round(size.h / zoom) };
    for (const theme of ['dark', 'light']) {
      const ctx = await browser.newContext({ viewport, deviceScaleFactor: zoom, hasTouch: true, isMobile: false, colorScheme: theme, reducedMotion: 'reduce' });
      for (const s of STATES) {
        const tag = `${size.id}-${s.id}-${theme}`;
        if (!wanted(tag)) continue;
        // The other states once, in dark: the sizes and themes are what the ship state is for.
        if (s.id !== 'ship' && theme === 'light' && !size.edge) continue;
        const page = await ctx.newPage();
        const errors = [];
        page.on('pageerror', (e) => errors.push(String(e)));
        await page.addInitScript((p) => {
          try {
            if (p) localStorage.setItem('starorg.telemetry.display.page', p);
            else localStorage.removeItem('starorg.telemetry.display.page');
            localStorage.setItem('starorg.telemetry.display.frame', 'borderless');
          } catch {
            /* none */
          }
        }, s.page ?? null);
        await page.goto(`${BASE}?window=display&backend=mock&state=ready&theme=${theme}${s.q}`);
        await page.locator('.td-root').waitFor();
        await page.waitForTimeout(s.id === 'off' ? 600 : 1600);
        await page.screenshot({ path: `${OUT}/${tag}.png` });
        if (errors.length) fail(tag, `page errors: ${errors.join(' | ')}`);

        const over = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
        if (over > 1) fail(tag, `horizontal document overflow ${over}px`);
        const t = await page.evaluate(measureTargets);
        if (t.small.length) fail(tag, `controls under 44x44: ${t.small.join('; ')}`);
        if (t.close.length) fail(tag, `controls closer than 8px: ${t.close.slice(0, 6).join('; ')}`);
        if (size.edge) {
          const txt = await page.evaluate(smallestText);
          if (txt.min * txt.dpr < 15.95) fail(tag, `text ${txt.min}px x DPR ${txt.dpr} = ${(txt.min * txt.dpr).toFixed(1)} device px ("${txt.where}")`);
        }
        // How much the shown page scrolls (reported; a failure for the cockpit in a ship on
        // the Edge lying down and at the 1920x540 a new window opens at).
        const v = await page.evaluate(() => {
          const p = [...document.querySelectorAll('[role="tabpanel"]')].find((x) => !x.hasAttribute('inert'));
          return p ? [p.id.replace('td-panel-', ''), p.scrollHeight - p.clientHeight] : ['none', 0];
        });
        if (v[1] > 1) console.log(`${tag}: the ${v[0]} page scrolls ${v[1]}px`);
        if (s.id === 'ship' && (size.id === '2560x720' || size.id === '1920x540') && v[1] > 1) fail(tag, `cockpit page overflows vertically by ${v[1]}px`);
        await page.close();
      }
      await ctx.close();
    }
  }

  // The three window modes: what the bar shows in each, light and dark.
  for (const size of SIZES.filter((x) => x.id === '2560x720' || x.id === '1280x360')) {
    const zoom = zoomFor(size.w, size.h);
    const viewport = { width: Math.round(size.w / zoom), height: Math.round(size.h / zoom) };
    for (const theme of ['dark', 'light']) {
      for (const mode of ['windowed', 'borderless', 'fullscreen']) {
        const tag = `${size.id}-mode-${mode}-${theme}`;
        if (!wanted(tag) && !wanted('mode')) continue;
        const ctx = await browser.newContext({ viewport, deviceScaleFactor: zoom, hasTouch: true, colorScheme: theme, reducedMotion: 'reduce' });
        const page = await ctx.newPage();
        const errors = [];
        page.on('pageerror', (e) => errors.push(String(e)));
        await page.addInitScript((f) => {
          try {
            localStorage.removeItem('starorg.telemetry.display.page');
            localStorage.setItem('starorg.telemetry.display.frame', f);
          } catch {
            /* none */
          }
        }, mode === 'fullscreen' ? 'borderless' : mode);
        await page.goto(`${BASE}?window=display&backend=mock&state=ready&theme=${theme}&telemetry=missions`);
        await page.locator('.td-root').waitFor();
        await page.waitForTimeout(1200);
        if (mode === 'fullscreen') {
          await page.locator('#td-mode-fullscreen').click();
          await page.waitForTimeout(400);
        }
        await page.screenshot({ path: `${OUT}/${tag}.png` });
        if (errors.length) fail(tag, `page errors: ${errors.join(' | ')}`);
        const seen = await page.evaluate(() => ({
          checked: document.querySelector('[role="radiogroup"] [aria-checked="true"]')?.id ?? '',
          close: [...document.querySelectorAll('.td-bar button')].some((b) => /^\s*Close\s*$/.test(b.textContent || '')),
          drag: document.querySelector('.td-handle')?.hasAttribute('data-tauri-drag-region') ?? false,
          edges: document.querySelectorAll('.td-resize').length,
          over: document.documentElement.scrollWidth - document.documentElement.clientWidth,
        }));
        const want = { windowed: { close: false, drag: false, edges: 0 }, borderless: { close: true, drag: true, edges: 8 }, fullscreen: { close: true, drag: false, edges: 0 } }[mode];
        if (seen.checked !== `td-mode-${mode}`) fail(tag, `the bar shows ${seen.checked}, not ${mode}`);
        if (seen.close !== want.close) fail(tag, `Close ${seen.close ? 'shown' : 'missing'}`);
        if (seen.drag !== want.drag) fail(tag, `drag handle ${seen.drag ? 'on' : 'off'}`);
        if (seen.edges !== want.edges) fail(tag, `${seen.edges} resize edges, not ${want.edges}`);
        if (seen.over > 1) fail(tag, `horizontal document overflow ${seen.over}px`);
        const t = await page.evaluate(measureTargets);
        if (t.small.length) fail(tag, `controls under 44x44: ${t.small.join('; ')}`);
        if (t.close.length) fail(tag, `controls closer than 8px: ${t.close.slice(0, 6).join('; ')}`);
        if (mode === 'borderless') {
          // A touch on an edge starts no resize and is not swallowed by the page: only a mouse or pen would.
          const cursors = await page.evaluate(() => [...document.querySelectorAll('.td-resize')].map((e) => `${e.dataset.resize}:${getComputedStyle(e).cursor}`).join(','));
          if (!/North:ns-resize/.test(cursors) || !/SouthEast:nwse-resize/.test(cursors) || !/West:ew-resize/.test(cursors)) fail(tag, `resize cursors: ${cursors}`);
          // With the mouse away from the edges: a touch at an edge reaches the page (the strips
          // take no pointer). Chromium's mouse starts at 0,0, a corner, so move it in first.
          const box = await page.evaluate(() => [window.innerWidth, window.innerHeight]);
          await page.mouse.move(box[0] / 2, box[1] / 2);
          await page.waitForTimeout(100);
          const hit = await page.evaluate(() => {
            const w = window.innerWidth, h = window.innerHeight;
            return [[2, h / 2], [w - 2, h / 2], [w / 2, h - 2], [w - 2, 2]].map(([x, y]) => document.elementFromPoint(x, y)?.closest('.td-resize')?.getAttribute('data-resize') ?? '').filter(Boolean);
          });
          if (hit.length) fail(tag, `resize edges take a touch: ${hit.join(',')}`);
          // A mouse over the right edge arms them; Close is never under the top-right corner.
          await page.mouse.move(box[0] - 2, box[1] / 2);
          await page.waitForTimeout(100);
          const armed = await page.evaluate(() => document.elementFromPoint(window.innerWidth - 2, window.innerHeight / 2)?.closest('.td-resize')?.getAttribute('data-resize') ?? '');
          if (armed !== 'East') fail(tag, `a mouse at the right edge finds ${armed || 'no edge'}`);
          const closeUnderCorner = await page.evaluate(() => {
            const c = document.querySelector('[data-resize="NorthEast"]')?.getBoundingClientRect();
            const b = [...document.querySelectorAll('.td-bar button')].find((x) => /^\s*Close\s*$/.test(x.textContent || ''))?.getBoundingClientRect();
            return !!(c && b && b.right > c.left && b.top < c.bottom);
          });
          if (closeUnderCorner) fail(tag, 'the top-right resize corner covers Close');
        }
        await ctx.close();
      }
    }
  }

  // Behaviour: context menu, tabs by tap and by swipe, keys (2560x720, dark).
  {
    const ctx = await browser.newContext({ viewport: { width: 1707, height: 480 }, deviceScaleFactor: 1.5, hasTouch: true, colorScheme: 'dark' });
    const page = await ctx.newPage();
    await page.addInitScript(() => localStorage.setItem('starorg.telemetry.display.frame', 'borderless'));
    await page.goto(`${BASE}?window=display&backend=mock&state=ready&telemetry=missions`);
    await page.locator('.td-root').waitFor();
    await page.waitForTimeout(800);
    const prevented = await page.evaluate(() => {
      const el = document.querySelector('.td-root main') || document.body;
      const ev = new MouseEvent('contextmenu', { bubbles: true, cancelable: true });
      el.dispatchEvent(ev);
      return ev.defaultPrevented;
    });
    if (!prevented) fail('behaviour', 'the context menu is not prevented');
    const selected = () => page.evaluate(() => document.querySelector('[role="tab"][aria-selected="true"]')?.id ?? '');
    for (const p of ['missions', 'session', 'cockpit']) {
      await page.locator(`#td-tab-${p}`).tap();
      await page.waitForTimeout(1500);
      if ((await selected()) !== `td-tab-${p}`) fail('behaviour', `a tap on ${p} did not select it`);
      const left = await page.evaluate(() => document.querySelector('.td-pages').scrollLeft);
      const want = ['cockpit', 'missions', 'session'].indexOf(p) * 1707;
      if (Math.abs(left - want) > 2) fail('behaviour', `the ${p} tab scrolled to ${left}, not ${want}`);
    }
    // A real finger: touch events through CDP, not a scrollTo (a page that keeps the drag to
    // itself passes a scrollTo and fails a finger).
    const cdp = await ctx.newCDPSession(page);
    const swipe = async (fromX, toX) => {
      const y = 480 * 0.6;
      await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x: fromX, y }] });
      for (let i = 1; i <= 20; i++) {
        await cdp.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [{ x: fromX + ((toX - fromX) * i) / 20, y }] });
        await page.waitForTimeout(16);
      }
      await cdp.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
      await page.waitForTimeout(1500);
    };
    await swipe(1707 * 0.8, 1707 * 0.2);
    if ((await selected()) !== 'td-tab-missions') fail('behaviour', `a swipe left from the cockpit selected ${await selected()}, not missions`);
    await swipe(1707 * 0.8, 1707 * 0.2);
    if ((await selected()) !== 'td-tab-session') fail('behaviour', `a second swipe left selected ${await selected()}, not session`);
    await swipe(1707 * 0.2, 1707 * 0.8);
    if ((await selected()) !== 'td-tab-missions') fail('behaviour', `a swipe right selected ${await selected()}, not missions`);
    if (!/window=display/.test(page.url())) fail('behaviour', `a swipe navigated away: ${page.url()}`);
    await cdp.detach();
    const panelTab = await page.evaluate(() => [...document.querySelectorAll('[role="tabpanel"]')].map((p) => p.tabIndex));
    if (JSON.stringify(panelTab) !== JSON.stringify([-1, 0, -1])) fail('behaviour', `the shown page is not in the Tab order: ${panelTab}`);
    await page.locator('#td-tab-session').focus();
    await page.keyboard.press('Home');
    await page.waitForTimeout(1500);
    if ((await selected()) !== 'td-tab-cockpit') fail('behaviour', 'Home on the tabs did not select the first page');
    await page.keyboard.press('ArrowRight');
    await page.waitForTimeout(1500);
    if ((await selected()) !== 'td-tab-missions') fail('behaviour', 'ArrowRight did not select the next page');
    const inert = await page.evaluate(() => [...document.querySelectorAll('[role="tabpanel"]')].map((p) => p.hasAttribute('inert')));
    if (JSON.stringify(inert) !== JSON.stringify([true, false, true])) fail('behaviour', `inactive pages are not inert: ${inert}`);
    // F11 picks Fullscreen and Esc goes back to the frame it had (the preview shows the mode
    // where headless Chromium has no Fullscreen API; Tauri's in the app).
    const mode = () => page.evaluate(() => document.querySelector('[role="radiogroup"] [aria-checked="true"]')?.id ?? '');
    await page.locator('#td-tab-missions').focus();
    await page.keyboard.press('F11');
    await page.waitForTimeout(400);
    if ((await mode()) !== 'td-mode-fullscreen') fail('behaviour', `F11 left the mode ${await mode()}`);
    await page.keyboard.press('Escape');
    await page.waitForTimeout(400);
    if ((await mode()) !== 'td-mode-borderless') fail('behaviour', `Escape left the mode ${await mode()}, not borderless`);
    // The modes take Left and Right (a radio group).
    await page.locator('#td-mode-borderless').focus();
    await page.keyboard.press('ArrowLeft');
    await page.waitForTimeout(300);
    if ((await mode()) !== 'td-mode-windowed') fail('behaviour', `ArrowLeft on the modes picked ${await mode()}`);
    await page.keyboard.press('ArrowRight');
    await page.waitForTimeout(300);
    if ((await mode()) !== 'td-mode-borderless') fail('behaviour', `ArrowRight on the modes picked ${await mode()}`);
    await page.screenshot({ path: `${OUT}/behaviour-missions.png` });
    await ctx.close();
  }

  // "Follow what I'm doing" (src/lib/follow.ts): the bar's switch on, light and dark, at the
  // Edge's size and the smallest, with the touch checks.
  for (const size of SIZES.filter((x) => x.id === '2560x720' || x.id === '1280x360')) {
    const zoom = zoomFor(size.w, size.h);
    const viewport = { width: Math.round(size.w / zoom), height: Math.round(size.h / zoom) };
    for (const theme of ['dark', 'light']) {
      const tag = `${size.id}-follow-${theme}`;
      if (!wanted(tag)) continue;
      const ctx = await browser.newContext({ viewport, deviceScaleFactor: zoom, hasTouch: true, colorScheme: theme, reducedMotion: 'reduce' });
      const page = await ctx.newPage();
      const errors = [];
      page.on('pageerror', (e) => errors.push(String(e)));
      await page.addInitScript(() => {
        localStorage.setItem('starorg.telemetry.display.frame', 'borderless');
        localStorage.setItem('starorg.telemetry.display.follow', '1');
        localStorage.removeItem('starorg.telemetry.display.page');
      });
      await page.goto(`${BASE}?window=display&backend=mock&state=ready&theme=${theme}&telemetry=missions&context=foot`);
      await page.locator('.td-root').waitFor();
      await page.waitForTimeout(1600);
      await page.screenshot({ path: `${OUT}/${tag}.png` });
      if (errors.length) fail(tag, `page errors: ${errors.join(' | ')}`);
      const sw = await page.evaluate(() => document.querySelector('.td-bar [role="switch"]')?.getAttribute('aria-checked') ?? 'missing');
      if (sw !== 'true') fail(tag, `the Follow switch reads ${sw}`);
      const over = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
      if (over > 1) fail(tag, `horizontal document overflow ${over}px`);
      const t = await page.evaluate(measureTargets);
      if (t.small.length) fail(tag, `controls under 44x44: ${t.small.join('; ')}`);
      if (t.close.length) fail(tag, `controls closer than 8px: ${t.close.slice(0, 6).join('; ')}`);
      await ctx.close();
    }
  }

  // Following through the mock's context walk (`?context=walk`: foot, ship, quantum, ground,
  // mining, salvage, 15 s each from the stream's start). About a minute, so only by name.
  if (filter && 'follow-walk'.includes(filter)) {
    const tag = 'follow-walk';
    const ctx = await browser.newContext({ viewport: { width: 1707, height: 480 }, deviceScaleFactor: 1.5, hasTouch: true, colorScheme: 'dark', reducedMotion: 'reduce' });
    const page = await ctx.newPage();
    await page.addInitScript(() => {
      localStorage.setItem('starorg.telemetry.display.frame', 'borderless');
      localStorage.setItem('starorg.telemetry.display.follow', '1');
      localStorage.setItem('starorg.telemetry.display.page', 'missions');
    });
    const start = Date.now();
    await page.goto(`${BASE}?window=display&backend=mock&state=ready&telemetry=missions&context=walk`);
    await page.locator('.td-root').waitFor();
    const at = async (s) => {
      const left = start + s * 1000 - Date.now();
      if (left > 0) await page.waitForTimeout(left);
    };
    const shown = () => page.evaluate(() => document.querySelector('[role="tab"][aria-selected="true"]')?.id.replace('td-tab-', '') ?? '');
    const now = () => page.evaluate(() => [...document.querySelectorAll('.td-bar span')].find((s) => s.textContent.trim().startsWith('Now:'))?.textContent.trim() ?? '');
    const expect = async (s, want, why) => {
      await at(s);
      const got = await shown();
      console.log(`${tag} ${s}s: ${got} (${await now()})`);
      if (got !== want) fail(tag, `${why}: at ${s}s the ${got} page shows, not ${want}`);
    };
    await expect(8, 'missions', 'a page just opened stays where it was (on foot)');
    await expect(18, 'cockpit', 'into a ship, untouched: the cockpit');
    await page.screenshot({ path: `${OUT}/${tag}-ship.png` });
    await page.locator('#td-tab-missions').tap();
    await expect(28.5, 'missions', 'a page picked by hand stays while the context holds');
    await expect(33, 'cockpit', 'quantum travel, untouched for 10 s: the cockpit');
    await page.screenshot({ path: `${OUT}/${tag}-quantum.png` });
    await page.locator('#td-tab-missions').tap();
    await at(43.5);
    await page.mouse.wheel(0, 40);
    await expect(50, 'missions', 'a ground vehicle, touched 6 s ago: not yet');
    await expect(56, 'cockpit', 'a ground vehicle, left alone 10 s: the cockpit');
    await ctx.close();
  }

  // The main window's Live screen with its new button (1280x800).
  if (wanted('main')) {
    for (const theme of ['dark', 'light']) {
      const ctx = await browser.newContext({ viewport: { width: 1280, height: 800 }, colorScheme: theme, reducedMotion: 'reduce' });
      const page = await ctx.newPage();
      await page.goto(`${BASE}?backend=mock&state=ready&screen=telemetry&telemetry=missions&theme=${theme}`);
      await page.getByRole('button', { name: 'Open telemetry display' }).waitFor();
      await page.waitForTimeout(800);
      await page.screenshot({ path: `${OUT}/main-live-${theme}.png` });
      await ctx.close();
    }
    // With alert sounds on: the quick Mute button next to it.
    for (const theme of ['dark', 'light']) {
      const ctx = await browser.newContext({ viewport: { width: 1280, height: 800 }, colorScheme: theme, reducedMotion: 'reduce' });
      const page = await ctx.newPage();
      await page.goto(`${BASE}?backend=mock&state=ready&screen=telemetry&telemetry=missions&alerts=sound&theme=${theme}`);
      await page.getByRole('button', { name: /Mute sounds/ }).waitFor();
      await page.waitForTimeout(500);
      await page.screenshot({ path: `${OUT}/main-live-sound-${theme}.png`, clip: { x: 0, y: 0, width: 1280, height: 200 } });
      await ctx.close();
    }
  }

  // Settings > Live telemetry > Connection: the display window's mode (closed:
  // Windowed and Borderless; a first-ever user sees Windowed).
  if (wanted('main') || wanted('settings')) {
    for (const theme of ['dark', 'light']) {
      const tag = `settings-display-mode-${theme}`;
      const ctx = await browser.newContext({ viewport: { width: 1280, height: 800 }, colorScheme: theme, reducedMotion: 'reduce' });
      const page = await ctx.newPage();
      await page.goto(`${BASE}?backend=mock&state=ready&screen=settings&telemetry=missions&theme=${theme}`);
      await page.locator('[data-cat="telemetry"]').click();
      await page.locator('#tele-display-mode').waitFor();
      await page.evaluate(() => {
        const m = document.getElementById('main');
        m.scrollTop += document.getElementById('tele-display-mode').getBoundingClientRect().top - m.getBoundingClientRect().top - 200;
      });
      await page.waitForTimeout(500);
      const radios = await page.evaluate(() => [...document.querySelectorAll('#tele-display-mode [aria-checked]')].map((e) => `${e.textContent.trim()}=${e.getAttribute('aria-checked')}`).join(','));
      if (radios !== 'Windowed=true,Borderless=false') fail(tag, `the choices are ${radios}`);
      await page.screenshot({ path: `${OUT}/${tag}.png` });
      await ctx.close();
    }
  }

  await browser.close();
  console.log(failures.length ? `${failures.length} check(s) failed` : 'all display checks passed');
  process.exit(failures.length ? 1 : 0);
})();
