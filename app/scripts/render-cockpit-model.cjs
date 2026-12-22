// Headless renders of the cockpit's "Ship model" card (docs/plans/specs/cockpit-ship-model.md) on
// the mock backend: the Live telemetry page in a ship, the card closed (the default) and open
// with the ship's Print shell in 3D (reduced motion, and with motion: Rotate on and off) (`&ship=SYN_Ship_003`, a mock record with a model; the
// sample's MOCK_Gladius has none: "No model"), dark and light, at 1024x700 and 1280x800. WebGL
// through SwiftShader. Writes PNGs to .tmp/renders/cockpit-model/. Never opens a window. Also
// checks that the view's chunk and three.js are not fetched while the card is closed.
// Run against `vite preview`: BASE_URL=http://127.0.0.1:4317/ node scripts/render-cockpit-model.cjs [filter]
const { chromium } = require(process.env.PLAYWRIGHT_CORE || 'playwright-core');
const OUT = (process.env.RENDER_DIR || require('path').resolve(__dirname, '../../.tmp/renders')) + '/cockpit-model';
const BASE = process.env.BASE_URL || 'http://127.0.0.1:4317/';
// A plain substring filter on the shot name (no pattern built from the command line).
const only = process.argv[2] || null;
require('fs').mkdirSync(OUT, { recursive: true });

const KEY = 'starorg.cockpit.shipModel.open';
/** Start the stream (the standby's Start) and wait for the in-ship body. */
const inShip = async (p) => {
  const start = p.getByRole('button', { name: 'Start' });
  // The standby can turn into the cockpit between the check and the click: then nothing to press.
  if (await start.count()) await start.first().click({ timeout: 3000 }).catch(() => {});
  await p.locator('[data-ship-model-card]').waitFor();
};
const scrollToCard = (p) =>
  p.evaluate(() => {
    const m = document.getElementById('main');
    const c = document.querySelector('[data-ship-model-card]');
    if (!m || !c) return;
    // Below the page's sticky bars (the tab strip), not just the scroller's top edge.
    let top = m.getBoundingClientRect().top;
    for (const el of m.querySelectorAll('*')) {
      const st = getComputedStyle(el).position;
      if ((st === 'sticky' || st === 'fixed') && !el.contains(c)) top = Math.max(top, el.getBoundingClientRect().bottom);
    }
    m.scrollTop += c.getBoundingClientRect().top - top - 12;
  });

/**
 * The scene draws only on change; headless SwiftShader leaves a stale band in the canvas after a
 * scroll or a repaint over it until the next draw. A one-pixel wheel step redraws it.
 */
const redraw = async (p) => {
  const v = await p.locator('[data-ship-model] canvas').boundingBox();
  if (!v) return;
  await p.mouse.move(v.x + v.width / 2, v.y + v.height / 2);
  await p.mouse.wheel(0, 1);
  await p.mouse.move(0, 0);
  await p.waitForTimeout(200);
};
/** Open the card on the mock model and wait for it to be shown (the mock exports on Load first). */
const openReady = async (p) => {
  await inShip(p);
  const load = p.locator('[data-ship-model-load]');
  await Promise.race([load.waitFor(), p.locator('[data-ship-model][data-phase="ready"]').waitFor()]);
  if (await load.count()) await load.click();
  await p.locator('[data-ship-model][data-phase="ready"]').waitFor();
  await scrollToCard(p);
  await redraw(p);
};
/** The open header must be on screen (chevron turned, "Ship model", the ship's name). */
const headerShown = async (p) => {
  // Hit-test the header's middle: a sticky bar over it fails, as does being scrolled away.
  const seen = await p.evaluate(() => {
    const h = document.querySelector('[data-ship-model-card] h3');
    if (!h) return false;
    const r = h.getBoundingClientRect();
    const hit = document.elementFromPoint(r.left + 40, r.top + r.height / 2);
    return !!hit && h.contains(hit);
  });
  if (!seen) throw new Error('open header not on screen');
  if ((await p.locator('[data-ship-model-card] h3 button').getAttribute('aria-expanded')) !== 'true') throw new Error('header not expanded');
};

