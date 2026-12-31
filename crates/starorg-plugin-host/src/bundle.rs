//! The file a user picks to install a plugin (`docs/plans/specs/plugin-sandbox.md` section
//! 22.6): a **bundle**, a zip with `<name>.scplugin`, `<name>.scplugin.sig` and, if its maker put
//! it in, `<name>.pub`, the maker's public key. The file ends in `.zip` or `.starorg`; both are the
//! same thing.
//!
//! [`read_file`] reads the picked path once, up to one byte above the cap. [`read_bundle`] takes
//! the entries out under the archive rules of the package reader and hands them to it; no
//! check of the package is here. Which entry is which is told by its suffix, and the names are
//! trusted for nothing else.

use std::io::Read;
use std::path::Path;

use crate::package::{MAX_PACKED, MAX_SIGNATURE, PackageError, check_entry, open_zip, read_entry};

/// Largest `.pub` entry.
pub const MAX_KEY: usize = 1024;
/// Largest bundle: the files and room for the zip around them.
pub const MAX_BUNDLE: u64 = MAX_PACKED + MAX_SIGNATURE as u64 + 64 * 1024;

const PACKAGE: &str = ".scplugin";
const SIGNATURE: &str = ".scplugin.sig";
const KEY: &str = ".pub";

/// The package and its signature, unpacked and not yet checked.
#[derive(Clone, PartialEq, Eq)]
pub struct Bundle {
    pub package: Vec<u8>,
    pub signature: Vec<u8>,
    /// The text of the `.pub` entry. It vouches for nothing: it is only what a user can be asked
    /// about when this PC does not know the key.
    pub key: Option<String>,
}

impl std::fmt::Debug for Bundle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Bundle({} bytes)", self.package.len())
    }
}

/// Takes a bundle apart.
pub fn read_bundle(bytes: &[u8]) -> Result<Bundle, PackageError> {
    if bytes.len() as u64 > MAX_BUNDLE {
        return Err(PackageError::TooBigPacked);
    }
    let not_one = PackageError::NotABundle;
    let mut zip = open_zip(bytes, 3).map_err(|e| match e {
        PackageError::NotAZip | PackageError::TooManyFiles => not_one,
        e => e,
    })?;
    if !(2..=3).contains(&zip.len()) {
        return Err(not_one);
    }
    let (mut package, mut signature, mut key) = (None, None, None);
    for index in 0..zip.len() {
        // The zip reader itself refuses an encrypted entry and a compression it does not know.
        let entry = zip.by_index(index);
        let mut entry = entry.map_err(|_| PackageError::UnsupportedEntry)?;
        let name = check_entry(&entry)?;
        if entry.is_dir() || name.contains('/') {
            return Err(not_one);
        }
        if let Some(stem) = name.strip_suffix(SIGNATURE) {
            let body = read_entry(&mut entry, MAX_SIGNATURE as u64)?;
            if body.len() > MAX_SIGNATURE {
                return Err(PackageError::BadSignature);
            }
            signature = Some((stem.to_string(), body));
        } else if let Some(stem) = name.strip_suffix(PACKAGE) {
            let body = read_entry(&mut entry, MAX_PACKED)?;
            if body.len() as u64 > MAX_PACKED {
                return Err(PackageError::TooBigPacked);
            }
            package = Some((stem.to_string(), body));
        } else if let Some(stem) = name.strip_suffix(KEY) {
            let body = read_entry(&mut entry, MAX_KEY as u64)?;
            if body.len() > MAX_KEY {
                return Err(not_one);
            }
            key = Some((
                stem.to_string(),
                String::from_utf8(body).map_err(|_| not_one)?,
            ));
        } else {
            return Err(not_one);
        }
    }
    // Three entries of which one is a second package or signature.
    if zip.len() == 3 && key.is_none() {
        return Err(not_one);
    }
    match (package, signature) {
        (Some((a, package)), Some((b, signature)))
            if a == b && !a.is_empty() && key.as_ref().is_none_or(|(c, _)| *c == a) =>
        {
            Ok(Bundle {
                package,
                signature,
                key: key.map(|(_, text)| text),
            })
        }
        _ => Err(not_one),
    }
}

