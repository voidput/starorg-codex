//! Temp folders and made-up files only.

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::files::{Patience, Read, ReadFile, USER_CFG, read, valid_path};
use super::restore::{Change, Refusal, Restore, Restored, Target, compare};
use super::store::{self, About, Copy, FileRecord, Manifest, Saved};
use super::*;

const NOW: u64 = 1_800_000_000;
const DAY: u64 = 86_400;
const QUICK: Patience = Patience(Duration::ZERO);
const MAPS: &str = "user/client/0/Profiles/default/actionmaps.xml";

struct Game {
    _t: tempfile::TempDir,
    base: PathBuf,
    root: PathBuf,
    /// The app's copies.
    copies: PathBuf,
}

fn put(at: &Path, text: &str) {
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    std::fs::write(at, text).unwrap();
}

fn text(at: &Path) -> String {
    std::fs::read_to_string(at).unwrap()
}

fn game() -> Game {
    let t = tempfile::tempdir().unwrap();
    let base = std::fs::canonicalize(t.path()).unwrap();
    let root = base.join("StarCitizen");
    for ch in ["LIVE", "PTU"] {
        let d = root.join(ch);
        put(&d.join(MAPS), &format!("maps {ch}"));
        put(&d.join("user/client/0/game.cfg"), "cfg");
        put(&d.join("USER.cfg"), "r_Example = 1");
    }
    Game {
        copies: base.join("app/copies"),
        root,
        base,
        _t: t,
    }
}

impl Game {
    fn channels(&self) -> Vec<ChannelDir> {
        ["LIVE", "PTU"]
            .map(|n| ChannelDir {
                name: n.into(),
                dir: self.root.join(n),
            })
            .to_vec()
    }

    fn set(&self, key: &str) -> Set {
        sets(&self.channels())
            .into_iter()
            .find(|s| s.key == key)
            .unwrap()
    }

    fn save_at(&self, key: &str, reason: Reason, now: u64) -> Saved {
        let set = self.set(key);
        store::save(&self.copies, &about(&set, reason, now), &read(&set, QUICK)).unwrap()
    }

    fn save(&self, key: &str) -> Copy {
        match self.save_at(key, Reason::Manual, NOW) {
            Saved::New(c) | Saved::Same(c) => c,
            Saved::Nothing => panic!("no copy"),
        }
    }

    fn target(&self, channel: &str) -> Target {
        Target::new(&self.root, &self.channels(), channel).unwrap()
    }

    fn restore(
        &self,
        copy: &Copy,
        into: &str,
        files: Option<&[String]>,
    ) -> Result<Restored, Refusal> {
        let stamp = compare(&self.target(into), copy, QUICK)?.stamp;
        self.restore_shown(copy, into, files, &stamp, &|| false)
    }

    fn restore_shown(
        &self,
        copy: &Copy,
        into: &str,
        files: Option<&[String]>,
        stamp: &str,
        running: &dyn Fn() -> bool,
    ) -> Result<Restored, Refusal> {
        Restore {
            target: &self.target(into),
            copy,
            files,
            stamp,
            root: &self.copies,
            now: NOW + 100,
            app_version: "0.0.0-test",
            build: None,
            patience: QUICK,
            running,
        }
        .run()
    }

    fn maps(&self, channel: &str) -> PathBuf {
        self.root.join(channel).join(MAPS)
    }
}

fn about(set: &Set, reason: Reason, now: u64) -> About {
    About {
        set: set.key.clone(),
        channels: set.channels.clone(),
        reason,
        now,
        app_version: "0.0.0-test".into(),
        build: None,
    }
}

fn paths(r: &Read) -> Vec<&str> {
    r.files.iter().map(|f| f.path.as_str()).collect()
}

fn one_file(path: &str, body: &str) -> Read {
    Read {
        files: vec![ReadFile {
            path: path.into(),
            bytes: body.into(),
            sha256: starorg_core::fsutil::sha256_hex(body.as_bytes()),
        }],
        ..Read::default()
    }
}

