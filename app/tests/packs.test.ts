// Content packs (docs/plans/specs/v2-content-packs.md): the Packs section's view model (summary,
// byline, preview rows and install button, notes, remove text), the Export dialog's defaults
// (voice-plan callouts unticked), checks and picks, the pack id rule against Rust's, base64, the
// Add-ons category in Settings, and the in-browser mock over the Rust samples. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { LICENSES, RESERVED_IDS, alertWords, exportDefaults, exportKey, exportPicks, exportProblem, exportedText, fromBase64, indexNote, installAction, kindHint, kindLabel, packByline, packSummary, previewNotes, previewRows, removeText, shownScreens, toBase64, validPackId } from '../src/lib/packs.ts';
import { createPacksMock } from '../src/lib/contract/mock-packs.ts';
import { SETTINGS_CATEGORIES, SETTINGS_INDEX, addonsSummary, categoryOfSection } from '../src/lib/settings.ts';
import type * as T from '../src/lib/contract/types.ts';

const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));
const preview = samples.packs_preview_file as T.PackPreview;
const listed = samples.packs_list as T.PacksStatus;
const options = samples.packs_export_options as T.PackExportOptions;

test('a pack in words: summary, byline, local and older packs', () => {
  const p = listed.packs[0]!;
  assert.equal(packSummary(p), '1 screen, 2 sounds, 1 look, 1 panel');
  assert.equal(packByline(p), 'by Example · CC-BY-4.0 · 1.0.0');
  assert.equal(packByline(listed.dev[0]!), 'by Example · CC-BY-4.0 · 1.0.0 · local');
  const older: T.PackView = { ...p, info: { ...p.info, author: null, license: null, legacy: true }, docs: [] };
  assert.equal(packByline(older), '1.0.0 · older sound pack');
  assert.equal(packSummary({ sounds: [], docs: [] }), 'Nothing this version can add');
  assert.equal(alertWords('missile_locked'), 'Missile locked');
});

test('the preview lists every item, screens first, sounds with a Play target, and says nothing turns on', () => {
  const rows = previewRows(preview.pack);
  assert.deepEqual(
    rows.map((r) => [r.kind, r.label, r.alert ?? null]),
    [
      ['mfd', 'Night desk', null],
      ['sounds', 'Hull critical', 'hull_critical'],
      ['sounds', 'Missile locked', 'missile_locked'],
      ['look', 'Dim red', null],
      ['panel', 'Speed and lights', null],
    ],
  );
  assert.match(rows[0]!.detail, /^Screen, /);
  assert.match(rows[1]!.detail, /^WAV, 0\.3 s$/);
  const notes = previewNotes({ ...preview, unknown_kinds: ['shaders'], pack: { ...preview.pack, skipped: [{ file: 'sounds/x.flac', reason: 'Not a WAV, Ogg or MP3 sound.' }] } });
  assert.equal(notes[0], 'Skipped sounds/x.flac: Not a WAV, Ogg or MP3 sound.');
  assert.equal(notes[1], 'Not in this version: shaders.');
  assert.match(notes.at(-1)!, /changes nothing you use now/);
  // A saved choice names this id already: said, and never "changes nothing".
  const line = "Your sound settings name this pack's id already: once added, its sounds play for Hull half.";
  const named = previewNotes({ ...preview, named_by: [line] });
  assert.ok(named.includes(line));
  assert.ok(!named.some((n) => /changes nothing/.test(n)));
});

test('install, replace (only after a tick) and the same pack again', () => {
  assert.deepEqual(installAction(preview), { kind: 'install', label: 'Add pack' });
  const again = samples.packs_preview_installed as T.PackPreview;
  assert.equal(installAction(again).kind, 'same');
  const newer: T.PackPreview = { ...preview, installed: '0.9.0', same: false };
  const a = installAction(newer);
  assert.equal(a.kind, 'replace');
  assert.equal(a.label, 'Replace 0.9.0');
});

test('remove says what goes and what dangles', () => {
  const plan = samples.packs_remove_plan as T.PackRemovePlan;
  const t = removeText(plan);
  assert.equal(t.description, 'Removes Night flight 1.0.0 and its files (1 screen, 2 sounds, 1 look, 1 panel). Copies you made from it stay.');
  assert.deepEqual(t.dangling, []);
  assert.deepEqual(removeText({ ...plan, dangling: ['A saved layout uses the look "Dim red": it falls back to the default look.'] }).dangling.length, 1);
});

