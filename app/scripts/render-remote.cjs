// Headless renders and touch checks of LAN view's paired page (remote.html; docs/plans/specs/
// telemetry-lan-view.md) against `vite preview` on the in-browser mock (`?backend=mock`: paired
// already, no PC): phones and tablets, upright and lying down, every state in dark and light,
// with touch on: the pages, "off", the stopped standby (and the PC's two reasons for not
// streaming, `&note=`), the reconnect banner, "Removed on the PC", the pairing screen (and
// refusals, `&pair=refused&reason=..&via=..`), and (stage 5) the Actions page in each state,
// "This device" and the alert banners (with the edge frame: critical, `alerts-warn` a warning),
// the bar's "Full screen" button (labelled, aria-pressed; `no-fullscreen`: a browser without the
// Fullscreen API, as iPhone Safari, shows none), the standby's link diagram, the cockpit's buttons (stage 1.5: dangerous lamps read "On
// the PC only"; none on a device not allowed to press); `quickbar` the device's own quick bar (one row, a press
// pending, a rollback, the editor). A behaviour pass checks that a QR link opened again in the
// open tab (a fragment change) is read: the address bar loses the fragment and the next Pair is
// signed with the new code. `swipe`, `touch-press`, `actions-grid` and `quickbar-walk` (by name only)
// came from render-display.cjs. Never opens a socket to a PC (pairing requests are answered by the
// script).
//
//   npm run build && npx vite preview --host 127.0.0.1 --port 4317
//   PLAYWRIGHT_CORE=/path/to/playwright-core [CHROMIUM_PATH=/path/to/chrome] node scripts/render-remote.cjs [filter]
//
// `filter` is plain text, not a pattern: only renders whose tag contains it run.
//
// Writes PNGs to ../.tmp/renders/remote (RENDER_DIR overrides) and exits non-zero when a check
// fails: horizontal overflow, a control under 44x44 CSS px or closer than 8 px to the next, text
// under 11.5 CSS px (the badges' size), a page error, a tap on a tab that does not select it.
const { chromium } = require(process.env.PLAYWRIGHT_CORE || 'playwright-core');
const fs = require('fs');
const path = require('path');
const OUT = (process.env.RENDER_DIR || path.resolve(__dirname, '../../.tmp/renders')) + '/remote';
const BASE = process.env.BASE_URL || 'http://127.0.0.1:4317/';
const filter = process.argv[2] || '';
const wanted = (tag) => !filter || tag.includes(filter);
fs.mkdirSync(OUT, { recursive: true });

// Laid out by the space it has (container queries), not by device: a small and a common phone
// upright and lying down, small tablets both ways, a large tablet both ways.
const SIZES = [
  { id: 'phone-390x844', w: 390, h: 844, dpr: 3, mobile: true },
  { id: 'phone-360x740', w: 360, h: 740, dpr: 3, mobile: true },
  { id: 'phone-740x360', w: 740, h: 360, dpr: 3, mobile: true },
  { id: 'phone-844x390', w: 844, h: 390, dpr: 3, mobile: true },
  { id: 'tablet-768x1024', w: 768, h: 1024, dpr: 2, mobile: true },
  { id: 'tablet-1024x768', w: 1024, h: 768, dpr: 2, mobile: true },
  { id: 'tablet-820x1180', w: 820, h: 1180, dpr: 2, mobile: true },
  { id: 'tablet-1180x820', w: 1180, h: 820, dpr: 2, mobile: true },
  // A second monitor with a browser on it: the window's inside at 1080p, and all of a 1440p screen.
  { id: 'monitor-1920x945', w: 1920, h: 945, dpr: 1, mobile: false },
  { id: 'monitor-2560x1440', w: 2560, h: 1440, dpr: 1, mobile: false },
];
const STATES = [
  { id: 'ship', q: '&telemetry=missions' },
  { id: 'missions', q: '&telemetry=missions&missions=busy', page: 'missions' },
  { id: 'session', q: '&telemetry=missions', page: 'session' },
  { id: 'off', q: '' },
  { id: 'stopped', q: '&telemetry=missions&stream=stopped' },
  { id: 'stopped-no-line', q: '&telemetry=missions&stream=stopped&note=no_line', text: /not set up for live telemetry yet/ },
  { id: 'stopped-start-failed', q: '&telemetry=missions&stream=stopped&note=start_failed', text: /could not start reading the game/ },
  { id: 'reconnecting', q: '&telemetry=missions&link=lost' },
  { id: 'removed', q: '&telemetry=missions&link=removed', removed: true },
  { id: 'pair', q: '&pair=1', pairing: true },
  { id: 'pair-waiting', q: '&pair=waiting', pairing: true },
  { id: 'pair-refused', q: '&pair=refused', pairing: true },
  { id: 'pair-refused-locked-code', q: '&pair=refused&reason=locked&via=code', pairing: true, text: /Too many wrong codes/ },
  { id: 'pair-refused-bad-request-qr', q: '&pair=refused&reason=bad_request&via=qr', pairing: true, text: /plain letters and digits/ },
  { id: 'pair-refused-no-window-code', q: '&pair=refused&reason=no_window&via=code', pairing: true, text: /closed after wrong codes/ },
  { id: 'pair-refused-rate-limited', q: '&pair=refused&reason=rate_limited&via=code', pairing: true, text: /Wait 42 s/ },
  { id: 'actions', q: '&telemetry=missions&actions=ready&view=actions', actions: 'ready' },
  { id: 'actions-game-off', q: '&telemetry=missions&actions=game_actions_off&view=actions', actions: 'off' },
  { id: 'actions-not-running', q: '&telemetry=missions&actions=not_running&view=actions', actions: 'off' },
  { id: 'actions-device-off', q: '&telemetry=missions&view=actions', actions: 'none' },
  { id: 'device', q: '&telemetry=missions&actions=ready&view=device', device: true },
  { id: 'device-sound', q: '&telemetry=missions&actions=ready&view=device&sound=1', device: true },
  { id: 'alerts', q: '&telemetry=missions&alerts=1', alerts: true },
  { id: 'alerts-warn', q: '&telemetry=missions&alerts=warn', alerts: 'warn' },
  { id: 'no-fullscreen', q: '&telemetry=missions', noFs: true },
  // A device the PC shows screens on: a large window is offered the screen that fills it (`fill`),
  // and an open screen (`screen`, monitors only: a phone lying down scrolls by design, fit.ts
  // `pageHeight`) never scrolls there and has "Full screen" beside the way back.
  { id: 'screens-allowed', q: '&telemetry=missions&screens=1', fill: true },
  { id: 'screen-dashboard', q: '&telemetry=missions&screens=1&view=screens&screen=builtin-design-dashboard', screen: true, only: 'monitor' },
  // Cockpit buttons (stage 1.5) on a device allowed to press: its lamps press, the dangerous ones
  // read "On the PC only" (inert); a device not allowed shows today's lamps, no button.
  { id: 'cockpit-buttons', q: '&telemetry=triggers&actions=ready', cockpit: 'on' },
  { id: 'cockpit-buttons-device-off', q: '&telemetry=triggers', cockpit: 'off' },
  { id: 'cockpit-buttons-stale', q: '&telemetry=triggers&actions=ready&link=lost', cockpit: 'stale' },
  // On foot: the on-foot controls on the Cockpit page and leading the Actions page.
  { id: 'foot', q: '&telemetry=triggers&actions=ready&context=foot&list=full', cockpit: 'foot' },
  { id: 'actions-foot', q: '&telemetry=triggers&actions=ready&context=foot&list=full&view=actions', actions: 'ready', foot: true },
];

