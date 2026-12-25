// Optimistic presses with rollback and what a stateful button shows
// (lib/cockpit/press.ts; docs/plans/specs/telemetry-interactive-cockpit.md, 2.1).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { ANSWER_GIVE_UP_MS, EMPTY_BOOK, armDecision, holdFor, FEEDBACK_MS, NO_CHANGE_MS, FAST_READS_MS, bookBusy, buttonView, isKeyRepeat, lateConfirm, mayPress, predictText, pressStep, readsAfter, readyWord, rememberLabels, sendArgs, tapDecision, type LabelMemory, type PressBook } from '../src/lib/cockpit/press.ts';
import { padWord, remotePad } from '../src/lib/actionsPad.ts';
import { demoActionsApi, type PressResult, type RemoteActionsApi } from '../src/lib/remote/actions.ts';
import type { TelemetryControlState } from '../src/lib/contract/telemetry.ts';

const src = (f: string) => readFileSync(new URL(f, import.meta.url), 'utf8');

function ctl(action: string, group: string, text: string, o: Partial<TelemetryControlState> = {}): TelemetryControlState {
  return { action_name: action, group, text, tone: 'muted', on: null, lit: false, caution: false, verified: true, available: true, reason: null, ...o };
}

const gearUp = (a = 'v_toggle_landing_system') => ctl(a, 'gear', 'UP', { on: false, lit: false });
const gearDown = (a = 'v_toggle_landing_system') => ctl(a, 'gear', 'DOWN', { on: true, lit: true });
const seen: LabelMemory = { gear: { on: 'DOWN', off: 'UP' } };

test('labels: learnt from polls, two-state groups with a state only', () => {
  let m: LabelMemory = {};
  m = rememberLabels(m, [gearUp()]);
  assert.deepEqual(m, { gear: { off: 'UP' } });
  const same = rememberLabels(m, [gearUp()]);
  assert.equal(same, m, 'nothing new: the same object');
  m = rememberLabels(m, [gearDown()]);
  assert.deepEqual(m, { gear: { off: 'UP', on: 'DOWN' } });
  // Cycles and values have no on/off; no data teaches nothing.
  m = rememberLabels(m, [ctl('v_master_mode_cycle', 'master', 'NAV'), ctl('v_lights', 'lights', 'NO DATA', { on: true, available: false })]);
  assert.deepEqual(Object.keys(m), ['gear']);
});

