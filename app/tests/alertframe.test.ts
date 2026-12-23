// The alert edge frame (src/lib/alertFrame.ts, AlertFrame.svelte): a finite blink by severity,
// none under reduced motion (steady for the same time), a stronger alert restarts it, a lesser
// one leaves it, and it follows fired alerts (each with its own number), never frames. The
// component's CSS is read too: fixed, no pointer events, below dialogs, a finite iteration
// count. Synthetic values only. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { FRAME_PULSES, FRAME_SHOW_MS, PULSE_STEP_MS, frameMotion, nextFrame, topFired } from '../src/lib/alertFrame.ts';

const fired = (rule: string, severity: 'info' | 'warn' | 'critical', sound_only = false) => ({ rule, severity, sound_only });

test('alert frame: the blink is finite and maps by severity (8, 4, 2 steps of 170 ms)', () => {
  assert.deepEqual(FRAME_PULSES, { critical: 8, warn: 4, info: 2 });
  assert.equal(PULSE_STEP_MS, 170);
  for (const s of ['critical', 'warn', 'info'] as const) {
    const m = frameMotion(s, false);
    assert.ok(Number.isFinite(m.pulses) && m.pulses > 0, s);
    assert.equal(m.pulses % 2, 0, `${s}: whole bright+dim cycles`);
    // The blink ends well before the frame goes.
    assert.ok(m.pulses * m.stepMs < m.showMs, s);
  }
  assert.ok(frameMotion('critical', false).pulses > frameMotion('warn', false).pulses);
  assert.ok(frameMotion('warn', false).pulses > frameMotion('info', false).pulses);
});

test('alert frame: reduced motion shows it steady for the same time', () => {
  for (const s of ['critical', 'warn', 'info'] as const) {
    const m = frameMotion(s, true);
    assert.equal(m.pulses, 0, s);
    assert.equal(m.showMs, FRAME_SHOW_MS[s]);
    assert.equal(m.showMs, frameMotion(s, false).showMs);
  }
});

test('alert frame: the most severe alert of an event; sound-only ones have none', () => {
  assert.deepEqual(topFired([fired('a', 'info'), fired('b', 'critical'), fired('c', 'warn'), fired('d', 'critical')]), { rule: 'b', severity: 'critical' });
  assert.equal(topFired([fired('event:hit', 'critical', true)]), null);
  assert.equal(topFired([]), null);
  assert.equal(topFired(null as unknown as []), null);
});

test('alert frame: a stronger alert restarts it, a lesser one leaves it, it goes when its time is up', () => {
  const w = nextFrame(null, { seq: 1, rule: 'fuel', severity: 'warn' }, 1000);
  assert.deepEqual(w, { seq: 1, rule: 'fuel', severity: 'warn', until: 1000 + FRAME_SHOW_MS.warn });
  // Critical over a warning: restarts in its colour.
  const c = nextFrame(w, { seq: 2, rule: 'shields', severity: 'critical' }, 2000);
  assert.equal(c?.severity, 'critical');
  assert.equal(c?.until, 2000 + FRAME_SHOW_MS.critical);
  // An info while the critical shows: kept as it is.
  assert.deepEqual(nextFrame(c, { seq: 3, rule: 'qt', severity: 'info' }, 3000), c);
  // The same fire handed over again (a re-render): nothing restarts.
  assert.deepEqual(nextFrame(c, { seq: 2, rule: 'shields', severity: 'critical' }, 4000), c);
  // Its time up: gone, and a lesser one may show again.
  assert.equal(nextFrame(c, null, c!.until), null);
  assert.equal(nextFrame(c, { seq: 4, rule: 'qt', severity: 'info' }, c!.until)?.severity, 'info');
});

test('alert frame: the same alert again restarts it only when it fires again (its own cooldown)', () => {
  // Frames carrying no new alert hand over the same fire: one frame start, not one per frame.
  let f = nextFrame(null, { seq: 1, rule: 'hull', severity: 'critical' }, 0);
  const first = f;
  for (let t = 100; t < 5000; t += 100) f = nextFrame(f, { seq: 1, rule: 'hull', severity: 'critical' }, t);
  assert.deepEqual(f, first);
  // The PC's rule fires it again after its cooldown: a new number, a fresh frame.
  f = nextFrame(f, { seq: 2, rule: 'hull', severity: 'critical' }, 5000);
  assert.equal(f?.until, 5000 + FRAME_SHOW_MS.critical);
});

test('alert frame: fixed, inert, below dialogs, finite iterations, still under reduced motion', () => {
  const src = readFileSync(new URL('../src/components/telemetry/AlertFrame.svelte', import.meta.url), 'utf8');
  assert.match(src, /position: fixed;/);
  assert.match(src, /pointer-events: none;/);
  assert.match(src, /z-index: 40;/);
  assert.match(src, /aria-hidden="true"/);
  assert.match(src, /border: 5px solid var\(--af-c\)/);
  assert.doesNotMatch(src, /infinite/);
  assert.match(src, /animation: af-blink var\(--af-cycle\) linear var\(--af-n\);/);
  assert.match(src, /prefers-reduced-motion: reduce\)[\s\S]*animation: none/);
  // The app's status tokens, by severity.
  assert.match(src, /critical: 'var\(--color-destructive\)', warn: 'var\(--color-warning\)', info: 'var\(--color-info\)'/);
  // Dialogs and toasts are z-50: the frame stays under them.
  const dialog = readFileSync(new URL('../src/components/ui/dialog/dialog-content.svelte', import.meta.url), 'utf8');
  assert.match(dialog, /\bz-50\b/);
});
