/**
 * Settings page model (components/screens/SettingsScreen.svelte): the categories as a
 * two-level tree (each category opens one page; its children are the sections on that page,
 * jump points in the rail), the searchable index of every setting and action ("Find a setting"),
 * which category holds a section id that other screens jump to (`app.settingsSection`), the live
 * summary line under each category, the "connections on" count and the "N developer settings
 * hidden" note. Spec: docs/plans/specs/settings-tree.md.
 * Pure: no Svelte, no contract client, so node tests import it directly.
 */

import { BRIDGE_PLUGIN, DEVTOOLS_PLUGIN, DUMPERS_PLUGIN, MCP_PLUGIN, MODEL_EXPORTS, RELAY_PLUGIN, SETTINGS_BACKUP_PLUGIN, SOUND_EXPORTS, TELEMETRY_PLUGIN, pluginAnchor, pluginOfAnchor, type PluginNode } from './plugins.ts';
import type { TreeItem } from './navTree.ts';

export type SettingsCat = 'game' | 'telemetry' | 'look' | 'online' | 'addons' | 'storage' | 'advanced';

/** One section of a category: a child in the rail. `anchor` is the DOM id on the page. */
export interface SettingsChild {
  id: string;
  /** Also the `sec` of the index entries in it ("Category › Section" in search results). */
  label: string;
  anchor: string;
  /** Scrolled to when `anchor` is not shown (a part that shows only while something is on). */
  fallback?: string;
  /** Only in a build with LAN view (`LanStatus.available`; every shipped build). */
  lan?: boolean;
}

export interface SettingsCategory {
  id: SettingsCat;
  name: string;
  desc: string;
  /** A badge beside the name (Live telemetry: Experimental). */
  badge?: string;
  children: readonly SettingsChild[];
}

export const SETTINGS_CATEGORIES: readonly SettingsCategory[] = [
  {
    id: 'game',
    name: 'Game',
    desc: 'Where StarOrg Codex writes, your channels, launch hooks and game data.',
    children: [
      { id: 'install', label: 'Install', anchor: 'game' },
      { id: 'hooks', label: 'Launch hooks', anchor: 'hooks' },
      { id: 'game-data', label: 'Game data', anchor: 'game-data' },
    ],
  },
  {
    id: 'telemetry',
    name: 'LAN view',
    desc: 'Show the live data on your phone or tablet. It follows Live telemetry, a plugin with its own page under Add-ons.',
    children: [
      { id: 'lan', label: 'LAN view', anchor: 'lan-view', lan: true },
    ],
  },
  {
    id: 'look',
    name: 'Look and window',
    desc: 'Theme, colours, size, and how the window behaves.',
    children: [
      { id: 'appearance', label: 'Appearance', anchor: 'appearance' },
      { id: 'window', label: 'Window', anchor: 'window' },
    ],
  },
  {
    id: 'online',
    name: 'Online and privacy',
    desc: 'Everything that can reach the internet, and StarOrg Tools.',
    children: [
      { id: 'downloads', label: 'Downloads', anchor: 'network' },
      { id: 'starorg', label: 'StarOrg Tools', anchor: 'starorg' },
    ],
  },
  {
    id: 'addons',
    name: 'Add-ons',
    desc: 'Plugins that run inside the app, and packs of sounds, looks and panels you add. A pack is data only: nothing in it runs.',
    children: [
      { id: 'plugins', label: 'Plugins', anchor: 'plugins' },
      { id: 'packs', label: 'Packs', anchor: 'packs' },
      { id: 'pack-export', label: 'Export a pack', anchor: 'pack-export' },
    ],
  },
  {
    id: 'storage',
    name: 'Storage and help',
    desc: 'What the app keeps on this PC, and tools for when something goes wrong.',
    children: [
      { id: 'storage', label: 'Storage', anchor: 'storage' },
      { id: 'diagnostics', label: 'Diagnostics', anchor: 'diagnostics' },
    ],
  },
  {
    id: 'advanced',
    name: 'Advanced',
    desc: 'The command line, and where Developer mode went: the Developer tools plugin, under Add-ons.',
    children: [
      { id: 'devtools', label: 'Developer tools', anchor: 'advanced' },
      { id: 'cli', label: 'Command line', anchor: 'cli' },
    ],
  },
];

/** The children shown in the rail (LAN view's only in a build with LAN view). */
export function visibleChildren(cat: SettingsCat, lan = false): readonly SettingsChild[] {
  const c = SETTINGS_CATEGORIES.find((x) => x.id === cat);
  return (c?.children ?? []).filter((ch) => lan || !ch.lan);
}

/** The children worth a branch in the rail: none for a category that is one section. */
export function railChildren(cat: SettingsCat, lan = false): readonly SettingsChild[] {
  return (SETTINGS_CATEGORIES.find((x) => x.id === cat)?.children.length ?? 0) > 1 ? visibleChildren(cat, lan) : [];
}

export function isSettingsCat(v: unknown): v is SettingsCat {
  return typeof v === 'string' && SETTINGS_CATEGORIES.some((c) => c.id === v);
}

/** One searchable setting or action. `anchor` is the DOM id to scroll to; `fallback` when the anchor is not shown (a nested row whose parent is off). */
export interface SettingEntry {
  id: string;
  cat: SettingsCat;
  /** The card it sits in, shown as "Category › Section" in search results. */
  sec: string;
  /** On a plugin's own page (Add-ons › Plugins › the plugin), not on the category's. */
  plugin?: string;
  label: string;
  /** The one sentence shown under it. */
  one: string;
  /** Extra search words (what the Details say), never shown. */
  words?: string;
  /** Shown only while the Developer tools plugin is on (`settings.advanced.developer_mode`). */
  dev?: boolean;
  /** Shown only in a build with the relay (`RelayStatus.available`; no shipped build since 2.3). */
  relay?: boolean;
  /** Shown only in a build with LAN view (`LanStatus.available`; every shipped build). */
  lan?: boolean;
  /** Shown only in a build that takes plugins from a file; every one but the Microsoft Store's. */
  own?: boolean;
  anchor: string;
  fallback?: string;
  /** Not in Settings but on this page of the app: picking it goes there. */
  page?: 'share-overlay' | 'game-overlay';
}

