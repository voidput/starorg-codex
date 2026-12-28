//! From unpacked files to what a pack holds ([`PackContents`]): the manifest, the sounds (each
//! through the sound library's own check, the code path that already checks user sounds), the
//! looks, panels and screens as JSON text (never run; their content is checked by the designer's
//! parsers when one is opened), and what is skipped and why.

use super::archive::{Slot, Unpacked};
use super::manifest::{self, Manifest};
use super::text::clean;
use super::{PackContents, PackDoc, PackInfo, PackKind, PackSkip, PackSound};
use serde_json::Value;
use starorg_core::telemetry::sound_library;
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// Longest look or panel name shown (the designer's cap).
pub const DOC_NAME_MAX: usize = 40;

/// An older voice pack's extras, so it reads exactly as the voice index does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegacyVoice {
    pub category: Option<String>,
    pub explicit: bool,
    pub voice: Option<String>,
    /// Alert id -> the words of its line (`LINES.md`; empty when it has none).
    pub lines: BTreeMap<String, String>,
}

/// Alert ids a pack sound may be for: every alert rule, every Game.log event kind that can have a
/// sound and every timer alert.
pub fn known_alerts() -> &'static [String] {
    static IDS: OnceLock<Vec<String>> = OnceLock::new();
    IDS.get_or_init(|| {
        let mut ids: Vec<String> = starorg_telemetry::alerts::defaults()
            .into_iter()
            .map(|r| r.id)
            .collect();
        ids.extend(
            starorg_telemetry::alerts::EVENT_SOUND_KINDS
                .iter()
                .map(|k| k.to_string()),
        );
        ids.extend(
            starorg_core::timers::alert_defs()
                .iter()
                .map(|d| d.id.clone()),
        );
        ids.sort();
        ids.dedup();
        ids
    })
}

/// A serde_json error without its " at line N column M" tail, with the column.
pub fn json_reason(e: &serde_json::Error) -> String {
    let s = e.to_string();
    let s = s.split(" at line ").next().unwrap_or(&s).to_string();
    format!("{s} (column {})", e.column())
}

/// The rows of a `LINES.md` table: `` | `rule` | "line" | `` (as `scripts/voice_packs.py`).
pub fn read_lines(md: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for row in md.lines() {
        let row = row.trim();
        let Some(rest) = row.strip_prefix('|') else {
            continue;
        };
        let Some(rest) = rest.strip_suffix('|') else {
            continue;
        };
        let rest = rest.trim_start();
        let Some(rest) = rest.strip_prefix('`') else {
            continue;
        };
        let Some((id, after)) = rest.split_once('`') else {
            continue;
        };
        if id.is_empty()
            || !id
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        {
            continue;
        }
        let Some(cell) = after.trim_start().strip_prefix('|') else {
            continue;
        };
        let cell = cell.trim();
        let cell = cell.strip_prefix('"').unwrap_or(cell);
        let cell = cell.strip_suffix('"').unwrap_or(cell);
        out.insert(id.to_string(), cell.trim().to_string());
    }
    out
}

fn skip(out: &mut Vec<PackSkip>, file: &str, reason: impl Into<String>) {
    out.push(PackSkip {
        file: super::archive::shown(file),
        reason: reason.into(),
    });
}

/// PNG of at most 256 by 256, by its header.
fn icon_ok(b: &[u8]) -> Result<(), &'static str> {
    if !b.starts_with(b"\x89PNG\r\n\x1a\n") || b.len() < 24 || &b[12..16] != b"IHDR" {
        return Err("not a PNG image");
    }
    let w = u32::from_be_bytes([b[16], b[17], b[18], b[19]]);
    let h = u32::from_be_bytes([b[20], b[21], b[22], b[23]]);
    if w == 0 || h == 0 || w > 256 || h > 256 {
        return Err("larger than 256 by 256");
    }
    Ok(())
}

/// What `files` (from [`super::archive::unpack`]) hold. `folder` is the folder's or file's
/// name, the id of an older sound pack. `sha256` and `bytes` describe the source.
pub fn read(
    files: Vec<Unpacked>,
    folder: Option<&str>,
    sha256: String,
) -> Result<PackContents, String> {
    read_for(files, folder, sha256, manifest::app_version())
}

