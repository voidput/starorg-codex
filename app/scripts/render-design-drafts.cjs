#!/usr/bin/env node
/**
 * Photographs the assistant's drafts on the Cockpits page in the browser mock, and checks the
 * drawing of `design_picture` (lib/designer/picture.ts) in a real browser under the app's CSP.
 *
 *   node scripts/render-design-drafts.cjs --out <folder> [--only new-dark,picture-wide,picture-game-4k]
 *
 * Every state is a PNG in the folder; exits 1 when a step fails or the page throws. As
 * render-builtins.cjs: the project's own Vite on a free port and a local Chromium over its
 * DevTools port, no new dependency (CHROME_BIN names the browser).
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

async function open(port, url) {
  const t = await (await fetch(`http://127.0.0.1:${port}/json/new?about:blank`, { method: 'PUT' })).json();
  const ws = new WebSocket(t.webSocketDebuggerUrl);
  await new Promise((ok, no) => ((ws.onopen = ok), (ws.onerror = no)));
  let id = 0;
  const calls = new Map();
  const errors = [];
  ws.onmessage = (e) => {
    const m = JSON.parse(e.data);
    if (m.method === 'Runtime.exceptionThrown') errors.push(m.params.exceptionDetails.exception?.description ?? m.params.exceptionDetails.text);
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
  await send('Runtime.enable');
  await send('Log.enable');
  await send('Page.enable');
  await send('Page.navigate', { url });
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
const button = (text, scope = 'document') => `[...${scope}.querySelectorAll('button')].find((b) => b.textContent.trim().startsWith(${lit(text)}) && b.offsetParent)`;
const click = async (p, text, scope) => {
  await until(p, button(text, scope), `button ${text}`);
  await p.run(`${button(text, scope)}.click()`);
  await wait(400);
};
/** The words of what has the focus, once it has moved. */
const focused = async (p, want) => until(p, `document.activeElement && document.activeElement !== document.body && document.activeElement.textContent.includes(${lit(want)})`, `the focus on ${want}`);
const SECTION = `document.querySelector('[aria-labelledby="assistant-drafts"]')`;

