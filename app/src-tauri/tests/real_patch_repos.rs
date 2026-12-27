//! Patch repos in the real backend (spec patch-repos), against core's in-memory transport:
//! no test reaches GitHub. A fake install in a temp folder as in `real_backend.rs`; the
//! stock text comes from the test source, so no Data.p4k is read and no worker runs. Names,
//! ids and text are invented.

use starorg_codex_app::contract::Backend;
use starorg_codex_app::contract::real::{
    DialogSlot, RealBackend, RealConfig, SourceFactory, StarOrgDeps, UPDATE_JSON,
};
use starorg_codex_app::contract::types::*;
use starorg_codex_app::tokens::{MemoryStore, Slot, TokenStore};
use starorg_codex_app::update::{ReleaseFetch, Updater};
use starorg_core::appdirs::AppDirs;
use starorg_core::apply::Ctx;
use starorg_core::config::Config;
use starorg_core::discovery::{Channel, DiscoveryEnv, DiscoveryRequest};
use starorg_core::model::GameData;
use starorg_core::source::patch_repo::{
    self as repo, CommitInfo, MemTransport, PatchRepoTransport, RepoAddr, RepoError, RepoInfo,
    RepoState, RepoTarget, TreeListing,
};
use starorg_core::source::{Budget, GameSource, Loaded, Origin, SourceError};
use starorg_net::releases::Reply;
use std::sync::Arc;

const ADDED: &str = "someorg/their-patches";
const URL: &str = "https://github.com/SomeOrg/their-patches.git";
const OFFICIAL: &str = "voidput/starorg-codex-patches";

fn stock_bytes() -> Vec<u8> {
    let mut v = b"\xEF\xBB\xBF; synthetic stock-shaped file, filler text only\r\n".to_vec();
    v.extend_from_slice(b"Frontend_PU_Version=Star Citizen Alpha 4.10\r\n");
    v.extend_from_slice(b"item_NameA=Filler Alpha\r\nitem_NameB=Filler Bravo\r\n");
    for i in 0..30 {
        v.extend_from_slice(format!("filler_key_{i:03}=Filler value {i}\r\n").as_bytes());
    }
    v
}

struct TestSource;

impl GameSource for TestSource {
    fn load(&self, _: &Channel, _: &Budget) -> Result<Loaded, SourceError> {
        Ok(Loaded {
            base_ini: stock_bytes(),
            game_data: GameData::default(),
            keyrefs: None,
            origin: Origin::LocalExtraction {
                starbreaker_commit: "test".into(),
            },
            warnings: Vec::new(),
        })
    }
}

/// Runs after each request (`repo`, `head`, `tree`, `file`).
type Hook = Box<dyn FnMut(&str) + Send>;

/// `MemTransport` with a hook after each request (a switch flipped mid-check) and an
/// optional delay per request (the check's time budget).
#[derive(Default)]
struct Hooked {
    inner: Arc<MemTransport>,
    hook: std::sync::Mutex<Option<Hook>>,
    delay: std::sync::Mutex<std::time::Duration>,
    /// What `repo` answers instead (a renamed repository, or another one under its name).
    answer_as: std::sync::Mutex<Option<RepoInfo>>,
}

impl Hooked {
    fn after<T>(&self, what: &str, r: T) -> T {
        std::thread::sleep(*self.delay.lock().unwrap());
        if let Some(h) = self.hook.lock().unwrap().as_mut() {
            h(what);
        }
        r
    }
}

impl PatchRepoTransport for Hooked {
    fn repo(&self, a: &RepoAddr) -> Result<RepoInfo, RepoError> {
        let got = match self.answer_as.lock().unwrap().clone() {
            Some(i) => Ok(i),
            None => self.inner.repo(a),
        };
        self.after("repo", got)
    }
    fn head_commit(&self, a: &RepoAddr) -> Result<CommitInfo, RepoError> {
        self.after("head", self.inner.head_commit(a))
    }
    fn tree(&self, a: &RepoAddr, sha: &str) -> Result<TreeListing, RepoError> {
        self.after("tree", self.inner.tree(a, sha))
    }
    fn file(&self, a: &RepoAddr, c: &str, path: &str, max: u64) -> Result<Vec<u8>, RepoError> {
        self.after("file", self.inner.file(a, c, path, max))
    }
}

/// The test source, with patch repos at `MemTransport` (through [`Hooked`]), and what asked
/// for a private one: the repo key and its token.
struct Sources(Arc<Hooked>, Asked);

type Asked = Arc<std::sync::Mutex<Vec<(String, String)>>>;

impl SourceFactory for Sources {
    fn source(&self, _: &AppDirs) -> Result<Box<dyn GameSource>, String> {
        Ok(Box::new(TestSource))
    }

    fn patch_repo_transport(&self) -> Option<Arc<dyn PatchRepoTransport + Send + Sync>> {
        Some(self.0.clone())
    }

    fn private_patch_repo_transport(
        &self,
        addr: RepoAddr,
        token: repo::RepoToken,
    ) -> Option<Arc<dyn PatchRepoTransport + Send + Sync>> {
        self.1
            .lock()
            .unwrap()
            .push((addr.key(), token.reveal().to_string()));
        Some(self.0.clone())
    }
}

/// The update check is never asked for here.
struct NoGitHub;

impl ReleaseFetch for NoGitHub {
    fn fetch(&self, _: &str) -> Result<Reply, String> {
        Err("no network in tests".into())
    }
}

struct Fake {
    _t: tempfile::TempDir,
    dirs: AppDirs,
    net: Arc<MemTransport>,
    hooked: Arc<Hooked>,
    /// Private transports made: repo key and token.
    asked: Asked,
    tokens: Arc<MemoryStore>,
    /// The store the backend uses: `tokens`, with saves that fail while `fail_set` is on.
    flaky: Arc<Flaky>,
    b: RealBackend,
}

/// A token store whose saves can be made to fail (a keyring that refuses), over `inner`.
struct Flaky {
    inner: Arc<MemoryStore>,
    fail_set: std::sync::atomic::AtomicBool,
    /// Deletes fail too (a locked keyring).
    fail_delete: std::sync::atomic::AtomicBool,
}

impl TokenStore for Flaky {
    fn get(&self, slot: Slot) -> Result<Option<(String, TokenStoreKind)>, String> {
        self.inner.get(slot)
    }
    fn set(&self, slot: Slot, token: &str) -> Result<TokenStoreKind, String> {
        if self.fail_set.load(std::sync::atomic::Ordering::SeqCst) {
            return Err("keyring: refused (test)".into());
        }
        self.inner.set(slot, token)
    }
    fn delete(&self, slot: Slot) -> Result<(), starorg_codex_app::tokens::DeleteError> {
        if self.fail_delete.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(starorg_codex_app::tokens::DeleteError::new(
                starorg_codex_app::tokens::KeptIn::Keyring,
                "keyring: locked (test)",
            ));
        }
        self.inner.delete(slot)
    }
}

fn manifest(branch: &str, change: u64, version: &str) -> String {
    format!(
        r#"{{"Data":{{"Branch":"{branch}","RequestedP4ChangeNum":"{change}","Version":"{version}"}}}}"#
    )
}

fn patch_file(id: &str, title: &str, key: &str, value: &str, extra: &str) -> Vec<u8> {
    format!(
        "schema = 1\nid = \"{id}\"\ntitle = \"{title}\"\n{extra}\n[[loc]]\nkey = \"{key}\"\nop = \"set\"\nvalue = \"{value}\"\n"
    )
    .into_bytes()
}

