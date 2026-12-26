/**
 * What each page of the live data needs Live telemetry for, in one line, while it is off
 * (components/telemetry/TelemetryOff.svelte). Pure.
 */
import type { CockpitScreenId } from './nav';

const TEXT: Record<CockpitScreenId, string> = {
  telemetry: 'It shows your ship, health and shields while you play, read from the game on this PC.',
  'tele-missions': 'Contracts, play time and recordings come from it.',
  'tele-sharing': 'There is nothing to share until it reads the game.',
  'share-bridge': 'The telemetry bridge serves its live data to programs on this PC.',
  'share-relay': 'The relay sends its live data to your team.',
  'share-lan': 'LAN view shows its live data on your device.',
  'share-overlay': 'The overlay shows its live data in OBS.',
  'game-overlay': 'The overlay shows its live data over the game.',
  'tele-screens': 'Cockpits show its live data.',
  'tele-designer': 'Panels show sample data until it is on.',
  'tele-view': 'Cockpits show its live data.',
};

export const telemetryOffText = (s: CockpitScreenId): string => TEXT[s];
