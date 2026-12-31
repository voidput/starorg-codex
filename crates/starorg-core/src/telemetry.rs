//! Live telemetry (experimental): the opt-in gate, settings and setup help.
//!
//! Star Citizen 5.0 can host a local gRPC service, `sc.game.telemetry.v1.GameTelemetryService`,
//! on `127.0.0.1:<port>` (plaintext; builds 5.0.203 and newer ask for the player's own
//! passphrase on every call, [`passphrase_candidates`]). The app may read its stream and,
//! only when the user turned triggers on as well, press allowlisted game inputs
//! (`TriggerGameAction`). This module holds what decides whether that is offered and how the
//! game is switched on; the client lives elsewhere.
//!
//! - **Off by default.** `[experimental] telemetry = true` in `config.toml` turns it on;
//!   `telemetry_triggers` is a second, separate opt-in ([`Settings`]), and
//!   `telemetry_record` ("Record sessions") a third: recordings of the stream in the app's
//!   data folder ([`crate::storage::telemetry_recordings_dir`]); so are `telemetry_gamelog`
//!   (read the channel's `Game.log` for events), `telemetry_people` (list the handles named
//!   there; needs `telemetry_gamelog`) and `telemetry_sessions` ("Shard history": keep the
//!   shards joined in a file in the data folder and read `logbackups/` in; needs
//!   `telemetry_gamelog`), and `telemetry_missions` (follow the contracts Game.log names,
//!   memory only; needs `telemetry_gamelog`).
//! - **5.0 or newer only** ([`eligible`]): PTU 5.0 today, LIVE by itself once LIVE reports 5.0.
//!   An unknown game version is not offered.
//! - **Loopback only** ([`endpoint`]; the client refuses any other host): nothing leaves the
//!   computer.
//! - **The schema is the user's own.** It is read at run time from the channel's
//!   `Bin64/StarCitizen.exe` ([`game_exe`]); no CIG file is shipped.
//! - The game needs `server.game.telemetry.enabled = 1` in `USER.cfg`
//!   ([`crate::usercfg::TELEMETRY`], written with the ledger rules of the language line by
//!   [`configure_user_cfg`]), as its own setup notes say; it then serves on its default port
//!   [`DEFAULT_PORT`] (moving up to 2945 when that is taken). The launcher variables
//!   (`GRPC_CLIENT_SERVER_PORT`...) are optional, only to fix the port ([`env_help`]); we never
//!   set them. Where the game really listens is found by [`discover`].
//!   `server.game.telemetry.debug.displayinfo = 1`
//!   ([`crate::usercfg::TELEMETRY_DISPLAYINFO`]) rides along with the telemetry line: it adds
//!   the game's debug values (client fps, frame and GPU time, shard) to each frame. No
//!   passphrase line is ever written ([`passphrase`] only reads).

use crate::appdirs::AppDirs;
use crate::build::GameVersion;
use crate::config::Config;
use crate::discovery::Channel;
use crate::paths::{ResolveError, find_existing_ci};

pub mod discover;
use crate::usercfg::{
    self, AdoptOutcome, CfgError, TELEMETRY, TELEMETRY_DISPLAYINFO, TELEMETRY_TRIGGERS, UndoOutcome,
};
use serde::{Deserialize, Serialize};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};

const TABLE: &str = "experimental";
const KEY_ENABLED: &str = "telemetry";
const KEY_PORT: &str = "telemetry_port";
const KEY_TRIGGERS: &str = "telemetry_triggers";
const KEY_RECORD: &str = "telemetry_record";
const KEY_GAMELOG: &str = "telemetry_gamelog";
const KEY_PEOPLE: &str = "telemetry_people";
const KEY_SESSIONS: &str = "telemetry_sessions";
const KEY_MISSIONS: &str = "telemetry_missions";

/// The game's own default port for its telemetry service: no launcher variable needed.
pub const DEFAULT_PORT: u16 = 2942;
/// The ports the game moves up to when the one before is taken (the game's own tooling looks
/// at these four).
pub const GAME_PORTS: [u16; 4] = [2942, 2943, 2944, 2945];
/// The port this app's earlier setup help told people to set (`GRPC_CLIENT_SERVER_PORT`):
/// still tried, last, for setups made from that help.
pub const LEGACY_PORT: u16 = 50051;
/// The game accepts ports 1024 to 65535.
pub const MIN_PORT: u16 = 1024;
/// The first game version with the service.
pub const MIN_VERSION: GameVersion = GameVersion {
    major: 5,
    minor: 0,
    patch: 0,
};

