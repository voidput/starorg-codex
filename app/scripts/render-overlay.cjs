// Headless renders and checks of the stream overlay page (docs/plans/specs/obs-overlay.md,
// "Tests": transparency render). Serves the built page (dist/) the way the app does (exact
// routes, `/o/<id>` and `/o/<id>/events`) with a stand-in event stream of synthetic values, so
// no app, game or OBS is needed. Never opens a window.
//
//   npm run build
//   PLAYWRIGHT_CORE=/path/to/playwright-core [CHROMIUM_PATH=/path/to/chrome] node scripts/render-overlay.cjs [filter]
//
// Writes PNGs to ../.tmp/renders/overlay (RENDER_DIR overrides), never committed:
// - `alone-<preset>-<style>-<theme>-s<scale>`: every preset at its default size, in both styles
//   (graphic, text) and every theme, at scales 50, 100 and 200, on a transparent background
//   (`omitBackground`), the way OBS composites it (`full` too, at 1920x1080). At its default size
//   a scale of 200 is lowered by the page to fit; `alone-<preset>-graphic-hud-s200-2x` is the real
//   200%: the source sized twice as large;
// - `state-<state>-<preset>`: the states that change the graphics (1, 2, 6 and 8 shield faces, no
//   face sent, shields off, not on the pilot seat, on foot with foot=show, quantum idle,
//   spooling and aligning, no system lamps, high G, anim=off);
// - `pulse-<preset>`: the LOW pulse frozen at its dimmest, on purpose (the others are at rest:
//   anim=off, or shot after the pulse's four beats), with the contrast check at that minimum; the
//   critical badge's ring is finished (at rest) in every shot;
// - `contrast-<preset>-<theme>-<bright|dark>` (graphic style) and `contrast-text-...` (text
//   style on a 70% plate): every preset on a flat bright and a flat dark frame; each text's
//   colour is checked against what is behind it (its plates composited over that frame, with
//   every element's opacity): at least 4.5:1 for values, titles and content (objective,
//   rewards, alert lines), 3:1 for labels;
// - `maker-<maker>-<preset>`: the ship maker accent (frame colour and shape) per maker;
// - `elements-<style>-<W>x<H>-<bg>`: the ship card and the shields, speed and hull-fuel elements
//   as sources on both canvases;
// - `scene-<style>-<W>x<H>-<bg>`: the presets as OBS sources on a 1920x1080 and a 1280x720 canvas, on
//   a transparent canvas and on a synthetic game frame (bright and dark areas, so the outline
//   and plates are checked over both);
// - `full-<W>x<H>-<bg>`: the `full` preset alone at both canvas sizes.
// Exits non-zero when a check fails: a pixel drawn in the idle, disconnected or `empty=hide`
// states, or on the empty-HTML 403/404/503 pages; text under 14 CSS px at scale 100 (the real
// rendered size against the asked scale, so a page that lowered its own scale to fit fails);
// overflow (a widget outside the page's box, a part of a widget spilling out of its own box or
// squeezed shorter than its text, as lib/overlay/fit.ts measures it: values running into each other
// count); a source at its preset's default size whose page lowered its scale below an asked
// scale of 100 or less (every shot, the URL's scale or the saved 100); an element with `filter`,
// `backdrop-filter`, an infinite animation, or a width/height transition; text under its
// contrast on the bright or the dark frame (both styles).
const { chromium } = require(process.env.PLAYWRIGHT_CORE || 'playwright-core');
const fs = require('fs');
const http = require('http');
const path = require('path');

const DIST = path.resolve(__dirname, '../dist');
const OUT = (process.env.RENDER_DIR || path.resolve(__dirname, '../../.tmp/renders')) + '/overlay';
const filter = process.argv[2] || '';
const wanted = (tag) => !filter || tag.includes(filter);
fs.mkdirSync(OUT, { recursive: true });

