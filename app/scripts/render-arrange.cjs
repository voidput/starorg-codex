#!/usr/bin/env node
/**
 * Arrange on screen in the browser mock (docs/plans/specs/game-overlay.md): photographs the game
 * overlay's own page and the app's buttons, and tries it with a real pointer and real keys: move,
 * snap, resize, undo, add, remove, pages, the bar, save, copy, conflict, cancel, Esc, idle; and that
 * nothing of the live overlay is seen under it (`live-under`).
 *
 *   node scripts/render-arrange.cjs --out <folder> [--only drag-4096,app]
 *
 * Every state is a PNG in the folder; exits 1 when a step fails or a page throws. Off-screen: the
 * project's own Vite on a free port and a headless Chromium without the graphics card, driven over
 * its DevTools port, no new dependency (CHROME_BIN names the browser).
 */
const { spawn } = require('node:child_process');
const { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } = require('node:fs');
const { tmpdir } = require('node:os');
const { join, resolve } = require('node:path');

const app = resolve(__dirname, '..');
const args = {};
for (let i = 2; i < process.argv.length; i += 2) args[process.argv[i].replace(/^--/, '')] = process.argv[i + 1];
if (!args.out) {
  console.error('--out <folder> is needed');
  process.exit(2);
}
const only = args.only ? args.only.split(',') : null;
const out = resolve(args.out);
const wait = (ms) => new Promise((r) => setTimeout(r, ms));

function launch(profile) {
  const bins = process.env.CHROME_BIN ? [process.env.CHROME_BIN] : ['chromium', 'google-chrome-stable', 'google-chrome'];
  const flags = ['--headless=new', '--remote-debugging-port=0', `--user-data-dir=${profile}`, '--no-first-run', '--disable-gpu', '--hide-scrollbars', '--force-prefers-reduced-motion', 'about:blank'];
  return new Promise((ok, no) => {
    const next = (i) => {
      if (i >= bins.length) return no(new Error('no Chromium found: set CHROME_BIN'));
      const p = spawn(bins[i], flags, { stdio: ['ignore', 'ignore', 'pipe'] });
      let err = '';
      p.on('error', () => next(i + 1));
      p.stderr.on('data', (d) => {
        err += d;
        const m = /DevTools listening on (ws:\S+)/.exec(err);
        if (m) ok({ proc: p, port: new URL(m[1]).port });
      });
    };
    next(0);
  });
}

async function open(port) {
  const t = await (await fetch(`http://127.0.0.1:${port}/json/new?about:blank`, { method: 'PUT' })).json();
  const ws = new WebSocket(t.webSocketDebuggerUrl);
  await new Promise((ok, no) => ((ws.onopen = ok), (ws.onerror = no)));
  let id = 0;
  const calls = new Map();
  const errors = [];
  ws.onmessage = (e) => {
    const m = JSON.parse(e.data);
    if (m.method === 'Runtime.exceptionThrown') errors.push(m.params.exceptionDetails.exception?.description ?? m.params.exceptionDetails.text);
    if (m.method === 'Runtime.consoleAPICalled' && m.params.type === 'error') errors.push(m.params.args.map((a) => a.value ?? a.description).join(' '));
    if (m.method === 'Log.entryAdded' && /Content Security Policy/.test(m.params.entry.text)) errors.push(m.params.entry.text);
    const c = calls.get(m.id);
    if (!c) return;
    calls.delete(m.id);
    if (m.error) c.no(new Error(m.error.message));
    else c.ok(m.result);
  };
  const send = (method, params = {}) => new Promise((ok, no) => (calls.set(++id, { ok, no }), ws.send(JSON.stringify({ id, method, params }))));
  const run = async (expression) => {
    const r = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
    if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
    return r.result.value;
  };
  for (const d of ['Runtime', 'Log', 'Page']) await send(`${d}.enable`);
  return { send, run, errors, close: () => fetch(`http://127.0.0.1:${port}/json/close/${t.id}`).then(() => ws.close()) };
}

const until = async (p, expr, what) => {
  for (let i = 0; i < 300; i++) {
    if (await p.run(`!!(${expr})`).catch(() => false)) return;
    await wait(100);
  }
  throw new Error(`waited for: ${what ?? expr}; ${p.errors.join('; ')}`);
};
/** A value as page code: JSON, with the characters that could end a string or a script escaped. */
const lit = (v) => JSON.stringify(v).replace(/[<>\u2028\u2029]/g, (c) => `\\u${c.charCodeAt(0).toString(16).padStart(4, '0')}`);
const ok = (yes, what) => {
  if (!yes) throw new Error(what);
};
const near = (a, b, by, what) => ok(Math.abs(a - b) <= by, `${what}: ${a}, not ${b}`);

// ---- A pointer and keys, as a person has them ----------------------------------------------------

