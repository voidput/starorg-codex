//! Live telemetry on the real backend (experimental; docs/plans/specs/live-telemetry.md):
//! the `[experimental]` switches in `config.toml`, the channel's `USER.cfg` lines through
//! `starorg_core::telemetry`, and the stream over [`crate::telemetry::TelemetryHost`].
//!
//! The schema comes from the channel's own `Bin64/StarCitizen.exe` the first time a build is
//! streamed (a scan of a few seconds) and is cached in `<cache>/telemetry/` (Settings >
//! Storage counts it; three builds are kept). Only `127.0.0.1` is ever contacted.
//!
//! With "Record sessions" on, streams are recorded to `<data>/telemetry/recordings/`
//! (`starorg_core::storage::telemetry_recordings_dir`, Settings > Storage and help counts it, capped by
//! `starorg_telemetry::record::Caps`) and can be replayed into the screen.
//!
//! "Read Game.log events" follows the streamed channel's own `Game.log` (read only, the
//! bytes added since the last poll); "People" keeps the handles it names in memory. Neither
//! writes a file, and no handle goes into the Activity log. "Shard history" (its own switch,
//! under Game.log events) is the one that writes: the shards joined, in
//! `<data>/telemetry/sessions/history.json` (no address, port, session id or handle; Settings >
//! Storage counts it), with the channel's `logbackups/` read in. "Missions" (its own switch)
//! writes the contracts that ended to `<data>/telemetry/missions/runs.json` (a one-way key,
//! the contract's name, title and type, times, result; no mission id, handle or amount;
//! Settings > Storage and help counts it).

use super::convert::{err, path_text};
use super::{Found, RealBackend, io};
use crate::contract::telemetry::*;
use crate::contract::types::*;
use crate::telemetry::{GameLogSource, Shields};
use starorg_core::apply::Target;
use starorg_core::cache::{self, KeyInputs};
use starorg_core::config::Config;
use starorg_core::discovery::Channel;
use starorg_core::model::GameData;
use starorg_core::telemetry::sound_library::{self, Library, LibraryError};
use starorg_core::telemetry::watches::{log_watches, set_log_watches};
use starorg_core::telemetry::{self as gate, Settings};
use starorg_core::usercfg::{self, TELEMETRY, TELEMETRY_DISPLAYINFO, TELEMETRY_TRIGGERS};
use starorg_telemetry::client::LoopbackAddr;
use starorg_telemetry::schema::{self, CacheKey};
use starorg_telemetry::shields::ShieldTable;
use std::sync::Arc;

/// The sound file dialog's filter (the content decides, not the extension).
const SOUND_FILTER: super::FileFilter = super::FileFilter {
    name: "Sound (WAV, Ogg, MP3)",
    extensions: &["wav", "ogg", "oga", "opus", "mp3"],
};

fn sound_err(e: LibraryError) -> AppError {
    match e {
        LibraryError::NotFound(m) => err(ErrorCode::NotFound, format!("No sound {m}")),
        LibraryError::Refused(m) => err(ErrorCode::Invalid, m),
        LibraryError::Io(e) => io(e),
    }
}

/// The library as the settings show it.
pub(crate) fn sound_view(lib: &Library) -> TelemetrySoundLibrary {
    TelemetrySoundLibrary {
        files: lib.list(),
        max_files: sound_library::MAX_FILES as u32,
        max_bytes: sound_library::MAX_BYTES,
        max_duration_ms: sound_library::MAX_DURATION_MS,
        path: path_text(lib.dir()),
    }
}

/// How long the owned blueprints the missions view joins are reused before they are read from
/// disk again.
pub const MISSION_OWNED_TTL: std::time::Duration = std::time::Duration::from_secs(30);

/// A displayinfo line that could not be written or taken out, as a warning (the other lines
/// went on; the switch is not refused for an optional line).
fn displayinfo_warning(channel: &str, c: &gate::CfgChange) -> Option<String> {
    match &c.displayinfo {
        gate::LineChange::Failed { reason } => Some(format!(
            "{channel}: USER.cfg not changed for {}: {reason}",
            TELEMETRY_DISPLAYINFO.line
        )),
        _ => None,
    }
}

impl RealBackend {
    /// The quantum floors of `target`'s build: its cached `game-bodies` (never an extraction;
    /// "Read game data" reads it), `None` while it is not read.
    fn qt_floors_of(
        &self,
        target: &ChannelRef,
    ) -> Option<Arc<starorg_telemetry::qtfloor::QtFloors>> {
        let (tools, ch) = self.shop_tools(Some(target));
        let doc = tools.cached_bodies(ch.as_deref()?)?;
        starorg_telemetry::qtfloor::QtFloors::from_game_bodies(&doc).map(Arc::new)
    }

    /// The names of `target`'s build for ship guns: its cached `game-weapons`, on the same terms.
    fn gun_names_of(&self, target: &ChannelRef) -> Option<Arc<starorg_telemetry::guns::GunNames>> {
        let (tools, ch) = self.shop_tools(Some(target));
        let doc = tools.cached_weapons(ch.as_deref()?)?;
        starorg_telemetry::guns::GunNames::from_game_weapons(&doc).map(Arc::new)
    }

    /// The shields of `target`'s build and which each ship has when bought: from the game data in
    /// memory, else from its cache entry (never an extraction) once a frame has shield faces. That
    /// read keeps nothing but the shields, so a stream does not hold the build's game data.
    fn shields_of(&self, target: &ChannelRef) -> Option<Shields> {
        let (f, ch) = self.telemetry_target(target).ok()?;
        let id = f.id.clone()?;
        let inputs = KeyInputs::local(&ch.fingerprint().ok()?, &self.ctx().starbreaker_commit);
        let build = inputs.key();
        let table = |d: &GameData| ShieldTable::build(&d.components, &d.ships);
        let slot = (id.clone(), ch.name.clone());
        let held = self.mem().data.get(&slot).cloned();
        if let Some(d) = held.filter(|d| d.key == build) {
            return table(&d.game_data).map(|t| Shields::Ready(Arc::new(t)));
        }
        if !self.ctx().use_cache {
            return None;
        }
        let folder = self.dirs().channel_cache(&id, &ch.name);
        let min_keys = self.ctx().min_stock_keys;
        Some(Shields::Later {
            build,
            read: Box::new(move || table(&cache::load(&folder, &inputs, min_keys).ok()?.game_data)),
        })
    }