const EMPTY_HTML = '<!doctype html><title></title>';
const PRESETS = {
  'ship-bar': { widgets: ['bar'], w: 1280, h: 64, corner: 'bottom' },
  'ship-card': { widgets: ['bar'], w: 320, h: 200, corner: 'bl' },
  shields: { widgets: ['shields'], w: 220, h: 220, corner: 'bl' },
  'hull-fuel': { widgets: ['hull_fuel'], w: 360, h: 140, corner: 'bl' },
  speed: { widgets: ['speed'], w: 280, h: 210, corner: 'br' },
  alerts: { widgets: ['alerts'], w: 480, h: 240, corner: 'tr' },
  mission: { widgets: ['mission'], w: 440, h: 160, corner: 'tl' },
  session: { widgets: ['session'], w: 360, h: 180, corner: 'br' },
  full: { widgets: ['bar', 'alerts', 'mission', 'session'], w: 1920, h: 1080, corner: 'center' },
};
const cosmetics = (p) => ({ w: p.w, h: p.h, corner: p.corner, theme: 'hud', bg: 0, scale: 100, stale: 'hide', foot: 'hide', empty: 'hide', style: 'graphic', accent: 'default', anim: 'on' });
const SHIP_WIDGETS = ['bar', 'shields', 'hull_fuel', 'speed'];

// Synthetic values only (as the app's sample data). The shield total is the faces' mean, so the
// diagram's middle agrees with its arcs (and the alerts with the gauges).
const mean = (a) => Math.round((a.reduce((x, y) => x + y, 0) / a.length) * 100) / 100;
const FACES = [0.05, 0.62, 0.35, 0.91];
const FACES2 = [0.05, 0.48, 0.35, 0.91];
const BAR = {
  mode: 'ship', class: 'Sample ship', seat_pilot: true, speed: 214, g: 2.4, hull: 0.82, shield: mean(FACES), hydrogen: 0.64, quantum_fuel: 0.12, qt_state: 'traveling', qt_eta_s: 95, health: 0.9, oxygen: 0.95,
  shield_faces: FACES, shield_off: false, qt_spool: 1, systems: { pwr: 'nominal', wpn: 'nominal', thr: 'nominal', shld: 'major', cool: 'minor', qdrv: 'off' },
};
/** A second bar a moment later: one face drops (the hit flash) and the speed changes. */
const BAR2 = { ...BAR, speed: 236, shield_faces: FACES2, shield: mean(FACES2) };
/** The states that change the graphics: a patch over both bars, and URL options. */
const faces = (f) => ({ shield_faces: f, shield: mean(f) });
const STATES = {
  'faces-1': { bar: faces([0.6]) },
  'faces-2': { bar: faces([0.7, 0.08]) },
  'faces-6': { bar: faces([0.9, 0.8, 0.05, 0.5, 0.35, 1]) },
  'faces-8': { bar: faces([0.9, 0.8, 0.05, 0.5, 0.35, 1, 0.6, 0.2]) },
  'faces-none': { bar: { shield_faces: [], shield: 0.4 } },
  'shields-off': { bar: { shield_off: true } },
  'not-pilot': { bar: { seat_pilot: false, hydrogen: null, quantum_fuel: null } },
  'foot-show': { bar: { mode: 'foot', class: null, health: 0.22, oxygen: 0.8 }, opts: '&foot=show' },
  'qt-idle': { bar: { qt_state: 'idle', qt_spool: 0, qt_eta_s: null } },
  'qt-spool': { bar: { qt_state: 'idle', qt_spool: 0.6, qt_eta_s: null } },
  'qt-align': { bar: { qt_state: 'aligning', qt_spool: 0.9, qt_eta_s: null } },
  'no-systems': { bar: { systems: {} } },
  'high-g': { bar: { g: 7.6 } },
  'anim-off': { bar: {}, opts: '&anim=off' },
};
/** Makers for the accent renders (`maker` is served only with the saved maker accent). */
const MAKERS = ['aegis', 'anvil', 'drake', 'esperia', 'gatac', 'kruger', 'mirai', 'origin', 'rsi', 'misc'];
// The alerts agree with the bar: F1 at 5% is a face down, quantum fuel 12% is low.
const ALERTS = [
  { seq: 1, rule: 'shield_face_down', severity: 'warn', title: 'Shield face down', ttl_ms: 600000 },
  { seq: 2, rule: 'quantum_low', severity: 'warn', title: 'Quantum fuel low', text: 'Quantum fuel 12%', ttl_ms: 600000 },
  { seq: 3, rule: 'hit_warning', severity: 'critical', title: 'Taking hits', ttl_ms: 600000 },
];
const MISSION = { tracked: true, title: 'Deliver cargo to a location', objective: 'Pick up the package and drop it off at a location before the time runs out', done: 2, total: 5, ends_at_ms: Date.now() + 25 * 60_000, reward_auec: 12500, blueprint_count: 1 };
const SESSION = { played_s: 5025, deaths: 1, ships_lost: 0, missions_done: 3, missions_accepted: 4, earned: 48500, net: -1200, partial: false };

