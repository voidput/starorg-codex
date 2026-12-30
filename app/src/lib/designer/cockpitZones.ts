/**
 * Cockpit guides for the overlay editor (docs/plans/specs/overlay-designer.md): where a ship's own
 * instruments are on the pilot's screen (HUD strips, screens, radar, crosshair), so a player keeps
 * the parts of an overlay clear of them. Drawn by OverlayCanvas.svelte while editing and building
 * on screen only: never part of a design, a drawn overlay or a stream.
 *
 * The zones and the field of view math are from Stay On Target by AdobeWan AVS (MIT;
 * THIRD_PARTY_NOTICES.md, lib/legal.ts), measured on pictures taken in the game.
 *
 * Pure; node tests (tests/cockpitzones.test.ts).
 */
import type { PartRect } from './overlayDesigns.ts';

type Zone = readonly [x: number, y: number, w: number, h: number];
export interface CockpitShip {
  name: string;
  /** Parts of a 16:9 screen, at a field of view of `PICTURED_FOV`. */
  zones: readonly Zone[];
}

export const COCKPIT_SHIPS: Readonly<Record<string, CockpitShip>> = {
  'aegis-avenger-titan': { name: 'Aegis Avenger Titan', zones: [[0.29, 0.725, 0.43, 0.04], [0.285, 0.79, 0.115, 0.135], [0.44, 0.69, 0.12, 0.21], [0.6, 0.79, 0.12, 0.135], [0.27, 0.93, 0.47, 0.07], [0.02, 0.03, 0.18, 0.32], [0.03, 0.475, 0.07, 0.04], [0.02, 0.84, 0.095, 0.125], [0.835, 0.585, 0.165, 0.1], [0.455, 0.44, 0.09, 0.13], [0.43, 0.29, 0.14, 0.045]] },
  'aegis-gladius': { name: 'Aegis Gladius', zones: [[0.295, 0.575, 0.405, 0.04], [0.25, 0.63, 0.175, 0.205], [0.435, 0.6, 0.13, 0.135], [0.575, 0.63, 0.175, 0.205], [0.225, 0.84, 0.175, 0.065], [0.6, 0.84, 0.175, 0.065], [0.455, 0.428, 0.09, 0.13], [0.43, 0.29, 0.14, 0.045]] },
  'aegis-sabre-raven-ex': { name: 'Aegis Sabre Raven EX', zones: [[0.265, 0.63, 0.12, 0.04], [0.62, 0.63, 0.12, 0.04], [0.405, 0.685, 0.19, 0.04], [0.2, 0.67, 0.225, 0.315], [0.445, 0.655, 0.11, 0.105], [0.575, 0.67, 0.225, 0.315], [0.455, 0.44, 0.09, 0.13], [0.43, 0.29, 0.14, 0.045]] },
  'aegis-vanguard-harbinger': { name: 'Aegis Vanguard Harbinger', zones: [[0.395, 0.135, 0.215, 0.085], [0.225, 0.58, 0.19, 0.05], [0.58, 0.58, 0.2, 0.05], [0.205, 0.64, 0.195, 0.19], [0.435, 0.695, 0.13, 0.16], [0.595, 0.64, 0.195, 0.19], [0.24, 0.87, 0.185, 0.13], [0.57, 0.87, 0.19, 0.13], [0.455, 0.44, 0.09, 0.13], [0.43, 0.29, 0.14, 0.045]] },
  'anvil-arrow': { name: 'Anvil Arrow', zones: [[0.275, 0.645, 0.455, 0.055], [0.245, 0.7, 0.17, 0.3], [0.425, 0.72, 0.15, 0.23], [0.585, 0.7, 0.175, 0.3], [0.455, 0.44, 0.09, 0.13], [0.43, 0.29, 0.14, 0.045]] },
  'anvil-f7a-hornet-mk-ii': { name: 'Anvil F7A Hornet Mk II', zones: [[0.32, 0.655, 0.12, 0.225], [0.445, 0.625, 0.11, 0.09], [0.55, 0.655, 0.135, 0.23], [0.455, 0.44, 0.09, 0.13], [0.43, 0.29, 0.14, 0.045]] },
  'drake-buccaneer': { name: 'Drake Buccaneer', zones: [[0.415, 0.22, 0.165, 0.045], [0.225, 0.745, 0.545, 0.06], [0.235, 0.815, 0.19, 0.14], [0.445, 0.755, 0.11, 0.185], [0.57, 0.815, 0.19, 0.14], [0.455, 0.44, 0.09, 0.13], [0.43, 0.29, 0.14, 0.045]] },
  'drake-corsair': { name: 'Drake Corsair', zones: [[0.46, 0.605, 0.09, 0.055], [0.235, 0.645, 0.185, 0.05], [0.575, 0.645, 0.185, 0.055], [0.775, 0.635, 0.11, 0.1], [0.245, 0.735, 0.16, 0.2], [0.435, 0.705, 0.13, 0.22], [0.585, 0.74, 0.15, 0.145], [0.585, 0.9, 0.14, 0.1], [0.77, 0.745, 0.195, 0.255], [0.455, 0.44, 0.09, 0.13], [0.43, 0.29, 0.14, 0.045]] },
  'drake-cutlass-black': { name: 'Drake Cutlass Black', zones: [[0.17, 0.64, 0.115, 0.035], [0.715, 0.64, 0.11, 0.035], [0.165, 0.705, 0.205, 0.26], [0.38, 0.71, 0.04, 0.245], [0.43, 0.755, 0.14, 0.2], [0.575, 0.71, 0.04, 0.245], [0.63, 0.705, 0.195, 0.26], [0.455, 0.44, 0.09, 0.13], [0.43, 0.29, 0.14, 0.045]] },
  'esperia-blade': { name: 'Esperia Blade', zones: [[0.2, 0.13, 0.205, 0.175], [0.61, 0.13, 0.19, 0.175], [0.425, 0.295, 0.16, 0.065], [0.29, 0.455, 0.085, 0.31], [0.625, 0.455, 0.08, 0.32], [0.27, 0.795, 0.145, 0.16], [0.445, 0.725, 0.11, 0.16], [0.585, 0.825, 0.15, 0.13], [0.455, 0.44, 0.09, 0.13], [0.43, 0.29, 0.14, 0.045]] },
  'esperia-talon': { name: 'Esperia Talon', zones: [[0.24, 0.55, 0.52, 0.06], [0.285, 0.63, 0.14, 0.07], [0.575, 0.63, 0.14, 0.075], [0.43, 0.62, 0.14, 0.155], [0.295, 0.705, 0.15, 0.28], [0.555, 0.685, 0.15, 0.3], [0.035, 0.875, 0.22, 0.125], [0.74, 0.855, 0.225, 0.145], [0.455, 0.335, 0.09, 0.13], [0.43, 0.29, 0.14, 0.045]] },
  'gatac-hyun': { name: 'Gatac Hyun', zones: [[0.035, 0.675, 0.255, 0.25], [0.29, 0.65, 0.06, 0.095], [0.3, 0.745, 0.1, 0.19], [0.385, 0.655, 0.24, 0.315], [0.61, 0.655, 0.075, 0.095], [0.6, 0.8, 0.105, 0.135], [0.725, 0.695, 0.24, 0.24], [0.455, 0.427, 0.09, 0.13], [0.43, 0.29, 0.14, 0.045]] },
  'kruger-l-22-alpha-wolf': { name: 'Kruger L-22 Alpha Wolf', zones: [[0.25, 0.63, 0.2, 0.235], [0.445, 0.635, 0.11, 0.15], [0.55, 0.63, 0.215, 0.225], [0.165, 0.895, 0.67, 0.105], [0.455, 0.355, 0.09, 0.13], [0.43, 0.29, 0.14, 0.045]] },
  'misc-prospector': { name: 'MISC Prospector', zones: [[0.075, 0.06, 0.18, 0.225], [0.265, 0.1, 0.18, 0.2], [0.445, 0.12, 0.13, 0.18], [0.575, 0.11, 0.19, 0.19], [0.77, 0.135, 0.18, 0.155], [0.135, 0.285, 0.325, 0.085], [0.565, 0.285, 0.33, 0.085], [0.455, 0.44, 0.09, 0.13], [0.43, 0.29, 0.14, 0.045]] },
  'mirai-guardian': { name: 'Mirai Guardian', zones: [[0.29, 0.515, 0.1, 0.19], [0.61, 0.515, 0.105, 0.2], [0.09, 0.65, 0.265, 0.285], [0.405, 0.64, 0.195, 0.285], [0.46, 0.965, 0.09, 0.03], [0.645, 0.65, 0.265, 0.285], [0.455, 0.44, 0.09, 0.13], [0.43, 0.29, 0.14, 0.045]] },
  'origin-m80': { name: 'Origin M80', zones: [[0.275, 0.655, 0.455, 0.05], [0.275, 0.7, 0.17, 0.205], [0.435, 0.675, 0.13, 0.16], [0.56, 0.7, 0.165, 0.205], [0.455, 0.44, 0.09, 0.13], [0.43, 0.29, 0.14, 0.045]] },
  'rsi-constellation-mk-iv-taurus': { name: 'RSI Constellation Mk IV Taurus', zones: [[0.075, 0.61, 0.275, 0.065], [0.65, 0.605, 0.28, 0.07], [0.305, 0.655, 0.045, 0.07], [0.655, 0.65, 0.045, 0.075], [0.07, 0.675, 0.24, 0.25], [0.395, 0.695, 0.205, 0.21], [0.435, 0.925, 0.13, 0.05], [0.69, 0.655, 0.245, 0.27], [0.455, 0.44, 0.09, 0.13], [0.43, 0.29, 0.14, 0.045]] },
  'rsi-mantis': { name: 'RSI Mantis', zones: [[0.085, 0.62, 0.215, 0.055], [0.705, 0.62, 0.22, 0.06], [0.08, 0.675, 0.225, 0.25], [0.4, 0.695, 0.215, 0.27], [0.7, 0.665, 0.235, 0.26], [0.455, 0.44, 0.09, 0.13], [0.43, 0.29, 0.14, 0.045]] },
  'rsi-perseus': { name: 'RSI Perseus', zones: [[0.085, 0.625, 0.215, 0.05], [0.705, 0.62, 0.22, 0.065], [0.07, 0.67, 0.24, 0.26], [0.395, 0.695, 0.21, 0.27], [0.695, 0.655, 0.24, 0.275], [0.455, 0.44, 0.09, 0.13], [0.43, 0.29, 0.14, 0.045]] },
  'rsi-scorpius': { name: 'RSI Scorpius', zones: [[0.26, 0.6, 0.185, 0.075], [0.555, 0.595, 0.19, 0.09], [0.255, 0.675, 0.2, 0.23], [0.44, 0.64, 0.12, 0.105], [0.445, 0.735, 0.11, 0.06], [0.55, 0.665, 0.205, 0.23], [0.455, 0.44, 0.09, 0.13], [0.43, 0.29, 0.14, 0.045]] },
};
export const isCockpitShip = (id: unknown): id is string => typeof id === 'string' && Object.hasOwn(COCKPIT_SHIPS, id);

