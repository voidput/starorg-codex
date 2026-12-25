//! Regressions of the security review (v2-content-packs.md "Built so far", step 3): names the
//! store owns, installs that fail or stop half way, links, and text from a tampered index.

use super::super::store::fault::{self, Mode};
use super::*;

fn versioned(id: &str, version: &str, look_name: &str) -> PackContents {
    let mut files = good_files();
    let mut m: serde_json::Value = serde_json::from_slice(&files[0].1).unwrap();
    m["id"] = id.into();
    m["pack_version"] = version.into();
    files[0].1 = serde_json::to_vec(&m).unwrap();
    files[2].1 = format!(r#"{{"name":"{look_name}"}}"#).into_bytes();
    read_bytes(zip_of(&files), None).unwrap()
}

const ID: &str = "example.night-flight";

fn store() -> (tempfile::TempDir, Store) {
    let tmp = tempfile::tempdir().unwrap();
    let s = Store::new(tmp.path().join("packs"));
    (tmp, s)
}

/// The names in `dir`, sorted.
fn names(dir: &std::path::Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

/// The look of installed pack [`ID`], read back through its checksum.
fn look_text(s: &Store) -> String {
    let p = s.get(ID).unwrap();
    let d = p.docs.iter().find(|d| d.kind == PackKind::Look).unwrap();
    s.doc_text(&p, d).unwrap()
}

/// Stops an install dead at `at`, as a crash would: nothing after it runs.
fn crash(s: &Store, c: &PackContents, at: &'static str) {
    fault::arm(at, Mode::Crash);
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        s.install(c, PackOrigin::File, true)
    }));
    fault::disarm();
    assert!(r.is_err(), "no crash at {at}");
}

#[test]
fn a_name_the_store_owns_is_never_a_pack_id() {
    for name in ["installed.json", "dev"] {
        assert!(!manifest::valid_id(name), "{name}");
        assert!(!manifest::valid_legacy_id(name), "{name}");
        let mut files = good_files();
        let mut m: serde_json::Value = serde_json::from_slice(&files[0].1).unwrap();
        m["id"] = name.into();
        files[0].1 = serde_json::to_vec(&m).unwrap();
        assert!(refused(&files).contains("is not allowed"), "{name}");
    }
    for prefix in [".staging-", ".trash-"] {
        let name = format!("{prefix}0123456789ab");
        assert!(!manifest::valid_id(&name) && !manifest::valid_legacy_id(&name));
    }
    // An older sound pack is named by its folder.
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("dev");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("pack.json"), br#"{"name":"x","kind":"tones"}"#).unwrap();
    std::fs::write(root.join("missile_locked.wav"), tone()).unwrap();
    assert!(read_path(&root).unwrap_err().contains("not a pack id"));
}

#[test]
fn an_index_that_names_dev_never_removes_the_users_dev_packs() {
    let (_t, s) = store();
    s.install(&contents(), PackOrigin::File, false).unwrap();
    let mine = s.root().join("dev/1.0.0/pack.json");
    std::fs::create_dir_all(mine.parent().unwrap()).unwrap();
    std::fs::write(&mine, "mine").unwrap();
    let path = s.root().join(store::INSTALLED);
    let text = std::fs::read_to_string(&path).unwrap().replace(ID, "dev");
    std::fs::write(&path, text).unwrap();
    assert!(!s.remove("dev").unwrap());
    assert!(mine.is_file());
}

#[test]
fn remove_deletes_the_version_the_store_wrote_and_nothing_beside_it() {
    let (_t, s) = store();
    s.install(&contents(), PackOrigin::File, false).unwrap();
    let mine = s.root().join(ID).join("notes.txt");
    std::fs::write(&mine, "mine").unwrap();
    assert!(s.remove(ID).unwrap());
    assert_eq!(names(&s.root().join(ID)), ["notes.txt"]);
    assert_eq!(std::fs::read_to_string(&mine).unwrap(), "mine");
}

#[test]
fn a_failed_index_save_rolls_the_new_folder_back() {
    // A first install.
    let (_t, s) = store();
    fault::arm("placed", Mode::Fail);
    assert!(s.install(&contents(), PackOrigin::File, false).is_err());
    fault::disarm();
    // Only the empty list that was started before it.
    assert_eq!(names(s.root()), [store::INSTALLED]);
    assert!(s.list().is_empty());
    std::fs::remove_file(s.root().join(store::INSTALLED)).unwrap();
    // And a real save failure: something else sits where the index belongs.
    std::fs::create_dir_all(s.root().join(store::INSTALLED).join("x")).unwrap();
    assert!(s.install(&contents(), PackOrigin::File, false).is_err());
    assert_eq!(names(s.root()), [store::INSTALLED]);
}