/** What the stand-in stream sends now: `live`, `idle` (no live data), `empty` (nothing tracked), `down` (refuses). */
let scenario = 'live';
let override = {};

const types = { '.js': 'text/javascript', '.css': 'text/css', '.woff2': 'font/woff2', '.html': 'text/html; charset=utf-8' };
const server = http.createServer((req, res) => {
  const url = new URL(req.url, 'http://x');
  const p = url.pathname;
  const page = /^\/o\/([a-z0-9-]+)$/.exec(p);
  const ev = /^\/o\/([a-z0-9-]+)\/events$/.exec(p);
  const empty = (code) => {
    res.writeHead(code, { 'Content-Type': 'text/html; charset=utf-8' });
    res.end(EMPTY_HTML);
  };
  if (p.startsWith('/__error/')) return empty(Number(p.slice(9)));
  if (page && PRESETS[page[1]]) {
    res.writeHead(200, { 'Content-Type': 'text/html; charset=utf-8', 'Cache-Control': 'no-store' });
    return res.end(fs.readFileSync(path.join(DIST, 'overlay.html')));
  }
  if (ev && PRESETS[ev[1]]) {
    if (scenario === 'down') return empty(503);
    const pr = PRESETS[ev[1]];
    res.writeHead(200, { 'Content-Type': 'text/event-stream', 'Cache-Control': 'no-store' });
    const send = (name, v) => res.write(`event: ${name}\ndata: ${JSON.stringify(v)}\n\n`);
    res.write('retry: 2000\n\n');
    const { maker: _m, bar: patch = {}, ...saved } = override;
    send('hello', { v: 1, build: 'render', overlay: { id: ev[1], widgets: pr.widgets, cosmetics: { ...cosmetics(pr), ...saved } } });
    send('state', { link: scenario === 'idle' ? 'idle' : 'streaming' });
    if (scenario !== 'idle') {
      const maker = override.accent === 'maker' ? { maker: override.maker ?? 'aegis' } : {};
      if (pr.widgets.some((w) => SHIP_WIDGETS.includes(w))) {
        send('bar', { ...BAR, ...patch, ...maker });
        setTimeout(() => send('bar', { ...BAR2, ...patch, ...maker }), 200);
      }
      if (pr.widgets.includes('mission')) send('mission', scenario === 'empty' ? { tracked: false } : MISSION);
      if (pr.widgets.includes('session')) send('session', SESSION);
      if (pr.widgets.includes('alerts') && scenario === 'live') for (const a of ALERTS) send('alert', a);
    }
    const beat = setInterval(() => send('beat', {}), 15000);
    req.on('close', () => clearInterval(beat));
    return;
  }
  if (p.startsWith('/assets/') && !p.includes('..')) {
    const f = path.join(DIST, p);
    if (fs.existsSync(f)) {
      res.writeHead(200, { 'Content-Type': types[path.extname(f)] || 'application/octet-stream' });
      return res.end(fs.readFileSync(f));
    }
  }
  if (p === '/scene') {
    res.writeHead(200, { 'Content-Type': 'text/html; charset=utf-8' });
    return res.end(scenePage(url.searchParams));
  }
  empty(404);
});

/** A synthetic game frame: dark space, a bright planet limb and a bright HUD-like band. */
const GAME_FRAME = `
  radial-gradient(circle at 78% 112%, #f4e2c0 0 30%, #c9874f 38%, rgba(60,30,20,0) 52%),
  radial-gradient(circle at 18% 30%, rgba(160,200,255,0.55) 0 8%, rgba(0,0,0,0) 24%),
  linear-gradient(180deg, #050912 0%, #0b1630 45%, #2a3d5c 70%, #d8e6f5 100%)`;

/** Flat frames for the contrast check: the worst cases behind a widget (snow and sky, space). */
const BRIGHT = '#f4f6f8';
const DARK = '#05070a';

