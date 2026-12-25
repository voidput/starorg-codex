//! Owned blueprints from the app's store (addendum §3): which blueprints a character owns.
//!
//! Read only, from the channel's data folder (`blueprints/<geid>.json`). Character names are
//! personal data: they are shown to the local client that asked, never sent anywhere; geids
//! are not shown at all.

use crate::store::{ChannelSource, ToolError, ToolResult};
use starorg_core::blueprints::{self, normalize};
use starorg_gamedata::query::obtain::BlueprintLike;
use std::collections::BTreeSet;

/// The owned set of one character, `any` character, or the channel's active one.
#[derive(Debug, Clone, Default)]
pub struct OwnedView {
    /// Display names of the characters whose sets were used.
    pub characters: Vec<String>,
    names: BTreeSet<String>,
    ids: BTreeSet<String>,
    pub count: usize,
    /// The stored setting named a character no longer known: `auto` was used instead.
    pub warnings: Vec<String>,
}

impl OwnedView {
    /// Owned when the blueprint's produced item name, or its record id, is in the set.
    pub fn owns(&self, b: &BlueprintLike) -> bool {
        let name = b.display_name.as_deref().unwrap_or(&b.name);
        self.names.contains(&normalize(name))
            || b.id
                .as_deref()
                .is_some_and(|i| self.ids.contains(&i.to_ascii_lowercase()))
    }
}

/// `who`: a character name (or geid), `active` (the channel's setting, default the newest
/// session's character, or the most recent one that owns something when that one owns
/// nothing) or `any`.
pub fn select(ch: &ChannelSource, who: &str) -> ToolResult<OwnedView> {
    let Some(dir) = &ch.data_dir else {
        return Err(ToolError(format!(
            "no owned blueprints for {}: the channel is not set up in StarOrg Codex",
            ch.name
        )));
    };
    // Read only: never merges an old HOTFIX store (the app or a launch hook does); says so.
    let (sel, chars) = blueprints::shared::read_only(|| {
        let sel = match who.trim() {
            "" | "active" => {
                let setting = blueprints::active_setting(dir).ok().flatten();
                blueprints::select_setting(dir, setting.as_deref())
            }
            other => blueprints::select(dir, Some(other)),
        }?;
        Ok::<_, String>((sel, blueprints::load_characters(dir)?))
    })
    .map_err(ToolError)?;
    let pending = blueprints::shared::is_pending(dir);
    let characters = sel
        .characters
        .iter()
        .map(|g| {
            chars
                .characters
                .get(g)
                .map_or_else(|| "unknown character".to_string(), |c| c.name.clone())
        })
        .collect();
    Ok(OwnedView {
        characters,
        count: sel.count,
        warnings: sel
            .warnings
            .into_iter()
            .filter(|w| w.starts_with(blueprints::SETTING_GONE))
            .chain(pending.then(|| blueprints::shared::NOT_MERGED_YET.to_string()))
            .collect(),
        names: sel.names,
        ids: sel.ids,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use starorg_core::blueprints::{Characters, OwnedSet, Source};
    use starorg_core::state::ChannelState;

    #[test]
    fn marks_blueprints_a_character_owns() {
        let dir = tempfile::tempdir().unwrap();
        let mut chars = Characters::default();
        chars.seen("111", None, "Pilot_A", Some("2026-11-01T00:00:00Z"));
        chars.seen("222", None, "Pilot_B", Some("2026-11-10T00:00:00Z"));
        blueprints::save_characters(dir.path(), &chars).unwrap();
        let mut set = OwnedSet::new(Some("111"));
        set.add(
            "FS-9 LMG",
            Source {
                kind: "log".into(),
                time: None,
                marked: None,
                file: None,
            },
        );
        assert!(set.mark("AB-1", "Twin Name", "2026-11-12T00:00:00Z"));
        blueprints::save_set(dir.path(), &set).unwrap();
        let ch = ChannelSource {
            name: "LIVE".into(),
            p4k: dir.path().join("Data.p4k"),
            build: None,
            dir: dir.path().into(),
            data_dir: Some(dir.path().into()),
            dump_only: false,
        };
        let bp = |name: &str| BlueprintLike {
            name: format!("BP_{name}"),
            display_name: Some(name.into()),
            ..Default::default()
        };
        let a = select(&ch, "Pilot_A").unwrap();
        assert_eq!(a.characters, ["Pilot_A"]);
        assert!(a.owns(&bp("FS-9 LMG")));
        assert!(!a.owns(&bp("Arrowhead Sniper Rifle")));
        // Marked by hand: that blueprint, not another of the same name.
        let twin = |id: &str| BlueprintLike {
            id: Some(id.into()),
            ..bp("Twin Name")
        };
        assert!(a.owns(&twin("ab-1")));
        assert!(!a.owns(&twin("ab-2")));
        // `active` with no setting = the newest session's character (Pilot_B), but it owns
        // nothing while Pilot_A does: auto falls back to Pilot_A.
        let active = select(&ch, "active").unwrap();
        assert_eq!(active.characters, ["Pilot_A"]);
        assert!(active.owns(&bp("FS-9 LMG")));
        let b = select(&ch, "Pilot_B").unwrap();
        assert!(!b.owns(&bp("FS-9 LMG")), "a named pick never falls back");
        assert!(select(&ch, "any").unwrap().owns(&bp("FS-9 LMG")));
        assert!(select(&ch, "Nobody").is_err());
        assert!(active.warnings.is_empty());
        // A setting naming a forgotten character (say, on the channel sharing the store):
        // `active` falls back to auto and says so.
        let mut st = ChannelState::load(dir.path()).unwrap();
        st.active_character = Some("999".into());
        st.save(dir.path()).unwrap();
        let gone = select(&ch, "active").unwrap();
        assert_eq!(gone.characters, ["Pilot_A"]);
        assert!(
            gone.warnings[0].starts_with(blueprints::SETTING_GONE),
            "{gone:?}"
        );
        let unset = ChannelSource {
            data_dir: None,
            ..ch
        };
        assert!(select(&unset, "any").is_err());
    }

    /// MCP never merges an old HOTFIX store (nothing written); it says what is left out.
    #[test]
    fn an_old_hotfix_store_is_not_merged_but_said() {
        let t = tempfile::tempdir().unwrap();
        let live = t.path().join("channels/i/LIVE");
        let hot = t.path().join("channels/i/HOTFIX");
        let mut chars = Characters::default();
        chars.seen("111", None, "Pilot_A", Some("2026-11-01T00:00:00Z"));
        std::fs::create_dir_all(&live).unwrap();
        blueprints::save_characters(&live, &chars).unwrap();
        let old = blueprints::own_dir(&hot);
        std::fs::create_dir_all(&old).unwrap();
        starorg_core::fsutil::write_json(&old.join("characters.json"), &chars).unwrap();
        let before: Vec<_> = std::fs::read_dir(&old)
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .collect();
        let ch = ChannelSource {
            name: "HOTFIX".into(),
            p4k: hot.join("Data.p4k"),
            build: None,
            dir: hot.clone(),
            data_dir: Some(hot.clone()),
            dump_only: false,
        };
        let v = select(&ch, "active").unwrap();
        assert!(
            v.warnings
                .iter()
                .any(|w| w == blueprints::shared::NOT_MERGED_YET),
            "{v:?}"
        );
        let after: Vec<_> = std::fs::read_dir(&old)
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .collect();
        assert_eq!(before, after, "no marker written");
        assert!(blueprints::shared::is_pending(&live));
    }
}