#[test]
fn a_same_version_replace_that_fails_keeps_the_old_copy() {
    for at in ["staged", "placed"] {
        let (_t, s) = store();
        s.install(&versioned(ID, "1.0.0", "Old"), PackOrigin::File, false)
            .unwrap();
        fault::arm(at, Mode::Fail);
        let r = s.install(&versioned(ID, "1.0.0", "New"), PackOrigin::File, true);
        fault::disarm();
        assert!(r.is_err());
        assert!(look_text(&s).contains("Old"), "{at}");
        assert_eq!(names(&s.root().join(ID)).len(), 1, "{at}");
        // And it works the next time.
        s.install(&versioned(ID, "1.0.0", "New"), PackOrigin::File, true)
            .unwrap();
        assert!(look_text(&s).contains("New"));
        assert_eq!(names(&s.root().join(ID)).len(), 1, "{at}");
    }
}

#[test]
fn a_crash_at_any_step_leaves_one_whole_copy_and_the_sweep_clears_the_rest() {
    for (new_version, at) in [
        ("1.0.0", "staged"),
        ("1.0.0", "placed"),
        ("1.0.0", "saved"),
        ("1.1.0", "staged"),
        ("1.1.0", "placed"),
        ("1.1.0", "saved"),
    ] {
        let (_t, s) = store();
        s.install(&versioned(ID, "1.0.0", "Old"), PackOrigin::File, false)
            .unwrap();
        crash(&s, &versioned(ID, new_version, "New"), at);
        // Whatever the index says is readable, before and after the sweep.
        let want = if at == "saved" { "New" } else { "Old" };
        assert!(look_text(&s).contains(want), "{new_version} {at}");
        s.sweep();
        assert!(look_text(&s).contains(want), "{new_version} {at}");
        assert_eq!(
            names(s.root()),
            [ID, store::INSTALLED],
            "{new_version} {at}"
        );
        assert_eq!(names(&s.root().join(ID)).len(), 1, "{new_version} {at}");
    }
    // A first install that stopped before the index named it: only the empty list is left.
    for at in ["staged", "placed"] {
        let (_t, s) = store();
        crash(&s, &contents(), at);
        s.sweep();
        assert_eq!(names(s.root()), [store::INSTALLED], "{at}");
        assert!(s.list().is_empty(), "{at}");
    }
}

#[test]
fn the_sweep_deletes_only_what_the_store_wrote() {
    let (_t, s) = store();
    let p = s.install(&contents(), PackOrigin::File, false).unwrap();
    let put = |rel: &str| {
        let f = s.root().join(rel);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, "mine").unwrap();
    };
    let mine = [
        // A pack dropped beside `dev/` by hand, a version folder of the user's, look-alikes.
        "my.pack/pack.json",
        "my.pack/1.0.0/pack.json",
        "example.night-flight/2.0.0/pack.json",
        "dev/night/pack.json",
        ".staging-mine/a.txt",
        ".staging-0123456789ab/a.txt",
        ".trash-0123456789ab/a.txt",
        "notes.txt",
    ];
    mine.iter().for_each(|m| put(m));
    // A copy of an installed folder is the user's: its marker names another place.
    let from = s.root().join(ID).join(&p.version);
    let copy = s.root().join("my.copy/1.0.0");
    std::fs::create_dir_all(&copy).unwrap();
    for n in names(&from) {
        if from.join(&n).is_file() {
            std::fs::copy(from.join(&n), copy.join(&n)).unwrap();
        }
    }
    s.sweep();
    for m in mine {
        assert!(s.root().join(m).is_file(), "{m}");
    }
    assert!(copy.join("pack.json").is_file());
    assert!(s.sound(ID, "missile_locked").is_ok());
}

#[test]
fn an_unreadable_index_sweeps_no_pack() {
    let (_t, s) = store();
    let p = s.install(&contents(), PackOrigin::File, false).unwrap();
    let kept = s.root().join(ID).join(&p.version).join("pack.json");
    let path = s.root().join(store::INSTALLED);
    let good = std::fs::read(&path).unwrap();
    for bad in ["{ not json", r#"{"packs":[{"id":"example.night-flight"}]}"#] {
        std::fs::write(&path, bad).unwrap();
        s.sweep();
        assert!(kept.is_file(), "{bad}");
    }
    std::fs::write(&path, good).unwrap();
    assert!(s.sound(ID, "missile_locked").is_ok());
}

