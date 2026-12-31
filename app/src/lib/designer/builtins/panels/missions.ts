/**
 * Built-in panels: missions and the session (docs/plans/specs/v2-panel-designer.md, "Adding
 * built-ins"). Counts and times, and lists from the player's own log (`logbook`): those name
 * contracts and their steps, so they are drawn in the windows of the PC only and never leave it.
 * No giver and no money in any of them. Read-only data; one author at a time owns this file.
 */
import type { Element, GaugeEl, ProgressEl, ReadoutEl, Rect, StackEl, TextSize, TimerEl } from '../../panel.ts';
import type { Rule } from '../../rules.ts';
import { panels } from '../_panels.ts';

type Fig = Omit<ReadoutEl, 'at'>;
const count = (signal: string, label: string): Fig => ({ kind: 'readout', signal, label, format: 'int' });
/** A count of things that went wrong or have not happened: nothing at 0, so the rest stands out. */
const quiet = (signal: string, label: string): Fig => ({ ...count(signal, label), tones: [{ is: 0, tone: 'dim' }] });

const active = quiet('mission.active.count', 'Contracts active');
const ends = { kind: 'timer', signal: 'mission.tracked.ends_at', label: 'Time left', done_text: 'Over' } satisfies Omit<TimerEl, 'at'>;

const NONE: Rule = { signal: 'mission.tracked.present', is: false };
const TRACKED: Rule = { signal: 'mission.tracked.present', is: true };
/** The time left; a contract without a limit says so instead of N/A. */
const left = (at: Rect, size: TextSize): StackEl => ({
  kind: 'stack',
  at,
  cases: [
    { when: { signal: 'mission.tracked.ends_at', above: 0 }, elements: [{ ...ends, size, at }] },
    { when: TRACKED, elements: [{ kind: 'readout', signal: 'mission.tracked.present', label: 'Time left', map: { true: 'No limit known' }, tones: [{ is: true, tone: 'dim' }], at }] },
  ],
  else: [{ ...ends, size, at }],
});
/** The steps, "1 of 3", in as many parts; a contract that lists none says so. */
const stepsDone = (at: Rect, style: 'ring' | 'bar'): StackEl => {
  const el = { kind: 'progress', signal: 'mission.tracked.objectives_done', goal_signal: 'mission.tracked.objectives_total', label: 'Steps', done_text: 'All done', style, at } satisfies ProgressEl;
  return {
    kind: 'stack',
    at,
    cases: [
      { when: { signal: 'mission.tracked.objectives_total', above: 0 }, elements: [el] },
      { when: TRACKED, elements: [{ kind: 'readout', signal: 'mission.tracked.present', label: 'Steps', map: { true: 'None listed' }, tones: [{ is: true, tone: 'dim' }], size: 'l', at }] },
    ],
    else: [el],
  };
};
const ring = (at: Rect): StackEl => stepsDone(at, 'ring');
const stepBar = (at: Rect): StackEl => stepsDone(at, 'bar');
const tracked = (none: Element[], some: Element[]): Element[] => [{ kind: 'stack', at: [0, 0, 24, 24], cases: [{ when: NONE, elements: none }], else: some }];
const nothing = (at: Rect): Element => ({ kind: 'readout', signal: 'mission.tracked.present', label: 'Tracked', map: { false: 'No contract' }, tones: [{ is: false, tone: 'dim' }], size: 'l', at });

const next = { kind: 'timer', signal: 'mission.cooldown.next_ready_at', label: 'Next one ready in', done_text: 'Ready' } satisfies Omit<TimerEl, 'at'>;
const running = quiet('mission.cooldown.running.count', 'Cooldowns running');
const FREE: Rule = { signal: 'mission.cooldown.running.count', is: 0 };
/** The next one ready leads; with none running the zero does, instead of a clock without a time. */
const cooling = (none: Element[], some: Element[]): Element[] => [{ kind: 'stack', at: [0, 0, 24, 24], cases: [{ when: FREE, elements: none }], else: some }];

const played: Fig = { kind: 'readout', signal: 'mission.session.play_time', label: 'Played', icon: 'clock', format: 'duration' };
const completed = count('mission.session.completed', 'Completed');
const accepted = count('mission.session.accepted', 'Accepted');
const failed = quiet('mission.session.not_completed', 'Unfinished');
const deaths = quiet('mission.session.deaths', 'Deaths');
const lost = quiet('mission.session.ships_lost', 'Ships lost');
const drops = quiet('mission.session.disconnects', 'Disconnects');
// The bands of the app's own health word: degraded under 80, bad under 50.
const server = { kind: 'gauge', signal: 'mission.server.score', label: 'Server', sweep: 270, tones: [{ below: 50, tone: 'danger' }, { below: 80, tone: 'warn' }] } satisfies Omit<GaugeEl, 'at'>;
const prints = quiet('mission.session.blueprints', 'Blueprints');