const MANIFEST: &[u8] =
    b"schema = 1\nname = \"Their patches\"\ndescription = \"Synthetic.\"\nopt_in = [\"labels\"]\n";

impl Fake {
    fn new() -> Self {
        Self::with_budget(None)
    }

    /// With `budget`, one repo check may take that long ([`RealBackend::with_repo_check_budget`]).
    fn with_budget(budget: Option<std::time::Duration>) -> Self {
        Self::build(budget, None)
    }

    /// `official`: the id this app has for the official repo. Most tests run an app that
    /// has none, so only the added repo is ever requested.
    fn build(budget: Option<std::time::Duration>, official: Option<u64>) -> Self {
        Self::build_with(budget, official, |b| b)
    }

    /// [`Fake::build`], with `tweak` applied to the backend before setup.
    fn build_with(
        budget: Option<std::time::Duration>,
        official: Option<u64>,
        tweak: impl FnOnce(RealBackend) -> RealBackend,
    ) -> Self {
        let t = tempfile::tempdir().unwrap();
        let base = std::fs::canonicalize(t.path()).unwrap();
        let prefix = base.join("prefix");
        std::fs::create_dir_all(prefix.join("drive_c/users/Public")).unwrap();
        std::fs::write(prefix.join("system.reg"), "").unwrap();
        let lib = prefix.join("drive_c/Program Files/Roberts Space Industries/StarCitizen");
        for (ch, branch, change, version) in [
            ("LIVE", "sc-alpha-4.10.0", 13165946, "4.10.200.58746"),
            ("PTU", "sc-alpha-4.10.0-ptu", 13189690, "4.10.300.1"),
        ] {
            let d = lib.join(ch);
            std::fs::create_dir_all(d.join("Data")).unwrap();
            std::fs::write(d.join("Data.p4k"), b"fake archive").unwrap();
            std::fs::write(
                d.join("build_manifest.id"),
                manifest(branch, change, version),
            )
            .unwrap();
            std::fs::write(d.join("USER.cfg"), "g_language = english\r\n").unwrap();
        }
        let dirs = AppDirs::under(&base.join("app"));
        let mut ctx = Ctx::new(dirs.clone(), "0.0.0-test", "test");
        ctx.min_stock_keys = 10;
        ctx.p4k_settle = std::time::Duration::from_millis(5);
        let net = Arc::new(MemTransport::new());
        let hooked = Arc::new(Hooked {
            inner: net.clone(),
            ..Default::default()
        });
        let asked = Asked::default();
        let tokens = Arc::new(MemoryStore::default());
        let flaky = Arc::new(Flaky {
            inner: tokens.clone(),
            fail_set: Default::default(),
            fail_delete: Default::default(),
        });
        let mut b = RealBackend::new(RealConfig {
            ctx,
            discovery: DiscoveryRequest {
                game_dir: Some(lib),
                prefix: None,
            },
            env: DiscoveryEnv::from_process(),
            source: Arc::new(Sources(hooked.clone(), asked.clone())),
            dialogs: DialogSlot::default(),
        })
        .with_updater(Updater::with_fetch(
            dirs.data.join(UPDATE_JSON),
            Box::new(NoGitHub),
        ))
        .with_starorg(StarOrgDeps::local(
            "http://127.0.0.1:9",
            Arc::new(starorg_net::starorg::mock::fake_browser),
        ));
        b = b
            .with_official_repo_id(official)
            .with_patch_repo_tokens(flaky.clone());
        if let Some(budget) = budget {
            b = b.with_repo_check_budget(budget);
        }
        let b = tweak(b);
        let f = Self {
            _t: t,
            dirs,
            net,
            hooked,
            asked,
            tokens,
            flaky,
            b,
        };
        let install = f.b.overview().unwrap().installs[0].id.clone();
        f.b.setup(SetupRequest {
            install,
            channels: ["LIVE", "PTU"]
                .map(|c| ChannelConsent {
                    channel: c.into(),
                    consent: true,
                    switch_language: false,
                })
                .to_vec(),
            preset: Preset::Recommended,
            fix_known_bugs: true,
            component_tag_placement: TagPlacement::Prefix,
        })
        .unwrap();
        f
    }

    fn ch(&self, name: &str) -> ChannelRef {
        ChannelRef {
            install: self.b.overview().unwrap().installs[0].id.clone(),
            channel: name.into(),
        }
    }

    fn live(&self) -> ChannelRef {
        self.ch("LIVE")
    }

    /// A commit of the added repo: `fix` (on by default) and `labels` (opt-in).
    fn push_added(&self, fix_value: &str) -> String {
        self.net.push(
            "SomeOrg/their-patches",
            4242,
            &[
                ("patch-repo.toml", MANIFEST),
                (
                    "patches/fix.patch.toml",
                    &patch_file("fix", "Fix", "item_NameA", fix_value, ""),
                ),
                (
                    "patches/labels.patch.toml",
                    &patch_file("labels", "Labels", "item_NameB", "Label B", ""),
                ),
            ],
        )
    }

    /// Fetch, then Add: the repo pinned and switched off.
    fn add(&self) -> RepoReview {
        let r = self
            .b
            .preview_patch_repo(RepoUrlRequest {
                url: URL.into(),
                token: None,
            })
            .unwrap();
        self.b
            .add_patch_repo(RepoCommitRequest {
                key: r.key.clone(),
                commit: r.commit.clone(),
            })
            .unwrap();
        r
    }

    fn enable(&self, key: &str, on: bool) -> PatchReposView {
        self.b
            .set_patch_repo_enabled(RepoEnableRequest {
                key: key.into(),
                enabled: on,
            })
            .unwrap()
    }

    fn patches(&self, ch: &ChannelRef) -> Vec<PatchView> {
        self.b.patch_states(ch.clone()).unwrap()
    }

    fn patch(&self, ch: &ChannelRef, id: &str) -> Option<PatchView> {
        self.patches(ch).into_iter().find(|p| p.id == id)
    }

    fn toggle(&self, id: &str, on: bool) -> PatchView {
        self.b
            .set_patch_enabled(PatchToggle {
                target: self.live(),
                id: id.into(),
                enabled: on,
                option: None,
            })
            .unwrap()
    }

    fn profile(&self, ch: &ChannelRef) -> Profile {
        self.b.get_profile(ch.clone()).unwrap()
    }

    fn set_download(&self, on: bool) {
        let mut s = self.b.get_settings().unwrap();
        s.patch_repos.download = on;
        assert_eq!(self.b.save_settings(s).unwrap().patch_repos.download, on);
    }

    fn check_now(&self) -> PatchReposView {
        self.b
            .check_patch_repos(RepoCheckRequest {
                key: None,
                reason: RepoCheckReason::Manual,
            })
            .unwrap()
    }

    /// The official repo pinned through core with a test id (the app has none yet): a copy
    /// of the built-in `name-fixes` with a higher revision, and an opt-in patch.
    fn pin_official(&self) {
        self.net.push(
            OFFICIAL,
            777,
            &[
                (
                    "patch-repo.toml",
                    b"schema = 1\nname = \"Official\"\nopt_in = [\"pure-ore\"]\n",
                ),
                (
                    "patches/name-fixes.patch.toml",
                    &patch_file(
                        "name-fixes",
                        "Name fixes (newer)",
                        "item_NameA",
                        "Fixed Alpha",
                        "revision = 1\nbuilds = { game_min = \"4.10.0\" }\n",
                    ),
                ),
                (
                    "patches/pure-ore.patch.toml",
                    &patch_file("pure-ore", "Pure ore", "item_NameB", "Ore B", ""),
                ),
            ],
        );
        let got = repo::check_one(
            &self.dirs,
            self.net.as_ref(),
            &RepoTarget::official(),
            Some(777),
            starorg_core::fsutil::unix_now(),
            &|| Ok(()),
        )
        .unwrap();
        assert!(matches!(got, repo::CheckResult::Pinned(_)), "{got:?}");
        self.net.clear_requests();
    }
}

