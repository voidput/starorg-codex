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
// text under 16 device px at the Edge sizes, words cut off by their own panel (`pages`: every page of
// Full dashboard at three strip sizes; on one 360 px high it is said, not failed: its rows are 21 px), a cockpit that scrolls, a context menu that is not
// prevented, cockpit page tabs that do not follow a tap, keys, a bar taller than 48 px, on more than
// one row or with space under it (every size and mode). What it shows is the cockpit a display
// opens with (Full dashboard, nothing stored); the paired page's own pages are render-remote.cjs.
// `main` renders the main window's Live screen too (its "Open cockpit" button).
// `mode` renders the three window modes (Windowed, Borderless, Fullscreen) at 2560x720 and
// 1280x360, dark and light, and checks what the bar shows in each (handle, Close, resize edges).
// `follow` renders the cockpit on the page for what you do (On foot).
// `unstored` checks a display with nothing stored, and one with storage blocked, shows Full
// dashboard and writes no choice of its own, and a cockpit that is gone says so with its button.
// `panel-hold` touches a design's keys: a risky switch is held, an ordinary key tapped, and the alert
// line over them, then on again by touch and by keyboard. `alone` also checks the display opened
// alone asks to start the stream once (its own start is its join), and a Stop stays a Stop.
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
  const root = document.querySelector('[data-display-root]');
  // The part of a control its scrolling ancestors do not clip (a page scrolled under the
  // edge, a button scrolled out of the bar): only that part is there to touch.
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

/** What scrolls down in the cockpit, or that there is none. */
const cockpitFits = () => {
  const root = document.querySelector('[data-display-root]');
  if (!root.querySelector('.cp')) return ['no cockpit'];
  return [...root.querySelectorAll('*')].filter((e) => ['auto', 'scroll'].includes(getComputedStyle(e).overflowY) && e.scrollHeight > e.clientHeight + 1).map((e) => `${e.tagName.toLowerCase()}.${String(e.className).split(' ')[0]} ${e.scrollHeight - e.clientHeight}px`);
};

/** The smallest visible text, in CSS px, and where. */
const smallestText = () => {
  const root = document.querySelector('[data-display-root]');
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
    // A drawing's text is in the drawing's units; a size of 0 is a word a narrow cell swaps for a dash.
    const px = parseFloat(cs.fontSize) * (el instanceof SVGElement ? (el.getScreenCTM()?.a ?? 1) : 1);
    if (px > 0 && px < min) {
      min = px;
      where = n.textContent.trim().slice(0, 40);
    }
  }
  return { min, where, dpr: devicePixelRatio };
};

