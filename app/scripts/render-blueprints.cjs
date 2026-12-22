// Headless renders of the Blueprints screen's finder (addendum §7.19): one channel, All channels
// with channel badges, Missing for one character, grouped by category, a search, and the Home
// cards and channel picker with the shared channel colours; collapsed groups and cards, the
// Markers in game card, Enhancements → Blueprints (reached from that card), and "Added in" (sorted
// newest first, the "New in 5.0" filter, a row's details, a Collection tile's chip, the Plan's
// Missions list with "Mission new in 5.0"), and the Plan's materials (summed, and before the game
// data is read, and read in place). Mock backend (?state=ready), dark and
// light, SIZES=WxH,... (default 1024x700,1280x800). Never opens a window.
// Output: $RENDER_DIR/blueprints (default ../../.tmp/renders/blueprints).
const { chromium } = require(process.env.PLAYWRIGHT_CORE || 'playwright-core');
const OUT = (process.env.RENDER_DIR || require('path').resolve(__dirname, '../../.tmp/renders')) + '/blueprints';
const BASE = process.env.BASE_URL || 'http://127.0.0.1:4317/';
const only = process.argv[2] ? new RegExp(process.argv[2]) : null;
require('fs').mkdirSync(OUT, { recursive: true });

const ready = async (p) => p.getByRole('searchbox', { name: /^Search blueprints/ }).waitFor();
const chip = (p, facet, name) => p.locator(`[aria-labelledby="bp-f-${facet}"]`).getByRole('button', { name: new RegExp(`^${name}`) });
// [name, screen, prep, query]
const shots = [
  ['bp-live-owned', 'blueprints', ready, ''],
  ['bp-all-channels', 'blueprints', async (p) => {
    await ready(p);
    await p.getByRole('radio', { name: 'All channels' }).click();
    await p.locator('#bp-f-channel').waitFor();
  }, ''],
  ['bp-missing-alt', 'blueprints', async (p) => {
    await ready(p);
    await p.getByRole('radio', { name: /^Missing/ }).click();
    await chip(p, 'character', 'Alt_B').click();
  }, ''],
  ['bp-grouped-all', 'blueprints', async (p) => {
    await ready(p);
    await p.getByRole('radio', { name: /^All \d/ }).click();
    await p.getByRole('combobox', { name: 'Group by' }).click();
    await p.getByRole('option', { name: 'Category' }).click();
  }, ''],
  ['bp-search-sort', 'blueprints', async (p) => {
    await ready(p);
    await p.getByRole('radio', { name: /^All \d/ }).click();
    await p.keyboard.press('/');
    await p.keyboard.type('cooler');
    await p.getByRole('button', { name: /^Size/ }).click();
    await p.getByRole('button', { name: /^Size/ }).click();
  }, ''],
  ['bp-ambiguous', 'blueprints', async (p) => {
    await ready(p);
    await p.getByRole('radio', { name: /^All \d/ }).click();
    await p.keyboard.press('/');
    await p.keyboard.type('visor');
  }, ''],
  ['bp-groups-collapsed', 'blueprints', async (p) => {
    await ready(p);
    await p.getByRole('radio', { name: /^All \d/ }).click();
    await p.getByRole('combobox', { name: 'Group by' }).click();
    await p.getByRole('option', { name: 'Category' }).click();
    await p.locator('[data-group-toggle]').first().click();
    await p.locator('[data-group-toggle]').nth(2).click();
  }, ''],
  ['bp-cards-collapsed', 'blueprints', async (p) => {
    await ready(p);
    for (const t of ['Blueprints', 'StarOrg Tools']) await p.locator('#main [data-slot=card-toggle]', { hasText: new RegExp(`^\\s*${t}\\s*$`) }).click();
    await p.getByText('Markers in game').waitFor();
  }, ''],
  // The owner warning sits outside the cards: still in view with them collapsed.
  ['bp-hint-collapsed', 'blueprints', async (p) => {
    await ready(p);
    for (const t of ['Blueprints', 'Character for \\[Owned\\] tags']) await p.locator('#main [data-slot=card-toggle]', { hasText: new RegExp(`^\\s*${t}`) }).click();
    await p.getByText('Check whose blueprints are marked').waitFor({ state: 'visible' });
  }, '&bphint=larger'],
  ['bp-notice-collapsed', 'blueprints', async (p) => {
    await ready(p);
    await p.locator('#main [data-slot=card-toggle]', { hasText: /Fix owned blueprints/ }).click();
    await p.getByText('Two characters, one name').waitFor({ state: 'visible' });
    await p.evaluate(() => document.getElementById('main')?.scrollTo({ top: 0 }));
  }, '&bpnotice=1'],
  ['bp-hidden-matches', 'blueprints', async (p) => {
    await ready(p);
    await p.getByRole('radio', { name: /^All \d/ }).click();
    await p.getByRole('combobox', { name: 'Group by' }).click();
    await p.getByRole('option', { name: 'Category' }).click();
    await p.getByRole('button', { name: 'Collapse all' }).click();
    await p.getByRole('searchbox', { name: 'Search blueprints' }).fill('armor');
    await p.getByText(/in collapsed groups/).waitFor();
  }, ''],
  // "Added in" (spec first-seen-version): newest first, the "New in" filter, a row's details.
  ['bp-added-sort', 'blueprints', async (p) => {
    await ready(p);
    await p.getByRole('radio', { name: /^All \d/ }).click();
    await p.getByRole('combobox', { name: 'Sort by' }).click();
    await p.getByRole('option', { name: 'Added in' }).click();
  }, ''],
  ['bp-new-in', 'blueprints', async (p) => {
    await ready(p);
    await p.getByRole('radio', { name: /^All \d/ }).click();
    await p.getByRole('button', { name: /^More filters/ }).click();
    await chip(p, 'added', '5\\.0').click();
  }, ''],
  // The compact chip in a Collection tile (beside the type line, inside the tile) and in the Plan's
  // Missions list kept to the missions 5.0 added ("Mission new in").
  ['bp-added-collection', 'blueprints', async (p) => {
    await ready(p);
    await p.getByRole('radio', { name: /^All \d/ }).click();
    await p.locator('button[data-view="collection"]').click();
    await p.locator('[data-hint]').first().waitFor();
  }, ''],
  ['bp-mission-new-in', 'blueprints', async (p) => {
    await ready(p);
    await p.getByRole('radio', { name: /^All \d/ }).click();
    await p.locator('button[data-view="plan"]').click();
    await p.getByRole('radio', { name: 'Missions' }).click();
    await p.getByRole('button', { name: /^More filters/ }).click();
    await chip(p, 'mission_added', '5\\.0').click();
  }, ''],
  ['bp-added-detail', 'blueprints', async (p) => {
    await ready(p);
    await p.getByRole('radio', { name: /^All \d/ }).click();
    await p.keyboard.press('/');
    await p.keyboard.type('cooler s3');
    await p.locator('#main table button[data-name]').first().click();
    await p.getByText(/First seen in build/).first().waitFor();
  }, ''],
  ['enh-blueprints', 'blueprints', async (p) => {
    await ready(p);
    await p.getByRole('button', { name: 'Edit blueprint markers' }).click();
    await p.getByRole('tab', { name: /^Blueprints/, selected: true }).waitFor();
  }, ''],
  ['enh-missions', 'enhancements', async (p) => {
    await p.getByRole('tab', { name: /^Missions/ }).click();
    await p.getByText('Open blueprint markers').waitFor();
  }, ''],
  // Plan, nothing selected: the materials of the list's not-owned blueprints (game data read on
  // the Wikelo page first, as the mock keeps it per session), and before the data is read.
  ['bp-plan-materials', 'wikelo', async (p) => {
    await p.getByRole('button', { name: 'Read game data' }).click();
    await p.getByRole('heading', { name: 'Everything you need' }).waitFor({ timeout: 15000 });
    await p.getByRole('navigation').getByText('Blueprints', { exact: true }).first().click();
    await ready(p);
    await p.getByRole('radio', { name: /^All \d/ }).click();
    await p.locator('button[data-view="plan"]').click();
    await p.getByRole('heading', { name: 'Everything you need' }).waitFor();
    // No notices over the card; the card at the top of the pane (the summary scrolls away).
    const dismiss = p.getByRole('button', { name: 'Dismiss' });
    for (let i = 0; i < 6 && (await dismiss.count()); i++) await dismiss.first().click({ timeout: 2000 }).catch(() => {});
    await p.getByRole('heading', { name: 'Everything you need' }).evaluate((el) => el.scrollIntoView({ block: 'start' }));
  }, ''],
  ['bp-plan-materials-missing', 'blueprints', async (p) => {
    await ready(p);
    await p.getByRole('radio', { name: /^All \d/ }).click();
    await p.locator('button[data-view="plan"]').click();
    await p.getByText(/^Materials:/).first().waitFor();
  }, ''],
  // The same, after "Read game data" in place (no trip to another page).
  ['bp-plan-materials-read', 'blueprints', async (p) => {
    await ready(p);
    await p.getByRole('radio', { name: /^All \d/ }).click();
    await p.locator('button[data-view="plan"]').click();
    await p.getByRole('region', { name: 'Materials for the list' }).getByRole('button', { name: 'Read game data' }).click();
    await p.getByRole('heading', { name: 'Everything you need' }).waitFor({ timeout: 15000 });
    const dismiss = p.getByRole('button', { name: 'Dismiss' });
    for (let i = 0; i < 6 && (await dismiss.count()); i++) await dismiss.first().click({ timeout: 2000 }).catch(() => {});
    await p.getByRole('heading', { name: 'Everything you need' }).evaluate((el) => el.scrollIntoView({ block: 'start' }));
  }, ''],
  ['home-channels', 'home', async (p) => p.getByText('Other channels').waitFor(), ''],
];

