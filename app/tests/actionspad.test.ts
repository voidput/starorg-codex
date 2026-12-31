// The Actions page of the LAN view's paired page, and the presses of the PC's display window
// (src/lib/actionsPad.ts, ActionsPad.svelte): both transports, the gate, the dangerous-action
// confirmation, following paused while a page is not active, and the bar's quick buttons. Synthetic values only. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { gameActionsOn, localPad, localReady, mainReady, padFeedback, padNeedsConfirm, padReadyText, remotePad } from '../src/lib/actionsPad.ts';
import { demoActionsApi } from '../src/lib/remote/actions.ts';
import { dangerConfirm, needsConfirm, pagePhase, pinStep, statusHero } from '../src/lib/telemetry.ts';
import { followLook, LIVE_FOLLOW, type FollowMarks } from '../src/lib/follow.ts';
import type { FollowPage } from '../src/lib/followPage.ts';
import { DISPLAY_PAGES, parsePage, telemetryToggle, toggleReason } from '../src/lib/display.ts';
import type { TelemetryActions, TelemetryTriggerRequest, TelemetryTriggerResult } from '../src/lib/contract/telemetry.ts';

const src = (f: string) => readFileSync(new URL(f, import.meta.url), 'utf8');

/** The app's own commands, as the display window calls them. */
function fakeApp(o: { refuse?: 'needs_confirm' | 'disabled'; throws?: boolean; error?: string } = {}) {
  const sent: TelemetryTriggerRequest[] = [];
  const list: TelemetryActions = {
    actions: [
      { action_name: 'v_lights', category: 'vehicle_general', holdable: true },
      { action_name: 'v_self_destruct', category: 'vehicle_general', holdable: false },
    ],
    triggers_active: true,
    dangerous: ['v_self_destruct'],
    source: 'game',
    error: o.error ?? null,
  } as TelemetryActions;
  return {
    sent,
    api: {
      actions: async () => (o.error ? { ...list, actions: [] } : list),
      trigger: async (req: TelemetryTriggerRequest): Promise<TelemetryTriggerResult> => {
        sent.push(req);
        if (o.throws) throw new Error('gone');
        if (o.refuse === 'disabled') return { action: req.action, outcome: null, refused: { reason: 'disabled', message: 'game action triggers are off' }, error: null };
        if (o.refuse === 'needs_confirm' || (req.action === 'v_self_destruct' && !req.confirmed)) return { action: req.action, outcome: null, refused: { reason: 'needs_confirm', message: 'needs a confirmation' }, error: null };
        return { action: req.action, outcome: { status: 'OK', message: '' }, refused: null, error: null };
      },
    },
  };
}

test('local transport: the app\'s commands, one press, never a hold; dangerous ones listed to confirm', async () => {
  const app = fakeApp();
  const t = localPad(app.api);
  assert.equal(t.kind, 'local');
  const l = await t.list();
  assert.deepEqual(l, {
    actions: [
      { action_name: 'v_lights', category: 'vehicle_general' },
      { action_name: 'v_self_destruct', category: 'vehicle_general' },
    ],
    pc_only: [],
    confirm: ['v_self_destruct'],
    holdable: ['v_lights'],
    source: 'game',
    error: null,
  });
  assert.equal((await t.press('v_lights', false)).kind, 'answer');
  assert.deepEqual(app.sent[0], { action: 'v_lights', hold_ms: null, confirmed: false });
  // Without the dialog the PC asks for it; with it the press goes.
  assert.deepEqual(await t.press('v_self_destruct', false), { kind: 'confirm' });
  assert.equal((await t.press('v_self_destruct', true)).kind, 'answer');
  assert.ok(app.sent.every((r) => r.hold_ms === null));
  // A hold only when the main window's Actions tab asks for one.
  await t.press('v_lights', false, 500);
  assert.equal(app.sent.at(-1)?.hold_ms, 500);
  // Game actions turned off meanwhile; no answer at all.
  assert.deepEqual(await localPad(fakeApp({ refuse: 'disabled' }).api).press('v_lights', false), { kind: 'off', reason: 'game_actions_off' });
  assert.deepEqual(await localPad(fakeApp({ throws: true }).api).press('v_lights', false), { kind: 'failed' });
  // The game could not list its actions: the page offers "Try again".
  await assert.rejects(localPad(fakeApp({ error: 'unreachable' }).api).list());
});

