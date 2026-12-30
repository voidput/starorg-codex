//! First step of task S4 (docs/plans/specs/plugin-sandbox.md section 12): a detached signature
//! made the way `tauri signer sign --app-version <v>` makes it verifies through
//! `minisign-verify` with `verify(data, &sig, false)`, and a legacy one is refused. The
//! fixtures and how they were made: `tests/fixtures/package-v1/README.md`.

const PACKAGE: &[u8] = include_bytes!("fixtures/package-v1/com.example.lights-1.2.0.scplugin");
const SIG: &str = include_str!("fixtures/package-v1/com.example.lights-1.2.0.scplugin.sig");
const LEGACY: &str = include_str!("fixtures/package-v1/legacy.sig");
const PLUGIN_KEY: &str = include_str!("fixtures/package-v1/plugin-key.pub");

/// Standard base64 with padding, as the test's own small decoder (the crate's is private).
fn unbase64(text: &str) -> Vec<u8> {
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = Vec::new();
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in text.trim().bytes().filter(|&c| c != b'=') {
        let v = A.iter().position(|&a| a == c).expect("base64 character") as u32;
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    out
}

fn decode(sig_file: &str) -> minisign_verify::Signature {
    let text = String::from_utf8(unbase64(sig_file)).expect("utf-8");
    minisign_verify::Signature::decode(&text).expect("minisign text")
}

#[test]
fn tauri_style_signature_round_trip() {
    let key = minisign_verify::PublicKey::decode(PLUGIN_KEY).expect("public key");
    let sig = decode(SIG);
    key.verify(PACKAGE, &sig, false)
        .expect("prehashed signature verifies");
    let fields: Vec<&str> = sig.trusted_comment().split('\t').collect();
    assert!(fields.contains(&"version:1.2.0"), "{fields:?}");

    let mut changed = PACKAGE.to_vec();
    if let Some(b) = changed.last_mut() {
        *b ^= 1;
    }
    assert!(key.verify(&changed, &sig, false).is_err());
}

#[test]
fn legacy_signature_is_refused_without_allow_legacy() {
    let key = minisign_verify::PublicKey::decode(PLUGIN_KEY).expect("public key");
    let sig = decode(LEGACY);
    assert!(matches!(
        key.verify(PACKAGE, &sig, false),
        Err(minisign_verify::Error::UnexpectedAlgorithm)
    ));
    // It is a good signature in itself: only the legacy mode refuses it.
    key.verify(PACKAGE, &sig, true)
        .expect("legacy signature verifies when allowed");
}
