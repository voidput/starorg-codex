//! The real backend against a synthetic fake install in a temp folder (issue #15).
//!
//! The tree is shaped like an install inside a Wine prefix (as in
//! `crates/starorg-cli/tests/common`), without symlinks so it runs on Windows too. The stock
//! text and GameData come from a test `SourceFactory`, so no Data.p4k is read and no worker
//! runs. App folders are under the temp folder; discovery is pinned to the fake install.
//! Names, ids and text are invented.

use starorg_codex_app::contract::Backend;
use starorg_codex_app::contract::real::UPDATE_JSON;
use starorg_codex_app::contract::real::{
    DialogSlot, Dialogs, DumpersDeps, FileFilter, RealBackend, RealConfig, SourceFactory,
    StarOrgDeps, UexDeps,
};
use starorg_codex_app::contract::types::*;
use starorg_codex_app::tokens::{Keyring, KeyringOrFile, Slot, TokenStore};
use starorg_codex_app::update::{ReleaseFetch, Updater};
use starorg_core::appdirs::AppDirs;
use starorg_core::apply::Ctx;
use starorg_core::discovery::{Channel, DiscoveryEnv, DiscoveryRequest};
use starorg_core::model::{Blueprint, GameData, Ship, ShipLoc};
use starorg_core::source::{Budget, GameSource, Loaded, Origin, SourceError};
use starorg_net::releases::Reply;
use starorg_net::starorg::mock::{MockServer, MockState};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

const BOM: &[u8] = b"\xEF\xBB\xBF";

fn stock_bytes() -> Vec<u8> {
    let mut v = BOM.to_vec();
    v.extend_from_slice(b"; synthetic stock-shaped file, filler text only\r\n");
    v.extend_from_slice(b"Frontend_PU_Version=Star Citizen Alpha 4.10\r\n");
    v.extend_from_slice(b"item_NameA=Filler Alpha\r\n");
    v.extend_from_slice(b"item_DescA,P=Filler desc ~mission(Location) <EM4>open tail\r\n");
    v.extend_from_slice(b"item_NameRifle=Fake Rifle Kestrel\r\n");
    v.extend_from_slice(b"fmt_key=Deals %i filler\r\n");
    v.extend_from_slice(
        b"vehicle_NameSYN_Alpha=Synthetic Alpha\r\nvehicle_NameSYN_Alpha_short=Alpha\r\n",
    );
    v.extend_from_slice(b"vehicle_NameSYN_Bravo,P=Synthetic Bravo\r\n");
    for i in 0..60 {
        v.extend_from_slice(format!("filler_key_{i:03}=Filler value {i}\r\n").as_bytes());
    }
    v
}

/// The loc-reference pass of the fake build: a rifle entity names `item_NameRifle`.
fn test_keyrefs() -> starorg_core::groups::KeyRefs {
    let mut b = starorg_core::groups::KeyRefsBuilder::new();
    b.add(
        starorg_core::groups::RefSource {
            struct_type: "EntityClassDefinition".into(),
            item_type: Some("WeaponPersonal".into()),
            size: Some(2),
            manufacturer: Some("KSAR".into()),
            folder: "entities/scitem/weapons".into(),
            ..Default::default()
        },
        ["@item_NameRifle"],
    );
    b.finish()
}

/// Stock text from memory and one blueprint whose product is named by `item_NameRifle`.
/// `.0`: milliseconds each load takes (a slow first read of Data.p4k); `.1` counts loads.
/// `.2`: a second blueprint of the rifle's name ([`TWIN`]) and the rifle's item record.
struct TestSource(u64, Arc<std::sync::atomic::AtomicUsize>, bool);

/// Record id of the second rifle, a GUID like the game's; its record is `bp_fake_rifle_b`.
const TWIN: &str = "0f0e0d0c-0000-4000-8000-00000000000b";

impl GameSource for TestSource {
    fn load(&self, ch: &Channel, _: &Budget) -> Result<Loaded, SourceError> {
        self.1.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        std::thread::sleep(std::time::Duration::from_millis(self.0));
        Ok(Loaded {
            base_ini: stock_bytes(),
            game_data: GameData {
                blueprints: [
                    ("bp_fake_rifle", "bp-fake-rifle"),
                    ("bp_fake_rifle_b", TWIN),
                ]
                .iter()
                .take(if self.2 { 2 } else { 1 })
                .map(|(record, id)| Blueprint {
                    record_name: format!("CraftingBlueprintRecord.{record}"),
                    id: (*id).into(),
                    produces_name_key: Some("item_NameRifle".into()),
                    ..Blueprint::default()
                })
                .collect(),
                item_names: self
                    .2
                    .then(|| starorg_core::model::ItemName {
                        class: "syn_rifle_01".into(),
                        name: "@item_NameRifle".into(),
                        desc: None,
                        kind: "WeaponPersonal".into(),
                    })
                    .into_iter()
                    .collect(),
                ships: ["SYN_Alpha", "SYN_Alpha_PU_AI", "SYN_Bravo"]
                    .iter()
                    .map(|r| Ship {
                        record_name: format!("EntityClassDefinition.{r}"),
                        loc: ShipLoc {
                            name: Some(format!("@vehicle_Name{}", &r[..9])),
                            ..ShipLoc::default()
                        },
                        manufacturer: Some("syn".into()),
                        ..Ship::default()
                    })
                    .collect(),
                // The extraction reads the build manifest too.
                build: ch.build.clone(),
                ..GameData::default()
            },
            keyrefs: Some(test_keyrefs()),
            origin: Origin::LocalExtraction {
                starbreaker_commit: "test".into(),
            },
            warnings: Vec::new(),
        })
    }
}

/// `.3`: [`TestSource`]'s twin. `.2`: a first-seen index served from memory (counts its requests); `None` = none.
#[derive(Clone, Default)]
struct TestSources(
    u64,
    Arc<std::sync::atomic::AtomicUsize>,
    Option<Arc<IndexServer>>,
    bool,
);

impl SourceFactory for TestSources {
    fn source(&self, _: &AppDirs) -> Result<Box<dyn GameSource>, String> {
        Ok(Box::new(TestSource(self.0, self.1.clone(), self.3)))
    }

    fn first_seen_transport(
        &self,
    ) -> Option<Box<dyn starorg_core::first_seen::IndexTransport + Send>> {
        self.2.clone().map(|s| {
            Box::new(IndexHandle(s)) as Box<dyn starorg_core::first_seen::IndexTransport + Send>
        })
    }
}

/// A synthetic first-seen index in memory: the test blueprint added in 5.0.
#[derive(Default)]
struct IndexServer {
    asked: std::sync::atomic::AtomicUsize,
}

const FIRST_SEEN: &str = r#"{"_schema": "first-seen@1", "builds": [
  {"build": "4.10.100.1", "version": "4.10", "channel": "LIVE", "patch": null},
  {"build": "5.0.100.2", "version": "5.0", "channel": "LIVE", "patch": null}],
  "kinds": {"blueprints": {"builds": [0, 1], "baseline": 0, "entries": {"bp-fake-rifle": [1, 1]}}}}"#;

/// The transport the backend gets: a handle on the shared [`IndexServer`].
struct IndexHandle(Arc<IndexServer>);

impl starorg_core::first_seen::IndexTransport for IndexHandle {
    fn index(&self, _max: u64) -> Result<Vec<u8>, SourceError> {
        self.0
            .asked
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(FIRST_SEEN.as_bytes().to_vec())
    }
}

struct Fake {
    _t: tempfile::TempDir,
    base: PathBuf,
    lib: PathBuf,
    dirs: AppDirs,
    backend: Arc<RealBackend>,
    pick: Arc<Mutex<Option<PathBuf>>>,
    /// The folder the last file picker was asked to open in (`None` = Downloads).
    pick_dir: Arc<Mutex<Option<Option<PathBuf>>>>,
    /// UEX at a scripted fake: no test ever reaches api.uexcorp.space.
    uex: Arc<FakeUex>,
}

fn manifest(branch: &str, change: u64, version: &str) -> String {
    format!(
        r#"{{"Data":{{"Branch":"{branch}","RequestedP4ChangeNum":"{change}","Version":"{version}"}}}}"#
    )
}

const LOGIN: &str = "<2026-03-02T10:00:00.000Z> [Notice] <AccountLoginCharacterStatus_Character> Character: createdAt 1 - updatedAt 2 - geid 300003 - accountId 900 - name Test_Pilot - state STATE_CURRENT [Team_GameServices][Login]\n";

impl Fake {
    /// StarOrg Tools at a closed loopback port: no test ever reaches the real servers.
    fn new() -> Self {
        Self::with_starorg("http://127.0.0.1:9")
    }

    fn with_starorg(starorg_base: &str) -> Self {
        Self::with(starorg_base, TestSources::default())
    }

    fn with(starorg_base: &str, sources: TestSources) -> Self {
        Self::with_tokens(starorg_base, sources, None)
    }

    /// With the StarOrg and UEX tokens in `tokens` (default: in memory).
    fn with_tokens(
        starorg_base: &str,
        sources: TestSources,
        tokens: Option<Arc<dyn TokenStore>>,
    ) -> Self {
        Self::with_files(starorg_base, sources, tokens, |_, _, _| {})
    }

    /// `prepare` puts files in place before the backend is built: the temp folder, the game
    /// folder (LIVE and PTU are there) and the app's folders.
    fn with_files(
        starorg_base: &str,
        sources: TestSources,
        tokens: Option<Arc<dyn TokenStore>>,
        prepare: impl FnOnce(&std::path::Path, &std::path::Path, &AppDirs),
    ) -> Self {
        let t = tempfile::tempdir().unwrap();
        let base = std::fs::canonicalize(t.path()).unwrap();
        let prefix = base.join("prefix");
        std::fs::create_dir_all(prefix.join("drive_c/users/Public")).unwrap();
        std::fs::write(prefix.join("system.reg"), "").unwrap();
        let lib = prefix.join("drive_c/Program Files/Roberts Space Industries/StarCitizen");
        for (ch, branch, change, version) in [
            ("LIVE", "sc-alpha-4.10.0", 13165946, "4.10.200.58746"),
            ("PTU", "sc-alpha-5.0.0-ptu", 13189690, "5.0.0.1"),
        ] {
            let d = lib.join(ch);
            std::fs::create_dir_all(d.join("Data")).unwrap();
            std::fs::write(d.join("Data.p4k"), b"fake archive").unwrap();
            std::fs::write(
                d.join("build_manifest.id"),
                manifest(branch, change, version),
            )
            .unwrap();
            std::fs::write(
                d.join("USER.cfg"),
                "g_language = english\r\nr_width = 2560\r\n",
            )
            .unwrap();
        }
        std::fs::write(
            lib.join("LIVE/Game.log"),
            format!("<2026-03-02T09:59:00.000Z> Log started\n{LOGIN}"),
        )
        .unwrap();
        let dirs = AppDirs::under(&base.join("app"));
        prepare(&base, &lib, &dirs);
        let mut ctx = Ctx::new(dirs.clone(), "0.0.0-test", "test");
        // The synthetic stock file is small; the real minimum is for real game files.
        ctx.min_stock_keys = 10;
        ctx.p4k_settle = std::time::Duration::from_millis(5);
        let slot = DialogSlot::default();
        let pick = Arc::new(Mutex::new(None));
        let pick_dir = Arc::new(Mutex::new(None));
        slot.set(SharedPick(pick.clone(), pick_dir.clone()));
        let backend = RealBackend::new(RealConfig {
            ctx,
            discovery: DiscoveryRequest {
                game_dir: Some(lib.clone()),
                prefix: None,
            },
            env: DiscoveryEnv::from_process(),
            source: Arc::new(sources),
            dialogs: slot,
        })
        // Never the network in tests: the update check gets a scripted GitHub.
        .with_updater(Updater::with_fetch(
            dirs.data.join(UPDATE_JSON),
            Box::new(FakeGitHub::default()),
        ))
        .with_starorg({
            let local = StarOrgDeps::local(
                starorg_base,
                Arc::new(starorg_net::starorg::mock::fake_browser),
            );
            match tokens {
                Some(tokens) => StarOrgDeps { tokens, ..local },
                None => local,
            }
        });
        let uex = Arc::new(FakeUex::default());
        let backend = Arc::new(backend.with_uex(UexDeps::with(uex.clone())));
        Self {
            _t: t,
            base,
            lib,
            dirs,
            backend,
            pick,
            pick_dir,
            uex,
        }
    }

    fn ini(&self, ch: &str) -> PathBuf {
        self.lib
            .join(ch)
            .join("Data/Localization/english/global.ini")
    }

    fn install_id(&self) -> String {
        self.backend.overview().unwrap().installs[0].id.clone()
    }

    fn live(&self) -> ChannelRef {
        ChannelRef {
            install: self.install_id(),
            channel: "LIVE".into(),
        }
    }

    fn setup_live(&self) -> SetupResult {
        self.backend
            .setup(SetupRequest {
                install: self.install_id(),
                channels: vec![
                    ChannelConsent {
                        channel: "LIVE".into(),
                        consent: true,
                        switch_language: false,
                    },
                    ChannelConsent {
                        channel: "PTU".into(),
                        consent: false,
                        switch_language: false,
                    },
                ],
                preset: Preset::Recommended,
                fix_known_bugs: true,
                component_tag_placement: TagPlacement::Prefix,
            })
            .unwrap()
    }

    fn apply(&self, dry_run: bool) -> (ApplyReport, Vec<JobProgress>) {
        let seen = Mutex::new(Vec::new());
        let r = self
            .backend
            .apply(
                ApplyRequest {
                    target: self.live(),
                    dry_run,
                    auto: None,
                },
                &|p| seen.lock().unwrap().push(p),
            )
            .unwrap();
        (r, seen.into_inner().unwrap())
    }
}

/// `Dialogs` over a shared cell, so a test can change the answer.
struct SharedPick(
    Arc<Mutex<Option<PathBuf>>>,
    Arc<Mutex<Option<Option<PathBuf>>>>,
);

impl Dialogs for SharedPick {
    fn pick_folder(&self, _: &str) -> Option<PathBuf> {
        None
    }
    fn pick_file(&self, _: &str, _: FileFilter) -> Option<PathBuf> {
        self.0.lock().unwrap().clone()
    }
    fn pick_file_in(
        &self,
        t: &str,
        f: FileFilter,
        dir: Option<&std::path::Path>,
    ) -> Option<PathBuf> {
        *self.1.lock().unwrap() = Some(dir.map(std::path::Path::to_path_buf));
        self.pick_file(t, f)
    }
    fn save_file(&self, _: &str, _: &str, _: FileFilter) -> Option<PathBuf> {
        None
    }
}

/// Apply refuses to run elevated (spec 11), and GitHub's Windows runners are administrators.
/// These tests turn on the test-hooks override (starorg-core's `test-hooks` feature, a
/// dev-dependency only) so the whole apply flow still runs there. Returns `false`: kept as a
/// function so each apply test states that it depends on the override.
fn elevated() -> bool {
    starorg_core::fsutil::test_allow_elevated(true);
    false
}

#[test]
fn first_run_lists_the_fake_install_unregistered() {
    let f = Fake::new();
    let o = f.backend.overview().unwrap();
    assert!(o.first_run);
    assert_eq!(o.installs.len(), 1);
    let i = &o.installs[0];
    assert!(!i.saved);
    assert!(i.id.starts_with("found-"), "{}", i.id);
    assert_eq!(i.found_by, FoundBy::GameDir);
    let names: Vec<&str> = i.channels.iter().map(|c| c.channel.as_str()).collect();
    assert_eq!(names, ["LIVE", "PTU"]);
    let live = &i.channels[0];
    assert_eq!(live.build.change, Some(13165946));
    assert_eq!(live.build.game_version.as_deref(), Some("4.10.0"));
    assert_eq!(live.status, ApplyState::NotApplied);
    assert_eq!(live.language, Language::English);
    assert!(!live.set_up);
    // Nothing is written by looking.
    assert!(!f.dirs.config.join("config.toml").exists());
}

#[test]
fn setup_plan_apply_status_remove_round_trip() {
    if elevated() {
        return;
    }
    let f = Fake::new();
    let stock = stock_bytes();

    // Review step: a dry-run build; no game file is written.
    let plan = f
        .backend
        .plan_setup(SetupRequest {
            install: f.install_id(),
            channels: vec![ChannelConsent {
                channel: "LIVE".into(),
                consent: true,
                switch_language: false,
            }],
            preset: Preset::Recommended,
            fix_known_bugs: true,
            component_tag_placement: TagPlacement::Prefix,
        })
        .unwrap();
    assert_eq!(plan.channels.len(), 1, "{plan:?}");
    assert!(plan.channels[0].target.ends_with("global.ini"));
    assert_eq!(plan.channels[0].user_cfg_line, None, "line already right");
    assert!(!f.ini("LIVE").exists());

    let s = f.setup_live();
    assert_eq!(s.set_up, ["LIVE"]);
    assert_eq!(s.skipped, ["PTU"]);
    let o = f.backend.overview().unwrap();
    assert!(!o.first_run);
    assert_eq!(o.default_channel.as_deref(), Some("LIVE"));
    assert_eq!(o.active_install.as_deref(), Some(s.install.as_str()));

    // Dry run: everything up to the write.
    let (r, _) = f.apply(true);
    assert_eq!(r.result, ApplyResult::DryRun, "{r:?}");
    assert!(!f.ini("LIVE").exists());

    // Apply: progress in order, the stock bytes (no generator has data here), Applied.
    let (r, events) = f.apply(false);
    assert_eq!(r.result, ApplyResult::Applied, "{r:?}");
    assert!(
        r.backup
            .as_deref()
            .is_some_and(|b| b.ends_with("-pre-existing"))
    );
    assert_eq!(std::fs::read(f.ini("LIVE")).unwrap(), stock);
    let phases: Vec<(u32, JobPhase)> = events.iter().map(|e| (e.step, e.phase)).collect();
    assert_eq!(
        phases,
        [
            (1, JobPhase::Running),
            (2, JobPhase::Running),
            (3, JobPhase::Done)
        ]
    );
    assert!(
        events
            .iter()
            .all(|e| !e.cancellable && e.kind == JobKind::Apply)
    );
    let st = f.backend.channel_status(f.live()).unwrap();
    assert_eq!(st.status, ApplyState::Applied);
    assert!(st.set_up);
    assert_eq!(st.cache, CacheState::Fresh);
    assert_eq!(
        st.applied_build.as_ref().and_then(|b| b.change),
        Some(13165946)
    );
    assert_eq!(
        st.last_apply.as_ref().map(|l| l.result),
        Some(ApplyResult::Applied)
    );
    // Again: nothing changed, the backup of identical bytes is not repeated.
    let backups = f.backend.list_backups(f.live()).unwrap();
    assert_eq!(backups.backups.len(), 1);
    assert!(backups.offers.remove);

    // Strings: the table is the merged output.
    let page = f
        .backend
        .query_strings(StringsQuery {
            target: f.live(),
            search: "filler alpha".into(),
            sources: vec![],
            categories: vec![],
            changed_only: false,
            sort: StringSort::Key,
            offset: 0,
            limit: 50,
            groups: vec![],
            manufacturers: vec![],
            sizes: vec![],
            group_by: GroupBy::Type,
        })
        .unwrap();
    // The name key, and the description key through its owner (Strings owners).
    assert_eq!(page.total, 2);
    assert_eq!(page.rows[0].key, "item_DescA,P");
    assert_eq!(page.rows[1].key, "item_NameA");
    let owner = |r: &StringRow| r.owner.as_deref().cloned().unwrap();
    assert_eq!(
        (owner(&page.rows[0]).name, owner(&page.rows[0]).field),
        ("Filler Alpha".to_string(), Some(OwnerField::Description))
    );
    assert_eq!(owner(&page.rows[1]).kind, OwnerKind::Named);
    // Groups (addendum 8): the app-started extraction ran the loc-reference pass.
    assert_eq!(page.group_state, GroupState::Exact);
    assert_eq!(page.rows[1].group, "items/misc");
    let rifle_query = |f: &Fake| StringsQuery {
        target: f.live(),
        search: String::new(),
        sources: vec![],
        categories: vec![],
        changed_only: false,
        sort: StringSort::Group,
        offset: 0,
        limit: 1000,
        groups: vec!["fps-weapons".into()],
        manufacturers: vec![],
        sizes: vec![2],
        group_by: GroupBy::Size,
    };
    let rifle = f.backend.query_strings(rifle_query(&f)).unwrap();
    assert_eq!(rifle.total, 1, "{:?}", rifle.rows);
    let r = &rifle.rows[0];
    assert_eq!(
        (r.key.as_str(), r.group.as_str()),
        ("item_NameRifle", "fps-weapons/weapons")
    );
    assert_eq!(r.size, Some(2));
    // KSAR has no manufacturer_NameKSAR in the fake stock: no manufacturer facet.
    assert_eq!(r.manufacturer, None);
    assert!(rifle.groups.iter().any(|g| g.id == "2" && g.count == 1));
    // Named by its own text; no GameData record in the fake build.
    assert_eq!(owner(r).name, "Fake Rifle Kestrel", "{:?}", r.owner);
    // A key nobody owns: the readable key.
    let filler = f
        .backend
        .query_strings(StringsQuery {
            search: "filler_key_007".into(),
            sort: StringSort::Owner,
            group_by: GroupBy::None,
            groups: vec![],
            sizes: vec![],
            ..rifle_query(&f)
        })
        .unwrap();
    let o = owner(&filler.rows[0]);
    assert_eq!(
        (o.kind, o.name.as_str()),
        (OwnerKind::Key, "filler · key 007")
    );
    assert_eq!(rifle.groups.last().unwrap().id, "none");
    let fmt = f
        .backend
        .query_strings(StringsQuery {
            target: f.live(),
            search: "fmt_key".into(),
            sources: vec![],
            categories: vec![],
            changed_only: false,
            sort: StringSort::Key,
            offset: 0,
            limit: 5,
            groups: vec![],
            manufacturers: vec![],
            sizes: vec![],
            group_by: GroupBy::None,
        })
        .unwrap();
    assert_eq!(fmt.rows[0].group, "other");
    assert!(fmt.groups.is_empty());
    assert_eq!(
        f.backend.read_string_groups(f.live()).unwrap(),
        GroupState::Exact
    );

    // An override is checked with M1's rules, then makes the channel stale.
    let bad = f
        .backend
        .set_override(OverrideRequest {
            target: f.live(),
            key: "fmt_key".into(),
            value: "Deals filler".into(),
        })
        .unwrap();
    assert!(!bad.accepted);
    assert_eq!(bad.rule, Some(OverrideRule::FormatSpecifiers));
    let ok = f
        .backend
        .set_override(OverrideRequest {
            target: f.live(),
            key: "item_namea".into(),
            value: "Filler Alpha Prime".into(),
        })
        .unwrap();
    assert!(ok.accepted, "{ok:?}");
    let d = ok.detail.unwrap();
    assert_eq!(d.row.result, "Filler Alpha Prime");
    assert_eq!(d.row.source, StringSource::Edited);
    assert!(matches!(
        f.backend.channel_status(f.live()).unwrap().status,
        ApplyState::Stale { ref reasons } if reasons.iter().any(|r| r == "overrides")
    ));
    assert_eq!(
        f.backend.list_overrides(f.live()).unwrap()[0].key,
        "item_NameA"
    );
    f.backend
        .reset_override(KeyRequest {
            target: f.live(),
            key: "item_NameA".into(),
        })
        .unwrap();
    assert_eq!(
        f.backend.channel_status(f.live()).unwrap().status,
        ApplyState::Applied
    );

    // Profile: M2 fields round-trip through profile.toml.
    let mut p = f.backend.get_profile(f.live()).unwrap();
    assert_eq!(p.preset, Some(Preset::Recommended));
    p.ships = false;
    p.tags.components.enclosing = TagEnclosing::Round;
    p.lines_off = vec!["components.health".into()];
    let saved = f
        .backend
        .save_profile(SaveProfileRequest {
            target: f.live(),
            profile: p.clone(),
        })
        .unwrap();
    assert_eq!(saved.preset, None);
    assert!(!saved.ships);
    assert_eq!(saved.tags.components.enclosing, TagEnclosing::Round);
    assert_eq!(saved.lines_off, ["components.health"]);
    let mut bad_header = saved.clone();
    bad_header.header = "<EM4>stats".into();
    let e = f
        .backend
        .save_profile(SaveProfileRequest {
            target: f.live(),
            profile: bad_header,
        })
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::Invalid);
    assert_eq!(
        f.backend.get_profile(f.live()).unwrap(),
        saved,
        "refused save kept the old one"
    );

    // Remove: back to stock (no file), status Not applied.
    let r = f
        .backend
        .remove_changes(RemoveRequest {
            target: f.live(),
            allow_foreign: false,
        })
        .unwrap();
    assert_eq!(r.result, ApplyResult::Removed, "{r:?}");
    assert!(!f.ini("LIVE").exists());
    assert_eq!(
        f.backend.channel_status(f.live()).unwrap().status,
        ApplyState::NotApplied
    );
}

