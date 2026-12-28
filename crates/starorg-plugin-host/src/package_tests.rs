//! The reader rows of the hostile-package table (`docs/plans/specs/plugin-sandbox.md` section
//! 16). Signed packages are the fixtures of `tests/fixtures/package-v1/` (made-up, see its
//! README); hostile zips are built here.

use std::io::{Cursor, Write};

use starorg_plugin_api::{PluginId, Rule, Version};

use crate::package::{
    Expected, KeyError, MAX_FILES, MAX_PACKED, MAX_WASM, Member, PackageError, PluginKeys,
    read_archive, read_package, read_package_within, reread_installed, sha256, verify_signature,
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
fn zip_of(entries: &[(&str, &[u8])]) -> Vec<u8> {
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
    assert_eq!(read_archive(&z).unwrap().len(), 5);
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
    assert_eq!(read_archive(&z).unwrap().len(), 4);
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
        reread_installed(&big).unwrap_err(),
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

    // Every member within its own cap, together over the unpacked cap.
    let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
    w.start_file("plugin.toml", opts()).unwrap();
    w.write_all(m.as_bytes()).unwrap();
    w.start_file("plugin.wasm", opts()).unwrap();
    zeros(&mut w, MAX_WASM);
    w.start_file("THIRD_PARTY_NOTICES.md", opts()).unwrap();
    zeros(&mut w, crate::package::MAX_NOTICES);
    w.start_file("LICENSE", opts()).unwrap();
    zeros(&mut w, crate::package::MAX_LICENSE);
    let z = w.finish().unwrap().into_inner();
    assert_eq!(read_archive(&z).unwrap_err(), PackageError::TooBigUnpacked);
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
        verify_signature(PACKAGE, SIGNED_1_3_0, &keys()).unwrap(),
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
    let e = reread_installed(&z).unwrap_err();
    assert_eq!(e, PackageError::Manifest(Rule::Syntax));
    assert!(!e.to_string().contains("planted"));
    let m = manifest("com.example.lights", "1.2.0").replace("api = \"1\"", "api = \"planted\"");
    let z = zip_of(&[
        ("plugin.toml", m.as_bytes()),
        ("plugin.wasm", b"\0asm\x01\0\0\0"),
        ("LICENSE", b"x"),
        ("THIRD_PARTY_NOTICES.md", b"x"),
    ]);
    let e = reread_installed(&z).unwrap_err();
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
        let _ = reread_installed(&pkg);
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
    let within = stub("com.example.lights", "[\"sink\"]");
    let p = read_package_within(PACKAGE, SIG, &expected(), &keys(), &within).unwrap();
    assert_eq!(p.id().as_str(), "com.example.lights");
    assert_eq!(
        read_package_within(
            PACKAGE,
            SIG,
            &expected(),
            &keys(),
            &stub("com.example.other", "[\"sink\"]")
        )
        .err(),
        Some(PackageError::Ceiling(CeilingError::OtherId))
    );
    let e = read_package_within(
        PACKAGE,
        SIG,
        &expected(),
        &keys(),
        &stub("com.example.lights", "[\"provider\"]"),
    )
    .err();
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
    // The reader's own checks come first: a wrong hash is still a wrong hash.
    let mut bad = expected();
    bad.sha256[0] ^= 1;
    assert_eq!(
        read_package_within(PACKAGE, SIG, &bad, &keys(), &within).err(),
        Some(PackageError::WrongHash)
    );
}
