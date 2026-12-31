//! Packs and checks a private plugin on this PC, for `scripts/private-plugin.mjs`
//! (docs/private-plugins.md). It signs nothing, asks no network and touches no settings: the
//! check is the app's own reader, limits and engine over the file.
//!
//! ```text
//! private-plugin pack <folder> <out folder>     writes <id>-<version>.scplugin, prints its version and path
//! private-plugin bundle <package> <key.pub> <out>   puts the package, its .sig and the key into one file
//! private-plugin check <file> [<key.pub>]       would the app take it, and what would it ask for?
//! ```

use std::error::Error;
use std::io::{Cursor, Write};
use std::path::Path;
use std::sync::Arc;

use starorg_codex_app::plugins::sandbox::private::LIMITS;
use starorg_codex_app::plugins::sandbox::slots::DEFAULT_MEMORY;
use starorg_plugin_api::{ContentGrant, Manifest};
use starorg_plugin_host::bundle;
use starorg_plugin_host::content::check_values;
use starorg_plugin_host::package::{Member, hex, read_private_package, sha256};
use starorg_plugin_host::private::{KeySafe, KeyStore, Reserved, SafeError};
use starorg_plugin_host::review::content_counts;
use starorg_plugin_host::sandbox::Granted;
use starorg_plugin_wasm::Module;

