#!/usr/bin/env node
/**
 * Photographs and checks the lists a player finds panels in, in the browser mock: the cockpit
 * editor's Panels column and Designer > Panels, with 0, 5 and 60 panels of the player's own
 * (copies of built-in ones, synthetic), at three window sizes, dark and light; then the search,
 * grouping, order, filters, what is remembered, a drag, the keyboard and touch, and how long 60 panels
 * of your own take to filter.
 *
 *   PLAYWRIGHT_CORE=/path/to/playwright-core node scripts/render-panel-list.cjs --out <folder> [--only cockpit-60,keys]
 *
 * The project's own Vite on a free port. Exits 1 when a check fails or the page throws.
 */
const { chromium } = require(process.env.PLAYWRIGHT_CORE || 'playwright-core');
const { mkdirSync, mkdtempSync, rmSync } = require('node:fs');
const { tmpdir } = require('node:os');
const { join, resolve } = require('node:path');

const app = resolve(__dirname, '..');
const args = {};
for (let i = 2; i < process.argv.length; i += 2) args[process.argv[i].replace(/^--/, '')] = process.argv[i + 1];
if (!args.out) {
  console.error('--out <folder> is needed');
  process.exit(2);
}
const out = resolve(args.out);
const only = args.only ? args.only.split(',') : null;
const ok = (yes, what) => {
  if (!yes) throw new Error(what);
};
const SIZES = [[1280, 800], [480, 600], [3440, 1440]];
const COL = '.dz-cat';
const offers = (p) => p.locator(`${COL} [data-part-offer]:visible`);
const cards = (p) => p.locator('[data-panel-card]');
const names = (p, sel) => p.locator(sel).evaluateAll((els) => els.map((e) => e.getAttribute('data-part-offer') ?? e.getAttribute('data-panel-card')));

/** The mock's layouts file with `n` panels of the player's own: built-in ones copied, in a mixed order. */
const seed = (p, n) =>
  p.evaluate(async (n) => {
    const { call } = await import('/src/lib/contract/client.ts');
    const { BUILTIN_PANELS } = await import('/src/lib/designer/builtins/index.ts');
    const { designer } = await import('/src/lib/designer/store.svelte.ts');
    const all = Object.values(BUILTIN_PANELS);
    const { doc } = await call('cockpit_layouts_get', {});
    const panels = {};
    for (let i = 0; i < n; i++) {
      const b = all[(i * 7) % all.length];
      panels[i ? `panel-own${String((i * 37) % 997).padStart(4, '0')}` : 'panel-demo0001'] = { ...structuredClone(b), name: `${b.name} ${i + 1}`.slice(0, 40) };
    }
    await call('cockpit_layouts_save', { req: { base_rev: doc.rev, doc: { ...doc, panels } } });
    await designer.load();
  }, n);

