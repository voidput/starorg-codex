/**
 * Everywhere (docs/plans/specs/cockpit-controls.md, "Not only for ships"): one cockpit whose main page
 * is for what the player does now: flying, a turret, on foot, a ground vehicle, mining or salvage, a
 * passenger. Each has its own pages under it; Missions, Stats, Team, Timers and Session are shared, so
 * always one press away, and stay until the player goes back.
 *
 * - The situations are the page logic's own (pageLogic.ts FOLLOW_RULES) and the seat (`game.mode`).
 *   Quantum travel shows Quantum, under Pilot. A mining or salvage turret has the tool, not the guns.
 * - 24 pages, the most a design holds. So the emotes are with the actions, the refinery with the ship, mining
 *   and salvage are one page, and in a ground vehicle and as a passenger the way to a place is a tab.
 * - An upright phone has no room for the shared tabs: the main pages have keys for them at the bottom.
 * - Not in the game's data, so nowhere here: gun heat, ammunition, a hold's fill, a vehicle's slope.
 * - The header row is the player's own choice for all displays, not part of a design.
 */
import { builtinDesign, page, seatIs, type BuiltinPageBody } from '../_designs.ts';
import type { Rule } from '../../rules.ts';
import { combat } from './combat.ts';
import { gunner } from './gunner.ts';
import { landing } from './landing.ts';
import { missions, stats } from './missions.ts';
import { quantum } from './quantum.ts';
import { status } from './status.ts';
import { team } from './team.ts';

const ALWAYS = 'builtin-always-pages';
const under = (parent: string, p: BuiltinPageBody, id = p.id, name = p.name): BuiltinPageBody => ({ ...p, id, name, parent });
const shared = (p: BuiltinPageBody, id = p.id, name = p.name): BuiltinPageBody => ({ ...p, id, name, shared: true });
/** The same arrangement on a 16:9 screen and a tablet. */
const both = <T,>(f: T): { wide: T; desk: T } => ({ wide: f, desk: f });

const TOOL: Rule = { any: [{ signal: 'control.operator_mode', is: 'MINING' }, { signal: 'control.operator_mode', is: 'SALVAGE' }] };

const pilot = page({
  id: 'pilot',
  name: 'Pilot',
  panels: { line: 'builtin-alert-line', flight: 'builtin-flight-live', ship: 'builtin-shields-large', switches: 'builtin-press-ship', fuel: 'builtin-fuel', wheel: 'builtin-actions-wheel', place: 'builtin-place', pages: ALWAYS },
  forms: {
    strip: { line: [0, 0, 10, 1], place: [10, 0, 7, 1], flight: [0, 1, 10, 6], ship: [10, 1, 7, 7], switches: [0, 7, 10, 5], fuel: [10, 8, 7, 4], wheel: [17, 0, 7, 12] },
    wide: { line: [0, 0, 14, 1], place: [14, 0, 10, 1], flight: [0, 1, 13, 7], ship: [13, 1, 11, 4], switches: [0, 8, 13, 4], fuel: [13, 5, 5, 7], wheel: [18, 5, 6, 7] },
    desk: { line: [0, 0, 24, 1], flight: [0, 1, 13, 5], ship: [13, 1, 11, 5], switches: [0, 6, 16, 4], fuel: [0, 10, 16, 2], wheel: [16, 6, 8, 6] },
    tall: { line: [0, 0, 24, 1], flight: [0, 1, 24, 4], ship: [0, 5, 14, 2], fuel: [14, 5, 10, 2], switches: [0, 7, 24, 4], pages: [0, 11, 24, 1] },
    column: { line: [0, 0, 24, 1], flight: [0, 1, 24, 3], ship: [0, 4, 24, 2], switches: [0, 6, 24, 2], fuel: [0, 8, 24, 1], wheel: [0, 9, 24, 2], pages: [0, 11, 24, 1] },
  },
});

