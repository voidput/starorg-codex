#!/usr/bin/env node
// Photographs the live view of an assistant's draft and a draft on a display in the browser mock
// (docs/plans/specs/mcp-cockpit-designs.md, "Live drafts, comments and a draft on a display").
//   PLAYWRIGHT_CORE=<...> node scripts/render-live-drafts.cjs --out <folder> [--only narrow-dark,ultra-dark] [--theme dark]
// Exits 1 when a step fails, the page throws, or something is wider than its window.
const { mkdirSync } = require('node:fs');
const { join, resolve } = require('node:path');
const { start, openPage, openLive, round, drawnIs, mock, wait } = require('./live-drafts-lib.cjs');

const args = {};
for (let i = 2; i < process.argv.length; i += 2) args[process.argv[i].replace(/^--/, '')] = process.argv[i + 1];
if (!args.out) {
  console.error('--out <folder> is needed');
  process.exit(2);
}
const only = args.only ? args.only.split(',') : null;
const out = resolve(args.out);
mkdirSync(out, { recursive: true });

const DEMO = 'drafts=change&designer=demo';
const bigger = (d) => void (d.panels[0].elements[0].label = 'Forward');
/** Four comments in every state, and a round that answers two of them. */
const talk = async (p) => {
  await mock(p, (m) => {
    const d = m.handlers.design_drafts_get().drafts[0];
    const doc = d.document;
    const page = { at: 0, name: doc.layouts[0].pages[0].name };
    const shape = doc.layouts[0].hints.shape;
    const own = doc.panels[0];
    const el = own.elements[0];
    const put = (on, text) => m.handlers.design_draft_comment_put({ req: { id: d.id, round: d.round, on, text } }).id;
    const a = put({ what: 'part', shape, page, panel: { ref: 'u0', name: own.name, box: [0, 0, 500, 500] }, part: { kind: el.kind, name: 'Readout: Speed now', at: el.at, ...(el.signal ? { reads: el.signal } : {}) } }, 'Make this bigger, I sit far from the screen.');
    const b = put({ what: 'panel', shape, page, panel: { ref: 'builtin-speed', name: 'Speed', box: [0, 0, 250, 500] } }, 'Use another colour here: the green of my ship.');
    m.live.read(d.id);
    m.live.answer(d.id, a, 'Done: it is twice as wide now and moved to the top row.', d.round);
    m.live.answer(d.id, b, 'The look has no green of its own. Shall I add one?', undefined);
    put({ what: 'area', shape, page, area: [620, 560, 300, 330] }, 'This corner is empty. Something for the fuel?');
    m.live.read(d.id);
    put({ what: 'panel', shape, page, panel: { ref: 'u9', name: 'Old timers', box: [1, 1, 50, 50] } }, 'Remove this.');
    m.live.wait(d.id, true);
  });
  await wait(300);
};
const next = async (p, f = bigger, n = 4) => {
  await p.locator('[data-draft-status]').hover();
  await round(p, f);
  await drawnIs(p, n);
  await wait(300);
};
const pick = (p, x = 0.5, y = 0.3) => p.locator('[data-draft-layer]').boundingBox().then((b) => p.mouse.click(b.x + b.width * x, b.y + b.height * y));

