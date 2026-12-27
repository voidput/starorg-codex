// Writes crates/starorg-core/tests/fixtures/timers-plugin.json: what the owner's Stream Deck plugin
// (cztimer-opendeck, MIT, same author) says over two full hangar cycles and two vault cycles, so the
// Rust port (crates/starorg-core/src/timers.rs) is checked against it.
//
//   node scripts/timers-fixture.cjs <path to the cztimer-opendeck checkout>
//
// The plugin is only loaded, never started: no socket, no request, its state goes to a temp folder.
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');

const root = process.argv[2];
if (!root) {
  console.error('usage: node scripts/timers-fixture.cjs <cztimer-opendeck checkout>');
  process.exit(2);
}
const state = fs.mkdtempSync(path.join(os.tmpdir(), 'timers-fixture-'));
process.env.CZTIMER_STATE_DIR = state;
process.env.CZTIMER_NOTIFY_CMD = '/nonexistent';
const plugin = require(path.resolve(root, 'systems.garcia.cztimer.sdPlugin/plugin.js'));

const cfg = { ...plugin.BUILTIN };
const { initialOpenTime: t0, openDuration: open, closeDuration: close } = cfg;
const cycle = open + close;
const LETTER = { green: 'G', red: 'R', off: '-' };

/** Every minute, and either side of every moment a light or a door changes. */
const times = new Set();
for (let t = 0; t <= 2 * cycle; t += 60_000) times.add(t);
for (const c of [0, cycle]) for (const b of [0, open, ...plugin.boundaries(open, close)]) for (const d of [-1, 0, 1]) times.add(c + b + d);

const row = (t, offset) => {
  const now = t0 + t;
  const p = plugin.phaseAt(now, cfg, offset);
  return [t, p.online ? 1 : 0, p.leds.map((l) => LETTER[l]).join(''), p.remaining, p.cycle, [0, 1, 2, 3, 4].map((i) => plugin.nextLightChange(now, i, cfg, offset))];
};
const hangar = [...times].sort((a, b) => a - b).map((t) => row(t, 0));
const shifted = [-5550, -61, 37, 5550].flatMap((offset) => [0, 3_333_333, 9_876_543].map((t) => [offset, ...row(t, offset)]));

const sync = [];
for (let t = -cycle; t <= cycle; t += 777_777) {
  for (const phase of ['open', 'closed']) {
    Object.assign(plugin.sync, { config: { ...cfg }, offsetSec: 0 });
    sync.push([t, phase, plugin.syncToPhase(phase, t0 + t)]);
  }
}

const vault = [];
const at = t0;
for (let t = 0; t <= 2 * plugin.VAULT_CYCLE; t += 30_000) {
  for (const d of [-1, 0, 1]) {
    if (t + d < 0) continue;
    const p = plugin.KINDS.vault.phase({ syncAt: at }, at + t + d);
    vault.push([t + d, p.open ? 1 : 0, p.remaining]);
  }
}
const presets = Object.entries(plugin.CZ_PRESETS).filter(([id]) => id !== 'custom').map(([id, p]) => [id, p.name, p.min, p.mine ? 1 : 0]);

const lines = (rows) => `[\n${rows.map((r) => `    ${JSON.stringify(r)}`).join(',\n')}\n  ]`;
const out = path.join(__dirname, '../crates/starorg-core/tests/fixtures/timers-plugin.json');
fs.writeFileSync(
  out,
  `{
  "about": "cztimer-opendeck's own answers (scripts/timers-fixture.cjs). hangar: [ms into the first cycle, open, lights 1 to 5, ms left, cycle number, ms to each light's next change]; shifted: the same after an offset in seconds; sync: [ms, phase seen, offset in seconds]; vault: [ms since it was seen opening, open, ms left]; presets: [id, name, minutes, implodes].",
  "config": ${JSON.stringify(cfg)},
  "max_offset": ${plugin.MAX_OFFSET},
  "hangar": ${lines(hangar)},
  "shifted": ${lines(shifted)},
  "sync": ${lines(sync)},
  "vault": ${lines(vault)},
  "presets": ${lines(presets)}
}
`,
);
fs.rmSync(state, { recursive: true, force: true });
console.log(`${out}: ${hangar.length} hangar, ${shifted.length} shifted, ${sync.length} sync, ${vault.length} vault`);
process.exit(0);