// ---- Field of view -------------------------------------------------------------------------------
// The game's options show the angle from side to side on the player's own screen; its file holds the
// one from top to bottom. Everything here keeps the second ("vertical").

/** The pictures' field of view as the game's options show it, on a 16:9 screen. */
export const PICTURED_FOV = 100;
/** The game never draws the cockpit narrower than this, top to bottom. */
const FOV_FLOOR = 60;
/** What a field of view can be, vertical degrees (`field_of_view` in starorg-core's telemetry.rs). */
const FOV_RANGE = [20, 150] as const;
const WIDE = 16 / 9;

type Size = { w: number; h: number };
const halfTan = (deg: number) => Math.tan((deg * Math.PI) / 360);
const degrees = (t: number) => (Math.atan(t) * 360) / Math.PI;
const isScreen = (s: Size) => s.w / s.h >= 1.2 && s.w / s.h < 6;
/** What is no game screen (an upright one) counts as 16:9. */
const aspect = (s: Size) => (isScreen(s) ? s.w / s.h : WIDE);

export const isFov = (v: unknown): v is number => typeof v === 'number' && v >= FOV_RANGE[0] && v <= FOV_RANGE[1];
/** The number the game's options show for `vertical` on a screen of this shape. */
export const fovShown = (vertical: number, screen: Size): number => Math.round(degrees(halfTan(vertical) * aspect(screen)));
/** The other way round; null: not one the game can have. */
export function fovStored(shown: number, screen: Size): number | null {
  if (!(shown > 0 && shown < 180)) return null;
  const v = degrees(halfTan(shown) / aspect(screen));
  return isFov(v) ? v : null;
}
/** The lowest and highest whole number `fovStored` takes on a screen of this shape. */
export const fovLimits = (screen: Size): [number, number] => [Math.ceil(degrees(halfTan(FOV_RANGE[0]) * aspect(screen))), Math.floor(degrees(halfTan(FOV_RANGE[1]) * aspect(screen)))];
/** What the app found in the game's settings file; `unread`: it could not look, so it says nothing about the file. */
export interface GameFovRead {
  fov: number | null;
  unread: boolean;
}
/** `ask`: null without a channel to ask for. */
export async function readFov(ask: Promise<{ vertical: number | null }> | null): Promise<GameFovRead> {
  try {
    const v = (await ask)?.vertical;
    return { fov: isFov(v) ? v : null, unread: ask === null };
  } catch {
    return { fov: null, unread: true };
  }
}
/** The words beside the field to type it in. `refused`: what was typed is no number the game can have. */
export function fovHint(o: { unread: boolean; refused: boolean; screen: Size }): string {
  if (o.refused) {
    const [lo, hi] = fovLimits(o.screen);
    return `Not used: type a number from ${lo} to ${hi}, as in the game's options.`;
  }
  return `${o.unread ? 'The game\'s settings could not be read' : 'The game\'s settings file gives none'}: type the number from the game's options.`;
}
/** How much larger the cockpit looks than in the pictures; null (not known): the same. */
export const cockpitScale = (vertical: number | null): number => (vertical === null ? 1 : halfTan(PICTURED_FOV) / WIDE / halfTan(Math.max(vertical, FOV_FLOOR)));

