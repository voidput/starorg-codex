//! The reader rows of the hostile-package table (`docs/plans/specs/plugin-sandbox.md` section
//! 16). Signed packages are the fixtures of `tests/fixtures/package-v1/` (made-up, see its
//! README); hostile zips are built here.

use std::io::{Cursor, Write};

use starorg_plugin_api::{PluginId, Rule, Version};

use crate::package::{
    Expected, KeyError, KeyId, MAX_FILES, MAX_PACKED, MAX_WASM, Member, Package, PackageError,
    PluginKeys, PrivateLimits, Signer, Slot, read_archive, read_file_package, read_package,
    read_package_within, read_private_package, reread_installed, sha256, verify_signature,
};

pub(crate) const PACKAGE: &[u8] =
    include_bytes!("../tests/fixtures/package-v1/com.example.lights-1.2.0.scplugin");
pub(crate) const SIG: &[u8] =
    include_bytes!("../tests/fixtures/package-v1/com.example.lights-1.2.0.scplugin.sig");
const SIGNED_1_3_0: &[u8] = include_bytes!("../tests/fixtures/package-v1/signed-1.3.0.sig");
const NO_VERSION: &[u8] = include_bytes!("../tests/fixtures/package-v1/no-version.sig");
const UPDATER_SIG: &[u8] = include_bytes!("../tests/fixtures/package-v1/updater-key.sig");
const LEGACY: &[u8] = include_bytes!("../tests/fixtures/package-v1/legacy.sig");
const PLUGIN_KEY: &str = include_str!("../tests/fixtures/package-v1/plugin-key.pub");
const SPARE_KEY: &str = include_str!("../tests/fixtures/package-v1/spare-key.pub");
const UPDATER_KEY: &str = include_str!("../tests/fixtures/package-v1/updater-key.pub");

pub(crate) fn keys() -> PluginKeys {
    PluginKeys::new(&[PLUGIN_KEY, SPARE_KEY], UPDATER_KEY).unwrap()
}

fn v(text: &str) -> Version {
    Version::parse(text).unwrap()
}

fn signer() -> Signer {
    Signer::StarOrg {
        key_id: KeyId::parse("00112233445566FF").unwrap(),
    }
}

pub(crate) fn expected() -> Expected {
    Expected {
        id: PluginId::parse("com.example.lights").unwrap(),
        version: v("1.2.0"),
        size: PACKAGE.len() as u64,
        sha256: sha256(PACKAGE),
        minimum: v("0.0.0"),
    }
}

fn manifest(id: &str, version: &str) -> String {
    format!(
        "[plugin]\nid = \"{id}\"\nname = \"Lights\"\ndescription = \"Made up.\"\n\
         version = \"{version}\"\napi = \"1\"\nkind = [\"sink\"]\n"
    )
}

fn opts() -> zip::write::SimpleFileOptions {
    zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated)
}

/// A zip of the given entries, in order.
pub(crate) fn zip_of(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, body) in entries {
        w.start_file(*name, opts()).unwrap();
        w.write_all(body).unwrap();
    }
    w.finish().unwrap().into_inner()
}

/// The good members plus `extra`.
fn with_extra(extra: &[(&str, &[u8])]) -> Vec<u8> {
    let m = manifest("com.example.lights", "1.2.0");
    let mut entries: Vec<(&str, &[u8])> = vec![
        ("plugin.toml", m.as_bytes()),
        ("plugin.wasm", b"\0asm\x01\0\0\0"),
        ("LICENSE", b"MIT (made up)\n"),
        ("THIRD_PARTY_NOTICES.md", b"None.\n"),
    ];
    entries.extend_from_slice(extra);
    zip_of(&entries)
}

