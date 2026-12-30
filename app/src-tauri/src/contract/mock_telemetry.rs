//! Live telemetry on the mock backend: the switches and `USER.cfg` lines in memory, and the
//! synthetic generator (`starorg_telemetry::mock`) in place of a game, so the screen and its
//! trigger buttons work without one. The mock's PTU runs 5.0 (offered); LIVE and HOTFIX run
//! 4.10 (not offered). Nothing is read from or written to disk, and no socket is opened.
//!
//! "Record sessions" keeps its recordings in memory ([`TelemetryHost::default`] has no
//! folder), starting with two synthetic ones ([`seed_recordings`]); a replay plays the
//! synthetic generator over a recording's length.
//! "Read Game.log events" feeds synthetic Game.log lines (`starorg_telemetry::gamelog::mock`,
//! fake handles) instead of a file.

use super::Backend;
use super::mock::MockBackend;
use super::telemetry::*;
use super::types::*;
use crate::telemetry::GameLogSource;
use crate::telemetry::TelemetryHost;
use std::collections::BTreeMap;
use std::sync::MutexGuard;

/// The mock's `USER.cfg` path per channel (shown only).
const CFG_ROOT: &str =
    "/home/pilot/Games/star-citizen/drive_c/Program Files/Roberts Space Industries/StarCitizen";

/// The mock's recordings folder (shown only; nothing is written there).
pub const RECORDINGS_DIR: &str = "/synthetic/data/telemetry/recordings";

/// Two synthetic recordings of the mock's PTU, oldest first (fixed times, for the samples).
pub fn seed_recordings() -> Vec<TelemetryRecording> {
    let rec = |start_ms: u64, duration_ms: u64| TelemetryRecording {
        name: format!("{}-PTU.jsonl", starorg_telemetry::record::stamp(start_ms)),
        bytes: 200 + (duration_ms / 250 + 1) * 1_800,
        started_ms: Some(start_ms),
        duration_ms: Some(duration_ms),
        channel: Some("PTU".into()),
        schema: Some("mock".into()),
    };
    vec![
        rec(1_794_900_000_000, 95_000),
        rec(1_795_100_000_000, 240_000),
    ]
}

/// The mock's join history file (shown only; the rows stay in memory).
pub const SESSIONS_DIR: &str = "/synthetic/data/telemetry/sessions";
/// Where the mock says the mission run history is (kept in memory, never written).
pub const MISSIONS_DIR: &str = "/synthetic/data/telemetry/missions";

/// Synthetic join history rows, oldest first (fixed times and fake shard ids, for the samples):
/// a stint that dropped, a rejoin of the same shard, a shard change and a quit. The two stays
/// on one shard carry instance hashes of fake node ids.
pub fn seed_sessions() -> Vec<crate::contract::telemetry::TelemetryStint> {
    use starorg_telemetry::gamelog::{LeftReason, Stint, session::parse_shard};
    let row = |channel: &str,
               shard: &str,
               joined_ms: i64,
               mins: i64,
               reason: LeftReason,
               systems: &[&str]| {
        let (code, region, short) = parse_shard(shard);
        Stint {
            channel: Some(channel.into()),
            build: Some("0.0.0.0".into()),
            shard: shard.into(),
            shard_short: short,
            region_code: code,
            region,
            log_started: Some("Mon Nov 23 08:00:00 2026".into()),
            joined_ms,
            left_ms: Some(joined_ms + mins * 60_000),
            left_reason: Some(reason),
            uptime_s: Some((mins * 60) as f64),
            systems: systems.iter().map(|x| (*x).to_owned()).collect(),
            disconnects: u32::from(matches!(
                reason,
                LeftReason::Dropped | LeftReason::Disconnect
            )),
            dropped: reason == LeftReason::Dropped,
            instance: None,
        }
    };
    let mut rows = vec![
        row(
            "LIVE",
            "mock_euw1a_0_004",
            1_794_990_000_000,
            42,
            LeftReason::Leave,
            &["Stanton"],
        ),
        row(
            "PTU",
            "mock_use1b_0_001",
            1_795_000_000_000,
            75,
            LeftReason::Dropped,
            &["Stanton", "Pyro"],
        ),
        row(
            "PTU",
            "mock_use1b_0_001",
            1_795_004_800_000,
            30,
            LeftReason::ShardChange,
            &["Pyro"],
        ),
        row(
            "PTU",
            "mock_use1b_0_002",
            1_795_006_600_000,
            55,
            LeftReason::Disconnect,
            &["Pyro", "Stanton"],
        ),
    ];
    // The shard instance (package C): the first stay on mock_use1b_0_001 was on another node
    // than the rejoin, which is the node the mock lines name now ("same server").
    use starorg_telemetry::gamelog::{mock::MOCK_NODE, stints::node_hash};
    rows[1].instance = node_hash("node_id=4d4f434b-0000-4000-8000-0000000000ff");
    rows[2].instance = node_hash(&format!("node_id={MOCK_NODE}"));
    rows
}

