/**
 * Settings page model (components/screens/SettingsScreen.svelte): the five categories, the
 * searchable index of every setting and action ("Find a setting"), which category holds a
 * section id that other screens jump to (`app.settingsSection`), the live summary line under
 * each category, the "downloads on" count and the "N developer settings hidden" note.
 * Pure: no Svelte, no contract client, so node tests import it directly.
 */

export type SettingsCat = 'game' | 'look' | 'online' | 'storage' | 'advanced';

export interface SettingsCategory {
  id: SettingsCat;
  name: string;
  desc: string;
}

export const SETTINGS_CATEGORIES: readonly SettingsCategory[] = [
  { id: 'game', name: 'Game', desc: 'Where StarOrg Codex writes, your channels, launch hooks and game data.' },
  { id: 'look', name: 'Look and window', desc: 'Theme, colours, size, and how the window behaves.' },
  { id: 'online', name: 'Online and privacy', desc: 'Everything that can reach the internet, and StarOrg Tools.' },
  { id: 'storage', name: 'Storage and help', desc: 'What the app keeps on this PC, and tools for when something goes wrong.' },
  { id: 'advanced', name: 'Advanced', desc: 'Developer mode, early features and the command line.' },
];

export function isSettingsCat(v: unknown): v is SettingsCat {
  return typeof v === 'string' && SETTINGS_CATEGORIES.some((c) => c.id === v);
}

/** One searchable setting or action. `anchor` is the DOM id to scroll to; `fallback` when the anchor is not shown (a nested row whose parent is off). */
export interface SettingEntry {
  id: string;
  cat: SettingsCat;
  /** The card it sits in, shown as "Category › Section" in search results. */
  sec: string;
  label: string;
  /** The one sentence shown under it. */
  one: string;
  /** Extra search words (what the Details say), never shown. */
  words?: string;
  /** Shown only with Developer mode on. */
  dev?: boolean;
  /** Shown only in a build with the relay (`RelayStatus.available`; off in release builds for now). */
  relay?: boolean;
  anchor: string;
  fallback?: string;
}