    /// The places of `target`'s star map, for its open contracts: its cached `game-starmap`, on
    /// the same terms, with the strings and contracts loaded or cached for it.
    fn mission_places_of(
        &self,
        target: &ChannelRef,
    ) -> Option<Arc<starorg_telemetry::gamelog::missions::places::PlaceIndex>> {
        // Only the missions view reads them; without it the game data stays unloaded.
        if !self.telemetry_settings().missions_active() {
            return None;
        }
        let (tools, ch) = self.shop_tools(Some(target));
        let doc = tools.cached_starmap(ch.as_deref()?)?;
        let (f, ch) = self.telemetry_target(target).ok()?;
        let d = self.loaded(&f, &ch, false).ok()?;
        starorg_telemetry::gamelog::missions::places::PlaceIndex::build(
            &doc,
            &d.stock,
            &d.game_data.contracts,
        )
        .map(Arc::new)
    }

    /// Hand the stream what `target`'s cached game data adds to its frames and contracts.
    fn set_frame_data(&self, target: &ChannelRef) {
        self.telemetry.set_qt_floors(self.qt_floors_of(target));
        self.telemetry.set_gun_names(self.gun_names_of(target));
        self.telemetry
            .set_mission_places(self.mission_places_of(target));
        // After the places, which may have loaded the game data.
        self.telemetry.set_shields(self.shields_of(target));
    }

    /// Game data (`read`) for a replay of `name`: of the channel the screen streamed last (the
    /// selected one), else of the recording's own channel at the first install that has it.
    /// `None` when neither is known or its data is not read.
    fn for_replay<T>(
        &self,
        target: Option<&ChannelRef>,
        name: &str,
        read: impl Fn(&ChannelRef) -> Option<T>,
    ) -> Option<T> {
        if let Some(t) = target {
            return read(t);
        }
        let dir = self.telemetry.recordings_dir()?;
        let channel = starorg_telemetry::record::info(&dir, name).ok()?.channel?;
        self.installs().iter().find_map(|f| {
            f.install.channels.iter().find(|c| c.name == channel)?;
            read(&ChannelRef {
                install: f.ui_id(),
                channel: channel.clone(),
            })
        })
    }

    /// The streamed channel's quantum floors, gun names, places and shields again (after
    /// "Read game data").
    pub(super) fn telemetry_game_data_refresh(&self) {
        if let Some(t) = self.telemetry.target() {
            self.set_frame_data(&t);
        }
    }

    /// The owned blueprints as Apply picks them for `data` (the channel's character setting
    /// over the stored sets; read only, no log scan), read again at most every
    /// [`MISSION_OWNED_TTL`]. `None`: no set stored or it cannot be read.
    fn mission_owned(
        &self,
        data: &std::path::Path,
        d: &super::LoadedData,
    ) -> Option<starorg_core::blueprints::Selection> {
        use starorg_core::blueprints;
        if let Some((dir, at, sel)) = &self.mem().mission_owned
            && dir == data
            && at.elapsed() < MISSION_OWNED_TTL
        {
            return sel.clone();
        }
        let sel = if blueprints::dir(data).is_dir() {
            let choice = blueprints::active_setting(data).ok().flatten();
            blueprints::select_setting(data, choice.as_deref())
                .ok()
                .map(|mut s| {
                    s.resolve_names(&super::resolver_for(d));
                    s
                })
        } else {
            None
        };
        self.mem().mission_owned =
            Some((data.to_path_buf(), std::time::Instant::now(), sel.clone()));
        sel
    }

    fn telemetry_settings(&self) -> Settings {
        gate::settings(&self.config())
    }

    fn telemetry_alert_settings(&self) -> gate::AlertSettings {
        gate::alert_settings(&self.config())
    }

    /// The user's own alert sounds (`<data>/telemetry/sounds/`).
    fn sound_library(&self) -> Library {
        Library::new(starorg_core::storage::telemetry_sounds_dir(self.dirs()))
    }

    fn telemetry_channel(f: &Found, ch: &Channel) -> TelemetryChannel {
        let cfg = usercfg::locate(&ch.dir).ok();
        let text = cfg.as_ref().and_then(|t| usercfg::read(t).ok()).flatten();
        let offered = gate::eligible(ch).map_err(|e| e.to_string());
        TelemetryChannel {
            install: f.ui_id(),
            channel: ch.name.clone(),
            game_version: ch
                .build
                .as_ref()
                .and_then(|b| b.game_version)
                .map(|v| v.to_string()),
            offered: offered.is_ok(),
            reason: offered.err(),
            user_cfg: cfg
                .map(|t| path_text(&t.path))
                .unwrap_or_else(|| path_text(&ch.dir.join("USER.cfg"))),
            telemetry_line: TelemetryCfgLine::of(text.as_deref(), &TELEMETRY),
            triggers_line: TelemetryCfgLine::of(text.as_deref(), &TELEMETRY_TRIGGERS),
            displayinfo_line: TelemetryCfgLine::of(text.as_deref(), &TELEMETRY_DISPLAYINFO),
            exe_found: gate::game_exe(ch).ok().flatten().is_some(),
        }
    }

    fn telemetry_view(&self) -> TelemetryStatus {
        // The port mismatch the dialer noted goes to Activity (ports only).
        self.telemetry_dial_log();
        let s: TelemetrySettings = self.telemetry_settings().into();
        let channels = self
            .installs()
            .iter()
            .flat_map(|f| {
                f.install
                    .channels
                    .iter()
                    .map(|ch| Self::telemetry_channel(f, ch))
            })
            .collect();
        let os = gate::HelpOs::current();
        let discovery = self.telemetry.discovery();
        TelemetryStatus {
            settings: s,
            channels,
            help_os: os,
            env_help: gate::env_help(os, gate::DEFAULT_PORT),
            endpoint: discovery
                .as_ref()
                .and_then(|d| d.dialling.clone())
                .unwrap_or_else(|| gate::endpoint(gate::DEFAULT_PORT).to_string()),
            discovery,
            link: self.telemetry.screen_link(),
            streaming: self.telemetry.screen_target(),
            session: self.telemetry.session(),
            schema: self.telemetry.schema(),
            ui_hz: starorg_telemetry::frames::UI_HZ,
            dangerous: crate::telemetry::dangerous(),
            mock: false,
            replay: self.telemetry.replay_state(),
            recording: self.telemetry.recording(),
            record_error: self.telemetry.record_error(),
            passphrase_memory: self.telemetry_remember_prefs(),
            port_kept_over: gate::port_pin(&self.config()),
        }
    }

