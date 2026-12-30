#!/usr/bin/env node
/**
 * Films the panels' and the stream overlay's motion: the still renders (render-builtins.cjs,
 * render-overlay.cjs) force reduced motion, this one does not. A scenario mounts one panel (or the
 * overlay's meters, shield and alert cards) in headless Chromium, pushes signal values into it on a
 * timeline (a whole quantum trip, levels stepping across their limits, alerts coming and going),
 * films it (the DevTools screencast) into contact sheets, and measures every frame in the page
 * (a scenario's `pointer` steps are a real mouse, moved and pressed over the DevTools port: a press
 * that only a real pointer shows, `:active`, is filmed too)
 * (scripts/render/motion.ts): each fill's leading edge and its cap, a gauge's pip against its arc,
 * a dial's needle, the jump view's phase and drawing, the running animations, and every
 * requestAnimationFrame callback of the app with what it cost.
 *
 *   node scripts/render-motion.cjs --out <folder> [--only jump,levels,radar,hit,hit-bars,team,alerts,overlay,wheel,jump-drake,jump-greys]
 *        [--modes on,reduced,look,still] [--every 80]
 *
 * Modes: `on` motion on; `reduced` the system's reduced motion; `look` a look with motion none
 * (overlay: anim=off); `still` over the game (`game: 'live'`: the jump view stands still; overlay:
 * anim=off). Per scenario and mode it writes `sheet-<window>.png` (frames every `--every` ms of the
 * windows worth seeing), `frames.json` (every measured frame) and `report.txt` (the checks, with
 * FAIL where one is broken); the reports are printed too. Exits 1 when a check fails. A manual
 * tool: timings on a loaded machine vary, so it is not a test. CHROME_BIN names the browser.
 */
const { spawn } = require('node:child_process');
const { mkdirSync, mkdtempSync, rmSync, writeFileSync } = require('node:fs');
const { tmpdir } = require('node:os');
const { join, resolve } = require('node:path');

const app = resolve(__dirname, '..');
const args = { modes: 'on', every: '80' };
for (let i = 2; i < process.argv.length; i++) {
  const m = /^--([a-z]+)$/.exec(process.argv[i]);
  if (!m) fail(`not an option: ${process.argv[i]}`);
  args[m[1]] = process.argv[++i];
}
if (!args.out) fail('--out <folder> is needed');
const list = (v) => (v ? String(v).split(',').map((x) => x.trim()).filter(Boolean) : []);
function fail(m) {
  console.error(m);
  process.exit(2);
}