const mouse = (p, type, x, y, more = {}) => p.send('Input.dispatchMouseEvent', { type, x, y, button: 'left', buttons: type === 'mouseReleased' ? 0 : 1, clickCount: 1, ...more });
async function drag(p, from, to, more = {}) {
  await mouse(p, 'mousePressed', ...from, more);
  for (let i = 1; i <= 8; i++) await mouse(p, 'mouseMoved', from[0] + ((to[0] - from[0]) * i) / 8, from[1] + ((to[1] - from[1]) * i) / 8, more);
  if (more.hold) return;
  await mouse(p, 'mouseReleased', ...to, more);
  await wait(60);
}
async function click(p, x, y) {
  await mouse(p, 'mousePressed', x, y);
  await mouse(p, 'mouseReleased', x, y);
  await wait(60);
}
const key = async (p, name, code, modifiers = 0) => {
  for (const type of ['keyDown', 'keyUp']) await p.send('Input.dispatchKeyEvent', { type, key: name, code: name.length === 1 ? `Key${name.toUpperCase()}` : name, windowsVirtualKeyCode: code, modifiers });
  await wait(60);
};
const rect = async (p, expr) => {
  const r = await p.run(`(() => { const e = ${expr}; if (!e) return null; const r = e.getBoundingClientRect(); return { x: r.x, y: r.y, w: r.width, h: r.height }; })()`);
  ok(r, `not there: ${expr}`);
  return r;
};
const part = (id) => `document.querySelector('[data-part=${id}]')`;
const mid = (r) => [r.x + r.w / 2, r.y + r.h / 2];
const button = (text, scope = 'document') => `[...${scope}.querySelectorAll('button')].find((b) => (b.textContent.trim() === ${lit(text)} || b.getAttribute('aria-label') === ${lit(text)}) && b.getClientRects().length)`;
/** Pressed with the pointer where it is drawn: something over it would take the click. */
const press = async (p, text, scope) => {
  await until(p, button(text, scope), `the button ${text}`);
  await p.run(`${button(text, scope)}.scrollIntoView({ block: 'nearest' })`);
  const at = mid(await rect(p, button(text, scope)));
  ok(await p.run(`${button(text, scope)}.contains(document.elementFromPoint(${at[0]}, ${at[1]}))`), `something lies over ${text}`);
  await click(p, ...at);
};
const barHas = (text) => `document.querySelector('[role=toolbar]')?.textContent.includes(${lit(text)})`;
/** What the page asked of the app, in order (wrapped around the mock before the page starts). */
const CALLS = `globalThis.__arrange`;
const gone = (p) => until(p, `!document.querySelector('[data-arrange]')`, 'the frames gone');

// ---- The overlay's own page ----------------------------------------------------------------------

/** Moves, sizes, snaps, undoes: the same with every monitor. Leaves the first two parts moved. */
async function dragging(p, [w, h], shoot) {
  const ids = await p.run(`[...document.querySelectorAll('[data-part]')].map((e) => e.dataset.part)`);
  ok(ids.length >= 2, 'two parts at least');
  const stage = await rect(p, `document.querySelector('[data-overlay-canvas]')`);
  near(stage.w, w, 1.5, 'the canvas is as wide as the screen');
  near(stage.h, h, 1.5, 'and as high');
  const [a] = ids;
  const was = await rect(p, part(a));
  const to = [w * 0.42, h * 0.45];
  await drag(p, mid(was), to, { modifiers: 1 });
  const moved = await rect(p, part(a));
  near(moved.x + moved.w / 2, to[0], 1.5, 'the part is where the pointer let go');
  near(moved.y + moved.h / 2, to[1], 1.5, 'and as high');
  near(moved.w, was.w, 0.6, 'a move keeps the size');
  // Nearly in the middle: drawn to the centre, with its line while the button is down.
  await drag(p, mid(moved), [w / 2 + 5, h / 2 - 4], { hold: true });
  ok((await p.run(`document.querySelectorAll('.oc-guide').length`)) === 2, 'a line for each way it met');
  const lines = await p.run(`[...document.querySelectorAll('.oc-guide')].map((e) => [e.offsetWidth, e.offsetHeight]).flat()`);
  ok(Math.max(...lines) > w * 0.99 && lines.some((v) => Math.abs(v - h) < 2), `the lines cross the screen: ${lines}`);
  if (shoot) await shoot('snap');
  await mouse(p, 'mouseReleased', w / 2 + 5, h / 2 - 4);
  await wait(60);
  const mine = await rect(p, part(a));
  near(mine.x + mine.w / 2, w / 2, 0.6, 'snapped to the centre');
  near(mine.y + mine.h / 2, h / 2, 0.6, 'both ways');
  // To the edge of the screen, past it: it stops there.
  await drag(p, mid(mine), [4, h - 4]);
  const corner = await rect(p, part(a));
  near(corner.x, 0, 0.6, 'at the left edge');
  near(corner.y + corner.h, h, 1.2, 'at the lower edge');
  // Shift on the upper right corner sizes the box alone; the lower left one stays.
  await drag(p, [corner.x + corner.w, corner.y], [corner.x + corner.w + 120, corner.y - 90], { modifiers: 1 | 8 });
  const sized = await rect(p, part(a));
  near(sized.w, corner.w + 120, 1.5, 'wider');
  near(sized.h, corner.h + 90, 1.5, 'higher');
  near(sized.x, 0, 0.6, 'the other corner stays');
  await press(p, 'Undo');
  near((await rect(p, part(a))).w, corner.w, 0.6, 'Undo takes back the size alone');
  await key(p, 'z', 90, 2);
  near((await rect(p, part(a))).x, mine.x, 0.6, 'Ctrl+Z takes back one drag');
  await key(p, 'y', 89, 2);
  await press(p, 'Redo');
  near((await rect(p, part(a))).w, sized.w, 0.6, 'and Redo brings both again');
  return { ids, sized };
}