test('predict: only a sure flip of a two-state group whose other label was seen', () => {
  // A toggle while up: down; while down: up.
  assert.equal(predictText('v_toggle_landing_system', gearUp(), seen, 'enum'), 'DOWN');
  assert.equal(predictText('v_toggle_landing_system', gearDown(), seen, 'enum'), 'UP');
  // An on-action while off turns it on; while on (lit) nothing changes: no prediction.
  assert.equal(predictText('v_deploy_landing_system', gearUp('v_deploy_landing_system'), seen, 'enum'), 'DOWN');
  assert.equal(predictText('v_deploy_landing_system', gearDown('v_deploy_landing_system'), seen, 'enum'), null);
  // An off-action is lit while off: pressed while on it turns it off, while off nothing.
  assert.equal(predictText('v_retract_landing_system', ctl('v_retract_landing_system', 'gear', 'DOWN', { on: true, lit: false }), seen, 'enum'), 'UP');
  assert.equal(predictText('v_retract_landing_system', ctl('v_retract_landing_system', 'gear', 'UP', { on: false, lit: true }), seen, 'enum'), null);
  // The other label never seen this session: no prediction.
  assert.equal(predictText('v_toggle_landing_system', gearUp(), { gear: { off: 'UP' } }, 'enum'), null);
  assert.equal(predictText('v_toggle_landing_system', gearUp(), {}, 'enum'), null);
  // No group kind known: no prediction.
  assert.equal(predictText('v_toggle_landing_system', gearUp(), seen, undefined), null);
  // Cycles never predict, even with an `on` and both labels seen (the remembered label differs
  // from the text, so only the cycle rule stops it).
  assert.equal(predictText('v_master_mode_cycle', ctl('v_master_mode_cycle', 'master', 'NAV', { on: false }), { master: { on: 'SCM', off: 'X' } }, 'enum'), null);
  assert.equal(predictText('v_operator_mode_cycle_forward', ctl('v_operator_mode_cycle_forward', 'operator', 'FLIGHT', { on: true }), { operator: { on: 'FLIGHT', off: 'MINING' } }, 'enum'), null);
  // Set actions of a segmented row never predict either.
  assert.equal(predictText('v_master_mode_set_scm', ctl('v_master_mode_set_scm', 'master', 'NAV', { on: false }), { master: { on: 'SCM', off: 'NAV' } }, 'enum'), null);
  // Annunciators carry `on` (anything but OFF) with `lit` always false: their actions only show
  // (a ping never turns the radar off). Never a prediction, whichever way, labels seen or not.
  const annMem: LabelMemory = { radar: { on: 'NOM', off: 'OFF' }, qdrive: { on: 'MAJOR FAULT', off: 'OFF' } };
  assert.equal(predictText('v_invoke_ping', ctl('v_invoke_ping', 'radar', 'NOM', { on: true, lit: false, verified: false }), annMem, 'annunciator'), null);
  assert.equal(predictText('v_invoke_ping', ctl('v_invoke_ping', 'radar', 'OFF', { on: false, lit: false, verified: false }), annMem, 'annunciator'), null);
  assert.equal(predictText('v_toggle_qdrive_engagement', ctl('v_toggle_qdrive_engagement', 'qdrive', 'OFF', { on: false, lit: false, verified: false }), annMem, 'annunciator'), null);
  // ... and a tap on one keeps the old text (pending mark only).
  const t = pressStep(EMPTY_BOOK, { kind: 'tap', action: 'v_invoke_ping', control: ctl('v_invoke_ping', 'radar', 'NOM', { on: true, verified: false }), groupKind: 'annunciator', mem: annMem, now: 0 });
  assert.equal(t.pending.v_invoke_ping?.predicted, null);
  // Values and states without data never predict.
  assert.equal(predictText('v_ifcs_reset_gmeter_max', ctl('v_ifcs_reset_gmeter_max', 'gmeter', 'peak 3.4 G'), seen, 'value'), null);
  assert.equal(predictText('v_toggle_landing_system', { ...gearUp(), available: false }, seen, 'enum'), null);
  // Unverified two-state groups predict too (the label was seen): only "No change" is withheld.
  assert.equal(predictText('v_vtol_toggle', ctl('v_vtol_toggle', 'vtol', 'OFF', { on: false, verified: false }), { vtol: { on: 'ON', off: 'OFF' } }, 'enum'), 'ON');
  for (const k of ['bool', 'any_bool', 'availability'] as const) assert.equal(predictText('v_lights', ctl('v_lights', 'lights', 'OFF', { on: false }), { lights: { on: 'ON', off: 'OFF' } }, k), 'ON', k);
});

function tap(book: PressBook, c: TelemetryControlState, now: number, mem = seen): PressBook {
  return pressStep(book, { kind: 'tap', action: c.action_name, control: c, groupKind: 'enum', mem, now });
}

test('confirm: pending at once, SENT on OK, ended by the first read that differs', () => {
  let b = tap(EMPTY_BOOK, gearUp(), 0);
  const p = b.pending.v_toggle_landing_system!;
  assert.equal(p.predicted, 'DOWN');
  assert.equal(p.before, 'UP');
  assert.equal(p.okAt, null);
  assert.ok(bookBusy(b));
  b = pressStep(b, { kind: 'answer', action: 'v_toggle_landing_system', ok: true, word: 'SENT', now: 100 });
  assert.equal(b.pending.v_toggle_landing_system?.okAt, 100);
  assert.deepEqual(b.words.v_toggle_landing_system, { text: 'SENT', ok: true, until: 100 + FEEDBACK_MS });
  // A read with the old state keeps it pending; the first read that differs ends it.
  b = pressStep(b, { kind: 'read', controls: new Map([['v_toggle_landing_system', gearUp()]]), now: 250 });
  assert.ok(b.pending.v_toggle_landing_system);
  b = pressStep(b, { kind: 'read', controls: new Map([['v_toggle_landing_system', gearDown()]]), now: 500 });
  assert.equal(b.pending.v_toggle_landing_system, undefined);
  // SENT clears after 1.5 s.
  b = pressStep(b, { kind: 'tick', now: 100 + FEEDBACK_MS });
  assert.equal(b.words.v_toggle_landing_system, undefined);
  assert.equal(bookBusy(b), false);
  assert.deepEqual([...FAST_READS_MS], [150, 400, 900]);
});

