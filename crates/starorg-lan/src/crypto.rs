//! The few primitives pairing and signed requests need: SHA-256 (the workspace's `sha2`),
//! HMAC-SHA-256 (RFC 2104, written here), a constant-time compare, OS random bytes, hex,
//! base64url and the pairing code stretch. The same functions are written by hand in
//! TypeScript for the paired page (`app/src/lib/remote/hmac.ts`); both are checked against
//! the published vectors and one shared fixture (`fixtures/lan-crypto-vectors.json`).

use sha2::{Digest, Sha256};

const BLOCK: usize = 64;

/// SHA-256 of `data`.
pub fn sha256(data: &[u8]) -> [u8; 32] {
    Sha256::digest(data).into()
}

/// HMAC-SHA-256 (RFC 2104 / RFC 4231).
pub fn hmac_sha256(key: &[u8], msg: &[u8]) -> [u8; 32] {
    let mut k = [0u8; BLOCK];
    if key.len() > BLOCK {
        k[..32].copy_from_slice(&sha256(key));
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let mut inner = Sha256::new();
    inner.update(k.map(|b| b ^ 0x36));
    inner.update(msg);
    let inner: [u8; 32] = inner.finalize().into();
    let mut outer = Sha256::new();
    outer.update(k.map(|b| b ^ 0x5c));
    outer.update(inner);
    outer.finalize().into()
}

/// Equal length and equal bytes, in time that depends only on the length.
pub fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b) {
        diff |= x ^ y;
    }
    // Keep the loop from being cut short by the optimiser.
    std::hint::black_box(diff) == 0
}

/// `n` bytes from the OS random source.
pub fn random_bytes<const N: usize>() -> Result<[u8; N], String> {
    let mut b = [0u8; N];
    getrandom::fill(&mut b).map_err(|_| "the system's random source failed".to_string())?;
    Ok(b)
}

/// Lower-case hex.
pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Lower- or upper-case hex to bytes; `None` for an odd length or another character.
pub fn unhex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok())
        .collect()
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// Base64url without padding (RFC 4648 section 5).
pub fn b64url(b: &[u8]) -> String {
    let mut out = String::with_capacity(b.len().div_ceil(3) * 4);
    for chunk in b.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |acc, (i, x)| acc | (u32::from(*x) << (16 - 8 * i)));
        let chars = chunk.len() + 1;
        for i in 0..chars {
            out.push(B64[((n >> (18 - 6 * i)) & 63) as usize] as char);
        }
    }
    out
}

/// Base64url without padding to bytes; `None` for any other character or a bad length.
pub fn unb64url(s: &str) -> Option<Vec<u8>> {
    if s.len() % 4 == 1 {
        return None;
    }
    let val = |c: u8| B64.iter().position(|x| *x == c).map(|p| p as u32);
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    for chunk in s.as_bytes().chunks(4) {
        let mut n = 0u32;
        for (i, c) in chunk.iter().enumerate() {
            n |= val(*c)? << (18 - 6 * i);
        }
        for i in 0..chunk.len() - 1 {
            out.push((n >> (16 - 8 * i)) as u8);
        }
    }
    // Reject non-canonical trailing bits, so one value has one spelling.
    (b64url(&out) == s).then_some(out)
}

/// The pairing code's alphabet: digits and capitals without 0, 1, I, L and O (31 symbols).
pub const CODE_ALPHABET: &[u8; 31] = b"23456789ABCDEFGHJKMNPQRSTUVWXYZ";
/// Symbols in a pairing code (shown as `XXXX-XXXX`; about 40 bits).
pub const CODE_LEN: usize = 8;
/// HMAC rounds of [`stretch_code`].
pub const STRETCH_ROUNDS: u32 = 10_000;

/// A typed code as the user may enter it, normalised: capitals, no dash or space. `None`
/// unless it is [`CODE_LEN`] symbols of [`CODE_ALPHABET`].
pub fn normalize_code(typed: &str) -> Option<String> {
    let s: String = typed
        .chars()
        .filter(|c| !matches!(c, '-' | ' '))
        .map(|c| c.to_ascii_uppercase())
        .collect();
    (s.len() == CODE_LEN && s.bytes().all(|b| CODE_ALPHABET.contains(&b))).then_some(s)
}

/// The pairing key from a typed code: `x1 = HMAC(code, "codex-lan/v1/code")`, then
/// `x(i+1) = HMAC(code, x(i))`, [`STRETCH_ROUNDS`] rounds in all. This slows an offline guess;
/// it does not make 40 bits strong (the spec says so).
pub fn stretch_code(normalized: &str) -> [u8; 32] {
    let key = normalized.as_bytes();
    let mut x = hmac_sha256(key, b"codex-lan/v1/code");
    for _ in 1..STRETCH_ROUNDS {
        x = hmac_sha256(key, &x);
    }
    x
}

