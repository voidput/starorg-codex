/**
 * Built-in panels: compact ones for a screen that shows many things (docs/plans/specs/
 * v2-panel-designer.md, "Adding built-ins"): a message line over a page, you, the contract, the few
 * figures and notes a pilot glances at. What is calm or off takes no room: rows come and go by rule.
 * Read-only data; one author at a time owns this file.
 */
import type { BannerEl, BarEl, ButtonEl, Element, ReadoutEl, Rect, StackEl, TimerEl } from '../../panel.ts';
import type { Rule } from '../../rules.ts';
import { inShip, panels, pilotSeat, warnings } from '../_panels.ts';

/** One thin row over a page: small quiet words while all is well; an alert by name, with what to do. */
const line = warnings([0, 0, 24, 24]);

/**
 * The limits of the alert rules (alerts.default.json): health_low at or below 30 %, health_half at or
 * below 50 %, oxygen_low at or below 25 %, heart_rate_high (a warning) from 160. The rules say "at or
 * below" and a tone says "below"; the levels move in steps of 0.01, so a tone's limit is one step above.
 */
const HEALTH: BarEl['tones'] = [{ below: 0.31, tone: 'danger' }, { below: 0.51, tone: 'warn' }];
const AIR: BarEl['tones'] = [{ below: 0.26, tone: 'danger' }];
const health = { kind: 'bar', signal: 'actor.health', label: 'Health', tones: HEALTH } satisfies Omit<BarEl, 'at'>;
const oxygen = { kind: 'bar', signal: 'actor.oxygen', label: 'Oxygen', tones: AIR } satisfies Omit<BarEl, 'at'>;
const pulse = { kind: 'readout', signal: 'actor.heart_rate', label: 'Pulse', format: 'int', tones: [{ below: 40, tone: 'danger' }, { above: 159, tone: 'warn' }] } satisfies Omit<ReadoutEl, 'at'>;

// ---- The contract followed, and the next one to come back.
const TRACKED: Rule = { signal: 'mission.tracked.present', is: true };
const LISTED: Rule = { all: [TRACKED, { signal: 'mission.tracked.objectives_total', above: 0 }] };
const steps = (at: Rect): StackEl => ({
  kind: 'stack',
  at,
  cases: [
    { when: LISTED, elements: [{ kind: 'progress', signal: 'mission.tracked.objectives_done', goal_signal: 'mission.tracked.objectives_total', label: 'Steps', done_text: 'All done', style: 'bar', at }] },
    { when: TRACKED, elements: [{ kind: 'readout', signal: 'mission.tracked.present', label: 'Contract', map: { true: 'No steps listed' }, at }] },
  ],
  else: [{ kind: 'readout', signal: 'mission.tracked.present', label: 'Contract', map: { false: 'None followed' }, tones: [{ is: false, tone: 'dim' }], at }],
});
const ends = { kind: 'timer', signal: 'mission.tracked.ends_at', label: 'Time left', done_text: 'Over' } satisfies Omit<TimerEl, 'at'>;
const time = (at: Rect): StackEl => ({ kind: 'stack', at, cases: [{ when: { signal: 'mission.tracked.ends_at', above: 0 }, elements: [{ ...ends, at }] }], else: [{ kind: 'readout', signal: 'mission.active.count', label: 'Contracts', format: 'int', tones: [{ is: 0, tone: 'dim' }], at }] });
const cooldown = (at: Rect): StackEl => ({
  kind: 'stack',
  at,
  cases: [{ when: { signal: 'mission.cooldown.running.count', above: 0 }, elements: [{ kind: 'timer', signal: 'mission.cooldown.next_ready_at', label: 'Cooldown', done_text: 'Ready', at }] }],
  else: [{ kind: 'readout', signal: 'mission.cooldown.running.count', label: 'Cooldowns', format: 'int', tones: [{ is: 0, tone: 'dim' }], at }],
});

