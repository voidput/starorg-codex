//! `pack.json` (v2-content-packs.md section 3): the new format (`format:
//! "starorg-codex-pack"`, `version: 1`) and the older sound pack file it is a superset of
//! (`name`, `author`, `kind` of `voice` or `tones`, and for the bundled voice packs
//! `category`, `explicit`, `voice`), which reads as a `sounds` pack.

use super::text::{clean, clean_opt};
use serde_json::Value;

/// `format` of a pack.
pub const FORMAT: &str = "starorg-codex-pack";
/// The one `version` this build reads.
pub const VERSION: u64 = 1;

pub const NAME_MAX: usize = 60;
pub const AUTHOR_MAX: usize = 80;
/// An older sound pack's author line (the bundled ones name the voice and who made them).
pub const LEGACY_AUTHOR_MAX: usize = 200;
pub const LICENSE_MAX: usize = 64;
pub const ABOUT_MAX: usize = 400;
/// Most kinds a pack may list.
pub const KINDS_MAX: usize = 16;

/// What `pack.json` says, checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Manifest {
    Pack(PackManifest),
    /// An older sound pack file (no `format`).
    Legacy(LegacyManifest),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackManifest {
    pub id: String,
    pub name: String,
    pub pack_version: String,
    pub author: Option<String>,
    pub license: Option<String>,
    pub about: Option<String>,
    /// As listed, cleaned (known or not).
    pub kinds: Vec<String>,
    /// `sounds.kind`: `tones` (the default) or `voice`.
    pub sounds_kind: String,
    pub needs_app: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegacyManifest {
    /// `None`: the folder's name stands in (as the voice index does).
    pub name: Option<String>,
    pub author: String,
    /// `voice` (the default) or `tones`.
    pub kind: String,
    pub category: Option<String>,
    pub explicit: bool,
    pub voice: Option<String>,
}

/// A pack id: `a-z 0-9 . -`, 3 to 64, starting and ending with a letter or digit, no `..`,
/// and no name Windows keeps for a device or the store uses for itself (it is a folder name in
/// `packs/`).
pub fn valid_id(id: &str) -> bool {
    // One rule with the sound choices that name a pack (`pack:<id>:<sound>`).
    starorg_core::telemetry::sounds::valid_pack_id(id) && !super::store::reserved(id)
}

/// A pack version: `A-Z a-z 0-9 . + -`, 1 to 32, the same ends rule (also a folder name).
pub fn valid_version(v: &str) -> bool {
    (1..=32).contains(&v.len())
        && v.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'+' | b'-'))
        && safe_segment(v)
}

/// The id of an older sound pack (its folder's name): the voice pack rule, `a-z 0-9 _`, 1 to
/// 32, not `system` and no name of the store's own.
pub fn valid_legacy_id(id: &str) -> bool {
    (1..=32).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        && id != starorg_core::telemetry::voice::SYSTEM_VOICE
        && !super::store::reserved(id)
        && safe_segment(id)
}

fn safe_segment(s: &str) -> bool {
    let first = s.as_bytes().first().copied().unwrap_or(b'.');
    let last = s.as_bytes().last().copied().unwrap_or(b'.');
    first.is_ascii_alphanumeric()
        && last.is_ascii_alphanumeric()
        && !s.contains("..")
        && !starorg_core::telemetry::sounds::device_name(s)
}

/// `a.b.c` as numbers (anything after `-` or `+` ignored).
pub fn semver(v: &str) -> Option<(u64, u64, u64)> {
    let core = v.split(['-', '+']).next()?;
    let mut it = core.split('.').map(|p| p.parse::<u64>().ok());
    let t = (it.next()??, it.next()??, it.next()??);
    it.next().is_none().then_some(t)
}

/// This build's version.
pub fn app_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

fn str_field<'a>(
    o: &'a serde_json::Map<String, Value>,
    k: &str,
) -> Result<Option<&'a str>, String> {
    match o.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s)),
        Some(_) => Err(format!("pack.json: \"{k}\" must be text.")),
    }
}

/// This build's version as three plain numbers (a pre-release's too): what an exported pack needs.
pub fn app_numbers() -> String {
    let (a, b, c) = semver(app_version()).unwrap_or((0, 0, 0));
    format!("{a}.{b}.{c}")
}

/// Parse and check `pack.json`.
pub fn parse(bytes: &[u8]) -> Result<Manifest, String> {
    parse_for(bytes, app_version())
}