/// Synthetic long-term totals (fixed times, fake ship classes, for the samples): counted since
/// 30 days before the last seeded stay, 14 launches, 2 h 5 m at the menu, 45 m of Arena
/// Commander in 3 matches, and four seat rows.
pub fn seed_usage() -> starorg_telemetry::gamelog::usage::Usage {
    use starorg_telemetry::gamelog::usage::{ShipUse, Usage};
    let row = |class: &str, role: &str, seat: Option<&str>, mins: f64, flights: u32| ShipUse {
        class: class.into(),
        role: role.into(),
        seat: seat.map(str::to_owned),
        seconds: mins * 60.0,
        flights,
    };
    Usage {
        since_ms: Some(1_795_006_600_000 - 30 * 86_400_000),
        launches: 14,
        menu_s: 125.0 * 60.0,
        arena_s: 45.0 * 60.0,
        arena_matches: 3,
        ships: vec![
            row("MOCK_Fighter", "pilot", Some("Pilot"), 370.0, 9),
            row("MOCK_Hauler", "pilot", Some("Pilot"), 180.0, 2),
            row("MOCK_Hauler", "crew", Some("Copilot"), 40.0, 0),
            row("MOCK_Gunship", "gunner", Some("Turret Top"), 25.0, 0),
        ],
    }
}

/// The mock backend's host: recordings, the join history and the long-term totals in memory,
/// seeded.
pub fn mock_host() -> TelemetryHost {
    let h = TelemetryHost::default();
    h.seed_mock_recordings(seed_recordings());
    h.seed_mock_sessions(seed_sessions());
    h.seed_mock_usage(seed_usage());
    h
}

/// Which of the two lines the mock's `USER.cfg` of a channel holds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MockLines {
    pub telemetry: bool,
    pub triggers: bool,
    pub displayinfo: bool,
}

#[derive(Debug, Clone)]
pub struct TelemetryMock {
    pub settings: TelemetrySettings,
    /// By `install/CHANNEL`.
    pub lines: BTreeMap<String, MockLines>,
    /// Notifications, sounds and rule overrides (in memory).
    pub alerts: TelemetryAlertSettings,
    /// `[bridge]` (in memory; off by default).
    pub bridge: starorg_core::config::BridgePrefs,
    /// `[lan]` (in memory; off by default).
    pub lan: starorg_core::config::LanPrefs,
    /// `[overlay]` (the stream overlay; off by default).
    pub overlay: starorg_core::config::OverlayPrefs,
    /// `[game_overlay]`.
    pub game_overlay: starorg_core::config::GameOverlayPrefs,
    /// The alert sound library (in memory): each import adds a synthetic WAV.
    pub sounds: Vec<(TelemetrySoundFile, Vec<u8>)>,
    /// The Game.log watches (in memory).
    pub watches: Vec<TelemetryLogWatch>,
    /// "Keep <Settings port>" answered for this log port (in memory).
    pub port_kept_over: Option<u16>,
    /// Where a remembered OBS password is (no value; in memory).
    pub obs_password: Option<crate::contract::types::TokenStoreKind>,
    /// "Remember passphrase on this PC" and where (in memory).
    pub remember: TelemetryPassphraseMemory,
    /// The remembered passphrases' store: memory only, never a keyring.
    pub tokens: MockTokens,
    /// Tests: runs first in `telemetry_start` (a slow start, or one that fails).
    #[cfg(test)]
    pub start_hook: StartHook,
}

/// Tests: what `telemetry_start` runs first; `Err(message)` makes the start fail.
#[cfg(test)]
#[derive(Clone, Default)]
pub struct StartHook(pub Option<std::sync::Arc<dyn Fn() -> Result<(), String> + Send + Sync>>);

#[cfg(test)]
impl std::fmt::Debug for StartHook {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("StartHook(..)")
    }
}

/// The mock's token store for remembered passphrases (memory only).
#[derive(Clone, Default)]
pub struct MockTokens(pub std::sync::Arc<crate::tokens::MemoryStore>);

impl std::fmt::Debug for MockTokens {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("MockTokens(..)")
    }
}

/// The port the mock's pretend game log names.
pub const MOCK_LOG_PORT: u16 = starorg_core::telemetry::DEFAULT_PORT;

impl Default for TelemetryMock {
    fn default() -> Self {
        Self {
            settings: starorg_core::telemetry::Settings::default().into(),
            lines: BTreeMap::new(),
            alerts: TelemetryAlertSettings::default(),
            bridge: starorg_core::config::BridgePrefs::default(),
            lan: starorg_core::config::LanPrefs::default(),
            overlay: starorg_core::config::OverlayPrefs::default(),
            game_overlay: starorg_core::config::GameOverlayPrefs::default(),
            watches: Vec::new(),
            sounds: Vec::new(),
            port_kept_over: None,
            obs_password: None,
            remember: TelemetryPassphraseMemory::default(),
            tokens: MockTokens::default(),
            #[cfg(test)]
            start_hook: StartHook::default(),
        }
    }
}

/// Where the mock says its sounds are kept.
pub const SOUNDS_DIR: &str = "/synthetic/data/telemetry/sounds";

fn mock_sound_view(sounds: &[(TelemetrySoundFile, Vec<u8>)]) -> TelemetrySoundLibrary {
    use starorg_core::telemetry::sound_library as lib;
    TelemetrySoundLibrary {
        files: sounds.iter().map(|(f, _)| f.clone()).collect(),
        max_files: lib::MAX_FILES as u32,
        max_bytes: lib::MAX_BYTES,
        max_duration_ms: lib::MAX_DURATION_MS,
        path: SOUNDS_DIR.into(),
    }
}

