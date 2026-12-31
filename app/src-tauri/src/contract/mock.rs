//! Mock backend: synthetic installs, channels, strings and characters held in memory.
//!
//! Used by the contract tests and, with the non-default feature `mock-backend`, by the Tauri
//! app for UI work without a game install. Nothing here touches the disk or the network. All names are synthetic
//! (`Pilot_A`, `Alt_B`; geids `1000000000001`...), and all text is invented: no CIG prose.

use super::mock_patch_repos::{self as repos, RepoMock};
use super::schema::preset_with_placement;
pub use super::schema::{preset_profile, profile_schema};
use super::types::*;
use super::{Backend, Progress};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::Duration;

/// Rows in the synthetic string table: about the size of LIVE 4.10 (spec 9.4).
pub const MOCK_STRING_COUNT: usize = 91_000;

const INSTALL_ID: &str = "inst-7f3a";
const ALT_INSTALL_ID: &str = "inst-c21e";
const ROOT: &str =
    "/home/pilot/Games/star-citizen/drive_c/Program Files/Roberts Space Industries/StarCitizen";
const ALT_ROOT: &str =
    "/mnt/library/sc-test/drive_c/Program Files/Roberts Space Industries/StarCitizen";
const NOW: &str = "2026-11-14T21:30:05Z";

fn live_build() -> Build {
    Build {
        branch: Some("sc-alpha-4.10.0".into()),
        game_version: Some("4.10.0".into()),
        change: Some(13_165_946),
        version: Some("4.10.200.58746".into()),
    }
}

fn hotfix_build() -> Build {
    Build {
        branch: Some("sc-alpha-4.10.0-hotfix".into()),
        game_version: Some("4.10.0".into()),
        change: Some(13_172_004),
        version: Some("1.0.191.55227".into()),
    }
}

/// PTU runs 5.0, the first build with the game's telemetry service (live telemetry is offered
/// there only).
fn ptu_build() -> Build {
    Build {
        branch: Some("sc-alpha-5.0.0-ptu".into()),
        game_version: Some("5.0.0".into()),
        change: Some(13_190_517),
        version: Some("5.0.0.60112".into()),
    }
}

fn old_live_build() -> Build {
    Build {
        branch: Some("sc-alpha-4.9.1".into()),
        game_version: Some("4.9.1".into()),
        change: Some(13_002_118),
        version: Some("4.9.141.51240".into()),
    }
}

#[derive(Debug, Clone)]
struct MockChannel {
    summary: ChannelSummary,
    backups: Vec<BackupView>,
    profile: Profile,
    overrides: BTreeMap<String, String>,
    patches: Vec<PatchView>,
    active: ActiveCharacter,
    owned: HashMap<String, Vec<OwnedBlueprint>>,
    /// Marked by hand: character -> blueprint id -> name.
    marked: HashMap<String, BTreeMap<String, String>>,
    /// Characters whose entries were deleted (`forget_character`).
    forgotten: BTreeSet<String>,
    /// File name of the last Smart Citizen import.
    last_import: Option<String>,
    /// Groups from the loc-reference pass (LIVE); other channels start approximate, as after
    /// a launch hook, until `read_string_groups`.
    exact_groups: bool,
    /// The `[ship_names]` part of the channel's profile (scope, own list).
    names_profile: starorg_core::state::Profile,
}

#[derive(Debug, Clone)]
struct MockState {
    installs: Vec<(InstallSummary, Vec<String>)>,
    channels: BTreeMap<(String, String), MockChannel>,
    settings: Settings,
    log: Vec<LogEntry>,
    starorg: StarOrgStatus,
    hooks: HooksStatus,
    next_log: u64,
    next_job: u64,
    picked: bool,
    /// Jobs asked to stop (`cancel_job`).
    cancel: BTreeSet<String>,
    /// User patch files exported or deleted, so "import" can bring one back.
    patch_files: Vec<(PatchView, String)>,
    /// `fleet.json` and the shared `ship-names.toml`, in memory.
    fleet: starorg_core::fleet::store::FleetFile,
    ship_names: starorg_core::fleet::store::ShipNames,
    /// Where the UEX token was saved (the mock keeps no value).
    uex_token: Option<TokenStoreKind>,
    /// Dumper's Repo: where the key is, and the last run.
    dumpers: (Option<TokenStoreKind>, Option<String>),
    /// When "Fetch now" last wrote the UEX files.
    uex_fetched: Option<String>,
    /// Channels (`install/channel`) whose game data `read_game_data` read: their ship items
    /// link on the Shops screen.
    shop_read: BTreeSet<String>,
    /// Patch repos (mock_patch_repos.rs).
    repos: RepoMock,
    /// "Clean up old game data caches" ran: nothing old is left.
    old_caches_cleaned: bool,
}

/// The mock's old dataset cache folders (synthetic names and sizes).
fn mock_old_caches() -> Vec<OldCacheRow> {
    let row = |channel: &str, folder: &str, why: &str, bytes: u64| OldCacheRow {
        channel: channel.into(),
        folder: folder.into(),
        why: why.into(),
        bytes,
    };
    vec![
        row(
            "LIVE",
            "4.9.0.100-0a1b2c3d",
            "older than the previous build",
            25_000_000,
        ),
        row(
            "LIVE",
            "4.10.200.58746-0badc0de",
            "another copy of this build, unused",
            44_000_000,
        ),
        row(
            "HOTFIX",
            "1.0.191.1-deadbeef",
            "channel no longer installed",
            12_000_000,
        ),
    ]
}

/// Synthetic, stateful backend. `delay` slows long jobs so progress can be seen in the UI;
/// tests use zero.
pub struct MockBackend {
    state: Mutex<MockState>,
    strings: OnceLock<Vec<StringRow>>,
    delay: Duration,
    update: crate::update::Updater,
    /// Developer mode state (mock_dev.rs).
    dev: Mutex<super::mock_dev::DevMock>,
    /// Developer mode assets (mock_assets.rs).
    assets: Mutex<super::mock_assets::AssetMock>,
    mcp: crate::mcp::McpHost,
    mcp_design_drafts: std::sync::atomic::AtomicBool,
    /// Tests: an assistant's drafts folder in these app folders, while the switch is on.
    drafts_in: Option<starorg_core::appdirs::AppDirs>,
    /// The saved memory limit, GB (`None` = the default).
    memory_gb: Mutex<Option<f64>>,
    /// Settings -> Look and window, in memory.
    window: Mutex<starorg_core::config::WindowPrefs>,
    /// The tray icon when the mock runs the window (feature `mock-backend`).
    tray: crate::tray::TraySlot,
    /// "Start with the PC", in memory only.
    autostart: std::sync::atomic::AtomicBool,
    /// Live telemetry: the synthetic stream (mock_telemetry.rs).
    pub(crate) telemetry: crate::telemetry::TelemetryHost,
    pub(crate) telemetry_cfg: Mutex<super::mock_telemetry::TelemetryMock>,
    /// The global keys' settings (mock_hotkeys.rs).
    pub(crate) hotkeys: super::mock_hotkeys::HotkeyMock,
    /// The telemetry relay over stand-ins: no network, no keyring (mock_relay.rs).
    pub(crate) relay: crate::relay::RelayHost,
    /// The Plugins list: the real host over scripted plugins (mock_plugins.rs).
    pub(crate) plugins: crate::plugins::PluginRuntime,
    /// Device lights over the mock device (mock_devices.rs), made on first use.
    pub(crate) devices: super::mock_devices::MockDevices,
    /// Joystick slots over made-up files (mock_joysticks.rs).
    pub(crate) joysticks: super::mock_joysticks::MockJoysticks,
    /// Settings backup's made-up copies (mock_settings_backup.rs).
    pub(crate) settings_backup: super::mock_settings_backup::MockSettingsBackup,
    /// The Trade log's made-up trades (mock_trade_log.rs).
    pub(crate) trade_log: super::mock_trade_log::MockTradeLog,
    /// Navigation's switch (contract/nav.rs).
    pub(crate) nav_on: std::sync::atomic::AtomicBool,
    pub(crate) nav: std::sync::Arc<crate::navlive::NavHost>,
    /// Content packs: the real store in a temporary folder of its own (mock_packs.rs).
    pub(crate) packs: super::mock_packs::PacksMock,
    /// The cockpit layouts document, in memory (contract/cockpit.rs).
    cockpit: Mutex<Option<Vec<u8>>>,
    /// The refinery orders, in memory (contract/refinery.rs).
    refinery: Mutex<Option<Vec<u8>>>,
    /// The timers, in memory (contract/timers.rs).
    timers: Mutex<Option<Vec<u8>>>,
    /// The live values of sandboxed plugins; the mock has none until a test sets some.
    pub(crate) plugin_values: Mutex<(u64, std::collections::BTreeMap<String, serde_json::Value>)>,
    /// How often the stream overlay's panel sources read that document (a test counts it).
    pub(crate) cockpit_doc_reads: std::sync::atomic::AtomicUsize,
}

/// Export or delete of a repo patch (as the real backend says it).
pub const REPO_PATCH_REFUSED: &str =
    "Patches from a repository are switched off or copied, not deleted.";

/// `preview_patch_repo` while "Download text fixes from patch repositories" is off.
pub const PATCH_REPOS_OFF: &str = "Turn on \"Download text fixes from patch repositories\" under Settings > Online and privacy first.";

/// A channel's Patches list: its built-in and own patches (the official copy of
/// [`repos::REPLACED`] in its built-in's row while the official repo is on), then the pinned
/// patches of every repo that is on.
fn channel_patches(c: &MockChannel, r: &RepoMock) -> Vec<PatchView> {
    let replaces = r.replaces();
    let mut out: Vec<PatchView> = c
        .patches
        .iter()
        .cloned()
        .map(|mut p| {
            if replaces && p.id == repos::REPLACED && p.origin == PatchOrigin::BuiltIn {
                p.origin = PatchOrigin::Repo;
                p.repo = Some(starorg_core::source::patch_repo::OFFICIAL_KEY.into());
                p.replaces_builtin = true;
            }
            p
        })
        .collect();
    out.extend(r.patches(&c.profile));
    out
}

/// When the mock's "Fetch now" wrote the UEX files (fixed, for the samples).
pub const MOCK_UEX_FETCHED: &str = "2026-11-21T09:00:00Z";

/// `fetch_uex` while "Download UEX market prices" is off.
pub const UEX_OFF: &str =
    "Turn on \"Download UEX market prices\" under Settings > Online and privacy first.";

fn mock_uex_fetched(t: &str) -> ObtainStatus {
    ObtainStatus {
        uex_folder: "/home/pilot/.cache/starorg-codex/mcp/uex".into(),
        files: starorg_net::uex::FILES
            .iter()
            .map(|n| UexFile {
                name: (*n).into(),
                present: true,
                modified: Some(t.into()),
            })
            .collect(),
        shops_ready: true,
        prices_ready: true,
    }
}

/// The mock's machine: 32 GB of RAM, 18.4 GB free (fixed, for the samples).
pub const MOCK_RAM: starorg_core::memlimit::MemInfo = starorg_core::memlimit::MemInfo {
    total: Some(32 * starorg_core::memlimit::GIB),
    available: Some(18 * starorg_core::memlimit::GIB + 400 * 1024 * 1024),
};

impl Default for MockBackend {
    fn default() -> Self {
        Self::new(Duration::ZERO)
    }
}

fn channel(name: &str, build: Build, status: ApplyState) -> ChannelSummary {
    ChannelSummary {
        channel: name.into(),
        build,
        build_error: None,
        set_up: false,
        status,
        language: Language::English,
        language_value: Some("english".into()),
        foreign_tool: None,
        foreign_file: false,
        game_running: false,
        interrupted_apply: false,
        p4k_time: Some("2026-11-12T18:04:31Z".into()),
        cache: CacheState::Missing,
        applied_build: None,
        last_apply: None,
        change_key: None,
        stale_detail: None,
    }
}

/// Mark a mock channel stale for `reason` (a settings or edit change: same build, same text
/// version), with the detail the real status carries.
fn mark_stale(s: &mut ChannelSummary, reason: &str) {
    s.status = ApplyState::Stale {
        reasons: vec![reason.into()],
    };
    let v = starorg_core::OUTPUT_VERSION;
    s.stale_detail = Some(StaleDetail {
        build_was: s.applied_build.as_ref().and_then(|b| b.change),
        build_now: s.build.change,
        game_was: s
            .applied_build
            .as_ref()
            .and_then(|b| b.game_version.clone()),
        game_now: s.build.game_version.clone(),
        output_version_was: v,
        output_version_now: v,
        patches: Some(PatchChanges::default()),
        owned_was: Some(0),
        ..Default::default()
    });
}

/// The profile setup writes: the preset with the chosen component tag placement, and every
/// built-in patch listed in `patches_disabled` when "Fix known text bugs" is off.
fn setup_profile(req: &SetupRequest) -> Profile {
    let mut p = preset_with_placement(req.preset, req.component_tag_placement);
    if !req.fix_known_bugs {
        p.patches_disabled = builtin_patches().into_iter().map(|x| x.id).collect();
    }
    p
}

/// Synthetic per-category counts for a profile (plan_setup, apply).
fn counts_for(p: &Profile, overrides: u32) -> ApplyCounts {
    let n = |on: bool, v: u32| if on { v } else { 0 };
    let mut c = ApplyCounts {
        ships: n(p.ships, 231),
        components: n(p.components, 1840),
        ship_weapons: n(p.ship_weapons, 402),
        fps_weapons: n(p.fps_weapons, 318),
        missiles: n(p.missiles, 96),
        missions: n(p.missions, 2140),
        obtain_hints: n(p.obtain, 3480),
        item_facts: n(p.paint_ships, 1040)
            + n(p.law, 18)
            + n(p.consumables, 160)
            + n(p.containers, 210),
        missing_names: n(p.missing_names, 421),
        overrides,
        dropped: 0,
        changed: 0,
    };
    c.changed = (c.ships + c.components + c.ship_weapons + c.fps_weapons + c.missiles + c.missions)
        * 2
        + c.obtain_hints
        + c.item_facts
        + c.missing_names
        + overrides
        + 1200;
    c
}

fn builtin_patches() -> Vec<PatchView> {
    let p = |id: &str, title: &str, d: &str, keys: u32, state: PatchState| PatchView {
        id: id.into(),
        title: title.into(),
        description: d.into(),
        keys,
        origin: PatchOrigin::BuiltIn,
        state,
        enabled: true,
        repo: None,
        replaces_builtin: false,
        default_on: true,
        overridden_by: Vec::new(),
        options: Vec::new(),
    };
    vec![
        p(
            "syn-typo-cargo",
            "Cargo grid typo",
            "Fixes a misspelt unit in synthetic cargo descriptions.",
            3,
            PatchState::Applies,
        ),
        p(
            "syn-missing-rep",
            "Missing reputation line",
            "Adds the reputation reward a synthetic contract leaves out.",
            12,
            PatchState::Applies,
        ),
        p(
            "syn-old-name",
            "Renamed component",
            "The game text was fixed upstream.",
            1,
            PatchState::Retired,
        ),
        p(
            "syn-moved-key",
            "Moved description key",
            "The target text changed in this build; the patch no longer matches.",
            2,
            PatchState::TargetChanged,
        ),
    ]
}

/// Synthetic characters: geid, display name, last seen.
const CHARACTERS: &[(&str, &str, &str)] = &[
    ("1000000000001", "Pilot_A", "2026-11-14T19:02:00Z"),
    ("1000000000002", "Alt_B", "2026-11-11T22:40:00Z"),
    ("1000000000003", "Alt_C", "2026-10-30T17:15:00Z"),
];

fn mock_channel(summary: ChannelSummary) -> MockChannel {
    let owned_sets = super::mock_finder::seed(
        &summary.channel,
        &[CHARACTERS[0].0, CHARACTERS[1].0, CHARACTERS[2].0],
    );
    let exact_groups = summary.channel == "LIVE";
    MockChannel {
        summary,
        backups: Vec::new(),
        profile: preset_profile(Preset::Recommended),
        overrides: BTreeMap::new(),
        patches: builtin_patches(),
        active: ActiveCharacter {
            mode: CharacterMode::Auto,
            character: None,
            resolved: Some(CHARACTERS[0].0.into()),
            fallback_from: None,
            larger: None,
        },
        exact_groups,
        owned: owned_sets,
        marked: HashMap::new(),
        forgotten: BTreeSet::new(),
        last_import: None,
        names_profile: Default::default(),
    }
}

impl MockBackend {
    pub fn new(delay: Duration) -> Self {
        let mut live = channel(
            "LIVE",
            live_build(),
            ApplyState::ChangedByAnotherTool {
                tool: Some("Smart Citizen".into()),
            },
        );
        live.foreign_tool = Some("Smart Citizen".into());
        live.foreign_file = true;
        let hotfix = channel("HOTFIX", hotfix_build(), ApplyState::NotApplied);
        let mut ptu = channel("PTU", ptu_build(), ApplyState::NotApplied);
        ptu.language = Language::Other;
        ptu.language_value = Some("german_(germany)".into());
        let names = vec!["LIVE".to_string(), "HOTFIX".into(), "PTU".into()];
        let install = InstallSummary {
            id: INSTALL_ID.into(),
            root: ROOT.into(),
            prefix: Some("/home/pilot/Games/star-citizen".into()),
            found_by: FoundBy::LugConfig,
            found_by_label: "LUG Helper config".into(),
            saved: false,
            channels: vec![live.clone(), hotfix.clone(), ptu.clone()],
        };
        let alt_live = channel("LIVE", old_live_build(), ApplyState::NotApplied);
        let alt = InstallSummary {
            id: ALT_INSTALL_ID.into(),
            root: ALT_ROOT.into(),
            prefix: Some("/mnt/library/sc-test".into()),
            found_by: FoundBy::Lutris,
            found_by_label: "Lutris game entry".into(),
            saved: false,
            channels: vec![alt_live.clone()],
        };
        let mut channels = BTreeMap::new();
        for c in [live, hotfix, ptu] {
            channels.insert((INSTALL_ID.to_string(), c.channel.clone()), mock_channel(c));
        }
        channels.insert(
            (ALT_INSTALL_ID.to_string(), "LIVE".to_string()),
            mock_channel(alt_live),
        );
        let state = MockState {
            old_caches_cleaned: false,
            installs: vec![(install, names), (alt, vec!["LIVE".into()])],
            channels,
            settings: Settings {
                appearance: Appearance {
                    theme: Theme::Dark,
                    accent: Accent::Cyan,
                    palette: Palette::Void,
                    // Fixed, not per OS: the mock feeds samples.gen.json, which must match on every runner.
                    reduce_effects: true,
                    ui_scale: DEFAULT_UI_SCALE,
                    maker_accent: MakerAccent::Default,
                    show_internal_names: false,
                },
                network: NetworkSettings {
                    check_updates: false,
                    published_dumps: false,
                    starorg: false,
                    uex: false,
                    dumpers: false,
                    dumpers_auto: false,
                },
                data: DataSettings::default(),
                default_channel: None,
                safe_gpu: false,
                advanced: AdvancedSettings::default(),
                starorg: StarOrgSettings::default(),
                patch_repos: PatchRepoSettings::default(),
                show_older_channels: false,
                auto_apply: false,
            },
            log: Vec::new(),
            starorg: StarOrgStatus {
                enabled: false,
                connected: false,
                environment: StarOrgEnv::Production,
                host: "starorg.tools".into(),
                user: None,
                guild: None,
                guild_id: None,
                guilds: Vec::new(),
                expires: None,
                expired: false,
                token_store: None,
                last_sync: None,
                sync_characters: Vec::new(),
                push_count: 0,
                unavailable: None,
            },
            hooks: HooksStatus {
                supported: true,
                cli_on_path: true,
                scripts: vec![
                    HookScript {
                        kind: HookKind::Prelaunch,
                        path: Some("/home/pilot/Games/star-citizen/sc-prelaunch.sh".into()),
                        is_link: false,
                        status: HookState::Absent,
                    },
                    HookScript {
                        kind: HookKind::Postexit,
                        path: None,
                        is_link: false,
                        status: HookState::Missing,
                    },
                ],
            },
            next_log: 1,
            next_job: 1,
            picked: false,
            cancel: BTreeSet::new(),
            patch_files: Vec::new(),
            fleet: Default::default(),
            ship_names: Default::default(),
            uex_token: None,
            dumpers: (None, None),
            uex_fetched: None,
            shop_read: BTreeSet::new(),
            repos: RepoMock::default(),
        };
        let relay = crate::relay::RelayHost::new(crate::relay::fake::deps(
            &crate::relay::fake::FakeRelay::default(),
            std::sync::Arc::new(crate::relay::fake::FakeAuth::default()),
        ));
        let telemetry = super::mock_telemetry::mock_host();
        telemetry.set_relay_tap(relay.tap());
        let me = Self {
            state: Mutex::new(state),
            strings: OnceLock::new(),
            delay,
            update: crate::update::mock::updater(),
            dev: Mutex::new(Default::default()),
            assets: Mutex::new(Default::default()),
            mcp: crate::mcp::McpHost::default(),
            mcp_design_drafts: Default::default(),
            drafts_in: None,
            memory_gb: Mutex::new(None),
            window: Mutex::new(Default::default()),
            tray: crate::tray::TraySlot::default(),
            autostart: Default::default(),
            telemetry,
            telemetry_cfg: Mutex::new(Default::default()),
            hotkeys: Default::default(),
            relay,
            plugins: super::mock_plugins::scripted_runtime(),
            devices: Default::default(),
            joysticks: Default::default(),
            settings_backup: Default::default(),
            trade_log: Default::default(),
            nav_on: Default::default(),
            nav: Default::default(),
            packs: super::mock_packs::PacksMock::new(),
            cockpit: Mutex::new(None),
            refinery: Mutex::new(None),
            timers: Mutex::new(None),
            plugin_values: Default::default(),
            cockpit_doc_reads: Default::default(),
        };
        me.log(
            LogLevel::Info,
            None,
            None,
            "Found 2 installs: LUG Helper config, Lutris game entry",
        );
        me
    }

