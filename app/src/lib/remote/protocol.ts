/**
 * The paired device's side of LAN view's protocol (app/src-tauri/src/lan/{pairing,auth}.rs;
 * docs/plans/specs/telemetry-lan-view.md). Pure functions over hmac.ts, so node tests can run
 * them against the Rust side's fixture.
 *
 * Pairing: the page knows `P` (the QR's URL fragment, or the typed code stretched), proves it
 * with `HMAC(P, "pair|nonce|name")`, shows the 4-digit check number the PC shows too, and
 * once the player accepted on the PC unwraps its device key `K_d` (checked against a tag).
 * Sessions: `HMAC(K_d, "open|nonce")` opens one; every request is signed with the session key
 * and a counter that only goes up.
 */
import { b64url, ctEq, hex, hmacSha256, normalizeCode, randomBytes, sha256, stretchCode, unb64url, unhex, utf8 } from './hmac.ts';

export type Via = 'qr' | 'code';

/** `P` from what the player has; null when it is not a valid secret or code. */
export function pairKey(via: Via, secretOrCode: string): Uint8Array | null {
  if (via === 'qr') {
    const k = unb64url(secretOrCode);
    return k && k.length === 16 ? k : null;
  }
  const c = normalizeCode(secretOrCode);
  return c ? stretchCode(c) : null;
}

export const newNonce = (): string => b64url(randomBytes(16));

export const proof = (p: Uint8Array, nonce: string, name: string): string => hex(hmacSha256(p, utf8(`pair|${nonce}|${name}`)));

export function checkNumber(p: Uint8Array, nonce: string, serverNonce: string): string {
  const m = hmacSha256(p, utf8(`check|${nonce}|${serverNonce}`));
  const n = (((m[0] << 24) >>> 0) + (m[1] << 16) + (m[2] << 8) + m[3]) % 10000;
  return String(n).padStart(4, '0');
}

/** `K_d` from the PC's answer, or null when the tag does not check out. */
export function unwrapKey(p: Uint8Array, nonce: string, serverNonce: string, device: string, wrapHex: string, tagHex: string): Uint8Array | null {
  const w = unhex(wrapHex);
  const tag = unhex(tagHex);
  if (!w || w.length !== 32 || !tag) return null;
  const pad = hmacSha256(p, utf8(`wrap|${nonce}|${serverNonce}|${device}`));
  const kd = new Uint8Array(32);
  for (let i = 0; i < 32; i++) kd[i] = w[i] ^ pad[i];
  return ctEq(hmacSha256(kd, utf8(`tag|${device}`)), tag) ? kd : null;
}

export const openMac = (kd: Uint8Array, nonce: string): string => hex(hmacSha256(kd, utf8(`open|${nonce}`)));

export const sessionKey = (kd: Uint8Array, nonce: string, serverNonce: string): Uint8Array => hmacSha256(kd, utf8(`session|${nonce}|${serverNonce}`));

export function canonical(method: string, path: string, sid: string, n: number, body: Uint8Array): string {
  return `v1\n${method}\n${path}\n${sid}\n${n}\n${hex(sha256(body))}`;
}

export function authorization(ks: Uint8Array, method: string, path: string, sid: string, n: number, body: Uint8Array): string {
  const mac = hex(hmacSha256(ks, utf8(canonical(method, path, sid, n, body))));
  return `CodexLan sid=${sid},n=${n},mac=${mac}`;
}

/** What the page keeps after pairing (this browser's storage for this address only). */
export interface Paired {
  device: string;
  /** `K_d`, hex. */
  key: string;
}

const STORE = 'codex-lan-device';

export function loadPaired(storage: Pick<Storage, 'getItem'> | null): Paired | null {
  try {
    const v = JSON.parse(storage?.getItem(STORE) ?? 'null') as Partial<Paired> | null;
    if (v && typeof v.device === 'string' && /^[0-9a-f]{16}$/.test(v.device) && typeof v.key === 'string' && unhex(v.key)?.length === 32) {
      return { device: v.device, key: v.key };
    }
  } catch {
    /* not paired */
  }
  return null;
}

export function savePaired(storage: Pick<Storage, 'setItem'> | null, p: Paired): void {
  storage?.setItem(STORE, JSON.stringify(p));
}

export function forgetPaired(storage: Pick<Storage, 'removeItem'> | null): void {
  storage?.removeItem(STORE);
}

/** The QR's secret from the page's URL fragment (`#q=...`); null without one. */
export function secretFromHash(hash: string): string | null {
  const m = /^#q=([A-Za-z0-9_-]{22})$/.exec(hash);
  return m ? m[1] : null;
}
