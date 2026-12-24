/**
 * The built-in panels, written in the panel format (docs/plans/specs/v2-panel-designer.md 4,
 * "Built-ins as data"): read-only; Duplicate (the designer, next step) makes an editable copy.
 * Only catalogue signals and actions the game lists; tests/designerbuiltins.test.ts parses
 * every one with zero issues.
 */
import type { Panel } from '../panel.ts';
import { altitude, gforce, heading, speed } from './flight.ts';
import { countermeasures, fuel, hull, quantum, shields } from './ship.ts';
import { flightAssists, gearLights, power, systemLamps } from './systems.ts';
import { alertsSummary, tracker, vitals } from './status.ts';

/** Id to panel, in the order the catalogue lists them. */
export const BUILTIN_PANELS: Readonly<Record<string, Panel>> = {
  'builtin-speed': speed,
  'builtin-heading': heading,
  'builtin-altitude': altitude,
  'builtin-g': gforce,
  'builtin-fuel': fuel,
  'builtin-hull': hull,
  'builtin-shields': shields,
  'builtin-quantum': quantum,
  'builtin-countermeasures': countermeasures,
  'builtin-power': power,
  'builtin-lamps': systemLamps,
  'builtin-gear-lights': gearLights,
  'builtin-assists': flightAssists,
  'builtin-vitals': vitals,
  'builtin-alerts': alertsSummary,
  'builtin-tracker': tracker,
};
