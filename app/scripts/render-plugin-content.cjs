// Headless renders of what a private plugin brings (docs/plans/specs/plugin-sandbox.md 22.15.12):
// its page with its own option, its review, and its theme, widget, screen and overlay template in
// the designer's lists, from the sample in examples/private-plugin. The files go into the browser
// mock before the page loads (&plugins=private&private=content). Checks what it shows; fails on an
// error of the page. Never opens a window; nothing is downloaded.
//   PLAYWRIGHT_CORE=/path/to/playwright-core BASE_URL=http://127.0.0.1:5397/ node scripts/render-plugin-content.cjs [name]
// Output: $RENDER_DIR/plugin-content (default ../../.tmp/renders/plugin-content).
const { chromium } = require(process.env.PLAYWRIGHT_CORE || 'playwright-core');
const { createHash } = require('node:crypto');
const { mkdirSync, readFileSync } = require('node:fs');
const { resolve } = require('node:path');
const OUT = (process.env.RENDER_DIR || resolve(__dirname, '../../.tmp/renders')) + '/plugin-content';
const BASE = process.env.BASE_URL || 'http://127.0.0.1:4317/';
const only = process.argv[2] || null;
mkdirSync(OUT, { recursive: true });

const ONE = 'tools.starorg.private1';
const sha = (s) => createHash('sha256').update(s).digest('hex').slice(0, 16);
const slug = `p${sha('com.example.logcounter')}`;
const FILES = [['look', 'looks', 'ember-desk'], ['panel', 'panels', 'event-counter'], ['mfd', 'mfds', 'counter-desk'], ['overlay', 'overlays', 'ember-strip']];
// The one text of a document, as `ContentItem::text` of the plugin host hands it to the review
// and to the lists.
const text = (dir, name) => readFileSync(resolve(__dirname, `../../examples/private-plugin/content/${dir}/${name}.json`), 'utf8').replaceAll('"plugin.self.', `"plugin.${slug}.`);
const sample = {
  documents: FILES.map(([kind, dir, name]) => ({
    pack: ONE, pack_name: 'Private plugin 1', id: sha(`com.example.logcounter\0${kind}\0${name}`), kind, name,
    text: text(dir, name),
    local: false, plugin: true, license: null,
  })),
  values: [{ id: ONE, slug, name: 'Private plugin 1', installed: true, values: [{ name: 'events', kind: { t: 'count' } }] }],
};
sample.review = FILES.map(([kind, dir, name]) => ({ kind: dir, name, change: 'new', document: kind === 'look' ? null : text(dir, name) }));

const must = (ok, why) => {
  if (!ok) throw new Error(why);
};
const FROM = 'Plugin: Private plugin 1';
const tab = (t) => `&telemetry=on&screen=tele-designer&dtab=${t}&designer=demo`;
const plugins = '&screen=settings';
const toPlugins = async (p) => {
  await p.locator('[data-cat="addons"]').click();
  await p.locator('#private-plugins').waitFor();
};