/** name, query, page options, what is done before the picture. */
const STATES = [
  ['narrow-dark', DEMO, { w: 480, h: 900 }, async (p) => (await talk(p), await next(p))],
  ['narrow-comment-light', DEMO, { w: 480, h: 1000, light: true, touch: true }, async (p) => { await pick(p, 0.12, 0.2); await p.getByRole('button', { name: 'Bigger', exact: true }).click(); await p.locator('[data-comment-box]').scrollIntoViewIfNeeded(); await wait(200); }],
  ['narrow-comments', DEMO, { w: 480, h: 1000 }, async (p) => { await talk(p); await p.getByRole('tab', { name: /^Comments/ }).click(); await wait(150); }],
  ['narrow-versions', DEMO, { w: 480, h: 800, light: true }, async (p) => { await next(p); await p.getByRole('tab', { name: 'Versions' }).click(); await wait(150); }],
  ['wide-dark', DEMO, { w: 1280, h: 900 }, async (p) => (await talk(p), await next(p))],
  ['wide-light', DEMO, { w: 1280, h: 900, light: true }, async (p) => (await talk(p), await next(p))],
  ['wide-comment', DEMO, { w: 1280, h: 900 }, async (p) => { await talk(p); await pick(p, 0.12, 0.2); await wait(150); await p.keyboard.type('Bigger, please'); await round(p, bigger); await wait(700); }],
  ['wide-area', DEMO, { w: 1280, h: 900, light: true }, async (p) => { await p.getByRole('button', { name: 'Draw an area' }).click(); await wait(200); }],
  ['wide-older', DEMO, { w: 1280, h: 900 }, async (p) => { await next(p); await p.getByRole('tab', { name: 'Versions' }).click(); await p.getByRole('button', { name: /^Version 3/ }).click(); await drawnIs(p, 3); await wait(200); }],
  ['wide-unreadable', DEMO, { w: 1280, h: 900 }, async (p) => { await round(p, () => ({ format: 'starorg-codex-layout', version: 7, kind: 'mfd', name: 'x' })); await wait(700); }],
  ['wide-gone', DEMO, { w: 1280, h: 900 }, async (p) => { await mock(p, (m) => m.setOn(false)); await wait(400); }],
  ['wide-shown-on', DEMO, { w: 1280, h: 900 }, async (p) => { await p.getByRole('button', { name: /^Show on/ }).click(); await p.getByRole('menuitem', { name: /Display 2/ }).click(); await p.locator('[data-draft-shown-on="2"]').waitFor(); await wait(300); }],
  ['wide-show-menu', DEMO, { w: 1280, h: 900, light: true }, async (p) => { await p.getByRole('button', { name: /^Show on/ }).click(); await wait(300); }],
  ['wide-danger', 'drafts=danger', { w: 1280, h: 1100 }],
  ['wide-panel', 'drafts=panel&designer=demo', { w: 1280, h: 900 }, async (p) => { await pick(p, 0.5, 0.4); await wait(150); }],
  ['wide-overlay', 'drafts=overlay', { w: 1280, h: 900 }, async (p) => { await pick(p, 0.12, 0.1); await wait(150); }],
  ['wide-perhaps', DEMO, { w: 1280, h: 900 }, async (p) => { await talk(p); await next(p, (d) => { const e = d.panels[0].elements[0]; e.signal = 'ship.fuel.hydrogen'; e.label = 'Hydrogen'; delete e.format; }); await p.getByText(/^Perhaps this one/).waitFor(); }],
  ['wide-kept-text', DEMO, { w: 1280, h: 900 }, async (p) => { await talk(p); await wait(700); await pick(p, 0.12, 0.2); await p.keyboard.type('Bigger, please'); await p.getByRole('button', { name: 'Edit comment 1' }).click(); await p.locator('[data-comment-nudge]').waitFor(); await wait(150); }],
  ['narrow-low', DEMO, { w: 480, h: 600 }],
  ['ultra-dark', DEMO, { w: 3440, h: 1300 }, async (p) => (await talk(p), await next(p))],
  ['ultra-compare-light', DEMO, { w: 3440, h: 1300, light: true }, async (p) => { await next(p); await p.getByRole('button', { name: 'Compare' }).click(); await p.locator('[data-draft-other]').waitFor(); await wait(400); }],
  ['wide-compare', DEMO, { w: 1280, h: 900 }, async (p) => { await next(p); await p.getByRole('button', { name: 'Compare' }).click(); await p.getByRole('button', { name: 'Show version 3' }).click(); await wait(400); }],
  ['reduced', DEMO, { w: 1280, h: 900, reduced: true }, async (p) => { await next(p); const a = await p.locator('[data-draft-changed]').first().evaluate((e) => getComputedStyle(e).animationName); if (a !== 'none') throw new Error(`the mark moves: ${a}`); }],
  ['live-values', `${DEMO}`, { w: 1280, h: 900 }, async (p) => {
    // Another window holds the stream, as an open display does.
    await p.evaluate(async () => {
      const { telemetry } = await import('/src/lib/stores/telemetry.svelte.ts');
      await telemetry.load();
      const c = telemetry.status.channels.find((x) => x.offered);
      await telemetry.start({ install: c.install, channel: c.channel }, 'background');
    });
    await p.getByRole('button', { name: 'Live values' }).click(); await wait(600); }],
  ['card', DEMO, { w: 1280, h: 1100, card: true }],
  ['card-narrow', DEMO, { w: 480, h: 1000, card: true, light: true }],
  ['display-1280', `window=display&slot=1&${DEMO}&drafton=1`, { w: 1280, h: 720, display: true }],
  ['display-dark', `window=display&slot=1&${DEMO}&drafton=1`, { w: 1920, h: 1080, display: true }],
  ['display-strip', `window=display&slot=1&${DEMO}&drafton=1`, { w: 2560, h: 720, display: true, light: true }],
  ['display-overlay', 'window=display&slot=1&drafts=overlay&drafton=1', { w: 1280, h: 800, display: true }],
  ['display-panel', 'window=display&slot=1&drafts=panel&designer=demo&drafton=1', { w: 800, h: 480, display: true }],
];

(async () => {
  const s = await start();
  let failed = 0;
  for (const [name, query, o, act] of STATES) {
    if (only && !only.includes(name)) continue;
    const p = await openPage(s, query, args.theme ? { ...o, light: args.theme === 'light' } : o);
    try {
      if (o.display) await p.locator('[data-draft-on-display] .cp').first().waitFor({ timeout: 90_000 });
      else if (o.card) await p.getByRole('button', { name: 'Open live view' }).waitFor({ timeout: 90_000 });
      else await openLive(p);
      // The app's own first notice would lie over a corner of every picture.
      const notice = p.getByRole('button', { name: 'Dismiss' }).first();
      if (!o.display && (await notice.isVisible())) await notice.click();
      if (act) await act(p);
      else await wait(500);
      if (p.problems.length) throw new Error(p.problems.join('\n'));
      const wide = await p.evaluate(() => {
        const main = document.querySelector('main') ?? document.documentElement;
        return main.scrollWidth - main.clientWidth;
      });
      if (wide > 0) throw new Error(`${wide} px wider than its window`);
      console.log(`ok   ${name}`);
    } catch (e) {
      failed++;
      console.log(`FAIL ${name}: ${e.message}`);
    }
    await p.screenshot({ path: join(out, `${name}.png`) });
    await p.context().close();
  }
  await s.stop();
  process.exit(failed ? 1 : 0);
})();
