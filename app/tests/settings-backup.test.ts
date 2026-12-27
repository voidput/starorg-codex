/** Settings backup: the words of the restore, when Joysticks offers a copy, and the mock (made-up files). */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { createSettingsBackupMock, type SettingsBackupSamples } from '../src/lib/contract/mock-settingsbackup.ts';
import type { JoystickSlots } from '../src/lib/contract/joysticks.ts';
import type { SettingsComparison, SettingsCopy, SettingsCopyRef } from '../src/lib/contract/settingsbackup.ts';
import { CONTROLS, REASON, TEXT, ackText, byKind, changedText, copyNotes, joystickCause, kindOf, losses, madeText, notNow, offersCopy, restoredText, writes } from '../src/lib/settingsBackup.ts';

const read = (p: string) => readFileSync(new URL(p, import.meta.url), 'utf8');
const samples = JSON.parse(read('../src/lib/contract/samples.gen.json')) as SettingsBackupSamples & { settings_backup_compare: SettingsComparison; joystick_slots_scenes: Record<string, JoystickSlots> };
const shown = samples.settings_backup_compare;
const all = new Set(shown.files.map((f) => f.path));
const live = { install: 'inst-7f3a', channel: 'LIVE' };
const mock = (param: string | null) => createSettingsBackupMock(samples, param, (code, message) => { throw Object.assign(new Error(message), { code }); });

test('files have readable names, and none is lost by the grouping', () => {
  assert.equal(kindOf('user/client/0/Profiles/default/actionmaps.xml'), 'Keybinds (actionmaps.xml)');
  assert.equal(kindOf('USER/Client/0/CustomCharacters/Example.chf'), 'Characters');
  assert.equal(kindOf('USER.cfg'), 'Console variables (USER.cfg)');
  assert.equal(kindOf('user/client/0/new-folder/x.json'), 'Other files');
  assert.equal(byKind(shown.files, (f) => f.path).flatMap((g) => g.items).length, shown.files.length);
  assert.equal(changedText(['USER.cfg', 'user/client/0/customcharacters/a.chf', 'user/client/0/customcharacters/b.chf']), 'Characters: 2 files, Console variables (USER.cfg)');
});

test('the confirm says what is lost, with the time of the copy, for the chosen files only', () => {
  const lost = losses(shown, all);
  assert.ok(lost.some((l) => l.startsWith('Every keybind you changed since ') && l.includes('whole keybinds file')), lost.join(' '));
  const maps = shown.files.find((f) => f.path.toLowerCase() === CONTROLS)!;
  assert.equal(maps.change, 'replaced');
  assert.equal(losses(shown, new Set([maps.path])).length, 1);
  assert.equal(ackText(shown, new Set([maps.path])), 'Replace 1 file of the game on LIVE. What changed in it since this copy is lost.');
  assert.match(ackText({ ...shown, also: ['PTU'] }, all)!, /on LIVE and PTU\./);
  const added = shown.files.find((f) => f.change === 'added')!;
  assert.deepEqual(losses(shown, new Set([added.path])), [], 'a file that is not there loses nothing');
  assert.equal(ackText(shown, new Set([added.path])), null);
});

test('no button while the game runs, with nothing chosen, or with nothing to change', () => {
  assert.equal(notNow(shown, all), null);
  assert.equal(notNow({ ...shown, game_running: true }, all), TEXT.closeFirst);
  assert.match(notNow(shown, new Set())!, /Choose/);
  const same = shown.files.filter((f) => f.change === 'same').map((f) => f.path);
  assert.ok(same.length);
  assert.match(notNow(shown, new Set(same))!, /same files already/);
  assert.equal(writes(shown, all).length, shown.files.length - same.length);
});

test('a copy says when it is not whole', () => {
  const copies = Object.values(samples.settings_backup_lists!).flatMap((l) => l.sets.flatMap((s) => s.copies));
  assert.ok(copies.some((c) => copyNotes(c).some((n) => n.startsWith('Incomplete'))));
  assert.ok(copies.some((c) => copyNotes(c).includes(TEXT.whileWriting)));
  for (const c of copies) assert.ok(REASON[c.reason]);
  // A copy from before a restore into channels that share user/ says it changes them all.
  const before = { ...copies[0]!, reason: 'before_restore' as const };
  assert.ok(!copyNotes({ ...before, channels: ['LIVE'] }).some((n) => n.includes('PTU')));
  assert.ok(copyNotes({ ...before, channels: ['LIVE', 'PTU'] }).includes('Putting it back changes LIVE and PTU: they share one user folder'));
  assert.equal(madeText({ made: 0, same: 1, failed: 0, left_out: 0, folder_failed: false }).title, 'Nothing changed since the newest copy');
  assert.equal(madeText({ made: 1, same: 0, failed: 1, left_out: 0, folder_failed: false }).tone, 'error');
  assert.equal(madeText({ made: 1, same: 0, failed: 0, left_out: 0, folder_failed: true }).tone, 'warning');
});

test('Joysticks offers a copy or the console lines, never both, and names the cause', () => {
  const scenes = samples.joystick_slots_scenes;
  for (const [n, v] of Object.entries(scenes)) assert.ok(!(offersCopy(v) && v.commands.length), n);
  assert.ok(offersCopy(scenes.closed!));
  for (const n of ['moved', 'same', 'none', 'missing', 'new']) assert.ok(!offersCopy(scenes[n]!), n);
  assert.ok(!offersCopy({ ...scenes.duplicate!, game_running: true }));
  assert.ok(offersCopy({ ...scenes.duplicate!, game_running: false }));
  assert.match(joystickCause(scenes.duplicate!), /Wine/);
  assert.match(joystickCause(scenes.closed!), /another order/);
});

test('the switch of the second folder says what it copies, as in the spec', () => {
  assert.ok(read('../src-tauri/src/plugins/settingsbackup/plugin.toml').includes(TEXT.folder));
});

test('the mock: off refuses, a restore needs its stamp, and undo puts it back', () => {
  const off = mock(null);
  assert.throws(() => off.handlers.settings_backup_overview(), /is off/);
  const m = mock('on');
  const copies = (): SettingsCopy[] => m.handlers.settings_backup_list({ req: { channel: live } }).sets[0]!.copies;
  const first = copies().length;
  const from: SettingsCopyRef = { channel: live, set: 'LIVE', copy: copies()[1]!.id };
  const seen = m.handlers.settings_backup_compare({ req: { from, into: null } });
  assert.throws(() => m.handlers.settings_backup_restore({ req: { from, into: null, files: null, stamp: 'other' } }), /changed since/);
  const r = m.handlers.settings_backup_restore({ req: { from, into: null, files: null, stamp: seen.stamp } });
  assert.match(restoredText(r), /put back on LIVE\. The files from before are kept/);
  assert.equal(r.note, null);
  assert.match(restoredText({ ...r, note: 'Enhanced text waits for the next apply.' }), /kept as a copy\. Enhanced text waits/);
  assert.equal(copies().length, first + 1);
  assert.equal(copies()[0]!.id, r.before!.copy);
  assert.ok(m.handlers.settings_backup_compare({ req: { from, into: null } }).files.every((f) => f.change === 'same'));
  m.handlers.settings_backup_delete({ req: r.before! });
  assert.equal(copies().length, first);
  const running = mock('running');
  assert.throws(() => running.handlers.settings_backup_restore({ req: { from, into: null, files: null, stamp: running.handlers.settings_backup_compare({ req: { from, into: null } }).stamp } }), /is running/);
});
