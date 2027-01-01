// The Plugins list (docs/plans/specs/v2-plugin-host.md, section 10): the state-to-text map over
// the Rust samples (the real host over the mock's scripted plugins), the two confirms, the
// grants in plain words, and the in-browser mock's rules. Synthetic values only. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { optionsSummary, settingsBehind, auditKindText, DUMPERS_PLUGIN, groupedTree, partyOf, pluginGroups, pluginParents, pluginsSummary, cardShown, chipOf, grantText, holdsText, MCP_PLUGIN, MCP_ROW, offProvider, pauseConfirm, pluginAbsent, providerConfirm, refsText, sentence, SESSION_ONLY_TEXT, stateLine } from '../src/lib/plugins.ts';
import { pluginOfSection } from '../src/lib/settings.ts';
import { createPluginsMock, pluginsMockFor } from '../src/lib/contract/mock-plugins.ts';
import type { PluginInfo, PluginList } from '../src/lib/contract/plugins.ts';

const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));
const list: PluginList = samples.plugins_list;
const row = (l: PluginList, id: string): PluginInfo => l.plugins.find((p) => p.id === id)!;

test('chips: every state has a word, never colour alone', () => {
  assert.deepEqual(chipOf(row(list, 'tools.starorg.mcp')), { label: 'Off', tone: 'muted' });
  assert.deepEqual(chipOf(row(list, 'com.example.clock')), { label: 'On', tone: 'success' });
  assert.equal(chipOf(row(list, 'tools.starorg.telemetry')).label, 'Waiting');
  assert.equal(chipOf(row(list, 'com.example.overlay')).label, 'Stopped');
  assert.equal(chipOf(row(list, 'com.example.lights')).label, 'Not in this version');
});

test('state lines follow the spec table', () => {
  const t = stateLine(row(list, 'tools.starorg.telemetry'), list);
  assert.equal(t.text, 'Pick a channel.');
  assert.deepEqual(t.link, { anchor: 'telemetry', label: 'Open Live telemetry settings' });
  const b = stateLine(row(list, 'tools.starorg.bridge'), list);
  assert.equal(b.text, 'Waiting for Live telemetry: pick a channel.');
  assert.deepEqual(b.link, { anchor: 'telemetry', label: 'Open Live telemetry settings' });
  assert.equal(stateLine(row(list, 'tools.starorg.mcp'), list).text, null);
  assert.equal(stateLine(row(list, 'com.example.clock'), list).text, 'Ticking');
  const f = stateLine(row(list, 'com.example.overlay'), list);
  assert.equal(f.text, 'Stopped after an error: the example page could not open its window.');
  assert.ok(f.retry);
  assert.equal(stateLine(row(list, 'com.example.lights'), list).text, 'This build does not include it.');
  // A provider that is off, and one in the Store build.
  const off: PluginInfo = { ...row(list, 'tools.starorg.bridge'), state: { state: 'waiting', cause: { kind: 'provider', id: 'tools.starorg.telemetry', name: 'Live telemetry', state: 'off', reason: null } } };
  assert.equal(stateLine(off, list).text, 'Waiting for Live telemetry, which is off.');
  const store: PluginInfo = { ...row(list, 'com.example.lights'), state: { state: 'unavailable', why: 'store_build', provider: null } };
  assert.equal(stateLine(store, list).text, 'Not in the Microsoft Store version.');
  const own: PluginInfo = { ...row(list, 'tools.starorg.bridge'), state: { state: 'waiting', cause: { kind: 'own', reason: { code: 'port_in_use', text: 'Port 8765 is in use.', fix: 'telemetry-bridge' } } } };
  assert.deepEqual(stateLine(own, list), { text: 'Port 8765 is in use.', link: { anchor: 'telemetry-bridge', label: 'Open Telemetry bridge settings' }, retry: false });
  assert.equal(SESSION_ONLY_TEXT, 'Off again at every start of the app.');
  assert.ok(row(list, 'tools.starorg.mcp').session_only);
});

test('sentences and lists', () => {
  assert.equal(sentence('pick a channel'), 'Pick a channel.');
  assert.equal(sentence('Port 8765 is in use.'), 'Port 8765 is in use.');
  assert.equal(refsText('Needs', row(list, 'tools.starorg.bridge').requires), 'Needs: Live telemetry');
  assert.equal(refsText('Used by', row(list, 'tools.starorg.telemetry').used_by), 'Used by: Telemetry bridge');
  assert.equal(refsText('Needs', []), null);
});