/** The type of a part as drawn: the size of each piece of its words seen, in its order (not the screen reader's). */
const typeOf = (p, id) =>
  p.run(`[...document.querySelectorAll('[data-face-part=${id}] *')].filter((e) => e.offsetWidth > 2 && e.offsetHeight > 2 && [...e.childNodes].some((n) => n.nodeType === 3 && n.textContent.trim())).map((e) => parseFloat(getComputedStyle(e).fontSize))`);
/** The size the bar and the frame say. */
const sizeSaid = (p) => p.run(`[document.querySelector('.size-pct')?.textContent, document.querySelector('.oc-size [data-size]')?.textContent]`);
/** Each piece of type grew or shrank by `f`, the largest within 4 %, nine in ten within 8 % (names stop at their least). */
function inProportion(was, now, f, what) {
  ok(was.length >= 3 && now.length === was.length, `${what}: the same words (${was.length}, ${now.length})`);
  near(Math.max(...now) / Math.max(...was), f, f * 0.04, `${what}: the largest type`);
  const off = was.filter((v, i) => Math.abs(now[i] / v - f) > f * 0.08 && !(f < 1 && now[i] >= 9 && now[i] <= 12)).length;
  ok(off <= Math.floor(was.length / 10), `${what}: ${off} of ${was.length} pieces not in proportion (${was.join(',')} -> ${now.join(',')})`);
}

/** A corner scales the whole part, type too; the Size stepper does the same; both undo. */
async function scaling(p, shoot) {
  const [a] = await p.run(`[...document.querySelectorAll('[data-part]')].map((e) => e.dataset.part)`);
  // To the middle first, so it has room to grow.
  const r0 = await rect(p, part(a));
  await drag(p, mid(r0), [HD[0] * 0.4, HD[1] * 0.45], { modifiers: 1 });
  const was = await rect(p, part(a));
  const type0 = await typeOf(p, a);
  ok(JSON.stringify(await sizeSaid(p)) === JSON.stringify(['100%', '100%']), `100 % said: ${await sizeSaid(p)}`);
  await shoot('100');
  // The lower right corner, half again as large along the diagonal, a little off it: shape kept.
  await drag(p, [was.x + was.w, was.y + was.h], [was.x + was.w * 1.5 + 6, was.y + was.h * 1.5 - 4], { modifiers: 1 });
  const big = await rect(p, part(a));
  near(big.w / was.w, 1.5, 0.02, 'a corner: 150 % as wide');
  near(big.h / was.h, 1.5, 0.02, 'and as high, its shape kept');
  near(big.x, was.x, 0.6, 'the upper left corner stays');
  const said = await sizeSaid(p);
  ok(said[0] === said[1] && /^1(49|50|51)%$/.test(said[0]), `150 % said: ${said}`);
  inProportion(type0, await typeOf(p, a), big.w / was.w, 'a corner to 150 %');
  await shoot('150');
  await key(p, 'z', 90, 2);
  near((await rect(p, part(a))).w, was.w, 0.6, 'Ctrl+Z takes the scaling back');
  ok((await sizeSaid(p))[0] === '100%', 'and its size');
  // The stepper: eight presses down, 5 % each.
  for (let i = 0; i < 8; i++) await press(p, 'Smaller');
  ok((await sizeSaid(p))[0] === '60%', `60 % said: ${await sizeSaid(p)}`);
  const small = await rect(p, part(a));
  near(small.w / was.w, 0.6, 0.01, 'the stepper: the box with it');
  near(small.x + small.w / 2, was.x + was.w / 2, 1, 'around its middle');
  inProportion(type0, await typeOf(p, a), 0.6, 'the stepper to 60 %');
  await shoot('60');
  await press(p, 'Undo');
  ok((await sizeSaid(p))[0] === '65%', 'Undo takes back one press');
  await press(p, 'Redo');
  ok((await sizeSaid(p))[0] === '60%', 'and Redo brings it again');
  // Shift on a corner: the box alone, the size stays.
  const s0 = await rect(p, part(a));
  await drag(p, [s0.x + s0.w, s0.y + s0.h], [s0.x + s0.w + 80, s0.y + s0.h], { modifiers: 1 | 8 });
  const s1 = await rect(p, part(a));
  near(s1.w, s0.w + 80, 1.5, 'Shift: wider');
  near(s1.h, s0.h, 0.6, 'Shift: as high');
  ok((await sizeSaid(p))[0] === '60%', 'Shift: the size stays');
}