export const SETTINGS_INDEX: readonly SettingEntry[] = [
  // Game
  { id: 'install', cat: 'game', sec: 'Install', label: 'Game folder and channels', one: 'Where the game is installed and which channels are set up.', words: 'path install folder lug helper wine prefix channel live ptu hotfix status', anchor: 'game' },
  { id: 'default-channel', cat: 'game', sec: 'Install', label: 'Default channel', one: 'The channel the app opens with.', anchor: 'set-default-channel', fallback: 'game' },
  { id: 'auto-apply', cat: 'game', sec: 'Install', label: 'Always apply automatically when needed', one: 'Re-applies a channel by itself when its game closes, at app start and after a game update.', words: 'auto apply automatic reapply re-apply game closes close exit update patch queue when game closes', anchor: 'set-auto-apply', fallback: 'game' },
  { id: 'older-channels', cat: 'game', sec: 'Install', label: 'Show older channels', one: 'Also lists channels older than LIVE, and a HOTFIX that is the same as LIVE.', words: 'channel switcher hotfix same duplicate tech preview eptu hidden older', anchor: 'set-older-channels', fallback: 'game' },
  { id: 'setup-again', cat: 'game', sec: 'Install', label: 'Open setup', one: 'Goes over what you use: game text, cockpits, screens, overlays and starting with the PC.', words: 'wizard run setup again add channel guide mfd', anchor: 'set-setup-again', fallback: 'game' },
  { id: 'rescan', cat: 'game', sec: 'Install', label: 'Re-scan for installs', one: 'Looks for game installs again.', words: 'rescan find install', anchor: 'set-rescan', fallback: 'game' },
  { id: 'hooks', cat: 'game', sec: 'Launch hooks', label: 'Launch hooks', one: 'Re-apply before launch and import blueprints after you quit (LUG Helper on Linux).', words: 'prelaunch postexit sc-prelaunch.sh sc-postexit.sh install update remove script', anchor: 'hooks' },
  { id: 'data-prebuilt', cat: 'game', sec: 'Game data', label: 'Download prebuilt game data', one: 'Faster than reading Data.p4k when your exact build is published.', words: 'dumps github checksum datasets p4k network internet online privacy', anchor: 'data-prebuilt' },
  // Live telemetry
  { id: 'telemetry', cat: 'addons', sec: 'Live telemetry', plugin: TELEMETRY_PLUGIN, label: 'Live telemetry', one: 'Health, ship, fuel and shields while you play, read from the game on this PC.', words: 'metrics actions user.cfg port experimental off on', anchor: 'telemetry-on', fallback: 'telemetry' },
  { id: 'tele-channel', cat: 'addons', sec: 'Live telemetry', plugin: TELEMETRY_PLUGIN, label: 'Channel and port', one: 'Which channel gets the USER.cfg lines, and the port the game is read on.', words: 'user.cfg port 2942 channel live ptu', anchor: 'tele-port', fallback: 'telemetry' },
  { id: 'tele-fix-port', cat: 'addons', sec: 'Live telemetry', plugin: TELEMETRY_PLUGIN, label: 'Fix the port (game setup steps)', one: 'Launcher steps for when other programs hold the ports the game uses.', words: 'launcher environment variable steps copy 2942 2950', anchor: 'tele-fix-port', fallback: 'telemetry' },
  { id: 'tele-remember', cat: 'addons', sec: 'Live telemetry', plugin: TELEMETRY_PLUGIN, label: 'Remember passphrase on this PC', one: 'Keeps a passphrase you type on the Live telemetry page for the next time.', words: 'passphrase password keyring credential secret forget', anchor: 'tele-remember', fallback: 'telemetry' },
  { id: 'tele-record', cat: 'addons', sec: 'Live telemetry', plugin: TELEMETRY_PLUGIN, label: 'Record sessions', one: 'Saves each live stream so you can replay it.', words: 'recording replay', anchor: 'tele-record', fallback: 'telemetry' },
  { id: 'tele-gamelog', cat: 'addons', sec: 'Live telemetry', plugin: TELEMETRY_PLUGIN, label: 'Read Game.log events', one: 'Adds where you are, your shard, quantum travel and deaths to Live telemetry.', words: 'people shard history missions log', anchor: 'tele-gamelog', fallback: 'telemetry' },
  { id: 'tele-people', cat: 'addons', sec: 'Live telemetry', plugin: TELEMETRY_PLUGIN, label: 'People', one: 'Also lists the player names Game.log mentions, in memory only.', words: 'players crew party names handles', anchor: 'tele-people', fallback: 'tele-more' },
  { id: 'tele-sessions', cat: 'addons', sec: 'Live telemetry', plugin: TELEMETRY_PLUGIN, label: 'Shard history', one: 'Keeps a list of the shards you join, on this PC.', words: 'sessions server region', anchor: 'tele-sessions', fallback: 'tele-more' },
  { id: 'tele-missions', cat: 'addons', sec: 'Live telemetry', plugin: TELEMETRY_PLUGIN, label: 'Missions', one: 'Follows the contracts you accept, finish or lose, for the Missions panels.', words: 'contracts earnings cooldowns stats', anchor: 'tele-missions', fallback: 'tele-more' },
  { id: 'tele-display-mode', cat: 'addons', sec: 'Live telemetry', plugin: TELEMETRY_PLUGIN, label: 'Cockpit display', one: 'Windowed, Borderless or Fullscreen; its monitor, sets and page on Cockpits > Display settings.', words: 'display window windowed borderless fullscreen full screen touch panel second screen monitor title bar frame cockpit', anchor: 'tele-display-mode', fallback: 'telemetry' },
  { id: 'tele-follow', cat: 'addons', sec: 'Live telemetry', plugin: TELEMETRY_PLUGIN, label: "Follow what I'm doing", one: 'The Live telemetry page goes back to Now when what you do in game changes, after 10 s left alone.', words: 'follow auto switch page context cockpit now foot ship quantum mining salvage display', anchor: 'tele-follow', fallback: 'telemetry' },
  { id: 'relay', cat: 'addons', sec: 'Telemetry relay', plugin: RELAY_PLUGIN, label: "Share with your team's relay", one: 'Its address, sign-in, what is sent, and seeing your team.', words: 'relay team share see my team teammates party fleet', relay: true, anchor: 'tele-relay' },
  { id: 'notifications', cat: 'addons', sec: 'Live telemetry', plugin: TELEMETRY_PLUGIN, label: 'Live telemetry notifications', one: 'Low fuel, shields, hull and other alerts while Live telemetry is open.', words: 'alerts sound spoken callouts rules in app', anchor: 'telemetry-notifications', fallback: 'telemetry-alerts' },
  { id: 'tele-sounds', cat: 'addons', sec: 'Live telemetry', plugin: TELEMETRY_PLUGIN, label: 'Alert sounds', one: 'What each alert plays: a tone, a spoken callout or your own file.', words: 'sound tone speech callout file display window', anchor: 'tele-sounds-h', fallback: 'telemetry-alerts' },
  { id: 'tele-mute', cat: 'addons', sec: 'Live telemetry', plugin: TELEMETRY_PLUGIN, label: 'Mute alert sounds', one: 'No sound at all; toasts and the Alerts panel still show.', words: 'mute silent quiet sound', anchor: 'tele-sound-mute', fallback: 'telemetry-alerts' },
  { id: 'tele-volume', cat: 'addons', sec: 'Live telemetry', plugin: TELEMETRY_PLUGIN, label: 'Alert volume', one: 'How loud alert sounds play on this PC.', words: 'volume loud quiet sound speech tones', anchor: 'tele-vol-volume', fallback: 'telemetry-alerts' },
  { id: 'tele-voice', cat: 'addons', sec: 'Live telemetry', plugin: TELEMETRY_PLUGIN, label: 'Callout voice', one: "Who speaks the callouts: this computer's voice or a recorded voice pack.", words: 'voice pack spoken callouts speech recorded narrator male female funny rude sedona butler pirate surfer elevenlabs', anchor: 'tele-voice', fallback: 'tele-sounds-h' },
  { id: 'log-watches', cat: 'addons', sec: 'Live telemetry', plugin: TELEMETRY_PLUGIN, label: 'Game log watches', one: "A text of your own to look for in the game's log, for panels, sounds and lights.", words: 'game.log pattern match line watch wildcard event', anchor: 'telemetry-log-watches' },
  { id: 'bridge', cat: 'addons', sec: 'Telemetry bridge', plugin: BRIDGE_PLUGIN, label: 'Telemetry bridge', one: 'Serves telemetry to programs on this PC, such as Stream Deck keys.', words: 'stream deck dashboard port 8765 programs', anchor: 'telemetry-bridge' },
  { id: 'bridge-keys', cat: 'addons', sec: 'Telemetry bridge', plugin: BRIDGE_PLUGIN, label: 'Allow key presses from the bridge', one: 'Lets programs on this PC press the game keys the Live telemetry page offers.', words: 'bridge keys triggers press dangerous actions', anchor: 'bridge-keys', fallback: 'telemetry-bridge' },
  { id: 'lan-view', cat: 'telemetry', sec: 'LAN view', label: 'LAN view', one: 'Shows the live data and cockpits on a phone or tablet on your home network.', words: 'lan network phone tablet device remote display wifi address port pair qr', lan: true, anchor: 'lan-view' },
  { id: 'lan-pair', cat: 'telemetry', sec: 'LAN view', label: 'Pair a device', one: 'Lets a phone or tablet open the display; you accept it on this PC.', words: 'lan pairing code qr scan camera accept decline remove devices', lan: true, anchor: 'lan-view' },
  { id: 'overlay', cat: 'telemetry', sec: 'Stream overlay', label: 'Stream overlay (OBS)', one: 'Ship status, alerts and the tracked contract as an OBS Browser Source, served only on this PC.', words: 'obs stream streaming overlay browser source twitch youtube broadcast port 8768', anchor: 'overlay-on', fallback: 'stream-overlay', page: 'share-overlay' },
  { id: 'overlay-url', cat: 'telemetry', sec: 'Stream overlay', label: 'Copy an overlay URL for OBS', one: 'The link and size to paste into an OBS Browser Source, per overlay.', words: 'obs browser source link url copy width height size scene', anchor: 'stream-overlay', page: 'share-overlay' },
  { id: 'overlay-privacy', cat: 'telemetry', sec: 'Stream overlay', label: 'What the stream overlay may show', one: 'Earnings, location, ship name, CrimeStat, handles and shard, each off or on per overlay.', words: 'obs privacy hide earnings location ship name crimestat handle names shard sample data test alert', anchor: 'stream-overlay', page: 'share-overlay' },
  { id: 'game-overlay', cat: 'telemetry', sec: 'Game overlay', label: 'Show an overlay over the game', one: 'One of your overlays over the running game; every click and key goes on to the game.', words: 'overlay in game show in game open overlay hud over the game ingame in-game on top transparent click through switch', anchor: 'game-overlay', page: 'game-overlay' },
  { id: 'game-overlay-place', cat: 'telemetry', sec: 'Game overlay', label: 'Where the game overlay shows', one: 'Its overlay, monitor, size, opacity, and where it sits on a wider or taller screen.', words: 'main monitor primary screen scale size opacity transparent corner anchor position ultrawide wider taller shape spread edges keep preview crimestat', anchor: 'game-overlay', page: 'game-overlay' },
  { id: 'game-overlay-arrange', cat: 'telemetry', sec: 'Game overlay', label: 'Arrange the game overlay on screen', one: 'Move and size its parts where you will see them, over the game or the desktop.', words: 'arrange on screen edit layout drag move resize position panels save copy continue hud', anchor: 'game-overlay', page: 'game-overlay' },
  { id: 'game-overlay-key', cat: 'telemetry', sec: 'Game overlay', label: 'Global keys', one: 'Keys that work in the game: show the overlay, build it on screen, open its editor.', words: 'hotkeys hotkey global key binding keybind keyboard shortcut toggle hide show stream deck command line', anchor: 'game-overlay', page: 'game-overlay' },
  // Look and window
  { id: 'theme', cat: 'look', sec: 'Appearance', label: 'Theme', one: 'System, Dark or Light.', words: 'dark light mode', anchor: 'set-theme', fallback: 'appearance' },
  { id: 'accent', cat: 'look', sec: 'Appearance', label: 'Accent colour', one: 'The colour of buttons, switches and highlights.', words: 'color cyan green amber orange rose violet', anchor: 'set-accent', fallback: 'appearance' },
  { id: 'maker-accent', cat: 'look', sec: 'Appearance', label: 'Ship maker accent', one: 'Auto: the accent and cockpit frames follow the maker of the ship you fly.', words: 'ship maker manufacturer auto theme hud aegis anvil drake esperia gatac kruger mirai origin rsi misc border', anchor: 'set-maker-accent', fallback: 'appearance' },
  { id: 'palette', cat: 'look', sec: 'Appearance', label: 'Palette', one: 'Void or Black (OLED).', words: 'oled black background', anchor: 'set-palette', fallback: 'appearance' },
  { id: 'ui-scale', cat: 'look', sec: 'Appearance', label: 'Interface size', one: 'The whole window, from 80 to 200%.', words: 'zoom scale font size bigger smaller ctrl', anchor: 'set-ui-scale', fallback: 'appearance' },
  { id: 'internal-names', cat: 'look', sec: 'Appearance', label: 'Show internal names', one: 'Ids, class names, file paths and raw codes beside the readable names.', words: 'ids guid class name path folder raw code debug technical developer', anchor: 'show-internal-names', fallback: 'appearance' },
  { id: 'reduce-effects', cat: 'look', sec: 'Appearance', label: 'Reduce effects', one: 'Solid surfaces instead of see-through blur.', words: 'blur performance smooth linux', anchor: 'reduce-effects' },
  { id: 'autostart', cat: 'look', sec: 'Window', label: 'Start StarOrg Codex when the PC starts', one: 'The app opens by itself after you sign in.', words: 'autostart boot login startup windows desktop', anchor: 'win-autostart', fallback: 'window' },
  { id: 'close-tray', cat: 'look', sec: 'Window', label: 'Close to tray', one: 'Closing the window hides it; quit from the tray menu.', words: 'system tray', anchor: 'win-close-tray', fallback: 'window' },
  { id: 'min-tray', cat: 'look', sec: 'Window', label: 'Minimize to tray', one: 'Minimizing hides the window in the tray.', words: 'system tray taskbar', anchor: 'win-min-tray', fallback: 'window' },
  { id: 'start-min', cat: 'look', sec: 'Window', label: 'Start minimized', one: 'The app starts without showing its window.', words: 'autostart --minimized', anchor: 'win-start-min', fallback: 'window' },
  // Online and privacy
  { id: 'updates', cat: 'online', sec: 'Downloads', label: 'Check for updates', one: 'Asks GitHub once a day whether a new version is out.', words: 'update version release github check now network internet online privacy', anchor: 'net-updates', fallback: 'network' },
  { id: 'prerelease', cat: 'online', sec: 'Downloads', label: 'Include pre-releases', one: 'Also offer beta and release-candidate versions.', words: 'beta rc', anchor: 'net-prerelease', fallback: 'net-updates' },
  { id: 'release-repo', cat: 'online', sec: 'Downloads', label: 'Release repository', one: 'Where updates are looked for on github.com.', words: 'mirror owner name', anchor: 'net-repo', fallback: 'net-updates' },
  { id: 'patch-repos', cat: 'online', sec: 'Downloads', label: 'Download text fixes from patch repositories', one: 'Gets new text fixes from the official repository and any you added.', words: 'patches github repository network internet online privacy', anchor: 'net-patch-repos' },
  { id: 'uex', cat: 'online', sec: 'Downloads', label: 'Download UEX market prices', one: 'Adds player-reported shop and kiosk prices to Where to get.', words: 'uexcorp token fetch now prices market data network internet online privacy', anchor: 'net-uex' },
  { id: 'dumpers-moved', cat: 'online', sec: 'Downloads', label: "Upload blueprints to Dumper's Repo", one: "Now the Dumper's Repo plugin, under Add-ons › Plugins.", words: 'dumper dumpers repo blueprint upload moved network internet online privacy', anchor: 'net-dumpers' },
  { id: 'starorg-net', cat: 'online', sec: 'Downloads', label: 'Connect StarOrg Tools', one: 'Lets you sign in to starorg.tools to sync blueprints and your hangar.', words: 'starorg account network internet online privacy', anchor: 'net-starorg' },
  { id: 'dumps', cat: 'online', sec: 'Downloads', label: 'Download published LIVE builds for Diff', one: 'Lets Diff compare old and new LIVE builds.', words: 'diff dumps github network internet online privacy', dev: true, anchor: 'net-dumps' },
  { id: 'starorg-signin', cat: 'online', sec: 'StarOrg Tools', label: 'StarOrg Tools sign-in', one: 'Sign in with Discord, characters to push, Sync now.', words: 'discord login logout sign out sync now', anchor: 'starorg' },
  { id: 'starorg-env', cat: 'online', sec: 'StarOrg Tools', label: 'StarOrg Tools environment', one: 'Production or the dev test server.', words: 'dev.starorg.tools', dev: true, anchor: 'starorg-env', fallback: 'starorg' },
  { id: 'sync-gamelog', cat: 'online', sec: 'StarOrg Tools', label: 'Import blueprints from Game.log', one: 'Reads new "Received Blueprint" lines from your game logs.', words: 'blueprints log', anchor: 'sync-gamelog', fallback: 'starorg' },
  { id: 'sync-push', cat: 'online', sec: 'StarOrg Tools', label: 'Push owned blueprints', one: 'Sends which blueprints your ticked characters own.', anchor: 'sync-push', fallback: 'starorg' },
  { id: 'sync-pull', cat: 'online', sec: 'StarOrg Tools', label: 'Pull owned blueprints', one: 'Adds your owned list from starorg.tools to one character here.', anchor: 'sync-pull', fallback: 'starorg' },
  { id: 'sync-fleet', cat: 'online', sec: 'StarOrg Tools', label: 'Pull fleet and hangar', one: 'Adds your hangar from starorg.tools to Ships.', words: 'ships fleet', anchor: 'sync-fleet', fallback: 'starorg' },
  { id: 'sync-auto', cat: 'online', sec: 'StarOrg Tools', label: 'Sync automatically after the game closes', one: 'Runs the sync switches when you quit the game.', words: 'auto exit', anchor: 'sync-auto', fallback: 'starorg' },
  { id: 'sync-chars', cat: 'online', sec: 'StarOrg Tools', label: 'Characters to push', one: 'Which characters a push covers.', words: 'character', anchor: 'sync-chars', fallback: 'starorg' },
  // Add-ons
  { id: 'settings-backup', cat: 'addons', sec: 'Settings backup', plugin: SETTINGS_BACKUP_PLUGIN, label: 'Settings backup', one: 'Keeps copies of your game settings, keybinds and characters, and puts them back.', words: 'actionmaps user.cfg controls copy restore folder profile characters presets', anchor: pluginAnchor(SETTINGS_BACKUP_PLUGIN) },
  { id: 'packs', cat: 'addons', sec: 'Packs', label: 'Packs', one: 'Add, preview, switch and remove packs of sounds, looks and panels.', words: 'addon add-on pack codexpack sounds tones voice look theme panel install remove folder dev', anchor: 'packs' },
  { id: 'pack-export', cat: 'addons', sec: 'Export a pack', label: 'Export a pack', one: 'Saves your own alert sounds as a .codexpack to share.', words: 'share export codexpack sounds', anchor: 'pack-export' },
  // Storage and help
  { id: 'storage', cat: 'storage', sec: 'Storage', label: 'Cache folder and what it holds', one: 'Sizes of the game data cache, datasets, prices, history and backups.', words: 'disk space cap measure clear history missions shard sessions backups size', anchor: 'storage' },
  { id: 'clear-assets', cat: 'storage', sec: 'Storage', label: 'Clear asset cache', one: 'Deletes decoded sounds, exported models and previews.', dev: true, anchor: 'set-clear-assets', fallback: 'storage' },
  { id: 'doctor', cat: 'storage', sec: 'Diagnostics', label: 'Run doctor', one: 'Checks installs, paths and the graphics session. Changes nothing.', words: 'diagnose problem check', anchor: 'diagnostics' },
  { id: 'export-diag', cat: 'storage', sec: 'Diagnostics', label: 'Export diagnostics', one: 'Saves a report for a bug report; personal values are replaced.', words: 'report bug support', anchor: 'diagnostics' },
  // Advanced
  { id: 'dev-mode-moved', cat: 'advanced', sec: 'Developer tools', label: 'Developer mode', one: 'Now the Developer tools plugin, under Add-ons › Plugins.', words: 'developer mode dev tools explorer moved', anchor: 'advanced' },
  { id: 'devtools', cat: 'addons', sec: 'Developer tools', plugin: DEVTOOLS_PLUGIN, label: 'Developer tools', one: 'Adds Explorer, Datasets, Diff and Files, and shows developer settings.', words: 'developer mode dev tools explorer datasets diff files records plugin', anchor: pluginAnchor(DEVTOOLS_PLUGIN) },
  { id: 'asset-cache', cat: 'addons', sec: 'Developer tools', plugin: DEVTOOLS_PLUGIN, label: 'Asset cache', one: 'Where decoded sounds, exported models and texture previews are kept.', words: 'folder browse', dev: true, anchor: 'asset-cache', fallback: pluginAnchor(DEVTOOLS_PLUGIN) },
  { id: 'memory-limit', cat: 'addons', sec: 'Developer tools', plugin: DEVTOOLS_PLUGIN, label: 'Memory limit', one: 'How much RAM a developer job or MCP extraction may use.', words: 'ram gb', dev: true, anchor: 'memory-limit', fallback: pluginAnchor(DEVTOOLS_PLUGIN) },
  { id: 'model-exports', cat: 'addons', sec: 'Developer tools', plugin: DEVTOOLS_PLUGIN, label: 'Model exports', one: 'Export model… in the Explorer: GLB, STL and 3MF files.', words: 'glb stl 3mf 3d print starbreaker export', dev: true, anchor: `${pluginAnchor(DEVTOOLS_PLUGIN)}-${MODEL_EXPORTS}`, fallback: pluginAnchor(DEVTOOLS_PLUGIN) },
  { id: 'sound-exports', cat: 'addons', sec: 'Developer tools', plugin: DEVTOOLS_PLUGIN, label: 'Sound exports', one: 'Export sounds… in the Explorer: .ogg, .wav and .opus files.', words: 'audio wem ogg wav opus export', dev: true, anchor: `${pluginAnchor(DEVTOOLS_PLUGIN)}-${SOUND_EXPORTS}`, fallback: pluginAnchor(DEVTOOLS_PLUGIN) },
  { id: 'dumpers', cat: 'addons', sec: "Dumper's Repo", plugin: DUMPERS_PLUGIN, label: "Dumper's Repo", one: 'Marks the blueprints you own as acquired on dumpers-repo.com, a community site.', words: "dumper dumpers dumper's repo dumpers-repo blueprint upload plugin third party network online", anchor: pluginAnchor(DUMPERS_PLUGIN) },
  { id: 'dumpers-key', cat: 'addons', sec: "Dumper's Repo", plugin: DUMPERS_PLUGIN, label: "Dumper's Repo sync key", one: 'The tp_ key from dumpers-repo.com: save it, replace it or remove it.', words: 'dumper dumpers key token api tp_ keyring', anchor: 'net-dumpers-key', fallback: pluginAnchor(DUMPERS_PLUGIN) },
  { id: 'dumpers-sync', cat: 'addons', sec: "Dumper's Repo", plugin: DUMPERS_PLUGIN, label: "Sync now to Dumper's Repo", one: 'Uploads the blueprints your account there is missing; the last result shows under it.', words: 'dumper dumpers upload sync now automatically auto send new blueprints', anchor: 'dumpers-upload', fallback: pluginAnchor(DUMPERS_PLUGIN) },
  { id: 'plugins', cat: 'addons', sec: 'Plugins', label: 'Plugins', one: 'What runs inside the app, its switches, states and what each may do.', words: 'plugin built-in extension grant audit activity pause virpil leds lights devices first party third party other services makers', anchor: 'plugins' },
  { id: 'private-plugins', cat: 'addons', sec: 'Plugins', own: true, label: 'Plugins from a file', one: 'Install a plugin from a .starorg or .zip file, and the makers you trust.', words: 'private plugin plugins maker makers trust key signing sign signed minisign zip starorg scplugin extension addon install file sandbox add remove', anchor: 'private-plugins', fallback: 'plugins' },
  { id: 'mcp', cat: 'addons', sec: 'Local MCP server', plugin: MCP_PLUGIN, label: 'Local MCP server', one: 'Lets an AI assistant on this PC ask read-only questions about your game data.', words: 'claude code desktop ai assistant mcp token experimental plugin', anchor: 'mcp-server' },
  { id: 'mcp-drafts', cat: 'addons', sec: 'Local MCP server', plugin: MCP_PLUGIN, label: 'Let an assistant draft cockpit designs', one: 'Your assistant reads your designs and hands in drafts; you save them.', words: 'claude ai assistant mcp cockpit design draft panel look', anchor: 'mcp-drafts' },
  { id: 'cli', cat: 'advanced', sec: 'Command line', label: 'Command line', one: 'Everything the app does is also a command; scripts and launch hooks use it.', words: 'cli terminal command exit codes remove', anchor: 'cli' },
];

