//! Packs and checks a private plugin on this PC, for `scripts/private-plugin.mjs`
//! (docs/private-plugins.md). It signs nothing, asks no network and touches no settings: the
//! check is the app's own reader, limits and engine over the file.
//!
//! ```text
//! private-plugin pack <folder> <out folder>     writes <id>-<version>.scplugin, prints its version and path
//! private-plugin bundle <package> <out.zip>     puts the package and its .sig into one zip
//! private-plugin check <bundle.zip> <key.pub>   would the app take it, and what would it ask for?
//! ```

use std::error::Error;
use std::io::{Cursor, Write};
use std::path::Path;
use std::sync::Arc;

use starorg_codex_app::plugins::sandbox::private::LIMITS;
use starorg_codex_app::plugins::sandbox::slots::DEFAULT_MEMORY;
use starorg_plugin_api::Manifest;
use starorg_plugin_host::bundle;
use starorg_plugin_host::package::{Member, hex, read_private_package, sha256};
use starorg_plugin_host::private::{KeySafe, KeyStore, Reserved, SafeError};
use starorg_plugin_host::sandbox::Granted;
use starorg_plugin_wasm::Module;

type Done<T> = Result<T, Box<dyn Error>>;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let done = match args[..] {
        ["pack", folder, out] => pack(Path::new(folder), Path::new(out)),
        ["bundle", package, out] => put_together(Path::new(package), Path::new(out)),
        ["check", zip, key] => check(Path::new(zip), Path::new(key)),
        _ => Err(
            "pack <folder> <out folder> | bundle <package> <out.zip> | check <zip> <pub>".into(),
        ),
    };
    if let Err(why) = done {
        eprintln!("{why}");
        std::process::exit(1);
    }
}

fn read(path: &Path) -> Done<Vec<u8>> {
    std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()).into())
}

fn zip(files: &[(&str, &[u8])]) -> Done<Vec<u8>> {
    let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
    // A fixed time: the same files make the same package.
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .last_modified_time(zip::DateTime::default());
    for (name, body) in files {
        w.start_file(*name, options)?;
        w.write_all(body)?;
    }
    Ok(w.finish()?.into_inner())
}

fn pack(folder: &Path, out: &Path) -> Done<()> {
    let text = String::from_utf8(read(&folder.join("plugin.toml"))?)?;
    let manifest = Manifest::parse(&text).map_err(|e| format!("plugin.toml: {e}"))?;
    let mut files = vec![("plugin.toml", text.into_bytes())];
    // The code as it is, or its text form.
    let code = folder.join("plugin.wasm");
    let wasm = if code.exists() {
        read(&code)?
    } else {
        wat::parse_file(folder.join("plugin.wat"))?
    };
    files.push(("plugin.wasm", wasm));
    for member in [Member::License, Member::Notices, Member::Icon] {
        let path = folder.join(member.path());
        if member.required() || path.exists() {
            files.push((member.path(), read(&path)?));
        }
    }
    let files: Vec<(&str, &[u8])> = files.iter().map(|(n, b)| (*n, b.as_slice())).collect();
    std::fs::create_dir_all(out)?;
    let name = format!("{}-{}.scplugin", manifest.id, manifest.version);
    let path = out.join(name);
    std::fs::write(&path, zip(&files)?)?;
    println!("{}\n{}", manifest.version, path.display());
    Ok(())
}

fn put_together(package: &Path, out: &Path) -> Done<()> {
    let name = package.file_name().and_then(|n| n.to_str());
    let name = name.ok_or("the package has no name")?;
    let signed = format!("{name}.sig");
    let signature = read(&package.with_file_name(&signed))?;
    std::fs::write(out, zip(&[(name, &read(package)?), (&signed, &signature)])?)?;
    Ok(())
}

/// The list of keys lives in memory here: the real one and the system's keyring are not asked.
struct NoKeyring;

impl KeySafe for NoKeyring {
    fn get(&self) -> Result<Option<String>, SafeError> {
        Ok(None)
    }
    fn set(&self, _: &str) -> Result<(), SafeError> {
        Err(SafeError)
    }
    fn random(&self) -> Option<[u8; 32]> {
        None
    }
}

fn check(zip: &Path, key: &Path) -> Done<()> {
    let key = String::from_utf8(read(key)?)?;
    let store = KeyStore::new(
        std::env::temp_dir().join("no-such-folder-of-starorg-codex"),
        Arc::new(NoKeyring),
        Reserved::default(),
    );
    let key = store.check_key(&key, "key", 0)?;
    let keys = key.reader_key()?;
    let bundle = bundle::read_bundle(&bundle::read_file(zip)?)?;
    let package = read_private_package(&bundle.package, &bundle.signature, &keys, &LIMITS)?;
    let id = package.own_id().ok_or("it has no id of its own")?;
    store.check_id(id)?;
    let version = package.version();
    let app = starorg_plugin_api::Version::parse(env!("CARGO_PKG_VERSION"))?;
    if !package.manifest.fits_app(app) {
        return Err(format!("It needs a newer version of StarOrg Codex than {app}.").into());
    }
    let wasm = package.member(Member::Wasm).ok_or("it has no code")?;
    Module::load_capped(wasm, DEFAULT_MEMORY).map_err(|e| format!("plugin.wasm: {e}"))?;

    println!(
        "Good: the app takes this file from somebody who has added the key {}.",
        key.id
    );
    println!("Key      {} (its fingerprint)", key.fingerprint());
    println!("Id       {id}");
    println!("Version  {version}");
    println!(
        "File     {} (SHA-256 of the package)",
        hex(&sha256(&bundle.package))
    );
    println!("Code     {} bytes", wasm.len());
    println!("It asks for:");
    let asks = Granted::asked(&package.manifest);
    for grant in &asks {
        println!("  {grant}");
    }
    if asks.is_empty() {
        println!("  nothing");
    }
    Ok(())
}