/** name, query, size, what is done before the picture. */
const STATES = [
  ['new-dark', 'drafts=new'],
  ['new-light', 'drafts=new', { light: true }],
  ['change-dark', 'drafts=change&designer=demo'],
  ['change-light', 'drafts=change&designer=demo', { light: true }],
  ['change-narrow', 'drafts=change&designer=demo', { w: 420 }],
  ['danger-dark', 'drafts=danger'],
  [
    'danger-kept',
    'drafts=danger',
    {
      act: async (p) => {
        await until(p, `${SECTION}.textContent.includes('1 dangerous button in this draft: left out')`);
        await p.run(`${SECTION}.querySelector('input[type=checkbox]').click()`);
        await until(p, `${SECTION}.textContent.includes('1 dangerous button in this draft: kept')`);
        if (!(await p.run(`(() => { const b = ${SECTION}.querySelector('[aria-label="What it holds"]'); b.focus(); return document.activeElement === b; })()`))) throw new Error('what it holds cannot be scrolled with the keys');
      },
    },
  ],
  ['danger-narrow', 'drafts=danger', { w: 420, light: true }],
  ['panel', 'drafts=panel'],
  ['overlay', 'drafts=overlay'],
  [
    'overlay-saved',
    'drafts=overlay',
    {
      act: async (p) => {
        await click(p, 'Save as new');
        await until(p, `!${SECTION} && document.body.textContent.includes('Saved Friday stream')`);
      },
      whole: true,
    },
  ],
  ['unreadable', 'drafts=unreadable'],
  ['crowded', 'drafts=crowded'],
  [
    'newer-file',
    'drafts=change&designer=newer',
    {
      act: async (p) => {
        const text = await p.run(`${SECTION}.textContent`);
        if (!text.includes('made by a newer version of the app') || /no longer there|No room/.test(text)) throw new Error('says the wrong thing about a newer file');
        if (!(await p.run(`${button('Save as new', SECTION)}.disabled`))) throw new Error('can be saved over a newer file');
      },
    },
  ],
  [
    'focus',
    'drafts=many&designer=demo',
    {
      act: async (p) => {
        const press = async (text, i) => {
          const b = `${SECTION}.querySelectorAll('li.dz-box')[${i}]`;
          if (!(await p.run(`${b}.querySelector('[data-draft-head]').getAttribute('aria-expanded') === 'true'`))) await p.run(`${b}.querySelector('[data-draft-head]').click()`);
          await until(p, button(text, b), text);
          await p.run(`(() => { const x = ${button(text, b)}; x.focus(); x.click(); })()`);
        };
        await press('Save as new', 0);
        await focused(p, 'Change of Flight deck');
        await press('Replace', 0);
        // Saved since the assistant read it: asked first, in a dialog that holds the focus.
        await click(p, 'Replace it');
        await focused(p, 'New panel');
        await press('Discard', 0);
        await click(p, 'Discard it?', SECTION);
        await focused(p, 'Changed by your assistant');
        await p.run(`(() => { const x = ${button('Forget it')}; x.focus(); x.click(); })()`);
        await until(p, `document.activeElement?.id === 'page-title'`, 'the focus on the page heading');
        await click(p, 'Undo');
        await until(p, button('Bring it back'), 'the kept version after Undo');
      },
      whole: true,
    },
  ],
  [
    'twice',
    'drafts=twice&designer=demo',
    {
      act: async (p) => {
        await click(p, 'Replace Flight deck');
        await until(p, `${SECTION}.textContent.includes('Speed again')`);
        await until(p, `${SECTION}.textContent.includes("Your own version from before your assistant's first change stays kept")`);
      },
    },
  ],
  [
    'twice-back',
    'drafts=twice&designer=demo',
    {
      act: async (p) => {
        await click(p, 'Replace Flight deck');
        await until(p, `${SECTION}.textContent.includes('Speed again')`);
        await click(p, 'Bring it back');
        await until(p, `${SECTION}.textContent.includes('Replace drops the one of Flight deck')`);
      },
    },
  ],
  ['many', 'drafts=many&designer=demo', { w: 1000 }],
  [
    'newer-round',
    'drafts=round',
    {
      act: async (p) => {
        await until(p, `${SECTION}.textContent.includes('A newer version of this draft arrived')`);
        if (!(await p.run(`${button('Save as new')}.disabled`))) throw new Error('the old round can be saved');
        if (await p.run(`${SECTION}.textContent.includes('version 2')`)) throw new Error('the round changed by itself');
      },
    },
  ],
  [
    'saved',
    'drafts=new',
    {
      act: async (p) => {
        await click(p, 'Save as new');
        await until(p, `!${SECTION} && document.body.textContent.includes('Saved Mining run')`);
      },
      whole: true,
    },
  ],
  [
    'replaced',
    'drafts=change&designer=demo',
    {
      act: async (p) => {
        await click(p, 'Replace Flight deck');
        await until(p, `${SECTION}?.textContent.includes('from before your assistant changed it is kept')`);
      },
      whole: true,
    },
  ],
  [
    'brought-back',
    'drafts=change&designer=demo',
    {
      act: async (p) => {
        await click(p, 'Replace Flight deck');
        await click(p, 'Bring it back');
        await until(p, `document.body.textContent.includes('Brought back Flight deck')`);
      },
      whole: true,
    },
  ],
];

const pictures = [
  ['picture-wide', { shape: null, page: 1, width: 960 }],
  ['picture-page-2', { shape: null, page: 2, width: 1280 }],
  ['picture-column', { shape: 'column', page: 1, width: 960 }],
  ['picture-small', { shape: 'desk', page: 1, width: 320 }],
];

