/**
 * The `qt_floor` part, "Climb height": how high to climb before quantum travel can start
 * (docs/plans/specs/v2-panel-designer.md, "Adding built-ins"). It works nothing out itself: the text,
 * the bar and the reasons are lib/cockpit/qtFloor.ts `qtFloorView`'s, fed from the panel's readings.
 * The floor is this PC's own (pcValues.ts), so elsewhere the part reads "Not shown here". Pure; node
 * tests (tests/designerqtfloor.test.ts).
 */
import type { TelemetryQtFloor, TelemetryQuantum, TelemetrySignals } from '../contract/telemetry.ts';
import { qtFloorView, type QtTone } from '../cockpit/qtFloor.ts';
import { readSignal, type MissingReading, type Reading } from './values.ts';

/**
 * What it reads of the bus (panel_overlay.rs `QT_FLOOR_SIGNALS`). Both fuels: a seat without the
 * pilot's instruments reads 0 for them, and for the altitude too.
 */
export const QT_FLOOR_SIGNALS = ['ship.altitude', 'ship.vehicle_type', 'control.master_mode', 'control.operator_mode', 'ship.quantum.state', 'ship.quantum.spool', 'ship.fuel.hydrogen', 'ship.fuel.quantum'] as const;
/** And of this PC's own values. */
export const QT_FLOOR_PC = ['pc.qt.floor', 'pc.qt.body', 'pc.qt.air', 'pc.qt.min', 'pc.qt.read'] as const;

export type QtFloorPart =
  | { t: 'missing'; r: MissingReading }
  | {
      t: 'view';
      /** The line: "QT min 3.2 km est.", "↑ 1.4 km to QT est.", or why there is none. */
      head: string;
      /** Null: calm words, no height. */
      tone: QtTone | null;
      /** Why a jump cannot start: "Too low", "Blocked by atmosphere (est.)"; '' when nothing does. */
      note: string;
      /** The climb bar, 0..1 of the floor; null: none. */
      fill: number | null;
      /** One sentence for the tooltip and screen readers; '' where the line says it all. */
      title: string;
    };

const num = (r: Reading): number | null => (r.t === 'number' ? r.v : null);
const word = (r: Reading): string | null => (r.t === 'state' ? r.key : r.t === 'text' ? r.v : null);

export function qtFloorPart(sig: TelemetrySignals | null): QtFloorPart {
  const read = (id: (typeof QT_FLOOR_SIGNALS)[number] | (typeof QT_FLOOR_PC)[number]) => readSignal(sig, id);
  const known = read('pc.qt.read');
  if (known.t === 'not_here' || known.t === 'hidden_here' || known.t === 'no_data') return { t: 'missing', r: known };
  const alt = read('ship.altitude');
  if (alt.t === 'no_ship') return { t: 'missing', r: alt };
  const [metres, body] = [num(read('pc.qt.floor')), word(read('pc.qt.body'))];
  const floor: TelemetryQtFloor | null = metres === null ? null : { body: body ?? 'this place', floor_m: metres, air_m: num(read('pc.qt.air')), min_m: num(read('pc.qt.min')) };
  const state = word(read('ship.quantum.state'));
  const v = qtFloorView({
    altitude: num(alt),
    floor,
    master: word(read('control.master_mode')),
    operator: word(read('control.operator_mode'))?.toLowerCase() ?? null,
    vehicleType: word(read('ship.vehicle_type')),
    quantum: state === null ? null : { state: state as TelemetryQuantum['state'], spool: num(read('ship.quantum.spool')) ?? 0 },
    blind: num(read('ship.fuel.hydrogen')) === 0 && num(read('ship.fuel.quantum')) === 0,
    noData: known.t === 'bool' && !known.v,
  });
  const calm = (head: string, title = ''): QtFloorPart => ({ t: 'view', head, tone: null, note: '', fill: null, title });
  if (v.hint) return calm('Read game data', v.hint);
  if (!v.cell) return calm(state === 'traveling' || state === 'aligning' ? 'In quantum travel' : 'No quantum floor here');
  // The climb is on the line already: the note says only what it means.
  const note = v.low ? (v.low.blocked ? v.low.text : 'Too low') : '';
  return { t: 'view', head: v.cell.text, tone: v.cell.tone, note, fill: v.low?.fill ?? null, title: v.cell.title };
}

/** What a screen reader hears: the line, what it means, then the sentence. */
export const spokenQtFloor = (v: Extract<QtFloorPart, { t: 'view' }>): string => [v.head, v.note, v.title].filter(Boolean).join('. ');
