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
// ship, a context menu that is not prevented, tabs that do not follow a tap or a swipe, keys, a
// bar taller than 48 px, on more than one row or with space under it (every size and mode).
// `main` renders the main window's Live screen too (its "Open telemetry display" button).
// `mode` renders the three window modes (Windowed, Borderless, Fullscreen) at 2560x720 and
// 1280x360, dark and light, and checks what the bar shows in each (handle, Close, resize edges).
// `follow` renders the bar with "Follow what I'm doing" on; `follow-walk` (by name only, about a
// minute) walks the mock's contexts (`?context=walk`) and checks the page follows them: not on
// open, not after a page picked by hand, not within 10 s of a touch.
// `actions` renders the Actions page (ActionsPad.svelte, the app's own commands) at every size
// (the Edge upright is the portrait touch panel; its narrow bar shows the quick buttons as icons),
// dark and light: ready (`&telemetry=triggers`) and with game actions off (`&telemetry=on`), and
// checks the buttons, the reason, the bar's Start / Stop, and the dangerous dialog on a tap.
// `quickbar` renders the quick bar under the Cockpit page at every size (with control states, and
// with game actions off: the reason as one slim line, no button) and checks it stays in the window on one row (two
// upright) with a roving tabindex; `quickbar-press` presses from it at 2560x720: pending,
// predicted, the second line's order (Sending…, SENT, Waiting…, No change), and the editor sheet
// by keyboard (focus kept on Move, moved on Remove, a status line, Reset with Undo) saving to
// starorg.cockpit.doc; the Actions page checks no "?" mark, aria-pressed on rows and no bar there.
// `quickbar-walk` (by name only, about 40 s) checks the set never changes under a finger.
// `maker` renders the Actions page and the bar under two ship-maker themes (contrast of the
// buttons' second line).
// `cockpit-buttons` renders the Cockpit page's buttons (stage 1.5) at 2560x720, dark and light:
// idle, a hold in progress, armed, sending, failed, disabled with the window's reason said once,
// and the "Cockpit buttons" setting off; each keeps the target sizes, fits the window and reads
// its badges and reasons at 4.5:1.
// `panel-hold` touches a design's keys: a risky switch is held, an ordinary key tapped, and the alert
// line over them, then on again by touch and by keyboard. `touch-swipe` sends touch events alone (as WebKitGTK may: no pointercancel) to a tap control
// on the Cockpit page: a swipe travelling inside it, and a still finger with a scroll under it,
// send nothing; a still tap sends once. `alone` also checks the display opened alone asks to
// start the stream once (its own start is its join). The Actions page checks one grid (one
// button height, set-row segments on the columns), no two buttons of a group reading the same,
// and no state claimed by an unverified group (no "(on now)", lit edge or aria-pressed).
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
/** Every app command the display window called (the mock records them), checked at the end
 *  against the commands Rust lets the display window call (src-tauri/display-commands.json). */
const calledByDisplay = new Set();
const noteCalls = async (page) => {
  for (const c of await page.evaluate(() => [...(window.__mockCalls ?? [])]).catch(() => [])) calledByDisplay.add(c);
};
const fail = (tag, msg) => {
  failures.push(`${tag}: ${msg}`);
  console.log(`FAIL ${tag}: ${msg}`);
};

/** The bar is one slim row: 48 px at most (44 px targets, 2 px above and below, no margin under
 *  it), every control on the same line. */
const checkBar = async (page, tag) => {
  const bar = await page.evaluate(() => {
    const b = document.querySelector('.td-bar');
    if (!b) return null;
    const r = b.getBoundingClientRect();
    const tops = [...b.querySelectorAll('button')].filter((x) => x.offsetParent && !x.closest('#td-modes')).map((x) => Math.round(x.getBoundingClientRect().top));
    const next = b.nextElementSibling?.getBoundingClientRect().top ?? r.bottom;
    return { h: r.height, rows: new Set(tops).size, margin: parseFloat(getComputedStyle(b).marginBottom) || 0, gap: next - r.bottom };
  });
  if (!bar) return fail(tag, 'no bar');
  if (bar.h > 48.5) fail(tag, `the bar is ${bar.h.toFixed(1)}px tall, not 48 at most`);
  if (bar.rows > 1) fail(tag, `the bar's controls sit on ${bar.rows} rows`);
  if (bar.margin > 0 || bar.gap > 0.5) fail(tag, `space under the bar: margin ${bar.margin}px, gap ${bar.gap.toFixed(1)}px`);
};