/// "Apply automatically" (spec apply-on-game-close): the channel's change key moves with the
/// settings and stays put otherwise, and an apply the app started by itself is the same apply
/// plus one Activity line with no job (the Backups timeline reads the apply line).
#[test]
fn change_key_follows_the_settings_and_an_automatic_apply_says_so() {
    if elevated() {
        return;
    }
    let f = Fake::new();
    f.setup_live();
    let key = || f.backend.channel_status(f.live()).unwrap().change_key;
    let first = key();
    assert!(first.is_some());
    assert_eq!(key(), first, "nothing changed: same key");
    let mut p = f.backend.get_profile(f.live()).unwrap();
    p.ships = !p.ships;
    f.backend
        .save_profile(SaveProfileRequest {
            target: f.live(),
            profile: p,
        })
        .unwrap();
    let second = key();
    assert!(
        second.is_some() && second != first,
        "a settings change: a new key"
    );

    let r = f
        .backend
        .apply(
            ApplyRequest {
                target: f.live(),
                dry_run: false,
                auto: Some(AutoApply::GameClosed),
            },
            &|_| {},
        )
        .unwrap();
    assert_eq!(r.result, ApplyResult::Applied, "{r:?}");
    assert!(f.ini("LIVE").exists());
    assert_eq!(
        key(),
        second,
        "applying does not change what it is made from"
    );
    let log = f.backend.activity(10).unwrap();
    let line = log
        .iter()
        .find(|e| e.message == "LIVE: Applied automatically (game closed)")
        .unwrap_or_else(|| panic!("{log:?}"));
    assert_eq!(line.job, None);
    assert!(
        log.iter()
            .any(|e| e.job == Some(JobKind::Apply) && e.message.starts_with("LIVE: applied")),
        "the usual apply line is kept: {log:?}"
    );
}

/// A dataset build folder holding one stamped dataset, last used `secs` ago.
fn aged_dataset_folder(dir: &std::path::Path, secs: u64) {
    let keyed = starorg_mcp::stamps::data_dir(dir);
    std::fs::create_dir_all(&keyed).unwrap();
    std::fs::write(starorg_mcp::stamps::file(dir, "game-ships"), "{}").unwrap();
    starorg_mcp::stamps::write(dir, "game-ships", starorg_mcp::stamps::LOCAL, None).unwrap();
    let t = std::time::SystemTime::now() - std::time::Duration::from_secs(secs);
    for e in std::fs::read_dir(&keyed).unwrap().flatten() {
        std::fs::File::options()
            .write(true)
            .open(e.path())
            .unwrap()
            .set_modified(t)
            .unwrap();
    }
    for d in [&keyed, dir] {
        let mut o = std::fs::File::options();
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            o.write(true).custom_flags(0x0200_0000);
        }
        #[cfg(not(windows))]
        o.read(true);
        o.open(d).unwrap().set_modified(t).unwrap();
    }
}

/// "Clean up old game data caches" in the real backend: what stays is judged from every
/// channel of the install found (LIVE and PTU here, set up or not), and only the folders
/// the user confirmed go; the result is said once in Activity.
#[test]
fn old_game_data_caches_go_only_when_confirmed() {
    let f = Fake::new();
    let cache = f.dirs.cache.join("mcp");
    let ch = |name: &str, build: &str| starorg_mcp::store::ChannelSource {
        name: name.into(),
        p4k: f.lib.join(name).join("Data.p4k"),
        build: Some(build.into()),
        dir: f.lib.join(name),
        data_dir: None,
        dump_only: false,
    };
    const DAY: u64 = 24 * 3600;
    let live = starorg_mcp::store::build_dir_in(&cache, &ch("LIVE", "4.10.200.58746"));
    let ptu = starorg_mcp::store::build_dir_in(&cache, &ch("PTU", "5.0.0.1"));
    aged_dataset_folder(&live, 0);
    aged_dataset_folder(&ptu, 30 * DAY);
    let previous = cache.join("LIVE/4.10.199.1-0a0a0a0a");
    let older = cache.join("LIVE/4.9.0.1-0b0b0b0b");
    let gone = cache.join("HOTFIX/1.0.0.1-01010101");
    aged_dataset_folder(&previous, DAY);
    aged_dataset_folder(&older, 2 * DAY);
    aged_dataset_folder(&gone, 30 * DAY);
    let listed = f.backend.storage_old_caches().unwrap();
    assert!(listed.installs_known);
    let mut names: Vec<String> = listed
        .rows
        .iter()
        .map(|r| format!("{}/{}", r.channel, r.folder))
        .collect();
    names.sort();
    assert_eq!(
        names,
        ["HOTFIX/1.0.0.1-01010101", "LIVE/4.9.0.1-0b0b0b0b"],
        "PTU (installed, not set up) and LIVE's previous build stay"
    );
    // The user confirmed LIVE's row only (the list showed only that, say).
    let c = f
        .backend
        .storage_clean_old_caches(CleanOldCachesRequest {
            folders: vec![OldCacheRef {
                channel: "LIVE".into(),
                folder: "4.9.0.1-0b0b0b0b".into(),
            }],
        })
        .unwrap();
    assert_eq!((c.removed, c.unconfirmed, c.not_old), (1, 1, 0));
    assert!(!older.exists());
    for d in [&live, &ptu, &previous, &gone] {
        assert!(d.is_dir(), "{}", d.display());
    }
    let said: Vec<String> = f
        .backend
        .activity(50)
        .unwrap()
        .into_iter()
        .map(|e| e.message)
        .filter(|m| m.starts_with("Clean up old game data caches"))
        .collect();
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(
        said[0].contains("removed 1 folder(s)") && said[0].contains("LIVE 4.9.0.1-0b0b0b0b"),
        "{said:?}"
    );
}

/// The Commodities screen says "needs reading again" for a dataset another version of the
/// app read, and Activity says why, once (the screen asks on every refresh).
#[test]
fn a_refused_dataset_is_outdated_and_activity_says_why() {
    let f = Fake::new();
    let cache = f.dirs.cache.join("mcp");
    let live = starorg_mcp::store::build_dir_in(
        &cache,
        &starorg_mcp::store::ChannelSource {
            name: "LIVE".into(),
            p4k: f.lib.join("LIVE/Data.p4k"),
            build: Some("4.10.200.58746".into()),
            dir: f.lib.join("LIVE"),
            data_dir: None,
            dump_only: false,
        },
    );
    std::fs::create_dir_all(starorg_mcp::stamps::data_dir(&live)).unwrap();
    std::fs::write(starorg_mcp::stamps::file(&live, "game-commodities"), "{}").unwrap();
    let mut stamp =
        starorg_mcp::stamps::write(&live, "game-commodities", starorg_mcp::stamps::LOCAL, None)
            .unwrap();
    stamp.code = "0000000000000000".into();
    std::fs::write(
        starorg_mcp::stamps::path(&live, "game-commodities"),
        serde_json::to_vec(&stamp).unwrap(),
    )
    .unwrap();
    for _ in 0..3 {
        let d = f
            .backend
            .commodity_list(CommodityListRequest {
                target: Some(f.live()),
            })
            .unwrap();
        assert_eq!(serde_json::json!(d.state), "outdated");
    }
    let said: Vec<String> = f
        .backend
        .activity(50)
        .unwrap()
        .into_iter()
        .map(|e| e.message)
        .filter(|m| m.contains("game-commodities"))
        .collect();
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(
        said[0].contains("another version of StarOrg Codex"),
        "{said:?}"
    );
}

#[test]
fn apply_while_the_channel_lock_is_held_is_skipped_with_a_reason() {
    if elevated() {
        return;
    }
    let f = Fake::new();
    let s = f.setup_live();
    let _held = starorg_core::lock::try_lock(&f.dirs.channel_lock(&s.install, "LIVE")).unwrap();
    let (r, events) = f.apply(false);
    assert_eq!(r.result, ApplyResult::Skipped);
    assert!(
        r.reason
            .as_deref()
            .unwrap()
            .contains("another StarOrg Codex run"),
        "{r:?}"
    );
    assert!(!f.ini("LIVE").exists());
    assert_eq!(events.last().unwrap().phase, JobPhase::Done);
}

/// The wizard's Enhancements step on a first run (Windows report: an empty preview column). The
/// install is not saved and its game data not read, so the preview is an empty list -- not an
/// error -- and the UI must say why. The Review dry run (plan_setup) reads the data; after it the
/// same request has items, still under the `found-...` id the wizard holds.
#[test]
fn preview_is_empty_until_the_dry_run_reads_the_game_data() {
    if elevated() {
        return;
    }
    let f = Fake::new();
    let found = f.install_id();
    assert!(found.starts_with("found-"), "{found}");
    let req = || PreviewRequest {
        target: ChannelRef {
            install: found.clone(),
            channel: "LIVE".into(),
        },
        profile: None,
        preset: Some(Preset::Recommended),
        component_tag_placement: TagPlacement::Prefix,
    };
    let cache = |f: &Fake| f.backend.overview().unwrap().installs[0].channels[0].cache;
    assert_eq!(f.backend.build_preview(req()).unwrap(), Vec::new());
    assert_eq!(
        cache(&f),
        CacheState::Missing,
        "empty because nothing was read"
    );
    assert!(
        !f.dirs.config.join("config.toml").exists(),
        "a preview saves nothing"
    );

    f.backend
        .plan_setup(SetupRequest {
            install: found.clone(),
            channels: vec![ChannelConsent {
                channel: "LIVE".into(),
                consent: true,
                switch_language: false,
            }],
            preset: Preset::Recommended,
            fix_known_bugs: true,
            component_tag_placement: TagPlacement::Prefix,
        })
        .unwrap();
    assert_eq!(
        cache(&f),
        CacheState::Fresh,
        "the dry run read and kept the game data"
    );
    // The same request now builds from the read data (the fake build has no stat rows, so the
    // list itself may stay empty; the UI tells "not read" from "nothing to show" by the cache).
    f.backend.build_preview(req()).unwrap();
    assert!(!f.ini("LIVE").exists(), "nothing written to the game");
}

/// Enhancements' "Read game data": a new build (cache missing) is read without an apply,
/// as an `extract` job, and nothing in the game folder changes.
#[test]
fn read_game_data_fills_the_cache_without_touching_the_game() {
    if elevated() {
        return;
    }
    let f = Fake::new();
    let found = ChannelRef {
        install: f.install_id(),
        channel: "LIVE".into(),
    };
    assert_eq!(
        f.backend
            .read_game_data(ReadGameDataRequest { target: found })
            .unwrap_err()
            .code,
        ErrorCode::NeedsDecision,
        "not set up"
    );
    f.setup_live();
    let ini = std::fs::read(f.ini("LIVE")).ok();
    // A patch: another Data.p4k, so the cache is for an old build.
    std::fs::write(f.lib.join("LIVE/Data.p4k"), b"fake archive, next build").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    let cache = |f: &Fake| f.backend.channel_status(f.live()).unwrap().cache;
    assert_ne!(cache(&f), CacheState::Fresh);
    let s = f
        .backend
        .read_game_data(ReadGameDataRequest { target: f.live() })
        .unwrap();
    assert_eq!(s.cache, CacheState::Fresh);
    assert_eq!(cache(&f), CacheState::Fresh);
    assert_eq!(
        std::fs::read(f.ini("LIVE")).ok(),
        ini,
        "game text unchanged"
    );
    let log = f.backend.activity(20).unwrap();
    assert!(
        log.iter()
            .any(|l| l.job == Some(JobKind::Extract) && l.message == "Read the game data of LIVE")
    );
    assert!(f.backend.overview().unwrap().job.is_none());
}

/// Review asks again while the wizard's first read still runs (a choice changed, or Enhancements'
/// "Read game data now" was still going): the second plan_setup waits for the first read and
/// uses it, instead of skipping with "another extraction is running" and zero counts.
#[test]
fn concurrent_plan_setup_waits_for_the_running_read() {
    if elevated() {
        return;
    }
    let src = TestSources(400, Arc::default(), None, false);
    let f = Arc::new(Fake::with("http://127.0.0.1:9", src.clone()));
    let req = {
        let id = f.install_id();
        move || SetupRequest {
            install: id.clone(),
            channels: vec![ChannelConsent {
                channel: "LIVE".into(),
                consent: true,
                switch_language: false,
            }],
            preset: Preset::Recommended,
            fix_known_bugs: true,
            component_tag_placement: TagPlacement::Prefix,
        }
    };
    let runs: Vec<_> = (0..3)
        .map(|_| {
            let (f, r) = (f.clone(), req.clone());
            std::thread::spawn(move || f.backend.plan_setup(r()).unwrap())
        })
        .collect();
    for h in runs {
        let plan = h.join().unwrap();
        assert!(plan.warnings.is_empty(), "{:?}", plan.warnings);
        assert_eq!(plan.channels.len(), 1);
    }
    assert_eq!(
        src.1.load(std::sync::atomic::Ordering::SeqCst),
        1,
        "one read, shared"
    );
}

/// Another process (a launch hook, the CLI) holds the extraction lock: plan_setup says Busy (the
/// wizard retries) rather than an Ok plan with zero counts.
#[test]
fn plan_setup_while_another_process_reads_is_busy() {
    if elevated() {
        return;
    }
    let f = Fake::new();
    let held = starorg_core::lock::try_lock(&f.dirs.extract_lock()).unwrap();
    let r = f.backend.plan_setup(SetupRequest {
        install: f.install_id(),
        channels: vec![ChannelConsent {
            channel: "LIVE".into(),
            consent: true,
            switch_language: false,
        }],
        preset: Preset::Recommended,
        fix_known_bugs: true,
        component_tag_placement: TagPlacement::Prefix,
    });
    assert_eq!(r.unwrap_err().code, ErrorCode::Busy);
    drop(held);
}

#[test]
fn apply_before_setup_needs_setup_and_writes_nothing() {
    let f = Fake::new();
    let (r, _) = f.apply(false);
    assert_eq!(r.result, ApplyResult::NeedsSetup, "{r:?}");
    assert!(!f.ini("LIVE").exists());
}

const SC_EXPORT: &str = r#"{"version": 1, "exportedAt": "2026-03-03T12:00:00Z", "blueprints": [
    {"name": "[L] Fake Rifle Kestrel", "completed": true, "favorite": true},
    {"name": "Unknown Thing", "completed": true, "favorite": false},
    {"name": "Only Tracked", "completed": false, "favorite": false}
  ]}"#;

#[test]
fn smart_citizen_import_dry_run_reports_and_writes_nothing() {
    let f = Fake::new();
    let s = f.setup_live();
    let export = f.base.join("owned-blueprints.json");
    std::fs::write(&export, SC_EXPORT).unwrap();
    let req = |dry_run| ImportRequest {
        target: f.live(),
        character: "300003".into(),
        dry_run,
        reuse_last: false,
        replace: false,
    };

    // No file chosen: cancelled, nothing read.
    let e = f.backend.import_smart_citizen(req(true)).unwrap_err();
    assert_eq!(e.code, ErrorCode::Cancelled);

    *f.pick.lock().unwrap() = Some(export.clone());
    let r = f.backend.import_smart_citizen(req(true)).unwrap();
    assert!(r.dry_run);
    assert_eq!(r.file, "owned-blueprints.json");
    assert_eq!(r.total, 3);
    assert_eq!(r.not_completed, 1);
    assert_eq!(r.imported.len(), 1, "{r:?}");
    assert_eq!(r.unmatched, ["Unknown Thing"]);
    assert!(!r.empty_catalog);
    let set = f
        .dirs
        .channel_dir(&s.install, "LIVE")
        .join("blueprints/300003.json");
    assert!(!set.exists(), "dry run wrote {}", set.display());

    // For real: the confirm step reads the file the dry run just read, with no second
    // picker (none is answered now), and the character owns it.
    *f.pick.lock().unwrap() = None;
    let r = f
        .backend
        .import_smart_citizen(ImportRequest {
            reuse_last: true,
            ..req(false)
        })
        .unwrap();
    assert_eq!(r.file, "owned-blueprints.json");
    assert_eq!(r.imported.len(), 1);
    let owned = f
        .backend
        .owned_blueprints(CharacterRequest {
            target: f.live(),
            character: "300003".into(),
        })
        .unwrap();
    assert_eq!(owned.len(), 1);
    assert!(owned[0].favorite);
    assert!(owned[0].sources.iter().any(|s| s == "import:smart-citizen"));
    let chars = f.backend.list_characters(f.live()).unwrap();
    assert_eq!(chars.characters.len(), 1);
    assert_eq!(chars.characters[0].owned, 1);
    assert_eq!(chars.active.mode, CharacterMode::Auto);
    assert_eq!(chars.active.resolved.as_deref(), Some("300003"));

    // The finder: the build's catalogue (cached by the import) with the owner, and every
    // other channel without a catalogue until its build is read. Ownership stays per channel.
    let all = f
        .backend
        .blueprint_finder(BlueprintFinderRequest {
            install: f.live().install,
            channels: vec![],
        })
        .unwrap();
    let live = all.channels.iter().find(|c| c.channel == "LIVE").unwrap();
    assert_eq!((live.catalog, live.characters, live.owned), (Some(1), 1, 1));
    assert!(
        all.channels
            .iter()
            .filter(|c| c.channel != "LIVE")
            .all(|c| c.catalog.is_none() && c.owned == 0)
    );
    let rifle = all
        .rows
        .iter()
        .find(|r| r.name == "Fake Rifle Kestrel")
        .unwrap();
    assert_eq!(rifle.record.as_deref(), Some("bp_fake_rifle"));
    // The first build this install reads is only a baseline in its own record: "or earlier",
    // never "added in" (no index here: a test source downloads nothing).
    let added = rifle.added.as_ref().expect("recorded locally");
    assert!(added.at_or_before);
    assert_eq!(
        (added.version.as_str(), added.origin),
        ("4.10", AddedOrigin::Local)
    );
    assert!(f.dirs.data.join("first-seen-local.json").is_file());
    assert!(!f.dirs.cache.join("first-seen").exists(), "nothing fetched");
    // Reading creates nothing for channels without blueprint data.
    for c in all.channels.iter().filter(|c| c.channel != "LIVE") {
        let d = f
            .dirs
            .channel_dir(&s.install, &c.channel)
            .join("blueprints");
        assert!(!d.exists(), "finder created {}", d.display());
    }
    assert_eq!(rifle.channels, ["LIVE"]);
    assert_eq!(rifle.owners.len(), 1);
    assert_eq!(
        (
            rifle.owners[0].channel.as_str(),
            rifle.owners[0].character.as_str()
        ),
        ("LIVE", "300003")
    );
    assert!(rifle.owners[0].favorite);
    // The catalogue is kept per build; a second call answers from memory, same rows.
    let again = f
        .backend
        .blueprint_finder(BlueprintFinderRequest {
            install: f.live().install,
            channels: vec!["LIVE".into()],
        })
        .unwrap();
    assert_eq!(again.rows, all.rows);
}

/// HOTFIX blueprints count for LIVE. The store an older version kept for HOTFIX is merged into
/// LIVE's on the first read (old files left, a marker beside them, Activity says so), HOTFIX
/// shows LIVE's characters with a note, LIVE goes stale for the owned blueprints, and a
/// blueprint in HOTFIX's log lands in LIVE's store.
#[test]
fn hotfix_blueprints_count_for_live() {
    if elevated() {
        return;
    }
    let f = Fake::new();
    let hot = f.lib.join("HOTFIX");
    std::fs::create_dir_all(hot.join("Data")).unwrap();
    std::fs::write(hot.join("Data.p4k"), b"fake archive").unwrap();
    std::fs::write(
        hot.join("build_manifest.id"),
        manifest("sc-alpha-4.10.1", 13165950, "4.10.201.1"),
    )
    .unwrap();
    let s = f.setup_live();
    let (r, _) = f.apply(false);
    assert_eq!(r.result, ApplyResult::Applied, "{r:?}");

    let old = f.dirs.channel_dir(&s.install, "HOTFIX").join("blueprints");
    std::fs::create_dir_all(&old).unwrap();
    std::fs::write(
        old.join("characters.json"),
        r#"{"characters": {"300003": {"account_id": "900", "name": "Test_Pilot", "last_seen": "2026-03-01T10:00:00.000Z"}}, "repair": 1}"#,
    )
    .unwrap();
    std::fs::write(
        old.join("300003.json"),
        r#"{"schema": 1, "geid": "300003", "entries": {"fake rifle kestrel": {"name": "Fake Rifle Kestrel",
            "sources": [{"kind": "log", "time": "2026-03-01T10:05:00.000Z", "file": "Game.log"}]}}}"#,
    )
    .unwrap();
    let hot_ref = ChannelRef {
        install: f.install_id(),
        channel: "HOTFIX".into(),
    };
    let v = f.backend.list_characters(hot_ref.clone()).unwrap();
    assert_eq!(v.shared_with.as_deref(), Some("LIVE"));
    assert_eq!(v.characters.len(), 1, "{v:?}");
    assert_eq!(v.characters[0].owned, 1);
    let l = f.backend.list_characters(f.live()).unwrap();
    assert_eq!(l.shared_with, None);
    assert_eq!(l.characters[0].owned, 1);
    let live_bp = f.dirs.channel_dir(&s.install, "LIVE").join("blueprints");
    assert!(live_bp.join("300003.json").is_file());
    assert!(old.join("300003.json").is_file(), "the old file stays");
    assert!(old.join("merged-into-live.json").is_file());
    assert!(
        f.backend
            .activity(50)
            .unwrap()
            .iter()
            .any(|e| e.message.contains("HOTFIX blueprints now count for LIVE")),
        "Activity says so"
    );
    assert!(matches!(
        f.backend.channel_status(f.live()).unwrap().status,
        ApplyState::Stale { ref reasons } if reasons.iter().any(|r| r == "owned blueprints")
    ));

    // Played on HOTFIX: its log goes to LIVE's store, read from either channel's screen.
    std::fs::write(
        hot.join("Game.log"),
        format!(
            "{LOGIN}<2026-03-03T10:00:00.000Z> [Notice] <SHUDEvent_OnNotification> Added notification \"Received Blueprint: Fake Pistol: \" [62] to queue. New queue size: 3, MissionId: [0] [Team_CoreGameplayFeatures][Missions][Comms]\n"
        ),
    )
    .unwrap();
    let l = f.backend.list_characters(f.live()).unwrap();
    assert_eq!(l.characters[0].owned, 2, "{l:?}");
    let names: Vec<String> = f
        .backend
        .owned_blueprints(CharacterRequest {
            target: hot_ref,
            character: "300003".into(),
        })
        .unwrap()
        .into_iter()
        .map(|b| b.name)
        .collect();
    assert_eq!(names, ["Fake Pistol", "Fake Rifle Kestrel"]);
    assert!(
        !old.join("scan.json").exists(),
        "nothing more goes to HOTFIX's own folder"
    );
}

/// The store v0.2.0 left after a character reset: the same account and name under an old
/// geid holding the import, the new geid (the newest session) empty. On first load the
/// store is backed up and merged once, Activity says so, the channel shows stale for the
/// owned blueprints, and a re-import reads the remembered file with no picker.
#[test]
fn an_old_store_with_a_reset_character_is_repaired_once() {
    if elevated() {
        return;
    }
    let f = Fake::new();
    let s = f.setup_live();
    let export = f.base.join("owned-blueprints.json");
    std::fs::write(&export, SC_EXPORT).unwrap();
    let bp = f.dirs.channel_dir(&s.install, "LIVE").join("blueprints");
    std::fs::create_dir_all(&bp).unwrap();
    std::fs::write(
        bp.join("characters.json"),
        r#"{"characters": {
            "100001": {"account_id": "900", "name": "Test_Pilot", "last_seen": "2026-01-01T00:00:00.000Z"},
            "300003": {"account_id": "900", "name": "Test_Pilot\r", "last_seen": "2026-03-02T10:00:00.000Z"}}}"#,
    )
    .unwrap();
    std::fs::write(
        bp.join("100001.json"),
        r#"{"schema": 1, "geid": "100001", "entries": {"fake rifle kestrel": {"name": "Fake Rifle Kestrel",
            "ids": ["bp_rifle"], "sources": [{"kind": "import:smart-citizen", "time": "2026-01-05T00:00:00Z"}]}}}"#,
    )
    .unwrap();
    let (r, _) = f.apply(false);
    assert_eq!(r.result, ApplyResult::Applied, "{r:?}");

    let v = f.backend.list_characters(f.live()).unwrap();
    assert_eq!(v.characters.len(), 1, "{v:?}");
    assert_eq!(v.characters[0].id, "300003");
    assert_eq!(v.characters[0].name, "Test_Pilot");
    assert_eq!(v.characters[0].owned, 1);
    assert_eq!(v.notice, None);
    let backups: Vec<_> = std::fs::read_dir(bp.join("backups")).unwrap().collect();
    assert_eq!(backups.len(), 1);
    let log = f.backend.activity(20).unwrap();
    let line = log
        .iter()
        .find(|e| {
            e.message
                .contains("Owned blueprints updated for this version")
        })
        .expect("one activity line");
    assert!(
        line.message.contains("Merged 2 characters into 1"),
        "{}",
        line.message
    );
    // Auto already fell back to the old geid (it owned the import), so the apply above
    // marked it; the merge keeps the same set: nothing to re-apply.
    assert_eq!(
        f.backend.channel_status(f.live()).unwrap().status,
        ApplyState::Applied
    );

    // Once: a second load changes nothing more.
    f.backend.list_characters(f.live()).unwrap();
    assert_eq!(std::fs::read_dir(bp.join("backups")).unwrap().count(), 1);
    let again = f.backend.activity(50).unwrap();
    assert_eq!(
        again
            .iter()
            .filter(|e| e.message.contains("Owned blueprints updated"))
            .count(),
        1
    );

    // reuse_last reads the file the last real import read (import.json); before any import,
    // or when that file is gone, it opens the picker.
    let req = |dry_run, reuse_last, replace| ImportRequest {
        target: f.live(),
        character: "100001".into(),
        dry_run,
        reuse_last,
        replace,
    };
    let e = f
        .backend
        .import_smart_citizen(req(true, true, false))
        .unwrap_err();
    assert_eq!(
        e.code,
        ErrorCode::Cancelled,
        "nothing imported yet: the picker, cancelled"
    );
    assert_eq!(
        *f.pick_dir.lock().unwrap(),
        Some(None),
        "no import yet: the picker opens in Downloads, never another tool's folder"
    );
    *f.pick.lock().unwrap() = Some(export.clone());
    let r = f
        .backend
        .import_smart_citizen(req(true, true, false))
        .unwrap();
    assert_eq!(r.known, ["[L] Fake Rifle Kestrel"], "{r:?}");
    // A dry run remembers nothing; the real import does.
    assert_eq!(
        f.backend.list_characters(f.live()).unwrap().last_import,
        None
    );
    f.backend
        .import_smart_citizen(req(false, false, false))
        .unwrap();
    *f.pick.lock().unwrap() = None;
    assert_eq!(
        f.backend
            .list_characters(f.live())
            .unwrap()
            .last_import
            .as_deref(),
        Some("owned-blueprints.json")
    );
    std::fs::write(&export, r#"{"version": 1, "blueprints": []}"#).unwrap();
    let r = f
        .backend
        .import_smart_citizen(req(true, true, true))
        .unwrap();
    assert_eq!(r.removed, ["Fake Rifle Kestrel"], "{r:?}");
    let r = f
        .backend
        .import_smart_citizen(req(false, true, true))
        .unwrap();
    assert_eq!(r.removed.len(), 1);
    // The owned set changed: the channel offers a re-apply.
    assert!(matches!(
        f.backend.channel_status(f.live()).unwrap().status,
        ApplyState::Stale { ref reasons } if reasons.iter().any(|r| r == "owned blueprints")
    ));
    // The remembered file moved away: the picker again (here: cancelled).
    let moved = f.base.join("moved.json");
    std::fs::rename(&export, &moved).unwrap();
    let e = f
        .backend
        .import_smart_citizen(req(true, true, false))
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::Cancelled);
    *f.pick.lock().unwrap() = Some(moved.clone());
    let r = f
        .backend
        .import_smart_citizen(req(true, true, false))
        .unwrap();
    assert_eq!(r.file, "moved.json");
    // The picker opened in the folder of the last import (ours, from import.json).
    // Compare the plain form: on Windows the app strips the `\\?\` prefix (fsutil::canonicalize).
    let plain = starorg_core::fsutil::canonicalize(&f.base).unwrap();
    assert_eq!(*f.pick_dir.lock().unwrap(), Some(Some(plain)));
    assert_eq!(
        f.backend.list_characters(f.live()).unwrap().characters[0].owned,
        0
    );

    // Re-scan: dry run first, then for real; the log has no blueprints, nothing to change.
    let r = f
        .backend
        .rescan_logs(RescanRequest {
            target: f.live(),
            dry_run: true,
            replace: false,
        })
        .unwrap();
    assert!(r.dry_run && r.files_read == 1, "{r:?}");
    assert!(
        r.characters
            .iter()
            .all(|c| c.added.is_empty() && c.removed.is_empty())
    );
}

