/** Built-in panels: switches, lamps and buttons (docs/plans/specs/v2-panel-designer.md 4). Read-only. */
import type { Panel } from '../panel.ts';

const inShip: NonNullable<Panel['needs']> = { context: ['ship', 'ground', 'quantum', 'mining', 'salvage'], empty: 'No ship' };

export const power = {
  format: 'starorg-codex-panel',
  version: 1,
  name: 'Power',
  title: 'Power',
  size: { default: [6, 4], min: [4, 3], max: [12, 8] },
  needs: inShip,
  elements: [
    {
      kind: 'lamps',
      at: [0, 0, 24, 24],
      columns: 2,
      items: [
        { signal: 'control.power.main', label: 'Main' },
        { signal: 'control.power.shields', label: 'Shields' },
        { signal: 'control.power.thrusters', label: 'Thrusters' },
        { signal: 'control.power.weapons', label: 'Weapons' },
      ],
    },
  ],
} satisfies Panel;

export const systemLamps = {
  format: 'starorg-codex-panel',
  version: 1,
  name: 'System lamps',
  title: 'Systems',
  size: { default: [10, 4], min: [6, 3], max: [24, 8] },
  needs: inShip,
  elements: [
    {
      kind: 'lamps',
      at: [0, 0, 24, 24],
      columns: 5,
      items: [
        { signal: 'ship.lamp.pwr', label: 'PWR' },
        { signal: 'ship.lamp.wpn', label: 'WPN' },
        { signal: 'ship.lamp.thr', label: 'THR' },
        { signal: 'ship.lamp.shld', label: 'SHLD' },
        { signal: 'ship.lamp.cool', label: 'COOL' },
        { signal: 'ship.lamp.qdrv', label: 'QDRV' },
        { signal: 'ship.lamp.radr', label: 'RADR' },
        { signal: 'ship.lamp.prox', label: 'PROX' },
        { signal: 'ship.lamp.hit', label: 'HIT' },
        { signal: 'ship.lamp.misl', label: 'MISL' },
      ],
    },
  ],
} satisfies Panel;

export const gearLights = {
  format: 'starorg-codex-panel',
  version: 1,
  name: 'Gear and lights',
  title: 'Gear and lights',
  size: { default: [6, 3], min: [4, 3], max: [12, 6] },
  needs: inShip,
  elements: [
    { kind: 'button', at: [0, 0, 12, 24], action: 'v_toggle_landing_system', label: 'Gear', state: 'control.gear' },
    { kind: 'button', at: [12, 0, 12, 24], action: 'v_lights', label: 'Lights', state: 'control.lights' },
  ],
} satisfies Panel;

export const flightAssists = {
  format: 'starorg-codex-panel',
  version: 1,
  name: 'Flight assists',
  title: 'Assists',
  size: { default: [8, 4], min: [6, 3], max: [16, 8] },
  needs: inShip,
  elements: [
    {
      kind: 'lamps',
      at: [0, 0, 24, 24],
      columns: 2,
      items: [
        { signal: 'control.master_mode', label: 'Mode' },
        { signal: 'control.ifcs.g_safe', label: 'G-safe' },
        { signal: 'control.ifcs.esp', label: 'ESP' },
        { signal: 'control.ifcs.decoupled', label: 'Coupling', map: { COUPLED: 'Coupled', DECOUPLED: 'Decoupled' } },
      ],
    },
  ],
} satisfies Panel;
