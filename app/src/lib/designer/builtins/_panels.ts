/**
 * What a group file under ./panels exports: `export default panels({ ... })`. A panel is written
 * without `format` and `version`; ids start with `builtin-` and never change or go away (a saved
 * design names them). Pure data: no import but this file.
 */
import { aboutAction } from '../keys.ts';
import type { BannerEl, BannerItem, Element, Panel, Seat, StackEl, StepsEl } from '../panel.ts';
import type { Rule } from '../rules.ts';

/** `needs` of a panel about a vehicle: hidden on foot, with the reason. */
export const inShip: NonNullable<Panel['needs']> = { context: ['ship', 'ground', 'quantum', 'mining', 'salvage'], empty: 'No ship' };
/** `needs` of a panel about the body: it stays on in a seat too, so none. Of one that only makes sense on foot: */
export const onFoot: NonNullable<Panel['needs']> = { context: ['foot'], empty: 'On foot only' };
/**
 * `needs` of a panel for some seats only, in the activities of `of` (lib/designer/seat.ts): its own
 * words go, so another seat reads "Pilot seat only" and the like. Keys and what only the seat
 * that flies (or shoots) acts on; ship state anyone can read needs no seat.
 */
export const forSeat = (of: NonNullable<Panel['needs']>, ...seat: Seat[]): NonNullable<Panel['needs']> => ({ context: of.context, seat });
/** The pilot's seat (a ground vehicle's driver too). */
export const pilotSeat = forSeat(inShip, 'pilot');
/** A seat with guns or a tool head: the pilot's or a turret's (mining and salvage turrets are `gunner` too). */
export const gunSeat = forSeat(inShip, 'pilot', 'gunner');

const DRIVE = 'ship.quantum.state';
/** The drive before a jump. The game spools in `idle` on some builds and in `aligning` on others: both count. */
export const BEFORE_JUMP: Rule = { any: [{ signal: DRIVE, is: 'idle' }, { signal: DRIVE, is: 'aligning' }] };
/** Full, as the game's own bar shows it (the ratio often stops a little under 1). */
export const SPOOLED: Rule = { signal: 'ship.quantum.spool', above: 0.985 };
export const CALIBRATED: Rule = { signal: 'ship.quantum.calibration', above: 0.985 };
/** The spool has begun. */
export const SPOOLING: Rule = { signal: 'ship.quantum.spool', above: 0.005 };

/**
 * The phases of a quantum jump, in their order (a `steps` element with `trail`). The first whose
 * rule holds is lit, so each one reads the spool and the calibration themselves and not the
 * drive's state alone: a drive that spools while idle still goes Idle, Spool, Align, Ready.
 */
export const JUMP_STEPS = [
  // A drive that is off is in none of the phases of a jump: it says so, and spools nothing.
  { label: 'Off', when: { signal: DRIVE, is: 'off' }, tone: 'dim' },
  { label: 'Idle', when: { all: [{ signal: DRIVE, is: 'idle' }, { signal: 'ship.quantum.spool', below: 0.005 }] } },
  { label: 'Spool', when: { all: [BEFORE_JUMP, { signal: 'ship.quantum.spool', below: 0.985 }] } },
  { label: 'Align', when: { all: [BEFORE_JUMP, { signal: 'ship.quantum.calibration', below: 0.985 }] } },
  { label: 'Ready', when: BEFORE_JUMP, tone: 'ok' },
  { label: 'Jump', when: { signal: DRIVE, is: 'traveling' } },
  { label: 'Cool', when: { signal: DRIVE, is: 'cooldown' } },
] satisfies StepsEl['steps'];

/**
 * A missile lock as the lamp shows it, for as long as it shows it. The alerts `missile_lock` and
 * `missile_locked` are transitions that fire on the way in only (from NOMINAL/OFF, from below
 * MAJOR): after a missile is evaded the lamp goes back from MAJOR_FLASHING to MAJOR_ON or MINOR_ON
 * with the lock still on, and neither holds then. `missile_incoming` (no `from`) holds while it flashes.
 */
