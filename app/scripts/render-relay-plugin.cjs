// Headless renders of the Telemetry relay as a plugin the user installs (docs/plans/specs/
// relay-plugin.md section 6, plugin-sandbox.md sections 5, 13 and 14): its row and page in
// Settings, the Team relay page, the Relay settings drawer, the install, update and remove
// questions, the note and the import question after an update from 2.0 to 2.2, stopped and held
// packages, a join link that waits for the plugin, the confirm for a relay on the own network, the
// reconnect notice and the team parts. Mock backend (&relayplugin=<state>, mock-relay-slot.ts),
// dark and light, SIZES=WxH,... (default 1280x800). Never opens a window; connects to nothing.
// Output: $RENDER_DIR/relay-plugin (default ../../.tmp/renders/relay-plugin).
const { chromium } = require(process.env.PLAYWRIGHT_CORE || 'playwright-core');
const OUT = (process.env.RENDER_DIR || require('path').resolve(__dirname, '../../.tmp/renders')) + (process.env.RENDER_FLAT ? '' : '/relay-plugin');
const BASE = process.env.BASE_URL || 'http://127.0.0.1:4317/';
const only = process.argv[2] || null;
require('fs').mkdirSync(OUT, { recursive: true });

const ROW = 'plugin-tools.starorg.relay';
const set = (s, more = '') => `&screen=settings&telemetry=on&plugins=on&relayplugin=${s}${more}`;
const page = (s, more = '') => `&screen=share-relay&telemetry=on&plugins=on&relayplugin=${s}${more}`;
const live = (s, more = '') => `&screen=telemetry&telemetry=on&plugins=on&relayplugin=${s}${more}`;
const btn = (p, name) => p.getByRole('button', { name, exact: true });
const dialog = (p) => p.getByRole('dialog');
const must = (ok, why) => {
  if (!ok) throw new Error(why);
};

/** Settings > Add-ons, the relay's row in view. */
async function row(p) {
  await p.getByRole('navigation').getByRole('button', { name: /^Add-ons/ }).first().click().catch(() => p.getByText('Add-ons', { exact: true }).first().click());
  const r = p.locator('li [data-plugin="tools.starorg.relay"]').first();
  await r.waitFor();
  await r.scrollIntoViewIfNeeded();
  return r;
}
/** Its own page. */
async function own(p) {
  await (await row(p)).getByRole('button', { name: 'Settings of Telemetry relay' }).click();
  await p.locator('[data-plugin="tools.starorg.relay"]').first().waitFor();
}
const held = (p) => p.locator('[data-relay-held]');
async function review(p) {
  await btn(held(p), 'Install…').click();
  await p.locator('[data-review]').waitFor();
}
const pkg = (p) => p.locator('[data-package]');