/** Typed into the search field `sel`, as keys would. */
async function typeIn(p, sel, text) {
  await p.run(`(() => { const e = document.querySelector(${lit(sel)}); e.focus(); e.select(); })()`);
  await p.send('Input.insertText', { text });
  await wait(120);
}
/** Clicked where it is drawn, scrolled into view first. */
async function tap(p, expr) {
  await p.run(`${expr}.scrollIntoView({ block: 'nearest' })`);
  await click(p, ...mid(await rect(p, expr)));
}
const shownOffers = (p, scope) => p.run(`[...document.querySelectorAll(${lit(`${scope} [data-part-offer]`)})].filter((e) => e.getClientRects().length).map((e) => e.dataset.partOffer)`);

const REAL = [4096, 1728];
const HD = [1920, 1080];
/** name, query, screen, what is done; `shoot(name)`: a picture on the way. */
const PAGE = [
  ['fixture-4096', 'arrange', REAL],
  ['fixture-hd', 'arrange=flight-strip', HD],
  ['combat-4096', 'arrange=combat-corners&obs', REAL],
  ['mining-hd', 'arrange=mining', HD],
  ['drag-4096', 'arrange=combat-corners', REAL, (p, shoot) => dragging(p, REAL, shoot)],
  ['drag-hd', 'arrange=combat-corners', HD, (p, shoot) => dragging(p, HD, shoot)],
  ['scale', 'arrange=combat-corners', HD, scaling],
  // Add panel's list over the game: the same groups and search, headings without folding.
  ['add-search', 'arrange=combat-corners', HD, async (p, shoot) => {
    const list = '[aria-label="Panels to add"]';
    const n = () => p.run(`document.querySelectorAll('[data-arrange] [data-part]').length`);
    const had = await n();
    await press(p, 'Add panel');
    const all = await shownOffers(p, list);
    ok(all.length > 20, `the whole list: ${all.length}`);
    ok(await p.run(`document.activeElement?.matches('[data-parts-search]')`), 'the search has the keys');
    const heads = await p.run(`[...document.querySelectorAll('${list} h3')].map((h) => h.textContent.trim())`);
    ok(heads[0] === 'Alerts 1' && heads.some((h) => /^On foot \d+$/.test(h)), `group names and counts: ${heads}`);
    await typeIn(p, `${list} [data-parts-search]`, 'vitals');
    const hits = await shownOffers(p, list);
    ok(hits.length >= 1 && hits.length < all.length, `the search narrows: ${hits}`);
    await shoot('search');
    await typeIn(p, `${list} [data-parts-search]`, 'zzqx');
    await until(p, `document.querySelector('${list} [data-parts-none]')`, 'no part matches');
    await shoot('none');
    await press(p, 'Clear search');
    ok((await shownOffers(p, list)).length === all.length, 'Clear search brings every part back');
    await typeIn(p, `${list} [data-parts-search]`, 'speed');
    await key(p, 'Escape', 27);
    ok((await shownOffers(p, list)).length === all.length && (await p.run(`!!document.querySelector('[data-arrange]')`)), 'Esc clears the search, arranging goes on');
    await typeIn(p, `${list} [data-parts-search]`, 'speed');
    const [first] = await shownOffers(p, list);
    await tap(p, `document.querySelector('${list} [data-part-offer="${first}"]')`);
    ok((await n()) === had + 1, 'added from a filtered row');
  }],
  ['save', 'arrange=combat-corners', REAL, async (p, shoot) => {
    const { ids, sized } = await dragging(p, REAL);
    await wait(1200);
    const held = await p.run(`${CALLS}.filter((c) => c[0] === 'game_overlay_arrange_beat')`);
    ok(held.length > 1 && held[0][1].active === false && held.some((c) => c[1].active) && held.some((c) => c[1].draft), 'the app was told of input and holds the arrangement');
    await press(p, 'Save');
    const save = (await p.run(`${CALLS}.find((c) => c[0] === 'game_overlay_arrange_save')`))[1];
    const saved = save.design.pages[0].parts.find((x) => x.id === ids[0]);
    near(saved.w * REAL[0], sized.w, 0.6, 'saved as wide as it was seen');
    near(saved.y * REAL[1], sized.y, 0.6, 'and as high up');
    ok(!save.copy && !save.force, 'a plain save');
    await gone(p);
    await shoot('after');
  }],
  ['obs-question', 'arrange=flight-strip&obs', HD, async (p, shoot) => {
    await press(p, 'Save');
    await until(p, barHas('also on your stream'));
    ok(!(await p.run(`${CALLS}.some((c) => c[0] === 'game_overlay_arrange_save')`)), 'nothing is saved before the answer');
    await shoot('ask');
    await press(p, 'Keep arranging');
    ok(!(await p.run(barHas('also on your stream'))), 'the question goes');
    await press(p, 'Save');
    await press(p, 'Save for both');
    await gone(p);
  }],
  ['obs-off', 'arrange=combat-corners&obs=off', REAL, async (p) => {
    await press(p, 'Save');
    await until(p, barHas('If this overlay is a source in OBS'));
    await press(p, 'Save anyway');
    await gone(p);
  }],
  // The canvas has the monitor's shape already: nothing changes in OBS but what was moved.
  ['obs-off-same', 'arrange=flight-strip&obs=off', HD, async (p) => {
    await press(p, 'Save');
    await gone(p);
  }],
  ['copy', 'arrange=flight-strip&obs', HD, async (p) => {
    await press(p, 'Save as a copy');
    ok((await p.run(`${CALLS}.find((c) => c[0] === 'game_overlay_arrange_save')[1].copy`)) === true, 'a copy');
    await gone(p);
  }],
  ['conflict', 'arrange=flight-strip&answer=conflict', HD, async (p, shoot) => {
    await press(p, 'Save');
    await until(p, barHas('changed in the app meanwhile'));
    await shoot('refused');
    await press(p, 'Save over it');
    await gone(p);
    ok((await p.run(`${CALLS}.filter((c) => c[0] === 'game_overlay_arrange_save')[1][1].force`)) === true, 'forced only then');
  }],
  ['full', 'arrange=flight-strip&answer=full', HD, async (p) => {
    await press(p, 'Save');
    await until(p, barHas('delete one in the app first'));
  }],
  ['cancel', 'arrange=flight-strip', HD, async (p) => {
    await press(p, 'Cancel');
    await gone(p);
    ok((await p.run(`${CALLS}.at(-1)[1].why`)) === 'cancel', 'ended by Cancel');
  }],
  ['esc', 'arrange=flight-strip', HD, async (p) => {
    // With a part chosen and the list open: one press is enough.
    const [id] = await p.run(`[...document.querySelectorAll('[data-part]')].map((e) => e.dataset.part)`);
    await click(p, ...mid(await rect(p, part(id))));
    await key(p, 'ArrowRight', 39);
    await press(p, 'Add panel');
    await key(p, 'Escape', 27);
    await gone(p);
    ok((await p.run(`${CALLS}.at(-1)[1].why`)) === 'esc', 'ended by Esc');
    ok(await p.run(`${CALLS}.some((c) => c[0] === 'game_overlay_arrange_beat' && c[1].draft)`), 'the last move was told first');
  }],
  ['esc-unchanged', 'arrange=flight-strip', HD, async (p) => {
    const [id] = await p.run(`[...document.querySelectorAll('[data-part]')].map((e) => e.dataset.part)`);
    const at = mid(await rect(p, part(id)));
    await drag(p, at, [at[0] - 90, at[1] - 200]);
    await key(p, 'z', 90, 2);
    await key(p, 'Escape', 27);
    await gone(p);
    ok((await p.run(`${CALLS}.at(-1)[1].why`)) === 'cancel', 'with every change undone there is nothing to keep');
  }],
  ['add-remove', 'arrange=combat-corners', HD, async (p, shoot) => {
    const n = () => p.run(`document.querySelectorAll('[data-part]').length`);
    const had = await n();
    await press(p, 'Add panel');
    await shoot('list');
    await press(p, 'Alerts in words');
    if ((await n()) === had) {
      ok(await p.run(barHas('already shows the alerts')), 'says why nothing was added');
      await press(p, 'Add panel');
      await press(p, 'Speed', `document.querySelector('[role=toolbar]')`);
    }
    ok((await n()) === had + 1, 'a part more');
    ok(await p.run(`!!document.querySelector('[data-part][data-selected]')`), 'it is chosen');
    await shoot('added');
    await press(p, 'Remove');
    ok((await n()) === had, 'taken off');
    await key(p, 'z', 90, 2);
    ok((await n()) === had + 1, 'and back');
  }],
  ['pages', 'arrange=mining', HD, async (p) => {
    await press(p, 'On the way');
    ok((await p.run(`document.querySelector('[role=radio][aria-checked=true]').textContent`)) === 'On the way', 'the other page');
  }],
  ['bar', 'arrange=flight-strip', HD, async (p) => {
    const bar = `document.querySelector('[role=toolbar]')`;
    const grip = async () => mid(await rect(p, `document.querySelector('[aria-label="Move this bar"]')`));
    await drag(p, await grip(), [-300, 3000]);
    const r = await rect(p, bar);
    ok(r.x >= 0 && r.y + r.h <= HD[1], 'the bar stays on the screen');
    await press(p, 'Add panel');
    const list = await rect(p, `document.querySelector('[aria-label="Panels to add"]')`);
    ok(list.y >= 0 && list.y + list.h <= r.y, 'the list opens upwards there');
  }],
  ['idle', 'arrange=flight-strip&idle=20', HD, async (p, shoot) => {
    await until(p, barHas('No input: it ends in'));
    await shoot('warn');
    await mouse(p, 'mouseMoved', 500, 500, { button: 'none', buttons: 0 });
    await until(p, `!${barHas('No input')}`, 'the countdown gone after input');
  }],
  ['idle-end', 'arrange=flight-strip&idle=4', HD, async (p) => gone(p)],
  ['draft', 'arrange=combat-corners&draft', HD, async (p) => {
    ok(await p.run(barHas('What you had not saved is back')), 'says so');
    const n = await p.run(`document.querySelectorAll('[data-part]').length`);
    await press(p, 'Undo');
    ok((await p.run(`document.querySelectorAll('[data-part]').length`)) === n + 1, 'Undo goes back to the saved one');
  }],
  ['no-keys', 'arrange=flight-strip&nokeys', HD, async (p) => ok(!(await p.run(barHas('Esc'))), 'no word of Esc')],
];