test('remote transport: the PC\'s signed API, never a confirmation, pc_only named', async () => {
  const list = { actions: [{ action_name: 'v_lights', category: 'lights' }], pc_only: ['v_self_destruct'] };
  const t = remotePad(demoActionsApi('Test phone', 'ready', list));
  assert.equal(t.kind, 'remote');
  assert.deepEqual(await t.list(), { ...list, confirm: [] });
  assert.equal((await t.press('v_lights', true)).kind, 'answer');
  const off = remotePad(demoActionsApi('Test phone', 'not_running', list));
  assert.equal(await off.list(), null);
  assert.deepEqual(await off.press('v_lights', false), { kind: 'off', reason: 'not_running' });
  // A device never asks: its confirmation would not count.
  assert.equal(padNeedsConfirm('remote', 'v_self_destruct', { confirm: ['v_self_destruct'] }), false);
});

test('the gate: "Allow game actions", then a stream connected to the game', () => {
  const on = { enabled: true, triggers: true };
  const conn = { state: 'connected' } as const;
  assert.equal(gameActionsOn(on), true);
  assert.equal(gameActionsOn({ enabled: true, triggers: false }), false);
  assert.equal(gameActionsOn({ enabled: false, triggers: true }), false);
  assert.equal(gameActionsOn(null), false);
  assert.equal(localReady({ settings: on, streaming: true, link: conn, replay: false }), 'ready');
  assert.equal(localReady({ settings: { enabled: true, triggers: false }, streaming: true, link: conn, replay: false }), 'game_actions_off');
  assert.equal(localReady({ settings: undefined, streaming: false, link: { state: 'disabled' }, replay: false }), 'game_actions_off');
  assert.equal(localReady({ settings: on, streaming: false, link: conn, replay: false }), 'not_running');
  assert.equal(localReady({ settings: on, streaming: true, link: { state: 'game_not_running' }, replay: false }), 'not_running');
  assert.equal(localReady({ settings: on, streaming: true, link: conn, replay: true }), 'not_running', 'a replay presses nothing');
  // The reasons, in the words of where the page runs.
  assert.equal(padReadyText('ready', 'local'), null);
  assert.match(padReadyText('game_actions_off', 'local') ?? '', /Allow game actions.*main window/);
  assert.doesNotMatch(padReadyText('game_actions_off', 'local') ?? '', /on the PC/);
  assert.match(padReadyText('not_running', 'local') ?? '', /not running/);
  // One wording for the page and every bar: it names the real choice ("Metrics + actions"); the
  // main window's own bar does not send the player to "the main window".
  assert.match(padReadyText('game_actions_off', 'local') ?? '', /"Metrics \+ actions" under Settings > Add-ons > Live telemetry/);
  assert.match(padReadyText('game_actions_off', 'local', 'main') ?? '', /^Game actions are off .*"Metrics \+ actions" under Settings > Add-ons > Live telemetry\.$/);
  assert.doesNotMatch(padReadyText('game_actions_off', 'local', 'main') ?? '', /main window/);
  assert.match(padReadyText('game_actions_off', 'remote') ?? '', /on the PC/);
  // The main window (its Actions tab and quick bar): "Allow game actions", and no replay; it does
  // not wait for the stream (the Rust gate answers then), as the tab always did.
  assert.equal(mainReady({ settings: on, replay: false }), 'ready');
  assert.equal(mainReady({ settings: { enabled: true, triggers: false }, replay: false }), 'game_actions_off');
  assert.equal(mainReady({ settings: null, replay: false }), 'game_actions_off');
  assert.equal(mainReady({ settings: on, replay: true }), 'not_running', 'a replay presses nothing');
  // The Live telemetry screen's Actions tab reads the same gate; every window's presses go
  // through one store and one dialog (the dangerous ones' `dangerConfirm`).
  const panel = src('../src/components/telemetry/ActionsPanel.svelte');
  assert.match(panel, /triggersOn = \$derived\(gameActionsOn\(telemetry\.status\?\.settings\)\)/);
  assert.match(src('../src/components/screens/TelemetryScreen.svelte'), /controlsReady = \$derived\(mainReady\(\{ settings: st\?\.settings, replay: !!replay \}\)\)/);
  assert.match(src('../src/components/telemetry/controls/PressConfirm.svelte'), /dangerConfirm\(p\.action, p\.hold\)/);
});