fn key(r: &ChannelRef) -> String {
    format!("{}/{}", r.install, r.channel.to_ascii_uppercase())
}

fn cfg_line(on: bool, m: &starorg_core::usercfg::ManagedLine) -> TelemetryCfgLine {
    TelemetryCfgLine {
        line: m.line.into(),
        state: if on {
            CvarState::Set
        } else {
            CvarState::Missing
        },
        value: None,
    }
}

fn version_of(b: &Build) -> Option<starorg_core::build::GameVersion> {
    b.game_version
        .as_deref()
        .or(b.branch.as_deref())
        .and_then(starorg_core::build::GameVersion::from_branch)
}

/// The newest synthetic line's time in a watch test (2026-12-24T12:00:00Z).
const MOCK_LOG_MS: i64 = 1_798_113_600_000;

impl MockBackend {
    fn change_watches(&self, f: impl FnOnce(&mut Vec<TelemetryLogWatch>)) -> TelemetryLogWatches {
        let all = {
            let mut t = self.tele();
            f(&mut t.watches);
            t.watches.sort_by_key(|w| w.slot);
            t.watches.clone()
        };
        self.telemetry.set_log_watches(all.clone());
        TelemetryLogWatches::of(all)
    }

    /// Live telemetry's switch (the relay counts only while it is on).
    pub(crate) fn telemetry_settings_enabled(&self) -> bool {
        self.tele().settings.enabled
    }

    /// The mock's sound library size (Settings > Storage).
    pub(crate) fn mock_sounds_usage(&self) -> (u64, u64) {
        let t = self.tele();
        (
            t.sounds.iter().map(|(f, _)| f.bytes).sum(),
            t.sounds.len() as u64,
        )
    }

    pub(crate) fn tele(&self) -> MutexGuard<'_, TelemetryMock> {
        self.telemetry_cfg.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Tests: the `[bridge]` switches, then the background stream follows them.
    #[cfg(test)]
    pub(crate) fn tele_set_bridge(&self, p: starorg_core::config::BridgePrefs) {
        self.tele().bridge = p;
        let _ = self.telemetry_bridge_sync();
    }

    fn tele_channels(&self) -> Vec<(ChannelRef, Build)> {
        let Ok(o) = self.overview() else {
            return Vec::new();
        };
        o.installs
            .iter()
            .flat_map(|i| {
                i.channels.iter().map(|c| {
                    (
                        ChannelRef {
                            install: i.id.clone(),
                            channel: c.channel.clone(),
                        },
                        c.build.clone(),
                    )
                })
            })
            .collect()
    }

    fn tele_status(&self) -> TelemetryStatus {
        use starorg_core::usercfg::{TELEMETRY, TELEMETRY_DISPLAYINFO, TELEMETRY_TRIGGERS};
        let t = self.tele().clone();
        let channels = self
            .tele_channels()
            .into_iter()
            .map(|(r, b)| {
                let offered = offer(version_of(&b));
                let lines = t.lines.get(&key(&r)).copied().unwrap_or_default();
                TelemetryChannel {
                    user_cfg: format!("{CFG_ROOT}/{}/USER.cfg", r.channel),
                    telemetry_line: cfg_line(lines.telemetry, &TELEMETRY),
                    triggers_line: cfg_line(lines.triggers, &TELEMETRY_TRIGGERS),
                    displayinfo_line: cfg_line(lines.displayinfo, &TELEMETRY_DISPLAYINFO),
                    install: r.install,
                    channel: r.channel,
                    game_version: b.game_version,
                    offered: offered.is_ok(),
                    reason: offered.err(),
                    exe_found: true,
                }
            })
            .collect();
        // The samples show the Linux help on every machine.
        let os = HelpOs::Linux;
        let mut st = TelemetryStatus {
            settings: t.settings,
            channels,
            help_os: os,
            env_help: starorg_core::telemetry::env_help(os, starorg_core::telemetry::DEFAULT_PORT),
            // Filled in below from `discovery`, as the real backend does.
            endpoint: String::new(),
            discovery: self.telemetry.screen_target().map(|_| {
                // The mock's pretend game log names 2942: a port of the user's own in Settings
                // gets the notice until answered; "Keep" dials the Settings port.
                let key = self
                    .telemetry
                    .target()
                    .map(|t| crate::telemetry::TelemetryHost::channel_key(&t));
                let notice = starorg_core::telemetry::discover::port_notice(
                    Some(MOCK_LOG_PORT),
                    t.settings.port,
                    t.port_kept_over,
                    // The mock's pretend game runs while a stream does.
                    true,
                );
                let kept = t.port_kept_over == Some(MOCK_LOG_PORT)
                    && starorg_core::telemetry::port_is_choice(t.settings.port);
                let (port, from) = if kept {
                    (t.settings.port, "from Settings")
                } else {
                    (MOCK_LOG_PORT, "from the game's log")
                };
                TelemetryDiscovery {
                    dialling: Some(format!("127.0.0.1:{port}")),
                    dialling_from: Some(from.into()),
                    launcher_var: "Launcher port variable: not set (game default 2942).".into(),
                    external_warning: None,
                    notes: Vec::new(),
                    refused_tried: None,
                    unusable: Vec::new(),
                    typed: key
                        .as_deref()
                        .is_some_and(|k| self.telemetry.dial().has_typed(k)),
                    worked_with: None,
                    remembered: key
                        .as_deref()
                        .is_some_and(|k| self.telemetry.dial().has_remembered(k)),
                    port_notice: notice.map(|(log_port, settings_port)| TelemetryPortNotice {
                        log_port,
                        settings_port,
                    }),
                }
            }),
            link: self.telemetry.screen_link(),
            streaming: self.telemetry.screen_target(),
            session: self.telemetry.session(),
            schema: self.telemetry.schema(),
            ui_hz: starorg_telemetry::frames::UI_HZ,
            dangerous: crate::telemetry::dangerous(),
            mock: true,
            replay: self.telemetry.replay_state(),
            recording: self.telemetry.recording(),
            record_error: self.telemetry.record_error(),
            passphrase_memory: t.remember,
            port_kept_over: t.port_kept_over,
        };
        // The address being dialled, else the game's default (the real backend's rule).
        st.endpoint = st
            .discovery
            .as_ref()
            .and_then(|d| d.dialling.clone())
            .unwrap_or_else(|| {
                starorg_core::telemetry::endpoint(starorg_core::telemetry::DEFAULT_PORT).to_string()
            });
        st
    }

