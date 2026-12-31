/**
 * Built-in panels: quantum (docs/plans/specs/v2-panel-designer.md, "Adding built-ins"). A jump has
 * two halves and the panels follow it: before it the drive's phase, spool and calibration; in it
 * the arrival, the distance left and how much is done, at the same places. Arrival, distance and
 * progress are not sent by every build: a jump without any of them shows what is known instead of
 * a row of N/A. Read-only data; one author at a time owns this file.
 */
import type { BannerEl, BarEl, ButtonEl, ChartEl, Element, GaugeEl, JumpViewEl, ProgressEl, ReadoutEl, Rect, StackEl, StepsEl, TextSize, TimerEl } from '../../panel.ts';
import type { Rule } from '../../rules.ts';
import { BEFORE_JUMP, CALIBRATED, JUMP_STEPS, SPOOLED, SPOOLING, forSeat, inShip, panels, type PanelBody } from '../_panels.ts';

/** Quantum drives are in ships: hidden on foot and in a ground vehicle. */
const flying = { context: ['ship', 'quantum', 'mining', 'salvage'], empty: 'No ship' } satisfies { context: ('ship' | 'quantum' | 'mining' | 'salvage')[]; empty: string };

const STATE = 'ship.quantum.state';
const travelling: Rule = { signal: STATE, is: 'traveling' };
/** The game sends at least one of the jump's own figures. */
const measured: Rule = {
  all: [travelling, { any: [{ signal: 'ship.quantum.eta', above: -1 }, { signal: 'ship.quantum.distance', above: -1 }, { signal: 'ship.quantum.progress', above: -1 }] }],
};
const idle: Rule = { signal: STATE, is: 'idle' };

const WORDS = { off: 'Off', idle: 'Idle', aligning: 'Aligning', traveling: 'In travel', cooldown: 'Cooling down' };
const OK: ReadoutEl['tones'] = [{ is: 'idle', tone: 'ok' }, { is: 'aligning', tone: 'ok' }];
/**
 * The drive's phase in words; before a jump it says how far along it is, from the spool and the
 * calibration themselves: the game keeps the drive `idle` through both on some builds.
 */
function phase(at: Rect, size: TextSize): StackEl {
  const say = (word: string, aligning = word, tones?: ReadoutEl['tones']): ReadoutEl => ({ kind: 'readout', at, size, signal: STATE, label: 'Drive', map: { ...WORDS, idle: word, aligning }, tones: tones ?? [{ is: 'off', tone: 'dim' }] });
  return {
    kind: 'stack',
    at,
    cases: [
      { when: { all: [BEFORE_JUMP, SPOOLED, CALIBRATED] }, elements: [say('Ready', 'Ready', OK)] },
      { when: { all: [BEFORE_JUMP, SPOOLING, { signal: 'ship.quantum.spool', below: 0.985 }] }, elements: [say('Spooling')] },
      { when: { all: [idle, SPOOLED] }, elements: [say('Spooled', 'Aligning')] },
    ],
    else: [say('Idle', 'Aligning')],
  };
}

const eta = { kind: 'timer', signal: 'ship.quantum.eta', label: 'Arrival in', done_text: 'Arriving' } satisfies Omit<TimerEl, 'at'>;
const distance = { kind: 'readout', signal: 'ship.quantum.distance', label: 'Distance left', format: 'distance' } satisfies Omit<ReadoutEl, 'at'>;
const done = { signal: 'ship.quantum.progress', label: 'of the jump' };
/** The same as a ring, for the panel a jump is about. */
const ringDone = { kind: 'progress', ...done, done_text: 'Arrived', style: 'ring' } satisfies Omit<ProgressEl, 'at'>;
const phases = { kind: 'steps', steps: JUMP_STEPS, trail: true } satisfies Omit<StepsEl, 'at'>;
const spool = { signal: 'ship.quantum.spool', label: 'Spool' };
const calibration = { signal: 'ship.quantum.calibration', label: 'Calibration' };
/**
 * The limit of the alert rule `quantum_low` (at or below 20 %; levels move in steps of 0.01, so a
 * tone's "below" is one step above). Exactly nothing: a ship without a quantum drive reads so for
 * good, and the alert keeps quiet there, so it is muted, as on Reserves, large.
 */
