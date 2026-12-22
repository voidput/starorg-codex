// Headless renders of the header's Apply in each state of "Apply when game closes" (spec
// docs/plans/specs/apply-on-game-close.md), dark and light, against `vite preview` on the mock
// backend: the usual Apply, the yellow "Apply when game closes" while the game runs, the queued
// toggle (aria-pressed), the automatic apply running after the game closed (its header line),
// and "Always apply automatically" applying at app start. Checks the button's words and
// aria-pressed, that the queued apply ran once (Activity's "Applied automatically (game
// closed)"), and no page error.
//
//   npm run build && npx vite preview --host 127.0.0.1 --port 4317
//   PLAYWRIGHT_CORE=/path/to/playwright-core [CHROMIUM_PATH=/path/to/chrome] node scripts/render-apply-queue.cjs [filter]
//
// Writes PNGs of the header (and Home for the running state) to ../.tmp/renders/apply-queue
// (RENDER_DIR overrides); exits non-zero when a check fails.
const { chromium } = require(process.env.PLAYWRIGHT_CORE || 'playwright-core');
const fs = require('fs');
const path = require('path');
const OUT = (process.env.RENDER_DIR || path.resolve(__dirname, '../../.tmp/renders')) + '/apply-queue';
const BASE = process.env.BASE_URL || 'http://127.0.0.1:4317/';
const filter = process.argv[2] || '';
fs.mkdirSync(OUT, { recursive: true });

const failures = [];
const fail = (tag, msg) => {
  failures.push(`${tag}: ${msg}`);
  console.log(`FAIL ${tag}: ${msg}`);
};

const applyBtn = (p) => p.locator('header button.chamfer-sm');
const setRunning = (p, ch, running) => p.evaluate(([c, r]) => window.__mockSetGameRunning(c, r), [ch, running]);
/** HOTFIX needs a re-apply in the mock (the game was updated): open it. */
const openHotfix = async (p) => {
  await p.getByRole('button', { name: 'Switch to HOTFIX' }).click();
  await p.getByRole('heading', { name: 'HOTFIX' }).first().waitFor();
};
/** The app reads the status on focus: a read now instead of waiting for the timer. */
const poke = (p) => p.evaluate(() => window.dispatchEvent(new Event('focus')));

async function expectButton(p, tag, label, pressed) {
  const b = applyBtn(p);
  await b.filter({ hasText: label }).waitFor({ timeout: 15000 }).catch(() => {});
  const text = (await b.innerText()).trim();
  const ap = await b.getAttribute('aria-pressed');
  if (!text.includes(label)) fail(tag, `button says "${text}", want "${label}"`);
  if ((ap ?? null) !== pressed) fail(tag, `aria-pressed ${ap}, want ${pressed}`);
}