/// [`read`] for the app version `app` (what a pack's `needs_app` is held against).
pub fn read_for(
    files: Vec<Unpacked>,
    folder: Option<&str>,
    sha256: String,
    app: &str,
) -> Result<PackContents, String> {
    let bytes: u64 = files.iter().map(|f| f.bytes.len() as u64).sum();
    let Some(m) = files.iter().find(|f| f.slot == Slot::Manifest) else {
        return Err("Not a pack: there is no pack.json.".into());
    };
    let manifest_bytes = m.bytes.clone();
    let parsed = manifest::parse_for(&m.bytes, app)?;
    let legacy = matches!(parsed, Manifest::Legacy(_));
    for f in &files {
        let wrong = match f.slot {
            Slot::Lines | Slot::RootSound { .. } => !legacy,
            Slot::Sound { .. } | Slot::Doc { .. } | Slot::Icon => legacy,
            _ => false,
        };
        if wrong {
            return Err(format!(
                "\"{}\" is not a file a {} may hold.",
                super::archive::shown(&f.name),
                if legacy {
                    "sound pack folder of the older kind"
                } else {
                    "pack (sounds go in sounds/)"
                }
            ));
        }
    }
    let mut skipped = Vec::new();
    let mut unknown_kinds = Vec::new();
    let (info, listed, legacy_extra) = match parsed {
        Manifest::Pack(p) => {
            let mut listed = Vec::new();
            for k in &p.kinds {
                match k.as_str() {
                    "sounds" => listed.push(PackKind::Sounds),
                    "look" => listed.push(PackKind::Look),
                    "panel" => listed.push(PackKind::Panel),
                    "mfd" => listed.push(PackKind::Mfd),
                    "overlay" => listed.push(PackKind::Overlay),
                    "bars" => skip(
                        &mut skipped,
                        k,
                        "This kind arrives in a later version of the app.",
                    ),
                    other => unknown_kinds.push(other.to_string()),
                }
            }
            (
                PackInfo {
                    id: p.id,
                    name: p.name,
                    pack_version: p.pack_version,
                    author: p.author,
                    license: p.license,
                    about: p.about,
                    sounds_kind: p.sounds_kind,
                    legacy: false,
                },
                listed,
                None,
            )
        }
        Manifest::Legacy(l) => {
            let id = folder.unwrap_or("");
            if !manifest::valid_legacy_id(id) {
                return Err(format!(
                    "An older sound pack is named by its folder; \"{}\" is not a pack id (1 to 32 of a-z, 0-9 and _).",
                    clean(id, 40)
                ));
            }
            let lines = files
                .iter()
                .find(|f| f.slot == Slot::Lines)
                .map(|f| read_lines(&String::from_utf8_lossy(&f.bytes)))
                .unwrap_or_default();
            (
                PackInfo {
                    id: id.into(),
                    name: l.name.unwrap_or_else(|| id.into()),
                    pack_version: "1.0.0".into(),
                    author: Some(l.author.clone()).filter(|a| !a.is_empty()),
                    license: None,
                    about: None,
                    sounds_kind: l.kind,
                    legacy: true,
                },
                vec![PackKind::Sounds],
                Some(LegacyVoice {
                    category: l.category,
                    explicit: l.explicit,
                    voice: l.voice,
                    lines,
                }),
            )
        }
    };

    let mut sounds: Vec<(PackSound, Vec<u8>)> = Vec::new();
    let mut docs: Vec<(PackDoc, String)> = Vec::new();
    let mut icon = None;
    let mut license_text = None;
    for f in files {
        match f.slot {
            Slot::Manifest | Slot::Lines => {}
            Slot::Icon => match icon_ok(&f.bytes) {
                Ok(()) => icon = Some(f.bytes),
                Err(why) => skip(&mut skipped, &f.name, format!("The icon is {why}.")),
            },
            Slot::License => match String::from_utf8(f.bytes) {
                Ok(t) => license_text = Some(t),
                Err(_) => skip(&mut skipped, &f.name, "Not UTF-8 text."),
            },
            Slot::Sound { alert, .. } | Slot::RootSound { alert, .. } => {
                if !listed.contains(&PackKind::Sounds) {
                    skip(
                        &mut skipped,
                        &f.name,
                        "pack.json does not list the kind sounds.",
                    );
                    continue;
                }
                if !known_alerts().contains(&alert) {
                    skip(
                        &mut skipped,
                        &f.name,
                        format!("This version has no alert \"{alert}\"."),
                    );
                    continue;
                }
                if sounds.iter().any(|(s, _)| s.alert == alert) {
                    return Err(format!(
                        "The pack has two sounds for the alert \"{alert}\"."
                    ));
                }
                match sound_library::check(&f.bytes, &alert) {
                    Ok(s) => sounds.push((
                        PackSound {
                            alert,
                            format: s.format.ext().into(),
                            bytes: s.bytes,
                            duration_ms: s.duration_ms,
                            sha256: s.sha256,
                        },
                        f.bytes,
                    )),
                    Err(e) => skip(&mut skipped, &f.name, e.to_string()),
                }
            }
            Slot::Doc { folder, name } => {
                let kind = match folder {
                    "looks" => PackKind::Look,
                    "panels" => PackKind::Panel,
                    "overlays" => PackKind::Overlay,
                    // `archive::FOLDERS`: the one left.
                    _ => PackKind::Mfd,
                };
                if !listed.contains(&kind) {
                    skip(
                        &mut skipped,
                        &f.name,
                        format!("pack.json does not list the kind {}.", kind.label()),
                    );
                    continue;
                }
                match doc(&name, kind, f.bytes) {
                    Ok(d) => docs.push(d),
                    Err(why) => skip(&mut skipped, &f.name, why),
                }
            }
        }
    }
    let mut kinds: Vec<PackKind> = listed
        .into_iter()
        .filter(|k| match k {
            PackKind::Sounds => !sounds.is_empty(),
            _ => docs.iter().any(|(d, _)| d.kind == *k),
        })
        .collect();
    kinds.sort();
    kinds.dedup();
    if kinds.is_empty() {
        return Err(if skipped.is_empty() {
            "The pack holds nothing this version can add.".into()
        } else {
            format!(
                "The pack holds nothing this version can add ({} skipped).",
                skipped.len()
            )
        });
    }
    let legacy = legacy_extra.map(|mut l| {
        // As the voice index: only the lines that have a sound.
        let have: Vec<&str> = sounds.iter().map(|(s, _)| s.alert.as_str()).collect();
        l.lines = have
            .iter()
            .map(|a| (a.to_string(), l.lines.get(*a).cloned().unwrap_or_default()))
            .collect();
        l
    });
    sounds.sort_by(|a, b| a.0.alert.cmp(&b.0.alert));
    Ok(PackContents {
        info,
        kinds,
        sounds,
        docs,
        icon,
        license_text,
        manifest: manifest_bytes,
        skipped,
        unknown_kinds,
        legacy,
        sha256,
        bytes,
    })
}

/// A look, panel or screen file: UTF-8 JSON holding one object, kept as its text.
fn doc(stem: &str, kind: PackKind, bytes: Vec<u8>) -> Result<(PackDoc, String), String> {
    let text = String::from_utf8(bytes).map_err(|_| "Not UTF-8 text.".to_string())?;
    let v: Value = serde_json::from_str(&text)
        .map_err(|e| format!("line {}: {}", e.line(), json_reason(&e)))?;
    let Value::Object(o) = v else {
        return Err("It must hold one JSON object.".into());
    };
    let name = o
        .get("name")
        .and_then(Value::as_str)
        .map(|n| clean(n, DOC_NAME_MAX))
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| clean(stem, DOC_NAME_MAX));
    Ok((
        PackDoc {
            kind,
            file: stem.to_string(),
            name,
            bytes: text.len() as u64,
            sha256: starorg_core::fsutil::sha256_hex(text.as_bytes()),
            id: None,
        },
        text,
    ))
}