    /// An assistant's drafts folder in `dirs`, with the player's switch on.
    #[cfg(test)]
    pub fn with_drafts_in(mut self, dirs: starorg_core::appdirs::AppDirs) -> Self {
        self.drafts_in = Some(dirs);
        self.mcp_design_drafts = true.into();
        self
    }

    /// A new relay host (stand-ins) with sharing available or not, whatever the build
    /// (`crate::relay::RELAY_AVAILABLE` is the default). Tests: both kinds in any build.
    pub fn with_relay_available(mut self, available: bool) -> Self {
        self.relay = crate::relay::RelayHost::with_availability(
            crate::relay::fake::deps(
                &crate::relay::fake::FakeRelay::default(),
                std::sync::Arc::new(crate::relay::fake::FakeAuth::default()),
            ),
            available,
        );
        self.telemetry.set_relay_tap(self.relay.tap());
        self
    }

    /// This relay host in place of the mock's (tests: their own stand-ins).
    #[cfg(test)]
    pub(crate) fn with_relay_host(mut self, host: crate::relay::RelayHost) -> Self {
        self.relay = host;
        self
    }

    /// A new LAN view host (memory store, never listening until synced) with LAN view
    /// available or not, whatever the build (`crate::lan::LAN_AVAILABLE` is the default).
    /// Tests: both kinds in any build.
    pub fn with_lan_available(mut self, available: bool) -> Self {
        self.telemetry
            .set_lan(crate::lan::LanHost::with_availability(available));
        self
    }

    /// A new stream overlay host (never listening until synced) available or not, whatever
    /// the build (`crate::overlay::OVERLAY_AVAILABLE` is the default). Tests: both kinds.
    pub fn with_overlay_available(mut self, available: bool) -> Self {
        let hub = self.telemetry.hub();
        self.telemetry
            .set_overlay(crate::overlay::OverlayHost::with_availability(
                hub, available,
            ));
        self
    }

    /// Test and demo switch: the game is running on a channel (M1's running guard).
    pub fn set_game_running(&self, r: &ChannelRef, running: bool) {
        let _ = self.with_channel(r, |c, _| {
            c.summary.game_running = running;
            Ok(())
        });
    }

    /// Tests: the build of a channel is this game version.
    #[cfg(test)]
    pub(crate) fn set_game_version(&self, r: &ChannelRef, version: &str) {
        let _ = self.with_channel(r, |c, _| {
            c.summary.build.game_version = Some(version.into());
            Ok(())
        });
    }

    // Accessors for mock_dev.rs (Developer mode).
    pub(crate) fn dev_mode_on(&self) -> bool {
        self.lock().settings.advanced.developer_mode
    }

    pub(crate) fn dumps_on(&self) -> bool {
        self.lock().settings.network.published_dumps
    }

    pub(crate) fn dev_state(&self) -> MutexGuard<'_, super::mock_dev::DevMock> {
        self.dev.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn asset_state(&self) -> MutexGuard<'_, super::mock_assets::AssetMock> {
        self.assets.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub(crate) fn job_delay(&self) -> Duration {
        self.delay
    }

    pub(crate) fn next_job_id(&self) -> String {
        let mut s = self.lock();
        s.next_job += 1;
        format!("job-{}", s.next_job)
    }

    pub(crate) fn has_channel(&self, r: &ChannelRef) -> bool {
        self.lock()
            .channels
            .contains_key(&(r.install.clone(), r.channel.clone()))
    }

    /// Stock text of a synthetic key (case-insensitive), for loc lookups.
    pub(crate) fn stock_text(&self, key: &str) -> Option<String> {
        self.strings()
            .iter()
            .find(|x| x.key.eq_ignore_ascii_case(key))
            .map(|x| x.original.clone())
    }

    /// The mock's channel names of an install, in order.
    pub(crate) fn channel_names(&self, install: &str) -> Vec<String> {
        self.lock()
            .installs
            .iter()
            .find(|i| i.0.id == install)
            .map(|i| i.1.clone())
            .unwrap_or_default()
    }

    fn lock(&self) -> MutexGuard<'_, MockState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The Shops screen's state: the item prices and terminals there, and the target's game data read (ship
    /// items link).
    fn shop_state(&self, target: Option<&ChannelRef>) -> (bool, bool) {
        let s = self.lock();
        let ship = target.is_some_and(|t| {
            s.shop_read
                .contains(&format!("{}/{}", t.install, t.channel))
        });
        (s.uex_fetched.is_some(), ship)
    }

    pub(crate) fn log(
        &self,
        level: LogLevel,
        job: Option<JobKind>,
        channel: Option<&str>,
        msg: &str,
    ) {
        let mut s = self.lock();
        let id = s.next_log;
        s.next_log += 1;
        s.log.push(LogEntry {
            id,
            time: NOW.into(),
            level,
            job,
            channel: channel.map(str::to_string),
            message: msg.into(),
        });
    }

    fn with_channel<T>(
        &self,
        r: &ChannelRef,
        f: impl FnOnce(&mut MockChannel, &mut MockState) -> CmdResult<T>,
    ) -> CmdResult<T> {
        let mut s = self.lock();
        let key = (r.install.clone(), r.channel.clone());
        let mut ch = s.channels.remove(&key).ok_or_else(|| {
            AppError::new(
                ErrorCode::NotFound,
                format!("No channel {} in install {}", r.channel, r.install),
            )
        })?;
        let out = f(&mut ch, &mut s);
        s.channels.insert(key, ch);
        sync_installs(&mut s);
        out
    }

    fn strings(&self) -> &[StringRow] {
        self.strings.get_or_init(synthetic_strings)
    }

    fn row_with_override(&self, r: &ChannelRef, key: &str) -> CmdResult<StringDetail> {
        let row = self
            .strings()
            .iter()
            .find(|x| x.key.eq_ignore_ascii_case(key))
            .cloned()
            .ok_or_else(|| AppError::new(ErrorCode::NotFound, format!("No key {key} in stock")))?;
        let ov = self.with_channel(r, |c, _| Ok(c.overrides.get(&row.key).cloned()))?;
        Ok(detail(row, ov))
    }
}

/// Keep `installs[].channels` in step with the per-channel state.
fn sync_installs(s: &mut MockState) {
    let chans = s.channels.clone();
    for (inst, names) in &mut s.installs {
        inst.channels = names
            .iter()
            .filter_map(|n| chans.get(&(inst.id.clone(), n.clone())))
            .map(|c| c.summary.clone())
            .collect();
    }
}

const CATEGORIES: &[&str] = &[
    "ships",
    "components",
    "ship-weapons",
    "missiles",
    "fps-weapons",
    "missions",
    "items",
    "ui",
];

/// Deterministic synthetic table. Every 9th row is enhanced, every 97th patched.
pub(super) fn synthetic_strings() -> Vec<StringRow> {
    (0..MOCK_STRING_COUNT)
        .map(|i| {
            let cat = CATEGORIES[i % CATEGORIES.len()];
            let (key, original) = match cat {
                "ships" => (
                    format!("vehicle_DescSYN_Ship_{i:05}"),
                    format!("Synthetic hull {i}. A test ship description.\\nSecond line."),
                ),
                "components" => (
                    format!("item_NameSYN_Cooler_S{}_{i:05}", i % 4 + 1),
                    format!("Sample Cooler {i}"),
                ),
                "ship-weapons" => (
                    format!("item_NameSYN_Laser_S{}_{i:05}", i % 6 + 1),
                    format!("Test Repeater {i}"),
                ),
                "missiles" => (
                    format!("item_NameSYN_Missile_S{}_{i:05}", i % 3 + 1),
                    format!("Sample Missile {i}"),
                ),
                "fps-weapons" => (
                    format!("item_DescSYN_Rifle_{i:05}"),
                    format!("A synthetic rifle, number {i}."),
                ),
                "missions" => (
                    format!("mission_TitleSYN_Contract_{i:05}"),
                    format!("Synthetic Contract {i}"),
                ),
                "items" => (
                    format!("item_NameSYN_Item_{i:05}"),
                    format!("Sample item {i}"),
                ),
                _ => (format!("ui_SYN_Label_{i:05}"), format!("Label {i}")),
            };
            let (result, source) = if i % 97 == 0 {
                (format!("{original} (fixed)"), StringSource::Patched)
            } else if i % 9 == 0 {
                let r = match cat {
                    "ships" => format!(
                        "{original}\\n\\n--- STATS ---\\nRole: Test Fighter  |  Crew: 1\\nSCM: 226 m/s  |  Max: 1,193 m/s"
                    ),
                    "missions" => format!("{original} <EM4>[BP]</EM4> <EM4>[150 Rep]</EM4>"),
                    "components" | "ship-weapons" | "missiles" => {
                        format!("[S{}-A] {original}", i % 4 + 1)
                    }
                    _ => format!("{original}\\n\\n--- STATS ---\\nDamage: 12.5  |  RPM: 600"),
                };
                (r, StringSource::Enhanced)
            } else {
                (original.clone(), StringSource::Unmodified)
            };
            let (group, manufacturer, size) = mock_group(cat, i);
            let list = mock_owners(cat, i, &original, group, manufacturer);
            let owner = list.first().cloned().map(Box::new);
            let owners = list.len() as u32;
            let other_owners = (list.len() > 1).then(|| {
                list[1..]
                    .iter()
                    .map(|o| o.name.to_lowercase())
                    .collect::<Vec<_>>()
                    .join("\n")
                    .into()
            });
            StringRow {
                key,
                original,
                result,
                source,
                category: cat.into(),
                group: group.into(),
                group_label: group_label(group).into(),
                manufacturer: manufacturer.map(str::to_string),
                size,
                owner,
                owners,
                other_owners,
            }
        })
        .collect()
}

/// The owners of synthetic row `i` (primary first; empty for `ui` rows, which fall back to
/// the readable key). Every 5th ship weapon is shared with a turret copy. The TS mock
/// (`mockOwners` in `mock.ts`) uses the same rules.
pub fn mock_owners(
    cat: &str,
    i: usize,
    original: &str,
    group: &str,
    manufacturer: Option<&str>,
) -> Vec<KeyOwner> {
    let detail = manufacturer.and_then(|m| {
        MOCK_MANUFACTURERS
            .iter()
            .find(|(c, _)| *c == m)
            .map(|(_, l)| l.to_string())
    });
    let own = |name: String, field: OwnerField, kind: OwnerKind| KeyOwner {
        name,
        field: Some(field),
        kind,
        detail: detail.clone(),
    };
    match cat {
        "ships" => vec![own(
            format!("Sample Hull {i}"),
            OwnerField::Description,
            if group == "ships/ground" {
                OwnerKind::GroundVehicle
            } else {
                OwnerKind::Ship
            },
        )],
        "components" => vec![own(original.into(), OwnerField::Name, OwnerKind::Component)],
        "ship-weapons" => {
            let mut v = vec![own(
                original.into(),
                OwnerField::Name,
                OwnerKind::ShipWeapon,
            )];
            if i.is_multiple_of(5) {
                v.push(own(
                    format!("{original} Turret"),
                    OwnerField::Name,
                    OwnerKind::Component,
                ));
            }
            v
        }
        "missiles" => vec![own(original.into(), OwnerField::Name, OwnerKind::Missile)],
        "fps-weapons" => vec![own(
            format!("Sample Rifle {i}"),
            OwnerField::Description,
            OwnerKind::FpsWeapon,
        )],
        "missions" => vec![KeyOwner {
            detail: None,
            ..own(original.into(), OwnerField::Title, OwnerKind::Mission)
        }],
        "items" => vec![KeyOwner {
            detail: None,
            ..own(original.into(), OwnerField::Name, OwnerKind::Named)
        }],
        _ => Vec::new(),
    }
}

/// Synthetic manufacturers (codes and names made up for the mock).
pub const MOCK_MANUFACTURERS: &[(&str, &str)] = &[
    ("SYNA", "Alpha Synthetics"),
    ("SYNB", "Beta Works"),
    ("SYNC", "Gamma Test Yards"),
    ("SYND", "Delta Sample Co"),
];

fn group_label(id: &str) -> &'static str {
    starorg_core::groups::rules::HIERARCHY
        .iter()
        .find(|g| g.id == id)
        .map(|g| g.label)
        .unwrap_or("Other")
}

/// The group, manufacturer and size of synthetic row `i` of category `cat`. The TS mock
/// (`mockGroup` in `mock.ts`) uses the same table; a test pins a few rows of it.
pub fn mock_group(cat: &str, i: usize) -> (&'static str, Option<&'static str>, Option<u32>) {
    let k = i / 8;
    let mfr = Some(MOCK_MANUFACTURERS[k % MOCK_MANUFACTURERS.len()].0);
    let pick = |v: &[&'static str]| v[k % v.len()];
    match cat {
        "ships" => (
            pick(&["ships/ships", "ships/ships", "ships/ground", "ships/paints"]),
            mfr,
            None,
        ),
        "components" => (
            pick(&[
                "components/coolers",
                "components/power-plants",
                "components/shields",
                "components/quantum-drives",
                "components/radars",
                "components/thrusters",
            ]),
            mfr,
            Some((i % 4 + 1) as u32),
        ),
        "ship-weapons" => (
            if k.is_multiple_of(5) {
                "ship-weapons/countermeasures"
            } else {
                "ship-weapons/guns"
            },
            mfr,
            Some((i % 6 + 1) as u32),
        ),
        "missiles" => ("missiles", mfr, Some((i % 3 + 1) as u32)),
        "fps-weapons" => (
            pick(&[
                "fps-weapons/weapons",
                "fps-weapons/weapons",
                "fps-weapons/attachments",
                "fps-weapons/gadgets",
            ]),
            mfr,
            None,
        ),
        "missions" => (
            pick(&["missions/contracts", "missions/text", "missions/givers"]),
            None,
            None,
        ),
        "items" => {
            let g = pick(&[
                "armor/helmets",
                "armor/torso",
                "clothing/torso",
                "consumables/food",
                "items/misc",
            ]);
            (g, if k % 5 < 3 { mfr } else { None }, None)
        }
        _ => (
            pick(&[
                "interface/hud",
                "interface/menus",
                "interface/mobiglas",
                "dialogue/voice",
                "other",
            ]),
            None,
            None,
        ),
    }
}

/// Row number of a synthetic key (its last five digits).
fn mock_index(key: &str) -> usize {
    let tail = &key[key.len().saturating_sub(5)..];
    tail.parse().unwrap_or(0)
}

fn detail(mut row: StringRow, ov: Option<String>) -> StringDetail {
    let mut provenance = vec![Provenance {
        layer: Layer::Stock,
        by: "Data.p4k".into(),
        text: row.original.clone(),
        winner: row.source == StringSource::Unmodified && ov.is_none(),
        note: None,
    }];
    match row.source {
        StringSource::Enhanced => provenance.push(Provenance {
            layer: Layer::Generated,
            by: row.category.clone(),
            text: row.result.clone(),
            winner: ov.is_none(),
            note: Some("Owner by namesake rule; 2 paint variants shared the same text".into()),
        }),
        StringSource::Patched => provenance.push(Provenance {
            layer: Layer::Patch,
            by: "syn-typo-cargo".into(),
            text: row.result.clone(),
            winner: ov.is_none(),
            note: None,
        }),
        _ => {}
    }
    if let Some(v) = &ov {
        provenance.push(Provenance {
            layer: Layer::Override,
            by: "overrides.ini".into(),
            text: v.clone(),
            winner: true,
            note: None,
        });
        row.result = v.clone();
        row.source = StringSource::Edited;
    }
    let also_used_by = if row.group.starts_with("components/") && row.size == Some(1) {
        vec!["HUD".to_string()]
    } else {
        Vec::new()
    };
    let owners = mock_owners(
        &row.category,
        mock_index(&row.key),
        &row.original,
        &row.group,
        row.manufacturer.as_deref(),
    );
    StringDetail {
        row: super::strings_query::with_fallback(row),
        provenance,
        override_value: ov,
        also_used_by,
        owners,
    }
}

/// The subset of M1's validation (spec 7.3, `validate::Rule`) an override can break, for the
/// "rejected" state. Rule names are M1's.
fn check_override(original: &str, value: &str) -> Option<(OverrideRule, String)> {
    if value.chars().any(|c| c.is_control()) {
        return Some((
            OverrideRule::ControlCharacter,
            "A line break must be written as the two characters \\n.".into(),
        ));
    }
    let tags = |s: &str| s.matches("<EM").count() == s.matches("</EM").count();
    if !tags(value) {
        return Some((
            OverrideRule::AddedEmUnbalanced,
            "Every <EMn> tag needs its closing </EMn>.".into(),
        ));
    }
    let vars = |s: &str| s.matches('~').count();
    if vars(original) != vars(value) {
        return Some((
            OverrideRule::VariableTokens,
            "The value must keep the original's ~variable(...) tokens.".into(),
        ));
    }
    let spec = |s: &str| s.matches("%s").count() + s.matches("%d").count();
    if spec(original) != spec(value) {
        return Some((
            OverrideRule::FormatSpecifiers,
            "The value must keep the original's %s / %d placeholders.".into(),
        ));
    }
    if value.contains("% ")
        && value
            .split("% ")
            .skip(1)
            .any(|r| r.starts_with(char::is_alphabetic))
    {
        return Some((
            OverrideRule::PercentRule,
            "A % must be followed by the end, \\n or two spaces.".into(),
        ));
    }
    if value.len() > 4000 {
        return Some((
            OverrideRule::TooLong,
            "The value is longer than the game shows (4,000 characters).".into(),
        ));
    }
    None
}

fn report(ch: &ChannelSummary, result: ApplyResult) -> ApplyReport {
    ApplyReport {
        channel: ch.channel.clone(),
        result,
        reason: None,
        build: ch.build.clone(),
        counts: ApplyCounts {
            changed: 0,
            ships: 0,
            components: 0,
            ship_weapons: 0,
            fps_weapons: 0,
            missiles: 0,
            missions: 0,
            obtain_hints: 0,
            item_facts: 0,
            missing_names: 0,
            overrides: 0,
            dropped: 0,
        },
        patches: Vec::new(),
        warnings: Vec::new(),
        user_cfg: UserCfgReport {
            changed: false,
            path: None,
            link_target: None,
            shared_with: Vec::new(),
            line: None,
        },
        backup: None,
        backup_dir: None,
        target: None,
        target_is_link: false,
        recovered: None,
        owned: None,
        duration_ms: 0,
    }
}

fn target_path(install: &str, ch: &str) -> String {
    let root = if install == ALT_INSTALL_ID {
        ALT_ROOT
    } else {
        ROOT
    };
    format!("{root}/{ch}/Data/Localization/english/global.ini")
}

fn backup(
    id_seq: usize,
    reason: BackupReason,
    build: Build,
    origin: FileOrigin,
    tool: Option<String>,
) -> BackupView {
    BackupView {
        id: format!("20261114-2130{id_seq:02}-{}", serde_plain(&reason)),
        created: NOW.into(),
        reason,
        pinned: reason == BackupReason::PreExisting,
        build,
        existed: origin != FileOrigin::None,
        size: (origin != FileOrigin::None).then_some(11_204_331),
        origin,
        foreign_tool: tool,
    }
}

fn serde_plain<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_value(v)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default()
}

fn offers(c: &MockChannel) -> RestoreOffers {
    let s = &c.summary;
    let loose = !matches!(s.status, ApplyState::NotApplied);
    let undo = c
        .backups
        .iter()
        .rev()
        .find(|b| {
            b.reason == BackupReason::BeforeApply
                && b.origin == FileOrigin::Ours
                && b.build.change == s.build.change
        })
        .map(|b| b.id.clone());
    let foreign = c
        .backups
        .iter()
        .find(|b| b.pinned && b.origin == FileOrigin::Foreign)
        .map(|b| ForeignRestore {
            backup: b.id.clone(),
            tool: b.foreign_tool.clone(),
            made_for: b.build.clone(),
            current: s.build.clone(),
            build_mismatch: b.build.change != s.build.change,
        });
    RestoreOffers {
        remove: loose,
        remove_foreign: matches!(s.status, ApplyState::ChangedByAnotherTool { .. }),
        undo_last_apply: undo,
        restore_foreign: foreign,
    }
}