export const MISSILE_LAMP = {
  locked: { signal: 'ship.lamp.misl', is: 'major' },
  warning: { signal: 'ship.lamp.misl', is: 'minor' },
} as const satisfies Record<string, Rule>;

// ---- The warning line: every alert by name, as what to do about it.
const on = (id: string): Rule => ({ signal: `alert.${id}`, is: true });
const say = (ids: string[], text: string, tone: 'warn' | 'danger'): BannerItem => ({ when: ids.length === 1 ? on(ids[0]!) : { any: ids.map(on) }, text, tone });
/** The worst four by name, then any alert without words of its own (a Game.log event, a rule of a later build). */
const TOP: BannerItem[] = [
  say(['missile_incoming'], 'Missile inbound: evade', 'danger'),
  say(['pull_up'], 'Pull up', 'danger'),
  say(['hull_critical'], 'Hull critical: break off', 'danger'),
  say(['oxygen_low'], 'Oxygen low: get to air', 'danger'),
  { when: { signal: 'alert.active.severity', is: 'critical' }, text: 'Critical alert', tone: 'danger' },
  { when: { signal: 'alert.active.severity', is: 'warn' }, text: 'Warning', tone: 'warn' },
];
/** In the order they are said: a banner holds six messages, so they come in groups, the worst group first. */
const GROUPS: BannerItem[][] = [
  [
    say(['shield_emitters_lost'], 'Shields lost: break off', 'danger'),
    say(['hydrogen_critical'], 'Fuel critical: land or refuel', 'danger'),
    say(['health_low'], 'Health low: heal now', 'danger'),
    say(['radiation_critical'], 'Radiation critical: leave now', 'danger'),
    say(['thirst_critical'], 'Dehydrated: drink now', 'danger'),
    say(['hunger_critical'], 'Starving: eat now', 'danger'),
  ],
  [
    say(['body_cold_critical'], 'Freezing: get to shelter', 'danger'),
    say(['body_hot_critical'], 'Overheating: get to shelter', 'danger'),
    say(['crimestat_high'], 'CrimeStat high: expect hunters', 'danger'),
  ],
  [
    // From the missile lamp, which holds as long as the lock (missile_lock and missile_locked fire on the way in only).
    { when: { any: [MISSILE_LAMP.locked, MISSILE_LAMP.warning] }, text: 'Missile lock: evade', tone: 'danger' },
    say(['proximity_warning'], 'Collision: steer clear', 'warn'),
    say(['hit_warning'], 'Taking hits: break off', 'warn'),
    say(['shield_face_down'], 'Shield face down: turn away', 'warn'),
    say(['shields_low'], 'Shields low: break off', 'warn'),
    say(['hull_half'], 'Hull at half: repair soon', 'warn'),
  ],
  [
    say(['gear_overspeed'], 'Too fast for the gear: gear up', 'warn'),
    say(['g_load'], 'High G: ease the turn', 'warn'),
    say(['hydrogen_low'], 'Fuel low: refuel soon', 'warn'),
    say(['quantum_low'], 'Quantum fuel low: refuel', 'warn'),
    say(['boost_empty', 'boost_low'], 'Boost low: ease off', 'warn'),
    say(['decoys_empty', 'noise_empty'], 'Countermeasures out: rearm', 'warn'),
  ],
  [
    say(['unbreathable'], 'No air here: helmet on', 'warn'),
    say(['health_half'], 'Health at half: heal up', 'warn'),
    say(['radiation'], 'Radiation: move away', 'warn'),
    say(['body_cold', 'body_hot'], 'Suit temperature: find shelter', 'warn'),
    say(['thirst_low'], 'Thirsty: drink soon', 'warn'),
    say(['hunger_low'], 'Hungry: eat soon', 'warn'),
  ],
  [
    say(['crimestat_raised'], 'CrimeStat raised', 'warn'),
    say(['heart_rate_high'], 'Heart rate high: rest', 'warn'),
    say(['ping_high', 'packet_loss'], 'Connection is poor', 'warn'),
    say(['server_fps_low'], 'Server is slow', 'warn'),
  ],
];
const anyOf = (items: BannerItem[]): Rule => ({ any: items.map((i) => i.when) });