// --- what is copied -------------------------------------------------------------------------

#[test]
fn copies_the_settings_and_never_the_left_out_folders() {
    let g = game();
    let user = g.root.join("LIVE/user");
    for p in [
        "client/0/customcharacters/Example.chf",
        "client/0/controls/mappings/layout_example.xml",
        "client/0/CombatRecordings/one.bin",
        "client/0/autoperfcaptures/two.bin",
        "accounts/three",
        "rsilauncher/launcher store.json",
        "client/0/.game.cfg.tmp-1-2-abc",
    ] {
        put(&user.join(p), "x");
    }
    put(&g.root.join("LIVE/Game.log"), "x");
    let r = read(&g.set("LIVE"), QUICK);
    assert_eq!(
        paths(&r),
        [
            "USER.cfg",
            MAPS,
            "user/client/0/controls/mappings/layout_example.xml",
            "user/client/0/customcharacters/Example.chf",
            "user/client/0/game.cfg",
        ]
    );
    assert_eq!((r.too_large, r.unread, r.changing), (0, 0, false));
}

/// Files the game holds open cost one wait per read, not one each, while the lock is held.
#[cfg(unix)]
#[test]
fn unreadable_files_share_one_wait_and_are_counted() {
    use std::os::unix::fs::PermissionsExt;
    let g = game();
    let user = g.root.join("LIVE/user/client/0");
    let held: Vec<PathBuf> = (0..4).map(|i| user.join(format!("held{i}.cfg"))).collect();
    for p in &held {
        put(p, "x");
        std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o000)).unwrap();
    }
    if std::fs::read(&held[0]).is_ok() {
        return; // root reads anything: nothing to test
    }
    let wait = Duration::from_millis(300);
    let t = std::time::Instant::now();
    let r = read(&g.set("LIVE"), Patience(wait));
    let took = t.elapsed();
    for p in &held {
        std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o644)).unwrap();
    }
    assert!(took >= wait && took < wait * 2, "{took:?}");
    assert_eq!(r.unread, 4);
    assert!(paths(&r).contains(&MAPS), "the others are copied");
    // Two sets of one run share the wait.
    for p in &held {
        std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o000)).unwrap();
    }
    let ptu = g.root.join("PTU/user/client/0/held.cfg");
    put(&ptu, "x");
    std::fs::set_permissions(&ptu, std::fs::Permissions::from_mode(0o000)).unwrap();
    let mut one = super::files::Wait::new(Patience(wait));
    let t = std::time::Instant::now();
    let a = super::files::read_in(&g.set("LIVE"), &mut one);
    let b = super::files::read_in(&g.set("PTU"), &mut one);
    let took = t.elapsed();
    for p in held.iter().chain([&ptu]) {
        std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o644)).unwrap();
    }
    assert!(took >= wait && took < wait * 2, "{took:?}");
    assert_eq!((a.unread, b.unread), (4, 1));
    // Nothing held: no wait at all.
    let t = std::time::Instant::now();
    let r = read(&g.set("LIVE"), Patience(Duration::from_secs(5)));
    assert!(t.elapsed() < Duration::from_secs(2));
    assert_eq!(r.unread, 0);
}

#[test]
fn a_large_file_is_left_out_and_counted() {
    let g = game();
    let big = g.root.join("LIVE/user/client/0/dump.bin");
    std::fs::File::create(&big)
        .unwrap()
        .set_len(files::MAX_FILE + 1)
        .unwrap();
    let r = read(&g.set("LIVE"), QUICK);
    assert_eq!(r.too_large, 1);
    let Saved::New(c) = g.save_at("LIVE", Reason::App, NOW) else {
        panic!()
    };
    assert_eq!(c.manifest.left_out, 1);
}

