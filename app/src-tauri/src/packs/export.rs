//! Export pack (v2-content-packs.md section 5): a `.codexpack` built by allowlist. `pack.json`
//! is written from the fields below only, and the files are the sounds handed in, each
//! rebuilt without its tags (`starorg_core::telemetry::sound_strip`: an artist, a recorder's
//! notes, cover art), checked again by the sound library and named by its alert id. A sound
//! whose tags cannot be removed with certainty is refused. The user's own looks, panels and screens go in
//! as the designer's sharing writes them, named from their own `name` (never by an id).
//! Nothing else (no handle, path, device name, token, setting or session data) has a way in.

use super::PackKind;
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
    /// Of the pack (`1.0.0`); empty: `1.0.0`.
    pub version: String,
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

/// One of the user's own looks, panels or screens, as its document's text.
#[derive(Debug, Clone)]
pub struct ExportDoc {
    pub kind: PackKind,
    pub text: String,
}

/// The fields a look or panel document has (`app/src/lib/designer/look.ts` and `panel.ts`):
/// anything else at its top (an id, an author, a note) is refused, not written.
const LOOK_FIELDS: &[&str] = &[
    "format", "version", "name", "colour", "shape", "type", "effects", "frame", "variants",
    "palette", "floor",
];
const PANEL_FIELDS: &[&str] = &[
    "format", "version", "name", "title", "size", "needs", "elements", "shapes",
];

/// The fields a shared screen has (`exportDesign` in `app/src/lib/designer/share.ts`), and those of
/// the design in it: nothing about a pack, a display or its input.
const SCREEN_FIELDS: &[&str] = &[
    "format", "version", "kind", "name", "app", "panels", "looks", "layouts",
];
/// The same of a shared overlay (`exportOverlay`): its CrimeStat and sound switches stay home.
const OVERLAY_FIELDS: &[&str] = &[
    "format", "version", "kind", "name", "app", "panels", "looks", "overlays",
];
const STREAM_FIELDS: &[&str] = &[
    "kind",
    "id",
    "name",
    "w",
    "h",
    "look",
    "follow_maker",
    "instrument",
    "pages",
    "logic",
];
const DESIGN_FIELDS: &[&str] = &["kind", "id", "name", "made_for", "hints", "pages", "logic"];

fn only(
    o: &serde_json::Map<String, serde_json::Value>,
    fields: &[&str],
    what: &str,
) -> Result<(), String> {
    match o.keys().find(|k| !fields.contains(&k.as_str())) {
        Some(k) => Err(format!(
            "A {what} holds \"{}\", which is not part of a {what}.",
            clean(k, 40)
        )),
        None => Ok(()),
    }
}

/// A screen or an overlay carries its own panels and looks: each under the rule of its kind, and
/// one design in the list `designs`.
fn check_whole(
    o: &serde_json::Map<String, serde_json::Value>,
    kind: PackKind,
    designs: &str,
    design_fields: &[&str],
) -> Result<(), String> {
    let what = kind.label();
    let not = || format!("Not a {what} document.");
    if o.get("kind").and_then(|k| k.as_str()) != Some(kind.word()) {
        return Err(not());
    }
    let list = |k: &str| {
        o.get(k)
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default()
    };
    for (key, what, fields) in [
        ("panels", "panel", PANEL_FIELDS),
        ("looks", "look", LOOK_FIELDS),
        (designs, "design", design_fields),
    ] {
        for v in list(key) {
            only(v.as_object().ok_or_else(not)?, fields, what)?;
        }
    }
    if list(designs).len() != 1 {
        return Err(format!("A {what} holds one design."));
    }
    Ok(())
}

