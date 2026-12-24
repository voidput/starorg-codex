//! Pack container, reader and store tests (v2-content-packs.md section 9). Synthetic only: tiny
//! generated WAV tones, made-up looks and panels; the bundled voice packs are read from the
//! repo as they are (the "old sound pack reads the same" test).

use super::archive::*;
use super::store::{InstallError, Store};
use super::*;
use starorg_core::telemetry::sound_library::synth_wav;
use std::io::Write;

mod review;
mod review2;

// ---- helpers ---------------------------------------------------------------------------------

/// A fake archive: entries as declared, bytes as read (a liar's sizes can differ).
struct Fake {
    entries: Vec<(RawEntry, Vec<u8>)>,
}

impl ArchiveReader for Fake {
    fn count(&self) -> usize {
        self.entries.len()
    }
    fn entry(&mut self, i: usize) -> Result<RawEntry, String> {
        Ok(self.entries[i].0.clone())
    }
    fn read(&mut self, i: usize, limit: u64) -> Result<Vec<u8>, String> {
        let b = &self.entries[i].1;
        Ok(b[..b.len().min(limit as usize + 1)].to_vec())
    }
}

fn raw(name: &str, kind: EntryKind, size: u64) -> RawEntry {
    RawEntry {
        name: name.into(),
        kind,
        encrypted: false,
        size,
        compressed: size,
    }
}

fn file(name: &str, bytes: Vec<u8>) -> (RawEntry, Vec<u8>) {
    (raw(name, EntryKind::File, bytes.len() as u64), bytes)
}

fn manifest(kinds: &[&str]) -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!({
        "format": "starorg-codex-pack",
        "version": 1,
        "id": "example.night-flight",
        "name": "Night flight",
        "pack_version": "1.0.0",
        "author": "Example",
        "license": "CC-BY-4.0",
        "about": "A dim red look and matching tones.",
        "kinds": kinds,
        "sounds": { "kind": "tones" }
    }))
    .unwrap()
}

fn tone() -> Vec<u8> {
    synth_wav(150, 8000)
}

fn look() -> Vec<u8> {
    br##"{"format":"starorg-codex-look","version":1,"id":"their-own-id","name":"Dim red","colors":{"bg":"#100000"}}"##.to_vec()
}

fn panel() -> Vec<u8> {
    br#"{"format":"starorg-codex-panel","version":1,"name":"Speed","elements":[]}"#.to_vec()
}

fn good_files() -> Vec<(String, Vec<u8>)> {
    vec![
        ("pack.json".into(), manifest(&["sounds", "look", "panel"])),
        ("sounds/missile_locked.wav".into(), tone()),
        ("looks/dim-red.json".into(), look()),
        ("panels/speed.json".into(), panel()),
        ("LICENSE".into(), b"CC-BY-4.0, synthetic test pack".to_vec()),
    ]
}

fn fake(files: &[(String, Vec<u8>)]) -> Fake {
    Fake {
        entries: files.iter().map(|(n, b)| file(n, b.clone())).collect(),
    }
}

fn zip_of(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let o = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (n, b) in files {
        z.start_file(n.as_str(), o).unwrap();
        z.write_all(b).unwrap();
    }
    z.finish().unwrap().into_inner()
}

fn refused(files: &[(String, Vec<u8>)]) -> String {
    let mut f = fake(files);
    match unpack(&mut f).and_then(|u| read::read(u, None, String::new())) {
        Ok(_) => panic!("accepted"),
        Err(e) => e,
    }
}

fn with(extra: (&str, Vec<u8>)) -> Vec<(String, Vec<u8>)> {
    let mut f = good_files();
    f.push((extra.0.into(), extra.1));
    f
}

fn contents() -> PackContents {
    read_bytes(zip_of(&good_files()), None).unwrap()
}

// ---- the container ---------------------------------------------------------------------------

#[test]
fn a_good_pack_reads_from_a_fake_a_zip_and_a_folder_alike() {
    let mut f = fake(&good_files());
    let a = read::read(unpack(&mut f).unwrap(), None, "x".into()).unwrap();
    let b = contents();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("night");
    for (n, bytes) in good_files() {
        let p = root.join(&n);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, bytes).unwrap();
    }
    let (c, origin) = read_path(&root).unwrap();
    assert_eq!(origin, PackOrigin::Folder);
    for x in [&a, &b, &c] {
        assert_eq!(x.info.id, "example.night-flight");
        assert_eq!(
            x.kinds,
            vec![PackKind::Sounds, PackKind::Look, PackKind::Panel]
        );
        assert_eq!(x.sounds.len(), 1);
        assert_eq!(x.sounds[0].0.alert, "missile_locked");
        assert_eq!(x.sounds[0].0.format, "wav");
        assert_eq!(x.docs.len(), 2);
        assert!(x.skipped.is_empty(), "{:?}", x.skipped);
        // The look's text is carried as it came; its own "id" is not ours.
        let (d, text) = x
            .docs
            .iter()
            .find(|(d, _)| d.kind == PackKind::Look)
            .unwrap();
        assert_eq!(d.name, "Dim red");
        assert_eq!(d.id, None);
        assert_eq!(text.as_bytes(), look().as_slice());
    }
    assert_eq!(a.sounds, b.sounds);
}

