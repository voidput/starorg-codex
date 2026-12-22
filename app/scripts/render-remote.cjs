// Headless renders and touch checks of LAN view's paired page (remote.html; docs/plans/specs/
// telemetry-lan-view.md) against `vite preview` on the in-browser mock (`?backend=mock`: paired
// already, no PC): phones and tablets, upright and lying down, every state in dark and light,
// with touch on: the pages, "off", the stopped standby (and the PC's two reasons for not
// streaming, `&note=`), the reconnect banner, "Removed on the PC" and the pairing screen (and
// refusals, `&pair=refused&reason=..&via=..`). A behaviour pass checks that a QR link opened
// again in the open tab (a fragment change) is read: the address bar loses the fragment and the
// next Pair is signed with the new code. Never opens a socket to a PC (pairing requests are
// answered by the script).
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

const SIZES = [
  { id: 'phone-390x844', w: 390, h: 844, dpr: 3, mobile: true },
  { id: 'phone-844x390', w: 844, h: 390, dpr: 3, mobile: true },
  { id: 'tablet-820x1180', w: 820, h: 1180, dpr: 2, mobile: true },
  { id: 'tablet-1180x820', w: 1180, h: 820, dpr: 2, mobile: true },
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
];

const failures = [];
const fail = (tag, msg) => {
  failures.push(`${tag}: ${msg}`);
  console.log(`FAIL ${tag}: ${msg}`);
};

/** Every visible control in the display: size and the gap to its nearest neighbour. */
const measureTargets = () => {
  const root = document.querySelector('.remote-root');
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

(async () => {
  const browser = await chromium.launch(process.env.CHROMIUM_PATH ? { executablePath: process.env.CHROMIUM_PATH } : {});
  for (const size of SIZES) {
    for (const theme of ['dark', 'light']) {
      const ctx = await browser.newContext({ viewport: { width: size.w, height: size.h }, deviceScaleFactor: size.dpr, hasTouch: true, isMobile: size.mobile, colorScheme: theme, reducedMotion: 'reduce' });
      for (const s of STATES) {
        const tag = `${size.id}-${s.id}-${theme}`;
        if (!wanted(tag)) continue;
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
        await page.goto(`${BASE}remote.html?backend=mock&state=ready&theme=${theme}${s.q}`);
        await page.locator('.remote-root').waitFor();
        await page.waitForTimeout(s.pairing || s.removed || s.id === 'off' ? 600 : 1600);
        await page.screenshot({ path: `${OUT}/${tag}.png` });
        if (errors.length) fail(tag, `page errors: ${errors.join(' | ')}`);
        const over = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
        if (over > 1) fail(tag, `horizontal document overflow ${over}px`);
        const t = await page.evaluate(measureTargets);
        if (t.small.length) fail(tag, `controls under 44x44: ${t.small.join('; ')}`);
        if (t.close.length) fail(tag, `controls closer than 8px: ${t.close.slice(0, 6).join('; ')}`);
        const txt = await page.evaluate(smallestText);
        if (txt.min < 11.45) fail(tag, `text ${txt.min}px ("${txt.where}")`);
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
    await ctx.close();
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
