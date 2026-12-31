// Headless keyboard check of Ctrl+K's search: a ship, mission, blueprint, shop item, loot item,
// setting and game record each found by name and opened in its screen with it selected; a second
// pick for the screen already open; what is not read said with a way to read it; and the
// Explorer's "Referenced by" card. Mock backend. Never opens a window.
const { chromium } = require(process.env.PLAYWRIGHT_CORE || 'playwright-core');
const BASE = (process.env.BASE_URL || 'http://127.0.0.1:4317/') + '?state=ready&delay=0&theme=dark&screen=home';
const results = [];
const check = (name, ok, info = '') => results.push(`${ok ? 'PASS' : 'FAIL'} ${name}${info ? ` (${info})` : ''}`);

(async () => {
  process.on('exit', () => console.log(results.join('\n')));
  const browser = await chromium.launch({ headless: true, executablePath: process.env.CHROMIUM_PATH || undefined });
  const page = await browser.newPage({ viewport: { width: 1280, height: 800 } });
  page.setDefaultTimeout(8000);
  const errors = [];
  page.on('pageerror', (e) => errors.push(e.message));
  const title = async () => (await page.locator('#page-title').textContent())?.trim() ?? '';
  const settle = (ms = 400) => page.waitForTimeout(ms);
  const type = async (text) => {
    await page.keyboard.press('Control+k');
    await page.waitForSelector('#palette-list');
    await page.getByRole('combobox', { name: 'Search or command' }).fill(text);
    await settle(500);
  };
  const groups = () => page.locator('#palette-list [role=group]').evaluateAll((els) => els.map((e) => e.querySelector('span')?.textContent));
  /** Walk with ArrowDown to the first row of `group`, then Enter. */
  const pick = async (text, group) => {
    await type(text);
    for (let i = 0; i < 40; i++) {
      const at = await page.evaluate(() => {
        const id = document.querySelector('[role=combobox][aria-controls=palette-list]')?.getAttribute('aria-activedescendant');
        const el = id ? document.getElementById(id) : null;
        const [a, b] = [el?.getBoundingClientRect(), document.getElementById('palette-list')?.getBoundingClientRect()];
        return { group: el?.closest('[role=group]')?.querySelector('span')?.textContent, seen: !!a && !!b && a.top >= b.top - 1 && a.bottom <= b.bottom + 1 };
      });
      if (!at.seen) check(`${text}: the chosen row is in view`, false, String(i));
      if (at.group === group) {
        await page.keyboard.press('Enter');
        await settle();
        return;
      }
      await page.keyboard.press('ArrowDown');
    }
    throw new Error(`no ${group} row for "${text}": ${await groups()}`);
  };
  await page.goto(BASE);
  await page.getByRole('heading', { name: 'LIVE' }).waitFor({ timeout: 60000 });

  await type('k');
  check('one character: commands only', !(await groups()).some((g) => ['Ships', 'Blueprints', 'Settings'].includes(g)), String(await groups()));
  await page.keyboard.press('Escape');

  await pick('kestrel harrier', 'Ships');
  const ship = page.locator('[data-picked-ship]');
  check('a ship opens Ships with its row marked', (await title()).includes('Ships') && (await ship.count()) === 1 && (await ship.textContent()).includes('Kestrel Harrier'), await title());
  await pick('axis vigil', 'Ships');
  check('a second ship on the same screen', (await ship.count()) === 1 && (await ship.textContent()).includes('Axis Vigil'));

  await pick('synthetic cooler s2', 'Blueprints');
  check('a blueprint opens Blueprints with its detail', (await title()).includes('Blueprints') && (await page.locator('button[data-name][aria-expanded=true]').filter({ hasText: 'Synthetic Cooler S2' }).count()) > 0 && (await page.getByRole('button', { name: 'Open in Plan' }).isVisible()), await title());
  await pick('sample warlord', 'Missions');
  check('a mission opens in Blueprints', (await title()).includes('Blueprints') && (await page.getByRole('heading', { name: 'Eliminate the Sample Warlord' }).count()) > 0, await title());

  await pick('aegis shell', 'Items in shops');
  check('a shop item opens its comparison', (await title()).includes('Shops') && (await page.locator('[aria-expanded=true]').filter({ hasText: 'Aegis Shell Shield' }).count()) + (await page.locator('tr,[role=row]').filter({ hasText: 'Aegis Shell Shield' }).count()) > 0, await title());

  // Loot is not read yet: the row that says so reads the game data, then the item is found.
  await pick('viper', 'Not searched');
  await settle(1500);
  // Only the loose spots switched on, where no Viper lies: the pick shows it all the same.
  await page.evaluate(() => localStorage.setItem('starorg.loot.sources', '["loose"]'));
  await pick('viper', 'Items in loot');
  check('a loot item opens Loot on it', (await title()).includes('Loot') && (await page.getByRole('heading', { name: /Viper/ }).count()) > 0, await title());

  await pick('uex market', 'Settings');
  check('a setting opens Settings', (await title()).includes('Settings') && (await page.getByText('Download UEX market prices').first().isVisible()), await title());

  await type('synthetic');
  const g = await groups();
  check('groups come in one order', g.indexOf('Missions') < g.indexOf('Blueprints') && g.indexOf('Missions') >= 0, String(g));
  check('a group holds 5 rows at most', (await page.locator('#palette-list [role=group]').evaluateAll((els) => Math.max(...els.filter((e) => ['Missions', 'Blueprints', 'Items in loot'].includes(e.querySelector('span')?.textContent)).map((e) => e.querySelectorAll('[role=option]').length)))) <= 5);
  await page.keyboard.press('Escape');

  // Setup opens from here: all of it, or straight at one part.
  for (const [text, name, step] of [
    ['open setup', 'Change your setup', 'What do you want to use?'],
    // Two installs in the mock: which one comes first.
    ['set up game text', 'Setup: Better game text', 'Find your game'],
    ['set up live telemetry', 'Setup: Live telemetry (cockpit)', 'Live telemetry'],
    ['set up screens', 'Setup: Extra screens and MFDs', 'Live telemetry'],
    ['set up overlays: over', 'Setup: Overlay over the game', 'Live telemetry'],
    ['set up overlays: streaming', 'Setup: Overlay for streaming (OBS)', 'Live telemetry'],
    ['set up starting', 'Setup: Starting up', 'Starting up'],
  ]) {
    await pick(text, 'Commands');
    const got = async () => `${await page.locator('#wizard-title').textContent()} / ${await page.locator('#wizard-step-title').textContent()}`;
    for (let i = 0; i < 20 && (await got()) !== `${name} / ${step}`; i++) await settle(100);
    check(`"${text}" opens setup there`, (await got()) === `${name} / ${step}`, await got());
    await page.keyboard.press('Escape');
    await settle();
    // Nothing was chosen: it closes without asking and keeps no draft.
    check(`"${text}": closes without a question`, (await page.getByRole('button', { name: 'Leave setup' }).count()) === 0);
    if (text !== 'open setup') check(`"${text}": no draft is left`, (await page.evaluate(() => Object.keys(localStorage).filter((k) => k.startsWith('starorg:setup-draft:')).join())) === '');
    check(`"${text}": closed, the page has the keyboard`, (await page.locator('#wizard-title').count()) === 0 && (await page.evaluate(() => document.activeElement?.id)) === 'main', await page.evaluate(() => document.activeElement?.outerHTML.slice(0, 60)));
  }

  // Game data not read: said, with the way to read it; typing starts no job.
  await page.goto(`${BASE}&fleet=nodata`);
  await page.getByRole('heading', { name: 'LIVE' }).waitFor();
  await type('harrier');
  check('not read is said, with its action', (await page.locator('#palette-list').textContent()).includes('Read game data'), String(await groups()));
  await page.keyboard.press('Escape');

  // Developer tools: a record opens in the Explorer, and who names it.
  await page.goto(`${BASE}&dev=1`);
  await page.getByRole('heading', { name: 'LIVE' }).waitFor();
  await pick('SYN_Ship_001', 'Game records');
  check('a record opens in the Explorer', (await title()).includes('Explorer') && (await page.locator('[data-pane=detail] h2').getAttribute('title')) === 'SYN_Ship_001', await title());
  const card = page.getByRole('button', { name: /Referenced by/ });
  await card.click();
  await settle(600);
  const first = page.locator('button[title^="Open "][title*="Named in"]').first();
  const label = (await first.getAttribute('title')).split('\n')[0].slice(5);
  await first.click();
  await settle();
  check('a referring record opens', (await page.locator('[data-pane=detail] h2').getAttribute('title')) === label, label);

  check('no page errors', errors.length === 0, errors.join(' | '));
  await browser.close();
  if (results.some((r) => r.startsWith('FAIL'))) process.exitCode = 1;
})().catch((e) => {
  console.error(e);
  process.exit(1);
});