/**
 * Section ids that belong to a plugin's own page and are no index entry's anchor: the hosts'
 * setup targets, and ids older versions of the page had, so a stale link still lands there.
 */
const PLUGIN_SECTIONS: Record<string, string> = {
  telemetry: TELEMETRY_PLUGIN,
  'live-telemetry': TELEMETRY_PLUGIN,
  'telemetry-notifications': TELEMETRY_PLUGIN,
  'telemetry-alerts': TELEMETRY_PLUGIN,
  'telemetry-log-watches': TELEMETRY_PLUGIN,
  'tele-sounds-h': TELEMETRY_PLUGIN,
  'tele-more': TELEMETRY_PLUGIN,
  'telemetry-bridge': BRIDGE_PLUGIN,
  'tele-relay': RELAY_PLUGIN,
  experimental: MCP_PLUGIN,
  'dev-mode': DEVTOOLS_PLUGIN,
  'devtools-workers': DEVTOOLS_PLUGIN,
  'devtools-elsewhere': DEVTOOLS_PLUGIN,
  'dumpers-key': DUMPERS_PLUGIN,
  'dumpers-upload': DUMPERS_PLUGIN,
  'dumpers-privacy': DUMPERS_PLUGIN,
};

/** Old anchors that moved: where they land now. */
const ANCHOR_MOVES: Record<string, string> = { experimental: 'mcp-server', 'dev-mode': pluginAnchor(DEVTOOLS_PLUGIN) };

