/**
 * Private plugins in the in-browser mock: `&plugins=private&private=<scenario>` (every shipped build
 * takes them). The rows are the two compiled-in slots; every id, key and address is made up.
 *
 * Scenarios: `on` (default: one installed, running and signed in), `signedout`, `noanswer` (nobody finishes the sign-in), `refused` and `failed` (how the next one ends), `full` (both
 * places taken), `keys` (a key, nothing installed), `empty` (no key; the file
 * picked brings its new maker's), `no-keyring`,
 * `keys-unreadable`, `keys-nobodys` (the same, with data nobody owns), `keys-not-opened`, `blocklist` (the block list is damaged), `list`
 * (`installed.toml` does not read), `data` (its database is damaged), `server` (the user entered the address of its server),
 * `noaddress` (they have yet to; the file picked asks for one too), `content` (it brings cockpit
 * content, a live value and an option; the documents are what a script put in the page, see
 * `PluginSample`), `update` (the file picked
 * replaces what is there), `store` (a build that takes none), `twins` (two with one name), and any code of
 * `PluginPackage.state` (one installed plugin in that state).
 */
import type * as T from './types';
import type { PackagesSamples } from './mock-plugin-packages.ts';

/**
 * Cockpit content of a made-up plugin, for the renders: `globalThis.starorgPluginSample`, set
 * before the app loads (scripts/render-plugin-content.cjs reads examples/private-plugin). The mock
 * itself carries none.
 */
export interface PluginSample {
  documents: T.PackDocument[];
  values: T.PluginValueSource[];
  review: T.PluginReviewContent[];
}
export const pluginSample = (): PluginSample | undefined => (globalThis as { starorgPluginSample?: PluginSample }).starorgPluginSample;

const KEY = '00112233445566FF';
const MIB = 1024 * 1024;

/** As crates/starorg-plugin-host/src/sandbox/package_state.rs says it. */
export const STATE_TEXT: Record<string, string> = {
  ready: '',
  not_installed: 'not installed',
  blocked_by_starorg: 'Stopped by StarOrg: security problem',
  list_too_old: 'waiting for the stop list: connect to the internet once',
  stop_list_unreadable: 'the plugin block list on this PC does not read',
  stop_list_newer: 'a newer version of StarOrg Codex wrote the plugin block list on this PC: update the app',
  held_not_listed: 'waiting for the official list: connect to the internet once',
  not_the_published: 'this copy is not the published one',
  withdrawn: 'this version was withdrawn',
  older_than_published: 'older than the published version 1.2.0',
  needs_newer_app: 'it needs StarOrg Codex 9.0.0 or later',
  below_minimum: 'this version is older than the lowest one StarOrg still allows',
  key_not_known: 'signed by a key this version of StarOrg Codex no longer accepts',
  needs_keyring: "your system's password store (keyring) does not answer",
  private_keys_unreadable: 'the list of the makers you trust was changed or does not read',
  private_keys_not_opened: 'the list of the makers you trust cannot be opened',
  private_key_gone: 'its key is not on your list any more',
  not_the_installed: 'this copy is not the one you installed',
  changing: 'it is being changed',
  installed_list_unreadable: 'the list of installed plugins does not read',
  installed_list_not_opened: 'the list of installed plugins cannot be opened',
};

/** As crates/starorg-plugin-host/src/review.rs says it. */
export const USER_SERVER_TEXT =
  'Your server: this plugin can send to and read from one server whose address you enter on its page. Whoever runs that server can read what the plugin sends. StarOrg Codex does not check what it sends. It limits how often and how much: 16 MiB a day. The plugin is not told the address.';

/** Made up, as their makers could write them. */
const NAMES = ['Log counter', 'Example bridge'];
/** Nobody can say then that the package is the one the user installed: the row has its own name. */
const NAMELESS = ['needs_keyring', 'private_keys_unreadable', 'private_keys_not_opened', 'not_the_installed', 'installed_list_unreadable', 'installed_list_not_opened'];

function row(n: number, installed: T.PluginInstalled | null, state = 'ready'): T.PluginInfo {
  const code = installed ? state : 'not_installed';
  return {
    id: `tools.starorg.private${n}`,
    name: installed && !NAMELESS.includes(state) ? NAMES[n - 1]! : `Private plugin ${n}`,
    description: 'A plugin you installed from a file.',
    version: installed?.version ?? '0.0.0',
    kinds: ['sink'],
    experimental: false,
    session_only: false,
    tier: 'Sandboxed',
    party: 'third',
    enabled: !!installed,
    state: installed ? { state: 'running' } : { state: 'off' },
    activity: installed && code === 'ready' ? 'Connected' : null,
    requires: [{ id: 'tools.starorg.telemetry', name: 'Live telemetry' }],
    optional: [],
    used_by: [],
    held_by: [],
    grants: [],
    setup: null,
    note: null,
    options: installed ? [{ key: 'sharing', label: 'Sharing', help: 'Off: the plugin is told not to send anything.', on: false }] : [],
    package: { state: code, text: STATE_TEXT[code] ?? '', sent_today: installed ? 48_200 : 0, sent_per_day: 16 * MIB, signed_in: !!installed, sign_in_phase: 'none', needs_address: false, installed },
  };
}

