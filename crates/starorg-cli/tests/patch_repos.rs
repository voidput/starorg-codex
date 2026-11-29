//! `patches repos ...` and `patches check` (spec patch-repos, Command line and Tests): the
//! CLI never connects, so a waiting update is put into the store with the core's in-memory
//! transport, as the app would download it.
#![cfg(unix)]

mod common;

use common::*;
use serde_json::Value;
use starorg_core::appdirs::AppDirs;
use starorg_core::source::patch_repo::{self as repo, MemTransport, RepoAddr, RepoTarget};
use std::path::Path;

const URL: &str = "https://github.com/SomeOrg/their-patches.git";
const CANON: &str = "https://github.com/someorg/their-patches";
const KEY: &str = "someorg/their-patches";

fn dirs(f: &Fake) -> AppDirs {
    AppDirs {
        config: f.base.join("home/config/starorg-codex"),
        data: f.base.join("home/data/starorg-codex"),
        cache: f.base.join("home/cache/starorg-codex"),
    }
}

fn config_text(f: &Fake) -> String {
    std::fs::read_to_string(dirs(f).config_toml()).unwrap_or_default()
}

fn manifest(opt_in: &[&str]) -> Vec<u8> {
    format!(
        "schema = 1\nname = \"Their patches\"\ndescription = \"Renames.\"\nopt_in = {opt_in:?}\n"
    )
    .into_bytes()
}

fn patch(id: &str, value: &str, guard: bool) -> Vec<u8> {
    let g = if guard {
        format!("expect_sha256 = \"{}\"\n", "a".repeat(64))
    } else {
        String::new()
    };
    format!(
        "schema = 1\nid = \"{id}\"\ntitle = \"T {id}\"\n[[loc]]\nkey = \"item_NameA\"\nop = \"set\"\nvalue = \"{value}\"\n{g}"
    )
    .into_bytes()
}

/// Download the repo's newest commit into a candidate, as the app's check does.
fn download(f: &Fake, t: &MemTransport) -> repo::CheckResult {
    let target = RepoTarget::added(RepoAddr::parse(CANON).unwrap());
    repo::check_one(&dirs(f), t, &target, None, 1_000, &|| Ok(())).unwrap()
}

#[test]
fn add_records_an_entry_that_is_off_and_not_reviewed() {
    let f = Fake::new();
    let (code, v) = f.json(&["patches", "repos", "add", URL]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["key"], KEY);
    assert_eq!(v["url"], CANON);
    let cfg = config_text(&f);
    assert!(cfg.contains(&format!("url = \"{CANON}\"")), "{cfg}");
    assert!(cfg.contains("enabled = false"), "{cfg}");
    assert!(!dirs(&f).patch_repos_json().exists(), "nothing downloaded");

    let o = f.run(&["patches", "repos", "add", URL]);
    assert_eq!(o.status.code(), Some(1), "a duplicate is refused");
    let o = f.run(&[
        "patches",
        "repos",
        "add",
        "https://github.com/voidput/starorg-codex-patches",
    ]);
    assert_eq!(o.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&o.stderr).contains("official"));
    let o = f.run(&["patches", "repos", "add", "https://gitlab.com/a/b"]);
    assert_eq!(o.status.code(), Some(2), "not a GitHub address");

    let (code, v) = f.json(&["patches", "repos"]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["repos"][0]["key"], "official");
    assert_eq!(v["repos"][0]["published"], true);
    assert_eq!(v["repos"][1]["key"], KEY);
    assert_eq!(v["repos"][1]["enabled"], false);
    assert_eq!(v["repos"][1]["pin"], Value::Null);
    let o = f.run(&["patches", "repos"]);
    let text = String::from_utf8_lossy(&o.stdout);
    assert!(text.contains("nothing downloaded yet"), "{text}");
    assert!(text.contains("not reviewed yet"), "{text}");
}