/// [`parse`] for the app version `app`.
pub fn parse_for(bytes: &[u8], app: &str) -> Result<Manifest, String> {
    let text =
        std::str::from_utf8(bytes).map_err(|_| "pack.json is not UTF-8 text.".to_string())?;
    let v: Value = serde_json::from_str(text).map_err(|e| {
        format!(
            "pack.json line {}: {}",
            e.line(),
            super::read::json_reason(&e)
        )
    })?;
    let Value::Object(o) = v else {
        return Err("pack.json must hold one object.".into());
    };
    if !o.contains_key("format") {
        return legacy(&o);
    }
    let format = str_field(&o, "format")?.unwrap_or("");
    if format != FORMAT {
        return Err(format!(
            "Not a StarOrg Codex pack (pack.json says format \"{}\").",
            clean(format, 40)
        ));
    }
    let version = o.get("version").and_then(Value::as_u64);
    match version {
        Some(VERSION) => {}
        Some(n) if n > VERSION => {
            return Err(format!(
                "This pack is for a newer version of the app (pack format {n}; this version reads {VERSION})."
            ));
        }
        _ => return Err("pack.json: \"version\" must be 1.".into()),
    }
    let id = str_field(&o, "id")?.unwrap_or("");
    if !valid_id(id) {
        return Err(format!(
            "pack.json: the id \"{}\" is not allowed (3 to 64 of a-z, 0-9, dot and dash, starting and ending with a letter or digit, and not a name the app keeps for itself).",
            clean(id, 64)
        ));
    }
    let name = clean(str_field(&o, "name")?.unwrap_or(""), NAME_MAX);
    if name.is_empty() {
        return Err("pack.json: a \"name\" is needed.".into());
    }
    let pack_version = str_field(&o, "pack_version")?.unwrap_or("");
    if !valid_version(pack_version) {
        return Err(format!(
            "pack.json: the pack_version \"{}\" is not allowed (like 1.0.0).",
            clean(pack_version, 32)
        ));
    }
    let kinds = match o.get("kinds") {
        Some(Value::Array(a)) if !a.is_empty() && a.len() <= KINDS_MAX => {
            let mut out = Vec::new();
            for k in a {
                let Some(k) = k.as_str() else {
                    return Err("pack.json: \"kinds\" must be a list of words.".into());
                };
                let k = clean(k, 32);
                if !k.is_empty() && !out.contains(&k) {
                    out.push(k);
                }
            }
            out
        }
        _ => {
            return Err(format!(
                "pack.json: \"kinds\" must list 1 to {KINDS_MAX} kinds."
            ));
        }
    };
    let sounds_kind = match o.get("sounds") {
        None | Some(Value::Null) => "tones".to_string(),
        Some(Value::Object(s)) => match s.get("kind").and_then(Value::as_str) {
            None => "tones".into(),
            Some(k @ ("tones" | "voice")) => k.into(),
            Some(_) => return Err("pack.json: \"sounds.kind\" must be tones or voice.".into()),
        },
        Some(_) => return Err("pack.json: \"sounds\" must be an object.".into()),
    };
    let needs_app = str_field(&o, "needs_app")?.map(str::to_owned);
    if let Some(n) = &needs_app {
        let Some(want) = semver(n) else {
            return Err("pack.json: \"needs_app\" must be a version like 2.0.0.".into());
        };
        let have = semver(app).unwrap_or((0, 0, 0));
        if want > have {
            return Err(format!(
                "This pack needs StarOrg Codex {} or newer; this is {}.",
                clean(n, 32),
                clean(app, 32)
            ));
        }
    }
    Ok(Manifest::Pack(PackManifest {
        id: id.into(),
        name,
        pack_version: pack_version.into(),
        author: clean_opt(str_field(&o, "author")?, AUTHOR_MAX),
        license: clean_opt(str_field(&o, "license")?, LICENSE_MAX),
        about: clean_opt(str_field(&o, "about")?, ABOUT_MAX),
        kinds,
        sounds_kind,
        needs_app,
    }))
}

fn legacy(o: &serde_json::Map<String, Value>) -> Result<Manifest, String> {
    let kind = str_field(o, "kind")?.unwrap_or("voice");
    if kind != "voice" && kind != "tones" {
        return Err("pack.json: an older sound pack's \"kind\" must be voice or tones.".into());
    }
    let explicit = match o.get("explicit") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(_) => return Err("pack.json: \"explicit\" must be true or false.".into()),
    };
    Ok(Manifest::Legacy(LegacyManifest {
        name: clean_opt(str_field(o, "name")?, NAME_MAX),
        author: clean(str_field(o, "author")?.unwrap_or(""), LEGACY_AUTHOR_MAX),
        kind: kind.into(),
        category: str_field(o, "category")?.map(|c| clean(c, 32)),
        explicit,
        voice: str_field(o, "voice")?.map(|v| clean(v, 120)),
    }))
}
