/**
 * Built-in panels: quantum (docs/plans/specs/v2-panel-designer.md, "Adding built-ins"). A jump has
 * two halves and the panels follow it: before it the drive's phase, spool and calibration; in it
 * the arrival, the distance left and how much is done, at the same places. Arrival, distance and
 * progress are not sent by every build: a jump without any of them shows what is known instead of
 * a row of N/A. Read-only data; one author at a time owns this file.
 */
import type { BarEl, ButtonEl, Element, GaugeEl, ReadoutEl, Rect, StackEl, TextSize, TimerEl } from '../../panel.ts';
import type { Rule } from '../../rules.ts';
import { panels } from '../_panels.ts';

/** Quantum drives are in ships: hidden on foot and in a ground vehicle. */
const flying = { context: ['ship', 'quantum', 'mining', 'salvage'], empty: 'No ship' } satisfies { context: ('ship' | 'quantum' | 'mining' | 'salvage')[]; empty: string };

const STATE = 'ship.quantum.state';
const travelling: Rule = { signal: STATE, is: 'traveling' };
/** The game sends at least one of the jump's own figures. */
const measured: Rule = {
  all: [travelling, { any: [{ signal: 'ship.quantum.eta', above: -1 }, { signal: 'ship.quantum.distance', above: -1 }, { signal: 'ship.quantum.progress', above: -1 }] }],
};
const spooled: Rule = { signal: 'ship.quantum.spool', above: 0.985 };
const calibrated: Rule = { signal: 'ship.quantum.calibration', above: 0.985 };
const idle: Rule = { signal: STATE, is: 'idle' };

const WORDS = { off: 'Off', idle: 'Idle', aligning: 'Aligning', traveling: 'In travel', cooldown: 'Cooling down' };
/** The drive's phase in words; an idle drive says how far along it is. */
function phase(at: Rect, size: TextSize): StackEl {
  const say = (word: string, tones?: ReadoutEl['tones']): ReadoutEl => ({ kind: 'readout', at, size, signal: STATE, label: 'Drive', map: { ...WORDS, idle: word }, tones: tones ?? [{ is: 'off', tone: 'dim' }] });
  return {
    kind: 'stack',
    at,
    cases: [
      { when: { all: [idle, spooled, calibrated] }, elements: [say('Ready', [{ is: 'idle', tone: 'ok' }])] },
      { when: { all: [idle, spooled] }, elements: [say('Spooled')] },
      { when: { all: [idle, { signal: 'ship.quantum.spool', above: 0 }] }, elements: [say('Spooling')] },
    ],
    else: [say('Idle')],
  };
}

const eta = { kind: 'timer', signal: 'ship.quantum.eta', label: 'Arrival in', done_text: 'Arriving' } satisfies Omit<TimerEl, 'at'>;
// Metres with separators: the `distance` format stops at kilometres and writes ten figures in a row.
const distance = { kind: 'readout', signal: 'ship.quantum.distance', label: 'Distance left', format: 'int' } satisfies Omit<ReadoutEl, 'at'>;
const done = { signal: 'ship.quantum.progress', label: 'Jump done' };
const spool = { signal: 'ship.quantum.spool', label: 'Spool' };
const calibration = { signal: 'ship.quantum.calibration', label: 'Calibration' };
/** The limit of the alert rule `quantum_low`. */
const LOW_FUEL: ReadoutEl['tones'] = [{ below: 0.2, tone: 'warn' }];
const fuel = { signal: 'ship.fuel.quantum', label: 'Quantum fuel', tones: LOW_FUEL };

const bar = (s: Omit<BarEl, 'kind' | 'at'>, at: Rect, size: TextSize = 'm'): BarEl => ({ kind: 'bar', ...s, size, at });
const dial = (s: Omit<GaugeEl, 'kind' | 'at'>, at: Rect): GaugeEl => ({ kind: 'gauge', ...s, sweep: 270, size: 'l', at });

/** What shows before the jump, in it, and in a jump the game sends no figures of; one place on the panel. */
function halves(at: Rect, before: Element[], during: Element[], blind: Element[]): StackEl {
  return { kind: 'stack', at, cases: [{ when: measured, elements: during }, { when: travelling, elements: blind }], else: before };
}
const noFigures = (at: Rect): Element => ({ kind: 'text', at, size: 'l', role: 'note', text: 'No arrival time from the game' });