const failures = [];
const innerWidthOf = (size) => size.w;
const fail = (tag, msg) => {
  failures.push(`${tag}: ${msg}`);
  console.log(`FAIL ${tag}: ${msg}`);
};

/** Every visible control in the display: size and the gap to its nearest neighbour. */
const measureTargets = () => {
  const root = document.querySelector('.remote-root');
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

/** Controls whose words are cut: text with an ellipsis that does not fit, or a span past the control's edge. */
const clippedWords = () => {
  const out = [];
  const root = document.querySelector('.remote-root');
  for (const b of root.querySelectorAll('button, [role="tab"]')) {
    if (b.closest('[inert]')) continue;
    const r = b.getBoundingClientRect();
    if (!r.width || !r.height) continue;
    for (const sp of [b, ...b.querySelectorAll('span')]) {
      if (sp.classList.contains('sr-only') || sp.closest('.sr-only') || !sp.textContent.trim()) continue;
      const cs = getComputedStyle(sp);
      if (cs.display === 'none' || cs.visibility === 'hidden') continue;
      if (cs.textOverflow === 'ellipsis' && sp.scrollWidth > sp.clientWidth + 1) out.push(`"${sp.textContent.trim().slice(0, 30)}" (ellipsis)`);
      else if (sp !== b && !sp.children.length) {
        const q = sp.getBoundingClientRect();
        if (q.width && (q.right > r.right + 1 || q.left < r.left - 1)) out.push(`"${sp.textContent.trim().slice(0, 30)}" past its edge`);
      }
    }
  }
  return [...new Set(out)];
};

/** The smallest visible text, in CSS px, and where. */
const smallestText = () => {
  const root = document.querySelector('.remote-root');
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
    for (const theme of ['dark', 'light']) {
      const ctx = await browser.newContext({ viewport: { width: size.w, height: size.h }, deviceScaleFactor: size.dpr, hasTouch: true, isMobile: size.mobile, colorScheme: theme, reducedMotion: 'reduce' });
      for (const s of STATES) {
        const tag = `${size.id}-${s.id}-${theme}`;
        if (!wanted(tag) || (s.only && !size.id.startsWith(s.only))) continue;
        const page = await ctx.newPage();
        const errors = [];
        page.on('pageerror', (e) => errors.push(String(e)));
        await page.addInitScript((p) => {
          try {
            if (p) localStorage.setItem('starorg.telemetry.display.page', p);
            else localStorage.removeItem('starorg.telemetry.display.page');
          } catch {
            /* none */
          }
        }, s.page ?? null);
        // A browser without the Fullscreen API (iPhone Safari): no `fullscreenEnabled`.
        if (s.noFs) await page.addInitScript(() => Object.defineProperty(Document.prototype, 'fullscreenEnabled', { get: () => undefined, configurable: true }));
        await page.goto(`${BASE}remote.html?backend=mock&state=ready&theme=${theme}${s.q}`);
        await page.locator('.remote-root').waitFor();
        await page.waitForTimeout(s.pairing || s.removed || s.id === 'off' ? 600 : 1600);
        // The demo alerts fire once the mock is up and show for a few seconds (the frame 5-6 s):
        // on a busy machine, wait for them and read the banner and frame at once, before the
        // slower checks below outlast them.
        let alertSeen = null;
        if (s.alerts) {
          await page.locator('.af').waitFor({ state: 'attached', timeout: 20000 }).catch(() => {});
          alertSeen = await page.evaluate(() => {
            const el = document.querySelector('.af');
            const cs = el ? getComputedStyle(el) : null;
            return { html: document.body.innerHTML, af: el ? { sev: el.getAttribute('data-severity'), pos: cs.position, pe: cs.pointerEvents, w: cs.borderTopWidth, hidden: el.getAttribute('aria-hidden') } : null };
          });
        }
        await page.screenshot({ path: `${OUT}/${tag}.png` });
        if (errors.length) fail(tag, `page errors: ${errors.join(' | ')}`);
        const over = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
        if (over > 1) fail(tag, `horizontal document overflow ${over}px`);
        const t = await page.evaluate(measureTargets);
        if (t.small.length) fail(tag, `controls under 44x44: ${t.small.join('; ')}`);
        // An open screen's page tabs stand 4 px apart (DesignViewer, shared with the PC's windows).
        if (t.close.length && !s.screen) fail(tag, `controls closer than 8px: ${t.close.slice(0, 6).join('; ')}`);
        const txt = await page.evaluate(smallestText);
        if (txt.min < 11.45) fail(tag, `text ${txt.min}px ("${txt.where}")`);
        // Nothing runs past the right edge inside the page either (a scrolling panel hides that
        // from the document's width); only the sideways scrollers (quick bar, tabs) may.
        const wide = await page.evaluate(() => {
          const out = [];
          for (const el of document.querySelectorAll('.remote-root *')) {
            if (el.closest('[role="toolbar"], .rb-tabs, .sr-only, [inert]')) continue;
            const r = el.getBoundingClientRect();
            // Clipped on purpose by a box inside the window (a line that shortens with "…").
            let clipped = false;
            for (let a = el.parentElement; a && !clipped; a = a.parentElement) clipped = ['hidden', 'clip'].includes(getComputedStyle(a).overflowX) && a.getBoundingClientRect().right <= innerWidth + 1 && a !== document.documentElement && a !== document.body;
            if (!clipped && r.width && r.height && r.right > innerWidth + 1 && r.left < innerWidth) out.push(`${el.tagName.toLowerCase()}.${String(el.className).split(' ')[0]} to ${Math.round(r.right)}`);
          }
          return out;
        });
        if (wide.length) fail(tag, `past the right edge (${innerWidthOf(size)}px): ${wide.slice(0, 4).join('; ')}`);
        // No word cut off inside a control (an ellipsis, or text past the control's edge).
        const cut = await page.evaluate(clippedWords);
        if (cut.length) fail(tag, `words cut off: ${cut.slice(0, 6).join('; ')}`);
        // The bar and the quick bar leave the page room: one bar row (48 px) lying down, two upright
        // at most, and together never more than 40% of the height.
        const chrome = await page.evaluate(() => {
          const h = (sel) => document.querySelector(sel)?.getBoundingClientRect().height ?? 0;
          return { bar: h('.rb'), quick: h('[role="toolbar"][data-quickbar="phone"]') };
        });
        if (size.w > size.h && chrome.bar > 48.5) fail(tag, `the bar is ${chrome.bar.toFixed(1)}px tall lying down (one row is 48 at most)`);
        if (chrome.bar > 100.5) fail(tag, `the bar is ${chrome.bar.toFixed(1)}px tall (two rows, 8 px apart, are 100 at most)`);
        if (chrome.bar + chrome.quick > size.h * 0.4) fail(tag, `the bar and the quick bar take ${Math.round(chrome.bar + chrome.quick)} of ${size.h}px`);
        if (!s.pairing) {
          const html = await page.content();
          if (/Fullscreen|Close<|Drag here/.test(html)) fail(tag, 'window controls on the paired page');
          if (/>\s*Start\s*</.test(html)) fail(tag, 'a Start button on the paired page');
          if (/USER\.cfg|Setup steps|Open Settings/.test(html)) fail(tag, "the PC's setup steps on the paired page");
        }
        // The PC starts the stream by itself for a device (LAN view holds it); if it stays
        // stopped, the standby points to the Live telemetry page on the PC.
        if (s.id === 'stopped' && !/starts it by itself[^<]*open Live telemetry on the PC/.test(await page.content())) fail(tag, 'the stopped standby does not point to the PC');
        if (s.id === 'reconnecting') {
          const html = await page.content();
          if (!/Trying again/.test(html) || !/Reconnecting/.test(html)) fail(tag, 'no reconnect banner and badge');
        }
        if (s.id === 'removed' && !/Removed on the PC/.test(await page.content())) fail(tag, 'no "Removed on the PC" screen');
        if (s.text && !s.text.test(await page.content())) fail(tag, `missing ${s.text}`);
        if (s.foot) {
          const first = await page.evaluate(() => document.querySelector('#td-panel-actions .ap-flow > *')?.getAttribute('aria-label') ?? '');
          if (first !== 'On foot') fail(tag, `on foot the Actions page starts with "${first}"`);
        }
        if (s.actions) {
          const tab = await page.locator('#td-tab-actions').count();
          const buttons = await page.locator('#td-panel-actions section[aria-label] button').count();
          const enabled = await page.locator('#td-panel-actions section[aria-label] button:not([disabled])').count();
          if (s.actions === 'none' && (tab || buttons)) fail(tag, 'an Actions tab or button for a device not allowed');
          if (s.actions !== 'none' && !tab) fail(tag, 'no Actions tab for an allowed device');
          if (s.actions === 'ready' && !enabled) fail(tag, 'no pressable action');
          if (s.actions === 'off' && buttons) fail(tag, 'an action button while actions cannot go through');
          if (s.actions === 'off' && !(await page.locator('#td-panel-actions [role="status"]').count())) fail(tag, 'no reason shown');
          if (s.actions === 'none' && (await page.locator('#td-panel-actions').count())) fail(tag, 'the Actions page stays open for a device not allowed');
          // The quick bar: this device's own, only while the PC lets it press, and not on the
          // Actions page (which holds every button of it already; `quickbar` renders it).
          const bar = await page.locator('[role="toolbar"][data-quickbar="phone"]').count();
          if (s.actions === 'none' && bar) fail(tag, 'a quick bar for a device not allowed');
          if (s.actions !== 'none' && bar) fail(tag, 'the quick bar shows on the Actions page');
          // Dangerous actions are named, inert, never pressable here.
          if (s.actions === 'ready') {
            const pcOnly = page.locator('#td-panel-actions section[aria-label="Pressed on the PC only"] [data-action-btn]');
            if (!(await pcOnly.count())) fail(tag, 'the PC-only actions are not shown');
            else if ((await pcOnly.first().getAttribute('aria-disabled')) !== 'true' || !/On the PC only/.test((await pcOnly.first().textContent()) ?? '')) fail(tag, 'a PC-only action is not inert with its reason');
            // Its reason readable on a phone in daylight: 4.5:1 and at least 12 px.
            const sc = await page.evaluate(subContrast, '#td-panel-actions');
            if (sc.min < 4.5) fail(tag, `a button's second line at ${sc.min.toFixed(2)}:1 ("${sc.where}")`);
            if (sc.minPx < 12) fail(tag, `a button's second line at ${sc.minPx}px`);
          }
        }
        if (s.cockpit) {
          const n = await page.locator('[data-cockpit-btn]').count();
          if (s.cockpit === 'off' && n) fail(tag, `${n} cockpit buttons on a device not allowed to press`);
          if (s.cockpit === 'on') {
            if (n < 8) fail(tag, `only ${n} cockpit buttons`);
            for (const k of ['power', 'thrusters', 'qdrive']) {
              const b = page.locator(`[data-cockpit-btn="${k}"].lens`).first();
              if (!(await b.count())) {
                fail(tag, `no ${k} lens`);
                continue;
              }
              if ((await b.getAttribute('aria-disabled')) !== 'true' || !/On the PC only/.test((await b.textContent()) ?? '')) fail(tag, `the ${k} lens is not inert with "On the PC only"`);
            }
            if ((await page.locator('[data-cockpit-btn="weapons"].lens').first().getAttribute('aria-disabled')) === 'true') fail(tag, 'WPN is inert on an allowed device');
            const sc = await page.evaluate(subContrast, '.ck-strip');
            if (sc.min < 4.5) fail(tag, `a cockpit button's reason at ${sc.min.toFixed(2)}:1 ("${sc.where}")`);
            if (sc.minPx < 12) fail(tag, `a cockpit button's reason at ${sc.minPx}px`);
          }
          if (s.cockpit === 'foot') {
            // The on-foot lenses: at least 2 per row, all one size, tap only (no hold sent).
            const lens = await page.evaluate(() => {
              const bs = [...document.querySelectorAll('.foot-pad [data-action]')].map((b) => b.getBoundingClientRect());
              return { n: bs.length, cols: new Set(bs.map((r) => Math.round(r.top))).size ? bs.filter((r) => Math.round(r.top) === Math.round(bs[0]?.top)).length : 0, w: new Set(bs.map((r) => Math.round(r.width))).size, h: new Set(bs.map((r) => Math.round(r.height))).size };
            });
            if (lens.n !== 6) fail(tag, `${lens.n} on-foot controls, not 6`);
            if (lens.cols < 2) fail(tag, `the on-foot controls are ${lens.cols} per row`);
            if (lens.w > 1 || lens.h > 1) fail(tag, 'the on-foot controls are not one size');
            // A tap on Flashlight sends once, with no hold.
            await page.evaluate(() => (window.__remoteSent = []));
            const fl = page.locator('.foot-pad [data-action="toggle_flashlight"]').first();
            await fl.scrollIntoViewIfNeeded();
            await fl.tap();
            await page.waitForTimeout(500);
            const sent = await page.evaluate(() => window.__remoteSent ?? null);
            if (sent !== null && sent.length !== 1) fail(tag, `a tap on Flashlight sent ${sent.length} presses`);
          }
          if (s.cockpit === 'stale') {
            // The PC is gone: nothing presses, and the muted lenses still read at 4.5:1.
            const live = await page.locator('[data-cockpit-btn]:not([aria-disabled="true"])').count();
            if (live) fail(tag, `${live} cockpit buttons pressable with the link lost`);
            const lc = await page.evaluate(subContrast, ['.ck-stale', '.lens span:not(.lamp-hatch)']);
            if (lc.min < 4.5) fail(tag, `a stale lens's words at ${lc.min.toFixed(2)}:1 ("${lc.where}")`);
          }
          // No word runs past its control's edge (a lens word, a badge, a plate).
          const clip = await page.evaluate(() => {
            const out = [];
            for (const b of document.querySelectorAll('[data-cockpit-btn]')) {
              const r = b.getBoundingClientRect();
              if (!r.width) continue;
              for (const sp of b.querySelectorAll('span')) {
                if (sp.classList.contains('sr-only') || !sp.textContent.trim() || sp.children.length) continue;
                const q = sp.getBoundingClientRect();
                if (q.width && (q.right > r.right + 1 || q.left < r.left - 1)) out.push(`${b.dataset.cockpitBtn}: "${sp.textContent.trim()}"`);
              }
            }
            return out;
          });
          if (clip.length) fail(tag, `words past their control's edge: ${clip.slice(0, 6).join('; ')}`);
        }
        if (s.fill) {
          const offer = page.locator('[data-fill-offer]');
          const large = size.w >= 1200 && size.w > size.h;
          if ((await offer.count()) !== (large ? 1 : 0)) fail(tag, large ? 'no offer to fill this screen' : 'the offer to fill the screen on a small one');
          else if (large) {
            await offer.getByRole('button', { name: 'Fill this screen' }).tap();
            await page.locator('[data-remote-screen="builtin-design-dashboard"]').waitFor({ timeout: 5000 }).catch(() => fail(tag, 'Fill this screen opened nothing'));
            await page.waitForTimeout(400);
            await page.screenshot({ path: `${OUT}/${tag}-filled.png` });
            // Back twice (the list, then Cockpit): a screen was opened here, so it is not offered again.
            await page.getByRole('button', { name: 'Back to the list of screens' }).tap();
            await page.locator('#td-tab-cockpit').tap();
            await page.waitForTimeout(200);
            if (await offer.count()) fail(tag, 'the offer comes back after a screen was opened');
          }
        }
        if (s.screen) {
          const v = await page.evaluate(() => {
            const el = document.querySelector('[data-remote-screen]');
            if (!el) return null;
            // What a player would have to scroll to: the page, or a box with a scroll of its own.
            const boxes = [document.documentElement, ...document.querySelectorAll('.remote-root, .remote-root *')];
            const scrolls = boxes.filter((b) => b.scrollHeight > b.clientHeight + 1 && (b === document.documentElement || ['auto', 'scroll'].includes(getComputedStyle(b).overflowY)));
            const r = el.getBoundingClientRect();
            return { bottom: r.bottom, right: r.right, scrolls: scrolls.map((b) => `${b.tagName.toLowerCase()}.${String(b.className).split(' ')[0]}`) };
          });
          if (!v) fail(tag, 'the screen is not open');
          else if (v.scrolls.length) fail(tag, `scrolls: ${v.scrolls.slice(0, 4).join('; ')}`);
          else if (Math.abs(v.bottom - size.h) > 2 || Math.abs(v.right - size.w) > 2) fail(tag, `does not fill the window: ends at ${Math.round(v.right)}x${Math.round(v.bottom)}`);
        }
        if (s.device && !/Forget this device/.test(await page.content())) fail(tag, 'no "Forget this device"');
        if (s.alerts && !(s.alerts === 'warn' ? /Quantum fuel below/ : /Shields down/).test(alertSeen.html)) fail(tag, 'no alert banner');
        // The edge frame: the alert's colour, out of the flow, never taking a touch.
        if (s.alerts) {
          const af = alertSeen.af;
          const want = s.alerts === 'warn' ? 'warn' : 'critical';
          if (!af) fail(tag, 'no edge frame with the alert');
          else if (af.sev !== want || af.pos !== 'fixed' || af.pe !== 'none' || af.w !== '5px' || af.hidden !== 'true') fail(tag, `edge frame ${JSON.stringify(af)}`);
        }
        // "Full screen": on every paired screen of a browser that has it, labelled and pressed-state.
        if (!s.pairing && !s.removed) {
          const fs = await page.evaluate(() => {
            const b = document.querySelector('[data-fullscreen]');
            return b ? { label: b.getAttribute('aria-label'), pressed: b.getAttribute('aria-pressed') } : null;
          });
          if (s.noFs && fs) fail(tag, 'a Full screen button without the Fullscreen API');
          if (!s.noFs && (!fs || fs.label !== 'Full screen' || fs.pressed !== 'false')) fail(tag, `Full screen button ${JSON.stringify(fs)}`);
        }
        // The standby's link diagram: decorative, by the reason (lib/linkDiagram.ts).
        const DIAGRAM = { stopped: 'filled-dashed-hollow', 'stopped-no-line': 'filled-broken-hollow', 'stopped-start-failed': 'filled-broken-hollow', reconnecting: 'hollow-broken-hollow' };
        if (DIAGRAM[s.id]) {
          const d = await page.evaluate(() => [...document.querySelectorAll('[data-link-diagram]')].map((e) => [e.getAttribute('data-link-diagram'), e.getAttribute('aria-hidden')]));
          if (d.length !== 1 || d[0][0] !== DIAGRAM[s.id] || d[0][1] !== 'true') fail(tag, `link diagram ${JSON.stringify(d)}, want ${DIAGRAM[s.id]}`);
        }
        await page.close();
      }
      await ctx.close();
    }
  }

  // Behaviour: tabs by tap on a phone.
  if (wanted('behaviour')) {
    const ctx = await browser.newContext({ viewport: { width: 390, height: 844 }, deviceScaleFactor: 3, hasTouch: true, isMobile: true, colorScheme: 'dark' });
    const page = await ctx.newPage();
    await page.goto(`${BASE}remote.html?backend=mock&state=ready&telemetry=missions`);
    await page.locator('.remote-root [role="tab"]').first().waitFor();
    await page.waitForTimeout(800);
    const selected = () => page.evaluate(() => document.querySelector('[role="tab"][aria-selected="true"]')?.id ?? '');
    for (const p of ['missions', 'session', 'cockpit']) {
      await page.locator(`#td-tab-${p}`).tap();
      await page.waitForTimeout(1200);
      if ((await selected()) !== `td-tab-${p}`) fail('behaviour', `a tap on ${p} did not select it`);
    }
    const prevented = await page.evaluate(() => {
      const ev = new MouseEvent('contextmenu', { bubbles: true, cancelable: true });
      (document.querySelector('.remote-root main') || document.body).dispatchEvent(ev);
      return ev.defaultPrevented;
    });
    if (!prevented) fail('behaviour', 'the context menu is not prevented');
    // Full screen: a tap enters it (or, refused, leaves a short note), never a page error; the
    // label follows `fullscreenchange`.
    const fsErrors = [];
    page.on('pageerror', (e) => fsErrors.push(String(e)));
    await page.locator('[data-fullscreen]').tap();
    await page.waitForTimeout(500);
    const fsNow = await page.evaluate(() => ({ full: !!document.fullscreenElement, pressed: document.querySelector('[data-fullscreen]')?.getAttribute('aria-pressed'), label: document.querySelector('[data-fullscreen]')?.getAttribute('aria-label'), note: document.querySelector('.rb [role="status"]')?.textContent ?? null }));
    if (fsNow.full && (fsNow.pressed !== 'true' || fsNow.label !== 'Exit full screen')) fail('behaviour', `full screen on, button ${JSON.stringify(fsNow)}`);
    if (!fsNow.full && !fsNow.note) fail('behaviour', 'full screen neither opened nor said why');
    if (fsNow.full) {
      await page.locator('[data-fullscreen]').tap();
      await page.waitForTimeout(500);
      if ((await page.locator('[data-fullscreen]').getAttribute('aria-pressed')) !== 'false') fail('behaviour', 'leaving full screen did not reset the button');
    }
    // A refused request: swallowed, with the note.
    await page.evaluate(() => (Element.prototype.requestFullscreen = () => Promise.reject(new TypeError('refused'))));
    await page.locator('[data-fullscreen]').tap();
    await page.waitForTimeout(300);
    if (!/did not open/.test((await page.locator('.rb').textContent()) ?? '')) fail('behaviour', 'a refused full screen says nothing');
    // A failed exit (the page full screen, leaving rejected): it says it did not close.
    await page.evaluate(() => {
      Object.defineProperty(Document.prototype, 'fullscreenElement', { configurable: true, get: () => document.documentElement });
      Document.prototype.exitFullscreen = () => Promise.reject(new TypeError('refused'));
    });
    await page.locator('[data-fullscreen]').tap();
    await page.waitForTimeout(300);
    if (!/did not close/.test((await page.locator('.rb').textContent()) ?? '')) fail('behaviour', 'a failed exit from full screen does not say it did not close');
    if (fsErrors.length) fail('behaviour', `full screen page errors: ${fsErrors.join(' | ')}`);
    await ctx.close();
    // A press shows its answer; a dangerous one is not offered (pressed on the PC only).
    const c2 = await browser.newContext({ viewport: { width: 390, height: 844 }, deviceScaleFactor: 3, hasTouch: true, isMobile: true, colorScheme: 'dark' });
    const p2 = await c2.newPage();
    await p2.goto(`${BASE}remote.html?backend=mock&state=ready&telemetry=missions&actions=ready&view=actions`);
    const first = p2.locator('#td-panel-actions section[aria-label] button').first();
    await first.waitFor();
    await first.tap();
    await p2.waitForTimeout(300);
    if (!/SENT/.test(await p2.content())) fail('behaviour', 'a press shows no "SENT"');
    // A dangerous action is shown inert ("On the PC only") and a tap on it sends nothing.
    const pressable = await p2.locator('#td-panel-actions section[aria-label] [data-action-btn]:not([aria-disabled="true"])').allTextContents();
    if (pressable.some((l) => /self destruct|eject/i.test(l))) fail('behaviour', 'a dangerous action is pressable on a device');
    if (!/Pressed on the PC only/.test(await p2.content())) fail('behaviour', 'the PC-only actions are not named');
    const danger = p2.locator('#td-panel-actions section[aria-label="Pressed on the PC only"] [data-action-btn]').first();
    await p2.waitForTimeout(1600);
    await danger.tap({ force: true });
    await p2.waitForTimeout(400);
    if ((await danger.getAttribute('aria-busy')) === 'true' || /SENT/.test((await danger.textContent()) ?? '')) fail('behaviour', 'a tap on a PC-only action sent it');
    await p2.screenshot({ path: `${OUT}/behaviour-pc-only.png` });
    await c2.close();
  }

  // Moved from render-display.cjs (2026-12-29), whose window shows no pages of its own any more:
  // the page strip under a real finger, touches that must not press, the Actions page's grid and
  // unverified buttons, and the quick bar's set under a finger.
  if (wanted('swipe')) {
    const ctx = await browser.newContext({ viewport: { width: 390, height: 844 }, deviceScaleFactor: 3, hasTouch: true, isMobile: true, colorScheme: 'dark' });
    const page = await ctx.newPage();
    await page.goto(`${BASE}remote.html?backend=mock&state=ready&telemetry=missions`);
    await page.locator('.remote-root [role="tab"]').first().waitFor();
    await page.waitForTimeout(800);
    const selected = () => page.evaluate(() => document.querySelector('[role="tab"][aria-selected="true"]')?.id ?? '');
    // Touch events through CDP, not a scrollTo (a page that keeps the drag to itself passes a
    // scrollTo and fails a finger).
    const cdp = await ctx.newCDPSession(page);
    const swipe = async (from, to) => {
      const y = 500;
      await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x: from, y }] });
      for (let i = 1; i <= 20; i++) {
        await cdp.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [{ x: from + ((to - from) * i) / 20, y }] });
        await page.waitForTimeout(16);
      }
      await cdp.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
      await page.waitForTimeout(1500);
    };
    for (const [a, b, want] of [[330, 50, 'missions'], [330, 50, 'session'], [50, 330, 'missions']]) {
      await swipe(a, b);
      if ((await selected()) !== `td-tab-${want}`) fail('swipe', `a swipe from ${a} to ${b} selected ${await selected()}, not ${want}`);
    }
    if (!/remote\.html/.test(page.url())) fail('swipe', `a swipe navigated away: ${page.url()}`);
    // Only the shown page is in the Tab order, the others inert.
    const panels = await page.evaluate(() => [...document.querySelectorAll('.td-pages [role="tabpanel"]')].map((p) => [p.tabIndex, p.hasAttribute('inert')]));
    if (JSON.stringify(panels) !== JSON.stringify([[-1, true], [0, false], [-1, true]])) fail('swipe', `the pages' Tab order and inert: ${JSON.stringify(panels)}`);
    await ctx.close();
  }

  // Touch events alone (as WebKit may send a touch: no pointer events, so no pointercancel): a
  // swipe that starts on a cockpit button and travels inside it, and a still finger with a scroll
  // under it, send nothing; a still tap sends once.
  if (wanted('touch-press')) {
    const tag = 'touch-press';
    const ctx = await browser.newContext({ viewport: { width: 390, height: 844 }, deviceScaleFactor: 3, hasTouch: true, isMobile: true, reducedMotion: 'reduce' });
    const page = await ctx.newPage();
    await page.goto(`${BASE}remote.html?backend=mock&state=ready&theme=dark&telemetry=triggers&actions=ready`);
    await page.locator('#td-panel-cockpit button.cb-tap').first().waitFor({ timeout: 8000 }).catch(() => {});
    await page.waitForTimeout(2500);
    const r = await page.evaluate(async () => {
      const sleep = (ms) => new Promise((s) => setTimeout(s, ms));
      const el = [...document.querySelectorAll('#td-panel-cockpit button.cb-tap:not([aria-disabled])')].find((e) => e.getBoundingClientRect().width > 70);
      const strip = document.querySelector('.td-pages');
      if (!el || !strip) return { missing: true };
      const fire = (type, x, y, end) => {
        const t = new Touch({ identifier: 7, target: el, clientX: x, clientY: y });
        el.dispatchEvent(new TouchEvent(type, { bubbles: true, cancelable: type !== 'touchend', touches: end ? [] : [t], targetTouches: end ? [] : [t], changedTouches: [t] }));
      };
      const rect = el.getBoundingClientRect();
      const x0 = rect.right - 6;
      const y0 = rect.top + rect.height / 2;
      const sentNow = () => (window.__remoteSent ?? []).length;
      const n0 = sentNow();
      fire('touchstart', x0, y0);
      for (let i = 1; i <= 8; i++) {
        fire('touchmove', x0 - i * 7, y0);
        await sleep(16);
      }
      fire('touchend', x0 - 56, y0, true);
      await sleep(300);
      const swipe = sentNow() - n0;
      strip.scrollTo({ left: 0, behavior: 'instant' });
      await sleep(2000);
      const n1 = sentNow();
      fire('touchstart', x0, y0);
      strip.scrollBy({ left: 30, behavior: 'instant' });
      await sleep(50);
      fire('touchend', x0, y0, true);
      await sleep(300);
      const scrolled = sentNow() - n1;
      strip.scrollTo({ left: 0, behavior: 'instant' });
      await sleep(2000);
      const n2 = sentNow();
      fire('touchstart', x0, y0);
      await sleep(60);
      fire('touchend', x0, y0, true);
      await sleep(300);
      return { control: el.dataset.cockpitBtn, swipe, scrolled, tap: sentNow() - n2 };
    });
    if (r.missing) fail(tag, 'no tap control on the Cockpit page');
    else if (r.swipe !== 0 || r.scrolled !== 0 || r.tap !== 1) fail(tag, `presses sent: ${JSON.stringify(r)}, not 0, 0 and 1`);
    await ctx.close();
  }

  if (wanted('actions-grid')) {
    const tag = 'actions-grid';
    const ctx = await browser.newContext({ viewport: { width: 768, height: 1024 }, deviceScaleFactor: 2, hasTouch: true, isMobile: true, colorScheme: 'dark', reducedMotion: 'reduce' });
    const page = await ctx.newPage();
    await page.goto(`${BASE}remote.html?backend=mock&state=ready&theme=dark&telemetry=triggers&actions=ready&view=actions`);
    await page.locator('#td-panel-actions section[aria-label] button').first().waitFor();
    await page.waitForTimeout(2200);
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
    await page.screenshot({ path: `${OUT}/${tag}.png` });
    await ctx.close();
  }

  // By name only (about 40 s): the mock's walk goes from on foot into a ship at 15 s; a touch on
  // the quick bar every 3 s from 9 s to 27 s keeps "On foot", and it changes about 10 s after the last.
  if (filter && 'quickbar-walk'.includes(filter)) {
    const tag = 'quickbar-walk';
    const ctx = await browser.newContext({ viewport: { width: 1024, height: 768 }, deviceScaleFactor: 2, hasTouch: true, isMobile: true, colorScheme: 'dark', reducedMotion: 'reduce' });
    const page = await ctx.newPage();
    await page.addInitScript(() => localStorage.removeItem('starorg.cockpit.doc'));
    const start = Date.now();
    await page.goto(`${BASE}remote.html?backend=mock&state=ready&telemetry=triggers&actions=ready&context=walk`);
    const bar = page.locator('[role="toolbar"][data-quickbar="phone"]');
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

  // Two windows of one device (a PC with two monitors): each keeps its own page over a refresh.
  if (wanted('two-windows')) {
    const ctx = await browser.newContext({ viewport: { width: 1920, height: 945 }, colorScheme: 'dark' });
    const [left, right] = [await ctx.newPage(), await ctx.newPage()];
    const at = (page) => page.evaluate(() => document.querySelector('[role="tab"][aria-selected="true"]')?.id ?? '');
    const load = async (page) => {
      await page.goto(`${BASE}remote.html?backend=mock&state=ready&telemetry=missions`);
      await page.locator('.remote-root [role="tab"]').first().waitFor();
      await page.waitForTimeout(800);
    };
    for (const [page, tab] of [[left, 'missions'], [right, 'session']]) {
      await load(page);
      await page.locator(`#td-tab-${tab}`).click();
    }
    for (const [page, tab] of [[left, 'missions'], [right, 'session']]) {
      await load(page);
      if ((await at(page)) !== `td-tab-${tab}`) fail('two-windows', `a refresh opened ${await at(page)}, not ${tab}`);
    }
    await ctx.close();
  }

  // The quick bar on a device (docs/plans/specs/telemetry-interactive-cockpit.md, stage 1): pinned
  // under the pages, one scrolling row; a press goes pending at once, and a verified group whose
  // state does not move rolls back with "No change" (the demo PC answers every press OK).
  for (const size of SIZES) {
    for (const theme of ['dark', 'light']) {
      const tag = `${size.id}-quickbar-${theme}`;
      if (!wanted(tag)) continue;
      const ctx = await browser.newContext({ viewport: { width: size.w, height: size.h }, deviceScaleFactor: size.dpr, hasTouch: true, isMobile: size.mobile, colorScheme: theme, reducedMotion: 'reduce' });
      const page = await ctx.newPage();
      const errors = [];
      page.on('pageerror', (e) => errors.push(String(e)));
      await page.addInitScript(() => localStorage.removeItem('starorg.cockpit.doc'));
      await page.goto(`${BASE}remote.html?backend=mock&state=ready&theme=${theme}&telemetry=triggers&actions=ready`);
      const bar = page.locator('[role="toolbar"][data-quickbar="phone"]');
      await bar.locator('[data-action-btn]').first().waitFor();
      await page.waitForTimeout(1800);
      await page.screenshot({ path: `${OUT}/${tag}.png` });
      if (errors.length) fail(tag, `page errors: ${errors.join(' | ')}`);
      const over = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
      if (over > 1) fail(tag, `horizontal document overflow ${over}px`);
      const t = await page.evaluate(measureTargets);
      if (t.small.length) fail(tag, `controls under 44x44: ${t.small.join('; ')}`);
      if (t.close.length) fail(tag, `controls closer than 8px: ${t.close.slice(0, 6).join('; ')}`);
      const info = await bar.evaluate((tb) => {
        const btns = [...tb.querySelectorAll('[data-action-btn]')];
        const r = tb.getBoundingClientRect();
        return { n: btns.length, rows: new Set(btns.map((b) => Math.round(b.getBoundingClientRect().top))).size, inView: r.bottom <= innerHeight + 1 && r.top >= 0 };
      });
      if (!info.n) fail(tag, 'no buttons on the quick bar');
      // One row; two on a tall upright screen (a tablet held upright), never more.
      if (info.rows > (size.h > size.w && size.h >= 1000 ? 2 : 1)) fail(tag, `the quick bar wraps to ${info.rows} rows`);
      if (!info.inView) fail(tag, 'the quick bar is not in the window');
      if (size.id === 'phone-390x844') {
        const weapons = bar.locator('[data-action-btn]', { hasText: 'Weapons' }).first();
        await weapons.scrollIntoViewIfNeeded();
        await weapons.tap();
        await page.waitForTimeout(150);
        // Pending at once and still pending after the OK (Weapons does not move): aria-busy, not
        // only the answer's word.
        if ((await weapons.getAttribute('aria-busy')) !== 'true') fail(tag, 'a press is not pending at once');
        await page.screenshot({ path: `${OUT}/${tag}-pending.png` });
        await page.waitForTimeout(2900);
        await page.screenshot({ path: `${OUT}/${tag}-rollback.png` });
        if (!/No change/.test((await weapons.textContent()) ?? '')) fail(tag, `no rollback: ${(await weapons.textContent())?.trim()}`);
        if ((await weapons.getAttribute('aria-busy')) === 'true') fail(tag, 'still pending after the rollback');
        // The editor sheet, full width on a phone.
        await bar.getByRole('button', { name: /Edit bar/ }).tap();
        await page.getByRole('dialog').waitFor({ timeout: 3000 }).catch(() => fail(tag, 'Edit bar opened nothing'));
        await page.waitForTimeout(500);
        await page.screenshot({ path: `${OUT}/${tag}-editor.png` });
      }
      await ctx.close();
    }
  }

  // Behaviour: a QR link opened again in this tab (a new code from the PC) reaches it as a
  // fragment change; the page reads it, drops the fragment and pairs with it. Fake secrets only.
  if (wanted('behaviour')) {
    const crypto = require('crypto');
    const A = 'AAAAAAAAAAAAAAAAAAAAAA';
    const B = 'BBBBBBBBBBBBBBBBBBBBBA';
    const ctx = await browser.newContext({ viewport: { width: 390, height: 844 }, deviceScaleFactor: 3, hasTouch: true, isMobile: true, colorScheme: 'dark' });
    const page = await ctx.newPage();
    const sent = [];
    await page.route('**/api/pair', async (route) => {
      sent.push(JSON.parse(route.request().postData() || '{}'));
      await route.fulfill({ status: 403, contentType: 'application/json', body: JSON.stringify({ error: 'pairing_refused', reason: 'expired' }) });
    });
    const proofFor = (secret, b) => crypto.createHmac('sha256', Buffer.from(secret, 'base64url')).update(`pair|${b.nonce}|${b.name}`).digest('hex');
    // Typed-code mode first (no fragment), then a QR link arrives.
    await page.goto(`${BASE}remote.html?backend=mock&pair=1`);
    await page.getByText('Pairing code from the PC').waitFor();
    await page.evaluate((a) => (location.hash = `#q=${a}`), A);
    await page.getByText('The code came with the link you opened.').waitFor();
    if (new URL(page.url()).hash) fail('behaviour', 'the fragment stays in the address bar');
    await page.getByRole('button', { name: 'Pair' }).tap();
    await page.getByRole('alert').waitFor();
    if (sent.length !== 1 || sent[0].via !== 'qr' || sent[0].proof !== proofFor(A, sent[0])) fail('behaviour', 'the first link was not used');
    // A newer QR link while the refusal shows: the error goes, the next Pair uses it.
    await page.evaluate((b) => (location.hash = `#q=${b}`), B);
    await page.getByRole('alert').waitFor({ state: 'detached' });
    if (new URL(page.url()).hash) fail('behaviour', 'the second fragment stays in the address bar');
    await page.getByRole('button', { name: 'Pair' }).tap();
    await page.getByRole('alert').waitFor();
    if (sent.length !== 2 || sent[1].proof !== proofFor(B, sent[1])) fail('behaviour', 'the new link was not used');
    if (sent[1].proof === proofFor(A, sent[1])) fail('behaviour', 'paired with the old code');
    // A name with an emoji is sent as the PC stores it (no variation selector or joiner).
    await page.getByRole('textbox', { name: 'Name of this device' }).fill('Phone \u2764\ufe0f');
    await page.getByRole('button', { name: 'Pair' }).tap();
    await page.waitForTimeout(400);
    if (sent.length !== 3 || sent[2].name !== 'Phone \u2764') fail('behaviour', `the name was sent uncleaned: ${JSON.stringify(sent[2]?.name)}`);
    await ctx.close();
  }

  await browser.close();
  console.log(failures.length ? `${failures.length} check(s) failed` : 'all remote checks passed');
  process.exit(failures.length ? 1 : 0);
})();