/// `[experimental]` telemetry settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Settings {
    /// `telemetry`: read the live stream.
    pub enabled: bool,
    /// `telemetry_port`: [`DEFAULT_PORT`] when absent or outside 1024 to 65535. The app has
    /// always written it on every save, so a stored value does not prove the user chose it:
    /// it is one dial candidate ([`discover::dial_order`]), never the only one.
    pub port: u16,
    /// `telemetry_triggers`: allow pressing allowlisted game inputs. Has no effect while
    /// `enabled` is off.
    pub triggers: bool,
    /// `telemetry_record`: "Record sessions", write the live stream to a recording. Has no
    /// effect while `enabled` is off; independent of `triggers`.
    pub record: bool,
    /// `telemetry_gamelog`: read the channel's `Game.log` for the Events panel (session,
    /// location, quantum travel, deaths and respawns). Counts only with `enabled` on.
    pub gamelog: bool,
    /// `telemetry_people`: keep the handles Game.log names for the People panel (memory
    /// only). Counts only with `gamelog` active.
    pub people: bool,
    /// `telemetry_sessions`: "Shard history", keep the shards joined in a file in the data
    /// folder and read the channel's `logbackups/` in. The only part of the Game.log family
    /// that writes a file, so its own switch. Counts only with `gamelog` active.
    pub sessions: bool,
    /// `telemetry_missions`: follow the contracts Game.log names (accepted, shared, finished)
    /// in memory, for this run of the app. Counts only with `gamelog` active.
    pub missions: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: false,
            port: DEFAULT_PORT,
            triggers: false,
            record: false,
            gamelog: false,
            people: false,
            sessions: false,
            missions: false,
        }
    }
}

impl Settings {
    /// Triggers count only while telemetry itself is on.
    pub fn triggers_active(&self) -> bool {
        self.enabled && self.triggers
    }

    /// Recording counts only while telemetry itself is on.
    pub fn record_active(&self) -> bool {
        self.enabled && self.record
    }

    /// Game.log events count only while telemetry itself is on.
    pub fn gamelog_active(&self) -> bool {
        self.enabled && self.gamelog
    }

    /// People count only while Game.log events are on.
    pub fn people_active(&self) -> bool {
        self.gamelog_active() && self.people
    }

    /// The shard history counts only while Game.log events are on.
    pub fn sessions_active(&self) -> bool {
        self.gamelog_active() && self.sessions
    }

    /// Missions count only while Game.log events are on.
    pub fn missions_active(&self) -> bool {
        self.gamelog_active() && self.missions
    }
}

/// Read `[experimental]`; anything missing or of the wrong type is the default.
pub fn settings(cfg: &Config) -> Settings {
    let d = Settings::default();
    let Some(t) = cfg.extra.get(TABLE).and_then(|t| t.as_table()) else {
        return d;
    };
    let flag = |k: &str| t.get(k).and_then(|v| v.as_bool());
    Settings {
        enabled: flag(KEY_ENABLED).unwrap_or(d.enabled),
        port: t
            .get(KEY_PORT)
            .and_then(|v| v.as_integer())
            .and_then(|p| u16::try_from(p).ok())
            .filter(|&p| p >= MIN_PORT)
            .unwrap_or(d.port),
        triggers: flag(KEY_TRIGGERS).unwrap_or(d.triggers),
        record: flag(KEY_RECORD).unwrap_or(d.record),
        gamelog: flag(KEY_GAMELOG).unwrap_or(d.gamelog),
        people: flag(KEY_PEOPLE).unwrap_or(d.people),
        sessions: flag(KEY_SESSIONS).unwrap_or(d.sessions),
        missions: flag(KEY_MISSIONS).unwrap_or(d.missions),
    }
}

/// Write `s` into `[experimental]`, keeping the table's other keys. The caller saves the
/// config. A port outside 1024 to 65535 is refused.
pub fn set_settings(cfg: &mut Config, s: &Settings) -> Result<(), String> {
    if s.port < MIN_PORT {
        return Err(format!(
            "port {} is below {MIN_PORT}; the game accepts 1024 to 65535",
            s.port
        ));
    }
    let entry = cfg
        .extra
        .entry(TABLE)
        .or_insert_with(|| toml::Value::Table(toml::Table::new()));
    if !entry.is_table() {
        *entry = toml::Value::Table(toml::Table::new());
    }
    let t = entry.as_table_mut().expect("made a table above");
    t.insert(KEY_ENABLED.into(), toml::Value::Boolean(s.enabled));
    t.insert(KEY_PORT.into(), toml::Value::Integer(i64::from(s.port)));
    t.insert(KEY_TRIGGERS.into(), toml::Value::Boolean(s.triggers));
    t.insert(KEY_RECORD.into(), toml::Value::Boolean(s.record));
    t.insert(KEY_GAMELOG.into(), toml::Value::Boolean(s.gamelog));
    t.insert(KEY_PEOPLE.into(), toml::Value::Boolean(s.people));
    t.insert(KEY_SESSIONS.into(), toml::Value::Boolean(s.sessions));
    t.insert(KEY_MISSIONS.into(), toml::Value::Boolean(s.missions));
    Ok(())
}

const KEY_PORT_PINNED: &str = "telemetry_port_pinned";
const KEY_PORT_DISMISSED: &str = "telemetry_port_dismissed";