// ---- The live overlay gives way ------------------------------------------------------------------

/**
 * The host's order: the live overlay, then `gone` and `arrange` while the window is hidden. A hidden
 * window's clock stands (WebKitGTK), so a part on its way out is still in the page when arranging
 * shows: with motion on and every animation held, none of it may be seen.
 */
const liveDrawn = `[...document.querySelectorAll('[data-live] [data-part]')].filter((e) => e.checkVisibility({ opacityProperty: true }))`;
const LIVE = [
  ['live-under', 'arrange=combat-corners&live', HD, async (p, shoot) => {
    await until(p, `${liveDrawn}.length === 2`, 'the live overlay');
    await wait(600);
    await shoot('before');
    await p.send('Animation.enable');
    await p.send('Animation.setPlaybackRate', { playbackRate: 0 });
    await p.run('globalThis.__arrangeNow()');
    await until(p, `document.querySelector('[data-arrange] [data-part]')`, 'the arranging copy');
    await wait(400);
    ok((await p.run(`${liveDrawn}.length`)) === 0, 'no live part is seen while arranging');
    ok(await p.run(`!document.querySelector('[data-live]').checkVisibility()`), 'the live layer is out of the picture');
    await shoot('held');
    await p.send('Animation.setPlaybackRate', { playbackRate: 1 });
    await wait(400);
    ok((await p.run(`${liveDrawn}.length`)) === 0, 'nor once the clock runs');
    await shoot('arranging');
    await press(p, 'Cancel');
    await gone(p);
    await until(p, `${liveDrawn}.length === 2`, 'the live overlay comes back after');
  }],
];