const LOW_FUEL: ReadoutEl['tones'] = [{ is: 0, tone: 'dim' }, { below: 0.21, tone: 'warn' }];
const fuel = { signal: 'ship.fuel.quantum', label: 'Quantum fuel', tones: LOW_FUEL };

const bar = (s: Omit<BarEl, 'kind' | 'at'>, at: Rect, size: TextSize = 'm'): BarEl => ({ kind: 'bar', ...s, size, at });
const dial = (s: Omit<GaugeEl, 'kind' | 'at'>, at: Rect): GaugeEl => ({ kind: 'gauge', ...s, sweep: 270, size: 'l', at });

/** Getting a jump ready: the spool has begun, or the quantum mode is on. */
const PREPARING: Rule = { any: [SPOOLING, { signal: 'control.operator_mode', is: 'QUANTUM' }] };

/**
 * What the drive waits for, as the next thing to do; and, for half a minute after a jump, that you
 * are there. Ready is read from the spool and the calibration, both full: not from an alert, which
 * a player may switch off and which only says the ship is high enough. Under the quantum floor no
 * jump goes, so that comes first, but only while a jump is being got ready: flying low over a moon
 * with the drive at rest is no warning. A drive that is off says so; it spools nothing.
 */
const news = (at: Rect): BannerEl => ({
  kind: 'banner',
  at,
  items: [
    { when: { all: [{ signal: 'game.log.quantum_arrived.since', below: 30 }, { signal: STATE, not: 'traveling' }] }, text: 'Arrived', tone: 'ok' },
    { when: { all: [{ signal: 'ship.quantum.floor', is: 'low' }, BEFORE_JUMP, PREPARING] }, text: 'Too low: climb', tone: 'warn' },
    { when: { all: [BEFORE_JUMP, SPOOLED, CALIBRATED] }, text: 'Jump ready', tone: 'ok' },
    { when: { all: [BEFORE_JUMP, SPOOLED] }, text: 'Align to your target', tone: 'dim' },
    { when: { all: [BEFORE_JUMP, SPOOLING] }, text: 'Spooling', tone: 'dim' },
    { when: { signal: STATE, is: 'cooldown' }, text: 'Drive cooling down', tone: 'dim' },
  ],
  calm: 'Drive idle',
});
const OFF: Rule = { signal: STATE, is: 'off' };
/** In place of `news` while the drive is off (a banner holds six messages). */
const newsOff = (at: Rect): BannerEl => ({ kind: 'banner', at, items: [{ when: OFF, text: 'Drive off', tone: 'dim' }], calm: 'Drive idle' });

/** What shows before the jump, in it, and in a jump the game sends no figures of; one place on the panel. */
function halves(at: Rect, before: Element[], during: Element[], blind: Element[], off?: Element[]): StackEl {
  return { kind: 'stack', at, cases: [{ when: measured, elements: during }, { when: travelling, elements: blind }, ...(off ? [{ when: OFF, elements: off }] : [])], else: before };
}
const noFigures = (at: Rect): Element => ({ kind: 'text', at, size: 'l', role: 'note', text: 'No arrival time from the game' });

/** The jump as a picture (jumpView.ts): the portal as the drive calibrates, the tunnel, the time left. */
const view = (at: Rect): JumpViewEl => ({ kind: 'jump_view', at, size: 'l' });