/// Reset blueprints: the dry run writes nothing, the real one removes what was received up
/// to the day given, keeps the rest, and backs the store up. A bad date and an unknown
/// character are refused.
#[test]
fn reset_character_removes_the_past_and_keeps_the_rest() {
    if elevated() {
        return;
    }
    let f = Fake::new();
    let s = f.setup_live();
    let data = f.dirs.channel_dir(&s.install, "LIVE");
    let bp = data.join("blueprints");
    std::fs::create_dir_all(&bp).unwrap();
    std::fs::write(
        bp.join("characters.json"),
        r#"{"repair": 1, "characters": {
            "100001": {"account_id": "800", "name": "Test_Pilot", "last_seen": "2026-06-01T00:00:00.000Z"}}}"#,
    )
    .unwrap();
    std::fs::write(
        bp.join("100001.json"),
        r#"{"schema": 1, "geid": "100001", "entries": {
            "fake rifle kestrel": {"name": "Fake Rifle Kestrel",
              "sources": [{"kind": "import:smart-citizen", "time": "2026-01-05T00:00:00Z"}]},
            "test helmet": {"name": "Test Helmet",
              "sources": [{"kind": "starorg:Test Org", "time": "2026-05-20T10:00:00Z"}]}}}"#,
    )
    .unwrap();
    let req = |before: Option<&str>, dry_run| ResetCharacterRequest {
        target: f.live(),
        character: "100001".into(),
        before: before.map(Into::into),
        dry_run,
    };
    let set = || std::fs::read_to_string(bp.join("100001.json")).unwrap();
    let before = set();
    let r = f
        .backend
        .reset_character(req(Some("2026-05-01"), true))
        .unwrap();
    assert!(r.dry_run && r.name == "Test_Pilot", "{r:?}");
    assert_eq!((r.before, r.after), (2, 1));
    assert_eq!(r.removed, ["Fake Rifle Kestrel"]);
    assert_eq!(r.at, "2026-05-01T00:00:00Z");
    assert_eq!(set(), before, "dry run: nothing written");
    assert!(!bp.join("backups").exists());

    let e = f
        .backend
        .reset_character(req(Some("last week"), false))
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::Invalid);
    let e = f
        .backend
        .reset_character(ResetCharacterRequest {
            character: "999".into(),
            ..req(None, false)
        })
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::NotFound);
    assert_eq!(set(), before);

    let r = f
        .backend
        .reset_character(req(Some("2026-05-01"), false))
        .unwrap();
    assert_eq!(r.removed, ["Fake Rifle Kestrel"]);
    assert!(set().contains("Test Helmet") && !set().contains("Kestrel"));
    assert!(
        set().contains(r#""reset_at": "2026-05-01T00:00:00Z""#),
        "{}",
        set()
    );
    assert_eq!(std::fs::read_dir(bp.join("backups")).unwrap().count(), 1);

    // No day given: now, so nothing is left.
    let r = f.backend.reset_character(req(None, false)).unwrap();
    assert_eq!((r.before, r.after), (1, 0));
    let mine = f.backend.list_characters(f.live()).unwrap();
    let me = mine.characters.iter().find(|c| c.id == "100001").unwrap();
    assert_eq!(me.owned, 0);
}

fn mark(
    f: &Fake,
    target: ChannelRef,
    blueprint: &str,
    owned: bool,
) -> CmdResult<SetBlueprintOwnedResult> {
    f.backend.set_blueprint_owned(SetBlueprintOwnedRequest {
        target,
        character: "300003".into(),
        blueprint: blueprint.into(),
        owned,
    })
}

fn rifle_owners(f: &Fake, channel: &str) -> Vec<BlueprintOwner> {
    let all = f
        .backend
        .blueprint_finder(BlueprintFinderRequest {
            install: f.install_id(),
            channels: vec![channel.into()],
        })
        .unwrap();
    let r = all.rows.iter().find(|r| r.key == "bp-fake-rifle");
    r.map(|r| r.owners.clone()).unwrap_or_default()
}

fn stale_owned(f: &Fake) -> bool {
    matches!(
        f.backend.channel_status(f.live()).unwrap().status,
        ApplyState::Stale { ref reasons } if reasons.iter().any(|r| r == "owned blueprints")
    )
}

/// "I own this": the chosen blueprint counts for the character, says who said so and when it
/// was marked (not when it was received), asks for a re-apply, and Remove takes it back. A
/// repeat, a refusal and a busy store write nothing.
#[test]
fn a_blueprint_marked_by_hand_counts_until_the_mark_is_removed() {
    if elevated() {
        return;
    }
    let f = Fake::new();
    let s = f.setup_live();
    // The build is not read yet: refused in words.
    let e = mark(&f, f.live(), "bp-fake-rifle", true).unwrap_err();
    assert_eq!(e.code, ErrorCode::NotFound);
    assert!(e.message.contains("not read yet"), "{}", e.message);
    f.apply(false);
    assert_eq!(
        f.backend.list_characters(f.live()).unwrap().characters[0].owned,
        0
    );
    assert!(!stale_owned(&f));
    let file = f
        .dirs
        .channel_dir(&s.install, "LIVE")
        .join("blueprints/300003.json");
    for (bp, who) in [("bp-other", "300003"), ("bp-fake-rifle", "999")] {
        let e = f
            .backend
            .set_blueprint_owned(SetBlueprintOwnedRequest {
                target: f.live(),
                character: who.into(),
                blueprint: bp.into(),
                owned: true,
            })
            .unwrap_err();
        assert_eq!(e.code, ErrorCode::NotFound, "{bp} {who}");
    }
    let held = starorg_core::lock::try_lock(&f.dirs.blueprint_lock(&s.install, "LIVE")).unwrap();
    let e = mark(&f, f.live(), "bp-fake-rifle", true).unwrap_err();
    assert_eq!(e.code, ErrorCode::Busy);
    drop(held);
    assert!(
        !std::fs::read_to_string(&file)
            .unwrap_or_default()
            .contains("manual")
    );

    // By record name as well as by id.
    let r = mark(&f, f.live(), "BP_FAKE_RIFLE", true).unwrap();
    assert_eq!(
        r,
        SetBlueprintOwnedResult {
            channel: "LIVE".into(),
            character: "300003".into(),
            character_name: "Test_Pilot".into(),
            name: "Fake Rifle Kestrel".into(),
            owned: true,
            changed: true,
        }
    );
    let o = rifle_owners(&f, "LIVE");
    assert_eq!(o.len(), 1);
    assert_eq!(
        (o[0].sources.as_slice(), o[0].acquired.as_deref()),
        (&["manual".to_string()][..], None)
    );
    assert!(o[0].marked.is_some() && !o[0].ambiguous);
    assert_eq!(
        f.backend.list_characters(f.live()).unwrap().characters[0].owned,
        1
    );
    assert!(stale_owned(&f), "a re-apply is offered");
    let text = std::fs::read(&file).unwrap();
    let r = mark(&f, f.live(), "bp-fake-rifle", true).unwrap();
    assert!(!r.changed && r.owned);
    assert_eq!(std::fs::read(&file).unwrap(), text);

    // Applied with it, then the log line arrives: one entry more about the same blueprint.
    f.apply(false);
    assert!(!stale_owned(&f));
    let log = f.lib.join("LIVE/Game.log");
    let mut t = std::fs::read_to_string(&log).unwrap();
    t.push_str(&bp_line("2026-03-02T10:05:00.000Z", "Fake Rifle Kestrel"));
    std::fs::write(&log, t).unwrap();
    let chars = f.backend.list_characters(f.live()).unwrap();
    assert_eq!(chars.characters[0].owned, 1);
    let o = rifle_owners(&f, "LIVE");
    assert_eq!(o[0].acquired.as_deref(), Some("2026-03-02T10:05:00.000Z"));
    assert_eq!(o[0].sources.len(), 2, "{o:?}");
    // Remove takes the mark only, and cannot un-own what the log proves.
    for changed in [true, false] {
        let r = mark(&f, f.live(), "bp-fake-rifle", false).unwrap();
        assert_eq!((r.changed, r.owned), (changed, true));
    }
    assert_eq!(rifle_owners(&f, "LIVE")[0].sources, ["log"]);
}

/// A mark outlives Re-scan game logs and a Smart Citizen re-import, both with Replace; a
/// character reset clears it, and it can be set again after.
#[test]
fn a_mark_by_hand_survives_replace_and_not_a_reset() {
    if elevated() {
        return;
    }
    let f = Fake::new();
    f.setup_live();
    f.apply(false);
    f.backend.list_characters(f.live()).unwrap();
    mark(&f, f.live(), "bp-fake-rifle", true).unwrap();
    for replace in [false, true] {
        let r = f
            .backend
            .rescan_logs(RescanRequest {
                target: f.live(),
                dry_run: false,
                replace,
            })
            .unwrap();
        assert!(r.characters.iter().all(|c| c.removed.is_empty()), "{r:?}");
        assert_eq!(rifle_owners(&f, "LIVE")[0].sources, ["manual"]);
    }
    let export = f.base.join("owned-blueprints.json");
    std::fs::write(&export, r#"{"version": 1, "blueprints": []}"#).unwrap();
    *f.pick.lock().unwrap() = Some(export);
    let r = f
        .backend
        .import_smart_citizen(ImportRequest {
            target: f.live(),
            character: "300003".into(),
            dry_run: false,
            reuse_last: false,
            replace: true,
        })
        .unwrap();
    assert!(r.removed.is_empty(), "{r:?}");
    assert_eq!(rifle_owners(&f, "LIVE").len(), 1);

    let r = f
        .backend
        .reset_character(ResetCharacterRequest {
            target: f.live(),
            character: "300003".into(),
            before: None,
            dry_run: false,
        })
        .unwrap();
    assert_eq!(r.removed, ["Fake Rifle Kestrel"]);
    assert!(rifle_owners(&f, "LIVE").is_empty());
    // Most likely in the same second as the reset.
    assert!(mark(&f, f.live(), "bp-fake-rifle", true).unwrap().changed);
    f.backend
        .rescan_logs(RescanRequest {
            target: f.live(),
            dry_run: false,
            replace: true,
        })
        .unwrap();
    assert_eq!(rifle_owners(&f, "LIVE")[0].sources, ["manual"]);
    let r = mark(&f, f.live(), "bp-fake-rifle", false).unwrap();
    assert!(r.changed && !r.owned);
    assert!(rifle_owners(&f, "LIVE").is_empty());
}

/// HOTFIX has LIVE's store: a mark made there counts for LIVE.
#[test]
fn a_mark_on_hotfix_is_lives() {
    if elevated() {
        return;
    }
    let f = Fake::new();
    add_channel(&f, "HOTFIX");
    let s = f.setup_live();
    f.apply(false);
    f.backend.list_characters(f.live()).unwrap();
    let hot = ChannelRef {
        install: f.install_id(),
        channel: "HOTFIX".into(),
    };
    f.backend
        .read_game_data(ReadGameDataRequest {
            target: hot.clone(),
        })
        .unwrap();
    let r = mark(&f, hot.clone(), "bp-fake-rifle", true).unwrap();
    assert_eq!((r.channel.as_str(), r.changed), ("HOTFIX", true));
    assert_eq!(rifle_owners(&f, "LIVE").len(), 1);
    assert!(stale_owned(&f));
    let own = f.dirs.channel_dir(&s.install, "HOTFIX").join("blueprints");
    assert!(!own.join("300003.json").exists());
    assert!(mark(&f, f.live(), "bp-fake-rifle", false).unwrap().changed);
    assert!(rifle_owners(&f, "HOTFIX").is_empty());
}

/// A StarOrg push sends a marked blueprint like any owned one, without a received time; the
/// click itself sends nothing.
#[test]
fn a_mark_by_hand_is_pushed_without_a_received_time() {
    if elevated() {
        return;
    }
    let m = starorg_server();
    let f = Fake::with_tokens(&m.base, TestSources::default(), None);
    std::fs::write(f.lib.join("LIVE/Game.log"), LOGIN).unwrap();
    f.setup_live();
    f.apply(false);
    f.backend.list_characters(f.live()).unwrap();
    set_sync(&f, true, |s| {
        s.push_blueprints = true;
        s.auto_sync = true;
    });
    f.backend.starorg_login("LIVE".into()).unwrap();
    assert_eq!(
        f.backend.starorg_status("LIVE".into()).unwrap().push_count,
        0
    );
    let before = m.requests().len();
    mark(&f, f.live(), "bp-fake-rifle", true).unwrap();
    f.backend.auto_tick_with(&|_, _, _| false);
    assert_eq!(m.requests().len(), before, "the click sends nothing");
    assert_eq!(
        f.backend.starorg_status("LIVE".into()).unwrap().push_count,
        1
    );

    let r = f.backend.starorg_push("LIVE".into()).unwrap();
    assert_eq!(
        (r.sent, r.added.as_slice()),
        (1, &["Fake Rifle Kestrel".to_string()][..])
    );
    assert!(r.unmatched.is_empty());
    let body = m
        .requests()
        .into_iter()
        .rev()
        .find(|q| q.method == "POST" && q.path.ends_with("/my-blueprints"))
        .unwrap()
        .body;
    assert!(body.contains("\"blueprint_ids\":[10]"), "{body}");
    assert!(!body.contains("202"), "no date of any kind: {body}");
}

/// Two blueprints share the name: the marked one is pushed by its record, not by the name (the
/// id is a GUID the server does not know), and never the other one when the server lacks it.
#[test]
fn a_mark_is_pushed_as_that_blueprint_or_not_at_all() {
    if elevated() {
        return;
    }
    let row = |id: i64, k: &str| serde_json::json!({"id": id, "k": k, "n": "Fake Rifle Kestrel"});
    let (a, b) = (row(10, "bp_fake_rifle"), row(11, "bp_fake_rifle_b"));
    for (lookup, want) in [(vec![a.clone(), b], Some("[11]")), (vec![a], None)] {
        let mut st = MockState::default();
        st.lookup = lookup;
        let m = MockServer::with(st);
        let sources = TestSources(0, Arc::default(), None, true);
        let f = Fake::with_tokens(&m.base, sources, None);
        std::fs::write(f.lib.join("LIVE/Game.log"), LOGIN).unwrap();
        f.setup_live();
        f.apply(false);
        f.backend.list_characters(f.live()).unwrap();
        set_sync(&f, true, |s| s.push_blueprints = true);
        f.backend.starorg_login("LIVE".into()).unwrap();
        mark(&f, f.live(), TWIN, true).unwrap();
        assert!(rifle_owners(&f, "LIVE").is_empty(), "the other rifle");
        let r = f.backend.starorg_push("LIVE".into()).unwrap();
        let sent = m
            .requests()
            .into_iter()
            .rev()
            .find(|q| q.method == "POST" && q.path.ends_with("/my-blueprints"));
        match want {
            Some(ids) => {
                assert!(r.unmatched.is_empty(), "{r:?}");
                let body = sent.unwrap().body;
                assert!(body.contains(&format!("\"blueprint_ids\":{ids}")), "{body}");
            }
            None => {
                assert_eq!((r.sent, r.unmatched.len()), (0, 1), "{r:?}");
                assert!(sent.is_none());
            }
        }
    }
}

/// All channels joins a character another channel merged: its kept id is taken here too, where
/// the store knows only the older one, and the mark comes back off either.
#[test]
fn a_mark_finds_a_character_merged_on_another_channel() {
    if elevated() {
        return;
    }
    let f = Fake::new();
    add_channel(&f, "PTU");
    let s = f.setup_live();
    f.apply(false);
    f.backend.list_characters(f.live()).unwrap();
    let ptu = f.dirs.channel_dir(&s.install, "PTU").join("blueprints");
    std::fs::create_dir_all(&ptu).unwrap();
    std::fs::write(
        ptu.join("characters.json"),
        r#"{"repair": 1, "aliases": {"300003": "300009"}, "characters": {
            "300009": {"account_id": "900", "name": "Test_Pilot", "last_seen": "2026-04-02T10:00:00.000Z"}}}"#,
    )
    .unwrap();
    let by = |owned: bool, who: &str| {
        f.backend.set_blueprint_owned(SetBlueprintOwnedRequest {
            target: f.live(),
            character: who.into(),
            blueprint: "bp-fake-rifle".into(),
            owned,
        })
    };
    let all = f
        .backend
        .blueprint_finder(BlueprintFinderRequest {
            install: f.install_id(),
            channels: vec!["LIVE".into(), "PTU".into()],
        })
        .unwrap();
    assert!(
        all.characters
            .iter()
            .any(|c| c.id == "300009" && c.channels.contains(&"LIVE".to_string())),
        "{:?}",
        all.characters
    );
    let r = by(true, "300009").unwrap();
    assert!(r.changed && r.owned);
    assert_eq!(r.character, "300003");
    assert!(!by(true, "300003").unwrap().changed);
    assert!(by(false, "300009").unwrap().changed);
    assert!(rifle_owners(&f, "LIVE").is_empty());
    assert_eq!(by(true, "300008").unwrap_err().code, ErrorCode::NotFound);
}

/// A reset that also changed the account (nothing proves one character): no merge, but
/// auto uses the character that owns something and says so; a setting naming a merged geid
/// shows the kept one.
#[test]
fn auto_falls_back_and_settings_follow_merges() {
    if elevated() {
        return;
    }
    let f = Fake::new();
    let s = f.setup_live();
    let data = f.dirs.channel_dir(&s.install, "LIVE");
    let bp = data.join("blueprints");
    std::fs::create_dir_all(&bp).unwrap();
    std::fs::write(
        bp.join("characters.json"),
        r#"{"repair": 1, "characters": {
            "100001": {"account_id": "800", "name": "Test_Pilot", "last_seen": "2026-01-01T00:00:00.000Z"}}}"#,
    )
    .unwrap();
    std::fs::write(
        bp.join("100001.json"),
        r#"{"schema": 1, "geid": "100001", "entries": {"fake rifle kestrel": {"name": "Fake Rifle Kestrel",
            "sources": [{"kind": "import:smart-citizen", "time": "2026-01-05T00:00:00Z"}]}}}"#,
    )
    .unwrap();
    // The log's login (geid 300003, account 900) is the newest session and owns nothing.
    let v = f.backend.list_characters(f.live()).unwrap();
    assert_eq!(v.characters.len(), 2, "{v:?}");
    assert_eq!(v.active.resolved.as_deref(), Some("100001"));
    assert_eq!(v.active.fallback_from.as_deref(), Some("300003"));
    let n = v.notice.unwrap();
    assert!(
        n.contains("on different accounts") && n.contains("Any of my characters"),
        "{n}"
    );
    let (r, _) = f.apply(false);
    assert_eq!(r.result, ApplyResult::Applied, "{r:?}");
    assert_eq!(
        f.backend.channel_status(f.live()).unwrap().status,
        ApplyState::Applied
    );

    // Without account ids the notice does not claim different accounts.
    std::fs::write(
        bp.join("characters.json"),
        r#"{"repair": 1, "characters": {
            "100001": {"name": "Test_Pilot", "last_seen": "2026-01-01T00:00:00.000Z"},
            "300003": {"account_id": "900", "name": "Test_Pilot", "last_seen": "2026-03-02T10:00:00.000Z"}}}"#,
    )
    .unwrap();
    let n = f.backend.list_characters(f.live()).unwrap().notice.unwrap();
    assert!(
        !n.contains("different accounts") && n.contains("do not show"),
        "{n}"
    );

    // A manual pick of a merged geid shows (and is saved as) the kept one.
    std::fs::write(
        bp.join("characters.json"),
        r#"{"repair": 1, "aliases": {"100001": "300003"}, "characters": {
            "300003": {"account_id": "900", "name": "Test_Pilot", "last_seen": "2026-03-02T10:00:00.000Z"}}}"#,
    )
    .unwrap();
    let mut st = starorg_core::state::ChannelState::load(&data).unwrap();
    st.active_character = Some("100001".into());
    st.save(&data).unwrap();
    let v = f.backend.list_characters(f.live()).unwrap();
    assert_eq!(v.active.mode, CharacterMode::Manual);
    assert_eq!(v.active.character.as_deref(), Some("300003"));
    assert_eq!(
        starorg_core::state::ChannelState::load(&data)
            .unwrap()
            .active_character
            .as_deref(),
        Some("300003")
    );

    // Another character's set unreadable (truncated) and an odd id the repair kept: the
    // view, the status and the apply still work; the apply says what was not read.
    std::fs::write(
        bp.join("characters.json"),
        r#"{"repair": 1, "characters": {
            "100001": {"name": "Old_Pilot", "last_seen": "2026-01-01T00:00:00.000Z"},
            "ab-c": {"name": "Odd_Pilot", "last_seen": "2026-02-01T00:00:00.000Z"},
            "300003": {"account_id": "900", "name": "Test_Pilot", "last_seen": "2026-03-02T10:00:00.000Z"}}}"#,
    )
    .unwrap();
    std::fs::write(bp.join("100001.json"), b"{\"schema\": 1, \"entries\": {").unwrap();
    let mut st = starorg_core::state::ChannelState::load(&data).unwrap();
    st.active_character = None;
    st.save(&data).unwrap();
    let v = f.backend.list_characters(f.live()).unwrap();
    assert_eq!(v.characters.len(), 3);
    assert_eq!(v.active.resolved.as_deref(), Some("300003"));
    f.backend.channel_status(f.live()).unwrap();
    let (r, _) = f.apply(false);
    let unread: Vec<_> = r
        .warnings
        .iter()
        .filter(|w| w.kind == "owned-unread")
        .collect();
    assert_eq!(unread.len(), 2, "{:?}", r.warnings);
}

fn bp_line(t: &str, name: &str) -> String {
    format!(
        "<{t}> [Notice] <SHUDEvent_OnNotification> Added notification \"Received Blueprint: {name}: \" [7] to queue. New queue size: 1 [Team_CoreGameplayFeatures][Missions][Comms]\n"
    )
}

/// A StarOrg stand-in whose lookup knows the fake build's rifle by name.
fn starorg_server() -> MockServer {
    let mut st = MockState::default();
    st.lookup
        .push(serde_json::json!({"id": 10, "k": "bp_fake_rifle", "n": "Fake Rifle Kestrel"}));
    MockServer::with(st)
}

fn set_sync(f: &Fake, on: bool, edit: impl FnOnce(&mut StarOrgSettings)) -> Settings {
    let mut s = f.backend.get_settings().unwrap();
    s.network.starorg = on;
    edit(&mut s.starorg);
    f.backend.save_settings(s).unwrap()
}

/// Test_Pilot received the rifle and one blueprint StarOrg does not know.
fn starorg_fake(m: &MockServer) -> Fake {
    starorg_fake_with(m, None)
}

/// [`starorg_fake`] with the tokens in `tokens`.
fn starorg_fake_with(m: &MockServer, tokens: Option<Arc<dyn TokenStore>>) -> Fake {
    let f = Fake::with_tokens(&m.base, TestSources::default(), tokens);
    std::fs::write(
        f.lib.join("LIVE/Game.log"),
        format!(
            "<2026-03-02T09:59:00.000Z> Log started\n{LOGIN}{}{}",
            bp_line("2026-03-02T10:05:00.000Z", "Fake Rifle Kestrel"),
            bp_line("2026-03-02T10:06:00.000Z", "Unknown Test Visor"),
        ),
    )
    .unwrap();
    f.setup_live();
    let chars = f.backend.list_characters(f.live()).unwrap();
    assert_eq!(chars.characters[0].owned, 2);
    f
}

