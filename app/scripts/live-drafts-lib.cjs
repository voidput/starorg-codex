// Shared by render-live-drafts.cjs and keyboard-live-drafts.cjs: the project's own Vite on a free
// port, a headless Chromium through playwright-core, and the mock's assistant (`__designDrafts`).
// PLAYWRIGHT_CORE names playwright-core, CHROMIUM_PATH the browser; BASE_URL a server that runs already.
const { spawn } = require('node:child_process');
const net = require('node:net');
const { join, resolve } = require('node:path');
const { chromium } = require(process.env.PLAYWRIGHT_CORE || 'playwright-core');

const app = resolve(__dirname, '..');
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const freePort = () => new Promise((ok) => { const s = net.createServer().listen(0, '127.0.0.1', () => { const { port } = s.address(); s.close(() => ok(port)); }); });

async function start() {
  let server = null;
  let base = process.env.BASE_URL;
  if (!base) {
    const port = await freePort();
    server = spawn(process.execPath, [join(app, 'node_modules/vite/bin/vite.js'), '--port', String(port), '--strictPort', '--host', '127.0.0.1'], { cwd: app, stdio: 'ignore' });
    base = `http://127.0.0.1:${port}/`;
    for (let i = 0; ; i++) {
      if (await fetch(base).then((r) => r.ok).catch(() => false)) break;
      if (i > 300) throw new Error('Vite did not start');
      await wait(100);
    }
  }
  const browser = await chromium.launch({ headless: true, executablePath: process.env.CHROMIUM_PATH || undefined });
  return {
    base,
    browser,
    stop: async () => {
      await browser.close();
      server?.kill();
    },
  };
}

/** A page of the app on the Cockpits screen with a draft. */
async function openPage(s, query, { w = 1280, h = 860, light = false, reduced = false, touch = false } = {}) {
  const ctx = await s.browser.newContext({ viewport: { width: w, height: h }, reducedMotion: reduced ? 'reduce' : 'no-preference', hasTouch: touch });
  await ctx.grantPermissions(['clipboard-read', 'clipboard-write']);
  const page = await ctx.newPage();
  page.setDefaultTimeout(10_000);
  page.problems = [];
  page.on('pageerror', (e) => page.problems.push(e.stack ?? e.message));
  page.on('console', (m) => m.type() === 'error' && page.problems.push(m.text()));
  await page.goto(`${s.base}?backend=mock&state=ready&delay=0&theme=${light ? 'light' : 'dark'}&telemetry=on&screen=tele-screens&${query}`, { timeout: 90_000 });
  return page;
}
const openLive = async (page) => {
  await page.getByRole('button', { name: 'Open live view' }).first().click({ timeout: 90_000 });
  await page.locator('[data-draft-workspace]').waitFor();
  await page.locator('[data-draft-drawn] .cp').first().waitFor();
  await page.waitForTimeout(250);
};
/** The assistant hands in the next round: `f` (source of a function) changes the document it is given. */
const round = (page, f = (d) => d, i = 0) =>
  page.evaluate(
    ([src, n]) => {
      const m = globalThis.__designDrafts;
      const d = m.handlers.design_drafts_get().drafts[n];
      const doc = structuredClone(d.document);
      m.round(d.id, new Function(`return (${src})`)()(doc) ?? doc);
    },
    [f.toString(), i],
  );
const drawn = (page) => page.locator('[data-draft-drawn]').getAttribute('data-draft-drawn').then(Number);
const drawnIs = (page, n) => page.locator(`[data-draft-drawn="${n}"]`).waitFor();
const mock = (page, f, ...a) => page.evaluate(([src, args]) => new Function(`return (${src})`)()(globalThis.__designDrafts, ...args), [f.toString(), a]);

/** The first draft's comments as the app has them. */
const comments = (page) => mock(page, (m) => m.handlers.design_draft_comments({ req: { id: m.handlers.design_drafts_get().drafts[0].id } }).comments);
/** Its current round, and what it is a copy of. */
const current = (page) => mock(page, (m) => { const { round: n, restored } = m.handlers.design_drafts_get().drafts[0]; return { round: n, restored: restored ?? null }; });

module.exports = { comments, current, start, openPage, openLive, round, drawn, drawnIs, mock, wait };