test('export opens with own sounds ticked and voice-plan callouts unticked', () => {
  const ticked = exportDefaults(options);
  const own = options.sounds.filter((s) => s.source === 'own');
  const voice = options.sounds.filter((s) => s.source === 'voice');
  assert.ok(own.length > 0 && voice.length > 0);
  for (const s of own) assert.ok(ticked.has(exportKey(s)));
  for (const s of voice) assert.ok(!ticked.has(exportKey(s)), s.alert);
});

test('export checks the id, the name, at least one sound and one sound per alert', async () => {
  const ticked = exportDefaults(options);
  assert.equal(exportProblem(options, ticked, 'my.sounds', 'Mine'), null);
  assert.match(exportProblem(options, ticked, '..', 'Mine')!, /id needs/);
  assert.match(exportProblem(options, ticked, 'my.sounds', '  ')!, /name is needed/);
  assert.match(exportProblem(options, new Set(), 'my.sounds', 'Mine')!, /at least one/);
  const both = new Set(ticked);
  const voiceSame = options.sounds.find((s) => s.source === 'voice' && s.alert === 'missile_locked')!;
  both.add(exportKey(voiceSame));
  assert.match(exportProblem(options, both, 'my.sounds', 'Mine')!, /Two sounds are ticked for Missile locked/);
  const picks = await exportPicks(options, new Set([exportKey(voiceSame)]), async (pack, alert) => `${pack}/${alert}`);
  assert.deepEqual(picks, [{ alert: 'missile_locked', source: 'voice', file: null, pack: 'sedona', data: 'sedona/missile_locked' }]);
});

test('the pack id rule is the Rust one', () => {
  for (const ok of ['example.night-flight', 'abc', 'a1.b2-c3', 'x'.repeat(64)]) assert.ok(validPackId(ok), ok);
  for (const bad of ['ab', '..', '...', '.abc', 'abc.', 'Abc', 'a b', 'con', 'nul.x', 'com1', 'a..b', 'x'.repeat(65), 'a_b']) assert.ok(!validPackId(bad), bad);
  const rs = readFileSync(new URL('../../crates/starorg-core/src/telemetry/sounds.rs', import.meta.url), 'utf8');
  assert.ok(rs.includes('"con" | "prn" | "aux" | "nul"'));
  const store = readFileSync(new URL('../src-tauri/src/packs/store.rs', import.meta.url), 'utf8');
  const owned = ['INSTALLED', 'DEV'].map((n) => new RegExp(`pub const ${n}: &str = "([^"]+)"`).exec(store)![1]!);
  assert.ok(store.includes('const RESERVED: [&str; 2] = [INSTALLED, DEV];'));
  assert.deepEqual([...RESERVED_IDS], owned);
  for (const id of owned) assert.ok(!validPackId(id), id);
});

test('base64 both ways', () => {
  const bytes = new Uint8Array(70_000).map((_, i) => (i * 7) % 256);
  const back = new Uint8Array(fromBase64(toBase64(bytes.buffer)));
  assert.deepEqual(back, bytes);
  assert.equal(toBase64(new TextEncoder().encode('Hi!').buffer), 'SGkh');
});

test('Settings has an Add-ons category with Plugins, Packs and Export a pack, found by search', () => {
  const c = SETTINGS_CATEGORIES.find((x) => x.id === 'addons')!;
  assert.equal(c.name, 'Add-ons');
  assert.deepEqual(c.children.map((ch) => ch.anchor), ['plugins', 'packs', 'pack-export']);
  assert.equal(categoryOfSection('packs'), 'addons');
  assert.ok(SETTINGS_INDEX.some((e) => e.cat === 'addons' && (e.words ?? '').includes('codexpack')));
  assert.equal(addonsSummary(0), 'No packs');
  assert.equal(addonsSummary(1), '1 pack');
  assert.equal(addonsSummary(3, 2), '3 packs, 2 local');
});