/// A game folder for `name` beside LIVE's, so the install has that channel too.
fn add_channel(f: &Fake, name: &str) {
    let d = f.lib.join(name);
    std::fs::create_dir_all(d.join("Data")).unwrap();
    std::fs::write(d.join("Data.p4k"), b"fake archive").unwrap();
    std::fs::write(
        d.join("build_manifest.id"),
        manifest("sc-alpha-4.10.1", 13165950, "4.10.201.1"),
    )
    .unwrap();
}

/// StarOrg sync covers LIVE's store only: HOTFIX acts as LIVE (same store, same ticks, the
/// same request), PTU never syncs (refused before any request, shown as not available, and
/// neither a hook note nor a game exit there runs it).
#[test]
fn starorg_sync_runs_for_live_and_hotfix_only() {
    if elevated() {
        return;
    }
    let m = starorg_server();
    let f = starorg_fake(&m);
    add_channel(&f, "HOTFIX");
    add_channel(&f, "PTU");
    set_sync(&f, true, |s| {
        s.push_blueprints = true;
        s.pull_blueprints = true;
        s.auto_sync = true;
    });
    f.backend.starorg_login("LIVE".into()).unwrap();

    let live = f.backend.starorg_status("LIVE".into()).unwrap();
    let hot = f.backend.starorg_status("HOTFIX".into()).unwrap();
    let ptu = f.backend.starorg_status("PTU".into()).unwrap();
    assert_eq!(
        (live.unavailable.as_deref(), hot.unavailable.as_deref()),
        (None, None)
    );
    assert_eq!(hot.push_count, live.push_count);
    assert_eq!(
        ptu.unavailable.as_deref(),
        Some("StarOrg sync covers LIVE and HOTFIX")
    );

    let before = m.requests().len();
    let pull = StarOrgPullRequest {
        channel: "PTU".into(),
        character: "300003".into(),
    };
    for e in [
        f.backend.starorg_push("PTU".into()).unwrap_err(),
        f.backend.starorg_pull(pull).unwrap_err(),
        f.backend.starorg_sync("PTU".into()).unwrap_err(),
    ] {
        assert_eq!(e.code, ErrorCode::Invalid);
        assert!(e.message.contains("LIVE and HOTFIX"), "{}", e.message);
    }
    starorg_core::starorg::mark_pending(&f.dirs, &["PTU".into()]).unwrap();
    assert!(f.backend.auto_tick_with(&|_, _, _| false).is_empty());
    assert_eq!(m.requests().len(), before, "nothing sent for PTU");

    // The same push from either channel: no channel in the request.
    let body = |m: &MockServer| {
        m.requests()
            .into_iter()
            .rev()
            .find(|q| q.method == "POST" && q.path.ends_with("/my-blueprints"))
            .map(|q| (q.path, q.body))
            .unwrap()
    };
    f.backend.starorg_push("LIVE".into()).unwrap();
    let from_live = body(&m);
    let r = f.backend.starorg_push("HOTFIX".into()).unwrap();
    assert_eq!(r.sent, 1);
    assert_eq!(body(&m), from_live);
    // Ticks set on HOTFIX are LIVE's.
    let st = f
        .backend
        .set_sync_characters(SyncCharactersRequest {
            channel: "HOTFIX".into(),
            ticked: vec![],
        })
        .unwrap();
    assert_eq!(st.push_count, 0);
    assert_eq!(
        f.backend.starorg_status("LIVE".into()).unwrap().push_count,
        0
    );
    let app_json = std::fs::read_to_string(f.dirs.config.join("app.json")).unwrap();
    let v: serde_json::Value = serde_json::from_str(&app_json).unwrap();
    assert!(
        v["sync"].get("HOTFIX").is_none() && v["sync"].get("LIVE").is_some(),
        "{app_json}"
    );

    // LIVE and HOTFIX both due after one game exit: LIVE's store syncs once.
    let hot_dir = f.dirs.channel_dir(&f.install_id(), "HOTFIX");
    std::fs::create_dir_all(&hot_dir).unwrap();
    std::fs::write(hot_dir.join("channel.toml"), "consent = true\n").unwrap();
    starorg_core::starorg::mark_pending(&f.dirs, &["LIVE".into(), "HOTFIX".into()]).unwrap();
    let runs = f.backend.auto_tick_with(&|_, _, _| false);
    assert_eq!(runs.len(), 1, "{runs:?}");
}

/// One "character for [Owned] tags" for LIVE and HOTFIX. A setting naming a character the
/// store does not know (an older version's HOTFIX pick) falls back to auto with a warning
/// instead of failing the apply; forgetting a character on HOTFIX clears the shared setting.
#[test]
fn live_and_hotfix_share_the_character_setting() {
    if elevated() {
        return;
    }
    let f = Fake::new();
    add_channel(&f, "HOTFIX");
    let s = f.setup_live();
    std::fs::write(
        f.lib.join("LIVE/Game.log"),
        format!("<2026-03-02T09:59:00.000Z> Log started\n{LOGIN}"),
    )
    .unwrap();
    let hot_ref = ChannelRef {
        install: f.install_id(),
        channel: "HOTFIX".into(),
    };
    // An older version's HOTFIX setting naming someone unknown, LIVE on auto: adopted, falls back.
    let hot_dir = f.dirs.channel_dir(&s.install, "HOTFIX");
    std::fs::create_dir_all(&hot_dir).unwrap();
    std::fs::write(
        hot_dir.join("channel.toml"),
        "active_character = \"999999\"\n",
    )
    .unwrap();
    let (r, _) = f.apply(false);
    assert_eq!(r.result, ApplyResult::Applied, "{r:?}");
    assert!(
        r.warnings.iter().any(|w| w.kind == "owned-setting-unknown"),
        "{:?}",
        r.warnings
    );
    // The Blueprints screen says the same, on either channel.
    for c in [f.live(), hot_ref.clone()] {
        let v = f.backend.list_characters(c).unwrap();
        assert_eq!(v.active.mode, CharacterMode::Auto);
        assert!(
            v.setting_warning
                .as_deref()
                .is_some_and(|w| w.contains("no longer known")),
            "{v:?}"
        );
    }

    // Set on HOTFIX: LIVE shows it too.
    let v = f.backend.list_characters(hot_ref.clone()).unwrap();
    let id = v.characters[0].id.clone();
    f.backend
        .set_active_character(SetActiveCharacter {
            target: hot_ref.clone(),
            mode: CharacterMode::Manual,
            character: Some(id.clone()),
        })
        .unwrap();
    let l = f.backend.list_characters(f.live()).unwrap();
    assert_eq!(l.active.mode, CharacterMode::Manual);
    assert_eq!(l.active.character.as_deref(), Some(id.as_str()));
    // As an older version left it: LIVE's value without the shared mark, and an older HOTFIX
    // pick (`any`). Forgotten on HOTFIX: the setting goes back to auto, and the old HOTFIX
    // pick does not take over; LIVE still applies.
    let live_dir = f.dirs.channel_dir(&s.install, "LIVE");
    let mut st = starorg_core::state::ChannelState::load(&live_dir).unwrap();
    st.active_character = Some(id.clone());
    st.active_character_shared = false;
    st.save(&live_dir).unwrap();
    std::fs::write(hot_dir.join("channel.toml"), "active_character = \"any\"\n").unwrap();
    f.backend
        .forget_character(CharacterRequest {
            target: hot_ref,
            character: id,
        })
        .unwrap();
    assert_eq!(
        f.backend.list_characters(f.live()).unwrap().active.mode,
        CharacterMode::Auto
    );
    let (r, _) = f.apply(false);
    assert!(
        matches!(r.result, ApplyResult::Applied | ApplyResult::UpToDate),
        "{r:?}"
    );
}

#[test]
fn starorg_needs_the_network_switch_and_sends_nothing_without_it() {
    let m = starorg_server();
    let f = starorg_fake(&m);
    let st = f.backend.starorg_status("LIVE".into()).unwrap();
    assert!(!st.enabled && !st.connected);
    assert_eq!(st.host, "starorg.tools");
    assert_eq!(st.push_count, 2);
    for e in [
        f.backend.starorg_login("LIVE".into()).unwrap_err(),
        f.backend.starorg_push("LIVE".into()).unwrap_err(),
        f.backend.starorg_sync("LIVE".into()).unwrap_err(),
    ] {
        assert_eq!(e.code, ErrorCode::NetworkOff);
    }
    assert!(m.requests().is_empty());
}

#[test]
fn starorg_sign_in_pull_push_hangar_and_sign_out_against_a_local_server() {
    let m = starorg_server();
    let f = starorg_fake(&m);
    set_sync(&f, true, |_| {});
    let st = f.backend.starorg_login("LIVE".into()).unwrap();
    assert!(st.connected && !st.expired);
    assert_eq!(st.user.as_deref(), Some("test_pilot_discord"));
    assert_eq!(st.guilds.len(), 2);
    // The first org with blueprint tracking is picked.
    assert_eq!(st.guild.as_deref(), Some("Synthetic Org"));
    assert_eq!(st.token_store, Some(TokenStoreKind::Keyring));
    assert!(st.expires.is_some());
    // No token in the app's own files.
    let app_json = std::fs::read_to_string(f.dirs.config.join("app.json")).unwrap();
    assert!(app_json.contains("test_pilot_discord"));
    assert!(!app_json.contains("mock-"), "{app_json}");

    // Each kind needs its switch: nothing is sent while it is off.
    let before = m.requests().len();
    assert_eq!(
        f.backend.starorg_push("LIVE".into()).unwrap_err().code,
        ErrorCode::Invalid
    );
    let pull = StarOrgPullRequest {
        channel: "LIVE".into(),
        character: "300003".into(),
    };
    assert_eq!(
        f.backend.starorg_pull(pull.clone()).unwrap_err().code,
        ErrorCode::Invalid
    );
    let hangar = FleetImportRequest {
        target: f.live(),
        source: FleetSource::StarOrg,
        dry_run: true,
        merge: true,
        prune: false,
    };
    assert_eq!(
        f.backend.fleet_import(hangar.clone()).unwrap_err().code,
        ErrorCode::Invalid
    );
    assert_eq!(m.requests().len(), before);

    set_sync(&f, true, |s| {
        s.push_blueprints = true;
        s.pull_blueprints = true;
        s.pull_fleet = true;
    });
    let r = f.backend.starorg_push("LIVE".into()).unwrap();
    assert_eq!(r.sent, 1);
    assert_eq!(r.added, ["Fake Rifle Kestrel"]);
    assert_eq!(r.unmatched, ["Unknown Test Visor"]);
    let add = m
        .requests()
        .into_iter()
        .find(|q| q.method == "POST" && q.path.ends_with("/my-blueprints"))
        .unwrap();
    assert!(add.path.contains("/guilds/100000000000000001/"));
    assert!(add.body.contains("\"blueprint_ids\":[10]"), "{}", add.body);
    assert!(
        add.body.contains("2026-03-02T10:05:00.000Z"),
        "{}",
        add.body
    );
    // Character names and ids never leave the computer.
    assert!(
        m.requests()
            .iter()
            .all(|q| !q.body.contains("Test_Pilot") && !q.body.contains("300003"))
    );

    let r = f.backend.starorg_pull(pull).unwrap();
    assert_eq!(r.direction, SyncDirection::Pull);
    // The server's list: the seeded medical gun and the rifle just pushed.
    assert_eq!(
        r.added.len() + r.unmatched.len() + r.already as usize,
        2,
        "{r:?}"
    );
    assert!(r.already >= 1, "the rifle was already known locally: {r:?}");

    let fleet = f.backend.fleet_import(hangar).unwrap();
    assert_eq!(fleet.file.as_deref(), Some("StarOrg Tools hangar"));
    assert_eq!(fleet.total, 3);

    let run = f.backend.starorg_sync("LIVE".into()).unwrap();
    assert_eq!(run.reports.len(), 2, "{run:?}");
    assert!(run.fleet.is_some() && run.skipped.is_empty(), "{run:?}");
    let st = f.backend.starorg_status("LIVE".into()).unwrap();
    assert!(st.last_sync.is_some());

    // The owned list is one per account, so nobody has to pick an org: choosing one
    // without blueprint tracking still goes through the org that has it.
    let st = f
        .backend
        .set_starorg_guild(StarOrgGuildRequest {
            channel: "LIVE".into(),
            guild: "100000000000000002".into(),
        })
        .unwrap();
    assert_eq!(st.guild_id.as_deref(), Some("100000000000000001"));
    f.backend.starorg_push("LIVE".into()).unwrap();

    // Diagnostics name neither the StarOrg user nor the orgs from the sync log lines.
    let d = f.backend.export_diagnostics().unwrap();
    for name in ["test_pilot_discord", "Synthetic Org", "100000000000000001"] {
        assert!(!d.text.contains(name), "{name} in diagnostics");
    }
    assert!(
        d.text.contains("<org>"),
        "the sync lines are there, redacted"
    );

    // Sign out revokes on the server and forgets the token.
    let st = f.backend.starorg_logout("LIVE".into()).unwrap();
    assert!(!st.connected && st.user.is_none());
    assert_eq!(m.state().revoked, 1);
    assert_eq!(m.valid_tokens(), 0);
}

#[test]
fn starorg_switching_environment_signs_out_and_a_revoked_token_asks_again() {
    let m = starorg_server();
    let f = starorg_fake(&m);
    set_sync(&f, true, |s| s.push_blueprints = true);
    f.backend.starorg_login("LIVE".into()).unwrap();
    assert_eq!(m.valid_tokens(), 1);
    // The server's kill switch: refused with "not enabled", the token stays.
    m.state().enabled = false;
    let e = f.backend.starorg_push("LIVE".into()).unwrap_err();
    assert_eq!(e.code, ErrorCode::NotImplemented, "{e:?}");
    m.state().enabled = true;
    assert!(f.backend.starorg_status("LIVE".into()).unwrap().connected);

    let s = set_sync(&f, true, |s| s.environment = StarOrgEnv::Dev);
    assert_eq!(s.starorg.environment, StarOrgEnv::Dev);
    let st = f.backend.starorg_status("LIVE".into()).unwrap();
    assert_eq!(st.environment, StarOrgEnv::Dev);
    assert_eq!(st.host, "dev.starorg.tools");
    assert!(!st.connected && st.user.is_none());
    assert_eq!(
        m.state().revoked,
        1,
        "the production token was revoked on the way out"
    );
    // The environment is in config.toml for the CLI and hooks.
    let toml = std::fs::read_to_string(f.dirs.config_toml()).unwrap();
    assert!(toml.contains("environment = \"dev\""), "{toml}");

    // Signed in on dev, then revoked elsewhere ("Sign out everywhere"): sign in again.
    f.backend.starorg_login("LIVE".into()).unwrap();
    m.revoke_all();
    let e = f.backend.starorg_push("LIVE".into()).unwrap_err();
    assert_eq!(e.code, ErrorCode::Invalid, "{e:?}");
    let st = f.backend.starorg_status("LIVE".into()).unwrap();
    assert!(!st.connected && st.expired, "{st:?}");
}

#[test]
fn starorg_signing_in_again_revokes_the_previous_token() {
    let m = starorg_server();
    let f = starorg_fake(&m);
    set_sync(&f, true, |s| s.push_blueprints = true);
    f.backend.starorg_login("LIVE".into()).unwrap();
    assert_eq!(m.valid_tokens(), 1);
    let st = f.backend.starorg_login("LIVE".into()).unwrap();
    assert!(st.connected, "{st:?}");
    assert_eq!(m.state().revoked, 1, "the first token was revoked");
    assert_eq!(m.valid_tokens(), 1, "only the new token is valid");
    // The new token is the one kept and used.
    f.backend.starorg_push("LIVE".into()).unwrap();
}

#[test]
fn starorg_sign_out_with_the_switch_off_says_it_did_not_revoke() {
    let m = starorg_server();
    let f = starorg_fake(&m);
    set_sync(&f, true, |_| {});
    f.backend.starorg_login("LIVE".into()).unwrap();
    set_sync(&f, false, |_| {});
    let before = m.requests().len();
    let st = f.backend.starorg_logout("LIVE".into()).unwrap();
    assert!(!st.connected && st.user.is_none());
    // Nothing sent: the token is gone here but still valid on the server, and the log says so.
    assert_eq!(m.requests().len(), before);
    assert_eq!(m.state().revoked, 0);
    assert_eq!(m.valid_tokens(), 1);
    let log = f.backend.activity(50).unwrap();
    assert!(
        log.iter().any(|e| e.message.contains("not revoked there")),
        "{log:?}"
    );
}

#[test]
fn starorg_environment_changed_outside_the_app_signs_the_old_one_out() {
    let m = starorg_server();
    let f = starorg_fake(&m);
    set_sync(&f, true, |_| {});
    f.backend.starorg_login("LIVE".into()).unwrap();
    // `starorg-codex sync set --environment dev`: config.toml only, no token touched.
    let mut cfg = starorg_core::config::Config::load(&f.dirs).unwrap();
    cfg.sync.environment = starorg_core::starorg::Environment::Dev;
    cfg.save(&f.dirs).unwrap();
    let st = f.backend.starorg_status("LIVE".into()).unwrap();
    assert_eq!(st.environment, StarOrgEnv::Dev);
    assert!(!st.connected);
    assert_eq!(m.state().revoked, 1, "the production token was revoked");
    // Switching back finds no stale production sign-in.
    let mut cfg = starorg_core::config::Config::load(&f.dirs).unwrap();
    cfg.sync.environment = starorg_core::starorg::Environment::Production;
    cfg.save(&f.dirs).unwrap();
    let st = f.backend.starorg_status("LIVE".into()).unwrap();
    assert!(!st.connected && st.user.is_none(), "{st:?}");
}

#[test]
fn starorg_a_token_refused_on_the_first_call_is_not_saved_as_signed_in() {
    let m = starorg_server();
    let f = starorg_fake(&m);
    set_sync(&f, true, |_| {});
    m.state().dead_tokens = true;
    let e = f.backend.starorg_login("LIVE".into()).unwrap_err();
    assert_eq!(e.code, ErrorCode::Invalid, "{e:?}");
    let st = f.backend.starorg_status("LIVE".into()).unwrap();
    assert!(!st.connected && st.token_store.is_none(), "{st:?}");
    let app_json = std::fs::read_to_string(f.dirs.config.join("app.json")).unwrap();
    let v: serde_json::Value = serde_json::from_str(&app_json).unwrap();
    assert_ne!(
        v["starorg"]["production"]["signed_in"],
        serde_json::json!(true),
        "{app_json}"
    );
}

#[test]
fn game_log_import_off_reads_no_log() {
    let f = Fake::new();
    f.setup_live();
    let mut s = f.backend.get_settings().unwrap();
    assert!(s.starorg.import_game_log, "on by default");
    s.starorg.import_game_log = false;
    f.backend.save_settings(s).unwrap();
    let chars = f.backend.list_characters(f.live()).unwrap();
    assert!(chars.characters.is_empty(), "{chars:?}");
    let scan = f.dirs.data.join("channels");
    let has_scan = walk(&scan).iter().any(|p| p.ends_with("scan.json"));
    assert!(!has_scan, "no scan state written");
    let mut s = f.backend.get_settings().unwrap();
    s.starorg.import_game_log = true;
    f.backend.save_settings(s).unwrap();
    let chars = f.backend.list_characters(f.live()).unwrap();
    assert_eq!(chars.characters[0].name, "Test_Pilot");
}

#[test]
fn ui_scale_is_saved_in_app_json_and_older_files_read_as_100() {
    let f = Fake::new();
    let app_json = f.dirs.config.join("app.json");
    // An app.json from before Interface size: the appearance without the key.
    std::fs::create_dir_all(&f.dirs.config).unwrap();
    std::fs::write(
        &app_json,
        r#"{"appearance":{"theme":"light","accent":"rose","palette":"black","reduce_effects":true}}"#,
    )
    .unwrap();
    let mut s = f.backend.get_settings().unwrap();
    assert_eq!(s.appearance.theme, Theme::Light);
    assert_eq!(s.appearance.ui_scale, 100);
    s.appearance.ui_scale = 150;
    assert_eq!(
        f.backend
            .save_settings(s.clone())
            .unwrap()
            .appearance
            .ui_scale,
        150
    );
    let v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&app_json).unwrap()).unwrap();
    assert_eq!(v["appearance"]["ui_scale"], serde_json::json!(150));
    s.appearance.ui_scale = 130;
    assert!(f.backend.save_settings(s).is_err());
    assert_eq!(f.backend.get_settings().unwrap().appearance.ui_scale, 150);
    // A hand-edited value off the steps reads as 100.
    let edited = std::fs::read_to_string(&app_json)
        .unwrap()
        .replace("\"ui_scale\": 150", "\"ui_scale\": 333")
        .replace("\"ui_scale\":150", "\"ui_scale\":333");
    assert!(edited.contains("333"), "{edited}");
    std::fs::write(&app_json, edited).unwrap();
    assert_eq!(f.backend.get_settings().unwrap().appearance.ui_scale, 100);
}

fn walk(d: &std::path::Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(d) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                out.extend(walk(&p));
            } else {
                out.push(p);
            }
        }
    }
    out
}

#[test]
fn starorg_auto_sync_runs_after_exit_and_on_the_hook_note() {
    let m = starorg_server();
    let f = starorg_fake(&m);
    set_sync(&f, true, |s| s.push_blueprints = true);
    f.backend.starorg_login("LIVE".into()).unwrap();
    // Auto off: nothing.
    assert!(f.backend.auto_tick_with(&|_, _, _| false).is_empty());
    set_sync(&f, true, |s| {
        s.push_blueprints = true;
        s.auto_sync = true;
    });
    let before = m.requests().len();
    assert!(
        f.backend.auto_tick_with(&|_, _, _| true).is_empty(),
        "running: wait"
    );
    let runs = f.backend.auto_tick_with(&|_, _, _| false);
    assert_eq!(runs.len(), 1, "running -> stopped syncs once");
    assert_eq!(runs[0].channel, "LIVE");
    assert_eq!(runs[0].reports[0].sent, 1);
    assert!(m.requests().len() > before);
    assert!(f.backend.auto_tick_with(&|_, _, _| false).is_empty());
    // The post-exit hook's note.
    starorg_core::starorg::mark_pending(&f.dirs, &["LIVE".into()]).unwrap();
    assert_eq!(f.backend.auto_tick_with(&|_, _, _| false).len(), 1);
    assert!(starorg_core::starorg::read_pending(&f.dirs).is_empty());
}

#[test]
fn diagnostics_replace_character_names_and_ids() {
    let f = Fake::new();
    f.setup_live();
    // Reading characters scans the log into the store.
    let chars = f.backend.list_characters(f.live()).unwrap();
    assert_eq!(chars.characters[0].name, "Test_Pilot");
    f.backend
        .set_active_character(SetActiveCharacter {
            target: f.live(),
            mode: CharacterMode::Manual,
            character: Some("300003".into()),
        })
        .unwrap();
    let d = f.backend.export_diagnostics().unwrap();
    assert!(!d.text.contains("Test_Pilot"));
    assert!(!d.text.contains("300003"));
    if let Some(home) = std::env::var_os("HOME") {
        let home = home.to_string_lossy();
        assert!(home.len() < 2 || !d.text.contains(home.as_ref()));
    }
    assert!(d.file_name.ends_with(".txt"));
    // No dialog answer: save is cancelled, nothing written.
    assert_eq!(f.backend.save_diagnostics().unwrap(), None);
}

/// What the real backend shows for this machine: overview and doctor only, which read and
/// never write (no apply, no recovery, no registration). Needs a real install.
#[test]
#[ignore]
fn print_real_overview_read_only() {
    let b = RealBackend::new(RealConfig::from_env().unwrap());
    let o = b.overview().unwrap();
    for i in &o.installs {
        println!("{} {:?} saved={}", i.root, i.found_by, i.saved);
        for c in &i.channels {
            println!(
                "  {} {:?} {:?} set_up={} cache={:?}",
                c.channel, c.build.version, c.status, c.set_up, c.cache
            );
        }
    }
    let d = b.doctor().unwrap();
    println!("doctor: {} sections", d.sections.len());
}

#[test]
fn setup_again_keeps_a_set_up_channels_profile() {
    let f = Fake::new();
    f.setup_live();
    let data = f.dirs.channel_dir(&f.install_id(), "LIVE");
    let stamp = |d: &std::path::Path| {
        starorg_core::state::ChannelState::load(d)
            .unwrap()
            .setup_time
    };
    let first = stamp(&data);
    assert!(first.is_some());
    let mut p = f.backend.get_profile(f.live()).unwrap();
    p.header = "MINE".into();
    p.ships = false;
    f.backend
        .save_profile(SaveProfileRequest {
            target: f.live(),
            profile: p,
        })
        .unwrap();
    // The wizard again (Settings "Run setup again"), LIVE and PTU ticked, a different preset.
    let both = |preset| SetupRequest {
        install: f.install_id(),
        channels: ["LIVE", "PTU"]
            .map(|c| ChannelConsent {
                channel: c.into(),
                consent: true,
                switch_language: false,
            })
            .to_vec(),
        preset,
        fix_known_bugs: false,
        component_tag_placement: TagPlacement::Prefix,
    };
    let r = f.backend.setup(both(Preset::Minimal)).unwrap();
    assert_eq!(r.set_up, ["LIVE", "PTU"]);
    let after = f.backend.get_profile(f.live()).unwrap();
    assert_eq!(after.header, "MINE");
    assert!(!after.ships);
    assert!(after.patches_disabled.is_empty(), "{after:?}");
    assert_eq!(stamp(&data), first, "setup time kept");
    // PTU was new: it gets the chosen preset with fixes off.
    let ptu = f
        .backend
        .get_profile(ChannelRef {
            install: f.install_id(),
            channel: "PTU".into(),
        })
        .unwrap();
    assert_eq!(ptu.preset, Some(Preset::Minimal));
    assert!(!ptu.patches_disabled.is_empty());
}