// ---- The app's window ----------------------------------------------------------------------------

/** The mock's own commands from outside, as the overlay's window would call them. */
const ask = (p, cmd, a) => p.run(`import('/src/lib/contract/client.ts').then((m) => m.call(${lit(cmd)}, ${lit(a)}))`);
const saved = async (p, slot) => (await ask(p, 'cockpit_layouts_get', {})).doc.overlay_designs?.[slot];
const says = (text) => `document.body.textContent.includes(${lit(text)})`;
/** Stands in for the overlay's window: hands back the design with its first part moved. */
async function handBack(p, slot, x, more = {}) {
  await until(p, `import('/src/lib/contract/client.ts').then((m) => m.call('game_overlay_status', {})).then((s) => s.arrange?.phase === 'on')`, 'arranging is on');
  const { session } = (await ask(p, 'game_overlay_status', {})).arrange;
  const d = structuredClone(await saved(p, slot));
  d.w = 2560;
  d.pages[0].parts[0].x = x;
  await ask(p, 'game_overlay_arrange_beat', { req: { session, active: true, draft: d } });
  await ask(p, 'game_overlay_arrange_save', { req: { session, design: d, copy: false, force: false, ...more } });
}
const START_HERE = ['screen=game-overlay&gameoverlay=game-not-running', [1280, 1000], `document.querySelector('[data-game-overlay-status]')`];
const useOne = async (p) => {
  await press(p, 'Use Flight strip');
  await until(p, button('Arrange on screen: Flight strip'), 'the button on the page');
};
/** The editor's Parts column. */
const PARTS = '[data-overlay-editor] .dz-cat';
const openEditor = async (p) => {
  await press(p, 'Edit Flight strip');
  await until(p, `document.querySelector('[data-overlay-editor] [data-parts-list]')`);
};
const APP = [
  ['app-parts', ...START_HERE, async (p, shoot) => {
    await useOne(p);
    await openEditor(p);
    const all = await shownOffers(p, PARTS);
    const groups = await p.run(`[...document.querySelectorAll('${PARTS} [data-group]')].map((g) => g.dataset.group)`);
    ok(groups[0] === 'alerts' && groups.includes('built-in:On foot') && all.length > 20, `groups: ${groups}`);
    ok(await p.run(`[...document.querySelectorAll('${PARTS} [aria-expanded]')].every((b) => b.getAttribute('aria-expanded') === 'true')`), 'all open at first');
    await p.run(`document.querySelector('${PARTS}').scrollTo(0, 0)`);
    await shoot('open');
    // Fold two; the list is shorter, and stays so after a reload.
    const head = (id) => `document.querySelector('${PARTS} [data-group="${id}"] button[aria-expanded]')`;
    for (const id of ['built-in:Flight', 'built-in:On foot']) await tap(p, head(id));
    ok((await p.run(`${head('built-in:Flight')}.getAttribute('aria-expanded')`)) === 'false', 'folded');
    const fewer = await shownOffers(p, PARTS);
    ok(fewer.length < all.length, 'its rows hidden');
    await shoot('folded');
    await p.send('Page.reload', {});
    await until(p, `document.querySelector('[data-game-overlay-status]')`);
    await until(p, button('Edit Flight strip')).catch(() => useOne(p));
    await openEditor(p);
    ok((await p.run(`${head('built-in:On foot')}.getAttribute('aria-expanded')`)) === 'false', 'still folded after a reload');
    ok((await shownOffers(p, PARTS)).length === fewer.length, 'the same rows');
    // A search opens every group with a hit, a folded one too, and folds nothing back.
    await typeIn(p, `${PARTS} [data-parts-search]`, 'vitals');
    const hits = await shownOffers(p, PARTS);
    ok(hits.length >= 1 && hits.length < all.length, `the search narrows: ${hits}`);
    ok(await p.run(`[...document.querySelectorAll('${PARTS} [data-group]')].every((g) => g.querySelector('[data-part-offer]').getClientRects().length)`), 'groups with a hit are open');
    await shoot('search');
    const parts = () => p.run(`document.querySelectorAll('[data-overlay-editor] [data-part]').length`);
    const had = await parts();
    await tap(p, `document.querySelector('${PARTS} [data-part-offer="${hits[0]}"]')`);
    ok((await parts()) === had + 1, 'added by a click on a filtered row');
    await typeIn(p, `${PARTS} [data-parts-search]`, 'zzqx');
    await until(p, `document.querySelector('${PARTS} [data-parts-none]')?.textContent.includes('No part matches “zzqx”.')`);
    await shoot('none');
    await press(p, 'Clear search');
    ok((await shownOffers(p, PARTS)).length === fewer.length, 'Clear search: back to the list as folded');
    await typeIn(p, `${PARTS} [data-parts-search]`, 'vitals');
    await key(p, 'Escape', 27);
    ok((await p.run(`document.querySelector('${PARTS} [data-parts-search]').value`)) === '' && (await p.run(`!!document.querySelector('[data-overlay-editor]')`)), 'Esc clears the search, the editor stays');
    // The heading and the search stay in view while the column scrolls.
    await p.run(`document.querySelector('${PARTS}').scrollTo(0, 400)`);
    const col = await rect(p, `document.querySelector('${PARTS}')`);
    const field = await rect(p, `document.querySelector('${PARTS} [data-parts-search]')`);
    ok(field.y >= col.y && field.y < col.y + 120, 'the search stays at the top');
    for (const id of ['built-in:Flight', 'built-in:On foot']) await tap(p, head(id));
  }],
  ['app-page', ...START_HERE, async (p, shoot) => {
    await useOne(p);
    await p.run(`document.querySelector('main').scrollTo(0, 0)`);
    await shoot('button');
    await press(p, 'Arrange on screen: Flight strip');
    await until(p, says('Save or Cancel on the bar'));
    await shoot('on');
    await handBack(p, 'overlay-1', 0.4);
    await until(p, says('Saved Flight strip'));
    const d = await saved(p, 'overlay-1');
    ok(d.w === 2560 && d.pages[0].parts[0].x === 0.4, 'saved into its place');
    // Ended without a save: offered again.
    await press(p, 'Arrange on screen: Flight strip');
    await until(p, button('Stop arranging: Flight strip'));
    await until(p, `import('/src/lib/contract/client.ts').then((m) => m.call('game_overlay_status', {})).then((s) => s.arrange?.phase === 'on')`);
    const { session } = (await ask(p, 'game_overlay_status', {})).arrange;
    await ask(p, 'game_overlay_arrange_beat', { req: { session, active: true, draft: d } });
    await press(p, 'Stop arranging: Flight strip');
    await until(p, button('Arrange on screen (continue): Flight strip'));
    await until(p, says('kept until you close the app'));
  }],
  ['app-designer', ...START_HERE, async (p, shoot) => {
    await useOne(p);
    await press(p, 'Edit Flight strip');
    await until(p, `document.querySelector('[data-overlay-editor]')`);
    await until(p, button('Arrange on screen: Flight strip', `document.querySelector('[data-overlay-editor]')`));
    await shoot('editor');
    // An unsaved change is saved first.
    await p.run(`document.querySelector('[data-overlay-editor] [data-part]').focus()`);
    await key(p, 'ArrowDown', 40);
    await until(p, says('unsaved'));
    const before = (await saved(p, 'overlay-1')).pages[0].parts[0].y;
    await press(p, 'Arrange on screen: Flight strip');
    await until(p, button('Stop arranging: Flight strip'));
    ok((await saved(p, 'overlay-1')).pages[0].parts[0].y !== before, 'saved before it starts');
    await handBack(p, 'overlay-1', 0.3);
    // The open editor goes on from what was arranged: its next save does not write the old one back.
    await until(p, says('Saved Flight strip'));
    const left = `document.querySelector('[data-overlay-editor] [data-part]').getAttribute('aria-label')`;
    await until(p, `${left}.includes(', 768 from the left')`, 'the editor shows what was arranged');
    // Changed in the editor while arranging: a conflict, not a silent overwrite.
    await press(p, 'Arrange on screen: Flight strip');
    await until(p, button('Stop arranging: Flight strip'));
    await p.run(`document.querySelector('[data-overlay-editor] [data-part]').focus()`);
    await key(p, 'ArrowDown', 40);
    await press(p, 'Save', `document.querySelector('[data-overlay-editor]')`);
    await wait(300);
    const mine = await saved(p, 'overlay-1');
    await handBack(p, 'overlay-1', 0.1);
    await wait(300);
    const now = await ask(p, 'game_overlay_status', {});
    ok(now.arrange?.phase === 'on', 'refused: arranging goes on');
    ok(JSON.stringify(await saved(p, 'overlay-1')) === JSON.stringify(mine), 'nothing was written over');
    await press(p, 'Stop arranging: Flight strip');
    await press(p, 'Overlays', `document.querySelector('[data-overlay-editor]')`);
    await until(p, `document.querySelector('[aria-label="Your overlays"]')`);
    await until(p, button('Arrange on screen (continue): Flight strip'), 'the button on the card');
  }],
];