/** Words and keys that a panel's own edge cuts (a body too low for what it holds): `panel: words`. */
const panelCuts = () => {
  const out = [];
  for (const body of document.querySelectorAll('[data-display-root] .cp-body')) {
    const b = body.getBoundingClientRect();
    const title = (body.closest('.cp')?.querySelector('.cp-title')?.textContent ?? '').trim().slice(0, 24);
    const say = (r, words) => {
      if (r.width && r.height && (r.bottom > b.bottom + 3 || r.top < b.top - 3)) out.push(`${title}: ${words.trim().slice(0, 20)}`);
    };
    for (const k of body.querySelectorAll('button')) say(k.getBoundingClientRect(), k.textContent || 'a key');
    const walk = document.createTreeWalker(body, NodeFilter.SHOW_TEXT);
    for (let n = walk.nextNode(); n; n = walk.nextNode()) {
      const el = n.parentElement;
      if (!n.textContent.trim() || el.closest('.sr-only, .cp-sr, button')) continue;
      const range = document.createRange();
      range.selectNodeContents(n);
      say(range.getBoundingClientRect(), n.textContent);
    }
  }
  return [...new Set(out)];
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
        await page.addInitScript(() => {
          localStorage.setItem('starorg.cockpit.display.input', 'touch');
          localStorage.setItem('starorg.telemetry.display.frame', 'borderless');
        });
        await page.goto(`${BASE}?window=display&backend=mock&state=ready&theme=${theme}${s.q}`);
        await page.locator('[data-display-root]').waitFor();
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
        // With telemetry off nothing can start from here: one line says so and where to go.
        const why = await page.locator('[data-display-why]').count();
        if (why !== (s.id === 'off' ? 1 : 0)) fail(tag, why ? 'a reason line over a running cockpit' : 'nothing says why there is no data');
        // A cockpit is drawn for the window: nothing in it scrolls or runs out of it.
        const v = await page.evaluate(cockpitFits);
        if (v.length) fail(tag, `the cockpit does not fit: ${v.slice(0, 4).join('; ')}`);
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
            localStorage.setItem('starorg.cockpit.display.input', 'touch');
            localStorage.setItem('starorg.telemetry.display.frame', f);
          } catch {
            /* none */
          }
        }, mode === 'fullscreen' ? 'borderless' : mode);
        await page.goto(`${BASE}?window=display&backend=mock&state=ready&theme=${theme}&telemetry=missions`);
        await page.locator('[data-display-root]').waitFor();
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

  // Behaviour: context menu, a cockpit's page tabs by tap, keys (2560x720, dark).
  {
    const ctx = await browser.newContext({ viewport: { width: 1707, height: 480 }, deviceScaleFactor: 1.5, hasTouch: true, colorScheme: 'dark' });
    const page = await ctx.newPage();
    await page.addInitScript(() => {
      localStorage.setItem('starorg.telemetry.display.frame', 'borderless');
      localStorage.setItem('starorg.cockpit.display.input', 'touch');
    });
    await page.goto(`${BASE}?window=display&backend=mock&state=ready&telemetry=missions`);
    await page.locator('[data-display-root]').waitFor();
    await page.waitForTimeout(800);
    const prevented = await page.evaluate(() => {
      const el = document.querySelector('[data-display-root]') || document.body;
      const ev = new MouseEvent('contextmenu', { bubbles: true, cancelable: true });
      el.dispatchEvent(ev);
      return ev.defaultPrevented;
    });
    if (!prevented) fail('behaviour', 'the context menu is not prevented');
    const tabs = page.locator('[data-display-root] [role="tab"]');
    const n = await tabs.count();
    if (n < 2) fail('behaviour', `the cockpit has ${n} page tab(s)`);
    for (let i = n - 1; i >= 0; i--) {
      await tabs.nth(i).tap();
      await page.waitForTimeout(500);
      if ((await tabs.nth(i).getAttribute('aria-selected')) !== 'true') fail('behaviour', `a tap on the cockpit's page ${i + 1} did not select it`);
    }
    // F11 picks Fullscreen and Esc goes back to the frame it had (the preview shows the mode
    // where headless Chromium has no Fullscreen API; Tauri's in the app).
    const mode = () => page.evaluate(() => document.querySelector('[role="radiogroup"] [aria-checked="true"]')?.id ?? '');
    await tabs.first().focus();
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
    await page.screenshot({ path: `${OUT}/behaviour.png` });
    await noteCalls(page);
    await ctx.close();
  }

  // The cockpit following you: on foot it is on its On foot page, light and dark, at the Edge's size
  // and the smallest, with the touch checks. The bar has no Follow of its own.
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
        localStorage.setItem('starorg.cockpit.display.input', 'touch');
      });
      await page.goto(`${BASE}?window=display&backend=mock&state=ready&theme=${theme}&telemetry=missions&context=foot`);
      await page.locator('[data-display-root]').waitFor();
      await page.waitForTimeout(1600);
      await page.screenshot({ path: `${OUT}/${tag}.png` });
      if (errors.length) fail(tag, `page errors: ${errors.join(' | ')}`);
      const at = await page.evaluate(() => document.querySelector('[data-display-root] [role="tab"][aria-selected="true"]')?.textContent.trim() ?? 'none');
      if (at !== 'On foot') fail(tag, `the cockpit is on ${at}, not On foot`);
      if (await page.locator('.td-bar [role="switch"][aria-label^="Follow"]').count()) fail(tag, 'the bar has a Follow switch that does nothing here');
      const over = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
      if (over > 1) fail(tag, `horizontal document overflow ${over}px`);
      const t = await page.evaluate(measureTargets);
      if (t.small.length) fail(tag, `controls under 44x44: ${t.small.join('; ')}`);
      if (t.close.length) fail(tag, `controls closer than 8px: ${t.close.slice(0, 6).join('; ')}`);
      await noteCalls(page);
      await ctx.close();
    }
  }

  // Every page of the default cockpit on a low strip: its keys, its type and what a panel cuts off.
  for (const size of SIZES.filter((x) => x.w / x.h > 3)) {
    const tag = `${size.id}-pages`;
    if (!wanted(tag)) continue;
    const zoom = zoomFor(size.w, size.h);
    const viewport = { width: Math.round(size.w / zoom), height: Math.round(size.h / zoom) };
    for (const [context, only] of [['ship', null], ['foot', 'On foot']]) {
      const ctx = await browser.newContext({ viewport, deviceScaleFactor: zoom, hasTouch: true, colorScheme: 'dark', reducedMotion: 'reduce' });
      const page = await ctx.newPage();
      await page.addInitScript(() => {
        localStorage.setItem('starorg.telemetry.display.frame', 'borderless');
        localStorage.setItem('starorg.cockpit.display.input', 'touch');
      });
      await page.goto(`${BASE}?window=display&backend=mock&state=ready&theme=dark&telemetry=missions&context=${context}`);
      await page.locator('[data-display-root]').waitFor();
      await page.waitForTimeout(1200);
      const tabs = page.locator('[data-display-root] [role="tab"]');
      for (let i = 0; i < (await tabs.count()); i++) {
        const name = ((await tabs.nth(i).textContent()) ?? '').trim();
        if (only ? name !== only : name === 'On foot') continue;
        await tabs.nth(i).tap();
        await page.waitForTimeout(500);
        const at = `${tag}-${name.toLowerCase().replace(/ /g, '-')}`;
        await page.screenshot({ path: `${OUT}/${at}.png` });
        const t = await page.evaluate(measureTargets);
        if (t.small.length) fail(at, `controls under 44x44: ${t.small.join('; ')}`);
        if (t.close.length) fail(at, `controls closer than 8px: ${t.close.slice(0, 6).join('; ')}`);
        const cut = await page.evaluate(panelCuts);
        // 360 px high: twelve rows of 14 px do not hold every panel's words; its keys are held to the same rules. Said, not failed.
        if (cut.length && size.h < 480) console.log(`note ${at}: cut off by their panel: ${cut.slice(0, 6).join('; ')}`);
        else if (cut.length) fail(at, `cut off by their panel: ${cut.slice(0, 6).join('; ')}`);
        if (size.edge) {
          const txt = await page.evaluate(smallestText);
          if (txt.min * txt.dpr < 15.95) fail(at, `text ${(txt.min * txt.dpr).toFixed(1)} device px ("${txt.where}")`);
        }
      }
      await ctx.close();
    }
  }

  // What a display shows with no choice to read: Full dashboard, from memory (nothing written for
  // it); a cockpit that is gone says so, and its button opens Full dashboard and keeps it.
  if (wanted('unstored')) {
    for (const st of ['none', 'blocked', 'gone']) {
      const tag = `2560x720-unstored-${st}`;
      const ctx = await browser.newContext({ viewport: { width: 1707, height: 480 }, deviceScaleFactor: 1.5, hasTouch: true, colorScheme: 'dark', reducedMotion: 'reduce' });
      const page = await ctx.newPage();
      const errors = [];
      page.on('pageerror', (e) => errors.push(String(e)));
      await page.addInitScript((how) => {
        // The app's own keys only: the mock behind the page keeps one of its own.
        if (how === 'blocked')
          for (const f of ['getItem', 'setItem', 'removeItem']) {
            const was = Storage.prototype[f];
            Storage.prototype[f] = function (k, ...a) {
              if (/^starorg\.(cockpit|telemetry)/.test(k)) throw new DOMException('blocked', 'SecurityError');
              return was.call(this, k, ...a);
            };
          }
        if (how === 'gone' && !localStorage.getItem('starorg.cockpit.display.design')) {
          localStorage.setItem('starorg.cockpit.display.design', 'deleted-one');
          localStorage.setItem('starorg.cockpit.display.design.name', 'Old desk');
        }
      }, st);
      await page.goto(`${BASE}?window=display&backend=mock&state=ready&theme=dark&telemetry=missions`);
      if (st === 'gone') {
        await page.getByText('missing: Old desk').waitFor({ timeout: 5000 }).catch(() => fail(tag, 'a cockpit that is gone is not said'));
        await page.screenshot({ path: `${OUT}/${tag}.png` });
        await page.getByRole('button', { name: 'Full dashboard' }).tap();
      }
      await page.locator('[data-display-root] .cp').first().waitFor({ timeout: 8000 }).catch(() => fail(tag, 'no cockpit'));
      await page.waitForTimeout(1200);
      if (st !== 'gone') await page.screenshot({ path: `${OUT}/${tag}.png` });
      if (errors.length) fail(tag, `page errors: ${errors.join(' | ')}`);
      if (st !== 'blocked') {
        const kept = await page.evaluate(() => localStorage.getItem('starorg.cockpit.display.design'));
        const want = st === 'none' ? null : 'builtin-design-dashboard';
        if (kept !== want) fail(tag, `the stored cockpit is ${kept}, not ${want}`);
      }
      await noteCalls(page);
      await ctx.close();
    }
  }

  // The main window's Live screen with its new button (1280x800).
  if (wanted('main')) {
    for (const theme of ['dark', 'light']) {
      const ctx = await browser.newContext({ viewport: { width: 1280, height: 800 }, colorScheme: theme, reducedMotion: 'reduce' });
      const page = await ctx.newPage();
      await page.goto(`${BASE}?backend=mock&state=ready&screen=telemetry&telemetry=missions&theme=${theme}`);
      await page.getByRole('button', { name: 'Open cockpit' }).waitFor();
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

  // The display opened alone (the main window on another page: nothing streams yet,
  // `&stream=stopped`): it starts the chosen channel itself, once, and shows live data, keys
  // pressable; a Stop then keeps it stopped (no start again).
  if (wanted('alone')) {
    for (const theme of ['dark', 'light']) {
      const tag = `2560x720-alone-${theme}`;
      const ctx = await browser.newContext({ viewport: { width: 1707, height: 480 }, deviceScaleFactor: 1.5, hasTouch: true, colorScheme: theme, reducedMotion: 'reduce' });
      const page = await ctx.newPage();
      await page.addInitScript(() => {
        localStorage.setItem('starorg.telemetry.display.frame', 'borderless');
        localStorage.setItem('starorg.cockpit.display.input', 'touch');
      });
      await page.goto(`${BASE}?window=display&backend=mock&state=ready&theme=${theme}&telemetry=triggers&stream=stopped&actions=full`);
      await page.locator('[data-display-root]').waitFor();
      await page.waitForTimeout(3500);
      const live = await page.evaluate(() => ({
        starts: [...(window.__mockCalls ?? [])].includes('telemetry_start'),
        startCount: (window.__mockCounts ?? {}).telemetry_start ?? 0,
        link: document.querySelector('[data-link-state]')?.textContent?.trim() ?? '',
      }));
      if (!live.starts || !/Connected/.test(live.link)) fail(tag, `the display opened alone does not stream: ${JSON.stringify(live)}`);
      if (live.startCount !== 1) fail(tag, `the display opened alone asked to start the stream ${live.startCount} times, not once (its own start is its join)`);
      await page.screenshot({ path: `${OUT}/${tag}-cockpit.png` });
      const t = await page.evaluate(measureTargets);
      if (t.small.length) fail(tag, `controls under 44x44: ${t.small.join('; ')}`);
      if (t.close.length) fail(tag, `controls closer than 8px: ${t.close.slice(0, 6).join('; ')}`);
      // A tap on an ordinary key sends once.
      const n0 = await page.evaluate(() => (window.__mockTriggers ?? []).length);
      await page.locator('button[data-action="v_lights"]').first().tap();
      await page.waitForTimeout(500);
      if ((await page.evaluate(() => (window.__mockTriggers ?? []).length)) !== n0 + 1) fail(tag, 'a tap on Lights did not send once');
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

  // Settings > Add-ons > Live telemetry > Cockpit display: its mode (closed:
  // Windowed and Borderless; a first-ever user sees Windowed).
  if (wanted('main') || wanted('settings')) {
    for (const theme of ['dark', 'light']) {
      const tag = `settings-display-mode-${theme}`;
      const ctx = await browser.newContext({ viewport: { width: 1280, height: 800 }, colorScheme: theme, reducedMotion: 'reduce' });
      const page = await ctx.newPage();
      await page.addInitScript(() => localStorage.setItem('starorg:settings-tree', JSON.stringify(['addons', 'addons/plugins'])));
      await page.goto(`${BASE}?backend=mock&state=ready&screen=settings&telemetry=missions&theme=${theme}`);
      await page.locator('[data-tree-node="addons/plugins/tools.starorg.telemetry"]:visible').click();
      await page.locator('[data-plugin-section] > h3 > button', { hasText: 'Cockpit display' }).click();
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