test('confirm: a read before the answer never ends pending; a stateless action ends on its OK', () => {
  let b = tap(EMPTY_BOOK, gearUp(), 0);
  b = pressStep(b, { kind: 'read', controls: new Map([['v_toggle_landing_system', gearDown()]]), now: 10 });
  assert.ok(b.pending.v_toggle_landing_system, 'not answered yet');
  b = pressStep(EMPTY_BOOK, { kind: 'tap', action: 'v_flightready', control: undefined, mem: {}, now: 0 });
  assert.equal(b.pending.v_flightready?.group, null);
  b = pressStep(b, { kind: 'answer', action: 'v_flightready', ok: true, word: 'SENT', now: 50 });
  assert.equal(b.pending.v_flightready, undefined);
  assert.equal(b.words.v_flightready?.text, 'SENT');
});

test('rollback: refused, too soon, unsupported, no answer: the real state with the word', () => {
  for (const [r, word] of [
    [{ kind: 'answer', answer: { action: 'x', outcome: null, refused: { reason: 'debounced', message: '' }, error: null } }, 'REFUSED'],
    [{ kind: 'answer', answer: { action: 'x', outcome: { status: 'RATE_LIMITED', message: '' }, refused: null, error: null } }, 'TOO SOON'],
    [{ kind: 'answer', answer: { action: 'x', outcome: null, refused: null, error: 'gone' } }, 'NO ANSWER'],
    [{ kind: 'failed' }, 'NO ANSWER'],
    [{ kind: 'limited', inFlight: false }, 'TOO SOON'],
    [{ kind: 'off', reason: 'game_actions_off' }, 'REFUSED'],
  ] as [PressResult, string][]) {
    const w = padWord(r);
    assert.equal(w.text, word);
    assert.equal(w.ok, false);
    let b = tap(EMPTY_BOOK, gearUp(), 0);
    b = pressStep(b, { kind: 'answer', action: 'v_toggle_landing_system', ok: w.ok, word: w.text, now: 40 });
    assert.equal(b.pending.v_toggle_landing_system, undefined, word);
    const v = buttonView({ action: 'v_toggle_landing_system', control: gearUp(), group: undefined, pending: b.pending.v_toggle_landing_system, word: b.words.v_toggle_landing_system, kind: 'local', ready: 'ready', listed: true, dangerous: false });
    assert.equal(v.label, 'Gear · UP', 'the real state is back');
    assert.deepEqual(v.word, { text: word, ok: false });
  }
  const failed = { kind: 'answer', answer: { action: 'x', outcome: { status: 'FAILED', message: '' }, refused: null, error: null } } as const;
  assert.equal(padWord(failed, true).text, 'UNSUPPORTED');
  assert.equal(padWord(failed, false).text, 'FAILED');
});