/// Standard base64 with padding, for re-wrapping a changed signature text.
fn base64(bytes: &[u8]) -> String {
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(A[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn unbase64(text: &str) -> Vec<u8> {
    crate::package::unbase64(text).unwrap()
}

#[test]
fn the_fixture_package_reads() {
    let p = read_package(PACKAGE, SIG, &expected(), &keys()).unwrap();
    assert_eq!(p.id().as_str(), "com.example.lights");
    assert_eq!(p.version(), v("1.2.0"));
    assert_eq!(p.sha256, sha256(PACKAGE));
    assert_eq!(p.member(Member::Wasm), Some(&b"\0asm\x01\0\0\0"[..]));
    assert!(p.member(Member::Icon).is_some());
    assert_eq!(p.members().count(), 5);
    // Signed by the spare alone, the list still holds the signer only once: the current key
    // must be in the list for this fixture.
    let spare_only = PluginKeys::new(&[SPARE_KEY], UPDATER_KEY).unwrap();
    assert_eq!(
        read_package(PACKAGE, SIG, &expected(), &spare_only).unwrap_err(),
        PackageError::UnknownKey
    );
}

#[test]
fn zip_slip() {
    for name in [
        "../plugin.toml",
        "assets/../../plugin.wasm",
        "./plugin.toml",
        "assets\\..\\..\\x",
        "C:/plugin.toml",
        "C:plugin.toml",
        "plugin.toml\n",
    ] {
        let z = with_extra(&[(name, b"x")]);
        assert_eq!(
            read_archive(&z).unwrap_err(),
            PackageError::ZipSlip,
            "{name:?}"
        );
    }
}

#[test]
fn absolute_path() {
    for name in ["/plugin.toml", "/etc/x", "//server/share/x"] {
        let z = with_extra(&[(name, b"x")]);
        assert_eq!(
            read_archive(&z).unwrap_err(),
            PackageError::AbsolutePath,
            "{name:?}"
        );
    }
}

#[test]
fn symlink() {
    let m = manifest("com.example.lights", "1.2.0");
    let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, body) in [
        ("plugin.toml", m.as_bytes()),
        ("LICENSE", b"MIT\n".as_slice()),
        ("THIRD_PARTY_NOTICES.md", b"None.\n".as_slice()),
    ] {
        w.start_file(name, opts()).unwrap();
        w.write_all(body).unwrap();
    }
    w.add_symlink("plugin.wasm", "/etc/passwd", opts()).unwrap();
    let z = w.finish().unwrap().into_inner();
    assert_eq!(read_archive(&z).unwrap_err(), PackageError::Symlink);
}

#[test]
fn nested_archive() {
    let inner = zip_of(&[("a.txt", b"made up")]);
    // By name.
    let z = with_extra(&[("assets/inner.zip", &inner)]);
    assert_eq!(read_archive(&z).unwrap_err(), PackageError::NestedArchive);
    // By content, under an allowed name.
    let z = with_extra(&[("assets/icon.svg", &inner)]);
    assert_eq!(read_archive(&z).unwrap_err(), PackageError::NestedArchive);
    let z = with_extra(&[("assets/icon.svg", b"\x1f\x8b\x08\0made up")]);
    assert_eq!(read_archive(&z).unwrap_err(), PackageError::NestedArchive);
}

#[test]
fn unknown_duplicate_and_missing_files() {
    let z = with_extra(&[("README.md", b"x")]);
    assert_eq!(read_archive(&z).unwrap_err(), PackageError::UnknownFile);
    let z = with_extra(&[("assets/other.svg", b"x")]);
    assert_eq!(read_archive(&z).unwrap_err(), PackageError::UnknownFile);
    let z = zip_of(&[
        ("plugin.toml", b"x"),
        ("plugin.wasm", b"\0asm"),
        ("LICENSE", b"x"),
    ]);
    assert_eq!(read_archive(&z).unwrap_err(), PackageError::MissingFile);
    // One name twice: written under a second name, then renamed in the bytes (local and
    // central headers both), as the writer refuses a repeat.
    let z = with_extra(&[("LICENSX", b"y")]);
    let needle = b"LICENSX";
    let mut dup = z.clone();
    let mut at = 0;
    while let Some(pos) = dup[at..].windows(needle.len()).position(|w| w == needle) {
        dup[at + pos + needle.len() - 1] = b'E';
        at += pos + needle.len();
    }
    assert_eq!(read_archive(&dup).unwrap_err(), PackageError::DuplicateFile);
    // The same, hidden behind a fake end of central directory record appended as the real
    // record's comment: the fake one says four entries at an offset past the file, the zip
    // reader skips it and reads the real one with five records under four names. Refused at
    // the fake record already, whose central directory does not end where it starts.
    let hidden = with_fake_eocd(&dup, 4);
    assert_eq!(read_archive(&hidden).unwrap_err(), PackageError::NotAZip);
    // A folder entry under a member's name is refused.
    let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
    w.add_directory("plugin.wasm/", opts()).unwrap();
    let z = w.finish().unwrap().into_inner();
    assert_eq!(read_archive(&z).unwrap_err(), PackageError::UnknownFile);
    // The assets folder entry is allowed.
    let m = manifest("com.example.lights", "1.2.0");
    let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
    w.add_directory("assets/", opts()).unwrap();
    for (name, body) in [
        ("plugin.toml", m.as_bytes()),
        ("plugin.wasm", b"\0asm\x01\0\0\0".as_slice()),
        ("LICENSE", b"MIT\n".as_slice()),
        ("THIRD_PARTY_NOTICES.md", b"None.\n".as_slice()),
        ("assets/icon.svg", b"<svg/>".as_slice()),
    ] {
        w.start_file(name, opts()).unwrap();
        w.write_all(body).unwrap();
    }
    let z = w.finish().unwrap().into_inner();
    assert_eq!(read_archive(&z).unwrap().members.len(), 5);
}

/// `z` (written with no comment) with its end of central directory record given a 22-byte
/// comment that is a second, fake record: `total` entries, a made-up size and an offset past the
/// end of the file.
fn with_fake_eocd(z: &[u8], total: u16) -> Vec<u8> {
    let mut out = z.to_vec();
    let at = out.len() - 22;
    assert_eq!(&out[at..at + 4], b"PK\x05\x06");
    out[at + 20..at + 22].copy_from_slice(&22u16.to_le_bytes());
    out.extend_from_slice(b"PK\x05\x06");
    out.extend_from_slice(&[0, 0, 0, 0]);
    out.extend_from_slice(&total.to_le_bytes());
    out.extend_from_slice(&total.to_le_bytes());
    out.extend_from_slice(&46u32.to_le_bytes());
    out.extend_from_slice(&1_000_000u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

#[test]
fn the_archive_the_zip_reader_reads_is_the_one_checked() {
    // Without a repeated name: the fake record names the right count, but not the central
    // directory the zip reader reads.
    let z = with_extra(&[]);
    assert_eq!(read_archive(&z).unwrap().members.len(), 4);
    assert_eq!(
        read_archive(&with_fake_eocd(&z, 4)).unwrap_err(),
        PackageError::NotAZip
    );
    // A second record inside the real one's comment, not ending the file: the record found
    // here is the real one, the zip reader takes the one in the comment (same central
    // directory, another comment).
    let at = z.len() - 22;
    let mut inner = z.clone();
    inner[at + 20..at + 22].copy_from_slice(&23u16.to_le_bytes());
    let mut second = z[at..].to_vec();
    second[20..22].copy_from_slice(&0u16.to_le_bytes());
    inner.extend_from_slice(&second);
    inner.push(b'x');
    let crate_reads = zip::ZipArchive::new(Cursor::new(inner.as_slice())).unwrap();
    assert_eq!(crate_reads.len(), 4);
    assert!(crate_reads.comment().is_empty());
    assert_eq!(read_archive(&inner).unwrap_err(), PackageError::NotAZip);
    // Bytes put in front of the zip.
    let mut front = b"made up".to_vec();
    front.extend_from_slice(&z);
    assert_eq!(read_archive(&front).unwrap_err(), PackageError::NotAZip);
    // Bytes between the central directory and its end record (where zip64 records would go).
    let mut gap = z[..at].to_vec();
    gap.extend_from_slice(&[0; 20]);
    gap.extend_from_slice(&z[at..]);
    assert_eq!(read_archive(&gap).unwrap_err(), PackageError::NotAZip);
}

#[test]
fn too_many_files() {
    let names: Vec<String> = (0..=MAX_FILES).map(|i| format!("f{i}")).collect();
    let entries: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), &b"x"[..])).collect();
    let z = zip_of(&entries);
    assert_eq!(read_archive(&z).unwrap_err(), PackageError::TooManyFiles);
}

#[test]
fn too_big_packed() {
    let big = vec![0u8; MAX_PACKED as usize + 1];
    let mut e = expected();
    e.size = big.len() as u64;
    e.sha256 = sha256(&big);
    assert_eq!(
        read_package(&big, SIG, &e, &keys()).unwrap_err(),
        PackageError::TooBigPacked
    );
    assert_eq!(read_archive(&big).unwrap_err(), PackageError::TooBigPacked);
    assert_eq!(
        reread_installed(&big, signer()).unwrap_err(),
        PackageError::TooBigPacked
    );
}

/// Writes `len` zero bytes into the writer without holding them in memory.
fn zeros(w: &mut impl Write, len: u64) {
    let chunk = [0u8; 64 * 1024];
    let mut left = len;
    while left > 0 {
        let n = left.min(chunk.len() as u64) as usize;
        w.write_all(&chunk[..n]).unwrap();
        left -= n as u64;
    }
}

#[test]
fn zip_bomb() {
    // One member far over its cap: 64 MiB of zeros packs into well under 8 MiB and is
    // refused after its cap plus one byte, not after inflating it all.
    let m = manifest("com.example.lights", "1.2.0");
    let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
    w.start_file("plugin.toml", opts()).unwrap();
    w.write_all(m.as_bytes()).unwrap();
    w.start_file("plugin.wasm", opts()).unwrap();
    zeros(&mut w, 64 * 1024 * 1024);
    let z = w.finish().unwrap().into_inner();
    assert!((z.len() as u64) < MAX_PACKED);
    assert_eq!(read_archive(&z).unwrap_err(), PackageError::MemberTooBig);

    // Every file within its own cap: together they stay below the cap for all of them, and the
    // documents of the content have one of their own.
    const { assert!(MAX_WASM + crate::package::MAX_NOTICES < crate::package::MAX_UNPACKED) };
    let document = format!("{{\"a\":\"{}\"}}", "x".repeat(250 * 1024));
    let names: Vec<String> = (0..9).map(|n| format!("content/looks/a{n}.json")).collect();
    let many: Vec<(&str, &[u8])> = names
        .iter()
        .map(|n| (n.as_str(), document.as_bytes()))
        .collect();
    assert_eq!(
        read_archive(&with_extra(&many)).unwrap_err(),
        PackageError::BadContent
    );
    assert_eq!(
        read_archive(&with_extra(&many[..8])).unwrap().content.len(),
        8
    );
}

#[test]
fn wrong_hash() {
    let mut e = expected();
    e.sha256[0] ^= 1;
    assert_eq!(
        read_package(PACKAGE, SIG, &e, &keys()).unwrap_err(),
        PackageError::WrongHash
    );
}

#[test]
fn wrong_size() {
    let mut e = expected();
    e.size += 1;
    assert_eq!(
        read_package(PACKAGE, SIG, &e, &keys()).unwrap_err(),
        PackageError::WrongSize
    );
    // Size and hash come before the zip is opened: a hostile zip with a wrong hash never
    // reaches the zip checks.
    let hostile = with_extra(&[("../x", b"x")]);
    let mut e = expected();
    e.size = hostile.len() as u64;
    assert_eq!(
        read_package(&hostile, SIG, &e, &keys()).unwrap_err(),
        PackageError::WrongHash
    );
}

#[test]
fn unsigned() {
    for sig in [&b""[..], b"\n", b"   \r\n"] {
        assert_eq!(
            read_package(PACKAGE, sig, &expected(), &keys()).unwrap_err(),
            PackageError::Unsigned
        );
    }
    // A hostile zip with the right hash but no signature is refused before it is opened.
    let hostile = with_extra(&[("../x", b"x")]);
    let mut e = expected();
    e.size = hostile.len() as u64;
    e.sha256 = sha256(&hostile);
    assert_eq!(
        read_package(&hostile, b"", &e, &keys()).unwrap_err(),
        PackageError::Unsigned
    );
}

#[test]
fn bad_signature() {
    // Not base64, not minisign text, too long.
    for sig in [
        &b"not a signature"[..],
        b"bm90IG1pbmlzaWdu",
        &[b'A'; 5000][..],
        b"\xff\xfe",
    ] {
        assert_eq!(
            read_package(PACKAGE, sig, &expected(), &keys()).unwrap_err(),
            PackageError::BadSignature
        );
    }
    // The right signature over a changed package (whose hash the index would match).
    let mut changed = PACKAGE.to_vec();
    if let Some(b) = changed.last_mut() {
        *b ^= 1;
    }
    let mut e = expected();
    e.sha256 = sha256(&changed);
    assert_eq!(
        read_package(&changed, SIG, &e, &keys()).unwrap_err(),
        PackageError::BadSignature
    );
    // A trusted comment changed after signing: the global signature fails.
    let text = String::from_utf8(unbase64(std::str::from_utf8(SIG).unwrap().trim())).unwrap();
    let forged = text.replace("version:1.2.0", "version:1.3.0");
    assert_ne!(forged, text);
    let forged = base64(forged.as_bytes());
    let mut e = expected();
    e.version = v("1.3.0");
    assert_eq!(
        read_package(PACKAGE, forged.as_bytes(), &e, &keys()).unwrap_err(),
        PackageError::BadSignature
    );
}

#[test]
fn signed_by_the_updater_key() {
    assert_eq!(
        read_package(PACKAGE, UPDATER_SIG, &expected(), &keys()).unwrap_err(),
        PackageError::UnknownKey
    );
    // The updater key can never be a plugin key.
    assert_eq!(
        PluginKeys::new(&[PLUGIN_KEY, UPDATER_KEY], UPDATER_KEY).unwrap_err(),
        KeyError::UpdaterKeyIsAPluginKey
    );
    let line = UPDATER_KEY.lines().nth(1).unwrap();
    assert_eq!(
        PluginKeys::new(&[line], UPDATER_KEY).unwrap_err(),
        KeyError::UpdaterKeyIsAPluginKey
    );
    assert_eq!(
        PluginKeys::new(&[], UPDATER_KEY).unwrap_err(),
        KeyError::NoPluginKey
    );
    assert_eq!(
        PluginKeys::new(&["not a key"], UPDATER_KEY).unwrap_err(),
        KeyError::BadKey
    );
}

#[test]
fn signed_version_differs_from_manifest_or_index() {
    // Signed 1.2.0, index 1.3.0.
    let mut e = expected();
    e.version = v("1.3.0");
    assert_eq!(
        read_package(PACKAGE, SIG, &e, &keys()).unwrap_err(),
        PackageError::SignedVersionDiffersFromIndex
    );
    // Signed 1.3.0 and index 1.3.0, manifest 1.2.0.
    assert_eq!(
        read_package(PACKAGE, SIGNED_1_3_0, &e, &keys()).unwrap_err(),
        PackageError::SignedVersionDiffersFromManifest
    );
    // Signed 1.3.0, index 1.2.0.
    assert_eq!(
        read_package(PACKAGE, SIGNED_1_3_0, &expected(), &keys()).unwrap_err(),
        PackageError::SignedVersionDiffersFromIndex
    );
    // No version in the trusted comment.
    assert_eq!(
        read_package(PACKAGE, NO_VERSION, &expected(), &keys()).unwrap_err(),
        PackageError::SignedVersionMissing
    );
    assert_eq!(
        verify_signature(PACKAGE, SIGNED_1_3_0, &keys()).unwrap().0,
        v("1.3.0")
    );
}

#[test]
fn wrong_id() {
    let mut e = expected();
    e.id = PluginId::parse("com.example.other").unwrap();
    assert_eq!(
        read_package(PACKAGE, SIG, &e, &keys()).unwrap_err(),
        PackageError::WrongId
    );
}

#[test]
fn legacy_signature() {
    assert_eq!(
        read_package(PACKAGE, LEGACY, &expected(), &keys()).unwrap_err(),
        PackageError::LegacySignature
    );
}

#[test]
fn lower_version() {
    let mut e = expected();
    e.minimum = v("1.2.1");
    assert_eq!(
        read_package(PACKAGE, SIG, &e, &keys()).unwrap_err(),
        PackageError::LowerVersion
    );
    // Equal to the minimum is allowed.
    e.minimum = v("1.2.0");
    assert!(read_package(PACKAGE, SIG, &e, &keys()).is_ok());
}

#[test]
fn a_bad_manifest_names_its_rule_only() {
    let z = zip_of(&[
        ("plugin.toml", b"planted-secret = ["),
        ("plugin.wasm", b"\0asm\x01\0\0\0"),
        ("LICENSE", b"x"),
        ("THIRD_PARTY_NOTICES.md", b"x"),
    ]);
    let e = reread_installed(&z, signer()).unwrap_err();
    assert_eq!(e, PackageError::Manifest(Rule::Syntax));
    assert!(!e.to_string().contains("planted"));
    let m = manifest("com.example.lights", "1.2.0").replace("api = \"1\"", "api = \"planted\"");
    let z = zip_of(&[
        ("plugin.toml", m.as_bytes()),
        ("plugin.wasm", b"\0asm\x01\0\0\0"),
        ("LICENSE", b"x"),
        ("THIRD_PARTY_NOTICES.md", b"x"),
    ]);
    let e = reread_installed(&z, signer()).unwrap_err();
    assert_eq!(e, PackageError::Manifest(Rule::Api));
    assert!(!e.to_string().contains("planted"));
}

/// Mutated packages and signatures: an error or a package, never a panic.
#[test]
fn no_input_panics() {
    let mut seed: u64 = 0x5eed_1234_abcd_0001;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let keys = keys();
    for _ in 0..1500 {
        let mut pkg = PACKAGE.to_vec();
        let mut sig = SIG.to_vec();
        for _ in 0..(next() % 4 + 1) {
            let r = next();
            let target = if r % 3 == 0 { &mut sig } else { &mut pkg };
            if target.is_empty() {
                continue;
            }
            let at = (next() % target.len() as u64) as usize;
            match r % 5 {
                0 => target.truncate(at),
                1 => target[at] = (next() & 0xff) as u8,
                2 => target.insert(at, (next() & 0xff) as u8),
                3 => {
                    target.remove(at);
                }
                _ => target[at] ^= 0x80,
            }
        }
        let _ = read_archive(&pkg);
        let _ = reread_installed(&pkg, signer());
        let _ = verify_signature(&pkg, &sig, &keys);
        let mut e = expected();
        e.size = pkg.len() as u64;
        e.sha256 = sha256(&pkg);
        let _ = read_package(&pkg, &sig, &e, &keys);
    }
}

#[test]
fn error_texts_hold_no_input() {
    let all = [
        PackageError::TooBigPacked,
        PackageError::WrongSize,
        PackageError::WrongHash,
        PackageError::Unsigned,
        PackageError::BadSignature,
        PackageError::LegacySignature,
        PackageError::UnknownKey,
        PackageError::SignedVersionMissing,
        PackageError::SignedVersionDiffersFromIndex,
        PackageError::SignedVersionDiffersFromManifest,
        PackageError::NotAZip,
        PackageError::TooManyFiles,
        PackageError::ZipSlip,
        PackageError::AbsolutePath,
        PackageError::Symlink,
        PackageError::NestedArchive,
        PackageError::UnknownFile,
        PackageError::DuplicateFile,
        PackageError::MissingFile,
        PackageError::UnsupportedEntry,
        PackageError::MemberTooBig,
        PackageError::TooBigUnpacked,
        PackageError::BrokenEntry,
        PackageError::Manifest(Rule::Syntax),
        PackageError::WrongId,
        PackageError::LowerVersion,
        PackageError::BadContent,
        PackageError::ContentKinds,
        PackageError::CodeTooBig,
        PackageError::NoSlot,
        PackageError::NotABundle,
    ];
    for e in all {
        let text = e.to_string();
        assert!(!text.is_empty());
        assert!(!text.contains("com.example"), "{text}");
    }
}

/// Task S8: the reader with the slot's ceiling. The signed fixture asks for nothing, so it is
/// within a stub with its id and kind; another id or a narrower kind list is refused after
/// every other check passed. The manifest-level rows (`capability_above_the_ceiling`,
/// `trusted_or_frames_key`) are in `starorg-plugin-api/tests/sandbox_keys.rs`.
#[test]
fn the_ceiling_is_checked_after_the_reader() {
    use starorg_plugin_api::{CeilingError, Manifest};
    let stub = |id: &str, kind: &str| {
        Manifest::parse(&manifest(id, "1.0.0").replace("[\"sink\"]", kind)).unwrap()
    };
    let slot = |stub| Slot {
        stub,
        keys: keys(),
        max_wasm: 8,
    };
    let within = slot(stub("com.example.lights", "[\"sink\"]"));
    let read = |slot: &Slot| read_package_within(PACKAGE, SIG, &expected(), slot);
    let p = read(&within).unwrap();
    assert_eq!(p.id().as_str(), "com.example.lights");
    assert_eq!(
        read(&slot(stub("com.example.other", "[\"sink\"]"))).err(),
        Some(PackageError::Ceiling(CeilingError::OtherId))
    );
    let e = read(&slot(stub("com.example.lights", "[\"provider\"]"))).err();
    assert_eq!(
        e,
        Some(PackageError::Ceiling(CeilingError::AboveCeiling(
            "plugin.kind"
        )))
    );
    assert_eq!(
        e.map(|e| e.to_string()).as_deref(),
        Some("plugin.kind asks for more than this slot allows")
    );
    // The row's cap of the code, below the reader's.
    let small = Slot {
        max_wasm: 7,
        ..within.clone()
    };
    assert_eq!(read(&small).err(), Some(PackageError::CodeTooBig));
    // The reader's own checks come first: a wrong hash is still a wrong hash.
    let mut bad = expected();
    bad.sha256[0] ^= 1;
    assert_eq!(
        read_package_within(PACKAGE, SIG, &bad, &within).err(),
        Some(PackageError::WrongHash)
    );
}

fn slot_of(id: &str, keys: &[&str]) -> Slot {
    Slot {
        stub: starorg_plugin_api::Manifest::parse(&manifest(id, "0.0.0")).unwrap(),
        keys: PluginKeys::new(keys, UPDATER_KEY).unwrap(),
        max_wasm: MAX_WASM,
    }
}

/// Spec 22.6: a package without an index row is held to the slot whose key signed it.
#[test]
fn key_of_one_slot_does_not_sign_another() {
    let read = |slots: &[Slot]| read_file_package(PACKAGE, SIG, slots);
    let good = slot_of("com.example.lights", &[PLUGIN_KEY]);
    let p = read(std::slice::from_ref(&good)).unwrap();
    let key_id = p.signer.key_id();
    // The id minisign writes into the comment line of the key file.
    assert!(PLUGIN_KEY.contains(&key_id.to_string()), "{key_id}");
    assert!(read(&[slot_of("com.example.other", &[SPARE_KEY]), good]).is_ok());

    // The signer's key belongs to another id's row.
    let rows = [
        slot_of("com.example.lights", &[SPARE_KEY]),
        slot_of("com.example.other", &[PLUGIN_KEY]),
    ];
    assert_eq!(read(&rows).unwrap_err(), PackageError::UnknownKey);
    // The index path uses the row's keys as well.
    assert_eq!(
        read_package_within(PACKAGE, SIG, &expected(), &rows[0]).unwrap_err(),
        PackageError::UnknownKey
    );
}

#[test]
fn unknown_id() {
    let e = read_file_package(PACKAGE, SIG, &[slot_of("com.example.other", &[PLUGIN_KEY])]);
    assert_eq!(e.unwrap_err(), PackageError::NoSlot);
    assert_eq!(
        PackageError::NoSlot.to_string(),
        "This version of StarOrg Codex does not know this plugin. Update the app."
    );
}

#[test]
fn unsigned_or_other_key_is_refused() {
    let slots = [slot_of("com.example.lights", &[PLUGIN_KEY])];
    let read = |sig| read_file_package(PACKAGE, sig, &slots);
    for (sig, want) in [
        (&b""[..], PackageError::Unsigned),
        (UPDATER_SIG, PackageError::UnknownKey),
        (LEGACY, PackageError::LegacySignature),
        (NO_VERSION, PackageError::SignedVersionMissing),
        (SIGNED_1_3_0, PackageError::SignedVersionDiffersFromManifest),
    ] {
        assert_eq!(read(sig).unwrap_err(), want);
    }
    // No slot, no key.
    assert_eq!(
        read_file_package(PACKAGE, SIG, &[]).unwrap_err(),
        PackageError::UnknownKey
    );
    let mut changed = PACKAGE.to_vec();
    changed[60] ^= 1;
    assert_eq!(
        read_file_package(&changed, SIG, &slots).unwrap_err(),
        PackageError::BadSignature
    );
}

/// The members below `content/`, and a package with nothing else.
#[test]
fn content_only_package() {
    let toml = |caps: &str| {
        format!(
            "{}[capabilities]\n{caps}\n",
            manifest("com.example.lights", "1.2.0")
        )
    };
    let read = |caps: &str, code: bool, files: &[(&str, &[u8])]| {
        let toml = toml(caps);
        let mut all: Vec<(&str, &[u8])> = vec![
            ("plugin.toml", toml.as_bytes()),
            ("LICENSE", b"x"),
            ("THIRD_PARTY_NOTICES.md", b"x"),
        ];
        if code {
            all.push(("plugin.wasm", b"\0asm\x01\0\0\0"));
        }
        all.extend_from_slice(files);
        Package::unsigned(&zip_of(&all), signer().key_id())
    };
    let looks = "content = [\"looks\"]";
    let one: &[(&str, &[u8])] = &[("content/looks/night-1.json", b" {\"a\": [1, {}]} ")];
    let p = read(looks, false, one).unwrap();
    assert!(p.member(Member::Wasm).is_none());
    assert_eq!(p.content()[0].path(), "content/looks/night-1.json");
    assert_eq!(p.files().count(), 4);
    assert!(read(looks, true, one).is_ok());
    // Code is missing only where the content is all there is.
    assert_eq!(
        read("content = [\"looks\"]\nstorage = \"1KiB\"", false, one).unwrap_err(),
        PackageError::MissingFile
    );
    assert_eq!(read("", false, &[]).unwrap_err(), PackageError::MissingFile);
    // The app opens a button's address itself; a link needs code that takes it.
    let button = "\nopens = true\n[opens.a]\nlabel = \"A\"\nscreen = \"mining\"";
    let p = read(&format!("{looks}{button}"), false, one).unwrap();
    assert_eq!(p.manifest.opens.len(), 1);
    let link = "\nlinks = true\n[links.a]\nlabel = \"A\"\nopens_page = true";
    assert_eq!(
        read(&format!("{looks}{link}"), false, one).unwrap_err(),
        PackageError::MissingFile
    );
    // A package names each live value it counts; only the app's own manifest has a bare count.
    let named = "values = 1\n[values.a]\nkind = \"bool\"";
    assert_eq!(read(named, true, &[]).unwrap().manifest.values.len(), 1);
    assert_eq!(
        read("values = 1", true, &[]).unwrap_err(),
        PackageError::Manifest(Rule::Values)
    );

    for (caps, files) in [
        (looks, &[][..]),
        ("", one),
        ("content = [\"looks\", \"mfds\"]", one),
    ] {
        assert_eq!(
            read(caps, true, files).unwrap_err(),
            PackageError::ContentKinds
        );
    }
    let long = format!("content/looks/{}.json", "a".repeat(41));
    for name in [
        "content/looks/a.txt",
        "content/looks/A.json",
        "content/looks/-a.json",
        "content/looks/.json",
        "content/looks/a_b.json",
        "content/looks/con.json",
        "content/looks/com1.json",
        "content/sounds/a.json",
        "content/a.json",
        "content/looks/b/a.json",
        long.as_str(),
    ] {
        assert_eq!(
            read(looks, true, &[one[0], (name, b"{}")]).unwrap_err(),
            PackageError::UnknownFile,
            "{name}"
        );
    }
    for bad in [
        &b""[..],
        b"[]",
        b"1",
        b"{} {}",
        b"{\"a\": }",
        b"\xff{}",
        b"{\"a\": \"\xff\"}",
    ] {
        assert_eq!(
            read(looks, true, &[("content/looks/a.json", bad)]).unwrap_err(),
            PackageError::BadContent
        );
    }
    let names: Vec<String> = (0..25)
        .map(|n| format!("content/looks/a{n}.json"))
        .collect();
    let files: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), &b"{}"[..])).collect();
    assert_eq!(
        read(looks, true, &files).unwrap_err(),
        PackageError::BadContent
    );
    assert!(read(looks, true, &files[..24]).is_ok());
    let large = vec![b' '; crate::content::MAX_DOCUMENT as usize + 1];
    assert_eq!(
        read(looks, true, &[("content/looks/a.json", &large)]).unwrap_err(),
        PackageError::MemberTooBig
    );
}

