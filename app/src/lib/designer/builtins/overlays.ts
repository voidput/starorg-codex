/**
 * The ready-made stream overlays (docs/plans/specs/overlay-designer.md): whole overlays of built-in
 * panels on a 1920 by 1080 canvas, in the HUD look until a theme is picked. Navigation is for the game
 * overlay (docs/plans/specs/nav-game-overlay.md): a stream leaves its parts out. Read-only: Designer >
 * Overlays makes the player's own copy. The assistant's guide lists them
 * (scripts/gen-design-guide.ts). Node tests (tests/overlaybuiltins.test.ts).
 */
import type { MockSignalStep } from '../../contract/mock-signals.ts';
import { OVERLAY_KIND, fitRect, type Effect, type OverlayDesign, type OverlayPart } from '../overlayDesigns.ts';
import { FOLLOW_RULES } from '../pageLogic.ts';
import type { Rule } from '../rules.ts';
import { MISSILE_LAMP } from './_panels.ts';

export interface BuiltinOverlay {
  design: OverlayDesign;
  about: string;
  /** What the player does in its preview, and the alerts that are on in it. */
  sample: MockSignalStep;
  alerts?: readonly string[];
}

const W = 1920;
const H = 1080;
type Opts = { show?: Rule; effect?: Effect; /** No box: outlined, for the middle of the view. */ bare?: true; scale?: number };
/** A part in pixels of the canvas; `alerts`: the alerts in words. */
function at(id: string, what: string, x: number, y: number, w: number, h: number, o: Opts = {}): OverlayPart {
  return { id, ...(what === 'alerts' ? { alerts: true as const } : { panel: `builtin-${what}` }), ...fitRect({ x: x / W, y: y / H, w: w / W, h: h / H }), ...(o.show ? { show: o.show } : {}), ...(o.scale ? { scale: o.scale } : {}), ...(o.bare ? { bare: true as const } : {}), effect: o.effect ?? 'fade' };
}
const when = (context: string): Rule => FOLLOW_RULES.find((r) => r.context === context)!.when;
const on = (...ids: string[]): Rule => ({ any: ids.map((signal) => ({ signal, is: true })) });
const IN_SHIP = when('ship');
const JUMPING = when('quantum');
/** A lock from the missile lamp, which holds as long as the lock (the lock alerts fire on the way in only: _panels.ts `MISSILE_LAMP`). */
const LOCKED: Rule = { any: [MISSILE_LAMP.locked, MISSILE_LAMP.warning] };
const DANGER: Rule = { any: [on('alert.missile_incoming', 'alert.hull_critical', 'alert.shield_face_down', 'alert.oxygen_low'), LOCKED] };
const TRACKED: Rule = { signal: 'mission.tracked.present', is: true };
const REFINED: Rule = { signal: 'alert.refinery_done', is: true };

const ON_FOOT = when('foot');
/** Coming down: the gear is out, or it moves. */
const LANDING: Rule = { all: [IN_SHIP, { any: ['DOWN', 'DEPLOYING'].map((is) => ({ signal: 'control.gear', is })) }] };
const HURT: Rule = { any: [on('alert.health_half', 'alert.health_low', 'alert.injury_severe', 'alert.injury_moderate', 'alert.injury_minor')] };

/** The middle of the view: walls beside the crosshair, bars and a line under it; nothing over the crosshair itself. */
const WARNING = at('warning', 'warning-banner', 690, 150, 540, 120, { show: DANGER, effect: 'slide', bare: true });

const design = (id: string, name: string, more: Pick<OverlayDesign, 'pages'> & Partial<OverlayDesign>): OverlayDesign => ({ kind: OVERLAY_KIND, id: `builtin-overlay-${id}`, name, w: W, h: H, look: 'hud', crime_stat: false, sound: false, ...more });
const one = (...parts: OverlayPart[]): OverlayDesign['pages'] => [{ id: 'page-1', name: 'Page 1', parts }];