#[test]
fn paths_of_a_copy_stay_below_user() {
    for ok in [MAPS, "USER.cfg", "user/a b.xml"] {
        assert!(valid_path(ok), "{ok}");
    }
    for bad in [
        "",
        "user",
        "user/",
        "user/../x",
        "user/a//b",
        "user/./b",
        "/etc/passwd",
        "Data.p4k",
        "user/a\\..\\b",
        "user/c:x",
        "user/accounts/x",
        "user/client/0/CombatRecordings/x",
        "user/a\nb",
    ] {
        assert!(!valid_path(bad), "{bad:?}");
    }
}

#[cfg(unix)]
#[test]
fn a_shared_user_folder_is_copied_once_under_its_own_name() {
    let g = game();
    let shared = g.base.join("shared-user");
    std::fs::rename(g.root.join("LIVE/user"), &shared).unwrap();
    std::fs::remove_dir_all(g.root.join("PTU/user")).unwrap();
    for ch in ["LIVE", "PTU"] {
        std::os::unix::fs::symlink(&shared, g.root.join(ch).join("user")).unwrap();
    }
    let all = sets(&g.channels());
    let keys: Vec<(&str, usize)> = all
        .iter()
        .map(|s| (s.key.as_str(), s.channels.len()))
        .collect();
    assert_eq!(keys, [("shared", 2), ("LIVE", 1), ("PTU", 1)]);
    assert_eq!(
        paths(&read(&all[0], QUICK)),
        [MAPS, "user/client/0/game.cfg"]
    );
    assert_eq!(paths(&read(&all[1], QUICK)), ["USER.cfg"]);

    // Put back into one of them: allowed although the folder is outside of the install, and
    // the copy from before holds the channel's whole view.
    let c = g.save("shared");
    put(
        &shared.join("client/0/Profiles/default/actionmaps.xml"),
        "new",
    );
    let t = g.target("PTU");
    assert_eq!(t.with.len(), 2, "LIVE's files too");
    let r = g.restore(&c, "PTU", None).unwrap();
    assert_eq!(r.written, [MAPS]);
    assert_eq!(text(&g.maps("LIVE")), "maps LIVE");
    let before = r.before.unwrap();
    assert_eq!(before.manifest.set, "PTU");
    assert_eq!(before.read(MAPS).unwrap(), b"new");
    assert!(before.find("USER.cfg").is_some());
    assert_eq!(
        before.manifest.channels,
        ["PTU", "LIVE"],
        "LIVE's files too"
    );
    // PTU's own next copy (its USER.cfg alone) is compared only on what both hold: nothing.
    let next = g.save("PTU");
    assert_eq!(next.manifest.files.len(), 1);
    assert!(store::changed(Some(&before), &next).is_empty());
    // One taken by 2.2 names PTU alone.
    let mut old = before.clone();
    old.manifest.channels = vec!["PTU".into()];
    old.manifest.app_version = "2.2.0".into();
    assert!(store::changed(Some(&old), &next).is_empty());
    assert!(store::changed(Some(&next), &old).is_empty());
    // The link is still a link.
    assert!(g.root.join("PTU/user").is_symlink());
}

#[cfg(unix)]
#[test]
fn a_link_loop_and_a_link_into_a_left_out_folder_are_not_followed() {
    let g = game();
    let user = g.root.join("LIVE/user");
    std::os::unix::fs::symlink(&user, user.join("client/loop")).unwrap();
    put(&g.base.join("accounts/secret"), "x");
    std::os::unix::fs::symlink(g.base.join("accounts"), user.join("client/other")).unwrap();
    std::os::unix::fs::symlink(g.base.join("accounts/secret"), user.join("client/one")).unwrap();
    let r = read(&g.set("LIVE"), QUICK);
    assert_eq!(paths(&r), ["USER.cfg", MAPS, "user/client/0/game.cfg"]);
}

// --- the copies on disk ---------------------------------------------------------------------

