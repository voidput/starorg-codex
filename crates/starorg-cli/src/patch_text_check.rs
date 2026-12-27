//! `patches check <dir> --strings <file>`: every patch of a repository folder against the
//! game's text (issue #67).
//!
//! - **The app's own engine.** The patches go through [`merge::merge`], the same call that
//!   gives `patches` and the app their outcomes, with no generators and no game data, so
//!   each entry gets the state the app would show for it on that text: `applies`,
//!   `not-needed`, `missing`, `target-changed`, `conflict`, `nothing-to-add`, `disabled`, ...
//!   An entry fails when the app would warn about it ([`EntryState::warns`]: `missing`,
//!   `target-changed`, `conflict`).
//! - **Two inputs.** The game's `global.ini`, or the app's `game-strings-english.json`
//!   dataset (its `strings` object). A redacted dataset (a published dump) leaves out most
//!   text, so it is refused rather than read as "missing".
//! - **CIG's text stays out.** Only the engine's own details are printed (a key name, "no
//!   longer matches expect_sha256"); they never quote the game's text.

use crate::patch_repo_cmds::plain;
use serde::Serialize;
use starorg_core::fsutil;
use starorg_core::ini::StockIni;
use starorg_core::merge;
use starorg_core::model::GameData;
use starorg_core::patch::{EntryState, LoadedPatch, PatchFile, PatchOrigin, PatchSet};
use std::path::Path;

/// Larger than any `global.ini` or strings dataset the game has had (about 20 MB in 4.x).
const STRINGS_LIMIT: u64 = 256 * 1024 * 1024;

/// The game's text, read from either format.
pub(crate) struct GameText {
    /// `global.ini` or `game-strings-json`.
    pub format: &'static str,
    pub stock: StockIni,
}

/// Read `path` as a `global.ini` or a `game-strings-english.json`.
pub(crate) fn read_game_text(path: &Path) -> Result<GameText, String> {
    let bytes = fsutil::read_limited(path, STRINGS_LIMIT)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("{}: no such file", path.display()))?;
    parse_game_text(bytes)
}

const NEITHER: &str = "is neither a global.ini (key=value lines) nor a game-strings-english.json (a \"strings\" object)";

fn parse_game_text(bytes: Vec<u8>) -> Result<GameText, String> {
    let body = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
    let first = body.iter().find(|b| !b.is_ascii_whitespace());
    if first == Some(&b'{') {
        return from_json(body).map(|stock| GameText {
            format: "game-strings-json",
            stock,
        });
    }
    if std::str::from_utf8(body).is_err() || body.contains(&0) {
        return Err(format!("the file {NEITHER}: it is not UTF-8 text"));
    }
    let stock = StockIni::parse(bytes);
    if stock.key_count() == 0 {
        return Err(format!("the file {NEITHER}: it has no key=value line"));
    }
    Ok(GameText {
        format: "global.ini",
        stock,
    })
}

/// The dataset's `strings` object as `global.ini` lines, so the engine reads it like stock.
fn from_json(body: &[u8]) -> Result<StockIni, String> {
    let v: serde_json::Value =
        serde_json::from_slice(body).map_err(|e| format!("the file {NEITHER}: {e}"))?;
    if v.get("_redacted").is_some() {
        return Err(
            "the file is a redacted strings dataset (a published dump): it leaves out \
                    most of the game's text, so patches on that text would show as missing. Use \
                    the game's global.ini or an unredacted game-strings-english.json"
                .into(),
        );
    }
    let Some(strings) = v.get("strings").and_then(|s| s.as_object()) else {
        return Err(format!(
            "the file {NEITHER}: it is JSON without a \"strings\" object"
        ));
    };
    let mut ini = String::new();
    for (k, val) in strings {
        let Some(val) = val.as_str() else {
            return Err(format!("strings.{}: not a string", plain(k)));
        };
        if k.is_empty() || k.contains(['=', '\n', '\r']) || val.contains(['\n', '\r']) {
            return Err(format!(
                "strings.{}: a key or value a global.ini line cannot hold",
                plain(k)
            ));
        }
        ini.push_str(k);
        ini.push('=');
        ini.push_str(val);
        ini.push('\n');
    }
    if strings.is_empty() {
        return Err(format!(
            "the file {NEITHER}: its \"strings\" object is empty"
        ));
    }
    Ok(StockIni::parse(ini.into_bytes()))
}