export const BUILTIN_OVERLAYS: readonly BuiltinOverlay[] = [
  {
    about: 'Speed, boost, heading, G-force and reserves in one row along the bottom, while you are in a ship.',
    sample: 'ship',
    design: design('flight-strip', 'Flight strip', {
      pages: one(
        at('speed', 'speed', 200, 848, 290, 200, { show: IN_SHIP, effect: 'slide' }),
        at('boost', 'boost', 506, 848, 290, 200, { show: IN_SHIP, effect: 'slide' }),
        at('heading', 'heading', 812, 848, 300, 200, { show: IN_SHIP, effect: 'slide' }),
        at('g', 'g', 1128, 848, 240, 200, { show: IN_SHIP, effect: 'slide' }),
        at('reserves', 'reserve-bars', 1384, 848, 336, 200, { show: IN_SHIP, effect: 'slide' }),
      ),
    }),
  },
  {
    about: 'Shields and hull at the lower left, guns and countermeasures at the lower right, threats and alerts at the top when there are any.',
    sample: 'ship',
    alerts: ['alert.missile_incoming'],
    design: design('combat-corners', 'Combat corners', {
      pages: one(
        at('shields', 'shields', 32, 728, 270, 320, { show: IN_SHIP }),
        at('hull', 'hull', 318, 798, 200, 250, { show: IN_SHIP }),
        at('guns', 'guns', 1388, 848, 500, 200, { show: IN_SHIP }),
        at('countermeasures', 'countermeasures', 1588, 682, 300, 150, { show: IN_SHIP }),
        at('threats', 'threats', 660, 32, 600, 200, { show: { any: [on('alert.missile_incoming', 'alert.hit_warning', 'alert.proximity_warning'), LOCKED] }, effect: 'slide' }),
        at('alerts', 'alerts', 1408, 32, 480, 300),
      ),
    }),
  },
  {
    about: 'The steps and progress of a quantum jump across the top, only while you align or travel.',
    sample: 'quantum',
    design: design('quantum-banner', 'Quantum banner', {
      pages: one(
        at('steps', 'jump-steps', 440, 32, 760, 180, { show: JUMPING, effect: 'slide' }),
        at('quantum', 'quantum', 1216, 32, 340, 250, { show: JUMPING, effect: 'slide' }),
      ),
    }),
  },
  {
    about: 'Height over the ground, speed and power while you mine, speed and reserves on the way home, and a note when a refinery job is done.',
    sample: 'mining',
    design: design('mining', 'Mining', {
      pages: [
        { id: 'mining', name: 'Mining', parts: [at('hover', 'hover', 32, 798, 450, 250), at('power', 'power', 498, 848, 400, 200), at('reserves', 'reserve-bars', 1508, 808, 380, 240), at('refinery', 'refinery', 1568, 32, 320, 160, { show: REFINED, effect: 'slide' })] },
        { id: 'way', name: 'On the way', parts: [at('speed', 'speed', 32, 848, 300, 200, { show: IN_SHIP }), at('reserves', 'reserve-bars', 1508, 808, 380, 240, { show: IN_SHIP }), at('refinery', 'refinery', 1568, 32, 320, 160, { show: REFINED, effect: 'slide' })] },
      ],
      logic: { on: true, rules: [{ when: when('mining'), page: 'mining' }], default: 'way', wait_ms: 1000 },
    }),
  },
  {
    about: 'The tracked contract with its objectives at the upper left while there is one, and the session at the lower left.',
    sample: 'ship',
    design: design('mission-tracker', 'Mission tracker', {
      pages: one(at('tracker', 'tracker-large', 32, 32, 620, 310, { show: TRACKED, effect: 'slide' }), at('session', 'session', 32, 838, 420, 210)),
    }),
  },
  {
    about: 'For the game overlay: the way to your destination at the top and the planet radar at the lower right. Needs the plugin Navigation with "Show my position over the game" on; a stream leaves both parts out.',
    sample: 'ship',
    design: design('navigation', 'Navigation', {
      pages: one(at('way', 'nav-strip', 660, 32, 600, 150), at('radar', 'nav-radar', 1588, 748, 300, 300)),
    }),
  },
  {
    about: 'An empty stream until something happens: a warning, an alert in words, a jump, a refinery job done.',
    sample: 'quantum',
    alerts: ['alert.missile_incoming'],
    design: design('quiet', 'Quiet', {
      pages: one(
        at('warning', 'warning-banner', 610, 32, 700, 170, { show: DANGER, effect: 'slide' }),
        at('alerts', 'alerts', 1408, 32, 480, 300),
        at('steps', 'jump-steps', 580, 868, 760, 180, { show: JUMPING, effect: 'slide' }),
        at('refinery', 'refinery', 32, 32, 320, 160, { show: REFINED, effect: 'slide' }),
      ),
    }),
  },
  {
    about: 'For the game overlay: speed and height as walls beside the crosshair, shields, hull and boost under it, all without boxes. A landing line with the gear out, a jump line in quantum travel.',
    sample: 'ship',
    design: design('visor', 'Visor', {
      // Its walls mirror each other: both figures on the side of the crosshair.
      instrument: 'wire',
      pages: [
        {
          id: 'fly',
          name: 'Flying',
          parts: [
            at('speed', 'speed-wall', 530, 330, 180, 420, { scale: 1.3, show: IN_SHIP, bare: true }),
            at('height', 'altitude-wall', 1200, 330, 190, 420, { scale: 1.3, show: IN_SHIP, bare: true }),
            at('defence', 'slim-defence', 780, 770, 360, 180, { scale: 1.25, show: IN_SHIP, bare: true }),
            at('landing', 'slim-landing', 660, 960, 600, 88, { scale: 1.4, show: LANDING, effect: 'slide', bare: true }),
            WARNING,
          ],
        },
        { id: 'jump', name: 'Jump', parts: [at('steps', 'jump-steps', 560, 960, 800, 84, { scale: 1.1, bare: true }), at('jump', 'slim-jump', 700, 800, 520, 140, { scale: 1.35, bare: true }), WARNING] },
      ],
      logic: { on: true, rules: [{ when: JUMPING, page: 'jump' }], default: 'fly', wait_ms: 500 },
    }),
  },
  {
    about: 'For the game overlay: a fight read without looking away. The shield ring and hull left of the crosshair, guns and decoys right of it, the threat above.',
    sample: 'ship',
    alerts: ['alert.missile_incoming'],
    design: design('dogfight', 'Dogfight', {
      pages: one(
        at('shields', 'shields', 470, 380, 240, 300, { scale: 1.15, show: IN_SHIP, bare: true }),
        at('hull', 'hull', 500, 700, 180, 190, { scale: 1.2, show: IN_SHIP, bare: true }),
        at('arms', 'slim-arms', 1210, 410, 400, 100, { scale: 1.45, show: IN_SHIP, bare: true }),
        at('flight', 'slim-flight', 700, 800, 580, 100, { scale: 1.4, show: IN_SHIP, bare: true }),
        at('guns', 'gun-list', 1210, 530, 400, 170, { scale: 1.1, show: IN_SHIP, bare: true }),
        WARNING,
      ),
    }),
  },
  {
    about: 'For the game overlay: a turret seat. Gimbals, pip and weapon power over the guns by name at the right, the ship you defend at the left, threats above.',
    sample: 'ship',
    alerts: ['alert.missile_incoming'],
    design: design('turret', 'Turret', {
      pages: one(
        at('ship', 'shields', 440, 380, 240, 300, { scale: 1.15, show: IN_SHIP, bare: true }),
        at('turret', 'slim-turret', 1220, 400, 480, 100, { scale: 1.35, show: IN_SHIP, bare: true }),
        at('guns', 'gun-list', 1220, 520, 440, 190, { scale: 1.1, show: IN_SHIP, bare: true }),
        WARNING,
      ),
    }),
  },
  {
    about: 'Health and oxygen at the lower left while you walk, the body figure beside them once you are hurt, and body warnings when there are any. Empty in a ship.',
    sample: 'foot',
    alerts: ['alert.health_half'],
    design: design('on-foot', 'On foot', {
      pages: one(
        at('body', 'slim-body', 48, 862, 360, 176, { scale: 1.25, show: ON_FOOT, bare: true }),
        at('figure', 'body-figure', 432, 700, 300, 338, { scale: 1.15, show: { all: [ON_FOOT, HURT] }, bare: true }),
        at('drink', 'food-drink', 1552, 888, 320, 150, { scale: 1.25, show: { all: [ON_FOOT, on('alert.hunger_low', 'alert.hunger_critical', 'alert.thirst_low', 'alert.thirst_critical')] }, bare: true }),
        WARNING,
      ),
    }),
  },
  {
    about: 'One overlay for a whole evening: it turns its page itself, from flying to a jump, mining, driving and walking. The contract you track is at the upper left on every page.',
    sample: 'ship',
    design: design('all-round', 'All round', {
      pages: ([
        ['fly', 'Flying', [at('defence', 'slim-defence', 48, 858, 360, 180, { scale: 1.25, show: IN_SHIP, bare: true }), at('flight', 'slim-flight', 670, 944, 580, 100, { scale: 1.4, show: IN_SHIP, bare: true }), at('arms', 'slim-arms', 1452, 944, 420, 100, { scale: 1.4, show: IN_SHIP, bare: true })]],
        ['jump', 'Jump', [at('steps', 'jump-steps', 560, 960, 800, 84, { scale: 1.1, bare: true }), at('jump', 'slim-jump', 700, 800, 520, 140, { scale: 1.35, bare: true })]],
        ['mining', 'Mining', [at('defence', 'slim-defence', 48, 858, 360, 180, { scale: 1.25, bare: true }), at('landing', 'slim-landing', 660, 950, 600, 90, { scale: 1.4, bare: true })]],
        ['drive', 'Driving', [at('vehicle', 'vehicle', 48, 838, 460, 200, { scale: 1.15, bare: true })]],
        ['foot', 'On foot', [at('body', 'slim-body', 48, 862, 360, 176, { scale: 1.25, show: ON_FOOT, bare: true }), at('figure', 'body-figure', 432, 700, 300, 338, { scale: 1.15, show: { all: [ON_FOOT, HURT] }, bare: true })]],
      ] as const).map(([id, name, parts]) => ({ id, name, parts: [at('contract', 'contract', 48, 48, 520, 130, { scale: 1.25, show: TRACKED, bare: true }), WARNING, ...parts] })),
      logic: { on: true, rules: ([['quantum', 'jump'], ['mining', 'mining'], ['ground', 'drive'], ['foot', 'foot']] as const).map(([c, page]) => ({ when: when(c), page })), default: 'fly', wait_ms: 1000 },
    }),
  },
  {
    about: 'For a stream: your session in one line along the bottom, the tracked contract over it, alerts at the upper right. The middle of the picture stays free.',
    sample: 'ship',
    design: design('lower-third', 'Lower third', {
      pages: one(at('session', 'slim-session', 48, 924, 760, 112), at('contract', 'contract', 48, 780, 500, 128, { show: TRACKED, effect: 'slide' }), at('alerts', 'alerts', 1392, 48, 480, 300)),
    }),
  },
];
