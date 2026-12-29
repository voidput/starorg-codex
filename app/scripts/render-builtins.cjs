#!/usr/bin/env node
/**
 * Draws the built-in panels and screen designs with synthetic values into contact sheets (PNG),
 * and measures them: cut or overlapping words, type under 11 px, touch buttons under 44 px.
 *
 *   node scripts/render-builtins.cjs --out <folder> [--panels foot,builtin-speed|all]
 *        [--designs on-foot|all] [--looks hud,maker-drake|all] [--frames strip,wide,desk,tall,column,phone,phone-up,tablet-up]
 *        [--samples auto,none,na,low,high] [--input touch|pointer|view] [--backdrops dark,light] [--cells full|every|lean|default] [--at sizes.json] [--overview] [--sizes] [--strict]
 *
 * With neither --panels nor --designs: all of both. --overview adds a sheet per screen with every design. --sizes writes the px of every word drawn (sizes.txt).
 * --cells: the sizes of a panel alone (render/plan.ts CELLS): `full` (default) its usual and its smallest on every screen but an upright
 * phone, `every` there too, `lean` the older half of `full`, `default` its usual size only (for the states: `--samples na,noship,old --cells default`). `auto` is the activity a panel or page is for;
 * the default is `auto,none,low`.
 * --at: a JSON file of panel id to sizes, `{"builtin-speed": [[18, 3]]}`: those panels only, at those sizes, on the screens chosen (for sizes found elsewhere).
 * --backdrops: what lies behind the tiles (a bright one shows what a see-through look has to read over). Findings are printed and written to findings.txt; --strict exits
 * 1 when there is one. It serves the app's sources with the project's own Vite on a free port and
 * drives a local Chromium over its DevTools port: no new dependency. CHROME_BIN names the browser
 * when it is not chromium or google-chrome-stable.
 */
const { spawn } = require('node:child_process');
const { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } = require('node:fs');
const { tmpdir } = require('node:os');
const { join, resolve } = require('node:path');

const app = resolve(__dirname, '..');

/** The job a command line asks for. */
function jobOf(argv) {
  const args = { samples: 'auto,none,low' };
  for (let i = 0; i < argv.length; i++) {
    const m = /^--([a-z]+)$/.exec(argv[i]);
    if (!m) fail(`not an option: ${argv[i]}`);
    args[m[1]] = m[1] === 'strict' || m[1] === 'overview' || m[1] === 'sizes' ? true : argv[++i];
  }
  if (!args.out) fail('--out <folder> is needed');
  const list = (v) => (v ? String(v).split(',').map((x) => x.trim()).filter(Boolean) : []);
  const all = !args.panels && !args.designs;
  const job = { panels: all ? ['all'] : list(args.panels), designs: all ? ['all'] : list(args.designs), looks: list(args.looks), frames: list(args.frames), samples: list(args.samples), backdrops: list(args.backdrops), input: args.input ?? null, overview: args.overview === true, cells: args.cells ?? 'full' };
  if (!['full', 'every', 'lean', 'default'].includes(job.cells)) fail(`--cells is full, every, lean or default, not ${job.cells}`);
  if (args.at) {
    job.at = JSON.parse(readFileSync(resolve(args.at), 'utf8'));
    if (!args.panels) job.panels = ['all'];
    if (!args.designs) job.designs = [];
  }
  return { args, job };
}

function fail(m) {
  console.error(m);
  process.exit(2);
}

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
        if (m) ok({ proc: p, ws: m[1] });
      });
    };
    next(0);
  });
}

/** A DevTools connection to one page: `send(method, params)`. */
async function connect(browserWs, url) {
  const port = new URL(browserWs).port;
  const t = await (await fetch(`http://127.0.0.1:${port}/json/new?${encodeURIComponent(url)}`, { method: 'PUT' })).json();
  const ws = new WebSocket(t.webSocketDebuggerUrl);
  await new Promise((ok, no) => ((ws.onopen = ok), (ws.onerror = no)));
  let id = 0;
  const wait = new Map();
  const errors = [];
  ws.onmessage = (e) => {
    const m = JSON.parse(e.data);
    if (m.method === 'Runtime.exceptionThrown') errors.push(m.params.exceptionDetails.exception?.description ?? m.params.exceptionDetails.text);
    const w = wait.get(m.id);
    if (!w) return;
    wait.delete(m.id);
    if (m.error) w.no(new Error(m.error.message));
    else w.ok(m.result);
  };
  const send = (method, params = {}) => new Promise((ok, no) => (wait.set(++id, { ok, no }), ws.send(JSON.stringify({ id, method, params }))));
  const run = async (expression) => {
    const r = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
    if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
    return r.result.value;
  };
  await send('Runtime.enable');
  return { send, run, errors, close: () => ws.close() };
}

