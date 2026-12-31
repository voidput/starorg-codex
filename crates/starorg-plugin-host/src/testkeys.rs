//! Signing keys made while a test runs (spec 22.15), so that no private key is ever in the
//! repository. Test code only: the feature `test-packages` is asked for by dev-dependencies.
//! A signature is what `tauri signer sign --app-version <version>` writes: a prehashed minisign
//! signature with a `version:` field, wrapped once in base64.

use std::io::{Cursor, Write};

use ring::rand::SecureRandom;
use ring::signature::{Ed25519KeyPair, KeyPair};

/// One key pair, gone with the test.
pub struct TestKey {
    pair: Ed25519KeyPair,
    id: [u8; 8],
}

impl Default for TestKey {
    fn default() -> TestKey {
        TestKey::new()
    }
}

impl TestKey {
    pub fn new() -> TestKey {
        let random = ring::rand::SystemRandom::new();
        let (mut seed, mut id) = ([0; 32], [0; 8]);
        random.fill(&mut seed).unwrap();
        random.fill(&mut id).unwrap();
        let pair = Ed25519KeyPair::from_seed_unchecked(&seed).unwrap();
        TestKey { pair, id }
    }

    /// Another key pair that carries the id of this one, as anybody can make it.
    pub fn twin(&self) -> TestKey {
        TestKey {
            id: self.id,
            ..TestKey::new()
        }
    }

    /// The line of its `.pub` file.
    pub fn line(&self) -> String {
        let mut raw = b"Ed".to_vec();
        raw.extend_from_slice(&self.id);
        raw.extend_from_slice(self.pair.public_key().as_ref());
        base64(&raw)
    }

    /// Its `.pub` file as `tauri signer generate` writes it: the text wrapped once in base64.
    pub fn wrapped_pub(&self) -> String {
        base64(format!("untrusted comment: minisign public key\n{}\n", self.line()).as_bytes())
    }

    /// The `.sig` file for `bytes`.
    pub fn sign(&self, bytes: &[u8], version: &str) -> Vec<u8> {
        let signature = self.pair.sign(&blake2b(bytes));
        let mut raw = b"ED".to_vec();
        raw.extend_from_slice(&self.id);
        raw.extend_from_slice(signature.as_ref());
        let comment = format!("timestamp:1\tfile:made-up\tversion:{version}");
        let global = [signature.as_ref(), comment.as_bytes()].concat();
        let text = format!(
            "untrusted comment: made up\n{}\ntrusted comment: {comment}\n{}\n",
            base64(&raw),
            base64(self.pair.sign(&global).as_ref()),
        );
        base64(text.as_bytes()).into_bytes()
    }

    /// The same with `key`, a `.pub` text, beside them.
    pub fn bundle_with(&self, version: &str, files: &[(&str, &[u8])], key: &str) -> Vec<u8> {
        let package = zip(files);
        let signature = self.sign(&package, version);
        zip(&[
            ("made-up.scplugin", &package),
            ("made-up.scplugin.sig", &signature),
            ("made-up.pub", key.as_bytes()),
        ])
    }

    /// A bundle as the user picks it: the package of these `files` and its signature.
    pub fn bundle(&self, version: &str, files: &[(&str, &[u8])]) -> Vec<u8> {
        let package = zip(files);
        let signature = self.sign(&package, version);
        zip(&[
            ("made-up.scplugin", &package),
            ("made-up.scplugin.sig", &signature),
        ])
    }
}

fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let deflated = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (name, body) in files {
        w.start_file(*name, deflated).unwrap();
        w.write_all(body).unwrap();
    }
    w.finish().unwrap().into_inner()
}

/// Standard base64 with padding.
pub fn base64(bytes: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = (0..3).fold(0u32, |n, i| {
            n << 8 | u32::from(chunk.get(i).copied().unwrap_or(0))
        });
        for i in 0..4 {
            out.push(if i <= chunk.len() {
                char::from(A[(n >> (18 - 6 * i)) as usize & 63])
            } else {
                '='
            });
        }
    }
    out
}