#[test]
fn first_add_fetches_reviews_and_stays_off_and_cancel_deletes() {
    let f = Fake::new();
    f.push_added("Alpha fixed");
    let r =
        f.b.preview_patch_repo(RepoUrlRequest {
            url: URL.into(),
            token: None,
        })
        .unwrap();
    assert_eq!(r.key, ADDED);
    assert_eq!(r.url, "https://github.com/someorg/their-patches");
    assert_eq!(r.declared_name.as_deref(), Some("Their patches"));
    // A first review lists every patch as new, with every entry and its default.
    assert_eq!((r.diff.new, r.diff.changed, r.diff.removed), (2, 0, 0));
    let fix = r.diff.patches.iter().find(|p| p.id == "fix").unwrap();
    assert!(fix.default_on);
    assert!(
        fix.entries[0]
            .fields
            .iter()
            .any(|c| c.field == "value" && c.new.as_deref() == Some("Alpha fixed"))
    );
    assert!(
        !r.diff
            .patches
            .iter()
            .find(|p| p.id == "labels")
            .unwrap()
            .default_on
    );
    assert!(f.net.requests().iter().any(|q| q.starts_with("file ")));
    // Not in the list yet: nothing applies, no config entry.
    assert_eq!(f.b.list_patch_repos().unwrap().repos.len(), 1);
    assert!(Config::load(&f.dirs).unwrap().patch_repos.repo.is_empty());

    // Cancel deletes the candidate and its record.
    f.b.cancel_patch_repo_preview(RepoKeyRequest { key: ADDED.into() })
        .unwrap();
    assert!(!RepoState::load(&f.dirs).unwrap().repos.contains_key(ADDED));
    assert!(
        std::fs::read_dir(f.dirs.patch_repos_dir())
            .map(|d| d.count() == 0)
            .unwrap_or(true)
    );

    // Add pins the commit shown and writes the entry switched off.
    let r = f.add();
    let v = f.b.list_patch_repos().unwrap();
    let row = v.repos.iter().find(|x| x.key == ADDED).unwrap();
    assert!(!row.enabled);
    assert_eq!(row.pin.as_ref().unwrap().commit, r.commit);
    assert!(row.candidate.is_none());
    assert_eq!(row.declared_name.as_deref(), Some("Their patches"));
    assert_eq!(row.patches, 2);
    let cfg = Config::load(&f.dirs).unwrap().patch_repos;
    assert_eq!(cfg.repo.len(), 1);
    assert!(!cfg.repo[0].enabled);
    assert!(f.patch(&f.live(), "someorg/their-patches/fix").is_none());
    // Adding it again is refused; so is the official address.
    for url in [URL, "https://github.com/voidput/starorg-codex-patches"] {
        let e =
            f.b.preview_patch_repo(RepoUrlRequest {
                url: url.into(),
                token: None,
            })
            .unwrap_err();
        assert_eq!(e.code, ErrorCode::Invalid, "{url}");
    }
    let e =
        f.b.preview_patch_repo(RepoUrlRequest {
            url: "https://gitlab.com/a/b".into(),
            token: None,
        })
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::Invalid);

    // On: its patches load, the opt-in one off.
    f.enable(ADDED, true);
    let fix = f.patch(&f.live(), "someorg/their-patches/fix").unwrap();
    assert!(fix.enabled && fix.origin == PatchOrigin::Repo);
    assert_eq!(fix.repo.as_deref(), Some(ADDED));
    let labels = f.patch(&f.live(), "someorg/their-patches/labels").unwrap();
    assert!(!labels.enabled && !labels.default_on);
    // An unfinished preview is pruned at start; an added repo's record is kept.
    let other = "https://github.com/someorg/other";
    f.net
        .push("someorg/other", 9, &[("patch-repo.toml", MANIFEST)]);
    f.b.preview_patch_repo(RepoUrlRequest {
        url: other.into(),
        token: None,
    })
    .unwrap();
    f.b.patch_repo_housekeeping();
    let st = RepoState::load(&f.dirs).unwrap();
    assert!(st.repos.contains_key(ADDED) && !st.repos.contains_key("someorg/other"));
}

#[test]
fn a_candidate_waits_for_accept_of_the_commit_shown() {
    let f = Fake::new();
    f.push_added("Alpha fixed");
    let first = f.add();
    f.enable(ADDED, true);
    let second = f.push_added("Alpha fixed again");
    let v = f.check_now();
    let row = v.repos.iter().find(|x| x.key == ADDED).unwrap();
    assert_eq!(row.candidate.as_ref().unwrap().commit, second);
    assert_eq!(row.pin.as_ref().unwrap().commit, first.commit);
    // Apply still reads the old pin.
    let detail =
        f.b.patch_detail(PatchRef {
            target: f.live(),
            id: "someorg/their-patches/fix".into(),
        })
        .unwrap();
    assert_eq!(detail.patch.title, "Fix");
    let review =
        f.b.review_patch_repo(RepoKeyRequest { key: ADDED.into() })
            .unwrap();
    assert_eq!(review.commit, second);
    assert_eq!(review.diff.changed, 1);
    // Another commit than the one shown is refused and nothing changes.
    let e =
        f.b.accept_patch_repo(RepoCommitRequest {
            key: ADDED.into(),
            commit: first.commit.clone(),
        })
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::Stale);
    let st = RepoState::load(&f.dirs).unwrap();
    assert_eq!(st.repos[ADDED].pin.as_ref().unwrap().commit, first.commit);
    let v =
        f.b.accept_patch_repo(RepoCommitRequest {
            key: ADDED.into(),
            commit: second.clone(),
        })
        .unwrap();
    let row = v.repos.iter().find(|x| x.key == ADDED).unwrap();
    assert_eq!(row.pin.as_ref().unwrap().commit, second);
    assert!(row.candidate.is_none());
    assert!(f.b.activity(20).unwrap().iter().any(|l| {
        l.message
            .contains("Accepted the update of someorg/their-patches")
    }));
}