    fn tele_offered(&self, r: &ChannelRef) -> CmdResult<()> {
        let b = self
            .tele_channels()
            .into_iter()
            .find(|(c, _)| c == r)
            .map(|(_, b)| b)
            .ok_or_else(|| {
                AppError::new(
                    ErrorCode::NotFound,
                    format!("No channel {} in install {}", r.channel, r.install),
                )
            })?;
        offer(version_of(&b)).map_err(|m| AppError::new(ErrorCode::Invalid, m))
    }
}

impl TelemetryBackend for MockBackend {
    fn telemetry_refinery_orders(&self) -> Option<Vec<crate::contract::refinery::RefineryOrder>> {
        crate::contract::refinery::RefineryBackend::refinery_for_bridge(self)
    }
    fn telemetry_timers(&self) -> Option<starorg_core::timers::Timers> {
        crate::contract::timers::TimersBackend::timers_saved(self)
    }
    fn telemetry_plugins_changed(&self) {
        self.plugins.host().refresh();
    }
    fn telemetry_device_sound(
        &self,
        id: &str,
    ) -> Option<(crate::contract::telemetry::TelemetrySoundFormat, Vec<u8>)> {
        let t = self.tele();
        if !crate::lan::sounds::chosen(&t.alerts, id) {
            return None;
        }
        t.sounds
            .iter()
            .find(|(f, _)| f.id == id)
            .map(|(f, b)| (f.format, b.clone()))
    }
    fn telemetry_cockpit_doc(&self) -> Option<crate::contract::cockpit::CockpitDoc> {
        self.cockpit_doc_reads
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        crate::contract::cockpit::CockpitBackend::cockpit_layouts_get(self)
            .ok()
            .map(|v| v.doc)
    }

    fn telemetry_position(&self, show: crate::navlive::Show) -> bool {
        use crate::contract::{nav::NavBackend, plugins::PluginBackend};
        self.plugins_host()
            .option(crate::plugins::NAV_ID, show.option())
            .unwrap_or(false)
            && self.nav_switch()
    }
    fn telemetry_plugin_values(
        &self,
    ) -> (u64, std::collections::BTreeMap<String, serde_json::Value>) {
        let values = self.plugin_values.lock();
        values.unwrap_or_else(|e| e.into_inner()).clone()
    }
    fn telemetry_host(&self) -> &crate::telemetry::TelemetryHost {
        &self.telemetry
    }

    fn telemetry_game_channel(&self, channels: &[ChannelRef]) -> Option<ChannelRef> {
        let o = self.overview().ok()?;
        channels
            .iter()
            .find(|r| {
                o.installs.iter().any(|i| {
                    i.id == r.install
                        && i.channels
                            .iter()
                            .any(|c| c.channel == r.channel && c.game_running)
                })
            })
            .cloned()
    }

    /// Synthetic game data for the mock's mission lines: the delivery run has a timer, the
    /// salvage job is once only, the bounty (shared) none.
    fn telemetry_contract_timers(
        &self,
    ) -> std::collections::BTreeMap<String, starorg_telemetry::gamelog::missions::cooldowns::Timer>
    {
        use starorg_core::model::{Contract, Wait};
        let c = |name: &str, cooldown: Option<Wait>, respawn: Option<Wait>, once_only| Contract {
            debug_name: name.into(),
            cooldown,
            respawn,
            once_only,
            ..Contract::default()
        };
        starorg_telemetry::gamelog::missions::cooldowns::gamedata_timers(&[
            c(
                "Mock_Delivery_Easy",
                Some(Wait {
                    minutes: 10.0,
                    variation: 2.0,
                }),
                Some(Wait {
                    minutes: 5.0,
                    variation: 1.0,
                }),
                false,
            ),
            c("Mock_Salvage_Easy", None, None, true),
        ])
    }

    fn telemetry_status(&self) -> CmdResult<TelemetryStatus> {
        Ok(self.tele_status())
    }

