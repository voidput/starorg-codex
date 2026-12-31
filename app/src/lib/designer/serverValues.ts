/**
 * The server the player is on, in the designer (docs/plans/specs/v2-panel-designer.md, "The server
 * you are on, on your own screens"): its shard, its region, the time on it and what goes with them. No signals, as the other
 * values of this PC (`pc.*`): in no catalogue, on no bus and in no rule. Only the player's own
 * screens on this PC get them: the app's windows and the overlay over the game
 * (`TelemetrySignals.server_values`, app/src-tauri/src/contract/server_values.rs, the same ids). A
 * stream, a phone, the relay, the bridge and a recording never do, and a part on one reads "Not
 * shown here" there. `identity.shard` and `identity.shard_id` are other values, which no panel gets.
 * Pure; node tests (tests/designerserver.test.ts).
 */
import type { SignalWire } from '../contract/telemetry.ts';
import type { SignalKind } from './signals.ts';

interface ServerValue {
  kind: SignalKind;
  /** The name shown in the app. */
  label: string;
  /** What else a search finds it by. */
  search: string;
}

const text = (maxChars: number): SignalKind => ({ t: 'text', maxChars });
const seconds: SignalKind = { t: 'number', unit: 's', min: 0, max: null, step: 1 };

export const SERVER_VALUES: Readonly<Record<string, ServerValue>> = {
  'pc.shard': { kind: text(16), label: 'Server shard', search: 'server name shard' },
  'pc.region': { kind: text(40), label: 'Server region', search: 'server name region' },
  'pc.server': { kind: text(64), label: 'Server region and shard', search: 'server name region shard line' },
  'pc.region.code': { kind: text(8), label: 'Server region code', search: 'server region code' },
  'pc.shard.number': { kind: text(5), label: 'Server shard number', search: 'server shard number' },
  'pc.shard.id': { kind: text(64), label: 'Full shard id', search: 'server shard id full' },
  'pc.channel': { kind: text(40), label: 'Game channel', search: 'server channel live ptu' },
  'pc.server.time': { kind: seconds, label: 'Time on this server', search: 'server shard time session' },
  'pc.queue.eta': { kind: seconds, label: 'Login queue estimate', search: 'server login queue wait time' },
};
export const SERVER_IDS: readonly string[] = Object.keys(SERVER_VALUES);
export const isServerId = (id: string): boolean => Object.hasOwn(SERVER_VALUES, id);
/** What the inspector says of a part bound to one. */
export const SERVER_NOTE = 'Shown on this PC only: in the app\'s windows and in the overlay over the game. A stream, a phone and the relay read "Not shown here"';

/** Made-up values, for the designer's sample data and the browser mock. */
export const sampleServerValues = (): Record<string, SignalWire> => ({
  'pc.shard': 'MOCK1A · 001',
  'pc.region': 'Mock Region',
  'pc.server': 'Mock Region · shard 001',
  'pc.region.code': 'MOCK1A',
  'pc.shard.number': '001',
  'pc.shard.id': 'mock_mock1a_00000000_001',
  'pc.channel': 'MOCK',
  'pc.server.time': 4980,
  'pc.queue.eta': 90,
});