/// A pin whose record has no review (left by an older app) holds its schema 2 files: the
/// row skips them, start raises the pin's commit for review, the review lists the file as
/// new, and it applies only once that is accepted.
#[test]
fn a_held_file_applies_only_after_its_review_is_accepted() {
    let f = Fake::new();
    let plain2 = b"schema = 2\nid = \"plain2\"\ntitle = \"Plain\"\n[[loc]]\nkey = \"item_NameB\"\nop = \"set\"\nvalue = \"Held B\"\n";
    f.net.push(
        "SomeOrg/their-patches",
        4242,
        &[
            ("patch-repo.toml", MANIFEST),
            (
                "patches/fix.patch.toml",
                &patch_file("fix", "Fix", "item_NameA", "Alpha fixed", ""),
            ),
            ("patches/plain2.patch.toml", plain2),
        ],
    );
    let pin = f.add().commit;
    f.enable(ADDED, true);
    let held = "someorg/their-patches/plain2";
    assert!(f.patch(&f.live(), held).is_some());
    // The record an app before reviews were recorded leaves.
    let mut st = RepoState::load(&f.dirs).unwrap();
    st.repos.get_mut(ADDED).unwrap().reviewed = None;
    st.save(&f.dirs).unwrap();
    assert!(f.patch(&f.live(), held).is_none(), "held before review");
    let v = f.b.list_patch_repos().unwrap();
    let row = v.repos.iter().find(|x| x.key == ADDED).unwrap();
    assert_eq!(row.patches, 1, "the held file is not counted");
    assert!(
        row.skipped
            .iter()
            .any(|s| s.name == "plain2.patch.toml" && s.error == repo::NEEDS_REVIEW)
    );

    f.b.patch_repo_housekeeping();
    let v = f.b.list_patch_repos().unwrap();
    let row = v.repos.iter().find(|x| x.key == ADDED).unwrap();
    assert_eq!(row.candidate.as_ref().unwrap().commit, pin);
    let review =
        f.b.review_patch_repo(RepoKeyRequest { key: ADDED.into() })
            .unwrap();
    assert_eq!(review.commit, pin);
    assert_eq!(
        (review.diff.new, review.diff.changed, review.diff.removed),
        (1, 0, 0)
    );
    assert_eq!(review.diff.patches[0].id, "plain2");
    // Cancel keeps it off; the next check raises it again, logged as no update.
    f.b.cancel_patch_repo_preview(RepoKeyRequest { key: ADDED.into() })
        .unwrap();
    assert!(f.patch(&f.live(), held).is_none());
    let v = f.check_now();
    let row = v.repos.iter().find(|x| x.key == ADDED).unwrap();
    assert_eq!(row.candidate.as_ref().unwrap().commit, pin);
    let log = f.b.activity(50).unwrap();
    assert!(log.iter().any(|l| l.message
        == format!("{ADDED}: files this app can read now are waiting for your review")));
    assert!(
        !log.iter().any(|l| l.message.contains("an update (")),
        "the pinned commit is not an update"
    );
    f.b.accept_patch_repo(RepoCommitRequest {
        key: ADDED.into(),
        commit: pin.clone(),
    })
    .unwrap();
    assert!(f.patch(&f.live(), held).is_some(), "applies once accepted");
    let v = f.b.list_patch_repos().unwrap();
    let row = v.repos.iter().find(|x| x.key == ADDED).unwrap();
    assert_eq!((row.patches, row.candidate.is_none()), (2, true));
}

#[test]
fn master_switch_off_makes_no_request_and_pins_keep_applying() {
    let f = Fake::new();
    f.push_added("Alpha fixed");
    f.add();
    f.enable(ADDED, true);
    f.net.clear_requests();
    f.set_download(false);
    // Stored as `download = false`; back on it is no key again.
    let text = std::fs::read_to_string(f.dirs.config_toml()).unwrap();
    assert!(text.contains("download = false"), "{text}");
    for reason in [
        RepoCheckReason::Start,
        RepoCheckReason::Screen,
        RepoCheckReason::Manual,
    ] {
        f.b.check_patch_repos(RepoCheckRequest { key: None, reason })
            .unwrap();
    }
    f.enable(ADDED, false);
    f.enable(ADDED, true);
    let e =
        f.b.preview_patch_repo(RepoUrlRequest {
            url: "https://github.com/a/b".into(),
            token: None,
        })
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::NetworkOff);
    assert!(f.net.requests().is_empty(), "{:?}", f.net.requests());
    assert!(!f.b.list_patch_repos().unwrap().download);
    assert!(
        f.patch(&f.live(), "someorg/their-patches/fix")
            .unwrap()
            .enabled
    );
    f.set_download(true);
    let text = std::fs::read_to_string(f.dirs.config_toml()).unwrap_or_default();
    assert!(!text.contains("download"), "{text}");
}

#[test]
fn a_repo_switched_off_is_not_requested_or_applied() {
    let f = Fake::new();
    f.push_added("Alpha fixed");
    f.add();
    f.net.clear_requests();
    f.check_now();
    f.b.check_patch_repos(RepoCheckRequest {
        key: None,
        reason: RepoCheckReason::Start,
    })
    .unwrap();
    assert!(f.net.requests().is_empty(), "{:?}", f.net.requests());
    assert!(
        f.patches(&f.live())
            .iter()
            .all(|p| p.repo.as_deref() != Some(ADDED))
    );
    // Its store is kept.
    assert!(RepoState::load(&f.dirs).unwrap().repos[ADDED].pin.is_some());
    // Switched on, it is checked at once: two requests when nothing changed.
    f.enable(ADDED, true);
    assert_eq!(f.net.requests().len(), 2, "{:?}", f.net.requests());
    // A repo with no pin cannot be switched on.
    repo::update_config(&f.dirs, |p| {
        p.repo.push(starorg_core::config::RepoEntry {
            url: "https://github.com/cli/added".into(),
            enabled: false,
            private: false,
            extra: Default::default(),
        });
        Ok(())
    })
    .unwrap();
    let e =
        f.b.set_patch_repo_enabled(RepoEnableRequest {
            key: "cli/added".into(),
            enabled: true,
        })
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::Invalid);
    assert!(e.message.contains("Review it first"), "{}", e.message);
}

#[test]
fn the_official_repo_is_never_requested_without_its_id() {
    let f = Fake::new();
    for reason in [
        RepoCheckReason::Start,
        RepoCheckReason::Screen,
        RepoCheckReason::Manual,
    ] {
        f.b.check_patch_repos(RepoCheckRequest { key: None, reason })
            .unwrap();
    }
    f.b.check_patch_repos(RepoCheckRequest {
        key: Some("official".into()),
        reason: RepoCheckReason::Manual,
    })
    .unwrap();
    f.enable("official", false);
    let v = f.enable("official", true);
    assert!(f.net.requests().is_empty(), "{:?}", f.net.requests());
    let o = &v.repos[0];
    assert!(o.official && !o.published && o.pin.is_none());
    assert_eq!(o.key, "official");
    assert!(o.declared_name.is_none());
}

#[test]
fn the_official_repo_is_checked_and_pinned_with_its_id() {
    let f = Fake::build(None, Some(777));
    f.net.push(
        OFFICIAL,
        777,
        &[
            ("patch-repo.toml", b"schema = 1\nname = \"Official\"\n"),
            (
                "patches/ore.patch.toml",
                &patch_file("ore", "Ore", "item_NameB", "Ore B", ""),
            ),
        ],
    );
    let v =
        f.b.check_patch_repos(RepoCheckRequest {
            key: None,
            reason: RepoCheckReason::Start,
        })
        .unwrap();
    assert!(!f.net.requests().is_empty());
    let o = &v.repos[0];
    assert!(o.official && o.published && o.pin.is_some(), "{o:?}");
    assert!(o.candidate.is_none(), "pinned without a review");
    assert!(f.patches(&f.live()).iter().any(|p| p.id == "official/ore"),);
    // A repo that answers with another id is refused: nothing new is pinned.
    let f = Fake::build(None, Some(778));
    f.net.push(
        OFFICIAL,
        777,
        &[("patch-repo.toml", b"schema = 1\nname = \"Official\"\n")],
    );
    let v =
        f.b.check_patch_repos(RepoCheckRequest {
            key: Some("official".into()),
            reason: RepoCheckReason::Manual,
        })
        .unwrap();
    assert!(v.repos[0].pin.is_none());
}

