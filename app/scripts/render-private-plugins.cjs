// Headless renders of private plugins on Settings > Add-ons (docs/plans/specs/plugin-sandbox.md,
// sections 13 and 22.15): the keys and the add form, the review with its log question, the
// plugin's own page in every state of PluginPackage.state, the questions of Uninstall and Remove
// a key, the two damaged lists, links and their question, and a build without private plugins. Each step also checks what
// it did. Mock backend (&plugins=private&private=<scenario>); dark and light, SIZES=WxH,...
// (default 1280x800). Never opens a window; nothing is downloaded.
// Output: $RENDER_DIR/private-plugins (default ../../.tmp/renders/private-plugins).
const { chromium } = require(process.env.PLAYWRIGHT_CORE || 'playwright-core');
const OUT = (process.env.RENDER_DIR || require('path').resolve(__dirname, '../../.tmp/renders')) + '/private-plugins';
const BASE = process.env.BASE_URL || 'http://127.0.0.1:4317/';
// A name filter: plain text, part of a shot's name.
const only = process.argv[2] || null;
require('fs').mkdirSync(OUT, { recursive: true });

const ONE = 'tools.starorg.private1';
// Made up: a key line with the shape of a minisign public key.
const LINE = `RW${'Q'.repeat(54)}`;
const list = (p) => p.locator('#private-plugins');
const show = async (el) => {
  await el.waitFor();
  await el.evaluate((n) => n.scrollIntoView({ block: 'start' }));
};
const openPlugin = async (p, id = ONE) => {
  await p.locator(`[data-plugin="${id}"]`).getByRole('button', { name: /^Settings of/ }).click();
  await p.locator('[data-package]').waitFor();
};
const dialog = (p) => p.getByRole('dialog');
/** A plugin link from outside, as mock-plugin-links.ts makes them. */
const link = async (p, kind) => {
  await p.evaluate((k) => window.__pluginLink(k), kind);
  await dialog(p).waitFor();
};
const must = (ok, why) => {
  if (!ok) throw new Error(why);
};
// Developer tools stays off: plugins from a file do not need it.
const own = (scenario) => `&plugins=private&private=${scenario}`;
const makers = async (p) => list(p).getByRole('button', { name: /^Makers you trust/ }).click();
const addForm = async (p) => {
  await makers(p);
  await list(p).getByRole('button', { name: 'Add a maker by hand…' }).click();
};

const STATES = ['blocked_by_starorg', 'list_too_old', 'stop_list_unreadable', 'stop_list_newer', 'held_not_listed', 'not_the_published', 'withdrawn', 'older_than_published', 'needs_newer_app', 'below_minimum', 'key_not_known', 'needs_keyring', 'private_keys_unreadable', 'private_keys_not_opened', 'private_key_gone', 'not_the_installed', 'changing', 'installed_list_unreadable', 'installed_list_not_opened'];

