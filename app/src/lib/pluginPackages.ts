/**
 * Words for the pages of sandboxed plugins (docs/plans/specs/plugin-sandbox.md, sections 13 and
 * 22): what to do in each state of a package, what a grant lets it do, and the sizes to pick a
 * data limit from. The host's own texts (`package.text`, the review's lines) are shown as they
 * come; nothing here is a text of a package. Pure: no store, no DOM, so node tests read it.
 */
import type { PluginData, PluginInfo, PluginInstalled, PluginList, PluginLogPick, PluginSavedAnswer, PluginSignInPhase, PrivateKeys } from './contract/plugins';
import type { StatusTone } from './format';
import { isPrivateSlot } from './plugins.ts';

/**
 * Does this build take plugins from a file? Its rows say so, also the empty ones; or there are keys
 * the user can still take away.
 */
export function privateHere(rows: readonly PluginInfo[], keys: PrivateKeys | null = null): boolean {
  if (rows.some((p) => isPrivateSlot(p) && p.state.state !== 'unavailable')) return true;
  return !!keys && (keys.state !== 'ok' || keys.keys.length > 0);
}

/** Is there anything of sandboxed plugins to show? False in every build without them. */
export function packagesHere(list: PluginList | null): boolean {
  return !!list?.packages;
}

/** The name of a row, also of a private one the host hides because nothing is installed there. */
export function rowName(rows: readonly PluginInfo[], id: string): string {
  const slot = /^tools\.starorg\.private(\d+)$/.exec(id);
  return rows.find((p) => p.id === id)?.name ?? (slot ? `Private plugin ${slot[1]}` : id);
}

/** A private plugin's name is its maker's text: the user's own label of that maker stands beside it, above all in a question. */
export const withMaker = (name: string, label: string | null | undefined): string => (label ? `${name} (${label})` : name);

/** Its package may run: always for a built-in plugin. */
export const packageReady = (p: Pick<PluginInfo, 'package'>): boolean => !p.package || p.package.state === 'ready';

/** What the row says of an installed package that may not run, whatever its switch says; null for any other. */
export function heldChip(p: Pick<PluginInfo, 'package'>): { label: string; tone: StatusTone } | null {
  if (!p.package?.installed || packageReady(p)) return null;
  if (p.package.state === 'blocked_by_starorg') return { label: 'Stopped by StarOrg', tone: 'destructive' };
  return p.package.state === 'changing' ? { label: 'Changing', tone: 'info' } : { label: 'Not running', tone: 'warning' };
}

/** What the app asks for as long as an official plugin that can send is installed; it has no switch of its own. */
export const ASKS_GITHUB = 'While it is installed, StarOrg Codex asks GitHub at each start and every 6 hours whether StarOrg has stopped the plugin. This cannot be switched off on its own, whatever "Check for updates" says; uninstalling the plugin ends it.';

/** The longest name of a key, as the host cuts it (MAX_LABEL in starorg-plugin-host). */
export const MAX_KEY_LABEL = 40;

/** What the page says beside the badge while a sign-in is under way or did not work; null when there is nothing to say. */
export function signInText(phase: PluginSignInPhase, signedIn = false): string | null {
  const button = signedIn ? 'Sign in again' : 'Connect';
  switch (phase) {
    case 'waiting':
      return 'Finish the sign-in in your browser. This changes by itself.';
    case 'refused':
      return `The sign-in was refused. Press ${button} to try once more.`;
    case 'failed':
      return `The sign-in did not finish. Press ${button} to try once more.`;
    default:
      return null;
  }
}

/** What the button beside a state does: each is one the page has. */
export type StateAction = 'repair' | 'remove_all' | 'keys' | 'file' | 'update' | null;

export interface StateHelp {
  /** What the user can do, in one or two sentences. */
  text: string;
  action: StateAction;
}