#[test]
fn setup_writes_the_wizards_component_tag_placement() {
    let f = Fake::new();
    let req = |channel: &str, placement| SetupRequest {
        install: f.install_id(),
        channels: vec![ChannelConsent {
            channel: channel.into(),
            consent: true,
            switch_language: false,
        }],
        preset: Preset::Recommended,
        fix_known_bugs: true,
        component_tag_placement: placement,
    };
    assert_eq!(
        f.backend
            .plan_setup(req("LIVE", TagPlacement::Suffix))
            .unwrap()
            .channels
            .len(),
        1
    );
    f.backend.setup(req("LIVE", TagPlacement::Suffix)).unwrap();
    let p = f.backend.get_profile(f.live()).unwrap();
    assert_eq!(p.tags.components.placement, TagPlacement::Suffix);
    assert_eq!(p.tags.ship_weapons.placement, TagPlacement::Prefix);
    // The placement is left out of the preset comparison: Enhancements still shows
    // "Recommended", not "Custom".
    assert_eq!(p.preset, Some(Preset::Recommended));
    // On disk: the preset plus only the changed setting, which the core reads as suffix, so
    // a later change to the preset's defaults still reaches this profile.
    let data = f.dirs.channel_dir(&f.install_id(), "LIVE");
    let text = std::fs::read_to_string(data.join("profile.toml")).unwrap();
    assert!(text.contains("preset = \"recommended\""), "{text}");
    let core = starorg_core::enhance::profile::Profile::from_toml(&text).unwrap();
    assert_eq!(core.tags.components.placement, "suffix");
    assert_eq!(core.tags.ship_weapons.placement, "prefix");
    // Saved back as read (Enhancements' Save): the same file.
    let again = f
        .backend
        .save_profile(SaveProfileRequest {
            target: f.live(),
            profile: p.clone(),
        })
        .unwrap();
    assert_eq!(again, p);
    assert_eq!(
        std::fs::read_to_string(data.join("profile.toml")).unwrap(),
        text
    );

    // Prefix (also what a request without the field means): the plain preset.
    f.backend.setup(req("PTU", TagPlacement::Prefix)).unwrap();
    let ptu = f
        .backend
        .get_profile(ChannelRef {
            install: f.install_id(),
            channel: "PTU".into(),
        })
        .unwrap();
    assert_eq!(ptu.tags.components.placement, TagPlacement::Prefix);
    assert_eq!(ptu.preset, Some(Preset::Recommended));
}

/// The wizard's default (tags after the name) with "Fix known text bugs" off: both changes
/// land in the one profile setup writes.
#[test]
fn setup_with_suffix_and_fixes_off_writes_both() {
    let f = Fake::new();
    let req = |channel: &str, fix_known_bugs, placement| SetupRequest {
        install: f.install_id(),
        channels: vec![ChannelConsent {
            channel: channel.into(),
            consent: true,
            switch_language: false,
        }],
        preset: Preset::Minimal,
        fix_known_bugs,
        component_tag_placement: placement,
    };
    f.backend
        .setup(req("LIVE", false, TagPlacement::Suffix))
        .unwrap();
    // PTU: the plain preset as setup writes it, to compare with.
    f.backend
        .setup(req("PTU", true, TagPlacement::Prefix))
        .unwrap();
    let plain = f
        .backend
        .get_profile(ChannelRef {
            install: f.install_id(),
            channel: "PTU".into(),
        })
        .unwrap();
    assert_eq!(plain.preset, Some(Preset::Minimal));
    let p = f.backend.get_profile(f.live()).unwrap();
    assert_eq!(p.tags.components.placement, TagPlacement::Suffix);
    assert!(!p.patches_disabled.is_empty(), "{p:?}");
    assert!(!p.ships, "still the Minimal preset otherwise");
    assert_eq!(
        p.preset,
        Some(Preset::Minimal),
        "the placement is not part of it"
    );
    let data = f.dirs.channel_dir(&f.install_id(), "LIVE");
    let text = std::fs::read_to_string(data.join("profile.toml")).unwrap();
    assert!(text.contains("preset = \"minimal\""), "{text}");
    let mut back = p.clone();
    back.tags.components.placement = TagPlacement::Prefix;
    back.patches_disabled.clear();
    assert_eq!(back, plain);
}

#[test]
fn network_switches_are_stored_and_setup_ignores_an_old_data_source() {
    let f = Fake::new();
    let mut s = f.backend.get_settings().unwrap();
    assert!(!s.network.published_dumps, "off by default");
    s.network.check_updates = true;
    s.network.published_dumps = true;
    s.network.starorg = true;
    let saved = f.backend.save_settings(s).unwrap();
    // Every switch is stored as given; published dumps feed Developer mode's Diff only.
    assert!(saved.network.check_updates);
    assert!(saved.network.published_dumps);
    assert!(saved.network.starorg);
    let back = f.backend.get_settings().unwrap();
    assert!(back.network.check_updates && back.network.published_dumps);
    // An older frontend may still send `data_source`: it is ignored, and setup reads
    // Data.p4k locally without a network warning.
    let req: SetupRequest = serde_json::from_value(serde_json::json!({
        "install": f.install_id(),
        "channels": [{ "channel": "LIVE", "consent": true, "switch_language": false }],
        "data_source": "published-dumps",
        "preset": "recommended",
        "fix_known_bugs": true,
    }))
    .unwrap();
    // Nor does it send the component tag placement: prefix, as every preset has it.
    assert_eq!(req.component_tag_placement, TagPlacement::Prefix);
    let plan = f.backend.plan_setup(req.clone()).unwrap();
    assert!(plan.warnings.iter().all(|w| w.kind != "network"));
    f.backend.setup(req).unwrap();
    assert!(f.backend.get_settings().unwrap().network.published_dumps);
    let mut off = f.backend.get_settings().unwrap();
    off.network.published_dumps = false;
    assert!(
        !f.backend
            .save_settings(off)
            .unwrap()
            .network
            .published_dumps
    );
}

#[test]
fn prebuilt_game_data_is_on_by_default_and_its_switch_is_shared_through_config_toml() {
    let f = Fake::new();
    let mut s = f.backend.get_settings().unwrap();
    assert!(s.data.prebuilt_dumps, "on by default, upgraders included");
    s.data.prebuilt_dumps = false;
    assert!(!f.backend.save_settings(s).unwrap().data.prebuilt_dumps);
    // In config.toml, where the command-line tool and the MCP server read it.
    let cfg = starorg_core::config::Config::load(&f.dirs).unwrap();
    assert!(!starorg_core::config::prebuilt_dumps(&cfg));
    assert!(
        !starorg_mcp::config_for(None, &f.dirs, std::sync::Arc::new(NoWorker)).serve_dumps,
        "datasets taken from a dump are not served with it off"
    );
    let mut on = f.backend.get_settings().unwrap();
    on.data.prebuilt_dumps = true;
    assert!(f.backend.save_settings(on).unwrap().data.prebuilt_dumps);
    let cfg = starorg_core::config::Config::load(&f.dirs).unwrap();
    assert!(starorg_core::config::prebuilt_dumps(&cfg));
}

/// "Added in" (spec first-seen-version): with the prebuilt game data switch off the index is
/// neither requested nor used, even when a copy is cached; on, it is downloaded in the
/// background and the finder says so until it lands, then answers from it.
#[test]
fn first_seen_index_follows_the_prebuilt_switch() {
    if elevated() {
        return;
    }
    let server = Arc::new(IndexServer::default());
    let f = Fake::with(
        "http://127.0.0.1:9",
        TestSources(0, Arc::default(), Some(server.clone()), false),
    );
    f.setup_live();
    f.backend
        .read_game_data(ReadGameDataRequest { target: f.live() })
        .unwrap();
    let mut s = f.backend.get_settings().unwrap();
    s.data.prebuilt_dumps = false;
    f.backend.save_settings(s).unwrap();
    // A good copy in the cache from before the switch went off.
    let cached = f.dirs.cache.join("first-seen").join("first-seen.json");
    std::fs::create_dir_all(cached.parent().unwrap()).unwrap();
    std::fs::write(&cached, FIRST_SEEN).unwrap();
    let ask = || {
        f.backend
            .blueprint_finder(BlueprintFinderRequest {
                install: f.live().install,
                channels: vec!["LIVE".into()],
            })
            .unwrap()
    };
    let rifle = |b: &BlueprintFinder| {
        b.rows
            .iter()
            .find(|r| r.name == "Fake Rifle Kestrel")
            .and_then(|r| r.added.clone())
    };
    let off = ask();
    assert!(!off.added_refreshing);
    assert_eq!(server.asked.load(std::sync::atomic::Ordering::SeqCst), 0);
    assert_eq!(
        rifle(&off).unwrap().origin,
        AddedOrigin::Local,
        "cached copy unused"
    );

    let mut s = f.backend.get_settings().unwrap();
    s.data.prebuilt_dumps = true;
    f.backend.save_settings(s).unwrap();
    // Cached copy present but never checked: the first call starts a background refresh.
    let first = ask();
    assert_eq!(rifle(&first).unwrap().origin, AddedOrigin::Index);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while ask().added_refreshing {
        assert!(std::time::Instant::now() < deadline, "refresh never ended");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(server.asked.load(std::sync::atomic::Ordering::SeqCst), 1);
    let on = ask();
    assert!(!on.added_refreshing);
    let a = rifle(&on).unwrap();
    assert_eq!((a.version.as_str(), a.at_or_before), ("5.0", false));
    // Checked a moment ago: not asked again.
    assert_eq!(server.asked.load(std::sync::atomic::Ordering::SeqCst), 1);
}

struct NoWorker;

impl starorg_mcp::worker::Extractor for NoWorker {
    fn extract(
        &self,
        _: &std::path::Path,
        dataset: &str,
        _: &std::path::Path,
    ) -> Result<starorg_mcp::worker::Measurement, String> {
        Err(format!("{dataset}: no worker in this test"))
    }
}

/// Every file under `dir`, `age` old: the table cache trusts a stamp only once its files are
/// older than two seconds, so a test that wants the quick path must not wait for it.
fn backdate(dir: &std::path::Path, age: std::time::Duration) {
    let t = std::time::SystemTime::now() - age;
    for p in walk(dir) {
        if p.is_file() {
            std::fs::File::options()
                .write(true)
                .open(&p)
                .unwrap()
                .set_modified(t)
                .unwrap();
        }
    }
}

/// The cached table and Strings queries follow their inputs: an override written outside the
/// app (new file, then same length with another mtime), a profile saved in the app; the
/// Patches list answers before the table exists and matches `patch_states` once it does;
/// facets come with the first page only.
#[test]
fn table_cache_follows_edits_inside_and_outside_the_app() {
    if elevated() {
        return;
    }
    let f = Fake::new();
    f.setup_live();
    let old = std::time::Duration::from_secs(60);
    // No game data read yet: the list answers at once, the states call says "no data".
    let list = f.backend.list_patches(f.live()).unwrap();
    assert!(!list.is_empty());
    assert!(list.iter().all(|p| p.state
        == if p.enabled {
            PatchState::Checking
        } else {
            PatchState::Disabled
        }));
    let states = f.backend.patch_states(f.live()).unwrap();
    assert!(states.iter().all(|p| p.state != PatchState::Checking));
    f.apply(true);

    let q = |search: &str, offset: u32| StringsQuery {
        target: f.live(),
        search: search.into(),
        sources: vec![],
        categories: vec![],
        changed_only: false,
        sort: StringSort::Key,
        offset,
        limit: 1,
        groups: vec![],
        manufacturers: vec![],
        sizes: vec![],
        group_by: GroupBy::Type,
    };
    let name_a = |f: &Fake| {
        let p = f.backend.query_strings(q("item_namea", 0)).unwrap();
        let r = p.rows.iter().find(|r| r.key == "item_NameA").unwrap();
        (r.result.clone(), r.source)
    };
    // Paging: the same query, facets on the first page only.
    let p0 = f.backend.query_strings(q("filler alpha", 0)).unwrap();
    let p1 = f.backend.query_strings(q("filler alpha", 1)).unwrap();
    assert_eq!((p0.total, p1.total), (2, 2));
    assert_ne!(p0.rows[0].key, p1.rows[0].key);
    assert!(!p0.sources.is_empty() && !p0.groups.is_empty());
    assert!(p1.sources.is_empty() && p1.categories.is_empty() && p1.groups.is_empty());

    let data = f.dirs.channel_dir(&f.install_id(), "LIVE");
    let stock = name_a(&f);
    assert_eq!(stock.1, StringSource::Unmodified);
    // Settle the stamps, then read twice: the second answer comes from the stamped table.
    backdate(&f.base.join("app"), old);
    assert_eq!(name_a(&f), stock);
    assert_eq!(name_a(&f), stock);
    // Table cached and current: the list has the states at once, as the states call does.
    let list = f.backend.list_patches(f.live()).unwrap();
    assert_eq!(list, f.backend.patch_states(f.live()).unwrap());
    assert!(list.iter().all(|p| p.state != PatchState::Checking));

    // An editor writes overrides.ini.
    std::fs::write(data.join("overrides.ini"), "item_NameA=Alpha One\n").unwrap();
    backdate(&data, old);
    assert_eq!(name_a(&f), ("Alpha One".to_string(), StringSource::Edited));
    // Same length, another (old) mtime.
    std::fs::write(data.join("overrides.ini"), "item_NameA=Alpha Two\n").unwrap();
    backdate(&data, old / 2);
    assert_eq!(name_a(&f), ("Alpha Two".to_string(), StringSource::Edited));
    // Just written, same length again: not trusted until it settles, so it is seen.
    std::fs::write(data.join("overrides.ini"), "item_NameA=Alpha 3rd\n").unwrap();
    assert_eq!(name_a(&f), ("Alpha 3rd".to_string(), StringSource::Edited));
    std::fs::remove_file(data.join("overrides.ini")).unwrap();
    assert_eq!(name_a(&f), stock);

    // A profile saved through the app switches a built-in fix off: the list shows it at once.
    backdate(&f.base.join("app"), old);
    assert_eq!(name_a(&f), stock);
    let on = list.iter().find(|p| p.enabled).unwrap().clone();
    f.backend
        .set_patch_enabled(PatchToggle {
            target: f.live(),
            id: on.id.clone(),
            enabled: false,
            option: None,
        })
        .unwrap();
    let after = f.backend.list_patches(f.live()).unwrap();
    let p = after.iter().find(|p| p.id == on.id).unwrap();
    assert_eq!((p.enabled, p.state), (false, PatchState::Disabled));
}

/// An own patch with options (a `.patch2.toml` file): the list shows each option and its
/// default; switching one stores `<id>#<option>` only while it differs from the default, and
/// an unknown option is refused.
#[test]
fn a_patch_option_switches_on_its_own() {
    let f = Fake::new();
    f.setup_live();
    let dir = f.dirs.user_patches();
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("cave.patch2.toml"),
        "schema = 2\nid = \"cave\"\ntitle = \"Cave\"\n\
         [[options]]\nid = \"short\"\ntitle = \"Short names\"\n\
         [[options]]\nid = \"mark\"\ntitle = \"Mark\"\ndefault = false\n\
         [[loc]]\nid = \"s\"\noption = \"short\"\nkey = \"name_a\"\nop = \"append\"\nvalue = \" S\"\n\
         [[loc]]\nid = \"m\"\noption = \"mark\"\nkey = \"name_b\"\nop = \"append\"\nvalue = \" M\"\n",
    )
    .unwrap();
    let opts = |f: &Fake| -> Vec<(String, bool, bool)> {
        let list = f.backend.list_patches(f.live()).unwrap();
        let p = list
            .iter()
            .find(|p| p.id == "cave")
            .expect("the patch is listed");
        p.options
            .iter()
            .map(|o| (o.id.clone(), o.default, o.enabled))
            .collect()
    };
    assert_eq!(
        opts(&f),
        [("short".into(), true, true), ("mark".into(), false, false)]
    );
    let toggle = |option: &str, enabled: bool| PatchToggle {
        target: f.live(),
        id: "cave".into(),
        enabled,
        option: Some(option.into()),
    };
    f.backend.set_patch_enabled(toggle("mark", true)).unwrap();
    f.backend.set_patch_enabled(toggle("short", false)).unwrap();
    assert_eq!(
        opts(&f),
        [("short".into(), true, false), ("mark".into(), false, true)]
    );
    let p = f.backend.get_profile(f.live()).unwrap();
    assert!(
        p.patches_enabled.contains(&"cave#mark".to_string()),
        "{p:?}"
    );
    assert!(
        p.patches_disabled.contains(&"cave#short".to_string()),
        "{p:?}"
    );
    // Back to the defaults: nothing stored.
    f.backend.set_patch_enabled(toggle("mark", false)).unwrap();
    f.backend.set_patch_enabled(toggle("short", true)).unwrap();
    let p = f.backend.get_profile(f.live()).unwrap();
    assert!(
        !p.patches_enabled
            .iter()
            .chain(&p.patches_disabled)
            .any(|x| x.starts_with("cave#"))
    );
    let e = f
        .backend
        .set_patch_enabled(toggle("nope", true))
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::NotFound);
}

#[test]
fn unknown_patch_id_is_refused_and_not_saved() {
    let f = Fake::new();
    f.setup_live();
    let e = f
        .backend
        .set_patch_enabled(PatchToggle {
            target: f.live(),
            id: "user-x".into(),
            enabled: false,
            option: None,
        })
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::NotFound);
    assert!(
        f.backend
            .get_profile(f.live())
            .unwrap()
            .patches_disabled
            .is_empty()
    );
}

fn profile_has_table(f: &Fake) -> bool {
    std::fs::read_to_string(
        f.dirs
            .channel_dir(&f.install_id(), "LIVE")
            .join("profile.toml"),
    )
    .unwrap()
    .contains("[ship_names]")
}

const FLEET_EXPORT: &str = r#"[
 {"ship_code":"SYN_Alpha","ship_name":"Needle","manufacturer_code":"SYN","name":"Synthetic Alpha","entity_type":"ship","pledge_id":"90000001","pledge_cost":"$1.00 USD"},
 {"ship_code":"SYN_Bravo","ship_name":"Bravo","manufacturer_code":"SYN","name":"Bravo","entity_type":"ship"},
 {"ship_code":"SYN_Zulu","ship_name":"Zulu","manufacturer_code":"SYN","name":"Zulu","entity_type":"ship"}
]"#;

const BRAVO_ONLY: &str =
    r#"[{"ship_code":"SYN_Bravo","manufacturer_code":"SYN","name":"Bravo","entity_type":"ship"}]"#;

#[test]
fn fleet_import_prune_rewrites_the_shared_order_list() {
    if elevated() {
        return;
    }
    let f = Fake::new();
    f.setup_live();
    let req = |text: &str, dry_run, prune| FleetImportRequest {
        target: f.live(),
        source: FleetSource::Text { text: text.into() },
        dry_run,
        merge: false,
        prune,
    };
    let v = f
        .backend
        .fleet_view(FleetViewRequest {
            target: f.live(),
            read_game_data: true,
        })
        .unwrap();
    assert!(v.catalog_ready);
    let r = f
        .backend
        .fleet_import(req(FLEET_EXPORT, false, false))
        .unwrap();
    assert_eq!(r.added_to_order, 2);
    let names_toml = f.dirs.data.join("ship-names.toml");
    let before = std::fs::read_to_string(&names_toml).unwrap();

    let r = f.backend.fleet_import(req(BRAVO_ONLY, true, true)).unwrap();
    assert_eq!(r.removed_from_order.len(), 1);
    assert_eq!(r.removed_from_order[0].hull, "vehicle_NameSYN_Alpha");
    assert_eq!(std::fs::read_to_string(&names_toml).unwrap(), before);

    let r = f
        .backend
        .fleet_import(req(BRAVO_ONLY, false, true))
        .unwrap();
    assert_eq!((r.removed_from_order.len(), r.added_to_order), (1, 0));
    let after = std::fs::read_to_string(&names_toml).unwrap();
    assert!(
        !after.contains("SYN_Alpha") && after.contains("SYN_Bravo"),
        "{after}"
    );
}

#[test]
fn fleet_import_order_and_ship_names_through_apply() {
    if elevated() {
        return;
    }
    let f = Fake::new();
    f.setup_live();
    let view = |read| {
        f.backend
            .fleet_view(FleetViewRequest {
                target: f.live(),
                read_game_data: read,
            })
            .unwrap()
    };
    let v = view(true);
    assert!(v.catalog_ready);
    let ids: Vec<&str> = v.catalog.iter().map(|h| h.hull.as_str()).collect();
    assert_eq!(ids, ["vehicle_NameSYN_Alpha", "vehicle_NameSYN_Bravo"]);
    assert_eq!(v.catalog[0].npc_shared, 1);
    assert_eq!(v.scope, ShipNamesScope::Shared);
    assert!(!v.settings.enabled);

    // Dry run from the picker writes nothing; the confirm step reuses the picked file.
    let export = f.base.join("fleet.json");
    std::fs::write(&export, FLEET_EXPORT).unwrap();
    *f.pick.lock().unwrap() = Some(export);
    let req = |source, dry_run| FleetImportRequest {
        target: f.live(),
        source,
        dry_run,
        merge: false,
        prune: false,
    };
    let r = f
        .backend
        .fleet_import(req(FleetSource::File, true))
        .unwrap();
    assert_eq!(r.file.as_deref(), Some("fleet.json"));
    assert_eq!(r.format, FleetFormat::XplorJson);
    assert_eq!(r.hulls.len(), 2);
    assert_eq!(r.hulls[0].names, ["Needle"]);
    assert_eq!(r.unmatched[0].name, "Zulu");
    assert_eq!(r.added_to_order, 0);
    let fleet_json = f.dirs.data.join("fleet.json");
    let names_toml = f.dirs.data.join("ship-names.toml");
    assert!(!fleet_json.exists() && !names_toml.exists());
    *f.pick.lock().unwrap() = None;
    let r = f
        .backend
        .fleet_import(req(FleetSource::Last, false))
        .unwrap();
    assert_eq!(r.added_to_order, 2);
    let stored = std::fs::read_to_string(&fleet_json).unwrap();
    assert!(
        !stored.contains("90000001") && !stored.contains("USD"),
        "{stored}"
    );
    let v = view(false);
    assert_eq!(v.owned.len(), 2);
    assert_eq!(v.pending[0].name, "Zulu");
    assert_eq!(v.settings.ships.len(), 2);

    // Turn it on with a rename; apply writes prefix + name; reordering makes it stale.
    let mut s = v.settings.clone();
    s.enabled = true;
    s.ships[1].name = Some("Needle".into());
    let save = |s: &ShipNamesSettings, scope| {
        f.backend
            .save_ship_names(SaveShipNamesRequest {
                target: f.live(),
                scope,
                settings: s.clone(),
            })
            .unwrap()
    };
    let v = save(&s, ShipNamesScope::Shared);
    assert!(v.settings.enabled);
    let (r, _) = f.apply(false);
    assert_eq!(r.result, ApplyResult::Applied, "{r:?}");
    let ini = std::fs::read_to_string(f.ini("LIVE")).unwrap();
    assert!(
        ini.contains("vehicle_NameSYN_Alpha=01 Synthetic Alpha\r\n"),
        "{ini}"
    );
    assert!(
        ini.contains("vehicle_NameSYN_Bravo,P=02 Needle\r\n"),
        "{ini}"
    );
    s.ships.reverse();
    save(&s, ShipNamesScope::Shared);
    match f.backend.channel_status(f.live()).unwrap().status {
        ApplyState::Stale { reasons } => assert_eq!(reasons, ["ship names"]),
        other => panic!("{other:?}"),
    }

    // Channel scope: the list lives in the channel's profile; the shared file is kept.
    let mut own = s.clone();
    own.style = NameStyle::Symbol;
    let v = save(&own, ShipNamesScope::Channel);
    assert_eq!(v.scope, ShipNamesScope::Channel);
    assert!(
        v.settings_file.ends_with("profile.toml"),
        "{}",
        v.settings_file
    );
    let profile = std::fs::read_to_string(
        f.dirs
            .channel_dir(&f.install_id(), "LIVE")
            .join("profile.toml"),
    )
    .unwrap();
    assert!(
        profile.contains("use = \"channel\"") && profile.contains("style = \"symbol\""),
        "{profile}"
    );
    assert!(
        std::fs::read_to_string(&names_toml)
            .unwrap()
            .contains("enabled = true")
    );
    assert_eq!(v.shared_settings.style, NameStyle::Numeric);
    let v = save(&v.shared_settings, ShipNamesScope::Shared);
    assert_eq!(
        v.settings.style,
        NameStyle::Numeric,
        "back to the shared list"
    );
    assert!(!profile_has_table(&f), "the channel's own list is dropped");

    // A hand-broken shared file is moved aside before a save, not overwritten.
    let broken = "style = \"roman\"\n# notes kept\n";
    std::fs::write(&names_toml, broken).unwrap();
    save(&s, ShipNamesScope::Shared);
    let kept: Vec<String> = std::fs::read_dir(names_toml.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("ship-names.toml.bad-"))
        .collect();
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert_eq!(
        std::fs::read_to_string(names_toml.with_file_name(&kept[0])).unwrap(),
        broken
    );
    assert!(
        std::fs::read_to_string(&names_toml)
            .unwrap()
            .contains("enabled = true")
    );

    // Hand match and an override that wins.
    let v = f
        .backend
        .fleet_match(FleetMatchRequest {
            target: f.live(),
            name: "Zulu".into(),
            hull: None,
        })
        .unwrap();
    assert!(v.pending.is_empty());
    assert_eq!(v.not_in_game, ["zulu"]);
    f.backend
        .set_override(OverrideRequest {
            target: f.live(),
            key: "vehicle_NameSYN_Alpha".into(),
            value: "My Alpha".into(),
        })
        .unwrap();
    let v = view(false);
    assert_eq!(v.overrides.len(), 1);
    assert_eq!(v.overrides[0].long.as_deref(), Some("My Alpha"));
    let bad = f.backend.fleet_match(FleetMatchRequest {
        target: f.live(),
        name: "Zulu".into(),
        hull: Some("vehicle_NameNope".into()),
    });
    assert_eq!(bad.unwrap_err().code, ErrorCode::Invalid);
    let v = f.backend.fleet_clear(f.live()).unwrap();
    assert!(v.owned.is_empty() && !v.settings.ships.is_empty());
}