const shots = [
  ['list-no-keys', async (p) => show(list(p)), own('empty')],
  ['list-makers', async (p) => {
    must((await list(p).getByRole('button', { name: 'Remove my key' }).count()) === 0, 'the makers are not folded');
    await makers(p);
    await list(p).getByRole('button', { name: 'Remove my key' }).waitFor();
    await show(list(p));
  }, own('on')],
  ['list-add-key', async (p) => {
    await addForm(p);
    await p.waitForFunction(() => document.activeElement?.id === 'private-key-label');
    await p.keyboard.type('my key');
    await p.keyboard.press('Tab');
    await p.keyboard.type(LINE);
    await show(list(p));
  }, own('empty')],
  ['list-add-key-refused', async (p) => {
    await addForm(p);
    await p.getByLabel('Your name for them').fill('my key');
    await p.getByLabel('Public key').fill('not a key');
    await p.getByRole('button', { name: 'Add this key' }).click();
    await list(p).getByRole('alert').waitFor();
    await show(list(p));
  }, own('empty')],
  ['list-add-key-secret', async (p) => {
    await addForm(p);
    await p.getByLabel('Your name for them').fill('my key');
    await p.getByLabel('Public key').fill(Buffer.from('untrusted comment: rsign encrypted secret key\nmade up\n').toString('base64'));
    await p.getByRole('button', { name: 'Add this key' }).click();
    await list(p).getByText('That was the private key').waitFor();
    must((await p.getByLabel('Public key').inputValue()) === '', 'the private key stayed on the page');
    await show(list(p));
  }, own('empty')],
  ['list-key-added', async (p) => {
    await addForm(p);
    await p.getByLabel('Your name for them').fill('my key');
    await p.getByLabel('Public key').fill(LINE);
    await p.keyboard.press('Tab');
    await p.keyboard.press('Enter');
    await list(p).getByRole('button', { name: 'Install from a file…' }).waitFor();
    await p.waitForFunction(() => document.activeElement?.textContent?.includes('Add a maker'));
    await show(list(p));
  }, own('empty')],
  ['list-kept-data', async (p) => {
    await p.locator('[data-kept]').waitFor();
    await show(list(p));
  }, own('keys')],
  ['list-installed', async (p) => {
    must((await list(p).getByText('Log counter').count()) > 0 && (await list(p).getByText('(my key)').count()) > 0, 'the list does not say its name and its maker');
    must((await p.getByText('Private plugin 1').count()) === 0, 'the slot name is still shown');
    await show(list(p));
  }, own('on')],
  ['list-same-names', async (p) => {
    for (const n of [1, 2]) must((await list(p).getByText(`Log counter (${n})`).count()) > 0, 'two plugins with one name look the same');
    await show(list(p));
  }, own('twins')],
  ['list-both-places-taken', async (p) => show(list(p)), own('full')],
  ['list-keyring-missing', async (p) => show(list(p)), own('no-keyring')],
  ['list-keyring-back', async (p) => {
    await list(p).getByRole('button', { name: 'Try again' }).click();
    await makers(p);
    await list(p).getByRole('button', { name: 'Remove my key' }).waitFor();
    await show(list(p));
  }, own('no-keyring')],
  ['list-keys-unreadable', async (p) => show(list(p)), own('keys-unreadable')],
  ['list-start-anew', async (p) => {
    await list(p).getByRole('button', { name: 'Start the list anew…' }).click();
    must(await dialog(p).getByRole('button', { name: 'Start anew' }).isDisabled(), 'an answer was picked for the user');
    await dialog(p).getByText('Keep its data').click();
  }, own('keys-unreadable')],
  ['list-start-anew-nobodys-data', async (p) => {
    await list(p).getByRole('button', { name: 'Start the list anew…' }).click();
    await dialog(p).getByText('not given to any plugin again').waitFor();
    must((await dialog(p).getByText('It is there again').count()) === 0, 'data nobody owns is promised back');
  }, own('keys-nobodys')],
  ['list-block-list-damaged', async (p) => show(p.locator('[data-package-notice="repair"]')), own('blocklist')],
  ['list-block-list-repaired', async (p) => {
    await p.getByRole('button', { name: 'Repair the block list…' }).click();
    await p.locator('[data-package-notice="repair"]').waitFor({ state: 'detached' });
    await show(list(p));
  }, own('blocklist')],
  ['list-installed-list-damaged', async (p) => show(p.locator('[data-package-notice="remove-all"]')), own('list')],
  ['list-remove-key', async (p) => {
    await makers(p);
    await list(p).getByRole('button', { name: 'Remove my key' }).click();
    must(await dialog(p).getByRole('button', { name: 'Remove', exact: true }).isDisabled(), 'an answer was picked for the user');
    await dialog(p).getByText('Delete its data').click();
  }, own('on')],
  ['list-key-removed', async (p) => {
    await makers(p);
    await list(p).getByRole('button', { name: 'Remove my key' }).click();
    await dialog(p).getByText('Keep its data').click();
    await dialog(p).getByRole('button', { name: 'Remove', exact: true }).click();
    await p.locator('[data-kept]').waitFor();
    await show(list(p));
  }, own('on')],
  ['list-not-in-this-build', async (p) => {
    await p.locator('#plugins').waitFor();
    must((await list(p).count()) === 0, 'plugins from a file show in a build without them');
  }, own('store')],
  ['list-official-samples', async (p) => show(p.locator('[data-plugin="com.example.feed"]')), '&plugins=packages&dev=1'],

  ['review-new-maker', async (p) => {
    await list(p).getByRole('button', { name: 'Install from a file…' }).click();
    await dialog(p).locator('[data-new-maker] [data-fingerprint]').waitFor();
  }, own('empty')],
  ['review-new-maker-installed', async (p) => {
    await list(p).getByRole('button', { name: 'Install from a file…' }).click();
    await dialog(p).getByRole('radio').nth(1).check();
    await dialog(p).getByRole('button', { name: 'Install…' }).click();
    await p.locator('[data-package="ready"]').waitFor();
  }, own('empty')],
  ['review-first', async (p) => {
    await list(p).getByRole('button', { name: 'Install from a file…' }).click();
    await dialog(p).getByText('Pick what it may read first.').waitFor();
    must(await dialog(p).getByRole('button', { name: 'Install…' }).isDisabled(), 'a log level was picked for the user');
  }, own('keys')],
  ['review-picked', async (p) => {
    await list(p).getByRole('button', { name: 'Install from a file…' }).click();
    await dialog(p).getByRole('radio').nth(1).check();
    await dialog(p).locator('[data-review]').getByText('This plugin can send').waitFor();
  }, own('keys')],
  ['review-installed', async (p) => {
    await list(p).getByRole('button', { name: 'Install from a file…' }).click();
    await dialog(p).getByRole('radio').nth(1).check();
    await dialog(p).getByRole('button', { name: 'Install…' }).click();
    await p.locator('[data-package="ready"]').waitFor();
  }, own('keys')],
  ['review-update', async (p) => {
    await openPlugin(p);
    await p.getByRole('button', { name: 'Update from a file…' }).click();
    await dialog(p).getByRole('button', { name: 'Update…' }).waitFor();
    const said = (await dialog(p).locator('[data-renamed]').textContent()).replace(/\s+/g, ' ');
    must(said === 'It is now called “Log counter”. It was called “Event counter”.', said);
    must((await dialog(p).getByRole('heading').first().textContent()).includes('Log counter (my key)'), 'the title does not name the maker');
  }, own('update')],
  ['review-cancelled', async (p) => {
    const b = list(p).getByRole('button', { name: 'Install from a file…' });
    await b.click();
    await dialog(p).waitFor();
    await p.keyboard.press('Escape');
    await dialog(p).waitFor({ state: 'detached' });
    await p.waitForFunction(() => document.activeElement?.textContent?.includes('Install from a file'));
  }, own('keys')],

  ['page-signed-in', async (p) => openPlugin(p), own('on')],
  ['page-all-open', async (p) => {
    await openPlugin(p);
    for (const t of ['Game log', 'Saved on this PC', 'What it may do']) await p.getByRole('button', { name: new RegExp(`^${t}`) }).click();
  }, own('on'), true],
  ['page-connect', async (p) => {
    await openPlugin(p);
    await p.getByRole('button', { name: 'Connect…' }).click();
    await p.getByRole('button', { name: 'Disconnect' }).waitFor();
    await p.getByRole('button', { name: 'Disconnect' }).click();
    await p.getByRole('button', { name: 'Connect…' }).waitFor();
    must((await p.getByText('Finish the sign-in').count()) === 0, 'it waits for the browser after Disconnect');
  }, own('signedout')],
  ['page-address-missing', async (p) => {
    await openPlugin(p);
    must(await p.getByRole('button', { name: 'Connect…' }).isDisabled(), 'Connect works without an address');
    await p.getByText('Enter the address of your server first').waitFor();
  }, own('noaddress')],
  ['page-address-refused', async (p) => {
    await openPlugin(p);
    await p.getByLabel('Address of your server').fill('http://192.0.2.7/');
    await p.getByRole('button', { name: 'Save', exact: true }).click();
    await p.getByRole('alert').waitFor();
    must((await p.getByLabel('Address of your server').inputValue()) === 'http://192.0.2.7/', 'what was typed is gone');
  }, own('noaddress')],
  ['page-address-entered', async (p) => {
    await openPlugin(p);
    await p.getByLabel('Address of your server').fill('https://codex.example.org/welcome?code=1');
    await p.keyboard.press('Enter');
    await p.locator('[data-address="set"]').waitFor();
    await p.waitForFunction(() => [...document.querySelectorAll('input')].some((i) => i.value === 'codex.example.org'));
    must(await p.getByRole('button', { name: 'Connect…' }).isEnabled(), 'Connect is off with an address');
  }, own('noaddress')],
  ['page-address-removed', async (p) => {
    await openPlugin(p);
    await p.locator('[data-address="set"]').getByRole('button', { name: 'Remove' }).click();
    await p.locator('[data-address="missing"]').waitFor();
    must((await p.getByRole('button', { name: 'Disconnect' }).count()) === 0, 'the sign-in outlived the address');
  }, own('server')],
  ['page-connect-waiting', async (p) => {
    await openPlugin(p);
    await p.getByRole('button', { name: 'Connect…' }).click();
    await p.getByText('Finish the sign-in in your browser').waitFor();
  }, own('noanswer')],
  ...['refused', 'failed'].map((end) => [`page-connect-${end}`, async (p) => {
    await openPlugin(p);
    await p.getByRole('button', { name: 'Connect…' }).click();
    await p.locator(`[data-sign-in="${end}"]`).waitFor();
    must(await p.getByRole('button', { name: 'Connect…' }).isEnabled(), 'it cannot be tried again');
  }, own(end)]),
  ['page-switched-off', async (p) => {
    await openPlugin(p);
    await p.getByRole('switch').first().click();
    await p.getByText('Turn the plugin on first.').waitFor();
  }, own('signedout')],
  ['page-data-damaged', async (p) => openPlugin(p), own('data'), true],
  ['page-data-start-empty', async (p) => {
    await openPlugin(p);
    await p.getByRole('button', { name: 'Start with an empty database…' }).click();
    await dialog(p).getByRole('button', { name: 'Start empty' }).waitFor();
  }, own('data')],
  ['page-uninstall', async (p) => {
    await openPlugin(p);
    await p.getByRole('button', { name: 'Uninstall…' }).click();
    must(await dialog(p).getByRole('button', { name: 'Uninstall' }).isDisabled(), 'an answer was picked for the user');
    await dialog(p).getByText('Uninstall Log counter (my key)?').waitFor();
  }, own('on')],
  ['page-uninstalled', async (p) => {
    await openPlugin(p);
    await p.getByRole('button', { name: 'Uninstall…' }).click();
    await dialog(p).getByText('Keep its data').click();
    await dialog(p).getByRole('button', { name: 'Uninstall' }).click();
    await p.locator('[data-kept]').waitFor();
    must((await p.locator(`[data-plugin="${ONE}"]`).count()) === 0, 'the row stayed');
  }, own('on')],
  ['page-links', async (p) => {
    await openPlugin(p);
    await show(p.locator('[data-plugin-opens]'));
    must((await p.getByText('docs.example.org/notes').count()) === 1, 'the address is not shown');
    must((await p.getByRole('button', { name: /^Copy example link/ }).count()) === 2, 'no example link');
  }, own('on')],
  ['page-links-button', async (p) => {
    await openPlugin(p);
    await p.getByRole('button', { name: 'Where to mine' }).click();
    await p.waitForFunction(() => document.getElementById('page-title')?.textContent?.includes('Mining'));
  }, own('on')],
  ['page-links-always', async (p) => {
    await openPlugin(p);
    await link(p, 'page');
    await dialog(p).getByText('Always allow this link').click();
    await dialog(p).getByRole('button', { name: 'Open the page' }).click();
    await p.waitForFunction(() => !document.querySelector('[role=dialog]'));
    await show(p.locator('[data-link="show"]'));
    await p.getByRole('button', { name: 'Ask me again' }).waitFor();
  }, own('on')],
  ['link-question', async (p) => {
    await link(p, 'ask');
    await p.waitForFunction(() => document.activeElement?.textContent?.trim() === 'Cancel');
    must((await dialog(p).getByText('Always allow').count()) === 0, 'always is offered for a link the plugin hears of');
    must(await dialog(p).getByRole('button', { name: 'Give it to the plugin' }).isDisabled(), 'a yes counts at once');
    await p.waitForTimeout(900);
    must(await dialog(p).getByRole('button', { name: 'Give it to the plugin' }).isEnabled(), 'a yes never counts');
  }, own('on')],
  ['link-question-long', async (p) => {
    await link(p, 'many');
    const yes = dialog(p).getByRole('button', { name: 'Give it to the plugin' });
    await p.waitForTimeout(900);
    await dialog(p).getByText('It brings 8 values:').waitFor();
    must((await dialog(p).locator('[data-own-id]').textContent()) === 'org.example.notes', 'the own id is not shown');
    const at = await dialog(p).evaluate((d) => {
      const box = d.getBoundingClientRect();
      const yes = [...d.querySelectorAll('button')].find((b) => b.textContent.includes('Give it'));
      const values = d.querySelector('[data-link-values]');
      const seen = (el) => el.getBoundingClientRect().top < box.bottom;
      return { top: d.scrollTop, seen: seen(yes), after: yes.getBoundingClientRect().top >= values.getBoundingClientRect().bottom, wide: d.scrollWidth > d.clientWidth, own: values.scrollHeight > values.clientHeight + 1, cut: [...values.querySelectorAll('dd')].filter((x) => x.scrollWidth > x.clientWidth + 1).length, focus: document.activeElement.textContent.trim() };
    });
    must(at.top === 0 && !at.seen && at.after && !at.wide && !at.own && !at.cut && at.focus === 'Cancel', JSON.stringify(at));
    must(await yes.isEnabled(), 'a yes never counts');
  }, own('on')],
  ['link-question-long-end', async (p) => {
    await link(p, 'many');
    await p.waitForTimeout(900);
    await dialog(p).evaluate((d) => d.scrollTo(0, d.scrollHeight));
  }, own('on')],
  ['link-question-front', async (p) => {
    await link(p, 'ask');
    const yes = dialog(p).getByRole('button', { name: 'Give it to the plugin' });
    await p.waitForTimeout(900);
    must(await yes.isEnabled(), 'a yes never counts');
    await p.evaluate(() => window.dispatchEvent(new Event('focus')));
    await p.waitForTimeout(100);
    must(await yes.isDisabled(), 'a yes counts right after the window came to the front');
    // A press before the time is over starts it again.
    await p.waitForTimeout(400);
    const b = await yes.boundingBox();
    await p.mouse.click(b.x + b.width / 2, b.y + b.height / 2);
    await p.waitForTimeout(450);
    must(await yes.isDisabled(), 'a press too early does not start the time again');
    await p.waitForTimeout(500);
    must(await yes.isEnabled(), 'a yes never counts again');
  }, own('on')],
  ['link-question-page', async (p) => {
    await link(p, 'page');
    await dialog(p).getByText('Always allow this link').waitFor();
    await p.waitForTimeout(900);
  }, own('on')],
  ['link-question-enter-cancels', async (p) => {
    await link(p, 'ask');
    await p.waitForFunction(() => document.activeElement?.textContent?.trim() === 'Cancel');
    await p.keyboard.press('Enter');
    await dialog(p).waitFor({ state: 'detached' });
    must((await p.getByText('got the link').count()) === 0, 'Enter was a yes');
  }, own('on')],
  ['link-given', async (p) => {
    await link(p, 'ask');
    await dialog(p).getByRole('button', { name: 'Give it to the plugin' }).click();
    await p.getByText('got the link').waitFor();
  }, own('on')],
  ['link-off', async (p) => {
    await link(p, 'off');
    await p.waitForTimeout(900);
  }, own('on')],
  ['link-off-shown', async (p) => {
    await link(p, 'off');
    await dialog(p).getByRole('button', { name: 'Show it in Plugins' }).click();
    await p.locator('[data-package]').waitFor();
  }, own('on')],
  ['link-ignored', async (p) => {
    await p.evaluate(() => window.__pluginLink('ignored'));
    await p.getByText('A plugin link was ignored').waitFor();
  }, own('on')],
  ['page-official-update', async (p) => openPlugin(p, 'com.example.feed'), '&plugins=packages&dev=1', true],
  ['page-official-withdrawn', async (p) => openPlugin(p, 'com.example.fromfile'), '&plugins=packages&dev=1'],
  ['page-official-not-installed', async (p) => openPlugin(p, 'com.example.empty'), '&plugins=packages&dev=1'],
  ...STATES.map((s) => [`state-${s}`, async (p) => {
    await openPlugin(p);
    // The two damaged lists have a notice with a button in its place.
    await p.locator({ stop_list_unreadable: '[data-package-notice="repair"]', installed_list_unreadable: '[data-package-notice="remove-all"]' }[s] ?? `[data-package-state="${s}"]`).waitFor();
  }, own(s)]),
];