#[test]
fn patch_switches_follow_defaults_and_the_built_in_pair() {
    let f = Fake::new();
    f.pin_official();
    let live = f.live();
    // The copy replaces the built-in on this build: one row, the built-in's id.
    let pair: Vec<PatchView> = f
        .patches(&live)
        .into_iter()
        .filter(|p| p.id.ends_with("name-fixes"))
        .collect();
    assert_eq!(pair.len(), 1, "{pair:?}");
    assert_eq!(pair[0].id, "name-fixes");
    assert!(pair[0].replaces_builtin && pair[0].origin == PatchOrigin::Repo);
    assert_eq!(pair[0].title, "Name fixes (newer)");
    // Opt-in: off by default, on lists it in `enabled`, off again leaves both lists empty.
    let ore = f.patch(&live, "official/pure-ore").unwrap();
    assert!(!ore.enabled && !ore.default_on);
    assert!(f.toggle("official/pure-ore", true).enabled);
    let p = f.profile(&live);
    assert_eq!(p.patches_enabled, ["official/pure-ore"]);
    assert!(p.patches_disabled.is_empty());
    let text = std::fs::read_to_string(
        f.dirs
            .channel_dir(&live.install, "LIVE")
            .join("profile.toml"),
    )
    .unwrap();
    assert!(text.contains("enabled = [\"official/pure-ore\"]"), "{text}");
    assert!(!f.toggle("official/pure-ore", false).enabled);
    let p = f.profile(&live);
    assert!(p.patches_enabled.is_empty() && p.patches_disabled.is_empty());
    // The pair has one switch: off lists `<id>`; `official/<id>` keeps it off too, and on
    // clears both.
    assert!(!f.toggle("name-fixes", false).enabled);
    assert_eq!(f.profile(&live).patches_disabled, ["name-fixes"]);
    let mut p = f.profile(&live);
    p.patches_disabled = vec!["official/name-fixes".into()];
    f.b.save_profile(SaveProfileRequest {
        target: live.clone(),
        profile: p,
    })
    .unwrap();
    assert!(!f.patch(&live, "name-fixes").unwrap().enabled);
    assert!(f.toggle("name-fixes", true).enabled);
    assert!(f.profile(&live).patches_disabled.is_empty());
    // "Fix known text bugs" off lists the pair's id.
    let set = f.b.list_patches(live.clone()).unwrap();
    assert!(
        set.iter()
            .any(|p| p.id == "name-fixes" && p.replaces_builtin)
    );
    // Official switched off: the built-in comes back.
    f.enable("official", false);
    let back = f.patch(&live, "name-fixes").unwrap();
    assert!(back.origin == PatchOrigin::BuiltIn && !back.replaces_builtin);
    assert!(f.patch(&live, "official/pure-ore").is_none());
    // Unknown ids are refused.
    let e =
        f.b.set_patch_enabled(PatchToggle {
            target: live,
            id: "official/nope".into(),
            enabled: false,
            option: None,
        })
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::NotFound);
}

#[test]
fn copy_to_own_makes_a_unique_id_and_switches_off_in_this_channel_only() {
    let f = Fake::new();
    f.push_added("Alpha fixed");
    f.add();
    f.enable(ADDED, true);
    let (live, ptu) = (f.live(), f.ch("PTU"));
    let qid = "someorg/their-patches/fix";
    let copy =
        f.b.copy_patch_to_own(PatchRef {
            target: live.clone(),
            id: qid.into(),
        })
        .unwrap();
    assert_eq!(copy.id, "user-fix");
    assert_eq!(copy.title, "Fix (copy)");
    assert_eq!(copy.origin, PatchOrigin::User);
    assert!(f.dirs.user_patches().join("user-fix.patch.toml").is_file());
    assert!(!f.patch(&live, qid).unwrap().enabled);
    assert!(f.patch(&ptu, qid).unwrap().enabled);
    assert!(f.profile(&ptu).patches_disabled.is_empty());
    // In PTU both are on: the own copy comes later in the order and takes the key.
    f.b.read_game_data(ReadGameDataRequest {
        target: ptu.clone(),
    })
    .unwrap();
    let theirs = f.patch(&ptu, qid).unwrap();
    assert_eq!(theirs.state, PatchState::Overridden);
    assert_eq!(theirs.overridden_by, ["user-fix"]);
    let why =
        f.b.patch_detail(PatchRef {
            target: ptu.clone(),
            id: qid.into(),
        })
        .unwrap()
        .reason;
    assert!(why.starts_with("user-fix writes the same key"), "{why}");
    // Copied again (from PTU): the next free id.
    let again =
        f.b.copy_patch_to_own(PatchRef {
            target: ptu.clone(),
            id: qid.into(),
        })
        .unwrap();
    assert_eq!(again.id, "user-fix-2");
    // Own and built-in patches are not copied; repo patches are not exported or deleted.
    let e =
        f.b.copy_patch_to_own(PatchRef {
            target: live.clone(),
            id: "user-fix".into(),
        })
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::Invalid);
    for e in [
        f.b.delete_user_patch(PatchRef {
            target: live.clone(),
            id: qid.into(),
        })
        .unwrap_err(),
        f.b.export_user_patch(PatchRef {
            target: live.clone(),
            id: qid.into(),
        })
        .unwrap_err(),
    ] {
        assert_eq!(e.code, ErrorCode::Invalid);
        assert!(
            e.message.contains("switched off or copied"),
            "{}",
            e.message
        );
    }
}

#[test]
fn remove_drops_the_repo_and_its_switches_in_every_channel() {
    let f = Fake::new();
    f.push_added("Alpha fixed");
    f.add();
    f.enable(ADDED, true);
    f.toggle("someorg/their-patches/fix", false);
    f.toggle("someorg/their-patches/labels", true);
    let p = f.profile(&f.live());
    assert_eq!(p.patches_disabled, ["someorg/their-patches/fix"]);
    assert_eq!(p.patches_enabled, ["someorg/their-patches/labels"]);
    let v =
        f.b.remove_patch_repo(RepoKeyRequest { key: ADDED.into() })
            .unwrap();
    assert_eq!(v.repos.len(), 1);
    let p = f.profile(&f.live());
    assert!(p.patches_disabled.is_empty() && p.patches_enabled.is_empty());
    assert!(Config::load(&f.dirs).unwrap().patch_repos.repo.is_empty());
    assert!(!RepoState::load(&f.dirs).unwrap().repos.contains_key(ADDED));
    let e =
        f.b.remove_patch_repo(RepoKeyRequest {
            key: "official".into(),
        })
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::Invalid);
}

#[test]
fn a_rate_limit_stops_every_later_request_until_its_reset() {
    let f = Fake::new();
    f.push_added("Alpha fixed");
    f.add();
    f.enable(ADDED, true);
    let reset = starorg_core::fsutil::unix_now() + 3600;
    f.net.faults.lock().unwrap().rate_limit = Some(Some(reset));
    f.net.clear_requests();
    let v = f.check_now();
    assert_eq!(f.net.requests().len(), 1);
    let row = v.repos.iter().find(|x| x.key == ADDED).unwrap();
    assert_eq!(row.error.as_deref(), Some(repo::RATE_LIMITED));
    assert_eq!(
        v.rate_limited_until,
        Some(starorg_core::fsutil::rfc3339(reset))
    );
    // GitHub would answer again, but nothing is asked before the reset, Check now included.
    *f.net.faults.lock().unwrap() = Default::default();
    f.net.clear_requests();
    f.check_now();
    f.b.check_patch_repos(RepoCheckRequest {
        key: Some(ADDED.into()),
        reason: RepoCheckReason::Manual,
    })
    .unwrap();
    let e =
        f.b.preview_patch_repo(RepoUrlRequest {
            url: "https://github.com/a/b".into(),
            token: None,
        })
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::Busy);
    assert!(f.net.requests().is_empty(), "{:?}", f.net.requests());
}

