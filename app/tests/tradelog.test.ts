// The Trade log page's words, filters and sums (lib/tradelog.ts), and its place in the sidebar.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import type { TradeLogView } from '../src/lib/contract/tradelog.ts';
import { navGroups, navItems, isScreen } from '../src/lib/nav.ts';
import { NO_FILTER, TEXT, amount, commoditiesOf, filterRows, logName, money, oldLogsSpoken, oldLogsText, readerView, refusedText, resultOf, rowsOf, sessionsOf, unitPrice, validFilter, when, whenLines, whenShort, whereOf } from '../src/lib/tradelog.ts';

const SAMPLES = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8')) as { trade_log_view: TradeLogView };
const ledger = SAMPLES.trade_log_view.ledger!;
const rows = rowsOf(ledger);

test('amounts and prices', () => {
  assert.deepEqual([money(12_500), money(12_500, true), money(-800, true), money(0, true), money(-0.4, true)], ['12,500', '+12,500', '−800', '0', '0']);
  assert.deepEqual([amount(3200, 'centi_scu'), amount(50, 'centi_scu'), amount(7, 'item'), amount(1, 'item')], ['32 SCU', '0.5 SCU', '7 items', '1 item']);
  assert.deepEqual([unitPrice(195_200, 3200, 'centi_scu'), unitPrice(26_600, 7, 'item'), unitPrice(25, 1000, 'centi_scu'), unitPrice(5, 0, 'item')], ['6,100', '3,800 each', '2.5', null]);
});

test('names of the log are made readable, and the hover has them as logged', () => {
  assert.equal(logName('SCShop_Admin_lt_base_g'), 'Admin lt base g');
  assert.equal(logName('SCShop_'), 'SCShop_');
  assert.deepEqual(whereOf({ place: 'Example_Station', shop: 'SCShop_Example_Admin' }), { text: 'Example Station', full: 'Place: Example_Station. Shop: SCShop_Example_Admin.' });
  assert.equal(whereOf({ place: null, shop: 'SCShop_Example_Admin' }).text, 'Example Admin');
  assert.deepEqual(['InvalidQuantityError', 'unknown', 'Error', 'NotEnough_Funds'].map(refusedText), ['Invalid quantity', 'No reason in the log', 'No reason in the log', 'Not enough funds']);
});

test('the filters: session, commodity and side; one the list no longer has is dropped', () => {
  assert.equal(filterRows(rows, NO_FILTER).length, rows.length);
  const session = sessionsOf(ledger)[0]!;
  assert.equal(filterRows(rows, { ...NO_FILTER, session: session.run_ms }).length, session.sums.trades);
  assert.ok(filterRows(rows, { ...NO_FILTER, side: 'sell' }).every((r) => r.side === 'sell'));
  const [first] = commoditiesOf(rows);
  assert.ok(filterRows(rows, { ...NO_FILTER, commodity: first!.id }).length > 0);
  assert.equal(new Set(commoditiesOf(rows).map((c) => c.id)).size, new Set(rows.map((r) => r.commodity)).size);
  assert.deepEqual(validFilter({ session: 1, commodity: 'gone', side: 'buy' }, rows), { session: null, commodity: null, side: 'buy' });
  assert.deepEqual([rowsOf(null), sessionsOf(null)], [[], []]);
});

test('a result is a number only when a sale was matched', () => {
  assert.equal(resultOf(rows, ledger.sums.result), ledger.sums.result);
  assert.equal(resultOf(rows.filter((r) => r.side === 'buy'), 0), null);
  assert.equal(resultOf(rows, 0, 1), null, 'a session with no sale');
});

test('the reader and the older logs in words', () => {
  for (const reader of ['stopped', 'starting', 'no-channel', 'no-log', 'catching-up', 'following'] as const) {
    const v = readerView({ reader, channel: 'LIVE' });
    assert.ok(v.label && v.hint.endsWith('.'), reader);
  }
  const old = { state: 'idle', channel: 'LIVE', files: 0, files_read: 0, files_failed: 0 } as const;
  assert.equal(oldLogsText(old), null);
  assert.equal(oldLogsText({ ...old, state: 'reading' }), 'Looking for older logs of LIVE');
  assert.equal(oldLogsText({ ...old, state: 'reading', files: 214, files_read: 86, files_failed: 1 }), 'Reading 214 older logs of LIVE: 87 done');
  assert.equal(oldLogsText({ ...old, state: 'done' }), 'No unread older logs of LIVE.');
  assert.equal(oldLogsText({ ...old, state: 'done', files: 3, files_read: 2, files_failed: 1 }), 'Read 2 older logs of LIVE. 1 older log could not be read. Press the button to try again.');
});

test('a screen reader hears the start and the end of a pass, not each count', () => {
  const at = (files_read: number, state: 'reading' | 'done' = 'reading') => oldLogsSpoken({ state, channel: 'LIVE', files: 214, files_read, files_failed: 0 });
  assert.equal(at(1), 'Reading 214 older logs of LIVE');
  assert.equal(at(1), at(150));
  assert.equal(at(214, 'done'), 'Read 214 older logs of LIVE.');
  assert.equal(oldLogsSpoken({ state: 'idle', channel: null, files: 0, files_read: 0, files_failed: 0 }), '');
});

test('a time has its year only when it is another one', () => {
  const at = new Date(2026, 10, 12, 14, 5).getTime();
  assert.ok(!when(at, new Date(2026, 11, 1).getTime()).includes('2026'));
  assert.ok(when(at, new Date(2027, 0, 1).getTime()).includes('2026'));
  const lines = (now: Date) => whenLines(at, now.getTime());
  assert.ok(!lines(new Date(2026, 11, 1)).date.includes('2026'));
  assert.ok(lines(new Date(2027, 0, 1)).date.includes('2026'));
  assert.match(lines(new Date(2027, 0, 1)).time, /05/);
  assert.equal(whenShort(at, new Date(2026, 11, 1).getTime()), when(at, new Date(2026, 11, 1).getTime()));
  const [short, long] = [whenShort, when].map((f) => f(at, new Date(2027, 0, 1).getTime()));
  assert.ok(short!.includes('26') && short!.length < long!.length);
});

test('no text calls a result a profit or money earned', () => {
  const page = ['../src/components/screens/TradeLogScreen.svelte', '../src/components/settings/plugins/TradeLogPluginPage.svelte'].map((p) => readFileSync(new URL(p, import.meta.url), 'utf8')).join('\n');
  assert.doesNotMatch(`${page}\n${Object.values(TEXT).join('\n')}`, /profit|earned|earnings/i);
  assert.match(page, /TEXT\.note/);
  assert.equal(TEXT.note, 'From the requests in your game log. The game does not log that a trade went through.');
});

test('Trade log shows in the My stuff group while it is on, with Live telemetry off too', () => {
  const mine = (trades: boolean) => navGroups(false, false, { devices: false, trades, without: [] }).find((g) => g.id === 'mine')?.items.at(-1)?.id;
  assert.equal(mine(true), 'trades');
  assert.equal(mine(false), 'blueprints');
  assert.ok(isScreen('trades') && !navItems(true, true).some((i) => i.id === 'trades'));
});