/// A channel with its own `user/` and no `USER.cfg`: a `USER.cfg` added or deleted after a copy taken
/// before a restore is listed as changed.
#[test]
fn after_a_copy_before_a_restore_an_added_or_deleted_file_is_listed() {
    let g = game();
    let cfg = g.root.join("LIVE/USER.cfg");
    std::fs::remove_file(&cfg).unwrap();
    let new_at = |now| match g.save_at("LIVE", Reason::Manual, now) {
        Saved::New(c) => c,
        _ => panic!("no new copy"),
    };
    let first = new_at(NOW);
    put(&g.maps("LIVE"), "new");
    let before = g.restore(&first, "LIVE", None).unwrap().before.unwrap();
    assert!(before.find(USER_CFG).is_none());
    put(&cfg, "r_Example = 2");
    let added = new_at(NOW + 200);
    assert!(store::changed(Some(&before), &added).contains(&USER_CFG.to_string()));
    put(&g.maps("LIVE"), "newer");
    let before = g.restore(&added, "LIVE", None).unwrap().before.unwrap();
    assert!(before.find(USER_CFG).is_some());
    std::fs::remove_file(&cfg).unwrap();
    let deleted = new_at(NOW + 300);
    assert!(store::changed(Some(&before), &deleted).contains(&USER_CFG.to_string()));
}

#[test]
fn an_unchanged_copy_moves_the_time_and_a_change_makes_a_new_one() {
    let g = game();
    let Saved::New(first) = g.save_at("LIVE", Reason::App, NOW) else {
        panic!()
    };
    let Saved::Same(again) = g.save_at("LIVE", Reason::Exit, NOW + DAY) else {
        panic!()
    };
    assert_eq!(again.id, first.id);
    assert_eq!(
        (again.manifest.taken_at, again.manifest.time),
        (NOW, NOW + DAY)
    );
    put(&g.maps("LIVE"), "changed");
    let Saved::New(second) = g.save_at("LIVE", Reason::Exit, NOW + 2 * DAY) else {
        panic!()
    };
    let all = store::list(&g.copies, "LIVE");
    assert_eq!(all.len(), 2);
    assert_eq!(all[1].id, second.id);
    assert_eq!(store::changed(Some(&all[0]), &all[1]), [MAPS]);
    assert!(store::changed(None, &all[0]).is_empty());
}

#[test]
fn no_files_make_no_copy() {
    let g = game();
    std::fs::remove_dir_all(g.root.join("PTU/user")).unwrap();
    std::fs::remove_file(g.root.join("PTU/USER.cfg")).unwrap();
    assert_eq!(g.save_at("PTU", Reason::Exit, NOW), Saved::Nothing);
    assert!(store::list(&g.copies, "PTU").is_empty());
}

#[test]
fn half_a_copy_is_never_listed_and_is_cleaned_up() {
    let g = game();
    let c = g.save("LIVE");
    let half = g.copies.join("LIVE/.20270101-000000-app.tmp-1");
    put(&half.join("files/USER.cfg"), "x");
    // A copy without its list, and one that names a path outside.
    put(
        &g.copies.join("LIVE/20270101-000000-app/files/USER.cfg"),
        "x",
    );
    let mut bad = c.manifest.clone();
    bad.files[0].path = "user/../../x".into();
    let at = g.copies.join("LIVE/20270102-000000-app");
    std::fs::create_dir_all(&at).unwrap();
    starorg_core::fsutil::write_json(&at.join("copy.json"), &bad).unwrap();
    assert_eq!(store::list(&g.copies, "LIVE").len(), 1);
    store::clean(&g.copies, "LIVE");
    assert!(!half.exists());
    assert!(c.dir.exists());
}

fn fake_copy(id: &str, reason: Reason, time: u64) -> Copy {
    Copy {
        id: id.into(),
        dir: PathBuf::new(),
        manifest: Manifest {
            schema: 1,
            set: "LIVE".into(),
            channels: vec!["LIVE".into()],
            reason,
            taken_at: time,
            time,
            app_version: String::new(),
            build: None,
            left_out: 0,
            while_writing: false,
            files: vec![FileRecord {
                path: "USER.cfg".into(),
                size: 0,
                sha256: String::new(),
            }],
        },
    }
}