const shots = [
  // Not installed: the row, the page, no drawer button.
  ['row-not-installed', async (p) => { const r = await row(p); await r.getByText('Not installed').waitFor(); must(!(await r.getByRole('switch').count()), 'a switch without a package'); }, set('none')],
  ['own-not-installed', async (p) => { await own(p); await btn(pkg(p), 'Install…').waitFor(); await btn(pkg(p), 'Install from a file…').waitFor(); }, set('none')],
  ['page-not-installed', async (p) => btn(held(p), 'Install…').waitFor(), page('none')],
  ['live-not-installed', async (p) => { await p.waitForTimeout(500); must(!(await p.getByRole('button', { name: /Relay settings/ }).count()), 'the drawer button shows without the plugin'); }, live('none')],
  // The team parts of a cockpit.
  ['team-parts', async (p) => { await p.locator('#main select').first().selectOption({ label: 'Team' }); const t = p.getByText('Needs the Telemetry relay plugin'); await t.first().waitFor(); await t.first().scrollIntoViewIfNeeded(); must((await t.count()) >= 4, 'a team part without the reason'); }, live('none')],
  // Install.
  ['install-dialog', review, page('none')],
  ['install-escape', async (p) => { await review(p); await p.getByText(/asks GitHub at each start/).waitFor(); await btn(dialog(p), 'Release notes').waitFor(); await p.keyboard.press('Escape'); await dialog(p).waitFor({ state: 'detached' }); await btn(held(p), 'Install…').waitFor(); }, page('none')],
  ['install-offline', async (p) => { await btn(held(p), 'Install…').click(); await held(p).getByText(/official list could not be read/).waitFor(); }, page('offline')],
  ['installed-off', async (p) => { await review(p); await btn(dialog(p), 'Install…').click(); await p.locator('[data-plugin-off]').waitFor(); await dialog(p).waitFor({ state: 'detached' }); }, page('none')],
  ['row-installed-off', async (p) => { const r = await row(p); must(!(await r.getByRole('switch').isChecked()), 'an install turned it on'); await btn(r, 'Settings of Telemetry relay').waitFor(); }, set('installed', '&relay=off')],
  // After an update from 2.0 to 2.2.
  ['note', async (p) => p.locator('[data-relay-slot=note]').waitFor(), '&screen=home&relayplugin=note'],
  ['note-not-now', async (p) => { await btn(p.locator('[data-relay-slot]'), 'Not now').click(); await p.locator('[data-relay-slot]').waitFor({ state: 'detached' }); }, '&screen=home&relayplugin=note'],
  ['import-question', async (p) => p.locator('[data-relay-slot=import]').waitFor(), page('import', '&relay=on')],
  ['import-yes', async (p) => { await btn(p.locator('[data-relay-slot]'), 'Use them').click(); await p.locator('[data-relay-slot]').waitFor({ state: 'detached' }); await btn(p, 'Start sharing').waitFor(); await p.getByText(/room alpha/).first().waitFor(); }, page('import', '&relay=on')],
  ['import-keyring-locked', async (p) => { await btn(p.locator('[data-relay-slot]'), 'Use them').click(); await p.getByText(/unlock it and try again/).waitFor(); }, page('locked', '&relay=on')],
  ['own-left-in-keyring', async (p) => { await own(p); await pkg(p).getByText(/still in the keyring/).waitFor(); await btn(pkg(p), 'Remove saved relay sign-in').waitFor(); }, set('left', '&relay=ready')],
  ['forget-sign-in', async (p) => { await own(p); await btn(pkg(p), 'Remove saved relay sign-in').click(); await dialog(p).getByText(/Nothing is sent to the relay/).waitFor(); }, set('note')],
  // Installed.
  ['page-nothing-set-up', async (p) => btn(p, 'Go to what is missing').waitFor(), page('installed', '&relay=on')],
  ['page-go-to-missing', async (p) => { await btn(p, 'Go to what is missing').click(); await p.waitForTimeout(200); must(await p.evaluate(() => !!document.activeElement?.closest('#relay-part-join')), 'the first missing part has not the focus'); }, page('installed', '&relay=on')],
  ['page-ready', async (p) => btn(p, 'Start sharing').waitFor(), page('installed', '&relay=ready')],
  ['start-question', async (p) => { await btn(p, 'Start sharing').click(); await dialog(p).getByText(/Start sharing with/).waitFor(); }, page('installed', '&relay=ready')],
  ['page-sharing', async (p) => btn(p, 'Stop sharing').waitFor(), page('installed', '&relay=sharing')],
  ['settings-page', async (p) => { await own(p); await btn(pkg(p), 'Uninstall…').waitFor(); await btn(pkg(p), 'Start sharing').waitFor(); must(!(await btn(pkg(p), 'Connect…').count()), 'the generic sign-in on the relay'); }, set('installed', '&relay=ready')],
  ['live-sharing', async (p) => p.getByText(/^\s*Sharing to /).first().waitFor(), live('installed', '&relay=sharing')],
  ['live-drawer', async (p) => { await p.getByRole('button', { name: /Relay settings/ }).click(); await btn(p, 'Stop sharing').waitFor(); }, live('installed', '&relay=sharing')],
  ['live-refused', async (p) => { await p.getByRole('button', { name: /Relay settings/ }).click(); await p.getByText(/The relay says: wrong room password/).first().waitFor(); }, live('installed', '&relay=refused')],
  ['reconnect-notice', async (p) => btn(p.locator('[data-relay-ask]').first(), 'Reconnect').waitFor(), live('installed', '&relay=ask')],
  ['reconnect-toast', async (p) => p.getByText(/reconnect\?/).first().waitFor(), '&screen=home&telemetry=on&plugins=on&relayplugin=installed&relay=ask'],
  ['private-address', async (p) => { await btn(p, 'Start sharing').click(); await btn(dialog(p), 'Start sharing').click(); await p.getByText(/on your own network\?/).waitFor(); }, page('private', '&relay=ready')],
  ['private-address-no', async (p) => { await btn(p, 'Start sharing').click(); await btn(dialog(p), 'Start sharing').click(); await p.getByText(/on your own network\?/).waitFor(); await btn(p.getByRole('dialog', { name: /own network/ }), 'Cancel').click(); await dialog(p).first().waitFor({ state: 'detached' }); await btn(p, 'Start sharing').waitFor(); }, page('private', '&relay=ready')],
  // Update, stopped, held.
  ['own-update', async (p) => { await own(p); await btn(pkg(p), 'Review the update…').waitFor(); }, set('update', '&relay=ready')],
  ['update-dialog', async (p) => { await own(p); await btn(pkg(p), 'Review the update…').click(); await dialog(p).getByText(/Updating ends sharing/).scrollIntoViewIfNeeded(); await dialog(p).getByText('New', { exact: true }).waitFor(); }, set('update', '&relay=sharing')],
  ['row-blocked', async (p) => { const r = await row(p); await r.getByText(/^Stopped by StarOrg: /).waitFor(); must(!(await r.getByText('On', { exact: true }).count()), 'On while stopped'); }, set('blocked')],
  ['own-blocked', async (p) => { await own(p); await btn(pkg(p), 'Why StarOrg stops a plugin').waitFor(); await btn(pkg(p), 'Review the update…').waitFor(); await btn(pkg(p), 'Uninstall…').waitFor(); }, set('blocked')],
  ['page-blocked', async (p) => held(p).getByText(/^Stopped by StarOrg: /).waitFor(), page('blocked', '&relay=sharing')],
  ['live-blocked', async (p) => { await p.waitForTimeout(500); must(!(await p.getByText(/^\s*Sharing to /).count()), 'says it shares while stopped'); }, live('blocked', '&relay=sharing')],
  ['page-blocked-not-installed', async (p) => { await held(p).getByText(/^Stopped by StarOrg: /).waitFor(); must(!(await btn(held(p), 'Install…').count()), 'Install on a stopped plugin'); }, page('blocked_new')],
  ['own-blocked-not-installed', async (p) => { await own(p); await pkg(p).getByText(/^Stopped by StarOrg: /).first().waitFor(); must(!(await btn(pkg(p), 'Install…').count()), 'Install on a stopped plugin'); }, set('blocked_new')],
  ['page-list-too-old', async (p) => held(p).getByText(/connect to the internet once/).waitFor(), page('old')],
  ['own-block-list-damaged', async (p) => { await own(p); await btn(p, 'Repair the block list…').waitFor(); }, set('damaged')],
  ['page-block-list-newer', async (p) => held(p).getByText(/update the app/).waitFor(), page('newer')],
  ['own-list-unreadable', async (p) => { await own(p); await btn(p, 'Remove all sandboxed plugins…').waitFor(); }, set('unreadable')],
  ['own-not-published', async (p) => { await own(p); await pkg(p).getByText(/Not published: /).waitFor(); }, set('unlisted')],
  ['own-withdrawn', async (p) => { await own(p); await pkg(p).getByText(/has withdrawn this version/).waitFor(); }, set('yanked')],
  // Remove.
  ['remove-dialog', async (p) => { await own(p); await btn(pkg(p), 'Uninstall…').click(); await dialog(p).getByText(/always removed/).waitFor(); must(await btn(dialog(p), 'Uninstall').isDisabled(), 'Uninstall before an answer'); }, set('installed', '&relay=ready')],
  ['removed', async (p) => { await own(p); await btn(pkg(p), 'Uninstall…').click(); await dialog(p).getByRole('radio', { name: /Delete its data/ }).check(); await dialog(p).getByRole('checkbox').click(); await btn(dialog(p), 'Uninstall').click(); await dialog(p).waitFor({ state: 'detached' }); await p.locator('li [data-plugin="tools.starorg.relay"]').getByText('Not installed').waitFor(); }, set('installed', '&relay=ready')],
  // A join link.
  ['link-needs-plugin', async (p) => dialog(p).getByText(/needs the Telemetry relay plugin/).waitFor(), page('none', '&relaylink=1')],
  ['link-after-install', async (p) => { await btn(dialog(p), 'Install').click(); await p.locator('[data-review]').waitFor(); await btn(dialog(p), 'Install…').click(); await dialog(p).getByText('Use this relay?').waitFor(); }, page('none', '&relaylink=1')],
  ['link-install-offline', async (p) => { await btn(dialog(p), 'Install').click(); await p.getByText('The plugin was not installed').waitFor(); }, page('offline', '&relaylink=1')],
  ['link-accepted', async (p) => { await btn(dialog(p), 'Use this relay').click(); await p.getByText(/room alpha/).first().waitFor(); }, live('installed', '&relay=on&relaylink=1')],
  // Without the flag: the built-in relay as before.
  ['built-in-unchanged', async (p) => btn(p, 'Set up step by step').waitFor(), '&screen=share-relay&telemetry=on&plugins=on&relay=on'],
];

