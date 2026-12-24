// Content packs (docs/plans/specs/v2-content-packs.md): the Packs section's view model (summary,
// byline, preview rows and install button, notes, remove text), the Export dialog's defaults
// (voice-plan callouts unticked), checks and picks, the pack id rule against Rust's, base64, the
// Add-ons category in Settings, and the in-browser mock over the Rust samples. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import {
  alertWords,
  exportDefaults,
  exportKey,
  exportPicks,
  exportProblem,
  fromBase64,
  installAction,
  packByline,
  packSummary,
  previewNotes,
  previewRows,
  removeText,
  toBase64,
  validPackId,
} from '../src/lib/packs.ts';
import { createPacksMock } from '../src/lib/contract/mock-packs.ts';
import { SETTINGS_CATEGORIES, SETTINGS_INDEX, addonsSummary, categoryOfSection } from '../src/lib/settings.ts';
import type * as T from '../src/lib/contract/types.ts';

const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));
const preview = samples.packs_preview_file as T.PackPreview;
const listed = samples.packs_list as T.PacksStatus;
const options = samples.packs_export_options as T.PackExportOptions;

test('a pack in words: summary, byline, local and older packs', () => {
  const p = listed.packs[0]!;
  assert.equal(packSummary(p), '2 sounds, 1 look, 1 panel');
  assert.equal(packByline(p), 'by Example · CC-BY-4.0 · 1.0.0');
  assert.equal(packByline(listed.dev[0]!), 'by Example · CC-BY-4.0 · 1.0.0 · local');
  const older: T.PackView = { ...p, info: { ...p.info, author: null, license: null, legacy: true }, docs: [] };
  assert.equal(packByline(older), '1.0.0 · older sound pack');
  assert.equal(packSummary({ sounds: [], docs: [] }), 'Nothing this version can add');
  assert.equal(alertWords('missile_locked'), 'Missile locked');
});

test('the preview lists every item, sounds first with a Play target, and says nothing turns on', () => {
  const rows = previewRows(preview.pack);
  assert.deepEqual(
    rows.map((r) => [r.kind, r.label, r.alert ?? null]),
    [
      ['sounds', 'Hull critical', 'hull_critical'],
      ['sounds', 'Missile locked', 'missile_locked'],
      ['look', 'Dim red', null],
      ['panel', 'Speed', null],
    ],
  );
  assert.match(rows[0]!.detail, /^WAV, 0\.3 s$/);
  const notes = previewNotes({ ...preview, unknown_kinds: ['shaders'], pack: { ...preview.pack, skipped: [{ file: 'sounds/x.flac', reason: 'Not a WAV, Ogg or MP3 sound.' }] } });
  assert.equal(notes[0], 'Skipped sounds/x.flac: Not a WAV, Ogg or MP3 sound.');
  assert.equal(notes[1], 'Not in this version: shaders.');
  assert.match(notes.at(-1)!, /changes nothing you use now/);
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
  assert.equal(t.description, 'Removes Night flight 1.0.0 and its files (2 sounds, 1 look, 1 panel). Copies you made from it stay.');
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
  const rs = readFileSync(new URL('../src-tauri/src/packs/manifest.rs', import.meta.url), 'utf8');
  assert.ok(rs.includes('"con" | "prn" | "aux" | "nul"'));
});

test('base64 both ways', () => {
  const bytes = new Uint8Array(70_000).map((_, i) => (i * 7) % 256);
  const back = new Uint8Array(fromBase64(toBase64(bytes.buffer)));
  assert.deepEqual(back, bytes);
  assert.equal(toBase64(new TextEncoder().encode('Hi!').buffer), 'SGkh');
});

test('Settings has an Add-ons category with Packs and Export a pack, found by search', () => {
  const c = SETTINGS_CATEGORIES.find((x) => x.id === 'addons')!;
  assert.equal(c.name, 'Add-ons');
  assert.deepEqual(c.children.map((ch) => ch.anchor), ['packs', 'pack-export']);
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
  assert.deepEqual(off.packs[0]!.kinds_on, ['sounds', 'panel']);
  assert.deepEqual(m.packs_documents({ req: { kind: 'look' } }), []);
  assert.equal(m.packs_documents({ req: { kind: 'panel' } }).length, 1);
  const plan = m.packs_remove_plan({ req: { id: p.pack.info.id } });
  assert.deepEqual([plan.sounds, plan.looks, plan.panels], [2, 1, 1]);
  assert.deepEqual(m.packs_remove({ req: { id: p.pack.info.id } }).packs, []);
  assert.throws(() => m.packs_export({ req: { id: '..', name: 'x', author: '', license: '', about: '', sounds: [] } }), { code: 'invalid' });
});