// --- Private packages (spec 22.15) -----------------------------------------------------------

use crate::testkeys::TestKey;

fn user_keys(keys: &[&TestKey]) -> PluginKeys {
    let lines: Vec<String> = keys.iter().map(|k| k.line()).collect();
    PluginKeys::private(&lines.iter().map(String::as_str).collect::<Vec<_>>()).unwrap()
}

const LIMITS: PrivateLimits = PrivateLimits {
    max_wasm: 1 << 20,
    shared_host: |h| h == "shared.example.com",
};

fn compiled_slot(id: &str, key: &str) -> Slot {
    Slot {
        stub: starorg_plugin_api::Manifest::parse(&manifest(id, "0.0.0")).unwrap(),
        keys: PluginKeys::new(&[key], UPDATER_KEY).unwrap(),
        max_wasm: MAX_WASM,
    }
}

#[test]
fn a_private_package_reads_by_its_own_key() {
    let mine = TestKey::new();
    let read = |bytes: &[u8], sig: &[u8]| {
        read_private_package(bytes, sig, &user_keys(&[&TestKey::new(), &mine]), &LIMITS)
    };
    let zip = with_extra(&[]);
    let p = read(&zip, &mine.sign(&zip, "1.2.0")).unwrap();
    let key_id = KeyId::of_public_key(&mine.line()).unwrap();
    assert_eq!(p.signer, Signer::Private { key_id });
    // From here on it goes by a slot's id; its own is asked for by name.
    assert_eq!(p.id().as_str(), crate::private::PRIVATE_SLOTS[0]);
    assert_eq!(p.own_id().unwrap().as_str(), "com.example.lights");
    let two = PluginId::parse(crate::private::PRIVATE_SLOTS[1]).unwrap();
    let p = p.in_slot(&two);
    assert_eq!(p.id(), &two);
    let shown = format!("{p:?} {:?}", p.manifest);
    assert!(
        !shown.contains("example") && !shown.contains("Lights"),
        "{shown}"
    );

    assert_eq!(
        read(&zip, &mine.sign(&zip, "1.3.0")).unwrap_err(),
        PackageError::SignedVersionDiffersFromManifest
    );
    assert_eq!(
        read(&zip, &TestKey::new().sign(&zip, "1.2.0")).unwrap_err(),
        PackageError::UnknownKey
    );
    let above = |caps: &str| {
        let m = manifest("com.example.lights", "1.2.0") + "[capabilities]\n" + caps;
        let zip = zip_of(&[
            ("plugin.toml", m.as_bytes()),
            ("plugin.wasm", b"\0asm\x01\0\0\0"),
            ("LICENSE", b"MIT (made up)\n"),
            ("THIRD_PARTY_NOTICES.md", b"None.\n"),
        ]);
        read(&zip, &mine.sign(&zip, "1.2.0")).map(|_| ())
    };
    assert_eq!(above("net = [\"api.example.org\"]\n"), Ok(()));
    for caps in [
        "actions = true\n",
        "net = [\"shared.example.com\"]\n",
        "signals = [\"ship.*\"]\n",
    ] {
        assert!(
            matches!(above(caps), Err(PackageError::Ceiling(_))),
            "{caps}"
        );
    }
    let small = PrivateLimits {
        max_wasm: 7,
        ..LIMITS
    };
    let sig = mine.sign(&zip, "1.2.0");
    assert_eq!(
        read_private_package(&zip, &sig, &user_keys(&[&mine]), &small).unwrap_err(),
        PackageError::CodeTooBig
    );
}