/// One entry of one patch against the text. Field names are stable (JSON schema 1).
#[derive(Debug, Clone, Serialize)]
pub(crate) struct EntryCheck {
    /// The patch id.
    pub patch: String,
    /// `loc:<id or index>`, as the app names entries.
    pub entry: String,
    /// The key the entry writes, as the patch spells it.
    pub key: String,
    /// The engine's state, kebab-case (`applies`, `not-needed`, `missing`, ...).
    pub state: EntryState,
    /// False when the app would warn about the entry (`missing`, `target-changed`,
    /// `conflict`).
    pub ok: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub detail: String,
}

/// Run the patches (file name, parsed patch, SHA-256) against the text. Every patch is
/// on, with its options at their defaults; no build is known, so build ranges are not
/// enforced.
pub(crate) fn check_patches(
    patches: &[(String, PatchFile, String)],
    text: &GameText,
) -> Vec<EntryCheck> {
    let set = PatchSet {
        patches: patches
            .iter()
            .map(|(name, file, sha)| {
                LoadedPatch::local(
                    file.clone(),
                    PatchOrigin::User { path: name.into() },
                    sha.clone(),
                    true,
                )
            })
            .collect(),
        errors: Vec::new(),
    };
    let m = merge::merge(&text.stock, &GameData::default(), None, &[], &set, &[]);
    m.patch_outcomes
        .into_iter()
        .map(|o| {
            let key = set
                .patches
                .iter()
                .find(|p| p.qid == o.patch)
                .and_then(|p| {
                    p.file.loc.iter().enumerate().find_map(|(i, l)| {
                        let name = format!("loc:{}", l.id.clone().unwrap_or_else(|| i.to_string()));
                        (name == o.entry).then(|| l.key.clone())
                    })
                })
                .unwrap_or_default();
            EntryCheck {
                ok: !o.state.warns(),
                patch: o.patch,
                entry: o.entry,
                key,
                state: o.state,
                detail: o.detail,
            }
        })
        .collect()
}

/// The state as the JSON and the table spell it.
pub(crate) fn state_name(s: EntryState) -> String {
    serde_json::to_value(s)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default()
}