#[test]
fn oversize_archive_entry_unpacked_total_and_entry_count_are_refused() {
    // The archive itself.
    let big = vec![0u8; ARCHIVE_MAX as usize + 1];
    assert!(
        ZipReader::new(big)
            .err()
            .unwrap()
            .contains("larger than 32 MB")
    );
    // One entry over its cap, as declared.
    let mut f = fake(&good_files());
    f.entries[2].0.size = JSON_MAX + 1;
    assert!(unpack(&mut f).unwrap_err().contains("at most"));
    // One entry that says it is small and is not (read stops one byte past the cap).
    let mut f = fake(&good_files());
    f.entries[2] = (
        raw("looks/dim-red.json", EntryKind::File, 10),
        vec![b' '; JSON_MAX as usize + 50],
    );
    assert!(unpack(&mut f).unwrap_err().contains("larger than"));
    // The whole pack over 64 MB unpacked: nine sounds of 8 MB.
    let mut f = Fake {
        entries: vec![file("pack.json", manifest(&["sounds"]))],
    };
    for i in 0..9 {
        f.entries.push(file(
            &format!("sounds/s{i}.wav"),
            vec![1u8; SOUND_MAX as usize],
        ));
    }
    assert!(unpack(&mut f).unwrap_err().contains("64 MB unpacked"));
    // Too many entries.
    let mut f = Fake {
        entries: (0..=FILES_MAX)
            .map(|i| file(&format!("looks/l{i}.json"), b"{}".to_vec()))
            .collect(),
    };
    assert!(unpack(&mut f).unwrap_err().contains("at most 256"));
}

#[test]
fn a_zip_bomb_is_refused_by_its_ratio() {
    let mut files = good_files();
    files.push((
        "sounds/hull_critical.wav".into(),
        vec![0u8; 4 * 1024 * 1024],
    ));
    let err = read_bytes(zip_of(&files), None).unwrap_err();
    assert!(err.contains("zip bomb"), "{err}");
}

#[test]
fn traversal_absolute_drive_and_backslash_names_are_refused() {
    for name in [
        "../pack.json",
        "sounds/../../evil.wav",
        "/etc/passwd",
        "C:/x/pack.json",
        "sounds\\missile_locked.wav",
        "./pack.json",
        "sounds//missile_locked.wav",
        "looks/..json",
        "sounds/MISSILE.wav",
        "looks/é.json",
    ] {
        let err = refused(&with((name, b"{}".to_vec())));
        assert!(err.contains("not a file a pack may hold"), "{name}: {err}");
    }
    // The same from a real archive (the zip writer keeps the name as given).
    let err = read_bytes(zip_of(&with(("../outside.json", b"{}".to_vec()))), None).unwrap_err();
    assert!(err.contains("not a file a pack may hold"), "{err}");
}

#[test]
fn links_devices_and_encrypted_entries_are_refused() {
    let mut f = fake(&good_files());
    f.entries
        .push((raw("sounds/x.wav", EntryKind::Link, 0), vec![]));
    assert!(unpack(&mut f).unwrap_err().contains("is a link"));
    let mut f = fake(&good_files());
    f.entries
        .push((raw("sounds/x.wav", EntryKind::Other, 0), vec![]));
    assert!(unpack(&mut f).unwrap_err().contains("not a plain file"));
    let mut f = fake(&good_files());
    f.entries[1].0.encrypted = true;
    assert!(unpack(&mut f).unwrap_err().contains("encrypted"));

    // A link in a real archive.
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let o = zip::write::SimpleFileOptions::default();
    z.start_file("pack.json", o).unwrap();
    z.write_all(&manifest(&["sounds"])).unwrap();
    z.add_symlink("sounds/missile_locked.wav", "/etc/passwd", o)
        .unwrap();
    let bytes = z.finish().unwrap().into_inner();
    assert!(read_bytes(bytes, None).unwrap_err().contains("is a link"));
}

