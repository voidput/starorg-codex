/**
 * Where a panel can show (docs/plans/specs/v2-panel-designer.md 4 "Surfaces"): a custom panel is
 * offered on a surface only when every signal it binds is served there, and the designer says
 * which surface drops it and why. The lists are the app's own: the display window's commands
 * (src-tauri/display-commands.json, which serves `telemetry_signals`), a paired device's
 * (`REMOTE_SERVED`, which does not), and the stream overlay (no custom panels yet; it never takes
 * a press). Identity-class bindings read "Not shown here" on every surface. Pure; node tests
 * (tests/designersurfaces.test.ts).
 */
import { buttonsOf, signalsOf, type Panel } from './panel.ts';
import { isIdentitySignal, signalDef } from './signals.ts';
import { signalWords } from './catalog.ts';
import { REMOTE_SERVED } from '../remote/transport.ts';

/** What custom panels need of the display window's list (src-tauri/display-commands.json; the test reads that file). */
export const DISPLAY_SERVES: readonly string[] = ['telemetry_signals', 'telemetry_trigger'];
export const DEFAULT_SERVES = { display: DISPLAY_SERVES, device: REMOTE_SERVED as readonly string[] };

export type Surface = 'main' | 'display' | 'device' | 'overlay';
export const SURFACE_LABEL: Readonly<Record<Surface, string>> = { main: 'This window', display: 'Display window', device: 'Phone or tablet (LAN view)', overlay: 'Stream overlay' };

/** The commands a surface serves that custom panels read (`telemetry_signals`) and press with (`telemetry_trigger`). */
export interface SurfaceServes {
  display: readonly string[];
  device: readonly string[];
}

export interface SurfaceReport {
  surface: Surface;
  /** The panel shows there at all. */
  shown: boolean;
  /** Why parts of it (or all of it) do not. */
  reasons: string[];
}

/** For each surface: whether the panel shows, and the reasons for what does not. */
export function surfaceReport(panel: Panel, serves: SurfaceServes = DEFAULT_SERVES): SurfaceReport[] {
  const ids = signalsOf(panel);
  const identity = ids.filter(isIdentitySignal);
  const unknown = ids.filter((id) => !signalDef(id));
  const buttons = buttonsOf(panel);
  const common = [
    ...identity.map((id) => `${signalWords(id)} is about who you are: it reads "Not shown here"`),
    ...unknown.map((id) => `${id} is not in this version: it reads "Needs a newer version"`),
  ];
  const per = (surface: Surface, list: readonly string[] | null): SurfaceReport => {
    if (surface === 'main') return { surface, shown: true, reasons: common };
    if (surface === 'overlay') return { surface, shown: false, reasons: ['Panels on the stream overlay come later; there a button would show its state only'] };
    const signalsServed = !!list && list.includes('telemetry_signals');
    if (!signalsServed) return { surface, shown: false, reasons: [surface === 'device' ? 'Live values for custom panels are not sent to paired devices yet' : 'This surface is not sent live values for custom panels'] };
    const presses = list!.includes('telemetry_trigger');
    const extra = buttons.length && !presses ? [`${buttons.length} ${buttons.length === 1 ? 'button shows' : 'buttons show'} their state only: presses are not served here`] : [];
    return { surface, shown: true, reasons: [...common, ...extra] };
  };
  return [per('main', null), per('display', serves.display), per('device', serves.device), per('overlay', null)];
}