    fn telemetry_configure(
        &self,
        req: TelemetryConfigureRequest,
    ) -> CmdResult<TelemetryConfigureResult> {
        use starorg_core::usercfg::{TELEMETRY, TELEMETRY_DISPLAYINFO, TELEMETRY_TRIGGERS};
        let s = req.settings;
        if s.port < starorg_core::telemetry::MIN_PORT {
            return Err(AppError::new(
                ErrorCode::Invalid,
                format!(
                    "port {} is below {}; the game accepts 1024 to 65535",
                    s.port,
                    starorg_core::telemetry::MIN_PORT
                ),
            ));
        }
        if s.enabled {
            let Some(t) = &req.target else {
                return Err(AppError::new(
                    ErrorCode::Invalid,
                    "Pick the channel whose USER.cfg gets the telemetry line.",
                ));
            };
            self.tele_offered(t)?;
        }
        let change = |on: bool, was: bool| match (on, was) {
            (true, true) => LineOutcome::AlreadySet,
            (true, false) => LineOutcome::Written,
            (false, true) => LineOutcome::Reverted,
            (false, false) => LineOutcome::NotOurs,
        };
        let (tl, gl, dl) = {
            let mut m = self.tele();
            // "Record sessions" has its own command: a configure keeps it.
            let s = TelemetrySettings {
                record: m.settings.record,
                ..s
            };
            // A port typed in Settings is a new choice: "Keep" was about the old one.
            if s.port != m.settings.port {
                m.port_kept_over = None;
            }
            m.settings = s;
            let was = req
                .target
                .as_ref()
                .and_then(|t| m.lines.get(&key(t)).copied())
                .unwrap_or_default();
            if !s.enabled {
                // Off: every line goes.
                m.lines.clear();
            }
            match &req.target {
                Some(t) => {
                    let now = MockLines {
                        telemetry: s.enabled,
                        triggers: s.triggers_active(),
                        displayinfo: s.enabled,
                    };
                    m.lines.insert(key(t), now);
                    let line = |l: &str, o| TelemetryLineChange {
                        line: l.into(),
                        outcome: o,
                        value: None,
                    };
                    (
                        Some(line(TELEMETRY.line, change(now.telemetry, was.telemetry))),
                        Some(line(
                            TELEMETRY_TRIGGERS.line,
                            change(now.triggers, was.triggers),
                        )),
                        Some(line(
                            TELEMETRY_DISPLAYINFO.line,
                            change(now.displayinfo, was.displayinfo),
                        )),
                    )
                }
                None => (None, None, None),
            }
        };
        if s.enabled {
            let src = s.gamelog_active().then_some(GameLogSource::Mock);
            self.telemetry.set_gamelog(
                src,
                s.people_active(),
                s.sessions_active(),
                s.missions_active(),
            );
        } else {
            self.telemetry.stop();
            self.telemetry.set_record(false);
        }
        {
            use crate::contract::relay::RelayBackend;
            self.relay_host().set_telemetry_on(s.enabled);
        }
        self.log(
            LogLevel::Info,
            None,
            req.target.as_ref().map(|t| t.channel.as_str()),
            &if s.enabled {
                format!(
                    "Live telemetry on (port {}, game actions {})",
                    s.port,
                    if s.triggers { "allowed" } else { "off" }
                )
            } else {
                "Live telemetry off; its USER.cfg lines were released".into()
            },
        );
        // The telemetry bridge's stream follows Live telemetry's switch and channel.
        let _ = self.telemetry_bridge_sync();
        Ok(TelemetryConfigureResult {
            status: self.tele_status(),
            telemetry_line: tl,
            triggers_line: gl,
            displayinfo_line: dl,
            warnings: Vec::new(),
        })
    }

    fn telemetry_start(&self, req: ChannelRef, sink: Sink) -> CmdResult<TelemetryStatus> {
        #[cfg(test)]
        {
            // Taken out first: the hook may block, and must not hold the mock's settings.
            let hook = self.tele().start_hook.0.clone();
            if let Some(h) = hook {
                h().map_err(|m| AppError::new(ErrorCode::Internal, m))?;
            }
        }
        if !self.tele().settings.enabled {
            return Err(AppError::new(
                ErrorCode::Invalid,
                "Turn on Live telemetry under Settings > Add-ons > Live telemetry first.",
            ));
        }
        self.tele_offered(&req)?;
        self.telemetry_load_remembered();
        let rec = self.tele().settings.record_active();
        self.telemetry.set_record(rec);
        let alerts = self.tele().alerts.clone();
        self.telemetry.set_installed_packs(
            crate::contract::packs::PacksBackend::packs_store(self).sound_index(),
        );
        self.telemetry.set_alerts(&alerts);
        self.telemetry
            .set_qt_floors(Some(std::sync::Arc::new(mock_qt_floors())));
        self.telemetry
            .set_gun_names(Some(std::sync::Arc::new(mock_gun_names())));
        self.telemetry
            .set_shields(Some(crate::telemetry::Shields::Ready(std::sync::Arc::new(
                mock_shields(),
            ))));
        self.telemetry
            .set_mission_places(Some(std::sync::Arc::new(mock_places())));
        // The stream already running for the telemetry bridge: the screen takes it over.
        if !self.telemetry.attach(&req, sink.clone()) {
            self.telemetry.start_mock(req, sink);
        }
        let s = self.tele().settings;
        self.telemetry.set_gamelog(
            s.gamelog_active().then_some(GameLogSource::Mock),
            s.people_active(),
            s.sessions_active(),
            s.missions_active(),
        );
        if s.missions_active() {
            self.telemetry_farm_inputs();
        }
        Ok(self.tele_status())
    }

