/**
 * Sidebar layout (spec 9.3, addendum §6.6, §7.8): Home · Customize (Enhancements, Strings, Patches,
 * Blueprints, Ships) · Game (Shops, Commodities, Mining, Loot, Wikelo) · Cockpit (Live telemetry,
 * Missions & stats, Sharing, Display window, Designer, Cockpit view; Live telemetry alone while it is off,
 * docs/plans/specs/cockpit-group.md) · Dev (Explorer, Datasets, Diff, Files; only with Settings >
 * Advanced > Developer mode on) · App (Backups, Activity, Settings). With Developer mode on, Alt+9
 * opens the Explorer and Settings moves to Alt+0 (Q-D6: Datasets and Diff through Ctrl+K).
 */
export type ScreenId = 'home' | 'enhancements' | 'strings' | 'patches' | 'blueprints' | 'ships' | 'shops' | 'commodities' | 'mining' | 'loot' | 'wikelo' | CockpitScreenId | DevicesScreenId | 'backups' | 'activity' | 'settings' | DevScreenId;
/** Device lights (docs/plans/specs/v2-devices-and-bindings.md, section 12): listed last in the Cockpit group. */
export type DevicesScreenId = 'devices';
/** The Cockpit group's pages (docs/plans/specs/cockpit-group.md). Live telemetry keeps the id `telemetry`. */
export type CockpitScreenId = 'telemetry' | 'tele-missions' | 'tele-sharing' | 'tele-display' | 'tele-designer' | 'tele-view';
export type DevScreenId = 'explorer' | 'datasets' | 'diff' | 'files';

export interface NavItem {
  id: ScreenId;
  label: string;
  description: string;
  /** Keyboard shortcut digit (Alt+n); empty = palette only. */
  key: string;
  /** Shown next to the label (an experimental screen). */
  badge?: string;
}

export interface NavGroup {
  label: string | null;
  items: NavItem[];
}

export const NAV: NavGroup[] = [
  { label: null, items: [{ id: 'home', label: 'Home', description: 'Your game channels and their state', key: '1' }] },
  {
    label: 'Customize',
    items: [
      { id: 'enhancements', label: 'Enhancements', description: 'Stats and tags added to item names and descriptions', key: '2' },
      { id: 'strings', label: 'Strings', description: 'Every text in the game, what it says now and what it said before', key: '3' },
      { id: 'patches', label: 'Patches', description: 'Fixes for known text bugs', key: '4' },
      { id: 'blueprints', label: 'Blueprints', description: 'Every blueprint, who owns it per character and channel, imports and StarOrg sync', key: '5' },
      { id: 'ships', label: 'Ships', description: 'Your fleet: order and rename ships in game lists', key: '6' },
    ],
  },
  {
    label: 'Game',
    items: [
      { id: 'shops', label: 'Shops', description: 'What each shop sells, by category, from UEX market data', key: '' },
      { id: 'commodities', label: 'Commodities', description: 'Every tradable resource: refined form, quality, where it is mined, kiosk prices', key: '' },
      { id: 'mining', label: 'Mining', description: 'Where each resource spawns, its quality there and how hard it is to mine', key: '' },
      { id: 'loot', label: 'Loot', description: 'What drops in each loot area or on each NPC, and where each item drops, with rough odds', key: '' },
      { id: 'wikelo', label: 'Wikelo', description: "Wikelo's trades: what each gives and everything to bring, down to raw materials", key: '' },
    ],
  },
  {
    label: 'App',
    items: [
      { id: 'backups', label: 'Backups', description: 'What changed the game text on this channel, with a backup to go back to', key: '7' },
      { id: 'activity', label: 'Activity', description: 'What the app did: applies, game launches and warnings', key: '8' },
      { id: 'settings', label: 'Settings', description: 'Your game, how the app looks, what goes online, storage and advanced options', key: '9' },
    ],
  },
];

export const NAV_ITEMS = NAV.flatMap((g) => g.items);

/**
 * The Cockpit group (docs/plans/specs/cockpit-group.md), between Game and Dev. While Live telemetry
 * is off it is one entry, Live telemetry, whose page says how to turn it on. Live telemetry keeps the Experimental badge; Missions & stats is the same
 * screen as Live telemetry with the other tabs, Sharing and Display window are pages of their own.
 */