/** The plugin whose own page has this section or setting; null for one on a category's page. */
export function pluginOfSection(id: string | null | undefined): string | null {
  if (!id) return null;
  return pluginOfAnchor(id) ?? PLUGIN_SECTIONS[id] ?? SETTINGS_INDEX.find((e) => e.plugin && (e.anchor === id || e.id === id))?.plugin ?? null;
}

/** The category that shows this section or setting anchor (a plugin's page is under Add-ons); null when unknown. */
export function categoryOfSection(id: string | null | undefined): SettingsCat | null {
  if (!id) return null;
  if (pluginOfSection(id)) return 'addons';
  return SETTINGS_CATEGORIES.find((c) => c.children.some((ch) => ch.anchor === id))?.id ?? SETTINGS_INDEX.find((e) => !e.page && (e.anchor === id || e.id === id))?.cat ?? null;
}

/**
 * The element ids `revealSetting` tries, in order: `anchor`, then what stands in for it when it
 * is not shown (an index entry's or a rail child's fallback, followed on). Search results pass
 * the entry's `anchor`, not its id: an entry id can equal another element's id (the entry
 * "telemetry" points at its on switch, while `id="telemetry"` is the Connection card).
 */
export function revealChain(anchor: string): string[] {
  const out: string[] = [];
  let cur: string | undefined = ANCHOR_MOVES[anchor] ?? anchor;
  while (cur && !out.includes(cur) && out.length < 6) {
    out.push(cur);
    const entry = SETTINGS_INDEX.find((e) => e.id === cur || e.anchor === cur);
    if (entry && entry.anchor !== cur) {
      cur = entry.anchor;
      continue;
    }
    cur = entry?.fallback ?? SETTINGS_CATEGORIES.flatMap((c) => c.children).find((ch) => ch.anchor === cur)?.fallback;
  }
  return out;
}