const HELP: Record<string, StateHelp> = {
  not_installed: { text: 'Nothing of it is on this PC.', action: null },
  blocked_by_starorg: { text: 'StarOrg stopped this version for everybody, and nothing here can start it. Install a newer version, or uninstall it.', action: 'update' },
  list_too_old: { text: 'It can send data off this PC, so StarOrg Codex first checks that it was not stopped. That takes one internet connection every 7 days, and it starts by itself after that.', action: null },
  stop_list_unreadable: { text: 'Without that list StarOrg Codex cannot tell which plugins were stopped, so none of them runs. Repair puts a fresh one in its place.', action: 'repair' },
  stop_list_newer: { text: 'Install the newer version of StarOrg Codex again. The list is good and nothing here changes it.', action: null },
  held_not_listed: { text: 'It came from a file. It starts by itself once StarOrg Codex has read the official list.', action: null },
  not_the_published: { text: 'The file differs from the one StarOrg published under this version. Uninstall it and install the published one.', action: 'update' },
  withdrawn: { text: 'Install a newer version, or uninstall it.', action: 'update' },
  older_than_published: { text: 'Update it to go on using it.', action: 'update' },
  needs_newer_app: { text: 'Update StarOrg Codex to go on using it.', action: null },
  below_minimum: { text: 'Update it to go on using it.', action: 'update' },
  key_not_known: { text: 'Install a version that is signed with the current key.', action: 'update' },
  needs_keyring: { text: 'Plugins from a file need it, because it guards your list of makers. Unlock or start your password store (GNOME Keyring, KWallet or Windows Credential Manager), then restart StarOrg Codex if it does not start by itself.', action: null },
  private_keys_unreadable: { text: 'No plugin from a file runs until you start the list of makers anew.', action: 'keys' },
  private_keys_not_opened: { text: 'Another program may be holding the file, or StarOrg Codex may not read it. Nothing was changed. Close the other program and try again.', action: null },
  private_key_gone: { text: 'Install it again from its file, or uninstall it.', action: 'file' },
  not_the_installed: { text: 'Its files or the record of what you allowed were changed by something else. Install it again from your file, or uninstall it.', action: 'file' },
  changing: { text: 'This takes a moment.', action: null },
  installed_list_unreadable: { text: 'StarOrg Codex cannot tell what you installed and allowed, so no such plugin runs. Remove them all to start again.', action: 'remove_all' },
  installed_list_not_opened: { text: 'Another program may be holding the file, or StarOrg Codex may not read it. Nothing was changed. Close the other program, then restart StarOrg Codex.', action: null },
};

/** Null when it is ready. A state of a newer backend still gets a sentence. */
export function stateHelp(state: string): StateHelp | null {
  if (state === 'ready') return null;
  return HELP[state] ?? { text: 'It does not run now. Restart StarOrg Codex; if that does not help, uninstall it and install it again.', action: null };
}

/** The states with a help text of their own (a test holds them to the host's). */
export const KNOWN_STATES: readonly string[] = Object.keys(HELP);

/** Is this state one the user has to do something about? */
export const needsUser = (state: string): boolean => state !== 'ready' && state !== 'changing' && state !== 'not_installed';

export const LOG_WORDS: Record<PluginLogPick, string> = {
  off: 'Nothing',
  events: 'What happens in the game',
  redacted: 'The log, with player names',
  raw: 'The complete log',
};

const LEVELS: readonly PluginLogPick[] = ['off', 'events', 'redacted', 'raw'];

/** The levels up to the one it asked for, lowest first. */
export function logLevels(asked: PluginLogPick): PluginLogPick[] {
  return LEVELS.slice(0, Math.max(1, LEVELS.indexOf(asked) + 1));
}

type Size = (bytes: number) => string;

const CONTENT: Record<string, string> = { looks: 'themes', panels: 'widgets', mfds: 'layouts', overlays: 'overlay templates' };
/** One document of a review, by its kind. */
export const CONTENT_ONE: Record<string, string> = { looks: 'theme', panels: 'widget', mfds: 'layout', overlays: 'overlay template' };

/** What an update does to an item of a review. */
export const changeWord = (change: string): string => ({ new: 'new', changed: 'changed', same: 'as before', gone: 'goes away' })[change] ?? change;

const words = (names: string, of: Record<string, string>): string => names.split('+').map((n) => of[n] ?? n).join(', ');

/** One grant as `installed.toml` writes it, in words after "it may". Null: said elsewhere or nothing of its own. */
export function givenText(grant: string, size: Size): string | null {
  const at = grant.indexOf(':');
  const [kind, value] = at < 0 ? [grant, ''] : [grant.slice(0, at), grant.slice(at + 1)];
  const bytes = () => size(Number(value));
  switch (kind) {
    case 'log':
      return { events: 'be told what happens in your game, with ship types and place names', redacted: "read the game's log, with your handle and other players' names", raw: "read the complete game log, with nothing removed" }[value] ?? `read the game's log (${value})`;
    case 'net':
      return `send to and read from ${value}`;
    case 'sign_in':
      return 'open your browser for a sign-in when you press Connect';
    case 'secrets':
      return "keep its sign-in in your system's password store";
    case 'storage':
      return `keep up to ${bytes()} of small values on this PC`;
    case 'data':
      return `keep a database on this PC, up to the limit you set (it would like ${bytes()})`;
    case 'memory':
      return `use up to ${bytes()} of memory while it runs`;
    case 'user_server':
      return 'send to and read from the server whose address you enter';
    case 'values':
      return 'show values of its own in your cockpit windows';
    case 'content':
      return `bring ${words(value, CONTENT)} for the designer`;
    case 'links':
      return 'get links made for it, each after you said yes';
    case 'opens':
      return 'show buttons on its page that open a web page or a screen of StarOrg Codex when you press them';
    default:
      return grant;
  }
}

/** What an installed plugin was given and has on. */
export function givenTexts(i: PluginInstalled, size: Size): string[] {
  // Two secrets or two ways to one address are one line.
  return [...new Set((Array.isArray(i.grants) ? i.grants : []).flatMap((g) => givenText(g, size) ?? []))];
}