/**
 * A running renderer: the app's own Vite on a free port and a headless Chromium on the sheet page.
 * `sheets(job)` plans, `draw(sheet, png?)` draws one and measures it (a screenshot only when a file
 * is given), `close()` stops both. For scripts that draw many sizes (gen-phone-fit.cjs).
 */
async function openRenderer() {
  const profile = mkdtempSync(join(tmpdir(), 'render-builtins-'));
  let server, chrome;
  const close = async () => {
    if (chrome) {
      const gone = new Promise((r) => chrome.proc.once('exit', r));
      chrome.proc.kill();
      await gone;
    }
    await server?.close();
    rmSync(profile, { recursive: true, force: true, maxRetries: 5 });
  };
  try {
    const { createServer } = await import('vite');
    server = await createServer({ root: app, configFile: join(app, 'vite.config.ts'), cacheDir: join(profile, 'vite'), logLevel: 'error', server: { port: 0, strictPort: false, host: '127.0.0.1', hmr: false, watch: null } });
    await server.listen();
    const port = server.httpServer.address().port;
    chrome = await launch(join(profile, 'chrome'));
    const page = await connect(chrome.ws, `http://127.0.0.1:${port}/scripts/render/index.html`);
    for (let i = 0; !(await page.run('window.ready === true')); i++) {
      if (i > 600) throw new Error(`the page did not start: ${page.errors.join('; ')}`);
      await new Promise((r) => setTimeout(r, 100));
    }
    return {
      errors: page.errors,
      run: page.run,
      sheets: (job) => page.run(`window.planSheets(${JSON.stringify(job)})`),
      async draw(s, png) {
        await page.send('Emulation.setDeviceMetricsOverride', { width: s.width, height: 1200, deviceScaleFactor: 1, mobile: false });
        const r = await page.run(`window.drawSheet(${JSON.stringify(s)})`);
        if (png) {
          // The compositor draws the viewport only: make it the sheet's size.
          await page.send('Emulation.setDeviceMetricsOverride', { width: s.width, height: r.h, deviceScaleFactor: 1, mobile: false });
          const shot = await page.send('Page.captureScreenshot', { format: 'png', captureBeyondViewport: true, clip: { x: 0, y: 0, width: r.w, height: r.h, scale: 1 } });
          writeFileSync(png, Buffer.from(shot.data, 'base64'));
        }
        return r;
      },
      close: async () => {
        page.close();
        await close();
      },
    };
  } catch (e) {
    await close();
    throw e;
  }
}

async function cli() {
  const { args, job } = jobOf(process.argv.slice(2));
  const out = resolve(args.out);
  mkdirSync(out, { recursive: true });
  let r;
  let code = 0;
  try {
    r = await openRenderer();
    const sheets = await r.sheets(job);
    if (!sheets.length) throw new Error('nothing to draw');
    const lines = [];
    const small = [];
    for (const s of sheets) {
      const file = join(out, `${s.name}.png`);
      const d = await r.draw(s, file);
      console.log(`${file}  ${d.w}x${d.h}  ${d.findings.length} findings`);
      if (args.sizes) for (const f of d.sizes) small.push(`${s.name} | ${f.tile} | ${f.panel} | ${f.cls} | ${f.text} | ${f.px} | ${f.k}`);
      for (const f of d.findings) lines.push(`${s.name} | ${f.tile} | ${f.panel} | ${f.what} | ${f.text} | ${f.detail}`);
    }
    if (args.sizes) writeFileSync(join(out, 'sizes.txt'), small.join('\n'));
    for (const e of r.errors) lines.push(`page error | ${e}`);
    writeFileSync(join(out, 'findings.txt'), lines.join('\n') + (lines.length ? '\n' : ''));
    console.log(lines.length ? lines.join('\n') : 'No findings.');
    if (args.strict && lines.length) code = 1;
  } catch (e) {
    console.error(e.message ?? e);
    code = 2;
  } finally {
    await r?.close();
  }
  process.exit(code);
}

if (require.main === module) cli();
module.exports = { openRenderer };