/// Why the picked file was not read. The text never holds the path.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum FileError {
    /// A folder, a pipe, a device or a link.
    #[error("This is not a plain file. Pick the plugin's .starorg or .zip file itself.")]
    NotAFile,
    /// Larger than [`MAX_BUNDLE`], or it grew while it was read.
    #[error("This file is too large for a plugin.")]
    TooBig,
    #[error("The file could not be read: {0}")]
    Io(std::io::ErrorKind),
}

/// Reads the picked file once. It must be a plain file, not a link to one, of at most
/// [`MAX_BUNDLE`] bytes; a file that grows while it is read is refused.
pub fn read_file(path: &Path) -> Result<Vec<u8>, FileError> {
    let io = |e: std::io::Error| FileError::Io(e.kind());
    let before = std::fs::symlink_metadata(path).map_err(io)?;
    if !before.file_type().is_file() {
        return Err(FileError::NotAFile);
    }
    let file = open(path).map_err(io)?;
    // What was opened, in case another file took its place in between.
    let opened = file.metadata().map_err(io)?;
    if !opened.file_type().is_file() {
        return Err(FileError::NotAFile);
    }
    if opened.len() > MAX_BUNDLE {
        return Err(FileError::TooBig);
    }
    read_capped(file, opened.len())
}

/// Opening never waits: a pipe put in the file's place would hold the thread until somebody
/// writes to it.
#[cfg(unix)]
fn open(path: &Path) -> std::io::Result<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    // O_NONBLOCK on the systems the app is built for.
    const NO_WAIT: i32 = if cfg!(target_os = "linux") { 0o4000 } else { 4 };
    std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(NO_WAIT)
        .open(path)
}

#[cfg(not(unix))]
fn open(path: &Path) -> std::io::Result<std::fs::File> {
    std::fs::File::open(path)
}

