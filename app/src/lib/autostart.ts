/** "Start StarOrg Codex when the PC starts" in words: what the system has now (Settings and setup). */
import type { AutostartStatus } from './contract/types';

export const AUTOSTART_LABEL = 'Start StarOrg Codex when the PC starts';

/** The line under the switch, and whether it is something to look at. */
export function autostartLine(s: AutostartStatus | null): { text: string; warn: boolean } {
  if (!s) return { text: 'Reading what the system has now…', warn: false };
  if (!s.available) return { text: s.reason ?? 'Not available on this system.', warn: false };
  switch (s.state) {
    case 'on':
      return { text: 'Your system has it on now.', warn: false };
    case 'other-copy':
      return { text: `It starts another copy now: ${s.command || 'an unreadable entry'}. Turning it on here points it at this copy.`, warn: true };
    case 'off-in-system':
      return { text: "It is switched off in your system's startup settings. On Windows, turn it on there.", warn: true };
    default:
      return { text: 'Your system has it off now.', warn: false };
  }
}
