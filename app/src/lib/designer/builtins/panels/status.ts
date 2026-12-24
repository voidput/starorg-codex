/**
 * Built-in panels: status (docs/plans/specs/v2-panel-designer.md, "Adding built-ins"): is anything
 * wrong, is the server well, does the game run smoothly. Read-only data; one author at a time
 * owns this file.
 */
import type { Element, GaugeEl, LampsEl, ReadoutEl, Rect, StackEl } from '../../panel.ts';
import { panels } from '../_panels.ts';

// ---- Alerts: words that go with the tone's own ("Check, CAUTION"), never the same one twice.
const now = { kind: 'readout', signal: 'alert.active.severity', label: 'Status', icon: 'bell', map: { none: 'All clear', info: 'Notice', warn: 'Check', critical: 'Act now' } } satisfies Omit<ReadoutEl, 'at'>;
const holding = { kind: 'readout', signal: 'alert.active.count', label: 'Active', format: 'int' } satisfies Omit<ReadoutEl, 'at'>;
const fired = { kind: 'readout', signal: 'alert.fired', label: 'Fired', format: 'int' } satisfies Omit<ReadoutEl, 'at'>;

/** Which one it is, the ship first, then the body, the law and the server. The weaker rule of a pair holds with the stronger. */
const LIGHTS: LampsEl['items'] = [
  { signal: 'alert.missile_incoming', label: 'Missile' },
  { signal: 'alert.proximity_warning', label: 'Collision' },
  { signal: 'alert.shields_low', label: 'Shields' },
  { signal: 'alert.hull_half', label: 'Hull' },
  { signal: 'alert.hydrogen_low', label: 'Fuel' },
  { signal: 'alert.quantum_low', label: 'Quantum' },
  { signal: 'alert.health_half', label: 'Health' },
  { signal: 'alert.oxygen_low', label: 'Oxygen' },
  { signal: 'alert.radiation', label: 'Radiation' },
  { signal: 'alert.crimestat_raised', label: 'Crime' },
  { signal: 'alert.server_fps_low', label: 'Server' },
  { signal: 'alert.ping_high', label: 'Ping' },
];
const lights = (at: Rect, columns: number): LampsEl => ({ kind: 'lamps', at, size: 'l', columns, items: LIGHTS.map((l) => ({ ...l, map: { active: 'Active', clear: 'Clear' } })) });

// ---- The server, with the limits of its own score (ok from 80, bad under 50), and the link to the game.
const server = { kind: 'readout', signal: 'mission.server.health', label: 'Server', map: { ok: 'Good', degraded: 'Poor', bad: 'Bad', unknown: 'Not on one' }, tones: [{ is: 'degraded', tone: 'warn' }, { is: 'bad', tone: 'danger' }, { is: 'unknown', tone: 'dim' }] } satisfies Omit<ReadoutEl, 'at'>;
const score = { kind: 'gauge', signal: 'mission.server.score', label: 'Score', sweep: 270, tones: [{ below: 50, tone: 'danger' }, { below: 80, tone: 'warn' }] } satisfies Omit<GaugeEl, 'at'>;
const link = { kind: 'readout', signal: 'game.link', label: 'Game link', map: { off: 'Off', starting: 'Starting', connecting: 'Connecting', waiting: 'Waiting', streaming: 'Live', stale: 'Stale', ended: 'Ended' }, tones: [{ is: 'stale', tone: 'warn' }, { is: 'off', tone: 'dim' }, { is: 'ended', tone: 'dim' }] } satisfies Omit<ReadoutEl, 'at'>;
const dropped = { kind: 'readout', signal: 'mission.session.disconnects', label: 'Dropped', format: 'int', tones: [{ above: 0, tone: 'warn' }] } satisfies Omit<ReadoutEl, 'at'>;
const played = { kind: 'readout', signal: 'mission.session.play_time', label: 'Played', format: 'duration' } satisfies Omit<ReadoutEl, 'at'>;