const power = page({
  id: 'power',
  name: 'Power',
  panels: { power: 'builtin-power-large', off: 'builtin-switched-off', ship: 'builtin-shields-large', fuel: 'builtin-fuel' },
  forms: {
    strip: { power: [0, 0, 13, 8], off: [0, 8, 13, 4], ship: [13, 0, 11, 8], fuel: [13, 8, 11, 4] },
    ...both({ power: [0, 0, 14, 8], off: [0, 8, 14, 4], ship: [14, 0, 10, 8], fuel: [14, 8, 10, 4] } as const),
    tall: { power: [0, 0, 24, 5], off: [0, 5, 24, 2], ship: [0, 7, 24, 3], fuel: [0, 10, 24, 2] },
    column: { power: [0, 0, 24, 5], off: [0, 5, 24, 2], ship: [0, 7, 24, 3], fuel: [0, 10, 24, 2] },
  },
});

/** What is left and where it is heading; the switches are on Power. */
const systems = page({
  id: 'systems',
  name: 'Systems',
  panels: { reserves: 'builtin-reserves-large', lamps: 'builtin-lamps', trends: 'builtin-trends', chart: 'builtin-shield-chart' },
  forms: {
    strip: { reserves: [0, 0, 9, 12], lamps: [9, 0, 8, 6], chart: [9, 6, 8, 6], trends: [17, 0, 7, 12] },
    ...both({ reserves: [0, 0, 13, 7], lamps: [13, 0, 11, 6], trends: [0, 7, 13, 5], chart: [13, 6, 11, 6] } as const),
    tall: { reserves: [0, 0, 24, 5], lamps: [0, 5, 24, 3], trends: [0, 8, 24, 4] },
    column: { reserves: [0, 0, 24, 4], lamps: [0, 4, 24, 3], trends: [0, 7, 24, 3], chart: [0, 10, 24, 2] },
  },
});

const turret = page({
  id: 'turret',
  name: 'Turret',
  panels: { guns: 'builtin-gun-rack', threats: 'builtin-threats-ship', set: 'builtin-press-turret', you: 'builtin-you', pages: ALWAYS },
  forms: {
    strip: { guns: [0, 0, 10, 12], threats: [10, 0, 8, 12], set: [18, 0, 6, 8], you: [18, 8, 6, 4] },
    ...both({ guns: [0, 0, 14, 9], threats: [14, 0, 10, 7], set: [14, 7, 10, 5], you: [0, 9, 14, 3] } as const),
    tall: { guns: [0, 0, 24, 4], threats: [0, 4, 24, 4], set: [0, 8, 24, 3], pages: [0, 11, 24, 1] },
    column: { guns: [0, 0, 24, 4], threats: [0, 4, 24, 4], set: [0, 8, 24, 2], you: [0, 10, 24, 1], pages: [0, 11, 24, 1] },
  },
});

const targets = page({
  id: 'targets',
  name: 'Targets',
  // The game sends no target: what is known is what threatens the ship and what the team calls.
  panels: { threats: 'builtin-threats-ship', called: 'builtin-called-target', chart: 'builtin-shield-chart' },
  tabs: { chart: ['builtin-fleet'] },
  forms: {
    strip: { threats: [0, 0, 11, 12], called: [11, 0, 13, 3], chart: [11, 3, 13, 9] },
    ...both({ threats: [0, 0, 14, 12], called: [14, 0, 10, 3], chart: [14, 3, 10, 9] } as const),
    tall: { threats: [0, 0, 24, 5], called: [0, 5, 24, 2], chart: [0, 7, 24, 5] },
    column: { threats: [0, 0, 24, 5], called: [0, 5, 24, 2], chart: [0, 7, 24, 5] },
  },
});

const turretShip = page({
  id: 'turret-ship',
  name: 'Ship',
  panels: { ship: 'builtin-shields-large', lamps: 'builtin-lamps', fuel: 'builtin-fuel', trends: 'builtin-trends' },
  forms: {
    strip: { ship: [0, 0, 9, 12], lamps: [9, 0, 8, 6], fuel: [9, 6, 8, 6], trends: [17, 0, 7, 12] },
    ...both({ ship: [0, 0, 12, 8], lamps: [12, 0, 12, 5], fuel: [0, 8, 12, 4], trends: [12, 5, 12, 7] } as const),
    tall: { ship: [0, 0, 24, 4], lamps: [0, 4, 24, 3], fuel: [0, 7, 24, 2], trends: [0, 9, 24, 3] },
    column: { ship: [0, 0, 24, 4], lamps: [0, 4, 24, 3], fuel: [0, 7, 24, 2], trends: [0, 9, 24, 3] },
  },
});