#[cfg(unix)]
#[test]
fn a_link_in_a_pack_folder_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("p");
    std::fs::create_dir_all(root.join("sounds")).unwrap();
    std::fs::write(root.join("pack.json"), manifest(&["sounds"])).unwrap();
    std::os::unix::fs::symlink("/etc/hostname", root.join("sounds/missile_locked.wav")).unwrap();
    assert!(read_path(&root).unwrap_err().contains("is a link"));
    // And the folder itself as a link.
    let link = dir.path().join("l");
    std::os::unix::fs::symlink(&root, &link).unwrap();
    assert!(read_path(&link).is_err());
}

#[test]
fn extra_files_and_folders_are_refused() {
    for name in [
        "README.md",
        "sounds/missile_locked.txt",
        "other/a.json",
        "sounds/sub/missile_locked.wav",
        "looks/a.json.exe",
        "icons/a.png",
        "LINES.md",
        "missile_locked.wav",
    ] {
        let err = refused(&with((name, b"{}".to_vec())));
        assert!(err.contains("may hold"), "{name}: {err}");
    }
    let mut f = fake(&good_files());
    f.entries.push((raw("scripts/", EntryKind::Dir, 0), vec![]));
    assert!(
        unpack(&mut f)
            .unwrap_err()
            .contains("not a folder a pack may have")
    );
}

#[test]
fn nested_archives_are_refused_by_their_bytes() {
    let inner = zip_of(&good_files());
    let err = refused(&with(("looks/inner.json", inner)));
    assert!(err.contains("never holds another archive"), "{err}");
    let err = refused(&with((
        "sounds/hull_critical.ogg",
        b"\x1f\x8b\x08\x00rest".to_vec(),
    )));
    assert!(err.contains("archive"), "{err}");
}

#[test]
fn wrong_format_or_version_and_newer_versions_are_refused() {
    let mut m: serde_json::Value = serde_json::from_slice(&manifest(&["sounds"])).unwrap();
    let case = |f: &dyn Fn(&mut serde_json::Value), want: &str| {
        let mut x = m.clone();
        f(&mut x);
        let mut files = good_files();
        files[0].1 = serde_json::to_vec(&x).unwrap();
        let err = refused(&files);
        assert!(err.contains(want), "{want}: {err}");
    };
    case(
        &|x| x["format"] = "other-app-pack".into(),
        "Not a StarOrg Codex pack",
    );
    case(&|x| x["version"] = 2.into(), "newer version of the app");
    case(&|x| x["version"] = 0.into(), "\"version\" must be 1");
    case(
        &|x| x["needs_app"] = "99.0.0".into(),
        "needs StarOrg Codex 99.0.0",
    );
    case(&|x| x["id"] = "..".into(), "is not allowed");
    case(&|x| x["id"] = "con".into(), "is not allowed");
    case(&|x| x["id"] = "Upper.Case".into(), "is not allowed");
    case(&|x| x["pack_version"] = "../1".into(), "pack_version");
    case(&|x| x["kinds"] = serde_json::json!([]), "kinds");
    case(
        &|x| x["name"] = "\u{202E}\u{200B}".into(),
        "a \"name\" is needed",
    );
    m["sounds"] = serde_json::json!({"kind": "music"});
    let mut files = good_files();
    files[0].1 = serde_json::to_vec(&m).unwrap();
    assert!(refused(&files).contains("sounds.kind"));
    // No pack.json at all; pack.json that is not JSON says the line.
    assert!(refused(&good_files()[1..]).contains("no pack.json"));
    let mut files = good_files();
    files[0].1 = b"{\n  \"format\": \"starorg-codex-pack\",\n  oops\n}".to_vec();
    assert!(refused(&files).contains("pack.json line 3"));
}

#[test]
fn duplicate_entries_and_two_sounds_for_one_alert_are_refused() {
    let mut f = fake(&good_files());
    f.entries.push(file("panels/speed.json", panel()));
    assert!(unpack(&mut f).unwrap_err().contains("twice"));
    let err = refused(&with(("sounds/missile_locked.ogg", tone())));
    assert!(err.contains("two sounds for the alert"), "{err}");
}

