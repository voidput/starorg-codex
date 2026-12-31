/**
 * Built-in panels: mining and salvage (docs/plans/specs/v2-panel-designer.md, "Adding built-ins").
 * The game sends no laser power, charge, rock mass or resistance, so nothing here suggests one: how
 * the ship hangs over the rock, the buttons there are, and the refinery's notices. Read-only data;
 * one author at a time owns this file.
 */
import type { ButtonEl, Element, LampEl, ReadoutEl, Rect, StackEl, TapeEl } from '../../panel.ts';
import type { Rule } from '../../rules.ts';
import { gunSeat, panels, pilotSeat } from '../_panels.ts';

const height = { kind: 'readout', signal: 'ship.altitude_radar', label: 'To ground', format: 'distance' } satisfies Omit<ReadoutEl, 'at'>;
// The drift, on a scale round zero: still is what a hover wants.
const scale = { kind: 'tape', signal: 'ship.vertical_speed', step: 5, span: 40 } satisfies Omit<TapeEl, 'at'>;
const speed = { kind: 'readout', signal: 'ship.speed', label: 'Speed', format: 'int' } satisfies Omit<ReadoutEl, 'at'>;
// Sinking faster than a careful hover: our own limit, no alert rule has one.
const climb = { kind: 'readout', signal: 'ship.vertical_speed', label: 'Vertical speed', format: 'int', tones: [{ below: -10, tone: 'warn' }] } satisfies Omit<ReadoutEl, 'at'>;
const near = { kind: 'lamp', signal: 'ship.lamp.prox', label: 'Proximity', map: { off: 'Clear', nominal: 'Clear', minor: 'Close', major: 'Too close', unknown: 'Unknown' } } satisfies Omit<LampEl, 'at'>;

/** Over ground the height leads; in open space (no radar height) the speed does. No data at all: the first. */
const OVER_GROUND: Rule = { signal: 'ship.altitude_radar', above: -1_000_000 };
const IN_SPACE: Rule = { signal: 'ship.speed', above: -1 };
const hover = (ground: Element[], space: Element[]): StackEl => ({
  kind: 'stack',
  at: [0, 0, 24, 24],
  cases: [{ when: OVER_GROUND, elements: ground }, { when: IN_SPACE, elements: space }],
  else: ground,
});
const noGround = (at: Rect): Element => ({ kind: 'text', size: 'l', text: 'No ground below', at });

// The action's own words without the panel's ("Mining", "Salvage"): a key adds a caption only where
// its label says something its action does not.
type Key = Omit<ButtonEl, 'at'>;
const mine: Key = { kind: 'button', action: 'v_set_mining_mode', icon: 'pickaxe' };
const salvage: Key = { kind: 'button', action: 'v_set_salvage_mode', icon: 'hammer' };
const fly: Key = { kind: 'button', action: 'v_set_flight_mode', icon: 'rocket' };
const scan: Key = { kind: 'button', action: 'v_set_scan_mode', icon: 'scan-search' };
const ping: Key = { kind: 'button', action: 'v_invoke_ping', label: 'Radar ping', icon: 'radio' };
const laser: Key = { kind: 'button', action: 'v_toggle_mining_laser_type', label: 'Laser type', icon: 'zap' };
const use = (n: 1 | 2 | 3): Key => ({ kind: 'button', action: `v_mining_use_consumable${n}`, label: `Consumable ${n}`, icon: 'gem' });