// ---- How the game runs: this PC, then the way to the server (limits of alerts.default.json).
const fps = { kind: 'readout', signal: 'game.perf.fps', label: 'Frame rate', icon: 'gauge', format: 'int', tones: [{ below: 30, tone: 'warn' }] } satisfies Omit<ReadoutEl, 'at'>;
const frame = { kind: 'readout', signal: 'game.perf.frame_time', label: 'Frame', format: '1dp' } satisfies Omit<ReadoutEl, 'at'>;
const gpu = { kind: 'readout', signal: 'game.perf.gpu_time', label: 'GPU', format: '1dp' } satisfies Omit<ReadoutEl, 'at'>;
const ping = { kind: 'readout', signal: 'game.net.ping', label: 'Ping', format: 'int', tones: [{ above: 199, tone: 'warn' }] } satisfies Omit<ReadoutEl, 'at'>;
const loss = { kind: 'readout', signal: 'game.net.packet_loss', label: 'Loss', format: '1dp', unit: '%', tones: [{ above: 1.9, tone: 'warn' }] } satisfies Omit<ReadoutEl, 'at'>;
const rate = { kind: 'readout', signal: 'game.net.server_fps', label: 'Server', format: 'int', tones: [{ below: 11, tone: 'warn' }] } satisfies Omit<ReadoutEl, 'at'>;

/**
 * Ping, loss and server rate come only while the game's own debug display is on, so most of the
 * time there are none: then one line says why, in place of three empty figures.
 */
function network(at: Rect, dir: 'across' | 'down' = 'across', size: 'm' | 'l' = 'm'): StackEl {
  const [x, y, w, h] = at;
  // A child's place is on the panel's own grid, inside the stack's.
  const cell = (i: number): Rect => {
    const cut = (n: number) => Math.round(((dir === 'across' ? w : h) * n) / 3);
    return dir === 'across' ? [x + cut(i), y, cut(i + 1) - cut(i), h] : [x, y + cut(i), w, cut(i + 1) - cut(i)];
  };
  const figures: Element[] = [ping, loss, rate].map((e, i) => ({ ...e, ...(size === 'l' ? { size } : {}), at: cell(i) }));
  return {
    kind: 'stack',
    at,
    cases: [
      { when: { any: [{ signal: 'game.net.ping', above: -1 }, { signal: 'game.net.packet_loss', above: -1 }, { signal: 'game.net.server_fps', above: -1 }] }, elements: figures },
      { when: { signal: 'game.running', is: true }, elements: [{ kind: 'text', at, role: 'label', size: 'l', text: "Ping and server rate show while the game's debug display is on" }] },
    ],
    else: figures,
  };
}