/** Every visible control in the display: size and the gap to its nearest neighbour. */
const measureTargets = () => {
  const root = document.querySelector('.td-root');
  // The part of a control its scrolling ancestors do not clip (a page scrolled under the
  // quick bar, a button scrolled out of the bar): only that part is there to touch.
  const visible = (el) => {
    const r = el.getBoundingClientRect();
    let [x1, y1, x2, y2] = [r.left, r.top, r.right, r.bottom];
    for (let a = el.parentElement; a && a !== document.documentElement; a = a.parentElement) {
      const cs = getComputedStyle(a);
      const p = a.getBoundingClientRect();
      if (cs.overflowX !== 'visible') [x1, x2] = [Math.max(x1, p.left), Math.min(x2, p.right)];
      if (cs.overflowY !== 'visible') [y1, y2] = [Math.max(y1, p.top), Math.min(y2, p.bottom)];
    }
    return { left: x1, top: y1, right: x2, bottom: y2, width: x2 - x1, height: y2 - y1 };
  };
  const shown = (el) => {
    if (el.closest('[inert]')) return false;
    const r = el.getBoundingClientRect();
    if (r.width === 0 || r.height === 0) return false;
    const v = visible(el);
    if (v.width <= 0 || v.height <= 0) return false;
    const cs = getComputedStyle(el);
    return cs.visibility !== 'hidden' && cs.display !== 'none' && r.bottom > 0 && r.right > 0 && r.top < innerHeight && r.left < innerWidth;
  };
  const els = [...root.querySelectorAll('button, [role="tab"], [role="button"], a[href], summary, select, input:not([type="hidden"])')].filter(shown);
  // Size from the whole control (a clipped one is still that big), gaps from the parts in view.
  const rects = els.map((el) => ({ el, r: visible(el), full: el.getBoundingClientRect() }));
  const name = (el) => (el.getAttribute('aria-label') || el.textContent || el.tagName).trim().replace(/\s+/g, ' ').slice(0, 40);
  const small = rects.filter(({ full: r }) => r.width < 43.5 || r.height < 43.5).map(({ el, full: r }) => `${name(el)} ${Math.round(r.width)}x${Math.round(r.height)}`);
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

/**
 * The lowest contrast of the second line ([data-sub]: the inert reason, "Asks first", the answer)
 * on the buttons under `sel`, composited through every ancestor's background and opacity (any
 * CSS colour, through a canvas), and its smallest font size.
 */
const subContrast = (arg) => {
  // `sel`, or `[sel, what]`: the text under `sel` matching `what` (default the second line).
  const [sel, what] = Array.isArray(arg) ? arg : [arg, '[data-sub]'];
  const cv = document.createElement('canvas');
  cv.width = cv.height = 1;
  const cx = cv.getContext('2d', { willReadFrequently: true });
  const rgba = (c) => {
    cx.clearRect(0, 0, 1, 1);
    // save/restore: a colour the canvas refuses leaves the default (black), never the last one.
    cx.save();
    cx.fillStyle = c;
    cx.fillRect(0, 0, 1, 1);
    cx.restore();
    const d = cx.getImageData(0, 0, 1, 1).data;
    return [d[0], d[1], d[2], d[3] / 255];
  };
  const over = (top, a, under) => top.slice(0, 3).map((v, i) => v * a + under[i] * (1 - a));
  const lum = (c) => {
    const f = (v) => ((v /= 255) <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
    return 0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2]);
  };
  let min = Infinity;
  let where = '';
  let minPx = Infinity;
  for (const el of document.querySelectorAll(what.split(',').map((w) => `${sel} ${w.trim()}`).join(', '))) {
    const r = el.getBoundingClientRect();
    if (!r.width || !r.height || r.bottom <= 0 || r.top >= innerHeight) continue;
    const chain = [];
    for (let a = el; a; a = a.parentElement) chain.push(a);
    // Backgrounds from the page down to the text, each times the opacity above it.
    let bg = [255, 255, 255];
    const op = (from) => chain.slice(from).reduce((m, a) => m * parseFloat(getComputedStyle(a).opacity || '1'), 1);
    for (let i = chain.length - 1; i >= 0; i--) {
      const c = rgba(getComputedStyle(chain[i]).backgroundColor);
      if (c[3] > 0) bg = over(c, c[3] * op(i), bg);
    }
    const t = rgba(getComputedStyle(el).color);
    const fg = over(t, t[3] * op(0), bg);
    const [l1, l2] = [lum(fg), lum(bg)].sort((a, b) => b - a);
    const ratio = (l1 + 0.05) / (l2 + 0.05);
    if (ratio < min) {
      min = ratio;
      where = el.textContent.trim();
    }
    minPx = Math.min(minPx, parseFloat(getComputedStyle(el).fontSize));
  }
  return { min, where, minPx };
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
        await checkBar(page, tag);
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
        await noteCalls(page);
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
          await page.locator('#td-mode').click();
          await page.locator('#td-mode-fullscreen').click();
          if ((await page.locator('#td-modes').isVisible())) fail(tag, 'the mode menu stays open after a pick');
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
        await checkBar(page, tag);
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
        await noteCalls(page);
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
    // Cockpit, Missions, Session and Actions (on by default): only the shown one (Missions) is in the Tab order.
    if (JSON.stringify(panelTab) !== JSON.stringify([-1, 0, -1, -1])) fail('behaviour', `the shown page is not in the Tab order: ${panelTab}`);
    await page.locator('#td-tab-session').focus();
    await page.keyboard.press('Home');
    await page.waitForTimeout(1500);
    if ((await selected()) !== 'td-tab-cockpit') fail('behaviour', 'Home on the tabs did not select the first page');
    await page.keyboard.press('ArrowRight');
    await page.waitForTimeout(1500);
    if ((await selected()) !== 'td-tab-missions') fail('behaviour', 'ArrowRight did not select the next page');
    const inert = await page.evaluate(() => [...document.querySelectorAll('[role="tabpanel"]')].map((p) => p.hasAttribute('inert')));
    if (JSON.stringify(inert) !== JSON.stringify([true, false, true, true])) fail('behaviour', `inactive pages are not inert: ${inert}`);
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
    // The mode button opens the three modes; they take Left and Right (a radio group); Escape closes.
    await page.locator('#td-mode').click();
    if ((await page.locator('#td-mode').getAttribute('aria-expanded')) !== 'true') fail('behaviour', 'the mode button did not open its menu');
    await page.locator('#td-mode-borderless').focus();
    await page.keyboard.press('ArrowLeft');
    await page.waitForTimeout(300);
    if ((await mode()) !== 'td-mode-windowed') fail('behaviour', `ArrowLeft on the modes picked ${await mode()}`);
    await page.keyboard.press('ArrowRight');
    await page.waitForTimeout(300);
    if ((await mode()) !== 'td-mode-borderless') fail('behaviour', `ArrowRight on the modes picked ${await mode()}`);
    await page.keyboard.press('Escape');
    await page.waitForTimeout(200);
    if ((await page.locator('#td-mode').getAttribute('aria-expanded')) !== 'false' || (await mode()) !== 'td-mode-borderless') fail('behaviour', 'Escape did not just close the mode menu');
    await page.screenshot({ path: `${OUT}/behaviour-missions.png` });
    await noteCalls(page);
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
      await noteCalls(page);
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
    await noteCalls(page);
    await ctx.close();
  }

  // The Actions page (owner ask 2026-12-21): every size, dark and light, ready and off.
  for (const size of SIZES) {
    const zoom = zoomFor(size.w, size.h);
    const viewport = { width: Math.round(size.w / zoom), height: Math.round(size.h / zoom) };
    for (const theme of ['dark', 'light']) {
      for (const st of [
        { id: 'ready', q: '&telemetry=triggers' },
        { id: 'off', q: '&telemetry=on' },
      ]) {
        const tag = `${size.id}-actions-${st.id}-${theme}`;
        if (!wanted(tag)) continue;
        const ctx = await browser.newContext({ viewport, deviceScaleFactor: zoom, hasTouch: true, colorScheme: theme, reducedMotion: 'reduce' });
        const page = await ctx.newPage();
        const errors = [];
        page.on('pageerror', (e) => errors.push(String(e)));
        await page.addInitScript(() => {
          localStorage.setItem('starorg.telemetry.display.frame', 'borderless');
          localStorage.setItem('starorg.telemetry.display.actionsPage', '1');
          localStorage.setItem('starorg.telemetry.display.page', 'actions');
        });
        await page.goto(`${BASE}?window=display&backend=mock&state=ready&theme=${theme}${st.q}`);
        await page.locator('.td-root').waitFor();
        await page.waitForTimeout(2200);
        await page.screenshot({ path: `${OUT}/${tag}.png` });
        if (errors.length) fail(tag, `page errors: ${errors.join(' | ')}`);
        const tab = await page.evaluate(() => document.querySelector('[role="tab"][aria-selected="true"]')?.id ?? '');
        if (tab !== 'td-tab-actions') fail(tag, `the selected tab is ${tab}, not Actions`);
        const over = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
        if (over > 1) fail(tag, `horizontal document overflow ${over}px`);
        const t = await page.evaluate(measureTargets);
        if (t.small.length) fail(tag, `controls under 44x44: ${t.small.join('; ')}`);
        if (t.close.length) fail(tag, `controls closer than 8px: ${t.close.slice(0, 6).join('; ')}`);
        if (size.edge) {
          const txt = await page.evaluate(smallestText);
          if (txt.min * txt.dpr < 15.95) fail(tag, `text ${txt.min}px x DPR ${txt.dpr} = ${(txt.min * txt.dpr).toFixed(1)} device px ("${txt.where}")`);
        }
        const seen = await page.evaluate(() => {
          const pad = document.querySelector('#td-panel-actions [data-actions-pad="local"]');
          const toggle = document.querySelector('.td-bar [data-telemetry-toggle]');
          return {
            pad: !!pad,
            buttons: pad ? pad.querySelectorAll('section section button').length : 0,
            reason: pad?.querySelector('[role="status"]')?.textContent?.trim() ?? '',
            toggle: toggle ? `${toggle.getAttribute('data-telemetry-toggle')}:${toggle.getAttribute('aria-label')}` : 'none',
          };
        });
        if (!seen.pad) fail(tag, 'no local Actions page');
        if (st.id === 'ready' && seen.buttons === 0) fail(tag, `no action buttons (${seen.reason})`);
        if (st.id === 'off' && (seen.buttons !== 0 || !/Allow game actions/.test(seen.reason))) fail(tag, `off: ${seen.buttons} buttons, reason "${seen.reason}"`);
        if (seen.toggle !== 'stop:Stop telemetry') fail(tag, `the bar's telemetry button: ${seen.toggle}`);
        // The Actions page holds every button of the bar: the bar is hidden there.
        if (await page.locator('[role="toolbar"][data-quickbar="display"]').count()) fail(tag, 'the quick bar shows on the Actions page');
        if (st.id === 'ready') {
          // No "?" and no guessed state anywhere: an unverified group's button (its title says the
          // game does not report it) shows no state word, no lit edge and no "(on now)"; a
          // segmented row says which is on with aria-pressed only where the state is verified.
          const marks = await page.evaluate(() => {
            const visible = (el) => {
              const c = el.cloneNode(true);
              c.querySelectorAll('.sr-only').forEach((x) => x.remove());
              return c.textContent.replace(/\s+/g, ' ').trim();
            };
            const UNREP = /does not report/;
            const btns = [...document.querySelectorAll('[data-action-btn], [data-cockpit-btn]')];
            const unv = btns.filter((b) => UNREP.test(b.getAttribute('title') ?? '') || !!b.querySelector('.sr-only')?.textContent?.match(UNREP));
            const groups = [...document.querySelectorAll('#td-panel-actions .ap-group')].map((g) => {
              const t = [...g.querySelectorAll('[data-action-btn]')].map(visible);
              return { name: g.getAttribute('aria-label'), dup: t.filter((x, i) => t.indexOf(x) !== i) };
            });
            return {
              marked: btns.filter((b) => /\?/.test(visible(b))).map(visible),
              captions: [...document.querySelectorAll('.ab-row > span')].filter((s) => /\?/.test(visible(s))).length,
              unverified: unv.filter((b) => b.matches('[data-action-btn]')).length,
              claims: unv
                .filter((b) => b.matches('[data-action-btn]'))
                .filter((b) => /\(on now\)/.test(b.textContent) || parseFloat(getComputedStyle(b).borderTopWidth) > 1.5 && !b.className.includes('destructive') && !b.className.includes('border-primary') || b.hasAttribute('aria-pressed'))
                .map((b) => b.dataset.action),
              rows: [...document.querySelectorAll('#td-panel-actions .ab-row')].map((r) => [...r.querySelectorAll('[data-action-btn]')].map((b) => ({ p: b.getAttribute('aria-pressed'), unv: UNREP.test(b.getAttribute('title') ?? '') }))),
              onNow: document.querySelectorAll('#td-panel-actions .ab-row .sr-only').length,
              dups: groups.filter((g) => g.dup.length).map((g) => `${g.name}: ${g.dup.join(', ')}`),
            };
          });
          if (marks.marked.length || marks.captions) fail(tag, `"?" on screen: ${marks.marked.slice(0, 4).join('; ')}`);
          if (!marks.unverified) fail(tag, 'no unverified button found: the "?" and claim checks saw nothing (the mock lists some)');
          if (marks.claims.length) fail(tag, `unverified buttons claim a state (lit edge, "(on now)" or aria-pressed): ${marks.claims.slice(0, 6).join(', ')}`);
          if (marks.dups.length) fail(tag, `buttons of one group read the same: ${marks.dups.slice(0, 4).join('; ')}`);
          if (!marks.rows.length) fail(tag, 'no segmented row');
          for (const r of marks.rows) for (const b of r) if (b.unv ? b.p !== null : b.p !== 'true' && b.p !== 'false') fail(tag, `a row button's aria-pressed is ${b.p} (${b.unv ? 'unverified' : 'verified'})`);
          if (marks.onNow) fail(tag, 'a row says "(on now)" as well as aria-pressed');
          // One grid: every cell of the page the same height, the segments of a set row on the
          // page's columns (each as wide as one cell).
          const grid = await page.evaluate(() => {
            const pad = document.querySelector('#td-panel-actions .ap-pad');
            const hs = new Set();
            const off = [];
            for (const cells of pad.querySelectorAll('.ap-cells')) {
              const kids = [...cells.children].filter((c) => c.getBoundingClientRect().height > 0);
              for (const k of kids) hs.add(Math.round(k.getBoundingClientRect().height * 2) / 2);
              const one = kids.find((k) => !k.classList.contains('ab-row') && !k.className.includes('col-span'));
              const cw = one ? one.getBoundingClientRect().width : null;
              for (const r of kids.filter((k) => k.classList.contains('ab-row'))) {
                const segs = [...r.querySelectorAll('[data-action-btn]')];
                const span = Math.round((r.getBoundingClientRect().width + 8) / ((cw ?? 160) + 8));
                if (segs.length === span && cw) for (const b of segs) if (Math.abs(b.getBoundingClientRect().width - cw) > 0.75) off.push(`${b.dataset.action} ${b.getBoundingClientRect().width.toFixed(1)} vs ${cw.toFixed(1)}`);
              }
            }
            return { heights: [...hs], off };
          });
          if (grid.heights.length > 1) fail(tag, `Actions buttons of ${grid.heights.length} heights: ${grid.heights.join(', ')}`);
          if (grid.off.length) fail(tag, `set-row segments off the columns: ${grid.off.slice(0, 4).join('; ')}`);
        }
        // A dangerous action asks first, every time (the Live Actions tab's dialog).
        if (st.id === 'ready' && size.id === '2560x720') {
          const red = page.locator('#td-panel-actions button.text-destructive').first();
          if ((await red.count()) === 0) fail(tag, 'no dangerous action shown in red');
          else {
            await red.tap();
            const dlg = page.getByRole('dialog');
            await dlg.waitFor({ timeout: 3000 }).catch(() => fail(tag, 'a dangerous action pressed without the dialog'));
            await page.waitForTimeout(400);
            await page.screenshot({ path: `${OUT}/${tag}-confirm.png` });
            await page.keyboard.press('Escape');
          }
          // A press by keyboard keeps focus on its button (a keyboard or switch user goes on
          // from there), and shows Sent on it.
          const plain = page.locator('#td-panel-actions section section button:not(.text-destructive)').first();
          await plain.focus();
          await page.keyboard.press('Enter');
          await page.waitForTimeout(700);
          const kept = await plain.evaluate((b) => document.activeElement === b);
          if (!kept) fail(tag, 'a press dropped keyboard focus');
          // The bar's quick buttons: Stop, then Start again (both windows' stream).
          const tg = page.locator('.td-bar [data-telemetry-toggle]');
          await tg.tap();
          await page.waitForTimeout(800);
          const after = await tg.getAttribute('data-telemetry-toggle');
          if (after !== 'start') fail(tag, `after Stop the bar offers ${after}`);
          await tg.tap();
          await page.waitForTimeout(1500);
        }
        await noteCalls(page);
        await ctx.close();
      }
    }
  }

  // The quick bar (docs/plans/specs/telemetry-interactive-cockpit.md, stage 1) under the Cockpit
  // page at every size: with control states (`&telemetry=triggers`) and with game actions off.
  const barInfo = () => {
    const tb = document.querySelector('[role="toolbar"][data-quickbar="display"]');
    if (!tb) return null;
    const btns = [...tb.querySelectorAll('[data-action-btn]')];
    const r = tb.getBoundingClientRect();
    return {
      buttons: btns.length,
      stateful: btns.filter((b) => b.textContent.includes('·')).length,
      rows: new Set(btns.map((b) => Math.round(b.getBoundingClientRect().top))).size,
      reason: tb.querySelector('[role="status"]')?.textContent?.trim() ?? '',
      inView: r.top >= 0 && r.bottom <= innerHeight + 1 && r.height > 0,
      tabbable: [...tb.querySelectorAll('button')].filter((b) => b.tabIndex === 0).length,
      height: r.height,
    };
  };
  for (const size of SIZES) {
    const zoom = zoomFor(size.w, size.h);
    const viewport = { width: Math.round(size.w / zoom), height: Math.round(size.h / zoom) };
    const upright = size.h > size.w;
    for (const theme of ['dark', 'light']) {
      for (const st of [
        { id: 'ready', q: '&telemetry=triggers' },
        { id: 'off', q: '&telemetry=on' },
      ]) {
        const tag = `${size.id}-quickbar-${st.id}-${theme}`;
        if (!wanted(tag)) continue;
        if (theme === 'light' && st.id === 'off' && !size.edge) continue;
        const ctx = await browser.newContext({ viewport, deviceScaleFactor: zoom, hasTouch: true, colorScheme: theme, reducedMotion: 'reduce' });
        const page = await ctx.newPage();
        const errors = [];
        page.on('pageerror', (e) => errors.push(String(e)));
        await page.addInitScript(() => {
          localStorage.setItem('starorg.telemetry.display.frame', 'borderless');
          localStorage.setItem('starorg.telemetry.display.page', 'cockpit');
          localStorage.removeItem('starorg.cockpit.doc');
        });
        await page.goto(`${BASE}?window=display&backend=mock&state=ready&theme=${theme}${st.q}`);
        await page.locator('.td-root [role="toolbar"]').waitFor();
        await page.waitForTimeout(2400);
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
        const b = await page.evaluate(barInfo);
        if (!b) fail(tag, 'no quick bar');
        else {
          if (!b.inView) fail(tag, 'the quick bar is not fully in the window');
          if (b.rows > (upright ? 2 : 1)) fail(tag, `the quick bar wraps to ${b.rows} rows`);
          // Ready: one button in the Tab order (roving tabindex). Not ready on the touch panel: one
          // slim line with the reason, no button at all (the pages get the room).
          if (b.tabbable !== (st.id === 'off' ? 0 : 1)) fail(tag, `the toolbar has ${b.tabbable} buttons in the Tab order, not ${st.id === 'off' ? 0 : 1}`);
          if (st.id === 'off' && b.height > 34) fail(tag, `not ready, the quick bar is ${b.height.toFixed(1)}px high, not one slim line`);
          if (st.id === 'ready' && (b.buttons === 0 || b.stateful === 0)) fail(tag, `ready: ${b.buttons} buttons, ${b.stateful} with a state`);
          if (st.id === 'off' && (b.buttons !== 0 || !/Game actions off/.test(b.reason))) fail(tag, `off: ${b.buttons} buttons, reason "${b.reason}"`);
        }
        await noteCalls(page);
        await ctx.close();
      }
    }
  }

  // A press from the quick bar (2560x720): pending at once (the mock holds the answer 2.5 s), the
  // predicted state once both labels were seen, a rollback ("No change") for a verified group
  // whose state does not move, the editor sheet; keys move along the toolbar and press nothing.
  for (const theme of ['dark', 'light']) {
    const tag = `2560x720-quickbar-press-${theme}`;
    if (!wanted(tag)) continue;
    const ctx = await browser.newContext({ viewport: { width: 1707, height: 480 }, deviceScaleFactor: 1.5, hasTouch: true, colorScheme: theme, reducedMotion: 'reduce' });
    const page = await ctx.newPage();
    const errors = [];
    page.on('pageerror', (e) => errors.push(String(e)));
    await page.addInitScript(() => {
      localStorage.setItem('starorg.telemetry.display.frame', 'borderless');
      localStorage.setItem('starorg.telemetry.display.page', 'cockpit');
      localStorage.removeItem('starorg.cockpit.doc');
    });
    await page.goto(`${BASE}?window=display&backend=mock&state=ready&theme=${theme}&telemetry=triggers&slow=telemetry_trigger:2500`);
    const bar = page.locator('[role="toolbar"][data-quickbar="display"]');
    await bar.locator('[data-action-btn]').first().waitFor();
    await page.waitForTimeout(2000);
    const btn = (name) => bar.locator('[data-action-btn]', { hasText: name }).first();
    const text = async (name) => ((await btn(name).textContent()) ?? '').replace(/\s+/g, ' ').trim();
    // Keys move focus, never press: nothing pending after Right, End, Home.
    await bar.locator('[data-action-btn]').first().focus();
    for (const k of ['ArrowRight', 'End', 'Home']) await page.keyboard.press(k);
    if (await bar.locator('[aria-busy="true"]').count()) fail(tag, 'a key on the toolbar pressed an action');
    // First press of Lights: pending, no prediction yet (OFF never seen).
    await btn('Lights').tap();
    await page.waitForTimeout(300);
    await page.screenshot({ path: `${OUT}/${tag}-pending.png` });
    if ((await btn('Lights').getAttribute('aria-busy')) !== 'true') fail(tag, 'a pressed button is not pending at once');
    if (!/Lights · ON/.test(await text('Lights'))) fail(tag, `pending without a seen label: ${await text('Lights')}`);
    await page.waitForTimeout(3600);
    if (!/Lights · OFF/.test(await text('Lights'))) fail(tag, `after the press the state reads ${await text('Lights')}`);
    // Second press: both labels seen, the prediction shows while pending.
    await btn('Lights').tap();
    await page.waitForTimeout(300);
    await page.screenshot({ path: `${OUT}/${tag}-predicted.png` });
    if (!/Lights · ON/.test(await text('Lights'))) fail(tag, `no prediction: ${await text('Lights')}`);
    if ((await btn('Lights').locator('.italic').count()) === 0) fail(tag, 'the prediction is not marked');
    await page.waitForTimeout(3600);
    // A verified group whose state does not move (the mock leaves weapons on): the second line
    // goes "Sending…" (answer held 2.5 s), SENT, "Waiting…", then "No change" with the real
    // state, never "Sending…" again after SENT. Polled, not slept.
    await btn('Weapons').tap();
    const seq = [];
    const t0 = Date.now();
    while (Date.now() - t0 < 9000) {
      const w = (await btn('Weapons').locator('[data-sub]').allTextContents()).join('').trim();
      if (w && seq[seq.length - 1] !== w) seq.push(w);
      if (w === 'No change') break;
      await page.waitForTimeout(50);
    }
    console.log(`${tag}: Weapons ${seq.join(' > ')}`);
    await page.screenshot({ path: `${OUT}/${tag}-rollback.png` });
    const want = ['Sending…', 'SENT', 'Waiting…', 'No change'];
    if (seq.join('|') !== want.join('|')) fail(tag, `the second line went ${seq.join(' > ')}, not ${want.join(' > ')}`);
    if (!/Weapons · ON/.test(await text('Weapons'))) fail(tag, `the real state is not back: ${await text('Weapons')}`);
    // The editor sheet.
    await bar.getByRole('button', { name: /Edit bar/ }).tap();
    const dlg = page.getByRole('dialog');
    await dlg.waitFor({ timeout: 3000 }).catch(() => fail(tag, 'Edit bar opened nothing'));
    await page.waitForTimeout(500);
    await page.screenshot({ path: `${OUT}/${tag}-editor.png` });
    if ((await dlg.getByRole('button', { name: /^Move .* up$/ }).count()) === 0) fail(tag, 'the editor has no Move up buttons');
    // Row buttons are named as the row shows them ("Move Mode: NAV down").
    if (!(await dlg.getByRole('button', { name: 'Move Mode: NAV down' }).count())) fail(tag, 'a row button is not named after its row');
    // By keyboard: Move down keeps focus on the moved row (its Move down), the status says where.
    const focusAt = () => page.evaluate(() => {
      const a = document.activeElement;
      return { row: a?.closest('[data-row]')?.getAttribute('data-row') ?? a?.tagName ?? '', op: a?.getAttribute('data-op') ?? '', status: document.querySelector('[data-editor-status]')?.textContent?.trim() ?? '' };
    });
    const firstRow = await dlg.locator('[data-row]').first().getAttribute('data-row');
    await dlg.locator(`[data-row="${firstRow}"] [data-op="down"]`).focus();
    for (let i = 0; i < 3; i++) {
      await page.keyboard.press('Enter');
      await page.waitForTimeout(150);
      const f = await focusAt();
      if (f.row !== firstRow || f.op !== 'down') fail(tag, `after Move down ${i + 1} focus is on ${f.row}/${f.op}, not ${firstRow}/down`);
      if (!new RegExp(`moved to ${i + 2} of`).test(f.status)) fail(tag, `no status for the move: "${f.status}"`);
    }
    // Remove: focus goes to the next row's Remove.
    const order0 = await dlg.locator('[data-row]').evaluateAll((els) => els.map((e) => e.getAttribute('data-row')));
    const i0 = order0.indexOf(firstRow);
    await dlg.locator(`[data-row="${firstRow}"] [data-op="remove"]`).focus();
    const before = await bar.locator('[data-action-btn]').count();
    await page.keyboard.press('Enter');
    await page.waitForTimeout(250);
    const fr = await focusAt();
    if (fr.row !== order0[i0 + 1] || fr.op !== 'remove') fail(tag, `after Remove focus is on ${fr.row}/${fr.op}, not ${order0[i0 + 1]}/remove`);
    if (!/removed/.test(fr.status)) fail(tag, `no status for the remove: "${fr.status}"`);
    const saved = await page.evaluate(() => localStorage.getItem('starorg.cockpit.doc') ?? '');
    if (!/"bars"/.test(saved)) fail(tag, 'the edit was not saved to starorg.cockpit.doc');
    // Reset to built-in has an Undo that brings the edited list back.
    const edited = await dlg.locator('[data-row]').count();
    await dlg.getByRole('button', { name: 'Reset to built-in' }).click();
    await page.waitForTimeout(200);
    if ((await dlg.locator('[data-row]').count()) === edited) fail(tag, 'Reset did not reset');
    await dlg.locator('[data-undo]').click();
    await page.waitForTimeout(200);
    if ((await dlg.locator('[data-row]').count()) !== edited) fail(tag, 'Undo did not bring the list back');
    await page.screenshot({ path: `${OUT}/${tag}-editor-after.png` });
    await page.keyboard.press('Escape');
    await page.waitForTimeout(400);
    const after = await bar.locator('[data-action-btn]').count();
    if (after >= before) fail(tag, `the bar did not follow the edit (${before} -> ${after})`);
    // A lone set action names its target: SCM alone (NAV removed above when it was first).
    if (!(await bar.locator('[data-action-btn]', { hasText: 'Set SCM' }).count())) fail(tag, 'SCM alone on the bar does not say "Set SCM"');
    if (errors.length) fail(tag, `page errors: ${errors.join(' | ')}`);
    await noteCalls(page);
    await ctx.close();
  }

  // The set never changes under a finger (by name only, about 40 s): the mock's walk goes from on
  // foot into a ship at 15 s; a touch on the bar every 3 s from 9 s to 27 s keeps "On foot", and
  // it changes about 10 s after the last touch.
  if (filter && 'quickbar-walk'.includes(filter)) {
    const tag = 'quickbar-walk';
    const ctx = await browser.newContext({ viewport: { width: 1707, height: 480 }, deviceScaleFactor: 1.5, hasTouch: true, colorScheme: 'dark', reducedMotion: 'reduce' });
    const page = await ctx.newPage();
    await page.addInitScript(() => {
      localStorage.setItem('starorg.telemetry.display.frame', 'borderless');
      localStorage.setItem('starorg.telemetry.display.page', 'cockpit');
      localStorage.removeItem('starorg.cockpit.doc');
    });
    const start = Date.now();
    await page.goto(`${BASE}?window=display&backend=mock&state=ready&telemetry=triggers&context=walk`);
    const bar = page.locator('[role="toolbar"][data-quickbar="display"]');
    await bar.locator('[data-action-btn]').first().waitFor();
    const at = async (sec) => {
      const left = start + sec * 1000 - Date.now();
      if (left > 0) await page.waitForTimeout(left);
    };
    const setWord = () => bar.evaluate((tb) => [...tb.querySelectorAll('span')].find((x) => x.textContent.trim().startsWith('Set:'))?.textContent.trim() ?? '');
    await at(8);
    const first = await setWord();
    console.log(`${tag} 8s: ${first}`);
    if (first !== 'Set: On foot') fail(tag, `on foot the bar shows ${first}`);
    let last = 0;
    for (let sec = 9; sec <= 27; sec += 3) {
      await at(sec);
      await bar.locator('span', { hasText: 'Set:' }).tap();
      last = (Date.now() - start) / 1000;
      const w = await setWord();
      if (w !== 'Set: On foot') fail(tag, `at ${sec}s, touched ${Math.round(sec - 3)}s ago and again now, the set changed to ${w}`);
    }
    await at(last + 8);
    const held = await setWord();
    console.log(`${tag} ${Math.round(last + 8)}s: ${held}`);
    if (held !== 'Set: On foot') fail(tag, `8 s after the last touch the set already changed to ${held}`);
    await at(last + 11.5);
    const moved = await setWord();
    console.log(`${tag} ${Math.round(last + 11.5)}s: ${moved}`);
    if (moved !== 'Set: Flight') fail(tag, `11.5 s after the last touch the set is ${moved}, not Flight`);
    await page.screenshot({ path: `${OUT}/${tag}.png` });
    await ctx.close();
  }

  // The Actions page and the quick bar under a ship-maker theme (maker-frame): both still read.
  for (const maker of ['drake', 'aegis']) {
    for (const theme of ['dark', 'light']) {
      for (const pg of ['actions', 'cockpit']) {
        const tag = `2560x720-maker-${maker}-${pg}-${theme}`;
        if (!wanted(tag)) continue;
        const ctx = await browser.newContext({ viewport: { width: 1707, height: 480 }, deviceScaleFactor: 1.5, hasTouch: true, colorScheme: theme, reducedMotion: 'reduce' });
        const page = await ctx.newPage();
        const errors = [];
        page.on('pageerror', (e) => errors.push(String(e)));
        await page.addInitScript((p) => {
          localStorage.setItem('starorg.telemetry.display.frame', 'borderless');
          localStorage.setItem('starorg.telemetry.display.actionsPage', '1');
          localStorage.setItem('starorg.telemetry.display.page', p);
          localStorage.removeItem('starorg.cockpit.doc');
        }, pg);
        await page.goto(`${BASE}?window=display&backend=mock&state=ready&theme=${theme}&telemetry=triggers&maker=${maker}`);
        await page.locator('.td-root [data-action-btn]').first().waitFor({ timeout: 8000 }).catch(() => fail(tag, 'no action button'));
        await page.waitForTimeout(1600);
        await page.screenshot({ path: `${OUT}/${tag}.png` });
        if (errors.length) fail(tag, `page errors: ${errors.join(' | ')}`);
        const mk = await page.evaluate(() => document.documentElement.getAttribute('data-maker'));
        if (mk !== maker) fail(tag, `data-maker is ${mk}`);
        const over = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
        if (over > 1) fail(tag, `horizontal document overflow ${over}px`);
        const t = await page.evaluate(measureTargets);
        if (t.small.length) fail(tag, `controls under 44x44: ${t.small.join('; ')}`);
        const sc = await page.evaluate(subContrast, '.td-root');
        if (sc.min < 4.5) fail(tag, `a button's second line at ${sc.min.toFixed(2)}:1 ("${sc.where}")`);
        await noteCalls(page);
        await ctx.close();
      }
    }
  }

  // "Actions page" turned off (Cockpit > Display window): three tabs, a saved Actions page opens
  // on the Cockpit.
  if (wanted('actions-switched-off')) {
    const ctx = await browser.newContext({ viewport: { width: 1280, height: 400 }, colorScheme: 'dark', reducedMotion: 'reduce' });
    const page = await ctx.newPage();
    await page.addInitScript(() => {
      localStorage.setItem('starorg.telemetry.display.frame', 'borderless');
      localStorage.setItem('starorg.telemetry.display.actionsPage', '0');
      localStorage.setItem('starorg.telemetry.display.page', 'actions');
    });
    await page.goto(`${BASE}?window=display&backend=mock&state=ready&theme=dark&telemetry=triggers`);
    await page.locator('.td-root').waitFor();
    await page.waitForTimeout(1500);
    const tabs = await page.evaluate(() => [...document.querySelectorAll('[role="tab"]')].map((t) => t.id));
    if (tabs.length !== 3 || tabs.includes('td-tab-actions')) fail('actions-switched-off', `tabs: ${tabs.join(', ')}`);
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

  // The main window's quick bar, sticky under the Live telemetry tabs, and its Actions tab (one
  // list, poller and press book), at a wide and the narrowest window, with and without game actions.
  if (wanted('main')) {
    for (const vp of [
      { id: '1280x800', width: 1280, height: 800 },
      { id: '520x480', width: 520, height: 480 },
    ]) {
      for (const theme of ['dark', 'light']) {
        for (const st of [
          { id: 'ready', q: '&telemetry=triggers' },
          { id: 'off', q: '&telemetry=missions' },
        ]) {
          for (const tab of ['now', 'actions']) {
            const tag = `main-${vp.id}-quickbar-${st.id}-${tab}-${theme}`;
            if (theme === 'light' && (st.id === 'off' || vp.id !== '1280x800')) continue;
            const ctx = await browser.newContext({ viewport: { width: vp.width, height: vp.height }, colorScheme: theme, reducedMotion: 'reduce' });
            const page = await ctx.newPage();
            const errors = [];
            page.on('pageerror', (e) => errors.push(String(e)));
            await page.addInitScript((t) => {
              localStorage.setItem('starorg.telemetry.tab', t);
              localStorage.removeItem('starorg.cockpit.doc');
            }, tab);
            await page.goto(`${BASE}?backend=mock&state=ready&screen=telemetry&theme=${theme}${st.q}`);
            const bar = page.locator('[role="toolbar"][data-quickbar="main"]');
            await bar.waitFor({ timeout: 8000 }).catch(() => fail(tag, 'no quick bar on the Live telemetry page'));
            await page.waitForTimeout(2200);
            await page.screenshot({ path: `${OUT}/${tag}.png` });
            if (errors.length) fail(tag, `page errors: ${errors.join(' | ')}`);
            const over = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
            if (over > 1) fail(tag, `horizontal document overflow ${over}px`);
            const b = await bar.evaluate((tb) => {
              const btns = [...tb.querySelectorAll('[data-action-btn]')];
              return {
                n: btns.length,
                rows: new Set(btns.map((x) => Math.round(x.getBoundingClientRect().top))).size,
                reason: tb.querySelector('[role="status"]')?.textContent?.trim() ?? '',
                tabbable: [...tb.querySelectorAll('button')].filter((x) => x.tabIndex === 0).length,
                sticky: getComputedStyle(tb.parentElement).position,
                clipped: (() => {
                  const r = tb.querySelector('[role="status"][title]');
                  return !!r && r.scrollHeight > r.clientHeight + 1;
                })(),
              };
            }).catch(() => null);
            if (b) {
              if (b.rows > 1) fail(tag, `the quick bar wraps to ${b.rows} rows`);
              if (b.tabbable !== 1) fail(tag, `${b.tabbable} toolbar buttons in the Tab order`);
              if (b.sticky !== 'sticky') fail(tag, `the quick bar is not in the sticky header (${b.sticky})`);
              if (st.id === 'ready' && !b.n) fail(tag, 'no quick bar buttons');
              if (st.id === 'off' && (b.n || !/^Game actions are off .*"Metrics \+ actions" under Settings > Add-ons > Live telemetry\.$/.test(b.reason))) fail(tag, `off: ${b.n} buttons, "${b.reason}"`);
              if (b.clipped) fail(tag, `the bar's reason is cut off: "${b.reason}"`);
            }
            if (tab === 'actions') {
              const panel = page.locator('[aria-labelledby="tele-actions"]');
              const n = await panel.locator('[data-action-btn]').count();
              if (!n && st.id === 'ready') fail(tag, 'the Actions tab shows no buttons');
              // Read only while game actions are off: the list shows, every button inert with the reason.
              if (st.id === 'off' && n) {
                const live = await panel.locator('[data-action-btn]:not([aria-disabled="true"])').count();
                if (live) fail(tag, `${live} Actions tab buttons pressable with game actions off`);
                // The reason once, in the card, not a small line on every button.
                const each = await panel.locator('[data-action-btn] [data-sub]', { hasText: 'Game actions off' }).count();
                if (each) fail(tag, `"Game actions off" repeated on ${each} buttons`);
                if (!/Pressing is off/.test((await panel.textContent()) ?? '')) fail(tag, 'the card does not say pressing is off');
              }
              const sc = await page.evaluate(subContrast, '[aria-labelledby="tele-actions"]');
              if (sc.min < 4.5) fail(tag, `a button's second line at ${sc.min.toFixed(2)}:1 ("${sc.where}")`);
              if (sc.minPx < 12) fail(tag, `a button's second line at ${sc.minPx}px`);
              if (st.id === 'ready' && vp.id === '1280x800' && theme === 'dark') {
                // A dangerous action asks first, also here; the dialog is the window's one.
                await panel.locator('[data-action-btn]', { hasText: 'Self destruct' }).first().click();
                await page.getByRole('dialog').waitFor({ timeout: 3000 }).catch(() => fail(tag, 'a dangerous action pressed without the dialog'));
                await page.waitForTimeout(300);
                await page.screenshot({ path: `${OUT}/${tag}-confirm.png` });
                await page.keyboard.press('Escape');
              }
            }
            await ctx.close();
          }
        }
      }
    }
  }

  // Cockpit buttons (docs/plans/specs/telemetry-interactive-cockpit.md, stage 1.5) on the strip at
  // 2560x720, dark and light: ready (idle), a hold in progress (the ring), armed (a dangerous lamp
  // held 1 s), the Shields gauge held for off (readable, its value still showing), sending (the
  // mock holds the answer), failed (a second tap inside the 1 s debounce: "TOO SOON"; Peak G's
  // reset never claims "No change"), disabled with the window's reason said once (game actions
  // off), and the setting off (today's chips, no button). `presses` (dark): a press slid off, an
  // Escape, the armed lapse, each released late, and a press begun while the control waited send
  // nothing. Every state keeps 44x44 targets 8 px apart, fits the window, and clips no word.
  const lens = (key) => `[data-cockpit-btn="${key}"].lens`;
  /** Words that run past their control's edge (a plate word, a badge, a face). */
  const clipped = () => {
    const out = [];
    for (const b of document.querySelectorAll('[data-cockpit-btn]')) {
      const r = b.getBoundingClientRect();
      if (!r.width) continue;
      for (const sp of b.querySelectorAll('span')) {
        if (sp.classList.contains('sr-only') || !sp.textContent.trim() || sp.children.length) continue;
        const q = sp.getBoundingClientRect();
        if (!q.width) continue;
        if (q.right > r.right + 1 || q.left < r.left - 1 || sp.scrollWidth > sp.clientWidth + 1) out.push(`${b.dataset.cockpitBtn}: "${sp.textContent.trim()}"`);
      }
    }
    return out;
  };
  const triggers = (page) => page.evaluate(() => (window.__mockTriggers ?? []).length);
  const pressAt = async (page, sel) => {
    const b = await page.locator(sel).first().boundingBox();
    await page.mouse.move(b.x + b.width / 2, b.y + b.height / 2);
    await page.mouse.down();
    return b;
  };
  for (const theme of ['dark', 'light']) {
    for (const st of [
      { id: 'idle', q: '&telemetry=triggers' },
      { id: 'hold', q: '&telemetry=triggers' },
      { id: 'armed', q: '&telemetry=triggers' },
      { id: 'shields-hold', q: '&telemetry=triggers' },
      { id: 'presses', q: '&telemetry=triggers&slow=telemetry_trigger:2500', only: 'dark' },
      { id: 'sending', q: '&telemetry=triggers&slow=telemetry_trigger:2500' },
      { id: 'failed', q: '&telemetry=triggers&fail=telemetry_trigger' },
      { id: 'disabled', q: '&telemetry=missions' },
      { id: 'off', q: '&telemetry=triggers', off: true },
    ]) {
      const tag = `2560x720-cockpit-buttons-${st.id}-${theme}`;
      if (!wanted(tag) || (st.only && st.only !== theme)) continue;
      const ctx = await browser.newContext({ viewport: { width: 1707, height: 480 }, deviceScaleFactor: 1.5, hasTouch: true, colorScheme: theme, reducedMotion: 'reduce' });
      const page = await ctx.newPage();
      const errors = [];
      page.on('pageerror', (e) => errors.push(String(e)));
      await page.addInitScript((off) => {
        localStorage.setItem('starorg.telemetry.display.frame', 'borderless');
        localStorage.setItem('starorg.telemetry.display.page', 'cockpit');
        if (off) localStorage.setItem('starorg.telemetry.display.cockpitButtons', '0');
        else localStorage.removeItem('starorg.telemetry.display.cockpitButtons');
      }, !!st.off);
      await page.goto(`${BASE}?window=display&backend=mock&state=ready&theme=${theme}${st.q}`);
      await page.locator('.ck-strip').waitFor();
      await page.waitForTimeout(2400);
      const text = (sel) => page.locator(sel).first().textContent().then((t) => (t ?? '').replace(/\s+/g, ' ').trim());
      const attr = (sel, a) => page.locator(sel).first().getAttribute(a);
      const n = await page.locator('[data-cockpit-btn]').count();
      if (st.id === 'off') {
        if (n) fail(tag, `${n} cockpit buttons with the setting off`);
      } else if (n < 8) fail(tag, `only ${n} cockpit buttons`);
      if (st.id === 'idle') {
        const inert = await page.locator('[data-cockpit-btn][aria-disabled="true"]').count();
        if (inert) fail(tag, `${inert} cockpit buttons inert while ready`);
        if (!/ON/.test(await text('[data-cockpit-btn="shields"]'))) fail(tag, `the Shields badge reads "${await text('[data-cockpit-btn="shields"]')}"`);
        if (/\?|\bON\b|\bOFF\b/.test(await text(lens('power')))) fail(tag, `PWR shows a state the game does not confirm: "${await text(lens('power'))}"`);
        if ((await attr(lens('power'), 'aria-pressed')) !== null) fail(tag, 'PWR claims a state (aria-pressed)');
        if ((await attr(lens('weapons'), 'aria-pressed')) !== 'true') fail(tag, 'WPN (verified, on) is not aria-pressed');
      }
      if (st.id === 'hold') {
        // RADR is holdable (the mock lists the ping so): past 350 ms the ring and the held time show.
        await pressAt(page, lens('radar'));
        await page.waitForTimeout(900);
        if (!(await page.locator(`${lens('radar')} .cb-ring`).count())) fail(tag, 'no ring while held');
        if (!/HOLD \d\.\d s/.test(await text(`${lens('radar')} .cb-plate`))) fail(tag, `the held time reads "${await text(`${lens('radar')} .cb-plate`)}"`);
      }
      if (st.id === 'armed') {
        await pressAt(page, lens('power'));
        await page.waitForTimeout(1300);
        if (!/RELEASE TO SEND/.test(await text(`${lens('power')} .cb-plate`))) fail(tag, 'PWR held 1 s is not armed ("RELEASE TO SEND")');
        if (!/PWR/i.test(await text(`${lens('power')} .cb-plate`))) fail(tag, 'the armed plate hides which control it is');
        if (!/cb-armed/.test((await attr(lens('power'), 'class')) ?? '')) fail(tag, 'the armed plate is not drawn');
      }
      if (st.id === 'shields-hold') {
        // Held 0.6 s (ready for off): a red frame and a red label, the gauge's value still readable.
        const gauge = '.cb-overlay[data-cockpit-btn="shields"]';
        await pressAt(page, gauge);
        await page.waitForTimeout(900);
        const cls = (await attr(gauge, 'class')) ?? '';
        if (!/cb-armed-overlay/.test(cls)) fail(tag, 'the Shields gauge held for off is not marked');
        if (/(^|\s)bg-destructive(\s|$)/.test(cls)) fail(tag, 'the Shields gauge held for off is a solid slab');
        if (!/Release to switch off/.test(await text(`${gauge} [data-badge]`))) fail(tag, `the gauge says "${await text(`${gauge} [data-badge]`)}"`);
      }
      if (st.id === 'presses') {
        const n0 = await triggers(page);
        const busyNow = async (sel) => (await attr(sel, 'aria-busy')) === 'true';
        const dialog = () => page.getByRole('dialog').count();
        // Slid off, held on 1.3 s more, released: nothing.
        const b = await pressAt(page, '[data-cockpit-btn="lights"]');
        await page.mouse.move(b.x + b.width / 2 + 200, b.y + b.height / 2 + 200, { steps: 4 });
        await page.waitForTimeout(1300);
        await page.mouse.up();
        await page.waitForTimeout(400);
        if ((await triggers(page)) !== n0 || (await busyNow('[data-cockpit-btn="lights"]'))) fail(tag, 'Lights slid off and released late was sent');
        // Escape, released 1.2 s later: nothing (Shields on: a click would be its off action).
        await pressAt(page, '.cb-overlay[data-cockpit-btn="shields"]');
        await page.keyboard.press('Escape');
        await page.waitForTimeout(1200);
        await page.mouse.up();
        await page.waitForTimeout(400);
        if ((await triggers(page)) !== n0) fail(tag, 'Shields cancelled by Escape and released late was sent');
        // PWR: armed, lapsed (3 s), released: nothing, no dialog; the lens says NOT SENT.
        await pressAt(page, lens('power'));
        await page.waitForTimeout(4400);
        if (!/NOT SENT/.test(await text(lens('power')))) fail(tag, `the lapse is not shown on PWR: "${await text(lens('power'))}"`);
        await page.waitForTimeout(900);
        await page.mouse.up();
        await page.waitForTimeout(400);
        if ((await triggers(page)) !== n0 || (await dialog())) fail(tag, 'PWR armed, lapsed and released late sent or asked');
        // PWR let go early: nothing, and the lens says why.
        await pressAt(page, lens('power'));
        await page.waitForTimeout(300);
        await page.mouse.up();
        await page.waitForTimeout(150);
        if (!/HOLD 1 S/.test(await text(lens('power')))) fail(tag, `an early release is not shown on PWR: "${await text(lens('power'))}"`);
        if ((await triggers(page)) !== n0) fail(tag, 'PWR let go early was sent');
        await page.waitForTimeout(1600);
        // A press begun while Lights waits for its answer, released once it is free: one press only.
        await page.locator('[data-cockpit-btn="lights"]').first().click();
        await page.waitForTimeout(300);
        if ((await triggers(page)) !== n0 + 1) fail(tag, 'the first Lights tap was not sent');
        await pressAt(page, '[data-cockpit-btn="lights"]');
        for (let i = 0; i < 40 && (await busyNow('[data-cockpit-btn="lights"]')); i++) await page.waitForTimeout(100);
        await page.waitForTimeout(1200);
        await page.mouse.up();
        await page.waitForTimeout(400);
        if ((await triggers(page)) !== n0 + 1) fail(tag, `a press begun while Lights waited was sent (${(await triggers(page)) - n0} presses)`);
        // Reset peak G: the peak may read the same after it worked: never "No change" (a value).
        await page.locator('[data-cockpit-btn="gpeak"]').click();
        await page.waitForTimeout(5800);
        if (/No change/.test(await text('[data-cockpit-btn="gpeak"]'))) fail(tag, 'Peak G reset claims "No change"');
      }
      if (st.id === 'sending') {
        await page.locator('[data-cockpit-btn="lights"]').first().click();
        await page.waitForTimeout(250);
        if ((await attr('[data-cockpit-btn="lights"]', 'aria-busy')) !== 'true') fail(tag, 'Lights is not busy while sending');
        if (!/Sending/.test(await text('[data-cockpit-btn="lights"]'))) fail(tag, 'Lights does not say Sending…');
      }
      if (st.id === 'failed') {
        // The press got no answer: the pill says so (the word fits the pill) for 1.5 s.
        await page.locator('[data-cockpit-btn="lights"]').first().click();
        await page.waitForTimeout(500);
        if (!/NO ANSWER/.test(await text('[data-cockpit-btn="lights"]'))) fail(tag, `no failure word on Lights: "${await text('[data-cockpit-btn="lights"]')}"`);
      }
      if (st.id === 'disabled') {
        const live = await page.locator('[data-cockpit-btn]:not([aria-disabled="true"])').count();
        if (live) fail(tag, `${live} cockpit buttons pressable with game actions off`);
        const why = await page.locator('.ck-strip [id$="-reason"]').count();
        if (why !== 1 || !/Buttons off: choose "Metrics \+ actions"/.test(await text('.ck-strip [id$="-reason"]'))) fail(tag, `the reason is not said once: "${await text('.ck-strip [id$="-reason"]')}"`);
        const each = await page.locator('.ck-strip [data-cockpit-btn] [data-sub]').count();
        if (each) fail(tag, `the reason repeated on ${each} buttons`);
        const desc = await attr(lens('shields'), 'aria-describedby');
        if (!desc || !desc.includes('-reason')) fail(tag, 'a disabled lens is not described by the reason line');
      }
      await page.screenshot({ path: `${OUT}/${tag}.png` });
      const clip = await page.evaluate(clipped);
      if (clip.length) fail(tag, `words past their control's edge: ${clip.slice(0, 6).join('; ')}`);
      if (st.id === 'hold' || st.id === 'armed' || st.id === 'shields-hold') {
        // Slide off: cancelled, nothing sent.
        await page.mouse.move(5, 5);
        await page.mouse.up();
      }
      if (errors.length) fail(tag, `page errors: ${errors.join(' | ')}`);
      const over = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
      if (over > 1) fail(tag, `horizontal document overflow ${over}px`);
      const t = await page.evaluate(measureTargets);
      if (t.small.length) fail(tag, `controls under 44x44: ${t.small.join('; ')}`);
      if (t.close.length) fail(tag, `controls closer than 8px: ${t.close.slice(0, 6).join('; ')}`);
      const txt = await page.evaluate(smallestText);
      if (txt.min * txt.dpr < 15.95) fail(tag, `text ${txt.min}px x DPR ${txt.dpr} = ${(txt.min * txt.dpr).toFixed(1)} device px ("${txt.where}")`);
      const v = await page.evaluate(() => {
        const p = [...document.querySelectorAll('[role="tabpanel"]')].find((x) => !x.hasAttribute('inert'));
        return p ? p.scrollHeight - p.clientHeight : 0;
      });
      if (v > 1) fail(tag, `cockpit page overflows vertically by ${v}px`);
      const bc = await page.evaluate(subContrast, ['.ck-strip', '[data-badge], [data-sub], [id$="-reason"]']);
      if (bc.min < 4.5) fail(tag, `cockpit button text at ${bc.min.toFixed(2)}:1 ("${bc.where}")`);
      await noteCalls(page);
      await ctx.close();
    }
  }

  // The display opened alone (the main window on another page: nothing streams yet,
  // `&stream=stopped`): it starts the chosen channel itself and shows live data, buttons
  // pressable; a Stop then keeps it stopped (no start again). On foot: the on-foot controls on
  // the Cockpit page and leading the Actions page, labels never a raw identifier.
  if (wanted('alone')) {
    for (const theme of ['dark', 'light']) {
      const tag = `2560x720-alone-${theme}`;
      const ctx = await browser.newContext({ viewport: { width: 1707, height: 480 }, deviceScaleFactor: 1.5, hasTouch: true, colorScheme: theme, reducedMotion: 'reduce' });
      const page = await ctx.newPage();
      await page.addInitScript(() => {
        localStorage.setItem('starorg.telemetry.display.frame', 'borderless');
        localStorage.setItem('starorg.telemetry.display.page', 'cockpit');
      });
      await page.goto(`${BASE}?window=display&backend=mock&state=ready&theme=${theme}&telemetry=triggers&stream=stopped&actions=full&context=foot`);
      await page.locator('.td-root').waitFor();
      await page.waitForTimeout(3500);
      const live = await page.evaluate(() => ({
        starts: [...(window.__mockCalls ?? [])].includes('telemetry_start'),
        startCount: (window.__mockCounts ?? {}).telemetry_start ?? 0,
        link: document.querySelector('[data-link-state]')?.textContent?.trim() ?? '',
        foot: document.querySelectorAll('#td-panel-cockpit .foot-pad [data-action]').length,
        standby: !!document.querySelector('#td-panel-cockpit .ck-standby'),
      }));
      if (!live.starts || live.standby || !/Connected/.test(live.link)) fail(tag, `the display opened alone does not stream: ${JSON.stringify(live)}`);
      if (live.startCount !== 1) fail(tag, `the display opened alone asked to start the stream ${live.startCount} times, not once (its own start is its join)`);
      if (live.foot !== 6) fail(tag, `on foot the Cockpit page shows ${live.foot} on-foot controls, not 6`);
      await page.screenshot({ path: `${OUT}/${tag}-cockpit.png` });
      let t = await page.evaluate(measureTargets);
      if (t.small.length) fail(tag, `controls under 44x44: ${t.small.join('; ')}`);
      if (t.close.length) fail(tag, `controls closer than 8px: ${t.close.slice(0, 6).join('; ')}`);
      // A press on an on-foot lens sends once.
      const n0 = await page.evaluate(() => (window.__mockTriggers ?? []).length);
      await page.locator('#td-panel-cockpit [data-action="toggle_flashlight"]').click();
      await page.waitForTimeout(500);
      if ((await page.evaluate(() => (window.__mockTriggers ?? []).length)) !== n0 + 1) fail(tag, 'a tap on Flashlight did not send once');
      // The Actions page: on foot the on-foot group leads; no raw identifier on any button.
      await page.locator('#td-tab-actions').click();
      await page.waitForTimeout(1500);
      const pad = await page.evaluate(() => ({
        first: document.querySelector('#td-panel-actions .ap-flow > *')?.getAttribute('aria-label') ?? '',
        raw: [...document.querySelectorAll('#td-panel-actions [data-action-btn], #td-panel-actions .ap-label, #td-panel-actions .ap-fold')].map((b) => b.textContent.replace(/\s+/g, ' ').trim()).filter((x) => /[a-z][A-Z]|_/.test(x)),
        over: document.documentElement.scrollWidth - document.documentElement.clientWidth,
      }));
      if (pad.first !== 'On foot') fail(tag, `the Actions page starts with "${pad.first}"`);
      if (pad.raw.length) fail(tag, `raw names on the Actions page: ${pad.raw.slice(0, 5).join(', ')}`);
      if (pad.over > 1) fail(tag, `horizontal document overflow ${pad.over}px`);
      t = await page.evaluate(measureTargets);
      if (t.small.length) fail(tag, `Actions page controls under 44x44: ${t.small.join('; ')}`);
      if (t.close.length) fail(tag, `Actions page controls closer than 8px: ${t.close.slice(0, 6).join('; ')}`);
      await page.screenshot({ path: `${OUT}/${tag}-actions.png` });
      // Stop: stays stopped (the display does not start it again).
      await page.locator('.td-bar [data-telemetry-toggle="stop"]').click();
      await page.waitForTimeout(2500);
      const again = await page.evaluate(() => document.querySelector('.td-bar [data-telemetry-toggle]')?.getAttribute('data-telemetry-toggle'));
      if (again === 'stop') fail(tag, 'a Stop was undone: the display started the stream again');
      await noteCalls(page);
      await ctx.close();
    }
  }

  // A design's keys under real touches: a risky switch (Shields on) sends nothing on a tap and says
  // "Hold to switch off", is one plain press after 0.6 s; an ordinary key is one press per tap. The
  // alert line shows over them, closes on a tap and goes by itself.
  if (wanted('panel-hold')) {
    const tag = '1920x720-panel-hold';
    const ctx = await browser.newContext({ viewport: { width: 1920, height: 720 }, hasTouch: true, reducedMotion: 'reduce' });
    const page = await ctx.newPage();
    await page.addInitScript(() => {
      localStorage.setItem('starorg.cockpit.display.design', 'builtin-design-dashboard');
      localStorage.setItem('starorg.cockpit.display.input', 'touch');
    });
    await page.goto(`${BASE}?window=display&backend=mock&state=ready&theme=dark&telemetry=triggers&fire=warn`);
    const alert = page.locator('[data-alert-now]');
    await alert.waitFor();
    if (!/^Warning:/.test((await alert.innerText()).trim())) fail(tag, `the alert line reads ${await alert.innerText()}`);
    await page.waitForTimeout(600);
    // Its words let taps through to what is under them; the X closes it.
    const under = await alert.evaluate((el) => {
      const r = el.getBoundingClientRect();
      const x = el.querySelector('[data-alert-close]').getBoundingClientRect();
      const at = (px, py) => !!document.elementFromPoint(px, py)?.closest('[data-alert-now]');
      return { words: at(r.left + r.width / 3, r.top + r.height / 2), x: at(x.left + x.width / 2, x.top + x.height / 2), w: x.width, h: x.height };
    });
    if (under.words || !under.x || under.w < 44 || under.h < 44) fail(tag, `the alert line takes ${JSON.stringify(under)}`);
    await alert.locator('[data-alert-close]').tap();
    if (await alert.count()) fail(tag, 'the X does not close the alert line');
    const cdp = await ctx.newCDPSession(page);
    const sent = () => page.evaluate(() => (window.__mockTriggers ?? []).length);
    const finger = async (key, ms) => {
      const b = await key.boundingBox();
      const n = await sent();
      await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x: b.x + b.width / 2, y: b.y + b.height / 2 }] });
      await page.waitForTimeout(ms);
      await cdp.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
      await page.waitForTimeout(250);
      return (await sent()) - n;
    };
    const shields = page.locator('button[data-action="v_power_toggle_shields"]');
    const lights = page.locator('button[data-action="v_lights"]');
    // Only once its state is read: before that it says "Hold to switch" (either way).
    await page.locator('span.sr-only', { hasText: 'Hold 0.6 seconds to switch off.' }).first().waitFor({ state: 'attached' });
    const tap = await finger(shields, 60);
    const hint = (await shields.locator('[data-hold-plate]').allTextContents()).join('');
    await page.screenshot({ path: `${OUT}/${tag}.png` });
    if (tap !== 0) fail(tag, `a tap on Shields (on) sent ${tap} press(es)`);
    if (hint !== 'Hold to switch off') fail(tag, `the hint reads "${hint}"`);
    const held = await finger(shields, 800);
    if (held !== 1) fail(tag, `a 0.8 s hold on Shields sent ${held} press(es), not 1`);
    // On again right after: a plain tap, not swallowed as the hold's late click.
    await page.waitForTimeout(3500);
    const on = await finger(shields, 60);
    if (on !== 1) fail(tag, `a tap to switch Shields on again sent ${on} press(es), not 1`);
    // The same by keyboard, where no click follows: a hold for off, then one press for on.
    await page.waitForTimeout(3500);
    const n0 = await sent();
    await shields.focus();
    await page.keyboard.down(' ');
    await page.waitForTimeout(800);
    await page.keyboard.up(' ');
    await page.waitForTimeout(3500);
    if ((await sent()) - n0 !== 1) fail(tag, `Space held on Shields sent ${(await sent()) - n0} press(es), not 1`);
    await page.keyboard.press('Enter');
    await page.waitForTimeout(250);
    if ((await sent()) - n0 !== 2) fail(tag, `Enter after a held Space sent ${(await sent()) - n0 - 1} press(es), not 1`);
    // A long touch that gets no click (Android): the next tap is a tap.
    await page.waitForTimeout(3500);
    const n1 = await sent();
    await shields.evaluate(async (el) => {
      const fire = (type, end) => {
        const r = el.getBoundingClientRect();
        const t = new Touch({ identifier: 9, target: el, clientX: r.left + 20, clientY: r.top + 20 });
        el.dispatchEvent(new TouchEvent(type, { bubbles: true, cancelable: true, touches: end ? [] : [t], targetTouches: end ? [] : [t], changedTouches: [t] }));
      };
      fire('touchstart');
      await new Promise((s) => setTimeout(s, 800));
      fire('touchend', true);
    });
    await page.waitForTimeout(3500);
    await finger(shields, 60);
    if ((await sent()) - n1 !== 2) fail(tag, `a hold without a click, then a tap, sent ${(await sent()) - n1} press(es), not 2`);
    const plain = await finger(lights, 60);
    if (plain !== 1) fail(tag, `a tap on Lights sent ${plain} press(es), not 1`);
    const last = await page.evaluate(() => (window.__mockTriggers ?? []).slice(-2));
    if (last.some((t) => t && typeof t === 'object' && t.hold_ms)) fail(tag, `a hold went out: ${JSON.stringify(last)}`);
    console.log(`${tag}: ${JSON.stringify({ tap, held, plain, last })}`);
    await noteCalls(page);
    await ctx.close();
  }

  // Touch events alone (as WebKitGTK may send a touch: no pointer events, so no pointercancel):
  // a swipe that starts on a tap control and travels inside it while the strip scrolls sends
  // nothing; a still tap sends once.
  if (wanted('touch-swipe')) {
    const tag = '2560x720-touch-swipe';
    const ctx = await browser.newContext({ viewport: { width: 1707, height: 480 }, deviceScaleFactor: 1.5, hasTouch: true, reducedMotion: 'reduce' });
    const page = await ctx.newPage();
    await page.addInitScript(() => localStorage.setItem('starorg.telemetry.display.page', 'cockpit'));
    await page.goto(`${BASE}?window=display&backend=mock&state=ready&theme=dark&telemetry=triggers`);
    await page.locator('.td-root').waitFor();
    await page.waitForTimeout(3500);
    const r = await page.evaluate(async () => {
      const sleep = (ms) => new Promise((s) => setTimeout(s, ms));
      const el = [...document.querySelectorAll('#td-panel-cockpit button.cb-tap:not([aria-disabled])')].find((e) => e.getBoundingClientRect().width > 90);
      const strip = document.querySelector('.td-pages');
      if (!el || !strip) return { missing: true };
      const fire = (type, x, y, end) => {
        const t = new Touch({ identifier: 7, target: el, clientX: x, clientY: y });
        el.dispatchEvent(new TouchEvent(type, { bubbles: true, cancelable: type !== 'touchend', touches: end ? [] : [t], targetTouches: end ? [] : [t], changedTouches: [t] }));
      };
      const rect = el.getBoundingClientRect();
      const x0 = rect.right - 10;
      const y0 = rect.top + rect.height / 2;
      const sentNow = () => (window.__mockTriggers ?? []).length;
      const n0 = sentNow();
      // 1. Travels 72 px inside the control, the strip scrolls, the finger lifts: nothing.
      fire('touchstart', x0, y0);
      for (let i = 1; i <= 8; i++) {
        fire('touchmove', x0 - i * 9, y0);
        await sleep(16);
      }
      fire('touchend', x0 - 72, y0, true);
      await sleep(300);
      const swipe = sentNow() - n0;
      strip.scrollTo({ left: 0, behavior: 'instant' });
      await sleep(2000);
      // 2. A still finger, but a scroll while it is down (the engine panned): nothing.
      const n1 = sentNow();
      fire('touchstart', x0, y0);
      strip.scrollBy({ left: 30, behavior: 'instant' });
      await sleep(50);
      fire('touchend', x0, y0, true);
      await sleep(300);
      const scrolled = sentNow() - n1;
      strip.scrollTo({ left: 0, behavior: 'instant' });
      await sleep(2000);
      // 3. A still tap: once.
      const n2 = sentNow();
      fire('touchstart', x0, y0);
      await sleep(60);
      fire('touchend', x0, y0, true);
      await sleep(300);
      return { control: el.dataset.cockpitBtn, swipe, scrolled, tap: sentNow() - n2 };
    });
    if (r.missing) fail(tag, 'no tap control on the Cockpit page');
    else {
      if (r.swipe !== 0) fail(tag, `a touch swipe across ${r.control} sent ${r.swipe} press(es)`);
      if (r.scrolled !== 0) fail(tag, `a touch on ${r.control} with a scroll under it sent ${r.scrolled} press(es)`);
      if (r.tap !== 1) fail(tag, `a still touch tap on ${r.control} sent ${r.tap} press(es), not 1`);
      console.log(`${tag}: ${JSON.stringify(r)}`);
    }
    await noteCalls(page);
    await ctx.close();
  }

  // Settings > Add-ons > Live telemetry > Display window: its mode (closed:
  // Windowed and Borderless; a first-ever user sees Windowed).
  if (wanted('main') || wanted('settings')) {
    for (const theme of ['dark', 'light']) {
      const tag = `settings-display-mode-${theme}`;
      const ctx = await browser.newContext({ viewport: { width: 1280, height: 800 }, colorScheme: theme, reducedMotion: 'reduce' });
      const page = await ctx.newPage();
      await page.addInitScript(() => localStorage.setItem('starorg:settings-tree', JSON.stringify(['addons', 'addons/plugins'])));
      await page.goto(`${BASE}?backend=mock&state=ready&screen=settings&telemetry=missions&theme=${theme}`);
      await page.locator('[data-tree-node="addons/plugins/tools.starorg.telemetry"]:visible').click();
      await page.locator('[data-plugin-section] > h3 > button', { hasText: 'Display window' }).click();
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
  // The display window calls only what Rust lets it (display.rs `display_may_call`).
  const allowed = new Set(JSON.parse(fs.readFileSync(path.resolve(__dirname, '../src-tauri/display-commands.json'), 'utf8')).commands);
  const extra = [...calledByDisplay].filter((c) => !allowed.has(c)).sort();
  console.log(`the display window called ${calledByDisplay.size} command(s): ${[...calledByDisplay].sort().join(', ')}`);
  if (extra.length) fail('commands', `the display window called commands it may not: ${extra.join(', ')}`);
  console.log(failures.length ? `${failures.length} check(s) failed` : 'all display checks passed');
  process.exit(failures.length ? 1 : 0);
})();