test('the in-browser mock previews, installs, refuses again, replaces only when asked, switches and removes', () => {
  const fail = (code: T.ErrorCode, message: string): never => {
    throw Object.assign(new Error(message), { code });
  };
  const m = createPacksMock(
    {
      empty: samples.packs_list_empty,
      demo: listed,
      preview,
      soundData: samples.packs_sound_data,
      documents: samples.packs_documents,
      exportOptions: options,
    },
    fail,
    false,
  ).handlers;
  assert.deepEqual(m.packs_list().packs, []);
  const p = m.packs_preview_file()!;
  assert.equal(p.installed, null);
  const s = m.packs_install({ req: { token: p.token, replace: false } });
  assert.equal(s.packs.length, 1);
  assert.ok(s.packs[0]!.docs.every((d) => d.id));
  assert.throws(() => m.packs_install({ req: { token: p.token, replace: false } }), { code: 'stale' });
  const again = m.packs_preview_folder()!;
  assert.ok(again.same);
  assert.throws(() => m.packs_install({ req: { token: again.token, replace: true } }), { code: 'invalid' });
  const off = m.packs_set_kind({ req: { id: p.pack.info.id, kind: 'look', on: false } });
  assert.deepEqual(off.packs[0]!.kinds_on, ['sounds', 'panel', 'mfd']);
  assert.deepEqual(m.packs_documents({ req: { kind: 'look' } }), []);
  assert.equal(m.packs_documents({ req: { kind: 'panel' } }).length, 1);
  const plan = m.packs_remove_plan({ req: { id: p.pack.info.id } });
  assert.deepEqual([plan.sounds, plan.looks, plan.panels, plan.screens], [2, 1, 1, 1]);
  assert.deepEqual(m.packs_remove({ req: { id: p.pack.info.id } }).packs, []);
  assert.throws(() => m.packs_export({ req: { id: '..', name: 'x', author: '', license: '', about: '', sounds: [] } }), { code: 'invalid' });
});

// ---- pack sounds in the alert sound pickers --------------------------------------------------
import { hasLineIn, installedVoices, packFileId, packNameOf, packSoundGroups, parsePackFileId, soundIndex, voiceSelectValue } from '../src/lib/packSounds.ts';
import { choiceKey, choiceLabel, effectiveVoiceIn, packUnavailable, parseChoiceKey, planEvent, planRule, ruleVoiceGroups } from '../src/lib/soundPlan.ts';

const idx = soundIndex(listed);

test('the sound index: installed packs with sounds on, never the dev folders', () => {
  assert.deepEqual(Object.keys(idx.packs), ['example.night-flight']);
  assert.deepEqual(packSoundGroups(idx), [{ id: 'example.night-flight', name: 'Night flight', sounds: ['hull_critical', 'missile_locked'] }]);
  const off: T.PacksStatus = { ...listed, packs: listed.packs.map((p) => ({ ...p, kinds_on: p.kinds_on.filter((k) => k !== 'sounds') })) };
  assert.deepEqual(soundIndex(off).packs, {});
  assert.equal(packNameOf(listed, 'example.night-flight'), 'Night flight');
  assert.equal(packNameOf(listed, 'gone.pack'), 'gone.pack');
});

test('a pack sound choice: config key, label, plan, and "missing: <name>" when gone or off', () => {
  const c = parseChoiceKey('pack:example.night-flight:missile_locked')!;
  assert.deepEqual(c, { kind: 'pack_sound', pack: 'example.night-flight', sound: 'missile_locked' });
  assert.equal(choiceKey(c), 'pack:example.night-flight:missile_locked');
  assert.equal(parseChoiceKey('pack:only'), null);
  assert.equal(choiceLabel(c, {}, idx), 'Night flight: Missile locked');
  assert.equal(choiceLabel(c, {}, { packs: {} }, (id) => packNameOf(listed, id)), 'missing: Night flight');
  assert.equal(packUnavailable(c, 'hull_half', idx), false);
  assert.equal(packUnavailable(c, 'hull_half'), true);
  const s = { info: { kind: 'tone', tone: 'info' }, warn: { kind: 'tone', tone: 'warn' }, critical: c, rules: { hull_half: c }, events: { qt_route: c }, volume: 100, tone_volume: 100, speech_volume: 100, muted: false, critical_only: false, display: false, voice: null, stream: { info: null, warn: null, critical: null, rules: {}, voice: null } } as T.TelemetrySoundSettings;
  assert.equal(planRule(s, 'hull_half', 'warn', true, null, 'x', idx)?.file, packFileId('example.night-flight', 'missile_locked'));
  assert.equal(planRule(s, 'hull_half', 'warn', true, null, 'x')?.tone, 'warn');
  assert.equal(planRule(s, 'hull_critical', 'critical', true, null, 'x')?.tone, 'critical');
  assert.equal(planEvent(s, 'qt_route', 'x')?.tone, 'info');
  assert.deepEqual(parsePackFileId('pack:example.night-flight:missile_locked'), { pack: 'example.night-flight', sound: 'missile_locked' });
  for (const bad of ['0123456789abcdef', 'pack:../x:y', 'pack:a:b:c', 'pack:A:b']) assert.equal(parsePackFileId(bad), null, bad);
});