const floor = { kind: 'readout', signal: 'ship.quantum.floor', label: 'Altitude', map: { clear: 'Clear', low: 'Too low' }, tones: [{ is: 'low', tone: 'warn' }, { is: 'clear', tone: 'ok' }] } satisfies Omit<ReadoutEl, 'at'>;
const mode = { kind: 'readout', signal: 'control.master_mode', label: 'Mode', map: { NAV: 'NAV', SCM: 'SCM', STEALTH: 'Stealth' }, tones: [{ is: 'NAV', tone: 'ok' }] } satisfies Omit<ReadoutEl, 'at'>;
const drive = { kind: 'readout', signal: 'ship.lamp.qdrv', label: 'Drive health', map: { off: 'Off', nominal: 'OK', minor: 'Minor fault', major: 'Major fault', unknown: 'Unknown' } } satisfies Omit<ReadoutEl, 'at'>;
const tank = { kind: 'readout', ...fuel, format: 'percent' } satisfies Omit<ReadoutEl, 'at'>;
const nav = { kind: 'button', action: 'v_master_mode_set_nav', label: 'NAV mode', icon: 'locate-fixed' } satisfies Omit<ButtonEl, 'at'>;
const quantumMode = { kind: 'button', action: 'v_set_quantum_mode', label: 'Set quantum mode', icon: 'rocket' } satisfies Omit<ButtonEl, 'at'>;
const starmap = { kind: 'button', action: 'v_starmap', label: 'Starmap', icon: 'map' } satisfies Omit<ButtonEl, 'at'>;

/** The floor is known only near a planet or moon, and not in a jump: without it the rest takes its place. */
function check(at: Rect, near: Element[], far: Element[]): StackEl {
  return { kind: 'stack', at, cases: [{ when: { any: [{ signal: 'ship.quantum.floor', is: 'clear' }, { signal: 'ship.quantum.floor', is: 'low' }] }, elements: near }], else: far };
}

