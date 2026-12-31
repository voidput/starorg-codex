/*
 * App switches and the header row with a real mouse and touch (docs/telemetry-designer.md):
 * a display's header row on every page, each switch following what the app says, a refused press
 * rolled back, the relay only asked for, a phone that never switches, narrow screens.
 * Run: serve the app (npx vite --host 127.0.0.1 --port N --strictPort), then
 *   PLAYWRIGHT_CORE=... BASE_URL=http://127.0.0.1:N [RENDER_DIR=folder] node scripts/check-app-switches.cjs
 */
const path = require('node:path');
const { chromium } = require(process.env.PLAYWRIGHT_CORE || 'playwright-core');
const base = (process.env.BASE_URL || 'http://127.0.0.1:5173').replace(/\/$/, '');
const out = process.env.RENDER_DIR;
let bad = 0;
const ok = (what, yes, note = '') => {
  if (!yes) bad++;
  console.log(`${yes ? 'ok' : 'NOT OK'}  ${what}${note ? `  (${note})` : ''}`);
};
const HEAD = '[aria-label="Header row"]';

(async () => {
  const browser = await chromium.launch({ executablePath: process.env.CHROME_BIN || '/usr/bin/chromium' });
  const errors = [];
  const open = async (url, { w = 1707, h = 480, look = null, input = 'touch', win = 'display' } = {}) => {
    const ctx = await browser.newContext({ viewport: { width: w, height: h }, reducedMotion: 'reduce', hasTouch: input === 'touch' });
    const p = await ctx.newPage();
    p.setDefaultTimeout(25000);
    p.on('pageerror', (e) => errors.push(String(e)));
    await p.addInitScript(([win, look, input]) => {
      if (look) localStorage.setItem(`starorg.cockpit.${win}.theme`, look);
      localStorage.setItem(`starorg.cockpit.${win}.input`, input);
    }, [win, look, input]);
    await p.goto(`${base}${url}`);
    return p;
  };
  const shot = async (p, name) => (out ? p.screenshot({ path: path.join(out, `${name}.png`) }) : null);
  const key = (p, id) => p.locator(`${HEAD} [data-app-switch="${id}"] button`);
  const state = (p, id) => key(p, id).getAttribute('aria-checked');
  const until = async (p, id, want) => {
    for (let i = 0; i < 40 && (await state(p, id)) !== want; i++) await p.waitForTimeout(100);
    return (await state(p, id)) === want;
  };
  const display = (q = '') => `/?window=display&backend=mock&state=ready&theme=dark&telemetry=triggers&relay=sharing&header=builtin-header${q}`;

  // Nothing set: no header anywhere.
  let p = await open('/?window=display&backend=mock&state=ready&theme=dark&telemetry=triggers');
  await p.locator('.dz-page').waitFor();
  ok('no header row unless one is chosen', (await p.locator(HEAD).count()) === 0);
  await p.context().close();

  p = await open(display());
  await p.locator(HEAD).waitFor();
  await key(p, 'telemetry').waitFor();
  ok('the header row is above the page', (await p.locator(HEAD).boundingBox()).y < (await p.locator('.dz-page').boundingBox()).y);
  // Every page has it: go through the tabs.
  const tabs = await p.locator('.dz-view [role=tab]').count();
  let on = 0;
  for (let i = 0; i < tabs; i++) {
    await p.locator('.dz-view [role=tab]').nth(i).click();
    if (await p.locator(HEAD).isVisible()) on++;
  }
  ok('it is there on every page', tabs > 1 && on === tabs, `${on} of ${tabs}`);
  await shot(p, 'display-wide');

  for (const id of ['telemetry', 'alert_sounds']) {
    const was = await state(p, id);
    const want = was === 'true' ? 'false' : 'true';
    const b = await key(p, id).boundingBox();
    await p.mouse.click(b.x + b.width / 2, b.y + b.height / 2);
    ok(`${id}: a press changes it`, await until(p, id, want), `${was} to ${await state(p, id)}`);
    ok(`${id}: the word says it too`, new RegExp(want === 'true' ? '\\bOn\\b' : '\\bOff\\b').test(await key(p, id).getAttribute('aria-label')), await key(p, id).getAttribute('aria-label'));
    await key(p, id).click();
    ok(`${id}: and back`, await until(p, id, was));
  }
  // The relay is on in this demo: off is direct, on only asks.
  ok('the relay switch reads on while sharing', await until(p, 'relay', 'true'));
  await key(p, 'relay').click();
  ok('relay: stopping is direct', await until(p, 'relay', 'false'));
  await key(p, 'relay').click();
  await p.waitForTimeout(700);
  ok('relay: starting does not start', (await state(p, 'relay')) === 'false', await key(p, 'relay').getAttribute('aria-label'));
  ok('relay: it says where to answer', /Answer it in the app/.test(await key(p, 'relay').getAttribute('aria-label')));
  await shot(p, 'display-relay-asked');
  // Page follow is this window's. A page picked by hand pauses it: a press goes on following.
  if ((await state(p, 'page_follow')) !== 'true') await key(p, 'page_follow').click();
  await until(p, 'page_follow', 'true');
  const picked = await p.locator('.dz-view [role=tab][aria-selected=true]').evaluate((e) => [...e.parentElement.children].indexOf(e));
  await p.locator('.dz-view [role=tab]').nth(picked === 4 ? 5 : 4).click();
  ok('page follow: paused is not on', /Paused/.test(await key(p, 'page_follow').getAttribute('aria-label')) && (await state(p, 'page_follow')) === 'false');
  await key(p, 'page_follow').click();
  ok('page follow: a press follows again', await until(p, 'page_follow', 'true'));
  await key(p, 'page_follow').click();
  ok('page follow: off, and the bar says so', (await until(p, 'page_follow', 'false')) && (await p.getByText('Following is off').count()) === 1);
  await p.getByRole('button', { name: 'Follow again' }).click();
  ok('page follow: on again from the bar', await until(p, 'page_follow', 'true'));
  await p.context().close();

  // Refused: back to what holds, with the reason. Slow: on its way, not on.
  p = await open(display('&fail=app_switch_set&delay=0'));
  await key(p, 'alert_sounds').waitFor();
  const held = await state(p, 'alert_sounds');
  await key(p, 'alert_sounds').click();
  await p.waitForTimeout(600);
  ok('a refused press changes nothing', (await state(p, 'alert_sounds')) === held);
  ok('and says so', /\. ./.test(await key(p, 'alert_sounds').getAttribute('aria-label')), await key(p, 'alert_sounds').getAttribute('aria-label'));
  await p.context().close();
  p = await open(display('&slow=app_switch_set:1500'));
  await key(p, 'alert_sounds').waitFor();
  const before = await state(p, 'alert_sounds');
  await key(p, 'alert_sounds').click();
  await p.waitForTimeout(400);
  ok('on its way it is not shown as done', (await p.locator(`${HEAD} [data-app-switch="alert_sounds"] .cp-key`).getAttribute('data-look')) === 'moving');
  ok('then it is what the app says', await until(p, 'alert_sounds', before === 'true' ? 'false' : 'true'));
  await p.context().close();

  // A panel that is gone.
  p = await open('/?window=display&backend=mock&state=ready&theme=dark&telemetry=triggers&header=panel-gone');
  await p.locator('.dz-page').waitFor();
  ok('a deleted panel is no header and no word', (await p.locator(HEAD).count()) === 0);
  await p.context().close();

  // Sizes and themes.
  for (const [name, w, h] of [['wide', 1707, 480], ['upright', 480, 1707], ['desk', 1920, 1080], ['small', 390, 844]]) for (const look of ['clean', 'starorg', 'light', 'oled']) {
    p = await open(display(), { w, h, look });
    await key(p, 'telemetry').waitFor();
    await p.waitForTimeout(300);
    const boxes = await p.locator(`${HEAD} button`).evaluateAll((els) => els.map((e) => { const r = e.getBoundingClientRect(); return [r.width, r.height, r.left, r.right]; }));
    const least = [Math.min(...boxes.map((b) => b[0])), Math.min(...boxes.map((b) => b[1]))].map(Math.round);
    ok(`${name} ${look}: every key takes a finger`, least[0] >= 44 && least[1] >= 44, `${boxes.length} keys, least ${least.join(' x ')}`);
    ok(`${name} ${look}: inside the screen`, boxes.every((b) => b[2] >= 0 && b[3] <= w));
    const cut = await p.locator(`${HEAD} .cp-ab *`).evaluateAll((els) => els.filter((e) => e.children.length === 0 && e.textContent.trim() && e.scrollWidth > e.clientWidth + 1 && getComputedStyle(e).display !== 'inline' && e.clientWidth > 1).map((e) => e.textContent.trim()));
    ok(`${name} ${look}: no word is cut`, cut.length === 0, cut.join(', '));
    await shot(p, `theme-${name}-${look}`);
    await p.context().close();
  }

  // The main window: the same press asks its question right there, and the choice in Display settings.
  p = await open('/?backend=mock&state=ready&theme=dark&telemetry=triggers&relay=sharing&screen=tele-screens&header=builtin-header', { w: 1500, h: 950, input: 'pointer', win: 'main' });
  await p.getByRole('button', { name: /^Open .*on/ }).or(p.getByText('Open on...')).or(p.getByText('Open on…')).first().click().catch(async (e) => { await shot(p, 'main-failed'); throw e; });
  await p.getByText('This window').first().click();
  await key(p, 'relay').waitFor().catch(async (e) => { await shot(p, 'main-failed'); throw e; });
  await key(p, 'relay').click();
  await until(p, 'relay', 'false');
  await key(p, 'relay').click();
  await p.waitForTimeout(800);
  const title = p.getByText('Start sharing with');
  const tb = await title.boundingBox().catch(() => null);
  const inSight = tb && (await title.evaluate((e) => { const r = e.getBoundingClientRect(); return e.contains(document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2)); }));
  ok('main window: starting to share opens the question, in sight', !!inSight);
  await shot(p, 'main-relay-question');
  await p.context().close();

  p = await open('/?backend=mock&state=ready&theme=dark&telemetry=triggers&screen=tele-display', { w: 1400, h: 1000, input: 'pointer', win: 'main' });
  const all = p.getByLabel('On all displays');
  await all.waitFor();
  await all.scrollIntoViewIfNeeded();
  ok('display settings: none by default, a display has the same', (await all.inputValue()) === ':none' && (await p.getByLabel('On display 1').inputValue()) === ':same');
  await all.selectOption('builtin-header');
  await p.getByLabel('On display 1').selectOption(':none');
  await p.waitForTimeout(300);
  ok('display settings: both are kept', (await all.inputValue()) === 'builtin-header' && (await p.getByLabel('On display 1').inputValue()) === ':none');
  await shot(p, 'settings');
  await p.context().close();

  p = await open('/?backend=mock&state=ready&theme=dark&telemetry=on&screen=tele-designer&dtab=screens&designer=demo&dedit=design-demo0001&header=builtin-header&delay=0', { w: 1600, h: 1000, input: 'pointer', win: 'main' });
  await p.locator('.dz-frame').first().waitFor();
  await p.getByRole('heading', { name: 'On each screen' }).scrollIntoViewIfNeeded();
  await p.waitForTimeout(500);
  ok('the designer previews have it', (await p.locator(`.dz-frame ${HEAD}`).count()) === 8, `${await p.locator(`.dz-frame ${HEAD}`).count()} of 8`);
  await shot(p, 'designer-previews');
  await p.context().close();

  // A paired device: drawn, never switching.
  p = await open('/remote.html?backend=mock&state=ready&telemetry=triggers&actions=ready&view=screens&screens=1&header=1', { w: 390, h: 844 });
  await p.locator('[data-remote-screens] button').first().click();
  await p.locator(HEAD).waitFor();
  await p.waitForTimeout(400);
  ok('phone: the header row is there', await p.locator(HEAD).isVisible());
  ok('phone: no switch can be pressed', (await p.locator(`${HEAD} button`).count()) === 0);
  ok('phone: it says where', /Set on the PC/.test(await p.locator(HEAD).textContent()));
  await shot(p, 'phone');
  await p.context().close();

  ok('no page error', errors.length === 0, errors.slice(0, 3).join(' | '));
  await browser.close();
  console.log(bad ? `${bad} NOT OK` : 'all ok');
  process.exit(bad ? 1 : 0);
})().catch((e) => {
  console.error(e);
  process.exit(2);
});