/// GitHub's release list, scripted; counts requests.
/// UEX answers: `refuse` = what an invalid token gets; every call's token is kept.
#[derive(Default)]
struct FakeUex {
    refuse: std::sync::atomic::AtomicBool,
    tokens: Mutex<Vec<Option<String>>>,
}

impl starorg_net::uex::UexTransport for FakeUex {
    fn get(
        &self,
        endpoint: &str,
        token: Option<&str>,
    ) -> Result<starorg_net::uex::Answer, starorg_net::uex::UexError> {
        self.tokens.lock().unwrap().push(token.map(str::to_string));
        let body = if self.refuse.load(std::sync::atomic::Ordering::SeqCst) {
            serde_json::json!({ "status": "invalid_token", "data": null })
        } else if endpoint == "terminals" {
            serde_json::json!({ "status": "ok", "data": [
                { "id": 7, "name": "Shop - Test", "displayname": "Test Station", "type": "item",
                  "star_system_name": "Stanton", "space_station_name": "Test Station",
                  "is_available": 1, "is_available_live": 1, "screenshot": "https://cdn/x.jpg" }
            ]})
        } else if endpoint == "commodities_prices_all" {
            serde_json::json!({ "status": "ok", "data": [
                { "id": 2, "id_commodity": 5, "commodity_name": "Aluminum", "id_terminal": 7,
                  "terminal_name": "Shop - Test", "price_buy": 0, "price_sell": 3800,
                  "price_sell_avg": 3800, "container_sizes": "1,2", "date_modified": 1795227950 }
            ]})
        } else {
            serde_json::json!({ "status": "ok", "data": [
                { "id": 1, "item_name": "Fake Rifle Kestrel", "item_uuid": "u-rifle", "id_item": 3,
                  "id_terminal": 7, "terminal_name": "Shop - Test", "price_buy": 1200,
                  "price_sell": 0, "date_modified": 1788031806 }
            ]})
        };
        Ok(starorg_net::uex::Answer {
            status: 200,
            body: serde_json::to_vec(&body).unwrap(),
        })
    }
}

#[derive(Default)]
struct FakeGitHub {
    calls: Arc<std::sync::atomic::AtomicUsize>,
}

impl ReleaseFetch for FakeGitHub {
    fn fetch(&self, repo: &str) -> Result<Reply, String> {
        self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(repo, "voidput/starorg-codex");
        Ok(Reply {
            status: 200,
            rate_limit_remaining: Some(59),
            body: br#"[{"tag_name":"v999.0.0","name":"Future","body":"* <b>new</b>","draft":false,"prerelease":false}]"#.to_vec(),
        })
    }
}

#[test]
#[cfg_attr(
    feature = "store",
    ignore = "the Store updates the app: a Store build never asks GitHub"
)]
fn update_check_asks_only_with_the_switch_on_and_keeps_its_state() {
    let Fake {
        _t, dirs, backend, ..
    } = Fake::new();
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let backend = Arc::into_inner(backend).unwrap();
    let backend = backend.with_updater(Updater::with_fetch(
        dirs.data.join(UPDATE_JSON),
        Box::new(FakeGitHub {
            calls: calls.clone(),
        }),
    ));
    let n = || calls.load(std::sync::atomic::Ordering::SeqCst);

    // Off: the start-up check is a no-op and "Check now" refuses.
    let st = backend
        .check_for_updates(UpdateCheckRequest { force: false })
        .unwrap();
    assert!(!st.enabled);
    assert_eq!(st.check, UpdateCheck::NotChecked);
    assert_eq!(
        backend
            .check_for_updates(UpdateCheckRequest { force: true })
            .unwrap_err()
            .code,
        ErrorCode::NetworkOff
    );
    assert_eq!(n(), 0);
    assert!(!dirs.data.join(UPDATE_JSON).exists());

    let mut s = backend.get_settings().unwrap();
    s.network.check_updates = true;
    backend.save_settings(s).unwrap();
    let st = backend
        .check_for_updates(UpdateCheckRequest { force: false })
        .unwrap();
    let UpdateCheck::Available { release } = &st.check else {
        panic!("{:?}", st.check)
    };
    assert_eq!(release.version, "999.0.0");
    assert_eq!(release.notes[0].text, "new");
    assert_eq!(st.current_version, env!("CARGO_PKG_VERSION"));
    // Tests are not a bundle: download only.
    assert_eq!(st.install, UpdateInstall::DownloadOnly);
    assert_eq!(n(), 1);
    // Within 24 h: no second request; the state is a file in the data folder.
    backend
        .check_for_updates(UpdateCheckRequest { force: false })
        .unwrap();
    assert_eq!(n(), 1);
    assert!(dirs.data.join(UPDATE_JSON).is_file());
    // Download-only installs refuse in-app install with their reason; no window, no browser.
    assert_eq!(
        backend.install_update().unwrap_err().code,
        ErrorCode::Invalid
    );
    assert_eq!(
        backend.open_release_page().unwrap_err().code,
        ErrorCode::NotImplemented
    );
    assert!(
        backend
            .activity(20)
            .unwrap()
            .iter()
            .any(|e| e.message == "Update check: 999.0.0 is available")
    );
}

/// Settings -> Experimental -> Local MCP server, on the real backend: off at start, then a
/// loopback server for the fake install's channels that needs its token, then off again.
#[test]
fn local_mcp_server_is_off_until_switched_on_and_needs_its_token() {
    use std::io::{Read, Write};
    let f = Fake::new();
    let off = f.backend.mcp_status().unwrap();
    assert!(!off.running && off.url.is_none() && off.token.is_none());

    let on = f
        .backend
        .set_mcp_enabled(McpToggle { enabled: true })
        .unwrap();
    assert!(on.running, "{:?}", on.error);
    assert_eq!(on.channels, ["LIVE", "PTU"]);
    let url = on.url.clone().unwrap();
    let token = on.token.clone().unwrap();
    let addr = url
        .trim_start_matches("http://")
        .trim_end_matches("/mcp")
        .to_string();
    assert!(addr.starts_with("127.0.0.1:"));
    let ask = |auth: Option<&str>| -> (u16, String) {
        let mut s = std::net::TcpStream::connect(&addr).unwrap();
        let body = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"status","arguments":{}}}"#;
        let a = auth
            .map(|t| format!("Authorization: Bearer {t}\r\n"))
            .unwrap_or_default();
        write!(
            s,
            "POST /mcp HTTP/1.1\r\n{a}Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        let status = out.split_whitespace().nth(1).unwrap().parse().unwrap();
        (status, out)
    };
    assert_eq!(ask(None).0, 401);
    let (status, out) = ask(Some(&token));
    assert_eq!(status, 200);
    assert!(out.contains("LIVE") && out.contains("PTU"));
    // No dataset was extracted to answer `status`.
    assert!(!f.dirs.cache.join("mcp").join("LIVE").exists());
    // The refused request is counted, not listed.
    let st = f.backend.mcp_status().unwrap();
    assert_eq!(st.requests.len(), 1);
    assert_eq!(st.refused, 1);
    assert!(
        f.backend
            .activity(10)
            .unwrap()
            .iter()
            .any(|e| e.job == Some(JobKind::Mcp))
    );
    let off = f
        .backend
        .set_mcp_enabled(McpToggle { enabled: false })
        .unwrap();
    assert!(!off.running);
    assert!(std::net::TcpStream::connect(&addr).is_err());
}

/// Strings owners on the user's real LIVE install, read only (the game folder is only read;
/// the cache entry must already exist). Prints time and memory of the first Strings query
/// (game data load, groups, owners, table) and of a warm one, and a few real rows. Run with
/// `--ignored --nocapture`.
#[test]
#[ignore]
fn measure_strings_owners_on_real_live() {
    fn status(field: &str) -> u64 {
        std::fs::read_to_string("/proc/self/status")
            .ok()
            .and_then(|s| {
                s.lines()
                    .find(|l| l.starts_with(field))
                    .and_then(|l| l.split_whitespace().nth(1)?.parse().ok())
            })
            .unwrap_or(0)
    }
    let b = RealBackend::new(RealConfig::from_env().unwrap());
    let o = b.overview().unwrap();
    let (install, _) = o
        .installs
        .iter()
        .find_map(|i| {
            i.channels
                .iter()
                .find(|c| c.channel == "LIVE")
                .map(|c| (i.id.clone(), c.clone()))
        })
        .expect("a LIVE channel");
    let target = ChannelRef {
        install,
        channel: "LIVE".into(),
    };
    let q = |search: &str, sort: StringSort| StringsQuery {
        target: target.clone(),
        search: search.into(),
        sources: vec![],
        categories: vec![],
        changed_only: false,
        sort,
        offset: 0,
        limit: 200,
        groups: vec![],
        manufacturers: vec![],
        sizes: vec![],
        group_by: GroupBy::Type,
    };
    let rss0 = status("VmRSS:");
    let t = std::time::Instant::now();
    let first = b.query_strings(q("", StringSort::Group)).unwrap();
    let cold = t.elapsed();
    let rss1 = status("VmRSS:");
    let t = std::time::Instant::now();
    b.query_strings(q("", StringSort::Key)).unwrap();
    let warm_key = t.elapsed();
    let t = std::time::Instant::now();
    let by_owner = b.query_strings(q("", StringSort::Owner)).unwrap();
    let warm_sort = t.elapsed();
    let t = std::time::Instant::now();
    let gladius = b.query_strings(q("gladius", StringSort::Owner)).unwrap();
    let warm_search = t.elapsed();
    println!(
        "keys {}: cold query {cold:?} (RSS {} -> {} MiB, peak {} MiB), key sort {warm_key:?}, owner sort {warm_sort:?}, search {warm_search:?}",
        first.all,
        rss0 / 1024,
        rss1 / 1024,
        status("VmHWM:") / 1024
    );
    println!(
        "first by owner: {:?}",
        by_owner.rows.first().map(|r| (&r.key, &r.owner))
    );
    println!("gladius: {} rows", gladius.total);
    for key in [
        "item_DescCOOL_AEGS_S01_Bracer",
        "vehicle_NameAEGS_Gladius",
        "vehicle_focus_combat",
        "manufacturer_DescAEGS",
        "Pyro1_L2_03_desc",
        "item_Desc_fta_medium_helmet_01_04_10",
        "hud_law_TrespassAreaRevokedAuthorisation",
        "item_NameBEHR_LaserCannon_S1",
        "item_NameGMISL_S03_EM_FSKI_Thunderbolt",
        "item_DescGMNI_rifle_ballistic_01_grey_red01",
        "item_Descgmni_rifle_ballistic_01_mag",
    ] {
        let p = b.query_strings(q(key, StringSort::Key)).unwrap();
        if let Some(r) = p.rows.iter().find(|r| r.key == key) {
            let o = r.owner.as_deref().unwrap();
            println!(
                "{key} -> {} | {:?} | {:?} | {:?} | {} owners | group {}",
                o.name, o.field, o.kind, o.detail, r.owners, r.group_label
            );
        }
    }
}

/// Pre-0.3.0 app folders are named in Activity once, with the version that moves them.
#[test]
fn old_app_folders_are_said_once() {
    use starorg_core::appdirs::OldFolder;
    let f = Fake::new();
    let found = vec![OldFolder {
        old: "/h/.config/starorg-strings".into(),
        new: "/h/.config/starorg-codex".into(),
    }];
    let said = || {
        f.backend
            .activity(50)
            .unwrap()
            .into_iter()
            .filter(|e| e.message.contains("/h/.config/starorg-strings"))
            .collect::<Vec<_>>()
    };
    f.backend.say_old_folders(Vec::new());
    assert!(said().is_empty());
    f.backend.say_old_folders(found.clone());
    f.backend.say_old_folders(found);
    let said = said();
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!(said[0].level, LogLevel::Warn);
    assert!(said[0].message.contains("StarOrg Codex 2.0"), "{said:?}");
}

/// A schema-1 `profile.toml` is rewritten once when the channel is listed: one Activity
/// line that names only the setting whose value changed, a backup, a sparse file. A file
/// that cannot be read warns once, not on every refresh.
#[test]
fn schema1_profile_migrates_once_with_one_activity_line() {
    let f = Fake::new();
    f.setup_live();
    let data = f.dirs.channel_dir(&f.install_id(), "LIVE");
    let path = data.join("profile.toml");
    let old = "preset = \"recommended\"\nschema = 1\n[enhance]\nbranding = true\nships = true\ncolour_test = false\n[enhance.mission]\nmax_list = 25\nowned_em = 0\ntitle_em = true\ntitle_rep_em = 2\n[enhance.tags.ship_weapons.styles]\ndamage = \"short\"\n[patches]\ndisabled = []\n";
    std::fs::write(&path, old).unwrap();
    let lines = |needle: &str| -> Vec<String> {
        f.backend
            .activity(200)
            .unwrap()
            .into_iter()
            .map(|e| e.message)
            .filter(|m| m.contains(needle))
            .collect()
    };
    f.backend.overview().unwrap();
    f.backend.overview().unwrap();
    let got = lines("Profile updated");
    assert_eq!(
        got,
        [
            "Profile updated: owned_em now follows the current default (it was saved at the old one); removed 5 saved defaults (no change); a backup is in profile.toml.bak-schema1"
        ],
    );
    assert_eq!(
        std::fs::read_to_string(data.join("profile.toml.bak-schema1")).unwrap(),
        old
    );
    let now: toml::Table = toml::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let expect: toml::Table =
        toml::from_str("branding = true\n[mission]\ntitle_rep_em = 2\n").unwrap();
    assert_eq!(
        now["schema"].as_integer(),
        Some(starorg_core::state::PROFILE_SCHEMA)
    );
    assert_eq!(now["enhance"].as_table().unwrap(), &expect);
    let p = f.backend.get_profile(f.live()).unwrap();
    assert_eq!((p.mission.owned_em, p.mission.title_rep_em), (4, 2));
    assert!(p.branding);

    // Unreadable: one warning however often the channel is listed.
    std::fs::write(&path, "schema = 1\n[enhance\n").unwrap();
    f.backend.overview().unwrap();
    f.backend.overview().unwrap();
    assert_eq!(lines("could not be updated to the new format").len(), 1);
    assert_eq!(lines("Profile updated").len(), 1);
}

#[test]
fn loot_is_missing_until_read_and_extracts_nothing() {
    let f = Fake::new();
    for target in [Some(f.live()), None] {
        for view in [LootView::Areas, LootView::Items] {
            let l = f
                .backend
                .loot_list(LootListRequest {
                    target: target.clone(),
                    view,
                })
                .unwrap();
            assert_eq!((l.state, l.view), (LootDataState::Missing, view));
            let d = f
                .backend
                .loot_detail(LootDetailRequest {
                    target: target.clone(),
                    view,
                    id: "caves/loot_caves".into(),
                    filter: None,
                    group_by: None,
                    groups: None,
                    sources: None,
                })
                .unwrap();
            assert!(d.entry.is_none() && d.groups.is_empty());
        }
    }
    assert!(!f.dirs.cache.join("mcp/LIVE").exists());
}

#[test]
fn shops_list_the_fetched_uex_files_without_extracting_anything() {
    let f = Fake::new();
    let req = |target| ShopInventoryRequest { target };
    let d = f.backend.shop_inventory(req(Some(f.live()))).unwrap();
    assert_eq!(d.state, ShopDataState::Missing);
    assert!(d.folder.as_deref().unwrap().ends_with("uex"), "{d:?}");
    let mut s = f.backend.get_settings().unwrap();
    s.network.uex = true;
    f.backend.save_settings(s).unwrap();
    f.backend.fetch_uex().unwrap();
    // With the channel (its item data is not cached: UEX names) and without one.
    for target in [Some(f.live()), None] {
        let d = f.backend.shop_inventory(req(target.clone())).unwrap();
        assert_eq!(d.state, ShopDataState::Ready);
        assert_eq!((d.shop_count, d.item_count), (1, 1));
        assert!(d.linked.is_none());
        let shop = &d.systems[0].locations[0].shops[0];
        assert_eq!(d.systems[0].name, "Stanton");
        assert_eq!(d.systems[0].locations[0].name, "Test Station");
        assert_eq!(shop.id, 7);
        let items = f
            .backend
            .shop_items(ShopItemsRequest {
                target: target.clone(),
                terminal: 7,
            })
            .unwrap();
        assert_eq!(items.items[0].name, "Fake Rifle Kestrel");
        assert_eq!(items.items[0].price_buy, Some(1200.0));
        assert!(items.items[0].record.is_none());
        // The item search finds it by a UEX name word, with its one shop.
        let found = f
            .backend
            .shop_item_search(ShopItemSearchRequest {
                target,
                query: "kestrel".into(),
                key: None,
            })
            .unwrap();
        assert_eq!(found.item.as_ref().unwrap().name, "Fake Rifle Kestrel");
        assert_eq!(found.offers.len(), 1);
        assert_eq!(found.offers[0].terminal, 7);
    }
    // Nothing was extracted for it.
    assert!(!f.dirs.cache.join("mcp/LIVE").exists());
}

#[test]
fn uex_fetch_needs_its_switch_keeps_the_token_secret_and_writes_every_file() {
    let f = Fake::new();
    let secret = "uex-test-secret-4242";
    // Off: refused, nothing asked.
    assert_eq!(
        f.backend.fetch_uex().unwrap_err().code,
        ErrorCode::NetworkOff
    );
    assert!(f.uex.tokens.lock().unwrap().is_empty());
    let mut s = f.backend.get_settings().unwrap();
    assert!(!s.network.uex);
    s.network.uex = true;
    assert!(f.backend.save_settings(s).unwrap().network.uex);

    // No token: the three public endpoints, no Authorization.
    let st = f.backend.fetch_uex().unwrap();
    assert!(st.shops_ready && st.prices_ready, "{st:?}");
    assert_eq!(st.files.len(), 3);
    assert!(st.files.iter().all(|f| f.present && f.modified.is_some()));
    assert_eq!(*f.uex.tokens.lock().unwrap(), [None, None, None]);
    let dir = f.dirs.cache.join("mcp/uex");
    let prices: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.join("uex-item-prices.json")).unwrap()).unwrap();
    assert_eq!(prices["_source"], "UEX Corp API (https://uexcorp.space)");
    assert_eq!(prices["prices"][0]["item_uuid"], "u-rifle");
    assert!(prices["prices"][0].get("price_sell").is_none());
    let terms: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.join("uex-terminals.json")).unwrap()).unwrap();
    assert_eq!(terms["summary"]["terminals"], 1);
    assert!(terms["terminals"][0].get("screenshot").is_none());
    let sells: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.join("uex-commodity-prices.json")).unwrap())
            .unwrap();
    assert_eq!(
        sells["summary"],
        serde_json::json!({ "prices": 1, "commodities": 1 })
    );
    assert_eq!(sells["prices"][0]["price_sell"], 3800);
    assert!(sells["prices"][0].get("container_sizes").is_none());

    // A token: saved, never shown, sent.
    assert_eq!(
        f.backend.uex_token_status().unwrap(),
        UexTokenStatus {
            set: false,
            store: None
        }
    );
    assert_eq!(
        f.backend
            .set_uex_token(UexTokenRequest {
                token: Some("has space".into())
            })
            .unwrap_err()
            .code,
        ErrorCode::Invalid
    );
    let t = f
        .backend
        .set_uex_token(UexTokenRequest {
            token: Some(format!(" {secret} ")),
        })
        .unwrap();
    assert!(t.set && t.store.is_some());
    assert!(
        !format!(
            "{:?}",
            UexTokenRequest {
                token: Some(secret.into())
            }
        )
        .contains(secret)
    );
    f.backend.fetch_uex().unwrap();
    assert_eq!(
        f.uex.tokens.lock().unwrap()[3..],
        [
            Some(secret.to_string()),
            Some(secret.to_string()),
            Some(secret.to_string())
        ]
    );

    // A refused token: an error that does not hold it; the files stay.
    f.uex
        .refuse
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let e = f.backend.fetch_uex().unwrap_err();
    assert_eq!(e.code, ErrorCode::Invalid);
    assert!(
        e.message.contains("token") && !e.message.contains(secret),
        "{}",
        e.message
    );
    assert!(f.backend.obtain_status().unwrap().shops_ready);

    // Nowhere else: not in app.json, config.toml, Activity or diagnostics.
    for p in [
        f.dirs.config.join("app.json"),
        f.dirs.config.join("config.toml"),
    ] {
        if let Ok(text) = std::fs::read_to_string(&p) {
            assert!(!text.contains(secret), "{} holds the token", p.display());
        }
    }
    let log = f.backend.activity(100).unwrap();
    assert!(log.iter().any(
        |l| l.job == Some(JobKind::Uex) && l.message.starts_with("Downloaded UEX market data")
    ));
    assert!(log.iter().any(|l| l.message == "UEX token saved (keyring)"));
    assert!(log.iter().all(|l| !l.message.contains(secret)));
    assert!(
        !f.backend
            .export_diagnostics()
            .unwrap()
            .text
            .contains(secret)
    );

    // Removed: status says so and the next fetch sends none.
    f.uex
        .refuse
        .store(false, std::sync::atomic::Ordering::SeqCst);
    let t = f
        .backend
        .set_uex_token(UexTokenRequest { token: None })
        .unwrap();
    assert_eq!(
        t,
        UexTokenStatus {
            set: false,
            store: None
        }
    );
    f.backend.fetch_uex().unwrap();
    assert_eq!(f.uex.tokens.lock().unwrap().last().unwrap(), &None);
}

/// The finder does not scan the logs again for the channel `list_characters` scanned a moment
/// ago (the Blueprints screen asks both at once); any other channel's scan is not skipped.
#[test]
fn the_finder_reuses_the_scan_list_characters_just_did() {
    if elevated() {
        return;
    }
    let f = Fake::new();
    let log = f.lib.join("LIVE/Game.log");
    let head = format!(
        "<2026-03-02T09:59:00.000Z> Log started\n{LOGIN}{}",
        bp_line("2026-03-02T10:05:00.000Z", "Fake Rifle Kestrel"),
    );
    std::fs::write(&log, &head).unwrap();
    f.setup_live();
    assert_eq!(
        f.backend.list_characters(f.live()).unwrap().characters[0].owned,
        1
    );
    // A blueprint lands in the log right after the scan.
    std::fs::write(
        &log,
        format!(
            "{head}{}",
            bp_line("2026-03-02T10:06:00.000Z", "Unknown Test Visor")
        ),
    )
    .unwrap();
    let finder = || {
        f.backend
            .blueprint_finder(BlueprintFinderRequest {
                install: f.live().install,
                channels: vec!["LIVE".into()],
            })
            .unwrap()
            .channels
            .into_iter()
            .find(|c| c.channel == "LIVE")
            .unwrap()
            .owned
    };
    assert_eq!(finder(), 1, "the scan a moment ago stands in");
    // Another channel listed since: LIVE's logs are scanned again.
    let mut ptu = f.live();
    ptu.channel = "PTU".into();
    f.backend.list_characters(ptu).unwrap();
    assert_eq!(finder(), 2);
    assert_eq!(
        f.backend.list_characters(f.live()).unwrap().characters[0].owned,
        2
    );
}

#[test]
fn the_finder_and_list_characters_opened_together_both_see_the_new_scan() {
    if elevated() {
        return;
    }
    let f = Fake::new();
    let log = f.lib.join("LIVE/Game.log");
    let mut text = format!(
        "<2026-03-02T09:59:00.000Z> Log started\n{LOGIN}{}",
        bp_line("2026-03-02T10:05:00.000Z", "Fake Rifle Kestrel"),
    );
    std::fs::write(&log, &text).unwrap();
    f.setup_live();
    f.backend.list_characters(f.live()).unwrap();
    let req = || BlueprintFinderRequest {
        install: f.live().install,
        channels: vec!["LIVE".into()],
    };
    // Each round: a blueprint lands in the log (a play session), then the screen opens and
    // asks for both at once, in either order; neither may read the store mid-scan.
    for round in 0..8u32 {
        // Past the scan memo: both callers want a fresh scan.
        let mut other = f.live();
        other.channel = "PTU".into();
        f.backend.list_characters(other).unwrap();
        text.push_str(&bp_line(
            &format!("2026-03-02T10:{:02}:00.000Z", 10 + round),
            &format!("Unknown Test Visor {round}"),
        ));
        std::fs::write(&log, &text).unwrap();
        let want = 2 + round;
        let gate = std::sync::Barrier::new(2);
        let (listed, found) = std::thread::scope(|s| {
            let a = s.spawn(|| {
                if round % 2 == 0 {
                    gate.wait();
                }
                let v = f.backend.list_characters(f.live()).unwrap();
                v.characters[0].owned
            });
            let b = s.spawn(|| {
                if round % 2 == 1 {
                    gate.wait();
                }
                let r = f.backend.blueprint_finder(req()).unwrap();
                r.channels
                    .into_iter()
                    .find(|c| c.channel == "LIVE")
                    .unwrap()
                    .owned
            });
            gate.wait();
            (a.join().unwrap(), b.join().unwrap())
        });
        assert_eq!(listed, want, "round {round}: characters");
        assert_eq!(found, want, "round {round}: finder");
    }
}

