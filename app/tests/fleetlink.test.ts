// Ship lists that arrive by link (starorg-codex://fleet/import?ships=): the payload guard, the text
// for the paste box, the user's own work coming first, one fetch per arrival, and that nothing but
// the user's clicks checks or imports. The dialog itself runs in scripts/keyboard-fleet-link.cjs.
// Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { LINK_TTL_MS, MAX_LINK_SHIP, MAX_LINK_SHIPS, boxAfterClose, entriesOf, fleetLinkOf, handOver, holdsList, listExpired, listText, onArrival, watchFleetLinks, type FleetLinkSource, type ImportBox } from '../src/lib/fleetlink.ts';
import type { FleetLink } from '../src/lib/contract/open.ts';

const src = (p: string) => readFileSync(new URL(`../src/${p}`, import.meta.url), 'utf8');
const flush = () => new Promise((r) => setTimeout(r, 0));

test('a payload is a list of names; anything malformed is dropped whole', () => {
  assert.deepEqual(fleetLinkOf({ ships: ['Arrow', '2x Cutlass Black'] }), ['Arrow', '2x Cutlass Black']);
  assert.equal(fleetLinkOf({ ships: Array(MAX_LINK_SHIPS).fill('Kite') })?.length, MAX_LINK_SHIPS);
  const bad: unknown[] = [
    null,
    undefined,
    'Arrow',
    ['Arrow'],
    {},
    { ships: 'Arrow' },
    { ships: [] },
    { ships: ['Arrow', 3] },
    { ships: ['Arrow', ''] },
    { ships: ['Arrow\nPike'] },
    { ships: ['#Arrow'] },
    { ships: ['a'.repeat(MAX_LINK_SHIP + 1)] },
    { ships: Array(MAX_LINK_SHIPS + 1).fill('Kite') },
  ];
  for (const b of bad) assert.equal(fleetLinkOf(b), null, JSON.stringify(b)?.slice(0, 60));
});

test('an entry starts as the backend lets it start (one list of examples for both)', () => {
  const v = JSON.parse(readFileSync(new URL('./fixtures/fleet-link-starts.json', import.meta.url), 'utf8')) as Record<'accepted' | 'refused', string[]>;
  for (const s of v.accepted) assert.deepEqual(fleetLinkOf({ ships: [s] }), [s], s);
  for (const s of v.refused) assert.equal(fleetLinkOf({ ships: [s] }), null, s);
});

test('closing the dialog drops the list as it came, never what the user made of it', () => {
  const L = 'Arrow\nPike';
  assert.deepEqual(boxAfterClose({ text: L, settled: L, linked: true }), { text: '', settled: '', linked: false }, 'untouched');
  for (const text of [`${L}\nKite`, 'Arrow\nMy ship', 'Arrow']) {
    const kept = boxAfterClose({ text, settled: L, linked: true });
    assert.equal(kept.text, text, 'edited');
    // Still the user's work for the next list, and still said to come from a link.
    assert.equal(onArrival({ ...kept, mode: 'file', report: false, busy: false }, 'Kite'), 'ask');
    assert.ok(kept.linked);
  }
  const own = { text: 'My ship', settled: '', linked: false };
  assert.deepEqual(boxAfterClose(own), own, 'typed text stays');
  const imported = { text: 'My ship', settled: 'My ship', linked: false };
  assert.deepEqual(boxAfterClose(imported), imported);
});

test('a list opens the import dialog only on a ready page, and never over another dialog', () => {
  const p = { ready: true, wizard: false, importOpen: false, otherDialog: false };
  assert.equal(handOver(p), 'open');
  assert.equal(handOver({ ...p, ready: false }), 'hold', 'no game data yet');
  assert.equal(handOver({ ...p, wizard: true, otherDialog: true }), 'hold');
  assert.equal(handOver({ ...p, otherDialog: true }), 'wait');
  assert.equal(handOver({ ...p, importOpen: true, otherDialog: true }), 'give', 'the import dialog itself');
});