/// The human table: one line per entry; ids, entry names, keys and details are the
/// repository's text (escaped).
pub(crate) fn print_table(rows: &[EntryCheck]) {
    let w = |f: &dyn Fn(&EntryCheck) -> usize, min: usize| {
        rows.iter().map(f).max().unwrap_or(0).max(min)
    };
    let (wp, we, wk) = (
        w(&|r| plain(&r.patch).chars().count(), 5),
        w(&|r| plain(&r.entry).chars().count(), 5),
        w(&|r| plain(&r.key).chars().count(), 3),
    );
    println!(
        "{:<wp$}  {:<we$}  {:<wk$}  {:<16}  DETAIL",
        "PATCH", "ENTRY", "KEY", "STATE"
    );
    for r in rows {
        let state = state_name(r.state);
        let mark = if r.ok { state } else { format!("{state} !") };
        let line = format!(
            "{:<wp$}  {:<we$}  {:<wk$}  {:<16}  {}",
            plain(&r.patch),
            plain(&r.entry),
            plain(&r.key),
            mark,
            plain(&r.detail)
        );
        println!("{}", line.trim_end());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use starorg_core::patch::parse_patch;

    const INI: &[u8] = b"\xEF\xBB\xBFitem_NameA=Alpha\r\nitem_NameB=Bravo\r\nitem_DescC=Line one\r\nitem_NameD=Delta\r\n";

    fn patch(id: &str, body: &str) -> (String, PatchFile, String) {
        let text = format!("schema = 1\nid = \"{id}\"\ntitle = \"T\"\n{body}");
        let name = format!("{id}.patch.toml");
        let p = parse_patch(&name, &text).unwrap();
        (name, p, fsutil::sha256_hex(text.as_bytes()))
    }

    fn sha(s: &str) -> String {
        fsutil::sha256_hex(s.as_bytes())
    }

    fn states(rows: &[EntryCheck]) -> Vec<(String, String, bool)> {
        rows.iter()
            .map(|r| (r.entry.clone(), state_name(r.state), r.ok))
            .collect()
    }

    #[test]
    fn reads_both_formats_the_same() {
        let ini = parse_game_text(INI.to_vec()).unwrap();
        assert_eq!(ini.format, "global.ini");
        let json = br#"{"_source":"x","language":"english","strings":{"item_NameA":"Alpha","item_NameB":"Bravo","item_DescC":"Line one"},"summary":{"strings":3}}"#;
        let js = parse_game_text(json.to_vec()).unwrap();
        assert_eq!(js.format, "game-strings-json");
        for k in ["item_NameA", "item_nameb", "@item_DescC"] {
            assert_eq!(ini.stock.value(k), js.stock.value(k), "{k}");
        }
        let p = [patch(
            "a",
            &format!(
                "[[loc]]\nkey = \"item_NameA\"\nop = \"set\"\nvalue = \"Alpha2\"\nexpect_sha256 = \"{}\"\n",
                sha("Alpha")
            ),
        )];
        assert_eq!(
            states(&check_patches(&p, &ini)),
            states(&check_patches(&p, &js))
        );
    }

    #[test]
    fn neither_format_is_a_clear_error() {
        for (bytes, want) in [
            (&b"\x00\x01\x02binary"[..], "not UTF-8"),
            (b"just some words\nno pairs\n", "no key=value line"),
            (b"{\"ships\": []}", "without a \"strings\" object"),
            (b"{not json", "neither a global.ini"),
            (b"{\"strings\": {}}", "is empty"),
            (b"{\"strings\": {\"a\": 1}}", "not a string"),
            (
                b"{\"_redacted\": \"n\", \"strings\": {\"a\": \"b\"}}",
                "redacted",
            ),
        ] {
            let e = parse_game_text(bytes.to_vec()).err().expect("an error");
            assert!(e.contains(want), "{e:?} lacks {want:?}");
        }
    }

    fn guard(k: &str, v: &str, s: &str) -> String {
        format!(
            "[[loc]]\nid = \"{k}\"\nkey = \"{k}\"\nop = \"set\"\nvalue = \"{v}\"\nexpect_sha256 = \"{}\"\n",
            sha(s)
        )
    }

    #[test]
    fn all_ok() {
        let text = parse_game_text(INI.to_vec()).unwrap();
        let p = [
            patch("a", &guard("item_NameA", "A2", "Alpha")),
            patch("d", &guard("item_NameD", "Delta", "Delta")),
        ];
        let rows = check_patches(&p, &text);
        assert_eq!(
            states(&rows),
            vec![
                ("loc:item_NameA".into(), "applies".into(), true),
                ("loc:item_NameD".into(), "not-needed".into(), true),
            ]
        );
    }

    #[test]
    fn missing_changed_and_one_of_several_failing() {
        let text = parse_game_text(INI.to_vec()).unwrap();
        let replace = format!(
            "[[loc]]\nid = \"r\"\nkey = \"item_DescC\"\nop = \"replace\"\nfind = \"two\"\nvalue = \"2\"\nexpect_sha256 = \"{}\"\n",
            sha("Line one")
        );
        let p = [
            patch("good", &guard("item_NameA", "A2", "Alpha")),
            patch("gone", &guard("item_NameZ", "Z2", "Zulu")),
            patch("changed", &guard("item_NameB", "B2", "Old bravo")),
            patch(
                "mixed",
                &format!("{}{replace}", guard("item_NameD", "D2", "Delta")),
            ),
        ];
        let rows = check_patches(&p, &text);
        let got: Vec<(String, String, String, bool)> = rows
            .iter()
            .map(|r| (r.patch.clone(), r.entry.clone(), state_name(r.state), r.ok))
            .collect();
        let want = |p: &str, e: &str, s: &str, ok: bool| (p.into(), e.into(), s.into(), ok);
        assert_eq!(
            got,
            vec![
                want("good", "loc:item_NameA", "applies", true),
                want("gone", "loc:item_NameZ", "missing", false),
                want("changed", "loc:item_NameB", "target-changed", false),
                want("mixed", "loc:item_NameD", "applies", true),
                want("mixed", "loc:r", "target-changed", false),
            ]
        );
        assert_eq!(rows[1].key, "item_NameZ");
        // Details name the key at most, never the game's text.
        for r in &rows {
            for t in ["Alpha", "Bravo", "Line one", "Delta"] {
                assert!(!r.detail.contains(t), "{:?}", r.detail);
            }
        }
    }

    #[test]
    fn two_patches_on_one_key_conflict() {
        let text = parse_game_text(INI.to_vec()).unwrap();
        let p = [
            patch("a", &guard("item_NameA", "A2", "Alpha")),
            patch("b", &guard("item_NameA", "A3", "Alpha")),
        ];
        let rows = check_patches(&p, &text);
        assert!(
            rows.iter()
                .all(|r| state_name(r.state) == "conflict" && !r.ok)
        );
    }
}