(async () => {
  const browser = await chromium.launch({ headless: true });
  const errors = [];
  const overflow = [];
  const sizes = (process.env.SIZES || '1280x800').split(',').map((s) => s.split('x').map(Number));
  const themes = (process.env.THEMES || 'dark,light').split(',');
  for (const [w, h] of sizes) {
    for (const theme of themes) {
      const ctx = await browser.newContext({ viewport: { width: w, height: h }, colorScheme: theme, reducedMotion: 'reduce' });
      for (const [name, prep, extra, tall] of shots) {
        if (only && !name.includes(only)) continue;
        const page = await ctx.newPage();
        page.setDefaultTimeout(8000);
        const tag = `${name}-${theme}-${w}x${h}`;
        page.on('pageerror', (e) => errors.push(`${tag}: ${e.message}`));
        page.on('console', (m) => m.type() === 'error' && errors.push(`${tag} console: ${m.text()}`));
        // The whole of a long page in one picture.
        if (tall) await page.setViewportSize({ width: w, height: Math.max(h, 1500) });
        await page.goto(`${BASE}?state=ready&theme=${theme}&delay=0&screen=settings${extra}`);
        await page.waitForSelector('#page-title');
        try {
          await page.locator('[data-cat="addons"]').click();
          await page.locator('#plugins').waitFor();
          await prep(page);
        } catch (e) {
          errors.push(`${tag}: prep failed: ${e.message.split('\n')[0]}`);
        }
        await page.waitForTimeout(250);
        const o = await page.evaluate(() => {
          const m = document.getElementById('main');
          const d = document.querySelector('[role=dialog]');
          return { doc: document.documentElement.scrollWidth - innerWidth, main: m ? m.scrollWidth - m.clientWidth : 0, dialog: d ? Math.max(d.scrollWidth - d.clientWidth, d.getBoundingClientRect().bottom - innerHeight) : 0 };
        });
        if (o.doc > 0 || o.main > 0 || o.dialog > 0) overflow.push(`${tag}: doc+${o.doc} main+${o.main} dialog+${o.dialog}`);
        await page.screenshot({ path: `${OUT}/${tag}.png` });
        await page.close();
      }
      await ctx.close();
    }
  }
  await browser.close();
  if (overflow.length) console.log('OVERFLOW:\n' + overflow.join('\n'));
  if (errors.length) console.log('ERRORS:\n' + errors.join('\n'));
  if (errors.length || overflow.length) process.exit(1);
  console.log(`ok: ${OUT}`);
})();