// ---- What a pilot glances at.
/** The counters are the pilot's: another seat always reads 0. */
const PILOT: Rule = { all: [{ signal: 'game.mode', not: 'gunner' }, { signal: 'game.mode', not: 'crew' }] };
const decoys = { kind: 'readout', signal: 'ship.countermeasures.decoy', label: 'Decoys', format: 'int', size: 'l', show: PILOT, tones: [{ is: 0, tone: 'danger' }] } satisfies Omit<ReadoutEl, 'at'>;
const noise = { kind: 'readout', signal: 'ship.countermeasures.noise', label: 'Noise', format: 'int', size: 'l', show: PILOT } satisfies Omit<ReadoutEl, 'at'>;
/** The zone, and in its place a CrimeStat while there is one. */
const law = (at: Rect): StackEl => ({
  kind: 'stack',
  at,
  cases: [{ when: { signal: 'game.crime_stat', above: 0 }, elements: [{ kind: 'readout', signal: 'game.crime_stat', label: 'CrimeStat', format: 'int', size: 'l', tones: [{ above: 0, tone: 'danger' }], at }] }],
  else: [{ kind: 'readout', signal: 'game.armistice', label: 'Zone', map: { true: 'Armistice', false: 'No armistice' }, at }],
});
const isOff = (signal: string): Rule => ({ signal, is: 'OFF' });
const OFF: readonly [string, string][] = [['control.power.weapons', 'Weapons off'], ['control.power.thrusters', 'Thrusters off'], ['ship.power.coolers', 'Coolers off'], ['ship.power.life_support', 'Life support off'], ['ship.power.sensors', 'Sensors off']];
/** What is switched off, the first that counts; nothing at all while all is on. NAV rests the shields by design. */
const switchedOff = (at: Rect): BannerEl => ({
  kind: 'banner',
  at,
  items: [{ when: { all: [isOff('control.power.shields'), { signal: 'control.master_mode', not: 'NAV' }] }, text: 'Shields off', note: 'Switch on', tone: 'danger' }, ...OFF.map(([s, text]) => ({ when: isOff(s), text, note: 'Switch on', tone: 'warn' as const }))],
});

// ---- Modes and the calls of a flight.
const KEYS = ['v_master_mode_set_nav', 'v_master_mode_set_scm', 'v_flightready', 'v_atc_request'];
const keys = (columns: 1 | 2 | 4, [x, y, w, h]: Rect): ButtonEl[] => {
  const [cw, ch] = [w / columns, (h * columns) / KEYS.length];
  return KEYS.map((action, i) => ({ kind: 'button', at: [x + (i % columns) * cw, y + Math.floor(i / columns) * ch, cw, ch], action }));
};

// ---- On foot: how the game runs, who is near, and a drink too many.
const fps = { kind: 'readout', signal: 'game.perf.fps', label: 'Frame rate', format: 'int', tones: [{ below: 30, tone: 'warn' }] } satisfies Omit<ReadoutEl, 'at'>;
const ping = { kind: 'readout', signal: 'game.net.ping', label: 'Ping', format: 'int', tones: [{ above: 199, tone: 'warn' }] } satisfies Omit<ReadoutEl, 'at'>;
/**
 * Ping comes only while the game's own debug display is on (as on Performance): then the figure,
 * with the game running and none, one short line says why in place of an empty figure.
 */
const pingOr = (at: Rect): StackEl => ({
  kind: 'stack',
  at,
  cases: [
    { when: { signal: 'game.net.ping', above: -1 }, elements: [{ ...ping, at }] },
    { when: { signal: 'game.running', is: true }, elements: [{ kind: 'text', at, role: 'note', text: 'Ping: debug display off' }] },
  ],
  else: [{ ...ping, at }],
});
const DRUNK: Rule = { signal: 'actor.intoxication', above: 0 };
const nearby = (at: Rect): StackEl => ({
  kind: 'stack',
  at,
  cases: [{ when: DRUNK, elements: [{ kind: 'readout', signal: 'actor.intoxication', label: 'Intoxicated', format: 'int', tones: [{ above: 0, tone: 'warn' }], at }] }],
  else: [{ kind: 'readout', signal: 'game.log.ships_nearby', label: 'Ships nearby', format: 'int', at }],
});