#[test]
fn keeps_the_newest_one_per_day_and_a_month_of_undos() {
    let start = (NOW / DAY) * DAY;
    let mut all = Vec::new();
    // Two a day for 40 days, then 25 today.
    for d in (1..=40u64).rev() {
        for n in 0..2 {
            all.push(fake_copy(
                &format!("d{d}-{n}"),
                Reason::Exit,
                start - d * DAY + n * 60,
            ));
        }
    }
    for n in 0..25 {
        all.push(fake_copy(&format!("t{n}"), Reason::Start, start + n * 60));
    }
    all.push(fake_copy("undo", Reason::BeforeRestore, start - 29 * DAY));
    all.push(fake_copy("old", Reason::BeforeRestore, start - 32 * DAY));
    all.sort_by_key(|c| c.manifest.time);
    let kept = store::keep(&all, start + 3600);
    // The newest 20 are today's; 13 days before today have one each, the later of the two.
    assert_eq!(kept.len(), 20 + 13 + 1);
    assert!(kept.contains("t24") && kept.contains("t5") && !kept.contains("t4"));
    assert!(kept.contains("d1-1") && !kept.contains("d1-0"));
    assert!(kept.contains("d13-1") && !kept.contains("d14-1"));
    assert!(kept.contains("undo") && !kept.contains("old"));
}

#[test]
fn a_deleted_copy_takes_only_its_own_files() {
    let g = game();
    let c = g.save("LIVE");
    let foreign = c.dir.join("files/user/client/notes.txt");
    put(&foreign, "mine");
    store::remove(&c).unwrap();
    assert!(store::list(&g.copies, "LIVE").is_empty());
    assert_eq!(text(&foreign), "mine");
    assert!(!c.dir.join("files/USER.cfg").exists());
    std::fs::remove_dir_all(&c.dir).unwrap();
    let c = g.save("LIVE");
    store::remove(&c).unwrap();
    assert!(!c.dir.exists(), "nothing left of it");
}

#[cfg(unix)]
#[test]
fn deleting_never_goes_through_a_link() {
    let g = game();
    let c = g.save("LIVE");
    let out = g.base.join("elsewhere");
    let user = c.dir.join("files/user");
    std::fs::rename(&user, &out).unwrap();
    std::os::unix::fs::symlink(&out, &user).unwrap();
    store::remove(&c).unwrap();
    assert!(out.join("client/0/game.cfg").exists());
}

#[test]
fn a_second_folder_gets_the_same_copy_and_its_new_time() {
    let g = game();
    let c = g.save("LIVE");
    let there = g.base.join("Sync/PC/install");
    store::mirror(&there, &c).unwrap();
    let l = store::list(&there, "LIVE");
    assert_eq!(l.len(), 1);
    assert_eq!(l[0].read(MAPS).unwrap(), b"maps LIVE");
    let Saved::Same(c) = g.save_at("LIVE", Reason::Exit, NOW + 50) else {
        panic!()
    };
    store::mirror(&there, &c).unwrap();
    assert_eq!(store::list(&there, "LIVE")[0].manifest.time, NOW + 50);
    // A file is where the folder should be: an error, not a panic, and nothing is replaced.
    put(&g.base.join("file"), "x");
    assert!(store::mirror(&g.base.join("file"), &c).is_err());
    assert_eq!(text(&g.base.join("file")), "x");
}

// --- a restore ------------------------------------------------------------------------------