(async () => {
  const browser = await chromium.launch({ headless: true });
  const errors = [];
  const overflow = [];
  const sizes = (process.env.SIZES || '1024x700,1280x800').split(',').map((s) => s.split('x').map(Number));
  for (const [w, h] of sizes) {
    for (const theme of ['dark', 'light']) {
      for (const [name, screen, prep, extra] of shots) {
        if (only && !only.test(name)) continue;
        // A fresh context per shot: the finder remembers its filters in localStorage.
        const ctx = await browser.newContext({ viewport: { width: w, height: h }, colorScheme: theme, reducedMotion: 'reduce' });
        const page = await ctx.newPage();
        page.setDefaultTimeout(8000);
        const tag = `${name}-${theme}-${w}x${h}`;
        page.on('pageerror', (e) => errors.push(`${tag}: ${e.message}`));
        page.on('console', (m) => m.type() === 'error' && errors.push(`${tag} console: ${m.text()}`));
        await page.goto(`${BASE}?state=ready&screen=${screen}&theme=${theme}&delay=0${extra}`);
        await page.waitForSelector('#page-title');
        try {
          await prep(page);
        } catch (e) {
          errors.push(`${tag}: prep failed: ${e.message.split('\n')[0]}`);
        }
        // Since "dark is the default theme" the mock's saved appearance wins over ?theme=; pin it.
        await page.evaluate((t) => document.documentElement.setAttribute('data-theme', t), theme);
        await page.waitForTimeout(350);
        const o = await page.evaluate(() => {
          const m = document.getElementById('main');
          return { doc: document.documentElement.scrollWidth - innerWidth, main: m ? m.scrollWidth - m.clientWidth : 0 };
        });
        if (o.doc > 0 || o.main > 0) overflow.push(`${tag}: doc+${o.doc} main+${o.main}`);
        await page.screenshot({ path: `${OUT}/${tag}.png` });
        if (screen === 'blueprints') {
          // The table, scrolled into view inside the main scroller.
          await page.evaluate(() => {
            const t = document.querySelector('#main table');
            const m = document.getElementById('main');
            if (t && m) m.scrollTop += t.getBoundingClientRect().top - m.getBoundingClientRect().top - 60;
          });
          await page.waitForTimeout(150);
          await page.screenshot({ path: `${OUT}/${tag}-table.png` });
        }
        await ctx.close();
      }
    }
  }
  await browser.close();
  console.log(`renders in ${OUT}`);
  if (overflow.length) console.log(`overflow:\n${overflow.join('\n')}`);
  if (errors.length) {
    console.log(`errors:\n${errors.join('\n')}`);
    process.exit(1);
  }
})();