test('an added voice pack: a callout voice, a rule recorded voice, and missing when removed', () => {
  const voice = { packs: { 'my.voice': { name: 'My voice', voice: true, sounds: { hull_half: '' } } } };
  assert.deepEqual(installedVoices(voice), [{ id: 'my.voice', name: 'My voice', lines: 1 }]);
  assert.equal(effectiveVoiceIn('my.voice', voice), 'my.voice');
  assert.equal(effectiveVoiceIn('my.voice'), 'system');
  assert.equal(voiceSelectValue('my.voice', voice, 'my.voice'), 'my.voice');
  assert.equal(voiceSelectValue('my.voice', { packs: {} }, 'system'), 'my.voice', 'shown as missing, not silently replaced');
  assert.equal(voiceSelectValue('santa', { packs: {} }, 'santa'), 'santa');
  assert.ok(hasLineIn(voice, 'my.voice', 'hull_half'));
  assert.ok(!hasLineIn(idx, 'example.night-flight', 'missile_locked'), 'a tones pack is no voice');
  const groups = ruleVoiceGroups('hull_half', voice);
  assert.equal(groups.at(-1)?.label, 'Added packs');
  assert.deepEqual(groups.at(-1)?.packs.map((p) => p.id), ['my.voice']);
  assert.equal(choiceLabel({ kind: 'voice', pack: 'my.voice' }, {}, voice), 'My voice');
  assert.equal(choiceLabel({ kind: 'voice', pack: 'my.voice' }, {}, { packs: {} }, () => 'My voice'), 'missing: My voice');
});

test('an export may be looks and panels alone; its line says what went in', () => {
  assert.equal(exportProblem(options, new Set(), 'my.own', 'Mine', 1), null);
  assert.equal(exportedText({ sounds: 0, looks: 1, panels: 2 }), '1 look, 2 panels');
  const card = readFileSync(new URL('../src/components/settings/packs/PackExportCard.svelte', import.meta.url), 'utf8');
  assert.match(card, /docsTicked = \$state<Set<string>>\(new Set\(\)\)/, 'nothing of yours is ticked at first');
});

test('every window is told when the packs change, under one event name', () => {
  const rs = readFileSync(new URL('../src-tauri/src/contract/packs.rs', import.meta.url), 'utf8');
  const client = readFileSync(new URL('../src/lib/contract/client.ts', import.meta.url), 'utf8');
  const name = /PACKS_EVENT: &str = "([a-z-]+)"/.exec(rs)![1]!;
  const ts = readFileSync(new URL('../src/lib/contract/packs.ts', import.meta.url), 'utf8');
  assert.ok(ts.includes(`PACKS_EVENT = '${name}'`) && client.includes(`listen<null>('${name}'`));
});

test('the section marker is measured again when the page changes size', () => {
  const s = readFileSync(new URL('../src/components/screens/SettingsScreen.svelte', import.meta.url), 'utf8');
  assert.match(s, /new ResizeObserver\(onScroll\)/);
  assert.match(s, /grown\?\.disconnect\(\)/);
});