test('dangerous actions: on the PC the Actions tab\'s dialog, every time', () => {
  assert.equal(padNeedsConfirm('local', 'v_self_destruct', { confirm: ['v_self_destruct'] }), true);
  assert.equal(padNeedsConfirm('local', 'v_lights', { confirm: ['v_self_destruct'] }), false);
  assert.equal(padNeedsConfirm('local', 'v_self_destruct', null), false, 'no list, no button to press');
  // The same rule as the tab: every time, a session's earlier confirmation never counts.
  assert.equal(needsConfirm('v_self_destruct', ['v_self_destruct'], true), true);
  assert.deepEqual(dangerConfirm('v_self_destruct'), { title: 'Self destruct?', description: 'This presses Self destruct in your game now. It cannot be undone there.', confirmLabel: 'Press' });
  assert.match(padFeedback('v_self_destruct', { kind: 'confirm' }, 'local').text, /confirmation/);
  assert.match(padFeedback('v_lights', { kind: 'failed' }, 'local').text, /the app did not answer/);
  assert.match(padFeedback('v_lights', { kind: 'failed' }, 'remote').text, /the PC did not answer/);
  // The cockpit's actions in plain words: what the press does, not the key's name.
  assert.equal(dangerConfirm('v_power_set_thrusters_off').title, 'Switch thrusters off?');
  assert.equal(dangerConfirm('v_toggle_qdrive_engagement').title, 'Engage the quantum drive?');
  const ok = { kind: 'answer' as const, answer: { action: 'x', outcome: { status: 'OK', message: '' }, refused: null, error: null } };
  assert.equal(padFeedback('v_power_set_thrusters_off', ok, 'local').text, 'Thrusters off: sent.');
  assert.equal(padFeedback('v_toggle_qdrive_engagement', ok, 'local').text, 'Quantum drive: sent.');
  assert.equal(padFeedback('v_lights', ok, 'local').text, 'Lights: sent.');
  // One dialog per window on the PC (the display window and the main window), none on a device.
  const confirm = src('../src/components/telemetry/controls/PressConfirm.svelte');
  assert.match(confirm, /destructive=\{!!p\?\.dangerous \|\| !!p\?\.air\}/);
  assert.match(src('../src/DisplayApp.svelte'), /<PressConfirm \/>/);
  assert.match(src('../src/components/screens/TelemetryScreen.svelte'), /<PressConfirm \/>/);
  // A device mounts it for the helmet's air question only: a dangerous action never gets as far as a
  // dialog there (`tapDecision` ignores it), and no confirmation is ever sent (`sendArgs`).
  assert.match(src('../src/RemoteApp.svelte'), /<PressConfirm \/>/);
});

test('the paired page never reaches the app\'s own commands', () => {
  for (const f of ['../src/RemoteApp.svelte', '../src/components/telemetry/display/ActionsPad.svelte', '../src/components/remote/RemoteBar.svelte', '../src/lib/stores/controls.svelte.ts', '../src/components/telemetry/controls/QuickBar.svelte', '../src/components/telemetry/controls/ActionButton.svelte']) {
    const s = src(f);
    assert.doesNotMatch(s, /localPad|telemetryApi\.trigger|telemetryApi\)/, f);
  }
  assert.match(src('../src/RemoteApp.svelte'), /remotePad\(actionsApi\)/);
  assert.match(src('../src/DisplayApp.svelte'), /localPad\(telemetryApi\)/);
  assert.doesNotMatch(src('../src/DisplayApp.svelte'), /remotePad/);
});

