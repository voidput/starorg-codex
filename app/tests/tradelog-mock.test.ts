// The Trade log in the browser mock: off refuses, the stamp saves a ledger, Clear holds.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { createTradeLogMock, type TradeLogSamples } from '../src/lib/contract/mock-tradelog.ts';

const SAMPLES = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8')) as TradeLogSamples;
const fail = (_: string, m: string): never => {
  throw new Error(m);
};
const mock = (param: string | null) => createTradeLogMock(SAMPLES, param, fail);

test('off refuses every command', () => {
  const { handlers: h } = mock(null);
  for (const f of [() => h.trade_log_view({ req: { channel: null, have: null } }), h.trade_log_read_old, h.trade_log_clear]) assert.throws(f, /Trade log is off\./);
});

test('a ledger the page holds is not sent again; older logs add to it and Clear empties it', () => {
  const { handlers: h } = mock('on');
  const ask = (channel: string | null, have: string | null = null) => h.trade_log_view({ req: { channel, have } });
  const first = ask(null);
  assert.equal(first.ledger?.channel, 'LIVE');
  assert.equal(ask(null, first.stamp).ledger, null);
  assert.equal(ask('PTU').ledger?.rows.length, 2);
  assert.equal(h.trade_log_read_old().old_logs.state, 'done');
  assert.ok(ask(null, first.stamp).ledger!.rows.length > first.ledger!.rows.length);
  h.trade_log_clear();
  h.trade_log_read_old();
  assert.equal(ask(null).ledger?.rows.length, 0);
});

test('the sample rows cover what a page must show', () => {
  const rows = SAMPLES.trade_log_view!.ledger!.rows;
  assert.ok(new Set(rows.map((r) => r.run_ms)).size === 2);
  assert.ok(rows.some((r) => r.result?.result != null && r.result.other_sales === 0));
  assert.ok(rows.some((r) => r.result?.result != null && r.result.other_sales > 0));
  assert.ok(rows.some((r) => r.unit === 'centi_scu' && r.result?.result === null));
  assert.ok(rows.some((r) => r.unit === 'item'));
  assert.ok(rows.some((r) => r.refused));
  assert.ok(rows.some((r) => r.name.startsWith('Unknown commodity (')));
  assert.ok(rows.some((r) => r.place === null));
});

test('the states without a trade', () => {
  assert.equal(mock('nochannel').handlers.trade_log_view({ req: { channel: null, have: null } }).status.reader, 'no-channel');
  assert.throws(mock('nochannel').handlers.trade_log_read_old, /No game channel/);
  assert.equal(mock('reading').handlers.trade_log_read_old().old_logs.state, 'reading');
  assert.throws(mock('error').handlers.trade_log_clear, /not cleared/);
});
