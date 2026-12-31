/**
 * Sidebar layout, by what the player is there to do (owner, 2026-12-26;
 * docs/plans/specs/cockpit-group.md, "Sidebar groups by task"): Home · Game text (Enhancements,
 * Strings, Patches, Backups) · My stuff (Ships, Blueprints, Trade log while it is on) · Game data
 * (Shops, Commodities, Mining, Loot, Wikelo, Timers, Navigation while it is on) · Live (Live telemetry, Missions & stats, Sharing ›
 * Programs on this PC, Team relay, Phone or tablet) · Overlays & screens (Designer, Game overlay,
 * Stream overlay, Cockpits) · Devices (Lights, Joysticks, each while its plugin is on) · Dev
 * (Explorer, Datasets, Diff, Files; only in Developer mode) · App (Activity, Settings). With
 * Developer mode on, Alt+9 opens the Explorer and Settings moves to Alt+0 (Q-D6: Datasets and Diff
 * through Ctrl+K).
 */
import type { TreeItem } from './navTree.ts';

export type ScreenId = 'home' | 'enhancements' | 'strings' | 'patches' | 'blueprints' | 'ships' | 'shops' | 'commodities' | 'mining' | 'loot' | 'wikelo' | 'timers' | 'nav' | 'trades' | CockpitScreenId | DevicesScreenId | 'backups' | 'activity' | 'settings' | DevScreenId;
/** Device lights (docs/plans/specs/v2-devices-and-bindings.md, section 12): listed in the Devices group. */
export type DevicesScreenId = 'devices' | 'joysticks';
/** The pages that show or send live data: the groups Live and Overlays & screens. Live telemetry keeps the id `telemetry`. */
export type CockpitScreenId = 'telemetry' | 'tele-missions' | 'tele-sharing' | ShareScreenId | 'game-overlay' | 'tele-screens' | 'tele-designer' | 'tele-view';
/** Page ids of older versions, which still open the right place ([`landingOf`]). */
export type OldScreenId = 'tele-display';
/** The ways of sharing, each a page: under Sharing, and the stream overlay on its own. */
export type ShareScreenId = 'share-bridge' | 'share-relay' | 'share-lan' | 'share-overlay';
export type DevScreenId = 'explorer' | 'datasets' | 'diff' | 'files';

export interface NavItem {
  id: ScreenId;
  label: string;
  /** The page's own title, where its line in the sidebar is another word. */
  title?: string;
  description: string;
  /** Keyboard shortcut digit (Alt+n); empty = palette only. */
  key: string;
  /** Shown next to the label (an experimental screen). */
  badge?: string;
  /** Pages under this one (one level). */
  children?: NavItem[];
  /** In a flat list: the page it sits under. */
  under?: string;
  /** In the sidebar: listed though it is off, which it says ([`sidebarGroups`]). */
  off?: boolean;
}

/** The groups with a heading, top to bottom. The ids are what a folded one is remembered by. */
export const GROUP_IDS = ['text', 'mine', 'data', 'live', 'screens', 'devices', 'dev', 'app'] as const;
export type GroupId = (typeof GROUP_IDS)[number];

export interface NavGroup {
  /** Null: Home, which has no heading. */
  id: GroupId | null;
  label: string | null;
  items: NavItem[];
}