(async () => {
  const browser = await chromium.launch({ headless: true });
  const errors = [];
  const overflow = [];
  const sizes = (process.env.SIZES || '1280x800').split(',').map((s) => s.split('x').map(Number));
  for (const [w, h] of sizes) {
    for (const theme of (process.env.THEMES || 'dark,light').split(',')) {
      const ctx = await browser.newContext({ viewport: { width: w, height: h }, colorScheme: theme, reducedMotion: 'reduce' });
      for (const [name, prep, extra] of shots) {
        if (only && !name.includes(only)) continue;
        const page = await ctx.newPage();
        page.setDefaultTimeout(6000);
        const tag = `${name}-${theme}-${w}x${h}`;
        page.on('pageerror', (e) => errors.push(`${tag}: ${e.message}`));
        page.on('console', (m) => m.type() === 'error' && errors.push(`${tag} console: ${m.text()}`));
        await page.goto(`${BASE}?state=ready&theme=${theme}&delay=0${extra}`);
        await page.waitForSelector('#page-title');
        try {
          await prep(page);
        } catch (e) {
          errors.push(`${tag}: prep failed: ${e.message.split('\n').slice(0, 3).join(' ')}`);
        }
        await page.waitForTimeout(350);
        const o = await page.evaluate(() => {
          const m = document.getElementById('main');
          const d = document.querySelector('[role=dialog]')?.getBoundingClientRect();
          return { doc: document.documentElement.scrollWidth - innerWidth, main: m ? m.scrollWidth - m.clientWidth : 0, dialog: d ? Math.max(0, d.bottom - innerHeight, -d.top, d.right - innerWidth) : 0 };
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
  if (errors.length) {
    console.log('ERRORS:\n' + errors.join('\n'));
    process.exit(1);
  }
  console.log(`ok: ${OUT}`);
})();
