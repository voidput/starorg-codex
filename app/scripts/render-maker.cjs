// Headless renders of the ship maker theme (docs/plans/specs/maker-theme.md) against `vite
// preview` on the mock backend (`&maker=<id>`: Ship maker on Auto and a ship of that maker):
// the main window's Live telemetry page, the telemetry display window and LAN view's paired page,
// dark and light. Checks that the page says the maker (`data-maker` on <html>, none for
// `other`/`unknown`), that --primary is the maker's accent, that every frame draws its shape
// (and none without a styled maker), that Aegis and Mirai draw left and right differently, that
// the outer card's fill is not clipped, that a LOW gauge's frame is red, and no page error.
//
//   npm run build && npx vite preview --host 127.0.0.1 --port 4317
//   PLAYWRIGHT_CORE=/path/to/playwright-core [CHROMIUM_PATH=/path/to/chrome] node scripts/render-maker.cjs [filter]
//
// `filter` is plain text, not a pattern: only renders whose tag (`main-drake-dark`) contains it.
// Writes PNGs to ../.tmp/renders/maker (RENDER_DIR overrides); exits non-zero when a check fails.
const { chromium } = require(process.env.PLAYWRIGHT_CORE || 'playwright-core');
const fs = require('fs');
const path = require('path');
const OUT = (process.env.RENDER_DIR || path.resolve(__dirname, '../../.tmp/renders')) + '/maker';
const BASE = process.env.BASE_URL || 'http://127.0.0.1:4317/';
const filter = process.argv[2] || '';
const wanted = (tag) => !filter || tag.includes(filter);
fs.mkdirSync(OUT, { recursive: true });

const MAKERS = (process.env.MAKERS || 'aegis,anvil,drake,esperia,gatac,kruger,mirai,origin,rsi,misc,unknown').split(',');
const STYLED = new Set(['aegis', 'anvil', 'drake', 'esperia', 'gatac', 'kruger', 'mirai', 'origin', 'rsi', 'misc']);
const VIEWS = [
  { id: 'main', url: (m, t) => `${BASE}?backend=mock&state=ready&screen=telemetry&telemetry=missions&maker=${m}&theme=${t}`, viewport: { width: 1440, height: 900 }, dpr: 1, ready: 'section[aria-label="Cockpit"]' },
  { id: 'display', url: (m, t) => `${BASE}?window=display&backend=mock&state=ready&telemetry=missions&maker=${m}&theme=${t}`, viewport: { width: 1707, height: 480 }, dpr: 1.5, ready: '.td-root' },
  { id: 'remote', url: (m, t) => `${BASE}remote.html?backend=mock&state=ready&telemetry=missions&maker=${m}&theme=${t}`, viewport: { width: 390, height: 844 }, dpr: 2, ready: '.remote-root', mobile: true },
];

const failures = [];
const fail = (tag, msg) => {
  failures.push(`${tag}: ${msg}`);
  console.log(`FAIL ${tag}: ${msg}`);
};