/// Content, values and switches of its own, and what is refused of them.
#[test]
fn a_private_package_brings_content_values_and_options() {
    let mine = TestKey::new();
    let read = |caps: &str, code: bool, content: &[(&str, &[u8])]| {
        let m = manifest("com.example.lights", "1.2.0") + "[capabilities]\n" + caps;
        let mut files: Vec<(&str, &[u8])> = vec![
            ("plugin.toml", m.as_bytes()),
            ("LICENSE", b"MIT (made up)\n"),
            ("THIRD_PARTY_NOTICES.md", b"None.\n"),
        ];
        if code {
            files.push(("plugin.wasm", b"\0asm\x01\0\0\0"));
        }
        files.extend_from_slice(content);
        let zip = zip_of(&files);
        let sig = mine.sign(&zip, "1.2.0");
        read_private_package(&zip, &sig, &user_keys(&[&mine]), &LIMITS)
    };
    let all: &[(&str, &[u8])] = &[
        ("content/looks/a.json", b"{}"),
        ("content/mfds/a.json", b"{}"),
        ("content/overlays/a.json", b"{}"),
        ("content/panels/a.json", b"{}"),
    ];
    const ALL: &str = "content = [\"looks\", \"panels\", \"mfds\", \"overlays\"]\n";
    let option = |label: &str| {
        format!("[settings.one]\ntype = \"bool\"\ndefault = false\nlabel = \"{label}\"\n")
    };
    let p = read(ALL, false, all).unwrap();
    assert_eq!(p.content().len(), 4);
    assert_eq!(
        crate::review::content_counts(p.content()),
        "1 theme, 1 widget, 1 layout and 1 overlay template"
    );
    let with = format!(
        "{ALL}values = 1\n[values.done]\nkind = \"count\"\n{}",
        option("Loud")
    );
    let p = read(&with, true, all).unwrap();
    assert_eq!((p.manifest.values.len(), p.manifest.settings.len()), (1, 1));

    // A document names the package's own values and no other, however it is written.
    let named = |doc: &str| {
        let caps = "content = [\"panels\"]\nvalues = 1\n[values.done]\nkind = \"count\"\n";
        read(caps, true, &[("content/panels/a.json", doc.as_bytes())])
    };
    let p = named(r#"{"signal":"plugin.self.done","label":"my plugin.self.x"}"#).unwrap();
    let slug = p.slug().unwrap();
    assert_eq!(
        p.content()[0].text(Some(&slug)).unwrap(),
        format!(r#"{{"signal":"plugin.{slug}.done","label":"my plugin.self.x"}}"#)
    );
    let long = format!(r#"{{"a":[{{"signal":"plugin.self.{}"}}]}}"#, "a".repeat(52));
    for bad in [
        long.as_str(),
        r#"{"signal":"plugin.self.other"}"#,
        r#"{"signal":"plugin.lights.done"}"#,
        r#"{"signal":"plugin.selfish.done"}"#,
        r#"{"signal":"plugin.self"}"#,
        r#"{"signal":"plugin.self.done.x"}"#,
        r#"{"plugin.self.other":1}"#,
        r#"{"signal":"plugin.self.other","signal":"ship.hull"}"#,
        r#"{"signal":"\u0070lugin.self.done"}"#,
        r#"{"signal":"plugin\u002eother.done"}"#,
        r#"{"label":"\"plugin.self.done"}"#,
    ] {
        assert_eq!(
            named(bad).map(drop),
            Err(PackageError::ContentValue),
            "{bad}"
        );
    }

    let settings = Err(PackageError::Manifest(Rule::Settings));
    // Nobody would read a switch of a package without code.
    assert_eq!(
        read(&(ALL.to_string() + &option("Loud")), false, all).map(drop),
        settings
    );
    // Nothing hidden, and nothing that looks like the end of the quotes they stand in.
    for bad in [
        "Lo\u{202e}ud",
        "Lo\u{200b}ud",
        "Lo  ud",
        "Lo\u{201d}ud",
        "Lo''ud",
        "Lo;ud",
        "...",
    ] {
        let help = format!("{}help = \"{bad}\"\n", option("Loud"));
        for caps in [option(bad), help] {
            assert_eq!(read(&caps, true, &[]).map(drop), settings, "{bad:?}");
        }
    }
    // Content alone may have buttons, which the app carries out, and no link: nothing takes one.
    let opens = "opens = true\n[opens.mine]\nlabel = \"Mining\"\nscreen = \"mining\"\n";
    let p = read(&format!("{ALL}{opens}"), false, all).unwrap();
    assert_eq!(p.manifest.opens.len(), 1);
    let links = "links = true\n[links.show]\nlabel = \"Show\"\nopens_page = true\n";
    assert_eq!(
        read(&format!("{ALL}{links}"), false, all).map(drop),
        Err(PackageError::MissingFile)
    );
    // A kind that is not named, one that is named and not there, and one there is not.
    assert_eq!(
        read("content = [\"looks\"]\n", true, all).map(drop),
        Err(PackageError::ContentKinds)
    );
    assert_eq!(
        read(ALL, true, &all[..3]).map(drop),
        Err(PackageError::ContentKinds)
    );
    let sounds: &[(&str, &[u8])] = &[("content/sounds/a.json", b"{}")];
    assert!(read("", true, sounds).is_err());
    // One document too big, and one too many.
    let big = vec![b' '; crate::content::MAX_DOCUMENT as usize + 1];
    assert!(
        read(
            "content = [\"overlays\"]\n",
            false,
            &[("content/overlays/a.json", &big)]
        )
        .is_err()
    );
    let names: Vec<String> = (0..=crate::content::MAX_DOCUMENTS)
        .map(|n| format!("content/overlays/a{n}.json"))
        .collect();
    let many: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), &b"{}"[..])).collect();
    assert!(read("content = [\"overlays\"]\n", false, &many).is_err());
    assert!(read("content = [\"overlays\"]\n", false, &many[1..]).is_ok());
}

