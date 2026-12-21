// Live telemetry: finding the game (port and passphrase, docs/plans/specs/telemetry-port-discovery.md).
// The page's words for a refusal and the dialling facts, and the TS mock's typed passphrase
// against the Rust mock's sample. Synthetic values only. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { dialLines, linkView, pagePhase, passphraseHelp, statusHero } from '../src/lib/telemetry.ts';
import { createTelemetryMock, type TelemetryMockData } from '../src/lib/contract/mock-telemetry.ts';
import type { TelemetryEvent, TelemetryStatus } from '../src/lib/contract/telemetry.ts';

const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));

class Fail extends Error {
  code: string;
  constructor(code: string, message: string) {
    super(message);
    this.code = code;
  }
}

test('a refused passphrase means the game runs: its own phase, the steps done, sources by name only', () => {
  const link = { state: 'passphrase_refused' as const, tried: ['USER.cfg', 'game profile'] };
  const phase = pagePhase({ link, running: true, starting: false, replay: false, hasFrame: false, inShip: false });
  assert.equal(phase, 'refused');
  const hero = statusHero(phase, 'set', passphraseHelp(link.tried))!;
  assert.equal(hero.title, 'The game refused the passphrase');
  const game = hero.steps.find((s) => s.id === 'game')!;
  assert.deepEqual([game.text, game.state], ['running', 'done']);
  assert.equal(hero.steps.find((s) => s.id === 'line')!.state, 'done');
  assert.match(hero.detail, /Tried: USER\.cfg, game profile\./);
  assert.match(hero.detail, /Options > Comms/);
  assert.match(linkView(link, true).label, /Passphrase refused/);
  assert.match(passphraseHelp([]), /No passphrase was found/);
  // The Rust sample of the same state.
  const s = samples.telemetry_passphrase as TelemetryStatus;
  assert.deepEqual(s.link, { state: 'passphrase_refused', tried: ['typed', 'USER.cfg'] });
  assert.ok(!JSON.stringify(s).includes('fake typed'));
});

test('the dialling facts as plain lines', () => {
  assert.deepEqual(dialLines(null), []);
  const lines = dialLines({
    dialling: '127.0.0.1:2942',
    dialling_from: "the game's default",
    launcher_var: 'Launcher port variable: not set (game default 2942).',
    external_warning: null,
    notes: ['The game read the USER.cfg line but its log shows no telemetry service address.'],
    refused_tried: null,
    unusable: ['USER.cfg: the passphrase may hold printable ASCII characters only'],
    typed: false,
    worked_with: 'game profile',
  });
  assert.deepEqual(lines, [
    "Dialling 127.0.0.1:2942 (the game's default).",
    'Passphrase that worked: game profile.',
    'Launcher port variable: not set (game default 2942).',
    'The game read the USER.cfg line but its log shows no telemetry service address.',
    'Passphrase in USER.cfg: the passphrase may hold printable ASCII characters only',
  ]);
});

test('the TS mock holds a typed passphrase as a flag only, checks it and forgets it on Stop', async () => {
  const data: TelemetryMockData = { status: samples.telemetry_status, actions: samples.telemetry_actions, frame: samples.telemetry_event_frame as TelemetryEvent, recordings: samples.telemetry_recordings, alerts: samples.telemetry_alerts, gamelog: samples.telemetry_gamelog, sessions: samples.telemetry_sessions, missions: samples.telemetry_missions, controlStates: samples.telemetry_control_states };
  const m = createTelemetryMock(data, {
    fail: (c, msg) => {
      throw new Fail(c, msg);
    },
    log: () => {},
    every: () => () => {},
  });
  const h = m.handlers;
  const ptu = { install: 'inst-7f3a', channel: 'PTU' };
  await assert.rejects(async () => h.telemetry_passphrase({ req: { value: 'x' } }), (e: Fail) => e.code === 'invalid');
  await h.telemetry_configure({ req: { target: ptu, settings: { enabled: true, port: 2942, triggers: false, record: false, gamelog: false, people: false, sessions: false, missions: false }, replace_other: false } });
  const started = await h.telemetry_start({ req: ptu });
  assert.equal(started.discovery?.dialling, '127.0.0.1:2942');
  assert.equal(started.discovery?.typed, false);
  await assert.rejects(async () => h.telemetry_passphrase({ req: { value: 'café' } }), (e: Fail) => e.code === 'invalid' && /printable ASCII/.test(e.message) && !e.message.includes('caf'));
  const s = await h.telemetry_passphrase({ req: { value: 'mock-secret' } });
  assert.equal(s.discovery?.typed, true);
  assert.ok(!JSON.stringify(s).includes('mock-secret'));
  const stopped = await h.telemetry_stop({});
  assert.equal(stopped.discovery, null);
  const again = await h.telemetry_start({ req: ptu });
  assert.equal(again.discovery?.typed, false);
});

test('no passphrase yet: the game runs, its own words, never "game not running"', () => {
  const link = { state: 'no_passphrase_yet' as const };
  const phase = pagePhase({ link, running: true, starting: false, replay: false, hasFrame: false, inShip: false });
  assert.equal(phase, 'no_passphrase');
  const hero = statusHero(phase, 'set')!;
  assert.equal(hero.title, 'The game has no passphrase yet');
  assert.match(hero.detail, /Options > Comms/);
  assert.deepEqual(hero.steps.find((s) => s.id === 'game')!.state, 'done');
  assert.equal(linkView(link, true).label, 'No passphrase yet');
});

test('the game process runs but nothing answers: the game step is running, the hero says the service does not answer', () => {
  for (const state of ['game_not_running', 'connecting'] as const) {
    const phase = pagePhase({ link: { state }, running: true, starting: false, replay: false, hasFrame: false, inShip: false });
    const silent = statusHero(phase, 'set', undefined, 'set', true)!;
    assert.equal(silent.title, 'The game runs but its telemetry service does not answer');
    assert.deepEqual(silent.steps.find((s) => s.id === 'game')!.text, 'running');
    // Without the process the old words stay.
    const plain = statusHero(phase, 'set', undefined, 'set', false)!;
    assert.notEqual(plain.title, silent.title);
    assert.equal(plain.steps.find((s) => s.id === 'game')!.text, 'not yet');
  }
  // A missing USER.cfg line still wins.
  const p = pagePhase({ link: { state: 'game_not_running' }, running: true, starting: false, replay: false, hasFrame: false, inShip: false });
  assert.equal(statusHero(p, 'missing', undefined, null, true)!.title, 'One line is missing in USER.cfg');
});