const turretActions = page({
  id: 'turret-actions',
  name: 'Actions',
  panels: { actions: 'builtin-gunner-actions', sounds: 'builtin-sounds', you: 'builtin-you' },
  forms: {
    strip: { actions: [0, 0, 24, 6], sounds: [0, 6, 14, 6], you: [14, 6, 10, 6] },
    ...both({ actions: [0, 0, 24, 6], sounds: [0, 6, 14, 6], you: [14, 6, 10, 6] } as const),
    tall: { actions: [0, 0, 24, 6], sounds: [0, 6, 24, 4], you: [0, 10, 24, 2] },
    column: { actions: [0, 0, 24, 6], sounds: [0, 6, 24, 4], you: [0, 10, 24, 2] },
  },
});

const foot = page({
  id: 'foot',
  name: 'On foot',
  panels: { line: 'builtin-alert-line', body: 'builtin-body-figure', vitals: 'builtin-vitals-large', actions: 'builtin-foot-actions', air: 'builtin-air', law: 'builtin-zone', warn: 'builtin-body-warnings', contract: 'builtin-contract', pages: ALWAYS },
  forms: {
    strip: { line: [0, 0, 24, 1], body: [0, 1, 3, 7], vitals: [3, 1, 7, 7], warn: [0, 8, 10, 4], actions: [10, 1, 8, 11], air: [18, 1, 6, 4], law: [18, 5, 6, 3], contract: [18, 8, 6, 4] },
    ...both({ line: [0, 0, 24, 1], body: [0, 1, 5, 6], vitals: [5, 1, 9, 6], actions: [14, 1, 10, 6], air: [0, 7, 14, 2], law: [14, 7, 10, 2], warn: [0, 9, 14, 3], contract: [14, 9, 10, 3] } as const),
    tall: { line: [0, 0, 24, 1], body: [0, 1, 9, 4], vitals: [9, 1, 15, 4], actions: [0, 5, 24, 4], air: [0, 9, 24, 2], pages: [0, 11, 24, 1] },
    column: { line: [0, 0, 24, 1], body: [0, 1, 10, 3], vitals: [10, 1, 14, 3], actions: [0, 4, 24, 2], air: [0, 6, 12, 2], law: [12, 6, 12, 2], warn: [0, 8, 24, 2], contract: [0, 10, 24, 1], pages: [0, 11, 24, 1] },
  },
});

const footActions = page({
  id: 'foot-actions',
  name: 'Actions, emotes',
  panels: { line: 'builtin-foot-line', actions: 'builtin-foot-actions', emotes: 'builtin-emotes-all', signals: 'builtin-signals' },
  forms: {
    strip: { line: [0, 0, 24, 3], actions: [0, 3, 9, 9], emotes: [9, 3, 9, 9], signals: [18, 3, 6, 9] },
    ...both({ line: [0, 0, 24, 2], actions: [0, 2, 12, 5], signals: [0, 7, 12, 5], emotes: [12, 2, 12, 10] } as const),
    tall: { line: [0, 0, 24, 4], actions: [0, 4, 24, 4], emotes: [0, 8, 24, 4] },
    column: { line: [0, 0, 24, 2], actions: [0, 2, 24, 3], emotes: [0, 5, 24, 4], signals: [0, 9, 24, 3] },
  },
});

const surroundings = page({
  id: 'surroundings',
  name: 'Surroundings',
  panels: { air: 'builtin-air', warn: 'builtin-body-warnings', law: 'builtin-zone', food: 'builtin-food-drink', more: 'builtin-foot-more', light: 'builtin-nav-light' },
  forms: {
    strip: { air: [0, 0, 12, 6], warn: [12, 0, 12, 6], law: [0, 6, 6, 6], food: [6, 6, 6, 6], light: [12, 6, 6, 6], more: [18, 6, 6, 6] },
    ...both({ air: [0, 0, 10, 6], warn: [10, 0, 14, 6], law: [0, 6, 12, 3], light: [0, 9, 12, 3], food: [12, 6, 12, 3], more: [12, 9, 12, 3] } as const),
    tall: { air: [0, 0, 24, 3], warn: [0, 3, 24, 3], law: [0, 6, 24, 2], food: [0, 8, 24, 2], more: [0, 10, 24, 2] },
    column: { air: [0, 0, 24, 3], warn: [0, 3, 24, 3], law: [0, 6, 24, 2], food: [0, 8, 24, 1], more: [0, 9, 24, 1], light: [0, 10, 24, 2] },
  },
});