#[test]
fn enable_without_a_pin_fails_and_the_official_switch_works() {
    let f = Fake::new();
    assert_eq!(
        f.run(&["patches", "repos", "add", URL]).status.code(),
        Some(0)
    );
    let o = f.run(&["patches", "repos", "enable", URL]);
    assert_eq!(o.status.code(), Some(1), "{o:?}");
    assert!(String::from_utf8_lossy(&o.stderr).contains("review it in the app"));
    assert!(config_text(&f).contains("enabled = false"));

    let off = f.run(&[
        "patches",
        "repos",
        "disable",
        "https://github.com/voidput/starorg-codex-patches",
    ]);
    assert_eq!(off.status.code(), Some(0), "{off:?}");
    assert!(config_text(&f).contains("official = false"));
    let on = f.run(&[
        "patches",
        "repos",
        "enable",
        "https://github.com/voidput/starorg-codex-patches",
    ]);
    assert_eq!(on.status.code(), Some(0));
    assert!(!config_text(&f).contains("official ="));

    let o = f.run(&[
        "patches",
        "repos",
        "enable",
        "https://github.com/a/never-added",
    ]);
    assert_eq!(o.status.code(), Some(4));
}

#[test]
fn remove_of_the_official_address_fails_and_remove_drops_the_entry() {
    let f = Fake::new();
    let o = f.run(&[
        "patches",
        "repos",
        "remove",
        "https://github.com/voidput/starorg-codex-patches",
    ]);
    assert_eq!(o.status.code(), Some(1), "{o:?}");
    assert_eq!(
        f.run(&["patches", "repos", "add", URL]).status.code(),
        Some(0)
    );
    let (code, v) = f.json(&["patches", "repos", "remove", CANON]);
    assert_eq!(code, 0, "{v}");
    assert!(!config_text(&f).contains(CANON));
    assert_eq!(
        f.run(&["patches", "repos", "remove", CANON]).status.code(),
        Some(4)
    );
}

#[test]
fn accept_shows_the_review_and_changes_nothing_without_yes() {
    let f = Fake::new();
    assert_eq!(
        f.run(&["patches", "repos", "add", URL]).status.code(),
        Some(0)
    );
    let o = f.run(&["patches", "repos", "accept", URL]);
    assert_eq!(o.status.code(), Some(4), "nothing waiting");

    let t = MemTransport::new();
    t.push(
        "someorg/their-patches",
        77,
        &[
            ("patch-repo.toml", &manifest(&[])),
            ("patches/rename.patch.toml", &patch("rename", "Old", true)),
        ],
    );
    let first = download(&f, &t);
    let repo::CheckResult::Candidate(c1) = first else {
        panic!("{first:?}")
    };
    assert_eq!(
        f.run(&["patches", "repos", "accept", URL, "--yes"])
            .status
            .code(),
        Some(0)
    );
    let commit2 = t.push(
        "someorg/their-patches",
        77,
        &[
            ("patch-repo.toml", &manifest(&["rename"])),
            ("patches/rename.patch.toml", &patch("rename", "New", false)),
        ],
    );
    assert!(matches!(download(&f, &t), repo::CheckResult::Candidate(_)));
    let state = || std::fs::read(dirs(&f).patch_repos_json()).unwrap();
    let before = state();

    let (code, v) = f.json(&["patches", "repos", "accept", URL]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["accepted"], false);
    assert_eq!(v["commit"], commit2);
    assert_eq!(v["diff"]["changed"], 1);
    assert_eq!(v["diff"]["defaults"][0]["on"], false);
    assert_eq!(state(), before, "accept without --yes changes nothing");
    let o = f.run(&["patches", "repos", "accept", URL]);
    let text = String::from_utf8_lossy(&o.stdout);
    assert!(text.contains("1 changed, 0 new, 0 removed"), "{text}");
    assert!(text.contains("[guard dropped]"), "{text}");
    assert!(text.contains("\"Old\" -> \"New\""), "{text}");
    assert!(text.contains("now off by default"), "{text}");
    assert!(text.contains("Nothing was changed"), "{text}");
    assert_eq!(state(), before);

    let (code, v) = f.json(&["patches", "repos", "accept", URL, "--yes"]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["accepted"], true);
    let (_, v) = f.json(&["patches", "repos"]);
    assert_eq!(v["repos"][1]["pin"]["commit"], commit2);
    assert_eq!(v["repos"][1]["candidate"], Value::Null);
    assert_ne!(c1.commit, commit2);

    // Now pinned: the repo can be switched on, and its patch lists with its qid and origin
    // (off by default: it is in opt_in).
    assert_eq!(
        f.run(&["patches", "repos", "enable", URL]).status.code(),
        Some(0)
    );
    let (code, v) = f.json(&["patches"]);
    assert_eq!(code, 0, "{v}");
    let p = v["patches"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["qid"] == format!("{KEY}/rename"))
        .unwrap_or_else(|| panic!("{v}"));
    assert_eq!(p["id"], "rename");
    assert_eq!(p["origin"]["kind"], "repo");
    assert_eq!(p["origin"]["key"], KEY);
    assert_eq!(p["enabled"], false);
    let o = f.run(&["patches"]);
    let text = String::from_utf8_lossy(&o.stdout);
    assert!(text.contains(&format!("{KEY}/rename")), "{text}");
    assert!(text.contains(&format!("({KEY})")), "{text}");
}