// [name, url extra, open, prep, reduced motion]
const shots = [
  // Closed (default): one row, nothing loaded.
  ['closed', '&ship=SYN_Ship_003', false, async (p) => {
    await inShip(p);
    await scrollToCard(p);
  }],
  // Open, reduced motion: no Rotate toggle, only Reset view.
  ['open', '&ship=SYN_Ship_003', true, async (p) => {
    await openReady(p);
    await headerShown(p);
    if (await p.locator('[data-ship-model-rotate]').count()) throw new Error('Rotate shown with reduced motion');
  }, true],
  // Open with motion: the Rotate toggle pressed (turning).
  ['spin', '&ship=SYN_Ship_003', true, async (p) => {
    await openReady(p);
    await headerShown(p);
    const rot = p.locator('[data-ship-model-rotate]');
    await rot.waitFor();
    if ((await rot.getAttribute('aria-pressed')) !== 'true') throw new Error('Rotate not pressed by default');
  }, false],
  // Rotate switched off: the outline state.
  ['spinoff', '&ship=SYN_Ship_003', true, async (p) => {
    await openReady(p);
    const rot = p.locator('[data-ship-model-rotate]');
    await rot.click();
    if ((await rot.getAttribute('aria-pressed')) !== 'false') throw new Error('Rotate still pressed after a click');
    await redraw(p);
  }, false],
  // The sample's ship has no model record.
  ['nomodel', '', true, async (p) => {
    await inShip(p);
    await p.locator('[data-ship-model-problem]').waitFor();
    await scrollToCard(p);
  }],
];

const GL = ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist'];

(async () => {
  const browser = await chromium.launch({ headless: true, args: GL });
  const errors = [];
  const overflow = [];
  // Closed card: neither the view's chunk nor three.js is fetched.
  {
    const ctx = await browser.newContext({ viewport: { width: 1280, height: 800 } });
    const page = await ctx.newPage();
    const chunks = [];
    page.on('request', (r) => /(ShipModelView|modelscene)-.*\.js/.test(r.url()) && chunks.push(r.url()));
    await page.goto(`${BASE}?state=ready&screen=telemetry&delay=0&dev=1&telemetry=on&ship=SYN_Ship_003`);
    await page.waitForSelector('#page-title');
    await inShip(page);
    await page.waitForTimeout(500);
    if (chunks.length) errors.push(`lazy: fetched while closed: ${chunks.join(', ')}`);
    await page.getByRole('button', { name: /Ship model/ }).click();
    await page.locator('[data-ship-model]').waitFor();
    if (!chunks.length) errors.push('lazy: no separate view chunk was fetched on open');
    if ((await page.evaluate((k) => localStorage.getItem(k), KEY)) !== '1') errors.push('open state not remembered');
    await ctx.close();
  }
  const sizes = process.env.SIZES ? process.env.SIZES.split(',').map((s) => s.split('x').map(Number)) : [[1024, 700], [1280, 800]];
  for (const [w, h] of sizes) {
    for (const theme of ['dark', 'light']) {
      const ctxs = {
        reduce: await browser.newContext({ viewport: { width: w, height: h }, colorScheme: theme, reducedMotion: 'reduce' }),
        motion: await browser.newContext({ viewport: { width: w, height: h }, colorScheme: theme, reducedMotion: 'no-preference' }),
      };
      for (const [name, extra, open, prep, reduced = true] of shots) {
        if (only && !name.includes(only)) continue;
        const page = await ctxs[reduced ? 'reduce' : 'motion'].newPage();
        page.setDefaultTimeout(12000);
        await page.addInitScript(([k, o]) => localStorage.setItem(k, o ? '1' : '0'), [KEY, open]);
        const tag = `${name}-${theme}-${w}x${h}`;
        page.on('pageerror', (e) => errors.push(`${tag}: ${e.message}`));
        page.on('console', (m) => m.type() === 'error' && errors.push(`${tag} console: ${m.text()}`));
        await page.goto(`${BASE}?state=ready&screen=telemetry&theme=${theme}&delay=0&dev=1&telemetry=on${extra}`);
        await page.waitForSelector('#page-title');
        try {
          await prep(page);
        } catch (e) {
          errors.push(`${tag}: prep failed: ${e.message.split('\n')[0]}`);
        }
        await page.waitForTimeout(400);
        const o = await page.evaluate(() => {
          const m = document.getElementById('main');
          return { doc: document.documentElement.scrollWidth - innerWidth, main: m ? m.scrollWidth - m.clientWidth : 0 };
        });
        if (o.doc > 0 || o.main > 0) overflow.push(`${tag}: doc+${o.doc} main+${o.main}`);
        await page.screenshot({ path: `${OUT}/${tag}.png` });
        await page.close();
      }
      await ctxs.reduce.close();
      await ctxs.motion.close();
    }
  }
  await browser.close();
  console.log(errors.length ? errors.join('\n') : 'no page errors');
  console.log(overflow.length ? 'overflow:\n' + overflow.join('\n') : 'no overflow');
  if (errors.length) process.exitCode = 1;
})().catch((e) => {
  console.error(e);
  process.exit(1);
});