#[test]
fn automatic_checks_wait_six_hours_but_check_now_does_not() {
    let f = Fake::new();
    f.push_added("Alpha fixed");
    f.add();
    f.enable(ADDED, true);
    f.net.clear_requests();
    for reason in [RepoCheckReason::Start, RepoCheckReason::Screen] {
        f.b.check_patch_repos(RepoCheckRequest { key: None, reason })
            .unwrap();
    }
    assert!(f.net.requests().is_empty(), "{:?}", f.net.requests());
    f.check_now();
    assert_eq!(f.net.requests().len(), 2);
}

#[test]
fn settings_keep_the_download_switch_in_config_toml() {
    let f = Fake::new();
    let s = f.b.get_settings().unwrap();
    assert!(s.patch_repos.download);
    // Saving the defaults writes no `[patch_repos]`.
    f.b.save_settings(s).unwrap();
    let text = std::fs::read_to_string(f.dirs.config_toml()).unwrap_or_default();
    assert!(!text.contains("patch_repos"), "{text}");
    f.set_download(false);
    assert!(!Config::load(&f.dirs).unwrap().patch_repos.download);
    f.set_download(true);
    assert!(Config::load(&f.dirs).unwrap().patch_repos.download);
}

/// Switch `key` (or, with `None`, the master switch) off from the hook, after `when`.
fn switch_off_after(f: &Fake, when: &'static str, key: Option<&'static str>) {
    let dirs = f.dirs.clone();
    *f.hooked.hook.lock().unwrap() = Some(Box::new(move |what| {
        if what != when {
            return;
        }
        repo::update_config(&dirs, |p| {
            match key {
                None => p.download = false,
                Some(k) => {
                    for e in &mut p.repo {
                        if RepoAddr::parse(&e.url).is_ok_and(|a| a.key() == k) {
                            e.enabled = false;
                        }
                    }
                }
            }
            Ok(())
        })
        .unwrap();
    }));
}

#[test]
fn a_switch_going_off_mid_check_stops_it_and_leaves_no_candidate() {
    // The repo's switch, between the head and the tree request of a new commit.
    let f = Fake::new();
    f.push_added("Alpha fixed");
    f.add();
    f.enable(ADDED, true);
    let before = RepoState::load(&f.dirs).unwrap().repos[ADDED].clone();
    f.push_added("Alpha fixed again");
    switch_off_after(&f, "head", Some(ADDED));
    f.net.clear_requests();
    let v = f.check_now();
    assert_eq!(f.net.requests().len(), 2, "{:?}", f.net.requests());
    let row = v.repos.iter().find(|r| r.key == ADDED).unwrap();
    assert!(row.candidate.is_none() && !row.enabled, "{row:?}");
    assert_eq!(RepoState::load(&f.dirs).unwrap().repos[ADDED], before);
    // The master switch, during the Add dialog's Fetch: the error says why, nothing is kept.
    let f = Fake::new();
    f.push_added("Alpha fixed");
    switch_off_after(&f, "repo", None);
    let e =
        f.b.preview_patch_repo(RepoUrlRequest {
            url: URL.into(),
            token: None,
        })
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::Cancelled, "{e:?}");
    assert!(e.message.contains("switched off"), "{}", e.message);
    assert_eq!(f.net.requests().len(), 1, "{:?}", f.net.requests());
    assert!(!RepoState::load(&f.dirs).unwrap().repos.contains_key(ADDED));
    assert!(
        !f.dirs
            .patch_repos_dir()
            .join(repo::store_folder(ADDED))
            .exists()
            || {
                std::fs::read_dir(f.dirs.patch_repos_dir().join(repo::store_folder(ADDED)))
                    .unwrap()
                    .next()
                    .is_none()
            }
    );
}

#[test]
fn a_check_that_runs_out_of_time_stops_between_requests() {
    let f = Fake::with_budget(Some(std::time::Duration::from_millis(150)));
    f.push_added("Alpha fixed");
    *f.hooked.delay.lock().unwrap() = std::time::Duration::from_millis(100);
    let e =
        f.b.preview_patch_repo(RepoUrlRequest {
            url: URL.into(),
            token: None,
        })
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::Cancelled, "{e:?}");
    assert!(e.message.contains("took longer than"), "{}", e.message);
    let n = f.net.requests().len();
    assert!(
        (1..=3).contains(&n),
        "stopped part way: {:?}",
        f.net.requests()
    );
    assert!(!RepoState::load(&f.dirs).unwrap().repos.contains_key(ADDED));
    // With time enough the same Fetch goes through. A fresh backend with the default
    // budget: 150 ms is too little for a whole Fetch on a slow CI runner.
    let f = Fake::new();
    f.push_added("Alpha fixed");
    let r =
        f.b.preview_patch_repo(RepoUrlRequest {
            url: URL.into(),
            token: None,
        })
        .unwrap();
    assert_eq!(r.key, ADDED);
}

#[test]
fn add_and_accept_of_a_commit_no_longer_waiting_are_stale() {
    let f = Fake::new();
    f.push_added("Alpha fixed");
    let r =
        f.b.preview_patch_repo(RepoUrlRequest {
            url: URL.into(),
            token: None,
        })
        .unwrap();
    let e =
        f.b.add_patch_repo(RepoCommitRequest {
            key: r.key.clone(),
            commit: "f".repeat(40),
        })
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::Stale, "{e:?}");
    // The review still reads, so the dialog can show it again.
    let again =
        f.b.review_patch_repo(RepoKeyRequest { key: ADDED.into() })
            .unwrap();
    assert_eq!(again.commit, r.commit);
    f.b.add_patch_repo(RepoCommitRequest {
        key: r.key.clone(),
        commit: r.commit.clone(),
    })
    .unwrap();
    f.push_added("Alpha newer");
    f.enable(ADDED, true);
    let e =
        f.b.accept_patch_repo(RepoCommitRequest {
            key: ADDED.into(),
            commit: r.commit.clone(),
        })
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::Stale, "{e:?}");
}

#[test]
fn damaged_pinned_files_are_a_load_error_not_a_check_error() {
    let f = Fake::new();
    f.push_added("Alpha fixed");
    let r = f.add();
    let dir = f
        .dirs
        .patch_repos_dir()
        .join(repo::store_folder(ADDED))
        .join(&r.commit);
    std::fs::remove_file(dir.join("fix.patch.toml")).unwrap();
    let v = f.b.list_patch_repos().unwrap();
    let row = v.repos.iter().find(|x| x.key == ADDED).unwrap();
    assert_eq!(row.error, None);
    assert_eq!(row.load_error.as_deref(), Some(repo::STORE_CHANGED));
    // The next check fetches the pinned commit again.
    f.enable(ADDED, true);
    let v = f.b.list_patch_repos().unwrap();
    let row = v.repos.iter().find(|x| x.key == ADDED).unwrap();
    assert_eq!(
        (row.error.as_deref(), row.load_error.as_deref()),
        (None, None)
    );
}