/// StarOrg sync runs for LIVE's store only (LIVE and HOTFIX), as in the real backend.
fn live_only(channel: &str) -> CmdResult<()> {
    if starorg_core::starorg::syncs(channel) {
        Ok(())
    } else {
        Err(AppError::new(
            ErrorCode::Invalid,
            starorg_core::starorg::SYNC_LIVE_ONLY,
        ))
    }
}

fn starorg_view(s: &mut MockState, channel: &str) {
    s.starorg.unavailable = (!starorg_core::starorg::syncs(channel))
        .then(|| starorg_core::starorg::SYNC_LIVE_ONLY.to_string());
    let key = (INSTALL_ID.to_string(), channel.to_string());
    let count = |id: &str| s.channels.get(&key).map_or(0, |c| owned_count(c, id));
    let counts: HashMap<&str, u32> = CHARACTERS.iter().map(|c| (c.0, count(c.0))).collect();
    let marked = s
        .channels
        .get(&key)
        .map(|c| c.marked.clone())
        .unwrap_or_default();
    let owned = s
        .channels
        .get(&key)
        .map(|c| c.owned.clone())
        .unwrap_or_default();
    let ticked: BTreeSet<String> = if s.starorg.sync_characters.is_empty() {
        CHARACTERS.iter().map(|c| c.0.to_string()).collect()
    } else {
        s.starorg
            .sync_characters
            .iter()
            .filter(|c| c.ticked)
            .map(|c| c.id.clone())
            .collect()
    };
    s.starorg.sync_characters = CHARACTERS
        .iter()
        .map(|(id, name, _)| SyncCharacter {
            id: (*id).into(),
            name: (*name).into(),
            ticked: ticked.contains(*id),
            owned: counts[*id],
        })
        .collect();
    // Q22: push sends the union of the ticked characters' owned sets.
    let union: BTreeSet<&str> = ticked
        .iter()
        .filter_map(|id| owned.get(id))
        .flatten()
        .map(|b| b.name.as_str())
        .chain(
            ticked
                .iter()
                .filter_map(|id| marked.get(id))
                .flat_map(|m| m.values().map(String::as_str)),
        )
        .collect();
    s.starorg.push_count = union.len() as u32;
    s.starorg.enabled = s.settings.network.starorg;
    s.starorg.environment = s.settings.starorg.environment;
    s.starorg.host = match s.starorg.environment {
        StarOrgEnv::Production => "starorg.tools",
        StarOrgEnv::Dev => "dev.starorg.tools",
    }
    .into();
}

fn mock_sign_out(s: &mut MockState) {
    s.starorg.connected = false;
    s.starorg.user = None;
    s.starorg.guild = None;
    s.starorg.guild_id = None;
    s.starorg.guilds.clear();
    s.starorg.expires = None;
    s.starorg.token_store = None;
}

/// Synthetic orgs of the signed-in mock account.
fn mock_guilds() -> Vec<StarOrgGuild> {
    vec![
        StarOrgGuild {
            id: "100000000000000001".into(),
            name: "Synthetic Org".into(),
            blueprints: true,
        },
        StarOrgGuild {
            id: "100000000000000002".into(),
            name: "Other Test Org".into(),
            blueprints: false,
        },
    ]
}

fn sync_off(what: &str) -> AppError {
    AppError::new(
        ErrorCode::Invalid,
        format!(
            "{what} is off under Settings > Online and privacy > StarOrg Tools > What to sync."
        ),
    )
}

/// Synthetic hulls for the Ships screen: invented makers and names, no CIG text.
pub(crate) const MOCK_HULLS: &[(&str, &str, Option<&str>, &str, bool)] = &[
    (
        "vehicle_NameKSTL_Kite",
        "Kestrel Kite",
        Some("Kite"),
        "kstl",
        false,
    ),
    (
        "vehicle_NameKSTL_Talon",
        "Kestrel Talon Mk I",
        Some("Talon Mk I"),
        "kstl",
        false,
    ),
    (
        "vehicle_NameKSTL_Talon_Mk2",
        "Kestrel Talon Mk II",
        Some("Talon Mk II"),
        "kstl",
        false,
    ),
    (
        "vehicle_NameKSTL_Harrier",
        "Kestrel Harrier",
        Some("Harrier"),
        "kstl",
        false,
    ),
    (
        "vehicle_NameORBW_Lantern",
        "Orbit Works Lantern",
        Some("Lantern"),
        "orbw",
        false,
    ),
    (
        "vehicle_NameORBW_Lantern_Pro",
        "Orbit Works Lantern Pro",
        Some("Lantern Pro"),
        "orbw",
        false,
    ),
    (
        "vehicle_NameORBW_Beacon",
        "Orbit Works Beacon",
        Some("Beacon"),
        "orbw",
        false,
    ),
    (
        "vehicle_NameRDGE_Hauler",
        "Ridge Freight Hauler",
        Some("Hauler"),
        "rdge",
        false,
    ),
    (
        "vehicle_NameRDGE_Hauler_XL",
        "Ridge Freight Hauler XL",
        Some("Hauler XL"),
        "rdge",
        false,
    ),
    (
        "vehicle_NameRDGE_Barge",
        "Ridge Freight Barge",
        None,
        "rdge",
        false,
    ),
    (
        "vehicle_NameVLMR_Moth",
        "Volmar Moth",
        Some("Moth"),
        "vlmr",
        false,
    ),
    (
        "vehicle_NameVLMR_Hornbill",
        "Volmar Hornbill",
        Some("Hornbill"),
        "vlmr",
        false,
    ),
    (
        "vehicle_NameVLMR_Pike",
        "Volmar Pike",
        Some("Pike"),
        "vlmr",
        false,
    ),
    (
        "vehicle_NameSOLN_Drifter",
        "Solen Drifter",
        Some("Drifter"),
        "soln",
        false,
    ),
    (
        "vehicle_NameSOLN_Prospect",
        "Solen Prospect",
        Some("Prospect"),
        "soln",
        false,
    ),
    (
        "vehicle_NameSOLN_Rover",
        "Solen Rover",
        Some("Rover"),
        "soln",
        true,
    ),
    (
        "vehicle_NameTRNE_Wren",
        "Tarne Wren",
        Some("Wren"),
        "trne",
        false,
    ),
    (
        "vehicle_NameTRNE_Heron",
        "Tarne Heron",
        Some("Heron"),
        "trne",
        false,
    ),
    (
        "vehicle_NameAXIS_Bastion",
        "Axis Bastion",
        Some("Bastion"),
        "axis",
        false,
    ),
    (
        "vehicle_NameAXIS_Vigil",
        "Axis Vigil",
        Some("Vigil"),
        "axis",
        false,
    ),
];

/// The "file" the mock import reads: HangarXPLOR JSON with made-up pledges and names.
pub(crate) const MOCK_FLEET_FILE: &str = r#"[
 {"ship_code":"KSTL_Kite","ship_name":"Needle","manufacturer_code":"KSTL","manufacturer_name":"Kestrel","name":"Kite","lti":true,"warbond":false,"entity_type":"ship","pledge_id":"90000001","pledge_name":"Synthetic pledge","pledge_date":"January 01, 2950","pledge_cost":"$10.00 USD"},
 {"ship_code":"KSTL_Kite","ship_name":"Kite","manufacturer_code":"KSTL","manufacturer_name":"Kestrel","name":"Kite","entity_type":"ship"},
 {"ship_name":"Talon","manufacturer_code":"KSTL","manufacturer_name":"Kestrel","name":"Talon","entity_type":"ship"},
 {"ship_code":"ORBW_Lantern","ship_name":"Rusty","manufacturer_code":"ORBW","manufacturer_name":"Orbit Works","name":"Lantern","entity_type":"ship"},
 {"ship_code":"RDGE_Hauler","ship_name":"Hauler","manufacturer_code":"RDGE","manufacturer_name":"Ridge Freight","name":"Hauler","entity_type":"ship"},
 {"ship_code":"RDGE_Hauler","ship_name":"Hauler","manufacturer_code":"RDGE","manufacturer_name":"Ridge Freight","name":"Hauler","entity_type":"ship"},
 {"ship_code":"VLMR_Pike","ship_name":"Pike","manufacturer_code":"VLMR","manufacturer_name":"Volmar","name":"Pike","entity_type":"ship"},
 {"ship_code":"TRNE_Starlance","ship_name":"Starlance","manufacturer_code":"TRNE","manufacturer_name":"Tarne","name":"Starlance","entity_type":"ship"},
 {"name":"Synthetic paint pack","entity_type":"skin"}
]"#;

/// Made-up cargo grid SCU of the mock hulls; the rest have none (not known).
fn mock_cargo(id: &str) -> Option<f64> {
    match id {
        "vehicle_NameORBW_Lantern" => Some(8.0),
        "vehicle_NameORBW_Lantern_Pro" => Some(16.0),
        "vehicle_NameRDGE_Hauler" => Some(96.0),
        "vehicle_NameRDGE_Hauler_XL" => Some(192.0),
        "vehicle_NameRDGE_Barge" => Some(576.0),
        "vehicle_NameVLMR_Pike" => Some(32.0),
        "vehicle_NameSOLN_Rover" => Some(2.0),
        "vehicle_NameTRNE_Heron" => Some(46.0),
        _ => None,
    }
}

fn mock_catalog() -> starorg_core::fleet::Catalog {
    use starorg_core::fleet::Hull;
    starorg_core::fleet::Catalog::new(
        MOCK_HULLS
            .iter()
            .map(|&(id, name, short, maker, ground)| Hull {
                hull: id.into(),
                name: name.into(),
                short: short.map(str::to_string),
                short_key: short.map(|_| format!("{id}_short")),
                maker: Some(maker.into()),
                flyable: true,
                ground,
                npc_shared: if ground { 0 } else { 2 },
                namesake: true,
                cargo_scu: mock_cargo(id),
                record: id.strip_prefix("vehicle_Name").map(str::to_string),
            })
            .collect(),
    )
}

fn mock_fleet_view(c: &MockChannel, s: &MockState) -> FleetView {
    use starorg_core::fleet::store::{Effective, Scope, channel_settings, scope_of};
    let scope = scope_of(&c.names_profile);
    let raw = match scope {
        Scope::Channel => channel_settings(&c.names_profile).unwrap_or_default(),
        _ => s.ship_names.clone(),
    };
    let (settings, warnings, invalid) = raw.validated();
    let eff = Effective {
        scope,
        settings,
        warnings,
        invalid,
    };
    let cat = mock_catalog();
    let overrides: Vec<starorg_core::state::Override> = c
        .overrides
        .iter()
        .enumerate()
        .map(|(i, (k, v))| starorg_core::state::Override {
            line: i + 1,
            key: k.clone(),
            value: v.clone(),
        })
        .collect();
    super::fleet::view(super::fleet::ViewParts {
        channel: &c.summary.channel,
        catalog: Some(&cat),
        fleet: &s.fleet,
        effective: &eff,
        shared: &s.ship_names,
        overrides: &overrides,
        fleet_file: "~/.local/share/starorg-codex/fleet.json".into(),
        settings_file: if scope == Scope::Channel {
            format!(
                "~/.local/share/starorg-codex/channels/{INSTALL_ID}/{}/profile.toml",
                c.summary.channel
            )
        } else {
            "~/.local/share/starorg-codex/ship-names.toml".into()
        },
    })
}

/// "What changed this patch" on mock LIVE: one ship, three blueprints, two of them with a shop price change (made-up names).
fn mock_patch_report(build: &str) -> starorg_core::patch_news::Report {
    let change = |part, label: &str, old: Option<&str>, new: Option<&str>, percent| PatchChange {
        part,
        label: label.into(),
        old: old.map(str::to_string),
        new: new.map(str::to_string),
        percent,
    };
    let row = |what, id: &str, name: &str, state, changes| PatchRow {
        what,
        id: id.into(),
        name: name.into(),
        state,
        changes,
    };
    starorg_core::patch_news::Report {
        from: old_live_build().version.unwrap_or_default(),
        to: build.to_string(),
        rows: vec![
            row(
                PatchWhat::Ship,
                "syn_alpha",
                "Synthetic Alpha",
                PatchRowState::Changed,
                vec![
                    change(
                        PatchPart::Stats,
                        "SCM speed",
                        Some("200 m/s"),
                        Some("210 m/s"),
                        Some(5.0),
                    ),
                    change(
                        PatchPart::Loadout,
                        "Filler Shield",
                        Some("2x"),
                        Some("1x"),
                        None,
                    ),
                ],
            ),
            row(
                PatchWhat::Blueprint,
                "bp-1",
                "Filler Shield",
                PatchRowState::Changed,
                vec![
                    change(
                        PatchPart::Stats,
                        "Shield health",
                        Some("5,000 HP"),
                        Some("5,500 HP"),
                        Some(10.0),
                    ),
                    change(
                        PatchPart::Recipe,
                        "Craft time",
                        Some("1 min 30 s"),
                        Some("2 min 30 s"),
                        Some(66.7),
                    ),
                    change(
                        PatchPart::Sources,
                        "Filler Escort",
                        None,
                        Some("Guaranteed"),
                        None,
                    ),
                    change(
                        PatchPart::Price,
                        "Cheapest shop price",
                        Some("12,000 aUEC"),
                        Some("12,960 aUEC"),
                        Some(8.0),
                    ),
                ],
            ),
            row(
                PatchWhat::Blueprint,
                "bp-2",
                "Filler Cooler",
                PatchRowState::Changed,
                vec![change(
                    PatchPart::Price,
                    "Cheapest shop price",
                    Some("4,500 aUEC"),
                    Some("4,230 aUEC"),
                    Some(-6.0),
                )],
            ),
            row(
                PatchWhat::Blueprint,
                "bp-9",
                "Filler Visor",
                PatchRowState::Removed,
                Vec::new(),
            ),
        ],
        ships: 3,
        blueprints: 12,
        not_compared: Vec::new(),
    }
}

impl Backend for MockBackend {
    fn overview(&self) -> CmdResult<Overview> {
        let s = self.lock();
        let installs: Vec<InstallSummary> = s.installs.iter().map(|i| i.0.clone()).collect();
        let first_run = !installs.iter().any(|i| i.channels.iter().any(|c| c.set_up));
        let active = installs.iter().find(|i| i.saved).map(|i| i.id.clone());
        Ok(Overview {
            contract: CONTRACT_VERSION,
            // Fixed, not the crate version: samples.gen.json must not change on every release bump.
            app_version: "0.1.0".into(),
            first_run,
            active_install: active.clone(),
            default_channel: s.settings.default_channel.clone().or_else(|| {
                installs
                    .iter()
                    .find(|i| Some(&i.id) == active.as_ref())
                    .and_then(|i| i.channels.iter().find(|c| c.set_up))
                    .map(|c| c.channel.clone())
            }),
            installs,
            job: None,
        })
    }

    fn discover_installs(&self, _deep: bool) -> CmdResult<Vec<InstallSummary>> {
        let s = self.lock();
        Ok(s.installs
            .iter()
            .map(|i| i.0.clone())
            .filter(|i| s.picked || i.found_by != FoundBy::Manual)
            .collect())
    }

    fn pick_install_folder(&self) -> CmdResult<Option<InstallSummary>> {
        let mut s = self.lock();
        s.picked = true;
        Ok(s.installs.get(1).map(|i| {
            let mut i = i.0.clone();
            i.found_by = FoundBy::Manual;
            i.found_by_label = "Chosen folder".into();
            i
        }))
    }

    fn plan_setup(&self, req: SetupRequest) -> CmdResult<SetupPlan> {
        let mut channels = Vec::new();
        let mut warnings = Vec::new();
        for c in req.channels.iter().filter(|c| c.consent) {
            let r = ChannelRef {
                install: req.install.clone(),
                channel: c.channel.clone(),
            };
            let summary = self.channel_status(r)?;
            if summary.language == Language::Other && !c.switch_language {
                warnings.push(Warning {
                    kind: "language".into(),
                    detail: format!(
                        "{}: the game language is not English; it will be skipped",
                        c.channel
                    ),
                });
                continue;
            }
            let p = setup_profile(&req);
            let mut counts = counts_for(&p, 0);
            // Channels differ a little (another build has other items).
            counts.changed -= 37 * c.channel.len() as u32;
            let root = if req.install == ALT_INSTALL_ID {
                ALT_ROOT
            } else {
                ROOT
            };
            channels.push(PlannedChannel {
                channel: c.channel.clone(),
                target: target_path(&req.install, &c.channel),
                target_is_link: false,
                link_target: None,
                backup_dir: format!(
                    "~/.local/share/starorg-codex/channels/{}/{}/backups",
                    req.install, c.channel
                ),
                user_cfg_line: (summary.language == Language::Other)
                    .then(|| "g_language = english".into()),
                user_cfg_path: Some(format!("{root}/{}/USER.cfg", c.channel)),
                replaces_tool: summary.foreign_tool.clone(),
                counts,
            });
        }
        Ok(SetupPlan {
            install: req.install,
            channels,
            warnings,
        })
    }

    fn setup(&self, req: SetupRequest) -> CmdResult<SetupResult> {
        let mut set_up = Vec::new();
        let mut skipped = Vec::new();
        for c in &req.channels {
            let r = ChannelRef {
                install: req.install.clone(),
                channel: c.channel.clone(),
            };
            let res = self.with_channel(&r, |ch, _| {
                if !c.consent {
                    return Ok(false);
                }
                if ch.summary.language == Language::Other && !c.switch_language {
                    return Err(AppError {
                        code: ErrorCode::NeedsDecision,
                        message: format!(
                            "{}: the game language is not English. Choose whether to switch it.",
                            c.channel
                        ),
                        detail: ch.summary.language_value.clone(),
                    });
                }
                // Setup again keeps a set-up channel's own settings.
                if !ch.summary.set_up {
                    ch.profile = setup_profile(&req);
                }
                ch.summary.set_up = true;
                Ok(true)
            })?;
            if res {
                set_up.push(c.channel.clone());
            } else {
                skipped.push(c.channel.clone());
            }
        }
        {
            let mut s = self.lock();
            for (inst, _) in &mut s.installs {
                inst.saved = inst.id == req.install;
            }
            if s.settings.default_channel.is_none() {
                s.settings.default_channel = set_up.first().cloned();
            }
            sync_installs(&mut s);
        }
        self.log(
            LogLevel::Info,
            None,
            None,
            &format!(
                "Set up {} (skipped: {})",
                set_up.join(", "),
                skipped.join(", ")
            ),
        );
        Ok(SetupResult {
            install: req.install,
            set_up,
            skipped,
        })
    }

    fn channel_status(&self, req: ChannelRef) -> CmdResult<ChannelSummary> {
        self.with_channel(&req, |c, _| Ok(c.summary.clone()))
    }

