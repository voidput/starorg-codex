/** Sandboxed plugins' pages: the words (lib/pluginPackages.ts) and the mock behind them. */
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { KEEP_NOBODYS, KNOWN_STATES, MAX_KEY_LABEL, addressToSave, asksAddress, codeParts, connectHint, droppedText, givenText, isSecretKey, limitChoices, logLevels, needsUser, originText, packagesHere, privateHere, privateOf, rowName, shortHash, signInText, signedBy, stateHelp, warnings, withMaker } from '../src/lib/pluginPackages.ts';
import { groupedTree, isEmptySlot, pluginGroups, pluginMark, pluginsSummary } from '../src/lib/plugins.ts';
import { SETTINGS_CATEGORIES, searchSettings } from '../src/lib/settings.ts';
import { createPluginsMock, pluginsMockFor } from '../src/lib/contract/mock-plugins.ts';
import { STATE_TEXT, USER_SERVER_TEXT, privateScenario } from '../src/lib/contract/mock-private-plugins.ts';

const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));
const rust = readFileSync(new URL('../../crates/starorg-plugin-host/src/sandbox/package_state.rs', import.meta.url), 'utf8');
const base = { list: samples.plugins_list_packages, review: samples.plugin_review, update: samples.plugin_review_update, kept: samples.plugins_kept_data, keys: samples.private_keys };
const mock = (scenario: string) =>
  createPluginsMock(pluginsMockFor('private', samples.plugins_list), undefined, { telemetryRuns: false, packages: privateScenario(structuredClone(base), samples.plugin_review_private, scenario, samples.plugin_review_new_maker) }).handlers;
const ONE = 'tools.starorg.private1';
const size = (n: number) => `${n} bytes`;

/** Every code of the host: the arms of the two `code()` functions. */
const codes = [...rust.matchAll(/fn code\(self\)[\s\S]*?\n {4}\}/g)].flatMap((f) => [...f[0].matchAll(/=> "([a-z_]+)"/g)].map((m) => m[1]!));

test('every state of the host has words for what to do, and the mock can show it', () => {
  assert.ok(codes.length >= 21, String(codes.length));
  for (const c of codes) {
    if (c === 'ready') continue;
    assert.ok(KNOWN_STATES.includes(c), `no help for ${c}`);
    assert.ok(c in STATE_TEXT, `the mock does not know ${c}`);
    assert.match(stateHelp(c)!.text, /[.]$/);
  }
  assert.deepEqual(KNOWN_STATES.filter((c) => !codes.includes(c)), [], 'words for a state the host does not have');
  assert.equal(stateHelp('ready'), null);
  // A newer backend's.
  assert.ok(stateHelp('something_new')!.text);
  assert.ok(!needsUser('ready') && !needsUser('changing') && needsUser('something_new'));
  // The fixed texts of the mock are the host's own.
  const flat = rust.replace(/\\\n\s*/g, '');
  for (const c of codes) if (!/^(ready|blocked_by_starorg|older_than_published|needs_newer_app)$/.test(c)) assert.ok(flat.includes(`"${STATE_TEXT[c]}"`), `${c}: ${STATE_TEXT[c]}`);
});

