// LAN view's pairing QR code on the PC's card (src/lib/lanQr.ts, mock-lan.ts) against the Rust
// mock's samples: an <img> data URL of the SVG Rust drew, only while a window is open.
// Synthetic values only (the sample's fake URL). Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { lanQrSrc } from '../src/lib/lanQr.ts';
import { createLanMock, lanMockFor } from '../src/lib/contract/mock-lan.ts';

const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));
const fail = (code: string, message: string): never => {
  throw new Error(`${code}: ${message}`);
};

test('the QR code is a data URL of the SVG, black on white, with no script', () => {
  const qr = samples.lan_pair_qr;
  const src = lanQrSrc(qr);
  assert.ok(src.startsWith('data:image/svg+xml;base64,'));
  assert.equal(atob(src.slice(src.indexOf(',') + 1)), qr.svg);
  assert.match(qr.svg, /<svg [^>]*viewBox="0 0 41 41"/);
  assert.ok(qr.svg.includes('fill="#ffffff"') && qr.svg.includes('fill="#000000"'));
  assert.ok(!/script|href|#q=/.test(qr.svg));
  assert.equal(qr.expires_ms, samples.lan_status.pairing.expires_ms);
  assert.equal(samples.lan_pair_qr_closed, null);
});

test('a build without LAN view has no code; the demo has one only while its window is open', () => {
  const off = createLanMock(samples.lan_status_unavailable, fail).handlers;
  assert.equal(off.lan_pair_qr(), null);
  const demo = createLanMock(undefined, fail, { status: samples.lan_status, qr: samples.lan_pair_qr }).handlers;
  assert.deepEqual(demo.lan_pair_qr(), samples.lan_pair_qr);
  assert.equal(demo.lan_pair_cancel().pairing, null);
  assert.equal(demo.lan_pair_qr(), null);
  assert.ok(demo.lan_pair_begin().pairing);
  assert.deepEqual(demo.lan_pair_qr(), samples.lan_pair_qr);
});

test('the mock never shows an open pairing window without its QR code', () => {
  for (const param of ['on', 'pairing']) {
    const { sample, demo } = lanMockFor(param, samples);
    const h = createLanMock(sample, fail, demo).handlers;
    assert.ok(h.lan_status().available, param);
    if (h.lan_status().pairing) assert.deepEqual(h.lan_pair_qr(), samples.lan_pair_qr, param);
  }
  // By default (any other value): a shipped build on first run, LAN view off, no device.
  for (const param of [null, 'off', 'bogus']) {
    const { sample, demo } = lanMockFor(param, samples);
    const st = createLanMock(sample, fail, demo).handlers.lan_status();
    assert.equal(st.available, true, String(param));
    assert.equal(st.settings.enabled, false, String(param));
    assert.equal(st.state, 'off', String(param));
    assert.equal(st.pairing, null, String(param));
    assert.deepEqual(st.devices, [], String(param));
  }
  // `unavailable`: a build without LAN view.
  const { sample, demo } = lanMockFor('unavailable', samples);
  assert.equal(demo, null);
  assert.equal(createLanMock(sample, fail, demo).handlers.lan_status().available, false);
});
