/** Links for sandboxed plugins: the example link, the words, the watcher, and the mock behind the dialog. */
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { exampleLink, linkQuestion, linksSummary, paramText, readyAfter, valueCount, watchPluginLinks, type PluginLinkAsked } from '../src/lib/pluginLinks.ts';
import { createPluginLinksMock } from '../src/lib/contract/mock-plugin-links.ts';
import type { PluginLink, PluginLinkAnswered, PluginLinkAsk, PluginLinkPending } from '../src/lib/contract/pluginlinks.ts';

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
  assert.deepEqual([1, 5].map(valueCount), ['1 value', '5 values']);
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

const ask = (ticket: number): PluginLinkAsk => ({ ...samples.plugin_link_pending, ticket });
/** The question over a backend whose every answer is given by hand. */
function asked() {
  const sent: { ticket: number; answer: string; ok: (d: PluginLinkAnswered) => void; fail: (e: Error) => void }[] = [];
  let now: PluginLinkAsked = { question: null, busy: false, error: null };
  const q = linkQuestion((ticket, answer) => new Promise((ok, fail) => sent.push({ ticket, answer, ok, fail })), (s) => (now = s));
  return { q, sent, now: () => now, shown: () => now.question?.ticket ?? null };
}

test('an answered question does not come back, and one answer is sent once', async () => {
  const a = asked();
  a.q.take(ask(1));
  const yes = a.q.answer(1, 'open');
  assert.equal(a.now().busy, true);
  assert.equal(await a.q.answer(1, 'open'), null);
  assert.equal(await a.q.answer(1, 'cancel'), null);
  assert.equal(a.sent.length, 1);
  a.q.take(ask(1));
  assert.equal(a.now().busy, true, 'a second look at the same question changes nothing');
  a.sent[0].ok({ page: null });
  assert.deepEqual(await yes, { page: null });
  assert.equal(a.shown(), null);
  a.q.take(ask(1));
  assert.equal(a.shown(), null);
  a.q.take(ask(2));
  void a.q.answer(2, 'cancel');
  assert.equal(a.shown(), null, 'a no is over at once');
  a.q.take(ask(2));
  assert.equal(a.shown(), null);
});

test('what became of an answer touches only the question it was for', async () => {
  const a = asked();
  a.q.take(ask(1));
  let yes = a.q.answer(1, 'open');
  a.q.take(ask(2));
  assert.deepEqual([a.shown(), a.now().busy], [2, false]);
  a.sent[0].fail(new Error('no'));
  assert.equal(await yes, null);
  assert.deepEqual([a.shown(), a.now().error], [2, null]);
  assert.equal(await a.q.answer(1, 'open'), null, 'a press meant for the first one');
  assert.equal(a.sent.length, 1);
  // Its own reason stands with it, until the next try.
  yes = a.q.answer(2, 'open');
  a.sent[1].fail(new Error('The plugin is busy.'));
  await yes;
  assert.deepEqual([a.shown(), a.now().busy, a.now().error], [2, false, 'The plugin is busy.']);
  yes = a.q.answer(2, 'open');
  assert.equal(a.now().error, null);
  a.sent[2].ok({ page: null });
  await yes;
  assert.equal(a.shown(), null);
});

test('a yes counts only after 0.7 s in front without a press', (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const [win, doc] = [new EventTarget(), new EventTarget()];
  let ready = true;
  let stop = () => {};
  for (const [on, name] of [[win, 'focus'], [doc, 'visibilitychange'], [win, 'pointerdown'], [win, 'keydown']] as const) {
    stop();
    stop = readyAfter(700, (r) => (ready = r), win, doc);
    assert.equal(ready, false);
    t.mock.timers.tick(400);
    on.dispatchEvent(new Event(name));
    t.mock.timers.tick(400);
    assert.equal(ready, false, name);
    t.mock.timers.tick(300);
    assert.equal(ready, true, name);
  }
  win.dispatchEvent(new Event('pointerdown'));
  assert.equal(ready, true, 'the press that counts');
  win.dispatchEvent(new Event('focus'));
  assert.equal(ready, false, 'the click that brings the window to the front is no yes');
  stop();
  t.mock.timers.tick(1000);
  win.dispatchEvent(new Event('focus'));
  t.mock.timers.tick(1000);
  assert.equal(ready, false);
});

test('a button opens only from the package it was shown from', () => {
  const h = createPluginLinksMock(() => row(['opens']), data, null).handlers;
  const { file } = h.plugin_links({ req: { id: ID } });
  assert.match(file, /^[0-9a-f]{64}$/);
  assert.equal(h.plugin_open({ req: { id: ID, name: 'mining', file } }).screen, 'mining');
  assert.throws(() => h.plugin_open({ req: { id: ID, name: 'mining', file: 'other' } }), { code: 'invalid' });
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
  assert.deepEqual(list(['links', 'opens'], 'needs_developer_tools'), { file: '', links: [], opens: [] });
  const none = createPluginLinksMock(() => [], undefined, 'ask');
  assert.deepEqual(none.handlers.plugin_link_pending(), { t: 'ignored' });
  assert.throws(() => none.handlers.plugin_links({ req: { id: ID } }), { message: 'not available in this version of the app' });
});

test('the question is plain text with the focus on Cancel', () => {
  const dialog = src('components/settings/plugins/PluginLinkDialog.svelte');
  for (const f of ['components/settings/plugins/PluginLinkDialog.svelte', 'components/settings/plugins/PluginLinks.svelte']) assert.ok(!/\{@html|href=/.test(src(f)), f);
  assert.match(dialog, /onOpenAutoFocus[\s\S]*focusCancel\(\)/);
  assert.match(dialog, /cancelRef\?\.focus\(\{ preventScroll: true \}\)/);
  assert.ok(!/max-h-|overflow-y/.test(dialog), 'no list of its own that scrolls: the buttons stand after the last value');
  assert.match(dialog, /q\.opens_page\}[\s\S]*Always allow this link/);
  assert.match(src('App.svelte'), /<PluginLinkDialog \/>/);
});