/// Whether `port` from Settings counts as the user's own choice. Not 2942 (the game's default,
/// which earlier versions wrote on every save by themselves), not 2943 to 2945 (the game's own
/// ports: they keep their slot in the dial order, which tries them anyway; the spec's slot
/// rule), and not 50051 (this app's earlier default): those are never asked about.
pub fn port_is_choice(port: u16) -> bool {
    port >= MIN_PORT && !GAME_PORTS.contains(&port) && port != LEGACY_PORT
}

/// "Keep <Settings port>": the user chose the Settings port over the port the game's log named
/// (`telemetry_port_pinned = true` with that log port as `telemetry_port_dismissed`). `None`
/// when not chosen (both keys absent: the default is stored as no key) or unreadable. While
/// it holds, the game's log address stops winning for that log port only; a game that moves
/// to another port asks again ([`discover::port_notice`]).
pub fn port_pin(cfg: &Config) -> Option<u16> {
    let t = cfg.extra.get(TABLE)?.as_table()?;
    if t.get(KEY_PORT_PINNED).and_then(|v| v.as_bool()) != Some(true) {
        return None;
    }
    t.get(KEY_PORT_DISMISSED)
        .and_then(|v| v.as_integer())
        .and_then(|p| u16::try_from(p).ok())
        .filter(|&p| p >= MIN_PORT)
}

/// Save the pin (`Some(log port)`) or drop both keys (`None`). The caller saves the config.
pub fn set_port_pin(cfg: &mut Config, dismissed: Option<u16>) {
    let entry = cfg
        .extra
        .entry(TABLE)
        .or_insert_with(|| toml::Value::Table(toml::Table::new()));
    if !entry.is_table() {
        *entry = toml::Value::Table(toml::Table::new());
    }
    let t = entry.as_table_mut().expect("made a table above");
    match dismissed {
        Some(p) => {
            t.insert(KEY_PORT_PINNED.into(), toml::Value::Boolean(true));
            t.insert(
                KEY_PORT_DISMISSED.into(),
                toml::Value::Integer(i64::from(p)),
            );
        }
        None => {
            t.remove(KEY_PORT_PINNED);
            t.remove(KEY_PORT_DISMISSED);
        }
    }
}

const KEY_NOTIFICATIONS: &str = "telemetry_notifications";
const KEY_ALERTS: &str = "telemetry_alerts";

/// Rule ids of the alert overrides (`starorg_telemetry::alerts`).
pub fn valid_rule_id(id: &str) -> bool {
    (1..=48).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// Alert rules that were replaced, and the rules that took their place: a saved change to the
/// old id (enabled, cooldown, threshold, its own sound) is read as the same change to each new
/// one that has none of its own, so nothing a user set is lost; the next save writes the new ids
/// only. `missile_warning` (the missile lamp going MAJOR) became the missile stages 2 and 3
/// (`missile_locked`, `missile_incoming`) in 1.13.0.
pub const RENAMED_RULES: [(&str, &[&str]); 1] =
    [("missile_warning", &["missile_locked", "missile_incoming"])];

/// `map` (by rule id) with every [`RENAMED_RULES`] entry moved to its new ids; an entry the new
/// id already has wins.
pub fn migrate_rule_ids<T: Clone>(map: &mut std::collections::BTreeMap<String, T>) {
    for (old, new) in RENAMED_RULES {
        if let Some(v) = map.remove(old) {
            for id in new {
                map.entry((*id).to_owned()).or_insert_with(|| v.clone());
            }
        }
    }
}

/// How alerts reach the user: their own choice, separate from Metrics and actions, so turning
/// Metrics on never turns on toasts or sounds. `telemetry_notifications` in `[experimental]`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Notifications {
    /// Nobody is told of an alert (the default). The user's own screens still show what holds.
    #[default]
    Off,
    /// Toasts and the screen's Alerts panel.
    InApp,
    /// Also sounds: each alert's choice in [`sounds::SoundSettings`] (a tone generated in the
    /// app by default).
    InAppSound,
}

impl Notifications {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::InApp => "in_app",
            Self::InAppSound => "in_app_sound",
        }
    }

    fn parse(s: &str) -> Option<Self> {
        [Self::Off, Self::InApp, Self::InAppSound]
            .into_iter()
            .find(|n| n.as_str() == s)
    }
}

/// The user's change to one default alert rule; `None` keeps the default.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct RuleOverride {
    pub enabled: Option<bool>,
    /// Least seconds between two alerts of the rule.
    pub cooldown_s: Option<f64>,
    /// The threshold of a threshold rule.
    pub value: Option<f64>,
    /// Where a threshold rule arms again (hysteresis).
    pub rearm: Option<f64>,
}

impl RuleOverride {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// Alert settings in `[experimental]`: `telemetry_notifications`, the per-rule overrides in
/// `[experimental.telemetry_alerts.<rule id>]` and the sounds ([`sounds`]; they count only
/// with [`Notifications::InAppSound`]).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AlertSettings {
    pub notifications: Notifications,
    /// By rule id; empty overrides are not kept.
    pub overrides: std::collections::BTreeMap<String, RuleOverride>,
    /// What each alert and Game.log event plays, and this PC's volume and mute. The old
    /// `telemetry_speech` switch is read into the severity defaults ([`sounds`]).
    #[serde(default)]
    pub sounds: sounds::SoundSettings,
}