export default panels({
  id: 'quantum',
  label: 'Quantum',
  order: 50,
  panels: {
    'builtin-quantum': {
      name: 'Quantum',
      title: 'Quantum',
      size: { default: [7, 5], min: [6, 4], max: [12, 8] },
      needs: flying,
      elements: [
        phase([0, 0, 14, 8], 'l'),
        { ...tank, label: 'Fuel', at: [15, 0, 9, 8] },
        halves(
          [0, 8, 24, 16],
          [bar(spool, [0, 8, 24, 8]), bar(calibration, [0, 16, 24, 8])],
          [{ ...eta, size: 'l', at: [0, 8, 9, 9] }, { ...distance, at: [9, 8, 15, 9] }, bar(done, [0, 17, 24, 7])],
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
      elements: [
        halves(
          [0, 0, 24, 24],
          [phase([0, 0, 24, 6], 'l'), dial(spool, [0, 6, 12, 18]), dial(calibration, [12, 6, 12, 18])],
          [phase([0, 0, 13, 6], 'l'), { ...eta, size: 'xl', at: [0, 6, 13, 11] }, { ...distance, size: 'l', at: [0, 17, 13, 7] }, dial(done, [13, 0, 11, 24])],
          [phase([0, 0, 13, 6], 'l'), noFigures([0, 9, 13, 7]), dial(fuel, [13, 0, 11, 24])],
        ),
      ],
      shapes: {
        strip: {
          elements: [
            phase([0, 0, 9, 9], 'l'),
            halves(
              [0, 9, 9, 15],
              [bar(fuel, [0, 12, 8, 10])],
              [{ ...eta, size: 'xl', at: [0, 9, 9, 15] }],
              [noFigures([0, 11, 9, 8])],
            ),
            halves(
              [9, 0, 15, 24],
              [dial(spool, [10, 0, 7, 24]), dial(calibration, [17, 0, 7, 24])],
              [{ ...distance, size: 'l', at: [9, 9, 8, 15] }, dial(done, [17, 0, 7, 24])],
              [dial(fuel, [13, 0, 11, 24])],
            ),
          ],
        },
        tall: {
          elements: [
            phase([0, 0, 24, 4], 'l'),
            halves(
              [0, 4, 24, 20],
              [dial(spool, [0, 4, 24, 10]), dial(calibration, [0, 14, 24, 10])],
              [{ ...eta, size: 'xl', at: [0, 4, 24, 5] }, { ...distance, size: 'l', at: [0, 9, 24, 4] }, dial(done, [0, 13, 24, 11])],
              [noFigures([0, 5, 24, 3]), dial(fuel, [0, 9, 24, 14])],
            ),
          ],
        },
        column: {
          elements: [
            phase([0, 0, 24, 5], 'l'),
            halves(
              [0, 5, 24, 19],
              [dial(spool, [0, 5, 24, 9]), dial(calibration, [0, 14, 24, 9])],
              [{ ...eta, size: 'xl', at: [0, 5, 24, 5] }, { ...distance, size: 'l', at: [0, 10, 24, 4] }, dial(done, [0, 14, 24, 9])],
              [noFigures([0, 5, 24, 3]), dial(fuel, [0, 9, 24, 12])],
            ),
          ],
        },
      },
    },
    'builtin-jump-check': {
      name: 'Jump check',
      title: 'Ready to jump?',
      size: { default: [10, 5], min: [9, 4], max: [16, 8] },
      needs: flying,
      elements: [
        check(
          [0, 0, 24, 14],
          [{ ...floor, size: 'l', at: [0, 0, 15, 7] }, { ...mode, size: 'l', at: [15, 0, 9, 7] }, { ...drive, at: [0, 7, 15, 7] }, { ...tank, at: [15, 7, 9, 7] }],
          [{ ...mode, size: 'l', at: [0, 0, 8, 13] }, { ...drive, size: 'l', at: [8, 0, 8, 13] }, { ...tank, size: 'l', at: [16, 0, 8, 13] }],
        ),
        { ...nav, at: [0, 14, 6, 10] },
        { ...quantumMode, at: [6, 14, 12, 10] },
        { ...starmap, at: [18, 14, 6, 10] },
      ],
      shapes: {
        strip: {
          elements: [
            check(
              [0, 0, 15, 24],
              [{ ...floor, size: 'l', at: [0, 0, 8, 12] }, { ...mode, size: 'l', at: [8, 0, 7, 12] }, { ...drive, at: [0, 12, 8, 12] }, { ...tank, at: [8, 12, 7, 12] }],
              [{ ...mode, size: 'l', at: [0, 0, 15, 12] }, { ...drive, at: [0, 12, 8, 12] }, { ...tank, at: [8, 12, 7, 12] }],
            ),
            { ...nav, at: [16, 0, 8, 8] },
            { ...quantumMode, at: [16, 8, 8, 8] },
            { ...starmap, at: [16, 16, 8, 8] },
          ],
        },
        tall: {
          elements: [
            check(
              [0, 0, 24, 14],
              [{ ...floor, size: 'l', at: [0, 0, 24, 4] }, { ...mode, size: 'l', at: [0, 4, 24, 4] }, { ...drive, at: [0, 8, 24, 3] }, { ...tank, at: [0, 11, 24, 3] }],
              [{ ...mode, size: 'l', at: [0, 0, 24, 5] }, { ...drive, at: [0, 5, 24, 4] }, { ...tank, at: [0, 9, 24, 4] }],
            ),
            { ...nav, at: [0, 15, 24, 3] },
            { ...quantumMode, at: [0, 18, 24, 3] },
            { ...starmap, at: [0, 21, 24, 3] },
          ],
        },
        column: {
          elements: [
            check(
              [0, 0, 24, 14],
              [{ ...floor, size: 'l', at: [0, 0, 24, 4] }, { ...mode, size: 'l', at: [0, 4, 24, 4] }, { ...drive, at: [0, 8, 24, 3] }, { ...tank, at: [0, 11, 24, 3] }],
              [{ ...mode, size: 'l', at: [0, 0, 24, 5] }, { ...drive, at: [0, 5, 24, 4] }, { ...tank, at: [0, 9, 24, 4] }],
            ),
            { ...nav, at: [0, 15, 24, 3] },
            { ...quantumMode, at: [0, 18, 24, 3] },
            { ...starmap, at: [0, 21, 24, 3] },
          ],
        },
      },
    },
  },
});