test('a waiting list expires, and goes when the user stays away from the Ships screen', () => {
  const w = { ships: ['Arrow'], at: 1000 };
  assert.ok(!listExpired(w, 1000 + LINK_TTL_MS - 1));
  assert.ok(listExpired(w, 1000 + LINK_TTL_MS));
  // The store has runes, so its wiring is read here and run in scripts/keyboard-fleet-link.cjs.
  const app = src('lib/stores/app.svelte.ts');
  const body = (head: string) => app.slice(app.indexOf(head), app.indexOf('\n  }\n', app.indexOf(head)));
  assert.match(body('  openFleetLink('), /setTimeout\(\(\) => this\.loseFleetLink\(.*LINK_TTL_MS\)/);
  assert.match(body('  takeFleetLink('), /listExpired\(l, Date\.now\(\)\)/);
  assert.match(body('  cancelPending('), /this\.screen !== 'ships'\) this\.loseFleetLink\(/);
  assert.match(body('  go('), /this\.screen = s;[\s\S]*s !== 'ships'\) this\.loseFleetLink\(/);
  const dialog = src('components/common/UnsavedDialog.svelte');
  assert.equal(dialog.match(/onclick=\{stay\}/g)?.length, 2, 'Stay and Cancel');
  assert.match(dialog, /if \(!v && !saving\) stay\(\);/);
});

test('the box gets one line per entry, and no line the importer would skip', () => {
  assert.equal(listText(['Arrow', '2x Cutlass Black']), 'Arrow\n2x Cutlass Black');
  assert.equal(listText(['Kite, Long', 'A,B;C|D "E"']), 'Kite  Long\nA B C D  E');
  assert.equal(entriesOf('Arrow'), '1 entry');
  assert.ok(holdsList('Kite\nPike', 'Arrow\nPike'), 'edited, still the link\'s');
  for (const own of ['', 'Kite', 'Arrow 2']) assert.ok(!holdsList(own, 'Arrow\nPike'), own);
  assert.equal(entriesOf('Arrow\nPike'), '2 entries');
  // The marks are the importer's (`not_a_name`, crates/starorg-core/src/fleet/import.rs).
  const importer = readFileSync(new URL('../../crates/starorg-core/src/fleet/import.rs', import.meta.url), 'utf8');
  assert.ok(importer.includes(`line.contains([',', ';', '\\t', '"', '|'])`));
});

test('a new list never replaces the work in an open dialog', () => {
  const box = (b: Partial<ImportBox>): ImportBox => ({ mode: 'file', text: '', settled: '', report: false, busy: false, ...b });
  const L = 'Arrow\nPike';
  assert.equal(onArrival(box({}), L), 'fill', 'nothing chosen yet');
  assert.equal(onArrival(box({ mode: 'paste', text: '  \n' }), L), 'fill');
  assert.equal(onArrival(box({ mode: 'paste', text: 'My ship' }), L), 'ask', 'typed text');
  assert.equal(onArrival(box({ text: 'My ship' }), L), 'ask', 'typed text behind the file tab');
  assert.equal(onArrival(box({ busy: true }), L), 'ask', 'a file being chosen, a check or an import');
  assert.equal(onArrival(box({ report: true }), L), 'ask', 'a report of a file');
  assert.equal(onArrival(box({ mode: 'paste', text: 'Kite', settled: 'Kite' }), L), 'fill', 'an untouched older list: the latest wins');
  assert.equal(onArrival(box({ mode: 'paste', text: 'Kite 2', settled: 'Kite' }), L), 'ask', 'an edited one');
  assert.equal(onArrival(box({ mode: 'paste', text: 'Kite', settled: 'Kite', report: true }), L), 'ask');
  assert.equal(onArrival(box({ mode: 'paste', text: L, settled: L, report: true }), L), 'same');
  assert.equal(onArrival(box({ mode: 'file', text: L, settled: L, report: true }), L), 'ask', 'the report is a file one');
});

function source(first: FleetLink | null) {
  let pending = first;
  let cb: (() => void) | null = null;
  let fetches = 0;
  const s: FleetLinkSource = {
    async pendingFleetLink() {
      fetches++;
      const p = pending;
      pending = null;
      return p;
    },
    async onFleetLink(f) {
      cb = f;
      return () => void (cb = null);
    },
  };
  return { s, fetches: () => fetches, listening: () => !!cb, ring: () => cb?.(), arrive: (l: FleetLink) => ((pending = l), cb?.()) };
}

test('each list is opened once: a cold start, later links, and none after a reload', async () => {
  const m = source({ ships: ['Arrow'] });
  const seen: string[][] = [];
  const stop = watchFleetLinks(m.s, (l) => seen.push(l.ships));
  await flush();
  assert.deepEqual(seen, [['Arrow']]);
  m.arrive({ ships: ['Pike'] });
  await flush();
  assert.deepEqual(seen, [['Arrow'], ['Pike']]);
  stop();
  await flush();
  assert.ok(!m.listening());
  // The page loads again: the backend has nothing left to give.
  const after: string[][] = [];
  const stop2 = watchFleetLinks(m.s, (l) => after.push(l.ships));
  await flush();
  assert.deepEqual(after, []);
  assert.ok(m.fetches() >= 3);
  stop2();
});

test('two events for one list open it once; a failing fetch is reported', async () => {
  const m = source(null);
  const seen: FleetLink[] = [];
  const stop = watchFleetLinks(m.s, (l) => seen.push(l));
  await flush();
  m.arrive({ ships: ['Arrow'] });
  m.ring();
  await flush();
  assert.equal(seen.length, 1);
  stop();
  const errors: unknown[] = [];
  watchFleetLinks({ pendingFleetLink: async () => Promise.reject(new Error('boom')), onFleetLink: async () => () => {} }, () => assert.fail('nothing to open'), (e) => errors.push(e))();
  const stop3 = watchFleetLinks({ pendingFleetLink: async () => Promise.reject(new Error('boom')), onFleetLink: async () => () => {} }, () => assert.fail('nothing to open'), (e) => errors.push(e));
  await flush();
  assert.equal(errors.length, 1, 'only the watcher that still runs reports');
  stop3();
});

test('only the two buttons check and import; the list stays in memory', () => {
  const d = src('components/ships/FleetImportDialog.svelte');
  assert.equal(d.match(/api\.fleetImport\(/g)?.length, 2, 'the check and the import');
  assert.equal(d.match(/\bcheck\b\(\)|onclick=\{check\}/g)?.join(), 'check(),onclick={check}', 'its definition and its button');
  assert.equal(d.match(/\bconfirm\b\(\)|onclick=\{confirm\}/g)?.join(), 'confirm(),onclick={confirm}');
  const use = /function useList\(list: string\) \{[\s\S]*?\n  \}/.exec(d)![0];
  assert.doesNotMatch(use, /api\.|merge|prune|await/);
  assert.match(d, /This list came from a link\. Nothing changes until you press Import\./);
  for (const f of ['lib/fleetlink.ts', 'components/ships/FleetLinkWaiting.svelte']) assert.doesNotMatch(src(f), /localStorage|sessionStorage|console\.|toast\(/, f);
  // Nobody else reads it.
  assert.match(src('components/screens/ShipsScreen.svelte'), /ships = step === 'hold' \? null : app\.takeFleetLink\(\);/);
});
