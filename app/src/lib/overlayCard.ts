/**
 * The stream overlay card's status badge (components/settings/OverlaySection.svelte), apart so
 * node can test it. Listening with no OBS page connected says it waits for one: Live
 * telemetry's stream runs for the overlay only while a page is open (and 10 s after the last
 * one closed).
 */
import type { OverlayState, OverlayStatus } from './contract/overlay';
import type { StatusTone } from './format';

export const OVERLAY_STATE_TEXT: Record<OverlayState, [StatusTone, string]> = {
  off: ['muted', 'Off'],
  waiting_for_telemetry: ['info', 'Waiting for Live telemetry'],
  listening: ['success', 'Listening'],
  port_in_use: ['warning', 'Port in use'],
  failed: ['destructive', 'Failed'],
};

/** The badge's tone and words for a status. */
export function overlayBadge(s: Pick<OverlayStatus, 'state' | 'port' | 'no_channel' | 'streams'>): { tone: StatusTone; label: string } {
  const [tone, label] = OVERLAY_STATE_TEXT[s.state];
  if (s.state !== 'listening') return { tone, label };
  const on = `Listening on 127.0.0.1:${s.port}`;
  if (s.no_channel) return { tone: 'warning', label: `${on}, no game channel` };
  if (s.streams === 0) return { tone: 'info', label: `${on}, waiting for an OBS page` };
  return { tone, label: on };
}