#[test]
fn puts_back_what_changed_after_a_copy_and_leaves_the_rest() {
    let g = game();
    let c = g.save("LIVE");
    put(&g.maps("LIVE"), "new binds");
    std::fs::remove_file(g.root.join("LIVE/user/client/0/game.cfg")).unwrap();
    let extra = g.root.join("LIVE/user/client/0/later.xml");
    put(&extra, "later");
    let seen = compare(&g.target("LIVE"), &c, QUICK).unwrap();
    let of = |p: &str| seen.lines.iter().find(|l| l.path == p).unwrap();
    assert_eq!(of(MAPS).change, Change::Replaced);
    assert!(of(MAPS).now_time.is_some());
    assert_eq!(of("user/client/0/game.cfg").change, Change::Added);
    assert_eq!(of("USER.cfg").change, Change::Same);
    assert_eq!(seen.extra, 1);

    let r = g.restore(&c, "LIVE", None).unwrap();
    assert_eq!(r.written, [MAPS, "user/client/0/game.cfg"]);
    assert_eq!(r.same, 1);
    assert_eq!(text(&g.maps("LIVE")), "maps LIVE");
    assert_eq!(text(&extra), "later");
    // Undo: the copy from before is one like any other.
    let before = r.before.unwrap();
    assert_eq!(before.manifest.reason, Reason::BeforeRestore);
    g.restore(&before, "LIVE", None).unwrap();
    assert_eq!(text(&g.maps("LIVE")), "new binds");
    // No half-written file stays.
    let left = std::fs::read_dir(g.maps("LIVE").parent().unwrap())
        .unwrap()
        .count();
    assert_eq!(left, 1);
}

#[test]
fn chosen_files_only_and_only_files_of_the_copy() {
    let g = game();
    let c = g.save("LIVE");
    put(&g.maps("LIVE"), "new");
    put(&g.root.join("LIVE/USER.cfg"), "new");
    let one = [MAPS.to_string()];
    assert_eq!(g.restore(&c, "LIVE", Some(&one)).unwrap().written, one);
    assert_eq!(text(&g.root.join("LIVE/USER.cfg")), "new");
    for bad in ["user/client/0/other.xml", "../x", "Data.p4k"] {
        assert_eq!(
            g.restore(&c, "LIVE", Some(&[bad.to_string()])),
            Err(Refusal::NotInCopy)
        );
    }
    assert_eq!(g.restore(&c, "LIVE", Some(&[])), Err(Refusal::NotInCopy));
}

#[test]
fn nothing_to_change_makes_no_copy() {
    let g = game();
    let c = g.save("LIVE");
    let r = g.restore(&c, "LIVE", None).unwrap();
    assert!(r.written.is_empty() && r.before.is_none());
    assert_eq!(store::list(&g.copies, "LIVE").len(), 1);
}

#[test]
fn refused_while_the_game_runs_also_when_it_starts_in_between() {
    let g = game();
    let c = g.save("LIVE");
    put(&g.maps("LIVE"), "new");
    let stamp = compare(&g.target("LIVE"), &c, QUICK).unwrap().stamp;
    assert_eq!(
        g.restore_shown(&c, "LIVE", None, &stamp, &|| true),
        Err(Refusal::GameRunning)
    );
    assert_eq!(store::list(&g.copies, "LIVE").len(), 1);
    let asked = Cell::new(0);
    let later = || {
        asked.set(asked.get() + 1);
        asked.get() > 1
    };
    assert_eq!(
        g.restore_shown(&c, "LIVE", None, &stamp, &later),
        Err(Refusal::GameRunning)
    );
    assert_eq!(text(&g.maps("LIVE")), "new");
}

#[test]
fn files_that_changed_since_they_were_shown_are_not_overwritten() {
    let g = game();
    let c = g.save("LIVE");
    put(&g.maps("LIVE"), "new");
    let stamp = compare(&g.target("LIVE"), &c, QUICK).unwrap().stamp;
    put(&g.maps("LIVE"), "newer");
    assert_eq!(
        g.restore_shown(&c, "LIVE", None, &stamp, &|| false),
        Err(Refusal::Stale)
    );
    assert_eq!(text(&g.maps("LIVE")), "newer");
}