/// On a disk that ignores case, `1.0.0-RC` and `1.0.0-rc` are one folder.
#[test]
fn versions_that_differ_only_by_case_never_share_a_folder() {
    let (_t, s) = store();
    s.install(&versioned(ID, "1.0.0-RC", "Old"), PackOrigin::File, false)
        .unwrap();
    // Stops before the old copy goes: both folders are there to compare.
    crash(&s, &versioned(ID, "1.0.0-rc", "New"), "saved");
    let mut folded: Vec<String> = names(&s.root().join(ID))
        .iter()
        .map(|n| n.to_ascii_lowercase())
        .collect();
    assert_eq!(folded.len(), 2);
    folded.dedup();
    assert_eq!(folded.len(), 2, "{folded:?}");
    s.sweep();
    assert!(look_text(&s).contains("New"));
}

#[test]
fn device_names_are_no_look_or_panel_file() {
    for name in ["con", "NUL", "Com1", "lpt9", "aux"] {
        assert!(!doc_name(name), "{name}");
        let err = refused(&with((&format!("looks/{name}.json"), b"{}".to_vec())));
        assert!(err.contains("not a file a pack may hold"), "{name}: {err}");
    }
    assert!(doc_name("console") && doc_name("com10") && doc_name("dim-red"));
}

#[cfg(unix)]
#[test]
fn a_link_at_a_pack_folder_is_never_followed() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let (t, s) = store();
    let p = s.install(&contents(), PackOrigin::File, false).unwrap();
    let outside = t.path().join("outside");
    let theirs = outside.join(&p.version).join("keep.txt");
    std::fs::create_dir_all(theirs.parent().unwrap()).unwrap();
    std::fs::write(&theirs, "keep").unwrap();
    std::fs::set_permissions(&theirs, std::fs::Permissions::from_mode(0o444)).unwrap();
    let untouched = |what: &str| {
        let m = std::fs::metadata(&theirs).unwrap_or_else(|_| panic!("{what}: deleted"));
        assert_eq!(m.permissions().mode() & 0o777, 0o444, "{what}");
        assert_eq!(names(&outside), [p.version.as_str()], "{what}");
    };
    // The pack's folder swapped for a link, then its version folder.
    let dir = s.root().join(ID);
    std::fs::rename(&dir, t.path().join("moved")).unwrap();
    symlink(&outside, &dir).unwrap();
    assert!(
        s.install(&versioned(ID, "1.1.0", "New"), PackOrigin::File, true)
            .is_err()
    );
    untouched("install");
    s.sweep();
    untouched("sweep");
    assert!(s.remove(ID).unwrap());
    untouched("remove");
    std::fs::remove_file(&dir).unwrap();
    s.install(&contents(), PackOrigin::File, false).unwrap();
    std::fs::rename(dir.join(&p.version), t.path().join("moved2")).unwrap();
    symlink(outside.join(&p.version), dir.join(&p.version)).unwrap();
    assert!(s.remove(ID).unwrap());
    untouched("remove, version link");
}

#[test]
fn text_from_a_tampered_index_is_cleaned_and_capped() {
    let (_t, s) = store();
    s.install(&contents(), PackOrigin::File, false).unwrap();
    let path = s.root().join(store::INSTALLED);
    let mut v: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let bad = format!("a\u{202E}b\u{0007}{}", "x".repeat(5000));
    let p = &mut v["packs"][0];
    for k in [
        "name",
        "author",
        "license",
        "about",
        "sounds_kind",
        "pack_version",
    ] {
        p["info"][k] = bad.clone().into();
    }
    p["docs"][0]["name"] = bad.clone().into();
    p["docs"][0]["id"] = bad.clone().into();
    let mut skipped = vec![serde_json::json!({"file": bad, "reason": bad})];
    skipped.resize(
        5000,
        serde_json::json!({"file": "a\u{202E}", "reason": "b\u{0007}"}),
    );
    p["skipped"] = skipped.into();
    std::fs::write(&path, serde_json::to_vec(&v).unwrap()).unwrap();
    let p = s.get(ID).unwrap();
    assert!(p.skipped.len() <= 300, "{}", p.skipped.len());
    assert_eq!(p.docs[0].id, None, "not an id the store gives");
    assert_eq!(p.info.pack_version, p.version);
    let mut shown = vec![
        p.info.name.clone(),
        p.docs[0].name.clone(),
        p.info.sounds_kind.clone(),
    ];
    shown.extend(
        [&p.info.author, &p.info.license, &p.info.about]
            .into_iter()
            .flatten()
            .cloned(),
    );
    shown.extend(
        p.skipped
            .iter()
            .flat_map(|s| [s.file.clone(), s.reason.clone()]),
    );
    for t in shown {
        assert!(t.chars().count() <= 400, "{} characters", t.chars().count());
        assert!(!t.contains(['\u{202E}', '\u{0007}']));
    }
}