#[test]
fn patches_with_a_channel_and_a_subcommand_is_a_usage_error() {
    let f = Fake::new();
    let o = f.run(&["patches", "--channel", "LIVE", "repos"]);
    assert_eq!(o.status.code(), Some(2), "{o:?}");
}

// ---------------------------------------------------------------------------------------
// patches check
// ---------------------------------------------------------------------------------------

fn good_repo(dir: &Path) {
    std::fs::create_dir_all(dir.join("patches")).unwrap();
    std::fs::write(dir.join("patch-repo.toml"), manifest(&["unknown-id"])).unwrap();
    std::fs::write(
        dir.join("patches/rename.patch.toml"),
        patch("rename", "X", true),
    )
    .unwrap();
}

fn check(f: &Fake, dir: &Path) -> (i32, Value) {
    let o = std::process::Command::new(BIN)
        .args(["patches", "check", "--json"])
        .arg(dir)
        // No app folder may be read or made: point them all at a path that cannot exist.
        .env("HOME", f.base.join("no-home"))
        .env("XDG_CONFIG_HOME", f.base.join("no-home/config"))
        .env("XDG_DATA_HOME", f.base.join("no-home/data"))
        .env("XDG_CACHE_HOME", f.base.join("no-home/cache"))
        .output()
        .unwrap();
    let v: Value = serde_json::from_slice(&o.stdout).unwrap_or_else(|e| panic!("{e}: {o:?}"));
    (o.status.code().unwrap_or(-1), v)
}

#[test]
fn patches_check_passes_a_good_folder_and_reads_no_app_folder() {
    let f = Fake::new();
    let d = f.base.join("repo");
    good_repo(&d);
    let (code, v) = check(&f, &d);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["ok"], true);
    assert_eq!(v["patches"], 1);
    assert_eq!(
        v["unknown_opt_in"][0], "unknown-id",
        "ignored, not an error"
    );
    assert!(!f.base.join("no-home").exists(), "no app folder was made");
}

/// Turns a good repo folder into one that `patches check` must refuse.
type Breaker = Box<dyn Fn(&Path)>;

