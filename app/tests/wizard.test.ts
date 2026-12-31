// Setup wizard draft: the Preferences step (defaults, seeding from Settings, what Apply saves,
// the Review rows), over the Rust mock's Settings sample. Run: npm test (node --test, type stripping).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import type { Facts } from '../src/components/wizard/features.ts';
import { STEP_META, TAG_PLACEMENTS, blocker, defaultPrefs, emptyDraft, keptChannels, keptNote, loadDraft, placementSummary, prefsFrom, prefsSummary, request, stepsFor, withPrefs } from '../src/components/wizard/draft.svelte.ts';

const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));
const settings = samples.get_settings;

// What is there on a first run with one install: nothing.
const none = { strings: false, telemetry: false, screens: false, gameOverlay: false, streamOverlay: false, phone: false };
const facts = { firstRun: true, on: none, has: { ...none, strings: true, telemetry: true }, more: [], installSaved: false, installs: [], tele: null, mainCockpit: null, nameOf: () => null, monitors: [], sets: [], setsLocked: false, auto: { open: false, close: false, trigger: 'server', what: 'last' }, gameOverlay: null, window: null, autostart: null } as Facts;
const forText = () => ({ ...emptyDraft(), want: { strings: true } });

test('Preferences sits after Enhancements, and never blocks', () => {
  const ids = stepsFor(forText(), facts);
  assert.deepEqual(ids.slice(ids.indexOf('enhancements'), ids.indexOf('enhancements') + 3), ['enhancements', 'prefs', 'startup']);
  assert.equal(blocker('prefs', emptyDraft(), null), null);
  assert.equal(emptyDraft().prefs, null, 'seeded from Settings, not guessed');
});

test('no "Game data source" step: game data is always read on this computer', () => {
  assert.deepEqual(stepsFor(forText(), facts), ['features', 'install', 'channels', 'enhancements', 'prefs', 'startup', 'review', 'apply']);
  assert.ok(!STEP_META.some((s) => /source/i.test(s.id + s.title)));
  assert.ok(!('data_source' in emptyDraft()));
});

test('a draft from before 2.3 keeps its choices and goes on at the first step, for the game text', () => {
  const store = new Map<string, string>();
  const g = globalThis as { localStorage?: unknown };
  const before = g.localStorage;
  g.localStorage = { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => void store.set(k, v), removeItem: (k: string) => void store.delete(k) };
  const v1 = { install: 'main', channels: { LIVE: { consent: true, switch_language: null } }, preset: 'minimal', fix_known_bugs: false, component_tag_placement: 'prefix', prefs: null };
  const load = (more: object) => {
    store.set('starorg:setup-draft', JSON.stringify({ ...v1, ...more }));
    return loadDraft()!;
  };
  try {
    // With the old source step: install, channels, source, enhancements (3), prefs, review.
    const d = load({ data_source: 'published-dumps', reached: 3 });
    assert.equal(d.v, 2);
    assert.deepEqual(d.want, { strings: true });
    assert.equal(d.at, 'features');
    assert.deepEqual(d.visited, ['features', 'install', 'channels', 'enhancements']);
    assert.equal(d.preset, 'minimal');
    assert.deepEqual(d.channels, v1.channels);
    assert.ok(!('data_source' in d) && !('reached' in d));
    assert.deepEqual(load({ data_source: 'local', reached: 1 }).visited, ['features', 'install', 'channels']);
    // Before the Plugins step: Review was at 4. With it, at 5.
    assert.equal(load({ reached: 4 }).visited.at(-1), 'review');
    const p = load({ reached: 5, extras: { 'tools.starorg.relay': true } });
    assert.equal(p.visited.at(-1), 'review');
    assert.deepEqual(p.extras, { 'tools.starorg.relay': true });
    // A current draft is left as saved.
    store.set('starorg:setup-draft', JSON.stringify({ ...emptyDraft(), at: 'cockpit', visited: ['features', 'telemetry', 'cockpit'] }));
    assert.equal(loadDraft()!.at, 'cockpit');
  } finally {
    g.localStorage = before;
  }
});

test('defaults keep every network switch off but patch repositories (docs/privacy.md)', () => {
  assert.deepEqual(defaultPrefs(false), { check_updates: false, theme: 'dark', reduce_effects: false, starorg: false, patch_repos: true });
  assert.equal(defaultPrefs(true).reduce_effects, true, 'Linux draws blur slowly');
});

test('seeds from the saved Settings, so a second setup keeps them', () => {
  const s = { ...settings, network: { ...settings.network, check_updates: true }, appearance: { ...settings.appearance, theme: 'light' } };
  const p = prefsFrom(s);
  assert.equal(p.check_updates, true);
  assert.equal(p.theme, 'light');
  assert.equal(p.starorg, s.network.starorg);
});