(async () => {
  const browser = await chromium.launch(process.env.CHROMIUM_PATH ? { executablePath: process.env.CHROMIUM_PATH } : {});
  for (const view of VIEWS) {
    for (const maker of MAKERS) {
      for (const theme of ['dark', 'light']) {
        const tag = `${view.id}-${maker}-${theme}`;
        if (!wanted(tag)) continue;
        const ctx = await browser.newContext({ viewport: view.viewport, deviceScaleFactor: view.dpr, hasTouch: !!view.mobile, isMobile: !!view.mobile, colorScheme: theme, reducedMotion: 'reduce' });
        const page = await ctx.newPage();
        const errors = [];
        page.on('pageerror', (e) => errors.push(String(e)));
        await page.goto(view.url(maker, theme));
        await page.locator(view.ready).first().waitFor();
        // Frames come every 100 ms; the cockpit shows the ship after the first few.
        await page.waitForTimeout(2000);
        const got = await page.evaluate(() => ({
          maker: document.documentElement.dataset.maker ?? null,
          border: document.documentElement.dataset.makerBorder ?? null,
          primary: getComputedStyle(document.documentElement).getPropertyValue('--primary').trim(),
          accent: getComputedStyle(document.documentElement).getPropertyValue('--maker-accent').trim(),
        }));
        const want = STYLED.has(maker) ? maker : null;
        if (got.maker !== want) fail(tag, `data-maker ${got.maker}, want ${want}`);
        if (want && got.primary.toLowerCase() !== got.accent.toLowerCase()) fail(tag, `--primary ${got.primary} is not the maker accent ${got.accent}`);
        // The frames themselves: drawn (styled) or untouched (unknown), position-aware, the card's
        // fill never clipped, and a LOW gauge's frame red.
        const frames = await page.evaluate(() => {
          const els = [...document.querySelectorAll('.maker-frame')];
          const after = (el) => getComputedStyle(el, '::after');
          const shape = (el) => { const a = after(el); return [a.backgroundImage, a.backgroundPosition, a.backgroundSize, getComputedStyle(el).clipPath].join('|'); };
          const byPos = (pos) => els.find((el) => el.dataset.makerPos === pos && !el.classList.contains('maker-card'));
          const card = document.querySelector('.maker-card');
          const gauge = els.find((el) => !el.classList.contains('maker-card'));
          let low = null;
          if (gauge) {
            gauge.setAttribute('data-low', '');
            low = { c: getComputedStyle(gauge).getPropertyValue('--c').trim(), destructive: getComputedStyle(gauge).getPropertyValue('--destructive').trim() };
            gauge.removeAttribute('data-low');
          }
          return {
            n: els.length,
            drawn: els.filter((el) => after(el).content !== 'none' && (after(el).backgroundImage !== 'none' || parseFloat(after(el).borderLeftWidth) > 0)).length,
            ownBorder: els.filter((el) => !el.dataset.low && getComputedStyle(el).borderTopColor !== 'rgba(0, 0, 0, 0)').length,
            left: byPos('left') ? shape(byPos('left')) : null,
            right: byPos('right') ? shape(byPos('right')) : null,
            cardClip: card ? getComputedStyle(card).clipPath : null,
            low,
          };
        });
        if (!frames.n) fail(tag, 'no maker-frame on the page');
        if (want) {
          if (frames.drawn !== frames.n) fail(tag, `${frames.n - frames.drawn} of ${frames.n} frames draw nothing`);
          if (frames.ownBorder) fail(tag, `${frames.ownBorder} frames keep their own border colour`);
          if (['rail', 'slant'].includes(got.border) && frames.left && frames.right && frames.left === frames.right) fail(tag, `${got.border}: the left and right frames are drawn the same`);
          if (frames.cardClip && frames.cardClip !== 'none') fail(tag, `the card's fill is clipped: ${frames.cardClip}`);
          if (frames.low && frames.low.c !== frames.low.destructive) fail(tag, `a LOW frame is ${frames.low.c}, not the destructive ${frames.low.destructive}`);
        } else if (frames.drawn) fail(tag, `${frames.drawn} frames drawn without a styled maker`);
        await page.screenshot({ path: `${OUT}/${tag}.png` });
        // The whole cockpit card too, on the main window (taller than the window).
        if (view.id === 'main') await page.locator('section[aria-label="Cockpit"]').first().screenshot({ path: `${OUT}/${tag}-cockpit.png` });
        console.log(`${tag}: maker=${got.maker} border=${got.border} primary=${got.primary}`);
        if (errors.length) fail(tag, `page errors: ${errors.join(' | ')}`);
        await ctx.close();
      }
    }
  }
  await browser.close();
  if (failures.length) {
    console.log(`\n${failures.length} failure(s)`);
    process.exit(1);
  }
  console.log('\nall maker renders passed');
})();