/// BLAKE2b with 64 bytes of output and no key (RFC 7693): the hash of a prehashed signature.
fn blake2b(data: &[u8]) -> [u8; 64] {
    const IV: [u64; 8] = [
        0x6a09_e667_f3bc_c908,
        0xbb67_ae85_84ca_a73b,
        0x3c6e_f372_fe94_f82b,
        0xa54f_f53a_5f1d_36f1,
        0x510e_527f_ade6_82d1,
        0x9b05_688c_2b3e_6c1f,
        0x1f83_d9ab_fb41_bd6b,
        0x5be0_cd19_137e_2179,
    ];
    const SIGMA: [[usize; 16]; 10] = [
        [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
        [14, 10, 4, 8, 9, 15, 13, 6, 1, 12, 0, 2, 11, 7, 5, 3],
        [11, 8, 12, 0, 5, 2, 15, 13, 10, 14, 3, 6, 7, 1, 9, 4],
        [7, 9, 3, 1, 13, 12, 11, 14, 2, 6, 5, 10, 4, 0, 15, 8],
        [9, 0, 5, 7, 2, 4, 10, 15, 14, 1, 11, 12, 6, 8, 3, 13],
        [2, 12, 6, 10, 0, 11, 8, 3, 4, 13, 7, 5, 15, 14, 1, 9],
        [12, 5, 1, 15, 14, 13, 4, 10, 0, 7, 6, 3, 9, 2, 8, 11],
        [13, 11, 7, 14, 12, 1, 3, 9, 5, 0, 15, 4, 8, 6, 2, 10],
        [6, 15, 14, 9, 11, 3, 0, 8, 12, 2, 13, 7, 1, 4, 10, 5],
        [10, 2, 8, 4, 7, 6, 1, 5, 15, 11, 9, 14, 3, 12, 13, 0],
    ];
    const MIX: [[usize; 4]; 8] = [
        [0, 4, 8, 12],
        [1, 5, 9, 13],
        [2, 6, 10, 14],
        [3, 7, 11, 15],
        [0, 5, 10, 15],
        [1, 6, 11, 12],
        [2, 7, 8, 13],
        [3, 4, 9, 14],
    ];
    let mut h = IV;
    h[0] ^= 0x0101_0040;
    let blocks = data.len().div_ceil(128).max(1);
    for n in 0..blocks {
        let part = &data[n * 128..data.len().min((n + 1) * 128)];
        let mut block = [0u8; 128];
        block[..part.len()].copy_from_slice(part);
        let m: [u64; 16] = std::array::from_fn(|i| {
            u64::from_le_bytes(block[i * 8..i * 8 + 8].try_into().unwrap())
        });
        let mut v = [0u64; 16];
        v[..8].copy_from_slice(&h);
        v[8..].copy_from_slice(&IV);
        v[12] ^= (n * 128 + part.len()) as u64;
        if n + 1 == blocks {
            v[14] = !v[14];
        }
        for round in 0..12 {
            let s = SIGMA[round % 10];
            for (i, [a, b, c, d]) in MIX.into_iter().enumerate() {
                v[a] = v[a].wrapping_add(v[b]).wrapping_add(m[s[2 * i]]);
                v[d] = (v[d] ^ v[a]).rotate_right(32);
                v[c] = v[c].wrapping_add(v[d]);
                v[b] = (v[b] ^ v[c]).rotate_right(24);
                v[a] = v[a].wrapping_add(v[b]).wrapping_add(m[s[2 * i + 1]]);
                v[d] = (v[d] ^ v[a]).rotate_right(16);
                v[c] = v[c].wrapping_add(v[d]);
                v[b] = (v[b] ^ v[c]).rotate_right(63);
            }
        }
        for i in 0..8 {
            h[i] ^= v[i] ^ v[i + 8];
        }
    }
    let mut out = [0; 64];
    for (to, from) in out.chunks_mut(8).zip(h) {
        to.copy_from_slice(&from.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// RFC 7693, appendix A.
    #[test]
    fn blake2b_of_abc() {
        let hash = crate::package::hex(&blake2b(b"abc"));
        assert!(hash.starts_with("ba80a53f981c4d0d6a2797b69f12f6e9"));
        assert!(hash.ends_with("18d38aa8dbf1925ab92386edd4009923"));
    }
}