/// Read the alert settings; a value of the wrong type is the default, an override entry that
/// is not a table or has a bad rule id is skipped.
pub fn alert_settings(cfg: &Config) -> AlertSettings {
    let mut a = AlertSettings::default();
    let Some(t) = cfg.extra.get(TABLE).and_then(|t| t.as_table()) else {
        return a;
    };
    a.sounds = sounds::read(Some(t));
    if let Some(n) = t
        .get(KEY_NOTIFICATIONS)
        .and_then(|v| v.as_str())
        .and_then(Notifications::parse)
    {
        a.notifications = n;
    }
    let Some(rules) = t.get(KEY_ALERTS).and_then(|v| v.as_table()) else {
        return a;
    };
    for (id, v) in rules {
        let Some(r) = v.as_table().filter(|_| valid_rule_id(id)) else {
            continue;
        };
        let num = |k: &str| {
            r.get(k)
                .and_then(|v| v.as_float().or_else(|| v.as_integer().map(|i| i as f64)))
                .filter(|x| x.is_finite())
        };
        let o = RuleOverride {
            enabled: r.get("enabled").and_then(|v| v.as_bool()),
            cooldown_s: num("cooldown_s"),
            value: num("value"),
            rearm: num("rearm"),
        };
        if !o.is_empty() {
            a.overrides.insert(id.clone(), o);
        }
    }
    migrate_rule_ids(&mut a.overrides);
    a
}

/// Write `a` into `[experimental]`, keeping the table's other keys (the overrides table is
/// replaced as a whole). The caller saves the config. Values are not checked against the
/// rules here (`starorg_telemetry::alerts::apply_overrides` does that).
pub fn set_alert_settings(cfg: &mut Config, a: &AlertSettings) {
    let entry = cfg
        .extra
        .entry(TABLE)
        .or_insert_with(|| toml::Value::Table(toml::Table::new()));
    if !entry.is_table() {
        *entry = toml::Value::Table(toml::Table::new());
    }
    let t = entry.as_table_mut().expect("made a table above");
    t.insert(
        KEY_NOTIFICATIONS.into(),
        toml::Value::String(a.notifications.as_str().into()),
    );
    sounds::write(t, &a.sounds);
    let mut rules = toml::Table::new();
    for (id, o) in a.overrides.iter().filter(|(_, o)| !o.is_empty()) {
        let mut r = toml::Table::new();
        if let Some(b) = o.enabled {
            r.insert("enabled".into(), toml::Value::Boolean(b));
        }
        for (k, v) in [
            ("cooldown_s", o.cooldown_s),
            ("value", o.value),
            ("rearm", o.rearm),
        ] {
            if let Some(x) = v.filter(|x| x.is_finite()) {
                r.insert(k.into(), toml::Value::Float(x));
            }
        }
        rules.insert(id.clone(), toml::Value::Table(r));
    }
    if rules.is_empty() {
        t.remove(KEY_ALERTS);
    } else {
        t.insert(KEY_ALERTS.into(), toml::Value::Table(rules));
    }
}

/// Why a channel is not offered live telemetry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, thiserror::Error)]
#[serde(tag = "reason", rename_all = "kebab-case")]
pub enum NotEligible {
    /// No build manifest, or a branch without a version number.
    #[error("the game version of this channel is unknown; live telemetry needs 5.0 or newer")]
    UnknownVersion,
    #[error("this channel runs {version}; live telemetry needs 5.0 or newer")]
    TooOld { version: GameVersion },
}

/// Whether `channel` can use live telemetry: its build reports game version 5.0 or newer.
pub fn eligible(channel: &Channel) -> Result<(), NotEligible> {
    eligible_version(channel.build.as_ref().and_then(|b| b.game_version))
}

/// [`eligible`] for a game version alone (`None` = unknown), for callers that hold a build's
/// version but no discovered [`Channel`] (the app's mock backend).
pub fn eligible_version(version: Option<GameVersion>) -> Result<(), NotEligible> {
    match version {
        None => Err(NotEligible::UnknownVersion),
        Some(v) if v < MIN_VERSION => Err(NotEligible::TooOld { version: v }),
        Some(_) => Ok(()),
    }
}

/// `Bin64/StarCitizen.exe` of the channel, in its on-disk spelling (`None` when absent). The
/// schema is read from this file at run time.
pub fn game_exe(channel: &Channel) -> Result<Option<PathBuf>, ResolveError> {
    find_existing_ci(&channel.dir, &["Bin64", "StarCitizen.exe"])
}

/// Where a passphrase candidate came from. Only these names are ever shown, never a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PassSource {
    /// Typed on the Live telemetry page (memory only, this app session).
    Typed,
    /// Typed earlier and kept on this PC because the user turned on "Remember passphrase on
    /// this PC" (the OS keyring, or the app's owner-only token file when there is none).
    Remembered,
    /// `server.game.telemetry.passphrase` in the channel's `USER.cfg`.
    UserCfg,
    /// `GameTelemetryPassphrase` in the saved game profile (`attributes.xml`).
    Profile,
}