const floor = { kind: 'readout', signal: 'ship.quantum.floor', label: 'Path', map: { clear: 'Clear path', low: 'Too low' }, tones: [{ is: 'low', tone: 'warn' }] } satisfies Omit<ReadoutEl, 'at'>;
const mode = { kind: 'readout', signal: 'control.master_mode', label: 'Mode', map: { NAV: 'NAV', SCM: 'SCM', STEALTH: 'Stealth' } } satisfies Omit<ReadoutEl, 'at'>;
const drive = { kind: 'readout', signal: 'ship.lamp.qdrv', label: 'Drive', map: { off: 'Off', nominal: 'OK', minor: 'Minor fault', major: 'Major fault', unknown: 'Unknown' } } satisfies Omit<ReadoutEl, 'at'>;
const tank = { kind: 'readout', ...fuel, label: 'Fuel', format: 'percent' } satisfies Omit<ReadoutEl, 'at'>;
const nav = { kind: 'button', action: 'v_master_mode_set_nav' } satisfies Omit<ButtonEl, 'at'>;
const quantumMode = { kind: 'button', action: 'v_set_quantum_mode' } satisfies Omit<ButtonEl, 'at'>;
const starmap = { kind: 'button', action: 'v_starmap', label: 'Starmap', icon: 'map' } satisfies Omit<ButtonEl, 'at'>;

const FAULT: Rule = { any: [{ signal: 'ship.lamp.qdrv', is: 'minor' }, { signal: 'ship.lamp.qdrv', is: 'major' }] };
const SHORT: Rule = { signal: 'ship.fuel.quantum', between: [0.005, 0.205] };
const FLOOR: Rule = { any: [{ signal: 'ship.quantum.floor', is: 'clear' }, { signal: 'ship.quantum.floor', is: 'low' }] };

/**
 * Four checks at the four places `[a, b, c, d]`, the first two larger. All well: the path and the
 * mode lead. A drive fault or little fuel takes the large places. The floor is known only near a planet or
 * moon, and not in a jump: without it the mode has both places.
 */
function check(at: Rect, [a, b, c, d]: readonly [Rect, Rect, Rect, Rect]): StackEl {
  const wide: Rect = a[1] === b[1] ? [a[0], a[1], a[2] + b[2], a[3]] : [a[0], a[1], a[2], a[3] + b[3]];
  return {
    kind: 'stack',
    at,
    cases: [
      { when: { any: [FAULT, SHORT] }, elements: [{ ...drive, size: 'xl', at: a }, { ...tank, size: 'xl', at: b }, { ...floor, at: c }, { ...mode, at: d }] },
      { when: FLOOR, elements: [{ ...floor, size: 'xl', at: a }, { ...mode, size: 'xl', at: b }, { ...drive, size: 'l', at: c }, { ...tank, size: 'l', at: d }] },
    ],
    // The lower two as large as their room allows: no hole between the mode and them.
    else: [{ ...mode, size: 'xl', at: wide }, { ...drive, size: 'l', at: c }, { ...tank, size: 'l', at: d }],
  };
}