    fn apply(&self, req: ApplyRequest, progress: Progress<'_>) -> CmdResult<ApplyReport> {
        let job = {
            let mut s = self.lock();
            s.next_job += 1;
            format!("job-{}", s.next_job)
        };
        let ch_name = req.target.channel.clone();
        let steps = [
            "Checking the game is not running",
            "Reading game data",
            "Building text",
            "Validating",
            "Backing up and writing",
        ];
        let n = steps.len() as u32;
        let set_up = self.with_channel(&req.target, |c, _| Ok(c.summary.set_up))?;
        if !set_up {
            return Err(AppError {
                code: ErrorCode::NeedsDecision,
                message: format!("{ch_name} is not set up. Run setup for this channel first."),
                detail: Some(format!(
                    "starorg-codex setup --channel {ch_name} --preset recommended --yes"
                )),
            });
        }
        let running = self.with_channel(&req.target, |c, _| Ok(c.summary.clone()))?;
        if running.game_running {
            let mut r = report(&running, ApplyResult::Skipped);
            r.reason = Some(format!(
                "Star Citizen is running on {ch_name}. Close the game, then apply."
            ));
            self.log(
                LogLevel::Warn,
                Some(JobKind::Apply),
                Some(&ch_name),
                "Apply skipped: the game is running",
            );
            if let Some(why) = req.auto {
                self.log(
                    LogLevel::Warn,
                    None,
                    Some(&ch_name),
                    &why.activity(&ch_name, r.result, r.reason.as_deref()),
                );
            }
            return Ok(r);
        }
        for (i, label) in steps.iter().enumerate() {
            if self.lock().cancel.remove(&job) {
                progress(JobProgress {
                    job: job.clone(),
                    kind: JobKind::Apply,
                    channel: Some(ch_name.clone()),
                    phase: JobPhase::Cancelled,
                    step: i as u32,
                    steps: n,
                    label: "Stopped".into(),
                    cancellable: false,
                    detail: None,
                });
                self.log(
                    LogLevel::Info,
                    Some(JobKind::Apply),
                    Some(&ch_name),
                    "Apply stopped before writing",
                );
                return Err(AppError::new(
                    ErrorCode::Cancelled,
                    "Stopped. Nothing was written to the game.",
                ));
            }
            let last = req.dry_run && i + 1 == steps.len();
            progress(JobProgress {
                job: job.clone(),
                kind: JobKind::Apply,
                channel: Some(ch_name.clone()),
                phase: JobPhase::Running,
                step: i as u32 + 1,
                steps: n,
                label: if last {
                    "Dry run: nothing written".into()
                } else {
                    (*label).into()
                },
                cancellable: i < 3,
                detail: None,
            });
            if !self.delay.is_zero() {
                std::thread::sleep(self.delay);
            }
        }
        let rep = self.with_channel(&req.target, |c, _| {
            let mut r = report(
                &c.summary,
                if req.dry_run {
                    ApplyResult::DryRun
                } else {
                    ApplyResult::Applied
                },
            );
            let p = &c.profile;
            r.counts = counts_for(p, c.overrides.len() as u32);
            if p.missions && p.mission.owned_marker {
                let who = c.active.resolved.clone().unwrap_or_default();
                r.owned = Some(OwnedSelection {
                    mode: OwnedMode::Auto,
                    count: owned_count(c, &who),
                    characters: vec![who],
                    ambiguous: 0,
                });
            }
            if c.summary.interrupted_apply {
                r.recovered = Some(
                    "An earlier apply was interrupted; the file from before it was put back first."
                        .into(),
                );
                if !req.dry_run {
                    c.summary.interrupted_apply = false;
                }
            }
            r.patches = c
                .patches
                .iter()
                .map(|x| PatchOutcome {
                    id: x.id.clone(),
                    state: if x.enabled && !p.patches_disabled.contains(&x.id) {
                        x.state
                    } else {
                        PatchState::Disabled
                    },
                })
                .collect();
            if c.patches
                .iter()
                .any(|x| x.enabled && x.state == PatchState::TargetChanged)
            {
                r.warnings.push(Warning {
                    kind: "patch-target-changed".into(),
                    detail: "syn-moved-key: the target text changed in this build".into(),
                });
            }
            r.target = Some(target_path(&req.target.install, &c.summary.channel));
            r.user_cfg = UserCfgReport {
                changed: !req.dry_run && c.summary.language != Language::English,
                path: Some(format!("{}/{}/USER.cfg", ROOT, c.summary.channel)),
                link_target: Some("/home/pilot/Games/star-citizen/shared/USER.cfg".into()),
                shared_with: Vec::new(),
                line: (c.summary.language != Language::English)
                    .then(|| "g_language = english".into()),
            };
            r.backup_dir = Some(format!(
                "~/.local/share/starorg-codex/channels/{}/{}/backups",
                req.target.install, c.summary.channel
            ));
            r.duration_ms = 1830;
            if req.dry_run {
                return Ok(r);
            }
            let seq = c.backups.len() + 1;
            if c.backups.is_empty() {
                let (origin, tool) = if c.summary.foreign_file {
                    (FileOrigin::Foreign, c.summary.foreign_tool.clone())
                } else {
                    (FileOrigin::None, None)
                };
                let pre_build = if c.summary.foreign_file {
                    old_live_build()
                } else {
                    c.summary.build.clone()
                };
                c.backups.push(backup(
                    seq,
                    BackupReason::PreExisting,
                    pre_build,
                    origin,
                    tool,
                ));
            } else if matches!(
                c.summary.status,
                ApplyState::Applied | ApplyState::Stale { .. }
            ) {
                c.backups.push(backup(
                    seq,
                    BackupReason::BeforeApply,
                    c.summary.build.clone(),
                    FileOrigin::Ours,
                    None,
                ));
            }
            r.backup = c.backups.last().map(|b| b.id.clone());
            c.summary.status = ApplyState::Applied;
            c.summary.stale_detail = None;
            c.summary.foreign_file = false;
            c.summary.cache = CacheState::Fresh;
            c.summary.applied_build = Some(c.summary.build.clone());
            c.summary.last_apply = Some(LastApply {
                time: NOW.into(),
                result: r.result,
                changed: r.counts.changed,
                warnings: r.warnings.len() as u32,
                dropped: r.counts.dropped,
                duration_ms: r.duration_ms,
            });
            Ok(r)
        })?;
        progress(JobProgress {
            job,
            kind: JobKind::Apply,
            channel: Some(ch_name.clone()),
            phase: JobPhase::Done,
            step: n,
            steps: n,
            label: if req.dry_run {
                "Dry run finished".into()
            } else {
                format!("Applied to {ch_name}")
            },
            cancellable: false,
            detail: None,
        });
        self.log(
            if rep.warnings.is_empty() {
                LogLevel::Info
            } else {
                LogLevel::Warn
            },
            Some(JobKind::Apply),
            Some(&ch_name),
            &format!(
                "{}: {} strings changed, {} warning(s)",
                if req.dry_run { "Dry run" } else { "Applied" },
                rep.counts.changed,
                rep.warnings.len()
            ),
        );
        if let Some(why) = req.auto {
            self.log(
                LogLevel::Info,
                None,
                Some(&ch_name),
                &why.activity(&ch_name, rep.result, rep.reason.as_deref()),
            );
        }
        Ok(rep)
    }

    fn remove_changes(&self, req: RemoveRequest) -> CmdResult<ApplyReport> {
        let RemoveRequest {
            target: req,
            allow_foreign,
        } = req;
        let r = self.with_channel(&req, |c, _| {
            if matches!(c.summary.status, ApplyState::NotApplied) {
                return Ok(report(&c.summary, ApplyResult::NothingToDo));
            }
            if c.summary.game_running {
                let mut r = report(&c.summary, ApplyResult::Skipped);
                r.reason = Some(format!(
                    "Star Citizen is running on {}. Close the game, then remove.",
                    c.summary.channel
                ));
                return Ok(r);
            }
            if c.summary.foreign_file && !allow_foreign {
                let mut r = report(&c.summary, ApplyResult::NeedsDecision);
                r.reason = Some(format!(
                    "The file in place belongs to {}. Confirm to remove it (a backup is kept).",
                    c.summary.foreign_tool.as_deref().unwrap_or("another tool")
                ));
                return Ok(r);
            }
            if c.summary.foreign_file {
                let seq = c.backups.len() + 1;
                c.backups.push(backup(
                    seq,
                    BackupReason::BeforeRestore,
                    c.summary.build.clone(),
                    FileOrigin::Foreign,
                    c.summary.foreign_tool.clone(),
                ));
            }
            c.summary.status = ApplyState::NotApplied;
            c.summary.stale_detail = None;
            c.summary.foreign_file = false;
            c.summary.applied_build = None;
            let mut r = report(&c.summary, ApplyResult::Removed);
            r.target = Some(target_path(&req.install, &c.summary.channel));
            Ok(r)
        })?;
        if r.result != ApplyResult::Removed {
            return Ok(r);
        }
        self.log(
            LogLevel::Info,
            Some(JobKind::Remove),
            Some(&req.channel),
            "Removed StarOrg changes (back to stock)",
        );
        Ok(r)
    }

    fn undo_last_apply(&self, req: ChannelRef) -> CmdResult<ApplyReport> {
        self.with_channel(&req, |c, _| {
            let o = offers(c);
            let Some(id) = o.undo_last_apply else {
                return Err(AppError::new(
                    ErrorCode::NeedsDecision,
                    "No backup of an earlier apply for this build. Re-apply instead.",
                ));
            };
            c.backups.retain(|b| b.id != id);
            mark_stale(&mut c.summary, "profile");
            let mut r = report(&c.summary, ApplyResult::Restored);
            r.backup = Some(id);
            Ok(r)
        })
    }

    fn restore_backup(&self, req: RestoreRequest) -> CmdResult<ApplyReport> {
        self.with_channel(&req.target, |c, _| {
            let b = c
                .backups
                .iter()
                .find(|b| b.id == req.backup)
                .cloned()
                .ok_or_else(|| {
                    AppError::new(ErrorCode::NotFound, format!("No backup {}", req.backup))
                })?;
            if b.build.change != c.summary.build.change && !req.allow_build_mismatch {
                return Err(AppError {
                    code: ErrorCode::NeedsDecision,
                    message: "This file was made for another game build.".into(),
                    detail: Some(format!(
                        "Made for {}, the game is now {}. New text would show as raw @keys.",
                        b.build.version.as_deref().unwrap_or("unknown"),
                        c.summary.build.version.as_deref().unwrap_or("unknown")
                    )),
                });
            }
            c.summary.stale_detail = None;
            c.summary.status = ApplyState::ChangedByAnotherTool {
                tool: b.foreign_tool.clone(),
            };
            c.summary.foreign_file = b.origin == FileOrigin::Foreign;
            c.summary.foreign_tool = b.foreign_tool.clone();
            let mut r = report(&c.summary, ApplyResult::Restored);
            r.backup = Some(b.id);
            Ok(r)
        })
    }

    fn list_backups(&self, req: ChannelRef) -> CmdResult<BackupList> {
        self.with_channel(&req, |c, _| {
            Ok(BackupList {
                channel: c.summary.channel.clone(),
                folder: format!(
                    "~/.local/share/starorg-codex/channels/{}/{}/backups",
                    req.install, c.summary.channel
                ),
                backups: c.backups.iter().rev().cloned().collect(),
                offers: offers(c),
                keep_newest: 5,
                keep_builds: 3,
            })
        })
    }

    fn backup_now(&self, req: ChannelRef) -> CmdResult<BackupView> {
        self.with_channel(&req, |c, _| {
            let origin = match c.summary.status {
                ApplyState::NotApplied => FileOrigin::None,
                ApplyState::ChangedByAnotherTool { .. } => FileOrigin::Foreign,
                _ => FileOrigin::Ours,
            };
            let b = backup(
                c.backups.len() + 1,
                BackupReason::Manual,
                c.summary.build.clone(),
                origin,
                c.summary.foreign_tool.clone(),
            );
            c.backups.push(b.clone());
            Ok(b)
        })
    }

    fn delete_backup(&self, req: BackupRef) -> CmdResult<BackupList> {
        self.with_channel(&req.target, |c, _| {
            if c.backups.iter().any(|b| b.id == req.backup && b.pinned) {
                return Err(AppError::new(
                    ErrorCode::Invalid,
                    "The pre-existing backup is pinned and cannot be deleted.",
                ));
            }
            c.backups.retain(|b| b.id != req.backup);
            Ok(())
        })?;
        self.list_backups(req.target)
    }

    fn cancel_job(&self, job: String) -> CmdResult<()> {
        self.lock().cancel.insert(job);
        Ok(())
    }

    fn note_auto_apply(&self, req: AutoApplyNote) -> CmdResult<()> {
        let name = self.with_channel(&req.target, |c, _| Ok(c.summary.channel.clone()))?;
        let level = match req.kind {
            AutoApplyNoteKind::NothingToApply => LogLevel::Info,
            AutoApplyNoteKind::AnotherTool => LogLevel::Warn,
        };
        self.log(level, None, Some(&name), &req.trigger.note(&name, req.kind));
        Ok(())
    }

    fn build_preview(&self, req: PreviewRequest) -> CmdResult<Vec<PreviewItem>> {
        let profile = match (req.profile, req.preset) {
            (Some(p), _) => p,
            (None, Some(p)) => preset_with_placement(p, req.component_tag_placement),
            (None, None) => self.get_profile(req.target)?,
        };
        Ok(preview(&profile))
    }

    /// No worker here: a set-up channel's cache turns fresh.
    fn read_game_data(&self, req: ReadGameDataRequest) -> CmdResult<ChannelSummary> {
        let name = req.target.channel.clone();
        let s = self.with_channel(&req.target, |c, _| {
            if !c.summary.set_up {
                return Err(AppError::new(
                    ErrorCode::NeedsDecision,
                    format!("{name} is not set up yet"),
                ));
            }
            c.summary.cache = CacheState::Fresh;
            Ok(c.summary.clone())
        })?;
        self.lock()
            .shop_read
            .insert(format!("{}/{}", req.target.install, req.target.channel));
        self.log(
            LogLevel::Info,
            Some(JobKind::Extract),
            Some(&s.channel),
            &format!("Read the game data of {}", s.channel),
        );
        Ok(s)
    }

    fn profile_schema(&self) -> CmdResult<ProfileSchema> {
        Ok(profile_schema())
    }

    fn obtain_status(&self) -> CmdResult<ObtainStatus> {
        if let Some(t) = self.lock().uex_fetched.clone() {
            return Ok(mock_uex_fetched(&t));
        }
        // The sample user put the item prices in but not the terminals.
        Ok(ObtainStatus {
            uex_folder: "/home/pilot/.cache/starorg-codex/mcp/uex".into(),
            files: vec![
                UexFile {
                    name: "uex-item-prices.json".into(),
                    present: true,
                    modified: Some("2026-11-12T08:30:00Z".into()),
                },
                UexFile {
                    name: "uex-commodity-prices.json".into(),
                    present: false,
                    modified: None,
                },
                UexFile {
                    name: "uex-terminals.json".into(),
                    present: false,
                    modified: None,
                },
            ],
            shops_ready: false,
            prices_ready: false,
        })
    }

    fn uex_token_status(&self) -> CmdResult<UexTokenStatus> {
        let store = self.lock().uex_token;
        Ok(UexTokenStatus {
            set: store.is_some(),
            store,
        })
    }

    fn set_uex_token(&self, req: UexTokenRequest) -> CmdResult<UexTokenStatus> {
        let token = starorg_net::uex::clean_token(req.token.as_deref().unwrap_or(""))
            .map_err(|m| AppError::new(ErrorCode::Invalid, m))?;
        let saved = token.is_some();
        self.lock().uex_token = token.map(|_| TokenStoreKind::Keyring);
        self.log(
            LogLevel::Info,
            Some(JobKind::Uex),
            None,
            if saved {
                "UEX token saved (keyring)"
            } else {
                "UEX token removed"
            },
        );
        self.uex_token_status()
    }

    fn dumpers_status(&self) -> CmdResult<DumpersStatus> {
        let (store, last_sync) = self.lock().dumpers.clone();
        Ok(DumpersStatus {
            key_set: store.is_some(),
            store,
            last_sync,
            last_error: None,
        })
    }

    fn set_dumpers_key(&self, req: DumpersKeyRequest) -> CmdResult<DumpersStatus> {
        let key = starorg_net::dumpers::clean_key(req.key.as_deref().unwrap_or(""))
            .map_err(|m| AppError::new(ErrorCode::Invalid, m))?;
        self.lock().dumpers = (key.map(|_| TokenStoreKind::Keyring), None);
        self.dumpers_status()
    }

    /// No network here: a fixed outcome.
    fn dumpers_sync(&self) -> CmdResult<DumpersSyncReport> {
        if !self.lock().settings.network.dumpers {
            return Err(AppError::new(
                ErrorCode::NetworkOff,
                super::DUMPERS_OFF.to_string(),
            ));
        }
        if self.lock().dumpers.0.is_none() {
            return Err(AppError::new(
                ErrorCode::Invalid,
                "Save your Dumper's Repo sync key first.".to_string(),
            ));
        }
        self.lock().dumpers.1 = Some("2026-12-24T12:00:00Z".into());
        Ok(DumpersSyncReport {
            added: 3,
            already: 41,
            ambiguous: vec!["Lynx Core".into()],
            unknown: Vec::new(),
            status: self.dumpers_status()?,
        })
    }

    /// No network here: the three files appear with a fixed time.
    fn fetch_uex(&self) -> CmdResult<ObtainStatus> {
        if !self.lock().settings.network.uex {
            return Err(AppError::new(ErrorCode::NetworkOff, UEX_OFF.to_string()));
        }
        self.lock().uex_fetched = Some(MOCK_UEX_FETCHED.into());
        self.log(
            LogLevel::Info,
            Some(JobKind::Uex),
            None,
            "Downloaded UEX market data: 24,146 prices for 2,438 items, 2,598 for 124 commodities, at 826 terminals (7.9 MB)",
        );
        self.obtain_status()
    }

    /// The synthetic loot of `mock_loot` once the channel's game data was read (Read game
    /// data): `missing` until then, and without a channel.
    fn loot_list(&self, req: LootListRequest) -> CmdResult<LootList> {
        let (_, read) = self.shop_state(req.target.as_ref());
        Ok(super::mock_loot::mock_loot_list(read, req.view))
    }

    fn loot_detail(&self, req: LootDetailRequest) -> CmdResult<LootDetail> {
        let (_, read) = self.shop_state(req.target.as_ref());
        Ok(super::mock_loot::mock_loot_detail(
            read,
            req.view,
            &req.id,
            &req.query(),
        ))
    }

    /// `starorg_mcp::wikelo::sample` once the channel's game data was read: `missing` until
    /// then, and without a channel.
    fn wikelo_list(&self, req: WikeloListRequest) -> CmdResult<WikeloList> {
        let (_, read) = self.shop_state(req.target.as_ref());
        Ok(if read {
            starorg_mcp::wikelo::sample().list()
        } else {
            starorg_mcp::wikelo::missing_list()
        })
    }

    fn wikelo_detail(&self, req: WikeloDetailRequest) -> CmdResult<WikeloDetail> {
        let (_, read) = self.shop_state(req.target.as_ref());
        Ok(if read {
            starorg_mcp::wikelo::sample().detail(&req.id)
        } else {
            starorg_mcp::wikelo::missing_detail()
        })
    }

    /// Recipes made up for the mock blueprint catalogue (`mock_finder::materials`) once the
    /// channel's game data was read: `missing` until then, and without a channel.
    fn blueprint_materials(&self, req: BlueprintMaterialsRequest) -> CmdResult<BlueprintMaterials> {
        let (_, read) = self.shop_state(req.target.as_ref());
        Ok(
            match req
                .target
                .as_ref()
                .filter(|_| read)
                .and_then(|t| super::mock_finder::materials(&t.channel))
            {
                Some(screen) => screen.plan_materials(&req.keys),
                None => starorg_mcp::wikelo::missing_plan_materials(),
            },
        )
    }

    /// The synthetic shops of `mock_shops` once "Fetch now" ran (the sample user's folder
    /// lacks the terminals file before that): `missing` until then.
    fn shop_inventory(&self, req: ShopInventoryRequest) -> CmdResult<ShopDirectory> {
        let (ready, ship) = self.shop_state(req.target.as_ref());
        Ok(super::mock_shops::mock_directory(ready, ship))
    }

    fn shop_items(&self, req: ShopItemsRequest) -> CmdResult<ShopItems> {
        let (ready, ship) = self.shop_state(req.target.as_ref());
        Ok(super::mock_shops::mock_items(ready, ship, req.terminal))
    }

    fn shop_item_search(&self, req: ShopItemSearchRequest) -> CmdResult<ShopItemSearch> {
        let (ready, ship) = self.shop_state(req.target.as_ref());
        Ok(super::mock_shops::mock_item_search(
            ready,
            ship,
            &req.query,
            req.key.as_deref(),
        ))
    }

    /// The synthetic commodities of `mock_commodities` once the target's game data was read
    /// ("Read game data"); kiosk prices once "Fetch now" ran.
    fn commodity_list(&self, req: CommodityListRequest) -> CmdResult<CommodityDirectory> {
        let (prices, read) = self.shop_state(req.target.as_ref());
        let read = req.target.as_ref().map(|_| read);
        Ok(super::mock_commodities::mock_commodity_list(read, prices))
    }

    fn commodity_detail(&self, req: CommodityDetailRequest) -> CmdResult<CommodityInfo> {
        let (prices, read) = self.shop_state(req.target.as_ref());
        let read = req.target.as_ref().map(|_| read);
        Ok(super::mock_commodities::mock_commodity_detail(
            read, prices, &req.id,
        ))
    }

    /// The Mining tab over the same synthetic data, once the game data was read (with the
    /// mock's rock physics and mining lasers, as after "Read game data").
    fn mining_list(&self, req: MiningListRequest) -> CmdResult<MiningDirectory> {
        let (_, read) = self.shop_state(req.target.as_ref());
        let read = req.target.as_ref().map(|_| read);
        Ok(super::mock_commodities::mock_mining_list(read))
    }

    fn mining_detail(&self, req: MiningDetailRequest) -> CmdResult<MiningInfo> {
        let (_, read) = self.shop_state(req.target.as_ref());
        let read = req.target.as_ref().map(|_| read);
        Ok(super::mock_commodities::mock_mining_detail(read, &req.id))
    }

    fn mining_scan(&self, req: MiningScanRequest) -> CmdResult<MiningScan> {
        let (_, read) = self.shop_state(req.target.as_ref());
        let read = req.target.as_ref().map(|_| read);
        Ok(super::mock_commodities::mock_mining_scan(
            read,
            req.signature,
        ))
    }