#[test]
fn text_is_cleaned_and_unknown_kinds_and_bad_items_are_named_not_installed() {
    let mut m: serde_json::Value =
        serde_json::from_slice(&manifest(&["sounds", "look", "bars", "shaders"])).unwrap();
    m["name"] = "Night\u{202E}thgil flight\u{0007}".into();
    m["about"] = "a\n\n\tb".into();
    let mut files = good_files();
    files[0].1 = serde_json::to_vec(&m).unwrap();
    files.push(("sounds/not_a_rule_here.wav".into(), tone()));
    files.push((
        "sounds/hull_critical.flac".into(),
        b"fLaC\0\0\0\x22".to_vec(),
    ));
    files.push(("sounds/oxygen_low.wav".into(), synth_wav(12_000, 8000)));
    files.push(("looks/broken.json".into(), b"{\n \"name\": 1,\n ]".to_vec()));
    files.push(("mfds/cockpit.json".into(), b"{}".to_vec()));
    let mut f = fake(&files);
    let c = read::read(unpack(&mut f).unwrap(), None, String::new()).unwrap();
    assert_eq!(c.info.name, "Nightthgil flight");
    assert_eq!(c.info.about.as_deref(), Some("a b"));
    assert_eq!(c.unknown_kinds, vec!["shaders".to_string()]);
    // panels are not listed this time: the panel is skipped, not installed.
    assert_eq!(c.kinds, vec![PackKind::Sounds, PackKind::Look]);
    let why = |f: &str| {
        c.skipped
            .iter()
            .find(|s| s.file == f)
            .map(|s| s.reason.clone())
            .unwrap_or_else(|| panic!("{f} not skipped: {:?}", c.skipped))
    };
    assert!(why("panels/speed.json").contains("does not list the kind panel"));
    assert!(why("sounds/not_a_rule_here.wav").contains("no alert"));
    assert!(why("sounds/hull_critical.flac").contains("Not a WAV, Ogg or MP3"));
    assert!(why("sounds/oxygen_low.wav").contains("at most 10 s"));
    assert!(why("looks/broken.json").starts_with("line 3"));
    // Said in the words people know: a screen, not the word of the file.
    assert!(why("mfds/cockpit.json").contains("does not list the kind screen"));
    assert!(why("bars").contains("later version"));
}

#[test]
fn a_pack_with_nothing_this_version_can_add_is_refused() {
    let files = vec![
        ("pack.json".to_string(), manifest(&["sounds"])),
        ("sounds/not_a_rule_here.wav".to_string(), tone()),
    ];
    assert!(refused(&files).contains("nothing this version can add"));
}

/// Every bundled voice pack folder, read as a pack, says what the voice index says today.
#[test]
fn old_sound_pack_folders_read_as_sounds_packs_with_the_same_result() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/assets/voice");
    let mut n = 0;
    for p in starorg_core::telemetry::voice::packs() {
        let (c, origin) = read_path(&dir.join(&p.id)).unwrap_or_else(|e| panic!("{}: {e}", p.id));
        assert_eq!(origin, PackOrigin::Folder);
        assert!(c.info.legacy);
        assert_eq!(c.kinds, vec![PackKind::Sounds]);
        assert_eq!(c.info.sounds_kind, "voice");
        assert!(c.skipped.is_empty(), "{}: {:?}", p.id, c.skipped);
        assert_eq!(store::as_voice_pack(&c).as_ref(), Some(p), "{}", p.id);
        let alerts: Vec<&String> = c.sounds.iter().map(|(s, _)| &s.alert).collect();
        assert_eq!(alerts, p.lines.keys().collect::<Vec<_>>());
        n += 1;
    }
    assert!(n >= 10);
}

#[test]
fn an_old_sound_pack_folder_takes_only_its_own_kind_of_files() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("beeps");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(
        root.join("pack.json"),
        br#"{"name":"Beeps","author":"Test","kind":"tones"}"#,
    )
    .unwrap();
    std::fs::write(root.join("missile_locked.wav"), tone()).unwrap();
    std::fs::write(root.join("LINES.md"), "| `missile_locked` | \"Locked\" |\n").unwrap();
    let (c, _) = read_path(&root).unwrap();
    assert_eq!(c.info.id, "beeps");
    assert_eq!(c.info.sounds_kind, "tones");
    assert_eq!(c.legacy.as_ref().unwrap().lines["missile_locked"], "Locked");
    std::fs::create_dir_all(root.join("looks")).unwrap();
    std::fs::write(root.join("looks/a.json"), "{}").unwrap();
    assert!(read_path(&root).unwrap_err().contains("older kind"));
    // A folder name that is not a pack id.
    let bad = dir.path().join("Bad Name");
    std::fs::create_dir_all(&bad).unwrap();
    std::fs::write(bad.join("pack.json"), br#"{"name":"x","kind":"voice"}"#).unwrap();
    std::fs::write(bad.join("missile_locked.wav"), tone()).unwrap();
    assert!(read_path(&bad).unwrap_err().contains("not a pack id"));
}

// ---- the store -------------------------------------------------------------------------------

/// Every file under `dir` with its bytes, `packs/` left out.
fn snapshot(dir: &std::path::Path) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            let rel = p
                .strip_prefix(dir)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if rel == "data/packs" {
                continue;
            }
            if p.is_dir() {
                stack.push(p);
            } else {
                out.push((rel, std::fs::read(&p).unwrap()));
            }
        }
    }
    out.sort();
    out
}

