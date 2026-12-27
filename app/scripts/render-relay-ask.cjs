// Headless renders of the relay's reconnect question and game-closed clock on the Live telemetry
// page (docs/plans/specs/telemetry-relay.md "Relaunch and a closed game"): the question after a
// relaunch (checking, the relay answers, unreachable; with room ids: open, another room of the
// name, closed, an older relay, refused as another room), Reconnect, Not now, the room gone, the
// toast on another page, the countdown, Stay connected, left the room, and the two settings.
// Mock backend (?state=ready&screen=telemetry&telemetry=on&relay=<demo>), dark and light,
// SIZES=WxH,... (default 1280x800). Never opens a window; nothing connects to any relay.
// Output: $RENDER_DIR/relay-ask (default ../../.tmp/renders/relay-ask).
const { chromium } = require(process.env.PLAYWRIGHT_CORE || 'playwright-core');
const OUT = (process.env.RENDER_DIR || require('path').resolve(__dirname, '../../.tmp/renders')) + '/relay-ask';
const BASE = (process.env.BASE_URL || 'http://127.0.0.1:4317/') + '';
// A name filter: plain text, part of a state's name.
const only = process.argv[2] || null;
require('fs').mkdirSync(OUT, { recursive: true });

const ask = (p) => p.locator('[data-relay-ask]').first();
const leave = (p) => p.locator('[data-relay-leave]').first();
const live = '&screen=telemetry&telemetry=on&plugins=on';

const shots = [
  ['relay-ask-checking', async (p) => ask(p).getByText(/Checking whether/).waitFor(), `${live}&relay=ask_checking`],
  ['relay-ask-after-relaunch', async (p) => ask(p).getByRole('button', { name: 'Reconnect' }).waitFor(), `${live}&relay=ask`],
  ['relay-ask-reconnect', async (p) => {
    await ask(p).getByRole('button', { name: 'Reconnect' }).click();
    await p.getByText('Reconnecting', { exact: true }).waitFor();
    if (await p.locator('[data-relay-ask]').count()) throw new Error('the question stayed after Reconnect');
  }, `${live}&relay=ask`],
  ['relay-ask-not-now', async (p) => {
    await ask(p).getByRole('button', { name: 'Not now' }).click();
    await p.locator('[data-relay-ask]').waitFor({ state: 'detached' });
  }, `${live}&relay=ask`],
  ['relay-ask-unreachable', async (p) => ask(p).getByRole('button', { name: 'Try again' }).waitFor(), `${live}&relay=ask_unreachable`],
  ['relay-ask-try-again', async (p) => {
    await ask(p).getByRole('button', { name: 'Try again' }).click();
    await ask(p).getByRole('button', { name: 'Reconnect' }).waitFor();
  }, `${live}&relay=ask_unreachable`],
  ['relay-ask-room-gone', async (p) => ask(p).getByRole('button', { name: 'Dismiss' }).waitFor(), `${live}&relay=ask_closed`],
  ['relay-ask-game-back', async (p) => ask(p).getByText(/The game is running again/).waitFor(), `${live}&relay=ask_game_back`],
  ['relay-ask-toast-elsewhere', async (p) => p.getByText(/reconnect\?/).first().waitFor(), '&screen=home&telemetry=on&plugins=on&relay=ask'],
  // A relay with room ids (unreleased relay side): what GET /rooms found.
  ['relay-room-open', async (p) => ask(p).getByText(/is open, 3 online\. Reconnect\?/).waitFor(), `${live}&relay=room_open`],
  ['relay-room-other', async (p) => ask(p).getByRole('button', { name: 'Join the new room' }).waitFor(), `${live}&relay=room_other`],
  ['relay-room-closed', async (p) => ask(p).getByText(/is closed, or you are no longer in it/).waitFor(), `${live}&relay=room_gone`],
  ['relay-room-old', async (p) => ask(p).getByText(/Whether the room is still open shows only once you join/).waitFor(), `${live}&relay=room_old`],
  ['relay-room-refused', async (p) => ask(p).getByText(/did not let you back in/).waitFor(), `${live}&relay=room_refused`],
  ['relay-leave-countdown', async (p) => leave(p).getByText('Game closed. Leaving the room in 7 min.').waitFor(), `${live}&relay=counting`],
  ['relay-leave-stay-connected', async (p) => {
    await leave(p).getByRole('button', { name: 'Stay connected' }).click();
    await leave(p).getByText(/You stay in the room/).waitFor();
  }, `${live}&relay=counting`],
  ['relay-leave-left', async (p) => leave(p).getByText('Left the room: the game was closed for 10 minutes.').waitFor(), `${live}&relay=left`],
  ['relay-settings-when', async (p) => {
    await p.getByRole('button', { name: /Relay settings/ }).click();
    const h = p.getByRole('heading', { name: 'Starting and leaving' });
    await h.waitFor();
    await h.scrollIntoViewIfNeeded();
    await p.getByLabel('When the app starts').waitFor();
    await p.getByLabel('Leave the room when the game has been closed for').waitFor();
  }, `${live}&relay=left`],
];

(async () => {
  const browser = await chromium.launch({ headless: true });
  const errors = [];
  const overflow = [];
  const sizes = (process.env.SIZES || '1280x800').split(',').map((s) => s.split('x').map(Number));
  for (const [w, h] of sizes) {
    for (const theme of ['dark', 'light']) {
      const ctx = await browser.newContext({ viewport: { width: w, height: h }, colorScheme: theme, reducedMotion: 'reduce' });
      for (const [name, prep, extra] of shots) {
        if (only && !name.includes(only)) continue;
        const page = await ctx.newPage();
        page.setDefaultTimeout(8000);
        const tag = `${name}-${theme}-${w}x${h}`;
        page.on('pageerror', (e) => errors.push(`${tag}: ${e.message}`));
        page.on('console', (m) => m.type() === 'error' && errors.push(`${tag} console: ${m.text()}`));
        await page.goto(`${BASE}?state=ready&theme=${theme}&delay=0${extra}`);
        await page.waitForSelector('#page-title');
        try {
          await prep(page);
        } catch (e) {
          errors.push(`${tag}: prep failed: ${e.message.split('\n')[0]}`);
        }
        await page.waitForTimeout(350);
        const o = await page.evaluate(() => {
          const m = document.getElementById('main');
          return { doc: document.documentElement.scrollWidth - innerWidth, main: m ? m.scrollWidth - m.clientWidth : 0 };
        });
        if (o.doc > 0 || o.main > 0) overflow.push(`${tag}: doc+${o.doc} main+${o.main}`);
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
