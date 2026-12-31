// Headless check of the live view of an assistant's draft (docs/plans/specs/mcp-cockpit-designs.md)
// against the mock: everything with the keyboard alone (open, pick a part, comment, an area, read
// an answer, versions, go back, save), then the rules that keep a new round from changing the
// drawing under the player, and a draft on a display. Never opens a window.
//   PLAYWRIGHT_CORE=<...> node scripts/keyboard-live-drafts.cjs
const { comments, current, start, openPage, openLive, round, drawn, drawnIs, mock, wait } = require('./live-drafts-lib.cjs');
const results = [];
const check = (name, ok, info = '') => results.push(`${ok ? 'PASS' : 'FAIL'} ${name}${info !== '' ? ` (${info})` : ''}`);
const relabel = (d) => void (d.panels[0].elements[0].label = `Round ${Math.random().toString(36).slice(2, 6)}`);

(async () => {
  const s = await start();
  const focus = (page) => page.evaluate(() => { const e = document.activeElement; return e === document.body ? 'body' : (e.getAttribute('aria-label') ?? e.textContent.trim().slice(0, 60)); });
  /** Tab until `name` has the focus. */
  const tabTo = async (page, name, max = 80) => {
    for (let i = 0; i < max; i++) {
      if ((await focus(page)).match(name)) return true;
      await page.keyboard.press('Tab');
    }
    return false;
  };
  const text = (page) => page.locator('[data-draft-workspace]').innerText();
  const news = (page) => page.locator('[data-draft-news]').innerText();
  try {
    // ---- With the keyboard alone ---------------------------------------------------------------
    let page = await openPage(s, 'drafts=change&designer=demo');
    await page.getByRole('button', { name: 'Open live view' }).waitFor({ timeout: 90_000 });
    check('Tab reaches Open live view', await tabTo(page, /^Open live view/, 200));
    await page.keyboard.press('Enter');
    await page.locator('[data-draft-drawn] .cp').first().waitFor();
    check('the focus is on the heading', /Flight deck/.test(await focus(page)), await focus(page));
    check('Follow changes is on', await page.getByRole('switch', { name: 'Follow changes' }).isChecked());
    check('the drawing is inert', (await page.locator('[data-draft-drawn] [inert]').count()) > 0);
    check('Live values say why they are off', /need running telemetry/.test(await text(page)) && (await page.getByRole('button', { name: 'Live values' }).isDisabled()));

    check('Tab reaches the parts', await tabTo(page, /^Parts of this page/));
    await page.keyboard.press('Enter');
    await page.keyboard.press('Tab');
    const first = await focus(page);
    await page.keyboard.press('ArrowDown');
    const second = await focus(page);
    check('arrows move through the parts', first !== second, `${first} / ${second}`);
    check('the part is outlined in the drawing', (await page.locator('[data-draft-picked]').count()) === 1);
    await page.keyboard.press('End');
    const last = await focus(page);
    await page.keyboard.press('Home');
    check('Home and End', (await focus(page)) === first && last !== first);
    await page.keyboard.press('ArrowDown');
    await page.keyboard.press('Enter');
    check('Enter opens the box with the focus in the text', (await focus(page)) === 'Your comment');
    await page.keyboard.type('Bigger, please');
    await page.keyboard.press('Escape');
    check('Escape leaves a typed text', (await page.getByRole('textbox', { name: 'Your comment' }).inputValue()) === 'Bigger, please');
    // A round comes while the player writes: nothing moves, and it says so.
    await round(page, relabel);
    await wait(1500);
    check('a round waits while a comment is written', (await drawn(page)) === 3 && /Version 4 is here/.test(await news(page)), await news(page));
    check('the text is still there, with the focus', (await focus(page)) === 'Your comment' && (await page.getByRole('textbox', { name: 'Your comment' }).inputValue()) === 'Bigger, please');
    await page.keyboard.press('Control+Enter');
    await page.locator('[data-comment]').waitFor();
    check('the focus is back in the list of parts', (await focus(page)) === second, await focus(page));
    const [c] = await comments(page);
    check('the comment is stored with its part and round', c.text === 'Bigger, please' && c.on.what === 'part' && !!c.on.panel.ref && c.round === 3 && c.state === 'open', JSON.stringify(c.on));
    await drawnIs(page, 4);
    check('then the round comes in by itself', true);
    check('the focus stays through the swap', (await focus(page)) === second, await focus(page));
    check('what changed is listed and marked', /Changed since version 3/.test(await text(page)) && (await page.locator('[data-draft-changed]').count()) > 0);
    check('it is said once in a polite live region', /Version 4 is shown/.test(await page.locator('[data-draft-workspace] [aria-live="polite"]').innerText()));
    await wait(4200);
    check('the marks go after four seconds', (await page.locator('[data-draft-changed]').count()) === 0);

    // An area.
    check('Tab reaches Draw an area', await (async () => { await page.keyboard.press('Shift+Tab'); await page.keyboard.press('Shift+Tab'); return tabTo(page, /^Draw an area/); })());
    await page.keyboard.press('Enter');
    await wait(100);
    const before = await focus(page);
    await page.keyboard.press('ArrowRight');
    await page.keyboard.press('Shift+ArrowDown');
    const after = await focus(page);
    check('arrows move and size the area', /^Area: 35%/.test(before) && /^Area: 37% from the left, 35% from the top, 30% wide, 32% high/.test(after), after);
    await page.keyboard.press('Escape');
    check('Escape cancels the area', (await page.locator('.dl-keybox').count()) === 0 && /^Draw an area/.test(await focus(page)), await focus(page));
    await page.keyboard.press('Enter');
    await wait(100);
    await page.keyboard.press('Enter');
    await wait(100);
    check('Enter takes it', (await focus(page)) === 'Your comment');
    await page.keyboard.press('Shift+Tab');
    await page.keyboard.press('Enter');
    check('a quick text fills the box and stays editable', /Try another version/.test(await page.getByRole('textbox', { name: 'Your comment' }).inputValue()) && (await focus(page)) === 'Your comment');
    await page.keyboard.press('Control+Enter');
    await wait(200);
    check('the area is stored', (await comments(page))[1]?.on.area?.join() === '350,350,300,300', JSON.stringify((await comments(page))[1]?.on.area));

    // Answered.
    await mock(page, (m) => { const d = m.handlers.design_drafts_get().drafts[0]; m.live.read(d.id); });
    await wait(200);
    check('read comments say so', /2 read/.test(await text(page)));
    await mock(page, (m) => { const d = m.handlers.design_drafts_get().drafts[0]; const c = m.handlers.design_draft_comments({ req: { id: d.id } }).comments[0]; m.live.answer(d.id, c.id, '<b>Done</b> [see](https://example.org)', 4); });
    await wait(200);
    check('an answer is plain text', (await page.locator('[data-comment] b, [data-comment] a').count()) === 0 && /<b>Done<\/b> \[see\]/.test(await text(page)));
    check('an answer is said', /answered a comment/.test(await page.locator('[data-draft-workspace] [aria-live="polite"]').innerText()));
    check('Tab reaches Open again', await tabTo(page, /^Open comment 1 again/));
    await page.keyboard.press('Enter');
    await wait(200);
    check('open again', (await comments(page))[0].state === 'open' && /before you opened it again/.test(await text(page)));
    check('Tab reaches Edit', await tabTo(page, /^Edit comment 1/));
    await page.keyboard.press('Enter');
    await wait(100);
    await page.keyboard.type(' now');
    await page.keyboard.press('Control+Enter');
    await wait(200);
    check('edited, its answer gone', (await comments(page))[0].text === 'Bigger, please now' && !(await comments(page))[0].answer);
    check('Tab reaches Delete', await tabTo(page, /^Delete$/));
    await page.keyboard.press('Enter');
    await page.keyboard.press('Enter');
    await wait(300);
    check('deleted, and the focus is somewhere', (await comments(page)).length === 1 && (await focus(page)) !== 'body', await focus(page));

    // The part goes away.
    await page.getByRole('button', { name: /^Parts of this page/ }).focus();
    await tabTo(page, /^Speed$|^Readout: Now/);
    await page.keyboard.press('Enter');
    await page.keyboard.type('Keep it');
    await page.keyboard.press('Control+Enter');
    await wait(200);
    await round(page, (d) => { for (const l of d.layouts) for (const p of l.pages) { const own = p.panels.filter((x) => x.panel === 'builtin-speed').map((x) => x.id); p.panels = p.panels.filter((x) => !own.includes(x.id)); for (const k of Object.keys(p.forms)) p.forms[k] = p.forms[k].filter((x) => !own.includes(x.p)); } });
    await drawnIs(page, 5);
    check('a part that is gone is said', /is not in version 5\./.test(await text(page)));

    // Versions.
    await page.locator('[data-draft-workspace] [role="tab"][aria-selected="true"]').focus();
    await page.keyboard.press('ArrowRight');
    check('the versions tab by arrow', (await page.getByRole('list', { name: 'Versions of this draft' }).isVisible()));
    check('Tab reaches version 4', await tabTo(page, /^Version 4/));
    await page.keyboard.press('Enter');
    await drawnIs(page, 4);
    check('looking at a version offers no Save', (await page.getByRole('button', { name: 'Save as new' }).count()) === 0);
    await round(page, relabel);
    await wait(1600);
    check('following pauses while an older one is looked at', (await drawn(page)) === 4 && /Version 6 is here/.test(await news(page)));
    check('Tab reaches Go back', await tabTo(page, /^Go back to version 4/));
    await page.keyboard.press('Enter');
    await wait(400);
    check('going back waits until the newer version was looked at', (await current(page)).round === 6 && (await drawn(page)) === 4 && /Off: look at version 6 first/.test(await page.locator('[data-draft-bar]').innerText()));
    check('Tab reaches Show it now', await (async () => { await page.locator('[data-draft-workspace] h2').focus(); return tabTo(page, /^Show it now/); })());
    await page.keyboard.press('Enter');
    await drawnIs(page, 6);
    check('Tab reaches version 4 again', await tabTo(page, /^Version 4/));
    await page.keyboard.press('Enter');
    await drawnIs(page, 4);
    await wait(900);
    check('Tab reaches Go back again', await tabTo(page, /^Go back to version 4/));
    await page.keyboard.press('Enter');
    await drawnIs(page, 7);
    check('going back makes a new version', /version 4 again/.test(await text(page)));
    check('the focus stays in the bar', (await focus(page)) !== 'body', await focus(page));
    await wait(900);
    check('Tab reaches Save as new', await tabTo(page, /^Save as new/));
    await page.keyboard.press('Enter');
    await page.getByText('Saved Flight deck').first().waitFor();
    await wait(900);
    check('saved without a mouse; the focus is on the page', (await page.locator('[data-draft-workspace]').count()) === 0 && (await focus(page)) !== 'body', await focus(page));
    check('no error in the page', page.problems.length === 0, page.problems.join(' | ').slice(0, 300));
    await page.context().close();

    // ---- Rounds and the pointer ------------------------------------------------------------------
    page = await openPage(s, 'drafts=change&designer=demo', { h: 1000 });
    await openLive(page);
    const save = page.getByRole('button', { name: 'Save as new' });
    await page.locator('[data-draft-status]').hover();
    await save.hover();
    await round(page, relabel);
    await wait(1600);
    check('the pointer over the bar holds the round back', (await drawn(page)) === 3);
    check('and Save is off, with the reason, still focusable', (await save.getAttribute('aria-disabled')) === 'true' && !(await save.evaluate((b) => b.disabled)) && /look at version 4 first/.test(await text(page)));
    await save.click({ force: true });
    await wait(200);
    check('a click on it saves nothing', (await page.locator('[data-draft-workspace]').count()) === 1);
    await page.locator('[data-draft-status]').hover();
    await page.locator('[data-draft-workspace] h2').focus();
    await drawnIs(page, 4);
    await save.click();
    await wait(200);
    check('a click just after a swap does nothing and says so', (await page.locator('[data-draft-workspace]').count()) === 1 && /just changed/.test(await news(page)), await news(page));
    await page.locator('[data-draft-workspace] h2').focus();
    await page.locator('[data-draft-status]').hover();

    // A swap must not take a press that began before it.
    const layer = page.locator('[data-draft-layer]');
    const lb = await layer.boundingBox();
    await wait(1000);
    await page.mouse.move(lb.x + 40, lb.y + 60);
    await page.mouse.down();
    await round(page, relabel);
    await wait(1200);
    check('a pressed pointer holds the round back', (await drawn(page)) === 4);
    await page.mouse.up();
    await wait(300);
    check('a click in the drawing opens the box for the part under it', (await page.locator('[data-comment-box]').count()) === 1, await page.locator('[data-comment-box] h3').innerText());
    await page.keyboard.press('Escape');
    await drawnIs(page, 5);
    await wait(1000);
    await page.mouse.move(lb.x + 30, lb.y + 30);
    await page.mouse.down();
    await page.mouse.move(lb.x + 130, lb.y + 110, { steps: 4 });
    await page.mouse.up();
    await wait(200);
    check('a drag is an area', /^Comment on An area/.test(await page.locator('[data-comment-box] h3').innerText()));
    await page.keyboard.press('Escape');
    await wait(1200);

    // Fast rounds.
    await page.evaluate(() => { document.querySelector('main').scrollTop = 60; });
    await page.getByRole('switch', { name: 'Follow changes' }).focus();
    const scroll = await page.evaluate(() => document.querySelector('main').scrollTop);
    await page.evaluate(() => {
      const seen = (globalThis.__seen = []);
      const el = document.querySelector('[data-draft-drawn]');
      const cell = document.querySelector('[data-draft-drawn] [data-panel-id]');
      globalThis.__cell = cell;
      new MutationObserver(() => seen.push({ n: Number(el.dataset.draftDrawn), t: performance.now() })).observe(el, { attributes: true, attributeFilter: ['data-draft-drawn'] });
    });
    for (let i = 0; i < 10; i++) {
      await round(page, relabel);
      await wait(500);
    }
    await wait(1500);
    const seen = await page.evaluate(() => globalThis.__seen);
    const gaps = seen.slice(1).map((x, i) => x.t - seen[i].t);
    check('ten rounds in five seconds: at most one swap a second, the last one shown', seen.length <= 7 && seen.length >= 4 && Math.min(...gaps) >= 950 && seen.at(-1).n === 15, `${seen.length} swaps, smallest gap ${Math.round(Math.min(...gaps))} ms, last ${seen.at(-1)?.n}`);
    check('the focus and the scroll stay', (await page.evaluate(() => document.activeElement?.getAttribute('role'))) === 'switch' && (await page.evaluate(() => document.querySelector('main').scrollTop)) === scroll);
    check('the drawing is changed, not made anew', await page.evaluate(() => globalThis.__cell.isConnected));

    // Following off; an unreadable round.
    await page.keyboard.press('Space');
    await round(page, relabel);
    await wait(1500);
    check('with following off a round only comes on a click', (await drawn(page)) === 15 && /Version 16 is here/.test(await news(page)));
    await page.getByRole('button', { name: 'Show it now' }).click();
    await drawnIs(page, 16);
    await round(page, () => ({ format: 'starorg-codex-layout', version: 7, kind: 'mfd', name: 'x' }));
    await wait(1200);
    check('an unreadable round leaves the good drawing and turns Save off', (await drawn(page)) === 16 && /Version 17 cannot be read/.test(await news(page)) && (await save.getAttribute('aria-disabled')) === 'true', await news(page));
    await mock(page, (m) => m.setOn(false));
    await page.getByText('This draft is not there any more').waitFor();
    check('a draft that goes away is said', true);
    check('no error in the page (pointer)', page.problems.length === 0, page.problems.join(' | ').slice(0, 300));
    await page.context().close();

    // ---- What may be acted on, and where the comment box is -----------------------------------------
    const boxText = (p) => p.getByRole('textbox', { name: 'Your comment' });
    page = await openPage(s, 'drafts=change&designer=demo', { h: 800 });
    await openLive(page);
    await page.locator('[data-draft-status]').hover();
    await round(page, relabel);
    await drawnIs(page, 4);
    await wait(1000);
    await page.getByRole('tab', { name: 'Versions' }).click();
    await page.getByRole('button', { name: /^Version 3/ }).click();
    await drawnIs(page, 3);
    await wait(900);
    const goBack = page.getByRole('button', { name: 'Go back to version 3' });
    await goBack.hover();
    await page.mouse.down();
    await round(page, relabel);
    await wait(60);
    await page.mouse.up();
    await wait(500);
    check('a round that comes under the click on Go back is not replaced unseen', (await current(page)).round === 5 && /Version 5 is here/.test(await news(page)), JSON.stringify(await current(page)));
    // One that cannot be read: going back is the way out, once the window has said so.
    await page.mouse.down();
    await round(page, () => ({ format: 'starorg-codex-layout', version: 7, kind: 'mfd', name: 'x' }));
    await wait(60);
    await page.mouse.up();
    await wait(300);
    check('nor is one that cannot be read, under the click', (await current(page)).round === 6);
    await page.locator('[data-draft-status]').hover();
    await page.evaluate(() => document.activeElement?.blur());
    await wait(200);
    check('a newer readable one is still to be looked at', (await goBack.getAttribute('aria-disabled')) === 'true');
    await page.context().close();

    page = await openPage(s, 'drafts=change&designer=demo', { h: 800 });
    await openLive(page);
    await page.locator('[data-draft-status]').hover();
    await round(page, relabel);
    await drawnIs(page, 4);
    await round(page, () => ({ format: 'starorg-codex-layout', version: 7, kind: 'mfd', name: 'x' }));
    await page.locator('[data-draft-news]').getByText('Version 5 cannot be read').waitFor();
    await page.getByRole('tab', { name: 'Versions' }).click();
    await page.getByRole('button', { name: /^Version 3/ }).click();
    await drawnIs(page, 3);
    await wait(900);
    await page.getByRole('button', { name: 'Go back to version 3' }).click();
    await drawnIs(page, 6);
    check('out of a version that cannot be read the way back is open', (await current(page)).restored === 3);
    await page.context().close();

    // From the Versions tab, on a window with one tab beside the drawing.
    page = await openPage(s, 'drafts=change&designer=demo', { h: 800 });
    await openLive(page);
    await wait(900);
    const versions = page.getByRole('tab', { name: 'Versions' });
    const at = async (x, y) => { const b = await page.locator('[data-draft-layer]').boundingBox(); await page.mouse.click(b.x + b.width * x, b.y + b.height * y); await wait(200); };
    const inBox = async () => (await boxText(page).isVisible()) && (await focus(page)) === 'Your comment';
    await versions.click();
    await at(0.12, 0.2);
    check('from Versions, a click on a part opens the box where it is seen', await inBox());
    await page.keyboard.press('Escape');
    await versions.click();
    await page.getByRole('button', { name: 'Comment on the whole design' }).click();
    await wait(150);
    check('and so does a comment on the whole design', await inBox());
    check('the whole design gets no mark', (await page.locator('[data-draft-picked]').count()) === 0);
    // Typed words are never replaced.
    await page.keyboard.type('first one');
    await page.keyboard.press('Control+Enter');
    await page.locator('[data-comment]').waitFor();
    await at(0.12, 0.2);
    await page.keyboard.type('A long text I typed');
    await page.getByRole('button', { name: 'Edit comment 1' }).click();
    await wait(150);
    check('Edit does not replace a text that is not sent', (await boxText(page).inputValue()) === 'A long text I typed' && /Send or cancel this comment first/.test(await text(page)) && (await inBox()));
    await page.keyboard.type('!');
    check('the reason goes when the player types on', !/Send or cancel this comment first/.test(await text(page)));
    await page.getByRole('button', { name: 'Cancel', exact: true }).click();
    await page.getByRole('button', { name: 'Edit comment 1' }).click();
    await wait(150);
    await page.keyboard.type(' changed a lot');
    await at(0.6, 0.2);
    check('a click in the drawing does not end an edit', (await boxText(page).inputValue()) === 'first one changed a lot' && /Save or cancel this comment first/.test(await text(page)) && (await inBox()));
    await page.keyboard.press('Control+Enter');
    await wait(200);
    check('and it is saved as the edit it was', (await comments(page)).length === 1 && (await comments(page))[0].text === 'first one changed a lot');
    // Sent: an outline and no tint, and gone with the next version.
    await at(0.12, 0.2);
    const tint = () => page.locator('[data-draft-picked]').evaluate((e) => getComputedStyle(e).backgroundColor);
    const while_ = await tint();
    await page.keyboard.type('Here');
    await page.keyboard.press('Control+Enter');
    await wait(250);
    check('a sent comment is outlined and not tinted', (await tint()) === 'rgba(0, 0, 0, 0)' && while_ !== 'rgba(0, 0, 0, 0)', `${while_} / ${await tint()}`);
    await page.locator('[data-draft-status]').hover();
    await round(page, relabel);
    await drawnIs(page, 4);
    check('the outline goes with the next version', (await page.locator('[data-draft-picked]').count()) === 0);
    // A box left open is open again, where it is seen.
    await wait(900);
    await page.getByRole('button', { name: 'Comment on the whole design' }).click();
    await page.keyboard.type('half');
    await page.locator('[data-draft-workspace]').getByRole('button', { name: 'Cockpits', exact: true }).click();
    await page.getByRole('button', { name: 'Open live view' }).click();
    await wait(400);
    check('an unsent comment is there again, in sight', (await boxText(page).isVisible()) && (await boxText(page).inputValue()) === 'half');
    await page.getByRole('button', { name: 'Cancel', exact: true }).click();
    // Compare, one at a time: no tools for the one that is not on the screen.
    await page.getByRole('button', { name: 'Compare' }).click();
    await page.getByRole('button', { name: 'Show version 3' }).click();
    check('while the other version shows, comments wait for this one', /Show version 4 to comment/.test(await text(page)) && (await page.getByRole('button', { name: /Draw an area|Comment on the whole/ }).count()) === 0);
    await page.getByRole('button', { name: 'Show version 4' }).click();
    check('and then they are there', (await page.getByRole('button', { name: 'Draw an area' }).count()) === 1);
    check('no error in the page (box)', page.problems.length === 0, page.problems.join(' | ').slice(0, 300));
    await page.context().close();

    // By touch the browser's own mouse events follow the tap.
    for (const [w, h] of [[1280, 800], [3440, 1440], [480, 800]]) {
      page = await openPage(s, 'drafts=change&designer=demo', { w, h, touch: true });
      await openLive(page);
      await wait(900);
      const b = await page.locator('[data-draft-layer]').boundingBox();
      await page.touchscreen.tap(b.x + b.width * 0.12, b.y + b.height * 0.2);
      await wait(300);
      check(`a tap opens the box with the focus in the text (${w})`, (await boxText(page).isVisible()) && (await focus(page)) === 'Your comment', await focus(page));
      await page.context().close();
    }

    // A part that went, with one like it still there; and another one in its place.
    page = await openPage(s, 'drafts=change&designer=demo', { h: 900 });
    await openLive(page);
    await wait(900);
    await at(0.5, 0.93);
    await page.getByRole('button', { name: 'Whole panel' }).click();
    await boxText(page).fill('Remove this second one.');
    await page.keyboard.press('Control+Enter');
    await page.locator('[data-draft-mark]').waitFor();
    const two = (await comments(page))[0].on;
    await mock(page, (m) => {
      const d = m.handlers.design_drafts_get().drafts[0];
      const [l] = d.document.layouts;
      const [own] = d.document.panels;
      const e = own.elements[0];
      m.handlers.design_draft_comment_put({ req: { id: d.id, round: d.round, on: { what: 'part', shape: l.hints.shape, page: { at: 0, name: l.pages[0].name }, panel: { ref: 'u0', name: own.name, box: [0, 0, 500, 500] }, part: { kind: e.kind, name: `Readout: ${e.label}`, at: e.at, reads: e.signal } }, text: 'Bigger' } });
    });
    await page.locator('[data-draft-mark]').nth(1).waitFor();
    await page.locator('[data-draft-status]').hover();
    await round(page, new Function('d', `const [l] = d.layouts, p = l.pages[0], f = p.forms[l.hints.shape]; const same = p.panels.filter((x) => x.panel === ${JSON.stringify(two.panel.ref).replace(/[<>/\u2028\u2029]/g, (c) => '\\u' + c.charCodeAt(0).toString(16).padStart(4, '0'))}).map((x) => x.id); const id = same.sort((a, b) => f.find((x) => x.p === b).y - f.find((x) => x.p === a).y)[0]; p.panels = p.panels.filter((x) => x.id !== id); for (const k in p.forms) p.forms[k] = p.forms[k].filter((x) => x.p !== id); const e = d.panels[0].elements[0]; e.signal = 'ship.fuel.hydrogen'; e.label = 'Hydrogen'; delete e.format;`));
    await drawnIs(page, 4);
    await wait(400);
    const list = await page.locator('[data-comment]').allInnerTexts();
    check('a panel that went is said to be gone, though one like it is there', two.panel.name === 'Shields' && /This panel is not in version 4\./.test(list[0]), list[0].replace(/\n/g, ' | '));
    check('another reading in the same place is only perhaps the part', /Perhaps this one: it has changed since version 3\./.test(list[1]), list[1].replace(/\n/g, ' | '));
    check('neither has a mark on the drawing', (await page.locator('[data-draft-mark]').count()) === 0);
    await page.context().close();

    // The drawing stays where it is when a wait begins and ends.
    for (const [w, h, touch] of [[1280, 800, false], [480, 600, false], [480, 600, true], [3440, 1440, false], [960, 700, false]]) {
      page = await openPage(s, 'drafts=change&designer=demo', { w, h, touch });
      await openLive(page);
      const top = () => page.locator('[data-draft-layer]').boundingBox().then((b) => Math.round(b.y));
      const side = (f) => mock(page, f);
      const tops = [await top()];
      const step = async (f, ms = 250) => { await side(f); await wait(ms); tops.push(await top()); };
      await step((m) => m.live.wait(m.handlers.design_drafts_get().drafts[0].id, true));
      check(`the wait is said (${w}${touch ? ', touch' : ''})`, (await page.locator('[data-draft-waiting]').getAttribute('data-draft-waiting')) === 'yes');
      await step((m) => { const { id } = m.handlers.design_drafts_get().drafts[0]; for (const text of ['x', 'y', 'z']) m.handlers.design_draft_comment_put({ req: { id, round: 3, on: { what: 'all' }, text } }); });
      await step((m) => m.live.wait(m.handlers.design_drafts_get().drafts[0].id, false));
      check(`and still a moment after it (${w}${touch ? ', touch' : ''})`, (await page.locator('[data-draft-waiting]').getAttribute('data-draft-waiting')) === 'yes');
      await wait(5200);
      tops.push(await top());
      check(`then not any more (${w}${touch ? ', touch' : ''})`, (await page.locator('[data-draft-waiting]').getAttribute('data-draft-waiting')) === 'no');
      check(`waits and comments never move the drawing (${w}${touch ? ', touch' : ''})`, new Set(tops).size === 1, tops.join(' '));
      check(`no word of a restart for a fresh comment (${w}${touch ? ', touch' : ''})`, (await page.locator('[data-draft-restart]').count()) === 0);
      if (w === 480) {
        const seen = await page.evaluate(() => {
          const d = document.querySelector('[data-draft-layer]').getBoundingClientRect();
          const bar = document.querySelector('[data-draft-bar]');
          const rows = new Set([...bar.querySelectorAll('button')].map((b) => Math.round(b.getBoundingClientRect().top)));
          return { top: Math.round(d.top), bottom: Math.round(d.bottom), bar: Math.round(bar.getBoundingClientRect().top), rows: rows.size };
        });
        check(`the whole drawing is in sight when the live view opens, over one row of actions (480${touch ? ', touch' : ''})`, seen.bottom <= seen.bar && seen.rows === 1, JSON.stringify(seen));
        // Nothing that gets the focus lies under the bar.
        await page.locator('[data-draft-workspace] h2').focus();
        const under = [];
        for (let i = 0; i < 40; i++) {
          await page.keyboard.press('Tab');
          const r = await page.evaluate(() => {
            const e = document.activeElement;
            const bar = document.querySelector('[data-draft-bar]');
            if (bar.contains(e)) return 'bar';
            return e.getBoundingClientRect().bottom > bar.getBoundingClientRect().top + 1 ? (e.getAttribute('aria-label') ?? e.textContent.trim()).slice(0, 40) : null;
          });
          if (r === 'bar') break;
          if (r) under.push(r);
        }
        check(`the focus never lies under the action bar (480${touch ? ', touch' : ''})`, under.length === 0, under.join(', '));
      }
      await page.context().close();
    }

    // ---- On a display ----------------------------------------------------------------------------
    page = await openPage(s, 'window=display&slot=1&drafts=change&designer=demo');
    await page.locator('.dz-view').waitFor({ timeout: 90_000 });
    await wait(600);
    const store = () => page.evaluate(() => JSON.stringify(Object.entries(localStorage).sort()));
    const was = await store();
    await mock(page, (m) => m.handlers.design_draft_show({ req: { id: m.handlers.design_drafts_get().drafts[0].id, slot: 1, live: false } }));
    await page.locator('[data-draft-on-display="3"]').waitFor();
    check('the display says that it is a draft', /DRAFT, version 3\. Keys do nothing\./.test(await page.locator('[data-draft-on-display]').innerText()));
    check('its keys and the cockpit under it are inert', await page.evaluate(() => [...document.querySelectorAll('.cp button')].every((b) => b.closest('[inert]'))));
    await round(page, relabel);
    await page.locator('[data-draft-on-display="4"]').waitFor();
    check('it follows the rounds', true);
    await round(page, () => ({ format: 'starorg-codex-layout', version: 7, kind: 'mfd', name: 'x' }));
    await page.getByText('Version 5 cannot be read').waitFor();
    check('it keeps the last good one', (await page.locator('[data-draft-on-display="4"]').count()) === 1);
    await page.getByRole('button', { name: 'Stop', exact: true }).click();
    await page.locator('[data-draft-on-display]').waitFor({ state: 'detached' });
    check('Stop brings the cockpit back', await page.locator('.dz-view').isVisible());
    check('nothing the display remembers was written', (await store()) === was);
    check('no error in the page (display)', page.problems.length === 0, page.problems.join(' | ').slice(0, 300));
    await page.context().close();
    page = await openPage(s, 'window=display&slot=1&drafts=change&designer=demo&drafton=1');
    await page.locator('[data-draft-on-display="3"]').waitFor({ timeout: 90_000 });
    check('a display opened for a draft is not noted as used and has no cockpit under it', (await page.evaluate(() => localStorage.getItem('starorg.telemetry.display.shown'))) === null && (await page.locator('.dz-view').count()) === 0);
    await page.context().close();
    // The app takes long to say what goes on this display: its cockpit shows, and is not used or started.
    for (const drafton of ['&drafton=1', '']) {
      const slow = await (await s.browser.newContext({ viewport: { width: 1280, height: 720 } })).newPage();
      const stored = () => slow.evaluate(() => localStorage.getItem('starorg.telemetry.display.shown'));
      const starts = () => slow.evaluate(() => globalThis.__mockCounts?.telemetry_start ?? 0);
      await slow.goto(`${s.base}?backend=mock&state=ready&delay=0&telemetry=on&window=display&slot=1&drafts=change&designer=demo&slow=design_draft_on_display:2500${drafton}`, { timeout: 90_000 });
      await slow.locator('.dz-view').waitFor({ timeout: 90_000 });
      check(`a slow first answer: the own cockpit shows, not used and nothing started${drafton ? '' : ' (no draft)'}`, (await stored()) === null && (await starts()) === 0, `${await stored()} ${await starts()}`);
      if (drafton) {
        await slow.locator('[data-draft-on-display="3"]').waitFor();
        await wait(300);
        check('then the draft, still with nothing noted, started or under it', (await stored()) === null && (await starts()) === 0 && (await slow.locator('.dz-view').count()) === 0);
      } else {
        await slow.waitForFunction(() => localStorage.getItem('starorg.telemetry.display.shown') !== null);
        await wait(300);
        check('told that nothing goes on it, the display is used and starts as always', (await starts()) === 1, String(await starts()));
      }
      await slow.context().close();
    }
  } catch (e) {
    check('the script ran to its end', false, e.stack);
  } finally {
    await s.stop();
  }
  console.log(results.join('\n'));
  const bad = results.filter((r) => r.startsWith('FAIL')).length;
  console.log(`${results.length - bad} of ${results.length} passed`);
  process.exit(bad ? 1 : 0);
})();