test('the pause confirm carries the provider note; the provider confirm names the setup', () => {
  const t = row(list, 'tools.starorg.telemetry');
  const c = pauseConfirm(t, samples.plugin_set_enabled_needs_confirm.pauses);
  assert.equal(c.title, 'Turn off Live telemetry?');
  assert.deepEqual(c.lines, [
    'This also pauses: Telemetry bridge.',
    'Paused plugins keep their switches and start again when Live telemetry is back on.',
    'The telemetry line is removed from USER.cfg.',
  ]);
  assert.equal(c.confirm, 'Turn off');
  // A provider with no note adds nothing.
  assert.equal(pauseConfirm(row(list, 'com.example.clock'), [{ id: 'com.example.panel', name: 'Example panel' }]).lines.length, 2);
  const p = providerConfirm(row(list, 'tools.starorg.bridge'), t);
  assert.equal(p.title, 'Telemetry bridge needs Live telemetry');
  assert.equal(p.lines[0], "Live telemetry is off. Setting it up takes a game channel and adds one line to that channel's USER.cfg.");
  assert.equal(p.confirm, 'Open Live telemetry setup');
});

test('grants and holds in plain words', () => {
  const t = row(list, 'tools.starorg.telemetry');
  assert.ok(t.grants.length > 0);
  for (const g of t.grants) assert.ok(!grantText(g).includes(':') || g.capability === 'signal_sources', grantText(g));
  assert.equal(grantText({ capability: 'trusted', scope: 'user-cfg', origin: 'implicit', in_use: false }), "adds and removes its own lines in a channel's USER.cfg");
  assert.equal(holdsText(row(list, 'com.example.panel'), list), 'Keeps Example clock running with its screen closed.');
  assert.equal(holdsText(row(list, 'tools.starorg.mcp'), list), null);
  assert.equal(auditKindText('denied'), 'Refused');
});

test('the card is hidden with no row and no error', () => {
  assert.ok(cardShown(list));
  assert.ok(!cardShown(pluginsMockFor('none', list)));
  assert.ok(cardShown(pluginsMockFor('error', list)));
  assert.ok(!cardShown(null));
});

test('the in-browser mock keeps the host rules in small', () => {
  const m = createPluginsMock(pluginsMockFor(null, list), samples.plugins_audit);
  const h = m.handlers;
  assert.equal(h.plugin_set_enabled({ req: { id: 'tools.starorg.telemetry', enabled: true } }).outcome, 'needs_setup');
  assert.equal(h.plugin_set_enabled({ req: { id: 'com.example.lights', enabled: true } }).outcome, 'refused');
  const ask = h.plugin_set_enabled({ req: { id: 'com.example.clock', enabled: false } });
  assert.equal(ask.outcome, 'needs_confirm');
  assert.deepEqual(ask.pauses.map((p) => p.id), ['com.example.panel']);
  const done = h.plugin_set_enabled({ req: { id: 'com.example.clock', enabled: false, confirm: true } });
  const panel = row(done.list, 'com.example.panel');
  assert.ok(panel.enabled);
  assert.equal(offProvider(panel, done.list)?.id, 'com.example.clock');
  const on = h.plugin_set_enabled({ req: { id: 'tools.starorg.mcp', enabled: true } });
  assert.equal(row(on.list, 'tools.starorg.mcp').state.state, 'running');
});

test('the MCP server has one place: its settings are on its own page', () => {
  const mcp = list.plugins.find((p) => p.id === MCP_PLUGIN)!;
  assert.equal(mcp.setup, MCP_ROW);
  assert.equal(pluginOfSection(MCP_ROW), MCP_PLUGIN);
});