(async () => {
  mkdirSync(out, { recursive: true });
  const profile = mkdtempSync(join(tmpdir(), 'render-drafts-'));
  let server, chrome;
  let code = 0;
  try {
    const conf = JSON.parse(readFileSync(join(app, 'src-tauri/tauri.conf.json'), 'utf8')).app.security.csp;
    const csp = Object.entries(conf).map(([k, v]) => `${k} ${k === 'script-src' ? "'self' 'unsafe-inline'" : v}`).join('; ');
    const { createServer } = await import('vite');
    server = await createServer({ root: app, configFile: join(app, 'vite.config.ts'), cacheDir: join(profile, 'vite'), logLevel: 'error', server: { port: 0, strictPort: false, host: '127.0.0.1', hmr: false, watch: null, headers: { 'Content-Security-Policy': csp } } });
    await server.listen();
    const base = `http://127.0.0.1:${server.httpServer.address().port}/?state=ready&telemetry=on&screen=tele-screens&`;
    chrome = await launch(join(profile, 'chrome'));
    for (const [name, query, o = {}] of STATES) {
      if (only && !only.includes(name)) continue;
      const p = await open(chrome.port, 'about:blank');
      const w = o.w ?? 1280;
      try {
        await p.send('Emulation.setDeviceMetricsOverride', { width: w, height: 1000, deviceScaleFactor: 1, mobile: false });
        await p.send('Page.navigate', { url: base + query });
        await until(p, SECTION, 'the drafts');
        if (o.light) await p.run(`document.documentElement.dataset.theme = 'light'`);
        await p.run('document.fonts.ready.then(() => true)');
        await wait(700);
        if (o.act) await o.act(p);
        await wait(500);
        // The page scrolls inside `main`: as tall as it needs, once.
        const h = o.whole ? 1000 : Math.min(4000, Math.ceil(await p.run(`(() => { const s = ${SECTION}; const m = document.querySelector('main'); return s.getBoundingClientRect().bottom + m.scrollTop + 40; })()`)));
        await p.send('Emulation.setDeviceMetricsOverride', { width: w, height: Math.max(h, 500), deviceScaleFactor: 1, mobile: false });
        await wait(500);
        const wide = await p.run(`(() => { const s = ${SECTION}; return s ? s.scrollWidth - s.clientWidth : 0; })()`);
        if (wide > 1) throw new Error(`wider than its place by ${wide} px`);
        const shot = await p.send('Page.captureScreenshot', { format: 'png' });
        writeFileSync(join(out, `${name}.png`), Buffer.from(shot.data, 'base64'));
        if (p.errors.length) throw new Error(p.errors.join('; '));
        console.log(join(out, `${name}.png`));
      } catch (e) {
        console.error(`${name}: ${e.message}`);
        code = 1;
      }
      await p.close();
    }
    if (!only || only.includes('picture-overlay') || pictures.some(([n]) => only.includes(n))) {
      const p = await open(chrome.port, `${base}drafts=change&designer=demo`);
      await until(p, 'globalThis.__designDrafts');
      for (const [name, ask] of pictures) {
        if (only && !only.includes(name)) continue;
        const a = await p.run(`(async () => {
          const m = globalThis.__designDrafts;
          m.ask({ id: ${lit(name)}, ...${lit(ask)}, document: m.handlers.design_drafts_get().drafts[0].document });
          for (let i = 0; i < 120; i++) {
            const a = m.answers.find((x) => x.id === ${lit(name)});
            if (a) return a;
            await new Promise((r) => setTimeout(r, 100));
          }
          return { error: 'no answer in 12 s' };
        })()`);
        if (a.png) {
          writeFileSync(join(out, `${name}.png`), Buffer.from(a.png, 'base64'));
          console.log(join(out, `${name}.png`), a.png.length);
        } else {
          console.error(`${name}: ${a.error}`);
          code = 1;
        }
      }
      if (!only || only.includes('picture-overlay')) {
        const o = await open(chrome.port, `${base}drafts=overlay`);
        await until(o, 'globalThis.__designDrafts');
        const a = await o.run(`(async () => {
          const m = globalThis.__designDrafts;
          m.ask({ id: 'overlay', shape: null, page: 1, width: 1280, document: m.handlers.design_drafts_get().drafts[0].document });
          for (let i = 0; i < 120 && !m.answers.length; i++) await new Promise((r) => setTimeout(r, 100));
          return m.answers[0] ?? { error: 'no answer in 12 s' };
        })()`);
        if (a.png) {
          writeFileSync(join(out, 'picture-overlay.png'), Buffer.from(a.png, 'base64'));
          console.log(join(out, 'picture-overlay.png'), a.png.length);
        } else {
          console.error(`picture-overlay: ${a.error}`);
          code = 1;
        }
        await o.close();
      }
      // The guide's overlay over the game (gen-design-guide.ts), on a 4K, a 21:9 and a 32:9 monitor:
      // drawn whole and made smaller, the team parts with made-up teammates.
      const games = [
        ['picture-game-4k', 3840, 2160],
        ['picture-game-21-9', 5120, 2160],
        ['picture-game-32-9', 3840, 1080],
      ];
      if (!only || games.some(([n]) => only.includes(n))) {
        const guide = JSON.parse(readFileSync(resolve(app, '../crates/starorg-mcp/src/designs/guide.gen.json'), 'utf8'));
        const o = await open(chrome.port, `${base}drafts=overlay`);
        await until(o, 'globalThis.__designDrafts');
        for (const [name, w, h] of games) {
          if (only && !only.includes(name)) continue;
          const doc = structuredClone(guide.topics.overlays.game_example);
          Object.assign(doc.overlays[0], { w, h });
          const a = await o.run(`(async () => {
            const m = globalThis.__designDrafts;
            m.ask({ id: ${lit(name)}, shape: null, page: 1, width: 1280, document: ${lit(doc)} });
            for (let i = 0; i < 200; i++) {
              const a = m.answers.find((x) => x.id === ${lit(name)});
              if (a) return a;
              await new Promise((r) => setTimeout(r, 100));
            }
            return { error: 'no answer in 20 s' };
          })()`);
          if (a.png) {
            writeFileSync(join(out, `${name}.png`), Buffer.from(a.png, 'base64'));
            console.log(join(out, `${name}.png`), a.png.length);
          } else {
            console.error(`${name}: ${a.error}`);
            code = 1;
          }
        }
        await o.close();
      }
      if (!only) {
        // Times in a picture do not say where the player lives.
        const seen = [];
        for (const timezoneId of ['Asia/Tokyo', 'America/New_York']) {
          await p.send('Emulation.setTimezoneOverride', { timezoneId });
          seen.push(
            await p.run(`(async () => {
              const m = globalThis.__designDrafts;
              Date.now = () => 1798218000000;
              const id = 'zone-${timezoneId}';
              const signals = ['mission.tracked.ends_at', 'mission.cooldown.next_ready_at'];
              const elements = signals.map((signal, i) => ({ kind: 'readout', at: [0, i * 6, 12, 6], signal, format: 'clock' }));
              elements.push({ kind: 'clock', at: [0, 12, 12, 6] });
              m.ask({ id, shape: null, page: 1, width: 480, document: { format: 'starorg-codex-panel', version: 1, name: 'Times', size: { default: [6, 6], min: [4, 4], max: [12, 12] }, elements } });
              for (let i = 0; i < 120; i++) {
                const a = m.answers.find((x) => x.id === id);
                if (a) return { png: a.png, error: a.error, hour: new Date(0).getHours() };
                await new Promise((r) => setTimeout(r, 100));
              }
              return { error: 'no answer in 12 s' };
            })()`),
          );
        }
        const [a, b] = seen;
        if (a.png) writeFileSync(join(out, 'picture-times.png'), Buffer.from(a.png, 'base64'));
        if (!a.png || a.hour === b.hour || a.png !== b.png) {
          console.error(`picture-times: ${a.error ?? b.error ?? 'another picture in another time zone'}`);
          code = 1;
        } else console.log(join(out, 'picture-times.png'));
      }
      for (const e of p.errors) {
        console.error(`pictures: ${e}`);
        code = 1;
      }
      await p.close();
    }
  } catch (e) {
    console.error(e.message ?? e);
    code = 2;
  } finally {
    if (chrome) {
      const gone = new Promise((r) => chrome.proc.once('exit', r));
      chrome.proc.kill();
      await gone;
    }
    await server?.close();
    rmSync(profile, { recursive: true, force: true, maxRetries: 5 });
  }
  process.exit(code);
})();