#[test]
fn install_changes_nothing_outside_packs_and_turns_nothing_on() {
    let tmp = tempfile::tempdir().unwrap();
    let dirs = starorg_core::appdirs::AppDirs::under(tmp.path());
    std::fs::create_dir_all(&dirs.config).unwrap();
    std::fs::create_dir_all(dirs.data.join("telemetry/sounds")).unwrap();
    std::fs::write(
        dirs.config_toml(),
        "[experimental]\ntelemetry_sound_voice = \"system\"\ntelemetry_sound_warn = \"tone:warn\"\n",
    )
    .unwrap();
    std::fs::write(dirs.config.join("app.json"), "{}").unwrap();
    std::fs::write(
        dirs.config.join("cockpit-layouts.json"),
        r#"{"layouts":[]}"#,
    )
    .unwrap();
    std::fs::write(
        dirs.data.join("telemetry/sounds/library.json"),
        r#"{"files":[]}"#,
    )
    .unwrap();
    let before = snapshot(tmp.path());
    let store = Store::in_data(&dirs.data);
    let p = store.install(&contents(), PackOrigin::File, false).unwrap();
    assert_eq!(snapshot(tmp.path()), before);
    // Only installed.json and the pack's own folder are new.
    let mut top: Vec<String> = std::fs::read_dir(store.root())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    top.sort();
    assert_eq!(
        top,
        vec!["example.night-flight".to_string(), "installed.json".into()]
    );
    assert_eq!(p.kinds_on, p.kinds);
    let dir = store.root().join("example.night-flight/1.0.0");
    assert!(dir.join("sounds/missile_locked.wav").is_file());
    assert!(
        std::fs::metadata(dir.join("pack.json"))
            .unwrap()
            .permissions()
            .readonly()
    );
    // Removing it leaves the user's files as they were too.
    assert!(store.remove("example.night-flight").unwrap());
    assert_eq!(snapshot(tmp.path()), before);
    assert!(store.list().is_empty());
    assert!(!store.root().join("example.night-flight").exists());
}

#[test]
fn looks_and_panels_get_fresh_ids_and_nothing_is_overwritten_silently() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::new(tmp.path().join("packs"));
    let c = contents();
    let p = store.install(&c, PackOrigin::File, false).unwrap();
    let ids: Vec<String> = p.docs.iter().map(|d| d.id.clone().unwrap()).collect();
    assert_eq!(ids.len(), 2);
    assert!(ids.iter().all(|i| i.len() == 16 && i != "their-own-id"));
    assert_ne!(ids[0], ids[1]);
    // The same bytes again: refused, nothing changes.
    assert!(matches!(
        store.install(&c, PackOrigin::File, true),
        Err(InstallError::Same(_))
    ));
    // Another version of the id: only with replace.
    let mut files = good_files();
    let mut m: serde_json::Value = serde_json::from_slice(&files[0].1).unwrap();
    m["pack_version"] = "1.1.0".into();
    files[0].1 = serde_json::to_vec(&m).unwrap();
    files.push(("looks/bright.json".into(), br#"{"name":"Bright"}"#.to_vec()));
    let c2 = read_bytes(zip_of(&files), None).unwrap();
    match store.install(&c2, PackOrigin::File, false) {
        Err(InstallError::NeedsReplace { installed, new, .. }) => {
            assert_eq!((installed.as_str(), new.as_str()), ("1.0.0", "1.1.0"));
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(store.get("example.night-flight").unwrap().version, "1.0.0");
    // Switch the look off; a replace keeps that and the ids of the same files.
    store
        .set_kind("example.night-flight", PackKind::Look, false)
        .unwrap()
        .unwrap();
    let p2 = store.install(&c2, PackOrigin::File, true).unwrap();
    assert_eq!(p2.version, "1.1.0");
    assert_eq!(p2.kinds_on, vec![PackKind::Sounds, PackKind::Panel]);
    for d in &p.docs {
        let same = p2
            .docs
            .iter()
            .find(|x| x.file == d.file && x.kind == d.kind)
            .unwrap();
        assert_eq!(same.id, d.id);
    }
    let bright = p2.docs.iter().find(|d| d.file == "bright").unwrap();
    assert!(!ids.contains(bright.id.as_ref().unwrap()));
    // The old version's folder is gone; the documents read back verbatim.
    assert!(!store.root().join("example.night-flight/1.0.0").exists());
    let look_doc = p2.docs.iter().find(|d| d.file == "dim-red").unwrap();
    assert_eq!(
        store.doc_text(&p2, look_doc).unwrap().as_bytes(),
        look().as_slice()
    );
}

#[test]
fn stored_files_are_checked_on_every_read() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::new(tmp.path().join("packs"));
    store.install(&contents(), PackOrigin::File, false).unwrap();
    let (s, bytes) = store
        .sound("example.night-flight", "missile_locked")
        .unwrap();
    assert_eq!(bytes, tone());
    assert_eq!(s.format, "wav");
    assert!(store.sound("example.night-flight", "nope").is_err());
    assert!(store.sound("../x", "missile_locked").is_err());
    let path = store
        .root()
        .join("example.night-flight/1.0.0/sounds/missile_locked.wav");
    let mut perm = std::fs::metadata(&path).unwrap().permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    perm.set_readonly(false);
    std::fs::set_permissions(&path, perm).unwrap();
    std::fs::write(&path, synth_wav(160, 8000)).unwrap();
    assert!(
        store
            .sound("example.night-flight", "missile_locked")
            .unwrap_err()
            .contains("changed on disk")
    );
}

#[test]
fn dev_folders_are_read_live_and_errors_name_the_file_and_line() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::new(tmp.path().join("packs"));
    let dev = store.root().join("dev/night");
    for (n, b) in good_files() {
        let p = dev.join(&n);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, b).unwrap();
    }
    let list = store.dev();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].as_ref().unwrap().info.id, "example.night-flight");
    std::fs::write(dev.join("panels/speed.json"), "{\n\n  oops").unwrap();
    let c = store.dev_pack("example.night-flight").unwrap();
    let s = c
        .skipped
        .iter()
        .find(|s| s.file == "panels/speed.json")
        .unwrap();
    assert!(s.reason.starts_with("line 3"), "{}", s.reason);
    std::fs::write(dev.join("pack.json"), "{").unwrap();
    let e = store.dev().remove(0).unwrap_err();
    assert_eq!(e.folder, "night");
    assert!(e.reason.contains("pack.json line"), "{}", e.reason);
}