    fn get_profile(&self, req: ChannelRef) -> CmdResult<Profile> {
        self.with_channel(&req, |c, _| Ok(c.profile.clone()))
    }

    fn preset_profile(&self, preset: Preset) -> CmdResult<Profile> {
        Ok(preset_profile(preset))
    }

    fn save_profile(&self, req: SaveProfileRequest) -> CmdResult<Profile> {
        self.with_channel(&req.target, |c, _| {
            c.profile = req.profile.clone();
            if matches!(c.summary.status, ApplyState::Applied) {
                mark_stale(&mut c.summary, "profile");
            }
            Ok(c.profile.clone())
        })
    }

    fn copy_profile(&self, req: CopyProfileRequest) -> CmdResult<Profile> {
        let p = self.get_profile(req.from)?;
        self.save_profile(SaveProfileRequest {
            target: req.to,
            profile: p,
        })
    }

    fn query_strings(&self, req: StringsQuery) -> CmdResult<StringsPage> {
        let (overrides, exact) = self.with_channel(&req.target, |c, _| {
            Ok((c.overrides.clone(), c.exact_groups))
        })?;
        let all = self.strings();
        let rows = all.iter().map(|r| match overrides.get(&r.key) {
            Some(v) => std::borrow::Cow::Owned(StringRow {
                result: v.clone(),
                source: StringSource::Edited,
                ..r.clone()
            }),
            None => std::borrow::Cow::Borrowed(r),
        });
        let meta = super::strings_query::GroupMeta {
            state: if exact {
                GroupState::Exact
            } else {
                GroupState::Approximate
            },
            manufacturers: MOCK_MANUFACTURERS
                .iter()
                .map(|(c, l)| (c.to_string(), l.to_string()))
                .collect(),
        };
        Ok(super::strings_query::run(
            rows,
            all.len() as u32,
            &req,
            &meta,
        ))
    }

    fn read_string_groups(&self, req: ChannelRef) -> CmdResult<GroupState> {
        self.with_channel(&req, |c, _| {
            c.exact_groups = true;
            Ok(GroupState::Exact)
        })
    }

    fn string_detail(&self, req: KeyRequest) -> CmdResult<StringDetail> {
        self.row_with_override(&req.target, &req.key)
    }

    fn set_override(&self, req: OverrideRequest) -> CmdResult<OverrideResult> {
        let d = self.row_with_override(&req.target, &req.key)?;
        if let Some((rule, msg)) = check_override(&d.row.original, &req.value) {
            return Ok(OverrideResult {
                accepted: false,
                rule: Some(rule),
                message: Some(msg),
                detail: Some(d),
            });
        }
        let key = d.row.key.clone();
        self.with_channel(&req.target, |c, _| {
            c.overrides.insert(key.clone(), req.value.clone());
            if matches!(c.summary.status, ApplyState::Applied) {
                mark_stale(&mut c.summary, "overrides");
            }
            Ok(())
        })?;
        Ok(OverrideResult {
            accepted: true,
            rule: None,
            message: None,
            detail: Some(self.row_with_override(&req.target, &key)?),
        })
    }

    fn reset_override(&self, req: KeyRequest) -> CmdResult<StringDetail> {
        let d = self.row_with_override(&req.target, &req.key)?;
        self.with_channel(&req.target, |c, _| {
            c.overrides.remove(&d.row.key);
            Ok(())
        })?;
        self.row_with_override(&req.target, &req.key)
    }

    fn list_overrides(&self, req: ChannelRef) -> CmdResult<Vec<OverrideEntry>> {
        let ov = self.with_channel(&req, |c, _| Ok(c.overrides.clone()))?;
        Ok(ov
            .into_iter()
            .map(|(key, value)| OverrideEntry {
                original: self
                    .strings()
                    .iter()
                    .find(|r| r.key == key)
                    .map(|r| r.original.clone())
                    .unwrap_or_default(),
                key,
                value,
            })
            .collect())
    }

    fn list_patches(&self, req: ChannelRef) -> CmdResult<Vec<PatchView>> {
        self.with_channel(&req, |c, s| Ok(channel_patches(c, &s.repos)))
    }

    fn patch_states(&self, req: ChannelRef) -> CmdResult<Vec<PatchView>> {
        self.list_patches(req)
    }

    fn set_patch_enabled(&self, req: PatchToggle) -> CmdResult<PatchView> {
        self.with_channel(&req.target, |c, s| {
            if let Some(v) = s.repos.find(&req.id) {
                match &req.option {
                    Some(o) => {
                        let Some(opt) = v.options.iter().find(|x| &x.id == o) else {
                            return Err(AppError::new(
                                ErrorCode::NotFound,
                                format!("Patch {} has no option {o}", req.id),
                            ));
                        };
                        let q = starorg_core::patch::option_qid(&v.id, o);
                        repos::switch(&mut c.profile, &q, opt.default, req.enabled);
                    }
                    None => repos::switch(&mut c.profile, &v.id, v.default_on, req.enabled),
                }
                return channel_patches(c, &s.repos)
                    .into_iter()
                    .find(|p| p.id == req.id)
                    .ok_or_else(|| {
                        AppError::new(ErrorCode::NotFound, format!("No patch {}", req.id))
                    });
            }
            let p = c
                .patches
                .iter_mut()
                .find(|p| p.id == req.id)
                .ok_or_else(|| {
                    AppError::new(ErrorCode::NotFound, format!("No patch {}", req.id))
                })?;
            p.enabled = req.enabled;
            // Repo qids hold a `/`; they keep their own switches.
            let repo_off: Vec<String> = c
                .profile
                .patches_disabled
                .iter()
                .filter(|x| x.contains('/'))
                .cloned()
                .collect();
            c.profile.patches_disabled = c
                .patches
                .iter()
                .filter(|p| !p.enabled)
                .map(|p| p.id.clone())
                .chain(repo_off)
                .collect();
            channel_patches(c, &s.repos)
                .into_iter()
                .find(|p| p.id == req.id)
                .ok_or_else(|| AppError::new(ErrorCode::NotFound, format!("No patch {}", req.id)))
        })
    }

    fn patch_detail(&self, req: PatchRef) -> CmdResult<PatchDetail> {
        self.with_channel(&req.target, |c, s| {
            let p = channel_patches(c, &s.repos)
                .into_iter()
                .find(|p| p.id == req.id)
                .ok_or_else(|| {
                    AppError::new(ErrorCode::NotFound, format!("No patch {}", req.id))
                })?;
            Ok(patch_detail(p))
        })
    }

    fn add_user_patch(&self, req: NewPatch) -> CmdResult<PatchView> {
        if req.title.trim().is_empty() || req.key.trim().is_empty() {
            return Err(AppError::new(
                ErrorCode::Invalid,
                "A patch needs a title and a key.",
            ));
        }
        if req.op == LocOp::Replace && req.find.as_deref().unwrap_or("").is_empty() {
            return Err(AppError::new(
                ErrorCode::Invalid,
                "Replace needs the text to find.",
            ));
        }
        let stock = self
            .strings()
            .iter()
            .find(|r| r.key.eq_ignore_ascii_case(req.key.trim()))
            .cloned();
        let state = match (&stock, req.op, req.find.as_deref()) {
            (None, _, _) => PatchState::Missing,
            (Some(r), LocOp::Replace, Some(f)) if r.original.matches(f).count() != 1 => {
                PatchState::TargetChanged
            }
            (Some(r), LocOp::Set, _) if r.original == req.value => PatchState::NotNeeded,
            _ => PatchState::Applies,
        };
        let slug: String = req
            .title
            .to_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect::<String>()
            .split('-')
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("-");
        let view = PatchView {
            id: format!("user-{slug}"),
            title: req.title.trim().into(),
            description: req.description.trim().into(),
            keys: 1,
            origin: PatchOrigin::User,
            state,
            enabled: true,
            repo: None,
            replaces_builtin: false,
            default_on: true,
            overridden_by: Vec::new(),
            options: Vec::new(),
        };
        let text = patch_toml(&view, &req);
        self.with_channel(&req.target, |c, s| {
            if c.patches.iter().any(|p| p.id == view.id) {
                return Err(AppError::new(
                    ErrorCode::Invalid,
                    format!(
                        "A patch with the id {} exists. Pick another title.",
                        view.id
                    ),
                ));
            }
            c.patches.push(view.clone());
            s.patch_files.retain(|(p, _)| p.id != view.id);
            s.patch_files.push((view.clone(), text));
            Ok(())
        })?;
        self.log(
            LogLevel::Info,
            None,
            Some(&req.target.channel),
            &format!("Added patch {}", view.title),
        );
        Ok(view)
    }

    fn import_user_patch(&self, req: ChannelRef) -> CmdResult<PatchView> {
        self.with_channel(&req, |c, s| {
            let have: BTreeSet<String> = c.patches.iter().map(|p| p.id.clone()).collect();
            let pick = s
                .patch_files
                .iter()
                .rev()
                .find(|(p, _)| !have.contains(&p.id))
                .map(|(p, _)| p.clone())
                .unwrap_or_else(|| PatchView {
                    id: "user-synthetic-sample".into(),
                    title: "Synthetic sample patch".into(),
                    description: "Imported from a .patch.toml file.".into(),
                    keys: 1,
                    origin: PatchOrigin::User,
                    state: PatchState::Applies,
                    enabled: true,
                    repo: None,
                    replaces_builtin: false,
                    default_on: true,
                    overridden_by: Vec::new(),
                    options: Vec::new(),
                });
            if have.contains(&pick.id) {
                return Err(AppError::new(
                    ErrorCode::Invalid,
                    format!("{} is already in the list.", pick.title),
                ));
            }
            c.patches.push(pick.clone());
            Ok(pick)
        })
    }

    fn export_user_patch(&self, req: PatchRef) -> CmdResult<PatchExport> {
        self.with_channel(&req.target, |c, s| {
            if s.repos.find(&req.id).is_some() {
                return Err(AppError::new(ErrorCode::Invalid, REPO_PATCH_REFUSED));
            }
            let p = c
                .patches
                .iter()
                .find(|p| p.id == req.id)
                .cloned()
                .ok_or_else(|| {
                    AppError::new(ErrorCode::NotFound, format!("No patch {}", req.id))
                })?;
            let text = s
                .patch_files
                .iter()
                .find(|(x, _)| x.id == p.id)
                .map(|(_, t)| t.clone())
                .unwrap_or_else(|| {
                    format!(
                        "schema = 1\nid = {:?}\ntitle = {:?}\ndescription = {:?}\n",
                        p.id, p.title, p.description
                    )
                });
            if !s.patch_files.iter().any(|(x, _)| x.id == p.id) {
                s.patch_files.push((p.clone(), text.clone()));
            }
            Ok(PatchExport {
                file_name: format!("{}.patch.toml", p.id),
                text,
            })
        })
    }

    fn delete_user_patch(&self, req: PatchRef) -> CmdResult<Vec<PatchView>> {
        self.with_channel(&req.target, |c, s| {
            if s.repos.find(&req.id).is_some() {
                return Err(AppError::new(ErrorCode::Invalid, REPO_PATCH_REFUSED));
            }
            let p = c
                .patches
                .iter()
                .find(|p| p.id == req.id)
                .cloned()
                .ok_or_else(|| {
                    AppError::new(ErrorCode::NotFound, format!("No patch {}", req.id))
                })?;
            if p.origin == PatchOrigin::BuiltIn {
                return Err(AppError::new(
                    ErrorCode::Invalid,
                    "Built-in patches can be switched off, not deleted.",
                ));
            }

            c.patches.retain(|x| x.id != req.id);
            c.profile.patches_disabled.retain(|x| x != &req.id);
            if !s.patch_files.iter().any(|(x, _)| x.id == p.id) {
                s.patch_files.push((p, String::new()));
            }
            Ok(channel_patches(c, &s.repos))
        })
    }

    fn list_patch_repos(&self) -> CmdResult<PatchReposView> {
        let s = self.lock();
        Ok(s.repos.view(s.settings.patch_repos.download))
    }

    fn set_patch_repo_enabled(&self, req: RepoEnableRequest) -> CmdResult<PatchReposView> {
        let mut s = self.lock();
        s.repos.set_enabled(&req.key, req.enabled)?;
        Ok(s.repos.view(s.settings.patch_repos.download))
    }

    fn check_patch_repos(&self, req: RepoCheckRequest) -> CmdResult<PatchReposView> {
        let mut s = self.lock();
        if s.settings.patch_repos.download {
            s.repos.check(req.key.as_deref());
        }
        Ok(s.repos.view(s.settings.patch_repos.download))
    }

    fn preview_patch_repo(&self, req: RepoUrlRequest) -> CmdResult<RepoReview> {
        let mut s = self.lock();
        if !s.settings.patch_repos.download {
            return Err(AppError::new(ErrorCode::NetworkOff, PATCH_REPOS_OFF));
        }
        s.repos.preview(&req.url, req.token.as_deref())
    }

    fn cancel_patch_repo_preview(&self, req: RepoKeyRequest) -> CmdResult<()> {
        self.lock().repos.cancel(&req.key);
        Ok(())
    }

    fn add_patch_repo(&self, req: RepoCommitRequest) -> CmdResult<PatchReposView> {
        let mut s = self.lock();
        s.repos.add(&req.key, &req.commit)?;
        Ok(s.repos.view(s.settings.patch_repos.download))
    }

    fn review_patch_repo(&self, req: RepoKeyRequest) -> CmdResult<RepoReview> {
        self.lock().repos.review(&req.key)
    }

    fn accept_patch_repo(&self, req: RepoCommitRequest) -> CmdResult<PatchReposView> {
        let mut s = self.lock();
        s.repos.accept(&req.key, &req.commit)?;
        Ok(s.repos.view(s.settings.patch_repos.download))
    }

    fn test_patch_repo_token(&self, req: RepoTokenRequest) -> CmdResult<String> {
        let s = self.lock();
        if !s.settings.patch_repos.download {
            return Err(AppError::new(ErrorCode::NetworkOff, PATCH_REPOS_OFF));
        }
        s.repos.test_token(&req.key, req.token.as_deref())
    }

    fn set_patch_repo_token(&self, req: RepoTokenRequest) -> CmdResult<PatchReposView> {
        let mut s = self.lock();
        s.repos.set_token(&req.key, req.token.as_deref())?;
        Ok(s.repos.view(s.settings.patch_repos.download))
    }

    fn remove_patch_repo(&self, req: RepoKeyRequest) -> CmdResult<PatchReposView> {
        let mut s = self.lock();
        s.repos.remove(&req.key)?;
        let prefix = format!("{}/", req.key);
        for c in s.channels.values_mut() {
            c.profile
                .patches_disabled
                .retain(|x| !x.starts_with(&prefix));
            c.profile
                .patches_enabled
                .retain(|x| !x.starts_with(&prefix));
        }
        Ok(s.repos.view(s.settings.patch_repos.download))
    }

    fn copy_patch_to_own(&self, req: PatchRef) -> CmdResult<PatchView> {
        self.with_channel(&req.target, |c, s| {
            let v = channel_patches(c, &s.repos)
                .into_iter()
                .find(|p| p.id == req.id)
                .ok_or_else(|| AppError::new(ErrorCode::NotFound, format!("No patch {}", req.id)))?;
            if v.origin != PatchOrigin::Repo {
                return Err(AppError::new(
                    ErrorCode::Invalid,
                    "Only patches from a repository are copied; this one can be edited or exported.",
                ));
            }
            let base = format!("user-{}", v.id.rsplit('/').next().unwrap_or(&v.id));
            let id = std::iter::once(base.clone())
                .chain((2..).map(|n| format!("{base}-{n}")))
                .find(|id| !c.patches.iter().any(|p| p.id == *id))
                .expect("an unused id");
            let copy = PatchView {
                id,
                title: format!("{} (copy)", v.title),
                origin: PatchOrigin::User,
                state: PatchState::Applies,
                enabled: true,
                repo: None,
                replaces_builtin: false,
                default_on: true,
                overridden_by: Vec::new(),
                ..v.clone()
            };
            c.patches.push(copy.clone());
            if v.replaces_builtin {
                if let Some(p) = c.patches.iter_mut().find(|p| p.id == v.id) {
                    p.enabled = false;
                }
                c.profile.patches_disabled.push(v.id.clone());
            } else {
                repos::switch(&mut c.profile, &v.id, v.default_on, false);
            }
            Ok(copy)
        })
    }

    fn activity(&self, limit: u32) -> CmdResult<Vec<LogEntry>> {
        self.mcp_to_log();
        self.relay_to_log();
        let s = self.lock();
        Ok(s.log.iter().rev().take(limit as usize).cloned().collect())
    }

    fn get_settings(&self) -> CmdResult<Settings> {
        Ok(self.lock().settings.clone())
    }

    fn save_settings(&self, req: Settings) -> CmdResult<Settings> {
        if !UI_SCALES.contains(&req.appearance.ui_scale) {
            return Err(AppError::new(
                ErrorCode::Invalid,
                "Pick one of the interface sizes.",
            ));
        }
        let maker_auto = req.appearance.maker_accent == MakerAccent::Auto;
        let saved = {
            let mut s = self.lock();
            // Tokens are per environment: switching signs out (the UI asks first).
            let env_changed = s.settings.starorg.environment != req.starorg.environment;
            s.settings = req;
            if !s.settings.network.starorg || env_changed {
                mock_sign_out(&mut s);
            }
            s.settings.clone()
        };
        // Once saved, as the real backend does after save_app_file: LAN view's word follows.
        self.telemetry.lan().set_maker_auto(maker_auto);
        Ok(saved)
    }

    fn list_characters(&self, req: ChannelRef) -> CmdResult<CharactersView> {
        self.with_channel(&req, |c, _| Ok(characters_view(c)))
    }

    fn set_active_character(&self, req: SetActiveCharacter) -> CmdResult<CharactersView> {
        self.with_channel(&req.target, |c, s| {
            if req.mode == CharacterMode::Manual
                && !req
                    .character
                    .as_deref()
                    .is_some_and(|id| CHARACTERS.iter().any(|x| x.0 == id))
            {
                return Err(AppError::new(
                    ErrorCode::Invalid,
                    "Pick one of the characters found in the logs.",
                ));
            }
            c.active.mode = req.mode;
            c.active.character = if req.mode == CharacterMode::Manual {
                req.character.clone()
            } else {
                None
            };
            // LIVE and HOTFIX share one setting, as they share the blueprints.
            for other in starorg_core::blueprints::store_channels(&req.target.channel) {
                if let Some(o) = s
                    .channels
                    .get_mut(&(req.target.install.clone(), other.clone()))
                {
                    o.active.mode = c.active.mode;
                    o.active.character = c.active.character.clone();
                }
            }
            Ok(characters_view(c))
        })
    }

    fn owned_blueprints(&self, req: CharacterRequest) -> CmdResult<Vec<OwnedBlueprint>> {
        self.with_channel(&req.target, |c, _| {
            Ok(c.owned.get(&req.character).cloned().unwrap_or_default())
        })
    }

    fn blueprint_finder(&self, req: BlueprintFinderRequest) -> CmdResult<BlueprintFinder> {
        use starorg_core::blueprints::{self as bp, finder};
        let s = self.lock();
        let names = s
            .installs
            .iter()
            .find(|(i, _)| i.id == req.install)
            .map(|(_, n)| n.clone())
            .ok_or_else(|| {
                AppError::new(ErrorCode::NotFound, format!("No install {}", req.install))
            })?;
        let mut inputs = Vec::new();
        for name in super::finder::pick(&names, &req.channels)? {
            let Some(c) = s.channels.get(&(req.install.clone(), name.clone())) else {
                continue;
            };
            let mut characters = bp::Characters::default();
            let mut sets = Vec::new();
            let to_set = |geid: Option<&str>, list: &[OwnedBlueprint]| {
                let mut set = bp::OwnedSet::new(geid);
                for b in list {
                    let mut e = bp::OwnedEntry {
                        name: b.name.clone(),
                        ids: Vec::new(),
                        ambiguous: b.ambiguous,
                        favorite: b.favorite,
                        sources: Vec::new(),
                    };
                    for k in &b.sources {
                        e.add_source(bp::Source {
                            kind: k.clone(),
                            time: b.acquired.clone(),
                            marked: None,
                            file: None,
                        });
                    }
                    set.entries.insert(bp::normalize(&b.name), e);
                }
                set
            };
            for (id, who, seen) in CHARACTERS {
                if c.forgotten.contains(*id) {
                    continue;
                }
                characters.seen(id, None, who, Some(seen));
                let mut set = to_set(
                    Some(id),
                    c.owned.get(*id).map(Vec::as_slice).unwrap_or_default(),
                );
                for (bp, n) in c.marked.get(*id).into_iter().flatten() {
                    set.mark(bp, n, NOW);
                }
                sets.push(set);
            }
            inputs.push(finder::ChannelInput {
                channel: name.clone(),
                catalog: super::mock_finder::catalog(name).map(std::sync::Arc::new),
                characters,
                sets,
                unattributed: Some(to_set(None, &super::mock_finder::unattributed(name))),
                unreadable: 0,
            });
        }
        Ok(super::finder::contract(
            finder::build(&inputs),
            &super::mock_finder::first_seen(),
        ))
    }