#[test]
fn a_damaged_copy_changes_nothing() {
    let g = game();
    let c = g.save("LIVE");
    put(&g.maps("LIVE"), "new");
    put(&g.root.join("LIVE/USER.cfg"), "new");
    put(&c.dir.join("files").join(MAPS), "other bytes");
    assert_eq!(g.restore(&c, "LIVE", None), Err(Refusal::Damaged));
    assert_eq!(text(&g.root.join("LIVE/USER.cfg")), "new");
}

#[test]
fn no_copy_before_means_no_restore() {
    let g = game();
    let c = g.save("LIVE");
    put(&g.maps("LIVE"), "new");
    // The copies' folder cannot be written: a file has its name.
    let stamp = compare(&g.target("LIVE"), &c, QUICK).unwrap().stamp;
    let blocked = g.base.join("blocked");
    put(&blocked, "x");
    let r = Restore {
        target: &g.target("LIVE"),
        copy: &c,
        files: None,
        stamp: &stamp,
        root: &blocked,
        now: NOW,
        app_version: "",
        build: None,
        patience: QUICK,
        running: &|| false,
    }
    .run();
    assert_eq!(r, Err(Refusal::NoCopyBefore));
    assert_eq!(text(&g.maps("LIVE")), "new");
}

#[test]
fn goes_into_another_channel_with_its_own_copy_before() {
    let g = game();
    let c = g.save("LIVE");
    let r = g.restore(&c, "PTU", Some(&[MAPS.to_string()])).unwrap();
    assert_eq!(text(&g.maps("PTU")), "maps LIVE");
    let before = r.before.unwrap();
    assert_eq!(before.manifest.set, "PTU");
    assert_eq!(before.read(MAPS).unwrap(), b"maps PTU");
    assert!(Target::new(&g.root, &g.channels(), "OTHER").is_none());
}

#[test]
fn folders_in_another_spelling_get_the_files() {
    let g = game();
    let c = g.save("LIVE");
    std::fs::remove_dir_all(g.root.join("PTU/user")).unwrap();
    let there = g
        .root
        .join("PTU/USER/Client/0/Profiles/Default/ActionMaps.xml");
    put(&there, "maps PTU");
    let r = g.restore(&c, "PTU", None).unwrap();
    assert_eq!(text(&there), "maps LIVE");
    assert!(r.before.unwrap().find(MAPS).is_some());
}

#[cfg(unix)]
#[test]
fn a_link_out_of_the_game_folder_is_refused() {
    let g = game();
    let c = g.save("LIVE");
    let out = g.base.join("outside.xml");
    put(&out, "outside");
    std::fs::remove_file(g.maps("LIVE")).unwrap();
    std::os::unix::fs::symlink(&out, g.maps("LIVE")).unwrap();
    assert_eq!(g.restore(&c, "LIVE", None), Err(Refusal::Link));
    assert_eq!(text(&out), "outside");
    // A link to nothing as well: a write would make the file out there.
    std::fs::remove_file(&out).unwrap();
    assert_eq!(g.restore(&c, "LIVE", None), Err(Refusal::Link));
    assert!(!out.exists());
    // One user/ of one channel on another drive (a link): its own folder, restored into.
    std::fs::remove_file(g.maps("LIVE")).unwrap();
    std::fs::rename(g.root.join("LIVE/user"), g.base.join("moved")).unwrap();
    std::os::unix::fs::symlink(g.base.join("moved"), g.root.join("LIVE/user")).unwrap();
    g.restore(&c, "LIVE", None).unwrap();
    assert_eq!(text(&g.base.join("moved").join(&MAPS[5..])), "maps LIVE");
    // A link inside it that leads elsewhere is still refused.
    let moved_maps = g.base.join("moved").join(&MAPS[5..]);
    std::fs::remove_file(&moved_maps).unwrap();
    put(&out, "outside");
    std::os::unix::fs::symlink(&out, &moved_maps).unwrap();
    assert_eq!(g.restore(&c, "LIVE", None), Err(Refusal::Link));
    assert_eq!(text(&out), "outside");
    std::fs::remove_file(&moved_maps).unwrap();
    // Inside the install a link is followed, and stays one.
    std::fs::remove_file(g.root.join("LIVE/user")).unwrap();
    std::fs::rename(g.base.join("moved"), g.root.join("kept-user")).unwrap();
    std::os::unix::fs::symlink(g.root.join("kept-user"), g.root.join("LIVE/user")).unwrap();
    g.restore(&c, "LIVE", None).unwrap();
    assert_eq!(text(&g.maps("LIVE")), "maps LIVE");
    assert!(g.root.join("LIVE/user").is_symlink());
}