test('rollback: a verified group with no change after 2.5 s says so; an unverified one never does', () => {
  let b = tap(EMPTY_BOOK, gearUp(), 0);
  b = pressStep(b, { kind: 'answer', action: 'v_toggle_landing_system', ok: true, word: 'SENT', now: 100 });
  b = pressStep(b, { kind: 'tick', now: 100 + NO_CHANGE_MS - 1 });
  assert.ok(b.pending.v_toggle_landing_system);
  b = pressStep(b, { kind: 'tick', now: 100 + NO_CHANGE_MS });
  assert.equal(b.pending.v_toggle_landing_system, undefined);
  assert.equal(b.words.v_toggle_landing_system?.text, 'No change');
  assert.equal(b.words.v_toggle_landing_system?.ok, false);

  const vtol = ctl('v_vtol_toggle', 'vtol', 'OFF', { on: false, verified: false });
  let u = tap(EMPTY_BOOK, vtol, 0, { vtol: { on: 'ON', off: 'OFF' } });
  assert.equal(u.pending.v_vtol_toggle?.predicted, 'ON');
  u = pressStep(u, { kind: 'answer', action: 'v_vtol_toggle', ok: true, word: 'SENT', now: 100 });
  u = pressStep(u, { kind: 'tick', now: 100 + NO_CHANGE_MS + 5 });
  assert.equal(u.pending.v_vtol_toggle, undefined, 'it stops waiting');
  assert.notEqual(u.words.v_vtol_toggle?.text, 'No change', 'never claims "No change"');
  // A value or an annunciator (Peak G's reset: "peak 1.0 G" may read the same after it worked)
  // never claims "No change" either: it just ends pending.
  for (const groupKind of ['value', 'annunciator'] as const) {
    const g = ctl('v_ifcs_reset_gmeter_max', 'gmeter', 'peak 1.0 G', { verified: true });
    let v = pressStep(EMPTY_BOOK, { kind: 'tap', action: g.action_name, control: g, groupKind, mem: {}, now: 0 });
    v = pressStep(v, { kind: 'answer', action: g.action_name, ok: true, word: 'SENT', now: 100 });
    v = pressStep(v, { kind: 'tick', now: 100 + NO_CHANGE_MS + 5 });
    assert.equal(v.pending[g.action_name], undefined, groupKind);
    assert.equal(v.words[g.action_name], undefined, `${groupKind}: no "No change"`);
  }
  // A press with no answer at all stops waiting, without a claim.
  let n = tap(EMPTY_BOOK, gearUp(), 0);
  n = pressStep(n, { kind: 'tick', now: ANSWER_GIVE_UP_MS });
  assert.equal(n.pending.v_toggle_landing_system, undefined);
  assert.equal(n.words.v_toggle_landing_system, undefined);
});

test('the button: Group · STATE, the prediction while pending, "?" unverified, reasons as text', () => {
  const base = { group: undefined, word: undefined, kind: 'local' as const, ready: 'ready' as const, listed: true, dangerous: false };
  let b = tap(EMPTY_BOOK, gearUp(), 0);
  let v = buttonView({ ...base, action: 'v_toggle_landing_system', control: gearUp(), pending: b.pending.v_toggle_landing_system });
  assert.equal(v.label, 'Gear · DOWN');
  assert.ok(v.pending && v.predicted);
  // Without a seen label it keeps the old text with the pending mark.
  b = tap(EMPTY_BOOK, gearUp(), 0, {});
  v = buttonView({ ...base, action: 'v_toggle_landing_system', control: gearUp(), pending: b.pending.v_toggle_landing_system });
  assert.equal(v.label, 'Gear · UP');
  assert.ok(v.pending && !v.predicted);
  // Stateless: its name. Unverified: marked.
  assert.equal(buttonView({ ...base, action: 'v_flightready', control: undefined, pending: undefined }).label, 'Flight ready');
  assert.equal(buttonView({ ...base, action: 'v_vtol_toggle', control: ctl('v_vtol_toggle', 'vtol', 'OFF', { on: false, verified: false }), pending: undefined }).unverified, true);
  // The action's own name when the label alone does not say what a press does.
  assert.equal(buttonView({ ...base, action: 'v_lights_on', control: ctl('v_lights_on', 'lights', 'ON', { on: true, lit: true }), pending: undefined }).variant, 'Lights on');
  assert.equal(buttonView({ ...base, action: 'v_lights', control: ctl('v_lights', 'lights', 'ON', { on: true, lit: true }), pending: undefined }).variant, null);
  // Reasons, as text on the button: never only a tooltip.
  const r = (o: Partial<Parameters<typeof buttonView>[0]>) => buttonView({ ...base, action: 'v_lights', control: undefined, pending: undefined, ...o }).disabled;
  assert.equal(r({}), null);
  assert.equal(r({ ready: 'game_actions_off' }), 'Game actions off');
  assert.equal(r({ ready: 'not_running' }), 'Game not running');
  assert.equal(r({ kind: 'remote', ready: 'device_off' }), 'Actions are off for this device');
  assert.equal(r({ listed: false }), 'Not available now');
  assert.equal(r({ kind: 'remote', pcOnly: true, listed: false }), 'On the PC only');
  assert.equal(r({ kind: 'remote', dangerous: true }), 'On the PC only');
  // NO SHIP, NO DATA, N/A are states, not reasons: still pressable while ready.
  assert.equal(r({ control: ctl('v_lights', 'lights', 'NO DATA', { available: false, tone: 'na' }) }), null);
  // Dangerous on the PC: pressable (it asks first), marked.
  assert.equal(buttonView({ ...base, action: 'v_self_destruct', control: undefined, pending: undefined, dangerous: true }).dangerous, true);
  assert.equal(readyWord('ready', 'local'), null);
});