    fn telemetry_recordings_view(&self) -> TelemetryRecordings {
        crate::telemetry::recordings_view(
            &self.telemetry,
            path_text(&starorg_core::storage::telemetry_recordings_dir(
                self.dirs(),
            )),
        )
    }

    /// The channel, refused (`invalid`) unless its build is offered.
    fn telemetry_target(&self, r: &ChannelRef) -> CmdResult<(Found, Channel)> {
        let f = self.resolve(r)?;
        let ch = f.channel(&r.channel)?.clone();
        gate::eligible(&ch).map_err(|e| err(ErrorCode::Invalid, e.to_string()))?;
        Ok((f, ch))
    }

    /// Release the lines of every registered channel but `keep` (`<install-id>/<CHANNEL>`):
    /// all of them when switching off, the others when the lines move to `keep`. Only one
    /// channel carries the lines, so neither line stays in a USER.cfg the app no longer
    /// streams from. Failures become warnings.
    fn telemetry_release_others(&self, keep: Option<&str>) -> Vec<String> {
        let off = Settings {
            enabled: false,
            ..Settings::default()
        };
        let mut warnings = Vec::new();
        for f in self.installs() {
            // A ledger names registered installs only (`<install-id>/<CHANNEL>`).
            if f.id.is_none() {
                continue;
            }
            for ch in &f.install.channels {
                let me = Target::new(&f.install, f.id.clone(), ch).channel_ref();
                if keep == Some(me.as_str()) {
                    continue;
                }
                match gate::configure_user_cfg(self.dirs(), &ch.dir, &me, &off, false) {
                    Ok(c) => warnings.extend(displayinfo_warning(&ch.name, &c)),
                    Err(e) => warnings.push(format!("{}: USER.cfg not changed: {e}", ch.name)),
                }
            }
        }
        warnings
    }

    /// Undo what a failed configure may have done to the target's USER.cfg before the error:
    /// a line `before` did not want is released again (best effort; the error is reported).
    fn telemetry_cfg_rollback(&self, ch: &Channel, me: &str, before: &Settings, now: &Settings) {
        let wanted_now =
            now.enabled && !before.enabled || now.triggers_active() && !before.triggers_active();
        if wanted_now {
            let _ = gate::configure_user_cfg(self.dirs(), &ch.dir, me, before, false);
        }
    }

    /// Start, keep or stop the Game.log reader of the running stream to match `s`.
    fn telemetry_gamelog_sync(&self, s: &Settings) {
        let source = s
            .gamelog_active()
            .then(|| self.telemetry.target())
            .flatten()
            .and_then(|t| {
                let f = self.resolve(&t).ok()?;
                Some(GameLogSource::Channel(
                    f.channel(&t.channel).ok()?.dir.clone(),
                ))
            });
        self.telemetry.set_log_watches(log_watches(&self.config()));
        self.telemetry.set_gamelog(
            source,
            s.people_active(),
            s.sessions_active(),
            s.missions_active(),
        );
        if s.missions_active() {
            // The farm's ready alert uses the same timers and titles as the panel.
            self.telemetry_farm_inputs();
        }
    }

    /// The build's schema: from `<cache>/telemetry/` when there, else scanned from the exe.
    fn telemetry_schema(&self, ch: &Channel) -> Result<schema::Schema, String> {
        let dir = starorg_core::storage::telemetry_dir(self.dirs());
        let exe = gate::game_exe(ch).map_err(|e| e.to_string())?;
        let key = ch
            .build
            .as_ref()
            .and_then(CacheKey::for_build)
            .or_else(|| exe.as_deref().and_then(|e| CacheKey::for_exe(e).ok()));
        let Some(key) = key else {
            return Err(format!(
                "{} has no build_manifest.id and no Bin64/StarCitizen.exe to read the telemetry schema from",
                ch.name
            ));
        };
        if let Some(s) = schema::load_cached(&dir, &key) {
            return Ok(s);
        }
        let Some(exe) = exe else {
            return Err(format!(
                "{} has no Bin64/StarCitizen.exe to read the telemetry schema from",
                ch.name
            ));
        };
        let s = schema::load_or_extract(&exe, &dir, &key).map_err(|e| e.to_string())?;
        self.sizes_changed();
        Ok(s)
    }
}

impl RealBackend {
    /// Change the saved watches; the running reader follows.
    fn change_watches(
        &self,
        f: impl FnOnce(&mut Vec<TelemetryLogWatch>),
    ) -> CmdResult<TelemetryLogWatches> {
        let _cfg = self.config_lock();
        let mut cfg = Config::load(self.dirs()).map_err(io)?;
        let mut all = log_watches(&cfg);
        f(&mut all);
        all.sort_by_key(|w| w.slot);
        set_log_watches(&mut cfg, &all);
        cfg.save(self.dirs()).map_err(io)?;
        self.telemetry.set_log_watches(all.clone());
        Ok(TelemetryLogWatches::of(all))
    }
}