impl PassSource {
    /// The name shown to the user.
    pub fn label(self) -> &'static str {
        match self {
            Self::Typed => "typed",
            Self::Remembered => "remembered on this PC",
            Self::UserCfg => "USER.cfg",
            Self::Profile => "game profile",
        }
    }
}

/// The longest passphrase taken: the game's own limit is 128 characters (reference API notes;
/// not in the game's setup notes), so a longer one gets a clear message instead of a refusal.
pub const PASSPHRASE_MAX: usize = 128;

/// Why a passphrase cannot be sent. The value itself is never part of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, thiserror::Error)]
#[serde(rename_all = "kebab-case")]
pub enum PassProblem {
    #[error("the passphrase is empty")]
    Empty,
    #[error("the passphrase is longer than {PASSPHRASE_MAX} characters")]
    TooLong,
    #[error(
        "the passphrase may hold printable ASCII characters only (letters, digits, spaces and symbols on a US keyboard)"
    )]
    NotPrintableAscii,
}

/// Check a passphrase the way it has to travel (an HTTP header): surrounding whitespace is
/// dropped, the rest must be 1 to [`PASSPHRASE_MAX`] printable ASCII characters. Returns the
/// trimmed value.
pub fn check_passphrase(v: &str) -> Result<&str, PassProblem> {
    let v = v.trim();
    if v.is_empty() {
        return Err(PassProblem::Empty);
    }
    if !v.bytes().all(|b| (0x20..=0x7e).contains(&b)) {
        return Err(PassProblem::NotPrintableAscii);
    }
    if v.len() > PASSPHRASE_MAX {
        return Err(PassProblem::TooLong);
    }
    Ok(v)
}

/// One passphrase to try. A secret: `Debug` shows the source only.
#[derive(Clone, PartialEq, Eq)]
pub struct PassCandidate {
    pub source: PassSource,
    pub value: String,
}

impl std::fmt::Debug for PassCandidate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "PassCandidate({}, ..)", self.source.label())
    }
}

/// The passphrases found in the channel's files, in the order to try them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PassRead {
    pub candidates: Vec<PassCandidate>,
    /// A file holds a value that cannot be sent, by source (never the value).
    pub unusable: Vec<(PassSource, PassProblem)>,
}

/// The saved game profile's settings, in the channel folder.
const PROFILE_ATTRIBUTES: &[&str] = &[
    "user",
    "client",
    "0",
    "Profiles",
    "default",
    "attributes.xml",
];

/// A small file of the channel folder as text; `None` when it is missing, too large or unreadable.
fn channel_text(channel_dir: &Path, parts: &[&str]) -> Option<String> {
    let p = find_existing_ci(channel_dir, parts).ok().flatten()?;
    let b = crate::fsutil::read_limited(&p, 1 << 20).ok().flatten()?;
    Some(String::from_utf8_lossy(&b).into_owned())
}

/// The field of view the game saved in the channel's profile (`attributes.xml`, `FOV`), in degrees
/// from the top of the view to its bottom: the 85 of the game's options is 54.5364 on a 16:9
/// screen. `None` when there is none that can be one.
///
/// The same file holds the telemetry passphrase: only this number leaves here, and nothing is
/// logged. After Stay On Target's reader (MIT; `THIRD_PARTY_NOTICES.md`).
pub fn field_of_view(channel_dir: &Path) -> Option<f64> {
    fov_attr(&channel_text(channel_dir, PROFILE_ATTRIBUTES)?)
}

/// `value` of `<Attr name="FOV" value="...">` when it is an angle of 20 to 150 degrees.
fn fov_attr(xml: &str) -> Option<f64> {
    attr_value(xml, |name| name == "FOV")?
        .parse()
        .ok()
        .filter(|v| (20.0..=150.0).contains(v))
}

