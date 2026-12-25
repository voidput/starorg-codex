/**
 * The paired device's side of LAN view's protocol (app/src-tauri/src/lan/{pairing,auth}.rs;
 * docs/plans/specs/telemetry-lan-view.md). Pure functions over hmac.ts, so node tests can run
 * them against the Rust side's fixture.
 *
 * Pairing: the page knows `P` (the QR's URL fragment, or the typed code stretched), proves it
 * with `HMAC(P, "pair|nonce|name")`, shows the 4-digit check number the PC shows too, and
 * polls with `HMAC(P, "wait|request")`, and once the player accepted on the PC unwraps its
 * device key `K_d` (checked against a tag). Sessions: the PC hands out a one-time challenge,
 * `HMAC(K_d, "open|nonce|challenge")` opens one; every request is signed with the session key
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

export const waitProof = (p: Uint8Array, request: string): string => hex(hmacSha256(p, utf8(`wait|${request}`)));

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

export const openMac = (kd: Uint8Array, nonce: string, challenge: string): string => hex(hmacSha256(kd, utf8(`open|${nonce}|${challenge}`)));

export const sessionKey = (kd: Uint8Array, nonce: string, serverNonce: string): Uint8Array => hmacSha256(kd, utf8(`session|${nonce}|${serverNonce}`));

export function canonical(method: string, path: string, sid: string, n: number, body: Uint8Array): string {
  return `v1\n${method}\n${path}\n${sid}\n${n}\n${hex(sha256(body))}`;
}

export function authorization(ks: Uint8Array, method: string, path: string, sid: string, n: number, body: Uint8Array): string {
  const mac = hex(hmacSha256(ks, utf8(canonical(method, path, sid, n, body))));
  return `CodexLan sid=${sid},n=${n},mac=${mac}`;
}

/** What the page keeps after pairing (this browser's storage for this origin: the PC's address
 *  and port; another network's host at the same address and port is the same origin to the
 *  browser, see the spec's residual risks). */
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

/** A pairing the player has started on this page and not finished: kept for this tab only
 *  (sessionStorage), so a refresh while the PC still asks goes on waiting for its answer. */
export interface PendingPair {
  via: Via;
  /** The QR's secret or the typed code. */
  code: string;
  nonce: string;
  name: string;
  request: string;
  server_nonce: string;
  /** Unix ms when the PC took the request. */
  at: number;
}

const PENDING = 'codex-lan-pairing';
const SECRET = 'codex-lan-secret';
/** How long a started pairing, or a scanned code, is worth coming back to. */
export const PENDING_MS = 5 * 60_000;

type TabStore = Pick<Storage, 'getItem' | 'setItem' | 'removeItem'> | null;

function readTab(storage: TabStore, key: string, now: number): Record<string, unknown> | null {
  try {
    const v = JSON.parse(storage?.getItem(key) ?? 'null') as Record<string, unknown> | null;
    if (v && typeof v.at === 'number' && now >= v.at && now - v.at < PENDING_MS) return v;
    storage?.removeItem(key);
  } catch {
    /* nothing kept */
  }
  return null;
}
function writeTab(storage: TabStore, key: string, v: unknown): void {
  try {
    storage?.setItem(key, JSON.stringify(v));
  } catch {
    /* remembered while open only */
  }
}

export const savePending = (storage: TabStore, p: PendingPair): void => writeTab(storage, PENDING, p);

export function loadPending(storage: TabStore, now: number): PendingPair | null {
  const v = readTab(storage, PENDING, now);
  if (!v || (v.via !== 'qr' && v.via !== 'code')) return null;
  for (const k of ['code', 'nonce', 'name', 'request', 'server_nonce'] as const) if (typeof v[k] !== 'string') return null;
  return v as unknown as PendingPair;
}

/** The scanned code, kept until it is used or refused: the address bar no longer has it. */
export const saveSecret = (storage: TabStore, secret: string, now: number): void => writeTab(storage, SECRET, { secret, at: now });

export function loadSecret(storage: TabStore, now: number): string | null {
  const s = readTab(storage, SECRET, now)?.secret;
  return typeof s === 'string' ? secretFromHash(`#q=${s}`) : null;
}

export function forgetPending(storage: TabStore): void {
  try {
    storage?.removeItem(PENDING);
    storage?.removeItem(SECRET);
  } catch {
    /* nothing kept */
  }
}

/** The QR's secret from the page's URL fragment (`#q=...`); null without one. */
export function secretFromHash(hash: string): string | null {
  const m = /^#q=([A-Za-z0-9_-]{22})$/.exec(hash);
  return m ? m[1] : null;
}