// ---- The browser, over its DevTools port (as render-builtins.cjs; no new dependency).
function launch(profile) {
  const bins = process.env.CHROME_BIN ? [process.env.CHROME_BIN] : ['chromium', 'google-chrome-stable', 'google-chrome'];
  const flags = ['--headless=new', '--remote-debugging-port=0', `--user-data-dir=${profile}`, '--no-first-run', '--disable-gpu', '--hide-scrollbars', 'about:blank'];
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
async function connect(browserWs, url) {
  const port = new URL(browserWs).port;
  const t = await (await fetch(`http://127.0.0.1:${port}/json/new?${encodeURIComponent(url)}`, { method: 'PUT' })).json();
  const ws = new WebSocket(t.webSocketDebuggerUrl);
  await new Promise((ok, no) => ((ws.onopen = ok), (ws.onerror = no)));
  let id = 0;
  const wait = new Map();
  const errors = [];
  const handlers = new Map();
  ws.onmessage = (e) => {
    const m = JSON.parse(e.data);
    if (m.method === 'Runtime.exceptionThrown') errors.push(m.params.exceptionDetails.exception?.description ?? m.params.exceptionDetails.text);
    const handler = typeof m.method === 'string' ? handlers.get(m.method) : undefined;
    if (typeof handler === 'function') handler(m.params);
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
  await send('Page.enable');
  return { send, run, errors, on: (m, f) => handlers.set(m, f), close: () => send('Page.close').catch(() => {}).finally(() => ws.close()) };
}

// ---- Values
const st = (key, extra = {}) => ({ key, on: null, pending: false, caution: false, ...extra });
const NA = { special: 'na' };
const before = (spool, cal) => ({ 'ship.quantum.state': st('idle'), 'ship.quantum.spool': spool, 'ship.quantum.calibration': cal, 'ship.quantum.eta': NA, 'ship.quantum.distance': NA, 'ship.quantum.progress': NA });

/** A whole quantum trip, then a second spool and calibration, the window hidden and the panel scrolled away mid-way. Times in ms. */
function trip() {
  const s = [{ at: 300, set: { ...before(0, 0), 'ship.quantum.state': st('off') }, mark: 'off' }, { at: 1200, set: before(0, 0), mark: 'idle' }];
  // The game's 5 Hz: spool, then calibration, in steps.
  for (let i = 1; i <= 10; i++) s.push({ at: 2000 + i * 200, set: before(i / 10, 0), mark: i === 1 ? 'spooling' : '' });
  for (let i = 1; i <= 12; i++) s.push({ at: 4200 + i * 200, set: before(1, Math.min(1, i / 12)), mark: i === 1 ? 'calibrating' : i === 12 ? 'ready' : '' });
  const eta0 = 18;
  const dist = 2.4e9;
  for (let k = 0; k <= eta0; k++) s.push({ at: 8000 + k * 1000, set: { 'ship.quantum.state': st('traveling'), 'ship.quantum.eta': eta0 - k, 'ship.quantum.distance': Math.round(dist * (1 - k / eta0)), 'ship.quantum.progress': k / eta0 }, mark: k === 0 ? 'engage' : k === eta0 - 12 ? 'arriving' : '' });
  s.push({ at: 8000 + eta0 * 1000 + 600, set: { ...before(0, 0), 'ship.quantum.state': st('cooldown') }, mark: 'cooldown' });
  const t2 = 8000 + eta0 * 1000 + 3600;
  s.push({ at: t2, set: before(0, 0), mark: 'idle-2' });
  for (let i = 1; i <= 5; i++) s.push({ at: t2 + 200 + i * 200, set: before(i / 5, 0), mark: i === 1 ? 'spooling-2' : '' });
  for (let i = 1; i <= 24; i++) s.push({ at: t2 + 1400 + i * 200, set: before(1, (i / 24) * 0.9), mark: i === 1 ? 'calibrating-2' : '' });
  s.push({ at: t2 + 2600, hide: true, mark: 'hidden' }, { at: t2 + 3600, hide: false, mark: 'shown' });
  s.push({ at: t2 + 4200, scroll: true, mark: 'scrolled-away' }, { at: t2 + 5200, scroll: false, mark: 'scrolled-back' });
  return { steps: s, until: t2 + 7000 };
}

/** One level stepped up and down, across its warn (0.5) and danger (0.25) limits, to 0 and 100 %, then quick readings and a hair's change in the middle of a slide. */
/** The nav radar as the ship turns: three turns that are seen (its marks slide), then readings a hair apart (simply set). */
function radarSteps() {
  const s = [0, 30, 75, 20].map((h, i) => ({ at: 600 + i * 700, set: { 'nav.heading': h }, mark: `heading ${h}` }));
  for (let i = 1; i <= 4; i++) s.push({ at: 3400 + i * 200, set: { 'nav.heading': 20 + i * 0.2 }, mark: i === 1 ? 'hair' : '' });
  return { steps: s, until: 4600 };
}

/** Shield faces under fire: one hit, a burst faster than a mark fades, a hair, a recharge. */
function hitSteps() {
  const f = (a, b, c, d) => ({ 'ship.shield.faces': [a, b, c, d] });
  const s = [
    { at: 400, set: f(0.9, 0.9, 0.9, 0.9), mark: 'full' },
    { at: 1200, set: f(0.6, 0.9, 0.9, 0.9), mark: 'hit' },
    { at: 2600, set: f(0.5, 0.9, 0.9, 0.9), mark: 'burst' },
    { at: 2800, set: f(0.4, 0.9, 0.9, 0.9), mark: '' },
    { at: 3000, set: f(0.3, 0.9, 0.9, 0.9), mark: '' },
    { at: 4200, set: f(0.29, 0.9, 0.9, 0.9), mark: 'hair' },
    { at: 5000, set: f(0.9, 0.9, 0.9, 0.9), mark: 'recharge' },
  ];
  return { steps: s, until: 6200 };
}

function levelSteps(signal, extra = () => ({})) {
  const v = [0.5, 0.9, 0.45, 0.2, 0.05, 0, 1, 0.6, 0.3];
  const s = v.map((x, i) => ({ at: 600 + i * 700, set: { [signal]: x, ...extra(x) }, mark: `${Math.round(x * 100)}%` }));
  let t = 600 + v.length * 700;
  // 5 Hz readings creeping down by 4 % each.
  for (let i = 1; i <= 8; i++) s.push({ at: t + i * 200, set: { [signal]: 0.3 + 0.04 * i, ...extra(0.3 + 0.04 * i) }, mark: i === 1 ? 'creep' : '' });
  t += 2200;
  // A slide cut short by a reading a hair away.
  s.push({ at: t, set: { [signal]: 0.9, ...extra(0.9) }, mark: 'to 90%' }, { at: t + 60, set: { [signal]: 0.905, ...extra(0.905) }, mark: 'hair' });
  s.push({ at: t + 700, set: { [signal]: 0.2, ...extra(0.2) }, mark: 'to 20%' }, { at: t + 760, set: { [signal]: 0.195, ...extra(0.195) }, mark: 'hair' });
  return { steps: s, until: t + 1500 };
}

const tones = [{ below: 0.25, tone: 'danger' }, { below: 0.5, tone: 'warn' }];
const panelOf = (elements, name = 'Motion') => ({ format: 'starorg-codex-panel', version: 1, name, size: { default: [12, 8], min: [2, 2], max: [24, 12] }, elements });
const LEVELS = panelOf([
  { kind: 'bar', at: [0, 0, 12, 2], signal: 'ship.hull', label: 'Hull', tones },
  // Centre zero: the level fills out from the middle, the cap on the moving edge either way.
  { kind: 'bar', at: [0, 2, 12, 2], signal: 'ship.hull', label: 'Bipolar', bipolar: true, tones },
  { kind: 'progress', at: [0, 4, 12, 4], signal: 'ship.hull', label: 'Progress', style: 'bar', tones },
  { kind: 'levels', at: [0, 8, 12, 8], style: 'nested', items: [{ signal: 'ship.hull', label: 'Hull', tones }, { signal: 'ship.fuel.hydrogen', label: 'Fuel' }] },
  { kind: 'levels', at: [0, 16, 12, 8], style: 'columns', items: [{ signal: 'ship.hull', label: 'Hull', tones }, { signal: 'ship.fuel.hydrogen', label: 'Fuel' }] },
  { kind: 'bar', at: [12, 0, 3, 12], signal: 'ship.hull', label: 'Up', dir: 'up', tones },
  { kind: 'bar', at: [12, 12, 3, 12], signal: 'ship.hull', label: 'Bip', dir: 'up', bipolar: true, tones },
  { kind: 'gauge', at: [15, 0, 9, 8], signal: 'ship.hull', label: 'Hull', sweep: 240, tones },
  { kind: 'dial', at: [15, 8, 9, 10], signal: 'ship.hull', label: 'Hull', min: 0, max: 1, tones },
  { kind: 'progress', at: [15, 18, 9, 6], signal: 'ship.hull', label: 'Ring', style: 'ring', tones },
]);
// A small list of levels with bars: its rows (`cp-row-track`), as a narrow cell draws them.
const ROWS = panelOf([{ kind: 'levels', at: [0, 0, 24, 24], style: 'nested', items: [{ signal: 'ship.hull', label: 'Hull', tones }, { signal: 'ship.fuel.hydrogen', label: 'Fuel' }, { signal: 'ship.fuel.quantum', label: 'Quantum' }] }]);
const ALERTS = panelOf([
  { kind: 'banner', at: [0, 0, 24, 6], calm: 'All clear', items: [{ when: { signal: 'alert.missile_incoming', is: true }, text: 'Missile incoming', tone: 'danger' }, { when: { signal: 'alert.shield_face_down', is: true }, text: 'Shield face down', tone: 'warn' }] },
  { kind: 'lamps', at: [0, 6, 14, 8], columns: 2, items: [{ signal: 'ship.lamp.misl', label: 'Missile' }, { signal: 'ship.lamp.hit', label: 'Hit' }, { signal: 'ship.lamp.shld', label: 'Shield' }, { signal: 'ship.lamp.pwr', label: 'Power' }] },
  { kind: 'shield', at: [14, 6, 10, 18], signal: 'ship.shield.faces', total: true },
  { kind: 'banner', at: [0, 14, 14, 10], calm: 'Quiet', items: [{ when: { signal: 'alert.noise_empty', is: true }, text: 'Noise empty', tone: 'warn' }, { when: { signal: 'alert.missile_incoming', is: true }, text: 'Evade', tone: 'danger' }] },
]);
// The radial wheel: a ship wheel whose keys light by state, pointed at, pressed and lit from the game.
const op = (is) => ({ signal: 'control.operator_mode', is });
const WHEEL = panelOf([{ kind: 'wheel', at: [0, 0, 24, 24], label: 'Ship', items: [
  { label: 'Flight', action: 'v_set_flight_mode', when: op('FLIGHT') },
  { label: 'Guns', action: 'v_set_guns_mode', when: op('GUNS') },
  { label: 'Scan', action: 'v_set_scan_mode', when: op('SCAN') },
  { label: 'Quantum', action: 'v_set_quantum_mode', when: op('QUANTUM') },
  { label: 'Mining', action: 'v_set_mining_mode', when: op('MINING') },
  { label: 'Lights', action: 'v_lights', when: { signal: 'control.lights', is: 'ON' } },
  { label: 'Gear', action: 'v_toggle_landing_system', when: { signal: 'control.gear', is: 'DOWN' } },
  { label: 'Shields', action: 'v_power_toggle_shields', when: { signal: 'control.power.shields', is: 'ON' } },
] }], 'Ship');
const key = (i) => `.cp-wheel-slot[data-i="${i}"] .cp-kf`;
function wheelSteps() {
  const s = [
    { at: 600, set: { 'control.lights': st('OFF') }, mark: 'idle' },
    { at: 1200, pointer: { move: key(5) }, mark: 'point' },
    { at: 2400, pointer: { down: key(5) }, mark: 'press' },
    { at: 2650, pointer: { up: key(5) }, mark: 'release' },
    { at: 3400, set: { 'control.lights': st('ON') }, mark: 'lit' },
    { at: 4200, pointer: { move: key(2) }, mark: 'point-2' },
    { at: 5200, pointer: { move: null }, mark: 'leave' },
  ];
  return { steps: s, until: 10000 };
}

const alertOn = (id, on) => ({ [`alert.${id}`]: { active: on, value: null } });
const lamp = (key) => ({ key, on: null, pending: false, caution: false });
function alertSteps() {
  const s = [
    { at: 800, set: { ...alertOn('shield_face_down', true), 'ship.lamp.shld': lamp('minor'), 'ship.shield.faces': [0.8, 0.1, 0.6, 0.7] }, mark: 'warn' },
    { at: 2000, set: { ...alertOn('missile_incoming', true), 'ship.lamp.misl': lamp('major'), 'ship.lamp.hit': lamp('minor') }, mark: 'danger' },
    { at: 3000, set: { 'ship.lamp.shld': lamp('major'), 'ship.shield.faces': [0.8, 0.0, 0.3, 0.7] }, mark: 'worse' },
    { at: 7600, set: alertOn('noise_empty', true), mark: 'second' },
    { at: 9200, set: { ...alertOn('missile_incoming', false), 'ship.lamp.misl': lamp('nominal') }, mark: 'missile gone' },
    { at: 10400, set: { ...alertOn('shield_face_down', false), ...alertOn('noise_empty', false), 'ship.shield.faces': [0.9, 0.9, 0.9, 0.9] }, mark: 'calm' },
  ];
  return { steps: s, until: 12500 };
}
const calm = { ...alertOn('missile_incoming', false), ...alertOn('shield_face_down', false), ...alertOn('noise_empty', false), 'ship.lamp.misl': lamp('nominal'), 'ship.lamp.hit': lamp('nominal'), 'ship.lamp.shld': lamp('nominal'), 'ship.lamp.pwr': lamp('nominal'), 'ship.shield.faces': [0.9, 0.9, 0.9, 0.9] };

function overlaySteps() {
  const v = [0.5, 0.9, 0.2, 0.05, 0, 1, 0.6];
  const s = v.map((x, i) => ({ at: 600 + i * 700, meters: [x, x, 1 - x], mark: `${Math.round(x * 100)}%` }));
  s.push({ at: 1000, card: { rule: 'missile', severity: 'critical', title: 'Missile incoming', text: 'Evade', ttl_ms: 6000 }, mark: 'card in' });
  s.push({ at: 1900, card: { rule: 'shield', severity: 'warn', title: 'Shield face down', text: 'Rear', ttl_ms: 4000 }, mark: 'card 2' });
  s.push({ at: 2800, card: { rule: 'missile', severity: 'critical', title: 'Missile incoming', text: 'Evade', ttl_ms: 6000 }, mark: 'x2' });
  s.push({ at: 1500, faces: [0.8, 0.2, 0.6, 0.7], hit: 1, mark: 'hit' });
  s.push({ at: 3500, faces: [0.8, 0.05, 0.3, 0.7], hit: 2, mark: 'hit 2' });
  return { steps: s, until: 10500 };
}

const SCENARIOS = {
  jump: { crop: [0, 110, 470, 300], spec: { kind: 'panel', panel: 'builtin-jump-view', look: 'hud', w: 720, h: 420 }, sample: 'qoff', make: trip, windows: [['trace', 4100, 7700], ['engage', 7900, 9600, 50], ['arriving', 13600, 15400, 200], ['end', 25800, 27800, 200], ['second', 29400, 32600, 150]] },
  'jump-drake': { crop: [0, 110, 470, 300], spec: { kind: 'panel', panel: 'builtin-jump-view', look: 'maker-drake', w: 720, h: 420 }, sample: 'qoff', make: trip, windows: [['engage', 7900, 9600, 50], ['tunnel', 10000, 11000, 66]] },
  'jump-greys': { crop: [0, 110, 470, 300], spec: { kind: 'panel', panel: 'builtin-jump-view', look: 'maker-greys', lookMotion: 'fade', w: 720, h: 420 }, sample: 'qoff', make: trip, windows: [['engage', 7900, 9600, 50], ['tunnel', 10000, 11000, 66]] },
  levels: { spec: { kind: 'panel', panel: LEVELS, look: 'hud', w: 900, h: 560 }, sample: 'ship', make: () => levelSteps('ship.hull', (x) => ({ 'ship.fuel.hydrogen': 1 - x })), windows: [['up', 1200, 2000, 40], ['danger', 2500, 3400, 60], ['ends', 3900, 5400, 60], ['quick', 7000, 10200, 60]] },
  hit: { spec: { kind: 'panel', panel: panelOf([{ kind: 'shield', at: [0, 0, 12, 24], signal: 'ship.shield.faces', total: true }, { kind: 'ship', at: [12, 0, 12, 24], signal: 'ship.shield.faces' }]), look: 'hud', w: 640, h: 360 }, sample: 'ship', make: hitSteps, windows: [['hit', 1150, 1750, 50], ['burst', 2550, 3250, 50]] },
  // "Flash on a hit" of a bar, an arc and levels: the hull loses a third, then goes critical.
  'hit-bars': { spec: { kind: 'panel', panel: panelOf([{ kind: 'gauge', at: [0, 0, 12, 24], signal: 'ship.hull', label: 'Hull', sweep: 240, tones, hit: true }, { kind: 'bar', at: [12, 0, 12, 8], signal: 'ship.hull', label: 'Hull', tones, hit: true }, { kind: 'levels', at: [12, 8, 12, 16], style: 'nested', items: [{ signal: 'ship.hull', label: 'Hull', tones }], hit: true }]), look: 'hud', w: 640, h: 360 }, sample: 'ship', make: () => ({ steps: [[400, 0.9, 'full'], [1200, 0.6, 'hit'], [2600, 0.2, 'critical'], [4200, 0.9, 'repaired']].map(([at, v, mark]) => ({ at, set: { 'ship.hull': v }, mark })), until: 5600 }), windows: [['hit', 1150, 1950, 50], ['critical', 2550, 3350, 50]] },
  radar: { spec: { kind: 'panel', panel: 'builtin-nav-radar', look: 'hud', w: 480, h: 480 }, sample: 'ship', make: radarSteps, windows: [['turn', 1250, 2250, 40], ['hair', 3500, 4300, 100]] },
  rows: { spec: { kind: 'panel', panel: ROWS, look: 'hud', w: 300, h: 160 }, sample: 'ship', make: () => levelSteps('ship.hull', (x) => ({ 'ship.fuel.hydrogen': 1 - x, 'ship.fuel.quantum': x / 2 })), windows: [['steps', 1200, 5400, 100]] },
  team: { spec: { kind: 'panel', panel: panelOf([{ kind: 'party', at: [0, 0, 24, 24], size: 'full' }]), look: 'hud', w: 520, h: 520 }, sample: 'ship', team: true, make: () => { const l = levelSteps('x'); return { steps: l.steps.map((s) => ({ at: s.at, member: ['Test Pilot', { hull: s.set.x, health: s.set.x, shield: 1 - s.set.x }], mark: s.mark })), until: l.until }; }, windows: [['steps', 1200, 5400, 100], ['quick', 7000, 10200, 60]] },
  alerts: { spec: { kind: 'panel', panel: ALERTS, look: 'hud', w: 720, h: 420 }, sample: 'combat', patch: calm, make: alertSteps, windows: [['swap', 700, 2700, 80], ['pulse', 2700, 7600, 250], ['settle', 7500, 12000, 250]] },
  wheel: { spec: { kind: 'panel', panel: WHEEL, look: 'starorg', w: 440, h: 460, controls: true, input: 'pointer' }, sample: 'ship', make: wheelSteps, windows: [['point', 1100, 2000, 40], ['press', 2350, 3100, 25], ['lit', 3300, 4000, 40], ['hub', 4100, 7400, 150]] },
  overlay: { spec: { kind: 'overlay', w: 720, h: 420 }, sample: null, extra: { meters: [{ label: 'Hull', value: 0.5, low: 0.25, kind: 'hull' }, { label: 'Hydrogen', value: 0.5, low: 0.15, kind: 'tank' }, { label: 'Quantum', value: 0.5, low: 0.15, kind: 'tank' }], faces: [0.8, 0.6, 0.6, 0.7] }, make: overlaySteps, windows: [['in', 800, 3200, 80], ['meters', 3200, 5600, 80], ['leave', 5600, 10400, 250]] },
};

// ---- What the frames say.
function between(frames, from, to) {
  return frames.filter((f) => f.t >= from && f.t < to);
}
function calls(frames, from, to) {
  const fs = between(frames, from, to);
  return fs.length < 2 ? 0 : fs.at(-1).calls - fs[0].calls;
}
function analyse(name, mode, r) {
  const lines = [];
  const bad = (cond, text) => lines.push(`${cond ? 'FAIL' : 'ok  '} ${text}`);
  const { frames, marks } = r;
  const at = (m) => marks.find((x) => x.mark === m)?.at;
  const moving = mode === 'on';
  const infinite = new Set(frames.flatMap((f) => f.anims.filter((a) => a.includes('INFINITE'))));
  bad(infinite.size > 0, `endless animations: ${[...infinite].join(', ') || 'none'}`);
  const last = frames.at(-1);
  bad(last.anims.length > 0, `still running at the end: ${last.anims.join(', ') || 'nothing'}`);
  const seen = new Map();
  for (const f of frames) for (const a of f.anims) seen.set(a, (seen.get(a) ?? 0) + 1);
  lines.push(`     animations seen (frames running): ${[...seen].map(([a, n]) => `${a} ${n}`).join(', ') || 'none'}`);
  // Over the game (`still`) only what moves on its own stands still (the app shell stops the rest, GameOverlayApp.svelte); without motion nothing of the panel's own moves (the harness's stage excepted).
  if (mode === 'reduced' || mode === 'look') bad([...seen.keys()].some((a) => !(a.startsWith('js@') || a.endsWith('@DIV'))), `motion off: no CSS animation or transition runs`);

  // "Flash on a hit": the part just lost is seen in every mode (one each on the arc, the bar and the ring), and goes again.
  if (name === 'hit-bars') {
    const t = at('hit');
    const drawn = between(frames, t, t + 1000).map((f) => (f.lost ?? []).filter((o) => o > 0.3).length);
    bad(Math.max(0, ...drawn) < 3, `the lost part is drawn on ${Math.max(0, ...drawn)} of 3 levels`);
    if (!moving) bad(between(frames, t + 300, t + 900).some((f) => (f.lost ?? []).some((o) => o !== 1)), 'motion off: the lost part stands, it does not fade');
    bad(between(frames, t + 1330, at('critical') - 50).some((f) => f.lost), 'the lost part goes again');
  }

  if (frames.some((f) => f.jump)) {
    const ph = (p) => frames.filter((f) => f.jump?.phase === p);
    const windows = [['off', at('off'), at('idle')], ['idle', at('idle') + 100, at('spooling')], ['spooling', at('spooling') + 100, at('calibrating')], ['ready', at('ready') + 300, at('engage')], ['cooldown', at('cooldown') + 100, at('idle-2')], ['idle-2', at('idle-2') + 100, at('spooling-2')], ['hidden', at('hidden') + 100, at('shown')], ['scrolled away', at('scrolled-away') + 150, at('scrolled-back')]];
    for (const [w, a, b] of windows) bad(calls(frames, a, b) > 0, `frame callbacks while ${w}: ${calls(frames, a, b)}`);
    const live = [['calibrating', at('calibrating') + 100, at('ready')], ['traveling', at('engage') + 1500, at('arriving')], ['arriving', at('arriving'), at('cooldown')]];
    for (const [w, a, b] of live) {
      const n = calls(frames, a, b);
      const fs = between(frames, a, b);
      const ms = fs.length > 1 ? fs.at(-1).ms - fs[0].ms : 0;
      const per = n ? ms / n : 0;
      if (moving) bad(n === 0 || n / ((b - a) / 1000) > 70, `frame callbacks while ${w}: ${n} in ${b - a} ms (${(n / ((b - a) / 1000)).toFixed(1)}/s; the loop asks every frame, draws at most 30), ${per.toFixed(2)} ms each, script + Svelte update`);
      else bad(n > 0, `motion off: frame callbacks while ${w}: ${n}`);
    }
    lines.push(`     longest frame callback: ${r.max} ms`);
    // The trace: never backwards while the calibration rises.
    let back = 0;
    let when = 0;
    for (let i = 1; i < frames.length; i++) {
      const [a, b] = [frames[i - 1].jump, frames[i].jump];
      if (a?.phase === 'calibrating' && b?.phase === 'calibrating' && b.drawn < a.drawn - 0.002 && a.drawn - b.drawn > back) [back, when] = [a.drawn - b.drawn, frames[i].t];
    }
    bad(back > 0, `the outline's trace runs backwards while calibrating by up to ${back.toFixed(3)}${back ? ` (at ${when} ms)` : ''}`);
    const second = frames.filter((f) => f.t >= at('calibrating-2') && f.jump?.phase === 'calibrating');
    bad(second.length && second[0].jump.drawn > 0.3, `second trip: the trace starts at ${second[0]?.jump.drawn} (the calibration is ${(1 / 24) * 0.9})`);
    const flares = frames.filter((f) => f.jump?.flare).length;
    if (moving) bad(!flares, `the flare when ready: ${flares} frames`);
    const eng = frames.filter((f) => f.jump?.engage > 0);
    if (moving) bad(!eng.length || eng.at(-1).t - eng[0].t > 600 || eng[0].t < at('engage'), `the engage's two dots: from ${eng[0]?.t} to ${eng.at(-1)?.t} ms (engage at ${at('engage')})`);
    else bad(eng.length > 0, `motion off: no engage drawn (${eng.length} frames)`);
    // Phases in order, none flickering back.
    const seq = [];
    for (const f of frames) if (f.jump && f.jump.phase !== seq.at(-1)) seq.push(f.jump.phase);
    lines.push(`     phases: ${seq.join(' > ')}`);
    // The tunnel's pace: the loop's frames come evenly.
    const tf = between(frames, at('engage') + 1500, at('arriving'));
    const gaps = [];
    let changed = null;
    for (let i = 1; i < tf.length; i++) {
      if (tf[i].jump.ring === tf[i - 1].jump.ring) continue;
      if (changed !== null) gaps.push(tf[i].t - changed);
      changed = tf[i].t;
    }
    if (moving && gaps.length) {
      gaps.sort((a, b) => a - b);
      lines.push(`     tunnel redraws: ${gaps.length}, gap median ${gaps[gaps.length >> 1]} ms, 95th ${gaps[Math.floor(gaps.length * 0.95)]} ms, max ${gaps.at(-1)} ms`);
    }
    lines.push(`     phase frames: ${['off', 'idle', 'spooling', 'calibrating', 'ready', 'traveling', 'cooldown'].map((p) => `${p} ${ph(p).length}`).join(', ')}`);
  }

  // Fills: inside the track, the cap never stretched, and each move: how long and its biggest jump.
  const keys = [...new Set(frames.flatMap((f) => Object.keys(f.fills ?? {})))];
  for (const k of keys.filter((x) => !x.includes('|'))) {
    const vs = frames.map((f) => f.fills?.[k]).filter((v) => v !== undefined);
    const out = vs.filter((v) => v < -0.01 || v > 1.01);
    bad(out.length > 0, `${k}: leading edge outside the track in ${out.length} frames (${Math.min(...vs)} to ${Math.max(...vs)})`);
    const caps = [...new Set(frames.map((f) => f.fills?.[`${k}|cap`]).filter((v) => v !== undefined))];
    if (caps.length) bad(caps.length > 1, `${k}: cap ${caps.join(' / ')} px`);
  }
  // A move's frames: a slide shows several in-between frames; a snap shows none.
  const moves = [];
  for (const m of marks.filter((x) => x.mark)) {
    const fs = between(frames, m.at, m.at + 400);
    for (const k of keys.filter((x) => !x.includes('|'))) {
      const vs = fs.map((f) => f.fills?.[k]).filter((v) => v !== undefined);
      if (vs.length < 2) continue;
      const span = Math.abs(vs.at(-1) - vs[0]);
      if (span < 0.05) continue;
      let big = 0;
      let mid = 0;
      for (let i = 1; i < vs.length; i++) big = Math.max(big, Math.abs(vs[i] - vs[i - 1]));
      for (const v of vs) if (Math.abs(v - vs[0]) > 0.02 && Math.abs(v - vs.at(-1)) > 0.02) mid++;
      moves.push(`${m.mark} ${k}: ${vs[0]} > ${vs.at(-1)}, ${mid} frames between, biggest step ${big.toFixed(3)}`);
    }
  }
  if (moves.length) lines.push(`     moves:\n       ${moves.join('\n       ')}`);
  // A bipolar bar's halves: each cap on its half's moving edge (the outer end, away from the middle).
  for (const k of keys.filter((x) => x.endsWith('|capside'))) {
    const wrong = frames.filter((f) => f.fills?.[k] === 0).length;
    bad(wrong > 0, `${k.replace('|capside', '')}: the cap is not on the moving edge in ${wrong} frames`);
  }
  // A team bar's cap and an overlay meter's cap against their fill's edge.
  for (const k of keys.filter((x) => x.endsWith('|off'))) {
    let worst = 0;
    let when = 0;
    for (const f of frames) {
      const d = Math.abs(f.fills?.[k] ?? 0);
      if (d > worst) [worst, when] = [d, f.t];
    }
    bad(worst > 0.02, `${k.replace('|off', '')}: the cap off its fill's edge by up to ${worst.toFixed(3)} of the track${worst ? ` (at ${when} ms)` : ''}`);
  }
  // A gauge's pip against its arc (sweep 240: -120 to 120 degrees; a 270 ring in the levels).
  const gs = frames.filter((f) => f.gauges);
  if (gs.length) {
    let worst = 0;
    let when = 0;
    for (const f of gs) {
      const g = f.gauges[0];
      if (g.pip === null || g.arc === null) continue;
      const pipLevel = (g.pip + 120) / 240;
      if (Math.abs(pipLevel - g.arc) > worst) [worst, when] = [Math.abs(pipLevel - g.arc), f.t];
    }
    bad(worst > 0.02, `gauge pip off its arc's end by up to ${worst.toFixed(3)} of the sweep (at ${when} ms)`);
    const vanish = marks.filter((m) => m.mark === '0%').map((m) => between(frames, m.at - 20, m.at + 300).map((f) => f.gauges[0].arc));
    if (vanish.length) lines.push(`     gauge to 0 %: arc ${vanish[0].map((v) => (v === null ? '-' : v)).join(' ')}`);
  }
  // A dial's needle: never the long way, never past its ends.
  const ns = frames.filter((f) => f.needles);
  if (ns.length) {
    const a = ns.map((f) => f.needles[0]);
    bad(a.some((x) => x < -135.5 || x > 135.5), `dial needle past its ends: ${Math.min(...a)} to ${Math.max(...a)}`);
    let wrong = 0;
    for (const m of marks.filter((x) => x.mark)) {
      const fs = between(ns, m.at, m.at + 400).map((f) => f.needles[0]);
      if (fs.length < 3) continue;
      const dir = Math.sign(fs.at(-1) - fs[0]);
      for (let i = 1; i < fs.length; i++) if (Math.sign(fs[i] - fs[i - 1]) === -dir && Math.abs(fs[i] - fs[i - 1]) > 0.5) wrong++;
    }
    bad(wrong > 0, `dial needle turning against its way in ${wrong} frames`);
  }
  return lines.join('\n');
}

// ---- Contact sheets: the screencast's frames at even times, on a page of their own.
async function sheet(browserWs, file, title, shots, crop) {
  // Each frame at most 380 px wide (cut to `crop`, the part worth seeing), five to a row.
  const [cx, cy, cw, ch] = crop ?? [0, 0, shots[0].w, shots[0].h];
  const k = Math.min(1, 380 / cw);
  const cells = shots.map((s) => `<figure><div style="width:${Math.round(cw * k)}px;height:${Math.round(ch * k)}px;overflow:hidden"><img src="data:image/jpeg;base64,${s.data}" style="width:${Math.round(s.w * k)}px;margin:${-Math.round(cy * k)}px 0 0 ${-Math.round(cx * k)}px"></div><figcaption>${s.label}</figcaption></figure>`).join('');
  const w = Math.min(5, shots.length) * (Math.round(cw * k) + 8) + 24;
  const html = `<!doctype html><body style="margin:0;background:#202329;color:#d7dde5;font:600 12px sans-serif"><div style="padding:12px;width:${w}px;box-sizing:border-box"><h1 style="font-size:15px;margin:0 0 8px">${title}</h1><div style="display:flex;flex-wrap:wrap;gap:8px">${cells}</div></div><style>figure{margin:0}img{display:block}figcaption{padding:2px 0}</style></body>`;
  const page = await connect(browserWs, 'about:blank');
  const { frameTree } = await page.send('Page.getFrameTree');
  await page.send('Page.setDocumentContent', { frameId: frameTree.frame.id, html });
  await page.send('Emulation.setDeviceMetricsOverride', { width: w, height: 800, deviceScaleFactor: 1, mobile: false });
  await new Promise((r) => setTimeout(r, 300));
  const h = await page.run('document.body.firstElementChild.getBoundingClientRect().height');
  await page.send('Emulation.setDeviceMetricsOverride', { width: w, height: Math.ceil(h), deviceScaleFactor: 1, mobile: false });
  const shot = await page.send('Page.captureScreenshot', { format: 'png', clip: { x: 0, y: 0, width: w, height: Math.ceil(h), scale: 1 } });
  writeFileSync(file, Buffer.from(shot.data, 'base64'));
  page.close();
}

(async () => {
  const out = resolve(args.out);
  mkdirSync(out, { recursive: true });
  const profile = mkdtempSync(join(tmpdir(), 'render-motion-'));
  let server, chrome;
  let code = 0;
  try {
    const { createServer } = await import('vite');
    server = await createServer({ root: app, configFile: join(app, 'vite.config.ts'), cacheDir: join(profile, 'vite'), logLevel: 'error', server: { port: 0, strictPort: false, host: '127.0.0.1', hmr: false, watch: null } });
    await server.listen();
    const port = server.httpServer.address().port;
    chrome = await launch(join(profile, 'chrome'));
    const names = list(args.only).length ? list(args.only) : Object.keys(SCENARIOS);
    for (const n of names) if (!SCENARIOS[n]) throw new Error(`no scenario "${n}"`);
    const every = Number(args.every) || 80;
    const reports = [];
    for (const mode of list(args.modes)) {
      for (const n of names) {
        const sc = SCENARIOS[n];
        const page = await connect(chrome.ws, `http://127.0.0.1:${port}/scripts/render/motion.html`);
        await page.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-reduced-motion', value: mode === 'reduced' ? 'reduce' : 'no-preference' }] });
        for (let i = 0; !(await page.run('window.ready === true')); i++) {
          if (i > 600) throw new Error(`the page did not start: ${page.errors.join('; ')}`);
          await new Promise((r) => setTimeout(r, 100));
        }
        const spec = { ...sc.spec, ...(mode === 'look' ? (sc.spec.kind === 'overlay' ? { anim: 'off' } : { lookStill: true }) : {}), ...(mode === 'still' ? (sc.spec.kind === 'overlay' ? { anim: 'off' } : { game: 'live' }) : {}) };
        await page.send('Emulation.setDeviceMetricsOverride', { width: spec.w + 16, height: spec.h + 16, deviceScaleFactor: 1, mobile: false });
        const size = await page.run(`window.mountStage(${JSON.stringify(spec)}, ${JSON.stringify(sc.sample)}, ${JSON.stringify(sc.patch ?? {})}, ${JSON.stringify({ ...(sc.extra ?? {}), team: !!sc.team })})`);
        const shots = [];
        page.on('Page.screencastFrame', (p) => {
          shots.push({ at: p.metadata.timestamp * 1000, data: p.data });
          page.send('Page.screencastFrameAck', { sessionId: p.sessionId });
        });
        await page.send('Page.startScreencast', { format: 'jpeg', quality: 88, maxWidth: size.w, maxHeight: size.h, everyNthFrame: 1 });
        const { steps, until } = sc.make();
        // A real pointer: moved and pressed from here, at its step's time (the page plays the rest).
        // A string as page code: JSON, with the characters that could end a script or a line escaped.
        const lit = (v) => JSON.stringify(String(v)).replace(/[<>\/\u2028\u2029]/g, (c) => '\\u' + c.charCodeAt(0).toString(16).padStart(4, '0'));
        const where = async (sel) => (sel ? await page.run(`(() => { const r = document.querySelector(${lit(sel)}).getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; })()`) : [spec.w + 12, spec.h + 12]);
        const mouse = [];
        for (const st of steps.filter((x) => x.pointer)) {
          const p = st.pointer;
          const [x, y] = await where(p.move !== undefined ? p.move : (p.down ?? p.up));
          const type = p.down ? 'mousePressed' : p.up ? 'mouseReleased' : 'mouseMoved';
          mouse.push({ at: st.at, params: { type, x, y, button: type === 'mouseMoved' ? 'none' : 'left', buttons: type === 'mousePressed' ? 1 : 0, clickCount: type === 'mouseMoved' ? 0 : 1 } });
        }
        const timers = mouse.map((m) => setTimeout(() => page.send('Input.dispatchMouseEvent', m.params), m.at));
        const r = await page.run(`window.runTimeline(${JSON.stringify(steps.map(({ pointer: _p, ...x }) => x))}, ${until})`);
        timers.forEach(clearTimeout);
        await page.send('Page.stopScreencast');
        const dir = join(out, `${n}-${mode}`);
        mkdirSync(dir, { recursive: true });
        writeFileSync(join(dir, 'frames.json'), JSON.stringify(r));
        const report = `== ${n} (${mode})\n${analyse(n, mode, r)}${page.errors.length ? `\nFAIL page errors: ${page.errors.join('; ')}` : ''}`;
        writeFileSync(join(dir, 'report.txt'), report + '\n');
        reports.push(report);
        if (/^FAIL/m.test(report)) code = 1;
        for (const [wname, from, to, step] of sc.windows ?? []) {
          const picks = [];
          for (let t = from; t <= to; t += step ?? every) {
            const want = r.epoch + t;
            const s = shots.filter((x) => x.at <= want).at(-1);
            if (!s) continue;
            const mk = r.marks.filter((m) => m.mark && m.at <= t).at(-1);
            picks.push({ data: s.data, w: size.w, label: `${t} ms${mk ? ` (${mk.mark} +${t - mk.at})` : ''}` });
          }
          if (picks.length) {
            const f = join(dir, `sheet-${wname}.png`);
            await sheet(chrome.ws, f, `${n} ${mode}: ${wname}`, picks, sc.crop);
            console.log(f);
          }
        }
        page.close();
      }
    }
    console.log(reports.join('\n\n'));
  } catch (e) {
    console.error(e.stack ?? e);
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
