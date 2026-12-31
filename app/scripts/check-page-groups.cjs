/*
 * Page groups, the page overview and tabs in one place, with a real mouse, a touch screen and keys
 * (docs/telemetry-designer.md "Pages in groups"). Run: serve the app
 * (npx vite --host 127.0.0.1 --port N --strictPort), then
 *   PLAYWRIGHT_CORE=... BASE_URL=http://127.0.0.1:N [RENDER_DIR=folder] node scripts/check-page-groups.cjs
 */
const path = require('node:path');
const { chromium } = require(process.env.PLAYWRIGHT_CORE || 'playwright-core');
const base = process.env.BASE_URL || 'http://127.0.0.1:5173';
const out = process.env.RENDER_DIR;
let bad = 0;
const ok = (what, yes, note = '') => {
  if (!yes) bad++;
  console.log(`${yes ? 'ok' : 'NOT OK'}  ${what}${note ? `  (${note})` : ''}`);
};
const errors = [];

(async () => {
  const browser = await chromium.launch({ executablePath: process.env.CHROME_BIN || '/usr/bin/chromium' });
  const page = async (width, height, { touch = false, input = 'pointer', theme = null } = {}) => {
    const ctx = await browser.newContext({ viewport: { width, height }, reducedMotion: 'reduce', hasTouch: touch });
    await ctx.addInitScript(([i, t]) => {
      if (localStorage.getItem('checked')) return;
      localStorage.setItem('checked', '1');
      localStorage.setItem('starorg.cockpit.display.design', 'design-groups01');
      localStorage.setItem('starorg.cockpit.display.input', i);
      if (t) localStorage.setItem('starorg.cockpit.display.theme', t);
    }, [input, theme]);
    const p = await ctx.newPage();
    p.setDefaultTimeout(8000);
    p.on('pageerror', (e) => errors.push(String(e)));
    return p;
  };
  const live = async (p, context = 'ship', more = '') => {
    await p.goto(`${base}?window=display&backend=mock&state=ready&theme=dark&telemetry=missions&designer=groups&context=${context}${more}`);
    await p.locator('.dz-view').waitFor({ timeout: 20000 });
    await p.waitForTimeout(700);
  };
  const shot = (p, name) => (out ? p.screenshot({ path: path.join(out, `${name}.png`) }) : null);
  const row = (p) => p.locator('.dz-view [role=tablist][aria-label^="Pages of"]');
  const tabs = (p) => row(p).locator('[role=tab]').evaluateAll((els) => els.filter((e) => getComputedStyle(e).visibility !== 'hidden').map((e) => e.childNodes[0].textContent.trim()));
  const here = (p) => row(p).locator('[aria-selected=true]').evaluate((e) => e.childNodes[0].textContent.trim());
  const tab = (p, name) => row(p).locator('[role=tab]', { hasText: name });
  const small = (p) => p.locator('.dz-view > div:first-child button, .dz-view .dz-tab, [data-overview] button').evaluateAll((els) => els.filter((e) => getComputedStyle(e).visibility !== 'hidden').map((e) => ({ t: e.textContent.trim(), r: e.getBoundingClientRect() })).filter(({ r }) => r.width < 43.5 || r.height < 43.5).map(({ t, r }) => `${t} ${r.width}x${r.height}`));

  // ---- Wide, mouse ----
  let p = await page(1920, 1080);
  await live(p);
  ok('the main row has no page of a group, shared pages last', JSON.stringify(await tabs(p)) === JSON.stringify(['Flight', 'Turret', 'Ground vehicle', 'On foot', 'Mining', 'Missions', 'Stats']), (await tabs(p)).join(', '));
  await shot(p, 'wide-flight');
  await p.getByRole('button', { name: /^All pages/ }).first().click();
  const over = p.locator('[data-overview]');
  await over.waitFor();
  ok('the overview has every page once', (await over.locator('[data-page]').count()) === 11);
  ok('the page shown is marked and has the focus', await p.evaluate(() => document.activeElement?.getAttribute('aria-current') === 'page' && /Here/.test(document.activeElement.textContent)));
  await shot(p, 'wide-overview');
  await p.keyboard.press('ArrowRight');
  await p.keyboard.press('Enter');
  ok('keys pick a page in the overview', (await here(p)) === 'Targets', await here(p));
  ok('inside a group: its pages, then the shared ones', JSON.stringify(await tabs(p)) === JSON.stringify(['Targets', 'Power', 'Landing', 'Missions', 'Stats']), (await tabs(p)).join(', '));
  await p.keyboard.press('PageDown');
  ok('Page Down goes to the next page of the group', (await here(p)) === 'Power');
  await shot(p, 'wide-group');
  await p.getByRole('button', { name: 'Back to Flight' }).click();
  ok('Back goes to the page above', (await here(p)) === 'Flight');
  await p.getByRole('button', { name: /^All pages/ }).first().click();
  await over.waitFor();
  await p.keyboard.press('Escape');
  ok('Escape closes the overview only', (await over.count()) === 0 && (await p.locator('.dz-view').count()) === 1);
  ok('the focus goes back to its button', await p.evaluate(() => /All pages/.test(document.activeElement?.getAttribute('aria-label') ?? '')));
  // Shared: stays, Back leads to the page behind.
  await tab(p, 'Stats').click();
  ok('a shared page opens', (await here(p)) === 'Stats');
  await p.waitForTimeout(1500);
  ok('and stays', (await here(p)) === 'Stats');
  await p.getByRole('button', { name: 'Follow again' }).click();
  ok('Follow again leaves it', (await here(p)) === 'Flight');
  await tab(p, 'Missions').click();
  await p.getByRole('button', { name: 'Back to Flight' }).click();
  ok('Back leaves it for the page for now', (await here(p)) === 'Flight' && (await p.getByRole('button', { name: 'Follow again' }).count()) === 0);
  // Tabs in one place.
  const strip = p.locator('.dz-tabs');
  ok('three tabs in one place, the first open', (await strip.locator('[role=tab]').count()) === 3 && (await strip.locator('[role=tab]').first().getAttribute('aria-selected')) === 'true');
  const drawn = async () => (await p.locator('.dz-tabbed-body .cp-body').boundingBox()).height;
  ok('the open panel is drawn under its tabs', (await drawn()) > 300, `${await drawn()} px`);
  ok('a tab that is not open and at a caution has a mark, and does not open', (await strip.locator('[role=tab]').nth(2).locator('.dz-tab-mark').count()) === 1 && (await strip.locator('.dz-tab-mark').count()) === 1);
  await strip.locator('[role=tab]').nth(1).click();
  await shot(p, 'wide-tab2');
  ok('a click opens the second', (await strip.locator('[role=tab]').nth(1).getAttribute('aria-selected')) === 'true' && (await p.locator('.dz-tabbed-body .cp').count()) === 1);
  await p.keyboard.press('ArrowRight');
  ok('open, the mark is gone', (await strip.locator('.dz-tab-mark').count()) === 0);
  ok('an arrow opens the third and takes the focus along', await p.evaluate(() => document.activeElement?.matches('.dz-tab[aria-selected=true]:last-child')));
  await tab(p, 'Turret').click();
  await tab(p, 'Flight').click();
  ok('the open tab is remembered', (await strip.locator('[role=tab]').nth(2).getAttribute('aria-selected')) === 'true');
  // The keys on a panel.
  await p.locator('.cp button', { hasText: 'All pages' }).click();
  ok('the panel key opens the overview', (await over.count()) === 1);
  await over.getByRole('button', { name: 'Back' }).click();
  ok('Back in the overview closes it', (await over.count()) === 0);
  const has = (what) => p.evaluate((w) => (w === 'key' ? !!document.activeElement?.closest('.cp') && /All pages/.test(document.activeElement.textContent) : w === 'tab' ? !!document.activeElement?.matches('.dz-view [role=tab][aria-selected=true]') : document.activeElement?.id.endsWith('-page')), what);
  ok('the focus is on the panel key again', await has('key'));
  await p.keyboard.press('Enter');
  await over.waitFor();
  await p.keyboard.press('Escape');
  await over.waitFor({ state: 'detached' });
  ok('after Escape too', await has('key'));
  await p.keyboard.press('Enter');
  await over.waitFor();
  await over.locator('[data-page]', { hasText: 'Power' }).click();
  await over.waitFor({ state: 'detached' });
  ok('a page picked: the focus is on its tab, the key went with its page', (await here(p)) === 'Power' && (await has('tab')));
  await p.getByRole('button', { name: 'Back to Flight' }).click();
  await p.waitForTimeout(100);
  ok('after Back the focus is on the tab shown', (await here(p)) === 'Flight' && (await has('tab')));
  // Escape with the focus in the header row, in full screen.
  const full = () => p.locator('#td-mode').getAttribute('aria-label').then((t) => /full ?screen/i.test(t));
  await p.keyboard.press('F11');
  await p.waitForTimeout(300);
  ok('full screen is on', await full());
  await p.getByRole('button', { name: /^All pages/ }).first().click();
  await over.waitFor();
  await row(p).locator('[aria-selected=true]').focus();
  await p.keyboard.press('Escape');
  await p.waitForTimeout(200);
  ok('Escape from the header row closes the overview, not full screen', (await over.count()) === 0 && (await full()));
  await p.context().close();

  // ---- View only: no page controls, the page follows ----
  p = await page(1920, 1080, { input: 'view' });
  await live(p);
  const plate = p.locator('[data-overview]');
  const title = () => p.locator('.dz-view [id$="-page"]').getAttribute('aria-label');
  ok('view only: no row of pages', (await row(p).count()) === 0 && (await title()) === 'Flight');
  await p.locator('.cp button', { hasText: 'All pages' }).click();
  await plate.waitFor();
  await p.keyboard.press('Escape');
  await plate.waitFor({ state: 'detached' });
  await p.locator('.cp button', { hasText: 'All pages' }).click();
  await plate.locator('[data-page]', { hasText: 'Stats' }).click();
  await p.waitForTimeout(300);
  ok('view only: a shared page opens', (await title()) === 'Stats');
  await live(p);
  ok('view only: after a restart the page for now is shown', (await title()) === 'Flight', await title());
  await p.context().close();

  // ---- A draft with tabs: the review, a comment on a panel behind a tab, the picture ----
  p = await page(1600, 1100);
  await p.goto(`${base}?state=ready&telemetry=on&screen=tele-screens&drafts=tabs&theme=dark&delay=0`);
  await p.getByRole('button', { name: 'Open live view' }).first().click();
  const drawn2 = p.locator('[data-draft-drawn]');
  await drawn2.locator('.dz-tabbed').waitFor();
  const isOpen = () => drawn2.locator('.dz-tab[data-open]').textContent().then((t) => t.trim());
  const first = await isOpen();
  await drawn2.locator('[data-place-picker] button').nth(1).click();
  ok('draft: a tab is picked beside the drawing', (await isOpen()) !== first, `${first} -> ${await isOpen()}`);
  await shot(p, 'draft-tabs');
  await p.waitForTimeout(700);
  const third = await drawn2.locator('.dz-tab').nth(2).boundingBox();
  await p.mouse.click(third.x + third.width / 2, third.y + third.height / 2);
  ok('draft: a click on a tab opens it', (await isOpen()) === 'Second face', await isOpen());
  const words = p.locator('[data-draft-workspace] textarea').first();
  await words.fill('Larger, please');
  await p.getByRole('button', { name: /^Send/ }).first().click();
  await p.locator('[data-draft-mark]').waitFor();
  ok('draft: the comment is on that panel', /Second face/.test(await p.locator('[data-comment]').first().textContent()), (await p.locator('[data-comment]').first().textContent()).trim().slice(0, 80));
  await drawn2.locator('[data-place-picker] button').first().click();
  await p.waitForTimeout(300);
  const mark = await p.locator('[data-draft-mark]').boundingBox();
  const at3 = await drawn2.locator('.dz-tab').nth(2).boundingBox();
  ok('draft: with another tab open its mark is on its tab', Math.abs(mark.x - at3.x) < 12 && Math.abs(mark.y - at3.y) < 12, `${Math.round(mark.x)} ${Math.round(at3.x)}`);
  await shot(p, 'draft-mark');
  await p.locator('[data-comment] button').first().click();
  await p.waitForTimeout(300);
  ok('draft: showing the comment opens its tab', (await isOpen()) === 'Second face');
  const png = (tab) => p.evaluate(async (t) => {
    const m = globalThis.__designDrafts;
    const id = `picture-tab-${t}`;
    m.ask({ id, shape: null, page: 1, tab: t, width: 640, document: m.handlers.design_drafts_get().drafts[0].document });
    for (let i = 0; i < 120; i++) {
      const a = m.answers.find((x) => x.id === id);
      if (a) return a;
      await new Promise((r) => setTimeout(r, 100));
    }
    return { error: 'no answer' };
  }, tab);
  const [one, two, four] = [await png(1), await png(2), await png(4)];
  ok('picture: another tab, another picture', !!one.png && !!two.png && one.png !== two.png, one.error ?? two.error ?? '');
  ok('picture: a tab that is not there is told', /3 tabs/.test(four.error ?? ''), four.error);
  if (out && two.png) require('node:fs').writeFileSync(path.join(out, 'picture-tab2.png'), Buffer.from(two.png, 'base64'));
  await p.context().close();

  // ---- A long narrow touch strip ----
  p = await page(1280, 400, { touch: true, input: 'touch' });
  await live(p);
  ok('strip: nothing to press under 44 px', !(await small(p)).length, (await small(p)).join('; '));
  await shot(p, 'strip');
  await p.getByRole('button', { name: /^All pages/ }).first().tap();
  await over.waitFor().catch(() => {});
  await p.locator('[data-overview]').waitFor();
  ok('strip: the overview too', !(await small(p)).length, (await small(p)).join('; '));
  await shot(p, 'strip-overview');
  await p.context().close();

  // ---- A phone ----
  p = await page(390, 844, { touch: true, input: 'touch' });
  await live(p, 'foot');
  const shown = await tabs(p);
  ok('phone: the page for what the player does is in the row, the rest in the overview', shown.includes('On foot') && shown.length < 7, shown.join(', '));
  ok('phone: nothing to press under 44 px', !(await small(p)).length, (await small(p)).join('; '));
  const wide = await p.locator('.dz-view > div').first().evaluate((e) => [...e.children].some((c) => c.getBoundingClientRect().right > innerWidth + 1));
  ok('phone: the row fits the width', !wide);
  await shot(p, 'phone');
  await p.getByRole('button', { name: /^All pages/ }).first().tap();
  await p.locator('[data-overview]').waitFor();
  await shot(p, 'phone-overview');
  await p.locator('[data-overview] [data-page]', { hasText: 'Power' }).tap();
  ok('phone: a tap opens a page of a group', (await here(p)) === 'Power');
  await shot(p, 'phone-group');
  await p.context().close();

  // ---- A paired device: its own Back closes the overview ----
  p = await page(390, 844, { touch: true, input: 'touch' });
  await p.goto(`${base}/remote.html?backend=mock&state=ready&theme=dark&telemetry=missions&screens=1&view=screens&screen=builtin-design-dashboard`);
  await p.locator('.dz-view').waitFor({ timeout: 20000 });
  await p.waitForTimeout(500);
  const all = p.getByRole('button', { name: /^All pages/ });
  if (await all.count()) {
    await all.first().tap();
    await p.locator('[data-overview]').waitFor();
    await shot(p, 'device-overview');
    await p.goBack().catch(() => {});
    await p.waitForTimeout(200);
    ok('device: its Back closes the overview and stays on the screen', (await p.locator('[data-overview]').count()) === 0 && (await p.locator('.dz-view').count()) === 1);
    await all.first().tap();
    await p.locator('[data-overview] [data-page]').last().tap();
    await p.waitForTimeout(200);
    ok('device: a page picked, still on the screen', (await p.locator('[data-overview]').count()) === 0 && (await p.locator('.dz-view').count()) === 1);
  } else ok('device: a ready-made screen with pages', false);
  await p.context().close();

  // ---- The editor ----
  p = await page(1600, 1000);
  await p.goto(`${base}?state=ready&telemetry=on&screen=tele-designer&dtab=screens&designer=demo&dedit=design-demo0001&theme=dark&delay=0`);
  await p.locator('.dz-shell').waitFor({ timeout: 20000 });
  await p.waitForTimeout(400);
  const pages = p.getByRole('radiogroup', { name: 'Pages' });
  await pages.getByRole('radio', { name: /Systems/ }).click();
  await p.getByLabel('Belongs under').selectOption({ label: 'Flight' });
  ok('editor: a page put under another', (await pages.getByRole('radio', { name: /Under Flight: Systems/ }).count()) === 1);
  ok('editor: a page under another cannot be shared', (await p.getByText('Always one press away').count()) === 0);
  await shot(p, 'editor-page');
  await p.getByRole('button', { name: 'Undo' }).first().click();
  ok('editor: Undo takes it out again', (await pages.getByRole('radio', { name: /Under Flight/ }).count()) === 0);
  await p.getByLabel(/Always one press away/).check();
  ok('editor: a page shared', (await pages.getByRole('radio', { name: /always one press away/ }).count()) === 1);
  await pages.getByRole('radio', { name: /Flight/ }).click();
  await p.locator('.dz-overlay .dz-el').first().click();
  const said = p.locator('.dz-main p[aria-live=polite].sr-only').first();
  let added = '';
  await p.getByRole('button', { name: 'Add a tab' }).click();
  await p.getByRole('searchbox').or(p.locator('.dz-cat input')).first().fill('Fuel');
  await p.waitForTimeout(200);
  const rows = p.locator('.dz-cat ul button, .dz-cat li button').filter({ hasText: /fuel/i });
  const n = await rows.count();
  for (let i = 0; i < n && !/added as a tab/.test(added); i++) {
    await rows.nth(i).click();
    await p.waitForTimeout(120);
    added = await said.textContent();
  }
  ok('editor: a panel added as a tab', /added as a tab/.test(added), added);
  ok('editor: the place shows its tabs', (await p.locator('.dz-stage .dz-tabs [role=tab]').count()) === 2);
  await p.waitForTimeout(200);
  await shot(p, 'editor-tabs');
  await p.locator('.dz-insp').getByRole('button', { name: /^Remove the tab/ }).last().click();
  ok('editor: a tab removed', (await p.locator('.dz-stage .dz-tabs').count()) === 0);
  await p.getByRole('button', { name: 'Undo' }).first().click();
  await p.getByRole('button', { name: 'Save' }).first().click();
  await p.waitForTimeout(300);
  ok('editor: it saves', (await p.getByText('unsaved').count()) === 0);

  ok('no page errors', !errors.length, errors.join('; '));
  await browser.close();
  console.log(bad ? `${bad} not ok` : 'all ok');
  process.exit(bad ? 1 : 0);
})().catch((e) => {
  console.error(e);
  process.exit(2);
});
