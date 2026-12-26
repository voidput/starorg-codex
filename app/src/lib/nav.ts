/**
 * Sidebar layout (spec 9.3, addendum §6.6, §7.8): Home · Customize (Enhancements, Strings, Patches,
 * Blueprints, Ships) · Game (Shops, Commodities, Mining, Loot, Wikelo, Navigation while it is on) · Cockpit, a small tree
 * (Live telemetry › Missions & stats; Sharing › Programs on this PC, Team relay, Phone or tablet;
 * Stream overlay; Game overlay; Cockpits › Designer; Devices › Joysticks; Live telemetry alone while it is off,
 * docs/plans/specs/cockpit-group.md) · Dev (Explorer, Datasets, Diff, Files; only with Settings >
 * Advanced > Developer mode on) · App (Backups, Activity, Settings). With Developer mode on, Alt+9
 * opens the Explorer and Settings moves to Alt+0 (Q-D6: Datasets and Diff through Ctrl+K).
 */
import type { TreeItem } from './navTree.ts';

export type ScreenId = 'home' | 'enhancements' | 'strings' | 'patches' | 'blueprints' | 'ships' | 'shops' | 'commodities' | 'mining' | 'loot' | 'wikelo' | 'nav' | CockpitScreenId | DevicesScreenId | 'backups' | 'activity' | 'settings' | DevScreenId;
/** Device lights (docs/plans/specs/v2-devices-and-bindings.md, section 12): listed last in the Cockpit group. */
export type DevicesScreenId = 'devices' | 'joysticks';
/** The Cockpit group's pages (docs/plans/specs/cockpit-group.md). Live telemetry keeps the id `telemetry`. */
export type CockpitScreenId = 'telemetry' | 'tele-missions' | 'tele-sharing' | ShareScreenId | 'game-overlay' | 'tele-screens' | 'tele-designer' | 'tele-view';
/** Page ids of older versions, which still open the right place ([`landingOf`]). */
export type OldScreenId = 'tele-display';
/** The ways of sharing, each a page: under Sharing, and the stream overlay on its own. */
export type ShareScreenId = 'share-bridge' | 'share-relay' | 'share-lan' | 'share-overlay';
export type DevScreenId = 'explorer' | 'datasets' | 'diff' | 'files';