const fold = (s: string) => s.toLowerCase().normalize('NFKD').replace(/[̀-ͯ]/g, '');

/**
 * Every word of the query must appear in the entry's label, sentence, section or extra words. Label
 * hits rank first. Relay entries only with `relay` (the relay is in this build; off by default),
 * LAN view entries only with `lan` (LAN view is in this build; every shipped one), private plugins
 * only with `own` (no shipped build).
 */
export function searchSettings(query: string, devMode: boolean, relay = false, lan = false, own = false): { hits: SettingEntry[]; hiddenDev: number } {
  const words = fold(query).split(/\s+/).filter(Boolean);
  if (!words.length) return { hits: [], hiddenDev: 0 };
  const matches = SETTINGS_INDEX.filter((e) => {
    if (e.relay && !relay) return false;
    if (e.lan && !lan) return false;
    if (e.own && !own) return false;
    const hay = fold(`${e.label} ${e.one} ${e.sec} ${e.words ?? ''}`);
    return words.every((w) => hay.includes(w));
  });
  const shown = matches.filter((e) => devMode || !e.dev);
  const inLabel = (e: SettingEntry) => words.every((w) => fold(e.label).includes(w));
  const hits = [...shown.filter(inLabel), ...shown.filter((e) => !inLabel(e))];
  return { hits, hiddenDev: matches.length - shown.length };
}