/** The groups that are always there, before the ones that come and go. */
const FIRST: NavGroup[] = [
  { id: null, label: null, items: [{ id: 'home', label: 'Home', description: 'Your game channels and their state', key: '1' }] },
  {
    id: 'text',
    label: 'Game text',
    items: [
      { id: 'enhancements', label: 'Enhancements', description: 'Stats and tags added to item names and descriptions', key: '2' },
      { id: 'strings', label: 'Strings', description: 'Every text in the game, what it says now and what it said before', key: '3' },
      { id: 'patches', label: 'Patches', description: 'Fixes for known text bugs', key: '4' },
      { id: 'backups', label: 'Backups', description: 'Earlier game text and game settings of this channel, to go back to', key: '7' },
    ],
  },
  {
    id: 'mine',
    label: 'My stuff',
    items: [
      { id: 'ships', label: 'Ships', description: 'Your fleet: order and rename ships in game lists', key: '6' },
      { id: 'blueprints', label: 'Blueprints', description: 'Every blueprint, who owns it per character and channel, imports and StarOrg sync', key: '5' },
    ],
  },
  {
    id: 'data',
    label: 'Game data',
    items: [
      { id: 'shops', label: 'Shops', description: 'What each shop sells, by category, from UEX market data', key: '' },
      { id: 'commodities', label: 'Commodities', description: 'Every tradable resource: refined form, quality, where it is mined, kiosk prices', key: '' },
      { id: 'mining', label: 'Mining', description: 'Where each resource spawns, its quality there and how hard it is to mine', key: '' },
      { id: 'loot', label: 'Loot', description: 'What drops in each loot area or on each NPC, and where each item drops, with rough odds', key: '' },
      { id: 'wikelo', label: 'Wikelo', description: "Wikelo's trades: what each gives and everything to bring, down to raw materials", key: '' },
      { id: 'timers', label: 'Timers', description: 'Executive hangar doors, keycard printers, the mine hole and the vault door, counted down on this PC', key: '' },
    ],
  },
];

const APP_GROUP: NavGroup = {
  id: 'app',
  label: 'App',
  items: [
    { id: 'activity', label: 'Activity', description: 'What the app did: applies, game launches and warnings', key: '8' },
    { id: 'settings', label: 'Settings', description: 'Your game, how the app looks, what goes online, storage and advanced options', key: '9' },
  ],
};

/** Live telemetry's own sidebar item. */
export const TELEMETRY_ITEM: NavItem = {
  id: 'telemetry',
  label: 'Live telemetry',
  description: "The game's own live data on this computer: vitals, ship, shields, game actions",
  key: '',
  badge: 'Experimental',
};

/**
 * Live: the game's own live data and where it is sent. While Live telemetry is off it is one entry
 * in the palette, Live telemetry, whose page says how to turn it on; the sidebar leaves the group
 * out (`sidebarGroups`). Missions & stats is the same screen as Live telemetry with the other tabs.
 */
export const LIVE_GROUP: NavGroup = {
  id: 'live',
  label: 'Live',
  items: [
    TELEMETRY_ITEM,
    { id: 'tele-missions', label: 'Missions & stats', description: 'Contracts, this session, play time, mission and shard history, recordings', key: '' },
    {
      id: 'tele-sharing',
      label: 'Sharing',
      description: 'Send live telemetry to programs on this PC, your phone or tablet, or a stream',
      key: '',
      children: [
        { id: 'share-bridge', label: 'Programs on this PC', description: 'The telemetry bridge: Stream Deck keys and dashboards read the live data', key: '' },
        { id: 'share-relay', label: 'Team relay', description: "Your team's relay: what you choose is sent to the room while sharing runs", key: '' },
        { id: 'share-lan', label: 'Phone or tablet', description: 'LAN view: the live data on a device on your own network', key: '' },
      ],
    },
  ],
};

/** Overlays & screens: what is drawn from the live data, the Designer that makes it first. Shown while Live telemetry is on. */
export const SCREENS_GROUP: NavGroup = {
  id: 'screens',
  label: 'Overlays & screens',
  items: [
    { id: 'tele-designer', label: 'Designer', description: 'Make your own panels, looks, screens and stream overlays, and choose alerts and their sounds', key: '' },
    { id: 'game-overlay', label: 'Game overlay', description: 'One of your overlays over the running game: see-through, and every click goes on to the game', key: '', badge: 'Experimental' },
    { id: 'share-overlay', label: 'Stream overlay', description: 'Ship, alerts and contract as an OBS Browser Source', key: '' },
    { id: 'tele-screens', label: 'Cockpits', description: 'Yours, ready-made ones and those from packs: open one on a second screen or a phone, display sets and settings', key: '' },
  ],
};
/** Listed while they are off too, and saying so (owner, 2026-12-26): the one exception in [`sidebarGroups`]. */
export const LISTED_WHILE_OFF: readonly ScreenId[] = ['game-overlay', 'share-overlay'];

