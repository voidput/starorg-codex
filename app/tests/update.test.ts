// Update banner and Settings wording (docs/updates.md), over real Rust mock output.
// Run: npm test (node --test, type stripping).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { applyUpdateSwitch, bannerRelease, bannerTitle, checkLine, requestHint, STORE_DISMISSED, STORE_REQUEST_HINT, storeBanner, storeManaged } from '../src/lib/update.ts';

const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));
const available = samples.check_for_updates;
const failed = samples.check_for_updates_failed;
const off = samples.update_status;
const storeWaiting = samples.check_for_updates_store;

test('banner shows an available, not skipped version only while the switch is on', () => {
  const r = bannerRelease(available);
  assert.equal(r?.version, '0.2.0');
  assert.equal(bannerTitle(r!), 'StarOrg Codex 0.2.0 is available');
  assert.equal(bannerRelease({ ...available, enabled: false }), null);
  assert.equal(bannerRelease({ ...available, skipped_version: '0.2.0' }), null);
  assert.equal(bannerRelease(available, '0.2.0'), null, 'dismissed for this session');
  assert.equal(bannerRelease({ ...available, skipped_version: '0.1.9' })?.version, '0.2.0');
  assert.equal(bannerRelease(failed), null);
  assert.equal(bannerRelease(off), null);
  assert.equal(bannerRelease(null), null);
  const pre = { ...available.check.release, version: '0.3.0-beta.1', prerelease: true };
  assert.match(bannerTitle(pre), /pre-release/);
});

test('notes in the sample are plain text', () => {
  for (const n of available.check.release.notes) {
    assert.ok(['heading', 'item', 'text'].includes(n.kind));
    assert.doesNotMatch(n.text, /[<>]|onerror|\]\(/);
  }
});

test('settings line: off, never, up to date, available, not visible', () => {
  assert.equal(checkLine(off).tone, 'muted');
  assert.match(checkLine(off).text, /Nothing is requested/);
  assert.match(checkLine({ ...off, enabled: true }).text, /Not checked yet/);
  assert.match(checkLine({ ...available, check: { state: 'up-to-date' } }).text, /^Up to date \(0\.1\.0\)/);
  assert.match(checkLine(available).text, /^0\.2\.0 is available \(this is 0\.1\.0\)\.$/);
  assert.match(checkLine({ ...available, skipped_version: '0.2.0' }).text, /skip it/);
  const f = checkLine(failed);
  assert.equal(f.tone, 'warning');
  assert.match(f.text, /^Can't see releases for someone\/private-fork: the repo is private/);
});

test('the hint names the host and what is sent', () => {
  const h = requestHint('voidput/starorg-codex');
  assert.match(h, /one request to api\.github\.com for the releases of voidput\/starorg-codex\./);
  assert.match(h, /StarOrg-Codex\/<version>/);
  assert.match(h, /no account, token or install id/);
});

// Regression: the switch used to fire the save without waiting, so the check (which reads
// app.json in Rust on another thread) often ran first and skipped. A slow save and a fast
// check reproduce that ordering.
function recorder(saveOk: boolean, saveMs: number) {
  const log: string[] = [];
  const io = {
    save: (on: boolean) =>
      new Promise<boolean>((res) =>
        setTimeout(() => {
          log.push(`save:${on}`);
          res(saveOk);
        }, saveMs),
      ),
    check: async () => void log.push('check'),
    refresh: async () => void log.push('refresh'),
  };
  return { log, io };
}

test('turning the switch on checks only after the save has landed', async () => {
  const { log, io } = recorder(true, 30);
  await applyUpdateSwitch(true, io);
  assert.deepEqual(log, ['save:true', 'check']);
});

test('turning the switch off reads the status only after the save has landed', async () => {
  const { log, io } = recorder(true, 30);
  await applyUpdateSwitch(false, io);
  assert.deepEqual(log, ['save:false', 'refresh']);
});

test('a failed save runs no check and no status read', async () => {
  for (const on of [true, false]) {
    const { log, io } = recorder(false, 5);
    await applyUpdateSwitch(on, io);
    assert.deepEqual(log, [`save:${on}`]);
  }
});

test('Microsoft Store build: never a GitHub release banner; the Store banner only when the Store says so', () => {
  const store = { ...available, install: 'store', install_note: 'Updates come from the Microsoft Store.' };
  assert.equal(storeManaged(store), true);
  assert.equal(bannerRelease(store), null, 'a GitHub release is never offered to the Store build');
  assert.equal(storeManaged(available), false);
  assert.equal(storeManaged({ ...available, install: 'download-only' }), false);
  assert.equal(storeManaged(null), false);
  assert.equal(bannerRelease({ ...available, install: 'download-only' })?.version, '0.2.0');
  // From the Rust mock: the Store said an update is waiting.
  assert.equal(storeWaiting.install, 'store');
  assert.equal(storeWaiting.check.state, 'store-update');
  assert.equal(storeBanner(storeWaiting), true);
  assert.equal(bannerRelease(storeWaiting), null);
  assert.equal(storeBanner({ ...storeWaiting, enabled: false }), false, 'switch off');
  assert.equal(storeBanner(storeWaiting, STORE_DISMISSED), false, 'closed for this session');
  assert.equal(storeBanner({ ...storeWaiting, check: { state: 'up-to-date' } }), false);
  assert.equal(storeBanner({ ...storeWaiting, check: { state: 'not-checked' } }), false);
  assert.equal(storeBanner({ ...available, check: { state: 'store-update' } }), false, 'only the Store build');
  assert.equal(storeBanner(null), false);
});

test('Microsoft Store build: settings line for waiting, none and could not tell, never a version', () => {
  const line = (check: object, enabled = true) => checkLine({ ...storeWaiting, enabled, check });
  assert.deepEqual(line({ state: 'store-update' }), { tone: 'info', text: 'An update is waiting in the Microsoft Store.' });
  assert.deepEqual(line({ state: 'up-to-date' }), { tone: 'success', text: 'Up to date (Microsoft Store).' });
  assert.deepEqual(line({ state: 'not-checked' }), { tone: 'muted', text: 'Updates come from the Microsoft Store.' }, 'could not tell: the old note, no error');
  assert.match(line({ state: 'store-update' }, false).text, /Nothing is requested/);
  assert.doesNotMatch(line({ state: 'store-update' }).text, /\d+\.\d+/);
  assert.match(STORE_REQUEST_HINT, /never contacts GitHub/);
  // The version-change re-ask (check_store) is part of the cadence, so the hint names it.
  assert.match(STORE_REQUEST_HINT, /at most once a day, and once more right after the app was updated/);
});

test('privacy texts name the Store re-ask after an update, not only "once a day"', () => {
  const read = (p: string) => readFileSync(new URL(p, import.meta.url), 'utf8');
  const dialog = read('../src/components/shell/PrivacyDialog.svelte');
  const policy = read('../../docs/privacy.md');
  for (const text of [dialog, policy]) {
    const row = text.split('\n').find((l) => l.includes('Microsoft Store has an update waiting for'));
    assert.ok(row, 'Store update row present');
    assert.match(row, /once more right after the app was updated/);
  }
});