    fn telemetry_stop(&self) -> CmdResult<TelemetryStatus> {
        // With the telemetry bridge or the stream overlay on, or a LAN view device holding the
        // stream, the channel the screen streams goes on without it (worked out again now: the
        // wish may be older than this stream).
        self.telemetry_background_refresh();
        if !self.telemetry.detach() {
            // Forgotten only when the stream really stops (`stop` clears it too).
            self.telemetry.dial().clear_typed();
            self.telemetry.stop();
            let _ = self.telemetry_bridge_sync();
        }
        Ok(self.tele_status())
    }

    fn telemetry_bridge_prefs(&self) -> starorg_core::config::BridgePrefs {
        self.tele().bridge.clone()
    }

    fn telemetry_lan_sync(&self) {
        crate::contract::lan::LanBackend::lan_sync(self);
    }

    fn telemetry_overlay_sync(&self) {
        crate::contract::overlay::OverlayBackend::overlay_sync(self);
    }

    fn telemetry_overlay_wants(&self) -> bool {
        crate::contract::overlay::overlay_wants_background(
            &self.tele().overlay,
            self.telemetry.overlay(),
        ) || self.telemetry.game_overlay().wants_stream()
    }

    fn telemetry_bridge_activity(&self, line: &str, warn: bool) {
        let level = if warn { LogLevel::Warn } else { LogLevel::Info };
        self.log(level, None, None, line);
    }

    fn telemetry_triggers_active(&self) -> bool {
        self.tele().settings.triggers_active()
    }

    fn telemetry_bridge_save(&self, prefs: starorg_core::config::BridgePrefs) -> CmdResult<()> {
        self.tele().bridge = prefs;
        Ok(())
    }

    fn telemetry_actions(&self) -> CmdResult<TelemetryActions> {
        let on = self.tele().settings.triggers_active();
        Ok(self.telemetry.actions(on))
    }

    fn telemetry_trigger(&self, req: TelemetryTriggerRequest) -> CmdResult<TelemetryTriggerResult> {
        let on = self.tele().settings.triggers_active();
        let r = self
            .telemetry
            .trigger(&req.action, req.hold_ms, req.confirmed, on);
        if let Some(o) = &r.outcome {
            self.log(
                LogLevel::Info,
                None,
                None,
                &format!("Game action {}: {}", req.action, o.status.as_str()),
            );
        }
        Ok(r)
    }

    fn telemetry_history(&self, req: TelemetryHistoryRequest) -> CmdResult<TelemetryHistory> {
        Ok(self.telemetry.history(req.epoch, req.since_ms))
    }

    fn telemetry_passphrase(&self, req: TelemetryPassphraseRequest) -> CmdResult<TelemetryStatus> {
        self.telemetry
            .set_typed_passphrase(req.value.as_deref())
            .map_err(|m| AppError::new(ErrorCode::Invalid, m))?;
        // The mock's pretend game takes any passphrase at once (the real one: on the
        // connection that used it, `GameDialer::worked`).
        if req.value.is_some()
            && let Some(t) = self.telemetry.target()
        {
            let dial = self.telemetry.dial();
            dial.typed_taken(&crate::telemetry::TelemetryHost::channel_key(&t), None);
            dial.take_typed_taken();
        }
        self.telemetry_remember_typed(req.value.is_some())?;
        Ok(self.tele_status())
    }

    fn telemetry_tokens(&self) -> std::sync::Arc<dyn crate::tokens::TokenStore> {
        self.tele().tokens.0.clone()
    }

    fn telemetry_remember_prefs(&self) -> TelemetryPassphraseMemory {
        self.tele().remember
    }

    fn telemetry_remember_put(
        &self,
        remember: bool,
        store: Option<TokenStoreKind>,
    ) -> CmdResult<()> {
        self.tele().remember = TelemetryPassphraseMemory {
            remember,
            saved: store.is_some(),
            store,
        };
        Ok(())
    }

    fn telemetry_port_put(&self, port: u16, kept_over: Option<u16>) -> CmdResult<()> {
        let mut m = self.tele();
        m.settings.port = port;
        m.port_kept_over = kept_over;
        Ok(())
    }

    fn telemetry_port_kept_over(&self) -> Option<u16> {
        self.tele().port_kept_over
    }

    fn telemetry_record(&self, req: TelemetryRecordRequest) -> CmdResult<TelemetryStatus> {
        let active = {
            let mut m = self.tele();
            m.settings.record = req.on;
            m.settings.record_active()
        };
        self.telemetry.set_record(active);
        self.log(
            LogLevel::Info,
            None,
            None,
            if req.on {
                "Live telemetry: Record sessions on"
            } else {
                "Live telemetry: Record sessions off"
            },
        );
        Ok(self.tele_status())
    }

    fn telemetry_recordings(&self) -> CmdResult<TelemetryRecordings> {
        Ok(crate::telemetry::recordings_view(
            &self.telemetry,
            RECORDINGS_DIR.into(),
        ))
    }