test('a list that does not read: said, never changed, a clean one on request', () => {
  assert.equal(indexNote({ state: 'ok', unread: 0, copies: [] }), null);
  assert.match(indexNote({ state: 'damaged', unread: 0, copies: [] })!.text, /pack folders are untouched/);
  assert.match(indexNote({ state: 'partial', unread: 1, copies: [] })!.text, /^1 pack on the list .* is not shown/);
  const fail = (code: T.ErrorCode, message: string): never => {
    throw Object.assign(new Error(message), { code });
  };
  const m = createPacksMock({ empty: samples.packs_list_empty, demo: listed, preview, soundData: samples.packs_sound_data, documents: samples.packs_documents, exportOptions: options }, fail, false, () => null, true);
  const token = m.handlers.packs_preview_file()!.token;
  assert.throws(() => m.handlers.packs_install({ req: { token, replace: false } }), /clean list/);
  const s = m.handlers.packs_start_clean();
  assert.equal(s.index.state, 'ok');
  assert.equal(s.index.copies.length, 1);
  assert.equal(m.handlers.packs_install({ req: { token, replace: false } }).packs.length, 1);
});

test('export: a version of three numbers, and the licences the designs repository takes', () => {
  const o = { sounds: [], unused_own: 0 };
  const why = (v: string) => exportProblem(o, new Set(), 'my.pack', 'Mine', 1, v);
  for (const v of ['1.0.0', '0.1.0', ' 2.10.3 ']) assert.equal(why(v), null, v);
  for (const v of ['', '1', '1.0', '01.0.0', '1.0.0-beta', '1.0.0.0', 'v1.0.0', '../1']) assert.match(why(v)!, /three numbers/, v);
  assert.deepEqual(LICENSES.map((l) => l.id), ['CC0-1.0', 'CC-BY-4.0', 'CC-BY-SA-4.0', 'MIT']);
});

test('people read "screen", never the word of the file', () => {
  assert.equal(kindLabel('mfd'), 'Screens');
  const read = (f: string) => readFileSync(new URL(`../src/components/${f}`, import.meta.url), 'utf8');
  const said = [kindHint('mfd'), packSummary(preview.pack), ...previewRows(preview.pack).map((r) => `${r.label} ${r.detail}`), exportedText({ screens: 2, sounds: 0, looks: 0, panels: 0, overlays: 0 })];
  for (const t of said) assert.doesNotMatch(t, /mfd/i, t);
  assert.equal(said.at(-1), '2 screens');
  // Markup: the word only ever as a kind in code, not in text between tags (the script comes first in each file).
  const markup = (s: string) => s.slice(s.lastIndexOf('</script>') + '</script>'.length);
  for (const f of ['settings/packs/PacksSection.svelte', 'settings/packs/PackExportCard.svelte', 'settings/packs/PackPreviewDialog.svelte', 'settings/packs/PackScreenPreview.svelte', 'designer/PackScreens.svelte'])
    assert.doesNotMatch(markup(read(f)).replace(/\{[^{}]*\}/g, ''), /mfd/i, f);
});

test('Remove says which window shows a screen of the pack', () => {
  const pack = { docs: [{ kind: 'mfd' as const, file: 'a', name: 'Night desk', bytes: 1, sha256: '', id: 's1' }, { kind: 'panel' as const, file: 'b', name: 'P', bytes: 1, sha256: '', id: 'p1' }] };
  assert.deepEqual(shownScreens(pack, { main: 'p1', displays: [null, null, null] }), []);
  assert.equal(shownScreens(pack, { main: 's1', displays: ['s1'] }).length, 2);
  assert.match(shownScreens(pack, { main: null, displays: ['s1'] })[0]!, /^Display 1 shows the screen "Night desk"/);
  // The other displays by number, and a display set that would open it (once, however often it has it).
  const more = shownScreens(pack, { main: null, displays: [null, 's1', null], sets: [{ name: 'Desk', entries: [{ screen: 's1' }, { screen: 's1' }] }, { name: 'Other', entries: [{ screen: null }] }] });
  assert.equal(more.length, 2);
  assert.match(more[0]!, /^Display 2 shows the screen "Night desk"/);
  assert.match(more[1]!, /^The display set "Desk" has the screen "Night desk"/);
  assert.deepEqual(shownScreens(undefined, { main: 's1', displays: [] }), []);
});

test('the link to the designs repository shows only when its address is set', () => {
  const links = readFileSync(new URL('../src/lib/links.ts', import.meta.url), 'utf8');
  assert.match(links, /DESIGNS_REPO_URL: string = '';/, 'not public yet');
  assert.match(readFileSync(new URL('../src/components/settings/packs/PacksSection.svelte', import.meta.url), 'utf8'), /\{#if DESIGNS_REPO_URL\}\s*<p[^>]*data-designs-link/);
});
