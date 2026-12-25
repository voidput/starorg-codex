// The alert edge frame (src/lib/alertFrame.ts, AlertFrame.svelte): a finite blink by severity,
// none under reduced motion (steady for the same time), a stronger alert restarts it, a lesser
// one leaves it, and it follows fired alerts (each with its own number), never frames. The
// component's CSS is read too: fixed, no pointer events, below dialogs, a finite iteration
// count. Synthetic values only. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { FRAME_PULSES, FRAME_SHOW_MS, NOW_SHOW_MS, PULSE_STEP_MS, SEVERITY_WORD, frameMotion, nextFrame, nextNow, topFired } from '../src/lib/alertFrame.ts';

const fired = (rule: string, severity: 'info' | 'warn' | 'critical', sound_only = false) => ({ rule, severity, sound_only, text: `${rule} words` });

test('alert frame: the blink is finite and maps by severity (8, 4, 2 steps of 200 ms)', () => {
  assert.deepEqual(FRAME_PULSES, { critical: 8, warn: 4, info: 2 });
  assert.equal(PULSE_STEP_MS, 200);
  // A blink (bright + dim) of 334 ms or more: at most 3 flashes a second (WCAG 2.3.1).
  assert.ok(2 * PULSE_STEP_MS >= 334);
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
  assert.deepEqual(topFired([fired('a', 'info'), fired('b', 'critical'), fired('c', 'warn'), fired('d', 'critical')]), { rule: 'b', severity: 'critical', text: 'b words' });
  assert.equal(topFired([fired('event:hit', 'critical', true)]), null);
  assert.equal(topFired([]), null);
  assert.equal(topFired(null as unknown as []), null);
});

