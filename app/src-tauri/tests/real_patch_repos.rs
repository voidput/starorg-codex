//! Patch repos in the real backend (spec patch-repos), against core's in-memory transport:
//! no test reaches GitHub. A fake install in a temp folder as in `real_backend.rs`; the
//! stock text comes from the test source, so no Data.p4k is read and no worker runs. Names,
//! ids and text are invented.

use starorg_codex_app::contract::Backend;
use starorg_codex_app::contract::real::{
    DialogSlot, RealBackend, RealConfig, SourceFactory, StarOrgDeps, UPDATE_JSON,
};
use starorg_codex_app::contract::types::*;
use starorg_codex_app::update::{ReleaseFetch, Updater};
use starorg_core::appdirs::AppDirs;
use starorg_core::apply::Ctx;
use starorg_core::config::Config;
use starorg_core::discovery::{Channel, DiscoveryEnv, DiscoveryRequest};
use starorg_core::model::GameData;
use starorg_core::source::patch_repo::{
    self as repo, MemTransport, PatchRepoTransport, RepoState, RepoTarget,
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

/// The test source, with patch repos at `MemTransport`.
struct Sources(Arc<MemTransport>);

impl SourceFactory for Sources {
    fn source(&self, _: &AppDirs) -> Result<Box<dyn GameSource>, String> {
        Ok(Box::new(TestSource))
    }

    fn patch_repo_transport(&self) -> Option<Arc<dyn PatchRepoTransport + Send + Sync>> {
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
    b: RealBackend,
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
        let b = RealBackend::new(RealConfig {
            ctx,
            discovery: DiscoveryRequest {
                game_dir: Some(lib),
                prefix: None,
            },
            env: DiscoveryEnv::from_process(),
            source: Arc::new(Sources(net.clone())),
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
        let f = Self {
            _t: t,
            dirs,
            net,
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
            .preview_patch_repo(RepoUrlRequest { url: URL.into() })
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
        f.b.preview_patch_repo(RepoUrlRequest { url: URL.into() })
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
            f.b.preview_patch_repo(RepoUrlRequest { url: url.into() })
                .unwrap_err();
        assert_eq!(e.code, ErrorCode::Invalid, "{url}");
    }
    let e =
        f.b.preview_patch_repo(RepoUrlRequest {
            url: "https://gitlab.com/a/b".into(),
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
    f.b.preview_patch_repo(RepoUrlRequest { url: other.into() })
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
    assert_eq!(e.code, ErrorCode::Invalid);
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
    let mut cfg = Config::load(&f.dirs).unwrap();
    cfg.patch_repos.repo.push(starorg_core::config::RepoEntry {
        url: "https://github.com/cli/added".into(),
        enabled: false,
        extra: Default::default(),
    });
    cfg.save(&f.dirs).unwrap();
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