/// A new pairing code from the OS random source (rejection sampling, no bias).
pub fn new_code() -> Result<String, String> {
    let mut out = String::with_capacity(CODE_LEN);
    while out.len() < CODE_LEN {
        let [b] = random_bytes::<1>()?;
        // 248 = 8 * 31: values above it would favour the first symbols.
        if b < 248 {
            out.push(CODE_ALPHABET[(b % 31) as usize] as char);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_published_vectors() {
        // FIPS 180-2 appendix B.
        assert_eq!(
            hex(&sha256(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            hex(&sha256(b"")),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            hex(&sha256(
                b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"
            )),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn hmac_rfc4231_vectors() {
        let case = |key: Vec<u8>, data: &[u8], want: &str| {
            assert_eq!(hex(&hmac_sha256(&key, data)), want);
        };
        case(
            vec![0x0b; 20],
            b"Hi There",
            "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7",
        );
        case(
            b"Jefe".to_vec(),
            b"what do ya want for nothing?",
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843",
        );
        case(
            vec![0xaa; 20],
            &[0xdd; 50],
            "773ea91e36800e46854db8ebd09181a72959098b3ef8c122d9635514ced565fe",
        );
        case(
            (1..=25).collect(),
            &[0xcd; 50],
            "82558a389a443c0ea4cc819899f2083a85f0faa3e578f8077a2e3ff46729665b",
        );
        case(
            vec![0xaa; 131],
            b"Test Using Larger Than Block-Size Key - Hash Key First",
            "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54",
        );
        case(
            vec![0xaa; 131],
            b"This is a test using a larger than block-size key and a larger than block-size data. The key needs to be hashed before being used by the HMAC algorithm.",
            "9b09ffa71b942fcb27635fbcd5b0e944bfdc63644f0713938a7f51535c3a35e2",
        );
    }

    #[test]
    fn constant_time_compare() {
        assert!(ct_eq(b"abc", b"abc"));
        assert!(!ct_eq(b"abc", b"abd"));
        assert!(!ct_eq(b"abc", b"ab"));
        assert!(ct_eq(b"", b""));
    }

    #[test]
    fn hex_and_b64url_round_trip() {
        for n in 0..40u8 {
            let b: Vec<u8> = (0..n).map(|i| i.wrapping_mul(37).wrapping_add(n)).collect();
            assert_eq!(unhex(&hex(&b)).unwrap(), b);
            assert_eq!(unb64url(&b64url(&b)).unwrap(), b, "{n}");
        }
        assert_eq!(b64url(b"foobar"), "Zm9vYmFy");
        assert_eq!(b64url(b"fo"), "Zm8");
        assert_eq!(b64url(&[0xfb, 0xff]), "-_8");
        for bad in ["a", "Zm8=", "Zm+v", "Zm9", "Zm9v!"] {
            // "Zm9" decodes as two bytes with stray bits: refused.
            if bad == "Zm9" {
                assert!(unb64url(bad).is_none());
                continue;
            }
            assert!(unb64url(bad).is_none(), "{bad}");
        }
        assert!(unhex("abc").is_none());
        assert!(unhex("zz").is_none());
    }

    #[test]
    fn codes_are_normalized_and_new_ones_valid() {
        assert_eq!(normalize_code("abcd-efgh").as_deref(), Some("ABCDEFGH"));
        assert_eq!(normalize_code(" 2345 6789 ").as_deref(), Some("23456789"));
        assert!(normalize_code("ABCD-EFG").is_none());
        assert!(
            normalize_code("ABCD-EFGI").is_none(),
            "I is not in the alphabet"
        );
        assert!(normalize_code("ABCD-EFG0").is_none());
        for _ in 0..50 {
            let c = new_code().unwrap();
            assert_eq!(normalize_code(&c).as_deref(), Some(c.as_str()));
        }
    }

    /// The fixture both languages read: the TS test checks the same expected values.
    #[test]
    fn cross_language_fixture() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/lan-crypto-vectors.json"
        );
        let v: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        for c in v["hmac"].as_array().unwrap() {
            let key = unhex(c["key_hex"].as_str().unwrap()).unwrap();
            let msg = c["msg"].as_str().unwrap();
            assert_eq!(
                hex(&hmac_sha256(&key, msg.as_bytes())),
                c["mac_hex"].as_str().unwrap(),
                "{msg}"
            );
        }
        for c in v["sha256"].as_array().unwrap() {
            let msg = c["msg"].as_str().unwrap();
            assert_eq!(
                hex(&sha256(msg.as_bytes())),
                c["hash_hex"].as_str().unwrap()
            );
        }
        for c in v["stretch"].as_array().unwrap() {
            let code = normalize_code(c["code"].as_str().unwrap()).unwrap();
            assert_eq!(hex(&stretch_code(&code)), c["key_hex"].as_str().unwrap());
        }
        for c in v["b64url"].as_array().unwrap() {
            let b = unhex(c["hex"].as_str().unwrap()).unwrap();
            assert_eq!(b64url(&b), c["text"].as_str().unwrap());
        }
    }
}
