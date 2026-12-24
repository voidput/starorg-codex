//! Export pack (v2-content-packs.md section 5): a `.codexpack` built by allowlist. `pack.json`
//! is written from the fields below only, and the files are the sounds handed in, each
//! rebuilt without its tags (`starorg_core::telemetry::sound_strip`: an artist, a recorder's
//! notes, cover art), checked again by the sound library and named by its alert id. A sound
//! whose tags cannot be removed with certainty is refused. Nothing else (no handle, path,
//! device name, token, setting or session data) has a way in.

use super::archive::ZipReader;
use super::manifest::{self, FORMAT, VERSION};
use super::text::{clean, clean_opt};
use starorg_core::telemetry::{sound_library, sound_strip};
use std::io::Write;

/// What the user typed in the Export dialog.
#[derive(Debug, Clone, Default)]
pub struct ExportMeta {
    pub id: String,
    pub name: String,
    pub author: String,
    pub license: String,
    pub about: String,
}

/// One sound to put in the pack, for an alert id.
#[derive(Debug, Clone)]
pub struct ExportSound {
    pub alert: String,
    pub bytes: Vec<u8>,
    /// Recorded speech (sets `sounds.kind` to `voice` when every sound is).
    pub voice: bool,
}

/// The `.codexpack` bytes, checked by reading them back the way an install would.
pub fn build(meta: &ExportMeta, sounds: &[ExportSound]) -> Result<Vec<u8>, String> {
    if !manifest::valid_id(&meta.id) {
        return Err("The pack id must be 3 to 64 of a-z, 0-9, dot and dash, starting and ending with a letter or digit, and not a name the app keeps for itself.".into());
    }
    let name = clean(&meta.name, manifest::NAME_MAX);
    if name.is_empty() {
        return Err("A name is needed.".into());
    }
    if sounds.is_empty() {
        return Err("Pick at least one sound.".into());
    }
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    for s in sounds {
        if !super::read::known_alerts().contains(&s.alert) {
            return Err(format!(
                "No alert \"{}\" in this version.",
                clean(&s.alert, 48)
            ));
        }
        let bytes =
            sound_strip::without_tags(&s.bytes).map_err(|e| format!("{}: {e}.", s.alert))?;
        let f = sound_library::check(&bytes, &s.alert).map_err(|e| format!("{}: {e}", s.alert))?;
        let file = format!("sounds/{}.{}", s.alert, f.format.ext());
        if files
            .iter()
            .any(|(n, _)| n.starts_with(&format!("sounds/{}.", s.alert)))
        {
            return Err(format!("Two sounds for {}.", s.alert));
        }
        files.push((file, bytes));
    }
    let kind = if sounds.iter().all(|s| s.voice) {
        "voice"
    } else {
        "tones"
    };
    let mut pack = serde_json::Map::new();
    pack.insert("format".into(), FORMAT.into());
    pack.insert("version".into(), VERSION.into());
    pack.insert("id".into(), meta.id.clone().into());
    pack.insert("name".into(), name.into());
    pack.insert("pack_version".into(), "1.0.0".into());
    for (k, v, max) in [
        ("author", &meta.author, manifest::AUTHOR_MAX),
        ("license", &meta.license, manifest::LICENSE_MAX),
        ("about", &meta.about, manifest::ABOUT_MAX),
    ] {
        if let Some(v) = clean_opt(Some(v), max) {
            pack.insert(k.into(), v.into());
        }
    }
    pack.insert("kinds".into(), serde_json::json!(["sounds"]));
    pack.insert("sounds".into(), serde_json::json!({ "kind": kind }));
    pack.insert("needs_app".into(), manifest::app_version().into());
    let manifest =
        serde_json::to_vec_pretty(&serde_json::Value::Object(pack)).map_err(|e| e.to_string())?;

    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .last_modified_time(zip::DateTime::default())
        .unix_permissions(0o644);
    let mut put = |name: &str, bytes: &[u8]| -> Result<(), String> {
        zip.start_file(name, opts).map_err(|e| e.to_string())?;
        zip.write_all(bytes).map_err(|e| e.to_string())
    };
    put("pack.json", &manifest)?;
    files.sort_by(|a, b| a.0.cmp(&b.0));
    for (n, b) in &files {
        put(n, b)?;
    }
    let out = zip.finish().map_err(|e| e.to_string())?.into_inner();
    // Read back as an install would: what is written is a pack this app accepts.
    let mut r = ZipReader::new(out.clone())?;
    let back = super::archive::unpack(&mut r)?;
    super::read::read(back, None, String::new())?;
    Ok(out)
}