test('options: the closed section says how many are on, and the mock keeps a change', () => {
  assert.equal(optionsSummary([{ on: false }, { on: false }]), 'All off');
  assert.equal(optionsSummary([{ on: true }, { on: false }]), '1 of 2 on');
  assert.equal(optionsSummary([{ on: true }, { on: true }]), 'All on');
  assert.equal(optionsSummary([{ on: true }]), 'On');
  assert.equal(optionsSummary([{ on: true }, { on: false, choices: ['Off', '2 km'] }]), 'On', 'a choice is not counted');
  // Choices only (no switch): nothing to count, so no summary rather than "All off".
  assert.equal(optionsSummary([{ on: false, choices: ['Off', '2 km'] }]), '');
  assert.equal(optionsSummary([]), '');
  const m = createPluginsMock(structuredClone(list), undefined);
  const panel = (l: PluginList) => l.plugins.find((p) => p.id === 'com.example.panel')!;
  assert.deepEqual(panel(m.handlers.plugins_list()).options.map((o) => [o.key, o.on]), [['compact', false], ['seconds', true]]);
  const after = m.handlers.plugin_set_option({ req: { id: 'com.example.panel', key: 'compact', on: true } });
  assert.ok(panel(after).options.find((o) => o.key === 'compact')!.on);
  assert.throws(() => m.handlers.plugin_set_option({ req: { id: 'com.example.panel', key: 'nope', on: true } }));
  // A choice: Navigation's stop distance, 2 km until picked, only its own values.
  const nav = (l: PluginList) => l.plugins.find((p) => p.id === 'tools.starorg.nav')?.options.find((o) => o.key === 'arrive');
  const arrive = nav(m.handlers.plugins_list());
  assert.deepEqual([arrive?.choices, arrive?.value, arrive?.on], [['Off', '500 m', '1 km', '2 km', '5 km'], '2 km', false]);
  assert.equal(nav(m.handlers.plugin_set_option({ req: { id: 'tools.starorg.nav', key: 'arrive', on: false, value: 'Off' } }))?.value, 'Off');
  assert.throws(() => m.handlers.plugin_set_option({ req: { id: 'tools.starorg.nav', key: 'arrive', on: true } }), 'a switch value is no choice');
  const page = readFileSync(new URL('../src/components/settings/plugins/PluginOptions.svelte', import.meta.url), 'utf8');
  assert.match(page, /pluginSwitch\.setChoice\(p, o\.key, v\)/);
});

test("two groups: the app's own first, then other services and makers; an empty one is left out", () => {
  const gs = pluginGroups(list.plugins);
  assert.deepEqual(gs.map((g) => [g.party, g.title]), [['first', 'StarOrg'], ['third', 'Other services and makers']]);
  assert.ok(gs[1]!.rows.some((p) => p.id === DUMPERS_PLUGIN));
  assert.ok(gs[0]!.rows.every((p) => p.party === 'first'));
  // Every row once, in the host's order within its group; the rail walks them in this order.
  assert.equal(gs.flatMap((g) => g.rows).length, list.plugins.length);
  const ids: string[] = [];
  const walk = (ns: ReturnType<typeof groupedTree>) => ns.forEach((n) => (ids.push(n.plugin.id), walk(n.kids)));
  walk(groupedTree(list.plugins));
  assert.deepEqual(ids, gs.flatMap((g) => { const o: string[] = []; const w = (ns: typeof g.tree) => ns.forEach((n) => (o.push(n.plugin.id), w(n.kids))); w(g.tree); return o; }));
  assert.equal(ids.length, list.plugins.length);
  // Each group counts its own; the whole list's count is unchanged.
  assert.match(pluginsSummary(gs[1]!.rows), /^\d+ of \d+ plugins on$/);
  // Only the app's own: one group, no empty heading.
  assert.deepEqual(pluginGroups(list.plugins.filter((p) => partyOf(p) === 'first')).map((g) => g.party), ['first']);
  assert.deepEqual(pluginGroups([]), []);
});

test("a row without a party (an older sample) is the app's own; a third-party plugin sits at the top of its group", () => {
  const old = { ...row(list, 'tools.starorg.mcp') };
  delete old.party;
  assert.equal(partyOf(old), 'first');
  // Needs a first-party plugin: in its own group it has no parent, and nothing to open above it.
  const dep: PluginInfo = { ...row(list, 'tools.starorg.bridge'), id: 'com.example.maker', name: 'Maker lights', party: 'third' };
  const rows = [...list.plugins, dep];
  assert.ok(groupedTree(rows).some((n) => n.plugin.id === 'com.example.maker'));
  assert.deepEqual(pluginParents(groupedTree(rows), 'com.example.maker'), []);
  assert.deepEqual(pluginParents(groupedTree(rows), 'tools.starorg.bridge'), ['tools.starorg.telemetry']);
});