    fn telemetry_recording_delete(
        &self,
        req: TelemetryRecordingRef,
    ) -> CmdResult<TelemetryRecordings> {
        self.telemetry
            .delete_recording(&req.name)
            .map_err(|m| AppError::new(ErrorCode::Busy, m))?;
        self.telemetry_recordings()
    }

    fn telemetry_replay_start(
        &self,
        req: TelemetryRecordingRef,
        sink: Sink,
    ) -> CmdResult<TelemetryStatus> {
        if !self.tele().settings.enabled {
            return Err(AppError::new(
                ErrorCode::Invalid,
                "Turn on Live telemetry under Settings > Add-ons > Live telemetry first.",
            ));
        }
        // The mock build's floors, as for the mock stream.
        self.telemetry
            .set_qt_floors(Some(std::sync::Arc::new(mock_qt_floors())));
        self.telemetry
            .set_gun_names(Some(std::sync::Arc::new(mock_gun_names())));
        self.telemetry
            .set_shields(Some(crate::telemetry::Shields::Ready(std::sync::Arc::new(
                mock_shields(),
            ))));
        self.telemetry
            .set_mission_places(Some(std::sync::Arc::new(mock_places())));
        self.telemetry
            .start_replay(&req.name, sink)
            .map_err(|m| AppError::new(ErrorCode::Invalid, m))?;
        Ok(self.tele_status())
    }

    fn telemetry_replay_control(&self, req: TelemetryReplayControl) -> CmdResult<TelemetryStatus> {
        self.telemetry
            .replay_control(req.playing, req.seek_ms, req.speed)
            .map_err(|m| AppError::new(ErrorCode::Invalid, m))?;
        Ok(self.tele_status())
    }

    fn telemetry_alerts(&self) -> CmdResult<TelemetryAlerts> {
        let a = self.tele().alerts.clone();
        // As a shipped build, whatever this one has: the samples stay one file.
        Ok(crate::telemetry::alerts_view_with(
            &self.telemetry,
            &a,
            true,
        ))
    }

    fn telemetry_alerts_configure(
        &self,
        req: TelemetryAlertSettings,
    ) -> CmdResult<TelemetryAlerts> {
        let a = crate::telemetry::alerts_normalize(&req)
            .map_err(|m| AppError::new(ErrorCode::Invalid, m))?;
        {
            let mut t = self.tele();
            if let Some(gone) = a
                .sounds
                .files()
                .find(|id| !t.sounds.iter().any(|(f, _)| f.id == *id))
            {
                return Err(AppError::new(
                    ErrorCode::Invalid,
                    format!("The sound {gone} is not in the library (deleted?)."),
                ));
            }
            t.alerts = a.clone();
        }
        self.telemetry.set_alerts(&a);
        // As a shipped build, whatever this one has: the samples stay one file.
        Ok(crate::telemetry::alerts_view_with(
            &self.telemetry,
            &a,
            true,
        ))
    }

    fn telemetry_alert_test(&self, req: TelemetryAlertTestRequest) -> CmdResult<TelemetryAlert> {
        let a = self.tele().alerts.clone();
        let packs = crate::contract::packs::PacksBackend::packs_store(self).sound_index();
        crate::telemetry::alert_test_with(&a, &packs, &req.rule)
            .map_err(|(c, m)| AppError::new(c, m))
    }

    fn telemetry_log_watches(&self) -> CmdResult<TelemetryLogWatches> {
        Ok(TelemetryLogWatches::of(self.tele().watches.clone()))
    }

    fn telemetry_log_watch_save(&self, req: TelemetryLogWatch) -> CmdResult<TelemetryLogWatches> {
        let w = req
            .checked()
            .map_err(|m| AppError::new(ErrorCode::Invalid, m))?;
        Ok(self.change_watches(|all| {
            all.retain(|x| x.slot != w.slot);
            all.push(w);
        }))
    }

    fn telemetry_log_watch_remove(
        &self,
        req: TelemetryLogWatchRef,
    ) -> CmdResult<TelemetryLogWatches> {
        Ok(self.change_watches(|all| all.retain(|x| x.slot != req.slot)))
    }

    /// Against the synthetic lines, through the same reader as the real one.
    fn telemetry_log_watch_test(
        &self,
        req: TelemetryLogWatchTest,
    ) -> CmdResult<TelemetryLogWatchResult> {
        use starorg_telemetry::gamelog::{mock, watch};
        let lines = mock::session_lines(MOCK_LOG_MS, false).join("\n") + "\n";
        watch::scan_bytes(lines.as_bytes(), &req.pattern)
            .map_err(|m| AppError::new(ErrorCode::Invalid, m))
    }

    fn telemetry_sounds(&self) -> CmdResult<TelemetrySoundLibrary> {
        Ok(mock_sound_view(&self.tele().sounds))
    }

    /// No dialog: a short synthetic beep, a little longer each time (so never the same sound).
    fn telemetry_sound_import(&self) -> CmdResult<TelemetrySoundLibrary> {
        use starorg_core::telemetry::sound_library as lib;
        let mut t = self.tele();
        let n = t.sounds.len() as u32 + 1;
        let bytes = lib::synth_wav(200 + 100 * n, 8000);
        let refused = |e: lib::LibraryError| AppError::new(ErrorCode::Invalid, e.to_string());
        let f = lib::check(&bytes, &format!("Mock beep {n}")).map_err(refused)?;
        let files: Vec<_> = t.sounds.iter().map(|(f, _)| f.clone()).collect();
        lib::room_for(&files, &f).map_err(refused)?;
        t.sounds.push((f, bytes));
        Ok(mock_sound_view(&t.sounds))
    }

