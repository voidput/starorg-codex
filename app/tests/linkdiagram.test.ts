// The standby's link diagram (src/lib/linkDiagram.ts, LinkDiagram.svelte): every page phase,
// paired-page state and `lan_note` maps to one drawing (or none), the table in the file's doc
// is the code's, and the diagram is decorative. Synthetic values only. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { LINK_DIAGRAM, linkDiagram, linkReason, type LinkReason } from '../src/lib/linkDiagram.ts';
import { LAN_NOTES } from '../src/lib/remote/view.ts';
import type { PagePhase } from '../src/lib/telemetry.ts';

const PHASES: PagePhase[] = ['starting', 'stopped', 'waiting', 'connecting', 'refused', 'no_passphrase', 'unreachable', 'no_schema', 'no_frames', 'replay_loading', 'on_foot', 'in_ship'];

test('link diagram: every page phase has a row, on the display window and on a device', () => {
  for (const phase of PHASES) {
    for (const device of [false, true]) {
      const r = linkReason({ phase, device, ready: true });
      assert.ok(r && r in LINK_DIAGRAM, `${phase} (device ${device}) -> ${r}`);
    }
  }
  // Live data, a recording loading: no diagram.
  for (const phase of ['on_foot', 'in_ship', 'replay_loading'] as const) assert.equal(linkDiagram({ phase }), null);
});

test("link diagram: the PC's lan_note on a device's stopped standby", () => {
  for (const note of Object.keys(LAN_NOTES)) {
    const r = linkReason({ phase: 'stopped', device: true, note });
    assert.equal(r, `note_${note}`);
    // The type's known keys are LAN_NOTES' keys.
    assert.ok(['no_line', 'start_failed'].includes(note), note);
    assert.deepEqual(LINK_DIAGRAM[r as LinkReason], { app: 'filled', game: 'hollow', line: 'broken' });
  }
  // No note (or one this page does not know): the PC starts it by itself.
  assert.equal(linkReason({ phase: 'stopped', device: true, note: null }), 'stopped_device');
  assert.equal(linkReason({ phase: 'stopped', device: true, note: 'later_reason' }), 'stopped_device');
  assert.equal(linkDiagram({ phase: 'stopped', device: true })?.line, 'dashed');
  // The display window: Start offered, nothing comes by itself.
  assert.equal(linkDiagram({ phase: 'stopped' })?.line, 'broken');
});

test('link diagram: the three reasons drawn apart (no stream, PC unreachable, removed)', () => {
  // The app answers, no game stream yet: the app there, the game not, the line being made.
  assert.deepEqual(linkDiagram({ phase: 'waiting' }), { app: 'filled', game: 'hollow', line: 'dashed' });
  // The PC cannot be reached (a device): the app hollow, the line broken; first connect dashed.
  assert.deepEqual(linkDiagram({ phase: 'no_frames', device: true, lost: true }), { app: 'hollow', game: 'hollow', line: 'broken' });
  assert.deepEqual(linkDiagram({ phase: null, device: true, ready: false }), { app: 'hollow', game: 'hollow', line: 'dashed' });
  // Removed on the PC: its own screen, no diagram (and it wins over lost).
  assert.equal(linkDiagram({ phase: 'waiting', device: true, removed: true, lost: true }), null);
  // Up: both there, solid.
  assert.deepEqual(linkDiagram({ phase: 'no_frames' }), { app: 'filled', game: 'filled', line: 'solid' });
  // The game answered but refused: both there, broken.
  assert.deepEqual(linkDiagram({ phase: 'refused' }), { app: 'filled', game: 'filled', line: 'broken' });
  // Waiting with the USER.cfg line missing: no stream will come, so broken, not dashed.
  assert.deepEqual(linkDiagram({ phase: 'waiting', lineMissing: true }), { app: 'filled', game: 'hollow', line: 'broken' });
  assert.equal(linkDiagram({ phase: 'waiting', lineMissing: false })?.line, 'dashed');
  // Only waiting: the other phases keep their own drawing.
  assert.equal(linkDiagram({ phase: 'no_frames', lineMissing: true })?.line, 'solid');
  // The display window never reads as a device's lost PC.
  assert.equal(linkReason({ phase: 'waiting', ready: false }), 'waiting');
});

test("link diagram: the doc's table is the code's", () => {
  const src = readFileSync(new URL('../src/lib/linkDiagram.ts', import.meta.url), 'utf8');
  const rows = [...src.matchAll(/^ \* \| ([a-z_, ]+?)\s*\|[^|]*\| (hollow|filled|none)\s*\|\s*(hollow|filled)?\s*\|\s*(solid|dashed|broken)?\s*\|$/gm)];
  const seen = new Set<string>();
  for (const [, names, app, game, line] of rows) {
    for (const n of names.split(',').map((x) => x.trim())) {
      seen.add(n);
      const want = app === 'none' ? null : { app, game, line };
      assert.deepEqual(LINK_DIAGRAM[n as LinkReason], want, n);
    }
  }
  assert.deepEqual([...seen].sort(), Object.keys(LINK_DIAGRAM).sort());
});

test('link diagram: decorative, quiet, nothing moves', () => {
  const src = readFileSync(new URL('../src/components/telemetry/LinkDiagram.svelte', import.meta.url), 'utf8');
  assert.match(src, /aria-hidden="true"/);
  assert.doesNotMatch(src, /animate|animation|transition/);
  // Broken has its ×, and every line is one width (a state change moves nothing).
  assert.match(src, /ld-broken[\s\S]*<svg[\s\S]*M1\.5 1\.5l5 5M6\.5 1\.5l-5 5/);
  const widths = [...src.matchAll(/compact \? '(w-\d+)' : '(w-\d+)'/g)].map((m) => `${m[1]}/${m[2]}`);
  assert.equal(widths.length, 2);
  assert.equal(new Set(widths).size, 1);
});
