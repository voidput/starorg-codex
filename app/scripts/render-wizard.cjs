// Headless renders of setup (every step, dark and light, small and ultrawide), its reopened state,
// the offer on Home and the ways in (mock backend). Never opens a window. Exit 1 on any page or
// console error, a missing step, or a step that is cut off sideways.
const { chromium } = require(process.env.PLAYWRIGHT_CORE || 'playwright-core');
const OUT = (process.env.RENDER_DIR || require('path').resolve(__dirname, '../../.tmp/renders')) + '/m3-wizard';
const BASE = (process.env.BASE_URL || 'http://127.0.0.1:4317/') + '';
/** Each step with what is ticked for it (`&want=`), and a check that its content is there. */
const ALL = 'strings,telemetry,screens,gameOverlay,streamOverlay,phone';
const steps = [
  ['features', 'strings,telemetry,screens', (p) => p.getByText('Extra screens and MFDs').first().waitFor()],
  ['install', 'strings', (p) => p.getByText('found by').first().waitFor()],
  ['channels', 'strings', (p) => p.locator('#ch-LIVE').waitFor()],
  ['enhancements', 'strings', (p) => p.getByText('Ship description').waitFor()],
  ['telemetry', 'telemetry', (p) => p.getByText('USER.cfg').first().waitFor()],
  ['cockpit', 'telemetry', (p) => p.getByText('Full dashboard').first().waitFor()],
  ['screens', 'telemetry,screens', (p) => p.getByText('Use this screen').first().waitFor()],
  ['overlays', 'telemetry,gameOverlay,streamOverlay,phone', (p) => p.getByText('OBS').first().waitFor()],
  ['prefs', 'strings', (p) => p.getByText('Reduce effects').first().waitFor()],
  ['startup', 'telemetry,screens,gameOverlay', (p) => p.locator('#start-autostart').waitFor()],
  ['review', ALL, (p) => p.getByText('strings changed').first().waitFor()],
  ['apply', ALL, (p) => p.getByRole('button', { name: 'Open StarOrg Codex' }).waitFor({ timeout: 15000 })],
];
const SIZES = { small: { width: 480, height: 600 }, wide: { width: 3440, height: 1440 } };
(async () => {
  const browser = await chromium.launch({ headless: true });
  const errors = [];
  for (const theme of ['dark', 'light']) {
    const shot = async (name, url, prep, size) => {
      // Its own storage: a finished setup in one shot is not there in the next.
      const ctx = await browser.newContext({ viewport: size ?? { width: 1200, height: 780 }, colorScheme: theme, reducedMotion: 'reduce' });
      const page = await ctx.newPage();
      page.setDefaultTimeout(10000);
      page.on('pageerror', (e) => errors.push(`${name}/${theme}: ${e.message}`));
      page.on('console', (m) => m.type() === 'error' && errors.push(`${name}/${theme} console: ${m.text()}`));
      try {
        await page.goto(BASE + url + `&theme=${theme}&delay=0&relay=unavailable`);
        await page.waitForSelector('#wizard-title, #page-title');
        if (prep) await prep(page);
        const wide = await page.evaluate(() => {
          const box = document.getElementById('wizard-step-title')?.closest('.overflow-y-auto');
          return box ? box.scrollWidth - box.clientWidth : 0;
        });
        // The shipped builds have no relay: setup never names it.
        if (/share with your team|\brelay\b/i.test(await page.evaluate(() => document.querySelector('[role=dialog]')?.textContent ?? ''))) errors.push(`${name}/${theme}: names the relay`);
        if (wide > 1) errors.push(`${name}/${theme}: the step is ${wide} px wider than its box`);
      } catch (e) {
        errors.push(`${name}/${theme}: ${e.message.split('\n')[0]}`);
      }
      // The one-time note about text fixes would lie over the footer.
      const note = page.locator('[data-toaster] li').filter({ hasText: 'Text fixes now come from GitHub' }).getByRole('button', { name: 'Dismiss' });
      if (await note.count()) await note.click({ timeout: 1000 }).catch(() => {});
      await page.waitForTimeout(400);
      await page.screenshot({ path: `${OUT}/${name}-${theme}.png` });
      await ctx.close();
    };
    const step = (s, want, more = '') => `?wizard=${s}&want=${want}&plugins=off${more}`;
    for (const [i, [s, want, ready]] of steps.entries()) {
      const n = String(i + 1).padStart(2, '0');
      const desk = s === 'screens' || s === 'startup' || s === 'review' || s === 'apply' ? '&monitors=desk' : '';
      const prep = async (p) => {
        await p.locator('#wizard-step-title').waitFor();
        await ready(p);
      };
      await shot(`${n}-${s}`, step(s, want, desk), prep);
      if (s === 'features' || s === 'screens' || s === 'startup') for (const [k, size] of Object.entries(SIZES)) await shot(`${n}-${s}-${k}`, step(s, want, desk), prep, size);
    }
    // One screen only, a desktop that places no window, no tray, another copy started by the PC.
    await shot('07-screens-one', step('screens', 'telemetry,screens', '&monitors=one'), (p) => p.getByText('Only one screen is connected').waitFor());
    await shot('07-screens-wayland', step('screens', 'telemetry,screens', '&monitors=desk&session=wayland'), (p) => p.getByText('only be sent to a chosen screen in fullscreen').waitFor());
    await shot('10-startup-notray', step('startup', 'telemetry,screens', '&tray=none'), async (p) => {
      await p.locator('#start-minimized').click();
      await p.getByText('No system tray found on this desktop').waitFor();
    });
    await shot('10-startup-othercopy', step('startup', 'telemetry,screens', '&autostart=other'), (p) => p.getByText('It starts another copy now').waitFor());
    // Opened again: what is on now, and nothing to change.
    await shot('20-again-features', '?wizard=features&want=&state=ready&telemetry=on', (p) => p.locator('[data-feature=strings]').getByText('On', { exact: true }).waitFor());
    await shot('21-again-review', '?wizard=review&want=&state=ready&telemetry=on', (p) => p.getByText('Nothing to change.').first().waitFor());
    await shot('22-only-screens', '?wizard=screens&only=screens&state=ready&telemetry=on&monitors=desk', (p) => p.getByRole('heading', { name: 'Setup: Extra screens and MFDs' }).waitFor());
    await shot('2b-channels-language-question', '?wizard=channels', async (p) => {
      await p.locator('#ch-PTU').click();
      await p.getByRole('button', { name: /^Next/ }).click();
    });
    await shot('8-close-guard', '?wizard=enhancements', async (p) => {
      await p.getByRole('button', { name: /Set up later/ }).click();
      await p.getByRole('heading', { name: 'Leave setup for now?' }).waitFor();
    });
    await shot('9-home-frame', '?state=ready', async (p) => {
      await p.getByRole('heading', { name: 'LIVE' }).waitFor();
      if (await p.locator('#setup-offer-title').count()) throw new Error('the offer shows although it was closed');
    });
    await shot('30-home-offer', '?state=ready&setupoffer=1', (p) => p.getByRole('heading', { name: 'New: one setup for everything' }).waitFor());
    await shot('30-home-offer-small', '?state=ready&setupoffer=1', (p) => p.getByRole('heading', { name: 'New: one setup for everything' }).waitFor(), SIZES.small);
    // The ways in, each on its own page.
    for (const [name, q, only] of [
      ['telemetry-off', 'screen=telemetry', 'telemetry'],
      ['cockpits', 'screen=tele-screens&telemetry=on', 'screens'],
      ['game-overlay', 'screen=game-overlay&telemetry=on', 'gameOverlay'],
      ['stream-overlay', 'screen=share-overlay&telemetry=on', 'streamOverlay'],
      ['lan', 'screen=share-lan&telemetry=on', 'phone'],
    ]) {
      await shot(`31-in-${name}`, `?state=ready&${q}`, async (p) => {
        const b = p.locator(`#main [data-setup=${only}]`);
        await b.first().waitFor();
        await b.first().scrollIntoViewIfNeeded();
      });
    }
  }
  await browser.close();
  console.log(errors.length ? errors.join('\n') : 'no page errors');
  if (errors.length) process.exit(1);
})().catch((e) => { console.error(e); process.exit(1); });
