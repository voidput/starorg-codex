//! Voice packs (live telemetry, experimental; docs/plans/specs/alert-sounds.md "Voice packs"):
//! recorded callouts that play instead of this computer's own speech voice.
//!
//! A pack is a folder of `app/src/assets/voice/<id>/` with `pack.json`, `LINES.md` and one
//! `<rule id>.ogg` per Codex alert rule it covers; `scripts/voice_packs.py index` writes
//! `index.json` from the folders, and this module reads that same file (embedded), so the PC
//! decides which line an alert plays ([`super::sounds::SoundSettings::plan_rule`]). The files are
//! bundled with the app; nothing is fetched. A pack may cover only some rules: an alert without a
//! line in the chosen pack is spoken by this computer's voice, as before voice packs.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// This computer's own speech voice (the Web Speech API, local voices only): no pack.
pub const SYSTEM_VOICE: &str = "system";

/// The callout voice of a new install and of everyone who never picked one (a saved choice
/// always wins): this computer's voice, so nobody's callouts change on update and every pack is
/// opt-in. One constant so the owner can flip it; never an explicit pack (a test checks).
pub const DEFAULT_VOICE: &str = "system";

/// Pack categories, in the picker's order.
pub const CATEGORIES: [&str; 4] = ["male", "female", "funny", "rude"];

/// The index of the bundled packs (`scripts/voice_packs.py index`).
pub const INDEX_JSON: &str = include_str!("../../../../app/src/assets/voice/index.json");

/// One bundled voice pack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoicePack {
    pub id: String,
    pub name: String,
    pub author: String,
    /// The voice's own name (credits), if the pack says it.
    #[serde(default)]
    pub voice: Option<String>,
    /// One of [`CATEGORIES`].
    pub category: String,
    /// Strong language: never the default, never picked for the user.
    #[serde(default)]
    pub explicit: bool,
    /// Rule id -> the words of its recorded line.
    pub lines: BTreeMap<String, String>,
}

#[derive(Deserialize)]
struct Index {
    packs: Vec<VoicePack>,
}

/// Every bundled pack, by id.
pub fn packs() -> &'static [VoicePack] {
    static PACKS: OnceLock<Vec<VoicePack>> = OnceLock::new();
    PACKS.get_or_init(|| {
        serde_json::from_str::<Index>(INDEX_JSON)
            .expect("app/src/assets/voice/index.json parses (tested)")
            .packs
    })
}

pub fn pack(id: &str) -> Option<&'static VoicePack> {
    packs().iter().find(|p| p.id == id)
}

/// A voice the user may pick: this computer's, or a bundled pack.
pub fn valid_voice(id: &str) -> bool {
    id == SYSTEM_VOICE || pack(id).is_some()
}

/// Whether pack `voice` has a recorded line for rule `rule`.
pub fn has_line(voice: &str, rule: &str) -> bool {
    pack(voice).is_some_and(|p| p.lines.contains_key(rule))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn the_default_is_valid_and_never_explicit() {
        assert!(valid_voice(DEFAULT_VOICE));
        assert!(pack(DEFAULT_VOICE).is_none_or(|d| !d.explicit));
        assert!(valid_voice(SYSTEM_VOICE) && !valid_voice("nope") && !valid_voice(""));
    }

    /// index.json matches the folders (the script's `--check`, in Rust): every pack folder is
    /// listed with exactly its `.ogg` lines, and nothing else is.
    #[test]
    fn the_index_matches_the_pack_folders() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app/src/assets/voice");
        let mut folders: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| e.path().is_dir())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        folders.sort();
        let ids: Vec<&str> = packs().iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, folders, "run python3 scripts/voice_packs.py index");
        for p in packs() {
            assert!(CATEGORIES.contains(&p.category.as_str()), "{}", p.id);
            assert!(p.id != SYSTEM_VOICE && super::super::valid_rule_id(&p.id));
            let mut files: Vec<String> = std::fs::read_dir(dir.join(&p.id))
                .unwrap()
                .filter_map(Result::ok)
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter_map(|n| n.strip_suffix(".ogg").map(str::to_owned))
                .collect();
            files.sort();
            let lines: Vec<&String> = p.lines.keys().collect();
            assert_eq!(lines, files.iter().collect::<Vec<_>>(), "{}", p.id);
            for rule in p.lines.keys() {
                assert!(super::super::valid_rule_id(rule), "{}/{rule}", p.id);
            }
            assert!(dir.join(&p.id).join("pack.json").is_file());
            assert!(dir.join(&p.id).join("LINES.md").is_file());
        }
    }
}