(async () => {
  mkdirSync(out, { recursive: true });
  const tmp = mkdtempSync(join(tmpdir(), 'render-panel-list-'));
  let server, browser;
  const bad = [];
  try {
    const { createServer } = await import('vite');
    server = await createServer({ root: app, configFile: join(app, 'vite.config.ts'), cacheDir: join(tmp, 'vite'), logLevel: 'error', server: { port: 0, strictPort: false, host: '127.0.0.1', hmr: false, watch: null } });
    await server.listen();
    const base = `http://127.0.0.1:${server.httpServer.address().port}/`;
    browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH || undefined, channel: process.env.CHROMIUM_PATH ? undefined : 'chrome' }).catch(() => chromium.launch({ executablePath: '/usr/bin/chromium' }));

    /** Nothing in the column is cut or spills over its edge, and each choice of the two lists is read whole. */
    const fits = async (p, what) => {
      const wide = await p.locator(COL).evaluate((c) => {
        const edge = c.getBoundingClientRect().left + c.clientLeft + c.clientWidth;
        return [...c.querySelectorAll('[data-parts-controls] *')].filter((e) => e.getClientRects().length && e.getBoundingClientRect().right > edge - 4).map((e) => e.outerHTML.slice(0, 80));
      });
      ok(!wide.length, `${what}: over the edge: ${wide.slice(0, 2)}`);
      const cut = await p.locator(`${COL} [data-parts-controls] select`).evaluateAll((els) => els.map((e) => {
        const c = document.createElement('canvas').getContext('2d');
        const st = getComputedStyle(e);
        c.font = `${st.fontWeight} ${st.fontSize} ${st.fontFamily}`;
        // Chromium's arrow and its padding take about 20 px.
        return [e.selectedOptions[0].textContent, Math.round(c.measureText(e.selectedOptions[0].textContent).width), Math.round(e.getBoundingClientRect().width - 2 - 20)];
      }).filter(([, need, has]) => need > has));
      ok(!cut.length, `${what}: cut: ${JSON.stringify(cut)}`);
    };

    /** Every card in view has its panel drawn (they are made as they come near). */
    const drawnInView = (p) => p.waitForFunction(() => [...document.querySelectorAll('[data-panel-card]')].filter((c) => { const r = c.getBoundingClientRect(); return r.bottom > 0 && r.top < innerHeight; }).every((c) => c.querySelector('[inert] > *')), null, { timeout: 3000 });

    const state = async (name, { size = [1280, 800], theme = 'dark', own = 60, tab = 'screens', packs = false, touch = false, motion = 'reduce' }, act) => {
      if (only && !only.some((o) => name.startsWith(o))) return;
      const ctx = await browser.newContext({ viewport: { width: size[0], height: size[1] }, colorScheme: theme, reducedMotion: motion, hasTouch: touch });
      const p = await ctx.newPage();
      const errors = [];
      p.on('pageerror', (e) => errors.push(e.message));
      p.on('console', (m) => m.type() === 'error' && errors.push(m.text()));
      const shoot = (more) => p.screenshot({ path: join(out, `${name}${more ? `-${more}` : ''}.png`) });
      const start = async () => {
        await p.goto(`${base}?state=ready&telemetry=on&screen=tele-designer&dtab=${tab}&designer=demo${tab === 'screens' ? '&dedit=design-demo0001' : ''}${packs ? '&packs=demo' : ''}&theme=${theme}&delay=0`);
        await p.locator(tab === 'screens' ? `${COL} [data-parts-list]` : '[data-parts-controls]').waitFor();
        await seed(p, own);
        await p.waitForTimeout(400);
      };
      try {
        await start();
        // Sideways overflow of the page, and of the column.
        const over = await p.evaluate((c) => [document.documentElement.scrollWidth - innerWidth, ...[document.getElementById('main'), document.querySelector(c)].map((e) => (e ? e.scrollWidth - e.clientWidth : 0))], COL);
        ok(over.every((n) => n <= 0), `sideways overflow: ${over}`);
        if (act) await act(p, shoot, start);
        else await shoot();
        ok(!errors.length, errors.join('; '));
        console.log(`ok ${name}`);
      } catch (e) {
        bad.push(`${name}: ${e.message}`);
        await shoot('failed').catch(() => {});
      }
      await ctx.close();
    };

    for (const theme of ['dark', 'light']) for (const size of SIZES) for (const own of [0, 5, 60]) {
      const tag = `${own}-${size.join('x')}-${theme}`;
      await state(`cockpit-${tag}`, { size, theme, own }, async (p, shoot) => {
        await p.locator(COL).scrollIntoViewIfNeeded();
        if (size[0] < 940) await p.locator(COL).evaluate((e) => e.scrollIntoView({ block: 'start' }));
        ok((await offers(p).count()) > 90, 'the built-in panels are listed');
        await fits(p, 'as it starts');
        await shoot();
      });
      await state(`panels-${tag}`, { size, theme, own, tab: 'panels', packs: own === 5 }, async (p, shoot) => {
        ok((await cards(p).count()) > 90 + own, 'every card');
        await drawnInView(p);
        await shoot();
      });
    }

    await state('find', { own: 60, packs: true }, async (p, shoot) => {
      const total = await offers(p).count();
      const said = p.locator(`${COL} [data-parts-count]`);
      ok((await said.textContent()).includes(`${total} panels`), 'says how many there are');
      // The player's own are spread over the subjects, each row saying whose it is.
      const groups = await p.locator(`${COL} [data-group]`).evaluateAll((els) => els.map((e) => [e.dataset.group, e.querySelectorAll('[data-part-offer]').length, [...e.querySelectorAll('[data-part-offer]')].filter((b) => b.textContent.includes('yours')).length]));
      ok(groups[0][0] === 'topic:dash' && groups.filter((g) => g[2]).length >= 12, `yours in many groups: ${JSON.stringify(groups)}`);
      // The heading and the controls stay in view.
      await p.locator(COL).evaluate((e) => e.scrollTo(0, 900));
      const [col, head] = [await p.locator(COL).boundingBox(), await p.locator(`${COL} [data-parts-controls]`).boundingBox()];
      ok(head.y >= col.y && head.y + head.height < col.y + col.height / 3, `controls on top in the upper third: ${head.y + head.height - col.y} of ${col.height}`);
      await shoot('scrolled');
      // Yours only, by name, with a word.
      await p.getByRole('button', { name: 'Filters' }).click();
      await p.getByRole('button', { name: 'Yours', exact: true }).click();
      ok((await offers(p).count()) === 60 && (await said.textContent()).includes(`60 of ${total} panels`), 'sixty of your own, and it says so');
      await p.getByLabel('Sort by').selectOption('name');
      await p.getByLabel('Search panels').fill('flight');
      const hits = await offers(p).count();
      ok(hits > 0 && hits < 60, `narrowed: ${hits}`);
      await fits(p, 'with a filter on');
      await shoot('yours-search');
      await p.getByLabel('Search panels').fill('zzqx');
      await p.getByText('No panel matches “zzqx” with these filters.').waitFor();
      await shoot('none');
      await p.getByRole('button', { name: 'Show all panels' }).click();
      ok((await offers(p).count()) === total, 'everything again');
      ok(await p.evaluate(() => document.activeElement?.matches('[data-parts-search]')), 'the keys are on the search');
      // One list by size.
      await p.getByLabel('Group by').selectOption('none');
      await p.getByLabel('Sort by').selectOption('size');
      await p.locator(COL).evaluate((e) => e.scrollTo(0, 0));
      const cells = await offers(p).evaluateAll((els) => els.map((e) => /(\d+)x(\d+)/.exec(e.textContent)).map((m) => m[1] * m[2]));
      ok(cells.every((n, i) => !i || n <= cells[i - 1]), 'largest first');
      await shoot('by-size');
      await p.getByLabel('Group by').selectOption('from');
      ok((await p.locator(`${COL} [data-group]`).first().getAttribute('data-group')) === 'yours', 'where from');
      await shoot('where-from');
    });

    await state('page', { own: 5 }, async (p, shoot, start) => {
      const total = await offers(p).count();
      const mark = (ref) => p.locator(`${COL} [data-part-offer="${ref}"] [data-part-used]`);
      ok((await mark('builtin-speed').getAttribute('data-part-used')) === '1' && (await mark('builtin-power').count()) === 0, 'marks what this page has');
      await p.getByRole('radio', { name: /^Systems/ }).first().click();
      ok((await mark('builtin-speed').count()) === 0 && (await mark('builtin-power').count()) === 1, 'the marks go with the page');
      await p.getByRole('radio', { name: /^Flight/ }).first().click();
      // On a page of its own, with room: a click adds, a drag too.
      await p.getByRole('button', { name: 'Page', exact: true }).click();
      await offers(p).and(p.locator('[data-part-offer="builtin-food-drink"]')).click();
      ok((await mark('builtin-food-drink').getAttribute('data-part-used')) === '1', 'a click adds');
      const from = await offers(p).and(p.locator('[data-part-offer="builtin-food-drink"]')).boundingBox();
      const to = await p.locator('.dz-main .dz-overlay').first().boundingBox();
      await p.mouse.move(from.x + 40, from.y + 10);
      await p.mouse.down();
      await p.mouse.move(to.x + to.width * 0.6, to.y + to.height * 0.6, { steps: 8 });
      await shoot('drag');
      await p.mouse.up();
      ok((await mark('builtin-food-drink').getAttribute('data-part-used')) === '2', 'a drag adds');
      await shoot('marks');
      await p.getByRole('button', { name: 'Filters' }).click();
      await p.getByRole('button', { name: 'Not on this page' }).click();
      ok((await offers(p).count()) === total - 1, 'one kind is on the page');
      // By keyboard the row goes and the keys stay in the list.
      const next = (await names(p, `${COL} [data-part-offer]`))[1];
      await offers(p).first().focus();
      await p.keyboard.press('Enter');
      await p.waitForFunction((n) => document.activeElement?.getAttribute('data-part-offer') === n, next, { timeout: 2000 });
      // Kept after a reload: the filters, the grouping, a folded group; and the list says so.
      await p.getByLabel('Sort by').selectOption('name');
      await p.locator(`${COL} [data-group="topic:foot"] button[aria-expanded]`).click();
      await start();
      ok((await p.getByLabel('Sort by').inputValue()) === 'name', 'the order is remembered');
      ok((await p.locator(`${COL} [data-group="topic:foot"] button[aria-expanded]`).getAttribute('aria-expanded')) === 'false', 'folded groups too');
      ok(await p.getByRole('button', { name: 'Not on this page' }).isVisible(), 'a filter that is on is in sight');
      ok(/^\s*\d+ of \d+ panels/.test(await p.locator(`${COL} [data-parts-count]`).textContent()), 'and the line says how many');
      await p.evaluate(() => { localStorage.setItem('starorg:panel-list:cockpit', '{"group":["x"],"sort":9,"sources":"all"}'); localStorage.setItem('starorg:panel-list-folded:cockpit', '{'); });
      await start();
      ok((await offers(p).count()) === total && (await p.getByLabel('Group by').inputValue()) === 'topic', 'junk saved: as it starts');
    });

    await state('keys', { own: 5 }, async (p, shoot) => {
      await p.getByLabel('Search panels').focus();
      const at = () => p.evaluate(() => { const e = document.activeElement; return e.matches('[data-parts-search]') ? 'search' : e.matches('[data-parts-group]') ? 'group' : e.matches('[data-parts-sort]') ? 'sort' : e.matches('[data-parts-filters]') ? 'filters' : e.matches('[data-part-offer]') ? 'row' : (e.textContent || '').trim().replace(/\s+/g, ' '); });
      const seen = [await at()];
      for (let i = 0; i < 3; i++) { await p.keyboard.press('Tab'); seen.push(await at()); }
      await p.keyboard.press('Enter');
      for (let i = 0; i < 3; i++) { await p.keyboard.press('Tab'); seen.push(await at()); }
      ok(seen.join('|') === 'search|group|sort|filters|Yours|Built-in|Not on this page', `Tab order: ${seen}`);
      await p.keyboard.press('Shift+Tab');
      await p.keyboard.press('Shift+Tab');
      await p.keyboard.press('Space');
      ok((await offers(p).count()) === 5, 'Space presses a chip');
      await shoot();
      const ring = await p.evaluate(() => getComputedStyle(document.activeElement).boxShadow);
      ok(ring !== 'none', 'the focus is seen');
      await p.getByLabel('Search panels').focus();
      await p.keyboard.type('xx');
      await p.keyboard.press('Escape');
      ok((await p.getByLabel('Search panels').inputValue()) === '' && (await p.locator('.dz-shell').count()) === 1, 'Esc clears the search and leaves the editor');
      await p.getByRole('button', { name: 'Show all', exact: true }).focus();
      await p.keyboard.press('Enter');
      ok((await offers(p).count()) > 90 && (await at()) === 'search', 'Show all, and the keys on the search');
    });

    await state('touch', { own: 5, touch: true, size: [1280, 800] }, async (p, shoot) => {
      const small = await p.locator(`${COL} button:visible, ${COL} select:visible, ${COL} input:visible`).evaluateAll((els) => (matchMedia('(pointer: coarse)').matches ? els.filter((e) => e.getBoundingClientRect().height < 43.5 && !e.matches('[aria-label="Clear search"]')).map((e) => `${e.textContent.trim().slice(0, 20)} ${e.getBoundingClientRect().height}`) : ['the pointer is not coarse']));
      ok(!small.length, `under 44 px: ${small.slice(0, 5).join(', ')}`);
      ok((await offers(p).first().evaluate((e) => getComputedStyle(e).touchAction)) === 'pan-y', 'a finger scrolls the list');
      await shoot();
    });

    await state('panels-find', { own: 60, tab: 'panels', packs: true }, async (p, shoot, start) => {
      const total = await cards(p).count();
      const groups = () => p.locator('#dz-main-panel [data-group]').evaluateAll((els) => els.map((e) => e.dataset.group));
      ok((await groups())[0] === 'yours', 'your own first, as before');
      await p.getByLabel('Group by').selectOption('topic');
      ok(!(await groups()).includes('yours'), 'by what it shows');
      await p.getByRole('button', { name: 'Yours', exact: true }).click();
      ok((await cards(p).count()) === 60, 'yours only');
      await shoot('yours');
      await p.locator('main').evaluate((m) => m.scrollTo(0, 1200));
      await drawnInView(p);
      const [m, bar] = [await p.locator('main').boundingBox(), await p.locator('[data-parts-controls]').boundingBox()];
      ok(bar.y >= m.y && bar.y < m.y + 80, 'the controls stay in view');
      await shoot('scrolled');
      await p.locator('main').evaluate((x) => x.scrollTo(0, 0));
      await p.getByRole('button', { name: 'Yours', exact: true }).click();
      await p.getByRole('button', { name: 'Packs', exact: true }).click();
      await drawnInView(p);
      await shoot('packs');
      await p.getByLabel('Search panels').fill('zzqx');
      await shoot('none');
      await p.getByRole('button', { name: 'Show all panels' }).click();
      ok((await cards(p).count()) === total, 'everything again');
      // Opened and closed: the list as it was.
      await p.getByLabel('Search panels').fill('vitals');
      await p.getByRole('button', { name: 'Open Vitals (read-only)', exact: true }).click();
      await p.locator('.dz-shell').waitFor();
      await start();
      ok((await p.getByLabel('Group by').inputValue()) === 'topic', 'remembered here');
    });

    // The overlay editor's column: as it always was until the player asks for something else.
    await state('overlay', { own: 5, tab: 'panels' }, async (p, shoot) => {
      await p.goto(`${base}?state=ready&telemetry=on&screen=game-overlay&gameoverlay=game-not-running&designer=demo&theme=dark&delay=0`);
      await p.getByRole('button', { name: 'Use Flight strip' }).click();
      await p.getByRole('button', { name: 'Edit Flight strip' }).click();
      await p.locator(`${COL} [data-parts-list]`).waitFor();
      await seed(p, 5);
      const groups = () => p.locator(`${COL} [data-group]`).evaluateAll((els) => els.map((e) => e.dataset.group));
      ok((await groups()).slice(0, 3).join() === 'alerts,yours,built-in:Dashboard rows', 'starts by where from');
      ok((await p.locator(`${COL} [data-parts-filters], ${COL} [data-parts-count], ${COL} [data-part-used]`).count()) === 0, 'no filters, no marks');
      await fits(p, 'overlay');
      const had = await offers(p).count();
      await p.getByLabel('Group by').selectOption('topic');
      await p.getByLabel('Sort by').selectOption('name');
      ok((await groups())[0] === 'alerts' && !(await groups()).includes('yours') && (await offers(p).count()) === had, 'by what it shows');
      await shoot();
      await p.reload();
      await p.getByRole('button', { name: 'Use Flight strip' }).click();
      await p.getByRole('button', { name: 'Edit Flight strip' }).click();
      ok((await p.getByLabel('Group by').inputValue()) === 'topic', 'remembered');
    });

    for (const tab of ['screens', 'panels']) await state(`speed-${tab}`, { own: 60, tab }, async (p) => {
      const took = await p.evaluate(async () => {
        const input = document.querySelector('[data-parts-search]');
        const frame = () => new Promise((r) => requestAnimationFrame(() => setTimeout(r)));
        const res = {};
        for (const q of ['s', 'sh', 'shi', 'shie', '']) {
          await frame();
          const t = performance.now();
          input.value = q;
          input.dispatchEvent(new Event('input', { bubbles: true }));
          await frame();
          res[q || 'cleared'] = Math.round(performance.now() - t);
        }
        for (const [what, sel, v] of [['by name', '[data-parts-sort]', 'name'], ['by subject', '[data-parts-group]', 'topic'], ['no groups', '[data-parts-group]', 'none']]) {
          const s = document.querySelector(sel);
          await frame();
          const t = performance.now();
          s.value = v;
          s.dispatchEvent(new Event('change', { bubbles: true }));
          await frame();
          res[what] = Math.round(performance.now() - t);
        }
        return res;
      });
      console.log(`   ms to the next frame, ${tab}: ${JSON.stringify(took)}`);
    });
  } catch (e) {
    bad.push(String(e.stack ?? e));
  } finally {
    await browser?.close();
    await server?.close();
    rmSync(tmp, { recursive: true, force: true, maxRetries: 5 });
  }
  if (bad.length) console.error(`${bad.length} failed:\n${bad.join('\n')}`);
  process.exit(bad.length ? 1 : 0);
})();