/** OBS stand-in: each preset as a source (an iframe) at its own size and place on the canvas. */
function scenePage(q) {
  const W = Number(q.get('w'));
  const H = Number(q.get('h'));
  const bg = q.get('bg') === 'game' ? GAME_FRAME : q.get('bg') === 'bright' ? BRIGHT : q.get('bg') === 'dark' ? DARK : 'transparent';
  const k = W / 1920;
  const at = (id, x, y, w, h, opts = '') => `<iframe src="/o/${id}${opts}" style="left:${x}px;top:${y}px;width:${w}px;height:${h}px"></iframe>`;
  // A known overlay id only: the value goes into the page's HTML.
  const only = Object.keys(PRESETS).find((id) => id === q.get('only'));
  // At most five sources per scene: Chromium (and so OBS's browser) keeps at most six
  // connections per host over HTTP/1.1, and each source holds one event stream open.
  const frames = only
    ? [at(only, 0, 0, W, H, `?w=${W}&h=${H}`)]
    : q.get('set') === 'elements'
      ? [
          at('ship-card', Math.round(24 * k), H - 200 - Math.round(24 * k), 320, 200),
          at('shields', W - 220 - Math.round(24 * k), H - 220 - Math.round(24 * k), 220, 220),
          at('speed', Math.round((W - 280) / 2), H - 210 - Math.round(24 * k), 280, 210),
          at('hull-fuel', Math.round(24 * k), Math.round(24 * k), 360, 140),
        ]
      : [
          at('mission', Math.round(24 * k), Math.round(24 * k), 440, 160),
          at('alerts', W - 480 - Math.round(24 * k), Math.round(24 * k), 480, 240),
          at('session', W - 360 - Math.round(24 * k), H - 180 - 64 - Math.round(32 * k), 360, 180),
          at('ship-card', Math.round(24 * k), H - 200 - 64 - Math.round(32 * k), 320, 200),
          at('ship-bar', Math.round((W - Math.min(W, 1280)) / 2), H - 64 - Math.round(8 * k), Math.min(W, 1280), 64, W < 1280 ? `?w=${W}` : ''),
        ];
  // The options go into the page's HTML: read as a query and written out again, so every
  // character that could end the attribute is percent-encoded.
  const rawOpts = (q.get('opts') || '').replace(/^\?/, '');
  const query = new URLSearchParams(rawOpts).toString().replace(/[&<>"']/g, (c) => (c === '&' ? '&amp;' : encodeURIComponent(c)));
  const opts = query ? `?${query}` : '';
  if (only && opts) frames[0] = at(only, 0, 0, Number(q.get('fw') || W), Number(q.get('fh') || H), opts);
  return `<!doctype html><html><head><style>
    html,body{margin:0;width:${W}px;height:${H}px;overflow:hidden;background:${bg};}
    iframe{position:absolute;border:0;background:transparent;}
  </style></head><body>${frames.join('')}</body></html>`;
}

const failures = [];
const fail = (tag, msg) => {
  failures.push(`${tag}: ${msg}`);
  console.log(`FAIL ${tag}: ${msg}`);
};

/**
 * Checks inside one overlay page: text size, overflow, banned CSS, the scale in force, and with
 * `frame` (a `#rrggbb` behind the page) each text's contrast against its plates over that frame.
 */
const inspect = ({ frame, asked, atDefault }) => {
  const out = { small: [], banned: [], overflow: [], contrast: [], minContrast: null };
  const root = document.querySelector('.ov-root');
  if (!root) return out;
  // Overflow, as lib/overlay/fit.ts `overflowing` measures it (kept in step by hand). The page's
  // own html/body/root clip with `overflow: hidden`, so scroll sizes of the document say nothing.
  const r = root.getBoundingClientRect();
  for (const w of root.querySelectorAll('.ov-w, .ov-alerts')) {
    const b = w.getBoundingClientRect();
    if (b.left < r.left - 1 || b.top < r.top - 1 || b.right > r.right + 1 || b.bottom > r.bottom + 1) out.overflow.push(`${w.dataset.widget}: outside the box`);
    for (const el of [w, ...w.querySelectorAll('*')]) {
      if (!(el instanceof HTMLElement) || el.clientWidth === 0) continue;
      const cs = getComputedStyle(el);
      if (cs.overflowX === 'visible' && el.scrollWidth > el.clientWidth + 1) out.overflow.push(`${el.className}: ${el.scrollWidth} > ${el.clientWidth} wide`);
      else if (cs.overflowY === 'visible' && el.scrollHeight > el.clientHeight + 1 && cs.display !== 'inline') out.overflow.push(`${el.className}: ${el.scrollHeight} > ${el.clientHeight} high`);
      else if (cs.overflowY !== 'visible' && cs.display !== 'inline') {
        const lines = parseInt(cs.getPropertyValue('-webkit-line-clamp'), 10) || 0;
        const lh = parseFloat(cs.lineHeight) || parseFloat(cs.fontSize) * 1.2;
        const need = lines > 0 ? Math.min(el.scrollHeight, lines * lh) : el.scrollHeight;
        if (el.clientHeight + 1 < need) out.overflow.push(`${el.className}: ${el.clientHeight} high, its text needs ${Math.round(need)}`);
      }
    }
  }
  const k = Number(getComputedStyle(root).getPropertyValue('--ov-k')) || 1;
  out.k = k;
  // The real rendered size against the asked scale. At its default size a source may only lower
  // a scale above 100 (to fit), never 100 or less: there the divisor is the asked scale, so a
  // page that shrank itself to fit fails. Off its default size (a source sized by hand) the
  // page's own scale is the yardstick.
  const div = atDefault ? Math.min(asked, Math.max(k, 1)) : k;
  for (const el of root.querySelectorAll('*')) {
    const cs = getComputedStyle(el);
    if (el.childNodes.length && [...el.childNodes].some((n) => n.nodeType === 3 && n.textContent.trim())) {
      if (parseFloat(cs.fontSize) / div < 13.99) out.small.push(`${el.className} ${cs.fontSize}`);
    }
    if (cs.filter !== 'none' || (cs.backdropFilter && cs.backdropFilter !== 'none')) out.banned.push(`${el.className}: filter`);
    if (cs.animationIterationCount.includes('infinite') && cs.animationName !== 'none') out.banned.push(`${el.className}: infinite animation`);
    if (/width|height|all/.test(cs.transitionProperty) && parseFloat(cs.transitionDuration) > 0) out.banned.push(`${el.className}: ${cs.transitionProperty} transition`);
  }
  if (frame) {
    const rgba = (s) => {
      const m = /rgba?\(([^)]+)\)/.exec(s);
      if (!m) return null;
      const p = m[1].split(/[ ,/]+/).filter(Boolean).map(Number);
      return [p[0], p[1], p[2], p.length > 3 ? p[3] : 1];
    };
    const hex = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16));
    const lum = ([r, g, b]) => {
      const ch = (v) => ((v /= 255) <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
      return 0.2126 * ch(r) + 0.7152 * ch(g) + 0.0722 * ch(b);
    };
    const ratio = (a, b) => {
      const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p);
      return (x + 0.05) / (y + 0.05);
    };
    // Labels: 3:1. Content (objective, rewards, alert lines) is held to 4.5:1 like values.
    const LABEL = '.ov-label, .ov-extra, .ovg-face';
    for (const el of root.querySelectorAll('*')) {
      if (!(el instanceof HTMLElement) || !el.offsetParent) continue;
      if (![...el.childNodes].some((n) => n.nodeType === 3 && n.textContent.trim())) continue;
      // What is behind the text: every ancestor's background colour over the frame, outermost
      // first, each faded by its own and its ancestors' opacity (a pulse caught mid-way counts).
      const chain = [];
      for (let a = el; a && a !== document.documentElement; a = a.parentElement) chain.unshift(a);
      let bg = hex(frame);
      let op = 1;
      for (const a of chain) {
        const cs = getComputedStyle(a);
        op *= Number(cs.opacity);
        const c = rgba(cs.backgroundColor);
        const alpha = c ? c[3] * op : 0;
        if (alpha > 0) bg = bg.map((v, i) => v * (1 - alpha) + c[i] * alpha);
      }
      const fgc = rgba(getComputedStyle(el).color);
      if (!fgc) continue;
      const fa = fgc[3] * op;
      const fg = bg.map((v, i) => v * (1 - fa) + fgc[i] * fa);
      const r = ratio(fg, bg);
      const need = el.closest(LABEL) ? 3 : 4.5;
      out.minContrast = out.minContrast === null ? r : Math.min(out.minContrast, r);
      if (r < need) out.contrast.push(`${el.className || el.tagName} "${el.textContent.trim().slice(0, 16)}" ${r.toFixed(2)}:1 < ${need}`);
    }
  }
  return out;
};