    fn import_smart_citizen(&self, req: ImportRequest) -> CmdResult<ImportReport> {
        let candidates = [
            "Synthetic Rifle Mk1",
            "Sample Armor Legs",
            "Sample Armor Arms",
            "Test Knife",
        ];
        self.with_channel(&req.target, |c, _| {
            let set = c.owned.entry(req.character.clone()).or_default();
            let known: Vec<String> = candidates
                .iter()
                .filter(|n| set.iter().any(|b| b.name == **n))
                .map(|s| s.to_string())
                .collect();
            let imported: Vec<String> = candidates
                .iter()
                .filter(|n| !known.iter().any(|k| k == *n))
                .map(|s| s.to_string())
                .collect();
            // A re-import with replace drops what an earlier import added and this one lacks.
            let removed: Vec<String> = if req.replace {
                set.iter()
                    .filter(|b| {
                        b.sources.iter().any(|s| s == "import:smart-citizen")
                            && !candidates.contains(&b.name.as_str())
                    })
                    .map(|b| b.name.clone())
                    .collect()
            } else {
                Vec::new()
            };
            if !req.dry_run {
                set.retain(|b| !removed.contains(&b.name));
                c.last_import = Some("owned-blueprints.json".into());
                let set = c.owned.entry(req.character.clone()).or_default();
                for n in &imported {
                    set.push(OwnedBlueprint {
                        name: n.clone(),
                        ambiguous: false,
                        favorite: false,
                        sources: vec!["import:smart-citizen".into()],
                        acquired: Some("2026-11-01T10:00:00Z".into()),
                    });
                }
            }
            Ok(ImportReport {
                file: "owned-blueprints.json".into(),
                exported_at: Some("2026-11-01T10:00:00Z".into()),
                dry_run: req.dry_run,
                total: 9,
                not_completed: 2,
                duplicates: 0,
                imported,
                known,
                unmatched: vec!["[H] Retired Sample Helmet".into()],
                empty_catalog: false,
                ambiguous: vec![AmbiguousName {
                    name: "Sample Undersuit".into(),
                    candidates: vec![
                        "Sample Undersuit (Grey)".into(),
                        "Sample Undersuit (Red)".into(),
                    ],
                }],
                removed,
                before_reset: None,
            })
        })
    }

    fn rescan_logs(&self, req: RescanRequest) -> CmdResult<RescanReport> {
        self.with_channel(&req.target, |c, _| {
            let characters = CHARACTERS
                .iter()
                .filter(|(id, _, _)| !c.forgotten.contains(*id))
                .map(|(id, name, _)| {
                    let set = c.owned.get(*id).map_or(&[][..], Vec::as_slice);
                    let removed: Vec<String> = if req.replace {
                        set.iter()
                            .filter(|b| b.sources.iter().all(|s| s != "log"))
                            .map(|b| b.name.clone())
                            .collect()
                    } else {
                        Vec::new()
                    };
                    CharacterChange {
                        id: Some((*id).into()),
                        name: (*name).into(),
                        before: set.len() as u32,
                        after: (set.len() - removed.len()) as u32,
                        added: Vec::new(),
                        removed,
                    }
                })
                .collect::<Vec<_>>();
            if !req.dry_run && req.replace {
                for set in c.owned.values_mut() {
                    set.retain(|b| b.sources.iter().any(|s| s == "log"));
                }
            }
            Ok(RescanReport {
                channel: c.summary.channel.clone(),
                dry_run: req.dry_run,
                replace: req.replace,
                files_read: 3,
                merged: 0,
                warnings: Vec::new(),
                replace_refused: None,
                characters,
            })
        })
    }

    fn forget_character(&self, req: CharacterRequest) -> CmdResult<CharactersView> {
        self.with_channel(&req.target, |c, _| {
            if !CHARACTERS.iter().any(|(id, _, _)| *id == req.character) {
                return Err(AppError::new(
                    ErrorCode::NotFound,
                    "No such character in the logs.",
                ));
            }
            c.owned.remove(&req.character);
            c.marked.remove(&req.character);
            c.forgotten.insert(req.character.clone());
            if c.active.character.as_deref() == Some(req.character.as_str())
                || c.active.resolved.as_deref() == Some(req.character.as_str())
            {
                c.active = ActiveCharacter {
                    mode: CharacterMode::Auto,
                    character: None,
                    resolved: CHARACTERS
                        .iter()
                        .map(|(id, _, _)| id.to_string())
                        .find(|id| !c.forgotten.contains(id)),
                    fallback_from: None,
                    larger: None,
                };
            }
            Ok(characters_view(c))
        })
    }

    fn reset_character(&self, req: ResetCharacterRequest) -> CmdResult<ResetReport> {
        self.with_channel(&req.target, |c, _| {
            let Some((_, name, _)) = CHARACTERS
                .iter()
                .find(|(id, _, _)| *id == req.character && !c.forgotten.contains(*id))
            else {
                return Err(AppError::new(
                    ErrorCode::NotFound,
                    "No such character in the logs.",
                ));
            };
            let at = match req.before.as_deref() {
                Some(t) => {
                    starorg_core::blueprints::repair::parse_reset_time(t).ok_or_else(|| {
                        AppError::new(ErrorCode::Invalid, "Give a date like 2026-05-01.")
                    })?
                }
                None => "2026-11-30T12:00:00Z".to_string(),
            };
            // The mock's entries carry no times: a reset takes them all.
            let mut removed: Vec<String> = c
                .owned
                .get(&req.character)
                .map(|set| set.iter().map(|b| b.name.clone()).collect())
                .unwrap_or_default();
            for n in c
                .marked
                .get(&req.character)
                .into_iter()
                .flat_map(|m| m.values())
            {
                if !removed.contains(n) {
                    removed.push(n.clone());
                }
            }
            if !req.dry_run {
                c.owned.remove(&req.character);
                c.marked.remove(&req.character);
            }
            Ok(ResetReport {
                channel: c.summary.channel.clone(),
                dry_run: req.dry_run,
                character: req.character.clone(),
                name: (*name).into(),
                at,
                before: removed.len() as u32,
                after: 0,
                removed,
            })
        })
    }

    fn set_blueprint_owned(
        &self,
        req: SetBlueprintOwnedRequest,
    ) -> CmdResult<SetBlueprintOwnedResult> {
        self.with_channel(&req.target, |c, _| {
            let Some((_, who, _)) = CHARACTERS
                .iter()
                .find(|(id, _, _)| *id == req.character && !c.forgotten.contains(*id))
            else {
                return Err(AppError::new(ErrorCode::NotFound, "no such character"));
            };
            let channel = c.summary.channel.clone();
            let build = super::mock_finder::catalog(&channel).ok_or_else(|| {
                AppError::new(
                    ErrorCode::NotFound,
                    format!("The blueprints of {channel} are not read yet."),
                )
            })?;
            let item = build
                .iter()
                .find(|i| {
                    i.id.eq_ignore_ascii_case(&req.blueprint)
                        || i.record.eq_ignore_ascii_case(&req.blueprint)
                })
                .ok_or_else(|| {
                    AppError::new(
                        ErrorCode::NotFound,
                        format!("This blueprint is not in {channel}'s build."),
                    )
                })?;
            let key = item.id.to_ascii_lowercase();
            let marks = c.marked.entry(req.character.clone()).or_default();
            let changed = if req.owned {
                marks.insert(key, item.name.clone()).is_none()
            } else {
                marks.remove(&key).is_some()
            };
            let owned = req.owned
                || c.owned
                    .get(&req.character)
                    .is_some_and(|l| l.iter().any(|b| b.name == item.name && !b.ambiguous));
            Ok(SetBlueprintOwnedResult {
                channel,
                character: req.character.clone(),
                character_name: (*who).into(),
                name: item.name.clone(),
                owned,
                changed,
            })
        })
    }

    fn fleet_view(&self, req: FleetViewRequest) -> CmdResult<FleetView> {
        self.with_channel(&req.target, |c, s| Ok(mock_fleet_view(c, s)))
    }

    fn fleet_import(&self, req: FleetImportRequest) -> CmdResult<FleetImportReport> {
        use starorg_core::fleet::import;
        let (file, text) = match &req.source {
            FleetSource::Text { text } => (None, text.clone()),
            FleetSource::File | FleetSource::Last => (
                Some("synthetic-fleet.json".to_string()),
                MOCK_FLEET_FILE.to_string(),
            ),
            FleetSource::StarOrg => {
                self.starorg_guild()?;
                if !self.lock().settings.starorg.pull_fleet {
                    return Err(sync_off("Pull fleet/hangar"));
                }
                (
                    Some("StarOrg Tools hangar".to_string()),
                    MOCK_FLEET_FILE.to_string(),
                )
            }
        };
        let parsed = super::fleet::parse(text.as_bytes())?;
        let out = self.with_channel(&req.target, |_, s| {
            let cat = mock_catalog();
            let mut out = import::run(&parsed, &cat, &s.fleet, req.merge);
            super::fleet::check_prune(&req, &out)?;
            let mut appended = 0;
            let mut removed = None;
            if req.dry_run {
                if req.prune {
                    let mut list = s.ship_names.clone();
                    removed = Some(super::fleet::prune_order(&mut list, &out, &cat));
                }
            } else {
                out.fleet.imported_at = Some(NOW.into());
                s.fleet = out.fleet.clone();
                if req.prune {
                    removed = Some(super::fleet::prune_order(&mut s.ship_names, &out, &cat));
                }
                appended = s.ship_names.append(&out.added);
            }
            Ok(super::fleet::report(
                &out,
                file.clone(),
                req.dry_run,
                appended,
                removed,
            ))
        })?;
        self.log(
            LogLevel::Info,
            Some(JobKind::Import),
            Some(&req.target.channel),
            &format!(
                "Fleet import{}: {} hulls, {} unmatched, {} ambiguous",
                if req.dry_run { " (dry run)" } else { "" },
                out.hulls.len(),
                out.unmatched.len(),
                out.ambiguous.len()
            ),
        );
        Ok(out)
    }

    fn fleet_match(&self, req: FleetMatchRequest) -> CmdResult<FleetView> {
        self.with_channel(&req.target, |c, s| {
            let cat = mock_catalog();
            let target = super::fleet::match_target(&cat, req.hull.as_deref())?;
            let added = starorg_core::fleet::import::hand_match(&mut s.fleet, &req.name, target);
            s.ship_names.append(added.as_slice());
            Ok(mock_fleet_view(c, s))
        })
    }

    fn save_ship_names(&self, req: SaveShipNamesRequest) -> CmdResult<FleetView> {
        use starorg_core::fleet::store::{Scope, set_channel};
        let new = super::fleet::to_core(&req.settings)?;
        self.with_channel(&req.target, |c, s| {
            let scope = super::fleet::core_scope(req.scope);
            if scope == Scope::Shared {
                s.ship_names.merge_from(&new);
            }
            set_channel(&mut c.names_profile, scope, Some(&new));
            Ok(mock_fleet_view(c, s))
        })
    }

    fn fleet_clear(&self, req: ChannelRef) -> CmdResult<FleetView> {
        self.with_channel(&req, |c, s| {
            s.fleet.hulls.clear();
            s.fleet.pending.clear();
            s.fleet.imported_at = None;
            s.fleet.format = None;
            Ok(mock_fleet_view(c, s))
        })
    }

    fn starorg_status(&self, channel: String) -> CmdResult<StarOrgStatus> {
        let mut s = self.lock();
        starorg_view(&mut s, &channel);
        Ok(s.starorg.clone())
    }

    fn starorg_login(&self, channel: String) -> CmdResult<StarOrgStatus> {
        let mut s = self.lock();
        if !s.settings.network.starorg {
            return Err(AppError::new(
                ErrorCode::NetworkOff,
                "Turn on \"Connect StarOrg Tools\" under Settings > Online and privacy first.",
            ));
        }
        s.starorg.connected = true;
        s.starorg.expired = false;
        s.starorg.user = Some("pilot_a_discord".into());
        s.starorg.guilds = mock_guilds();
        s.starorg.guild = Some("Synthetic Org".into());
        s.starorg.guild_id = Some("100000000000000001".into());
        s.starorg.expires = Some("2027-02-12T21:30:05Z".into());
        s.starorg.token_store = Some(TokenStoreKind::Keyring);
        starorg_view(&mut s, &channel);
        Ok(s.starorg.clone())
    }

    fn starorg_cancel_login(&self) -> CmdResult<()> {
        Ok(())
    }

    fn starorg_logout(&self, channel: String) -> CmdResult<StarOrgStatus> {
        let mut s = self.lock();
        mock_sign_out(&mut s);
        starorg_view(&mut s, &channel);
        Ok(s.starorg.clone())
    }

    fn set_starorg_guild(&self, req: StarOrgGuildRequest) -> CmdResult<StarOrgStatus> {
        let mut s = self.lock();
        let Some(g) = s.starorg.guilds.iter().find(|g| g.id == req.guild).cloned() else {
            return Err(AppError::new(
                ErrorCode::Invalid,
                "Pick one of your orgs on StarOrg Tools.",
            ));
        };
        s.starorg.guild = Some(g.name);
        s.starorg.guild_id = Some(g.id);
        starorg_view(&mut s, &req.channel);
        Ok(s.starorg.clone())
    }

    fn set_sync_characters(&self, req: SyncCharactersRequest) -> CmdResult<StarOrgStatus> {
        let mut s = self.lock();
        starorg_view(&mut s, &req.channel);
        for c in &mut s.starorg.sync_characters {
            c.ticked = req.ticked.contains(&c.id);
        }
        // An empty tick list is a real choice; keep it from being read as "default: all".
        if req.ticked.is_empty() {
            s.starorg.push_count = 0;
            return Ok(s.starorg.clone());
        }
        starorg_view(&mut s, &req.channel);
        Ok(s.starorg.clone())
    }

    fn starorg_pull(&self, req: StarOrgPullRequest) -> CmdResult<SyncReport> {
        live_only(&req.channel)?;
        let guild = self.starorg_guild()?;
        if !self.lock().settings.starorg.pull_blueprints {
            return Err(sync_off("Pull owned blueprints"));
        }
        let ch = ChannelRef {
            install: INSTALL_ID.into(),
            channel: req.channel.clone(),
        };
        if !CHARACTERS.iter().any(|c| c.0 == req.character) {
            return Err(AppError::new(
                ErrorCode::Invalid,
                "Pick one of the characters found in the logs.",
            ));
        }
        let remote = [
            "Synthetic Rifle Mk1",
            "Sample Medical Gun",
            "Test Multitool",
        ];
        let (added, already) = self.with_channel(&ch, |c, _| {
            let set = c.owned.entry(req.character.clone()).or_default();
            let mut added = Vec::new();
            let mut already = 0;
            for n in remote {
                if set.iter().any(|b| b.name == n) {
                    already += 1;
                } else {
                    added.push(n.to_string());
                    set.push(OwnedBlueprint {
                        name: n.into(),
                        ambiguous: false,
                        favorite: false,
                        sources: vec![format!("starorg:{guild}")],
                        acquired: Some(NOW.into()),
                    });
                }
            }
            Ok((added, already))
        })?;
        let mut s = self.lock();
        s.starorg.last_sync = Some(NOW.into());
        drop(s);
        self.log(
            LogLevel::Info,
            Some(JobKind::Sync),
            Some(&req.channel),
            &format!(
                "Pulled from StarOrg ({guild}): {} added, {already} already known",
                added.len()
            ),
        );
        Ok(SyncReport {
            direction: SyncDirection::Pull,
            channel: req.channel,
            guild: Some(guild),
            character: Some(req.character),
            added,
            already,
            unmatched: vec!["Retired Sample Visor".into()],
            sent: 0,
            time: NOW.into(),
        })
    }

    fn starorg_push(&self, channel: String) -> CmdResult<SyncReport> {
        live_only(&channel)?;
        let guild = self.starorg_guild()?;
        if !self.lock().settings.starorg.push_blueprints {
            return Err(sync_off("Push owned blueprints"));
        }
        let mut s = self.lock();
        starorg_view(&mut s, &channel);
        let sent = s.starorg.push_count;
        s.starorg.last_sync = Some(NOW.into());
        drop(s);
        self.log(
            LogLevel::Info,
            Some(JobKind::Sync),
            Some(&channel),
            &format!("Pushed {sent} owned blueprints to StarOrg ({guild})"),
        );
        Ok(SyncReport {
            direction: SyncDirection::Push,
            channel,
            guild: Some(guild),
            character: None,
            added: Vec::new(),
            already: 0,
            unmatched: Vec::new(),
            sent,
            time: NOW.into(),
        })
    }

    fn starorg_sync(&self, channel: String) -> CmdResult<SyncRun> {
        live_only(&channel)?;
        self.starorg_guild()?;
        let p = self.lock().settings.starorg.clone();
        if !(p.push_blueprints || p.pull_blueprints || p.pull_fleet) {
            return Err(AppError::new(
                ErrorCode::Invalid,
                "Nothing to sync: turn on a StarOrg switch under Settings > Online and privacy > StarOrg Tools > What to sync.",
            ));
        }
        let mut reports = Vec::new();
        let mut skipped = Vec::new();
        if p.pull_blueprints {
            let who = self
                .list_characters(ChannelRef {
                    install: INSTALL_ID.into(),
                    channel: channel.clone(),
                })
                .ok()
                .and_then(|v| v.active.resolved);
            match who {
                Some(c) => match self.starorg_pull(StarOrgPullRequest {
                    channel: channel.clone(),
                    character: c,
                }) {
                    Ok(r) => reports.push(r),
                    Err(e) => skipped.push(format!("Pull: {}", e.message)),
                },
                None => skipped.push("Pull: no character found in the logs yet".into()),
            }
        }
        if p.push_blueprints {
            match self.starorg_push(channel.clone()) {
                Ok(r) => reports.push(r),
                Err(e) => skipped.push(format!("Push: {}", e.message)),
            }
        }
        let fleet = if p.pull_fleet {
            match self.fleet_import(FleetImportRequest {
                target: ChannelRef {
                    install: INSTALL_ID.into(),
                    channel: channel.clone(),
                },
                source: FleetSource::StarOrg,
                dry_run: false,
                merge: true,
                prune: false,
            }) {
                Ok(r) => Some(r),
                Err(e) => {
                    skipped.push(format!("Fleet: {}", e.message));
                    None
                }
            }
        } else {
            None
        };
        Ok(SyncRun {
            channel,
            reports,
            fleet,
            skipped,
            time: NOW.into(),
        })
    }

    fn hooks_status(&self) -> CmdResult<HooksStatus> {
        Ok(self.lock().hooks.clone())
    }

    fn hooks_install(&self) -> CmdResult<HooksStatus> {
        let mut s = self.lock();
        if !s.hooks.supported {
            return Err(AppError::new(
                ErrorCode::Invalid,
                "Launch hooks are for the LUG Helper on Linux.",
            ));
        }
        for h in &mut s.hooks.scripts {
            if h.path.is_none() {
                h.path = Some(format!(
                    "/home/pilot/Games/star-citizen/sc-{}.sh",
                    serde_plain(&h.kind)
                ));
            }
            h.status = HookState::Current;
        }
        let out = s.hooks.clone();
        drop(s);
        self.log(
            LogLevel::Info,
            Some(JobKind::Hook),
            None,
            "Installed the launch hook block in sc-prelaunch.sh and sc-postexit.sh",
        );
        Ok(out)
    }

    fn hooks_uninstall(&self) -> CmdResult<HooksStatus> {
        let mut s = self.lock();
        for h in &mut s.hooks.scripts {
            h.status = HookState::Absent;
        }
        let out = s.hooks.clone();
        drop(s);
        self.log(
            LogLevel::Info,
            Some(JobKind::Hook),
            None,
            "Removed the launch hook block; the rest of each script is unchanged",
        );
        Ok(out)
    }