export const COCKPIT_GROUP: NavGroup = {
  label: 'Cockpit',
  items: [
    { id: 'telemetry', label: 'Live telemetry', description: "The game's own live data on this computer: vitals, ship, shields, game actions", key: '', badge: 'Experimental' },
    { id: 'tele-missions', label: 'Missions & stats', description: 'Contracts, this session, play time, mission and shard history, recordings', key: '' },
    { id: 'tele-sharing', label: 'Sharing', description: 'Send live telemetry to programs on this PC, your team or a device on your network', key: '' },
    { id: 'tele-display', label: 'Display window', description: 'The telemetry display window: open it, its monitor, frame and first page', key: '' },
    { id: 'tele-designer', label: 'Designer', description: 'Make your own panels, looks and screen designs for a second screen, a tablet or a touch strip', key: '' },
    { id: 'tele-view', label: 'Cockpit view', description: 'One of your screen designs, live, full window', key: '' },
  ],
};
/**
 * Devices (experimental): hardware lights that follow the game. Shown at the end of the Cockpit
 * group while its plugin (Virpil LEDs) is on, but not a Cockpit page: an old link opens it with
 * the plugin off too, and it says so.
 */
export const DEVICES_ITEM: NavItem = { id: 'devices', label: 'Devices', description: 'Your own hardware with lights: set up what each one shows', key: '', badge: 'Experimental' };
/** Live telemetry's own sidebar item. */
export const TELEMETRY_ITEM: NavItem = COCKPIT_GROUP.items[0]!;
export const COCKPIT_SCREENS: readonly CockpitScreenId[] = ['telemetry', 'tele-missions', 'tele-sharing', 'tele-display', 'tele-designer', 'tele-view'];
/** A page of the Cockpit group. While Live telemetry is off each says so, but the Designer. */
export const isCockpitScreen = (s: ScreenId): s is CockpitScreenId => (COCKPIT_SCREENS as readonly string[]).includes(s);
/** Live telemetry and Missions & stats: one screen (TelemetryScreen.svelte) on two pages. */
export const isTelemetryScreen = (s: ScreenId): s is 'telemetry' | 'tele-missions' => s === 'telemetry' || s === 'tele-missions';

export const DEV_GROUP: NavGroup = {
  label: 'Dev',
  items: [
    { id: 'explorer', label: 'Explorer', description: "The game's DataCore records: types, folders, search, references", key: '9' },
    { id: 'datasets', label: 'Datasets', description: 'Our game data and folders of JSON files as tables', key: '' },
    { id: 'diff', label: 'Diff', description: 'Compare two builds or two dataset folders', key: '' },
    { id: 'files', label: 'Files', description: "The game's Data.p4k: browse, preview textures and text, extract", key: '' },
  ],
};

export const DEV_SCREENS: readonly DevScreenId[] = ['explorer', 'datasets', 'diff', 'files'];
export const isDevScreen = (s: ScreenId): s is DevScreenId => (DEV_SCREENS as readonly string[]).includes(s);

/**
 * The sidebar groups: the Cockpit group after Game, whole while `telemetry` is on, its one entry
 * while it is off, not at all while that is not known yet (`null`), so no entry shows and goes
 * again; Devices in it while its plugin is on (`devices`). The Dev group after that when
 * Developer mode is on, and Settings then moves to Alt+0.
 */
export function navGroups(dev: boolean, telemetry: boolean | null = null, devices = false): NavGroup[] {
  const app = NAV[NAV.length - 1]!;
  const cockpit: NavGroup = { ...COCKPIT_GROUP, items: telemetry ? [...COCKPIT_GROUP.items, ...(devices ? [DEVICES_ITEM] : [])] : [TELEMETRY_ITEM] };
  const middle = [...(telemetry === null ? [] : [cockpit]), ...(dev ? [DEV_GROUP] : [])];
  const last = dev ? { ...app, items: app.items.map((i) => (i.id === 'settings' ? { ...i, key: '0' } : i)) } : app;
  return [...NAV.slice(0, -1), ...middle, last];
}

export const navItems = (dev: boolean, telemetry: boolean | null = null, devices = false): NavItem[] => navGroups(dev, telemetry, devices).flatMap((g) => g.items);

export const findNav = (id: ScreenId): NavItem => navItems(true, true, true).find((i) => i.id === id) ?? NAV_ITEMS[0]!;

export const isScreen = (s: string | null): s is ScreenId => navItems(true, true, true).some((n) => n.id === s);

/** Commodities and Mining are one screen (shared search and data) on two tabs. */
export type CommoditiesTab = 'commodities' | 'mining';
export const isCommoditiesScreen = (s: ScreenId): s is CommoditiesTab => s === 'commodities' || s === 'mining';