// ---- export ----------------------------------------------------------------------------------

#[test]
fn export_writes_only_the_allowlisted_fields_and_reads_back() {
    let meta = export::ExportMeta {
        id: "my.sounds".into(),
        name: "My \u{202E}sounds".into(),
        version: String::new(),
        author: "Me".into(),
        license: "CC0-1.0".into(),
        about: String::new(),
    };
    let sounds = vec![export::ExportSound {
        alert: "missile_locked".into(),
        bytes: tone(),
        voice: false,
    }];
    let bytes = export::build(&meta, &sounds, &[]).unwrap();
    let c = read_bytes(bytes, None).unwrap();
    assert_eq!(c.info.name, "My sounds");
    assert_eq!(c.info.about, None);
    assert_eq!(c.info.sounds_kind, "tones");
    assert_eq!(c.sounds.len(), 1);
    let m: serde_json::Value = serde_json::from_slice(&c.manifest).unwrap();
    let mut keys: Vec<&String> = m.as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(
        keys,
        [
            "author",
            "format",
            "id",
            "kinds",
            "license",
            "name",
            "needs_app",
            "pack_version",
            "sounds",
            "version"
        ]
    );
    let bad = export::ExportMeta {
        id: "../x".into(),
        ..meta.clone()
    };
    assert!(export::build(&bad, &sounds, &[]).is_err());
    assert!(export::build(&meta, &[], &[]).is_err());
    let not_sound = vec![export::ExportSound {
        alert: "missile_locked".into(),
        bytes: b"secret token".to_vec(),
        voice: false,
    }];
    assert!(export::build(&meta, &not_sound, &[]).is_err());
}

// ---- step 2: the trust boundary, again ---------------------------------------------------------

#[test]
fn a_tampered_installed_json_names_no_file_outside_the_pack() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::new(tmp.path().join("packs"));
    store.install(&contents(), PackOrigin::File, false).unwrap();
    let path = store.root().join(store::INSTALLED);
    let mut v: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    v["packs"][0]["sounds"][0]["alert"] = "../../../secret".into();
    v["packs"][0]["docs"][0]["file"] = "../x".into();
    v["packs"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({"id": "..", "version": "1"}));
    std::fs::write(&path, serde_json::to_vec(&v).unwrap()).unwrap();
    let list = store.list();
    assert_eq!(list.len(), 1);
    assert!(list[0].sounds.is_empty());
    assert_eq!(list[0].docs.len(), 1);
    assert!(
        store
            .sound("example.night-flight", "../../../secret")
            .is_err()
    );
}

