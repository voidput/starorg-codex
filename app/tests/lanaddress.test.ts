// LAN view's address line (src/lib/lanAddress.ts) against the Rust mock's samples: the address
// in use and where it came from. Synthetic values only. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { lanAddressLabel, lanAddressText } from '../src/lib/lanAddress.ts';

const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));

test('the card says which address is in use and where it came from', () => {
  assert.equal(lanAddressText(samples.lan_status), '192.168.1.20, automatic');
  assert.equal(lanAddressText(samples.lan_status_manual), '192.168.1.20, typed');
  assert.equal(lanAddressText(samples.lan_status_not_private), 'automatic: none usable');
  assert.equal(lanAddressText(samples.lan_status_unavailable), 'automatic (found when LAN view starts)');
  assert.equal(lanAddressText({ address: null, address_source: 'manual', state: 'waiting_for_telemetry' }), 'typed address');
});

test('"in use" only while listening (a failed bind shows the address tried)', () => {
  assert.equal(lanAddressLabel(samples.lan_status), 'Address in use');
  assert.equal(lanAddressLabel(samples.lan_status_port_in_use), 'Address');
  assert.equal(lanAddressLabel(samples.lan_status_not_private), 'Address');
  assert.equal(lanAddressLabel({ state: 'failed' }), 'Address');
});