const shots = [
  ['page', plugins, async (p) => {
    await toPlugins(p);
    await p.locator(`[data-plugin="${ONE}"]`).getByRole('button', { name: /^Settings of/ }).click();
    await p.locator('[data-package]').waitFor();
    const own = p.getByRole('switch', { name: 'Start at zero' });
    must((await own.getAttribute('aria-checked')) === 'false', 'an option of its own is on by itself');
    must(await p.getByText("The words are its maker's.").isVisible(), 'the page does not say whose words they are');
    await own.click();
    await p.waitForFunction(() => [...document.querySelectorAll('[role=switch][aria-checked=true]')].length >= 2);
    await own.evaluate((n) => n.scrollIntoView({ block: 'center' }));
  }],
  ['review', plugins, async (p) => {
    await toPlugins(p);
    await p.getByRole('button', { name: 'Install from a file…' }).click();
    const d = p.getByRole('dialog');
    await d.getByText('1 overlay template', { exact: false }).first().waitFor();
    for (const n of ['Ember strip', 'Counter desk', 'Event counter']) must((await d.getByText(n, { exact: false }).count()) > 0, `the review does not name ${n}`);
    for (const f of FILES) must((await d.locator(`[data-review-item="${f[1]}/${f[2]}"]`).count()) === 1, `no row for ${f[2]}`);
    must((await d.getByText('own panel "').count()) > 0, "the app's own panel is not named");
    await d.locator('[data-review-options]').evaluate((n) => n.scrollIntoView({ block: 'start' }));
  }],
  ['review-update', `${plugins}&private=update`, async (p) => {
    await toPlugins(p);
    await p.locator(`[data-plugin="${ONE}"]`).getByRole('button', { name: /^Settings of/ }).click();
    await p.getByRole('button', { name: 'Update from a file…' }).click();
    const d = p.getByRole('dialog');
    await d.getByText('says something else than before: switched off').waitFor();
    for (const w of ['overlay template, goes away', 'widget, as before', 'theme, changed']) must((await d.getByText(w, { exact: false }).count()) === 1, `the review does not say "${w}"`);
    await d.locator('[data-review-options]').evaluate((n) => n.scrollIntoView({ block: 'start' }));
  }],
  ['looks', tab('looks'), async (p) => void (await p.getByText(FROM).first().evaluate((n) => n.scrollIntoView({ block: 'start' })))],
  ['panels', tab('panels'), async (p) => {
    await p.getByText('Event counter').first().evaluate((n) => n.scrollIntoView({ block: 'center' }));
    must((await p.getByText(/from Private plugin 1/).count()) > 0, 'the widget does not say whose value it shows');
  }],
  ['screens', tab('screens'), async (p) => void (await p.getByText('Counter desk').first().evaluate((n) => n.scrollIntoView({ block: 'center' })))],
  ['overlays', tab('overlays'), async (p) => {
    const use = p.getByRole('button', { name: "Use Ember strip from Private plugin 1" });
    await use.evaluate((n) => n.scrollIntoView({ block: 'center' }));
  }],
  ['overlay-copy', tab('overlays'), async (p) => {
    await p.getByRole('button', { name: "Use Ember strip from Private plugin 1" }).click();
    await p.waitForTimeout(600);
    const saved = await p.evaluate(async () => {
      const { designer } = await import('/src/lib/designer/store.svelte.ts');
      return JSON.stringify(designer.overlays ?? designer.designs);
    });
    must(saved.includes('Ember strip'), 'no copy was made');
    for (const d of sample.documents) must(!saved.includes(d.id), 'the copy points at the plugin');
  }],
];

(async () => {
  const browser = await chromium.launch({ headless: true });
  const errors = [];
  for (const theme of (process.env.THEMES || 'dark,light').split(',')) {
    const ctx = await browser.newContext({ viewport: { width: 1280, height: 900 }, colorScheme: theme, reducedMotion: 'reduce' });
    await ctx.addInitScript((s) => void (globalThis.starorgPluginSample = s), sample);
    for (const [name, extra, prep] of shots) {
      if (only && !name.includes(only)) continue;
      const page = await ctx.newPage();
      page.setDefaultTimeout(10000);
      const tag = `${name}-${theme}`;
      page.on('pageerror', (e) => errors.push(`${tag}: ${e.message}`));
      page.on('console', (m) => m.type() === 'error' && errors.push(`${tag} console: ${m.text()}`));
      await page.goto(`${BASE}?state=ready&theme=${theme}&delay=0&plugins=private${extra.includes('&private=') ? '' : '&private=content'}&dev=1${extra}`);
      try {
        await prep(page);
      } catch (e) {
        errors.push(`${tag}: ${e.message.split('\n').slice(0, 2).join(' ')}`);
      }
      await page.waitForTimeout(300);
      await page.screenshot({ path: `${OUT}/${tag}.png` });
      await page.close();
    }
    await ctx.close();
  }
  await browser.close();
  if (errors.length) {
    console.log('ERRORS:\n' + errors.join('\n'));
    process.exit(1);
  }
  console.log(`ok: ${OUT}`);
})();