/// Diff of an older cached build (dataset cache, WHERE TO GET) against the current build with
/// its GameData read: only the datasets both hold are compared, so GameData (never in a
/// cached build) and a dataset extracted for one build only do not show as all added.
#[test]
fn a_cached_build_diff_compares_only_the_datasets_both_hold() {
    use starorg_codex_app::contract::dev::*;
    let f = Fake::new();
    f.setup_live();
    f.backend
        .read_game_data(ReadGameDataRequest { target: f.live() })
        .unwrap();
    let mut s = f.backend.get_settings().unwrap();
    s.advanced.developer_mode = true;
    f.backend.save_settings(s).unwrap();
    let live = f.live();
    let mcp = f.dirs.cache.join("mcp/LIVE");
    let fp = starorg_mcp::store::Store::fingerprint(&f.lib.join("LIVE/Data.p4k"));
    let weapons = |n: u32| {
        let rows: Vec<String> = (1..=n)
            .map(|i| format!(r#"{{"name":"W{i}","dps":{}}}"#, 10 * i))
            .collect();
        format!(r#"{{"_source":"syn","shipWeapons":[{}]}}"#, rows.join(","))
    };
    // Stamped as this build's code would (an unstamped dataset is not served).
    let put = |dir: &std::path::Path, name: &str, body: &str| {
        let d = name.strip_suffix(".json").unwrap();
        std::fs::create_dir_all(starorg_mcp::stamps::data_dir(dir)).unwrap();
        std::fs::write(starorg_mcp::stamps::file(dir, d), body).unwrap();
        starorg_mcp::stamps::write(dir, d, starorg_mcp::stamps::LOCAL, None).unwrap();
    };
    let current = mcp.join(format!("4.10.200.58746-{fp}"));
    let older = mcp.join("4.10.197.2878-0a1b2c3d");
    // The same version as the current build, under another fingerprint (an app update).
    let again = mcp.join("4.10.200.58746-deadbeef");
    put(&current, "game-weapons.json", &weapons(3));
    put(
        &current,
        "game-law.json",
        r#"{"_source":"syn","laws":[{"name":"L1"}]}"#,
    );
    put(&older, "game-weapons.json", &weapons(2));
    put(&again, "game-weapons.json", &weapons(3));
    let src = f.backend.dev_sources(live.clone()).unwrap();
    let build = src.iter().find(|s| s.id == "build:LIVE").unwrap();
    let files: Vec<&str> = build.datasets.iter().map(|d| d.file.as_str()).collect();
    assert_eq!(
        files,
        ["gamedata.json", "game-law.json", "game-weapons.json"]
    );
    let label = |id: &str| src.iter().find(|s| s.id == id).unwrap().label.clone();
    assert_eq!(
        label("cached:LIVE:4.10.197.2878-0a1b2c3d"),
        "LIVE 4.10.197.2878 (cached)"
    );
    assert_eq!(
        label("cached:LIVE:4.10.200.58746-deadbeef"),
        "LIVE 4.10.200.58746 (cached, deadbeef)",
        "a version the current build has too is told apart"
    );
    let diff = |a: &str, b: &str| {
        f.backend.dev_diff(
            DevDiffRequest {
                target: live.clone(),
                a: a.into(),
                b: b.into(),
            },
            &|_| {},
        )
    };
    let d = diff("cached:LIVE:4.10.197.2878-0a1b2c3d", "build:LIVE").unwrap();
    assert!(!d.tables.is_empty());
    assert!(
        d.tables.iter().all(|t| t.dataset == "game-weapons.json"),
        "{:?}",
        d.tables.iter().map(|t| &t.dataset).collect::<Vec<_>>()
    );
    let t = &d.tables[0];
    assert_eq!(t.table, "shipWeapons");
    assert_eq!((t.added, t.removed, t.changed), (1, 0, 0));
    // The other way round too.
    let d = diff("build:LIVE", "cached:LIVE:4.10.197.2878-0a1b2c3d").unwrap();
    assert!(d.tables.iter().all(|t| t.dataset == "game-weapons.json"));
    // Nothing in common: said, not an empty or one-sided comparison.
    let lonely = mcp.join("4.10.100.1-00000001");
    put(
        &lonely,
        "game-ammo.json",
        r#"{"_source":"syn","ammo":[{"name":"A1"}]}"#,
    );
    f.backend.dev_sources(live.clone()).unwrap();
    let e = diff("cached:LIVE:4.10.100.1-00000001", "build:LIVE").unwrap_err();
    assert_eq!(e.code, ErrorCode::Invalid);
    assert!(e.message.contains("no dataset in common"), "{}", e.message);
}

/// "Read game data" takes no progress callback, so its steps reach the window through the
/// job feed: every step in order, each with its own label, then the end. Before the feed the
/// read ran with no bar at all.
#[test]
fn read_game_data_reports_its_steps_to_the_window() {
    let f = Fake::new();
    f.setup_live();
    let seen: Arc<Mutex<Vec<JobProgress>>> = Arc::default();
    let log = seen.clone();
    f.backend
        .job_feed()
        .set_sink(Arc::new(move |p| log.lock().unwrap().push(p)));
    f.backend
        .read_game_data(ReadGameDataRequest { target: f.live() })
        .unwrap();
    let seen = seen.lock().unwrap();
    let reads: Vec<&JobProgress> = seen.iter().filter(|p| p.kind == JobKind::Extract).collect();
    let id = &reads[0].job;
    assert!(
        reads.iter().all(|p| &p.job == id && p.steps == 6),
        "{reads:?}"
    );
    let running: Vec<u32> = reads
        .iter()
        .filter(|p| p.phase == JobPhase::Running)
        .map(|p| p.step)
        .collect();
    let mut steps = running.clone();
    steps.dedup();
    assert_eq!(steps, [1, 2, 3, 4, 5, 6], "{running:?}");
    assert!(reads.iter().any(|p| p.label == "Reading mining data"));
    assert_eq!(reads.last().unwrap().phase, JobPhase::Done);
    assert_eq!(reads.last().unwrap().detail, None);
}

// ---------------------------------------------------------------------------------------
// Sign-out and token removal over a keyring that refuses, or a system without one
// ---------------------------------------------------------------------------------------

/// A keyring stand-in. `there: false`: a system without any keyring service (every call fails
/// the way no Secret Service on the session bus does). `refuse`: a keyring that holds the
/// entry and refuses its delete (a locked item, a dismissed unlock prompt).
struct StandInKeyring {
    there: bool,
    refuse: bool,
    /// A keyring service there that fails every call (a hung daemon, `NoReply`): never absent.
    failing: bool,
    kept: Mutex<Vec<(String, String)>>,
}

impl StandInKeyring {
    fn new(there: bool, refuse: bool) -> Arc<Self> {
        Arc::new(Self {
            there,
            refuse,
            failing: false,
            kept: Mutex::new(Vec::new()),
        })
    }

    /// A Secret Service on the bus that answers every call with a failure.
    fn failing() -> Arc<Self> {
        Arc::new(Self {
            there: true,
            refuse: false,
            failing: true,
            kept: Mutex::new(Vec::new()),
        })
    }

    fn check(&self) -> Result<(), keyring::Error> {
        if !self.there {
            return Err(Self::no_service());
        }
        if self.failing {
            return Err(keyring::Error::PlatformFailure(
                "D-Bus: no reply (synthetic)".into(),
            ));
        }
        Ok(())
    }

    fn no_service() -> keyring::Error {
        keyring::Error::PlatformFailure("no secret service (synthetic)".into())
    }
}

impl Keyring for StandInKeyring {
    fn get(&self, slot: Slot) -> Result<String, keyring::Error> {
        self.check()?;
        let key = format!("{slot:?}");
        self.kept
            .lock()
            .unwrap()
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, v)| v.clone())
            .ok_or(keyring::Error::NoEntry)
    }
    fn set(&self, slot: Slot, secret: &str) -> Result<(), keyring::Error> {
        self.check()?;
        let key = format!("{slot:?}");
        let mut kept = self.kept.lock().unwrap();
        kept.retain(|(k, _)| *k != key);
        kept.push((key, secret.to_string()));
        Ok(())
    }
    fn delete(&self, slot: Slot) -> Result<(), keyring::Error> {
        self.check()?;
        if self.refuse {
            return Err(keyring::Error::NoStorageAccess(
                "the item is locked (synthetic)".into(),
            ));
        }
        let key = format!("{slot:?}");
        self.kept.lock().unwrap().retain(|(k, _)| *k != key);
        Ok(())
    }
    fn absent(&self, err: &keyring::Error) -> bool {
        !self.there && matches!(err, keyring::Error::PlatformFailure(_))
    }
}

/// Tokens over `keyring`, with the file copies in a temp folder.
fn tokens_over(keyring: Arc<StandInKeyring>) -> (tempfile::TempDir, Arc<KeyringOrFile>) {
    let t = tempfile::tempdir().unwrap();
    let store = Arc::new(KeyringOrFile::with_keyring(
        t.path().join("starorg-tokens"),
        keyring,
    ));
    (t, store)
}

fn app_json(f: &Fake) -> serde_json::Value {
    serde_json::from_slice(&std::fs::read(f.dirs.config.join("app.json")).unwrap()).unwrap()
}

/// A stale file copy next to whatever the keyring holds (an earlier run without a keyring).
fn file_copy(store: &KeyringOrFile, slot: Slot) {
    let p = store.file_path(slot);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(&p, "synthetic-file-copy").unwrap();
}

#[test]
fn starorg_sign_out_without_any_keyring_service_signs_out_and_removes_the_file_copy() {
    let m = starorg_server();
    let (_t, store) = tokens_over(StandInKeyring::new(false, false));
    let f = starorg_fake_with(&m, Some(store.clone()));
    set_sync(&f, true, |_| {});
    let st = f.backend.starorg_login("LIVE".into()).unwrap();
    assert!(st.connected);
    let slot = Slot::StarOrg(st.environment);
    assert!(store.file_path(slot).exists(), "kept in the file");
    let st = f.backend.starorg_logout("LIVE".into()).unwrap();
    assert!(!st.connected && st.user.is_none(), "{st:?}");
    assert!(!store.file_path(slot).exists(), "the file copy stayed");
    assert!(store.get(slot).unwrap().is_none());
    assert!(
        app_json(&f)["starorg"]
            .as_object()
            .is_none_or(|o| o.is_empty()),
        "the account card stayed"
    );
}

#[test]
fn starorg_sign_out_over_a_refusing_keyring_says_so_and_still_clears_the_app() {
    let m = starorg_server();
    let (_t, store) = tokens_over(StandInKeyring::new(true, true));
    let f = starorg_fake_with(&m, Some(store.clone()));
    set_sync(&f, true, |_| {});
    let st = f.backend.starorg_login("LIVE".into()).unwrap();
    assert!(st.connected);
    let slot = Slot::StarOrg(st.environment);
    file_copy(&store, slot);
    let e = f.backend.starorg_logout("LIVE".into()).unwrap_err();
    assert_eq!(e.code, ErrorCode::Internal);
    assert!(
        e.message.contains("could not be removed from the keyring"),
        "{}",
        e.message
    );
    assert!(!store.file_path(slot).exists(), "the file copy stayed");
    // The app is signed out all the same: no account card, nothing sent with the kept token.
    assert!(
        app_json(&f)["starorg"]
            .as_object()
            .is_none_or(|o| o.is_empty()),
        "the account card stayed"
    );
    let st = f.backend.starorg_status("LIVE".into()).unwrap();
    assert!(!st.connected && st.user.is_none(), "{st:?}");
    let log = f.backend.activity(50).unwrap();
    assert!(
        log.iter()
            .any(|l| l.message.contains("could not be removed from the keyring")),
        "{log:?}"
    );
}

#[test]
fn starorg_environment_switch_goes_on_over_a_failing_keyring_and_warns() {
    let m = starorg_server();
    let (_t, store) = tokens_over(StandInKeyring::failing());
    let f = starorg_fake_with(&m, Some(store.clone()));
    // Never signed in: the switch, and back, and again.
    for env in [StarOrgEnv::Dev, StarOrgEnv::Production, StarOrgEnv::Dev] {
        let mut s = f.backend.get_settings().unwrap();
        s.starorg.environment = env;
        let s = f
            .backend
            .save_settings(s)
            .expect("a keyring that fails never blocks the environment switch");
        assert_eq!(s.starorg.environment, env);
    }
    // Signed in (the token in the file, the keyring failing): the switch signs it out.
    set_sync(&f, true, |_| {});
    let st = f.backend.starorg_login("LIVE".into()).unwrap();
    assert!(st.connected);
    let slot = Slot::StarOrg(st.environment);
    assert!(store.file_path(slot).exists(), "kept in the file");
    let s = set_sync(&f, true, |s| s.environment = StarOrgEnv::Production);
    assert_eq!(s.starorg.environment, StarOrgEnv::Production);
    assert!(!store.file_path(slot).exists(), "the file copy stayed");
    let st = f.backend.starorg_status("LIVE".into()).unwrap();
    assert!(!st.connected && st.user.is_none(), "{st:?}");
    let log = f.backend.activity(50).unwrap();
    assert!(
        log.iter()
            .any(|l| l.message.contains("could not be removed from the keyring")),
        "no warning in the log: {log:?}"
    );
}

fn uex_on(f: &Fake) {
    let mut s = f.backend.get_settings().unwrap();
    s.network.uex = true;
    f.backend.save_settings(s).unwrap();
}

#[test]
fn uex_token_removal_without_any_keyring_service_is_done() {
    let (_t, store) = tokens_over(StandInKeyring::new(false, false));
    let f = Fake::with_tokens(
        "http://127.0.0.1:9",
        TestSources::default(),
        Some(store.clone()),
    );
    uex_on(&f);
    let t = f
        .backend
        .set_uex_token(UexTokenRequest {
            token: Some("uex-test-secret-5151".into()),
        })
        .unwrap();
    assert!(t.set);
    assert!(store.file_path(Slot::Uex).exists());
    let t = f
        .backend
        .set_uex_token(UexTokenRequest { token: None })
        .unwrap();
    assert!(!t.set && t.store.is_none());
    assert!(!store.file_path(Slot::Uex).exists());
    assert!(app_json(&f)["uex_token"].is_null());
}

#[test]
fn uex_token_removal_over_a_refusing_keyring_says_so_and_never_sends_it_again() {
    let secret = "uex-test-secret-6262";
    let (_t, store) = tokens_over(StandInKeyring::new(true, true));
    let f = Fake::with_tokens(
        "http://127.0.0.1:9",
        TestSources::default(),
        Some(store.clone()),
    );
    uex_on(&f);
    f.backend
        .set_uex_token(UexTokenRequest {
            token: Some(secret.into()),
        })
        .unwrap();
    file_copy(&store, Slot::Uex);
    let e = f
        .backend
        .set_uex_token(UexTokenRequest { token: None })
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::Internal);
    assert!(
        e.message.contains("could not be removed from the keyring"),
        "{}",
        e.message
    );
    assert!(!e.message.contains(secret), "a secret in the error");
    assert!(!store.file_path(Slot::Uex).exists(), "the file copy stayed");
    assert!(
        app_json(&f)["uex_token"].is_null(),
        "the app file still names it"
    );
    assert!(!f.backend.uex_token_status().unwrap().set);
    f.backend.fetch_uex().unwrap();
    assert_eq!(
        f.uex.tokens.lock().unwrap().last().unwrap(),
        &None,
        "sent after removal"
    );
}

/// Dumper's Repo stand-in: nothing acquired yet; every upload is new.
#[derive(Default)]
struct FakeDumpers(Mutex<Vec<String>>);

impl starorg_net::dumpers::DumpersTransport for FakeDumpers {
    fn send(
        &self,
        _key: &str,
        body: Option<&str>,
    ) -> Result<starorg_net::dumpers::Answer, starorg_net::dumpers::DumpersError> {
        let answer = match body {
            None => serde_json::json!({ "success": true, "blueprints": [] }),
            Some(b) => {
                let v: serde_json::Value = serde_json::from_str(b).unwrap();
                let name = v["blueprint"].as_str().unwrap().to_string();
                self.0.lock().unwrap().push(name.clone());
                serde_json::json!({ "success": true, "blueprint": name, "duplicate": false })
            }
        };
        Ok(starorg_net::dumpers::Answer {
            status: 200,
            body: answer.to_string().into_bytes(),
        })
    }
}

#[test]
fn dumpers_upload_needs_the_switch_and_key_and_sends_each_blueprint_once() {
    if elevated() {
        return;
    }
    let m = starorg_server();
    let Fake {
        _t, backend, lib, ..
    } = starorg_fake(&m);
    let site = Arc::new(FakeDumpers::default());
    let b = Arc::into_inner(backend)
        .unwrap()
        .with_dumpers(DumpersDeps::with(site.clone(), std::time::Duration::ZERO));
    let key = format!("tp_{}", "a".repeat(48));
    b.set_dumpers_key(DumpersKeyRequest {
        key: Some(key.clone()),
    })
    .unwrap();
    assert!(matches!(
        b.dumpers_sync().unwrap_err().code,
        ErrorCode::NetworkOff
    ));
    b.dumpers_auto_tick();
    assert!(site.0.lock().unwrap().is_empty());

    let mut s = b.get_settings().unwrap();
    s.network.dumpers = true;
    s.network.dumpers_auto = true;
    b.save_settings(s).unwrap();
    b.dumpers_auto_tick();
    assert_eq!(site.0.lock().unwrap().len(), 2);
    b.dumpers_auto_tick();
    assert_eq!(site.0.lock().unwrap().len(), 2);

    // A new unlock in the log goes up by itself, alone.
    let log = lib.join("LIVE/Game.log");
    let mut text = std::fs::read_to_string(&log).unwrap();
    text.push_str(&bp_line("2026-03-02T11:00:00.000Z", "Fake Helmet"));
    std::fs::write(&log, text).unwrap();
    b.dumpers_auto_tick();
    assert_eq!(site.0.lock().unwrap().len(), 3);
    assert!(b.dumpers_status().unwrap().last_sync.is_some());

    // Sync now asks again (this site never has any): every blueprint once. It reads the game
    // data, which marking by hand needs.
    let sync = || {
        site.0.lock().unwrap().clear();
        b.dumpers_sync().unwrap();
        let mut sent = site.0.lock().unwrap().clone();
        sent.sort();
        sent
    };
    let before = sync();
    assert_eq!(before.len(), 3, "{before:?}");

    // "I own this" on a blueprint the logs gave as well (filed under its id, not its name): not
    // sent a second time, by itself or by hand.
    let live = ChannelRef {
        install: b.overview().unwrap().installs[0].id.clone(),
        channel: "LIVE".into(),
    };
    let who = b.list_characters(live.clone()).unwrap().characters[0]
        .id
        .clone();
    let marked = b
        .set_blueprint_owned(SetBlueprintOwnedRequest {
            target: live,
            character: who,
            blueprint: "bp-fake-rifle".into(),
            owned: true,
        })
        .unwrap();
    assert!(marked.changed);
    b.dumpers_auto_tick();
    assert_eq!(site.0.lock().unwrap().len(), 3);
    assert_eq!(sync(), before);

    // Removing the key stops it.
    b.set_dumpers_key(DumpersKeyRequest { key: None }).unwrap();
    assert!(!b.dumpers_status().unwrap().key_set);
    b.dumpers_auto_tick();
    assert_eq!(site.0.lock().unwrap().len(), 3);
}

/// Counts every request, reads included, then answers as [`FakeDumpers`].
#[derive(Default)]
struct CountingDumpers {
    calls: Mutex<u32>,
    site: FakeDumpers,
}

impl starorg_net::dumpers::DumpersTransport for CountingDumpers {
    fn send(
        &self,
        key: &str,
        body: Option<&str>,
    ) -> Result<starorg_net::dumpers::Answer, starorg_net::dumpers::DumpersError> {
        *self.calls.lock().unwrap() += 1;
        self.site.send(key, body)
    }
}

/// 2.1: the upload is the Dumper's Repo plugin, whose switch is the earlier `network.dumpers`. Whoever
/// had "Upload blueprints to Dumper's Repo" on has the plugin on, with the key kept; the plugin
/// off makes no request at all, by itself or on Sync now, and keeps the key.
#[test]
fn dumpers_plugin_keeps_the_2_1_switch_and_off_sends_nothing() {
    use starorg_codex_app::contract::plugins::{PluginBackend, PluginSetOutcome, PluginSetRequest};
    if elevated() {
        return;
    }
    let m = starorg_server();
    let Fake { _t, backend, .. } = starorg_fake(&m);
    let site = Arc::new(CountingDumpers::default());
    let b = Arc::new(
        Arc::into_inner(backend)
            .unwrap()
            .with_dumpers(DumpersDeps::with(site.clone(), std::time::Duration::ZERO)),
    );
    // As 2.1 left it: the switch and its automatic upload on, a key saved.
    b.set_dumpers_key(DumpersKeyRequest {
        key: Some(format!("tp_{}", "b".repeat(48))),
    })
    .unwrap();
    let mut s = b.get_settings().unwrap();
    s.network.dumpers = true;
    s.network.dumpers_auto = true;
    b.save_settings(s).unwrap();

    // The update's first start, as `crate::run` does it.
    let shared: Arc<dyn Backend> = b.clone();
    b.plugins_attach(Arc::downgrade(&shared));
    let row = || {
        b.plugins_list()
            .unwrap()
            .plugins
            .into_iter()
            .find(|p| p.id == "tools.starorg.dumpers")
            .unwrap()
    };
    assert!(row().enabled, "on, as the 2.1 switch was");
    assert!(b.dumpers_status().unwrap().key_set, "the key is kept");

    // Off: the one value goes off; no request, automatic or by hand; the key stays.
    let off = b
        .plugin_set_enabled(PluginSetRequest {
            id: "tools.starorg.dumpers".into(),
            enabled: false,
            confirm: false,
        })
        .unwrap();
    assert_eq!(off.outcome, PluginSetOutcome::Done);
    assert!(!row().enabled);
    assert!(!b.get_settings().unwrap().network.dumpers);
    b.dumpers_auto_tick();
    assert!(matches!(
        b.dumpers_sync().unwrap_err().code,
        ErrorCode::NetworkOff
    ));
    assert_eq!(*site.calls.lock().unwrap(), 0, "no request while off");
    assert!(b.dumpers_status().unwrap().key_set, "off keeps the key");

    // On again: it uploads.
    b.plugin_set_enabled(PluginSetRequest {
        id: "tools.starorg.dumpers".into(),
        enabled: true,
        confirm: false,
    })
    .unwrap();
    assert!(b.get_settings().unwrap().network.dumpers);
    b.dumpers_auto_tick();
    assert_eq!(site.site.0.lock().unwrap().len(), 2);
}

/// Turns the Dumper's Repo plugin off as its first upload goes through, as a player would
/// mid-run; then answers as [`FakeDumpers`].
#[derive(Default)]
struct OffMidRun {
    backend: std::sync::OnceLock<std::sync::Weak<RealBackend>>,
    site: FakeDumpers,
}

impl starorg_net::dumpers::DumpersTransport for OffMidRun {
    fn send(
        &self,
        key: &str,
        body: Option<&str>,
    ) -> Result<starorg_net::dumpers::Answer, starorg_net::dumpers::DumpersError> {
        let a = self.site.send(key, body)?;
        if body.is_some()
            && let Some(b) = self.backend.get().and_then(std::sync::Weak::upgrade)
        {
            let mut s = b.get_settings().unwrap();
            s.network.dumpers = false;
            b.save_settings(s).unwrap();
        }
        Ok(a)
    }
}

/// Off mid-run: the rest is not sent; the run ends as stopped, not as a failure, and the next
/// run (on again) sends only what did not go.
#[test]
fn dumpers_turned_off_mid_run_sends_nothing_more() {
    if elevated() {
        return;
    }
    let m = starorg_server();
    let Fake { _t, backend, .. } = starorg_fake(&m);
    let site = Arc::new(OffMidRun::default());
    let b = Arc::new(
        Arc::into_inner(backend)
            .unwrap()
            .with_dumpers(DumpersDeps::with(site.clone(), std::time::Duration::ZERO)),
    );
    site.backend.set(Arc::downgrade(&b)).unwrap();
    b.set_dumpers_key(DumpersKeyRequest {
        key: Some(format!("tp_{}", "d".repeat(48))),
    })
    .unwrap();
    let mut s = b.get_settings().unwrap();
    s.network.dumpers = true;
    b.save_settings(s).unwrap();
    let e = b.dumpers_sync().unwrap_err();
    assert!(matches!(e.code, ErrorCode::NetworkOff), "{e:?}");
    assert_eq!(e.message, "Stopped: the plugin was turned off.");
    assert_eq!(
        site.site.0.lock().unwrap().len(),
        1,
        "one went, the rest stopped"
    );
    let status = b.dumpers_status().unwrap();
    assert_eq!(status.last_error, None, "a stop is not a failure");

    // On again (the automatic run is not held back by a stop): only the one left goes.
    site.site.0.lock().unwrap().clear();
    let mut s = b.get_settings().unwrap();
    s.network.dumpers = true;
    s.network.dumpers_auto = true;
    b.save_settings(s).unwrap();
    b.dumpers_auto_tick();
    assert_eq!(site.site.0.lock().unwrap().len(), 1);
}

