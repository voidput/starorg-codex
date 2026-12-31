/**
 * Where a panel can show (docs/plans/specs/v2-panel-designer.md 4 "Surfaces"): a custom panel is
 * offered on a surface only when every signal it binds is served there, and the designer says
 * which surface drops it and why. The lists are the app's own: the display window's commands
 * (src-tauri/display-commands.json, which serves `telemetry_signals`), a paired device (as part of
 * a screen, src-tauri/src/lan/screens.rs), and the stream overlay (panel sources: the panel's own
 * signals, never identity ones, CrimeStat only with its switch, buttons as state lamps). Identity-class bindings read "Not shown here" on every surface. Pure; node tests
 * (tests/designersurfaces.test.ts).
 */
import './wheelMenu.ts';
import { TEAM_KINDS, isPcOnly, signalsOf, walk, type Panel } from './panel.ts';

/** Signals the CrimeStat privacy switch of an overlay source keeps back (panel_overlay.rs `CRIME_STAT_SIGNALS`); `alert.fired` counts CrimeStat alerts too. */
export const CRIME_STAT_SIGNALS: readonly string[] = ['game.crime_stat', 'alert.crimestat_raised', 'alert.crimestat_high', 'alert.fired'];
/** Alert summaries an overlay source with that switch off works out without the CrimeStat alerts. */
export const ALERT_SUMMARIES: readonly string[] = ['alert.active.count', 'alert.active.severity'];

const KEYS = ['button', 'toggle', 'selector', 'stepper', 'wheel'];
function count(p: Panel, kinds: readonly string[]): number {
  let n = 0;
  for (const els of [p.elements, ...Object.values(p.shapes ?? {}).map((x) => x!.elements)]) walk(els, '', (e) => kinds.includes(e.kind) && n++);
  return n;
}
import { isPcId } from './pcValues.ts';
import { isServerId } from './serverValues.ts';
import { defOf, isPluginId } from './pluginValues.ts';
import { isIdentitySignal } from './signals.ts';
import { signalWords } from './catalog.ts';
import { isPositionSignal } from './values.ts';

/** What custom panels need of the display window's list (src-tauri/display-commands.json; the test reads that file). */
export const DISPLAY_SERVES: readonly string[] = ['telemetry_signals', 'telemetry_trigger'];
export const DEFAULT_SERVES: SurfaceServes = { display: DISPLAY_SERVES };

/** A plain signal a paired device never gets (lan/screens.rs `may_see`; a test compares them): CrimeStat, places, jurisdictions (the last event's text names them), log watches. */
export const heldFromDevices = (id: string): boolean => CRIME_STAT_SIGNALS.includes(id) || id === 'game.log.place' || id === 'game.log.last_event' || /^game\.log\.(watch[1-8]|jurisdiction_changed)(\.|$)/.test(id);

export type Surface = 'main' | 'display' | 'device' | 'overlay';
export const SURFACE_LABEL: Readonly<Record<Surface, string>> = { main: 'This window', display: 'Cockpit display', device: 'Phone or tablet (LAN view)', overlay: 'Stream overlay' };

/** The commands a surface serves that custom panels read (`telemetry_signals`) and press with (`telemetry_trigger`). */
export interface SurfaceServes {
  display: readonly string[];
}

export interface SurfaceReport {
  surface: Surface;
  /** The panel shows there at all. */
  shown: boolean;
  /** Why parts of it (or all of it) do not. */
  reasons: string[];
}