/** One cockpit live in this window: opened from Cockpits or the Designer, not listed in the sidebar. */
const VIEW_ITEM: NavItem = { id: 'tele-view', label: 'Cockpit view', description: 'One cockpit, live, in this window', key: '', under: 'Cockpits' };
/**
 * Lights (experimental): hardware lights that follow the game, on the page titled Devices. In the
 * Devices group while its plugin (Virpil LEDs) and Live telemetry are on. An old link opens it with
 * the plugin off too, and it says so.
 */
export const DEVICES_ITEM: NavItem = { id: 'devices', label: 'Lights', title: 'Devices', description: 'Your own hardware with lights: set up what each one shows', key: '', badge: 'Experimental' };
/**
 * Joysticks (experimental): which stick is in which slot. In the Devices group while its plugin
 * (Joystick slots) is on. It does not need Live telemetry.
 */
export const JOYSTICKS_ITEM: NavItem = { id: 'joysticks', label: 'Joysticks', description: 'Which stick is in which slot, against the order you saved as good', key: '', badge: 'Experimental' };
/** Navigation (experimental): last in the Game data group while its plugin is on. */
export const NAVIGATION_ITEM: NavItem = { id: 'nav', label: 'Navigation', description: 'The way to a place on a planet, and where it is day or night', key: '', badge: 'Experimental' };
/** Trade log (experimental): last in the My stuff group while its plugin is on. */
export const TRADES_ITEM: NavItem = { id: 'trades', label: 'Trade log', description: 'What you bought and sold at commodity terminals, from your game log', key: '', badge: 'Experimental' };
export const COCKPIT_SCREENS: readonly CockpitScreenId[] = ['telemetry', 'tele-missions', 'tele-sharing', 'share-bridge', 'share-relay', 'share-lan', 'share-overlay', 'game-overlay', 'tele-screens', 'tele-designer', 'tele-view'];
/** The rows of the Sharing page: the pages under it. */
export const SHARE_SCREENS: readonly ShareScreenId[] = ['share-bridge', 'share-relay', 'share-lan'];
export const isShareScreen = (s: ScreenId): s is ShareScreenId => s === 'share-overlay' || (SHARE_SCREENS as readonly string[]).includes(s);
/** A page of the live data (Live, Overlays & screens). While Live telemetry is off each says so, but the Designer. */
export const isCockpitScreen = (s: ScreenId): s is CockpitScreenId => (COCKPIT_SCREENS as readonly string[]).includes(s);
/** Live telemetry and Missions & stats: one screen (TelemetryScreen.svelte) on two pages. */
export const isTelemetryScreen = (s: ScreenId): s is 'telemetry' | 'tele-missions' => s === 'telemetry' || s === 'tele-missions';