    fn telemetry_sound_rename(
        &self,
        req: TelemetrySoundRename,
    ) -> CmdResult<TelemetrySoundLibrary> {
        let mut t = self.tele();
        let name = starorg_core::telemetry::sound_library::clean_name(&req.name);
        if name.is_empty() {
            return Err(AppError::new(ErrorCode::Invalid, "A name is needed."));
        }
        let (f, _) = t
            .sounds
            .iter_mut()
            .find(|(f, _)| f.id == req.id)
            .ok_or_else(|| AppError::new(ErrorCode::NotFound, format!("No sound {}", req.id)))?;
        f.name = name;
        Ok(mock_sound_view(&t.sounds))
    }

    fn telemetry_sound_delete(&self, req: TelemetrySoundRef) -> CmdResult<TelemetrySoundLibrary> {
        let (view, alerts) = {
            let mut t = self.tele();
            let before = t.sounds.len();
            t.sounds.retain(|(f, _)| f.id != req.id);
            if t.sounds.len() == before {
                return Err(AppError::new(
                    ErrorCode::NotFound,
                    format!("No sound {}", req.id),
                ));
            }
            let changed = t.alerts.sounds.forget_file(&req.id);
            (
                mock_sound_view(&t.sounds),
                changed.then(|| t.alerts.clone()),
            )
        };
        if let Some(a) = alerts {
            self.telemetry.set_alerts(&a);
        }
        Ok(view)
    }

    fn telemetry_sound_data(&self, req: TelemetrySoundRef) -> CmdResult<TelemetrySoundData> {
        let t = self.tele();
        let (f, bytes) = t
            .sounds
            .iter()
            .find(|(f, _)| f.id == req.id)
            .ok_or_else(|| AppError::new(ErrorCode::NotFound, format!("No sound {}", req.id)))?;
        Ok(TelemetrySoundData {
            id: f.id.clone(),
            mime: f.format.mime().into(),
            data: starorg_core::assetcache::base64(bytes),
        })
    }
}

/// A made-up name for one of the mock ship's two guns; the other shows its tidied class.
pub fn mock_gun_names() -> starorg_telemetry::guns::GunNames {
    starorg_telemetry::guns::GunNames::from_game_weapons(&serde_json::json!({"shipWeapons": [
        {"recordName": "EntityClassDefinition.MOCK_LaserRepeater_S2", "name": "Mock Badger Repeater"}
    ]}))
    .expect("one gun")
}

/// A made-up shield fitted twice on the mock ship: 8 s after a hit, 14 s from nothing.
pub fn mock_shields() -> starorg_telemetry::shields::ShieldTable {
    use starorg_core::model::{Component, Ship};
    let shield: Component = serde_json::from_value(serde_json::json!({
        "recordName": "EntityClassDefinition.MOCK_Shield_S1", "category": "shields", "size": 1,
        "stats": {"DamagedRegenDelay": 8.0, "DownedRegenDelay": 14.0}
    }))
    .expect("a shield");
    let ship: Ship = serde_json::from_value(serde_json::json!({
        "recordName": "EntityClassDefinition.MOCK_Gladius",
        "loadout": {"shields": [{"item": "MOCK_Shield_S1", "size": 1, "count": 2}]}
    }))
    .expect("a ship");
    starorg_telemetry::shields::ShieldTable::build(&[shield], &[ship]).expect("one shield")
}

/// Made-up places for the mock's contracts: one the mock step names, one of a title, and one
/// without a system (never linked).
pub fn mock_places() -> starorg_telemetry::gamelog::missions::places::PlaceIndex {
    starorg_telemetry::gamelog::missions::places::PlaceIndex::build(
        &serde_json::json!({"locations": [
            {"displayName": "Mock Harbor", "recordName": "StarMapObject.Mock1_Harbor", "type": "Manmade", "system": "Stanton"},
            {"displayName": "Mock Depot", "recordName": "StarMapObject.Mock2_Depot", "type": "Outpost", "system": "Stanton"},
            {"displayName": "Mock Beacon", "recordName": "StarMapObject.Mock_Beacon", "type": "Manmade", "system": null}
        ]}),
        &starorg_core::ini::StockIni::parse(Vec::new()),
        &[],
    )
    .expect("three places")
}

/// The mock stream's body ("Mock Planet") with a made-up quantum floor of 3,200 m, above the
/// mock ship's altitude: the cockpit's "Too low" state in a mock build.
pub fn mock_qt_floors() -> starorg_telemetry::qtfloor::QtFloors {
    starorg_telemetry::qtfloor::QtFloors {
        min_m: Some(2000.0),
        bodies: vec![starorg_telemetry::qtfloor::QtBody {
            id: "mockplanet".into(),
            name: Some("mock planet".into()),
            label: "Mock Planet".into(),
            air_m: Some(3200.0),
            gas_giant: false,
        }],
    }
}