const JUMP_VIEW: PanelBody = {
  name: 'Jump view',
  title: 'Jump',
  size: { default: [12, 8], min: [9, 6], max: [24, 12] },
  needs: flying,
  elements: [
    { ...phases, at: [0, 0, 24, 4] },
    view([0, 5, 15, 19]),
    halves(
      [16, 5, 8, 19],
      [news([16, 5, 8, 6]), bar(spool, [16, 12, 8, 6]), bar(calibration, [16, 18, 8, 6])],
      [{ ...distance, size: 'l', at: [16, 5, 8, 8] }, { ...ringDone, at: [16, 13, 8, 11] }],
      [dial(fuel, [16, 5, 8, 19])],
    ),
  ],
  shapes: {
    strip: {
      elements: [
        { ...phases, at: [0, 0, 24, 6] },
        view([0, 7, 11, 17]),
        halves(
          [12, 7, 12, 17],
          [news([12, 7, 12, 5]), bar(spool, [12, 12, 12, 6]), bar(calibration, [12, 18, 12, 6])],
          [{ ...distance, size: 'xl', at: [12, 7, 12, 9] }, bar(done, [12, 16, 12, 8])],
          [dial(fuel, [12, 7, 12, 17])],
        ),
      ],
    },
    // Near square (an upright phone's page, full width; the jump on a 16:9 screen): the picture
    // takes the left half at its full height, so it is as large as the panel allows, and the
    // bars keep half the width each, one over the other and whole.
    desk: {
      elements: [
        { ...phases, at: [0, 0, 24, 4] },
        view([0, 4, 12, 20]),
        halves(
          [12, 4, 12, 20],
          [news([12, 4, 12, 6]), bar(spool, [12, 10, 12, 7]), bar(calibration, [12, 17, 12, 7])],
          [{ ...distance, size: 'l', at: [12, 4, 12, 9] }, bar(done, [12, 13, 12, 11])],
          [dial(fuel, [12, 4, 12, 20])],
        ),
      ],
    },
    tall: {
      elements: [
        { ...phases, at: [0, 0, 24, 3] },
        view([0, 3, 24, 15]),
        halves(
          [0, 18, 24, 6],
          [news([0, 18, 24, 2]), bar(spool, [0, 20, 12, 4]), bar(calibration, [12, 20, 12, 4])],
          [{ ...distance, at: [0, 18, 12, 6] }, bar(done, [12, 18, 12, 6])],
          [dial(fuel, [0, 18, 24, 6])],
        ),
      ],
    },
    column: {
      elements: [
        { ...phases, at: [0, 0, 24, 6] },
        view([0, 6, 24, 12]),
        halves(
          [0, 18, 24, 6],
          [news([0, 18, 24, 2]), bar(spool, [0, 20, 24, 2]), bar(calibration, [0, 22, 24, 2])],
          [{ ...distance, at: [0, 18, 24, 3] }, bar(done, [0, 21, 24, 3])],
          [bar(fuel, [0, 18, 24, 6])],
        ),
      ],
    },
  },
};

/** From the spool to the drive's rest after it: the picture has something to show. */
const JUMPING: Rule = { any: [{ signal: STATE, is: 'aligning' }, travelling, { signal: STATE, is: 'cooldown' }, SPOOLING] };
const hydrogen = { signal: 'ship.fuel.hydrogen', label: 'Hydrogen', tones: [{ below: 0.11, tone: 'danger' }, { below: 0.21, tone: 'warn' }] } satisfies Omit<GaugeEl, 'kind' | 'at'>;
const lately = (at: Rect): ChartEl => ({ kind: 'chart', at, items: [{ signal: 'ship.hull', label: 'Hull' }, { signal: 'ship.shield', label: 'Shields' }], window_s: 600 });
/** The jump view while there is a jump; without one its room goes to the tanks and how hull and shields went. */
const trip = (jump: readonly Element[], rest: Element[]): { elements: Element[] } => ({ elements: [{ kind: 'stack', at: [0, 0, 24, 24], cases: [{ when: JUMPING, elements: [...jump] }], else: rest }] });
const jumpIn = (s: 'strip' | 'desk' | 'tall' | 'column') => JUMP_VIEW.shapes![s]!.elements;
const REST: Element[] = [dial(hydrogen, [0, 0, 12, 13]), dial({ ...fuel, label: 'Quantum' }, [12, 0, 12, 13]), lately([0, 14, 24, 10])];
const REST_ROW: Element[] = [dial(hydrogen, [0, 0, 6, 24]), dial({ ...fuel, label: 'Quantum' }, [6, 0, 6, 24]), lately([13, 0, 11, 24])];
const TRIP: Pick<PanelBody, 'elements' | 'shapes'> = { ...trip(JUMP_VIEW.elements, REST), shapes: { strip: trip(jumpIn('strip'), REST_ROW), desk: trip(jumpIn('desk'), REST), tall: trip(jumpIn('tall'), REST), column: trip(jumpIn('column'), REST) } };