#[test]
fn patches_check_fails_on_each_kind_of_error() {
    let f = Fake::new();
    let cases: Vec<(&str, Breaker)> = vec![
        (
            "data entry",
            Box::new(|d: &Path| {
                std::fs::write(
                    d.join("patches/d.patch.toml"),
                    "schema = 1\nid = \"d\"\ntitle = \"t\"\n[[data]]\nid = \"x\"\nrecord = \"r\"\nfield = \"desc_key\"\nexpect = \"\"\nset = \"\"\n",
                )
                .unwrap()
            }),
        ),
        (
            "fill_name",
            Box::new(|d: &Path| {
                std::fs::write(
                    d.join("patches/f.patch.toml"),
                    "schema = 1\nid = \"f\"\ntitle = \"t\"\n[[loc]]\nkey = \"k\"\nop = \"set\"\nvalue = \"v\"\nfill_name = true\n",
                )
                .unwrap()
            }),
        ),
        (
            "repeated loc id",
            Box::new(|d: &Path| {
                let e = "[[loc]]\nid = \"a\"\nkey = \"k\"\nop = \"set\"\nvalue = \"v\"\n";
                std::fs::write(
                    d.join("patches/r.patch.toml"),
                    format!("schema = 1\nid = \"r\"\ntitle = \"t\"\n{e}{e}"),
                )
                .unwrap()
            }),
        ),
        (
            "missing patch-repo.toml",
            Box::new(|d: &Path| std::fs::remove_file(d.join("patch-repo.toml")).unwrap()),
        ),
        (
            "oversize file",
            Box::new(|d: &Path| {
                let mut big = patch("big", "X", true);
                big.extend(std::iter::repeat_n(b'#', 300 << 10));
                std::fs::write(d.join("patches/big.patch.toml"), big).unwrap()
            }),
        ),
        (
            "bad file name",
            Box::new(|d: &Path| {
                std::fs::write(d.join("patches/bad name.patch.toml"), patch("x", "X", true))
                    .unwrap()
            }),
        ),
    ];
    for (i, (what, break_it)) in cases.iter().enumerate() {
        let d = f.base.join(format!("repo-{i}"));
        good_repo(&d);
        break_it(&d);
        let (code, v) = check(&f, &d);
        assert_eq!(code, 1, "{what}: {v}");
        assert_eq!(v["ok"], false, "{what}: {v}");
    }
}

#[test]
fn an_address_ending_in_git_twice_is_refused() {
    let f = Fake::new();
    let o = f.run(&["patches", "repos", "add", "https://github.com/a/x.git.git"]);
    assert_eq!(o.status.code(), Some(2), "{o:?}");
    assert!(!config_text(&f).contains("a/x"), "nothing recorded");
}

/// A repository's text never reaches the terminal raw: no ESC byte in any output.
fn no_escape(o: &std::process::Output) {
    for (what, b) in [("stdout", &o.stdout), ("stderr", &o.stderr)] {
        assert!(!b.contains(&0x1b), "{what}: {}", String::from_utf8_lossy(b));
    }
}

#[test]
fn text_a_repository_chose_is_printed_with_control_characters_escaped() {
    let f = Fake::new();
    // `patches check`: a loc id with an escape sequence, and an error built from it.
    let d = f.base.join("repo");
    good_repo(&d);
    std::fs::write(
        d.join("patches/esc.patch.toml"),
        "schema = 1\nid = \"esc\"\ntitle = \"t\"\n[[loc]]\nid = \"\\u001b[31mX\"\nkey = \"k\"\nop = \"set\"\n",
    )
    .unwrap();
    let o = std::process::Command::new(BIN)
        .args(["patches", "check"])
        .arg(&d)
        .env("HOME", f.base.join("no-home"))
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(1), "{o:?}");
    no_escape(&o);
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("\\u{1b}[31mX"), "{err}");
    // `patches repos`: a record's error as a check stored it.
    let mut st = repo::RepoState::default();
    st.repos.insert(
        "official".into(),
        repo::RepoRecord {
            error: "patches/\u{1b}[2J\u{1b}[31mPWN x.patch.toml is not usable".into(),
            checked_at: 1_000,
            ..Default::default()
        },
    );
    std::fs::create_dir_all(&dirs(&f).data).unwrap();
    st.save(&dirs(&f)).unwrap();
    let o = f.run(&["patches", "repos"]);
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    no_escape(&o);
    assert!(String::from_utf8_lossy(&o.stdout).contains("last error: patches/\\u{1b}[2J"));
}
