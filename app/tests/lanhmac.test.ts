// LAN view's hand-written SHA-256 / HMAC (src/lib/remote/hmac.ts) and the device's side of
// the protocol (src/lib/remote/protocol.ts) against the published test vectors and the
// fixture the Rust side checks too (fixtures/lan-crypto-vectors.json). Synthetic values only.
// Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { b64url, ctEq, hex, hmacSha256, normalizeCode, sha256, stretchCode, unb64url, unhex, utf8 } from '../src/lib/remote/hmac.ts';
import { authorization, canonical, checkNumber, loadPaired, openMac, pairKey, proof, secretFromHash, sessionKey, unwrapKey, waitProof } from '../src/lib/remote/protocol.ts';

const v = JSON.parse(readFileSync(new URL('../../fixtures/lan-crypto-vectors.json', import.meta.url), 'utf8'));
const bytes = (h: string) => unhex(h) as Uint8Array;

test('SHA-256: FIPS 180-4 examples and the fixture', () => {
  assert.equal(hex(sha256(utf8('abc'))), 'ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad');
  assert.equal(
    hex(sha256(utf8('abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq'))),
    '248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1',
  );
  assert.equal(hex(sha256(new Uint8Array(1_000_000).fill(0x61))), 'cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0');
  for (const c of v.sha256) assert.equal(hex(sha256(utf8(c.msg))), c.hash_hex, c.msg);
});

test('HMAC-SHA256: RFC 4231 cases and the fixture', () => {
  const rfc: [string, Uint8Array, string][] = [
    ['0b'.repeat(20), utf8('Hi There'), 'b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7'],
    ['4a656665', utf8('what do ya want for nothing?'), '5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843'],
    ['aa'.repeat(20), new Uint8Array(50).fill(0xdd), '773ea91e36800e46854db8ebd09181a72959098b3ef8c122d9635514ced565fe'],
    ['aa'.repeat(131), utf8('Test Using Larger Than Block-Size Key - Hash Key First'), '60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54'],
  ];
  for (const [k, m, mac] of rfc) assert.equal(hex(hmacSha256(bytes(k), m)), mac);
  for (const c of v.hmac) assert.equal(hex(hmacSha256(bytes(c.key_hex), utf8(c.msg))), c.mac_hex, c.msg);
});

test('base64url, hex and the constant-time compare', () => {
  for (const c of v.b64url) {
    assert.equal(b64url(bytes(c.hex)), c.text);
    assert.deepEqual(unb64url(c.text), bytes(c.hex));
  }
  assert.equal(unb64url('A'), null);
  assert.equal(unb64url('_x'), null, 'not canonical');
  assert.equal(unb64url('ab+/'), null);
  assert.equal(unhex('abc'), null);
  assert.equal(unhex('zz'), null);
  assert.ok(ctEq(bytes('0102'), bytes('0102')));
  assert.ok(!ctEq(bytes('0102'), bytes('0103')));
  assert.ok(!ctEq(bytes('0102'), bytes('01')));
});

test('pairing codes: normalised and stretched as the Rust side does', () => {
  for (const c of v.stretch) {
    const n = normalizeCode(c.code);
    assert.ok(n, c.code);
    assert.equal(hex(stretchCode(n)), c.key_hex);
  }
  assert.equal(normalizeCode('2345 6789'), '23456789');
  assert.equal(normalizeCode('abcd-efgh'), 'ABCDEFGH');
  for (const bad of ['0000-0000', 'ABCD-EFG', 'ABCD-EFGHJ', 'IIII-LLLL', '']) assert.equal(normalizeCode(bad), null, bad);
});

test('the protocol fixture: device key, session key and a signed request', () => {
  const p = v.protocol;
  const kd = hmacSha256(bytes(p.master_hex), utf8(`codex-lan/v1/device|${p.device}`));
  assert.equal(hex(kd), p.device_key_hex);
  const ks = sessionKey(kd, p.session.nonce, p.session.server_nonce);
  assert.equal(hex(ks), p.session_key_hex);
  const r = p.request;
  assert.equal(canonical(r.method, r.path, r.sid, r.n, utf8(r.body)), r.canonical);
  assert.equal(authorization(ks, r.method, r.path, r.sid, r.n, utf8(r.body)), `CodexLan sid=${r.sid},n=${r.n},mac=${r.mac_hex}`);
  assert.equal(openMac(kd, p.open.nonce, p.open.challenge), p.open.mac_hex);
  assert.equal(openMac(kd, 'nonce-a', 'challenge-c'), v.hmac.find((h: { msg: string }) => h.msg === 'open|nonce-a|challenge-c').mac_hex);
  assert.equal(waitProof(bytes(p.wait.key_hex), p.wait.request), p.wait.proof_hex);
});

test('pairing: proof, check number and the wrapped key round trip', () => {
  const secret = b64url(new Uint8Array(16).fill(3));
  const pk = pairKey('qr', secret);
  assert.ok(pk);
  assert.equal(pairKey('qr', 'short'), null);
  assert.equal(pairKey('code', 'nope'), null);
  assert.equal(proof(pk, 'n0nce-0123456789ab', 'Tablet').length, 64);
  const check = checkNumber(pk, 'n0nce-0123456789ab', 'server-nonce-xyz0');
  assert.match(check, /^\d{4}$/);
  // Wrap as the PC does (K_d XOR HMAC(P, wrap|...)), with the tag.
  const kd = new Uint8Array(32).fill(9);
  const pad = hmacSha256(pk, utf8('wrap|n0nce-0123456789ab|server-nonce-xyz0|0011223344556677'));
  const w = kd.map((b, i) => b ^ pad[i]);
  const tag = hmacSha256(kd, utf8('tag|0011223344556677'));
  assert.deepEqual(unwrapKey(pk, 'n0nce-0123456789ab', 'server-nonce-xyz0', '0011223344556677', hex(w), hex(tag)), kd);
  assert.equal(unwrapKey(pk, 'n0nce-0123456789ab', 'server-nonce-xyz0', '0011223344556677', hex(w), '00'.repeat(32)), null);
});

test('the page reads only a well-formed fragment and stored device', () => {
  assert.equal(secretFromHash('#q=' + 'A'.repeat(22)), 'A'.repeat(22));
  assert.equal(secretFromHash('#q=short'), null);
  assert.equal(secretFromHash('#x=' + 'A'.repeat(22)), null);
  const store = (s: string | null) => ({ getItem: () => s });
  assert.equal(loadPaired(store(null)), null);
  assert.equal(loadPaired(store('{bad')), null);
  assert.equal(loadPaired(store(JSON.stringify({ device: 'x', key: '00'.repeat(32) }))), null);
  assert.deepEqual(loadPaired(store(JSON.stringify({ device: '0011223344556677', key: '00'.repeat(32) }))), { device: '0011223344556677', key: '00'.repeat(32) });
});