test('the button: "Sending…" before the answer, "Waiting…" after the OK, never back to Sending', () => {
  const base = { group: undefined, kind: 'local' as const, ready: 'ready' as const, listed: true, dangerous: false, action: 'v_toggle_landing_system', control: gearUp() };
  const at = (b: PressBook) => buttonView({ ...base, pending: b.pending.v_toggle_landing_system, word: b.words.v_toggle_landing_system });
  let b = tap(EMPTY_BOOK, gearUp(), 0);
  assert.equal(at(b).phase, 'sending');
  b = pressStep(b, { kind: 'answer', action: 'v_toggle_landing_system', ok: true, word: 'SENT', now: 50 });
  assert.equal(at(b).phase, 'waiting');
  assert.equal(at(b).word?.text, 'SENT');
  // SENT goes after 1.5 s; the button still waits for the state: "Waiting…", not "Sending…".
  b = pressStep(b, { kind: 'tick', now: 50 + FEEDBACK_MS });
  assert.equal(at(b).word, null);
  assert.equal(at(b).phase, 'waiting');
  b = pressStep(b, { kind: 'tick', now: 50 + NO_CHANGE_MS });
  assert.equal(at(b).phase, null);
  assert.equal(at(b).word?.text, 'No change');
  const ab = src('../src/components/telemetry/controls/ActionButton.svelte');
  assert.match(ab, /v\.phase === 'sending'\) return \{ text: 'Sending…'/);
  assert.match(ab, /v\.phase === 'waiting'\) return \{ text: 'Waiting…'/);
});

test('the button: a set action alone names its target; inert reasons by cause', () => {
  const base = { group: undefined, word: undefined, kind: 'local' as const, ready: 'ready' as const, listed: true, dangerous: false, pending: undefined };
  const lone = buttonView({ ...base, action: 'v_master_mode_set_scm', control: ctl('v_master_mode_set_scm', 'master', 'NAV', { lit: false }) });
  assert.equal(lone.label, 'Mode · NAV');
  assert.equal(lone.variant, 'Set SCM', 'the press is named, not only the state now');
  assert.equal(buttonView({ ...base, action: 'v_set_scan_mode', control: ctl('v_set_scan_mode', 'operator', 'FLIGHT') }).variant, 'Set Scan');
  assert.equal(buttonView({ ...base, action: 'v_lights', control: undefined, ready: 'game_actions_off' }).inert, 'ready');
  assert.equal(buttonView({ ...base, action: 'v_eject', control: undefined, kind: 'remote', pcOnly: true }).inert, 'pc_only');
  assert.equal(buttonView({ ...base, action: 'v_lights', control: undefined, listed: false }).inert, 'unlisted');
  assert.equal(buttonView({ ...base, action: 'v_lights', control: undefined }).inert, null);
});