/** Upright and nearly square: the server and the time on top, the counts in threes under them. */
const DOWN: { elements: Element[] } = {
  elements: [
    { ...server, at: [0, 0, 9, 11] },
    { ...played, size: 'xl', at: [10, 0, 14, 7] },
    { ...prints, size: 'l', at: [10, 7, 14, 5] },
    { ...completed, size: 'l', at: [0, 12, 8, 6] },
    { ...accepted, size: 'l', at: [8, 12, 8, 6] },
    { ...failed, size: 'l', at: [16, 12, 8, 6] },
    { ...deaths, size: 'l', at: [0, 18, 8, 6] },
    { ...lost, size: 'l', at: [8, 18, 8, 6] },
    { ...drops, size: 'l', at: [16, 18, 8, 6] },
  ],
};

const TRACKER_DOWN: { elements: Element[] } = {
  elements: tracked(
    [nothing([0, 0, 24, 14]), { ...active, size: 'l', at: [0, 15, 24, 9] }],
    [ring([0, 0, 24, 14]), left([0, 14, 13, 10], 'l'), { ...active, size: 'l', at: [13, 14, 11, 10] }],
  ),
};

const map = (at: Rect): Element => ({ kind: 'map', at });
/** Steps, time left and the map key under each other. */
const CURRENT_DOWN: { elements: Element[] } = {
  elements: tracked(
    [nothing([0, 0, 24, 14]), { ...active, size: 'l', at: [0, 15, 24, 9] }],
    [stepBar([0, 0, 24, 8]), left([0, 8, 24, 7], 'l'), map([0, 16, 24, 8])],
  ),
};