test('Dumper\'s Repo follows network.dumpers in the in-browser mock', () => {
  let on = false;
  const m = createPluginsMock(list, undefined, { telemetryRuns: false, dumpers: { get: () => on, set: (v) => void (on = v) } });
  assert.equal(row(m.handlers.plugins_list(), DUMPERS_PLUGIN).enabled, false);
  m.handlers.plugin_set_enabled({ req: { id: DUMPERS_PLUGIN, enabled: true, confirm: false } });
  assert.ok(on);
  assert.equal(row(m.handlers.plugins_list(), DUMPERS_PLUGIN).state.state, 'running');
  on = false;
  assert.equal(row(m.handlers.plugins_list(), DUMPERS_PLUGIN).enabled, false);
  assert.equal(pluginOfSection('dumpers-upload'), DUMPERS_PLUGIN);
});

test('a plugins event that moves Dumper\'s Repo away from the settings copy reloads the settings, so a later save cannot write the old switch back', () => {
  const withDumpers = (enabled: boolean): PluginList => ({ ...list, plugins: list.plugins.map((p) => (p.id === DUMPERS_PLUGIN ? { ...p, enabled } : p)) });
  const settings = (dumpers: boolean) => ({ network: { dumpers } });
  assert.equal(settingsBehind(withDumpers(false), settings(true)), true, 'turned off by the host: the copy still says on');
  assert.equal(settingsBehind(withDumpers(true), settings(false)), true);
  assert.equal(settingsBehind(withDumpers(true), settings(true)), false);
  assert.equal(settingsBehind(withDumpers(false), settings(false)), false);
  assert.equal(settingsBehind(null, settings(true)), false, 'no list: nothing to compare');
  assert.equal(settingsBehind(withDumpers(true), null), false, 'no copy yet: nothing to reload');
  assert.equal(settingsBehind({ ...list, plugins: list.plugins.filter((p) => p.id !== DUMPERS_PLUGIN) }, settings(true)), false, 'no row');
  // The one place: every list taken (event or a switch's answer) is checked.
  const store = readFileSync(new URL('../src/lib/stores/plugins.svelte.ts', import.meta.url), 'utf8');
  assert.match(store, /take\(l: PluginList\): void \{[\s\S]*?if \(settingsBehind\(l, app\.settings\)\) void app\.loadSettings\(\);/);
});

test('sandboxed plugins in the mock: absent by default; a review is answered once, and an uninstall asks what happens to the data', () => {
  const plain = createPluginsMock(list, undefined);
  assert.equal(plain.handlers.plugins_list().packages, undefined);
  assert.throws(() => plain.handlers.plugin_review_file(), { code: 'invalid' });
  assert.throws(() => plain.handlers.plugins_repair_stop_list(), { message: 'not available in this version of the app' });

  const packages = { list: samples.plugins_list_packages, review: samples.plugin_review, update: samples.plugin_review_update, kept: samples.plugins_kept_data };
  const m = createPluginsMock(list, undefined, { telemetryRuns: false, packages });
  const installed = (id: string) => row(m.handlers.plugins_list(), id).package!.installed;
  assert.equal(m.handlers.plugins_list().packages!.stop_list_damaged, false);
  assert.throws(() => m.handlers.plugins_repair_stop_list(), { code: 'invalid' }, 'only a damaged list');
  const review = m.handlers.plugin_review_file()!;
  assert.equal(installed(review.id), null);
  assert.throws(() => m.handlers.plugin_install({ req: { ticket: review.ticket } }), { code: 'needs-decision' });
  assert.throws(() => m.handlers.plugin_install({ req: { ticket: review.ticket, log: 'off' } }), { code: 'stale' }, 'used up');
  m.handlers.plugin_install({ req: { ticket: m.handlers.plugin_review_file()!.ticket, log: 'events' } });
  assert.equal(installed(review.id)!.log!.now, 'events');

  const feed = 'com.example.feed';
  const update = m.handlers.plugin_review_index({ req: { id: feed } });
  m.handlers.plugin_install({ req: { ticket: update.ticket } });
  assert.equal(installed(feed)!.version, update.version);
  assert.equal(installed(feed)!.update, null);
  m.handlers.plugin_set_data_limit({ req: { id: feed, bytes: 1 } });
  assert.equal(installed(feed)!.data!.limit, installed(feed)!.data!.used, 'never below what is used');
  const before = m.handlers.plugins_kept_data().items.length;
  const saved = installed(feed)!.saved_bytes;
  assert.ok(saved > installed(feed)!.data!.used, 'the database and the rest');
  m.handlers.plugin_uninstall({ req: { id: feed, saved: 'keep' } });
  assert.equal(installed(feed), null);
  assert.equal(m.handlers.plugins_kept_data().items.length, before + 1);
  assert.equal(m.handlers.plugins_kept_data().items.find((x) => x.id === feed)!.bytes, saved);
  assert.equal(m.handlers.plugin_delete_kept({ req: { id: feed } }).items.length, before);
});

test('Connect and Disconnect in the mock: only a running plugin that signs in, and an uninstall ends it', () => {
  const plain = createPluginsMock(list, undefined);
  assert.throws(() => plain.handlers.plugin_sign_in({ req: { id: 'com.example.feed' } }), { code: 'invalid' });
  const packages = { list: structuredClone(samples.plugins_list_packages), review: samples.plugin_review, update: samples.plugin_review_update, kept: samples.plugins_kept_data };
  const id = 'com.example.feed';
  const feed = packages.list.plugins.find((p: { id: string }) => p.id === id)!;
  const m = createPluginsMock(list, undefined, { telemetryRuns: false, packages }).handlers;
  const signedIn = () => row(m.plugins_list(), id).package!.signed_in;
  assert.equal(signedIn(), false);
  assert.throws(() => m.plugin_sign_in({ req: { id } }), { code: 'invalid' }, 'it does not ask for a sign-in');

  feed.package!.installed!.grants.push('sign_in');
  feed.enabled = true;
  const own = createPluginsMock(list, undefined, { telemetryRuns: false, packages }).handlers;
  const now = () => row(own.plugins_list(), id).package!.signed_in;
  own.plugin_sign_in({ req: { id } });
  assert.equal(now(), true);
  own.plugin_sign_out({ req: { id } });
  assert.equal(now(), false);
  own.plugin_sign_in({ req: { id } });
  own.plugin_uninstall({ req: { id, saved: 'keep' } });
  assert.equal(now(), false, 'a sign-in is no saved data');
});

test('private keys in the mock: refused without sandboxed plugins; a key is added by its line and leaves with what it signed', () => {
  const plain = createPluginsMock(list, undefined);
  assert.throws(() => plain.handlers.private_keys(), { message: 'not available in this version of the app' });
  const packages = {
    list: samples.plugins_list_packages,
    review: samples.plugin_review,
    update: samples.plugin_review_update,
    kept: samples.plugins_kept_data,
    keys: samples.private_keys,
  };
  const m = createPluginsMock(list, undefined, { telemetryRuns: false, packages }).handlers;
  const keys = m.private_keys();
  assert.equal(keys.state, 'ok');
  assert.equal(keys.plugins[0].key_id, keys.keys[0].key_id);
  // Made up: "Ed", the 8 bytes of the id, 32 of the key.
  const line = Buffer.from([0x45, 0x64, 1, 2, 3, 4, 5, 6, 7, 8, ...Array(32).fill(9)]).toString('base64');
  assert.throws(() => m.private_key_add({ req: { key: 'no key', label: 'x' } }), { code: 'invalid' });
  assert.throws(() => m.private_key_add({ req: { key: line, label: ' ' } }), { code: 'invalid' });
  m.private_key_add({ req: { key: `untrusted comment: made up\n${line}\n`, label: 'second' } });
  assert.equal(m.private_keys().keys[1].key_id, '0807060504030201');
  m.private_key_remove({ req: { key_id: keys.keys[0].key_id, saved: 'keep' } });
  assert.deepEqual(m.private_keys().keys.map((k) => k.label), ['second']);
  assert.equal(m.private_keys().plugins[0].installed, false);
  assert.throws(() => m.private_keys_start_anew({ req: { saved: 'keep' } }), { code: 'invalid' }, 'only a list that does not read');
  // The private review is boxed twice: its standing, and the louder line when there is one.
  const own = samples.plugin_review_private;
  assert.deepEqual([own.origin, own.standing, own.private.label], ['private', 'private', keys.keys[0].label]);
});

test('a read list without the row says the plugin is not here; a missing or broken list says nothing', () => {
  const id = 'tools.starorg.bridge';
  const without: PluginList = { ...list, plugins: list.plugins.filter((p) => p.id !== id) };
  assert.equal(pluginAbsent(list, id), false);
  assert.equal(pluginAbsent(without, id), true);
  assert.equal(pluginAbsent(null, id), false);
  assert.equal(pluginAbsent({ ...without, plugins: [], error: 'The plugins could not be started.' }, id), false);
});