const STATES = [
  ['idle', '', async (p, tag) => expectButton(p, tag, 'Apply to LIVE', null)],
  ['running', '&running=LIVE', async (p, tag) => expectButton(p, tag, 'Apply when game closes', 'false')],
  ['queued', '&running=LIVE', async (p, tag) => {
    await applyBtn(p).click();
    await expectButton(p, tag, 'Will apply when LIVE closes', 'true');
    // One accessible name while the words change (aria-pressed carries the state).
    const name = await applyBtn(p).getAttribute('aria-label');
    if (name !== 'Apply when LIVE closes') fail(tag, `aria-label "${name}"`);
  }],
  // LIVE is up to date in the mock: the queue says so and writes nothing.
  ['queued-nothing', '&running=LIVE', async (p, tag) => {
    await applyBtn(p).click();
    await setRunning(p, 'LIVE', false);
    await poke(p);
    await p.waitForTimeout(5600);
    await poke(p);
    await p.getByText('Nothing to apply on LIVE').first().waitFor({ timeout: 15000 }).catch(() => fail(tag, 'no "Nothing to apply" toast'));
    await expectButton(p, tag, 'Apply to LIVE', null);
    // Also in Activity (note_auto_apply): the toast is easy to miss with the app in the tray.
    await p.getByRole('button', { name: /^Activity/ }).first().click().catch(() => {});
    await p.getByText('LIVE: Nothing to apply automatically (game closed): already up to date').first().waitFor({ timeout: 10000 }).catch(() => fail(tag, 'no Activity line'));
    await p.getByRole('button', { name: /^Home/ }).first().click().catch(() => {});
  }],
  ['auto-running', '&running=HOTFIX&delay=1500', async (p, tag) => {
    await openHotfix(p);
    await applyBtn(p).click();
    await expectButton(p, tag, 'Will apply when HOTFIX closes', 'true');
    await setRunning(p, 'HOTFIX', false);
    await poke(p);
    await p.waitForTimeout(5600);
    await poke(p);
    await p.locator('#apply-auto').waitFor({ timeout: 15000 }).catch(() => fail(tag, 'no "Applying automatically" line'));
    const words = await p.locator('#apply-auto').innerText().catch(() => '');
    if (!words.includes('HOTFIX')) fail(tag, `the line does not name the channel: "${words}"`);
  }],
  // Save & apply while the game runs: saves now, queues the apply.
  ['save-apply-running', '&running=LIVE', async (p, tag) => {
    await p.goto(p.url().replace('screen=home', 'screen=enhancements'));
    const b = p.getByRole('button', { name: /Save & apply/ });
    await b.first().waitFor({ timeout: 15000 }).catch(() => {});
    const text = (await b.first().innerText().catch(() => '')).trim();
    if (!text.includes('Save & apply when game closes')) fail(tag, `Save & apply says "${text}"`);
    if (await b.first().isDisabled().catch(() => true)) fail(tag, 'Save & apply is greyed out while the game runs');
  }],
  ['auto-done', '&running=HOTFIX', async (p, tag) => {
    await openHotfix(p);
    await applyBtn(p).click();
    await setRunning(p, 'HOTFIX', false);
    await poke(p);
    await p.waitForTimeout(5600);
    await poke(p);
    await p.getByText(/Applied to HOTFIX automatically \(game closed\)/).first().waitFor({ timeout: 15000 }).catch(() => fail(tag, 'no toast'));
    await expectButton(p, tag, 'Apply to HOTFIX', null);
  }],
  ['always-start', '&autoapply=1', async (p, tag) => {
    // HOTFIX needs a re-apply in the mock: the app applies it at start.
    await p.getByText(/Applied to HOTFIX automatically \(app started\)/).first().waitFor({ timeout: 15000 }).catch(() => fail(tag, 'no app-start apply'));
  }],
];

(async () => {
  const browser = await chromium.launch(process.env.CHROMIUM_PATH ? { executablePath: process.env.CHROMIUM_PATH } : {});
  for (const [id, params, run] of STATES) {
    for (const theme of ['dark', 'light']) {
      const tag = `${id}-${theme}`;
      if (filter && !tag.includes(filter)) continue;
      const ctx = await browser.newContext({ viewport: { width: 1280, height: 800 }, colorScheme: theme, reducedMotion: 'reduce' });
      const page = await ctx.newPage();
      const errors = [];
      page.on('pageerror', (e) => errors.push(String(e)));
      await page.goto(`${BASE}?backend=mock&state=ready&screen=home&theme=${theme}${params}`);
      await page.getByRole('heading', { name: 'LIVE' }).first().waitFor();
      await run(page, tag);
      await page.waitForTimeout(300);
      await page.locator('header').first().screenshot({ path: `${OUT}/${tag}-header.png` });
      if (['running', 'queued', 'queued-nothing', 'always-start', 'auto-done'].includes(id)) await page.screenshot({ path: `${OUT}/${tag}-page.png` });
      if (id === 'auto-done' || id === 'always-start') {
        await page.getByRole('button', { name: /^Activity/ }).first().click().catch(() => {});
        const line = await page.getByText(/HOTFIX: Applied automatically \((game closed|app started)\)/).first().waitFor({ timeout: 10000 }).then(() => true, () => false);
        if (!line) fail(tag, 'no "Applied automatically" line in Activity');
        else await page.screenshot({ path: `${OUT}/${tag}-activity.png` });
      }
      for (const e of errors) fail(tag, `page error: ${e}`);
      console.log(`ok ${tag}`);
      await ctx.close();
    }
  }
  await browser.close();
  if (failures.length) {
    console.log(`${failures.length} failure(s)`);
    process.exit(1);
  }
})();