test('a grant is said in words, from what was given', () => {
  assert.match(givenText('log:events', size)!, /what happens in your game/);
  assert.match(givenText('log:redacted', size)!, /other players' names/);
  assert.equal(givenText('net:api.example.org/v1/', size), 'send to and read from api.example.org/v1/');
  assert.match(givenText('storage:65536', size)!, /65536 bytes/);
  assert.match(givenText('content:looks+panels', size)!, /themes, widgets/);
  // One it does not know is shown as it is, never left out.
  assert.equal(givenText('future:thing', size), 'future:thing');
  assert.equal(droppedText(['log', 'future']), "the game's log, future");
  const i = { ...samples.plugins_list_packages.plugins[2].package.installed };
  assert.equal(originText(i), 'From a file. Not published');
  assert.equal(warnings(i).length, 2);
  assert.deepEqual(warnings({ ...i, origin: 'private', yanked: false }), [], 'no list has a private plugin: that is no warning');
});

test('levels and limits never go above what the package asked for', () => {
  assert.deepEqual(logLevels('redacted'), ['off', 'events', 'redacted']);
  assert.deepEqual(logLevels('events'), ['off', 'events']);
  const M = 1024 * 1024;
  const d = { used: 12 * M, limit: 50 * M, asked: 200 * M, state: 'ok' as const };
  assert.deepEqual(limitChoices(d).map((n) => n / M), [50, 100, 200]);
  assert.ok(limitChoices({ ...d, limit: 7 * M }).includes(7 * M), 'the one that is set is always there');
  assert.deepEqual(limitChoices({ ...d, limit: 0, asked: 0 }), []);
});

test('a private key is never taken for a public one', () => {
  const secret = 'untrusted comment: rsign encrypted secret key\nmade up\n';
  assert.ok(isSecretKey(secret));
  assert.ok(isSecretKey(`\n${Buffer.from(secret).toString('base64')}\n`));
  const pub = `untrusted comment: minisign public key: 0011\nRW${'Q'.repeat(54)}\n`;
  assert.ok(!isSecretKey(pub) && !isSecretKey(Buffer.from(pub).toString('base64')) && !isSecretKey('RWQ'));
  // The wrapped file the signing command writes is taken.
  const m = mock('empty');
  m.private_key_add({ req: { key: Buffer.from(pub).toString('base64'), label: 'mine' } });
  assert.equal(m.private_keys().keys.length, 1);
});

test('text in back quotes is code', () => {
  assert.deepEqual(codeParts('to `api.example.org`, only'), [{ text: 'to ', code: false }, { text: 'api.example.org', code: true }, { text: ', only', code: false }]);
  assert.equal(shortHash('ab'.repeat(32)), 'abababababab');
});

test('private rows: a group of their own, an empty place is no plugin', () => {
  const none = mock('keys').plugins_list();
  assert.ok(privateHere(none.plugins) && packagesHere(none));
  assert.ok(none.plugins.filter((p) => p.id.startsWith('tools.starorg.private')).every(isEmptySlot));
  assert.ok(!pluginGroups(none.plugins).some((g) => g.party === 'private'));
  assert.ok(!groupedTree(none.plugins).some((n) => n.plugin.id === ONE));
  const one = mock('on').plugins_list();
  const g = pluginGroups(one.plugins).at(-1)!;
  assert.deepEqual([g.party, g.title, g.rows.map((p) => p.id)], ['private', 'Plugins from a file', [ONE]]);
  assert.equal(pluginsSummary(g.rows), '1 of 1 plugins on');
  assert.equal(pluginMark(none.plugins.find((p) => p.id === ONE)!, none.plugins).words, 'not installed');
  // Every build so far, and a build that takes none.
  assert.ok(!privateHere(samples.plugins_list.plugins) && !packagesHere(samples.plugins_list) && !packagesHere(null));
  assert.ok(!privateHere(mock('store').plugins_list().plugins));
  assert.throws(() => mock('store').private_keys(), { code: 'invalid' }, 'a build that takes none answers nothing about keys');
});

test('a new maker comes on the list with their first plugin', () => {
  const m = mock('empty');
  const r = m.plugin_review_file()!;
  assert.match(r.private!.new_maker!, /^([0-9a-f]{4} ){15}[0-9a-f]{4}$/);
  assert.match(r.standing_text, /first one from this maker/);
  assert.equal(m.private_keys().keys.length, 0, 'looking at a file trusts nobody');
  m.plugin_install({ req: { ticket: r.ticket, log: 'events' } });
  assert.deepEqual(m.private_keys().keys.map((k) => k.label), [r.private!.own_id]);
  assert.equal(mock('keys').plugin_review_file()!.private!.new_maker, undefined, 'a known one is not new');
});

test('the search finds plugins from a file only where there are some', () => {
  for (const q of ['install a plugin from a file', 'starorg extension', 'trust']) assert.ok(searchSettings(q, false, false, true).hits.some((e) => e.id === 'private-plugins'), q);
  assert.ok(!searchSettings('private plugin', true, true).hits.some((e) => e.id === 'private-plugins'));
  assert.ok(searchSettings('signing key', false, false, true).hits.some((e) => e.id === 'private-plugins'));
});

test('the mock: install, uninstall, remove a key, repair', () => {
  const m = mock('keys');
  const r = m.plugin_review_file()!;
  assert.throws(() => m.plugin_install({ req: { ticket: r.ticket } }), { code: 'needs-decision' });
  const again = m.plugin_review_file()!;
  m.plugin_install({ req: { ticket: again.ticket, log: 'events' } });
  assert.equal(signedBy(m.private_keys(), '00112233445566FF'), 1);
  assert.deepEqual(privateOf(m.private_keys(), ONE), { label: 'my key', own_id: 'org.example.bridge', address: null });
  // Called by its own name while it is there, as the review said.
  const called = () => m.plugins_list().plugins.find((p) => p.id === ONE)!.name;
  assert.deepEqual([r.name, called()], ['Example bridge', 'Example bridge']);
  m.plugin_uninstall({ req: { id: ONE, saved: 'keep' } });
  assert.equal(called(), 'Private plugin 1');
  const on = mock('on');
  const l = on.private_key_remove({ req: { key_id: '00112233445566FF', saved: 'keep' } });
  assert.ok(l.plugins.filter((p) => p.package).every((p) => !p.package!.installed));
  assert.equal(on.plugins_kept_data().items.length, 1);
  const b = mock('blocklist');
  assert.equal(b.plugins_repair_stop_list().packages!.stop_list_damaged, false);
  assert.throws(() => b.plugins_repair_stop_list(), { code: 'invalid' });
  const k = mock('keys-unreadable');
  assert.equal(k.private_keys_start_anew({ req: { saved: 'delete' } }).plugins.find((p) => p.id === ONE)!.package!.installed, null);
  assert.equal(k.private_keys().state, 'ok');
  assert.equal(mock('list').plugins_remove_all().packages!.list_unreadable, false);
});

test('a name of a plugin from a file has its maker beside it', () => {
  assert.equal(withMaker('Log counter', 'my key'), 'Log counter (my key)');
  assert.equal(withMaker('Live telemetry', null), 'Live telemetry');
  const twins = mock('twins').plugins_list().plugins.filter((p) => p.id.startsWith('tools.starorg.private'));
  assert.deepEqual(twins.map((p) => p.name), ['Log counter (1)', 'Log counter (2)']);
  const r = mock('update').plugin_review_file()!;
  assert.deepEqual([r.name, r.private!.previous_name], ['Log counter', 'Event counter']);
});

test('no plugin from a file is called like a part of the app', () => {
  const read = (f: string) => readFileSync(new URL(f, import.meta.url), 'utf8');
  const host = read('../src-tauri/src/plugins/sandbox/private.rs');
  const list = /APP_PARTS: \[&str; \d+\] = \[([^]*?)\];/.exec(host)![1]!;
  const known = new Set([...list.matchAll(/"([^"]+)"/g)].map((m) => m[1]));
  const nav = [...read('../src/lib/nav.ts').matchAll(/\b(?:label|title): '([^']+)'/g)].map((m) => m[1]!);
  const settings = SETTINGS_CATEGORIES.flatMap((c) => [c.name, ...c.children.map((x) => x.label)]);
  assert.ok(nav.length > 30 && settings.length > 15);
  for (const name of [...nav, ...settings]) assert.ok(known.has(name), `APP_PARTS in private.rs misses "${name}"`);
});

test('the form takes a name for a key as long as the host does', () => {
  const host = readFileSync(new URL('../../crates/starorg-plugin-host/src/private.rs', import.meta.url), 'utf8');
  assert.equal(MAX_KEY_LABEL, Number(/const MAX_LABEL: usize = (\d+);/.exec(host)![1]));
  const page = readFileSync(new URL('../src/components/settings/plugins/PrivatePlugins.svelte', import.meta.url), 'utf8');
  assert.match(page, /id="private-key-label"[^>]*maxlength=\{MAX_KEY_LABEL\}/);
});

test('keys that can be taken away show without a row', () => {
  const keys = samples.private_keys;
  const none = { ...keys, keys: [], plugins: [] };
  // The host hides the empty rows then.
  assert.ok(privateHere([], keys) && privateHere([], { ...none, state: 'unreadable' }));
  assert.ok(!privateHere([], none) && !privateHere([], null));
  const kept = { ...samples.plugins_list, packages: { from_file: true, list_unreadable: false, stop_list_damaged: false } };
  assert.ok(packagesHere(kept), 'saved data of a removed plugin, and no row');
  assert.equal(rowName([], ONE), 'Private plugin 1');
  assert.equal(rowName([], 'com.example.x'), 'com.example.x');
});

test('the page says how a sign-in stands as the host does, and guesses nothing', () => {
  assert.equal(signInText('none'), null);
  assert.match(signInText('waiting')!, /in your browser/);
  assert.match(signInText('refused')!, /refused.*Connect/);
  assert.match(signInText('failed', true)!, /did not finish.*Sign in again/);
  const phase = (m: ReturnType<typeof mock>) => m.plugins_list().plugins.find((p) => p.id === ONE)!.package!.sign_in_phase;
  for (const [scenario, ends] of [['noanswer', 'waiting'], ['refused', 'refused'], ['failed', 'failed'], ['signedout', 'none']] as const) {
    const m = mock(scenario);
    assert.equal(phase(m), 'none');
    m.plugin_sign_in({ req: { id: ONE } });
    assert.equal(phase(m), ends);
    m.plugin_sign_out({ req: { id: ONE } });
    assert.equal(phase(m), 'none');
  }
  const page = readFileSync(new URL('../src/components/settings/plugins/PackagePluginPage.svelte', import.meta.url), 'utf8');
  assert.ok(!page.includes('setTimeout'), 'no clock of its own');
});

test('Try again asks the password store, and what waited for it runs', () => {
  for (const [scenario, state] of [['no-keyring', 'no_keyring'], ['keys-not-opened', 'not_opened']] as const) {
    const m = mock(scenario);
    assert.equal(m.private_keys().state, state);
    // Reading the list is no question to the store.
    assert.equal(m.private_keys().state, state);
    const l = m.private_keys_retry();
    assert.equal(l.plugins.find((p) => p.id === ONE)!.state.state, 'running');
    assert.equal(l.plugins.find((p) => p.id === ONE)!.package!.state, 'ready');
    assert.equal(m.private_keys().state, 'ok');
    assert.equal(signedBy(m.private_keys(), '00112233445566FF'), 1);
  }
  const damaged = mock('keys-unreadable');
  damaged.private_keys_retry();
  assert.equal(damaged.private_keys().state, 'unreadable');
  const page = readFileSync(new URL('../src/components/settings/plugins/PrivatePlugins.svelte', import.meta.url), 'utf8');
  assert.ok(page.includes('pluginsApi.retryPrivateKeys()') && !page.includes('pluginPackages.load()'));
});

test('data nobody owns is not promised back', () => {
  assert.equal(mock('keys-nobodys').private_keys().nobodys_data, true);
  assert.equal(mock('keys-unreadable').private_keys().nobodys_data, false);
  assert.match(KEEP_NOBODYS, /not given to any plugin/);
  assert.ok(!/there again/.test(KEEP_NOBODYS));
});

test('the address of the server: nothing signs in before there is one, and another one ends the sign-in', () => {
  const pkg = (m: ReturnType<typeof mock>) => m.plugins_list().plugins.find((p) => p.id === ONE)!.package!;
  const address = (m: ReturnType<typeof mock>) => privateOf(m.private_keys(), ONE).address;
  const set = (m: ReturnType<typeof mock>, a: string | null) => m.plugin_set_address({ req: { id: ONE, address: a } });
  const m = mock('noaddress');
  assert.ok(asksAddress(pkg(m).installed) && pkg(m).needs_address);
  assert.throws(() => m.plugin_sign_in({ req: { id: ONE } }), { code: 'invalid', message: /address of your server/ });
  for (const bad of ['', 'localhost', 'http://a.example.org', 'https://192.0.2.7/', 'https://a.example.org:8443', 'user-server.invalid']) assert.throws(() => set(m, bad), { code: 'invalid' }, bad);
  assert.ok(pkg(m).needs_address);
  set(m, 'https://Codex.example.org/welcome?code=1');
  assert.equal(address(m), 'codex.example.org');
  m.plugin_sign_in({ req: { id: ONE } });
  set(m, 'codex.example.org');
  assert.ok(pkg(m).signed_in, 'the same address changes nothing');
  // The list goes to every window: it says whether there is one, never which.
  const kept = address(m);
  assert.ok(kept && !JSON.stringify(m.plugins_list()).includes(kept));
  set(m, 'other.example.org');
  assert.deepEqual([pkg(m).signed_in, pkg(m).needs_address], [false, false]);
  set(m, null);
  assert.ok(pkg(m).needs_address && address(m) === null);
  const s = mock('server');
  assert.equal(address(s), 'codex.example.org');
  s.plugin_uninstall({ req: { id: ONE, saved: 'keep' } });
  assert.equal(address(s), null);
  // One whose maker named the host is asked for none.
  const on = mock('on');
  assert.ok(!asksAddress(pkg(on).installed) && !pkg(on).needs_address && !asksAddress(null));
  assert.throws(() => set(on, 'a.example.org'), { code: 'invalid' });
});

test('the page says what Connect waits for, the address first', () => {
  const on = { enabled: true, running: true, needs_address: false };
  assert.equal(connectHint(on), null);
  assert.match(connectHint({ ...on, needs_address: true })!, /address/);
  assert.match(connectHint({ enabled: false, running: false, needs_address: true })!, /address/);
  assert.match(connectHint({ ...on, enabled: false, running: false })!, /Turn the plugin on/);
  assert.match(connectHint({ ...on, running: false })!, /run first/);
  assert.equal(addressToSave('  ', null), null);
  assert.equal(addressToSave('a.example.org', 'a.example.org'), null);
  assert.equal(addressToSave(' https://a.example.org/x ', 'a.example.org'), 'https://a.example.org/x');
  assert.match(givenText('user_server', size)!, /server whose address you enter/);
  assert.match(droppedText(['user_server']), /address you enter/);
  const page = readFileSync(new URL('../src/components/settings/plugins/PackagePluginPage.svelte', import.meta.url), 'utf8');
  assert.ok(page.indexOf('data-address') < page.indexOf('Connect…'), 'above Connect');
  assert.match(page, /Whoever runs that server can read what this plugin sends/);
  // The words of the mock's review are the host's.
  const review = readFileSync(new URL('../../crates/starorg-plugin-host/src/review.rs', import.meta.url), 'utf8').replace(/\\\n\s*/g, '');
  assert.ok(review.includes(USER_SERVER_TEXT.replace('16 MiB', '{}')));
  const file = mock('noaddress').plugin_review_file()!;
  assert.ok(file.lines.some((l) => l.kind === 'user_server' && l.more) && !file.lines.some((l) => l.kind === 'net'));
});