/// The channel's passphrase candidates (builds 5.0.203 and newer ask for one on every call):
/// every reading of `server.game.telemetry.passphrase` in `USER.cfg`, then
/// `GameTelemetryPassphrase` in `user/client/0/Profiles/default/attributes.xml`; distinct,
/// non-empty values only. `prefer` (the source that worked last) goes first when it has one.
///
/// UNVERIFIED which one the game honours when both exist and differ. The game's own setup
/// notes describe a fixed passphrase in USER.cfg and, without one, a generated one saved in the
/// profile, which suggests USER.cfg wins; so USER.cfg is tried first and the caller tries the
/// next one when the game refuses (`docs/plans/specs/telemetry-port-discovery.md`).
///
/// A secret: the caller sends it to the game's loopback service and nowhere else, and never
/// logs or stores it. Read again on every connection attempt (cheap: two small files).
pub fn passphrase_candidates(channel_dir: &Path, prefer: Option<PassSource>) -> PassRead {
    let mut raw: Vec<(PassSource, String)> = Vec::new();
    if let Some(t) = channel_text(channel_dir, &["USER.cfg"]) {
        raw.extend(
            passphrase_cfg(&t)
                .into_iter()
                .map(|v| (PassSource::UserCfg, v)),
        );
    }
    if let Some(t) = channel_text(channel_dir, PROFILE_ATTRIBUTES) {
        raw.extend(passphrase_attr(&t).map(|v| (PassSource::Profile, v)));
    }
    if let Some(p) = prefer {
        // Stable: the preferred source's readings first, the rest in their order.
        raw.sort_by_key(|(s, _)| *s != p);
    }
    let mut out = PassRead::default();
    for (source, v) in raw {
        match check_passphrase(&v) {
            Ok(v) => {
                if !out.candidates.iter().any(|c| c.value == v) {
                    out.candidates.push(PassCandidate {
                        source,
                        value: v.to_owned(),
                    });
                }
            }
            Err(PassProblem::Empty) => {}
            Err(p) => {
                if !out.unusable.iter().any(|(s, _)| *s == source) {
                    out.unusable.push((source, p));
                }
            }
        }
    }
    out
}

/// The first candidate of [`passphrase_candidates`], or `None`.
pub fn passphrase(channel: &Channel) -> Option<String> {
    passphrase_candidates(&channel.dir, None)
        .candidates
        .into_iter()
        .next()
        .map(|c| c.value)
}

/// `value` of the first `<Attr name="...Telemetry...Pass..." value="...">` that has one.
fn passphrase_attr(xml: &str) -> Option<String> {
    attr_value(xml, |name| {
        let name = name.to_ascii_lowercase();
        name.find("telemetry")
            .is_some_and(|at| name[at..].contains("pass"))
    })
}

/// `value`, trimmed, of the first `<Attr name="..." value="...">` with a name that `wanted` takes
/// and a value: attributes in any order, double or single quotes, XML entities decoded (named and
/// numeric).
fn attr_value(xml: &str, wanted: impl Fn(&str) -> bool) -> Option<String> {
    xml.split("<Attr").skip(1).find_map(|rest| {
        // `<Attributes ...>` is not an `<Attr ...>` element.
        if !rest.starts_with(|c: char| c.is_whitespace() || c == '/' || c == '>') {
            return None;
        }
        let tag = &rest[..rest.find('>')?];
        let attrs = xml_attrs(tag);
        let get = |k: &str| {
            attrs
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case(k))
                .map(|(_, v)| v.as_str())
        };
        wanted(get("name")?).then_some(())?;
        let v = get("value")?.trim();
        (!v.is_empty()).then(|| v.to_owned())
    })
}

/// `key="value"` / `key='value'` pairs of one start tag, values entity-decoded.
fn xml_attrs(tag: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut s = tag;
    loop {
        s = s.trim_start_matches(|c: char| c.is_whitespace() || c == '/');
        let Some(eq) = s.find('=') else { break };
        let key = s[..eq].trim();
        let rest = s[eq + 1..].trim_start();
        let Some(q) = rest.chars().next().filter(|c| *c == '"' || *c == '\'') else {
            break;
        };
        let Some(end) = rest[1..].find(q) else { break };
        out.push((key.to_owned(), xml_unescape(&rest[1..1 + end])));
        s = &rest[1 + end + 1..];
    }
    out
}

fn xml_unescape(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    let mut rest = v;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        let decoded = tail.find(';').and_then(|end| {
            let ent = &tail[1..end];
            let c = match ent {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ => ent
                    .strip_prefix("#x")
                    .or_else(|| ent.strip_prefix("#X"))
                    .and_then(|h| u32::from_str_radix(h, 16).ok())
                    .or_else(|| ent.strip_prefix('#').and_then(|d| d.parse().ok()))
                    .and_then(char::from_u32),
            }?;
            Some((c, end + 1))
        });
        match decoded {
            Some((c, n)) => {
                out.push(c);
                rest = &tail[n..];
            }
            None => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Every reading of the last `server.game.telemetry.passphrase = ...` line that has a value
/// (a later line sets the cvar again, as the game runs the file top to bottom), read the way
/// the game would: a UTF-8 BOM on line 1, CRLF and surrounding whitespace are ignored; a
/// commented-out line or a longer key is no match. UNVERIFIED whether the game strips quotes
/// or a trailing `; comment`: then the value as written and each cleaned reading are all
/// candidates, unquoted first, the quoted form second, the comment-cut one last.
fn passphrase_cfg(cfg: &str) -> Vec<String> {
    const KEY: &str = "server.game.telemetry.passphrase";
    let cfg = cfg.strip_prefix('\u{feff}').unwrap_or(cfg);
    let Some(v) = cfg
        .lines()
        .filter_map(|l| {
            let l = l.trim_start();
            let head = l.get(..KEY.len())?;
            head.eq_ignore_ascii_case(KEY).then_some(())?;
            let v = l[KEY.len()..].trim_start().strip_prefix('=')?.trim();
            (!v.is_empty()).then_some(v)
        })
        .next_back()
    else {
        return Vec::new();
    };
    let unquote = |s: &str| -> Option<String> {
        let s = s.trim();
        let q = s.chars().next().filter(|c| *c == '"' || *c == '\'')?;
        let inner = s.strip_prefix(q)?.strip_suffix(q)?;
        Some(inner.trim().to_owned())
    };
    let mut out: Vec<String> = Vec::new();
    let mut push = |s: String| {
        if !s.is_empty() && !out.contains(&s) {
            out.push(s);
        }
    };
    if let Some(u) = unquote(v) {
        push(u);
    }
    push(v.to_owned());
    if let Some(i) = v.find(';') {
        let cut = v[..i].trim();
        if let Some(u) = unquote(cut) {
            push(u);
        }
        push(cut.to_owned());
    }
    out
}

/// Where the game's service listens: always `127.0.0.1`.
pub fn endpoint(port: u16) -> SocketAddr {
    SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port)
}

/// What [`configure_user_cfg`] did to each line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CfgChange {
    /// `server.game.telemetry.enabled = 1`: adopted when on, released when off.
    pub telemetry: LineChange,
    /// `server.game.telemetry.trigger.actions.enabled = 1`: adopted only with triggers on.
    pub triggers: LineChange,
    /// `server.game.telemetry.debug.displayinfo = 1`: adopted whenever the telemetry line is
    /// there, released with it. Optional: a failure here is [`LineChange::Failed`], never an
    /// error of the whole change, and another value the user set is never replaced.
    pub displayinfo: LineChange,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "change", rename_all = "kebab-case")]