    fn doctor(&self) -> CmdResult<DoctorReport> {
        let chk = |level, label: &str, detail: Option<&str>| DoctorCheck {
            level,
            label: label.into(),
            detail: detail.map(str::to_string),
        };
        Ok(DoctorReport {
            sections: vec![
                DoctorSection {
                    title: "Installs".into(),
                    checks: vec![
                        chk(
                            CheckLevel::Ok,
                            "Install found by LUG Helper config",
                            Some(ROOT),
                        ),
                        chk(
                            CheckLevel::Info,
                            "Second install found by Lutris game entry",
                            Some(ALT_ROOT),
                        ),
                    ],
                },
                DoctorSection {
                    title: "Paths".into(),
                    checks: vec![
                        chk(
                            CheckLevel::Ok,
                            "LIVE/Data/Localization/english is writable",
                            None,
                        ),
                        chk(
                            CheckLevel::Info,
                            "LIVE/USER.cfg is a symlink",
                            Some("-> /home/pilot/Games/star-citizen/shared/USER.cfg"),
                        ),
                    ],
                },
                DoctorSection {
                    title: "Other tools".into(),
                    checks: vec![
                        chk(
                            CheckLevel::Warn,
                            "Smart Citizen stamp in LIVE global.ini",
                            Some("Frontend_PU_Version"),
                        ),
                        chk(
                            CheckLevel::Warn,
                            "Empty Data/languages.ini (0 bytes)",
                            Some("Use the launcher's Verify files to restore it."),
                        ),
                    ],
                },
                DoctorSection {
                    title: "Graphics".into(),
                    checks: vec![chk(
                        CheckLevel::Info,
                        "NVIDIA on Wayland (KDE): explicit sync disabled for the window",
                        None,
                    )],
                },
            ],
        })
    }

    fn export_diagnostics(&self) -> CmdResult<Diagnostics> {
        let mut text = String::from("StarOrg Codex diagnostics\n\n");
        for sec in self.doctor()?.sections {
            text.push_str(&format!("## {}\n", sec.title));
            for c in sec.checks {
                text.push_str(&format!("[{}] {}", serde_plain(&c.level), c.label));
                if let Some(d) = c.detail {
                    text.push_str(&format!(" ({d})"));
                }
                text.push('\n');
            }
            text.push('\n');
        }
        text.push_str(&crate::plugins::diagnostics_section(self.plugins.host()));
        text.push_str(&crate::devices::diagnostics_section(self));
        text.push_str("## Recent log\n");
        let s = self.lock();
        for e in s.log.iter().rev().take(50) {
            text.push_str(&format!(
                "{} {} {}\n",
                e.time,
                serde_plain(&e.level),
                crate::pluginlink::for_report(&e.message)
            ));
        }
        text.push_str(&format!(
            "\n## Characters\n{} (geid {}) active on LIVE\nStarOrg user: {}\n",
            CHARACTERS[0].1,
            CHARACTERS[0].0,
            s.starorg.user.as_deref().unwrap_or("not signed in")
        ));
        drop(s);
        let (text, redacted) = redact(&text);
        Ok(Diagnostics {
            file_name: "starorg-codex-diagnostics-20261114-213005.txt".into(),
            text,
            redacted,
        })
    }

    fn save_diagnostics(&self) -> CmdResult<Option<String>> {
        let d = self.export_diagnostics()?;
        self.log(LogLevel::Info, None, None, "Saved diagnostics");
        Ok(Some(format!("~/{}", d.file_name)))
    }

    fn update_status(&self) -> CmdResult<UpdateStatus> {
        self.update.status(self.updates_on())
    }

    fn check_for_updates(&self, req: UpdateCheckRequest) -> CmdResult<UpdateStatus> {
        self.update.check(self.updates_on(), req.force)
    }

    fn set_update_prefs(&self, req: UpdatePrefs) -> CmdResult<UpdateStatus> {
        self.update.set_prefs(self.updates_on(), req)
    }

    fn skip_update(&self, version: String) -> CmdResult<UpdateStatus> {
        self.update.skip(self.updates_on(), version)
    }

    fn open_release_page(&self) -> CmdResult<()> {
        self.update.open_release_page()
    }

    // No browser here: the activity log records the click instead.
    fn open_link(&self, link: ExternalLink) -> CmdResult<()> {
        if link.url().is_empty() {
            return Err(AppError::new(
                ErrorCode::Invalid,
                "This link has no address in this version.",
            ));
        }
        self.log(
            LogLevel::Info,
            None,
            None,
            &format!("Opened the {} link ({})", link.label(), link.url()),
        );
        Ok(())
    }

    /// Once the channel's game data was read: LIVE compares with the older LIVE build, every
    /// other channel has no earlier build. Made-up ships and blueprints.
    fn patch_news(&self, req: ChannelRef) -> CmdResult<PatchNews> {
        let (_, read) = self.shop_state(Some(&req));
        let build = {
            let s = self.lock();
            s.channels
                .get(&(req.install.clone(), req.channel.clone()))
                .filter(|c| c.summary.set_up)
                .and_then(|c| c.summary.build.version.clone())
        };
        let Some(build) = build.filter(|_| read) else {
            return Ok(PatchNews::not_read());
        };
        if req.channel != "LIVE" {
            return Ok(PatchNews::of(&build, None));
        }
        Ok(PatchNews::of(&build, Some(mock_patch_report(&build))))
    }

    /// The mock screens' own synthetic ships, missions, blueprints and items.
    fn palette_search(&self, req: PaletteSearchRequest) -> CmdResult<PaletteSearch> {
        use starorg_core::model::{GameData, ItemName};
        use starorg_core::palette::PaletteIndex;
        let (game_data, records) = {
            let s = self.lock();
            let c = req
                .target
                .as_ref()
                .and_then(|t| s.channels.get(&(t.install.clone(), t.channel.clone())));
            let state = match c {
                Some(c) if c.summary.set_up => PaletteDataState::Ready,
                _ => PaletteDataState::NotSetUp,
            };
            (state, s.settings.advanced.developer_mode)
        };
        let limit = req.limit as usize;
        let mut groups = Vec::new();
        if let (PaletteDataState::Ready, Some(t)) = (game_data, &req.target) {
            let gd = GameData {
                item_names: (0..super::mock_dev::CATALOGUE.len())
                    .map(|n| ItemName {
                        class: super::mock_dev::catalogue_name(n),
                        name: String::new(),
                        desc: None,
                        kind: super::mock_dev::CATALOGUE[n].1.into(),
                    })
                    .collect(),
                ..GameData::default()
            };
            let stock = starorg_core::ini::StockIni::parse(Vec::new());
            let blueprints = super::mock_finder::catalog(&t.channel).unwrap_or_default();
            groups = PaletteIndex::build(&gd, &stock, &mock_catalog().hulls, &blueprints, records)
                .search(&req.query, limit);
            // The mock Explorer's record names have no type in front.
            for h in groups.iter_mut().flat_map(|g| &mut g.hits) {
                if let HitTarget::Record { name } = &mut h.target {
                    *name = starorg_core::model::short_name(name).to_string();
                }
            }
        }
        let shops = self.shop_item_search(ShopItemSearchRequest {
            target: req.target.clone(),
            query: req.query.clone(),
            key: None,
        })?;
        let loot = self.loot_list(LootListRequest {
            target: req.target,
            view: LootView::Items,
        })?;
        Ok(palette_result(
            game_data, groups, shops, &loot, &req.query, limit,
        ))
    }

    /// The synthetic loot items' pages, once the channel's game data was read.
    fn lab_item(&self, req: LabItemRequest) -> CmdResult<Option<LabTarget>> {
        let (_, read) = self.shop_state(Some(&req.target));
        Ok(
            (read && starorg_core::lab::channel(&req.target.channel).is_some())
                .then(|| super::mock_loot::mock_lab_item(&req.record))
                .flatten(),
        )
    }

    fn open_lab(&self, req: LabRequest) -> CmdResult<()> {
        let url = req.checked_url()?;
        self.log(
            LogLevel::Info,
            None,
            None,
            &format!("Opened StarOrg Lab ({url})"),
        );
        Ok(())
    }

    fn install_update(&self) -> CmdResult<UpdateStatus> {
        self.update.install(self.updates_on())
    }

    fn mcp_status(&self) -> CmdResult<McpStatus> {
        self.mcp_to_log();
        Ok(self.with_design_drafts(self.mcp.status()))
    }

    fn set_mcp_design_drafts(&self, req: McpToggle) -> CmdResult<McpStatus> {
        self.mcp_design_drafts
            .store(req.enabled, std::sync::atomic::Ordering::SeqCst);
        self.mcp_status()
    }

    /// A real loopback server with no game data: every data tool answers with an error.
    fn set_mcp_enabled(&self, req: McpToggle) -> CmdResult<McpStatus> {
        let st = if req.enabled {
            self.mcp.enable(|| {
                Ok(starorg_mcp::store::StoreConfig {
                    channels: vec![],
                    default_channel: None,
                    cache_dir: std::env::temp_dir().join("starorg-codex-mock-mcp"),
                    uex_dir: None,
                    our_outputs: vec![],
                    extractor: std::sync::Arc::new(NoGameData),
                    cache_cap: None,
                    prebuilt: None,
                    serve_dumps: true,
                    published: None,
                    uex_api: None,
                    wiki_api: None,
                    designs: None,
                })
            })
        } else {
            self.mcp.disable()
        };
        self.mcp_to_log();
        // The Plugins list's row follows (a no-op on the host's own thread).
        self.plugins.host().refresh();
        Ok(self.with_design_drafts(st))
    }

    fn mcp_switch(&self) -> crate::mcp::McpSwitch {
        self.mcp.switch()
    }

    fn memory_status(&self) -> CmdResult<MemoryStatus> {
        let gb = *self.memory_gb.lock().unwrap_or_else(|p| p.into_inner());
        Ok(MemoryStatus::build(gb, MOCK_RAM, MemoryEnforcement::Rlimit))
    }

    fn set_memory_limit(&self, req: MemoryLimitRequest) -> CmdResult<MemoryStatus> {
        let b = starorg_core::memlimit::bounds(MOCK_RAM.total);
        let gb = req.gb.map(|g| b.clamp(g));
        *self.memory_gb.lock().unwrap_or_else(|p| p.into_inner()) = gb;
        self.log(
            LogLevel::Info,
            Some(JobKind::Dev),
            None,
            &match gb {
                Some(g) => format!("Memory limit for Developer mode and MCP workers: {g} GB"),
                None => format!("Memory limit back to the default ({} GB)", b.default_gb),
            },
        );
        self.memory_status()
    }

    fn storage_status(&self) -> CmdResult<StorageStatus> {
        Ok(self.storage_view())
    }

    fn storage_measure(&self) -> CmdResult<StorageStatus> {
        Ok(self.storage_view())
    }

    fn storage_clear_assets(&self) -> CmdResult<StorageStatus> {
        super::assets::AssetBackend::asset_cache_clear(self)?;
        Ok(self.storage_view())
    }

    fn storage_old_caches(&self) -> CmdResult<OldCaches> {
        let rows = if self.lock().old_caches_cleaned {
            Vec::new()
        } else {
            mock_old_caches()
        };
        Ok(OldCaches {
            bytes: rows.iter().map(|r| r.bytes).sum(),
            rows,
            installs_known: true,
        })
    }

    fn storage_clean_old_caches(&self, req: CleanOldCachesRequest) -> CmdResult<OldCachesCleaned> {
        let old = self.storage_old_caches()?;
        let (gone, left): (Vec<OldCacheRow>, Vec<OldCacheRow>) =
            old.rows.into_iter().partition(|r| {
                req.folders
                    .iter()
                    .any(|f| f.channel == r.channel && f.folder == r.folder)
            });
        let not_old = req
            .folders
            .iter()
            .filter(|f| {
                !gone
                    .iter()
                    .any(|r| f.channel == r.channel && f.folder == r.folder)
            })
            .count();
        // Like the real backend: what was not confirmed stays (the mock then lists nothing).
        self.lock().old_caches_cleaned = true;
        let bytes: u64 = gone.iter().map(|r| r.bytes).sum();
        self.log(
            LogLevel::Info,
            None,
            None,
            &if gone.is_empty() {
                "Clean up old game data caches: nothing to remove".to_string()
            } else {
                format!(
                    "Clean up old game data caches: removed {} folder(s), {:.1} MB",
                    gone.len(),
                    bytes as f64 / (1024.0 * 1024.0)
                )
            },
        );
        Ok(OldCachesCleaned {
            removed: gone.len() as u32,
            bytes,
            skipped: 0,
            unconfirmed: left.len() as u32,
            not_old: not_old as u32,
            storage: self.storage_view(),
        })
    }

    fn window_settings(&self) -> CmdResult<WindowSettings> {
        let p = *self.window.lock().unwrap_or_else(|p| p.into_inner());
        Ok(WindowSettings::of(p, self.tray.available()))
    }

    fn set_window_settings(&self, req: WindowSettingsRequest) -> CmdResult<WindowSettings> {
        let p = req.prefs();
        *self.window.lock().unwrap_or_else(|p| p.into_inner()) = p;
        Ok(WindowSettings::of(p, self.tray.apply(p)))
    }

    fn autostart_status(&self) -> CmdResult<AutostartStatus> {
        let on = self.autostart.load(std::sync::atomic::Ordering::SeqCst);
        let this = "/home/pilot/Apps/StarOrg-Codex.AppImage".to_string();
        Ok(AutostartStatus {
            available: true,
            reason: None,
            state: if on {
                AutostartState::On
            } else {
                AutostartState::Off
            },
            command: on.then(|| this.clone()),
            this: Some(this),
        })
    }

    fn set_autostart(&self, req: AutostartRequest) -> CmdResult<AutostartStatus> {
        self.autostart
            .store(req.on, std::sync::atomic::Ordering::SeqCst);
        self.autostart_status()
    }
}

impl MockBackend {
    /// Where the app puts its tray icon host when the mock runs the window.
    pub fn tray_slot(&self) -> crate::tray::TraySlot {
        self.tray.clone()
    }
}

/// Fixed sizes of the mock's areas (about the dev machine's after compression; see
/// docs/user-guide.md#storage): game data of 3 channels, 2 WHERE TO GET builds, UEX files,
/// no temp folders, one live telemetry schema, 5 backups of 3 channels.
pub const MOCK_STORAGE: [(starorg_core::storage::Area, &str, u64, u64); 6] = {
    use starorg_core::storage::Area;
    [
        (Area::GameData, "/synthetic/cache", 11_400_000, 12),
        (Area::WhereToGet, "/synthetic/cache/mcp", 72_000_000, 46),
        (Area::Uex, "/synthetic/cache/mcp/uex", 7_300_000, 3),
        (Area::Temporary, "/synthetic/cache/work", 0, 0),
        (Area::Telemetry, "/synthetic/cache/telemetry", 184_000, 1),
        (Area::Backups, "/synthetic/data/channels", 37_800_000, 30),
    ]
};

impl MockBackend {
    fn storage_view(&self) -> StorageStatus {
        use starorg_core::assetcache::Usage;
        use starorg_core::storage::{Area, AreaUsage, Report};
        let (assets, custom) = {
            let s = self.asset_state();
            let u = Usage {
                bytes: s.cached.iter().map(|c| c.1).sum(),
                files: s.cached.len() as u64,
            };
            (u, s.custom_dir)
        };
        let mut areas: Vec<AreaUsage> = MOCK_STORAGE
            .iter()
            .map(|(area, path, bytes, files)| AreaUsage {
                area: *area,
                path: path.into(),
                usage: Usage {
                    bytes: *bytes,
                    files: *files,
                },
            })
            .collect();
        // The mock's telemetry recordings are a list in memory (mock_telemetry.rs).
        let recs = self.telemetry.recordings();
        areas.insert(
            areas.len() - 1,
            AreaUsage {
                area: Area::TelemetryRecordings,
                path: super::mock_telemetry::RECORDINGS_DIR.into(),
                usage: Usage {
                    bytes: recs.iter().map(|r| r.bytes).sum(),
                    files: recs.len() as u64,
                },
            },
        );
        let (bytes, files) = self.telemetry.sessions_usage();
        areas.insert(
            areas.len() - 1,
            AreaUsage {
                area: Area::TelemetrySessions,
                path: super::mock_telemetry::SESSIONS_DIR.into(),
                usage: Usage { bytes, files },
            },
        );
        let (bytes, files) = self.telemetry.missions_usage();
        areas.insert(
            areas.len() - 1,
            AreaUsage {
                area: Area::TelemetryMissions,
                path: super::mock_telemetry::MISSIONS_DIR.into(),
                usage: Usage { bytes, files },
            },
        );
        let (bytes, files) = self.mock_sounds_usage();
        areas.insert(
            areas.len() - 1,
            AreaUsage {
                area: Area::TelemetrySounds,
                path: super::mock_telemetry::SOUNDS_DIR.into(),
                usage: Usage { bytes, files },
            },
        );
        let (bytes, files) = self.trade_log.usage();
        areas.insert(
            areas.len() - 1,
            AreaUsage {
                area: Area::TradeLog,
                path: super::mock_trade_log::DIR.into(),
                usage: Usage { bytes, files },
            },
        );
        areas.insert(
            3,
            AreaUsage {
                area: Area::AssetExports,
                path: if custom {
                    super::mock_assets::CACHE_OTHER
                } else {
                    super::mock_assets::CACHE_DEFAULT
                }
                .into(),
                usage: assets,
            },
        );
        let in_cache: u64 = areas
            .iter()
            .filter(|a| {
                !matches!(
                    a.area,
                    Area::Backups
                        | Area::TelemetryRecordings
                        | Area::TelemetrySessions
                        | Area::TelemetryMissions
                        | Area::TelemetrySounds
                        | Area::TradeLog
                ) && (a.area != Area::AssetExports || !custom)
            })
            .map(|a| a.usage.bytes)
            .sum();
        let files: u64 = areas
            .iter()
            .filter(|a| {
                !matches!(
                    a.area,
                    Area::Backups
                        | Area::TelemetryRecordings
                        | Area::TelemetrySessions
                        | Area::TelemetryMissions
                        | Area::TelemetrySounds
                        | Area::TradeLog
                ) && (a.area != Area::AssetExports || !custom)
            })
            .map(|a| a.usage.files)
            .sum();
        let r = Report {
            cache_path: "/synthetic/cache".into(),
            cache: Usage {
                bytes: in_cache,
                files,
            },
            areas,
        };
        StorageStatus::build(
            &r,
            starorg_core::storage::DEFAULT_CAP,
            super::mock_assets::CACHE_MAX,
            !custom,
            None,
        )
    }
}

/// The mock has no archive to extract from.
struct NoGameData;

impl starorg_mcp::worker::Extractor for NoGameData {
    fn extract(
        &self,
        _: &std::path::Path,
        dataset: &str,
        _: &std::path::Path,
    ) -> Result<starorg_mcp::worker::Measurement, String> {
        Err(format!("{dataset}: the mock backend has no game data"))
    }
}

impl MockBackend {
    fn with_design_drafts(&self, st: McpStatus) -> McpStatus {
        McpStatus {
            design_drafts: self
                .mcp_design_drafts
                .load(std::sync::atomic::Ordering::SeqCst),
            ..st
        }
    }

    fn mcp_to_log(&self) {
        for (level, msg) in self.mcp.take_log() {
            self.log(level, Some(JobKind::Mcp), None, &msg);
        }
    }

    fn relay_to_log(&self) {
        for (level, msg) in self.relay.take_log() {
            self.log(level, None, None, &msg);
        }
    }

    fn updates_on(&self) -> bool {
        self.lock().settings.network.check_updates
    }
}

impl MockBackend {
    /// The signed-in guild, or the error the UI shows when StarOrg is off or not connected.
    fn starorg_guild(&self) -> CmdResult<String> {
        let s = self.lock();
        if !s.settings.network.starorg {
            return Err(AppError::new(
                ErrorCode::NetworkOff,
                "Turn on \"Connect StarOrg Tools\" under Settings > Online and privacy first.",
            ));
        }
        match (&s.starorg.connected, &s.starorg.guild) {
            (true, Some(g)) => Ok(g.clone()),
            _ => Err(AppError::new(
                ErrorCode::NeedsDecision,
                "Sign in to StarOrg Tools first (Settings > Online and privacy > StarOrg Tools).",
            )),
        }
    }
}

/// Replace home paths, user names and character ids (addendum §3 privacy).
pub fn redact(text: &str) -> (String, u32) {
    let mut out = text.to_string();
    let mut n = 0u32;
    let mut swap = |out: &mut String, from: &str, to: &str| {
        let c = out.matches(from).count() as u32;
        if c > 0 {
            *out = out.replace(from, to);
            n += c;
        }
    };
    swap(&mut out, "/home/pilot", "~");
    swap(&mut out, "users/pilot", "users/<user>");
    for (id, name, _) in CHARACTERS {
        swap(&mut out, id, "<geid>");
        swap(&mut out, name, "<character>");
    }
    swap(&mut out, "pilot_a_discord", "<starorg-user>");
    (out, n)
}

/// A user patch as the TOML of spec 4.5 (one loc entry).
fn patch_toml(p: &PatchView, req: &NewPatch) -> String {
    let op = match req.op {
        LocOp::Set => "set",
        LocOp::Append => "append",
        LocOp::Prepend => "prepend",
        LocOp::Replace => "replace",
    };
    let mut t = format!(
        "schema = 1\nid = {:?}\ntitle = {:?}\ndescription = {:?}\n\n[[loc]]\nkey = {:?}\nop = {op:?}\n",
        p.id, p.title, p.description, req.key
    );
    if let Some(f) = &req.find {
        t.push_str(&format!("find = {f:?}\n"));
    }
    t.push_str(&format!("value = {:?}\n", req.value));
    t
}