#[cfg(unix)]
#[test]
fn a_write_that_fails_puts_the_others_back() {
    use std::os::unix::fs::PermissionsExt;
    let g = game();
    let c = g.save("LIVE");
    put(&g.root.join("LIVE/USER.cfg"), "new cfg");
    put(&g.maps("LIVE"), "new");
    let dir = g.maps("LIVE").parent().unwrap().to_path_buf();
    let mode = |m| std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(m)).unwrap();
    mode(0o555);
    if std::fs::write(dir.join("probe"), b"").is_ok() {
        // Run as root: rights do not stop a write.
        return;
    }
    let r = g.restore(&c, "LIVE", None);
    mode(0o755);
    assert_eq!(r, Err(Refusal::Write(Some("actionmaps.xml"))));
    assert_eq!(text(&g.root.join("LIVE/USER.cfg")), "new cfg");
    assert_eq!(text(&g.maps("LIVE")), "new");
}

/// Nothing was in place before, so there is no copy to point to: a file that cannot be taken away
/// again is said to be left.
#[test]
fn a_file_left_behind_without_a_copy_before_is_said() {
    let t = tempfile::tempdir().unwrap();
    let step = |name: &str| restore::Step {
        real: t.path().join(name),
        spelled: name.into(),
        path: name.into(),
        bytes: b"new".to_vec(),
        now: None,
    };
    // A folder with something in it cannot be removed as a file.
    put(&t.path().join("USER.cfg/x"), "x");
    let failed = step(MAPS);
    let left = restore::undo(&[step("USER.cfg")], &failed, None);
    assert_eq!(left, Refusal::Half { before: None });
    put(&t.path().join("a"), "new");
    let undone = restore::undo(&[step("a"), step("absent")], &failed, None);
    assert_eq!(undone, Refusal::Write(Some("actionmaps.xml")));
    assert!(!t.path().join("a").exists());
}

// --- words ----------------------------------------------------------------------------------

#[test]
fn a_log_names_only_the_games_fixed_files() {
    let all: Vec<String> = [MAPS, "USER.cfg", "user/client/0/customcharacters/Me.chf"]
        .map(String::from)
        .to_vec();
    assert_eq!(
        names_for_log(&all),
        "USER.cfg, actionmaps.xml and 1 other file"
    );
    assert_eq!(names_for_log(&all[2..]), "1 file");
    assert!(valid_key(&key_of("TECH-PREVIEW")) && valid_key(&key_of("a/../b")));
    assert!(!valid_key("../x") && !valid_key(""));
    assert!(!store::valid_id("../x") && !store::valid_id("") && !store::valid_id(".tmp"));
}

#[test]
fn a_changing_file_is_marked() {
    let g = game();
    let set = g.set("LIVE");
    let mut r = one_file("USER.cfg", "x");
    r.changing = true;
    let Saved::New(c) = store::save(&g.copies, &about(&set, Reason::Start, NOW), &r).unwrap()
    else {
        panic!()
    };
    assert!(store::list(&g.copies, "LIVE")[0].manifest.while_writing);
    assert!(c.manifest.while_writing);
}