export default panels({
  id: 'quantum',
  label: 'Quantum',
  order: 50,
  panels: {
    'builtin-quantum': {
      name: 'Quantum',
      title: 'Quantum',
      size: { default: [7, 5], min: [7, 4], max: [12, 8] },
      needs: flying,
      elements: [
        phase([0, 0, 14, 8], 'l'),
        { ...tank, label: 'Fuel', at: [15, 0, 9, 8] },
        halves(
          [0, 8, 24, 16],
          [bar(spool, [0, 8, 24, 8]), bar(calibration, [0, 16, 24, 8])],
          [{ ...eta, size: 'l', at: [0, 8, 11, 9] }, { ...distance, at: [11, 8, 13, 9] }, bar(done, [0, 17, 24, 7])],
          [noFigures([0, 10, 24, 6])],
        ),
      ],
      shapes: {
        strip: {
          elements: [
            phase([0, 0, 8, 14], 'l'),
            { ...tank, label: 'Fuel', at: [0, 14, 8, 10] },
            halves(
              [9, 0, 15, 24],
              [bar(spool, [9, 0, 15, 12]), bar(calibration, [9, 12, 15, 12])],
              [{ ...eta, size: 'l', at: [9, 0, 6, 14] }, { ...distance, at: [15, 0, 9, 14] }, bar(done, [9, 14, 15, 10])],
              [noFigures([9, 8, 15, 8])],
            ),
          ],
        },
        tall: {
          elements: [
            phase([0, 0, 24, 6], 'l'),
            halves(
              [0, 6, 24, 13],
              [bar(spool, [0, 6, 24, 6]), bar(calibration, [0, 12, 24, 6])],
              [{ ...eta, size: 'l', at: [0, 6, 24, 5] }, { ...distance, at: [0, 11, 24, 4] }, bar(done, [0, 15, 24, 4])],
              [noFigures([0, 9, 24, 4])],
            ),
            { ...tank, label: 'Fuel', at: [0, 19, 24, 5] },
          ],
        },
        column: {
          elements: [
            phase([0, 0, 24, 6], 'l'),
            halves(
              [0, 6, 24, 13],
              [bar(spool, [0, 6, 24, 6]), bar(calibration, [0, 12, 24, 6])],
              [{ ...eta, size: 'l', at: [0, 6, 24, 5] }, { ...distance, at: [0, 11, 24, 4] }, bar(done, [0, 15, 24, 4])],
              [noFigures([0, 9, 24, 4])],
            ),
            { ...tank, label: 'Fuel', at: [0, 19, 24, 5] },
          ],
        },
      },
    },
    'builtin-jump-large': {
      name: 'Jump, large',
      title: 'Jump',
      size: { default: [14, 8], min: [10, 6], max: [24, 12] },
      needs: flying,
      // The phases on top in every shape; under them what the phase is about.
      elements: [
        { ...phases, at: [0, 0, 24, 5] },
        halves(
          [0, 6, 24, 18],
          [news([0, 6, 24, 5]), dial(spool, [0, 11, 12, 13]), dial(calibration, [12, 11, 12, 13])],
          [{ ...eta, size: 'xl', at: [0, 6, 14, 10] }, { ...distance, size: 'xl', at: [0, 16, 14, 8] }, { ...ringDone, at: [15, 6, 9, 18] }],
          [noFigures([0, 11, 12, 8]), dial(fuel, [12, 6, 12, 18])],
          [newsOff([0, 6, 24, 5]), dial(spool, [0, 11, 12, 13]), dial(calibration, [12, 11, 12, 13])],
        ),
      ],
      shapes: {
        strip: {
          elements: [
            { ...phases, at: [0, 0, 24, 6] },
            halves(
              [0, 7, 24, 17],
              [news([0, 7, 8, 17]), dial(spool, [8, 7, 8, 17]), dial(calibration, [16, 7, 8, 17])],
              [{ ...eta, size: 'xl', at: [0, 7, 8, 17] }, { ...distance, size: 'xl', at: [8, 7, 9, 17] }, { ...ringDone, at: [17, 7, 7, 17] }],
              [noFigures([0, 11, 12, 8]), dial(fuel, [12, 7, 12, 17])],
          [newsOff([0, 7, 8, 17]), dial(spool, [8, 7, 8, 17]), dial(calibration, [16, 7, 8, 17])],
            ),
          ],
        },
        tall: {
          elements: [
            { ...phases, at: [0, 0, 24, 3] },
            halves(
              [0, 4, 24, 20],
              [news([0, 4, 24, 4]), dial(spool, [0, 8, 24, 8]), dial(calibration, [0, 16, 24, 8])],
              [{ ...eta, size: 'xl', at: [0, 4, 13, 6] }, { ...distance, size: 'l', at: [13, 4, 11, 6] }, { ...ringDone, at: [0, 10, 24, 14] }],
              [noFigures([0, 5, 24, 3]), dial(fuel, [0, 9, 24, 14])],
          [newsOff([0, 4, 24, 4]), dial(spool, [0, 8, 24, 8]), dial(calibration, [0, 16, 24, 8])],
            ),
          ],
        },
        column: {
          elements: [
            { ...phases, at: [0, 0, 24, 8] },
            halves(
              [0, 9, 24, 15],
              [news([0, 9, 24, 3]), dial(spool, [0, 12, 24, 6]), dial(calibration, [0, 18, 24, 6])],
              [{ ...eta, size: 'xl', at: [0, 9, 24, 4] }, { ...distance, size: 'l', at: [0, 13, 24, 3] }, { ...ringDone, at: [0, 16, 24, 8] }],
              [noFigures([0, 9, 24, 3]), dial(fuel, [0, 13, 24, 11])],
          [newsOff([0, 9, 24, 3]), dial(spool, [0, 12, 24, 6]), dial(calibration, [0, 18, 24, 6])],
            ),
          ],
        },
      },
    },
    // The jump as a picture, large, with the phases over it. Beside it what the picture does not
    // say: before the jump what the drive waits for, spool and calibration; in it the distance left
    // and how much is done (the picture says the time left); in a jump without figures, the fuel.
    'builtin-jump-view': JUMP_VIEW,
    // A passenger's figure (the Everywhere design): in a ground vehicle too, which has no jump.
    'builtin-trip': {
      name: 'The jump, or what is left',
      title: 'Trip',
      size: { default: [14, 8], min: [12, 8], max: [24, 12] },
      needs: inShip,
      ...TRIP,
    },
    'builtin-jump-check': {
      name: 'Jump check',
      title: 'Jump checks',
      size: { default: [12, 5], min: [10, 4], max: [16, 12] },
      needs: forSeat(flying, 'pilot'),
      elements: [
        check([0, 0, 24, 14], [[0, 0, 14, 7], [14, 0, 10, 7], [0, 7, 14, 7], [14, 7, 10, 7]]),
        { ...nav, at: [0, 14, 8, 10] },
        { ...quantumMode, at: [8, 14, 8, 10] },
        { ...starmap, at: [16, 14, 8, 10] },
      ],
      shapes: {
        strip: {
          elements: [
            check([0, 0, 15, 24], [[0, 0, 8, 13], [8, 0, 7, 13], [0, 13, 8, 11], [8, 13, 7, 11]]),
            { ...nav, at: [16, 0, 8, 8] },
            { ...quantumMode, at: [16, 8, 8, 8] },
            { ...starmap, at: [16, 16, 8, 8] },
          ],
        },
        tall: {
          elements: [
            check([0, 0, 24, 15], [[0, 0, 24, 4], [0, 4, 24, 4], [0, 8, 24, 4], [0, 12, 24, 3]]),
            { ...nav, at: [0, 15, 24, 3] },
            { ...quantumMode, at: [0, 18, 24, 3] },
            { ...starmap, at: [0, 21, 24, 3] },
          ],
        },
        column: {
          elements: [
            check([0, 0, 24, 15], [[0, 0, 24, 4], [0, 4, 24, 4], [0, 8, 24, 4], [0, 12, 24, 3]]),
            { ...nav, at: [0, 15, 24, 3] },
            { ...quantumMode, at: [0, 18, 24, 3] },
            { ...starmap, at: [0, 21, 24, 3] },
          ],
        },
      },
    },
  },
});