const way = page({
  id: 'way',
  name: 'Way to a place',
  panels: { way: 'builtin-nav-strip', radar: 'builtin-nav-radar', light: 'builtin-nav-light', you: 'builtin-you' },
  forms: {
    strip: { way: [0, 0, 16, 8], radar: [16, 0, 8, 12], light: [0, 8, 8, 4], you: [8, 8, 8, 4] },
    ...both({ way: [0, 0, 14, 6], radar: [14, 0, 10, 12], light: [0, 6, 14, 3], you: [0, 9, 14, 3] } as const),
    tall: { way: [0, 0, 24, 3], radar: [0, 3, 24, 5], light: [0, 8, 24, 2], you: [0, 10, 24, 2] },
    column: { way: [0, 0, 24, 3], radar: [0, 3, 24, 5], light: [0, 8, 24, 2], you: [0, 10, 24, 2] },
  },
});

const ground = page({
  id: 'ground',
  name: 'Ground',
  panels: { line: 'builtin-alert-line', drive: 'builtin-drive-large', vehicle: 'builtin-vehicle', air: 'builtin-air', lamps: 'builtin-vehicle-lamps', you: 'builtin-you', pages: ALWAYS },
  tabs: { air: ['builtin-nav-way'] },
  forms: {
    strip: { line: [0, 0, 24, 1], drive: [0, 1, 10, 11], vehicle: [10, 1, 8, 6], lamps: [10, 7, 8, 5], air: [18, 1, 6, 7], you: [18, 8, 6, 4] },
    ...both({ line: [0, 0, 24, 1], drive: [0, 1, 13, 7], vehicle: [13, 1, 11, 4], lamps: [0, 8, 13, 4], air: [13, 5, 11, 4], you: [13, 9, 11, 3] } as const),
    tall: { line: [0, 0, 24, 1], drive: [0, 1, 24, 4], vehicle: [0, 5, 24, 3], air: [0, 8, 24, 3], pages: [0, 11, 24, 1] },
    column: { line: [0, 0, 24, 1], drive: [0, 1, 24, 3], vehicle: [0, 4, 24, 2], lamps: [0, 6, 24, 2], air: [0, 8, 24, 2], you: [0, 10, 24, 1], pages: [0, 11, 24, 1] },
  },
});

const mining = page({
  id: 'mining',
  name: 'Mining, salvage',
  panels: { line: 'builtin-alert-line', hover: 'builtin-hover', keys: 'builtin-tool-controls', ship: 'builtin-shields-large', fuel: 'builtin-fuel', you: 'builtin-you', pages: ALWAYS },
  forms: {
    strip: { line: [0, 0, 24, 1], hover: [0, 1, 7, 7], keys: [13, 1, 11, 11], ship: [7, 1, 6, 7], fuel: [0, 8, 7, 4], you: [7, 8, 6, 4] },
    wide: { line: [0, 0, 24, 1], hover: [0, 1, 10, 5], keys: [0, 6, 24, 6], ship: [10, 1, 8, 5], fuel: [18, 1, 6, 2], you: [18, 3, 6, 3] },
    desk: { line: [0, 0, 24, 1], hover: [0, 1, 9, 5], keys: [0, 6, 24, 6], ship: [9, 1, 8, 5], fuel: [17, 1, 7, 5] },
    tall: { line: [0, 0, 24, 1], hover: [0, 1, 24, 3], keys: [0, 4, 24, 5], ship: [0, 9, 24, 2], pages: [0, 11, 24, 1] },
    column: { line: [0, 0, 24, 1], hover: [0, 1, 24, 2], keys: [0, 3, 24, 4], ship: [0, 7, 24, 2], fuel: [0, 9, 24, 1], you: [0, 10, 24, 1], pages: [0, 11, 24, 1] },
  },
});

