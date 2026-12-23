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

/**
 * The overlay in a short badge and one sentence, for the Live page's Telemetry settings drawer:
 * the badge is the state ("Listening"), the sentence where and what is missing.
 */
export function overlayStatusLine(s: Pick<OverlayStatus, 'state' | 'port' | 'no_channel' | 'streams' | 'error'>): { tone: StatusTone; label: string; text: string } {
  const { tone } = overlayBadge(s);
  const label = OVERLAY_STATE_TEXT[s.state][1];
  switch (s.state) {
    case 'off':
      return { tone, label, text: 'Nothing is served.' };
    case 'waiting_for_telemetry':
      return { tone, label, text: 'It starts once Live telemetry is on.' };
    case 'port_in_use':
      return { tone, label, text: s.error ?? `Port ${s.port} is in use by another program.` };
    case 'failed':
      return { tone, label, text: s.error ?? 'The overlay could not start.' };
    case 'listening': {
      const at = `On 127.0.0.1:${s.port}`;
      if (s.no_channel) return { tone, label, text: `${at}; no game channel to show yet.` };
      if (s.streams === 0) return { tone, label, text: `${at}; no OBS page is open.` };
      return { tone, label, text: `${at}; ${s.streams} OBS ${s.streams === 1 ? 'page' : 'pages'} connected.` };
    }
  }
}