export const DEV_GROUP: NavGroup = {
  id: 'dev',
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

/** What the sidebar has that depends on a plugin or the build. */
export interface NavParts {
  /** The devices plugin is on: Lights shows. */
  devices: boolean;
  /** Joystick slots is on: Joysticks shows. */
  joysticks?: boolean;
  /** Navigation is on: it shows in the Game data group. */
  nav?: boolean;
  /** Trade log is on: it shows in the My stuff group. */
  trades?: boolean;
  /** Ways of sharing this build does not have (one that is only off is left out by `sidebarGroups` alone). */
  without: readonly ShareScreenId[];
}
const NO_DEVICES: NavParts = { devices: false, without: [] };

/**
 * Every group there is: Live and Overlays & screens whole while `telemetry` is on; Live's one entry
 * (and Joysticks) while it is off; neither, nor Devices, while that is not known yet (`null`), so no
 * entry shows and goes again. Dev when Developer mode is on, and Settings then moves to Alt+0.
 */
export function navGroups(dev: boolean, telemetry: boolean | null = null, parts: NavParts = NO_DEVICES): NavGroup[] {
  const here = (i: NavItem) => !(parts.without as readonly string[]).includes(i.id);
  const whole = (g: NavGroup): NavGroup => ({ ...g, items: g.items.filter(here).map((i) => (i.children ? { ...i, children: i.children.filter(here) } : i)) });
  const live = telemetry === null ? [] : telemetry ? [whole(LIVE_GROUP), whole(SCREENS_GROUP)] : [{ ...LIVE_GROUP, items: [TELEMETRY_ITEM] }];
  const hardware = telemetry === null ? [] : [...(telemetry && parts.devices ? [DEVICES_ITEM] : []), ...(parts.joysticks ? [JOYSTICKS_ITEM] : [])];
  const devices: NavGroup[] = hardware.length ? [{ id: 'devices', label: 'Devices', items: hardware }] : [];
  const last = dev ? { ...APP_GROUP, items: APP_GROUP.items.map((i) => (i.id === 'settings' ? { ...i, key: '0' } : i)) } : APP_GROUP;
  const added: Partial<Record<GroupId, NavItem>> = { ...(parts.nav && { data: NAVIGATION_ITEM }), ...(parts.trades && { mine: TRADES_ITEM }) };
  const first = FIRST.map((g) => (g.id && added[g.id] ? { ...g, items: [...g.items, added[g.id]!] } : g));
  return [...first, ...live, ...devices, ...(dev ? [DEV_GROUP] : []), last];
}

/** Live telemetry off: the page on show, if it is one of Live or Overlays & screens, listed in its group beside Live's one entry. */
function withPageOnShow(groups: NavGroup[], telemetry: boolean | null, parts: NavParts, current: ScreenId | null): NavGroup[] {
  if (telemetry !== false || current === null || (parts.without as readonly string[]).includes(current)) return groups;
  const top = parentOf(current) ?? current;
  const page = [LIVE_GROUP, SCREENS_GROUP].flatMap((g) => g.items).find((i) => i.id === top);
  if (!page || top === TELEMETRY_ITEM.id) return groups;
  const item = page.children ? { ...page, children: page.children.filter((c) => c.id === current) } : page;
  return groups.flatMap((g) => (g.id !== 'live' ? [g] : LIVE_GROUP.items.includes(page) ? [{ ...g, items: [...g.items, item] }] : [g, { ...SCREENS_GROUP, items: [item] }]));
}

/** The pages whose thing is off, and those of which that is not read yet. */
export interface NavOff {
  off: readonly ScreenId[];
  unread: readonly ScreenId[];
}

/**
 * What the sidebar lists of [navGroups]: nothing that is off (owner, 2026-12-25), but for the two
 * overlays, which stay and say "off" (owner, 2026-12-26). What is not read yet is not listed, so
 * nothing says "off" and takes it back. Live telemetry off takes Live and Overlays & screens with
 * it. The page on show stays listed while it is on show, so turning a thing off never takes the
 * entry from under the pointer; with Live telemetry off a page of its two groups stays in its own
 * group, so the top bar and the sidebar say where it is. The palette (Ctrl+K), Sharing and Settings still lead to everything.
 */
export function sidebarGroups(dev: boolean, telemetry: boolean | null, parts: NavParts = NO_DEVICES, { off, unread }: NavOff = { off: [], unread: [] }, current: ScreenId | null = null): NavGroup[] {
  const shown = (i: NavItem) => i.id === current || (!unread.includes(i.id) && (!off.includes(i.id) || LISTED_WHILE_OFF.includes(i.id)));
  const alone = (i: NavItem) => telemetry || i.id !== TELEMETRY_ITEM.id || (current !== null && isCockpitScreen(current));
  const said = (i: NavItem) => (LISTED_WHILE_OFF.includes(i.id) && off.includes(i.id) ? { ...i, off: true } : i);
  return withPageOnShow(navGroups(dev, telemetry, parts), telemetry, parts, current)
    .map((g) => ({ ...g, items: g.items.filter((i) => alone(i) && shown(i)).map((i) => said(i.children ? { ...i, children: i.children.filter(shown) } : i)) }))
    .filter((g) => g.items.length > 0);
}

/** Every page in one list, a page under another after it and naming it (`under`). */
export const flatItems = (groups: readonly NavGroup[]): NavItem[] => groups.flatMap((g) => g.items.flatMap((i) => [i, ...(i.children ?? []).map((c) => ({ ...c, under: i.label }))]));

export const navItems = (dev: boolean, telemetry: boolean | null = null, parts: NavParts = NO_DEVICES): NavItem[] => flatItems(navGroups(dev, telemetry, parts));

const EVERY_GROUP = navGroups(true, true, { devices: true, joysticks: true, nav: true, trades: true, without: [] });
const EVERY = [...flatItems(EVERY_GROUP), VIEW_ITEM];
export const findNav = (id: ScreenId): NavItem => EVERY.find((i) => i.id === id) ?? EVERY[0]!;

export const isScreen = (s: string | null): s is ScreenId => EVERY.some((n) => n.id === s);

/**
 * Where a page id leads, an older version's included; null for no page. Cockpits took the place of
 * "Display window", whose settings are in its closed part: `settings` opens that.
 */
export const landingOf = (id: string | null): { screen: ScreenId; settings: boolean } | null => (id === 'tele-display' ? { screen: 'tele-screens', settings: true } : isScreen(id) ? { screen: id, settings: false } : null);

/** The page `id` sits under; null at the top of its group. */
export const parentOf = (id: ScreenId): ScreenId | null => (id === 'tele-view' ? 'tele-screens' : (EVERY_GROUP.flatMap((g) => g.items).find((i) => i.children?.some((c) => c.id === id))?.id ?? null));

/** The group a page is in; null for Home. */
export const groupOf = (id: ScreenId): GroupId | null => {
  const top = parentOf(id) ?? id;
  return EVERY_GROUP.find((g) => g.items.some((i) => i.id === top))?.id ?? null;
};

/** The page's title in its header. */
export const titleOf = (i: NavItem): string => i.title ?? i.label;

/** A page's name where its place is not visible (the command palette): "Sharing: Team relay", "Devices: Lights". */
export const fullLabel = (i: NavItem): string => {
  const place = i.under ?? i.title;
  return place ? `${place}: ${i.label}` : i.label;
};

/** localStorage: the open branches of the sidebar (a JSON array of page ids). */
export const NAV_OPEN_KEY = 'starorg:nav-open';
/** localStorage: the folded groups of the sidebar (a JSON array of group ids); every other one is open. */
export const NAV_FOLDED_KEY = 'starorg:nav-folded';

/** Of `known`, the ids in a saved JSON array; junk and other ids are left out. */
function savedIds<T extends string>(raw: string | null | undefined, known: readonly T[]): T[] {
  try {
    const v: unknown = JSON.parse(raw ?? '[]');
    return Array.isArray(v) ? known.filter((p) => v.includes(p)) : [];
  } catch {
    return [];
  }
}

/** The pages that hold others. All but Sharing did so up to 2.1: kept as saved, for that version. */
const BRANCHES: readonly ScreenId[] = ['telemetry', 'tele-sharing', 'tele-screens', 'devices'];
export const parseOpenBranches = (raw: string | null | undefined): ScreenId[] => savedIds(raw, BRANCHES);
export const parseFoldedGroups = (raw: string | null | undefined): GroupId[] => savedIds(raw, GROUP_IDS);

/** A group's heading among the items of [`shownItems`]. */
export const groupKey = (id: GroupId): string => `group:${id}`;
export const groupOfKey = (key: string): GroupId | null => GROUP_IDS.find((g) => groupKey(g) === key) ?? null;

/**
 * The headings and items the sidebar shows, top to bottom, for its keys (lib/navTree.ts): a heading
 * holds its pages as a branch does. `rail`: every top page, no heading and nothing folded.
 * `headings: false` (the scoped sidebar, whose group's name is the bar above it): no heading key,
 * so the keys never move the focus to a heading that is not drawn.
 */
export function shownItems(groups: readonly NavGroup[], open: readonly ScreenId[], rail = false, folded: readonly GroupId[] = [], headings = true): TreeItem[] {
  return groups.flatMap((g) => {
    const head = rail || !headings || g.id === null ? null : groupKey(g.id);
    const items = g.items.flatMap((i) => {
      const kids = !rail && !!i.children?.length;
      return [{ key: i.id, parent: head, kids }, ...(kids && open.includes(i.id) ? i.children!.map((c) => ({ key: c.id, parent: i.id, kids: false })) : [])];
    });
    if (head === null) return items;
    return [{ key: head, parent: null, kids: true }, ...(folded.includes(g.id!) ? [] : items)];
  });
}

/** Commodities and Mining are one screen (shared search and data) on two tabs. */
export type CommoditiesTab = 'commodities' | 'mining';
export const isCommoditiesScreen = (s: ScreenId): s is CommoditiesTab => s === 'commodities' || s === 'mining';