/// The whole `looks/` folder swapped for a link after listing: the name still leads to a plain
/// file, but not to the one listed.
#[cfg(unix)]
#[test]
fn a_dev_folder_swapped_for_a_link_after_listing_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("p");
    for (n, b) in good_files() {
        let p = root.join(&n);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, b).unwrap();
    }
    let mut r = FolderReader::open(&root).unwrap();
    let i = (0..r.count())
        .find(|&i| r.entry(i).unwrap().name == "looks/dim-red.json")
        .unwrap();
    let outside = tmp.path().join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("dim-red.json"), look()).unwrap();
    std::fs::rename(root.join("looks"), tmp.path().join("moved")).unwrap();
    std::os::unix::fs::symlink(&outside, root.join("looks")).unwrap();
    assert!(
        r.read(i, JSON_MAX)
            .unwrap_err()
            .contains("changed while it was read")
    );
}

/// An older pack's `LINES.md` is a stranger's text: it never reaches the spoken words.
#[test]
fn a_packs_own_words_are_never_in_the_sound_index() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("my_voice");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("pack.json"), br#"{"name":"V","kind":"voice"}"#).unwrap();
    std::fs::write(root.join("hull_half.wav"), tone()).unwrap();
    std::fs::write(
        root.join("LINES.md"),
        "| `hull_half` | \"CANARY words\" |\n",
    )
    .unwrap();
    let (c, o) = read_path(&root).unwrap();
    let s = Store::new(tmp.path().join("packs"));
    s.install(&c, o, false).unwrap();
    let idx = s.sound_index();
    assert!(idx.has_line("my_voice", "hull_half"));
    assert!(!format!("{idx:?}").contains("CANARY"));
}

/// A tag with a name in it, in every place the three formats keep tags: none leaves the PC.
#[test]
fn an_export_carries_no_tag_of_a_sound() {
    let mut wav = tone();
    for (id, body) in [
        (b"LIST", &b"INFOIART\x0e\x00\x00\x00CANARY artist\0"[..]),
        (b"bext", b"CANARY originator "),
        (b"iXML", b"<x>CANARY</x> "),
    ] {
        wav.extend_from_slice(id);
        wav.extend_from_slice(&(body.len() as u32).to_le_bytes());
        wav.extend_from_slice(body);
    }
    let n = wav.len() as u32 - 8;
    wav[4..8].copy_from_slice(&n.to_le_bytes());
    let meta = export::ExportMeta {
        id: "my.sounds".into(),
        name: "Mine".into(),
        ..Default::default()
    };
    let sound = export::ExportSound {
        alert: "missile_locked".into(),
        bytes: wav,
        voice: false,
    };
    let c = read_bytes(export::build(&meta, &[sound], &[]).unwrap(), None).unwrap();
    assert!(!String::from_utf8_lossy(&c.sounds[0].1).contains("CANARY"));
    assert_eq!(c.sounds[0].1, tone(), "the samples are as they were");
}

/// An installed folder copied to `dev/` to work on still reads as the pack it is.
#[test]
fn a_copy_of_an_installed_folder_reads_as_a_pack() {
    let (_t, s) = store();
    let p = s.install(&contents(), PackOrigin::File, false).unwrap();
    std::fs::create_dir_all(s.root().join("dev")).unwrap();
    std::fs::rename(
        s.root().join(ID).join(&p.version),
        s.root().join("dev/mine"),
    )
    .unwrap();
    let dev = s.dev();
    assert_eq!(dev.len(), 1);
    assert_eq!(dev[0].as_ref().unwrap().info.id, ID);
}