/// `len` bytes, and not one more.
fn read_capped(file: impl Read, len: u64) -> Result<Vec<u8>, FileError> {
    let mut out = Vec::new();
    file.take(len + 1)
        .read_to_end(&mut out)
        .map_err(|e| FileError::Io(e.kind()))?;
    if out.len() as u64 != len {
        return Err(FileError::TooBig);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Write};

    use super::*;
    use crate::package::{Slot, read_archive, read_file_package, sha256};
    use crate::package_tests::{PACKAGE as GOOD, SIG, keys};
    use zip::CompressionMethod::{Deflated, Stored};
    use zip::write::SimpleFileOptions;

    const NAME: &str = "com.example.lights-1.2.0.scplugin";

    fn zip_of(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, body) in entries {
            let how = SimpleFileOptions::default().compression_method(Deflated);
            w.start_file(*name, how).unwrap();
            w.write_all(body).unwrap();
        }
        w.finish().unwrap().into_inner()
    }

    fn sig_name() -> String {
        format!("{NAME}.sig")
    }

    /// Every place of `from` in the zip's headers becomes `to`.
    fn patched(mut z: Vec<u8>, from: &[u8], to: &[u8]) -> Vec<u8> {
        assert_eq!(from.len(), to.len());
        let found: Vec<usize> = (0..z.len() - from.len())
            .filter(|&at| &z[at..at + from.len()] == from)
            .collect();
        assert!(!found.is_empty());
        for at in found {
            z[at..at + to.len()].copy_from_slice(to);
        }
        z
    }

    fn slot() -> Slot {
        Slot {
            stub: starorg_plugin_api::Manifest::parse(
                "[plugin]\nid = \"com.example.lights\"\nname = \"Lights\"\n\
                 description = \"Made up.\"\nversion = \"0.0.0\"\napi = \"1\"\nkind = [\"sink\"]\n\
                 [capabilities]\nnet = [\"api.example.org\"]\nstorage = \"1MiB\"\n",
            )
            .unwrap(),
            keys: keys(),
            max_wasm: 1 << 20,
        }
    }

    #[test]
    fn bundle_rows() {
        let sig = sig_name();
        let good = zip_of(&[(NAME, GOOD), (&sig, SIG)]);
        let b = read_bundle(&good).unwrap();
        assert_eq!((b.package.as_slice(), b.signature.as_slice()), (GOOD, SIG));
        let other_order = zip_of(&[(&sig, SIG), (NAME, GOOD)]);
        assert_eq!(read_bundle(&other_order).unwrap(), b);

        let none = PackageError::NotABundle;
        for (z, want) in [
            (b"not a zip".to_vec(), none),
            (Vec::new(), none),
            // A `.scplugin` alone is a zip of its own.
            (GOOD.to_vec(), none),
            (zip_of(&[(NAME, GOOD)]), none),
            (zip_of(&[(NAME, GOOD), (&sig, SIG), ("README", b"x")]), none),
            (zip_of(&[(NAME, GOOD), ("other.scplugin.sig", SIG)]), none),
            (zip_of(&[(NAME, GOOD), ("other.scplugin", GOOD)]), none),
            (zip_of(&[(NAME, GOOD), ("a/b.scplugin.sig", SIG)]), none),
            (zip_of(&[(".scplugin", GOOD), (".scplugin.sig", SIG)]), none),
            (
                zip_of(&[(NAME, GOOD), ("../x.scplugin.sig", SIG)]),
                PackageError::ZipSlip,
            ),
            (
                zip_of(&[(NAME, GOOD), ("/x.scplugin.sig", SIG)]),
                PackageError::AbsolutePath,
            ),
            // A few kilobytes that inflate past the caps.
            (
                zip_of(&[(NAME, &vec![0; MAX_PACKED as usize + 1]), (&sig, SIG)]),
                PackageError::TooBigPacked,
            ),
            (
                zip_of(&[(NAME, GOOD), (&sig, &[b'A'; MAX_SIGNATURE + 1])]),
                PackageError::BadSignature,
            ),
            (vec![0; MAX_BUNDLE as usize + 1], PackageError::TooBigPacked),
        ] {
            assert_eq!(read_bundle(&z).unwrap_err(), want);
        }

        // Two entries of one name.
        let twice = zip_of(&[(NAME, GOOD), ("com.example.lights-1.2.0.scplugix", GOOD)]);
        let twice = patched(twice, b"1.2.0.scplugix", b"1.2.0.scplugin");
        assert_eq!(
            read_bundle(&twice).unwrap_err(),
            PackageError::DuplicateFile
        );
        // The encrypted flag, and another compression, in both headers of each entry.
        for (at, value) in [(6usize, 1u8), (8, 14)] {
            let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
            for (name, body) in [(NAME, GOOD), (sig.as_str(), SIG)] {
                let how = SimpleFileOptions::default().compression_method(Stored);
                w.start_file(name, how).unwrap();
                w.write_all(body).unwrap();
            }
            let mut z = w.finish().unwrap().into_inner();
            // The local header is the file's start; the package's own headers are inside it, so
            // only the outer central directory is searched from the end.
            z[at] = value;
            let mark = b"PK\x01\x02";
            let last = (0..z.len() - 4).rev().filter(|&i| &z[i..i + 4] == mark);
            for i in last.take(2).collect::<Vec<_>>() {
                z[i + at + 2] = value;
            }
            assert_eq!(read_bundle(&z).unwrap_err(), PackageError::UnsupportedEntry);
        }
        let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
        w.start_file(&*sig, SimpleFileOptions::default()).unwrap();
        w.write_all(SIG).unwrap();
        w.add_symlink(NAME, "/etc/passwd", SimpleFileOptions::default())
            .unwrap();
        let link = w.finish().unwrap().into_inner();
        assert_eq!(read_bundle(&link).unwrap_err(), PackageError::Symlink);
    }

    #[test]
    fn the_makers_key_may_be_a_third_entry() {
        let (sig, key) = (sig_name(), "com.example.lights-1.2.0.pub");
        let with = |name: &str, body: &[u8]| {
            read_bundle(&zip_of(&[(NAME, GOOD), (&sig, SIG), (name, body)]))
        };
        assert_eq!(
            with(key, b"made up").unwrap().key.as_deref(),
            Some("made up")
        );
        let two = read_bundle(&zip_of(&[(NAME, GOOD), (&sig, SIG)])).unwrap();
        assert_eq!(two.key, None);
        let big = vec![b'A'; MAX_KEY + 1];
        for (name, body) in [
            ("other-1.2.0.pub", &b"made up"[..]),
            (".pub", b"made up"),
            ("a/com.example.lights-1.2.0.pub", b"made up"),
            ("readme.txt", b"made up"),
            ("b.scplugin", GOOD),
            ("b.scplugin.sig", SIG),
            (key, &big),
            (key, &[0xff, 0xfe]),
        ] {
            assert_eq!(
                with(name, body).unwrap_err(),
                PackageError::NotABundle,
                "{name}"
            );
        }
        let three = zip_of(&[(NAME, GOOD), (&sig, SIG), (key, b"a"), ("b.pub", b"b")]);
        assert_eq!(read_bundle(&three).unwrap_err(), PackageError::NotABundle);
        let no_signature = zip_of(&[(NAME, GOOD), (key, b"a")]);
        assert_eq!(
            read_bundle(&no_signature).unwrap_err(),
            PackageError::NotABundle
        );
    }

    /// What is in the bundle gets every check of the package reader.
    #[test]
    fn hostile_packages_through_the_bundle() {
        let slots = [slot()];
        let sig = sig_name();
        let through = |package: &[u8], signature: &[u8]| {
            let b = read_bundle(&zip_of(&[(NAME, package), (&sig, signature)])).unwrap();
            read_file_package(&b.package, &b.signature, &slots)
        };
        let p = through(GOOD, SIG).unwrap();
        assert_eq!(p.sha256, sha256(GOOD));
        let changed = {
            let mut c = GOOD.to_vec();
            c[40] ^= 1;
            c
        };
        let nested = zip_of(&[("anything.txt", b"made up")]);
        for (package, signature, want) in [
            (GOOD, &b""[..], PackageError::Unsigned),
            (GOOD, b"made up", PackageError::BadSignature),
            (&changed, SIG, PackageError::BadSignature),
            // A zip that is no package: its signature does not verify, and it is never opened.
            (&nested, SIG, PackageError::BadSignature),
        ] {
            assert_eq!(through(package, signature).unwrap_err(), want);
        }
    }

    #[test]
    fn bundle_rows_of_the_path() {
        let dir = tempfile::tempdir().unwrap();
        let at = |name: &str| dir.path().join(name);
        std::fs::write(at("a.zip"), b"made up").unwrap();
        assert_eq!(read_file(&at("a.zip")).unwrap(), b"made up");
        assert_eq!(read_file(dir.path()).unwrap_err(), FileError::NotAFile);
        assert_eq!(
            read_file(&at("none.zip")).unwrap_err(),
            FileError::Io(std::io::ErrorKind::NotFound)
        );
        let big = std::fs::File::create(at("big.zip")).unwrap();
        big.set_len(MAX_BUNDLE + 1).unwrap();
        assert_eq!(read_file(&at("big.zip")).unwrap_err(), FileError::TooBig);
        big.set_len(MAX_BUNDLE).unwrap();
        assert!(read_file(&at("big.zip")).is_ok());
        // It grew after its length was looked at, or shrank.
        assert_eq!(read_capped(&b"12345"[..], 4), Err(FileError::TooBig));
        assert_eq!(read_capped(&b"123"[..], 4), Err(FileError::TooBig));
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(at("a.zip"), at("link.zip")).unwrap();
            assert_eq!(read_file(&at("link.zip")).unwrap_err(), FileError::NotAFile);
            assert_eq!(
                read_file(Path::new("/dev/null")).unwrap_err(),
                FileError::NotAFile
            );
            let pipe = at("pipe.zip");
            let made = std::process::Command::new("mkfifo").arg(&pipe).status();
            if made.is_ok_and(|s| s.success()) {
                assert_eq!(read_file(&pipe).unwrap_err(), FileError::NotAFile);
                // And one that took the file's place after the first look does not hang.
                assert!(!open(&pipe).unwrap().metadata().unwrap().is_file());
            }
        }
    }

    #[test]
    fn no_bundle_panics() {
        let good = zip_of(&[(NAME, GOOD), (&sig_name(), SIG)]);
        for n in (0..good.len()).step_by(7) {
            let _ = read_bundle(&good[..n]);
            let mut z = good.clone();
            z[n] ^= 0x55;
            let _ = read_bundle(&z);
        }
        assert!(read_archive(&good).is_err());
    }
}
