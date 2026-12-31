/**
 * This PC's own values in the designer (docs/plans/specs/v2-panel-designer.md, "The names of places,
 * on this PC only"): where the player is and goes, and the lowest altitude for quantum travel there.
 * They are no signals: in no catalogue, on no bus. Only the answer for this PC's own windows has them
 * (`TelemetrySignals.pc_values`, app/src-tauri/src/contract/pc_values.rs, the same ids); a stream, an
 * overlay, a phone, the relay, the bridge and a recording never do, and a part on one reads "Not
 * shown here" there. No rule may name one (rules.ts). A window can hide them (`hidePc`, viewer.ts
 * `VIEW_PLACES_KEY`). The server the player is on (`pc.shard`, `pc.region`) has a block of its own
 * (serverValues.ts): the overlay over the game shows it too, and that switch leaves it alone. Pure; node tests (tests/designerpcvalues.test.ts).
 */
import type { SignalWire, TelemetrySignals } from '../contract/telemetry.ts';
import { SERVER_IDS, SERVER_VALUES } from './serverValues.ts';
import type { Family, SignalDef, SignalKind } from './signals.ts';

const PREFIX = 'pc.';
export const isPcId = (id: string): boolean => id.startsWith(PREFIX);

interface PcValue {
  kind: SignalKind;
  /** The name shown in the app. */
  label: string;
  /** Offered in the signal picker; the others are for the climb height alone. */
  offered: boolean;
}

const text = (maxChars: number): SignalKind => ({ t: 'text', maxChars });
const metres: SignalKind = { t: 'number', unit: 'm', min: 0, max: null, step: 0 };

const PC_VALUES: Readonly<Record<string, PcValue>> = {
  'pc.place': { kind: text(200), label: 'Place', offered: true },
  'pc.place.full': { kind: text(500), label: 'Full place', offered: true },
  'pc.destination': { kind: text(48), label: 'Destination', offered: true },
  'pc.qt.floor': { kind: metres, label: 'Quantum floor height', offered: true },
  'pc.qt.body': { kind: text(64), label: 'Quantum floor body', offered: true },
  'pc.qt.air': { kind: metres, label: 'Height where the air thins out', offered: false },
  'pc.qt.min': { kind: metres, label: 'Quantum minimum altitude', offered: false },
  'pc.qt.read': { kind: { t: 'bool' }, label: 'Game data read', offered: false },
};
export const PC_IDS: readonly string[] = Object.keys(PC_VALUES);
/** The picker's group. */
export const PC_GROUP = 'This PC only';
/** What the inspector says of a part bound to one. */
export const PC_NOTE = "Shown on this PC's windows only";

const entry = (id: string): { kind: SignalKind; label: string; search?: string } | undefined => (Object.hasOwn(PC_VALUES, id) ? PC_VALUES[id] : Object.hasOwn(SERVER_VALUES, id) ? SERVER_VALUES[id] : undefined);

/** What a `pc.*` id is; undefined for one this build lacks. */
export function pcDef(id: string): SignalDef | undefined {
  const v = entry(id);
  // Its own family, which the catalogue does not have: nothing that asks for one of the catalogue's finds it.
  return v && { id, family: 'pc' as string as Family, kind: v.kind, identity: false, since: 0, retired: null, verified: true, needsShip: false };
}
export const pcLabel = (id: string): string => entry(id)?.label ?? id;
/** What else the picker's search finds it by. */
export const pcSearch = (id: string): string => entry(id)?.search ?? '';
/** Those the picker offers. */
export const pcOffered = (): SignalDef[] => [...PC_IDS.filter((id) => PC_VALUES[id]!.offered), ...SERVER_IDS].map((id) => pcDef(id)!);

/** Stands for a block this window hides; told by identity, so no answer can look like it. */
const HIDDEN: Record<string, SignalWire> = Object.freeze({});
export const isPcHidden = (block: unknown): boolean => block === HIDDEN;
/**
 * The answer with this PC's own values hidden (the window's switch is off): their parts read
 * "Hidden on this window". An answer without the block stays as it is ("Not shown here").
 */
export function withPcHidden(sig: TelemetrySignals): TelemetrySignals;
export function withPcHidden(sig: TelemetrySignals | null): TelemetrySignals | null;
export function withPcHidden(sig: TelemetrySignals | null): TelemetrySignals | null {
  return sig?.pc_values ? { ...sig, pc_values: HIDDEN } : sig;
}

/** Made-up values, for the designer's sample data and the browser mock. */
export const samplePcValues = (): Record<string, SignalWire> => ({
  'pc.place': 'Mock Planet · Mock Station',
  'pc.place.full': 'Mock System · Mock Planet · Mock Station',
  'pc.destination': 'Mock Outpost',
  'pc.qt.floor': 21_000,
  'pc.qt.body': 'Mock Planet',
  'pc.qt.air': 21_000,
  'pc.qt.min': 7500,
  'pc.qt.read': true,
});