test('withPrefs changes only the asked fields', () => {
  const p = { check_updates: true, theme: 'dark' as const, reduce_effects: true, starorg: true, patch_repos: false };
  const next = withPrefs(settings, p);
  assert.equal(next.patch_repos.download, false);
  assert.equal(next.network.check_updates, true);
  assert.equal(next.network.starorg, true);
  assert.equal(next.network.published_dumps, settings.network.published_dumps);
  assert.equal(next.appearance.theme, 'dark');
  assert.equal(next.appearance.reduce_effects, true);
  assert.equal(next.appearance.accent, settings.appearance.accent);
  assert.equal(next.default_channel, settings.default_channel);
  assert.deepEqual(next.advanced, settings.advanced);
  assert.equal(settings.network.check_updates, false, 'input not mutated');
});

test('the Store build asks the update question too, worded for the Microsoft Store', () => {
  const p = { ...defaultPrefs(false), check_updates: true };
  assert.equal(withPrefs(settings, p).network.check_updates, true);
  const v = prefsSummary(p, true).find((r) => r.label === 'Updates')!.value;
  assert.match(v, /Microsoft Store through Windows, at most once a day/);
  assert.doesNotMatch(v, /github/);
  assert.equal(prefsSummary(defaultPrefs(false), true).find((r) => r.label === 'Updates')!.value, 'Do not check (no request)');
});

test('Review says what the update check sends', () => {
  const on = prefsSummary({ ...defaultPrefs(false), check_updates: true }, false);
  assert.match(on.find((r) => r.label === 'Updates')!.value, /api\.github\.com, at most once a day/);
  const off = prefsSummary(defaultPrefs(false), false);
  assert.equal(off.find((r) => r.label === 'Updates')!.value, 'Do not check (no request)');
  assert.equal(off.find((r) => r.label === 'StarOrg Tools')!.value, 'Off');
  assert.equal(off.find((r) => r.label === 'Appearance')!.value, 'Dark');
  assert.match(off.find((r) => r.label === 'Patch repositories')!.value, /names only the repository/);
  const noRepos = prefsSummary({ ...defaultPrefs(false), patch_repos: false }, false);
  assert.equal(noRepos.find((r) => r.label === 'Patch repositories')!.value, 'Off (no request)');
});

test('the wizard starts with component name tags after the name, and setup gets the choice', () => {
  const d = emptyDraft();
  assert.equal(d.component_tag_placement, 'suffix', 'the wizard default (presets and older callers stay prefix)');
  const install = samples.overview_first_run.installs[0];
  assert.equal(request(d, install).component_tag_placement, 'suffix', 'sent explicitly, never left to the Rust default');
  d.component_tag_placement = 'prefix';
  const req = request(d, install);
  assert.equal(req.component_tag_placement, 'prefix');
  assert.equal(req.preset, d.preset, 'the preset is sent as before');
  assert.deepEqual(TAG_PLACEMENTS.map((t) => t.id), ['suffix', 'prefix'], 'the default is listed first');
  assert.equal(placementSummary('prefix'), 'Before the name ([M-S2-C] Bracer)');
  assert.equal(placementSummary('suffix'), 'After the name (Bracer [M-S2-C])');
});

test('a draft saved before the tag placement was asked resumes with the wizard default (after the name)', () => {
  const store = new Map<string, string>();
  const g = globalThis as { localStorage?: unknown };
  const before = g.localStorage;
  g.localStorage = { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => void store.set(k, v), removeItem: (k: string) => void store.delete(k) };
  try {
    // Nothing was chosen yet, so the new default applies.
    const { component_tag_placement: _, ...old } = emptyDraft();
    store.set('starorg:setup-draft', JSON.stringify({ ...old, preset: 'minimal', reached: 2 }));
    const d = loadDraft()!;
    assert.equal(d.component_tag_placement, 'suffix');
    assert.equal(d.preset, 'minimal');
    // A saved choice is kept.
    store.set('starorg:setup-draft', JSON.stringify({ ...emptyDraft(), component_tag_placement: 'prefix' }));
    assert.equal(loadDraft()!.component_tag_placement, 'prefix');
  } finally {
    g.localStorage = before;
  }
});

test('a ticked channel that is already set up keeps its settings, and Review says so', () => {
  const base = samples.overview_first_run.installs[0];
  const [a, b] = base.channels;
  assert.ok(a && b, 'the sample has two channels');
  const install = { ...base, channels: [{ ...a, set_up: true }, { ...b, set_up: false }] };
  const d = emptyDraft();
  assert.deepEqual(keptChannels(d, install), [], 'nothing ticked');
  d.channels[a.channel] = { consent: true, switch_language: false };
  d.channels[b.channel] = { consent: true, switch_language: false };
  assert.deepEqual(keptChannels(d, install), [a.channel]);
  assert.match(keptNote([a.channel])!, new RegExp(`^${a.channel} is already set up and keeps its current settings`));
  assert.match(keptNote(['LIVE', 'PTU'])!, /^LIVE and PTU are already set up and keep their/);
  assert.equal(keptNote([]), null);
  assert.deepEqual(keptChannels(d, null), []);
});