#[test]
fn a_changed_look_on_disk_is_not_handed_over() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::new(tmp.path().join("packs"));
    let p = store.install(&contents(), PackOrigin::File, false).unwrap();
    let d = p.docs.iter().find(|d| d.kind == PackKind::Look).unwrap();
    let f = store
        .root()
        .join("example.night-flight/1.0.0/looks/dim-red.json");
    let mut perm = std::fs::metadata(&f).unwrap().permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    perm.set_readonly(false);
    std::fs::set_permissions(&f, perm).unwrap();
    std::fs::write(&f, br#"{"name":"Swapped"}"#).unwrap();
    assert!(
        store
            .doc_text(&p, d)
            .unwrap_err()
            .contains("changed on disk")
    );
}

#[cfg(unix)]
#[test]
fn a_dev_file_swapped_for_a_link_between_listing_and_reading_is_refused() {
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
    let target = tmp.path().join("outside.json");
    std::fs::write(&target, b"{\"secret\":1}").unwrap();
    std::fs::remove_file(root.join("looks/dim-red.json")).unwrap();
    std::os::unix::fs::symlink(&target, root.join("looks/dim-red.json")).unwrap();
    assert!(
        r.read(i, JSON_MAX)
            .unwrap_err()
            .contains("changed while it was read")
    );
    // A file that grew past its cap after listing: the read stops one byte past it.
    std::fs::remove_file(root.join("looks/dim-red.json")).unwrap();
    std::fs::write(root.join("looks/dim-red.json"), look()).unwrap();
    let mut r = FolderReader::open(&root).unwrap();
    std::fs::write(root.join("looks/dim-red.json"), vec![b' '; 300]).unwrap();
    assert_eq!(r.read(i, 100).unwrap().len(), 101);
}

#[test]
fn installs_racing_on_one_store_leave_one_consistent_entry() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("packs");
    let mut versions = Vec::new();
    for v in ["1.0.0", "1.1.0", "1.2.0", "1.3.0"] {
        let mut files = good_files();
        let mut m: serde_json::Value = serde_json::from_slice(&files[0].1).unwrap();
        m["pack_version"] = v.into();
        files[0].1 = serde_json::to_vec(&m).unwrap();
        versions.push(read_bytes(zip_of(&files), None).unwrap());
    }
    let handles: Vec<_> = versions
        .into_iter()
        .map(|c| {
            let root = root.clone();
            std::thread::spawn(move || Store::new(root).install(&c, PackOrigin::File, true).is_ok())
        })
        .collect();
    let ok = handles
        .into_iter()
        .filter(|_| true)
        .map(|h| h.join().unwrap())
        .filter(|ok| *ok)
        .count();
    assert_eq!(ok, 4);
    let store = Store::new(root.clone());
    let list = store.list();
    assert_eq!(list.len(), 1);
    // Exactly the installed version's folder is left, and no staging or trash folder.
    let vers: Vec<String> = std::fs::read_dir(root.join("example.night-flight"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(vers, vec![list[0].version.clone()]);
    let stray = std::fs::read_dir(&root)
        .unwrap()
        .filter(|e| {
            e.as_ref()
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with('.')
        })
        .count();
    assert_eq!(stray, 0);
    assert!(
        store
            .sound("example.night-flight", "missile_locked")
            .is_ok()
    );
}

#[test]
fn the_sound_index_has_only_packs_with_sounds_on() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::new(tmp.path().join("packs"));
    store.install(&contents(), PackOrigin::File, false).unwrap();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/assets/voice/sedona");
    let (sedona, _) = read_path(&dir).unwrap();
    store.install(&sedona, PackOrigin::Folder, false).unwrap();
    let idx = store.sound_index();
    assert!(idx.has_sound("example.night-flight", "missile_locked"));
    assert!(!idx.is_voice("example.night-flight"));
    assert!(idx.is_voice("sedona"));
    assert!(idx.packs["sedona"].sounds.contains_key("missile_locked"));
    store
        .set_kind("example.night-flight", PackKind::Sounds, false)
        .unwrap();
    assert!(
        !store
            .sound_index()
            .packs
            .contains_key("example.night-flight")
    );
}

#[test]
fn diagnostics_name_ids_versions_and_kinds_only() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::new(tmp.path().join("packs"));
    let mut files = good_files();
    let mut m: serde_json::Value = serde_json::from_slice(&files[0].1).unwrap();
    m["name"] = "Pilot42's pack".into();
    m["author"] = "SECRET_HANDLE".into();
    m["about"] = "Made at C:/Users/secret".into();
    files[0].1 = serde_json::to_vec(&m).unwrap();
    store
        .install(
            &read_bytes(zip_of(&files), None).unwrap(),
            PackOrigin::File,
            false,
        )
        .unwrap();
    std::fs::create_dir_all(store.root().join("dev/SECRET_FOLDER")).unwrap();
    let text = store.diagnostics().join("\n");
    assert_eq!(
        text,
        "example.night-flight 1.0.0 (sounds, look, panel)\n1 local pack folder(s) in packs/dev"
    );
    for secret in [
        "Pilot42",
        "SECRET",
        "Users",
        "Dim red",
        tmp.path().to_str().unwrap(),
    ] {
        assert!(!text.contains(secret), "{secret}");
    }
}

