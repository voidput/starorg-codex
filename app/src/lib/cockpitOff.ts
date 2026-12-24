/**
 * What each Cockpit page needs Live telemetry for, in one line, while it is off
 * (components/telemetry/TelemetryOff.svelte). Pure.
 */
import type { CockpitScreenId } from './nav';

const TEXT: Record<CockpitScreenId, string> = {
  telemetry: 'It shows your ship, health and shields while you play, read from the game on this PC.',
  'tele-missions': 'Contracts, play time and recordings come from it.',
  'tele-sharing': 'There is nothing to share until it reads the game.',
  'tele-display': 'The display window shows its live data.',
  'tele-designer': 'Panels show sample data until it is on.',
  'tele-view': 'Your screens show its live data.',
};

export const telemetryOffText = (s: CockpitScreenId): string => TEXT[s];