test('the store decides by pure rules: unlisted ignored, dangerous asks on the PC, never sent from a device', () => {
  const o = { kind: 'local' as const, action: 'v_lights', ready: 'ready' as const, dangerous: ['v_self_destruct'], pcOnly: [] as string[], pending: false, listed: true, needsConfirm: false };
  assert.equal(tapDecision(o), 'send');
  assert.equal(tapDecision({ ...o, listed: false }), 'ignore', 'the game does not list it now');
  assert.equal(tapDecision({ ...o, pending: true }), 'ignore');
  assert.equal(tapDecision({ ...o, ready: 'game_actions_off' }), 'ignore');
  assert.equal(tapDecision({ ...o, action: 'v_self_destruct', needsConfirm: true }), 'confirm', 'dangerous on the PC: the dialog, every time');
  assert.equal(tapDecision({ ...o, kind: 'remote', action: 'v_self_destruct', needsConfirm: true }), 'ignore', 'a device never sends it');
  assert.equal(tapDecision({ ...o, kind: 'remote', action: 'v_eject', pcOnly: ['v_eject'] }), 'ignore');
  // A late "needs confirmation" never swaps the target of a dialog open for another action.
  assert.equal(lateConfirm({ action: 'b', open: true, openFor: 'a', remote: false }), 'not_sent');
  assert.equal(lateConfirm({ action: 'b', open: false, openFor: 'a', remote: false }), 'dialog');
  assert.equal(lateConfirm({ action: 'a', open: true, openFor: 'a', remote: false }), 'dialog');
  assert.equal(lateConfirm({ action: 'b', open: false, openFor: null, remote: true }), 'not_sent');
  // Fast reads after an OK only.
  assert.deepEqual([...readsAfter(true)], [150, 400, 900]);
  assert.deepEqual([...readsAfter(false)], []);
  // A held key repeats nothing.
  assert.equal(isKeyRepeat({ repeat: true, key: 'Enter' }), true);
  assert.equal(isKeyRepeat({ repeat: true, key: ' ' }), true);
  assert.equal(isKeyRepeat({ repeat: false, key: 'Enter' }), false);
  assert.equal(isKeyRepeat({ repeat: true, key: 'ArrowRight' }), false);
  // The store uses these rules (no other way to a press), and every action button drops repeats.
  const store = src('../src/lib/stores/controls.svelte.ts');
  assert.match(store, /const d = tapDecision\(\{[^}]*listed: this\.listed\.has\(action\)[^}]*needsConfirm: padNeedsConfirm\(kind, action, this\.list\)/);
  assert.match(store, /if \(d === 'ignore'\) return;/);
  assert.match(store, /if \(d === 'confirm' \|\| air\) \{\s*this\.confirm = /);
  assert.match(store, /lateConfirm\(\{ action, open: this\.confirmOpen, openFor: this\.confirm\?\.action \?\? null, remote \}\) === 'dialog'/);
  assert.match(store, /const reads = readsAfter\(w\.ok\);[\s\S]{0,120}this\.#fast = reads\.map\(\(ms\) => setTimeout\(\(\) => void this\.#read\(false\), ms\)\)/);
  assert.match(store, /if \(this\.ready !== 'ready'\) \{[\s\S]{0,300}return;\s*\}\s*await this\.#send\(p\.action, true, p\.hold\)/, 'the dialog sends nothing once actions went off');
  const ab = src('../src/components/telemetry/controls/ActionButton.svelte');
  const btns = ab.match(/<button[\s\S]*?>/g) ?? [];
  assert.ok(btns.length >= 3);
  for (const b of btns) assert.match(b, /onkeydown=\{(held \? hp\.key : )?noRepeat\}/, b.slice(0, 80));
  // No "?" mark: an unverified state is not shown; why is the button's title and description.
  assert.doesNotMatch(ab, /data-unverified|>\?</);
  assert.doesNotMatch(ab, /aria-live/, 'no live region per button: the window status line speaks');
});

test('a device never sends a dangerous press, however it is tapped', async () => {
  const sent: string[] = [];
  const api: RemoteActionsApi = {
    ...demoActionsApi('Test phone', 'ready', { actions: [{ action_name: 'v_lights', category: 'lights_controller' }], pc_only: ['v_self_destruct'] }),
    press: async (a) => {
      sent.push(a);
      return { kind: 'answer', answer: { action: a, outcome: { status: 'OK', message: '' }, refused: null, error: null } };
    },
  };
  const t = remotePad(api);
  const l = await t.list();
  assert.ok(l);
  for (const a of ['v_self_destruct', 'v_lights']) {
    for (const ready of ['ready', 'not_running'] as const) {
      // The store's gate before any transport (controls.svelte.ts `tap`).
      if (mayPress({ kind: 'remote', action: a, ready, dangerous: l!.confirm, pcOnly: l!.pc_only, pending: false })) await t.press(a, true);
    }
  }
  assert.deepEqual(sent, ['v_lights']);
  // Even listed as dangerous (never served so), a device does not press it.
  assert.equal(mayPress({ kind: 'remote', action: 'v_eject', ready: 'ready', dangerous: ['v_eject'], pcOnly: [], pending: false }), false);
  // On the PC a dangerous press goes on to the dialog; a pending one waits.
  assert.equal(mayPress({ kind: 'local', action: 'v_eject', ready: 'ready', dangerous: ['v_eject'], pcOnly: [], pending: false }), true);
  assert.equal(mayPress({ kind: 'local', action: 'v_lights', ready: 'ready', dangerous: [], pcOnly: [], pending: true }), false);
  // The store checks the gate before it sends, and a device never sends a confirmation or a hold.
  const store = src('../src/lib/stores/controls.svelte.ts');
  assert.match(store, /tap\(action: string, hold: number \| null = null\) \{\s*const kind = this\.kind;\s*const d = tapDecision\(/);
  assert.match(store, /await t\.press\(action, a\.confirmed, a\.holdMs\)/);
  // No hotkey presses a game action: no key handler anywhere calls a press.
  for (const f of ['../src/components/telemetry/controls/QuickBar.svelte', '../src/components/telemetry/controls/ActionButton.svelte', '../src/components/telemetry/display/ActionsPad.svelte']) {
    assert.doesNotMatch(src(f), /onkeydown=\{[^}]*tap\(/, f);
    assert.doesNotMatch(src(f), /addEventListener\('key/, f);
  }
});

test('one poller per window: every button surface holds the store only while it draws buttons', () => {
  for (const f of ['../src/components/telemetry/ActionsPanel.svelte', '../src/components/telemetry/display/ActionsPad.svelte', '../src/components/telemetry/controls/QuickBar.svelte']) {
    const s = src(f);
    assert.doesNotMatch(s, /\$effect\(\(\) => controls\.hold\(\)\)/, `${f}: an unconditional hold polls while only a reason shows`);
    assert.match(s, /\$effect\(\(\) => \{\s*if \([^\n]*\) return controls\.hold\(\);\s*\}\)/, f);
    assert.doesNotMatch(s, /controlStates\(\)|setInterval/, f);
  }
  assert.match(src('../src/components/telemetry/controls/QuickBar.svelte'), /const drawsButtons = \$derived\(!why && !controls\.loadError && !!controls\.list && cells\.length > 0\)/);
  assert.match(src('../src/lib/stores/controls.svelte.ts'), /telemetryApi\.controlStates\(\)/);
});

test('the cockpit: arm sends confirmed on the PC only, a hold only for holdable actions on the PC', () => {
  const o = { kind: 'local' as const, action: 'v_power_set_off', ready: 'ready' as const, dangerous: ['v_power_set_off'], pcOnly: [] as string[], pending: false, listed: true };
  assert.equal(armDecision(o), 'send', 'armed on the PC: sent, no dialog');
  assert.equal(armDecision({ ...o, kind: 'remote' }), 'ignore', 'a device never arms');
  assert.equal(armDecision({ ...o, kind: 'remote', dangerous: [] }), 'ignore', 'not even an action the list does not call dangerous');
  assert.equal(armDecision({ ...o, listed: false }), 'ignore');
  assert.equal(armDecision({ ...o, pending: true }), 'ignore');
  assert.equal(armDecision({ ...o, ready: 'not_running' }), 'ignore');
  // The hold: the PC, holdable, whole ms in 1..10000.
  const h = { kind: 'local' as const, action: 'v_invoke_ping', holdable: ['v_invoke_ping'], hold: 2400.4 };
  assert.equal(holdFor(h), 2400);
  assert.equal(holdFor({ ...h, hold: 60_000 }), 10_000);
  assert.equal(holdFor({ ...h, hold: 0 }), 1);
  assert.equal(holdFor({ ...h, hold: null }), null);
  assert.equal(holdFor({ ...h, hold: Number.NaN }), null);
  assert.equal(holdFor({ ...h, holdable: [] }), null, 'not holdable: never a hold_ms (the gate refuses it)');
  assert.equal(holdFor({ ...h, holdable: undefined }), null);
  assert.equal(holdFor({ ...h, kind: 'remote' }), null, 'a device never holds');
  // What reaches the transport (the store's #send goes through `sendArgs` only): a device never
  // sends a confirmation nor a hold, whatever the press asked; the PC sends what was decided.
  assert.deepEqual(sendArgs('remote', true, 2400), { confirmed: false, holdMs: null }, 'a device: never confirmed, never held');
  assert.deepEqual(sendArgs('remote', false, null), { confirmed: false, holdMs: null });
  assert.deepEqual(sendArgs('local', true, null), { confirmed: true, holdMs: null }, 'the PC armed: confirmed, no hold');
  assert.deepEqual(sendArgs('local', false, 2400), { confirmed: false, holdMs: 2400 }, 'the PC held: the time');
  assert.match(src('../src/lib/stores/controls.svelte.ts'), /const a = sendArgs\(t\.kind, confirmed, hold\);\s*const r: PadPress = await t\.press\(action, a\.confirmed, a\.holdMs\);/);
  // A device's list never carries holdables, so its presses never hold either.
  assert.match(src('../src/lib/actionsPad.ts'), /return l \? \{ actions: l\.actions, pc_only: l\.pc_only, confirm: \[\] \} : null;/);
});

test('an unverified switch shows its name only, never a guessed state word; why is its note', async () => {
  const { buttonView, UNREPORTED } = await import('../src/lib/cockpit/press.ts');
  const control = { action_name: 'v_toggle_all_doors', group: 'doors', text: 'CLOSED', on: false, lit: false, caution: false, available: true, reason: null, verified: false, tone: 'muted' as const };
  const v = buttonView({ action: 'v_toggle_all_doors', control, group: undefined, parked: false, kind: 'local', ready: 'ready', listed: true, dangerous: false, pcOnly: false, pending: undefined, word: undefined } as never);
  assert.equal(v.state, null);
  // The action's own words, so open, close and toggle are told apart.
  assert.equal(v.label, 'Doors open / close');
  assert.ok(!/CLOSED|\?/.test(v.label));
  assert.ok(v.note?.includes(UNREPORTED));
  // A guessed state that reads on (or caution): no lit edge, no tone, no "(on now)".
  for (const extra of [{ text: 'OPEN', on: true, lit: true, tone: 'lit' as const }, { text: 'OPEN', on: true, lit: false, caution: true, tone: 'caution' as const }]) {
    const u = buttonView({ action: 'v_open_all_doors', control: { ...control, ...extra, action_name: 'v_open_all_doors' }, kind: 'local', ready: 'ready', listed: true, dangerous: false } as never);
    assert.equal(u.lit, false);
    assert.equal(u.tone, 'muted');
    assert.equal(u.label, 'Open doors');
    assert.equal(u.variant, null);
  }
  // Parked (FAILED here): N/A in its own tone, as before.
  assert.equal(buttonView({ action: 'v_toggle_all_doors', control, parked: true, kind: 'local', ready: 'ready', listed: true, dangerous: false } as never).tone, 'na');
  // The segmented row claims no pressed state for an unverified group, and "(on now)" only follows a lit view.
  const ab = readFileSync(new URL('../src/components/telemetry/controls/ActionButton.svelte', import.meta.url), 'utf8');
  assert.match(ab, /aria-pressed=\{v\.unverified && v\.state === null \? undefined : v\.lit\}/);
  assert.match(ab, /\{#if v\.lit\}<span class="sr-only">\(on now\)<\/span>\{\/if\}/);
  // Verified: the word shows. Not there (NO SHIP): said, verified or not.
  assert.equal(buttonView({ action: 'v_toggle_all_doors', control: { ...control, verified: true }, kind: 'local', ready: 'ready', listed: true, dangerous: false } as never).label, 'Doors · CLOSED');
  assert.equal(buttonView({ action: 'v_toggle_all_doors', control: { ...control, available: false, text: 'NO SHIP' }, kind: 'local', ready: 'ready', listed: true, dangerous: false } as never).label, 'Doors · NO SHIP');
});