/**
 * One message for the worst alert going on, named, with what to do: never a word that sends the
 * pilot to look somewhere else. `All clear` otherwise (and "Some alerts are off" where the top
 * ones are switched off: the top banner is the one shown while nothing holds).
 */
export function warnings(at: Element['at'], size?: BannerEl['size']): StackEl {
  return warningsOver(at, at, [], null, size);
}

/**
 * The same message with other elements under it (`rest`), which have the whole place to themselves
 * while there is none (`quiet`): a message with nothing to say draws nothing, and its room is not
 * left empty. `quiet` null: the message alone, which then draws nothing.
 */
export function warningsOver(at: Element['at'], line: Element['at'], rest: Element[], quiet: Element[] | null, size?: BannerEl['size']): StackEl {
  const banner = (items: BannerItem[]): BannerEl => ({ kind: 'banner', at: line, ...(size ? { size } : {}), items });
  const top = banner(TOP);
  const [critA, critB, ...warn] = GROUPS as [BannerItem[], BannerItem[], ...BannerItem[][]];
  const said = (b: BannerEl): Element[] => [b, ...rest];
  return {
    kind: 'stack',
    at,
    cases: [
      { when: anyOf(TOP.slice(0, 4)), elements: said(top) },
      { when: anyOf(critA), elements: said(banner(critA)) },
      { when: anyOf(critB), elements: said(banner(critB)) },
      // A stack holds eight cases. With lights under it the nameless alert of either weight comes last, in one case: the lights name it.
      ...(quiet ? [] : [{ when: { signal: 'alert.active.severity', is: 'critical' } as Rule, elements: said(top) }]),
      ...warn.map((items) => ({ when: anyOf(items), elements: said(banner(items)) })),
      ...(quiet ? [{ when: { any: [{ signal: 'alert.active.severity', is: 'critical' }, { signal: 'alert.active.severity', is: 'warn' }] } as Rule, elements: said(top) }] : []),
    ],
    else: quiet ?? [top],
  };
}

export type PanelBody = Omit<Panel, 'format' | 'version'>;
export interface PanelGroupBody {
  id: string;
  label: string;
  /** Place of the group in the lists, smallest first. */
  order: number;
  panels: Readonly<Record<`builtin-${string}`, PanelBody>>;
}
export interface PanelGroup {
  id: string;
  label: string;
  order: number;
  panels: Readonly<Record<string, Panel>>;
}

/**
 * One action, one icon, in every panel and every shape: where an action has an icon of its own
 * (keys.ts `aboutAction`), a key's `icon` in a group file is left out and the action's shows. The
 * icons of a button's states stay: they picture the state.
 */
function oneIcon(els: readonly Element[]): Element[] {
  return els.map((e): Element => {
    if (e.kind === 'button' && e.icon && aboutAction(e.action).icon) {
      const { icon: _, ...rest } = e;
      return rest;
    }
    if (e.kind === 'toggle' && e.icon && aboutAction(e.on).icon) {
      const { icon: _, ...rest } = e;
      return rest;
    }
    if (e.kind === 'selector' || e.kind === 'wheel') return { ...e, items: e.items.map((c) => { const { icon, ...rest } = c; return icon && !aboutAction(c.action).icon ? c : rest; }) };
    if (e.kind === 'stack') return { ...e, cases: e.cases.map((c) => ({ ...c, elements: oneIcon(c.elements as Element[]) as typeof c.elements })), ...(e.else ? { else: oneIcon(e.else as Element[]) as typeof e.else } : {}) };
    return e;
  });
}
const iconsOf = (p: PanelBody): PanelBody => ({
  ...p,
  elements: oneIcon(p.elements),
  ...(p.shapes ? { shapes: Object.fromEntries(Object.entries(p.shapes).map(([k, v]) => [k, { ...v, elements: oneIcon(v!.elements) }])) as PanelBody['shapes'] } : {}),
});

export function panels(g: PanelGroupBody): PanelGroup {
  return { ...g, panels: Object.fromEntries(Object.entries(g.panels).map(([id, p]) => [id, { format: 'starorg-codex-panel', version: 1, ...iconsOf(p) }])) };
}
