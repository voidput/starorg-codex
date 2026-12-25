// The helmet's air check (lib/cockpit/helmetAir.ts): when the key warns and the press asks again,
// that no reading claims nothing, and that every press goes through its one call site.
// Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { HELMET_ACTION, airWarning } from '../src/lib/cockpit/helmetAir.ts';
import { offHold } from '../src/lib/cockpit/offHold.ts';
import { FOOT_ACTIONS } from '../src/lib/actionsPad.ts';
import { buttonView } from '../src/lib/cockpit/press.ts';

const src = (p: string) => readFileSync(new URL(p, import.meta.url), 'utf8');
type F = Parameters<typeof airWarning>[1];
const frame = (air: unknown, locomotion: string | null = 'walking'): F => ({ raw: { actor: { environment: { breathable_atmosphere: air } } }, snapshot: { actor: { locomotion } } }) as unknown as F;

test('it asks where the reading says no air, and in open space without a reading', () => {
  assert.ok(FOOT_ACTIONS.includes(HELMET_ACTION));
  assert.equal(airWarning(HELMET_ACTION, frame(false))?.word, 'No air here');
  assert.equal(airWarning(HELMET_ACTION, frame(false, 'seated'))?.word, 'No air here');
  assert.equal(airWarning(HELMET_ACTION, frame(undefined, 'eva'))?.word, 'Open space');
  // A warning, not a promise: it says what is not known.
  for (const f of [frame(false), frame(undefined, 'eva')]) assert.match(airWarning(HELMET_ACTION, f)!.description, /If your helmet is on.*does not say whether it is on/);
});

test('good air or no reading: as always, and nothing says it is safe', () => {
  for (const f of [frame(true), frame(true, 'eva'), frame(undefined), frame(null), frame('no'), null, undefined, { raw: {}, snapshot: {} } as unknown as F, { raw: null, snapshot: null } as unknown as F]) assert.equal(airWarning(HELMET_ACTION, f), null);
  for (const a of FOOT_ACTIONS.filter((x) => x !== HELMET_ACTION)) assert.equal(airWarning(a, frame(false)), null, a);
});

test('the key shows the word, never on a key that cannot be pressed', () => {
  const base = { action: HELMET_ACTION, control: undefined, group: undefined, pending: undefined, word: undefined, kind: 'remote' as const, listed: true, dangerous: false, warns: 'No air here' };
  assert.equal(buttonView({ ...base, ready: 'ready' }).warns, 'No air here');
  assert.equal(buttonView({ ...base, ready: 'not_running' }).warns, null);
  assert.equal(buttonView({ ...base, ready: 'ready', warns: undefined }).warns, null);
});

test('one call site, before anything is sent, and the dialog where a page can press', () => {
  const store = src('../src/lib/stores/controls.svelte.ts');
  const tap = store.slice(store.indexOf('  tap(action: string'), store.indexOf('  arm(action: string'));
  assert.match(tap, /const air = airWarning\(action, telemetry\.frame\);\s*if \(d === 'confirm' \|\| air\) \{[\s\S]*?return;\s*\}\s*void this\.#send\(action, false, held\);/);
  for (const p of ['RemoteApp.svelte', 'DisplayApp.svelte', 'components/screens/TelemetryScreen.svelte', 'components/screens/CockpitViewScreen.svelte']) assert.match(src(`../src/${p}`), /<PressConfirm \/>/, p);
});

test('a Helmet key on a panel still asks: it is a tap there, and a held key ends in the same tap', () => {
  assert.equal(offHold(HELMET_ACTION), null, 'no hold on the Helmet key');
  const ab = src('../src/components/telemetry/controls/ActionButton.svelte');
  // One way out for a tap and a finished hold: press(), and that is controls.tap.
  assert.equal(ab.match(/controls\.(tap|arm|press)\w*\(/g)?.join(), 'controls.tap(');
  assert.match(ab, /else if \(guard!\(\)\) press\(one!, hp\.el\);/);
  assert.doesNotMatch(src('../src/components/designer/elements/ControlKey.svelte'), /controls\.(tap|press|trigger)\(/);
});