test('alert frame: a stronger alert restarts it, a lesser one leaves it, it goes when its time is up', () => {
  const w = nextFrame(null, { seq: 1, rule: 'fuel', severity: 'warn' }, 1000);
  assert.deepEqual(w, { seq: 1, rule: 'fuel', severity: 'warn', start: 1000, delayMs: 0, until: 1000 + FRAME_SHOW_MS.warn });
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

test('alert frame: a burst of restarts never puts more than 3 bright starts in a second', () => {
  const cycle = 2 * PULSE_STEP_MS;
  // Bright starts played: each frame's, up to when the next one replaced it (its element goes).
  const onsets = (times: number[], sev: (i: number) => 'critical' | 'warn' | 'info') => {
    const out: number[] = [];
    let cur: ReturnType<typeof nextFrame> = null;
    let seq = 0;
    for (let i = 0; i <= times.length; i++) {
      const t = i < times.length ? times[i] : Number.POSITIVE_INFINITY;
      const next = i < times.length ? nextFrame(cur, { seq: ++seq, rule: 'r', severity: sev(i) }, t) : null;
      if (cur && next !== cur) for (let k = 0; k < FRAME_PULSES[cur.severity] / 2; k++) if (cur.start + k * cycle < t) out.push(cur.start + k * cycle);
      if (next !== cur && next) cur = next;
    }
    return out.sort((a, b) => a - b);
  };
  const worst = (o: number[]) => Math.max(0, ...o.map((a) => o.filter((b) => b >= a && b < a + 1000).length));
  // Critical every 50, 130, 250, 333 ms (faster than any cooldown, as a worst case).
  for (const gap of [50, 130, 250, 333, 401]) {
    const times = Array.from({ length: 20 }, (_, i) => 1000 + i * gap);
    const o = onsets(times, () => 'critical');
    assert.ok(worst(o) <= 3, `gap ${gap}: ${worst(o)}`);
    for (let i = 1; i < o.length; i++) assert.ok(o[i] - o[i - 1] >= cycle, `gap ${gap}: ${o[i - 1]} -> ${o[i]}`);
  }
  // Rising severities in a burst: the same.
  assert.ok(worst(onsets([0, 30, 60, 90, 500, 520], (i) => (['info', 'warn', 'critical', 'critical', 'critical', 'critical'] as const)[i])) <= 3);
  // Inside the window the new blink waits; outside it starts at once.
  const a = nextFrame(null, { seq: 1, rule: 'a', severity: 'critical' }, 0)!;
  const b = nextFrame(a, { seq: 2, rule: 'b', severity: 'critical' }, 100)!;
  assert.deepEqual([b.start, b.delayMs, b.until], [cycle, cycle - 100, cycle + FRAME_SHOW_MS.critical]);
  const c = nextFrame(a, { seq: 2, rule: 'b', severity: 'critical' }, 5000)!;
  assert.deepEqual([c.start, c.delayMs], [5000, 0]);
});

test('alert frame: fixed, inert, below dialogs, finite iterations, still under reduced motion', () => {
  const src = readFileSync(new URL('../src/components/telemetry/AlertFrame.svelte', import.meta.url), 'utf8');
  assert.match(src, /position: fixed;/);
  assert.match(src, /pointer-events: none;/);
  assert.match(src, /z-index: 40;/);
  assert.match(src, /aria-hidden="true"/);
  assert.match(src, /border: 5px solid var\(--af-c\)/);
  assert.doesNotMatch(src, /infinite/);
  assert.match(src, /animation: af-blink var\(--af-cycle\) linear var\(--af-delay\) var\(--af-n\);/);
  // The dim step is clearly dimmer than bright; the hold is 80 % (3.5:1 or more in every theme).
  assert.match(src, /50%,\s*100% \{\s*opacity: 0\.35;/);
  assert.match(src, /\.af \{[^}]*opacity: 0\.8;/);
  assert.match(src, /prefers-reduced-motion: reduce\)[\s\S]*animation: none/);
  // Its timer clears it outright (a timer firing a little early must not leave it on).
  assert.match(src, /setTimeout\(\(\) => \{\s*if \(shown\?\.until === until\) shown = null;\s*\}/);
  // The app's status tokens, by severity.
  assert.match(src, /critical: 'var\(--color-destructive\)', warn: 'var\(--color-warning\)', info: 'var\(--color-info\)'/);
  // Dialogs and toasts are z-50: the frame stays under them.
  const dialog = readFileSync(new URL('../src/components/ui/dialog/dialog-content.svelte', import.meta.url), 'utf8');
  assert.match(dialog, /\bz-50\b/);
});

const now = (seq: number, severity: 'info' | 'warn' | 'critical', at: number, text = `alert ${seq}`) => ({ seq, rule: 'r', severity, text, at });

test('alert in words: 6, 4 and 3 s, newer or more severe replaces, a lesser one does not', () => {
  assert.deepEqual(NOW_SHOW_MS, { critical: 6000, warn: 4000, info: 3000 });
  assert.equal(new Set(Object.values(SEVERITY_WORD)).size, 3);
  const w = nextNow(null, now(1, 'warn', 1000), 1000);
  assert.deepEqual(w, { seq: 1, severity: 'warn', text: 'alert 1', until: 5000 });
  assert.equal(nextNow(w, now(2, 'warn', 2000), 2000)?.text, 'alert 2');
  const c = nextNow(w, now(3, 'critical', 2000), 2000);
  assert.equal(c?.until, 8000);
  assert.equal(nextNow(c, now(4, 'info', 3000), 3000), c);
  assert.equal(nextNow(c, now(3, 'critical', 2000), 7999), c, 'the same alert again restarts nothing');
  assert.equal(nextNow(c, now(4, 'info', 7990), 8000)?.severity, 'info');
  assert.equal(nextNow(c, null, 8000), null);
});

test('alert in words: a page opened since does not show an old alert, nor one without words', () => {
  assert.equal(nextNow(null, now(1, 'critical', 1000), 7000), null);
  assert.equal(nextNow(null, now(1, 'warn', 1000, ''), 1000), null);
  assert.equal(nextNow(null, null, 1000), null);
});

test('alert in words: only the line takes taps, and it is mounted where toasts are not seen', () => {
  const src = (p: string) => readFileSync(new URL(`../src/${p}`, import.meta.url), 'utf8');
  const c = src('components/telemetry/AlertNow.svelte');
  assert.match(c, /class="pointer-events-none fixed/);
  assert.match(c, /settled && 'pointer-events-auto'/);
  assert.match(c, /SEVERITY_WORD\[shown\.severity\]/);
  for (const p of ['DisplayApp.svelte', 'RemoteApp.svelte', 'components/screens/CockpitViewScreen.svelte']) assert.match(src(p), /<AlertNow fire=/, p);
});