#[test]
fn a_bad_address_reads_as_the_add_dialog_says_it() {
    let f = Fake::new();
    // The words of `ADDRESS_SHAPE` in app/src/lib/patchrepos.ts.
    for url in ["https://gitlab.com/a/b", "https://github.com/a/x.git.git"] {
        let e =
            f.b.preview_patch_repo(RepoUrlRequest {
                url: url.into(),
                token: None,
            })
            .unwrap_err();
        assert_eq!(e.code, ErrorCode::Invalid);
        if url.contains("gitlab") {
            assert_eq!(
                e.message,
                "Only addresses like https://github.com/<owner>/<name> are accepted."
            );
        } else {
            assert!(
                e.message.ends_with("(it may not end in .git)."),
                "{}",
                e.message
            );
        }
    }
    assert!(f.net.requests().is_empty());
}

/// Every file under `dir` that holds `needle`.
fn files_with(dir: &std::path::Path, needle: &str) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            out.extend(files_with(&p, needle));
        } else if std::fs::read(&p)
            .is_ok_and(|b| b.windows(needle.len()).any(|w| w == needle.as_bytes()))
        {
            out.push(p);
        }
    }
    out
}

/// A private repo: the token waits in memory until Add stores it, is used for that repo only,
/// is in no file, view or log, and goes with the repo. Without it nothing is requested.
#[test]
fn a_private_repo_keeps_its_token_in_the_token_store_only() {
    let f = Fake::new();
    f.push_added("Fixed A");
    let secret = format!("github_pat_{}", "Zq7_".repeat(20));
    let slot = Slot::patch_repo(ADDED);
    let preview = |token: Option<&str>| {
        f.b.preview_patch_repo(RepoUrlRequest {
            url: URL.into(),
            token: token.map(str::to_string),
        })
    };
    let key = || RepoKeyRequest { key: ADDED.into() };

    // A classic token is refused before any request, and the error does not repeat it.
    let classic = format!("ghp_{}", "a".repeat(36));
    let e = preview(Some(&classic)).unwrap_err();
    assert_eq!(e.code, ErrorCode::Invalid);
    assert!(!e.message.contains(&classic));
    assert!(f.asked.lock().unwrap().is_empty());

    // Cancel forgets it: the next Fetch without a token is an unauthenticated one.
    preview(Some(&secret)).unwrap();
    assert_eq!(f.asked.lock().unwrap().len(), 1);
    assert_eq!(f.tokens.get(slot).unwrap(), None, "not stored before Add");
    f.b.cancel_patch_repo_preview(key()).unwrap();
    preview(None).unwrap();
    assert_eq!(f.asked.lock().unwrap().len(), 1);

    let r = preview(Some(&secret)).unwrap();
    let v =
        f.b.add_patch_repo(RepoCommitRequest {
            key: r.key,
            commit: r.commit,
        })
        .unwrap();
    assert!(v.repos.iter().find(|r| r.key == ADDED).unwrap().private);
    assert_eq!(f.tokens.get(slot).unwrap().unwrap().0, secret);
    f.enable(ADDED, true);
    f.check_now();
    let asked = f.asked.lock().unwrap().clone();
    assert!(
        asked
            .iter()
            .all(|a| *a == (ADDED.to_string(), secret.clone()))
    );
    let used = asked.len();
    assert!(used >= 3, "the check used it too");
    assert_eq!(
        files_with(&f.dirs.config, &secret),
        [] as [std::path::PathBuf; 0]
    );
    assert_eq!(
        files_with(&f.dirs.data, &secret),
        [] as [std::path::PathBuf; 0]
    );
    assert!(!format!("{v:?}").contains(&secret));
    assert!(Config::load(&f.dirs).unwrap().patch_repos.repo[0].private);
    // Nor in the diagnostics report or the Activity list.
    let report = f.b.export_diagnostics().unwrap();
    assert!(!report.text.contains(&secret));
    assert!(!report.text.contains("Zq7_"));
    let log = f.b.activity(500).unwrap();
    assert!(!log.is_empty());
    assert!(log.iter().all(|e| !e.message.contains("Zq7_")), "{log:?}");

    // Test: the saved token, or a typed one; two requests each, nothing saved.
    let test = |token: Option<&str>| {
        f.b.test_patch_repo_token(RepoTokenRequest {
            key: ADDED.into(),
            token: token.map(str::to_string),
        })
    };
    let said = test(None).unwrap();
    assert!(said.contains(ADDED) && !said.contains("Zq7_"), "{said}");
    let other = format!("github_pat_{}", "Yk3_".repeat(20));
    test(Some(&other)).unwrap();
    let asked = f.asked.lock().unwrap().clone();
    assert_eq!(asked.len(), used + 2);
    assert_eq!(asked[used], (ADDED.to_string(), secret.clone()));
    assert_eq!(asked[used + 1], (ADDED.to_string(), other.clone()));
    assert_eq!(
        f.tokens.get(slot).unwrap().unwrap().0,
        secret,
        "Test saves nothing"
    );
    let e = test(Some("ghp_classic0123456789012345678901234567")).unwrap_err();
    assert_eq!(e.code, ErrorCode::Invalid);
    assert!(!e.message.contains("ghp_classic"));
    let used = used + 2;

    // The token gone from this PC: said on the row, nothing requested without it.
    f.tokens.delete(slot).unwrap();
    let hits = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let n = hits.clone();
    *f.hooked.hook.lock().unwrap() = Some(Box::new(move |_| {
        n.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }));
    let v = f.check_now();
    let row = v.repos.iter().find(|r| r.key == ADDED).unwrap();
    assert!(
        row.error.as_ref().unwrap().contains("access token"),
        "{row:?}"
    );
    assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 0);
    assert_eq!(f.asked.lock().unwrap().len(), used);

    // A new one, then Remove deletes it.
    let set = |token: Option<&str>| {
        f.b.set_patch_repo_token(RepoTokenRequest {
            key: ADDED.into(),
            token: token.map(str::to_string),
        })
    };
    set(Some(&secret)).unwrap();
    assert!(f.tokens.get(slot).unwrap().is_some());
    let v = set(None).unwrap();
    assert!(!v.repos.iter().find(|r| r.key == ADDED).unwrap().private);
    assert_eq!(f.tokens.get(slot).unwrap(), None);
    set(Some(&secret)).unwrap();
    f.b.remove_patch_repo(key()).unwrap();
    assert_eq!(f.tokens.get(slot).unwrap(), None);
    assert_eq!(set(Some(&secret)).unwrap_err().code, ErrorCode::NotFound);
    assert_eq!(f.tokens.get(slot).unwrap(), None);
}

/// Fetch `URL` with `secret` and Add it.
fn add_private(f: &Fake, secret: &str) -> CmdResult<PatchReposView> {
    let r = f.b.preview_patch_repo(RepoUrlRequest {
        url: URL.into(),
        token: Some(secret.into()),
    })?;
    f.b.add_patch_repo(RepoCommitRequest {
        key: r.key,
        commit: r.commit,
    })
}

/// Review fix (1): no access token is left behind that no entry names.
#[test]
fn remove_deletes_the_token_even_when_the_private_flag_was_lost() {
    let f = Fake::new();
    f.push_added("Fixed A");
    let secret = format!("github_pat_{}", "Lf3_".repeat(20));
    add_private(&f, &secret).unwrap();
    // `private = true` lost: a hand edit, or an older config.toml put back.
    repo::update_config(&f.dirs, |p| {
        for e in &mut p.repo {
            e.private = false;
        }
        Ok(())
    })
    .unwrap();
    f.b.remove_patch_repo(RepoKeyRequest { key: ADDED.into() })
        .unwrap();
    assert_eq!(f.tokens.get(Slot::patch_repo(ADDED)).unwrap(), None);
}