// ---- The update from 1.13 (docs/release.md) -----------------------------------------------

#[cfg(not(windows))]
use starorg_codex_app::contract::{plugins::*, telemetry::*};

#[cfg(not(windows))]
fn json<T: serde::Serialize>(v: T) -> serde_json::Value {
    serde_json::to_value(v).unwrap()
}

/// Everything a 1.13 user set, as the backend reads it: the same questions to 1.13 and to this
/// version (fixtures/update-1.13/README.md).
#[cfg(not(windows))]
fn what_the_user_has(f: &Fake) -> serde_json::Value {
    let cfg = starorg_core::config::Config::load(&f.dirs).unwrap();
    let relay = starorg_core::config::relay_prefs(&cfg);
    let lan = starorg_core::config::lan_prefs(&cfg);
    let overlay = starorg_core::config::overlay_prefs(&cfg);
    let bridge = starorg_core::config::bridge_prefs(&cfg);
    let read = |p: PathBuf| -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
    };
    let fleet = f
        .backend
        .fleet_view(FleetViewRequest {
            target: f.live(),
            read_game_data: false,
        })
        .unwrap();
    let patches: Vec<_> = f
        .backend
        .list_patches(f.live())
        .unwrap()
        .iter()
        .map(|p| {
            let v = json(p);
            serde_json::json!([v["id"], v["enabled"]])
        })
        .collect();
    let t = f.backend.telemetry_status().unwrap();
    serde_json::json!({
        "settings": json(f.backend.get_settings().unwrap()),
        "window": json(f.backend.window_settings().unwrap()),
        "profile": json(f.backend.get_profile(f.live()).unwrap()),
        "overrides": json(f.backend.list_overrides(f.live()).unwrap()),
        "patches": patches,
        "characters": json(f.backend.list_characters(f.live()).unwrap()),
        "owned": json(f.backend.owned_blueprints(CharacterRequest { target: f.live(), character: "300003".into() }).unwrap()),
        "ships": [json(fleet.scope), json(fleet.settings)],
        "backups": json(f.backend.list_backups(f.live()).unwrap())["backups"].as_array().map(Vec::len),
        "set_up": f.backend.overview().unwrap().installs[0].channels.iter().map(|c| (c.channel.clone(), c.set_up)).collect::<Vec<_>>(),
        "telemetry": json(t.settings),
        "alerts": json(f.backend.telemetry_alerts().unwrap().settings),
        "sounds": json(f.backend.telemetry_sounds().unwrap()),
        "bridge": [json(bridge.enabled), json(bridge.port), json(bridge.allow_triggers), json(bridge.approved)],
        "lan": [json(lan.enabled), json(&lan.bind), json(lan.port)],
        "lan_devices": read(f.dirs.config.join("lan-devices.json")),
        "overlay": [json(overlay.enabled), json(overlay.port), json(&overlay.views)],
        "relay": [json(&relay.address), json(&relay.room), json(&relay.member_name), json([relay.groups.ship, relay.groups.pilot, relay.groups.flight, relay.groups.location, relay.groups.crime, relay.groups.contract])],
    })
}

#[cfg(not(windows))]
fn update_fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/update-1.13")
}

/// Every file under `from`, as paths under it.
#[cfg(not(windows))]
fn files_under(from: &std::path::Path) -> Vec<PathBuf> {
    walk(from)
        .into_iter()
        .filter(|p| p.is_file())
        .map(|p| p.strip_prefix(from).unwrap().to_owned())
        .collect()
}

/// The fixture's name of a file as it is called in this temp folder.
#[cfg(not(windows))]
fn real_name(rel: &std::path::Path, cfg_hash: &str) -> PathBuf {
    let text = rel.to_str().unwrap();
    PathBuf::from(
        text.replace("Game.log.txt", "Game.log")
            .replace("cfg/PTU.", &format!("cfg/{cfg_hash}.")),
    )
}

/// The profile 1.13.0 wrote, under the fake install, as a user's PC has it at the update.
#[cfg(not(windows))]
fn updated_from_1_13() -> Fake {
    // Never dial a real game that may be listening on this PC.
    starorg_core::telemetry::discover::test_set_fixed_ports(Some(vec![]));
    Fake::with_files(
        "http://127.0.0.1:9",
        TestSources::default(),
        None,
        |base, lib, dirs| {
            let hash = starorg_core::usercfg::path_hash(&lib.join("PTU/USER.cfg"));
            for (part, to) in [
                ("app", dirs.config.parent().unwrap().to_owned()),
                ("game", lib.to_owned()),
            ] {
                let from = update_fixture().join(part);
                for rel in files_under(&from) {
                    let bytes = std::fs::read(from.join(&rel)).unwrap();
                    let bytes = match String::from_utf8(bytes) {
                        Ok(t) => t
                            .replace("@BASE@", base.to_str().unwrap())
                            .replace("cfg/PTU.", &format!("cfg/{hash}."))
                            .into_bytes(),
                        Err(e) => e.into_bytes(),
                    };
                    let dst = to.join(real_name(&rel, &hash));
                    std::fs::create_dir_all(dst.parent().unwrap()).unwrap();
                    std::fs::write(dst, bytes).unwrap();
                }
            }
        },
    )
}

/// `now` still says everything `was` said; new keys may stand beside them. Differences as
/// `path: was -> now`.
#[cfg(not(windows))]
fn lost(was: &serde_json::Value, now: &serde_json::Value, at: &str, out: &mut Vec<String>) {
    match (was, now) {
        (serde_json::Value::Object(a), serde_json::Value::Object(b)) => {
            for (k, v) in a {
                match b.get(k) {
                    Some(n) => lost(v, n, &format!("{at}.{k}"), out),
                    None => out.push(format!("{at}.{k}: {v} -> gone")),
                }
            }
        }
        (serde_json::Value::Array(a), serde_json::Value::Array(b)) if a.len() == b.len() => {
            for (i, (v, n)) in a.iter().zip(b).enumerate() {
                lost(v, n, &format!("{at}[{i}]"), out);
            }
        }
        _ if was == now => {}
        _ => out.push(format!("{at}: {was} -> {now}")),
    }
}

/// What a JSON or TOML file holds; `None` for any other kind.
#[cfg(not(windows))]
fn parsed(path: &std::path::Path) -> Option<serde_json::Value> {
    let text = std::fs::read_to_string(path).ok()?;
    match path.extension()?.to_str()? {
        "json" => Some(serde_json::from_str(&text).unwrap()),
        "toml" => Some(json(text.parse::<toml::Table>().unwrap())),
        _ => None,
    }
}

/// What the files 1.13 wrote no longer say (1.13 must still open them after a way back).
#[cfg(not(windows))]
fn files_lost(f: &Fake) -> Vec<String> {
    let base = f.base.to_str().unwrap();
    let hash = starorg_core::usercfg::path_hash(&f.lib.join("PTU/USER.cfg"));
    let from = update_fixture().join("app");
    let mut out = Vec::new();
    for rel in files_under(&from) {
        let now = f.base.join("app").join(real_name(&rel, &hash));
        let name = rel.file_name().unwrap().to_str().unwrap().to_owned();
        assert!(now.is_file(), "{} is gone", rel.display());
        let Some(was) = parsed(&from.join(&rel)) else {
            assert_eq!(
                std::fs::read(from.join(&rel)).unwrap(),
                std::fs::read(&now).unwrap(),
                "{name}"
            );
            continue;
        };
        let was = was
            .to_string()
            .replace("@BASE@", base)
            .replace("cfg/PTU.", &format!("cfg/{hash}."));
        lost(
            &serde_json::from_str(&was).unwrap(),
            &parsed(&now).unwrap(),
            &name,
            &mut out,
        );
    }
    out
}

/// The update from 1.13 with every setting used: nothing is lost, nothing new is on, and what
/// this version leaves still holds all 1.13 wrote, in the shapes it reads. (Paths inside the
/// profile are those of Linux; the formats are the same on Windows.)
#[cfg(not(windows))]
#[test]
fn a_1_13_profile_keeps_everything_and_nothing_new_is_on() {
    let f = updated_from_1_13();
    let mut said: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(update_fixture().join("as-1.13-reads-it.json"))
            .unwrap()
            .replace("@BASE@", f.base.to_str().unwrap()),
    )
    .unwrap();
    // Not the user's: when the log was last read, and the game's own text of an edited line,
    // which comes from the cache the fixture leaves out.
    said["characters"]
        .as_object_mut()
        .unwrap()
        .remove("last_scan");
    said["overrides"][0]
        .as_object_mut()
        .unwrap()
        .remove("original");
    let nothing_lost = |f: &Fake, when: &str| {
        let mut out = Vec::new();
        lost(&said, &what_the_user_has(f), "", &mut out);
        assert!(out.is_empty(), "{when}: {out:#?}");
    };

    // The first start: an update, not a new install, and the parts that were on are on.
    assert!(!f.backend.overview().unwrap().first_run);
    let shared: Arc<dyn Backend> = f.backend.clone();
    // As `crate::run` does, in its order.
    starorg_codex_app::contract::relay::RelayBackend::relay_host(&*f.backend).settle_update();
    f.backend.plugins_attach(Arc::downgrade(&shared));
    nothing_lost(&f, "first start");
    let list = f.backend.plugins_list().unwrap();
    let on: Vec<&str> = list
        .plugins
        .iter()
        .filter(|p| p.enabled)
        .map(|p| p.id.as_str())
        .collect();
    // Developer tools: the profile had Developer mode on, and that is its switch.
    assert_eq!(
        on,
        [
            "tools.starorg.telemetry",
            "tools.starorg.bridge",
            "tools.starorg.devtools"
        ]
    );
    assert!(!f.backend.mcp_status().unwrap().running);
    // Sharing never goes on by itself: the user is asked once.
    let relay =
        || starorg_core::config::relay_prefs(&starorg_core::config::Config::load(&f.dirs).unwrap());
    assert!(!relay().plugin && !relay().sharing());
    // A build without the relay leaves the switch alone (and cannot share); the sandboxed one
    // settles it too, for a way back to 2.2.
    let settles = cfg!(any(feature = "relay", feature = "relay-plugin"));
    assert_eq!(relay().was_on, settles, "asked once");
    // Meant to change: sharing goes off, the profile's number goes up (1.13 reads it without a
    // complaint: docs/release.md), and the copied log has another time than the one scanned.
    // The Game.log scan read the profile's logs with blueprint line parser 1: a newer parser
    // reads each log once more and only adds the lines parser 1 skipped (logscan.rs
    // `SCAN_PARSER`; the store is backed up first), so `scan.json` notes the new number. Every
    // other field of `scan.json` stays.
    let parser_moved = format!(
        "scan.json.parser: 1 -> {}",
        starorg_core::blueprints::logscan::SCAN_PARSER
    );
    let unexpected = |f: &Fake| -> Vec<String> {
        files_lost(f)
            .into_iter()
            .filter(|l| {
                l != "config.toml.relay.enabled: true -> gone"
                    && l != "profile.toml.schema: 3 -> 4"
                    && *l != parser_moved
                    && !l.starts_with("scan.json.files.Game.log.mtime_ns:")
            })
            .collect()
    };
    assert_eq!(
        unexpected(&f),
        Vec::<String>::new(),
        "a start loses nothing"
    );

    // Used for a while: each part is saved again as it is, and one thing changes.
    f.backend
        .save_settings(f.backend.get_settings().unwrap())
        .unwrap();
    let profile = f.backend.get_profile(f.live()).unwrap();
    f.backend
        .save_profile(SaveProfileRequest {
            target: f.live(),
            profile,
        })
        .unwrap();
    let alerts = f.backend.telemetry_alerts().unwrap().settings;
    f.backend.telemetry_alerts_configure(alerts).unwrap();
    let ships = f
        .backend
        .fleet_view(FleetViewRequest {
            target: f.live(),
            read_game_data: false,
        })
        .unwrap();
    f.backend
        .save_ship_names(SaveShipNamesRequest {
            target: f.live(),
            scope: ships.scope,
            settings: ships.settings,
        })
        .unwrap();
    f.backend
        .plugin_set_enabled(PluginSetRequest {
            id: "tools.starorg.bridge".into(),
            enabled: false,
            confirm: true,
        })
        .unwrap();
    f.backend
        .plugin_set_enabled(PluginSetRequest {
            id: "tools.starorg.bridge".into(),
            enabled: true,
            confirm: true,
        })
        .unwrap();
    nothing_lost(&f, "after saving each part");
    assert_eq!(unexpected(&f), Vec::<String>::new());

    if let Ok(out) = std::env::var("UPDATE_OUT") {
        let out = PathBuf::from(out);
        for (part, from) in [("app", f.base.join("app")), ("game", f.lib.clone())] {
            for rel in files_under(&from) {
                let dst = out.join(part).join(&rel);
                std::fs::create_dir_all(dst.parent().unwrap()).unwrap();
                std::fs::copy(from.join(&rel), dst).unwrap();
            }
        }
        std::fs::write(out.join("base.txt"), f.base.to_str().unwrap()).unwrap();
    }
}

/// "Let an assistant draft cockpit designs": saved in `config.toml`, off by default, and the
/// other settings keep it.
#[test]
fn an_assistants_design_drafts_are_a_saved_switch() {
    let f = Fake::new();
    let dirs = AppDirs::under(&f.base.join("app"));
    assert!(!f.backend.mcp_status().unwrap().design_drafts);
    let on = f
        .backend
        .set_mcp_design_drafts(McpToggle { enabled: true })
        .unwrap();
    assert!(on.design_drafts && !on.running, "no server is started");
    assert!(starorg_mcp::designs::allowed(&dirs));
    let toml = std::fs::read_to_string(dirs.config_toml()).unwrap();
    assert!(toml.contains("[mcp]\ndesign_drafts = true"), "{toml}");
    let off = f
        .backend
        .set_mcp_design_drafts(McpToggle { enabled: false })
        .unwrap();
    assert!(!off.design_drafts && !starorg_mcp::designs::allowed(&dirs));
}

/// Ctrl+K: typing never loads the game data, however often it asks; once it is read the build's
/// names are found, and game records only while the Developer tools are on.
#[test]
fn palette_search_reads_nothing_and_hides_records_without_developer_tools() {
    let sources = TestSources(0, Default::default(), None, true);
    let loads = sources.1.clone();
    let f = Fake::with("http://127.0.0.1:9", sources);
    let n = || loads.load(std::sync::atomic::Ordering::SeqCst);
    let ask = |channel: &str, query: &str| {
        f.backend
            .palette_search(PaletteSearchRequest {
                target: Some(ChannelRef {
                    channel: channel.into(),
                    ..f.live()
                }),
                query: query.into(),
                limit: 5,
            })
            .unwrap()
    };
    let kinds = |s: &PaletteSearch| s.groups.iter().map(|g| g.kind).collect::<Vec<_>>();
    assert_eq!(ask("LIVE", "kestrel").game_data, PaletteDataState::NotSetUp);
    f.setup_live();
    let before = n();
    for q in ["k", "ke", "kes", "kestrel"] {
        let r = ask("LIVE", q);
        assert_eq!(r.game_data, PaletteDataState::Missing, "{q}");
        assert!(r.groups.is_empty());
    }
    let item = || {
        f.backend
            .lab_item(LabItemRequest {
                target: f.live(),
                record: "syn_rifle_01".into(),
            })
            .unwrap()
    };
    assert_eq!(item(), None);
    assert_eq!(n(), before, "typing read the game data");

    f.backend
        .read_game_data(ReadGameDataRequest { target: f.live() })
        .unwrap();
    let read = n();
    let off = ask("LIVE", "kestrel");
    assert_eq!(off.game_data, PaletteDataState::Ready);
    assert_eq!(kinds(&off), [HitKind::Blueprint]);
    assert_eq!(kinds(&ask("LIVE", "synthetic alpha")), [HitKind::Ship]);
    // Another channel answers for itself, never with this one's names.
    let ptu = ask("PTU", "kestrel");
    assert_ne!(ptu.game_data, PaletteDataState::Ready);
    assert!(ptu.groups.is_empty());

    let developer = |on: bool| {
        let mut s = f.backend.get_settings().unwrap();
        s.advanced.developer_mode = on;
        f.backend.save_settings(s).unwrap();
    };
    developer(true);
    let on = ask("LIVE", "kestrel");
    assert_eq!(kinds(&on), [HitKind::Blueprint, HitKind::Record]);
    assert_eq!(
        on.groups[1].hits[0].target,
        HitTarget::Record {
            name: "EntityClassDefinition.syn_rifle_01".into()
        }
    );
    developer(false);
    assert_eq!(kinds(&ask("LIVE", "kestrel")), [HitKind::Blueprint]);
    assert_eq!(n(), read);
}

/// "What changed this patch": asking never reads the game data; reading it keeps a summary of
/// the build, and the first build read has nothing to compare with.
#[test]
fn patch_news_notes_each_build_read_and_reads_nothing_itself() {
    let sources = TestSources(0, Default::default(), None, true);
    let loads = sources.1.clone();
    let f = Fake::with("http://127.0.0.1:9", sources);
    let n = || loads.load(std::sync::atomic::Ordering::SeqCst);
    let ask = || f.backend.patch_news(f.live()).unwrap();
    let kept = AppDirs::under(&f.base.join("app")).data.join("patch-news");
    assert_eq!(ask().state, PatchNewsState::NotRead, "not set up");
    f.setup_live();
    let before = n();
    assert_eq!(ask().state, PatchNewsState::NotRead);
    assert_eq!(n(), before, "asking read the game data");
    assert!(!kept.exists());

    f.backend
        .read_game_data(ReadGameDataRequest { target: f.live() })
        .unwrap();
    let r = ask();
    assert_eq!(r.state, PatchNewsState::NoEarlier);
    assert!(r.build.is_some() && r.from.is_none() && r.rows.is_empty());
    let files: Vec<String> = std::fs::read_dir(&kept)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(files.len(), 1);
    assert!(files[0].ends_with("-LIVE.json.gz"), "{files:?}");
    assert_eq!(ask(), r, "asked again: the same answer");
}

/// After an app update (no summary kept) and a game update: the older build still in the game
/// data cache is the build before, and shop prices compare only when both builds have them.
#[test]
fn patch_news_takes_the_build_before_from_the_cache_and_prices_from_uex() {
    let f = Fake::with(
        "http://127.0.0.1:9",
        TestSources(0, Default::default(), None, true),
    );
    f.setup_live();
    let read = || {
        f.backend
            .read_game_data(ReadGameDataRequest { target: f.live() })
            .unwrap()
    };
    let ask = || f.backend.patch_news(f.live()).unwrap();
    let kept = f.dirs.data.join("patch-news");
    let uex = f.dirs.cache.join("mcp/uex");
    let update = |change: u64, version: &str| {
        let d = f.lib.join("LIVE");
        std::fs::write(
            d.join("build_manifest.id"),
            manifest("sc-alpha-4.10.0", change, version),
        )
        .unwrap();
        std::fs::write(d.join("Data.p4k"), format!("archive {change}")).unwrap();
        // The app sees the new build when it looks at the game folder again.
        f.backend.discover_installs(false).unwrap();
    };
    read();
    assert_eq!(ask().state, PatchNewsState::NoEarlier);
    // The app update: the summaries are gone, the cache entry of 4.10.200.58746 stays.
    std::fs::remove_dir_all(&kept).unwrap();
    update(13200000, "4.10.300.60000");
    assert_eq!(
        ask().state,
        PatchNewsState::NotRead,
        "the new build is not read"
    );
    // Prices are there for the new build only.
    std::fs::create_dir_all(&uex).unwrap();
    std::fs::write(
        uex.join("uex-item-prices.json"),
        r#"{"prices":[{"item_name":"Rifle","price_buy":100}]}"#,
    )
    .unwrap();
    read();
    let r = ask();
    assert_eq!(r.state, PatchNewsState::Ready);
    assert_eq!(r.build.as_deref(), Some("4.10.300.60000"));
    assert_eq!(r.from.as_deref(), Some("4.10.200.58746"));
    assert!(
        r.rows
            .iter()
            .all(|r| r.changes.iter().all(|c| c.part != PatchPart::Price))
    );
    // Prices are kept for the build read with the UEX file there, not for the cached one.
    let file = || {
        let id = f.install_id();
        starorg_core::patch_news::File::load(&starorg_core::patch_news::path(&f.dirs, &id, "LIVE"))
    };
    assert!(
        file()
            .get("4.10.200.58746")
            .unwrap()
            .prices_from()
            .is_none()
    );
    assert!(
        file()
            .get("4.10.300.60000")
            .unwrap()
            .prices_from()
            .is_some()
    );

    // Another game update with no older entry left (the read removed it), and none newer:
    // the build before stays the one the app read.
    update(13300000, "4.10.400.61000");
    read();
    let r = ask();
    assert_eq!(r.from.as_deref(), Some("4.10.300.60000"));
    assert!(
        file()
            .get("4.10.400.61000")
            .unwrap()
            .prices_from()
            .is_some()
    );
    assert!(
        file()
            .get("4.10.300.60000")
            .unwrap()
            .prices_from()
            .is_some()
    );
}

/// No older build in the cache (only the current entry, a newer one, or another channel's):
/// the first build stays the first.
#[test]
fn patch_news_takes_no_build_from_the_cache_that_is_not_older() {
    let f = Fake::with(
        "http://127.0.0.1:9",
        TestSources(0, Default::default(), None, true),
    );
    f.setup_live();
    let ask = || f.backend.patch_news(f.live()).unwrap();
    // PTU's build is older by its number than the LIVE build below, but it is PTU's.
    f.backend
        .read_game_data(ReadGameDataRequest {
            target: ChannelRef {
                install: f.install_id(),
                channel: "PTU".into(),
            },
        })
        .unwrap();
    let d = f.lib.join("LIVE");
    std::fs::write(
        d.join("build_manifest.id"),
        manifest("sc-alpha-4.10.0", 13300000, "4.10.400.61000"),
    )
    .unwrap();
    f.backend.discover_installs(false).unwrap();
    f.backend
        .read_game_data(ReadGameDataRequest { target: f.live() })
        .unwrap();
    assert_eq!(ask().state, PatchNewsState::NoEarlier);
    // Going back to an older build: the cached entry is newer, so not the build before.
    std::fs::remove_dir_all(f.dirs.data.join("patch-news")).unwrap();
    std::fs::write(
        d.join("build_manifest.id"),
        manifest("sc-alpha-4.10.0", 13165946, "4.10.200.58746"),
    )
    .unwrap();
    std::fs::write(d.join("Data.p4k"), b"older archive").unwrap();
    f.backend.discover_installs(false).unwrap();
    assert_eq!(ask().state, PatchNewsState::NotRead);
    f.backend
        .read_game_data(ReadGameDataRequest { target: f.live() })
        .unwrap();
    assert_eq!(ask().state, PatchNewsState::NoEarlier);
}

/// The app started again over the same folders: same settings and game, nothing in memory.
fn restarted(f: &Fake) -> RealBackend {
    let mut ctx = Ctx::new(f.dirs.clone(), "0.0.0-test", "test");
    ctx.min_stock_keys = 10;
    ctx.p4k_settle = std::time::Duration::from_millis(5);
    RealBackend::new(RealConfig {
        ctx,
        discovery: DiscoveryRequest {
            game_dir: Some(f.lib.clone()),
            prefix: None,
        },
        env: DiscoveryEnv::from_process(),
        source: Arc::new(TestSources(0, Default::default(), None, true)),
        dialogs: DialogSlot::default(),
    })
    .with_updater(Updater::with_fetch(
        f.dirs.data.join(UPDATE_JSON),
        Box::new(FakeGitHub::default()),
    ))
    .with_uex(UexDeps::with(Arc::new(FakeUex::default())))
}

/// Home at app start: a build whose summary is kept is answered from that file alone (the
/// cached game data is not read), and a summary that could not be kept is not tried again on
/// every refresh of the same run.
#[test]
fn patch_news_at_start_reads_only_its_file_and_a_failed_note_is_not_retried() {
    let f = Fake::with(
        "http://127.0.0.1:9",
        TestSources(0, Default::default(), None, true),
    );
    f.setup_live();
    f.backend
        .read_game_data(ReadGameDataRequest { target: f.live() })
        .unwrap();
    let first = f.backend.patch_news(f.live()).unwrap();
    assert_eq!(first.state, PatchNewsState::NoEarlier);
    let live = f.dirs.cache.join(f.install_id()).join("LIVE");
    let entry = std::fs::read_dir(&live)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let meta = entry.join("meta.json");
    let long_ago = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
    let set = |t| {
        std::fs::File::options()
            .write(true)
            .open(&meta)
            .unwrap()
            .set_modified(t)
            .unwrap()
    };
    let used = || std::fs::metadata(&meta).unwrap().modified().unwrap();
    set(long_ago);
    let b = restarted(&f);
    assert_eq!(b.patch_news(f.live()).unwrap(), first);
    assert_eq!(used(), long_ago, "the cached game data was read");

    // The summary cannot be written: said as that (reading again would not help), and not tried again this run.
    let kept = f.dirs.data.join("patch-news");
    std::fs::remove_dir_all(&kept).unwrap();
    std::fs::write(&kept, b"in the way").unwrap();
    let b = restarted(&f);
    let said = b.patch_news(f.live()).unwrap();
    assert_eq!(said.state, PatchNewsState::NotKept);
    assert_eq!(said.build, first.build);
    std::fs::remove_file(&kept).unwrap();
    assert_eq!(
        b.patch_news(f.live()).unwrap().state,
        PatchNewsState::NotKept
    );
    assert!(!kept.exists());
    // The next run tries again.
    assert_eq!(restarted(&f).patch_news(f.live()).unwrap(), first);
}