export interface NavItem {
  id: ScreenId;
  label: string;
  description: string;
  /** Keyboard shortcut digit (Alt+n); empty = palette only. */
  key: string;
  /** Shown next to the label (an experimental screen). */
  badge?: string;
  /** Pages under this one (one level). */
  children?: NavItem[];
  /** In a flat list: the page it sits under. */
  under?: string;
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
 * The Cockpit group (docs/plans/specs/cockpit-group.md), between Game and Dev, as a small tree: a
 * parent is a page of its own, with the pages under it in a branch. While Live telemetry is off it
 * is one entry, Live telemetry, whose page says how to turn it on (in the palette; the sidebar
 * lists nothing that is off, `sidebarGroups`). Live telemetry keeps the
 * Experimental badge; Missions & stats is the same screen with the other tabs.
 */
export const COCKPIT_GROUP: NavGroup = {
  label: 'Cockpit',
  items: [
    {
      id: 'telemetry',
      label: 'Live telemetry',
      description: "The game's own live data on this computer: vitals, ship, shields, game actions",
      key: '',
      badge: 'Experimental',
      children: [{ id: 'tele-missions', label: 'Missions & stats', description: 'Contracts, this session, play time, mission and shard history, recordings', key: '' }],
    },
    {
      id: 'tele-sharing',
      label: 'Sharing',
      description: 'Send live telemetry to programs on this PC, your team or your phone',
      key: '',
      children: [
        { id: 'share-bridge', label: 'Programs on this PC', description: 'The telemetry bridge: Stream Deck keys and dashboards read the live data', key: '' },
        { id: 'share-relay', label: 'Team relay', description: "Your team's relay: what you choose is sent to the room while sharing runs", key: '' },
        { id: 'share-lan', label: 'Phone or tablet', description: 'LAN view: the live data on a device on your own network', key: '' },
      ],
    },
    { id: 'share-overlay', label: 'Stream overlay', description: 'Ship, alerts and contract as an OBS Browser Source', key: '' },
    { id: 'game-overlay', label: 'Game overlay', description: 'One of your overlays over the running game: see-through, and every click goes on to the game', key: '', badge: 'Experimental' },
    {
      id: 'tele-screens',
      label: 'Cockpits',
      description: 'Yours, ready-made ones and those from packs: open one on a second screen or a phone, display sets and settings',
      key: '',
      children: [
        { id: 'tele-designer', label: 'Designer', description: 'Make your own panels, looks, screens and stream overlays, and choose alerts and their sounds', key: '' },
      ],
    },
  ],
};
/** One cockpit live in this window: opened from Cockpits or the Designer, not listed in the sidebar. */
const VIEW_ITEM: NavItem = { id: 'tele-view', label: 'Cockpit view', description: 'One cockpit, live, in this window', key: '', under: 'Cockpits' };
/**
 * Devices (experimental): hardware lights that follow the game. Shown at the end of the Cockpit
 * group while its plugin (Virpil LEDs) is on, but not a Cockpit page: an old link opens it with
 * the plugin off too, and it says so.
 */
export const DEVICES_ITEM: NavItem = { id: 'devices', label: 'Devices', description: 'Your own hardware with lights: set up what each one shows', key: '', badge: 'Experimental' };
/**
 * Joysticks (experimental): which stick is in which slot. Shown while its plugin (Joystick slots)
 * is on: under Devices when that shows, else on its own. It does not need Live telemetry.
 */
export const JOYSTICKS_ITEM: NavItem = { id: 'joysticks', label: 'Joysticks', description: 'Which stick is in which slot, against the order you saved as good', key: '', badge: 'Experimental' };
/** Navigation (experimental): last in the Game group while its plugin is on. */
export const NAVIGATION_ITEM: NavItem = { id: 'nav', label: 'Navigation', description: 'Where it is day or night on Nyx I and other bodies, and for how long', key: '', badge: 'Experimental' };
/** Live telemetry's own sidebar item. */
export const TELEMETRY_ITEM: NavItem = COCKPIT_GROUP.items[0]!;
export const COCKPIT_SCREENS: readonly CockpitScreenId[] = ['telemetry', 'tele-missions', 'tele-sharing', 'share-bridge', 'share-relay', 'share-lan', 'share-overlay', 'game-overlay', 'tele-screens', 'tele-designer', 'tele-view'];
/** The rows of the Sharing page: the pages under it. */
export const SHARE_SCREENS: readonly ShareScreenId[] = ['share-bridge', 'share-relay', 'share-lan'];
export const isShareScreen = (s: ScreenId): s is ShareScreenId => s === 'share-overlay' || (SHARE_SCREENS as readonly string[]).includes(s);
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

/** The parts of the Cockpit group that depend on a plugin or the build. */
export interface CockpitParts {
  /** The devices plugin is on: Devices shows. */
  devices: boolean;
  /** Joystick slots is on: Joysticks shows. */
  joysticks?: boolean;
  /** Navigation is on: it shows in the Game group. */
  nav?: boolean;
  /** Ways of sharing this build does not have (one that is only off is left out by `sidebarGroups` alone). */
  without: readonly ShareScreenId[];
}
const NO_DEVICES: CockpitParts = { devices: false, without: [] };

/**
 * The sidebar groups: the Cockpit group after Game, whole while `telemetry` is on, its one entry
 * (and Joysticks) while it is off, not at all while that is not known yet (`null`), so no entry shows and goes
 * again. The Dev group after that when Developer mode is on, and Settings then moves to Alt+0.
 */
export function navGroups(dev: boolean, telemetry: boolean | null = null, parts: CockpitParts = NO_DEVICES): NavGroup[] {
  const app = NAV[NAV.length - 1]!;
  const { children: _c, ...teleAlone } = TELEMETRY_ITEM;
  const here = (i: NavItem) => !(parts.without as readonly string[]).includes(i.id);
  const whole = COCKPIT_GROUP.items.filter(here).map((i) => (i.children ? { ...i, children: i.children.filter(here) } : i));
  const sticks = parts.joysticks ? [JOYSTICKS_ITEM] : [];
  const devices = telemetry && parts.devices ? [sticks.length ? { ...DEVICES_ITEM, children: sticks } : DEVICES_ITEM] : sticks;
  const cockpit: NavGroup = { ...COCKPIT_GROUP, items: [...(telemetry ? whole : [teleAlone]), ...devices] };
  const middle = [...(telemetry === null ? [] : [cockpit]), ...(dev ? [DEV_GROUP] : [])];
  const last = dev ? { ...app, items: app.items.map((i) => (i.id === 'settings' ? { ...i, key: '0' } : i)) } : app;
  const first = NAV.slice(0, -1).map((g) => (parts.nav && g.label === 'Game' ? { ...g, items: [...g.items, NAVIGATION_ITEM] } : g));
  return [...first, ...middle, last];
}

/**
 * What the sidebar lists of [navGroups]: nothing that is off (owner, 2026-12-25). `off` holds the
 * ways of sharing, and the game overlay, that are off or not read yet; Live telemetry off takes the whole group with it,
 * but Joysticks, which does not need it. The page on show stays listed while it is on show, so
 * turning a thing off never takes the entry from under the pointer. The palette (Ctrl+K), Sharing and Settings
 * still lead to everything.
 */
export function sidebarGroups(dev: boolean, telemetry: boolean | null, parts: CockpitParts = NO_DEVICES, off: readonly ScreenId[] = [], current: ScreenId | null = null): NavGroup[] {
  const shown = (i: NavItem) => i.id === current || !off.includes(i.id);
  const alone = (i: NavItem) => i.id !== TELEMETRY_ITEM.id || (current !== null && isCockpitScreen(current));
  return navGroups(dev, telemetry, parts)
    .map((g) => (g.label !== COCKPIT_GROUP.label ? g : { ...g, items: (telemetry ? g.items : g.items.filter(alone)).filter(shown).map((i) => (i.children ? { ...i, children: i.children.filter(shown) } : i)) }))
    .filter((g) => g.items.length > 0);
}

/** Every page in one list, a page under another after it and naming it (`under`). */
export const flatItems = (groups: readonly NavGroup[]): NavItem[] => groups.flatMap((g) => g.items.flatMap((i) => [i, ...(i.children ?? []).map((c) => ({ ...c, under: i.label }))]));

export const navItems = (dev: boolean, telemetry: boolean | null = null, parts: CockpitParts = NO_DEVICES): NavItem[] => flatItems(navGroups(dev, telemetry, parts));

const EVERY = [...navItems(true, true, { devices: true, joysticks: true, nav: true, without: [] }), VIEW_ITEM];
export const findNav = (id: ScreenId): NavItem => EVERY.find((i) => i.id === id) ?? NAV_ITEMS[0]!;

export const isScreen = (s: string | null): s is ScreenId => EVERY.some((n) => n.id === s);

/**
 * Where a page id leads, an older version's included; null for no page. Cockpits took the place of
 * "Display window", whose settings are in its closed part: `settings` opens that.
 */
export const landingOf = (id: string | null): { screen: ScreenId; settings: boolean } | null => (id === 'tele-display' ? { screen: 'tele-screens', settings: true } : isScreen(id) ? { screen: id, settings: false } : null);

/** The page `id` sits under; null at the top. */
export const parentOf = (id: ScreenId): ScreenId | null => (id === 'joysticks' ? 'devices' : id === 'tele-view' ? 'tele-screens' : null) ?? COCKPIT_GROUP.items.find((i) => i.children?.some((c) => c.id === id))?.id ?? null;

/** A page's name where its place is not visible (the command palette): "Sharing: Team relay". */
export const fullLabel = (i: NavItem): string => (i.under ? `${i.under}: ${i.label}` : i.label);

/** localStorage: the open branches of the sidebar (a JSON array of page ids). */
export const NAV_OPEN_KEY = 'starorg:nav-open';

/** The saved open branches; junk, and pages that hold no others, are left out. */
export function parseOpenBranches(raw: string | null | undefined): ScreenId[] {
  try {
    const v: unknown = JSON.parse(raw ?? '[]');
    const parents: ScreenId[] = [...COCKPIT_GROUP.items.filter((i) => i.children).map((i) => i.id), 'devices'];
    return Array.isArray(v) ? parents.filter((p) => v.includes(p)) : [];
  } catch {
    return [];
  }
}

/** The items the sidebar shows, top to bottom, for its keys (lib/navTree.ts); `rail`: parents only. */
export function shownItems(groups: readonly NavGroup[], open: readonly ScreenId[], rail = false): TreeItem[] {
  return groups.flatMap((g) =>
    g.items.flatMap((i) => {
      const kids = !rail && !!i.children?.length;
      return [{ key: i.id, parent: null, kids }, ...(kids && open.includes(i.id) ? i.children!.map((c) => ({ key: c.id, parent: i.id, kids: false })) : [])];
    }),
  );
}

/** Commodities and Mining are one screen (shared search and data) on two tabs. */
export type CommoditiesTab = 'commodities' | 'mining';
export const isCommoditiesScreen = (s: ScreenId): s is CommoditiesTab => s === 'commodities' || s === 'mining';