const thirds = (a: (at: Rect) => Element, b: (at: Rect) => Element, c: (at: Rect) => Element) => ({
  elements: [a([0, 0, 8, 24]), b([9, 0, 8, 24]), c([18, 0, 6, 24])],
  down: { elements: [a([0, 0, 24, 8]), b([0, 8, 24, 8]), c([0, 16, 24, 8])] },
});
const at = <T extends object>(e: T) => (r: Rect) => ({ ...e, at: r }) as unknown as Element;
const you = thirds(at(health), at(oxygen), at(pulse));
/** Cooldown, the longest of the three names, a column wider than in the other rows: whole at 11 px in a 9-column row. */
const contract = { ...thirds(steps, time, cooldown), elements: [steps([0, 0, 8, 24]), time([9, 0, 7, 24]), cooldown([17, 0, 7, 24])] };
const more = thirds(at(fps), pingOr, nearby);

export default panels({
  id: 'dash',
  label: 'Dashboard rows',
  order: 5,
  panels: {
    'builtin-alert-line': {
      name: 'Warning line',
      size: { default: [24, 1], min: [8, 1], max: [24, 2] },
      elements: [line],
    },
    'builtin-you': {
      name: 'You, compact',
      title: 'You',
      size: { default: [10, 2], min: [10, 2], max: [24, 6] },
      elements: you.elements,
      shapes: { desk: you.down, tall: you.down, column: you.down },
    },
    'builtin-contract': {
      name: 'Contract, compact',
      title: 'Contract',
      size: { default: [9, 3], min: [9, 3], max: [24, 6] },
      elements: contract.elements,
      shapes: { desk: contract.down, tall: contract.down, column: contract.down },
    },
    'builtin-ship-notes': {
      name: 'Decoys, zone and what is off',
      title: 'Status',
      size: { default: [12, 2], min: [12, 2], max: [24, 6] },
      needs: inShip,
      elements: [{ ...decoys, at: [0, 0, 5, 24] }, { ...noise, at: [5, 0, 5, 24] }, law([10, 0, 7, 24]), switchedOff([17, 2, 7, 20])],
      shapes: {
        desk: { elements: [{ ...decoys, at: [0, 0, 12, 8] }, { ...noise, at: [12, 0, 12, 8] }, law([0, 8, 24, 8]), switchedOff([0, 16, 24, 8])] },
        tall: { elements: [{ ...decoys, at: [0, 0, 12, 8] }, { ...noise, at: [12, 0, 12, 8] }, law([0, 8, 24, 8]), switchedOff([0, 16, 24, 8])] },
        column: { elements: [{ ...decoys, at: [0, 0, 24, 6] }, { ...noise, at: [0, 6, 24, 6] }, law([0, 12, 24, 6]), switchedOff([0, 18, 24, 6])] },
      },
    },
    'builtin-flight-keys': {
      name: 'Mode and calls',
      title: 'Mode',
      size: { default: [8, 4], min: [8, 3], max: [24, 8] },
      needs: pilotSeat,
      // The lit key says which mode it is.
      elements: keys(2, [0, 0, 24, 24]),
      shapes: { strip: { elements: keys(4, [0, 0, 24, 24]) }, tall: { elements: keys(1, [0, 0, 24, 24]) }, column: { elements: keys(1, [0, 0, 24, 24]) } },
    },
    'builtin-foot-more': {
      name: 'Frame rate, ping and ships nearby',
      title: 'Game',
      size: { default: [8, 2], min: [8, 2], max: [24, 6] },
      elements: more.elements,
      shapes: { wide: more.down, desk: more.down, tall: more.down, column: more.down },
    },
  },
});