export const SETTINGS_INDEX: readonly SettingEntry[] = [
  // Game
  { id: 'install', cat: 'game', sec: 'Install', label: 'Game folder and channels', one: 'Where the game is installed and which channels are set up.', words: 'path install folder lug helper wine prefix channel live ptu hotfix status', anchor: 'game' },
  { id: 'default-channel', cat: 'game', sec: 'Install', label: 'Default channel', one: 'The channel the app opens with.', anchor: 'set-default-channel', fallback: 'game' },
  { id: 'older-channels', cat: 'game', sec: 'Install', label: 'Show older channels', one: 'Also lists channels older than LIVE in the switcher, on Home and in Diff.', words: 'channel switcher tech preview eptu hidden older', anchor: 'set-older-channels', fallback: 'game' },
  { id: 'setup-again', cat: 'game', sec: 'Install', label: 'Run setup again', one: 'Opens the setup wizard to add a channel or change your choices.', words: 'wizard', anchor: 'set-setup-again', fallback: 'game' },
  { id: 'rescan', cat: 'game', sec: 'Install', label: 'Re-scan for installs', one: 'Looks for game installs again.', words: 'rescan find install', anchor: 'set-rescan', fallback: 'game' },
  { id: 'hooks', cat: 'game', sec: 'Launch hooks', label: 'Launch hooks', one: 'Re-apply before launch and import blueprints after you quit (LUG Helper on Linux).', words: 'prelaunch postexit sc-prelaunch.sh sc-postexit.sh install update remove script', anchor: 'hooks' },
  { id: 'data-prebuilt', cat: 'game', sec: 'Game data', label: 'Download prebuilt game data', one: 'Faster than reading Data.p4k when your exact build is published.', words: 'dumps github checksum datasets p4k network internet online privacy', anchor: 'data-prebuilt' },
  // Look and window
  { id: 'theme', cat: 'look', sec: 'Appearance', label: 'Theme', one: 'System, Dark or Light.', words: 'dark light mode', anchor: 'set-theme', fallback: 'appearance' },
  { id: 'accent', cat: 'look', sec: 'Appearance', label: 'Accent colour', one: 'The colour of buttons, switches and highlights.', words: 'color cyan green amber orange rose violet', anchor: 'set-accent', fallback: 'appearance' },
  { id: 'palette', cat: 'look', sec: 'Appearance', label: 'Palette', one: 'Void or Black (OLED).', words: 'oled black background', anchor: 'set-palette', fallback: 'appearance' },
  { id: 'ui-scale', cat: 'look', sec: 'Appearance', label: 'Interface size', one: 'The whole window, from 80 to 200%.', words: 'zoom scale font size bigger smaller ctrl', anchor: 'set-ui-scale', fallback: 'appearance' },
  { id: 'reduce-effects', cat: 'look', sec: 'Appearance', label: 'Reduce effects', one: 'Solid surfaces instead of see-through blur.', words: 'blur performance smooth linux', anchor: 'reduce-effects' },
  { id: 'close-tray', cat: 'look', sec: 'Window', label: 'Close to tray', one: 'Closing the window hides it; quit from the tray menu.', words: 'system tray', anchor: 'win-close-tray', fallback: 'window' },
  { id: 'min-tray', cat: 'look', sec: 'Window', label: 'Minimize to tray', one: 'Minimizing hides the window in the tray.', words: 'system tray taskbar', anchor: 'win-min-tray', fallback: 'window' },
  { id: 'start-min', cat: 'look', sec: 'Window', label: 'Start minimized', one: 'The app starts without showing its window.', words: 'autostart --minimized', anchor: 'win-start-min', fallback: 'window' },
  // Online and privacy
  { id: 'updates', cat: 'online', sec: 'Downloads', label: 'Check for updates', one: 'Asks GitHub once a day whether a new version is out.', words: 'update version release github check now network internet online privacy', anchor: 'net-updates', fallback: 'network' },
  { id: 'prerelease', cat: 'online', sec: 'Downloads', label: 'Include pre-releases', one: 'Also offer beta and release-candidate versions.', words: 'beta rc', anchor: 'net-prerelease', fallback: 'net-updates' },
  { id: 'release-repo', cat: 'online', sec: 'Downloads', label: 'Release repository', one: 'Where updates are looked for on github.com.', words: 'mirror owner name', anchor: 'net-repo', fallback: 'net-updates' },
  { id: 'patch-repos', cat: 'online', sec: 'Downloads', label: 'Download text fixes from patch repositories', one: 'Gets new text fixes from the official repository and any you added.', words: 'patches github repository network internet online privacy', anchor: 'net-patch-repos' },
  { id: 'uex', cat: 'online', sec: 'Downloads', label: 'Download UEX market prices', one: 'Adds player-reported shop and kiosk prices to Where to get.', words: 'uexcorp token fetch now prices market data network internet online privacy', anchor: 'net-uex' },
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
  // Storage and help
  { id: 'storage', cat: 'storage', sec: 'Storage', label: 'Cache folder and what it holds', one: 'Sizes of the game data cache, datasets, prices, history and backups.', words: 'disk space cap measure clear history missions shard sessions backups size', anchor: 'storage' },
  { id: 'clear-assets', cat: 'storage', sec: 'Storage', label: 'Clear asset cache', one: 'Deletes decoded sounds, exported models and previews.', dev: true, anchor: 'set-clear-assets', fallback: 'storage' },
  { id: 'doctor', cat: 'storage', sec: 'Diagnostics', label: 'Run doctor', one: 'Checks installs, paths and the graphics session. Changes nothing.', words: 'diagnose problem check', anchor: 'diagnostics' },
  { id: 'export-diag', cat: 'storage', sec: 'Diagnostics', label: 'Export diagnostics', one: 'Saves a report for a bug report; personal values are replaced.', words: 'report bug support', anchor: 'diagnostics' },
  // Advanced
  { id: 'dev-mode', cat: 'advanced', sec: 'Developer mode', label: 'Developer mode', one: 'Adds Explorer, Datasets, Diff and Files, and shows developer settings.', words: 'explorer datasets diff files developer', anchor: 'dev-mode' },
  { id: 'asset-cache', cat: 'advanced', sec: 'Developer mode', label: 'Asset cache', one: 'Where decoded sounds, exported models and texture previews are kept.', words: 'folder browse', dev: true, anchor: 'asset-cache', fallback: 'advanced' },
  { id: 'memory-limit', cat: 'advanced', sec: 'Developer mode', label: 'Memory limit', one: 'How much RAM a developer job or MCP extraction may use.', words: 'ram gb', dev: true, anchor: 'memory-limit', fallback: 'advanced' },
  { id: 'mcp', cat: 'advanced', sec: 'Experimental', label: 'Local MCP server', one: 'Lets an AI assistant on this PC ask read-only questions about your game data.', words: 'claude code desktop ai assistant mcp token', anchor: 'mcp-server' },
  { id: 'telemetry', cat: 'advanced', sec: 'Experimental', label: 'Live telemetry', one: 'Health, ship, fuel and shields while you play, read from the game on this PC.', words: 'metrics actions user.cfg port', anchor: 'telemetry-on', fallback: 'experimental' },
  { id: 'notifications', cat: 'advanced', sec: 'Experimental', label: 'Live telemetry notifications', one: 'Low fuel, shields, hull and other alerts while Live telemetry is open.', words: 'alerts sound spoken callouts rules', anchor: 'telemetry-notifications', fallback: 'experimental' },
  { id: 'tele-record', cat: 'advanced', sec: 'Experimental', label: 'Record sessions', one: 'Saves each live stream so you can replay it.', words: 'recording replay', anchor: 'tele-record', fallback: 'telemetry-on' },
  { id: 'tele-gamelog', cat: 'advanced', sec: 'Experimental', label: 'Read Game.log events', one: 'Adds where you are, your shard, quantum travel and deaths to Live telemetry.', words: 'people shard history missions log', anchor: 'tele-gamelog', fallback: 'telemetry-on' },
  { id: 'relay', cat: 'advanced', sec: 'Experimental', label: "Share with your team's relay", one: 'Its settings are on the Live telemetry page.', words: 'relay team share', relay: true, anchor: 'tele-relay', fallback: 'telemetry-on' },
  { id: 'bridge', cat: 'advanced', sec: 'Experimental', label: 'Telemetry bridge', one: 'Serves telemetry to programs on this PC, such as Stream Deck keys.', words: 'stream deck edge dash port 8765 key presses', anchor: 'telemetry-bridge', fallback: 'experimental' },
  { id: 'cli', cat: 'advanced', sec: 'Command line', label: 'Command line', one: 'Everything the app does is also a command; scripts and launch hooks use it.', words: 'cli terminal command exit codes remove', anchor: 'cli' },
];