const left: Key = { kind: 'button', action: 'v_salvage_focus_left', label: 'Focus left', icon: 'arrow-left' };
const both: Key = { kind: 'button', action: 'v_salvage_focus_all_heads', label: 'All heads', icon: 'circle-dot' };
const right: Key = { kind: 'button', action: 'v_salvage_focus_right', label: 'Focus right', icon: 'arrow-right' };
const fracture: Key = { kind: 'button', action: 'v_salvage_focus_fracture', label: 'Fracture', icon: 'zap' };
const dust: Key = { kind: 'button', action: 'v_salvage_focus_disintegrate', label: 'Disintegrate', icon: 'sparkles' };
const gimbal: Key = { kind: 'button', action: 'v_salvage_toggle_gimbal_mode', label: 'Gimbal mode', icon: 'crosshair' };
const axis: Key = { kind: 'button', action: 'v_salvage_toggle_beam_spacing_axis', label: 'Beam spacing axis', icon: 'locate-fixed' };

/** Keys in rows of equal cells, filling the panel. */
function rows(...lines: Key[][]): { elements: ButtonEl[] } {
  const edge = (i: number, n: number) => Math.round((24 * i) / n);
  const across = (i: number, n: number): [number, number] => [edge(i, n), edge(i + 1, n) - edge(i, n)];
  return {
    elements: lines.flatMap((line, y) =>
      line.map((k, x): ButtonEl => {
        const [cx, w] = across(x, line.length);
        const [cy, h] = across(y, lines.length);
        return { ...k, at: [cx, cy, w, h] };
      }),
    ),
  };
}

/** Two columns on a phone, the right one a little wider: put the longer names there. */
const pairs = (...lines: [Key, Key][]): { elements: ButtonEl[] } => ({
  elements: rows(...lines).elements.map((b): ButtonEl => ({ ...b, at: b.at[0] ? [11, b.at[1], 13, b.at[3]] : [0, b.at[1], 11, b.at[3]] })),
});
/** Without its icon, for a name that needs the room. */
const words = ({ icon: _, ...k }: Key): Key => k;
const MINE_TWO = pairs([mine, laser], [scan, use(1)], [ping, use(2)], [fly, use(3)]);
const SALVAGE_TWO = pairs([salvage, gimbal], [left, right], [axis, both], [words(fracture), words(dust)]);
const MINE_ROWS = rows([mine, scan, ping, fly], [laser, use(1), use(2), use(3)]);
const SALVAGE_ROWS = rows([salvage, left, both, right], [gimbal, axis, fracture, dust]);
const MINE_ONE = rows([mine], [scan], [ping], [fly], [laser], [use(1)], [use(2)], [use(3)]);
const SALVAGE_ONE = rows([salvage], [left], [both], [right], [gimbal], [axis], [fracture], [dust]);
/** The keys of the tool in use: salvage in its mode, mining otherwise. */
const tool = (mining: { elements: ButtonEl[] }, salvaging: { elements: ButtonEl[] }): { elements: Element[] } => ({
  elements: [{ kind: 'stack', at: [0, 0, 24, 24], cases: [{ when: { signal: 'control.operator_mode', is: 'SALVAGE' }, elements: salvaging.elements }], else: mining.elements }],
});

const orders = { kind: 'readout', signal: 'alert.refinery_done', label: 'Refinery done', icon: 'package', format: 'int', tones: [{ is: 0, tone: 'dim' }] } satisfies Omit<ReadoutEl, 'at'>;
/**
 * The game logs no collection, and the count only grows until the app restarts: "Collect" is said
 * for ten minutes after the last notice, then how long ago it was, so a collected order does not
 * keep asking.
 */
const RECENT_S = 600;
const collect = (at: Rect): StackEl => ({
  kind: 'stack',
  at,
  cases: [
    { when: { signal: 'game.log.refinery_done.since', below: RECENT_S }, elements: [{ kind: 'text', size: 'l', text: 'Collect at the refinery', at }] },
    { when: { signal: 'alert.refinery_done', above: 0 }, elements: [{ kind: 'readout', signal: 'game.log.refinery_done.since', label: 'Last notice, ago', format: 'duration', at }] },
    { when: { signal: 'alert.refinery_done', is: 0 }, elements: [{ kind: 'text', size: 'l', text: 'No notice from a refinery yet', at }] },
  ],
});