/** A made-up scene behind the see-through page, and the calls it makes written down. */
const BEHIND = `(() => {
  const d = document.createElement('div');
  d.style.cssText = 'position:fixed;inset:0;z-index:-1;background:radial-gradient(circle at 72% 30%,#f7e3b4 0 5%,#b98a55 9%,transparent 24%),linear-gradient(170deg,#16243c 0 38%,#5b7fa6 58%,#c9b28d 63%,#6e5337 100%)';
  document.body.prepend(d);
})()`;

(async () => {
  mkdirSync(out, { recursive: true });
  const profile = mkdtempSync(join(tmpdir(), 'render-arrange-'));
  let server, chrome;
  let code = 0;
  try {
    const conf = JSON.parse(readFileSync(join(app, 'src-tauri/tauri.conf.json'), 'utf8')).app.security.csp;
    const csp = Object.entries(conf).map(([k, v]) => `${k} ${k === 'script-src' ? "'self' 'unsafe-inline'" : v}`).join('; ');
    const { createServer } = await import('vite');
    server = await createServer({ root: app, configFile: join(app, 'vite.config.ts'), cacheDir: join(profile, 'vite'), logLevel: 'error', server: { port: 0, strictPort: false, host: '127.0.0.1', hmr: false, watch: null, fs: { allow: [resolve(app, '..')] }, headers: { 'Content-Security-Policy': csp } } });
    await server.listen();
    const base = `http://127.0.0.1:${server.httpServer.address().port}/`;
    chrome = await launch(join(profile, 'chrome'));
    const state = async (name, url, [w, h], ready, act, behind, motion = false) => {
      if (only && !only.includes(name)) return;
      const p = await open(chrome.port);
      const shoot = async (more) => {
        const shot = await p.send('Page.captureScreenshot', { format: 'png' });
        const to = join(out, `arrange-${name}${more ? `-${more}` : ''}.png`);
        writeFileSync(to, Buffer.from(shot.data, 'base64'));
        console.log(to);
      };
      try {
        await p.send('Emulation.setDeviceMetricsOverride', { width: w, height: h, deviceScaleFactor: 1, mobile: false });
        // The parts come and go with their effect, as on a desktop with motion on.
        if (motion) await p.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-reduced-motion', value: 'no-preference' }] });
        await p.send('Page.navigate', { url: base + url });
        await until(p, ready);
        if (behind) await p.run(BEHIND);
        await p.run('document.fonts.ready.then(() => true)');
        await wait(500);
        if (act) await act(p, shoot);
        await wait(200);
        await shoot();
        if (p.errors.length) throw new Error(p.errors.join('; '));
      } catch (e) {
        console.error(`${name}: ${e.message}`);
        await shoot('failed').catch(() => {});
        code = 1;
      }
      await p.close();
    };
    for (const [name, query, size, act] of PAGE) await state(name, `game-overlay.html?${query}`, size, `document.querySelector('[data-arrange] [data-part]')`, act, true);
    for (const [name, query, size, act] of LIVE) await state(name, `game-overlay.html?${query}`, size, `document.querySelector('[data-live] [data-part]')`, act, true, true);
    for (const [name, query, size, ready, act] of APP) await state(name, `?state=ready&telemetry=on&${query}`, size, ready, act, false);
  } catch (e) {
    console.error(e);
    code = 1;
  } finally {
    chrome?.proc.kill();
    await server?.close();
    await wait(300);
    rmSync(profile, { recursive: true, force: true, maxRetries: 5 });
  }
  process.exit(code);
})();