/**
 * Section ids other screens ask for (`app.settingsSection = 'network'`, footer Privacy, Live
 * telemetry links), and the card ids the page renders, mapped to their category.
 */
const SECTION_CATS: Record<string, SettingsCat> = {
  game: 'game',
  hooks: 'game',
  'game-data': 'game',
  appearance: 'look',
  window: 'look',
  network: 'online',
  starorg: 'online',
  storage: 'storage',
  diagnostics: 'storage',
  advanced: 'advanced',
  experimental: 'advanced',
  cli: 'advanced',
  'live-telemetry': 'advanced',
  'telemetry-on': 'advanced',
  'telemetry-notifications': 'advanced',
  'telemetry-bridge': 'advanced',
};

/** The category that shows this section or setting anchor; null when unknown. */
export function categoryOfSection(id: string | null | undefined): SettingsCat | null {
  if (!id) return null;
  return SECTION_CATS[id] ?? SETTINGS_INDEX.find((e) => e.anchor === id || e.id === id)?.cat ?? null;
}

const fold = (s: string) => s.toLowerCase().normalize('NFKD').replace(/[̀-ͯ]/g, '');

/**
 * Every word of the query must appear in the entry's label, sentence, section or extra words. Label
 * hits rank first. Relay entries only with `relay` (the relay is in this build; off by default).
 */
export function searchSettings(query: string, devMode: boolean, relay = false): { hits: SettingEntry[]; hiddenDev: number } {
  const words = fold(query).split(/\s+/).filter(Boolean);
  if (!words.length) return { hits: [], hiddenDev: 0 };
  const matches = SETTINGS_INDEX.filter((e) => {
    if (e.relay && !relay) return false;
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
  return `${n} more ${n === 1 ? 'match' : 'matches'} with Developer mode on.`;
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
  network: { check_updates: boolean; published_dumps: boolean; starorg: boolean; uex: boolean };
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
    { id: 'net-starorg', label: 'Connect StarOrg Tools', host: s.starorg?.environment === 'dev' ? 'dev.starorg.tools' : 'starorg.tools', on: s.network.starorg, cat: 'online' },
    { id: 'data-prebuilt', label: 'Download prebuilt game data', host: 'github.com', on: s.data?.prebuilt_dumps ?? true, cat: 'game' },
  );
  // Shown while it is on even with Developer mode off, so nothing online stays out of view.
  if (dev || s.network.published_dumps) rows.push({ id: 'net-dumps', label: 'Download published LIVE builds', host: 'github.com', on: s.network.published_dumps, cat: 'online' });
  return rows;
}

export function downloadsSummary(rows: readonly DownloadRow[]): string {
  return `${rows.filter((r) => r.on).length} of ${rows.length} downloads on`;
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

export function advancedSummary(devMode: boolean): string {
  return devMode ? 'Developer mode on' : 'Developer mode off';
}

// Keyboard -------------------------------------------------------------------------------

/** "/" focuses Find a setting unless the user is typing or a modifier is held. */
export function isFindKey(e: { key: string; ctrlKey: boolean; metaKey: boolean; altKey: boolean }, targetTag: string | null, editable: boolean): boolean {
  if (e.key !== '/' || e.ctrlKey || e.metaKey || e.altKey) return false;
  return !editable && !['INPUT', 'TEXTAREA', 'SELECT'].includes((targetTag ?? '').toUpperCase());
}

/** Arrow keys in the category list: the next or previous category, wrapping. */
export function stepCategory(cur: SettingsCat, key: string): SettingsCat | null {
  const ids = SETTINGS_CATEGORIES.map((c) => c.id);
  const i = ids.indexOf(cur);
  if (key === 'ArrowDown') return ids[(i + 1) % ids.length]!;
  if (key === 'ArrowUp') return ids[(i - 1 + ids.length) % ids.length]!;
  if (key === 'Home') return ids[0]!;
  if (key === 'End') return ids[ids.length - 1]!;
  return null;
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
  'telemetry-recordings': 'Replays you recorded; delete them on the Live telemetry screen.',
  'telemetry-sessions': 'Shards you joined; never a server address or player name.',
  'telemetry-missions': 'Contracts you finished; no mission id, title, giver or money.',
  'telemetry-sounds': 'Alert sounds you added; copies that never leave this PC.',
  backups: 'Never removed by the cap.',
};

/** Areas shown only with Developer mode on. */
export const DEV_AREAS: readonly string[] = ['asset-exports'];