export default panels({
  id: 'missions',
  label: 'Missions',
  order: 80,
  panels: {
    'builtin-tracker': {
      name: 'Mission tracker',
      title: 'Contract',
      size: { default: [9, 4], min: [9, 4], max: [16, 5] },
      elements: tracked([nothing([0, 0, 13, 24]), { ...active, at: [13, 0, 11, 24] }], [stepBar([0, 0, 13, 24]), left([14, 0, 10, 24], 'l')]),
      shapes: {
        tall: { elements: tracked([nothing([0, 0, 24, 12]), { ...active, at: [0, 12, 24, 12] }], [stepBar([0, 0, 24, 12]), left([0, 12, 24, 12], 'l')]) },
        column: { elements: tracked([nothing([0, 0, 24, 12]), { ...active, at: [0, 12, 24, 12] }], [stepBar([0, 0, 24, 12]), left([0, 12, 24, 12], 'l')]) },
      },
    },
    'builtin-tracker-large': {
      name: 'Mission tracker, large',
      title: 'Contract',
      size: { default: [12, 6], min: [12, 5], max: [24, 9] },
      elements: tracked(
        [nothing([0, 0, 24, 14]), { ...active, size: 'l', at: [0, 15, 24, 9] }],
        [ring([0, 0, 13, 24]), left([14, 0, 10, 12], 'xl'), { ...active, size: 'l', at: [14, 12, 10, 12] }],
      ),
      shapes: { tall: TRACKER_DOWN, column: TRACKER_DOWN },
    },
    'builtin-current-contract': {
      name: 'Current contract',
      title: 'Current contract',
      size: { default: [12, 5], min: [12, 4], max: [24, 8] },
      elements: tracked(
        [nothing([0, 0, 13, 24]), { ...active, size: 'l', at: [13, 0, 11, 24] }],
        [stepBar([0, 0, 13, 12]), left([0, 12, 13, 12], 'l'), map([14, 0, 10, 24])],
      ),
      shapes: {
        strip: {
          elements: tracked(
            [nothing([0, 0, 13, 24]), { ...active, size: 'l', at: [13, 0, 11, 24] }],
            [stepBar([0, 0, 9, 24]), left([10, 0, 6, 24], 'l'), map([16, 0, 8, 24])],
          ),
        },
        tall: CURRENT_DOWN,
        column: CURRENT_DOWN,
      },
    },
    'builtin-cooldowns': {
      name: 'Contract cooldowns',
      title: 'Cooldowns',
      size: { default: [8, 4], min: [7, 4], max: [12, 6] },
      elements: cooling(
        [{ ...running, size: 'xl', at: [0, 0, 24, 24] }],
        [{ ...next, size: 'xl', at: [0, 0, 24, 14] }, { ...running, size: 'l', at: [0, 15, 24, 9] }],
      ),
      shapes: {
        strip: {
          elements: cooling(
            [{ ...running, size: 'xl', at: [0, 0, 24, 24] }],
            [{ ...next, size: 'xl', at: [0, 0, 13, 24] }, { ...running, size: 'l', at: [13, 0, 11, 24] }],
          ),
        },
      },
    },
    'builtin-contract-steps': {
      name: 'Contract steps',
      title: 'Contract steps',
      size: { default: [12, 6], min: [10, 3], max: [24, 12] },
      elements: [{ kind: 'logbook', of: 'steps', size: 'l', at: [0, 0, 24, 24] }],
    },
    'builtin-contracts-open': {
      name: 'Open contracts',
      title: 'Open contracts',
      size: { default: [12, 5], min: [10, 3], max: [24, 12] },
      elements: [{ kind: 'logbook', of: 'contracts', size: 'l', at: [0, 0, 24, 24] }],
    },
    'builtin-cooldown-list': {
      name: 'Cooldowns by contract',
      title: 'Cooldowns',
      size: { default: [10, 5], min: [10, 3], max: [24, 12] },
      elements: [{ kind: 'logbook', of: 'cooldowns', size: 'l', at: [0, 0, 24, 24] }],
    },
    'builtin-sessions': {
      name: 'Earlier sessions',
      title: 'Earlier sessions',
      size: { default: [12, 6], min: [10, 3], max: [24, 12] },
      elements: [{ kind: 'logbook', of: 'sessions', size: 'l', at: [0, 0, 24, 24] }],
    },
    'builtin-totals': {
      name: 'Totals',
      title: 'Totals',
      size: { default: [10, 6], min: [10, 3], max: [24, 12] },
      elements: [{ kind: 'logbook', of: 'totals', size: 'l', at: [0, 0, 24, 24] }],
    },
    'builtin-session': {
      name: 'Session',
      title: 'Session',
      size: { default: [9, 4], min: [9, 4], max: [16, 6] },
      elements: [
        { ...played, size: 'xl', at: [0, 0, 24, 13] },
        { ...completed, size: 'l', at: [0, 14, 8, 10] },
        { ...accepted, size: 'l', at: [8, 14, 8, 10] },
        { ...deaths, size: 'l', at: [16, 14, 8, 10] },
      ],
      shapes: {
        strip: {
          elements: [
            { ...played, size: 'xl', at: [0, 0, 7, 24] },
            { ...completed, size: 'l', at: [7, 0, 6, 24] },
            { ...accepted, size: 'l', at: [13, 0, 6, 24] },
            { ...deaths, size: 'l', at: [19, 0, 5, 24] },
          ],
        },
        column: {
          elements: [
            { ...played, size: 'xl', at: [0, 0, 24, 6] },
            { ...completed, size: 'l', at: [0, 6, 24, 6] },
            { ...accepted, size: 'l', at: [0, 12, 24, 6] },
            { ...deaths, size: 'l', at: [0, 18, 24, 6] },
          ],
        },
      },
    },
    'builtin-session-large': {
      name: 'Session, large',
      title: 'This session',
      size: { default: [14, 7], min: [12, 6], max: [24, 12] },
      elements: [
        { ...server, at: [0, 0, 7, 24] },
        { ...played, size: 'xl', at: [8, 0, 10, 9] },
        { ...prints, size: 'l', at: [18, 0, 6, 9] },
        { ...completed, size: 'l', at: [8, 9, 5, 8] },
        { ...accepted, size: 'l', at: [13, 9, 5, 8] },
        { ...failed, size: 'l', at: [18, 9, 6, 8] },
        { ...deaths, size: 'l', at: [8, 17, 5, 7] },
        { ...lost, size: 'l', at: [13, 17, 5, 7] },
        { ...drops, size: 'l', at: [18, 17, 6, 7] },
      ],
      shapes: {
        strip: {
          elements: [
            { ...played, size: 'xl', at: [0, 0, 6, 24] },
            { ...completed, size: 'l', at: [6, 0, 6, 12] },
            { ...accepted, size: 'l', at: [12, 0, 6, 12] },
            { ...failed, size: 'l', at: [18, 0, 6, 12] },
            { ...deaths, size: 'l', at: [6, 12, 6, 12] },
            { ...lost, size: 'l', at: [12, 12, 6, 12] },
            { ...drops, size: 'l', at: [18, 12, 6, 12] },
          ],
        },
        desk: DOWN,
        tall: DOWN,
        column: {
          elements: [
            { ...server, at: [0, 0, 24, 6] },
            { ...played, size: 'xl', at: [0, 6, 24, 4] },
            { ...completed, size: 'l', at: [0, 11, 12, 3] },
            { ...accepted, size: 'l', at: [12, 11, 12, 3] },
            { ...failed, size: 'l', at: [0, 14, 12, 3] },
            { ...prints, size: 'l', at: [12, 14, 12, 3] },
            { ...deaths, size: 'l', at: [0, 17, 12, 3] },
            { ...lost, size: 'l', at: [12, 17, 12, 3] },
            { ...drops, size: 'l', at: [0, 20, 24, 4] },
          ],
        },
      },
    },
  },
});