/** "From the official list", ...: where the copy came from. */
export function originText(i: PluginInstalled): string {
  if (i.origin === 'private') return 'From a file, signed by a maker you trust';
  return i.origin === 'index' ? 'From the official list' : i.listed ? 'From a file; it is the published one' : 'From a file. Not published';
}

/** Warnings about a copy that still runs, worst first. */
export function warnings(i: PluginInstalled): string[] {
  const out: string[] = [];
  if (i.yanked) out.push('StarOrg has withdrawn this version. It goes on running; update it or uninstall it.');
  if (i.origin === 'private') return out;
  if (!i.listed) out.push('Not published: the official list does not have this copy.');
  if (i.not_offered) out.push('The official list no longer offers this plugin, so it gets no updates.');
  return out;
}

const MIB = 1024 * 1024;
const STEPS = [10, 50, 100, 250, 500, 1024, 2048, 5120, 10240].map((n) => n * MIB);

/** The limits to pick from: round sizes above what is used, up to what it would like, and the one that is set. */
export function limitChoices(d: PluginData): number[] {
  const all = new Set([...STEPS.filter((n) => n < d.asked), d.asked, d.limit]);
  return [...all].filter((n) => n > 0 && (n >= d.used || n === d.limit)).sort((a, b) => a - b);
}

/** One line about its database when that is not simply there; null when it is. */
export function dataText(d: PluginData): string | null {
  switch (d.state) {
    case 'new':
      return 'It has no data yet.';
    case 'newer':
      return 'A newer version of the plugin wrote this data. Install that version again, or delete the data.';
    case 'damaged':
      return 'The data does not read. The plugin can only go on with an empty database.';
    case 'unreadable':
      return 'The data cannot be opened. Another program may be holding the file.';
    default:
      return null;
  }
}

/** The user's name for the key of a private row, and the id inside its package. */
export function privateOf(keys: PrivateKeys | null, slot: string): { label: string | null; own_id: string | null; address: string | null } {
  const p = Array.isArray(keys?.plugins) ? keys.plugins.find((x) => x.slot === slot) : undefined;
  const k = p ? keys!.keys.find((x) => x.key_id === p.key_id) : undefined;
  return { label: k?.label ?? null, own_id: p?.own_id ?? null, address: p?.address ?? null };
}

/** Does it talk to a server whose address the user enters? */
export const asksAddress = (i: PluginInstalled | null): boolean => !!i?.grants.includes('user_server');

/** What the page says above Connect; null: nothing is missing. `running`: it is on and nothing stops it. */
export function connectHint(p: { enabled: boolean; running: boolean; needs_address: boolean }): string | null {
  if (p.needs_address) return 'Enter the address of your server first.';
  if (p.running) return null;
  return p.enabled ? 'It has to run first.' : 'Turn the plugin on first.';
}

/** What Save sends; null: there is nothing to save. The host says what is wrong with an address. */
export function addressToSave(typed: string, kept: string | null): string | null {
  const t = typed.trim();
  return t && t !== kept ? t : null;
}

/** The rows a key signed that are installed now. */
export function signedBy(keys: PrivateKeys, key_id: string): number {
  return keys.plugins.filter((p) => p.key_id === key_id && p.installed).length;
}

/** The question an uninstall asks: there is no default. */
export const SAVED_CHOICES: readonly { id: PluginSavedAnswer; label: string; hint: string }[] = [
  { id: 'keep', label: 'Keep its data', hint: 'It is there again if you install the plugin again. You can delete it later under "Data of removed plugins".' },
  { id: 'delete', label: 'Delete its data', hint: 'This cannot be undone.' },
];

/** What "keep" means when the list of keys is started anew: data whose plugin nobody knows any more goes to no plugin. */
export const KEEP_NOBODYS = 'It stays on this PC until you delete it under "Data of removed plugins". What no longer has a known plugin is not given to any plugin again.';

/** A host text with `names` in back quotes, split for drawing them as code. */
export function codeParts(text: string): { text: string; code: boolean }[] {
  return text
    .split('`')
    .map((t, i) => ({ text: t, code: i % 2 === 1 }))
    .filter((p) => p.text);
}

/** Is it the private half of a key? Nobody needs that, and it must not be handed around: the page refuses it before it goes anywhere. */
export function isSecretKey(text: string): boolean {
  let inner = text;
  try {
    inner += atob(text.trim());
  } catch {
    /* not wrapped */
  }
  return /secret key/i.test(inner);
}

/** The start of a file's SHA-256, as the system's question shows it: the two can be compared. */
export const shortHash = (sha256: string): string => sha256.slice(0, 12);

const KINDS: Record<string, string> = {
  log: "the game's log",
  net: 'internet access',
  sign_in: 'a sign-in',
  user_server: 'a server whose address you enter',
  secrets: 'keeping a sign-in',
  storage: 'saved values',
  data: 'a database',
  memory: 'more memory',
  values: 'live values',
  content: 'cockpit content',
  links: 'links',
  opens: 'buttons that open something',
};

/** The kinds of permission an update no longer asks for. */
export const droppedText = (kinds: readonly string[]): string => kinds.map((k) => KINDS[k] ?? k).join(', ');