/** Share of pixels with any alpha in a PNG (decoded by the browser). */
async function drawnShare(page, png) {
  return page.evaluate(async (b64) => {
    const img = new Image();
    img.src = `data:image/png;base64,${b64}`;
    await img.decode();
    const c = document.createElement('canvas');
    c.width = img.width;
    c.height = img.height;
    const g = c.getContext('2d');
    g.drawImage(img, 0, 0);
    const d = g.getImageData(0, 0, c.width, c.height).data;
    let n = 0;
    for (let i = 3; i < d.length; i += 4) if (d[i] > 0) n++;
    return n / (c.width * c.height);
  }, png.toString('base64'));
}

async function main() {
  if (!fs.existsSync(path.join(DIST, 'overlay.html'))) throw new Error('no dist/overlay.html: run npm run build first');
  await new Promise((r) => server.listen(0, '127.0.0.1', r));
  const base = `http://127.0.0.1:${server.address().port}`;
  const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH || undefined });
  const shot = async ({ tag, url, w, h, transparent = true, expectEmpty = false, check = true, wait = 600, frame = null, pulseAt = null }) => {
    if (!wanted(tag)) return;
    const ctx = await browser.newContext({ viewport: { width: w, height: h }, deviceScaleFactor: 1 });
    const page = await ctx.newPage();
    await page.goto(base + url);
    await page.waitForTimeout(wait);
    // The critical badge's ring (ov-crit, 3 beats of 1.4 s) is shown at rest (no ring, the badge
    // at full strength) in every shot, so shots taken mid-beat do not differ between runs; with
    // `pulseAt`, the LOW pulse is frozen at that point of its beat (350 ms: its dimmest).
    for (const f of page.frames()) {
      await f
        .evaluate((t) => {
          for (const a of document.getAnimations()) {
            if (a.animationName === 'ov-crit') a.finish();
            else if (t !== null && a.animationName === 'ovg-pulse') {
              a.pause();
              a.currentTime = t;
            }
          }
        }, pulseAt)
        .catch(() => null);
    }
    await page.waitForTimeout(50);
    if (check) {
      for (const f of [page, ...page.frames().filter((x) => x !== page.mainFrame())]) {
        if (process.env.OVERLAY_DEBUG) {
          const d = await f
            .evaluate(() => {
              const root = document.querySelector('.ov-root');
              if (!root) return null;
              const was = root.style.getPropertyValue('--ov-k');
              root.style.setProperty('--ov-k', '1');
              const r = root.getBoundingClientRect();
              const out = [];
              for (const w of root.querySelectorAll('.ov-w, .ov-alerts')) {
                const b = w.getBoundingClientRect();
                out.push(`${w.dataset.widget} ${Math.round(b.left)},${Math.round(b.top)} ${Math.round(b.width)}x${Math.round(b.height)} in ${Math.round(r.width)}x${Math.round(r.height)}`);
                for (const el of [w, ...w.querySelectorAll('*')]) {
                  if (!(el instanceof HTMLElement) || el.clientWidth === 0) continue;
                  const cs = getComputedStyle(el);
                  if (cs.overflowX === 'visible' && el.scrollWidth > el.clientWidth + 1) out.push(`  ${el.className} w ${el.scrollWidth}>${el.clientWidth}`);
                  if (cs.overflowY === 'visible' && el.scrollHeight > el.clientHeight + 1 && cs.display !== 'inline') out.push(`  ${el.className} h ${el.scrollHeight}>${el.clientHeight}`);
                }
              }
              root.style.setProperty('--ov-k', was);
              return out;
            })
            .catch(() => null);
          if (d) console.log(d.join('\n'));
        }
        // The source's preset, asked scale (the saved one is 100) and whether it is at its default size.
        const fu = new URL(f.url());
        const pm = /^\/o\/([a-z0-9-]+)$/.exec(fu.pathname);
        const asked = Number(fu.searchParams.get('scale') || 100) / 100;
        const dims = pm ? await f.evaluate(() => [innerWidth, innerHeight]).catch(() => null) : null;
        const atDefault = !!(pm && dims && PRESETS[pm[1]] && dims[0] === PRESETS[pm[1]].w && dims[1] === PRESETS[pm[1]].h);
        const r = await f.evaluate(inspect, { frame, asked, atDefault }).catch(() => null);
        if (!r) continue;
        if (r.contrast.length) fail(tag, `contrast: ${r.contrast.slice(0, 3).join('; ')}`);
        if (frame && r.minContrast !== null) console.log(`   ${tag}: lowest text contrast ${r.minContrast.toFixed(2)}:1`);
        if (r.small.length) fail(tag, `text under 14 px: ${r.small.slice(0, 3).join('; ')}`);
        if (r.banned.length) fail(tag, `banned CSS: ${r.banned.slice(0, 3).join('; ')}`);
        if (r.overflow.length) fail(tag, `overflow: ${r.overflow.slice(0, 3).join('; ')}`);
        // At its default size a preset fits at any scale up to 100 without the page lowering it
        // (every shot: alone, states, makers, scenes), whatever the URL says.
        if (atDefault && r.k !== undefined && r.k < Math.min(asked, 1) - 0.001) fail(tag, `${pm[1]}: scale lowered to ${r.k} at scale ${Math.round(asked * 100)}`);
      }
    }
    const png = await page.screenshot({ omitBackground: transparent });
    fs.writeFileSync(path.join(OUT, `${tag}.png`), png);
    if (expectEmpty) {
      const share = await drawnShare(page, png);
      if (share > 0) fail(tag, `expected fully transparent, ${(share * 100).toFixed(2)}% drawn`);
    }
    console.log(`ok ${tag}`);
    await ctx.close();
    // Drop every stream of this shot: the browser keeps at most six connections per host, and
    // streams left open would starve the next shot's pages.
    server.closeAllConnections();
  };

  // Every preset alone, transparent, at its default size: both styles, every theme, scales 50, 100 and 200.
  scenario = 'live';
  for (const [id, p] of Object.entries(PRESETS)) {
    for (const style of ['graphic', 'text']) {
      for (const theme of ['hud', 'dark', 'light']) {
        for (const s of [50, 100, 200]) {
          const bg = theme === 'hud' || style === 'graphic' ? '' : '&bg=70';
          // At rest: anim=off (the LOW pulse and the hit flash would be caught mid-way).
          await shot({ tag: `alone-${id}-${style}-${theme}-s${s}`, url: `/o/${id}?style=${style}&theme=${theme}&scale=${s}${bg}&anim=off`, w: p.w, h: p.h, wait: id === 'full' ? 1000 : 600 });
        }
      }
    }
    // The real 200%: the source sized twice as large (the page keeps the asked scale).
    if (id !== 'full') {
      const W = p.w * 2;
      const H = p.h * 2;
      await shot({ tag: `alone-${id}-graphic-hud-s200-2x`, url: `/o/${id}?style=graphic&scale=200&w=${W}&h=${H}&anim=off`, w: W, h: H, wait: 700 });
    }
  }

  // The states that change the graphics, on the ship presets (at rest).
  for (const [name, st] of Object.entries(STATES)) {
    override = { bar: st.bar };
    for (const id of ['ship-card', 'shields', 'speed', 'hull-fuel', 'ship-bar']) {
      const p = PRESETS[id];
      const anim = (st.opts || '').includes('anim=') ? '' : '&anim=off';
      const opts = encodeURIComponent(`?style=graphic${anim}${st.opts || ''}`);
      await shot({ tag: `state-${name}-${id}`, url: `/scene?w=${p.w}&h=${p.h}&bg=game&only=${id}&fw=${p.w}&fh=${p.h}&opts=${opts}`, w: p.w, h: p.h, transparent: false, wait: name === 'anim-off' ? 700 : 700 });
    }
  }
  override = {};

  // The LOW pulse at its dimmest, on purpose, with the contrast check (bright and dark frames).
  for (const id of ['hull-fuel', 'ship-card']) {
    const p = PRESETS[id];
    for (const [name, frame] of [
      ['bright', BRIGHT],
      ['dark', DARK],
    ]) {
      const opts = encodeURIComponent('?style=graphic&scale=100');
      await shot({ tag: `pulse-${id}-${name}`, url: `/scene?w=${p.w}&h=${p.h}&bg=${name}&only=${id}&fw=${p.w}&fh=${p.h}&opts=${opts}`, w: p.w, h: p.h, transparent: false, frame, wait: 500, pulseAt: 350 });
    }
  }

  // Contrast: both styles on a flat bright and a flat dark frame, every theme. The text style on
  // its plate (bg=70): with no plate it is outline text, which the check cannot weigh.
  for (const [id, p] of Object.entries(PRESETS)) {
    for (const style of ['graphic', 'text']) {
      for (const theme of ['hud', 'dark', 'light']) {
        for (const [name, frame] of [
          ['bright', BRIGHT],
          ['dark', DARK],
        ]) {
          const plate = style === 'text' ? '&bg=70' : '';
          const opts = encodeURIComponent(`?style=${style}&theme=${theme}&scale=100${plate}&anim=off`);
          const tag = style === 'graphic' ? `contrast-${id}-${theme}-${name}` : `contrast-text-${id}-${theme}-${name}`;
          await shot({ tag, url: `/scene?w=${p.w}&h=${p.h}&bg=${name}&only=${id}&fw=${p.w}&fh=${p.h}&opts=${opts}`, w: p.w, h: p.h, transparent: false, frame, wait: id === 'full' ? 1000 : 700 });
        }
      }
    }
  }

  // The ship maker accent: each maker's frame on the ship card, and the strip and the shields for two.
  for (const m of MAKERS) {
    override = { accent: 'maker', maker: m };
    const mk = encodeURIComponent('?accent=maker&anim=off');
    await shot({ tag: `maker-${m}-ship-card`, url: `/scene?w=320&h=200&bg=game&only=ship-card&fw=320&fh=200&opts=${mk}`, w: 320, h: 200, transparent: false, wait: 700 });
    await shot({ tag: `maker-${m}-shields`, url: `/scene?w=220&h=220&bg=game&only=shields&fw=220&fh=220&opts=${mk}`, w: 220, h: 220, transparent: false, wait: 700 });
    if (m === 'drake' || m === 'mirai' || m === 'gatac' || m === 'esperia') {
      await shot({ tag: `maker-${m}-ship-bar`, url: `/scene?w=1280&h=64&bg=game&only=ship-bar&fw=1280&fh=64&opts=${mk}`, w: 1280, h: 64, transparent: false, wait: 700 });
      await shot({ tag: `maker-${m}-full`, url: `/scene?w=1920&h=1080&bg=game&only=full&fw=1920&fh=1080&opts=${mk}`, w: 1920, h: 1080, transparent: false, wait: 1200 });
    }
  }
  override = {};

  // Scenes: OBS canvases of both sizes, transparent and over a game frame.
  for (const [W, H] of [
    [1920, 1080],
    [1280, 720],
  ]) {
    for (const bg of ['transparent', 'game']) {
      for (const style of ['graphic', 'text']) {
        override = { style };
        // Past the LOW pulse's four beats (2.8 s after the bar): the rest state, as on stream.
        await shot({ tag: `scene-${style}-${W}x${H}-${bg}`, url: `/scene?w=${W}&h=${H}&bg=${bg}`, w: W, h: H, transparent: bg === 'transparent', wait: 3600 });
        await shot({ tag: `elements-${style}-${W}x${H}-${bg}`, url: `/scene?w=${W}&h=${H}&bg=${bg}&set=elements`, w: W, h: H, transparent: bg === 'transparent', wait: 3600 });
        await shot({ tag: `full-${style}-${W}x${H}-${bg}`, url: `/scene?w=${W}&h=${H}&bg=${bg}&only=full`, w: W, h: H, transparent: bg === 'transparent', wait: 3600 });
      }
    }
    override = {};
  }

  // States that must draw nothing at all.
  scenario = 'idle';
  await shot({ tag: 'state-idle-full', url: '/o/full', w: 1920, h: 1080, expectEmpty: true });
  scenario = 'empty';
  await shot({ tag: 'state-empty-mission', url: '/o/mission', w: 440, h: 160, expectEmpty: true });
  scenario = 'down';
  await shot({ tag: 'state-disconnected-full', url: '/o/full', w: 1920, h: 1080, expectEmpty: true, wait: 1500 });
  for (const code of [403, 404, 503]) await shot({ tag: `error-${code}`, url: `/__error/${code}`, w: 480, h: 240, expectEmpty: true, check: false });

  await browser.close();
  server.close();
  console.log(failures.length ? `${failures.length} check(s) failed` : 'all checks passed');
  console.log(`PNGs in ${OUT}`);
  process.exit(failures.length ? 1 : 0);
}

main().catch((e) => {
  console.error(e);
  process.exit(1);
});
