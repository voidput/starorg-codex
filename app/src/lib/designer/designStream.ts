/**
 * The event stream of the overlay design page (`/d/<slot>/events`), for OBS. The game overlay reads
 * the same messages (designOverlay.ts) from the app's own events and loads none of this.
 */
import type { DesignStreamHandlers } from './designOverlay.ts';
import type { StreamDeps } from '../overlay/stream.ts';
import { openEventStream } from './panelStream.ts';

export function openDesignStream(url: string, h: DesignStreamHandlers, deps: StreamDeps): { stop(): void } {
  return openEventStream(url, h, deps, { hello: (v) => h.hello(v), config: (v) => h.config(v), view: (v) => h.view(v), values: (v) => h.values(v), alert: (v) => h.alert(v) });
}