function installed(over: Partial<T.PluginInstalled> = {}): T.PluginInstalled {
  return {
    version: '1.0.0',
    sha256: 'a7'.repeat(32),
    key_id: KEY,
    origin: 'private',
    listed: false,
    installed_at: '2026-12-29T12:00:00Z',
    update: null,
    not_offered: false,
    yanked: false,
    grants: ['data:209715200', 'links', 'log:events', 'net:api.example.org', 'opens', 'secrets:token', 'sign_in', 'storage:65536'],
    log: { now: 'events', asked: 'redacted' },
    memory: null,
    content: { looks: 0, panels: 0, mfds: 0, overlays: 0 },
    data: { used: 12 * MIB, limit: 50 * MIB, asked: 200 * MIB, state: 'ok' },
    saved_bytes: 12 * MIB + 300,
    ...over,
  };
}

/** The samples of `&plugins=packages` with the private rows of a scenario in place of the rest. */
export function privateScenario(samples: PackagesSamples, review: T.PluginReview | undefined, scenario: string, newMaker?: T.PluginReview): PackagesSamples {
  const keys: T.PrivateKeys = { state: 'ok', text: '', nobodys_data: false, max_keys: 4, keys: [{ key_id: KEY, label: 'my key', added_at: '2026-12-29T12:00:00Z' }], plugins: [] };
  const gone = (state: T.PrivateKeysState, code: string) => Object.assign(keys, { state, text: STATE_TEXT[code]!, keys: [], plugins: [] });
  const packages: T.PluginPackagesInfo = { from_file: true, list_unreadable: false, stop_list_damaged: false };
  let one: T.PluginInstalled | null = installed();
  let two: T.PluginInstalled | null = null;
  let state = 'ready';
  switch (scenario) {
    case 'empty':
      keys.keys = [];
      one = null;
      break;
    case 'keys':
    case 'store':
      one = null;
      break;
    case 'full':
    case 'twins':
      two = installed({ version: '0.3.0', data: null, saved_bytes: 0, grants: ['log:events', 'storage:4096'], log: { now: 'events', asked: 'events' } });
      break;
    case 'content':
      one = installed({
        version: '1.1.0',
        data: null,
        saved_bytes: 120,
        grants: ['content:looks+panels+mfds+overlays', 'log:events', 'storage:4096', 'values:1'],
        log: { now: 'events', asked: 'events' },
        content: { looks: 1, panels: 1, mfds: 1, overlays: 1 },
      });
      break;
    case 'data':
      one = installed({ data: { used: 12 * MIB, limit: 50 * MIB, asked: 200 * MIB, state: 'damaged' } });
      break;
    case 'server':
    case 'noaddress':
      one = installed({ grants: ['data:209715200', 'log:events', 'secrets:token', 'sign_in', 'storage:65536', 'user_server'] });
      break;
    case 'no-keyring':
      state = 'needs_keyring';
      break;
    case 'keys-unreadable':
    case 'keys-nobodys':
      state = 'private_keys_unreadable';
      break;
    case 'keys-not-opened':
      state = 'private_keys_not_opened';
      break;
    case 'blocklist':
      state = 'stop_list_unreadable';
      break;
    case 'list':
      state = 'installed_list_unreadable';
      break;
    default:
      if (scenario in STATE_TEXT) state = scenario;
  }
  const back = state === 'needs_keyring' || state === 'private_keys_not_opened' ? structuredClone(keys) : undefined;
  if (state === 'needs_keyring') gone('no_keyring', state);
  if (state === 'private_keys_unreadable') gone('unreadable', state);
  keys.nobodys_data = scenario === 'keys-nobodys';
  if (state === 'private_keys_not_opened') gone('not_opened', state);
  if (state === 'private_key_gone') keys.keys = [];
  packages.stop_list_damaged = state === 'stop_list_unreadable';
  packages.list_unreadable = state === 'installed_list_unreadable';
  const rows = [row(1, one, state), row(2, two)];
  if (scenario === 'content') rows[0]!.options!.push({ key: 'from_zero', label: 'Start at zero', help: 'Off: it goes on from the number it had.', on: false, own: true });
  if (scenario === 'twins') rows.forEach((r, n) => (r.name = `${NAMES[0]} (${n + 1})`));
  if (scenario === 'update') rows[0]!.name = 'Event counter';
  const no_answer = scenario === 'noanswer';
  const sign_in_ends = scenario === 'refused' || scenario === 'failed' ? scenario : undefined;
  if (scenario === 'noaddress') Object.assign(rows[0]!.package!, { signed_in: false, needs_address: true });
  if (scenario === 'signedout' || no_answer || sign_in_ends) rows[0]!.package!.signed_in = false;
  if (scenario === 'store') for (const r of rows) r.state = { state: 'unavailable', why: 'store_build', provider: null };
  for (const k of [keys, back]) if (k?.state === 'ok') rows.forEach((r, n) => r.package!.installed && k.plugins.push({ slot: r.id, own_id: n ? 'org.example.bridge' : 'com.example.logcounter', key_id: KEY, installed: true, address: scenario === 'server' && !n ? 'codex.example.org' : null }));
  const base = (scenario === 'empty' ? newMaker : undefined) ?? review ?? samples.review;
  const file: T.PluginReview = scenario === 'update' ? { ...base, id: rows[0]!.id, name: NAMES[0]!, version: '1.1.0', previous: '1.0.0', levels: [], dropped: ['data'], lines: base.lines.map((l, i) => ({ ...l, more: i === 0 })) } : { ...base, id: rows[one ? 1 : 0]!.id, name: base.name };
  if (scenario === 'update' && file.private) file.private = { ...file.private, own_id: 'com.example.logcounter', previous_name: rows[0]!.name };
  if (scenario === 'noaddress')
    file.lines = [
      ...file.lines.filter((l) => l.kind !== 'net' && l.kind !== 'sign_in'),
      { kind: 'user_server', text: USER_SERVER_TEXT, more: true },
      { kind: 'sign_in', text: 'Sign-in: this plugin can open your browser at the server whose address you enter when you press Connect, and keep the sign-in it gets on this PC.', more: true },
    ];
  const sample = pluginSample();
  if (sample) {
    const update = scenario === 'update';
    // An update: a changed theme, a widget as it was, and an overlay template that goes away.
    file.content = update ? sample.review.map((c) => (c.kind === 'panels' ? { ...c, change: 'same', document: null } : c.kind === 'overlays' ? { ...c, change: 'gone', document: null } : { ...c, change: 'changed' })) : sample.review;
    file.name = NAMES[0]!;
    if (file.private)
      file.private = {
        ...file.private,
        own_id: 'com.example.logcounter',
        options: [
          { label: 'Count jumps too', help: 'Off: only events.', change: update ? 'changed' : 'new' },
          ...(update ? [{ label: 'Count deaths', help: null, change: 'same' }, { label: 'Count landings', help: null, change: 'gone' }] : []),
        ],
      };
    samples = { ...samples, values: sample.values };
    file.lines = [
      { kind: 'storage', text: 'Saved data: this plugin can keep up to 4 KiB on this PC, also between runs.', more: true },
      { kind: 'values', text: 'Live values: this plugin can show 1 value of its own in your cockpit windows on this PC.', more: true },
      { kind: 'content', text: 'Cockpit content: 1 theme, 1 widget, 1 layout and 1 overlay template for the designer. They are data that StarOrg Codex draws. An overlay template is only shown once you make an overlay of your own from it.', more: true },
      { kind: 'options', text: 'Options: 1 switch of its own on its page. It is off until you turn it on.', more: true },
      { kind: 'links', text: 'Link: a website or another app can hand this plugin "\u2068Add to the count\u2069" (`add`) with `count` (a number from 1 to 99). You are asked each time and see what it says.', more: true },
      { kind: 'links', text: 'Link: a website or another app can ask to show this plugin\'s page in StarOrg Codex ("\u2068Show the counter\u2069", `show`). You are asked first.', more: true },
      { kind: 'opens', text: 'Button: "\u2068Where to mine\u2069" on this plugin\'s page shows Mining in StarOrg Codex when you press it.', more: true },
    ];
  }
  const names = { [rows[0]!.id]: NAMES[0]! };
  return { ...samples, names, no_answer, sign_in_ends, keys_back: back, list: { ...samples.list, plugins: rows, packages }, review: file, keys: scenario === 'store' ? undefined : keys, kept: scenario === 'keys' ? { items: [{ id: rows[0]!.id, bytes: 3 * MIB }] } : { items: [] } };
}