pub enum LineChange {
    Adopted {
        outcome: AdoptOutcome,
    },
    Released {
        outcome: UndoOutcome,
    },
    /// An optional line could not be written or taken out (the reason; the other lines went
    /// on). Only [`CfgChange::displayinfo`] uses it.
    Failed {
        reason: String,
    },
}

/// [`TELEMETRY_DISPLAYINFO`] adopted (never over another value) or released; an error becomes
/// [`LineChange::Failed`].
fn displayinfo_line(
    dirs: &AppDirs,
    channel_dir: &Path,
    channel_ref: &str,
    adopt: bool,
) -> LineChange {
    let r = if adopt {
        usercfg::adopt(
            dirs,
            channel_dir,
            channel_ref,
            &TELEMETRY_DISPLAYINFO,
            false,
        )
        .map(|outcome| LineChange::Adopted { outcome })
    } else {
        usercfg::drop_line(dirs, channel_dir, channel_ref, &TELEMETRY_DISPLAYINFO)
            .map(|outcome| LineChange::Released { outcome })
    };
    r.unwrap_or_else(|e| LineChange::Failed {
        reason: e.to_string(),
    })
}

/// Bring the channel's `USER.cfg` in line with `s`: with telemetry on, rely on (and write
/// when missing) the telemetry line and the displayinfo line, plus the triggers line only when
/// triggers are on too; otherwise let go of the lines, which reverts each one when no other
/// channel relies on it and it is still ours. `replace_other` lets an explicit other value
/// (for example `= 0`) of the telemetry and triggers lines be replaced; the previous line
/// comes back on undo. The displayinfo line never replaces one: the user's own value stays.
/// `channel_ref` is `<install-id>/<CHANNEL>`. Refused as root or elevated
/// ([`crate::fsutil::refuse_elevated`]).
pub fn configure_user_cfg(
    dirs: &AppDirs,
    channel_dir: &Path,
    channel_ref: &str,
    s: &Settings,
    replace_other: bool,
) -> Result<CfgChange, CfgError> {
    crate::fsutil::refuse_elevated().map_err(CfgError::NotWritable)?;
    if !s.enabled {
        // Off: the reverse of the order the lines were adopted in.
        let displayinfo = displayinfo_line(dirs, channel_dir, channel_ref, false);
        let triggers = usercfg::drop_line(dirs, channel_dir, channel_ref, &TELEMETRY_TRIGGERS)?;
        let telemetry = usercfg::drop_line(dirs, channel_dir, channel_ref, &TELEMETRY)?;
        return Ok(CfgChange {
            telemetry: LineChange::Released { outcome: telemetry },
            triggers: LineChange::Released { outcome: triggers },
            displayinfo,
        });
    }
    let telemetry = LineChange::Adopted {
        outcome: usercfg::adopt(dirs, channel_dir, channel_ref, &TELEMETRY, replace_other)?,
    };
    // Triggers and displayinfo only on top of a telemetry line that is really there.
    let telemetry_set = matches!(
        telemetry,
        LineChange::Adopted {
            outcome: AdoptOutcome::AlreadySet | AdoptOutcome::Written
        }
    );
    let triggers = if s.triggers_active() && telemetry_set {
        LineChange::Adopted {
            outcome: usercfg::adopt(
                dirs,
                channel_dir,
                channel_ref,
                &TELEMETRY_TRIGGERS,
                replace_other,
            )?,
        }
    } else {
        LineChange::Released {
            outcome: usercfg::drop_line(dirs, channel_dir, channel_ref, &TELEMETRY_TRIGGERS)?,
        }
    };
    let displayinfo = displayinfo_line(dirs, channel_dir, channel_ref, telemetry_set);
    Ok(CfgChange {
        telemetry,
        triggers,
        displayinfo,
    })
}

