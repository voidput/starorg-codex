// Headless keyboard check of the Blueprints page (addendum §7.19): `/` focuses the search, Escape
// clears it, category chips toggle with Space/Enter (aria-pressed), All / Owned / Not owned moves
// with arrow keys, column headers sort (aria-sort), the prefs survive a reload per channel, a row
// opens and closes with the focus kept; "I own this" in every view (one character, or a menu of
// several): seen in the detail's head without scrolling, the detail stays open in Not owned, the
// focus is never lost nor taken back from someone who moved on, Undo in the toast works, and a
// second mark while one is saving counts; "Edit blueprint markers" opens Enhancements on its Blueprints tab. Mock backend.
// Never opens a window.
const { chromium } = require(process.env.PLAYWRIGHT_CORE || 'playwright-core');
const BASE = (process.env.BASE_URL || 'http://127.0.0.1:4317/') + '?state=ready&delay=0&theme=dark&screen=blueprints';
const results = [];
const check = (name, ok, info = '') => results.push(`${ok ? 'PASS' : 'FAIL'} ${name}${info ? ` (${info})` : ''}`);

(async () => {
  process.on('exit', () => console.log(results.join('\n')));
  const browser = await chromium.launch({ headless: true, executablePath: process.env.CHROMIUM_PATH || undefined });
  const page = await browser.newPage({ viewport: { width: 1280, height: 800 } });
  page.setDefaultTimeout(8000);
  const errors = [];
  page.on('pageerror', (e) => errors.push(e.message));
  const search = page.getByRole('searchbox', { name: /^Search blueprints/ });
  const mode = (name) => page.getByRole('radio', { name });
  const count = async () => Number(((await page.getByRole('status').filter({ hasText: 'ownership counted for' }).textContent()) ?? '').match(/(\d+)\s+of\s+\d+ blueprints/)?.[1] ?? -1);
  const focused = (sel) => page.evaluate((s) => !!document.activeElement?.matches(s), sel);
  const seen = async (l) => l.evaluate((el) => {
    const b = el.getBoundingClientRect();
    const at = document.elementFromPoint(b.x + b.width / 2, b.y + b.height / 2);
    return b.top >= 0 && b.bottom <= innerHeight && (el === at || el.contains(at)) ? '' : at?.closest('[data-toaster]') ? 'under a toast' : `${at?.tagName} ${Math.round(b.top)}-${Math.round(b.bottom)}`;
  });
  const settle = () => page.waitForTimeout(350);
  await page.goto(BASE);
  await search.waitFor({ timeout: 60000 });
  await page.locator('button[data-name]').first().waitFor();
  await mode(/^Owned/).click();
  await settle();
  check('Owned (LIVE: 10)', (await count()) === 10, String(await count()));

  await page.locator('body').click({ position: { x: 5, y: 790 } });
  await page.keyboard.press('/');
  check('/ focuses the search', await focused('input[type=search]'));
  await page.keyboard.type('rifle');
  await settle();
  check('search narrows', (await count()) === 1, String(await count()));
  await page.keyboard.press('Escape');
  await settle();
  check('Escape clears the search', (await search.inputValue()) === '' && (await count()) === 10);

  const armor = page.locator('[aria-labelledby="bp-f-cat"]').getByRole('button', { name: /^Armor/ });
  await armor.focus();
  await page.keyboard.press('Space');
  check('Space toggles a chip', (await armor.getAttribute('aria-pressed')) === 'true' && (await count()) === 4, String(await count()));
  await page.keyboard.press('Enter');
  check('Enter toggles it back', (await armor.getAttribute('aria-pressed')) === 'false' && (await count()) === 10);

  await mode(/^Owned/).focus();
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('Space');
  await settle();
  check('arrow keys reach Not owned', (await mode(/^Not owned/).getAttribute('aria-checked')) === 'true' && (await count()) === 30, String(await count()));

  const maker = page.locator('th[aria-sort]').nth(1);
  await maker.getByRole('button').focus();
  await page.keyboard.press('Enter');
  const once = await maker.getAttribute('aria-sort');
  await page.keyboard.press('Enter');
  const twice = await maker.getAttribute('aria-sort');
  check('a header sorts, and again turns the order', once !== 'none' && twice !== 'none' && once !== twice, `${once} -> ${twice}`);
  await page.reload();
  await search.waitFor();
  await settle();
  check('prefs remembered after reload', (await maker.getAttribute('aria-sort')) === twice && (await count()) === 30);
  await page.getByRole('radio', { name: /^HOTFIX/ }).first().click();
  await settle();
  check('HOTFIX has its own prefs', (await maker.getAttribute('aria-sort')) !== twice);
  await page.getByRole('radio', { name: /^LIVE/ }).first().click();
  await settle();

  // "I own this", per view, for one picked character, then for several.
  const ownership = page.getByTitle('Whose ownership counts, and which channels');
  const pick = async (name) => {
    await ownership.click();
    await page.getByRole('menuitemradio', { name }).click();
    await settle();
  };
  await pick('Alt_B');
  await search.fill('sniper');
  await settle();
  for (const view of ['Table', 'Collection', 'Plan']) {
    const items = page.locator(view === 'Table' ? 'button[data-name]' : view === 'Collection' ? '#main button[data-key]' : '#main [data-key]');
    await page.getByRole('toolbar', { name: 'View' }).getByRole('button', { name: view }).click();
    await items.first().waitFor();
    await items.first().focus();
    await page.keyboard.press('Enter');
    const own = page.locator('[data-own-mark]');
    const remove = page.locator('[data-own-remove]');
    await own.waitFor();
    check(`${view}: "I own this" is in the head, seen without scrolling`, (await own.count()) === 1 && (await page.locator('[data-head-actions] [data-own-mark]').count()) === 1 && !(await seen(own)), await seen(own));
    check(`${view}: the button names the one character`, /I own this\s*Mark as owned by Alt_B/.test((await own.textContent()) ?? ''), (await own.textContent())?.trim());
    await own.focus();
    await page.keyboard.press('Enter');
    await page.locator('[data-own-remove]').waitFor();
    await settle();
    check(`${view}: marked, with no received date`, /Added by hand\s*marked on/.test((await page.locator('li:has([data-own-remove])').textContent()) ?? '') && (await page.getByText('Re-apply to update the [Owned] tags in game.').first().isVisible()));
    check(`${view}: the detail stays open in Not owned, the focus is on the next button of the head`, (await focused('[data-head-actions] button')) && (await own.count()) === 0 && (await items.count()) === 1 && (await page.getByText('it leaves the Not owned list when you close it').isVisible()));
    await remove.focus();
    await page.keyboard.press('Enter');
    await own.waitFor();
    await settle();
    check(`${view}: Remove takes it back, the focus stays at "Who owns it"`, (await focused('[data-own-heading]')) && (await remove.count()) === 0);
    await own.focus();
    await page.keyboard.press('Enter');
    await page.locator('[data-own-remove]').waitFor();
    await settle();
    await page.locator('[data-toaster] li', { hasText: 'Marked as owned' }).last().getByRole('button', { name: 'Undo' }).click();
    await own.waitFor();
    await settle();
    check(`${view}: Undo in the toast, the focus is not lost`, (await page.locator('[data-own-remove]').count()) === 0 && !(await focused('body')));
    await own.focus();
    await page.keyboard.press('Enter');
    await page.locator('[data-own-remove]').waitFor();
    await settle();
    await page.keyboard.press('Escape');
    await settle();
    check(`${view}: closed, it leaves the list`, (await items.count()) === 0 && (await page.locator('[data-own-remove]').count()) === 0);
    await mode(/^Owned/).click();
    await items.first().waitFor();
    await items.first().focus();
    await page.keyboard.press('Enter');
    await page.locator('[data-own-remove]').first().focus();
    await page.keyboard.press('Enter');
    await settle();
    await page.keyboard.press('Escape');
    await mode(/^Not owned/).click();
    // The toasts of a view's many marks would cover the next one's head.
    while (await page.locator('[data-toaster] li').count()) await page.locator('[data-toaster] li').last().getByRole('button', { name: 'Dismiss' }).click();
    await settle();
  }
  await page.getByRole('toolbar', { name: 'View' }).getByRole('button', { name: 'Table' }).click();
  await pick('Any of your characters');
  await page.locator('button[data-name]').first().focus();
  await page.keyboard.press('Enter');
  await page.locator('[data-own-mark]').focus();
  await page.keyboard.press('Enter');
  const menu = page.getByRole('menuitem');
  await menu.first().waitFor();
  check('several characters: a menu of them', (await menu.count()) === 3, (await menu.allTextContents()).join(', '));
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Enter');
  await page.locator('[data-own-remove]').waitFor();
  await settle();
  check('picked with the keyboard: the button leaves the head, the focus is on the next one', (await focused('[data-head-actions] button')) && (await page.locator('[data-head-actions] [data-own-mark]').count()) === 0);
  await page.locator('[data-own-mark]').focus();
  await page.keyboard.press('Enter');
  await menu.first().waitFor();
  check('the others are offered quietly under "Who owns it"', (await menu.count()) === 2 && !(await menu.allTextContents()).some((x) => x.includes('Alt_C')), (await menu.allTextContents()).join(', '));
  await page.keyboard.press('Escape');
  await settle();
  await page.keyboard.press('Escape');
  await settle();
  await mode(/^Owned/).click();
  await search.fill('');
  await page.getByRole('button', { name: 'More filters' }).click();
  const byHand = page.getByRole('button', { name: /^Added by hand/ });
  await byHand.click();
  await settle();
  check('the source filter lists Added by hand', (await count()) === 1, String(await count()));
  await page.getByRole('button', { name: 'Clear filters' }).first().click();

  // Markers in game -> Enhancements -> Blueprints.
  await page.getByRole('button', { name: 'Ownership sources' }).first().click();
  await page.getByRole('button', { name: 'Edit blueprint markers' }).focus();
  await page.keyboard.press('Enter');
  const tab = page.getByRole('tab', { name: /^Blueprints/ });
  await tab.waitFor();
  check('Edit blueprint markers opens Enhancements > Blueprints', (await tab.getAttribute('aria-selected')) === 'true' && (await page.getByRole('switch', { name: /^Mark blueprints you own/ }).count()) === 1);

  // "Two characters, one name" sits above the finder, whatever is open.
  await page.goto(BASE + '&bpnotice=1');
  await page.getByText('Two characters, one name').first().waitFor();
  check('name notice shown once', (await page.getByText('Two characters, one name').count()) === 1);

  // A slow save: a second mark waits for the first, and the focus stays where the user went.
  await page.goto(BASE.replace('delay=0', 'delay=1500'));
  await search.waitFor();
  await page.locator('button[data-name]').first().waitFor();
  await mode(/^All/).click();
  await search.fill('sniper');
  await settle();
  await page.locator('button[data-name]').first().click();
  for (const who of ['Alt_B', 'Alt_C']) {
    await page.locator('[data-head-actions] [data-own-mark]').focus();
    await page.keyboard.press('Enter');
    await page.getByRole('menuitem', { name: who }).click();
  }
  await search.click();
  await page.locator('[data-own-remove]').nth(1).waitFor();
  await page.waitForTimeout(500);
  check('two marks at once are both saved', (await page.locator('[data-own-remove]').count()) === 2);
  check('the focus stays where the user went', await focused('input[type=search]'));

  // A toast over any dialog: Dismiss there does not close the dialog.
  await page.locator('[data-toaster] li').first().waitFor();
  await page.getByRole('contentinfo').getByRole('button', { name: 'About' }).first().click();
  await page.getByRole('dialog').waitFor();
  await page.locator('[data-toaster] li').last().getByRole('button', { name: 'Dismiss' }).click();
  await settle();
  check('a click on a toast leaves the dialog under it open', (await page.getByRole('dialog').count()) === 1);

  await browser.close();
  if (errors.length) console.log(`errors:\n${errors.join('\n')}`);
  if (errors.length || results.some((r) => r.startsWith('FAIL'))) process.exit(1);
})();