test("the display window has no pages of its own: a cockpit, and the stored choices of before stay untouched", () => {
  assert.deepEqual([...DISPLAY_PAGES], ['cockpit', 'missions', 'session'], "the paired page's");
  assert.equal(parsePage('actions'), 'cockpit', 'a page saved before 2.3 that is gone');
  const app = src('../src/DisplayApp.svelte');
  assert.doesNotMatch(app, /DisplayShell bar|ActionsPad|<QuickBar|useFollow|starorg\.telemetry\.display\.(actionsPage|page)/);
  // The keys it had ("Actions page", the page shown) are read by nothing and removed by nothing.
  for (const f of ['../src/DisplayApp.svelte', '../src/lib/display.ts', '../src/lib/displayWindow.ts', '../src/components/telemetry/displays/DisplaySettings.svelte']) assert.doesNotMatch(src(f), /display\.actionsPage|removeItem\((DISPLAY|displayKeys)/, f);
});

test('following, walked: no switch while the page is not active however long it is left, none at once after it', () => {
  // useFollow's own look (lib/follow.ts followLook), step by step, the switch on.
  const t0 = 1_000_000;
  let page: 'now' | 'actions' = 'now';
  let marks: FollowMarks = { handled: undefined, touchedAt: null };
  let wasActive = false;
  const look = (context: FollowPage | null, now: number) => {
    const active = page !== 'actions';
    const r = followLook(marks, { active, wasActive, switchOn: true, context, now });
    wasActive = active;
    marks = r.marks;
    if (r.step.kind === 'go') page = LIVE_FOLLOW[r.step.to] as 'now';
    return r.step;
  };
  assert.equal(look('foot', t0).kind, 'adopt', 'opened: taken as it is');
  // The player opens Actions and presses (a touch), then the context changes and the window is
  // left alone far longer than 10 s: it stays on Actions.
  page = 'actions';
  marks = { ...marks, touchedAt: t0 + 1_000 };
  for (const [ctx, at] of [['ship', 2_000], ['ship', 30_000], ['quantum', 60_000], ['ship', 600_000]] as const) {
    assert.equal(look(ctx, t0 + at).kind, 'none', `${ctx} at ${at}`);
    assert.equal(page, 'actions');
  }
  // Left by hand (Now picked): the context then is taken as it is, no jump.
  page = 'now';
  assert.deepEqual(look('ship', t0 + 601_000), { kind: 'adopt', context: 'ship' });
  assert.equal(look('ship', t0 + 700_000).kind, 'none');
  // The next change is followed as usual, after the idle wait.
  marks = { ...marks, touchedAt: t0 + 700_000 };
  assert.equal(look('foot', t0 + 705_000).kind, 'wait');
  assert.deepEqual(look('foot', t0 + 711_000), { kind: 'go', to: 'foot' });
});

test('the bar: Start / Stop telemetry and Mute, the display window only, compact when narrow', () => {
  const base = { enabled: true, streaming: false, replay: false, starting: false, canStart: true };
  assert.deepEqual(telemetryToggle(base), { kind: 'start', label: 'Start telemetry', busy: false, disabled: false });
  assert.deepEqual(telemetryToggle({ ...base, streaming: true }), { kind: 'stop', label: 'Stop telemetry', busy: false, disabled: false });
  assert.equal(telemetryToggle({ ...base, starting: true })?.busy, true);
  assert.equal(telemetryToggle({ ...base, starting: true })?.disabled, true);
  assert.equal(telemetryToggle({ ...base, canStart: false })?.disabled, true, 'no 5.0 channel: nothing to start');
  assert.equal(toggleReason(telemetryToggle({ ...base, canStart: false })), 'No 5.0 channel to start');
  assert.equal(toggleReason(telemetryToggle(base)), null);
  assert.equal(telemetryToggle({ ...base, replay: true, streaming: true }), null, 'a replay belongs to the main window');
  assert.equal(telemetryToggle({ ...base, enabled: false }), null);
  // A stream set but not reading (a build it cannot read, a link that stopped): the cockpit
  // offers Start, so does the bar (startFresh stops it first).
  assert.equal(telemetryToggle({ ...base, streaming: true, offersStart: true })?.kind, 'start');
  assert.equal(telemetryToggle({ ...base, streaming: true, offersStart: false })?.kind, 'stop');
  for (const state of ['no_schema', 'stopped'] as const) {
    const phase = pagePhase({ link: { state } as never, running: true, starting: false, replay: false, hasFrame: false, inShip: false });
    assert.equal(statusHero(phase, 'set')?.action, 'start', state);
  }
  for (const state of ['connected', 'connecting', 'unreachable', 'game_not_running'] as const) {
    const phase = pagePhase({ link: { state, reason: 'x', tried: [] } as never, running: true, starting: false, replay: false, hasFrame: false, inShip: false });
    assert.notEqual(statusHero(phase, 'set')?.action, 'start', state);
  }
  const shell = src('../src/components/telemetry/display/DisplayDesignShell.svelte');
  assert.match(shell, /offersStart: v\.hero\?\.action === 'start'/);
  const bar = src('../src/components/telemetry/display/DisplayBar.svelte');
  assert.match(bar, /aria-label=\{toggle\.label\}/);
  assert.match(bar, /aria-describedby=\{reason \? 'td-toggle-why' : undefined\}/);
  assert.match(bar, /<span id="td-toggle-why"/);
  assert.match(bar, /<CircleStop /, 'Stop never reads as an empty checkbox');
  assert.match(bar, /\{shortToggle\}/, 'a short word on a narrow bar');
  // After Follow and Mute.
  assert.ok(bar.indexOf('<SoundMuteButton touch compact />') < bar.indexOf('{#if toggle}'));
  assert.ok(bar.indexOf('aria-label="Follow what I\'m doing"') < bar.indexOf('<SoundMuteButton touch compact />'));
  assert.match(bar, /<SoundMuteButton touch compact \/>/);
  assert.match(src('../src/components/telemetry/SoundMuteButton.svelte'), /@max-\[560px\]\/bar:sr-only/);
  // Only the display window has it: never the paired page.
  assert.match(src('../src/components/telemetry/display/DisplayShell.svelte'), /toggle: null/);
  const remote = src('../src/components/remote/RemoteBar.svelte') + src('../src/RemoteApp.svelte');
  assert.doesNotMatch(remote, /SoundMuteButton|telemetry\.stop|ontoggle|telemetryToggle/);
});

test('the display Stop keeps the channel: no other channel starts in the main window', () => {
  const a = { install: 'i1', channel: 'LIVE' };
  const b = { install: 'i1', channel: 'PTU' };
  // Nothing picked, A streams, the display stops it: A stays the target.
  let pin = pinStep({ picked: null, auto: null }, a, null);
  assert.deepEqual(pin, { picked: 'i1/LIVE', auto: 'i1/LIVE' });
  // A channel picked by hand is never changed.
  assert.deepEqual(pinStep({ picked: 'i1/PTU', auto: null }, a, null), { picked: 'i1/PTU', auto: null });
  // Another window starts B: the pin lets go, the target follows the stream.
  assert.deepEqual(pinStep(pin, null, b), { picked: null, auto: null });
  // A again: the pin stays (it is the same channel).
  assert.deepEqual(pinStep(pin, null, a), pin);
  // Picked by hand after the pin: no longer this rule's.
  pin = pinStep({ picked: 'i1/PTU', auto: 'i1/LIVE' }, null, a);
  assert.deepEqual(pin, { picked: 'i1/PTU', auto: null });
  assert.match(src('../src/lib/stores/telemetry.svelte.ts'), /const pin = pinStep\(\{ picked: this\.picked, auto: this\.autoPin \}, this\.status\?\.streaming, s\.streaming\);/);
});

test('a pressed button keeps focus and says what happened to a confirmation that came too late', () => {
  const btn = src('../src/components/telemetry/controls/ActionButton.svelte');
  // Inert buttons refuse taps but stay focusable: aria-disabled, never disabled.
  assert.match(btn, /aria-disabled=\{v\.disabled \|\| v\.pending \? 'true' : undefined\}/);
  assert.doesNotMatch(btn, /\sdisabled=\{/);
  assert.match(btn, /if \(v\.disabled \|\| v\.pending\) return;/);
  // Focus back to the button after the dialog.
  assert.match(src('../src/components/telemetry/controls/PressConfirm.svelte'), /b\.focus\(\)/);
  // Actions went off while the dialog was open: a status line, nothing sent.
  assert.match(src('../src/lib/stores/controls.svelte.ts'), /if \(this\.ready !== 'ready'\) \{\s*const f = padFeedback\(p\.action, \{ kind: 'off', reason: this\.ready \}, this\.kind\);/);
  assert.match(padFeedback('v_self_destruct', { kind: 'off', reason: 'not_running' }, 'local').text, /not sent.*not running/);
  // Short windows (1280x360): the heading for screen readers only, the intro gone.
  assert.match(src('../src/components/telemetry/display/ActionsPad.svelte'), /@media \(max-height: 520px\)/);
});

test('capabilities: the display window may call only the commands it needs', () => {
  // The window permissions stay the window basics; the app's commands are refused by Rust for
  // the display's label unless listed (display.rs `display_may_call`, display-commands.json).
  const cap = JSON.parse(src('../src-tauri/capabilities/telemetry-display.json')) as { windows: string[]; permissions: string[] };
  assert.deepEqual(cap.windows, ['telemetry-display', 'telemetry-display-2', 'telemetry-display-3', 'telemetry-display-4', 'telemetry-display-5', 'telemetry-display-6']);
  assert.deepEqual(cap.permissions, ['core:default', 'core:window:allow-start-dragging', 'core:window:allow-start-resize-dragging', 'core:window:allow-set-fullscreen', 'core:window:allow-close']);
  const allowed = JSON.parse(src('../src-tauri/display-commands.json')) as { commands: string[] };
  for (const c of ['telemetry_actions', 'telemetry_trigger', 'telemetry_control_states', 'telemetry_start', 'telemetry_stop', 'telemetry_alerts_mute']) assert.ok(allowed.commands.includes(c), c);
  for (const c of ['lan_device_update', 'lan_device_screen', 'lan_pair_decide', 'telemetry_configure', 'set_uex_token', 'apply', 'save_settings']) assert.ok(!allowed.commands.includes(c), c);
});

test('padGroups: on foot the on-foot block leads, emotes fold, groups that cannot work now go last', async () => {
  const { padGroups, FOOT_ACTIONS } = await import('../src/lib/actionsPad.ts');
  const { fullActionList } = await import('../src/lib/contract/mock-actions.ts');
  const list = fullActionList();
  const g = padGroups(list, { onFoot: true, unavailable: () => false });
  // On foot the ship and seat groups fold at the end, even with no state saying so.
  for (const id of ['spaceship_mining', 'seat_general', 'spaceship_movement']) assert.equal(g.find((x) => x.id === id)!.kind, 'off', id);
  assert.equal(g.find((x) => x.id === 'player_input_optical_tracking')!.kind, 'main');
  // A group whose every action the game reports N/A folds too, in a ship as well.
  assert.equal(padGroups(list, { onFoot: false, unavailable: (a) => a.startsWith('v_lights') }).find((x) => x.id === 'lights_controller')!.kind, 'off');
  assert.equal(g[0]!.id, 'foot');
  assert.deepEqual(g[0]!.actions, [...FOOT_ACTIONS]);
  // Lights (no ship) is not first: it is folded at the end with the other ship groups.
  const lights = g.find((x) => x.id === 'lights_controller')!;
  assert.equal(lights.kind, 'off');
  assert.ok(g.indexOf(lights) > g.findIndex((x) => x.id === 'player_emotes'));
  assert.equal(g.find((x) => x.id === 'player_emotes')!.kind, 'big');
  // Every action is still reachable, once.
  const all = g.flatMap((x) => x.actions);
  assert.equal(all.length, list.length);
  assert.equal(new Set(all).size, list.length);
  // In a ship: no on-foot block, the ship groups lead.
  const s = padGroups(list, { onFoot: false, unavailable: () => false });
  assert.notEqual(s[0]!.id, 'foot');
  // ...and the on-foot actions are one "On foot" group after them (Inventory in it, not alone).
  const foot = s.find((x) => x.id === 'foot')!;
  assert.deepEqual(foot.actions, [...FOOT_ACTIONS]);
  assert.equal(s.find((x) => x.id === 'player_choice'), undefined);
  assert.equal(s.find((x) => x.id === 'player'), undefined);
  assert.ok(s.indexOf(foot) > s.findIndex((x) => x.id === 'spaceship_power'));
  assert.equal(new Set(s.flatMap((x) => x.actions)).size, list.length);
  assert.equal(s.filter((x) => x.kind === 'off').length, 0);
});