fn patch_detail(p: PatchView) -> PatchDetail {
    let ex = |key: &str, before: &str, after: &str| PatchExample {
        key: key.into(),
        before: before.into(),
        after: after.into(),
    };
    let (range, reason, examples) = match p.id.as_str() {
        "syn-typo-cargo" => (
            Some("4.9.0 - 4.10.x".into()),
            "The stock text still has the typo in this build, so the patch applies.".to_string(),
            vec![
                ex(
                    "vehicle_DescSYN_Ship_00194",
                    "Cargo grid: 12 SUC.",
                    "Cargo grid: 12 SCU.",
                ),
                ex(
                    "vehicle_DescSYN_Ship_00388",
                    "Holds 8 SUC of cargo.",
                    "Holds 8 SCU of cargo.",
                ),
            ],
        ),
        "syn-missing-rep" => (
            None,
            "The reputation line is still missing, so the patch adds it.".to_string(),
            vec![ex(
                "mission_DescSYN_Contract_00045",
                "Reward: 12,500 aUEC",
                "Reward: 12,500 aUEC\\nReputation: +150",
            )],
        ),
        "syn-old-name" => (
            Some("up to 4.9.x".into()),
            "Not needed: the game text already reads the way this patch would make it.".to_string(),
            vec![ex(
                "item_NameSYN_Cooler_S1_00001",
                "Sample Cooler 1",
                "Sample Cooler 1",
            )],
        ),
        _ => (
            Some("4.10.0 - 4.10.x".into()),
            "Target changed: the stock text is no longer what the patch expects, so it is skipped and reported."
                .to_string(),
            vec![ex(
                "item_DescSYN_Rifle_00004",
                "A synthetic rifle, number 4 (new wording).",
                "A synthetic rifle, number 4.",
            )],
        ),
    };
    PatchDetail {
        kind: if p.id == "syn-missing-rep" {
            "data".into()
        } else {
            "loc".into()
        },
        patch: p,
        range,
        reason,
        examples,
    }
}

/// A name that is also marked by hand counts once.
fn owned_count(c: &MockChannel, who: &str) -> u32 {
    let list = c.owned.get(who).map_or(&[][..], Vec::as_slice);
    let more = c.marked.get(who).map_or(0, |m| {
        m.values()
            .filter(|n| !list.iter().any(|b| b.name == **n))
            .count()
    });
    (list.len() + more) as u32
}

fn characters_view(c: &MockChannel) -> CharactersView {
    CharactersView {
        channel: c.summary.channel.clone(),
        characters: CHARACTERS
            .iter()
            .filter(|(id, _, _)| !c.forgotten.contains(*id))
            .map(|(id, name, seen)| CharacterView {
                id: (*id).into(),
                name: (*name).into(),
                last_seen: Some((*seen).into()),
                owned: owned_count(c, id),
            })
            .collect(),
        active: c.active.clone(),
        unattributed: 1,
        last_scan: Some("2026-11-14T19:40:00Z".into()),
        notice: None,
        last_import: c.last_import.clone(),
        shared_with: crate::contract::shared_with(&c.summary.channel),
        setting_warning: None,
    }
}

/// Render the preview samples from a profile, so switches visibly change the text.
pub fn preview(p: &Profile) -> Vec<PreviewItem> {
    let line_on = |key: &str| !p.lines_off.iter().any(|l| l == key);
    let block = |prose: &str, lines: Vec<String>| {
        if lines.is_empty() {
            return prose.to_string();
        }
        let stats = format!("{}\\n{}", p.header, lines.join("\\n"));
        if p.stats_above {
            format!("{stats}\\n\\n------\\n\\n{prose}")
        } else {
            format!("{prose}\\n\\n{stats}")
        }
    };
    let mut out = Vec::new();

    let ship_prose = "A synthetic light fighter used for testing.";
    let mut ship_lines = Vec::new();
    if p.ships {
        for (key, l) in [
            (
                "ships.role",
                "Role: Light Fighter  |  Career: Combat  |  Crew: 1",
            ),
            ("ships.size", "Size: 21 × 16.5 × 5.5 m"),
            ("ships.speed", "SCM: 226 m/s  |  Max: 1,193 m/s"),
            ("ships.boost", "Boost: 520 m/s fwd  |  268 m/s back"),
            ("ships.cargo", "Cargo: 0 SCU"),
        ] {
            if line_on(key) {
                ship_lines.push(l.to_string());
            }
        }
    }
    out.push(PreviewItem {
        key: "vehicle_DescSYN_Fighter".into(),
        label: "Ship description".into(),
        category: "ships".into(),
        original: ship_prose.into(),
        result: block(ship_prose, ship_lines),
    });

    let name = "Sample Cooler";
    let t = &p.tags.components;
    let word = |id: &str| -> &str {
        let st = t.styles.get(id).copied().unwrap_or(TagStyle::Medium);
        match (id, st) {
            ("class", TagStyle::Short) => "IND",
            ("class", _) => "Industrial",
            ("size", TagStyle::Long) => "Size 2",
            ("size", _) => "S2",
            ("grade", TagStyle::Long) => "Grade A",
            ("grade", _) => "A",
            ("repair", TagStyle::Long) => "Repair 91s",
            ("repair", _) => "91s",
            _ => "",
        }
    };
    let parts: Vec<&str> = if t.enabled {
        t.elements
            .iter()
            .map(|e| word(e))
            .filter(|s| !s.is_empty())
            .collect()
    } else {
        Vec::new()
    };
    let tagged = if parts.is_empty() {
        name.to_string()
    } else {
        let sep = match t.separator {
            TagSeparator::Dash => "-",
            TagSeparator::None => "",
            TagSeparator::Space => " ",
            TagSeparator::Underscore => "_",
            TagSeparator::Dot => ".",
            TagSeparator::Slash => "/",
            TagSeparator::Pipe => "|",
        };
        let (l, r) = match t.enclosing {
            TagEnclosing::Square => ("[", "]"),
            TagEnclosing::Round => ("(", ")"),
            TagEnclosing::Curly => ("{", "}"),
            TagEnclosing::Angle => ("<", ">"),
            TagEnclosing::None => ("", ""),
        };
        let tag = format!("{l}{}{r}", parts.join(sep));
        match t.placement {
            TagPlacement::Prefix => format!("{tag} {name}"),
            TagPlacement::Suffix => format!("{name} {tag}"),
        }
    };
    out.push(PreviewItem {
        key: "item_NameSYN_Cooler_S2".into(),
        label: "Component name".into(),
        category: "components".into(),
        original: name.into(),
        result: tagged,
    });

    // One stats-block description per kind (same in mock.ts), left out while it is off.
    type Stat<'a> = (
        bool,
        &'a str,
        &'a str,
        &'a str,
        &'a str,
        &'a [(&'a str, &'a str)],
    );
    let stat_samples: [Stat; 4] = [
        (
            p.components,
            "item_DescSYN_Cooler_S2",
            "Ship component",
            "components",
            "A synthetic cooler.",
            &[
                ("components.cooling", "Cooling: 1,200/s"),
                ("components.health", "Health: 900"),
            ],
        ),
        (
            p.ship_weapons,
            "item_DescSYN_Cannon_S3",
            "Ship weapon",
            "ship-weapons",
            "A synthetic laser cannon.",
            &[
                ("ship_weapons.damage", "Damage: 260 energy  |  DPS: 780"),
                ("ship_weapons.rate", "Fire rate: 180 rpm"),
            ],
        ),
        (
            p.fps_weapons,
            "item_DescSYN_Pistol",
            "Personal weapon",
            "fps-weapons",
            "A synthetic pistol.",
            &[
                ("fps_weapons.damage", "Damage: 12 energy  |  DPS: 60"),
                ("fps_weapons.magazine", "Magazine: 20"),
            ],
        ),
        (
            p.missiles,
            "item_DescSYN_Missile_S2",
            "Missile",
            "missiles",
            "A synthetic heat-seeking missile.",
            &[
                ("missiles.damage", "Damage: 2,400"),
                ("missiles.lock_range", "Lock range: 4,000 m"),
            ],
        ),
    ];
    for (on, key, label, category, prose, lines) in stat_samples {
        if !on {
            continue;
        }
        let l = lines
            .iter()
            .filter(|(k, _)| line_on(k))
            .map(|(_, l)| l.to_string())
            .collect();
        out.push(PreviewItem {
            key: key.into(),
            label: label.into(),
            category: category.into(),
            original: prose.into(),
            result: block(prose, l),
        });
    }

    let m = &p.mission;
    let em = |n: u8, t: &str| {
        if n == 0 {
            t.to_string()
        } else {
            format!("<EM{n}>{t}</EM{n}>")
        }
    };
    let title = "Synthetic Recovery Contract";
    let mut tt = title.to_string();
    if p.missions {
        let wrap = |n: u8, s: &str| format!(" {}", em(if m.title_em { n } else { 0 }, s));
        // With `title_owned` the title previews as a contract whose pool is all owned, so the
        // [BP Owned] tag is visible while it is being set up.
        if m.title_blueprint {
            let tag = if m.title_owned { "[BP Owned]" } else { "[BP]" };
            tt.push_str(&wrap(m.title_bp_em, tag));
        }
        // A guild paying 100 and the company 150: each with `title_rep_factions`.
        if m.title_reputation {
            let tag = if m.title_rep_factions {
                "[100 / 150 Rep]"
            } else {
                "[150 Rep]"
            };
            tt.push_str(&wrap(m.title_rep_em, tag));
        }
        if m.title_ace {
            tt.push_str(&wrap(m.title_rep_em, "[Ace]"));
        }
    }
    out.push(PreviewItem {
        key: "mission_TitleSYN_Recovery".into(),
        label: "Mission title".into(),
        category: "missions".into(),
        original: title.into(),
        result: tt,
    });

    // The sample character owns the first blueprint of the list.
    let prose = "Recover the synthetic cargo.";
    let mut body = Vec::new();
    if p.missions && m.blueprints {
        let mut list = vec![em(m.header_em, "BLUEPRINTS")];
        for (name, owned) in [("Sample Rifle", true), ("Sample Pistol", false)] {
            list.push(if owned && m.owned_marker {
                if m.owned_line && m.owned_em != 0 {
                    format!("- {}", em(m.owned_em, &format!("{name} [Owned]")))
                } else {
                    format!("- {name} {}", em(m.owned_em, "[Owned]"))
                }
            } else if !owned && m.missing_marker {
                format!("- {name} {}", em(m.missing_em, "[Missing]"))
            } else {
                format!("- {name}")
            });
        }
        body.push(list.join("\\n"));
    }
    if p.missions && m.item_rewards {
        body.push(format!(
            "{}\\n- {} ×3",
            em(m.header_em, "ITEM REWARDS"),
            em(m.reward_em, "Sample Scrip")
        ));
    }
    if p.missions && m.spawns {
        body.push(format!(
            "{}\\n{} Sample Wreck (small, light damage)",
            em(m.header_em, "SPAWNS"),
            em(m.label_em, "Salvage target:")
        ));
    }
    // The guild and the company of the title tag, guild first; the company's affinity under
    // its line with `rep_affinity`.
    if p.missions && m.details {
        let mut d = format!(
            "{}\\n{} 100\\n{} 150",
            em(m.header_em, "MISSION DETAILS"),
            em(m.label_em, "Reputation (Sample Guild):"),
            em(m.label_em, "Reputation (Sample Company):")
        );
        if m.rep_affinity {
            d.push_str(&format!(
                "\\n{} 50",
                em(m.label_em, "Affinity (Sample Company):")
            ));
        }
        body.push(d);
    }
    out.push(PreviewItem {
        key: "mission_DescSYN_Recovery".into(),
        label: "Contract description".into(),
        category: "missions".into(),
        original: prose.into(),
        result: if body.is_empty() {
            prose.into()
        } else {
            format!("{prose}\\n\\n{}", body.join("\\n\\n"))
        },
    });
    if p.quest_hints {
        let chip = "A synthetic access chip.";
        out.push(PreviewItem {
            key: "item_DescSYN_Chip".into(),
            label: "Quest item".into(),
            category: "quest-hints".into(),
            original: chip.into(),
            result: format!(
                "{chip}\\n\\n{} Synthetic Recovery · Stanton",
                starorg_core::enhance::profile::em(p.mission.label_em, "Used in:")
            ),
        });
    }
    if p.obtain {
        out.extend(obtain_preview(p, &block));
    }
    // One example per kind of item fact that is on (same in mock.ts).
    let facts = [
        (
            p.paint_ships,
            "item_DescSYN_Paint",
            "Paint",
            "A synthetic livery.",
            "Fits: Sample Fighter, Sample Fighter Mk II",
        ),
        (
            p.law,
            "items_commodities_syn_goods_desc",
            "Commodity (law)",
            "Synthetic goods.",
            "Illegal in: Sample Corporation\\nControlled: 0.125 SCU limit in Sample City",
        ),
        (
            p.consumables,
            "item_DescSYN_Ration",
            "Food, drink or medicine",
            "A synthetic ration.",
            "Restores: Hunger 21\\nEffects: Energizing (20 min)",
        ),
        (
            p.containers,
            "item_DescSYN_Coat",
            "Armour or clothing",
            "A synthetic coat.",
            "Storage: 1,500 µSCU",
        ),
    ];
    for (_, key, label, prose, line) in facts.into_iter().filter(|f| f.0) {
        out.push(PreviewItem {
            key: key.into(),
            label: label.into(),
            category: "item-facts".into(),
            original: prose.into(),
            result: format!("{prose}\\n\\n{line}"),
        });
    }
    if p.missing_names {
        out.push(PreviewItem {
            key: "item_Name_syn_flightsuit_01_01_02".into(),
            label: "Item name (missing in stock)".into(),
            category: "missing-names".into(),
            original: "@item_Name_syn_flightsuit_01_01_02".into(),
            result: "Synthetic Flightsuit".into(),
        });
    }
    if p.colour_test {
        let prompt = "Please select a contract.";
        out.push(PreviewItem {
            key: "mG_ContractsMgr_Select".into(),
            label: "Colour test".into(),
            category: "ui".into(),
            original: prompt.into(),
            result: format!("{prompt}{}", starorg_core::enhance::COLOUR_TEST_LINE),
        });
    }
    out
}

/// WHERE TO GET samples (spec obtain-hints): a rifle (after its stats block) and an ore,
/// rendered by the core's own block text from synthetic sources, so mode and line switches
/// show as they will in game.
fn obtain_preview(p: &Profile, stats: &dyn Fn(&str, Vec<String>) -> String) -> Vec<PreviewItem> {
    use starorg_core::enhance::obtain::{Crafted, Reward, block};
    use starorg_core::model::{
        Blueprint, CarrierHint, ItemObtain, LootHint, MinedHint, QualityHint, QualityOverride,
        SellHint, ShopHint,
    };
    let core = super::real::convert::profile_from(p);
    let s = |v: &str| Some(v.to_string());
    let loot = |contents: &str, rarity: &str, place: &str, odds: f64| LootHint {
        contents: contents.into(),
        size: None,
        rarity: s(rarity),
        place: s(place),
        // Loot areas (Bunkers, Caves) span systems: the real hints carry none.
        system: None,
        odds: Some(odds),
    };
    let rifle = ItemObtain {
        shops: vec![
            ShopHint {
                terminal: "Center Mass".into(),
                place: s("Area18"),
                system: s("Stanton"),
            },
            ShopHint {
                terminal: "Skutters".into(),
                place: s("GrimHEX"),
                system: s("Stanton"),
            },
        ],
        loot: vec![
            loot("Weapons rack", "Rare", "Bunkers", 0.21),
            loot("Weapon crate", "Uncommon", "Derelict outposts", 0.06),
            loot("Locker", "Common", "Caves", 0.02),
            loot("Footlocker", "Common", "Distribution centres", 0.01),
        ],
        loot_total: 6,
        // NPC groups (synthetic gangs, outlaws first) whose bodies can carry it, two of four
        // listed.
        carried: vec![
            CarrierHint {
                who: "Zebra Club".into(),
                odds: Some(0.25),
                npcs: 12,
                ..Default::default()
            },
            CarrierHint {
                who: "Orchid Ring".into(),
                odds: Some(0.1),
                npcs: 4,
                of: 15,
                tag: Some("security".into()),
                ..Default::default()
            },
        ],
        carried_total: 4,
        ..Default::default()
    };
    let bp = Blueprint::default();
    let crafted = Crafted {
        blueprints: vec![&bp],
        rewards: vec![Reward {
            title: "Synthetic Recovery".into(),
            blueprint: true,
        }],
    };
    let mut out = Vec::new();
    let prose = "A synthetic laser rifle used for testing.";
    let mut lines = Vec::new();
    let line_on = |key: &str| !p.lines_off.iter().any(|l| l == key);
    if p.fps_weapons {
        for (key, l) in [
            ("fps_weapons.damage", "Damage: 18 energy  |  DPS: 150"),
            ("fps_weapons.rate", "Fire rate: 500 rpm"),
            ("fps_weapons.magazine", "Magazine: 45"),
        ] {
            if line_on(key) {
                lines.push(l.to_string());
            }
        }
    }
    if let Some(b) = block(&rifle, &crafted, &core, None) {
        out.push(PreviewItem {
            key: "item_DescSYN_Rifle".into(),
            label: "Weapon (where to get)".into(),
            category: "obtain-hints".into(),
            original: prose.into(),
            result: format!("{}\\n\\n{b}", stats(prose, lines)),
        });
    }
    let m = |place: &str, kind: &str, lo: f64, hi: f64| MinedHint {
        place: place.into(),
        system: s(if place.starts_with("Pyro") {
            "Pyro"
        } else {
            "Stanton"
        }),
        kind: s(kind),
        min_pct: Some(lo),
        max_pct: Some(hi),
    };
    let sell = |terminal: &str, place: &str, system: &str, price: f64| SellHint {
        terminal: terminal.into(),
        place: s(place),
        system: s(system),
        price,
    };
    let ore = ItemObtain {
        mined: vec![
            m("Lyria", "ship", 12.0, 30.0),
            m("Aaron Halo", "ship", 8.0, 22.0),
            m("Pyro I", "ship", 5.0, 18.0),
            m("Wala", "ship", 4.0, 10.0),
        ],
        quality: Some(QualityHint {
            min: 1.0,
            max: 1000.0,
            mean: 500.0,
            stddev: Some(150.0),
            overrides: vec![QualityOverride {
                place: "Aaron Halo".into(),
                min: 300.0,
                max: 1000.0,
            }],
        }),
        sells: vec![
            sell("HUR-L2", "HUR-L2 Faithful Dream Station", "Stanton", 9612.0),
            sell("Rod's Fuel", "Rod's Fuel 'N Supplies", "Pyro", 9180.0),
            sell("TDD Area 18", "Area 18", "Stanton", 9000.0),
            sell("Ruin Station", "Pyro", "Pyro", 8700.0),
        ],
        ..Default::default()
    };
    let ore_prose = "A synthetic unstable ore.";
    if let Some(b) = block(&ore, &Crafted::default(), &core, Some(MOCK_UEX_FETCHED)) {
        out.push(PreviewItem {
            key: "items_commodities_SYN_ore_desc".into(),
            label: "Ore (where to get)".into(),
            category: "obtain-hints".into(),
            original: ore_prose.into(),
            result: format!("{ore_prose}\\n\\n{b}"),
        });
    }
    out
}

/// No folder: the mock has no assistant, unless a test gives it one.
impl super::design_drafts::DesignDraftsBackend for MockBackend {
    fn design_drafts_folder(&self) -> Option<starorg_mcp::designs::drafts::Drafts> {
        let on = self
            .mcp_design_drafts
            .load(std::sync::atomic::Ordering::SeqCst);
        let dirs = self.drafts_in.as_ref().filter(|_| on)?;
        Some(starorg_mcp::designs::drafts::Drafts::new(dirs))
    }
}

impl super::cockpit::CockpitBackend for MockBackend {
    fn cockpit_store(&self) -> super::cockpit::CockpitStore<'_> {
        super::cockpit::CockpitStore::Memory(&self.cockpit)
    }
}

impl super::refinery::RefineryBackend for MockBackend {
    fn refinery_store(&self) -> super::refinery::RefineryStore<'_> {
        super::refinery::RefineryStore::Memory(&self.refinery)
    }
}

impl super::timers::TimersBackend for MockBackend {
    fn timers_store(&self) -> super::timers::TimersStore<'_> {
        super::timers::TimersStore::Memory(&self.timers)
    }
}

#[cfg(test)]
impl MockBackend {
    /// Timers as if they were set earlier; the alert thread is told.
    pub(crate) fn timers_set_for_test(&self, t: starorg_core::timers::Timers) {
        let mut doc = serde_json::to_value(t).expect("timers serialize");
        doc["v"] = super::timers::TIMERS_VERSION.into();
        *self.timers.lock().unwrap() = Some(doc.to_string().into_bytes());
        crate::timers::changed();
    }
}
