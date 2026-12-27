/**
 * Built-in panels: Navigation (docs/plans/specs/nav-game-overlay.md). They read `nav.*`, where the
 * player is: "Position is hidden" until Navigation is on and shows it on that screen (the cockpit,
 * paired devices and the game overlay each have their own switch), and never on a stream.
 * Read-only data; one author at a time owns this file.
 */
import { panels } from '../_panels.ts';

export default panels({
  id: 'nav',
  label: 'Navigation',
  order: 55,
  panels: {
    'builtin-nav-strip': {
      name: 'Heading strip',
      title: 'Way to go',
      size: { default: [12, 4], min: [6, 2], max: [24, 8] },
      elements: [{ kind: 'nav_strip', at: [0, 0, 24, 24] }],
    },
    'builtin-nav-way': {
      name: 'Way to a place',
      title: 'Way to go',
      size: { default: [8, 3], min: [4, 2], max: [16, 6] },
      elements: [{ kind: 'nav_strip', at: [0, 0, 24, 24], plain: true }],
    },
    'builtin-nav-radar': {
      name: 'Planet radar',
      title: 'Around you',
      size: { default: [8, 8], min: [5, 4], max: [16, 12] },
      elements: [{ kind: 'nav_radar', at: [0, 0, 24, 24] }],
    },
    // Needs no /showlocation: the destination alone.
    'builtin-nav-light': {
      name: 'Light at a place',
      title: 'Light at a place',
      size: { default: [8, 3], min: [6, 2], max: [16, 6] },
      elements: [{ kind: 'daylight', at: [0, 0, 24, 24] }],
    },
  },
});