/// A whole screen as the designer shares one.
fn screen() -> Vec<u8> {
    include_bytes!("../../../../fixtures/pack-sample/mfds/night-desk.json").to_vec()
}

fn screens_only(needs: &str) -> Vec<(String, Vec<u8>)> {
    let mut m: serde_json::Value = serde_json::from_slice(&manifest(&["mfd", "gauges"])).unwrap();
    m["needs_app"] = needs.into();
    vec![
        ("pack.json".into(), serde_json::to_vec(&m).unwrap()),
        ("mfds/night-desk.json".into(), screen()),
    ]
}

#[test]
fn a_pack_with_only_screens_installs_and_an_unknown_kind_beside_them_stays_out() {
    let t = tempfile::tempdir().unwrap();
    let s = Store::new(t.path().join("packs"));
    let c = read_bytes(zip_of(&screens_only("1.0.0")), None).unwrap();
    assert_eq!(c.kinds, [PackKind::Mfd]);
    assert_eq!(c.unknown_kinds, ["gauges"]);
    assert_eq!(c.docs[0].0.name, "Night desk");
    s.install(&c, PackOrigin::File, false).unwrap();
    let p = s.get(&c.info.id).unwrap();
    let id = p.docs[0].id.clone().unwrap();
    assert_eq!(id.len(), 16);
    // Its own switch, and its place in the pack's folder.
    assert_eq!(p.kinds_on, [PackKind::Mfd]);
    assert_eq!(
        std::fs::read(s.root().join(&c.info.id).join("1.0.0/mfds/night-desk.json")).unwrap(),
        screen()
    );
    s.set_kind(&c.info.id, PackKind::Mfd, false)
        .unwrap()
        .unwrap();
    assert!(s.get(&c.info.id).unwrap().kinds_on.is_empty());
}

#[test]
fn a_pack_for_a_newer_app_is_refused_by_the_version_it_is_read_with() {
    let read_with = |needs: &str, app: &str| {
        read::read_for(
            unpack(&mut fake(&screens_only(needs))).unwrap(),
            None,
            String::new(),
            app,
        )
    };
    assert!(read_with("2.0.0", "2.0.0").is_ok());
    assert!(read_with("2.0.0", "2.0.0-alpha.1").is_ok());
    assert!(read_with("2.0.0", "2.1.3").is_ok());
    assert_eq!(
        read_with("2.0.0", "1.13.0").unwrap_err(),
        "This pack needs StarOrg Codex 2.0.0 or newer; this is 1.13.0."
    );
    assert!(
        manifest::app_numbers()
            .split('.')
            .all(|n| n.parse::<u64>().is_ok())
    );
}

/// The packs of the community designs repository, built by its own script into the folder
/// `CODEX_DESIGN_PACKS`: `cargo test --lib design_repository -- --ignored`.
#[test]
#[ignore = "needs CODEX_DESIGN_PACKS, a folder of .codexpack files"]
fn design_repository_packs_are_accepted_by_2_0_and_refused_by_1_13() {
    let dir = std::env::var_os("CODEX_DESIGN_PACKS").expect("CODEX_DESIGN_PACKS");
    let mut n = 0;
    for e in std::fs::read_dir(dir).unwrap() {
        let path = e.unwrap().path();
        if path.extension().is_none_or(|x| x != "codexpack") {
            continue;
        }
        n += 1;
        let files = || {
            let (mut r, _) = archive::open_file(&path).unwrap();
            unpack(&mut r).unwrap()
        };
        let c = read::read_for(files(), None, String::new(), "2.0.0").unwrap();
        println!(
            "{} {}: {:?}, {} docs, skipped {:?}, unknown {:?}",
            c.info.id,
            c.info.pack_version,
            c.kinds,
            c.docs.len(),
            c.skipped,
            c.unknown_kinds
        );
        assert!(c.skipped.is_empty() && c.unknown_kinds.is_empty());
        let e = read::read_for(files(), None, String::new(), "1.13.0").unwrap_err();
        assert!(
            e.contains("needs StarOrg Codex 2.0.0 or newer; this is 1.13.0"),
            "{e}"
        );
    }
    assert!(n > 0);
}
