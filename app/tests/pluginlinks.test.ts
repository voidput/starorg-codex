/** Links for sandboxed plugins: the example link, the words, the watcher, and the mock behind the dialog. */
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { exampleLink, linksSummary, paramText, watchPluginLinks } from '../src/lib/pluginLinks.ts';
import { createPluginLinksMock } from '../src/lib/contract/mock-plugin-links.ts';
import type { PluginLink, PluginLinkPending } from '../src/lib/contract/pluginlinks.ts';

const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));
const src = (p: string) => readFileSync(new URL(`../src/${p}`, import.meta.url), 'utf8');
const link = (name: string, params: PluginLink['params'], opens_page = false): PluginLink => ({ name, label: name, opens_page, always: false, params });
const flush = () => new Promise((r) => setTimeout(r, 0));

test('the example link has every value and is one the app takes', () => {
  assert.equal(exampleLink('org.example.notes', link('show', [], true)), 'starorg-codex://plugin/org.example.notes/show');
  // src-tauri/src/pluginlink_tests.rs reads this query.
  const add = link('add', [
    { name: 'count', required: false, kind: { t: 'number', min: -5, max: 99.5 } },
    { name: 'kind', required: false, kind: { t: 'choice', choices: ['short', 'long'] } },
    { name: 'loud', required: false, kind: { t: 'bool' } },
    { name: 'note', required: true, kind: { t: 'text', max_length: 12 } },
  ]);
  assert.equal(exampleLink('org.example.notes', add), 'starorg-codex://plugin/org.example.notes/add?count=1&kind=short&loud=true&note=example');
  const one = (kind: PluginLink['params'][number]['kind']) => exampleLink('a.b', link('x', [{ name: 'v', required: true, kind }])).split('=')[1];
  assert.equal(one({ t: 'text', max_length: 3 }), 'exa');
  assert.equal(one({ t: 'number', min: 5, max: 9 }), '5');
  assert.equal(one({ t: 'number', min: -9, max: -5 }), '-9');
  assert.equal(one({ t: 'number', min: 0.25, max: 0.5 }), '0.25');
});

test('what a link takes, in words', () => {
  assert.equal(paramText({ name: 'a', required: true, kind: { t: 'text', max_length: 20 } }), 'text, at most 20 characters');
  assert.equal(paramText({ name: 'a', required: false, kind: { t: 'number', min: 0, max: 9 } }), 'a number from 0 to 9; may be left out');
  assert.equal(linksSummary(1, 2), '1 link, 2 buttons');
  assert.equal(linksSummary(0, 1), '1 button');
});

test('the watcher takes the waiting link, then each event, and nothing after the stop', async () => {
  const waiting: (PluginLinkPending | null)[] = [{ t: 'ignored' }, null, { t: 'page', id: 'a' }, { t: 'ignored' }];
  let fire = () => {};
  let stopped = 0;
  const got: PluginLinkPending[] = [];
  const stop = watchPluginLinks({ pending: async () => waiting.shift() ?? null, onPluginLink: async (cb) => ((fire = cb), () => void stopped++) }, (l) => got.push(l));
  await flush();
  assert.deepEqual(got, [{ t: 'ignored' }]);
  fire();
  await flush();
  fire();
  await flush();
  assert.deepEqual(got.at(-1), { t: 'page', id: 'a' });
  stop();
  fire();
  await flush();
  assert.equal(got.length, 2);
  assert.equal(stopped, 1);
});

const row = (grants: string[], state = 'ready') => [{ id: 'tools.starorg.private1', name: 'Private plugin 1', package: { state, installed: { grants } } }] as never;
const data = { ask: samples.plugin_link_pending, links: samples.plugin_links };
const ID = 'tools.starorg.private1';

test('the mock asks, takes "always" only for a link that opens the page, and takes it back', () => {
  const m = createPluginLinksMock(() => row(['links', 'opens']), data, 'ask');
  const h = m.handlers;
  const first = h.plugin_link_pending()!;
  assert.equal(first.t, 'ask');
  m.send('page');
  assert.deepEqual(h.plugin_link_pending(), first, 'one question at a time');
  const ticket = (first as { ticket: number }).ticket;
  assert.throws(() => h.plugin_link_answer({ req: { ticket, answer: 'always' } }), { code: 'invalid' });
  assert.deepEqual(h.plugin_link_answer({ req: { ticket, answer: 'open' } }), { page: null });
  assert.throws(() => h.plugin_link_answer({ req: { ticket, answer: 'open' } }), { code: 'invalid' });
  m.send('page');
  const page = h.plugin_link_pending() as { ticket: number };
  assert.deepEqual(h.plugin_link_answer({ req: { ticket: page.ticket, answer: 'always' } }), { page: ID });
  assert.deepEqual(h.plugin_links({ req: { id: ID } }).links.filter((l) => l.always).map((l) => l.name), ['show']);
  m.send('page');
  assert.deepEqual(h.plugin_link_pending(), { t: 'page', id: ID });
  assert.equal(h.plugin_link_pending(), null, 'told once');
  assert.ok(!h.plugin_link_ask_again({ req: { id: ID, name: 'show' } }).links.some((l) => l.always));
});

test('the mock shows only what was given, and nothing of a plugin that may not run', () => {
  const list = (grants: string[], state?: string) => createPluginLinksMock(() => row(grants, state), data, null).handlers.plugin_links({ req: { id: ID } });
  assert.equal(list(['links']).opens.length, 0);
  assert.equal(list(['opens']).links.length, 0);
  assert.deepEqual(list(['links', 'opens'], 'needs_developer_tools'), { links: [], opens: [] });
  const none = createPluginLinksMock(() => [], undefined, 'ask');
  assert.deepEqual(none.handlers.plugin_link_pending(), { t: 'ignored' });
  assert.throws(() => none.handlers.plugin_links({ req: { id: ID } }), { message: 'not available in this version of the app' });
});

test('the question is plain text with the focus on Cancel', () => {
  const dialog = src('components/settings/plugins/PluginLinkDialog.svelte');
  for (const f of ['components/settings/plugins/PluginLinkDialog.svelte', 'components/settings/plugins/PluginLinks.svelte']) assert.ok(!/\{@html|href=/.test(src(f)), f);
  assert.match(dialog, /onOpenAutoFocus[\s\S]*cancelRef\?\.focus\(\)/);
  assert.match(dialog, /q\.opens_page\}[\s\S]*Always allow this link/);
  assert.match(src('App.svelte'), /<PluginLinkDialog \/>/);
});