export default panels({
  id: 'status',
  label: 'Status',
  order: 100,
  panels: {
    'builtin-alerts': {
      name: 'Alerts',
      title: 'Alerts',
      size: { default: [6, 4], min: [5, 3], max: [12, 6] },
      elements: [
        { ...now, size: 'l', at: [0, 0, 24, 14] },
        { ...holding, at: [0, 14, 12, 10] },
        { ...fired, at: [12, 14, 12, 10] },
      ],
      shapes: {
        strip: {
          elements: [
            { ...now, size: 'l', at: [0, 0, 12, 24] },
            { ...holding, size: 'l', at: [12, 0, 6, 24] },
            { ...fired, at: [18, 0, 6, 24] },
          ],
        },
        tall: {
          elements: [
            { ...now, size: 'l', at: [0, 0, 24, 10] },
            { ...holding, size: 'l', at: [0, 10, 24, 7] },
            { ...fired, at: [0, 17, 24, 7] },
          ],
        },
        column: {
          elements: [
            { ...now, size: 'l', at: [0, 0, 24, 8] },
            { ...holding, size: 'l', at: [0, 8, 24, 8] },
            { ...fired, size: 'l', at: [0, 16, 24, 8] },
          ],
        },
      },
    },
    'builtin-alerts-large': {
      name: 'Alerts, large',
      title: 'Alerts',
      size: { default: [14, 7], min: [10, 5], max: [24, 12] },
      elements: [
        { ...now, size: 'xl', at: [0, 0, 14, 7] },
        { ...holding, size: 'l', at: [14, 0, 5, 7] },
        { ...fired, size: 'l', at: [19, 0, 5, 7] },
        lights([0, 7, 24, 17], 3),
      ],
      shapes: {
        strip: {
          elements: [
            { ...now, size: 'xl', at: [0, 0, 7, 14] },
            { ...holding, size: 'l', at: [0, 14, 7, 10] },
            lights([7, 0, 17, 24], 3),
          ],
        },
        tall: {
          elements: [
            { ...now, size: 'xl', at: [0, 0, 24, 6] },
            { ...holding, size: 'l', at: [0, 6, 12, 4] },
            { ...fired, size: 'l', at: [12, 6, 12, 4] },
            lights([0, 10, 24, 14], 2),
          ],
        },
        column: {
          elements: [
            { ...now, size: 'xl', at: [0, 0, 24, 4] },
            { ...holding, size: 'l', at: [0, 4, 12, 3] },
            { ...fired, size: 'l', at: [12, 4, 12, 3] },
            lights([0, 7, 24, 17], 1),
          ],
        },
      },
    },
    'builtin-link': {
      name: 'Link and server',
      title: 'Connection',
      size: { default: [9, 4], min: [8, 3], max: [14, 7] },
      elements: [
        { ...score, size: 'l', at: [0, 0, 10, 15] },
        { ...server, size: 'xl', at: [11, 1, 13, 13] },
        { ...link, size: 'l', at: [0, 16, 9, 8] },
        { ...played, size: 'l', at: [9, 16, 9, 8] },
        { ...dropped, size: 'l', at: [18, 16, 6, 8] },
      ],
      shapes: {
        strip: {
          elements: [
            { ...score, size: 'l', at: [0, 0, 6, 24] },
            { ...server, size: 'xl', at: [7, 0, 9, 24] },
            { ...link, size: 'l', at: [16, 0, 8, 12] },
            { ...dropped, size: 'l', at: [16, 12, 8, 12] },
          ],
        },
        tall: {
          elements: [
            { ...score, size: 'l', at: [0, 0, 24, 11] },
            { ...server, size: 'xl', at: [1, 11, 22, 7] },
            { ...link, size: 'l', at: [1, 18, 12, 6] },
            { ...dropped, size: 'l', at: [13, 18, 10, 6] },
          ],
        },
        column: {
          elements: [
            { ...score, size: 'l', at: [0, 0, 24, 8] },
            { ...server, size: 'xl', at: [1, 8, 22, 4] },
            { ...link, size: 'l', at: [1, 12, 22, 4] },
            { ...played, size: 'l', at: [1, 16, 22, 4] },
            { ...dropped, size: 'l', at: [1, 20, 22, 4] },
          ],
        },
      },
    },
    'builtin-performance': {
      name: 'Performance',
      title: 'Performance',
      size: { default: [9, 4], min: [8, 3], max: [14, 7] },
      elements: [
        { ...fps, size: 'xl', at: [0, 0, 24, 9] },
        { ...frame, size: 'l', at: [0, 9, 12, 7] },
        { ...gpu, size: 'l', at: [12, 9, 12, 7] },
        network([0, 16, 24, 8], 'across', 'l'),
      ],
      shapes: {
        strip: {
          elements: [
            { ...fps, size: 'xl', at: [0, 0, 9, 24] },
            { ...frame, size: 'l', at: [9, 0, 8, 12] },
            { ...gpu, size: 'l', at: [17, 0, 7, 12] },
            network([9, 12, 15, 12], 'across', 'l'),
          ],
        },
        wide: {
          elements: [
            { ...fps, size: 'xl', at: [0, 0, 11, 14] },
            { ...frame, size: 'l', at: [11, 0, 7, 14] },
            { ...gpu, size: 'l', at: [18, 0, 6, 14] },
            network([0, 15, 24, 9], 'across', 'l'),
          ],
        },
        tall: {
          elements: [
            { ...fps, size: 'xl', at: [0, 0, 24, 9] },
            { ...frame, size: 'l', at: [0, 9, 12, 5] },
            { ...gpu, size: 'l', at: [12, 9, 12, 5] },
            network([0, 14, 24, 10], 'down'),
          ],
        },
        column: {
          elements: [
            { ...fps, size: 'xl', at: [0, 0, 24, 6] },
            { ...frame, size: 'l', at: [0, 6, 24, 4] },
            { ...gpu, size: 'l', at: [0, 10, 24, 4] },
            network([0, 14, 24, 10], 'down', 'l'),
          ],
        },
      },
    },
  },
});
