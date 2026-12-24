//! Regressions of the second security review (v2-content-packs.md "Built so far", step 5): an
//! index this version cannot read whole, and what remove and the sweep may delete.

use super::*;
use serde_json::{Value, json};

const ID: &str = "example.night-flight";
const OTHER: &str = "example.other";

fn store() -> (tempfile::TempDir, Store) {
    let tmp = tempfile::tempdir().unwrap();
    let s = Store::new(tmp.path().join("packs"));
    (tmp, s)
}

fn pack(id: &str) -> PackContents {
    let mut files = good_files();
    let mut m: Value = serde_json::from_slice(&files[0].1).unwrap();
    m["id"] = id.into();
    files[0].1 = serde_json::to_vec(&m).unwrap();
    read_bytes(zip_of(&files), None).unwrap()
}

fn index(s: &Store) -> Value {
    serde_json::from_slice(&std::fs::read(s.root().join(store::INSTALLED)).unwrap()).unwrap()
}

fn write_index(s: &Store, v: &Value) {
    std::fs::write(
        s.root().join(store::INSTALLED),
        serde_json::to_vec_pretty(v).unwrap(),
    )
    .unwrap();
}

/// Two packs installed; the first one's folder.
fn two() -> (tempfile::TempDir, Store, std::path::PathBuf) {
    let (t, s) = store();
    let p = s.install(&pack(ID), PackOrigin::File, false).unwrap();
    s.install(&pack(OTHER), PackOrigin::File, false).unwrap();
    let dir = s.root().join(ID).join(&p.folder);
    (t, s, dir)
}

#[test]
fn an_entry_that_does_not_read_is_written_back_as_it_was() {
    let (_t, s, dir) = two();
    let mut v = index(&s);
    // An entry a newer version wrote: an origin this one does not know, and more fields.
    v["packs"][0]["origin"] = "repository".into();
    v["packs"][0]["later"] = json!({"a": [1, 2]});
    v["later"] = "top".into();
    write_index(&s, &v);
    let kept = v["packs"][0].clone();
    assert!(s.get(ID).is_none(), "not shown");
    // Every writer: a switch, an install, a remove.
    s.set_kind(OTHER, PackKind::Look, false).unwrap().unwrap();
    assert_eq!(index(&s)["packs"][0], kept);
    s.install(&pack("example.third"), PackOrigin::File, false)
        .unwrap();
    assert!(s.remove(OTHER).unwrap());
    let now = index(&s);
    assert_eq!(now["packs"][0], kept);
    assert_eq!(now["later"], "top");
    // The next start-up leaves its folder alone.
    s.sweep();
    assert!(dir.join("pack.json").is_file());
}

#[test]
fn a_kind_of_a_newer_version_only_makes_that_kind_unavailable() {
    let (_t, s, dir) = two();
    let mut v = index(&s);
    for k in ["kinds", "kinds_on"] {
        v["packs"][0][k].as_array_mut().unwrap().push("bars".into());
    }
    let mut d = v["packs"][0]["docs"][0].clone();
    d["kind"] = "bars".into();
    v["packs"][0]["docs"].as_array_mut().unwrap().push(d);
    write_index(&s, &v);
    let p = s.get(ID).expect("the pack still reads");
    assert!(!p.kinds.is_empty() && p.kinds.contains(&PackKind::Look));
    assert_eq!(p.docs.len(), pack(ID).docs.len());
    assert!(s.sound(ID, "missile_locked").is_ok());
    // A switch on this very pack keeps what this version does not know.
    s.set_kind(ID, PackKind::Look, false).unwrap().unwrap();
    let e = &index(&s)["packs"][0];
    assert_eq!(e["kinds"], v["packs"][0]["kinds"]);
    assert_eq!(e["docs"], v["packs"][0]["docs"]);
    let on = e["kinds_on"].as_array().unwrap();
    assert!(on.contains(&"bars".into()) && !on.contains(&"look".into()));
    s.sweep();
    assert!(dir.join("pack.json").is_file());
}

#[test]
fn an_index_that_does_not_read_at_all_is_never_written_over() {
    let (_t, s, dir) = two();
    let path = s.root().join(store::INSTALLED);
    let good = std::fs::read_to_string(&path).unwrap();
    for bad in [
        good.replacen('{', "{ x", 1),
        "[]".into(),
        r#"{"packs": 3}"#.into(),
        "{}".into(),
        String::new(),
    ] {
        std::fs::write(&path, &bad).unwrap();
        for e in [
            s.install(&pack("example.third"), PackOrigin::File, false)
                .err()
                .map(|e| e.to_string()),
            s.set_kind(ID, PackKind::Look, false)
                .err()
                .map(|e| e.to_string()),
            s.remove(ID).err().map(|e| e.to_string()),
        ] {
            let e = e.unwrap_or_else(|| panic!("written over: {bad:.20}"));
            assert!(e.contains("installed.json"), "{e}");
        }
        s.sweep();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), bad);
        assert!(dir.join("pack.json").is_file());
        assert!(!s.root().join("example.third").exists());
    }
}

