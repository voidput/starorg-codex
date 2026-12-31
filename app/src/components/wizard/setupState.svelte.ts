/**
 * What setup starts from, read from the app's own stores and the system (`Facts`, features.ts).
 * One per open wizard; `load` reads what no store keeps (screens, window, startup, plugins).
 */
import { api, toContractError, type ContractError } from '@/lib/contract/client';
import { telemetryApi, type DisplayMonitors } from '@/lib/contract/telemetry';
import type { AutostartStatus, WindowSettings } from '@/lib/contract/types';
import { BUILTIN_PANELS } from '@/lib/designer/builtins/index';
import { BUILTIN_OVERLAYS } from '@/lib/designer/builtins/overlays';
import { MAX_OVERLAYS } from '@/lib/designer/overlayDesigns';
import { gate, overlayNeeds } from '@/lib/designer/partConditions';
import { designer } from '@/lib/designer/store.svelte';
import { monitorLabel, monitorName, type MonitorInfo } from '@/lib/display';
import { chosenMonitor } from '@/lib/gameOverlayCard';
import { LIVE_DESIGN_KEY } from '@/lib/liveRoom';
import { app } from '@/lib/stores/app.svelte';
import { autoOpenSetting } from '@/lib/stores/displayAutoOpen.svelte';
import { displays } from '@/lib/stores/displays.svelte';
import { gameOverlay } from '@/lib/stores/gameOverlay.svelte';
import { lan } from '@/lib/stores/lan.svelte';
import { overlay } from '@/lib/stores/overlay.svelte';
import { partNeeds } from '@/lib/stores/partNeeds.svelte';
import { plugins } from '@/lib/stores/plugins.svelte';
import { telemetry } from '@/lib/stores/telemetry.svelte';
import { telemetryTarget } from '@/lib/telemetry';
import { TELEMETRY, extraRows, moreRows, type ExtraRow } from './extras';
import { telKey, type Facts } from './features';
import { shortScreen } from './monitorMap';
import type { GameOverlayPrefs } from '@/lib/contract/gameOverlay';

/** A monitor for the overlay over the game, as kept in the draft: a place, not a list index. */
export const MAIN_MONITOR = 'main';
export const monitorKey = (m: { name: string | null; x: number; y: number }): string => JSON.stringify([m.name, Math.round(m.x), Math.round(m.y)]);
/** The overlay settings of a key; null: the key is not one. */
export function monitorOf(key: string): Pick<GameOverlayPrefs, 'monitor_name' | 'monitor_x' | 'monitor_y'> | null {
  if (key === MAIN_MONITOR) return { monitor_name: null, monitor_x: null, monitor_y: null };
  try {
    const [name, x, y] = JSON.parse(key) as [string | null, number, number];
    return typeof x === 'number' && typeof y === 'number' ? { monitor_name: name, monitor_x: x, monitor_y: y } : null;
  } catch {
    return null;
  }
}

function liveDesign(): string | null {
  try {
    return localStorage.getItem(LIVE_DESIGN_KEY);
  } catch {
    return null;
  }
}

/** What a screen that is not connected is called; never its Windows device path. */
function goneName(key: string, none: string): string {
  const name = monitorOf(key)?.monitor_name;
  return name ? monitorName({ name }) : none;
}

export class SetupState {
  mons = $state.raw<DisplayMonitors | null>(null);
  monsError = $state<ContractError | null>(null);
  window = $state.raw<WindowSettings | null>(null);
  autostart = $state.raw<AutostartStatus | null>(null);
  mainCockpit = $state<string | null>(liveDesign());
  /** What the stores say has been read once (or failed). */
  ready = $state(false);
  /** Nothing was set up when the wizard opened; its own changes do not count. */
  readonly firstRun: boolean;

  constructor(firstRun: boolean) {
    this.firstRun = firstRun;
  }

  readonly monitors = $derived<MonitorInfo[]>(Array.isArray(this.mons?.monitors) ? this.mons.monitors : []);
  /** The ready-made overlays this build and PC can show. */
  readonly readyOverlays = $derived(gate(BUILTIN_OVERLAYS, (b) => overlayNeeds(b.design, (r) => BUILTIN_PANELS[r]), partNeeds.met, 'overlays').offered);

  /** Every row a switch of setup can name (extrasApply.ts). */
  readonly rows = $derived<ExtraRow[]>([
    ...moreRows(plugins.rows),
    ...extraRows([], overlay.status ? { available: overlay.available, enabled: overlay.status.enabled } : null, lan.status ? { available: lan.available, enabled: lan.status.settings.enabled } : null),
  ]);