const miningShip = page({
  id: 'mining-ship',
  name: 'Refinery, ship',
  panels: { ship: 'builtin-shields-large', refinery: 'builtin-refinery', lamps: 'builtin-lamps', fuel: 'builtin-fuel', trends: 'builtin-trends' },
  forms: {
    strip: { ship: [0, 0, 9, 12], refinery: [9, 0, 8, 4], lamps: [9, 4, 8, 5], fuel: [9, 9, 8, 3], trends: [17, 0, 7, 12] },
    ...both({ ship: [0, 0, 13, 9], refinery: [13, 0, 11, 3], lamps: [13, 3, 11, 4], fuel: [0, 9, 13, 3], trends: [13, 7, 11, 5] } as const),
    tall: { ship: [0, 0, 24, 5], refinery: [0, 5, 24, 2], lamps: [0, 7, 24, 3], fuel: [0, 10, 24, 2] },
    column: { ship: [0, 0, 24, 4], refinery: [0, 4, 24, 2], lamps: [0, 6, 24, 2], fuel: [0, 8, 24, 2], trends: [0, 10, 24, 2] },
  },
});

const passenger = page({
  id: 'passenger',
  name: 'Passenger',
  panels: { trip: 'builtin-trip', threats: 'builtin-threats-ship', contract: 'builtin-contract', you: 'builtin-you', place: 'builtin-place', pages: ALWAYS },
  tabs: { trip: ['builtin-nav-strip'] },
  forms: {
    strip: { place: [0, 0, 11, 1], trip: [0, 1, 11, 11], threats: [11, 0, 7, 12], contract: [18, 0, 6, 6], you: [18, 6, 6, 6] },
    ...both({ place: [0, 0, 24, 1], trip: [0, 1, 14, 8], threats: [14, 1, 10, 7], contract: [14, 8, 10, 4], you: [0, 9, 14, 3] } as const),
    tall: { trip: [0, 0, 24, 5], threats: [0, 5, 24, 4], contract: [0, 9, 24, 2], pages: [0, 11, 24, 1] },
    column: { trip: [0, 0, 24, 4], threats: [0, 4, 24, 3], contract: [0, 7, 24, 2], you: [0, 9, 24, 1], place: [0, 10, 24, 1], pages: [0, 11, 24, 1] },
  },
});

const timers = page({
  id: 'timers',
  name: 'Timers',
  panels: { timers: 'builtin-timers', cooldowns: 'builtin-cooldowns', refinery: 'builtin-refinery', clocks: 'builtin-clocks' },
  forms: {
    strip: { timers: [0, 0, 12, 12], cooldowns: [12, 0, 12, 5], refinery: [12, 5, 12, 4], clocks: [12, 9, 12, 3] },
    ...both({ timers: [0, 0, 14, 7], clocks: [0, 7, 14, 5], cooldowns: [14, 0, 10, 7], refinery: [14, 7, 10, 5] } as const),
    tall: { timers: [0, 0, 24, 4], cooldowns: [0, 4, 24, 4], refinery: [0, 8, 24, 2], clocks: [0, 10, 24, 2] },
    column: { timers: [0, 0, 24, 4], cooldowns: [0, 4, 24, 4], refinery: [0, 8, 24, 2], clocks: [0, 10, 24, 2] },
  },
});

export default builtinDesign({
  id: 'builtin-design-everywhere',
  name: 'Everywhere',
  about: 'Follows you from ship to turret, on foot, vehicle, mining and passenger seat; missions and stats one press away.',
  order: 22,
  made_for: 'touch',
  shape: 'wide',
  look: 'clean',
  sample: 'ship',
  pages: [
    pilot,
    under('pilot', combat),
    under('pilot', quantum),
    under('pilot', landing),
    under('pilot', power),
    under('pilot', systems),
    turret,
    under('turret', targets),
    under('turret', turretShip),
    under('turret', turretActions),
    foot,
    under('foot', footActions),
    under('foot', surroundings),
    under('foot', way),
    ground,
    under('ground', gunner, 'ground-guns', 'Guns'),
    mining,
    under('mining', miningShip),
    passenger,
    shared(missions),
    shared(stats, 'stats', 'Stats'),
    shared(team),
    shared(timers),
    shared(status, 'session', 'Session'),
  ],
  rules: [
    { when: seatIs('crew'), page: 'passenger' },
    // The head of a mining or salvage turret: the tool's keys, not the guns.
    { when: { all: [seatIs('gunner'), TOOL] }, page: 'mining' },
    { when: seatIs('gunner'), page: 'turret' },
  ],
  follow: { quantum: 'quantum', mining: 'mining', salvage: 'mining', ground: 'ground', ship: 'pilot', foot: 'foot' },
});
