// The Alert sounds element: On, Critical only, Off for this PC's alert sounds (lib/designer/soundMode.ts).
// Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { SOUND_MODES, SOUND_MODE_LABEL, soundModeOf } from '../src/lib/designer/soundMode.ts';
import { actionsOf, parsePanel, signalsOf, type Panel } from '../src/lib/designer/panel.ts';
import { BUILTIN_PANELS } from '../src/lib/designer/builtins/index.ts';
import type { TelemetryAlertSettings } from '../src/lib/contract/telemetry.ts';

const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8')) as { telemetry_alerts: { settings: TelemetryAlertSettings } };
const s = (notifications: TelemetryAlertSettings['notifications'], muted: boolean, critical_only: boolean) => ({ notifications, sounds: { ...samples.telemetry_alerts.settings.sounds, muted, critical_only } });

test('what is heard now: On, Critical only, Off', () => {
  assert.deepEqual(SOUND_MODES.map((m) => SOUND_MODE_LABEL[m]), ['On', 'Critical only', 'Off']);
  assert.equal(soundModeOf(s('in_app_sound', false, false)), 'on');
  assert.equal(soundModeOf(s('in_app_sound', false, true)), 'critical');
  for (const only of [false, true]) {
    assert.equal(soundModeOf(s('in_app_sound', true, only)), 'off', 'muted');
    for (const n of ['off', 'in_app'] as const) assert.equal(soundModeOf(s(n, false, only)), 'off', n);
  }
});

test('the element: read back as written, no signal, no game action, a ready-made panel', () => {
  const panel = Object.values(BUILTIN_PANELS as Record<string, Panel>).find((p) => p.name === 'Alert sounds')!;
  assert.equal(panel.elements[0]!.kind, 'sounds');
  const r = parsePanel(JSON.parse(JSON.stringify(panel)));
  assert.ok(r.ok && r.issues.length === 0);
  if (r.ok) assert.deepEqual(r.panel.elements, panel.elements);
  assert.deepEqual(actionsOf(panel.elements[0]!), []);
  assert.deepEqual([...signalsOf(panel)], []);
});