#[test]
fn a_token_that_cannot_be_saved_adds_nothing() {
    let f = Fake::new();
    f.push_added("Fixed A");
    let secret = format!("github_pat_{}", "Nv5_".repeat(20));
    f.flaky
        .fail_set
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let e = add_private(&f, &secret).unwrap_err();
    assert!(!e.message.contains("Nv5_"), "{}", e.message);
    assert!(Config::load(&f.dirs).unwrap().patch_repos.repo.is_empty());
    assert_eq!(f.tokens.get(Slot::patch_repo(ADDED)).unwrap(), None);
}

/// The entry appeared meanwhile (another window, the command line): the waiting token is
/// forgotten, never stored under a public entry.
#[test]
fn add_over_an_entry_that_appeared_meanwhile_stores_no_token() {
    let f = Fake::new();
    f.push_added("Fixed A");
    let secret = format!("github_pat_{}", "Ew8_".repeat(20));
    let r =
        f.b.preview_patch_repo(RepoUrlRequest {
            url: URL.into(),
            token: Some(secret.clone()),
        })
        .unwrap();
    repo::update_config(&f.dirs, |p| {
        p.repo.push(starorg_core::config::RepoEntry {
            url: "https://github.com/someorg/their-patches".into(),
            enabled: false,
            private: false,
            extra: Default::default(),
        });
        Ok(())
    })
    .unwrap();
    let _ = f.b.add_patch_repo(RepoCommitRequest {
        key: r.key,
        commit: r.commit,
    });
    assert_eq!(f.tokens.get(Slot::patch_repo(ADDED)).unwrap(), None);
    assert!(!Config::load(&f.dirs).unwrap().patch_repos.repo[0].private);
}

/// Review fix (2): the token Fetch gave waits in memory for its Add only. Every failed Add
/// forgets it (a later Add of that preview is refused, never done as public), and it expires.
#[test]
fn a_waiting_token_is_forgotten_on_every_failed_add_and_expires() {
    let f = Fake::new();
    f.push_added("Fixed A");
    let secret = format!("github_pat_{}", "Wt2_".repeat(20));
    let r =
        f.b.preview_patch_repo(RepoUrlRequest {
            url: URL.into(),
            token: Some(secret.clone()),
        })
        .unwrap();
    let e =
        f.b.add_patch_repo(RepoCommitRequest {
            key: r.key.clone(),
            commit: "f".repeat(40),
        })
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::Stale);
    let e =
        f.b.add_patch_repo(RepoCommitRequest {
            key: r.key.clone(),
            commit: r.commit.clone(),
        })
        .unwrap_err();
    assert!(e.message.contains("access token"), "{}", e.message);
    assert!(Config::load(&f.dirs).unwrap().patch_repos.repo.is_empty());
    assert_eq!(f.tokens.get(Slot::patch_repo(ADDED)).unwrap(), None);
    f.b.cancel_patch_repo_preview(RepoKeyRequest { key: ADDED.into() })
        .unwrap();

    // Kept for a few minutes only: here none, so Add finds it gone.
    let f = Fake::build_with(None, None, |b| {
        b.with_waiting_token_ttl(std::time::Duration::ZERO)
    });
    f.push_added("Fixed A");
    let r =
        f.b.preview_patch_repo(RepoUrlRequest {
            url: URL.into(),
            token: Some(secret.clone()),
        })
        .unwrap();
    assert_eq!(f.asked.lock().unwrap().len(), 1, "Fetch itself used it");
    let e =
        f.b.add_patch_repo(RepoCommitRequest {
            key: r.key,
            commit: r.commit,
        })
        .unwrap_err();
    assert!(e.message.contains("access token"), "{}", e.message);
    assert!(Config::load(&f.dirs).unwrap().patch_repos.repo.is_empty());
    assert_eq!(f.tokens.get(Slot::patch_repo(ADDED)).unwrap(), None);
}

/// Review fix (9): Test checks it is the repository that was added, as a download does.
#[test]
fn test_refuses_another_repository_under_the_address() {
    let f = Fake::new();
    f.push_added("Fixed A");
    let secret = format!("github_pat_{}", "Fn6_".repeat(20));
    add_private(&f, &secret).unwrap();
    let test = || {
        f.b.test_patch_repo_token(RepoTokenRequest {
            key: ADDED.into(),
            token: None,
        })
    };
    let id = f
        .hooked
        .inner
        .repo(&RepoAddr::parse(URL).unwrap())
        .unwrap()
        .id;
    for (name, id) in [("someorg/other", id), ("SomeOrg/their-patches", id + 1)] {
        *f.hooked.answer_as.lock().unwrap() = Some(RepoInfo {
            id,
            full_name: name.into(),
        });
        let e = test().unwrap_err();
        assert!(
            e.message.contains("not the repository"),
            "{name}: {}",
            e.message
        );
    }
    *f.hooked.answer_as.lock().unwrap() = None;
    test().unwrap();
}

/// Review fix (12): a private repository's downloaded files are readable by their owner only.
#[cfg(unix)]
#[test]
fn a_private_repos_store_folder_is_owner_only() {
    use std::os::unix::fs::PermissionsExt;
    let f = Fake::new();
    f.push_added("Fixed A");
    let dir = f.dirs.patch_repos_dir().join(repo::store_folder(ADDED));
    let mode = |d: &std::path::Path| std::fs::metadata(d).unwrap().permissions().mode() & 0o777;
    let secret = format!("github_pat_{}", "Pm7_".repeat(20));
    let r =
        f.b.preview_patch_repo(RepoUrlRequest {
            url: URL.into(),
            token: Some(secret.clone()),
        })
        .unwrap();
    assert_eq!(mode(&dir), 0o700, "already at Fetch");
    f.b.add_patch_repo(RepoCommitRequest {
        key: r.key,
        commit: r.commit,
    })
    .unwrap();
    assert_eq!(mode(&dir), 0o700);
    // A public repo made private later: from then on.
    f.b.remove_patch_repo(RepoKeyRequest { key: ADDED.into() })
        .unwrap();
    f.add();
    f.b.set_patch_repo_token(RepoTokenRequest {
        key: ADDED.into(),
        token: Some(secret),
    })
    .unwrap();
    assert_eq!(mode(&dir), 0o700);
}

/// A locked keyring never blocks removing a public repo: it goes, and Activity says how to
/// delete a token that may be left. A private repo stays until its token is deleted.
#[test]
fn a_locked_keyring_blocks_removing_a_private_repo_only() {
    let f = Fake::new();
    f.push_added("Fixed A");
    f.add();
    f.flaky
        .fail_delete
        .store(true, std::sync::atomic::Ordering::SeqCst);
    f.b.remove_patch_repo(RepoKeyRequest { key: ADDED.into() })
        .unwrap();
    assert!(Config::load(&f.dirs).unwrap().patch_repos.repo.is_empty());
    let log = f.b.activity(50).unwrap();
    assert!(
        log.iter()
            .any(|e| e.message.contains(ADDED) && e.message.contains("could not be checked")),
        "{log:?}"
    );

    let f = Fake::new();
    f.push_added("Fixed A");
    let secret = format!("github_pat_{}", "Lk1_".repeat(20));
    add_private(&f, &secret).unwrap();
    f.flaky
        .fail_delete
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let e =
        f.b.remove_patch_repo(RepoKeyRequest { key: ADDED.into() })
            .unwrap_err();
    assert!(!e.message.contains("Lk1_"));
    assert_eq!(Config::load(&f.dirs).unwrap().patch_repos.repo.len(), 1);
    assert!(f.tokens.get(Slot::patch_repo(ADDED)).unwrap().is_some());
}
