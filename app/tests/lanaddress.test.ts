// LAN view's address line (src/lib/lanAddress.ts) against the Rust mock's samples: the address
// in use and where it came from. Synthetic values only. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { lanAddressText } from '../src/lib/lanAddress.ts';

const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));

test('the card says which address is in use and where it came from', () => {
  assert.equal(lanAddressText(samples.lan_status), '192.168.1.20, automatic');
  assert.equal(lanAddressText(samples.lan_status_manual), '192.168.1.20, typed');
  assert.equal(lanAddressText(samples.lan_status_not_private), 'automatic: none usable');
  assert.equal(lanAddressText(samples.lan_status_unavailable), 'automatic (found when LAN view starts)');
  assert.equal(lanAddressText({ address: null, address_source: 'manual', state: 'waiting_for_telemetry' }), 'typed address');
});