#[test]
fn without_an_index_the_sweep_takes_staging_folders_only() {
    let (_t, s, dir) = two();
    std::fs::remove_file(s.root().join(store::INSTALLED)).unwrap();
    s.sweep();
    assert!(dir.join("pack.json").is_file());
    // Nor does the first install after it forget whose those folders are.
    s.install(&pack("example.third"), PackOrigin::File, false)
        .unwrap();
    s.sweep();
    assert!(dir.join("pack.json").is_file());
    assert!(s.root().join(OTHER).is_dir());
}

#[test]
fn files_put_inside_a_version_folder_stay() {
    // Removed, replaced, and swept after a crash: three ways to the same clean-up.
    for how in ["remove", "replace", "sweep"] {
        let (_t, s, dir) = two();
        let put = [dir.join("notes.txt"), dir.join("looks/mine.json")];
        for p in &put {
            std::fs::write(p, "mine").unwrap();
        }
        // One of the pack's own files, changed: no longer what the store wrote.
        let edited = dir.join("pack.json");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&edited, std::fs::Permissions::from_mode(0o644)).unwrap();
        }
        #[cfg(not(unix))]
        {
            let mut p = std::fs::metadata(&edited).unwrap().permissions();
            #[allow(clippy::permissions_set_readonly_false)]
            p.set_readonly(false);
            std::fs::set_permissions(&edited, p).unwrap();
        }
        std::fs::write(&edited, "edited").unwrap();
        match how {
            "remove" => assert!(s.remove(ID).unwrap()),
            "replace" => {
                let mut c = pack(ID);
                c.sha256 = "0".repeat(64);
                s.install(&c, PackOrigin::File, true).unwrap();
            }
            _ => {
                let mut v = index(&s);
                v["packs"].as_array_mut().unwrap().remove(0);
                write_index(&s, &v);
                s.sweep();
            }
        }
        for p in &put {
            assert_eq!(std::fs::read_to_string(p).unwrap(), "mine", "{how}");
        }
        assert_eq!(std::fs::read_to_string(&edited).unwrap(), "edited", "{how}");
        assert!(
            !dir.join("sounds").exists(),
            "{how}: the pack's own files go"
        );
        // With the user's files taken out, the rest goes at the next start.
        for p in put.iter().chain([&edited]) {
            std::fs::remove_file(p).unwrap();
        }
        s.sweep();
        assert!(!dir.exists(), "{how}");
    }
}

#[test]
fn a_clean_list_keeps_the_damaged_file_and_every_pack_folder() {
    // Damaged whole, then with one entry that does not read.
    for whole in [true, false] {
        let (_t, s, dir) = two();
        assert_eq!(
            s.start_clean().unwrap(),
            None,
            "a list that reads is left alone"
        );
        let path = s.root().join(store::INSTALLED);
        let mut v = index(&s);
        v["packs"][0]["origin"] = "repository".into();
        let bad = if whole {
            "{ x".to_string()
        } else {
            v.to_string()
        };
        std::fs::write(&path, &bad).unwrap();
        if !whole {
            let e = s.install(&pack(ID), PackOrigin::File, true).unwrap_err();
            assert!(e.to_string().contains("cannot read"), "{e}");
        }
        let copy = s.start_clean().unwrap().expect("a copy");
        assert!(copy.starts_with("installed.damaged-") && copy.ends_with(".json"));
        assert_eq!(std::fs::read_to_string(s.root().join(&copy)).unwrap(), bad);
        assert_eq!(s.damaged_copies(), [copy.as_str()]);
        assert!(!manifest::valid_id(&copy), "no pack may take the name");
        assert_eq!(s.list().len(), usize::from(!whole));
        // Neither this start-up's sweep nor one after the copy is deleted takes a folder.
        s.sweep();
        std::fs::remove_file(s.root().join(&copy)).unwrap();
        s.sweep();
        assert!(dir.join("pack.json").is_file());
        assert!(s.root().join(OTHER).is_dir());
        // The pack can be added again, and removed, beside the old folder.
        s.install(&pack(ID), PackOrigin::File, false).unwrap();
        assert!(s.sound(ID, "missile_locked").is_ok());
        assert!(s.remove(ID).unwrap());
        assert!(dir.join("pack.json").is_file());
    }
}