/** Text split into plain and matched parts, for <mark> without {@html}. */
export function markParts(text: string, query: string): { text: string; hit: boolean }[] {
  const words = query
    .trim()
    .split(/\s+/)
    .filter(Boolean)
    .map((w) => w.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'));
  if (!words.length) return [{ text, hit: false }];
  const re = new RegExp(`(${words.join('|')})`, 'ig');
  return text
    .split(re)
    .filter((p) => p !== '')
    .map((p) => ({ text: p, hit: words.some((w) => new RegExp(`^${w}$`, 'i').test(p)) }));
}

/** Developer-only settings in a category that Developer mode would show. */
export function hiddenDevCount(cat: SettingsCat, devMode: boolean): number {
  return devMode ? 0 : SETTINGS_INDEX.filter((e) => e.cat === cat && e.dev).length;
}

export function hiddenDevText(n: number): string {
  return `${n} developer setting${n === 1 ? '' : 's'} hidden here.`;
}

export function hiddenDevMatchText(n: number): string {
  return `${n} more ${n === 1 ? 'match' : 'matches'} with Developer tools on.`;
}

export function resultsTitle(n: number, query: string): string {
  return `${n} setting${n === 1 ? '' : 's'} match "${query.trim()}"`;
}

// Downloads ------------------------------------------------------------------------------

export interface DownloadRow {
  id: string;
  label: string;
  host: string;
  on: boolean;
  /** Where the switch is: Game data sits under Game, the rest under Online. */
  cat: SettingsCat;
}

/** The parts of Settings the downloads list reads (structural, so tests need no full Settings). */
export interface DownloadInputs {
  network: { check_updates: boolean; published_dumps: boolean; starorg: boolean; uex: boolean; dumpers: boolean };
  data?: { prebuilt_dumps?: boolean } | null;
  patch_repos?: { download?: boolean } | null;
  starorg?: { environment?: string } | null;
  advanced: { developer_mode: boolean };
}

/** Every switch that lets the app itself reach the internet, with the host it asks. */
export function downloadRows(s: DownloadInputs, opts: { storeManaged?: boolean } = {}): DownloadRow[] {
  const dev = s.advanced.developer_mode;
  const rows: DownloadRow[] = [];
  // The Store build asks the Microsoft Store through Windows, never GitHub: same switch.
  rows.push({ id: 'net-updates', label: 'Check for updates', host: opts.storeManaged ? 'Microsoft Store (through Windows)' : 'api.github.com', on: s.network.check_updates, cat: 'online' });
  rows.push(
    { id: 'net-patch-repos', label: 'Download text fixes', host: 'github.com', on: s.patch_repos?.download ?? true, cat: 'online' },
    { id: 'net-uex', label: 'Download UEX market prices', host: 'api.uexcorp.space', on: s.network.uex, cat: 'online' },
    // A plugin since 2.1 (its switch is still `network.dumpers`): counted here all the same.
    { id: 'net-dumpers', label: "Dumper's Repo plugin (blueprint upload)", host: 'dcyugmcvlmhlfmillzma.supabase.co', on: s.network.dumpers, cat: 'online' },
    { id: 'net-starorg', label: 'Connect StarOrg Tools', host: s.starorg?.environment === 'dev' ? 'dev.starorg.tools' : 'starorg.tools', on: s.network.starorg, cat: 'online' },
    { id: 'data-prebuilt', label: 'Download prebuilt game data', host: 'github.com', on: s.data?.prebuilt_dumps ?? true, cat: 'game' },
  );
  // Shown while it is on even with Developer tools off, so nothing online stays out of view.
  if (dev || s.network.published_dumps) rows.push({ id: 'net-dumps', label: 'Download published LIVE builds', host: 'github.com', on: s.network.published_dumps, cat: 'online' });
  return rows;
}

export function downloadsSummary(rows: readonly DownloadRow[]): string {
  return `${rows.filter((r) => r.on).length} of ${rows.length} connections on`;
}

// Category summary lines -----------------------------------------------------------------

const THEME_WORDS: Record<string, string> = { system: 'System', dark: 'Dark', light: 'Light' };
const PALETTE_WORDS: Record<string, string> = { void: 'Void', black: 'Black' };

export function lookSummary(theme: string, palette: string, scale: number): string {
  return [THEME_WORDS[theme] ?? theme, PALETTE_WORDS[palette] ?? palette, `${scale}%`].join(' · ');
}

export function gameSummary(channels: readonly { channel: string; set_up: boolean }[]): string {
  const up = channels.filter((c) => c.set_up).map((c) => c.channel);
  if (!up.length) return 'No channel set up yet';
  if (up.length > 3) return `${up.length} channels set up`;
  return `${up.join(', ')} set up`;
}

export function storageSummary(totalBytes: number | null | undefined, sizeText: (n: number) => string): string {
  return totalBytes == null ? 'Sizes not measured yet' : `${sizeText(totalBytes)} on this PC`;
}

/** Add-ons' line: the plugins that are on, how many packs are installed (and how many dev folders). */
export function addonsSummary(packs: number, dev = 0, plugins = ''): string {
  const n = (k: number) => (k === 0 ? 'No packs' : k === 1 ? '1 pack' : `${k} packs`);
  // The rail has room for the plugins alone; the packs are named on the page.
  if (plugins) return plugins;
  return dev > 0 ? `${n(packs)}, ${dev} local` : n(packs);
}

/** LAN view in one line; nothing while it is not known yet or not in this build. */
export function lanSummary(on: boolean | null): string {
  return on === null ? '' : on ? 'On' : 'Off';
}

/** Advanced holds the command line only; Developer tools is a plugin with its own line under Add-ons. */
export function advancedSummary(): string {
  return 'Command line';
}

/**
 * Live telemetry's line: "Off", or the mode and where the data goes: "on this PC only", or the
 * relay host and, while LAN view listens (`lanOn`), the paired devices on the network.
 */
export function telemetrySummary(enabled: boolean, triggers: boolean, relayHost: string | null, lanOn = false): string {
  if (!enabled) return 'Off';
  const to = [relayHost ? `relay sharing to ${relayHost}` : '', lanOn ? 'paired devices on your network (LAN view)' : ''].filter(Boolean);
  return `${triggers ? 'Metrics + actions' : 'Metrics'} · ${to.length ? to.join(' · ') : 'on this PC only'}`;
}

// Keyboard -------------------------------------------------------------------------------

/** "/" focuses Find a setting unless the user is typing or a modifier is held. */
export function isFindKey(e: { key: string; ctrlKey: boolean; metaKey: boolean; altKey: boolean }, targetTag: string | null, editable: boolean): boolean {
  if (e.key !== '/' || e.ctrlKey || e.metaKey || e.altKey) return false;
  return !editable && !['INPUT', 'TEXTAREA', 'SELECT'].includes((targetTag ?? '').toUpperCase());
}

/** Arrow keys over the categories alone (the narrow chip row): the next or previous category, wrapping. */
export function stepCategory(cur: SettingsCat, key: string): SettingsCat | null {
  const ids = SETTINGS_CATEGORIES.map((c) => c.id);
  const i = ids.indexOf(cur);
  if (key === 'ArrowDown' || key === 'ArrowRight') return ids[(i + 1) % ids.length]!;
  if (key === 'ArrowUp' || key === 'ArrowLeft') return ids[(i - 1 + ids.length) % ids.length]!;
  if (key === 'Home') return ids[0]!;
  if (key === 'End') return ids[ids.length - 1]!;
  return null;
}

// The rail tree -------------------------------------------------------------------------------

/** localStorage key of the expanded categories (a JSON array of category ids). */
export const TREE_KEY = 'starorg:settings-tree';

/**
 * A rail node's key: a category ("game"), one of its sections ("game/hooks"), or a plugin under
 * Add-ons › Plugins ("addons/plugins/tools.starorg.bridge").
 */
export type TreeKey = string;

export const treeKey = (cat: SettingsCat, child?: string): TreeKey => (child ? `${cat}/${child}` : cat);
/** The branch that holds the plugins. */
export const PLUGINS_KEY: TreeKey = 'addons/plugins';
export const pluginKey = (id: string): TreeKey => `${PLUGINS_KEY}/${id}`;

export function parseTreeKey(k: TreeKey): { cat: SettingsCat; child: string | null; plugin: string | null } | null {
  const [cat, child, plugin] = k.split('/', 3);
  return isSettingsCat(cat) ? { cat, child: child ?? null, plugin: plugin ?? null } : null;
}

const isBranch = (v: unknown): v is TreeKey => isSettingsCat(v) || v === PLUGINS_KEY || (typeof v === 'string' && v.startsWith(`${PLUGINS_KEY}/`) && pluginOfAnchor(`plugin-${v.slice(PLUGINS_KEY.length + 1)}`) !== null);

/** The open branches saved in localStorage; junk, or no saved state, gives `fallback` alone. */
export function parseTreeState(raw: string | null | undefined, fallback: SettingsCat): TreeKey[] {
  if (!raw) return [fallback];
  try {
    const v: unknown = JSON.parse(raw);
    if (!Array.isArray(v)) return [fallback];
    return [...new Set(v.filter(isBranch))];
  } catch {
    return [fallback];
  }
}

/** The nodes the rail shows, top to bottom: each category, and what is in the open branches. */
export function visibleNodes(expanded: readonly TreeKey[], lan = false, plugins: readonly PluginNode[] = []): TreeItem[] {
  const out: TreeItem[] = [];
  const add = (nodes: readonly PluginNode[], parent: TreeKey) => {
    for (const n of nodes) {
      const key = pluginKey(n.plugin.id);
      out.push({ key, parent, kids: n.kids.length > 0 });
      if (expanded.includes(key)) add(n.kids, key);
    }
  };
  for (const c of SETTINGS_CATEGORIES) {
    out.push({ key: c.id, parent: null, kids: c.children.length > 1 });
    if (!expanded.includes(c.id)) continue;
    for (const ch of railChildren(c.id, lan)) {
      const key = treeKey(c.id, ch.id);
      const branch = key === PLUGINS_KEY && plugins.length > 0;
      out.push({ key, parent: c.id, kids: branch });
      if (branch && expanded.includes(key)) add(plugins, key);
    }
  }
  return out;
}

// Storage ----------------------------------------------------------------------------------

/** One sentence per storage area (the full rule for each is behind the Storage card's Details). */
export const AREA_ONE: Record<string, string> = {
  'game-data': 'Extracted game text and data, one entry per channel. Read again after a game patch.',
  'where-to-get': 'Behind Where to get and the MCP server; the last 2 builds per channel.',
  uex: 'Replaced on each download.',
  'asset-exports': 'Decoded sounds, exported models and previews.',
  temporary: 'Removed after each read; leftovers go after an hour.',
  telemetry: 'The game service layout for Live telemetry; the last 3 builds.',
  'telemetry-recordings': 'Replays you recorded; delete them in Missions & stats > Recordings.',
  'telemetry-sessions': 'Shards you joined; never a server address or player name.',
  'telemetry-missions': 'Contracts you finished; no mission id, title, giver or money.',
  'telemetry-sounds': 'Alert sounds you added; copies that never leave this PC.',
  'trade-log': 'What you bought and sold; clear it on the Trade log page.',
  backups: 'Never removed by the cap.',
};

/** Areas shown only with Developer mode on. */
export const DEV_AREAS: readonly string[] = ['asset-exports'];
