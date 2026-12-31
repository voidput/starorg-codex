// Headless check of a ship list that comes by link (starorg-codex://fleet/import): it opens the
// import dialog in paste mode with the list in it, checks and imports nothing by itself, never
// replaces the user's text, report or running import, and does not come back. Mock backend
// (`?fleetlink=`, `__fleetLink([...])`), made-up ships. Pictures at SIZES=WxH,... go to
// $RENDER_DIR/fleet-link (default ../../.tmp/renders). Never opens a window.
const { chromium } = require(process.env.PLAYWRIGHT_CORE || 'playwright-core');
const OUT = (process.env.RENDER_DIR || require('path').resolve(__dirname, '../../.tmp/renders')) + '/fleet-link';
const BASE = (process.env.BASE_URL || 'http://127.0.0.1:4317/') + '?state=ready&theme=dark';
require('fs').mkdirSync(OUT, { recursive: true });
const results = [];
const check = (name, ok, info = '') => results.push(`${ok ? 'PASS' : 'FAIL'} ${name}${info && !ok ? ` (${info})` : ''}`);
const LIST = 'Kestrel Kite,2x Orbit Works Lantern';
const LINES = LIST.replace(',', '\n');

(async () => {
  const browser = await chromium.launch({ headless: true });
  const errors = [];
  const open = async (query, size = [1280, 800]) => {
    const page = await browser.newPage({ viewport: { width: size[0], height: size[1] }, reducedMotion: 'reduce' });
    page.setDefaultTimeout(6000);
    page.on('pageerror', (e) => errors.push(e.message));
    await page.goto(`${BASE}&delay=0${query}`);
    await page.waitForSelector('#page-title');
    return page;
  };
  const dialog = (p) => p.getByRole('dialog', { name: 'Import your fleet' });
  const box = (p) => dialog(p).locator('textarea');
  const calls = (p) => p.evaluate(() => window.__mockCounts.fleet_import ?? 0);
  const send = (p, ships) => p.evaluate((s) => window.__fleetLink(s), ships);
  const offer = (p) => p.locator('[data-link-offer]');
  const note = (p) => p.locator('[data-link-note]');
  const settle = (p) => p.waitForTimeout(250);
  const closed = (p) => dialog(p).waitFor({ state: 'detached' });

  // A cold start on another screen.
  let p = await open(`&screen=home&fleet=imported&fleetlink=${encodeURIComponent(LIST)}`);
  await box(p).waitFor();
  await settle(p);
  check('a cold start opens Ships', (await p.locator('#page-title').textContent()).includes('Ships'));
  check('paste mode with the list', (await box(p).inputValue()) === LINES, await box(p).inputValue());
  check('the dialog says where it came from', /came from a link.*until you press Import/.test(await note(p).textContent()));
  check('the focus is in the dialog', await p.evaluate(() => !!document.activeElement?.closest('[data-slot=dialog-content]')));
  check('nothing was checked or imported', (await calls(p)) === 0, `${await calls(p)}`);
  const wrote = await p.evaluate(() => [...window.__mockCalls].filter((c) => /^(save|set|fleet_(import|match|clear)|apply)/.test(c)));
  check('nothing was saved', wrote.length === 0, wrote.join());
  await p.keyboard.press('Escape');
  await closed(p);
  await p.getByRole('button', { name: 'Import fleet' }).click();
  await dialog(p).getByRole('radio', { name: 'Paste a list' }).or(dialog(p).getByRole('button', { name: 'Paste a list' })).first().click();
  check('opened again: the list is gone', (await box(p).inputValue()) === '' && (await note(p).count()) === 0);

  // Typed text stays; the user picks.
  await box(p).fill('Volmer Pike');
  await send(p, ['Kestrel Kite']);
  await offer(p).waitFor();
  check('typed text stays', (await box(p).inputValue()) === 'Volmer Pike');
  await offer(p).getByRole('button', { name: 'Keep mine' }).click();
  check('Keep mine keeps it', (await box(p).inputValue()) === 'Volmer Pike' && (await offer(p).count()) === 0);
  await send(p, ['Kestrel Kite']);
  await send(p, LIST.split(','));
  await offer(p).getByText('2 entries').waitFor();
  await offer(p).getByRole('button', { name: "Use the link's list" }).click();
  check("Use the link's list: the latest one", (await box(p).inputValue()) === LINES);
  check('still nothing checked', (await calls(p)) === 0);

  // A report stays, and a click imports what it shows.
  await dialog(p).getByRole('button', { name: 'Check list' }).click();
  await dialog(p).getByText('Matched ships').waitFor();
  check('the check is one click', (await calls(p)) === 1);
  await send(p, ['Volmer Pike']);
  await offer(p).waitFor();
  check('a report stays', await dialog(p).getByText('Matched ships').isVisible());
  await dialog(p).getByRole('button', { name: /^(?:Import \d|.*and import$)/ }).click();
  await box(p).waitFor();
  check('after the import the list that came meanwhile is next', (await box(p).inputValue()) === 'Volmer Pike' && (await calls(p)) === 2, `${await box(p).inputValue()} ${await calls(p)}`);
  await p.keyboard.press('Escape');
  await closed(p);

  // Typed text left in a closed dialog is the user's too.
  await p.getByRole('button', { name: 'Import fleet' }).click();
  await dialog(p).getByText('Paste a list').click();
  await box(p).fill('My own list');
  await p.keyboard.press('Escape');
  await closed(p);
  await send(p, ['Kestrel Kite']);
  await offer(p).waitFor();
  check('text left in the closed dialog stays', (await box(p).inputValue()) === 'My own list');
  await p.close();

  // The user replaces a link's list with their own: it is theirs from then on.
  p = await open('&screen=ships&fleet=imported');
  await p.getByRole('button', { name: 'Import fleet' }).waitFor();
  await send(p, ['Kestrel Kite']);
  await note(p).waitFor();
  await box(p).fill('My own list');
  check('a replaced list is no longer called a link\'s', (await note(p).count()) === 0);
  await p.keyboard.press('Escape');
  await closed(p);
  await p.getByRole('button', { name: 'Import fleet' }).click();
  await dialog(p).getByText('Paste a list').click();
  check('and stays when the dialog closes', (await box(p).inputValue()) === 'My own list');
  await p.close();

  // A running check (slow mock) is not disturbed.
  p = await open('&screen=ships&fleet=imported&slow=fleet_import:1200');
  await p.getByRole('button', { name: 'Import fleet' }).click();
  await dialog(p).getByRole('button', { name: 'Choose file and check' }).click();
  await send(p, ['Kestrel Kite']);
  await offer(p).waitFor();
  check('while a check runs the list cannot be taken', await offer(p).getByRole('button', { name: "Use the link's list" }).isDisabled());
  await dialog(p).getByText('Matched ships').waitFor();
  check('the check ends in its report', await offer(p).isVisible());
  await p.close();

  // Another dialog is open: the list waits under it.
  p = await open('&screen=ships&fleet=review');
  await p.getByRole('button', { name: 'Review' }).click();
  await p.getByText('Match ships by hand').waitFor();
  await send(p, ['Kestrel Kite']);
  await settle(p);
  check('another dialog is not covered', (await dialog(p).count()) === 0 && (await p.getByText('Match ships by hand').isVisible()));
  await p.keyboard.press('Escape');
  await box(p).waitFor();
  check('then the list opens', (await box(p).inputValue()) === 'Kestrel Kite');
  await p.close();

  // No game data yet: said, kept, and shown once the data is read.
  const waiting = (q) => q.locator('[data-fleet-link-waiting]');
  p = await open(`&screen=home&fleet=nodata&fleetlink=${encodeURIComponent(LIST)}`);
  await waiting(p).waitFor();
  check('no game data: the list waits, said on the page', /2 entries/.test(await waiting(p).textContent()) && (await dialog(p).count()) === 0);
  await p.getByRole('button', { name: 'Read game data' }).click();
  await box(p).waitFor();
  check('after reading it opens', (await box(p).inputValue()) === LINES && (await waiting(p).count()) === 0);
  await p.close();
  p = await open(`&screen=ships&fleet=nodata&fleetlink=${encodeURIComponent(LIST)}`);
  await waiting(p).getByRole('button', { name: 'Discard list' }).click();
  check('Discard drops it', (await waiting(p).count()) === 0);
  await p.close();

  // An edited list is the user's work: closing the dialog keeps it.
  p = await open('&screen=ships&fleet=imported');
  await p.getByRole('button', { name: 'Import fleet' }).waitFor();
  await send(p, LIST.split(','));
  await note(p).waitFor();
  await box(p).fill(`${LINES}\nMy own ship`);
  await p.keyboard.press('Escape');
  await closed(p);
  await p.getByRole('button', { name: 'Import fleet' }).click();
  await dialog(p).getByText('Paste a list').click();
  check('an edited list stays when the dialog closes', (await box(p).inputValue()) === `${LINES}\nMy own ship`);
  check('and still says it came from a link', (await note(p).count()) === 1);
  await p.close();

  // A waiting list goes when the user goes elsewhere, or after 10 minutes; a message says so.
  const dropped = (q) => q.getByText('The ship list from a link was dropped');
  p = await open(`&screen=ships&fleet=nodata&fleetlink=${encodeURIComponent(LIST)}`);
  await waiting(p).waitFor();
  await p.getByRole('main').focus();
  await p.keyboard.press('Alt+1');
  await dropped(p).waitFor();
  check('leaving Ships drops a waiting list, and says so', !(await p.locator('#page-title').textContent()).includes('Ships'));
  await p.close();
  p = await browser.newPage({ viewport: { width: 1280, height: 800 }, reducedMotion: 'reduce' });
  p.setDefaultTimeout(6000);
  p.on('pageerror', (e) => errors.push(e.message));
  await p.clock.install();
  await p.goto(`${BASE}&delay=0&screen=ships&fleet=nodata&fleetlink=${encodeURIComponent(LIST)}`);
  await waiting(p).waitFor();
  await p.clock.fastForward('09:00');
  check('it still waits after 9 minutes', (await waiting(p).count()) === 1);
  await p.clock.fastForward('01:05');
  await dropped(p).waitFor();
  check('and is gone after 10', (await waiting(p).count()) === 0);
  await p.close();

  // Unsaved changes on another page: staying there drops the list, going on opens it.
  for (const go of ['Stay', 'Discard changes']) {
    p = await open('&screen=enhancements&fleet=imported');
    await p.getByRole('main').getByRole('switch').first().click();
    await p.getByText('Unsaved changes').first().waitFor();
    await send(p, LIST.split(','));
    await p.getByRole('heading', { name: 'Save your changes first?' }).waitFor();
    await p.getByRole('dialog').getByRole('button', { name: go }).click();
    if (go === 'Stay') {
      await dropped(p).waitFor();
      await p.getByRole('main').focus();
      await p.keyboard.press('Alt+6');
      await p.getByRole('dialog').getByRole('button', { name: 'Discard changes' }).click();
      await p.getByRole('dialog').waitFor({ state: 'detached' });
      await settle(p);
      check('Stay: no import dialog later', (await dialog(p).count()) === 0);
    } else {
      await box(p).waitFor();
      check('going on opens the list', (await box(p).inputValue()) === LINES);
    }
    await p.close();
  }

  // Pictures, and that the dialog fits.
  const long = Array.from({ length: 200 }, (_, i) => `${i + 1}x Orbit Works Lantern`);
  const sizes = (process.env.SIZES || '480x600,900x600,1280x800,2560x1180').split(',').map((s) => s.split('x').map(Number));
  for (const size of sizes) {
    const tag = size.join('x');
    p = await open('&screen=ships&fleet=imported', size);
    await p.getByRole('button', { name: 'Import fleet' }).waitFor();
    const fits = async (what) => {
      await settle(p);
      const o = await p.evaluate(() => {
        const d = document.querySelector('[data-slot=dialog-content][data-state=open]');
        const r = d.getBoundingClientRect();
        const last = [...d.querySelectorAll('button')].map((b) => b.getBoundingClientRect());
        return { x: document.documentElement.scrollWidth - innerWidth, wide: d.scrollWidth - d.clientWidth, out: Math.max(0, r.bottom - innerHeight, -r.top, r.right - innerWidth, -r.left), cut: last.filter((b) => b.right > r.right + 1).length };
      });
      check(`${what} fits ${tag}`, o.x <= 0 && o.wide <= 0 && o.out <= 0 && !o.cut, JSON.stringify(o));
      await p.screenshot({ path: `${OUT}/${what}-${tag}.png` });
    };
    await send(p, long);
    await note(p).waitFor();
    await fits('list');
    await box(p).fill('My own list');
    await send(p, LIST.split(','));
    await offer(p).waitFor();
    await fits('offer');
    await dialog(p).getByRole('button', { name: 'Check list' }).click();
    await dialog(p).getByText('Matched ships').waitFor();
    await fits('report');
    await p.close();
  }
  await browser.close();
  console.log(results.join('\n'));
  console.log(errors.length ? `page errors:\n${errors.join('\n')}` : 'no page errors');
  if (errors.length || results.some((r) => r.startsWith('FAIL'))) process.exit(1);
})().catch((e) => {
  console.log(results.join('\n'));
  console.error(e);
  process.exit(1);
});