export default panels({
  id: 'mining',
  label: 'Mining',
  order: 60,
  panels: {
    'builtin-hover': {
      name: 'Hover',
      title: 'Hover',
      size: { default: [9, 5], min: [9, 5], max: [14, 9] },
      needs: pilotSeat,
      elements: [
        hover(
          [
            { ...height, size: 'xl', at: [0, 0, 24, 10] },
            { ...scale, at: [0, 10, 24, 5] },
            { ...climb, size: 'l', at: [0, 15, 9, 9] },
            { ...speed, size: 'l', at: [9, 15, 7, 9] },
            { ...near, size: 'l', at: [16, 15, 8, 9] },
          ],
          [
            { ...speed, size: 'xl', at: [0, 0, 24, 15] },
            noGround([0, 15, 14, 9]),
            { ...near, size: 'l', at: [15, 15, 9, 9] },
          ],
        ),
      ],
      shapes: {
        tall: {
          elements: [
            hover(
              [
                { ...height, size: 'xl', at: [0, 0, 24, 8] },
                { ...scale, at: [0, 8, 24, 4] },
                { ...climb, size: 'l', at: [0, 13, 12, 5] },
                { ...speed, size: 'l', at: [12, 13, 12, 5] },
                { ...near, size: 'l', at: [0, 18, 24, 6] },
              ],
              [{ ...speed, size: 'xl', at: [0, 0, 24, 11] }, noGround([0, 12, 24, 5]), { ...near, size: 'l', at: [0, 18, 24, 6] }],
            ),
          ],
        },
        column: {
          elements: [
            hover(
              [
                { ...height, size: 'xl', at: [0, 0, 24, 6] },
                { ...scale, at: [0, 6, 24, 3] },
                { ...climb, size: 'l', at: [0, 10, 24, 4] },
                { ...speed, size: 'l', at: [0, 14, 24, 4] },
                { ...near, size: 'l', at: [0, 19, 24, 5] },
              ],
              [{ ...speed, size: 'xl', at: [0, 0, 24, 9] }, noGround([0, 10, 24, 6]), { ...near, size: 'l', at: [0, 19, 24, 5] }],
            ),
          ],
        },
      },
    },
    'builtin-mining-controls': {
      name: 'Mining controls',
      title: 'Mining controls',
      size: { default: [16, 7], min: [16, 3], max: [24, 9] },
      needs: gunSeat,
      ...MINE_ROWS,
      shapes: { desk: MINE_TWO, tall: MINE_TWO, column: MINE_ONE },
    },
    'builtin-salvage-controls': {
      name: 'Salvage controls',
      title: 'Salvage controls',
      size: { default: [18, 7], min: [18, 4], max: [24, 9] },
      needs: gunSeat,
      ...SALVAGE_ROWS,
      shapes: { desk: SALVAGE_TWO, tall: SALVAGE_TWO, column: SALVAGE_ONE },
    },
    // One place for both tools, on a page for either (the Everywhere design).
    'builtin-tool-controls': {
      name: 'Tool controls: mining or salvage',
      title: 'Tool controls',
      size: { default: [18, 7], min: [18, 4], max: [24, 9] },
      needs: gunSeat,
      ...tool(MINE_ROWS, SALVAGE_ROWS),
      shapes: { desk: tool(MINE_TWO, SALVAGE_TWO), tall: tool(MINE_TWO, SALVAGE_TWO), column: tool(MINE_ONE, SALVAGE_ONE) },
    },
    'builtin-refinery': {
      name: 'Refinery notices',
      title: 'Refinery',
      size: { default: [6, 3], min: [6, 3], max: [10, 4] },
      elements: [{ ...orders, size: 'xl', at: [0, 0, 24, 15] }, collect([0, 16, 24, 8])],
      shapes: { strip: { elements: [{ ...orders, size: 'l', at: [0, 0, 10, 24] }, collect([11, 0, 13, 24])] } },
    },
  },
});