/// The operating system the help is written for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum HelpOs {
    Windows,
    /// Wine, LUG Helper, Lutris or Steam Proton.
    Linux,
}

impl HelpOs {
    /// The system this build runs on (Linux help for every non-Windows system).
    pub fn current() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else {
            Self::Linux
        }
    }
}

/// The optional "fix the port" note: how to give the RSI Launcher `GRPC_CLIENT_SERVER_PORT`
/// (and, if the game shows no service, `GRPC_CLIENT_SERVER_ENABLED`). Not needed for live
/// telemetry: the USER.cfg line is the requirement and the game serves on [`DEFAULT_PORT`] by
/// itself. The game inherits the variables from the launcher, so a launcher already running
/// must be quit fully. We never change the user's environment or registry.
pub fn env_help(os: HelpOs, port: u16) -> String {
    let warn = "Never set GRPC_CLIENT_SERVER_EXTERNAL: it would open the game's service to \
                your whole network (5.0.203 and newer guard it with a passphrase only; older \
                builds with nothing).";
    let intro = format!(
        "Optional. The game needs only the USER.cfg line: it then serves on 127.0.0.1:{DEFAULT_PORT} \
         by itself (or the next free port up to 2945), and this page finds it. Pin a port \
         only when other programs hold 2942 to 2945 all: then put a free port (for example \
         2950) in place of {port} below. The game reads the port from the environment of the \
         RSI Launcher that starts it."
    );
    match os {
        HelpOs::Windows => format!(
            "{intro}\n\
             \n\
             1. Open PowerShell or Command Prompt (no administrator needed) and run:\n\
             \n\
             \x20   setx GRPC_CLIENT_SERVER_PORT {port}\n\
             \n\
             \x20  It prints \"SUCCESS: Specified value was saved.\" If the game's log then shows \
             no telemetry service address, also run setx GRPC_CLIENT_SERVER_ENABLED 1.\n\
             \n\
             2. Quit the RSI Launcher fully: close its window, then right-click its icon in the \
             system tray (near the clock) and choose Quit. Start it again. If in doubt, sign out \
             of Windows and back in.\n\
             \n\
             To check, in a new PowerShell window:\n\
             \n\
             \x20   [Environment]::GetEnvironmentVariable(\"GRPC_CLIENT_SERVER_PORT\", \"User\")\n\
             \n\
             It prints {port}.\n\
             \n\
             To undo: reg delete HKCU\\Environment /F /V GRPC_CLIENT_SERVER_PORT (and the same \
             for GRPC_CLIENT_SERVER_ENABLED if you set it), then restart the launcher the same \
             way.\n\
             \n\
             {warn}\n"
        ),
        HelpOs::Linux => format!(
            "{intro} Wine passes the Linux environment through, so add it to whatever starts \
             the launcher. It counts for every channel started that way.\n\
             \n\
             - LUG Helper: open sc-launch.sh in your Wine prefix folder (the folder you chose \
             at install, next to drive_c) and add a line in its ENVIRONMENT VARIABLES \
             section near the top, below the other export lines:\n\
             \n\
             \x20   export GRPC_CLIENT_SERVER_PORT={port}\n\
             \n\
             \x20  A Helper update that replaces sc-launch.sh takes it out again: check after \
             updating.\n\
             \n\
             - Another Wine launch script: the same line, anywhere before the line that runs \
             wine.\n\
             \n\
             - Lutris: right-click Star Citizen > Configure > System options > Environment \
             variables, add GRPC_CLIENT_SERVER_PORT = {port}, Save.\n\
             \n\
             - Steam (Proton): Properties > Launch options:\n\
             \n\
             \x20   GRPC_CLIENT_SERVER_PORT={port} %command%\n\
             \n\
             - Anything else: put the variable in front of the command that starts the \
             launcher.\n\
             \n\
             If the game's log then shows no telemetry service address, also add \
             GRPC_CLIENT_SERVER_ENABLED=1 the same way.\n\
             \n\
             Then quit the launcher completely (no RSI Launcher or wineserver process left) and \
             start it again the way you just changed.\n\
             \n\
             To check, start the game and look near the top of Game.log in the channel folder: \
             its startup settings list\n\
             \n\
             \x20   [Env Var] GRPC_CLIENT_SERVER_PORT={port}\n\
             \n\
             If it is missing, the launcher was started another way or was not restarted.\n\
             \n\
             To undo, remove what you added.\n\
             \n\
             {warn}\n"
        ),
    }
}

pub mod sound_library;
pub mod sound_strip;
pub mod sounds;
pub mod voice;
pub mod watches;

#[cfg(test)]
mod tests;
