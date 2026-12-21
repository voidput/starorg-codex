//! Update checker tests over a fake HTTP layer and clock: no network.

use super::*;
use crate::contract::types::NoteKind;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

const T0: u64 = 1_800_000_000;

#[derive(Clone, Default)]
struct Fake {
    reply: Arc<Mutex<Option<Result<Reply, String>>>>,
    calls: Arc<AtomicUsize>,
    repos: Arc<Mutex<Vec<String>>>,
}

impl Fake {
    fn set(&self, r: Result<Reply, String>) {
        *self.reply.lock().unwrap() = Some(r);
    }
    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl ReleaseFetch for Fake {
    fn fetch(&self, repo: &str) -> Result<Reply, String> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.repos.lock().unwrap().push(repo.to_string());
        self.reply
            .lock()
            .unwrap()
            .clone()
            .unwrap_or_else(|| Err("no reply scripted".into()))
    }
}

#[derive(Clone)]
struct TestClock(Arc<AtomicU64>);

impl Clock for TestClock {
    fn now(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

fn ok(json: &str) -> Result<Reply, String> {
    Ok(Reply {
        status: 200,
        rate_limit_remaining: Some(59),
        body: json.as_bytes().to_vec(),
    })
}

fn status(code: u16, remaining: Option<u32>) -> Result<Reply, String> {
    Ok(Reply {
        status: code,
        rate_limit_remaining: remaining,
        body: br#"{"message":"x"}"#.to_vec(),
    })
}

const LIST: &str = r####"[
  {"tag_name":"v0.4.0","name":"draft","body":"","draft":true,"prerelease":false},
  {"tag_name":"v0.3.0-beta.1","name":"Beta","body":"beta","draft":false,"prerelease":true,"published_at":"2026-11-21T10:00:00Z"},
  {"tag_name":"v0.2.0","name":"StarOrg Codex 0.2.0","body":"### Features\n* **app:** update check <script>x</script>","draft":false,"prerelease":false,"published_at":"2026-11-20T10:00:00Z","html_url":"https://evil.example/x"},
  {"tag_name":"v0.1.5","name":"","body":"","draft":false,"prerelease":false},
  {"tag_name":"not-a-version","draft":false,"prerelease":false},
  {"tag_name":"v9.9.9/../x","draft":false,"prerelease":false}
]"####;

fn checker(current: &str) -> (Updater, Fake, TestClock) {
    let fake = Fake::default();
    let clock = TestClock(Arc::new(AtomicU64::new(T0)));
    let u = Updater::new(
        Store::Memory(Box::default()),
        Box::new(fake.clone()),
        Box::new(clock.clone()),
        Version::parse(current).unwrap(),
        (UpdateInstall::InApp, "test".into()),
    );
    (u, fake, clock)
}

fn available(s: &UpdateStatus) -> Option<&ReleaseView> {
    match &s.check {
        UpdateCheck::Available { release } => Some(release),
        _ => None,
    }
}

fn prefs(repo: &str, pre: bool) -> UpdatePrefs {
    UpdatePrefs {
        repo: repo.into(),
        include_prereleases: pre,
    }
}

#[test]
fn semver_compare_and_prerelease_rules() {
    let cur = Version::parse("0.1.0").unwrap();
    let r = |pre| map_reply(&ok(LIST).unwrap(), &prefs(DEFAULT_REPO, pre), &cur);
    // Stable only: 0.2.0 (draft 0.4.0, prerelease 0.3.0-beta.1 and junk tags ignored).
    let UpdateCheck::Available { release } = r(false) else {
        panic!()
    };
    assert_eq!(release.version, "0.2.0");
    assert_eq!(release.tag, "v0.2.0");
    assert!(!release.prerelease);
    // URL is built from the repo and tag, never the response's html_url.
    assert_eq!(
        release.url,
        "https://github.com/voidput/starorg-codex/releases/tag/v0.2.0"
    );
    assert_eq!(release.title, "StarOrg Codex 0.2.0");
    assert_eq!(release.published.as_deref(), Some("2026-11-20T10:00:00Z"));
    assert_eq!(release.notes[0].kind, NoteKind::Heading);
    assert_eq!(release.notes[1].text, "app: update check x");
    // With pre-releases: the beta is newer.
    let UpdateCheck::Available { release } = r(true) else {
        panic!()
    };
    assert_eq!(release.version, "0.3.0-beta.1");
    assert!(release.prerelease);

    // A prerelease tag not flagged as one on GitHub still counts as a prerelease.
    let unflagged = r#"[{"tag_name":"v0.2.0-rc.1","draft":false,"prerelease":false}]"#;
    assert_eq!(
        map_reply(&ok(unflagged).unwrap(), &prefs(DEFAULT_REPO, false), &cur),
        UpdateCheck::UpToDate
    );
    // Current is a prerelease: the final release of the same version is newer.
    let dev = Version::parse("0.2.0-dev0003").unwrap();
    let only = r#"[{"tag_name":"v0.2.0","draft":false,"prerelease":false}]"#;
    assert!(matches!(
        map_reply(&ok(only).unwrap(), &prefs(DEFAULT_REPO, false), &dev),
        UpdateCheck::Available { .. }
    ));
    // Same or older: up to date. Build metadata does not make a version newer.
    for cur in ["0.2.0", "0.2.0+build.7", "1.0.0"] {
        assert_eq!(
            map_reply(
                &ok(only).unwrap(),
                &prefs(DEFAULT_REPO, false),
                &Version::parse(cur).unwrap()
            ),
            UpdateCheck::UpToDate,
            "{cur}"
        );
    }
    let built = r#"[{"tag_name":"v0.2.0+linux","draft":false,"prerelease":false}]"#;
    assert_eq!(
        map_reply(
            &ok(built).unwrap(),
            &prefs(DEFAULT_REPO, false),
            &Version::parse("0.2.0").unwrap()
        ),
        UpdateCheck::UpToDate
    );
    // Numeric, not string, order: 0.10.0 > 0.9.0.
    let order = r#"[{"tag_name":"v0.9.0","draft":false,"prerelease":false},{"tag_name":"0.10.0","draft":false,"prerelease":false}]"#;
    let UpdateCheck::Available { release } =
        map_reply(&ok(order).unwrap(), &prefs(DEFAULT_REPO, false), &cur)
    else {
        panic!()
    };
    assert_eq!(release.version, "0.10.0");
    assert_eq!(parse_version("V1.2.3"), Version::parse("1.2.3").ok());
    assert_eq!(parse_version("release-1"), None);
}

#[test]
fn error_mapping() {
    let cur = Version::parse("0.1.0").unwrap();
    let p = prefs("someone/private-repo", false);
    let problem = |r: Result<Reply, String>| match map_reply(&r.unwrap(), &p, &cur) {
        UpdateCheck::Failed { problem, message } => (problem, message),
        other => panic!("{other:?}"),
    };
    let (pr, msg) = problem(status(404, Some(59)));
    assert_eq!(pr, UpdateProblem::NotVisible);
    assert!(
        msg.starts_with("Can't see releases for someone/private-repo: the repo is private"),
        "{msg}"
    );
    assert_eq!(problem(status(401, None)).0, UpdateProblem::NotVisible);
    assert_eq!(problem(status(403, Some(0))).0, UpdateProblem::RateLimited);
    assert_eq!(problem(status(429, None)).0, UpdateProblem::RateLimited);
    assert_eq!(problem(status(403, Some(12))).0, UpdateProblem::NotVisible);
    let (pr, msg) = problem(status(502, None));
    assert_eq!(pr, UpdateProblem::BadResponse);
    assert!(msg.contains("HTTP 502"), "{msg}");
    assert_eq!(problem(ok("<html>")).0, UpdateProblem::BadResponse);
    assert_eq!(
        problem(ok(r#"{"not":"a list"}"#)).0,
        UpdateProblem::BadResponse
    );
    // Too large (starorg-net reports status 0 with no body).
    assert_eq!(problem(status(0, None)).0, UpdateProblem::BadResponse);
    assert_eq!(
        map_reply(&ok("[]").unwrap(), &p, &cur),
        UpdateCheck::UpToDate
    );

    // No HTTP answer: offline, through the checker.
    let (u, fake, _) = checker("0.1.0");
    fake.set(Err("dns error".into()));
    let s = u.check(true, true).unwrap();
    let UpdateCheck::Failed { problem, message } = &s.check else {
        panic!()
    };
    assert_eq!(*problem, UpdateProblem::Offline);
    assert!(message.contains("offline"));
    assert!(
        !message.contains("dns"),
        "transport details stay out of the UI text"
    );
}

#[test]
fn nothing_is_requested_while_the_switch_is_off() {
    let (u, fake, _) = checker("0.1.0");
    fake.set(ok(LIST));
    let s = u.check(false, false).unwrap();
    assert_eq!(s.check, UpdateCheck::NotChecked);
    assert!(!s.enabled);
    assert_eq!(
        u.check(false, true).unwrap_err().code,
        ErrorCode::NetworkOff
    );
    assert_eq!(u.install(false).unwrap_err().code, ErrorCode::NetworkOff);
    u.status(false).unwrap();
    u.skip(false, "0.2.0".into()).unwrap();
    u.set_prefs(false, prefs("a/b", true)).unwrap();
    assert_eq!(fake.calls(), 0);
}

#[test]
fn start_up_check_runs_at_most_once_per_24_hours() {
    let (u, fake, clock) = checker("0.1.0");
    fake.set(ok(LIST));
    let s = u.check(true, false).unwrap();
    assert_eq!(fake.calls(), 1);
    assert_eq!(available(&s).unwrap().version, "0.2.0");
    assert_eq!(
        s.last_checked.as_deref(),
        Some(starorg_core::fsutil::rfc3339(T0).as_str())
    );
    // Restarts within 24 h: the saved result, no request.
    clock.0.store(T0 + CHECK_EVERY_SECS - 1, Ordering::SeqCst);
    let again = u.check(true, false).unwrap();
    assert_eq!(fake.calls(), 1);
    assert_eq!(again.check, s.check);
    // "Check now" always asks.
    u.check(true, true).unwrap();
    assert_eq!(fake.calls(), 2);
    // 24 h after the last request: due again.
    let last = T0 + CHECK_EVERY_SECS - 1;
    clock.0.store(last + CHECK_EVERY_SECS, Ordering::SeqCst);
    u.check(true, false).unwrap();
    assert_eq!(fake.calls(), 3);
    // A failed check counts too (no retry storm on every start while offline).
    fake.set(Err("offline".into()));
    clock.0.store(last + 3 * CHECK_EVERY_SECS, Ordering::SeqCst);
    u.check(true, false).unwrap();
    u.check(true, false).unwrap();
    assert_eq!(fake.calls(), 4);
    // A clock that went backwards does not block checks forever.
    assert!(due(Some(T0), T0 - 10));
    assert!(due(None, 0));
    assert!(!due(Some(T0), T0));
}

#[test]
fn skip_this_version_hides_only_that_version() {
    let (u, fake, _) = checker("0.1.0");
    fake.set(ok(LIST));
    u.check(true, true).unwrap();
    let s = u.skip(true, "v0.2.0".into()).unwrap();
    assert_eq!(s.skipped_version.as_deref(), Some("0.2.0"));
    // Still reported as available (Settings shows it); the banner compares with the skip.
    assert_eq!(available(&s).unwrap().version, "0.2.0");
    // A newer release is not skipped.
    fake.set(ok(
        r#"[{"tag_name":"v0.2.1","draft":false,"prerelease":false}]"#,
    ));
    let s = u.check(true, true).unwrap();
    assert_eq!(available(&s).unwrap().version, "0.2.1");
    assert_ne!(s.skipped_version.as_deref(), Some("0.2.1"));
    assert_eq!(
        u.skip(true, "junk".into()).unwrap_err().code,
        ErrorCode::Invalid
    );
    assert_eq!(u.skip(true, String::new()).unwrap().skipped_version, None);
}

#[test]
fn prefs_change_the_repo_and_reset_the_last_result() {
    let (u, fake, _) = checker("0.1.0");
    fake.set(ok(LIST));
    u.check(true, false).unwrap();
    let s = u
        .set_prefs(
            true,
            prefs(
                "https://github.com/mirror-org/starorg-codex-releases/",
                false,
            ),
        )
        .unwrap();
    assert_eq!(s.prefs.repo, "mirror-org/starorg-codex-releases");
    assert_eq!(s.check, UpdateCheck::NotChecked);
    assert_eq!(s.last_checked, None);
    // So the start-up check runs again, against the new repo.
    u.check(true, false).unwrap();
    assert_eq!(
        fake.repos.lock().unwrap().as_slice(),
        ["voidput/starorg-codex", "mirror-org/starorg-codex-releases"]
    );
    for bad in ["", "nope", "a/b/c", "a b/c", "../x/y"] {
        assert_eq!(
            u.set_prefs(true, prefs(bad, false)).unwrap_err().code,
            ErrorCode::Invalid,
            "{bad}"
        );
    }
    // Same prefs again keep the result.
    let s = u
        .set_prefs(true, prefs("mirror-org/starorg-codex-releases", false))
        .unwrap();
    assert!(available(&s).is_some());
}

#[test]
fn after_updating_the_saved_result_is_up_to_date() {
    let fake = Fake::default();
    fake.set(ok(LIST));
    let store = Arc::new(Mutex::new(Saved::default()));
    let mk = |cur: &str| {
        let saved = store.lock().unwrap().clone();
        Updater::new(
            Store::Memory(Box::new(Mutex::new(saved))),
            Box::new(fake.clone()),
            Box::new(TestClock(Arc::new(AtomicU64::new(T0)))),
            Version::parse(cur).unwrap(),
            (UpdateInstall::DownloadOnly, "x".into()),
        )
    };
    let u = mk("0.1.0");
    u.check(true, true).unwrap();
    *store.lock().unwrap() = u.store.load();
    // Same saved state, newer running version.
    assert_eq!(
        mk("0.2.0").status(true).unwrap().check,
        UpdateCheck::UpToDate
    );
}

#[test]
fn saved_state_is_a_file_and_survives_restarts() {
    let t = tempfile::tempdir().unwrap();
    let path = t.path().join("app-update.json");
    let fake = Fake::default();
    fake.set(ok(LIST));
    let mk = || {
        Updater::new(
            Store::File(path.clone()),
            Box::new(fake.clone()),
            Box::new(TestClock(Arc::new(AtomicU64::new(T0)))),
            Version::parse("0.1.0").unwrap(),
            (UpdateInstall::DownloadOnly, "x".into()),
        )
    };
    mk().check(true, false).unwrap();
    mk().skip(true, "0.2.0".into()).unwrap();
    let s = mk().check(true, false).unwrap();
    assert_eq!(fake.calls(), 1, "second start within 24 h made a request");
    assert_eq!(s.skipped_version.as_deref(), Some("0.2.0"));
    assert!(available(&s).is_some());
    // A broken file is a fresh start.
    std::fs::write(&path, b"{not json").unwrap();
    assert_eq!(mk().status(true).unwrap().check, UpdateCheck::NotChecked);
}

#[derive(Default)]
struct RecordingHost {
    opened: Mutex<Vec<String>>,
    installs: Mutex<Vec<(String, String)>>,
}

struct HostRef(Arc<RecordingHost>);

impl UpdateHost for HostRef {
    fn open_url(&self, url: &str) -> Result<(), String> {
        self.0.opened.lock().unwrap().push(url.into());
        Ok(())
    }
    fn install(&self, manifest_url: &str, version: &str) -> Result<(), String> {
        self.0
            .installs
            .lock()
            .unwrap()
            .push((manifest_url.into(), version.into()));
        Ok(())
    }
}

#[test]
fn release_page_and_install_use_the_checked_release_only() {
    let (u, fake, _) = checker("0.1.0");
    let rec = Arc::new(RecordingHost::default());
    // No window yet: a clear refusal, nothing opened.
    fake.set(ok(LIST));
    assert_eq!(u.open_release_page().unwrap_err().code, ErrorCode::NotFound);
    u.check(true, true).unwrap();
    assert_eq!(
        u.open_release_page().unwrap_err().code,
        ErrorCode::NotImplemented
    );
    u.host().set(HostRef(rec.clone()));
    u.open_release_page().unwrap();
    u.install(true).unwrap();
    assert_eq!(
        rec.opened.lock().unwrap().as_slice(),
        ["https://github.com/voidput/starorg-codex/releases/tag/v0.2.0"]
    );
    assert_eq!(
        rec.installs.lock().unwrap().as_slice(),
        [(
            "https://github.com/voidput/starorg-codex/releases/download/v0.2.0/latest.json"
                .to_string(),
            "0.2.0".to_string()
        )]
    );

    // Download-only installs refuse with their reason.
    let d = Updater::new(
        Store::Memory(Box::default()),
        Box::new(fake.clone()),
        Box::new(SystemClock),
        Version::parse("0.1.0").unwrap(),
        (
            UpdateInstall::DownloadOnly,
            "Use your package manager.".into(),
        ),
    );
    d.check(true, true).unwrap();
    let e = d.install(true).unwrap_err();
    assert_eq!(e.code, ErrorCode::Invalid);
    assert_eq!(e.message, "Use your package manager.");
}

#[test]
fn only_github_release_pages_of_the_repo_open() {
    let repo = "voidput/starorg-codex";
    assert!(allowed_release_url(
        "https://github.com/voidput/starorg-codex/releases/tag/v0.2.0",
        repo
    ));
    assert!(allowed_release_url(
        "https://github.com/voidput/starorg-codex/releases",
        repo
    ));
    for bad in [
        "http://github.com/voidput/starorg-codex/releases/tag/v1",
        "https://github.com.evil.example/voidput/starorg-codex/releases",
        "https://evil.example/voidput/starorg-codex/releases",
        "https://github.com/voidput/starorg-codex-other/releases",
        "https://github.com/voidput/starorg-codex/releasesx",
        "https://github.com/voidput/starorg-codex/releases/../../../x",
        "https://github.com/voidput/starorg-codex/releases/tag/v1?x=<script>",
        "https://github.com/voidput/starorg-codex/releases/tag/v1#frag",
        "javascript:alert(1)",
        "",
    ] {
        assert!(!allowed_release_url(bad, repo), "{bad}");
    }
    assert!(!allowed_release_url(
        "https://github.com/a/b/releases",
        "a/b/c"
    ));
}

#[test]
fn user_agent_is_name_and_version_only() {
    assert_eq!(
        user_agent(),
        format!("StarOrg-Codex/{}", env!("CARGO_PKG_VERSION"))
    );
}

/// A fake Store: a scripted answer and a count of questions.
#[derive(Clone)]
struct FakeStore {
    answer: Arc<Mutex<StoreAnswer>>,
    asked: Arc<AtomicUsize>,
    rec: Arc<RecordingHost>,
}

impl FakeStore {
    fn new(answer: StoreAnswer) -> Self {
        Self {
            answer: Arc::new(Mutex::new(answer)),
            asked: Arc::default(),
            rec: Arc::default(),
        }
    }
    fn set(&self, a: StoreAnswer) {
        *self.answer.lock().unwrap() = a;
    }
    fn asked(&self) -> usize {
        self.asked.load(Ordering::SeqCst)
    }
}

impl UpdateHost for FakeStore {
    fn open_url(&self, url: &str) -> Result<(), String> {
        HostRef(self.rec.clone()).open_url(url)
    }
    fn install(&self, manifest_url: &str, version: &str) -> Result<(), String> {
        HostRef(self.rec.clone()).install(manifest_url, version)
    }
    fn store_update(&self) -> StoreAnswer {
        self.asked.fetch_add(1, Ordering::SeqCst);
        *self.answer.lock().unwrap()
    }
}

/// A Store build over a fake GitHub layer (which must never be used) and a fake Store.
fn store_checker(
    current: &str,
    answer: StoreAnswer,
) -> (Updater, Fake, FakeStore, TestClock, Arc<Mutex<Saved>>) {
    let fake = Fake::default();
    fake.set(ok(LIST));
    let clock = TestClock(Arc::new(AtomicU64::new(T0)));
    let saved = Arc::new(Mutex::new(Saved::default()));
    let u = store_updater_over(current, &fake, &clock, &saved);
    let store = FakeStore::new(answer);
    u.host().set(store.clone());
    (u, fake, store, clock, saved)
}

/// A Store build starting from a copy of `saved`, as a restart (possibly after an update)
/// would see it.
fn store_updater_over(
    current: &str,
    fake: &Fake,
    clock: &TestClock,
    saved: &Arc<Mutex<Saved>>,
) -> Updater {
    Updater::new(
        Store::Memory(Box::new(Mutex::new(saved.lock().unwrap().clone()))),
        Box::new(fake.clone()),
        Box::new(clock.clone()),
        Version::parse(current).unwrap(),
        (UpdateInstall::Store, host::STORE_NOTE.into()),
    )
}

#[test]
fn store_builds_never_ask_github_or_install() {
    for answer in [
        StoreAnswer::Waiting,
        StoreAnswer::NoUpdate,
        StoreAnswer::UNKNOWN,
        StoreAnswer::Unknown(Some(0x8007_0578_u32 as i32)),
    ] {
        let (u, fake, store, _, _) = store_checker("0.1.0", answer);
        let s = u.check(true, false).unwrap();
        assert_eq!(s.install, UpdateInstall::Store);
        assert_eq!(s.install_note, "Updates come from the Microsoft Store.");
        u.check(true, true).unwrap();
        let e = u.install(true).unwrap_err();
        assert_eq!(
            (e.code, e.message.as_str()),
            (ErrorCode::Invalid, host::STORE_NOTE)
        );
        assert_eq!(u.install(false).unwrap_err().message, host::STORE_NOTE);
        // No release is ever known, so there is no release page to open.
        assert_eq!(u.open_release_page().unwrap_err().code, ErrorCode::NotFound);
        assert_eq!(fake.calls(), 0, "a Store build made a GitHub request");
        assert!(store.rec.installs.lock().unwrap().is_empty());
        assert!(store.rec.opened.lock().unwrap().is_empty());
    }
}

#[test]
fn store_answers_map_to_waiting_up_to_date_and_quiet_unknown() {
    let (u, _, store, _, _) = store_checker("0.1.0", StoreAnswer::Waiting);
    let s = u.check(true, false).unwrap();
    assert_eq!(s.check, UpdateCheck::StoreUpdate);
    assert!(s.last_checked.is_some());
    store.set(StoreAnswer::NoUpdate);
    assert_eq!(u.check(true, true).unwrap().check, UpdateCheck::UpToDate);
    // Could not tell: not an error, no failure message, just "not checked" (the note shows).
    store.set(StoreAnswer::UNKNOWN);
    let s = u.check(true, true).unwrap();
    assert_eq!(s.check, UpdateCheck::NotChecked);
    assert!(s.last_checked.is_some());
    assert_eq!(store.asked(), 3);
}

#[test]
fn store_could_not_tell_keeps_the_windows_error_code_for_activity() {
    let hr = 0x8007_0578_u32 as i32;
    let (u, _, store, _, _) = store_checker("0.1.0", StoreAnswer::Unknown(Some(hr)));
    assert_eq!(u.store_error_code(), None, "nothing asked yet");
    let s = u.check(true, true).unwrap();
    // Still the quiet note in the UI: the code is for the Activity line only.
    assert_eq!(s.check, UpdateCheck::NotChecked);
    assert_eq!(u.store_error_code(), Some(hr));
    assert_eq!(
        store_unknown_text(u.store_error_code()),
        "the Microsoft Store could not tell (Windows error 0x80070578)"
    );
    // A later answer clears it; a could-not-tell without a code reads as before.
    store.set(StoreAnswer::NoUpdate);
    u.check(true, true).unwrap();
    assert_eq!(u.store_error_code(), None);
    store.set(StoreAnswer::UNKNOWN);
    u.check(true, true).unwrap();
    assert_eq!(
        store_unknown_text(u.store_error_code()),
        "the Microsoft Store could not tell"
    );
    // No Windows package identity (APPMODEL_ERROR_NO_PACKAGE) prints the same way.
    assert_eq!(
        store_unknown_text(Some(0x8007_3D54_u32 as i32)),
        "the Microsoft Store could not tell (Windows error 0x80073D54)"
    );
}

#[test]
fn store_check_follows_the_switch_and_the_daily_cadence() {
    let (u, _, store, clock, _) = store_checker("0.1.0", StoreAnswer::Waiting);
    // Off: nothing asked; Check now refused like the GitHub build.
    let s = u.check(false, false).unwrap();
    assert_eq!(s.check, UpdateCheck::NotChecked);
    assert_eq!(
        u.check(false, true).unwrap_err().code,
        ErrorCode::NetworkOff
    );
    assert_eq!(store.asked(), 0);
    // A waiting answer is not shown while the switch is off (the view keeps it, the UI hides).
    u.check(true, false).unwrap();
    u.check(true, false).unwrap();
    assert_eq!(store.asked(), 1, "start-up check twice within 24 h");
    clock.0.store(T0 + CHECK_EVERY_SECS - 1, Ordering::SeqCst);
    u.check(true, false).unwrap();
    assert_eq!(store.asked(), 1);
    clock.0.store(T0 + CHECK_EVERY_SECS, Ordering::SeqCst);
    u.check(true, false).unwrap();
    assert_eq!(store.asked(), 2);
    u.check(true, true).unwrap();
    assert_eq!(store.asked(), 3, "Check now always asks");
}

#[test]
fn store_waiting_is_forgotten_once_the_app_version_changes() {
    let fake = Fake::default();
    let clock = TestClock(Arc::new(AtomicU64::new(T0)));
    let saved = Arc::new(Mutex::new(Saved::default()));
    let u = store_updater_over("0.1.0", &fake, &clock, &saved);
    let store = FakeStore::new(StoreAnswer::Waiting);
    u.host().set(store.clone());
    assert_eq!(
        u.check(true, false).unwrap().check,
        UpdateCheck::StoreUpdate
    );
    *saved.lock().unwrap() = u.store.load();

    // The Store installed 0.2.0 and the app restarted, within 24 h of the last answer.
    let after = store_updater_over("0.2.0", &fake, &clock, &saved);
    let next = FakeStore::new(StoreAnswer::NoUpdate);
    after.host().set(next.clone());
    assert_eq!(
        after.status(true).unwrap().check,
        UpdateCheck::NotChecked,
        "an old waiting answer is not shown for the new version"
    );
    assert_eq!(
        after.check(true, false).unwrap().check,
        UpdateCheck::UpToDate
    );
    assert_eq!(next.asked(), 1, "the new version asks again at once");

    // A Store answer saved by a Store build never shows in a GitHub build.
    let gh = Updater::new(
        Store::Memory(Box::new(Mutex::new(u.store.load()))),
        Box::new(fake.clone()),
        Box::new(clock.clone()),
        Version::parse("0.1.0").unwrap(),
        (UpdateInstall::InApp, "x".into()),
    );
    assert_eq!(gh.status(true).unwrap().check, UpdateCheck::NotChecked);
}

#[test]
fn store_without_a_window_could_not_tell() {
    let fake = Fake::default();
    let clock = TestClock(Arc::new(AtomicU64::new(T0)));
    let saved = Arc::new(Mutex::new(Saved::default()));
    let u = store_updater_over("0.1.0", &fake, &clock, &saved);
    assert_eq!(u.check(true, true).unwrap().check, UpdateCheck::NotChecked);
    assert_eq!(fake.calls(), 0);
}

#[test]
fn hosts_other_than_the_windows_store_build_never_ask_the_store() {
    // The trait default: test hosts, the mock and every non-Store build.
    assert_eq!(HostRef(Arc::default()).store_update(), StoreAnswer::UNKNOWN);
}

#[test]
fn saved_pre_rename_repo_reads_as_the_default() {
    let s = |r: Option<&str>| Saved {
        repo: r.map(str::to_string),
        ..Saved::default()
    };
    assert_eq!(Updater::prefs(&s(None)).repo, DEFAULT_REPO);
    assert_eq!(Updater::prefs(&s(Some(LEGACY_REPO))).repo, DEFAULT_REPO);
    assert_eq!(
        Updater::prefs(&s(Some("Voidput/StarOrg-Strings"))).repo,
        DEFAULT_REPO
    );
    assert_eq!(Updater::prefs(&s(Some("me/mirror"))).repo, "me/mirror");
    assert_eq!(DEFAULT_REPO, "voidput/starorg-codex");
}
