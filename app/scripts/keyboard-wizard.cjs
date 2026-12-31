// Keyboard-only passes through setup (headless, mock backend): Tab, Shift+Tab, Space, Enter and the
// arrows only. Live telemetry alone, game text alone, a step that cannot be left yet, leaving and
// coming back, and setup opened from a page. Exit 1 when a check fails. Never opens a window.
const { chromium } = require(process.env.PLAYWRIGHT_CORE || 'playwright-core');
const BASE = process.env.BASE_URL || 'http://127.0.0.1:4317/';
const results = [];
const check = (name, ok, info = '') => results.push(`${ok ? 'PASS' : 'FAIL'} ${name}${info ? ` (${info})` : ''}`);

(async () => {
  process.on('exit', () => console.log(results.join('\n')));
  const browser = await chromium.launch({ headless: true });
  const errors = [];
  /** A PC of its own: nothing kept from the pass before. */
  const fresh = async (q) => {
    const ctx = await browser.newContext({ viewport: { width: 1200, height: 780 }, reducedMotion: 'reduce' });
    const p = await ctx.newPage();
    p.setDefaultTimeout(10000);
    p.on('pageerror', (e) => errors.push(e.message));
    await p.goto(`${BASE}?delay=0&plugins=off${q}`);
    return p;
  };
  const tools = (p) => {
    const at = () => p.evaluate(() => ({ id: document.activeElement?.id ?? '', text: document.activeElement?.textContent?.trim() ?? '' }));
    /** Tab (or Shift+Tab) until `is` holds for what has the focus. */
    const tabTo = async (what, is, key = 'Tab') => {
      for (let i = 0; i < 80; i++) {
        await p.keyboard.press(key);
        if (is(await at())) return;
      }
      throw new Error(`could not reach ${what} with ${key}`);
    };
    const press = async (name, key = 'Enter') => {
      await tabTo(name, (a) => a.text.startsWith(name));
      await p.keyboard.press(key);
    };
    const heading = () => p.evaluate(() => document.getElementById('wizard-step-title')?.textContent?.trim() ?? '');
    const checked = (id) => p.locator(`#${id}`).getAttribute('aria-checked');
    const seen = [];
    /** Next, from wherever the focus is; the new step's heading has it then. */
    const next = async () => {
      const was = await heading();
      await press('Next');
      for (let i = 0; i < 40 && (await heading()) === was; i++) await p.waitForTimeout(50);
      const now = await heading();
      seen.push(now);
      check(`the focus is on the heading of "${now}"`, now !== was && (await at()).id === 'wizard-step-title', (await at()).id);
      return now;
    };
    return { at, tabTo, press, heading, checked, next, seen };
  };

  // 1. Live telemetry with a second screen, by ticking the child.
  {
    const p = await fresh('');
    const t = tools(p);
    await p.waitForSelector('#want-screens');
    for (let i = 0; i < 40 && (await t.at()).id !== 'wizard-step-title'; i++) await p.waitForTimeout(50);
    check('setup opens with the focus on its heading', (await t.at()).id === 'wizard-step-title');
    await t.press('Next');
    const why = p.locator('#wizard-block');
    await why.waitFor();
    check('a blocked Next says why and keeps the focus', (await why.getAttribute('role')) === 'alert' && (await t.at()).text.startsWith('Next'), await why.textContent());
    await t.tabTo('the first tick, backwards', (a) => a.id === 'want-strings', 'Shift+Tab');
    await t.tabTo('Extra screens and MFDs', (a) => a.id === 'want-screens');
    await p.keyboard.press('Space');
    check('ticking a child ticks Live telemetry', (await t.checked('want-screens')) === 'true' && (await t.checked('want-telemetry')) === 'true');
    const note = p.locator('#want-note');
    check('and says so to a screen reader', (await note.getAttribute('aria-live')) === 'polite' && /Live telemetry is ticked too/.test((await note.textContent()) ?? ''), await note.textContent());
    check('game text stays unticked', (await t.checked('want-strings')) !== 'true');
    t.seen.push(await t.heading());
    for (let i = 0; i < 12 && (await t.heading()) !== 'Review'; i++) {
      const now = await t.next();
      if (now === 'Live telemetry') {
        // The two choices are radios: the arrows move between them.
        for (let k = 0; k < 20 && !(await p.evaluate(() => document.activeElement?.getAttribute('name') === 'tele-mode')); k++) await p.keyboard.press('Tab');
        const value = () => p.evaluate(() => document.querySelector('input[name=tele-mode]:checked')?.value);
        const from = await value();
        await p.keyboard.press('ArrowDown');
        const to = await value();
        await p.keyboard.press('ArrowUp');
        check('the arrows change a choice and back', !!from && from !== to && (await value()) === from, `${from}, ${to}, ${await value()}`);
      }
    }
    await p.waitForTimeout(300);
    await t.press('Set up');
    await p.getByRole('button', { name: 'Open StarOrg Codex' }).waitFor({ timeout: 15000 });
    t.seen.push(await t.heading());
    check('Live telemetry alone shows no game text step', !t.seen.some((s) => s === 'Choose channels' || s === 'Pick enhancements') && t.seen.includes('Screens and MFDs') && t.seen.at(-1) === 'Result', t.seen.join(', '));
    await t.press('Open StarOrg Codex');
    await p.waitForSelector('#wizard-title', { state: 'detached' });
    check('closed: the page has the keyboard', (await t.at()).id === 'main', (await t.at()).id);
    await p.context().close();
  }

  // 2. Game text alone, with the tick Review asks for when another tool's file is there.
  {
    const p = await fresh('&foreign=LIVE');
    const t = tools(p);
    await p.waitForSelector('#want-strings');
    await t.tabTo('Better game text', (a) => a.id === 'want-strings');
    await p.keyboard.press('Space');
    check('Better game text is ticked', (await t.checked('want-strings')) === 'true');
    for (let i = 0; i < 12 && (await t.heading()) !== 'Review'; i++) await t.next();
    check('game text alone shows no Live telemetry step', !t.seen.some((s) => ['Live telemetry', 'Your cockpit', 'Screens and MFDs', 'Overlays and phone'].includes(s)) && t.seen.includes('Choose channels') && t.seen.includes('Pick enhancements'), t.seen.join(', '));
    await p.getByText('strings changed').first().waitFor();
    const go = p.getByRole('button', { name: 'Set up and apply' });
    check('Set up and apply waits for the tick', await go.isDisabled(), await p.locator('#wizard-block').textContent());
    await t.tabTo('Back up and replace', (a) => a.id === 'replace-ack');
    await p.keyboard.press('Space');
    for (let i = 0; i < 40 && !(await go.isEnabled()); i++) await p.waitForTimeout(50);
    check('the tick lets it go on', await go.isEnabled());
    await t.press('Set up and apply');
    await p.getByRole('button', { name: 'Open StarOrg Codex' }).waitFor({ timeout: 15000 });
    await t.press('Open StarOrg Codex');
    await p.waitForSelector('#wizard-title', { state: 'detached' });

    // Again from Ctrl+K; Escape asks before choices are left.
    await p.keyboard.press('Control+k');
    await p.waitForSelector('#palette-list');
    await p.waitForTimeout(150);
    await p.keyboard.type('open setup');
    await p.keyboard.press('Enter');
    await p.waitForSelector('#want-screens');
    await t.tabTo('Extra screens and MFDs', (a) => a.id === 'want-screens');
    await p.keyboard.press('Space');
    await p.keyboard.press('Escape');
    await p.getByRole('heading', { name: 'Leave setup for now?' }).waitFor();
    await t.press('Leave setup');
    await p.waitForSelector('#wizard-title', { state: 'detached' });

    // From a page: the control that opened it has the focus again.
    await t.tabTo('Setup on Home', (a) => a.text === 'Setup');
    await p.keyboard.press('Enter');
    await p.waitForSelector('#want-screens');
    check('a half-done setup goes on where it was', (await t.checked('want-screens')) === 'true');
    await p.keyboard.press('Escape');
    await p.getByRole('heading', { name: 'Leave setup for now?' }).waitFor();
    await t.press('Leave setup');
    await p.waitForSelector('#wizard-title', { state: 'detached' });
    await p.waitForTimeout(200);
    check('closing gives the focus back to what opened it', (await t.at()).text === 'Setup', JSON.stringify(await t.at()).slice(0, 80));
    await p.context().close();
  }

  // 2b. Live telemetry is on already and nothing else is wanted: gone through once, setup does not
  // open by itself again, though no game text was ever set up.
  {
    const p = await fresh('&telemetry=on');
    const t = tools(p);
    await p.waitForSelector('#want-telemetry[aria-checked=true]');
    for (let i = 0; i < 12 && (await t.heading()) !== 'Review'; i++) {
      await t.next();
    }
    await t.press('Set up');
    await p.getByRole('button', { name: 'Open StarOrg Codex' }).press('Enter');
    await p.waitForSelector('#wizard-title', { state: 'detached' });
    await p.reload();
    await p.waitForSelector('#page-title');
    await p.waitForTimeout(500);
    check('gone through once, setup does not open by itself again', (await p.locator('#wizard-title').count()) === 0);
    await p.context().close();
  }

  // 3. The offer on Home, put away for good.
  {
    const p = await fresh('&state=ready&setupoffer=1');
    const t = tools(p);
    await p.waitForSelector('#setup-offer-title');
    await t.press('Not now');
    check('Not now puts the offer away and keeps the keyboard on the page', (await p.locator('#setup-offer-title').count()) === 0 && (await t.at()).id === 'main', (await t.at()).id);
    check('for good', (await p.evaluate(() => localStorage.getItem('starorg.setupOffer.2_3'))) === '1');
    await p.context().close();
  }

  check('no page errors', errors.length === 0, errors.join(' | '));
  await browser.close();
  if (results.some((r) => r.startsWith('FAIL'))) process.exitCode = 1;
})().catch((e) => {
  console.error(e);
  process.exit(1);
});