impl TelemetryBackend for RealBackend {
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
        if !crate::lan::sounds::chosen(&self.telemetry_alert_settings(), id) {
            return None;
        }
        let (f, bytes) = self.sound_library().read(id).ok()?;
        Some((f.format, bytes))
    }
    fn telemetry_cockpit_doc(&self) -> Option<crate::contract::cockpit::CockpitDoc> {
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
        use crate::contract::plugins::PluginBackend;
        self.plugins_packages()
            .map(|p| p.values())
            .unwrap_or_default()
    }
    fn telemetry_host(&self) -> &crate::telemetry::TelemetryHost {
        &self.telemetry
    }

    /// From the streamed channel's game data, only when it is already loaded or cached (never
    /// an extraction); its role text from the stock strings. No file of its own, no download.
    fn telemetry_ship_caps(&self, class_name: &str) -> Option<TelemetryShipCaps> {
        use starorg_telemetry::shipcaps::{CapTable, class_of};
        let target = self.telemetry.target()?;
        let (f, ch) = self.telemetry_target(&target).ok()?;
        let d = self.loaded(&f, &ch, false).ok()?;
        let role = |s: &starorg_core::model::Ship| {
            let key = starorg_core::model::loc_key(s.loc.role.as_deref()?)?;
            d.stock.value(key)
        };
        let ships = d
            .game_data
            .ships
            .iter()
            .filter(|s| class_of(&s.record_name) == Some(class_name))
            .map(|s| (s, role(s)));
        CapTable::build(ships).get(class_name).copied()
    }

    /// Same source as [`Self::telemetry_ship_caps`]: loaded or cached game data only.
    fn telemetry_ship_classes(&self) -> Vec<String> {
        use starorg_telemetry::shipcaps::class_of;
        let Some(target) = self.telemetry.target() else {
            return Vec::new();
        };
        let Ok((f, ch)) = self.telemetry_target(&target) else {
            return Vec::new();
        };
        let Ok(d) = self.loaded(&f, &ch, false) else {
            return Vec::new();
        };
        let set: std::collections::BTreeSet<&str> = d
            .game_data
            .ships
            .iter()
            .filter_map(|s| class_of(&s.record_name))
            .collect();
        set.into_iter().map(str::to_owned).collect()
    }

    /// Same game data source as [`Self::telemetry_ship_caps`] (loaded or cached only; the
    /// index is built once per build), and the owned blueprints as Apply picks them: the
    /// channel's character setting over the stored sets (read only, no log scan here).
    /// The owned selection is read from disk at most every [`MISSION_OWNED_TTL`] per channel
    /// data folder (the panel asks every 2 s).
    fn telemetry_mission_join(&self) -> Option<MissionJoin> {
        use starorg_core::enhance::owned::{NoneOwned, OwnedBlueprints};
        let target = self.telemetry.target()?;
        let (f, ch) = self.telemetry_target(&target).ok()?;
        let d = self.loaded(&f, &ch, false).ok()?;
        let data = self.data_dir(&f, &ch);
        let owned: Box<dyn OwnedBlueprints> = match self.mission_owned(&data, &d) {
            Some(s) => Box::new(s),
            None => Box::new(NoneOwned),
        };
        Some(MissionJoin {
            index: d.missions_index(),
            owned,
        })
    }

    fn telemetry_missions_index(
        &self,
    ) -> Option<std::sync::Arc<starorg_telemetry::gamelog::missions::details::MissionsIndex>> {
        let target = self.telemetry.target()?;
        let (f, ch) = self.telemetry_target(&target).ok()?;
        Some(self.loaded(&f, &ch, false).ok()?.missions_index())
    }

    /// Same source as [`Self::telemetry_ship_caps`]: loaded or cached game data only.
    fn telemetry_contract_timers(
        &self,
    ) -> std::collections::BTreeMap<String, starorg_telemetry::gamelog::missions::cooldowns::Timer>
    {
        use starorg_telemetry::gamelog::missions::cooldowns::gamedata_timers;
        let Some(target) = self.telemetry.target() else {
            return Default::default();
        };
        let Ok((f, ch)) = self.telemetry_target(&target) else {
            return Default::default();
        };
        let Ok(d) = self.loaded(&f, &ch, false) else {
            return Default::default();
        };
        gamedata_timers(&d.game_data.contracts)
    }

    /// `[mission_cooldowns]` in `config.toml` (written by hand; Settings has no editor).
    fn telemetry_cooldown_overrides(
        &self,
    ) -> starorg_telemetry::gamelog::missions::cooldowns::Overrides {
        use starorg_telemetry::gamelog::missions::cooldowns::{CONFIG_TABLE, overrides_from_json};
        self.config()
            .extra
            .get(CONFIG_TABLE)
            .and_then(|t| serde_json::to_value(t).ok())
            .map(|v| overrides_from_json(&v))
            .unwrap_or_default()
    }

    fn telemetry_sessions_cleared(&self) {
        self.sizes_changed();
        self.log(
            LogLevel::Info,
            None,
            None,
            "Live telemetry: session history cleared",
        );
    }

    fn telemetry_mission_history_cleared(&self) {
        self.sizes_changed();
        self.log(
            LogLevel::Info,
            None,
            None,
            "Live telemetry: mission history cleared",
        );
    }

    fn telemetry_status(&self) -> CmdResult<TelemetryStatus> {
        Ok(self.telemetry_view())
    }

    fn telemetry_configure(
        &self,
        req: TelemetryConfigureRequest,
    ) -> CmdResult<TelemetryConfigureResult> {
        let s: Settings = req.settings.into();
        // The channel first: nothing is saved for one that is not offered.
        let target = match (&req.target, s.enabled) {
            (Some(t), true) => Some(self.telemetry_target(t)?),
            // Off never fails on the channel: a channel gone since is released with the rest.
            (Some(t), false) => self.resolve(t).ok().and_then(|f| {
                let ch = f.channel(&t.channel).ok()?.clone();
                Some((f, ch))
            }),
            (None, true) => {
                return Err(err(
                    ErrorCode::Invalid,
                    "Pick the channel whose USER.cfg gets the telemetry line.",
                ));
            }
            (None, false) => None,
        };
        let mut cfg_writes = self.config_lock();
        let mut cfg = Config::load(self.dirs()).map_err(io)?;
        let before = gate::settings(&cfg);
        // "Record sessions" has its own command: a configure keeps what is saved.
        let s = Settings {
            record: before.record,
            ..s
        };
        // A port typed in Settings is a new choice: "Keep" was an answer about the old one.
        let kept_over = gate::port_pin(&cfg).filter(|_| s.port == before.port);
        gate::set_settings(&mut cfg, &s).map_err(|m| err(ErrorCode::Invalid, m))?;
        gate::set_port_pin(&mut cfg, kept_over);
        let (mut tl, mut gl, mut dl) = (None, None, None);
        let warnings = if s.enabled {
            let Some((mut f, ch)) = target else {
                unreachable!("refused above without a target");
            };
            // USER.cfg first, `config.toml` only once it took: a failed write (lock busy,
            // file not ours, too big) leaves the switches as they were, so the switch and
            // the file never disagree.
            if f.id.is_none() {
                // Registering saves `config.toml` itself: load it again, or the save below
                // would drop the install it just added.
                drop(cfg_writes);
                self.register(&mut f)?;
                cfg_writes = self.config_lock();
                cfg = Config::load(self.dirs()).map_err(io)?;
                gate::set_settings(&mut cfg, &s).map_err(|m| err(ErrorCode::Invalid, m))?;
                gate::set_port_pin(&mut cfg, kept_over);
            }
            let me = Target::new(&f.install, f.id.clone(), &ch).channel_ref();
            let c = gate::configure_user_cfg(self.dirs(), &ch.dir, &me, &s, req.replace_other)
                .map_err(|e| {
                    self.telemetry_cfg_rollback(&ch, &me, &before, &s);
                    err(ErrorCode::Busy, format!("USER.cfg not changed: {e}"))
                })?;
            if let Err(e) = cfg.save(self.dirs()) {
                self.telemetry_cfg_rollback(&ch, &me, &before, &s);
                return Err(io(e));
            }
            drop(cfg_writes);
            tl = Some(TelemetryLineChange::of(TELEMETRY.line, &c.telemetry));
            gl = Some(TelemetryLineChange::of(
                TELEMETRY_TRIGGERS.line,
                &c.triggers,
            ));
            dl = Some(TelemetryLineChange::of(
                TELEMETRY_DISPLAYINFO.line,
                &c.displayinfo,
            ));
            let mut warnings: Vec<String> = displayinfo_warning(&ch.name, &c).into_iter().collect();
            // The lines live in the target's USER.cfg only: a changed channel must not
            // leave them (the triggers line above all) in another one.
            warnings.extend(self.telemetry_release_others(Some(&me)));
            warnings
        } else {
            // Off is saved first and always wins: the stream and the trigger gate read
            // `config.toml`, and a USER.cfg that cannot be changed is only a warning.
            cfg.save(self.dirs()).map_err(io)?;
            drop(cfg_writes);
            self.telemetry.stop();
            self.telemetry.set_record(false);
            self.sizes_changed();
            let mut keep = None;
            let mut warnings = Vec::new();
            if let Some((f, ch)) = &target
                && f.id.is_some()
            {
                let me = Target::new(&f.install, f.id.clone(), ch).channel_ref();
                match gate::configure_user_cfg(self.dirs(), &ch.dir, &me, &s, false) {
                    Ok(c) => {
                        tl = Some(TelemetryLineChange::of(TELEMETRY.line, &c.telemetry));
                        gl = Some(TelemetryLineChange::of(
                            TELEMETRY_TRIGGERS.line,
                            &c.triggers,
                        ));
                        dl = Some(TelemetryLineChange::of(
                            TELEMETRY_DISPLAYINFO.line,
                            &c.displayinfo,
                        ));
                        warnings.extend(displayinfo_warning(&ch.name, &c));
                    }
                    Err(e) => warnings.push(format!("{}: USER.cfg not changed: {e}", ch.name)),
                }
                keep = Some(me);
            }
            warnings.extend(self.telemetry_release_others(keep.as_deref()));
            warnings
        };
        if s.enabled {
            self.telemetry_gamelog_sync(&s);
        }
        // A running stream follows a changed port at once.
        self.telemetry
            .set_port_prefs(crate::telemetry_dial::PortPrefs {
                settings_port: s.port,
                kept_over,
            });
        // The telemetry relay counts only while Live telemetry is on: as saved now, read with
        // the host's switch lock, so a configure racing this one never leaves it on over a
        // switch saved off.
        {
            use crate::contract::relay::RelayBackend;
            self.relay_host()
                .sync_telemetry_on(|| self.relay_telemetry_on());
        }
        let channel = req.target.as_ref().map(|t| t.channel.as_str());
        self.log(
            LogLevel::Info,
            None,
            channel,
            &if s.enabled {
                format!(
                    "Live telemetry on (127.0.0.1:{}, game actions {}, Game.log events {}{}{}{})",
                    s.port,
                    if s.triggers { "allowed" } else { "off" },
                    if s.gamelog { "on" } else { "off" },
                    if s.people_active() { ", people on" } else { "" },
                    if s.sessions_active() {
                        ", shard history on"
                    } else {
                        ""
                    },
                    if s.missions_active() {
                        ", missions on"
                    } else {
                        ""
                    }
                )
            } else {
                "Live telemetry off; its USER.cfg lines were released".into()
            },
        );
        for w in &warnings {
            self.log(LogLevel::Warn, None, None, w);
        }
        // The telemetry bridge's stream follows Live telemetry's switch and channel.
        if let Err(e) = self.telemetry_bridge_sync() {
            self.log(
                LogLevel::Warn,
                None,
                None,
                &format!("Telemetry bridge: stream not started: {}", e.message),
            );
        }
        // Missions turned on while a stream runs: its contracts get their places too.
        if self.telemetry_settings().missions_active() && self.telemetry.mission_places().is_none()
        {
            self.telemetry_game_data_refresh();
        }
        Ok(TelemetryConfigureResult {
            status: self.telemetry_view(),
            telemetry_line: tl,
            triggers_line: gl,
            displayinfo_line: dl,
            warnings,
        })
    }

    fn telemetry_start(&self, req: ChannelRef, sink: Sink) -> CmdResult<TelemetryStatus> {
        let s = self.telemetry_settings();
        if !s.enabled {
            return Err(err(
                ErrorCode::Invalid,
                "Turn on Live telemetry under Settings > Add-ons > Live telemetry first.",
            ));
        }
        let (_, ch) = self.telemetry_target(&req)?;
        self.set_frame_data(&req);
        // Loopback only, always (the dialer refuses any other host too).
        LoopbackAddr::from_socket_addr(gate::endpoint(s.port))
            .map_err(|e| err(ErrorCode::Invalid, e.to_string()))?;
        self.telemetry.set_record(s.record_active());
        self.telemetry.set_installed_packs(
            crate::contract::packs::PacksBackend::packs_store(self).sound_index(),
        );
        for w in self.telemetry.set_alerts(&self.telemetry_alert_settings()) {
            self.log(
                LogLevel::Warn,
                None,
                None,
                &format!("Alert rule override skipped: {w}"),
            );
        }
        // The stream already running for the telemetry bridge: the screen takes it over (no
        // second start, no gap for the bridge's clients).
        if self.telemetry.attach(&req, sink.clone()) {
            self.telemetry_gamelog_sync(&s);
            return Ok(self.telemetry_view());
        }
        match self.telemetry_schema(&ch) {
            Ok(schema) => {
                self.log(
                    LogLevel::Info,
                    None,
                    Some(&ch.name),
                    &format!(
                        "Live telemetry: looking for the game on this PC (schema {})",
                        schema.key()
                    ),
                );
                // Where the game listens and its passphrase (5.0.203+) are found on every
                // attempt (crate::telemetry_dial); the passphrase goes only to the game's
                // loopback service and is never logged.
                self.telemetry_load_remembered();
                let prefs = crate::telemetry_dial::PortPrefs {
                    settings_port: s.port,
                    kept_over: gate::port_pin(&self.config()),
                };
                self.telemetry
                    .start_game(req, Arc::new(schema), ch.dir.clone(), prefs, sink);
            }
            Err(reason) => {
                self.log(
                    LogLevel::Warn,
                    None,
                    Some(&ch.name),
                    &format!("Live telemetry: no schema: {reason}"),
                );
                self.telemetry.no_schema(req, reason, &sink);
            }
        }
        // Game.log needs no schema: it runs with or without the stream.
        if s.gamelog_active() {
            self.telemetry.set_log_watches(log_watches(&self.config()));
            self.telemetry.set_gamelog(
                Some(GameLogSource::Channel(ch.dir.clone())),
                s.people_active(),
                s.sessions_active(),
                s.missions_active(),
            );
            if s.missions_active() {
                self.telemetry_farm_inputs();
            }
            self.log(
                LogLevel::Info,
                None,
                Some(&ch.name),
                "Live telemetry: reading Game.log events",
            );
        }
        Ok(self.telemetry_view())
    }

    fn telemetry_passphrase(&self, req: TelemetryPassphraseRequest) -> CmdResult<TelemetryStatus> {
        self.telemetry
            .set_typed_passphrase(req.value.as_deref())
            .map_err(|m| err(ErrorCode::Invalid, m))?;
        self.telemetry_remember_typed(req.value.is_some())?;
        Ok(self.telemetry_view())
    }

    fn telemetry_tokens(&self) -> Arc<dyn crate::tokens::TokenStore> {
        self.starorg.tokens.clone()
    }

    fn telemetry_remember_prefs(&self) -> TelemetryPassphraseMemory {
        let a = self.app_file();
        TelemetryPassphraseMemory {
            remember: a.telemetry_remember_passphrase,
            saved: a.telemetry_passphrase.is_some(),
            store: a.telemetry_passphrase,
        }
    }

    fn telemetry_remember_put(
        &self,
        remember: bool,
        store: Option<TokenStoreKind>,
    ) -> CmdResult<()> {
        let mut a = self.app_file();
        a.telemetry_remember_passphrase = remember;
        a.telemetry_passphrase = store;
        self.save_app_file(&a)
    }

    fn telemetry_port_put(&self, port: u16, kept_over: Option<u16>) -> CmdResult<()> {
        let _cfg = self.config_lock();
        let mut cfg = Config::load(self.dirs()).map_err(io)?;
        let s = Settings {
            port,
            ..gate::settings(&cfg)
        };
        gate::set_settings(&mut cfg, &s).map_err(|m| err(ErrorCode::Invalid, m))?;
        gate::set_port_pin(&mut cfg, kept_over);
        cfg.save(self.dirs()).map_err(io)
    }

    fn telemetry_port_kept_over(&self) -> Option<u16> {
        gate::port_pin(&self.config())
    }

    fn telemetry_stop(&self) -> CmdResult<TelemetryStatus> {
        // With the telemetry bridge or the stream overlay on, or a LAN view device holding the
        // stream, the channel the screen streams goes on without it (worked out again now: the
        // wish may be older than this stream).
        self.telemetry_background_refresh();
        if self.telemetry.detach() {
            self.sizes_changed();
            return Ok(self.telemetry_view());
        }
        // A typed passphrase is forgotten when the stream really stops (a kept stream still
        // needs it for its next reconnect).
        self.telemetry.dial().clear_typed();
        if let Some(t) = self.telemetry.target() {
            self.log(
                LogLevel::Info,
                None,
                Some(&t.channel),
                "Live telemetry: stopped",
            );
        }
        self.telemetry.stop();
        self.sizes_changed();
        // A replay or another channel's stream ended: the bridge's own stream starts again.
        if let Err(e) = self.telemetry_bridge_sync() {
            self.log(
                LogLevel::Warn,
                None,
                None,
                &format!("Telemetry bridge: stream not started: {}", e.message),
            );
        }
        Ok(self.telemetry_view())
    }

    fn telemetry_bridge_prefs(&self) -> starorg_core::config::BridgePrefs {
        starorg_core::config::bridge_prefs(&self.config())
    }

    fn telemetry_bridge_save(&self, prefs: starorg_core::config::BridgePrefs) -> CmdResult<()> {
        let _cfg = self.config_lock();
        let mut cfg = Config::load(self.dirs()).map_err(io)?;
        starorg_core::config::set_bridge_prefs(&mut cfg, &prefs);
        cfg.save(self.dirs()).map_err(io)
    }

    fn telemetry_bridge_changed(&self, changes: &[crate::bridge::BridgeChange]) {
        for c in changes {
            let level = match c {
                crate::bridge::BridgeChange::Failed { .. } => LogLevel::Warn,
                _ => LogLevel::Info,
            };
            self.log(level, None, None, &c.activity_line());
        }
    }

    fn telemetry_lan_sync(&self) {
        crate::contract::lan::LanBackend::lan_sync(self);
    }

    fn telemetry_overlay_sync(&self) {
        crate::contract::overlay::OverlayBackend::overlay_sync(self);
    }

    fn telemetry_overlay_wants(&self) -> bool {
        crate::contract::overlay::overlay_wants_background(
            &starorg_core::config::overlay_prefs(&self.config()),
            self.telemetry.overlay(),
        ) || self.telemetry.game_overlay().wants_stream()
    }

    fn telemetry_devices_wants(&self) -> bool {
        self.devices.wants_stream()
    }

    fn telemetry_game_channel(&self, channels: &[ChannelRef]) -> Option<ChannelRef> {
        channels
            .iter()
            .find(|r| {
                self.resolve(r).is_ok_and(|f| {
                    f.channel(&r.channel).is_ok_and(|c| {
                        starorg_core::running::game_running(
                            f.install.prefix.as_deref(),
                            &c.name,
                            &c.dir,
                        )
                        .is_some()
                    })
                })
            })
            .cloned()
    }

    fn telemetry_default_channel(&self, channels: &[ChannelRef]) -> Option<ChannelRef> {
        let want = self.config().default_channel?;
        channels.iter().find(|r| r.channel == want).cloned()
    }

    /// Same source as [`Self::telemetry_ship_caps`]: loaded or cached game data only.
    fn telemetry_ship_display_name(&self, class_name: &str) -> Option<String> {
        use starorg_telemetry::shipcaps::class_of;
        let target = self.telemetry.target()?;
        let (f, ch) = self.telemetry_target(&target).ok()?;
        let d = self.loaded(&f, &ch, false).ok()?;
        let s = d
            .game_data
            .ships
            .iter()
            .find(|s| class_of(&s.record_name) == Some(class_name))?;
        let key = starorg_core::model::loc_key(s.loc.name.as_deref()?)?;
        d.stock
            .value(key)
            .map(str::to_owned)
            .filter(|n| !n.trim().is_empty())
    }

    fn telemetry_bridge_activity(&self, line: &str, warn: bool) {
        let level = if warn { LogLevel::Warn } else { LogLevel::Info };
        self.log(level, None, None, line);
    }

    fn telemetry_triggers_active(&self) -> bool {
        self.telemetry_settings().triggers_active()
    }

    fn telemetry_actions(&self) -> CmdResult<TelemetryActions> {
        let on = self.telemetry_settings().triggers_active();
        Ok(self.telemetry.actions(on))
    }

    fn telemetry_trigger(&self, req: TelemetryTriggerRequest) -> CmdResult<TelemetryTriggerResult> {
        let on = self.telemetry_settings().triggers_active();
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

    fn telemetry_record(&self, req: TelemetryRecordRequest) -> CmdResult<TelemetryStatus> {
        let cfg_writes = self.config_lock();
        let mut cfg = Config::load(self.dirs()).map_err(io)?;
        let s = Settings {
            record: req.on,
            ..gate::settings(&cfg)
        };
        gate::set_settings(&mut cfg, &s).map_err(|m| err(ErrorCode::Invalid, m))?;
        cfg.save(self.dirs()).map_err(io)?;
        drop(cfg_writes);
        let was = self.telemetry.recording();
        self.telemetry.set_record(s.record_active());
        if was.is_some() && !req.on {
            self.sizes_changed();
        }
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
        Ok(self.telemetry_view())
    }

    fn telemetry_recordings(&self) -> CmdResult<TelemetryRecordings> {
        Ok(self.telemetry_recordings_view())
    }

    fn telemetry_recording_delete(
        &self,
        req: TelemetryRecordingRef,
    ) -> CmdResult<TelemetryRecordings> {
        self.telemetry
            .delete_recording(&req.name)
            .map_err(|m| err(ErrorCode::Busy, m))?;
        self.sizes_changed();
        self.log(
            LogLevel::Info,
            None,
            None,
            &format!("Live telemetry: deleted recording {}", req.name),
        );
        Ok(self.telemetry_recordings_view())
    }

    fn telemetry_replay_start(
        &self,
        req: TelemetryRecordingRef,
        sink: Sink,
    ) -> CmdResult<TelemetryStatus> {
        if !self.telemetry_settings().enabled {
            return Err(err(
                ErrorCode::Invalid,
                "Turn on Live telemetry under Settings > Add-ons > Live telemetry first.",
            ));
        }
        // The channel streamed before the replay replaces it (the screen's selected one); set
        // before the first replayed frame. A failed start leaves the live stream on the same
        // channel's floors.
        let target = self.telemetry.target();
        self.telemetry
            .set_qt_floors(self.for_replay(target.as_ref(), &req.name, |t| self.qt_floors_of(t)));
        self.telemetry
            .set_gun_names(self.for_replay(target.as_ref(), &req.name, |t| self.gun_names_of(t)));
        self.telemetry.set_mission_places(
            self.for_replay(target.as_ref(), &req.name, |t| self.mission_places_of(t)),
        );
        self.telemetry
            .set_shields(self.for_replay(target.as_ref(), &req.name, |t| self.shields_of(t)));
        self.telemetry
            .start_replay(&req.name, sink)
            .map_err(|m| err(ErrorCode::Invalid, m))?;
        self.sizes_changed();
        self.log(
            LogLevel::Info,
            None,
            None,
            &format!("Live telemetry: replaying {}", req.name),
        );
        Ok(self.telemetry_view())
    }

    fn telemetry_replay_control(&self, req: TelemetryReplayControl) -> CmdResult<TelemetryStatus> {
        self.telemetry
            .replay_control(req.playing, req.seek_ms, req.speed)
            .map_err(|m| err(ErrorCode::Invalid, m))?;
        Ok(self.telemetry_view())
    }

    fn telemetry_alerts(&self) -> CmdResult<TelemetryAlerts> {
        Ok(crate::telemetry::alerts_view(
            &self.telemetry,
            &self.telemetry_alert_settings(),
        ))
    }

    fn telemetry_alerts_configure(
        &self,
        req: TelemetryAlertSettings,
    ) -> CmdResult<TelemetryAlerts> {
        let a = crate::telemetry::alerts_normalize(&req).map_err(|m| err(ErrorCode::Invalid, m))?;
        let files = self.sound_library().list();
        if let Some(gone) = a
            .sounds
            .files()
            .find(|id| !files.iter().any(|f| f.id == *id))
        {
            return Err(err(
                ErrorCode::Invalid,
                format!("The sound {gone} is not in the library (deleted?)."),
            ));
        }
        let _cfg = self.config_lock();
        let mut cfg = Config::load(self.dirs()).map_err(io)?;
        let before = gate::alert_settings(&cfg);
        gate::set_alert_settings(&mut cfg, &a);
        cfg.save(self.dirs()).map_err(io)?;
        self.telemetry.set_alerts(&a);
        if before.notifications != a.notifications {
            self.log(
                LogLevel::Info,
                None,
                None,
                &format!("Live telemetry notifications: {}", a.notifications.as_str()),
            );
        }
        Ok(crate::telemetry::alerts_view(&self.telemetry, &a))
    }

    /// Only what the request names, in `config.toml` as saved now (not through `alerts_normalize`: an
    /// override that a newer rules file skips never blocks Mute).
    fn telemetry_alerts_mute(&self, req: TelemetryAlertsMute) -> CmdResult<TelemetryAlerts> {
        let _cfg = self.config_lock();
        let mut cfg = Config::load(self.dirs()).map_err(io)?;
        let mut a = gate::alert_settings(&cfg);
        let before = a.notifications;
        req.apply(&mut a);
        gate::set_alert_settings(&mut cfg, &a);
        cfg.save(self.dirs()).map_err(io)?;
        self.telemetry.set_alerts(&a);
        if before != a.notifications {
            self.log(
                LogLevel::Info,
                None,
                None,
                &format!("Live telemetry notifications: {}", a.notifications.as_str()),
            );
        }
        Ok(crate::telemetry::alerts_view(&self.telemetry, &a))
    }

    fn telemetry_alert_test(&self, req: TelemetryAlertTestRequest) -> CmdResult<TelemetryAlert> {
        let packs = crate::contract::packs::PacksBackend::packs_store(self).sound_index();
        crate::telemetry::alert_test_with(&self.telemetry_alert_settings(), &packs, &req.rule)
            .map_err(|(code, m)| err(code, m))
    }

    fn telemetry_log_watches(&self) -> CmdResult<TelemetryLogWatches> {
        Ok(TelemetryLogWatches::of(log_watches(&self.config())))
    }

    fn telemetry_log_watch_save(&self, req: TelemetryLogWatch) -> CmdResult<TelemetryLogWatches> {
        let w = req.checked().map_err(|m| err(ErrorCode::Invalid, m))?;
        self.change_watches(|all| {
            all.retain(|x| x.slot != w.slot);
            all.push(w);
        })
    }

    fn telemetry_log_watch_remove(
        &self,
        req: TelemetryLogWatchRef,
    ) -> CmdResult<TelemetryLogWatches> {
        self.change_watches(|all| all.retain(|x| x.slot != req.slot))
    }

    fn telemetry_log_watch_test(
        &self,
        req: TelemetryLogWatchTest,
    ) -> CmdResult<TelemetryLogWatchResult> {
        // The channel that is streamed, else the one the app is on.
        let dir = self
            .telemetry
            .target()
            .and_then(|t| {
                let f = self.resolve(&t).ok()?;
                Some(f.channel(&t.channel).ok()?.dir.clone())
            })
            .or_else(|| {
                let st = self.telemetry_status().ok()?;
                let t = self.telemetry_background_pick(&st)?;
                let f = self.resolve(&t).ok()?;
                Some(f.channel(&t.channel).ok()?.dir.clone())
            });
        let path = dir
            .and_then(|d| starorg_core::paths::resolve_ci(&d, &["Game.log"]).ok())
            .map(|r| r.path);
        starorg_telemetry::gamelog::watch::scan(path.as_deref(), &req.pattern)
            .map_err(|m| err(ErrorCode::Invalid, m))
    }

    fn telemetry_sounds(&self) -> CmdResult<TelemetrySoundLibrary> {
        Ok(sound_view(&self.sound_library()))
    }

    fn telemetry_sound_import(&self) -> CmdResult<TelemetrySoundLibrary> {
        let d = self
            .cfg
            .dialogs
            .get()
            .ok_or_else(|| err(ErrorCode::Cancelled, "no file chosen"))?;
        let file = d
            .pick_file("Add an alert sound (WAV, Ogg or MP3)", SOUND_FILTER)
            .ok_or_else(|| err(ErrorCode::Cancelled, "no file chosen"))?;
        let lib = self.sound_library();
        let f = lib.import(&file, "").map_err(sound_err)?;
        self.log(
            LogLevel::Info,
            None,
            None,
            // No name: it comes from the picked file's name, which may carry a person's.
            &format!(
                "Added an alert sound ({} bytes, {} ms)",
                f.bytes, f.duration_ms
            ),
        );
        Ok(sound_view(&lib))
    }

    fn telemetry_sound_rename(
        &self,
        req: TelemetrySoundRename,
    ) -> CmdResult<TelemetrySoundLibrary> {
        let lib = self.sound_library();
        lib.rename(&req.id, &req.name).map_err(sound_err)?;
        Ok(sound_view(&lib))
    }

    fn telemetry_sound_delete(&self, req: TelemetrySoundRef) -> CmdResult<TelemetrySoundLibrary> {
        let lib = self.sound_library();
        if !lib.delete(&req.id).map_err(sound_err)? {
            return Err(err(ErrorCode::NotFound, format!("No sound {}", req.id)));
        }
        // Every choice that named it falls back, saved, so no alert waits for a gone file.
        let _cfg = self.config_lock();
        let mut cfg = Config::load(self.dirs()).map_err(io)?;
        let mut a = gate::alert_settings(&cfg);
        if a.sounds.forget_file(&req.id) {
            gate::set_alert_settings(&mut cfg, &a);
            cfg.save(self.dirs()).map_err(io)?;
            self.telemetry.set_alerts(&a);
        }
        Ok(sound_view(&lib))
    }

    fn telemetry_sound_data(&self, req: TelemetrySoundRef) -> CmdResult<TelemetrySoundData> {
        let (f, bytes) = self.sound_library().read(&req.id).map_err(sound_err)?;
        Ok(TelemetrySoundData {
            id: f.id,
            mime: f.format.mime().into(),
            data: starorg_core::assetcache::base64(&bytes),
        })
    }
}