/// The compiled-in rows and the user's keys are two lists, and no reader takes both.
#[test]
fn key_of_a_compiled_slot_never_signs_private() {
    let (theirs, mine) = (TestKey::new(), TestKey::new());
    let zip = with_extra(&[]);
    let (by_slot, by_user) = (theirs.sign(&zip, "1.2.0"), mine.sign(&zip, "1.2.0"));
    let slots = [compiled_slot("com.example.lights", &theirs.line())];
    let private = |sig: &[u8]| read_private_package(&zip, sig, &user_keys(&[&mine]), &LIMITS);

    assert!(read_file_package(&zip, &by_slot, &slots).is_ok());
    assert!(private(&by_user).is_ok());
    // A user's key signs nothing for a compiled-in row, and the other way round.
    assert_eq!(
        read_file_package(&zip, &by_user, &slots).unwrap_err(),
        PackageError::UnknownKey
    );
    assert_eq!(private(&by_slot).unwrap_err(), PackageError::UnknownKey);
    // Nor when a caller mixes the lists up.
    let wrong = PluginKeys::new(&[&theirs.line()], UPDATER_KEY).unwrap();
    assert_eq!(
        read_private_package(&zip, &by_slot, &wrong, &LIMITS).unwrap_err(),
        PackageError::UnknownKey
    );
    assert_eq!(PluginKeys::private(&[]).unwrap_err(), KeyError::NoPluginKey);
}

#[test]
fn unsigned_is_still_refused() {
    let mine = TestKey::new();
    let zip = with_extra(&[]);
    let sig = mine.sign(&zip, "1.2.0");
    let read = |bytes: &[u8], sig: &[u8]| {
        read_private_package(bytes, sig, &user_keys(&[&mine]), &LIMITS).unwrap_err()
    };
    for none in [&b""[..], b" \n"] {
        assert_eq!(read(&zip, none), PackageError::Unsigned);
    }
    assert_eq!(read(&zip, b"x"), PackageError::BadSignature);
    // Other bytes under a good signature.
    let other = with_extra(&[("assets/icon.svg", b"<svg/>")]);
    assert_eq!(read(&other, &sig), PackageError::BadSignature);
}