  readonly facts = $derived.by<Facts>(() => {
    const t = telemetry.status;
    const tele = plugins.rows.find((p) => p.id === TELEMETRY);
    const hasTele = !!t && tele?.state.state !== 'unavailable';
    const teleOn = hasTele && !!t?.settings.enabled && tele?.enabled !== false;
    const channels = (Array.isArray(t?.channels) ? t.channels : []).map((c) => ({ install: c.install, channel: c.channel, offered: c.offered, user_cfg: c.user_cfg, line: { line: c.telemetry_line.line, state: c.telemetry_line.state }, telemetry_line: c.telemetry_line }));
    const target = telemetryTarget(
      channels.filter((c) => c.offered),
      telemetry.picked,
      t?.streaming ?? null,
      app.install && app.channelName ? `${app.install.id}/${app.channelName}` : null,
    );
    const g = gameOverlay.status;
    const at = g ? chosenMonitor(g.prefs, this.monitors) : null;
    const installs = app.overview?.installs ?? [];
    return {
      firstRun: this.firstRun,
      on: {
        strings: installs.some((i) => i.channels.some((c) => c.set_up)),
        telemetry: teleOn,
        screens: autoOpenSetting.open || displays.sets.length > 0,
        gameOverlay: !!g?.prefs.enabled,
        streamOverlay: !!overlay.status?.enabled,
        phone: !!lan.status?.settings.enabled,
      },
      has: { strings: true, telemetry: hasTele, screens: hasTele, gameOverlay: hasTele && !!g, streamOverlay: hasTele && overlay.available, phone: hasTele && lan.available },
      more: moreRows(plugins.rows).filter((r) => hasTele || !r.requires.includes(TELEMETRY)),
      installSaved: installs.some((i) => i.saved),
      installs,
      tele: t ? { channels, target: target ? telKey(target) : null, mode: t.settings.triggers ? 'actions' : 'metrics' } : null,
      mainCockpit: this.mainCockpit,
      nameOf: displays.nameOf,
      monitors: this.monitors,
      sets: displays.sets,
      setsLocked: displays.newer,
      auto: { open: autoOpenSetting.open, close: autoOpenSetting.close, trigger: autoOpenSetting.trigger, what: autoOpenSetting.what },
      gameOverlay: g
        ? {
            design: g.prefs.design,
            monitor: at !== null ? monitorKey(this.monitors[at]!) : g.prefs.monitor_x === null || g.prefs.monitor_y === null ? MAIN_MONITOR : monitorKey({ name: g.prefs.monitor_name, x: g.prefs.monitor_x, y: g.prefs.monitor_y }),
            designs: designer.overlays.map((o) => ({ id: o.id, name: o.name })),
            ready: this.readyOverlays.map((b) => ({ id: b.design.id, name: b.design.name })),
            // Not read: no copy is offered in place of an overlay that is only not known.
            room: !designer.error && designer.overlays.length < MAX_OVERLAYS,
            screenWords: this.screenWords,
          }
        : null,
      window: this.window,
      autostart: this.autostart,
    };
  });

  /** "the main screen", "screen 2", or the name of one that is not connected. */
  screenWords = (key: string): string => {
    const m = this.monitors.find((x) => monitorKey(x) === key);
    return key === MAIN_MONITOR ? 'the main screen' : m ? shortScreen(this.monitors, m) : goneName(key, 'a screen that is not connected');
  };

  /** The screens to pick from for the overlay over the game. */
  overlayScreens(chosen: string): { id: string; label: string }[] {
    const list = [{ id: MAIN_MONITOR, label: 'The main screen' }, ...this.monitors.map((m, i) => ({ id: monitorKey(m), label: monitorLabel(m, i, this.monitors, this.mons?.can_place) }))];
    return list.some((o) => o.id === chosen) ? list : [...list, { id: chosen, label: `${goneName(chosen, 'A screen')} (not connected)` }];
  }

  readCockpit(): void {
    this.mainCockpit = liveDesign();
  }

  async readScreens(): Promise<void> {
    this.monsError = null;
    try {
      this.mons = await telemetryApi.displayMonitors();
    } catch (e) {
      this.monsError = toContractError(e);
    }
  }

  async load(): Promise<void> {
    gameOverlay.ensure();
    designer.ensure();
    void partNeeds.ensure();
    const quiet = (p: Promise<unknown>) => p.catch(() => undefined);
    await Promise.all([
      quiet(plugins.ensure()),
      telemetry.load(true),
      // Awaited too: setup opened for one of these goes to its step only once it is known.
      overlay.refresh(),
      lan.refresh(),
      gameOverlay.read(),
      quiet(designer.load()),
      this.readScreens(),
      quiet(api.windowSettings().then((w) => (this.window = w))),
      quiet(api.autostartStatus().then((a) => (this.autostart = a))),
    ]);
    this.ready = true;
  }
}