type Done<T> = Result<T, Box<dyn Error>>;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let done = match args[..] {
        ["pack", folder, out] => pack(Path::new(folder), Path::new(out)),
        ["bundle", package, key, out] => {
            put_together(Path::new(package), Path::new(key), Path::new(out))
        }
        ["check", file] => check(Path::new(file), None),
        ["check", file, key] => check(Path::new(file), Some(Path::new(key))),
        _ => Err(
            "pack <folder> <out folder> | bundle <package> <pub> <out> | check <file> [<pub>]"
                .into(),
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
    // The code as it is, or its text form. A plugin of cockpit content alone has none.
    let (code, source) = (folder.join("plugin.wasm"), folder.join("plugin.wat"));
    if code.exists() {
        files.push(("plugin.wasm", read(&code)?));
    } else if source.exists() || !manifest.capabilities.is_content_only() {
        files.push(("plugin.wasm", wat::parse_file(source)?));
    }
    let content = documents(folder, &manifest)?;
    for member in [Member::License, Member::Notices, Member::Icon] {
        let path = folder.join(member.path());
        if member.required() || path.exists() {
            files.push((member.path(), read(&path)?));
        }
    }
    let members = files.iter().map(|(n, b)| (*n, b.as_slice()));
    let documents = content.iter().map(|(n, b)| (n.as_str(), b.as_slice()));
    let files: Vec<(&str, &[u8])> = members.chain(documents).collect();
    std::fs::create_dir_all(out)?;
    let name = format!("{}-{}.scplugin", manifest.id, manifest.version);
    let path = out.join(name);
    std::fs::write(&path, zip(&files)?)?;
    println!("{}\n{}", manifest.version, path.display());
    Ok(())
}

/// `content/<kind>/<name>.json` of every kind the manifest names. Everything in those folders
/// goes in, so that a file the app refuses is said by the check and not left out.
fn documents(folder: &Path, manifest: &Manifest) -> Done<Vec<(String, Vec<u8>)>> {
    let mut out = Vec::new();
    for kind in &manifest.capabilities.content {
        let at = folder.join("content").join(kind.as_str());
        let files = std::fs::read_dir(&at).map_err(|e| format!("{}: {e}", at.display()))?;
        for file in files {
            let path = file?.path();
            let name = path.file_name().and_then(|n| n.to_str());
            let name = name.ok_or("a file in content/ has no plain name")?;
            let body = read(&path)?;
            serde_json::from_slice::<serde::de::IgnoredAny>(&body)
                .map_err(|e| format!("{}: {e}", path.display()))?;
            let at = format!("content/{}/{name}", kind.as_str());
            // The app refuses it as well, without the name of the file.
            if !check_values(&body, &manifest.values) {
                let why = "every live value has to be `plugin.self.<name>`, with a name that \
                           plugin.toml declares";
                return Err(format!("{at}: {why}").into());
            }
            out.push((at, body));
        }
    }
    out.sort();
    for kind in ContentGrant::ALL {
        let there = folder.join("content").join(kind.as_str()).exists();
        if there && !manifest.capabilities.content.contains(&kind) {
            let kind = kind.as_str();
            let why = format!("content/{kind} is there, and `content` in plugin.toml lacks it");
            return Err(why.into());
        }
    }
    Ok(out)
}

fn put_together(package: &Path, key: &Path, out: &Path) -> Done<()> {
    let name = package.file_name().and_then(|n| n.to_str());
    let name = name.ok_or("the package has no name")?;
    let signed = format!("{name}.sig");
    let signature = read(&package.with_file_name(&signed))?;
    let stem = name
        .strip_suffix(".scplugin")
        .ok_or("the package's name does not end in .scplugin")?;
    let files = [
        (name, &*read(package)?),
        (&signed, &signature),
        (&format!("{stem}.pub"), &read(key)?),
    ];
    std::fs::write(out, zip(&files)?)?;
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

fn check(file: &Path, key: Option<&Path>) -> Done<()> {
    let bundle = bundle::read_bundle(&bundle::read_file(file)?)?;
    let named = key.map(|k| Ok::<_, Box<dyn Error>>(String::from_utf8(read(k)?)?));
    let named = named.transpose()?;
    let text = named.as_ref().or(bundle.key.as_ref());
    let text = text.ok_or("The file does not bring its maker's key. Name the .pub file too.")?;
    let store = KeyStore::new(
        std::env::temp_dir().join("no-such-folder-of-starorg-codex"),
        Arc::new(NoKeyring),
        Reserved::default(),
    );
    let key = store.check_key(text, "key", 0)?;
    if let Some(inside) = &bundle.key
        && store.check_key(inside, "key", 0)?.fingerprint() != key.fingerprint()
    {
        return Err("The key in the file is not the one you named.".into());
    }
    let keys = key.reader_key()?;
    let package = read_private_package(&bundle.package, &bundle.signature, &keys, &LIMITS)?;
    let id = package.own_id().ok_or("it has no id of its own")?;
    store.check_id(id)?;
    let version = package.version();
    let app = starorg_plugin_api::Version::parse(env!("CARGO_PKG_VERSION"))?;
    if !package.manifest.fits_app(app) {
        return Err(format!("It needs a newer version of StarOrg Codex than {app}.").into());
    }
    let wasm = package.member(Member::Wasm);
    if let Some(wasm) = wasm {
        Module::load_capped(wasm, DEFAULT_MEMORY).map_err(|e| format!("plugin.wasm: {e}"))?;
    }

    match bundle.key {
        Some(_) => println!("Good: the app takes this file, and asks about its maker's key once."),
        None => println!(
            "Good: the app takes this file once the key {} is on its list. The file does not bring it.",
            key.id
        ),
    }
    println!("Key      {} (its fingerprint)", key.fingerprint());
    println!("Id       {id}");
    println!("Version  {version}");
    println!(
        "File     {} (SHA-256 of the package)",
        hex(&sha256(&bundle.package))
    );
    match wasm {
        Some(wasm) => println!("Code     {} bytes", wasm.len()),
        None => println!("Code     none: cockpit content alone"),
    }
    println!("It asks for:");
    let asks = Granted::asked(&package.manifest);
    for grant in &asks {
        println!("  {grant}");
    }
    if asks.is_empty() {
        println!("  nothing");
    }
    if !package.content().is_empty() {
        println!("It brings {}:", content_counts(package.content()));
        for item in package.content() {
            println!("  {}", item.path());
        }
    }
    for f in &package.manifest.settings {
        println!("Its option {:?} is off at first.", f.label);
    }
    Ok(())
}