/** For each surface: whether the panel shows, and the reasons for what does not. `relay`: this version has it. */
export function surfaceReport(panel: Panel, serves: SurfaceServes = DEFAULT_SERVES, relay = true): SurfaceReport[] {
  const ids = signalsOf(panel);
  const place = ids.some(isPositionSignal);
  const identity = ids.filter((id) => isIdentitySignal(id) && !isPositionSignal(id));
  const unknown = ids.filter((id) => !defOf(id) && !isPluginId(id));
  const theirs = [
    ...ids.filter(isPluginId).map((id) => `${signalWords(id)} is a plugin's value and stays on this PC: it reads "Not shown here"`),
    ...ids.filter((id) => isPcId(id) && !isServerId(id) && !!defOf(id)).map((id) => `${signalWords(id)} is this PC's own and stays on this PC: it reads "Not shown here"`),
  ];
  const server = ids.filter(isServerId).map(signalWords);
  const buttons = count(panel, KEYS);
  const team = count(panel, TEAM_KINDS) > 0;
  const common = [
    ...(team && !relay ? ['The team parts need the relay plugin, which is not part of this version'] : []),
    ...identity.map((id) => `${signalWords(id)} is about who you are: it reads "Not shown here"`),
    ...unknown.map((id) => `${id} is not in this version: it reads "Needs a newer version"`),
  ];
  const per = (surface: Surface, list: readonly string[] | null): SurfaceReport => {
    const shows = (where: string) => (place ? [`Where you are shows only while Navigation is on and "Show my position on ${where}" is on`] : []);
    if (surface === 'main') return { surface, shown: true, reasons: [...common, ...shows('this PC\'s cockpit')] };
    if (surface === 'overlay') {
      // What the stream overlay serves (app/src-tauri/src/designer/panel_overlay.rs): the panel's own
      // signals, never identity ones, CrimeStat only with its switch, buttons as state lamps.
      const crime = ids.filter((id) => CRIME_STAT_SIGNALS.includes(id));
      const sparks = count(panel, ['spark']);
      const charts = count(panel, ['chart']);
      const pages = count(panel, ['page', 'pages']);
      const extra = [
        ...theirs,
        ...server.map((w) => `${w} never goes to a stream: it reads "Not shown here". Over the game it shows`),
        ...crime.map((id) => `${signalWords(id)} only with the source's CrimeStat switch on${id === 'alert.fired' ? ': it counts CrimeStat alerts too' : ''}`),
        ...ids.filter((id) => ALERT_SUMMARIES.includes(id)).map((id) => `${signalWords(id)} leaves CrimeStat alerts out unless the source's CrimeStat switch is on`),
        ...(buttons ? [`${buttons} ${buttons === 1 ? 'control shows its state' : 'controls show their state'} only: no action is served, nothing presses`] : []),
        ...(sparks ? [`${sparks} history ${sparks === 1 ? 'line reads' : 'lines read'} N/A: the history is not sent`] : []),
        ...(charts ? ['A chart starts empty and fills while the source is open: the history is not sent'] : []),
        ...(count(panel, ['sounds']) ? ['The Alert sounds control is left out: it is set in the app'] : []),
        ...(count(panel, ['app_switch']) ? ['The app switches are left out: they are set on the PC'] : []),
        ...(count(panel, ['emotes']) ? ['The emote keys are left out: nothing presses there'] : []),
        ...(count(panel, ['wheel_menu']) ? ['The wheel menu is left out: nothing presses there'] : []),
        ...(count(panel, ['map']) ? ['The map key is left out: where your contract is stays off the stream'] : []),
        ...(count(panel, ['logbook']) ? ['The logbook is left out: contracts and history stay on this PC'] : []),
        ...(place ? ['Where you are is left out: it never goes to a stream. Over the game it shows while Navigation is on and "Show my position over the game" is on'] : []),
        ...(team && relay ? ["The team parts only with this source's Teammates switch on"] : []),
        ...(pages ? ['Page buttons are left out: a source shows one panel or page'] : []),
      ];
      return { surface, shown: true, reasons: [...common, ...extra] };
    }
    if (surface === 'device') {
      const held = ids.filter(heldFromDevices);
      return {
        surface,
        shown: true,
        reasons: [
          ...common,
          ...theirs,
          ...server.map((w) => `${w} stays on this PC: it reads "Not shown here"`),
          'As part of a screen, on a device with "Screens on this device" on',
          ...(isPcOnly(panel) ? ["It shows only this PC's own values: a screen leaves it out there, and its neighbours take its room"] : []),
          ...shows('paired devices'),
          ...held.map((id) => `${signalWords(id)} is not sent to devices: it reads "NO DATA"`),
          ...ids.filter((id) => ALERT_SUMMARIES.includes(id)).map((id) => `${signalWords(id)} leaves CrimeStat alerts out`),
          ...(buttons ? [`${buttons} ${buttons === 1 ? 'control presses' : 'controls press'} only while the PC allows actions from that device; dangerous ones stay on the PC`] : []),
          ...(count(panel, ['emotes']) ? ['The emotes press only while the PC allows actions from that device'] : []),
          ...(count(panel, ['wheel_menu']) ? ['The wheel menu opens pages on the device itself. Its actions press only while the PC allows actions from that device; dangerous ones stay on the PC'] : []),
          ...(count(panel, ['app_switch']) ? ['The app switches say "Set on the PC": a device never turns a part of the app on or off'] : []),
          ...(count(panel, ['map']) ? ['The map key works on the PC only: the place is not sent to devices'] : []),
          ...(count(panel, ['logbook']) ? ['The logbook reads "On the PC only": contracts and history are not sent to a screen on a device'] : []),
          ...(team && relay ? ["The team parts are not shown on a device: teammates' data stays on this PC"] : []),
        ],
      };
    }
    const signalsServed = !!list && list.includes('telemetry_signals');
    if (!signalsServed) return { surface, shown: false, reasons: ['This surface is not sent live values for custom panels'] };
    const presses = list!.includes('telemetry_trigger');
    const extra = buttons && !presses ? [`${buttons} ${buttons === 1 ? 'control shows its state' : 'controls show their state'} only: presses are not served here`] : [];
    return { surface, shown: true, reasons: [...common, ...shows('this PC\'s cockpit'), ...extra] };
  };
  return [per('main', null), per('display', serves.display), per('device', null), per('overlay', null)];
}