// ---- On the canvas -------------------------------------------------------------------------------

/**
 * Where a 16:9 cockpit picture is on this canvas, in the middle. The game keeps the angle from top to
 * bottom, so on a screen the picture has its full height: a wider one shows more at the sides, a
 * taller one less (the picture is wider than the canvas). On what is no game screen it is whole.
 */
export function cockpitArea(c: Size): PartRect {
  const k = isScreen(c) ? c.h / 9 : Math.min(c.w / 16, c.h / 9);
  const w = (16 * k) / c.w;
  const h = (9 * k) / c.h;
  return { x: (1 - w) / 2, y: (1 - h) / 2, w, h };
}

/**
 * The ship's zones as parts of the canvas, cut to it. The cockpit grows and shrinks around the middle
 * of the screen with the field of view; what starts above the middle is the game's flat HUD (the
 * crosshair, the ship diagram) and stays where it is.
 */
export function cockpitZones(ship: string | null, vertical: number | null, canvas: Size): PartRect[] {
  if (!isCockpitShip(ship)) return [];
  const a = cockpitArea(canvas);
  const s = cockpitScale(vertical);
  const cut = (n: number) => Math.max(0, Math.min(1, n));
  return COCKPIT_SHIPS[ship]!.zones.flatMap(([x, y, w, h]) => {
    const by = y < 0.5 ? 1 : s;
    const on = (n: number, from: number, size: number) => cut(from + (0.5 + (n - 0.5) * by) * size);
    const x0 = on(x, a.x, a.w);
    const y0 = on(y, a.y, a.h);
    const r = { x: x0, y: y0, w: on(x + w, a.x, a.w) - x0, h: on(y + h, a.y, a.h) - y0 };
    return r.w > 0.005 && r.h > 0.005 ? [r] : [];
  });
}

/** This much of a zone, or of a part inside one, counts as covering it; a touch at the edge does not. */
const COVERS = 0.1;
/** Whether the part lies over one of the zones. */
export function coversZone(p: PartRect, zones: readonly PartRect[]): boolean {
  return zones.some((z) => {
    const w = Math.min(p.x + p.w, z.x + z.w) - Math.max(p.x, z.x);
    const h = Math.min(p.y + p.h, z.y + z.h) - Math.max(p.y, z.y);
    return w > 0 && h > 0 && w * h >= COVERS * Math.min(p.w * p.h, z.w * z.h);
  });
}

// ---- Handed to Build on screen -------------------------------------------------------------------

export interface CockpitGuide {
  ship: string;
  /** Vertical degrees; null: not known. */
  fov: number | null;
}
/** `cockpit` of the kit (overlayArrange.ts); null: none, or nothing this app knows. */
export function readCockpit(v: unknown): CockpitGuide | null {
  const o = v && typeof v === 'object' ? (v as Record<string, unknown>) : {};
  return isCockpitShip(o.ship) ? { ship: o.ship, fov: isFov(o.fov) ? o.fov : null } : null;
}