/// Where a look, panel or screen goes in the pack: `looks/<words of its name>.json`, numbered when
/// taken.
fn doc_file(d: &ExportDoc, files: &[(String, Vec<u8>)]) -> Result<String, String> {
    let (what, format, fields) = match d.kind {
        PackKind::Look => ("look", "starorg-codex-look", LOOK_FIELDS),
        PackKind::Panel => ("panel", "starorg-codex-panel", PANEL_FIELDS),
        PackKind::Mfd => ("screen", "starorg-codex-layout", SCREEN_FIELDS),
        PackKind::Overlay => ("overlay", "starorg-codex-layout", OVERLAY_FIELDS),
        PackKind::Sounds => return Err("A sound is not a look, a panel or a screen.".into()),
    };
    let v: serde_json::Value =
        serde_json::from_str(&d.text).map_err(|_| format!("A {what} is not JSON."))?;
    let o = v
        .as_object()
        .filter(|o| o.get("format").and_then(|f| f.as_str()) == Some(format))
        .ok_or_else(|| format!("Not a {what} document."))?;
    only(o, fields, what)?;
    match d.kind {
        PackKind::Mfd => check_whole(o, d.kind, "layouts", DESIGN_FIELDS)?,
        PackKind::Overlay => check_whole(o, d.kind, "overlays", STREAM_FIELDS)?,
        _ => {}
    }
    let name = o.get("name").and_then(|n| n.as_str()).unwrap_or("");
    let stem: String = name
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join("-")
        .to_ascii_lowercase()
        .chars()
        .take(40)
        .collect();
    let stem = stem.trim_end_matches('-');
    // A name the reader refuses ("Con" is a Windows device) goes behind the kind's own word.
    let stem = match stem {
        "" => what.to_string(),
        s if super::archive::doc_name(s) => s.to_string(),
        s => format!("{what}-{s}"),
    };
    let path = |n: usize| match n {
        1 => format!("{}/{stem}.json", d.kind.folder()),
        n => format!("{}/{stem}-{n}.json", d.kind.folder()),
    };
    Ok((1..)
        .map(path)
        .find(|p| !files.iter().any(|(f, _)| f == p))
        .unwrap_or_default())
}

/// The `.codexpack` bytes, checked by reading them back the way an install would.
pub fn build(
    meta: &ExportMeta,
    sounds: &[ExportSound],
    docs: &[ExportDoc],
) -> Result<Vec<u8>, String> {
    if !manifest::valid_id(&meta.id) {
        return Err("The pack id must be 3 to 64 of a-z, 0-9, dot and dash, starting and ending with a letter or digit, and not a name the app keeps for itself.".into());
    }
    let name = clean(&meta.name, manifest::NAME_MAX);
    if name.is_empty() {
        return Err("A name is needed.".into());
    }
    if sounds.is_empty() && docs.is_empty() {
        return Err("Pick at least one sound, look, panel, screen or overlay.".into());
    }
    let version = match meta.version.trim() {
        "" => "1.0.0",
        v if manifest::valid_version(v) => v,
        _ => return Err("The version must be like 1.0.0.".into()),
    };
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
    for d in docs {
        files.push((doc_file(d, &files)?, d.text.clone().into_bytes()));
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
    pack.insert("pack_version".into(), version.into());
    for (k, v, max) in [
        ("author", &meta.author, manifest::AUTHOR_MAX),
        ("license", &meta.license, manifest::LICENSE_MAX),
        ("about", &meta.about, manifest::ABOUT_MAX),
    ] {
        if let Some(v) = clean_opt(Some(v), max) {
            pack.insert(k.into(), v.into());
        }
    }
    let mut kinds: Vec<&str> = Vec::new();
    for k in [
        PackKind::Look,
        PackKind::Mfd,
        PackKind::Overlay,
        PackKind::Panel,
    ] {
        if docs.iter().any(|d| d.kind == k) {
            kinds.push(k.word());
        }
    }
    if !sounds.is_empty() {
        kinds.push(PackKind::Sounds.word());
        pack.insert("sounds".into(), serde_json::json!({ "kind": kind }));
    }
    pack.insert("kinds".into(), serde_json::json!(kinds));
    pack.insert("needs_app".into(), manifest::app_numbers().into());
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
    let back = super::read::read(back, None, String::new())?;
    if let Some(s) = back.skipped.first() {
        return Err(format!("{}: {}", s.file, s.reason));
    }
    Ok(out)
}
