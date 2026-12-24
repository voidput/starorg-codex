//! What the UI gets per frame: a small, stable [`Snapshot`] of the headline panels (vitals,
//! ship speed, fuel, hull, shields, master mode, gear) plus the raw frame as JSON, at most
//! [`UI_HZ`] times a second (the game streams about 20 Hz).
//!
//! The snapshot reads the proto3 JSON frame by path (sc-telemetry `server.py` `SERIES`,
//! `_num` and `extract_sample`), so a field the build lacks is `None`, not an error. Numbers
//! are rounded to 4 decimals; a bool, a non-number, NaN or the `FLT_MAX` "no reference body"
//! sentinel (|v| > 1e30; api-spec §4) is `None`.
//!
//! The ship and place values of the Live page (docs/plans/specs/telemetry-xeon-port.md,
//! package A) follow the OpenXeonEdge `sc-telemetry/parse.py` readers (`ship_of`,
//! `lights_of`, `power_of`, `countermeasures_of`, `quantum_of`, `where_of`, `operator_of`)
//! and the bridge's `missions.py` (`ship_view`, `vitals_view`, `seat_label`), written fresh.
//! Location, CrimeStat, operator mode and the quantum block exist only on newer builds: each
//! is `None` (or empty) when the frame lacks it.

use serde::Serialize;
use serde_json::Value;
use std::time::{Duration, Instant};

/// Most frames a second handed to the UI.
pub const UI_HZ: u32 = 10;

/// The interval matching [`UI_HZ`].
pub const UI_INTERVAL: Duration = Duration::from_millis(1000 / UI_HZ as u64);

/// One frame for the UI.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Frame {
    /// Counts frames received from the game on this connection (skipped ones included).
    pub seq: u64,
    /// Unix time in ms when the frame arrived.
    pub received_ms: u64,
    pub snapshot: Snapshot,
    /// The whole frame ([`crate::json::to_json`]).
    pub raw: Value,
    /// The quantum floor of the body the player is at ([`crate::qtfloor`]), filled in by the
    /// app from the streamed build's game data; `None` without a body or without that data.
    pub qt_floor: Option<crate::qtfloor::QtFloor>,
    /// The app has no floors for the streamed build (its `game-bodies` is not read yet), so
    /// `qt_floor` says nothing about the place: the cockpit hints at "Read game data".
    pub qt_no_data: bool,
    /// The seat's guns by name with their state ([`crate::guns`]); the app fills in the build's
    /// own names. Empty: the seat reports none.
    pub guns: Vec<crate::guns::Gun>,
}

/// Headline values. `ship` is `None` outside a vehicle; `place` is `None` on a build without
/// the location block; `perf` is `None` on a frame without `game.debug`.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Snapshot {
    pub vitals: Vitals,
    pub ship: Option<Ship>,
    pub actor: ActorInfo,
    pub place: Option<Place>,
    pub perf: Option<ClientPerf>,
}

/// The player's own game as it measures itself (`game.debug`, GameDebugInfo). The game sends
/// the block only with `server.game.telemetry.debug.displayinfo = 1` in `USER.cfg`
/// (the app's third managed line, read at game start). UNVERIFIED: no real frame
/// has carried `game.debug` yet; the paths are the schema's field names. Each value is `None`
/// when absent, and a 0 is "no value" (proto3 writes an unset float as 0): never shown as 0.
/// `fps` is the client's frame rate, not the server's (`game.debug.server.fps`, read by the
/// server health score).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ClientPerf {
    /// Frames a second (`game.debug.fps`), 1 decimal. UNVERIFIED.
    pub fps: Option<f64>,
    /// Ms per frame (`game.debug.frame_time_ms`), 1 decimal. UNVERIFIED.
    pub frame_time_ms: Option<f64>,
    /// GPU ms per frame (`game.debug.gpu_ms`, optional in the schema), 1 decimal. UNVERIFIED.
    pub gpu_ms: Option<f64>,
    /// `game.debug.shard_id` (`ptu_use1b_13273298_010`), at most 64 characters, memory only.
    /// The Game.log reader's shard wins wherever both are shown. UNVERIFIED.
    pub shard_id: Option<String>,
    /// `USE1B · 010` from [`Self::shard_id`].
    pub shard_short: Option<String>,
}

impl ClientPerf {
    /// From a frame's `game.debug`; `None` without that block.
    pub fn of(f: &Value) -> Option<Self> {
        let d = get(f, &["game", "debug"]).filter(|v| v.is_object())?;
        let pos = |k: &str| num(d, &[k]).map(|x| round_to(x, 1)).filter(|x| *x > 0.0);
        let shard_id = folded(d, &["shard_id"], 64);
        Some(Self {
            fps: pos("fps"),
            frame_time_ms: pos("frame_time_ms"),
            gpu_ms: pos("gpu_ms"),
            shard_short: shard_id
                .as_deref()
                .and_then(|s| crate::gamelog::session::parse_shard(s).2),
            shard_id,
        })
    }

    /// At least one value is there.
    pub fn any(&self) -> bool {
        self.fps.is_some()
            || self.frame_time_ms.is_some()
            || self.gpu_ms.is_some()
            || self.shard_id.is_some()
    }
}

/// The player's seat and status (`actor.state`).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ActorInfo {
    /// The seat's name without the ship prefix, entity id and the word "Seat" ("Pilot").
    pub seat: Option<String>,
    /// `flight`, `guns`, `quantum`, `scan`, `mining`, `salvage`, `refuel`, `missile`,
    /// `turret`, `inactive`.
    pub operator_mode: Option<String>,
    /// `ACTOR_LOCOMOTION_STATE_*` lower case (`seated`, `on_foot`, `eva`, ...).
    pub locomotion: Option<String>,
    /// UNVERIFIED above 0 (assumed 0..5; api-reference "crime_stat").
    pub crime_stat: Option<u32>,
}

/// Where the player is (`actor.state.location`).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Place {
    /// Outer to inner: system, star, planet, station. At most 8, 48 characters each.
    pub path: Vec<String>,
    /// The innermost name (the last of `path`).
    pub name: Option<String>,
    /// UNVERIFIED: never seen in a real frame.
    pub jurisdiction: Option<String>,
    pub armistice: Option<bool>,
}

/// One cockpit warning light (`vehicle.state.annunciators.<key>`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Lamp {
    /// `pwr`, `wpn`, `thr`, `shld`, `cool`, `qdrv`, `radr`, `prox`, `hit`, `misl`.
    pub key: String,
    pub level: LampLevel,
    pub flashing: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LampLevel {
    Off,
    Nominal,
    Minor,
    Major,
    Unknown,
}

/// The annunciator keys, in cockpit order (OXE `ANNUNCIATORS`).
pub const LAMP_KEYS: [&str; 10] = [
    "pwr", "wpn", "thr", "shld", "cool", "qdrv", "radr", "prox", "hit", "misl",
];

/// The power switches, in order (OXE `POWER`).
pub const POWER_KEYS: [&str; 9] = [
    "powerplants",
    "engines",
    "weapons",
    "coolers",
    "life_support",
    "sensors",
    "shield_generators",
    "shield_emitters",
    "gravity_generators",
];

/// Decoy and noise counts (`weapons.countermeasures[]`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Countermeasures {
    pub decoy: Option<u32>,
    pub noise: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum QuantumState {
    Off,
    Idle,
    Aligning,
    Traveling,
    Cooldown,
}

/// Quantum travel (`vehicle.state.quantum_travel`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Quantum {
    pub state: QuantumState,
    /// 0..1; missing inside the block is 0 (proto3 leaves zeros out).
    pub spool: f64,
    /// 0..1; missing is 0.
    pub calibration: f64,
    /// UNVERIFIED: never seen in a real frame. Whitespace folded, 48 characters.
    pub destination: Option<String>,
    /// Seconds to arrival, rounded. UNVERIFIED.
    pub eta_s: Option<u32>,
    /// Metres left, whole. UNVERIFIED.
    pub distance_m: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Vitals {
    /// 0..100.
    pub health: Option<f64>,
    /// 0..1 (the other vitals use 0..100; api-spec §4).
    pub oxygen: Option<f64>,
    /// Beats per minute.
    pub heart_rate: Option<f64>,
    /// °C (`body_temperature.current`; its `max` is always 100 and not a limit).
    pub body_temperature: Option<f64>,
    /// G felt by the player.
    pub gravity: Option<f64>,
    /// Food, 0..1 (`current / max`, 3 decimals); 1 is full.
    pub hunger: Option<f64>,
    /// Drink, 0..1; 1 is full.
    pub thirst: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Ship {
    pub name: Option<String>,
    pub class_name: Option<String>,
    /// m/s.
    pub speed: Option<f64>,
    /// 0..1.
    pub hydrogen_fuel: Option<f64>,
    /// 0..1.
    pub quantum_fuel: Option<f64>,
    /// Hull, 0..1 (`vehicle.state.health`).
    pub hull: Option<f64>,
    /// Shield level, 0..1.
    pub shield: Option<f64>,
    /// Per-face shield levels, 0..1 (layout by count; sc-telemetry `shield_faces.json`).
    pub shield_faces: Vec<f64>,
    /// Current G (`g_meter.current`; its `max` is the session peak, not a limit).
    pub g: Option<f64>,
    /// Boost reserves, 0..1.
    pub boost: Option<f64>,
    /// Vertical speed, m/s.
    pub vsi: Option<f64>,
    /// `VEHICLE_MASTER_MODE_*` without the prefix: `NAVIGATION`, `SCM`, ...
    pub master_mode: Option<String>,
    /// `VEHICLE_COMPONENT_DEPLOYMENT_STATE_*` without the prefix: `RETRACTED`, `DEPLOYED`, ...
    pub gear: Option<String>,
    pub lights: Option<bool>,
    /// Whole degrees, 0..359. `None` with no altitude and a heading of exactly 0 (no
    /// reference body reads 0).
    pub heading: Option<u16>,
    /// Metres, whole: `altitude`, else `radar_altitude`. `None` in deep space (sentinel).
    pub altitude: Option<f64>,
    /// The session's peak G (`g_meter.max`), 1 decimal. Not a limit.
    pub g_peak: Option<f64>,
    /// `flight.settings.ifcs_g_safe.active`.
    pub g_safe: Option<bool>,
    /// `ship`, `ground`, `gravlev`, `boat`.
    pub vehicle_type: Option<String>,
    /// One per annunciator key the frame has, in [`LAMP_KEYS`] order.
    pub lamps: Vec<Lamp>,
    /// The [`POWER_KEYS`] that read `false`, in that order.
    pub power_off: Vec<String>,
    /// At least one of the [`POWER_KEYS`] is a bool.
    pub power_known: bool,
    pub countermeasures: Option<Countermeasures>,
    pub quantum: Option<Quantum>,
}

fn get<'a>(v: &'a Value, path: &[&str]) -> Option<&'a Value> {
    path.iter().try_fold(v, |v, k| v.as_object()?.get(*k))
}

/// server.py `_num`: the one number rule (not finite or `|v| > 1e30` is `None`).
pub(crate) fn num(v: &Value, path: &[&str]) -> Option<f64> {
    let x = get(v, path)?.as_f64()?;
    if !x.is_finite() || x.abs() > 1e30 {
        return None;
    }
    Some((x * 10_000.0).round() / 10_000.0)
}

fn text(v: &Value, path: &[&str]) -> Option<String> {
    get(v, path)?
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn enum_short(v: &Value, path: &[&str], prefix: &str) -> Option<String> {
    let s = text(v, path)?;
    Some(s.strip_prefix(prefix).map_or(s.clone(), str::to_owned))
}

/// The enum name after `prefix`, or "" when it is not a string with it.
fn tail<'a>(v: &'a Value, path: &[&str], prefix: &str) -> &'a str {
    get(v, path)
        .and_then(Value::as_str)
        .and_then(|s| s.strip_prefix(prefix))
        .unwrap_or("")
}

fn flag(v: &Value, path: &[&str]) -> Option<bool> {
    get(v, path).and_then(Value::as_bool)
}

/// A count: a finite number at or above 0, rounded.
fn count(v: &Value, path: &[&str]) -> Option<u32> {
    let x = get(v, path)?.as_f64()?;
    (x.is_finite() && x >= 0.0 && x <= f64::from(u32::MAX)).then(|| x.round() as u32)
}

/// Whitespace folded to single spaces, at most `max` characters; `None` when empty.
fn folded(v: &Value, path: &[&str], max: usize) -> Option<String> {
    let s = get(v, path)?.as_str()?;
    let s: String = s
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(max)
        .collect();
    (!s.is_empty()).then_some(s)
}

/// `current / max` clamped to 0..1, 3 decimals (BR `vitals_view` `gauge`); `max` missing or
/// 0 is `None`.
fn gauge(v: &Value, path: &[&str]) -> Option<f64> {
    let g = get(v, path)?;
    let cur = num(g, &["current"])?;
    let max = num(g, &["max"]).filter(|m| *m != 0.0)?;
    Some(((cur / max).clamp(0.0, 1.0) * 1000.0).round() / 1000.0)
}

fn round_to(x: f64, digits: i32) -> f64 {
    let p = 10f64.powi(digits);
    (x * p).round() / p
}

/// An annunciator enum name as a level and whether it flashes (BR `light_state`).
pub fn lamp_level(raw: &str) -> (LampLevel, bool) {
    let v = raw.strip_prefix("ANNUNCIATOR_STATE_").unwrap_or("");
    let level = match v {
        "OFF" => LampLevel::Off,
        "NOMINAL" => LampLevel::Nominal,
        "MINOR_ON" | "MINOR_FLASHING" => LampLevel::Minor,
        "MAJOR_ON" | "MAJOR_FLASHING" => LampLevel::Major,
        _ => LampLevel::Unknown,
    };
    (level, v.ends_with("_FLASHING"))
}

fn lamps(vs: &Value) -> Vec<Lamp> {
    let Some(ann) = get(vs, &["annunciators"]).and_then(Value::as_object) else {
        return Vec::new();
    };
    LAMP_KEYS
        .iter()
        .filter_map(|k| {
            let v = ann.get(*k)?;
            let (level, flashing) = lamp_level(v.as_str().unwrap_or(""));
            Some(Lamp {
                key: (*k).to_owned(),
                level,
                flashing,
            })
        })
        .collect()
}

fn countermeasures(f: &Value) -> Option<Countermeasures> {
    let mut out = Countermeasures::default();
    for c in get(f, &["weapons", "countermeasures"])
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let Some(n) = get(c, &["amount"]).and_then(Value::as_f64).filter(|x| {
            x.is_finite() && *x >= 0.0 && x.fract() == 0.0 && *x <= f64::from(u32::MAX)
        }) else {
            continue;
        };
        match tail(c, &["type"], "COUNTERMEASURE_TYPE_") {
            "DECOY" => out.decoy = Some(n as u32),
            "NOISE" => out.noise = Some(n as u32),
            _ => {}
        }
    }
    (out.decoy.is_some() || out.noise.is_some()).then_some(out)
}

fn quantum(vs: &Value) -> Option<Quantum> {
    let q = get(vs, &["quantum_travel"]).filter(|v| v.is_object())?;
    let state = match tail(q, &["state"], "QUANTUM_TRAVEL_STATE_") {
        "OFF" => QuantumState::Off,
        "IDLE" => QuantumState::Idle,
        "ALIGNING" => QuantumState::Aligning,
        "TRAVELING" => QuantumState::Traveling,
        "COOLDOWN" => QuantumState::Cooldown,
        _ => return None,
    };
    let ratio = |k: &str| num(q, &[k]).unwrap_or(0.0).clamp(0.0, 1.0);
    Some(Quantum {
        state,
        spool: ratio("spool_ratio"),
        calibration: ratio("calibration_ratio"),
        destination: folded(q, &["destination", "display_name"], 48),
        eta_s: num(q, &["eta_seconds"])
            .filter(|x| *x >= 0.0 && *x <= f64::from(u32::MAX))
            .map(|x| x.round() as u32),
        distance_m: num(q, &["remaining_distance_m"])
            .filter(|x| *x >= 0.0)
            .map(f64::round),
    })
}

/// BR `seat_label`: `MOCK_Ship_Seat_Pilot_100000000001` in a `MOCK_Ship` is "Pilot". Cut a
/// trailing `_` and 6 or more digits, cut the ship's class prefix (case-blind), split on `_`,
/// drop the word "Seat", join with spaces, at most 40 characters.
pub fn seat_label(raw: &str, class: Option<&str>) -> Option<String> {
    let mut name = crate::context::strip_entity_id(raw);
    if let Some(c) = class.filter(|c| !c.is_empty())
        && name.len() >= c.len()
        && name.is_char_boundary(c.len())
        && name[..c.len()].eq_ignore_ascii_case(c)
    {
        name = &name[c.len()..];
    }
    let s: String = name
        .split('_')
        .filter(|w| !w.is_empty() && !w.eq_ignore_ascii_case("seat"))
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(40)
        .collect();
    (!s.is_empty()).then_some(s)
}

/// OXE `_OPERATOR`.
fn operator_mode(f: &Value) -> Option<String> {
    let m = match tail(
        f,
        &["actor", "state", "operator_mode"],
        "ACTOR_OPERATOR_MODE_",
    ) {
        "FLIGHT" => "flight",
        "COMBAT" => "guns",
        "QUANTUM_NAVIGATION" => "quantum",
        "SCANNING" => "scan",
        "MINING" => "mining",
        "SALVAGE" => "salvage",
        "REFUEL" => "refuel",
        "MISSILE" => "missile",
        "TURRET" => "turret",
        "INACTIVE" => "inactive",
        _ => return None,
    };
    Some(m.to_owned())
}

fn actor(f: &Value) -> ActorInfo {
    let class = get(f, &["vehicle", "state", "class_name"]).and_then(Value::as_str);
    let loco = tail(
        f,
        &["actor", "state", "locomotion"],
        "ACTOR_LOCOMOTION_STATE_",
    );
    ActorInfo {
        seat: text(f, &["actor", "state", "seat_name"]).and_then(|s| seat_label(&s, class)),
        operator_mode: operator_mode(f),
        locomotion: (!loco.is_empty() && loco != "UNSPECIFIED").then(|| loco.to_ascii_lowercase()),
        crime_stat: count(f, &["actor", "state", "crime_stat"]),
    }
}

/// OXE `where_of`.
fn place(f: &Value) -> Option<Place> {
    let loc = get(f, &["actor", "state", "location"]).filter(|v| v.is_object())?;
    let path: Vec<String> = get(loc, &["hierarchy"])
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .take(8)
                .filter_map(|x| folded(x, &["display_name"], 48))
                .collect()
        })
        .unwrap_or_default();
    Some(Place {
        name: path.last().cloned(),
        path,
        jurisdiction: folded(loc, &["jurisdiction", "display_name"], 48),
        armistice: flag(loc, &["armistice_zone"]),
    })
}

impl Snapshot {
    /// From a frame as JSON ([`crate::json::to_json`]).
    pub fn from_json(f: &Value) -> Self {
        let vitals = Vitals {
            health: num(f, &["actor", "vitals", "health", "current"]),
            oxygen: num(f, &["actor", "vitals", "oxygen", "current"]),
            heart_rate: num(f, &["actor", "vitals", "heart_rate"]),
            body_temperature: num(f, &["actor", "vitals", "body_temperature", "current"]),
            gravity: num(f, &["actor", "vitals", "gravity"]),
            hunger: gauge(f, &["actor", "vitals", "hunger"]),
            thirst: gauge(f, &["actor", "vitals", "thirst"]),
        };
        let ship = get(f, &["vehicle", "state"])
            .filter(|v| v.is_object())
            .map(|vs| {
                let ins = |k: &str| num(vs, &["flight", "instruments", k]);
                let altitude = ins("altitude").or_else(|| ins("radar_altitude"));
                let heading = get(vs, &["flight", "instruments", "heading"])
                    .and_then(Value::as_f64)
                    .filter(|h| h.is_finite() && h.abs() <= 1e30)
                    .filter(|h| !(altitude.is_none() && *h == 0.0))
                    .map(|h| (h.round() as i64).rem_euclid(360) as u16);
                let power = get(vs, &["power"]).and_then(Value::as_object);
                let power_flag = |k: &str| power.and_then(|p| p.get(k)).and_then(Value::as_bool);
                Ship {
                    name: text(vs, &["name"]),
                    class_name: text(vs, &["class_name"]),
                    speed: ins("speed"),
                    hydrogen_fuel: ins("hydrogen_fuel"),
                    quantum_fuel: ins("quantum_fuel"),
                    hull: num(vs, &["health"]),
                    shield: num(vs, &["shields", "level"]),
                    shield_faces: get(vs, &["shields", "faces"])
                        .and_then(Value::as_array)
                        .map(|a| a.iter().filter_map(|x| num(x, &[])).collect())
                        .unwrap_or_default(),
                    g: num(vs, &["flight", "instruments", "g_meter", "current"]),
                    boost: num(vs, &["flight", "instruments", "boost", "reserves"]),
                    vsi: ins("vertical_speed_indicator"),
                    master_mode: enum_short(vs, &["master_mode", "mode"], "VEHICLE_MASTER_MODE_"),
                    gear: enum_short(
                        vs,
                        &["flight", "state", "gear"],
                        "VEHICLE_COMPONENT_DEPLOYMENT_STATE_",
                    ),
                    lights: get(vs, &["lights_enabled"]).and_then(Value::as_bool),
                    heading,
                    altitude: altitude.map(f64::round),
                    g_peak: num(vs, &["flight", "instruments", "g_meter", "max"])
                        .map(|g| round_to(g, 1)),
                    g_safe: flag(vs, &["flight", "settings", "ifcs_g_safe", "active"]),
                    vehicle_type: crate::context::vehicle_type_of(vs),
                    lamps: lamps(vs),
                    power_off: POWER_KEYS
                        .iter()
                        .filter(|k| power_flag(k) == Some(false))
                        .map(|k| (*k).to_owned())
                        .collect(),
                    power_known: POWER_KEYS.iter().any(|k| power_flag(k).is_some()),
                    countermeasures: countermeasures(f),
                    quantum: quantum(vs),
                }
            });
        Self {
            vitals,
            ship,
            actor: actor(f),
            place: place(f),
            perf: ClientPerf::of(f),
        }
    }
}

/// Lets a frame through at most once per interval. A frame that is held back is kept by the
/// caller and sent at [`Throttle::next_at`], so the latest state always reaches the UI.
#[derive(Debug, Clone)]
pub struct Throttle {
    interval: Duration,
    last: Option<Instant>,
}

impl Throttle {
    pub fn new(interval: Duration) -> Self {
        Self {
            interval,
            last: None,
        }
    }

    /// Whether a frame may go out at `now`; if so, `now` counts as the last send.
    pub fn admit(&mut self, now: Instant) -> bool {
        if self
            .last
            .is_some_and(|l| now.saturating_duration_since(l) < self.interval)
        {
            return false;
        }
        self.last = Some(now);
        true
    }

    /// When the next frame may go out.
    pub fn next_at(&self, now: Instant) -> Instant {
        self.last.map_or(now, |l| (l + self.interval).max(now))
    }
}

impl Default for Throttle {
    fn default() -> Self {
        Self::new(UI_INTERVAL)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{json, mock};
    use serde_json::json;

    #[test]
    fn snapshot_from_mock_frame() {
        let s = mock::schema();
        let state = mock::MockState {
            gear_deployed: true,
            ..Default::default()
        };
        let j = json::to_json(&mock::frame(&s, 20.0, &state));
        let snap = Snapshot::from_json(&j);
        assert!(
            snap.vitals
                .health
                .is_some_and(|h| (60.0..=100.0).contains(&h))
        );
        assert_eq!(snap.vitals.oxygen.map(|o| o <= 1.0), Some(true));
        let ship = snap.ship.unwrap();
        assert_eq!(ship.name.as_deref(), Some("Mock Gladius"));
        assert_eq!(ship.master_mode.as_deref(), Some("SCM"));
        assert_eq!(ship.gear.as_deref(), Some("DEPLOYED"));
        assert_eq!(ship.quantum_fuel, Some(0.82));
        assert_eq!(ship.shield_faces.len(), 4);
        assert_eq!(ship.lights, Some(true));
    }

    #[test]
    fn package_a_fields_from_the_mock_frame() {
        let s = mock::schema();
        let state = mock::MockState::default();
        // t = 70: traveling, 10 s into the 20 s trip
        let snap = Snapshot::from_json(&json::to_json(&mock::frame(&s, 70.0, &state)));
        assert_eq!(
            snap.vitals.hunger.map(|h| (0.5..=0.82).contains(&h)),
            Some(true)
        );
        assert_eq!(
            snap.vitals.thirst.map(|h| (0.4..=0.64).contains(&h)),
            Some(true)
        );
        let ship = snap.ship.clone().unwrap();
        assert_eq!(ship.vehicle_type.as_deref(), Some("ship"));
        assert!(ship.altitude.is_some_and(|a| (750.0..=950.0).contains(&a)));
        assert!(ship.heading.is_some_and(|h| h < 360));
        assert_eq!(ship.g_peak, Some(4.5));
        assert_eq!(ship.g_safe, Some(true));
        assert_eq!(ship.lamps.len(), 10);
        assert_eq!(
            ship.lamps
                .iter()
                .map(|l| l.key.as_str())
                .collect::<Vec<_>>(),
            LAMP_KEYS
        );
        assert!(ship.lamps.iter().all(|l| l.level == LampLevel::Nominal));
        assert_eq!(ship.power_off, ["gravity_generators"]);
        assert!(ship.power_known);
        assert_eq!(
            ship.countermeasures,
            Some(Countermeasures {
                decoy: Some(24),
                noise: Some(12)
            })
        );
        let q = ship.quantum.unwrap();
        assert_eq!(q.state, QuantumState::Traveling);
        assert_eq!((q.spool, q.calibration), (1.0, 1.0));
        assert_eq!(q.destination.as_deref(), Some("Mock Station"));
        assert_eq!(q.eta_s, Some(10));
        assert_eq!(q.distance_m, Some(120_000_000.0));
        assert_eq!(snap.actor.seat.as_deref(), Some("Pilot"));
        assert_eq!(snap.actor.operator_mode.as_deref(), Some("flight"));
        assert_eq!(snap.actor.locomotion.as_deref(), Some("seated"));
        assert_eq!(snap.actor.crime_stat, Some(1));
        let place = snap.place.unwrap();
        assert_eq!(
            place.path,
            ["Mock System", "Mock Star", "Mock Planet", "Mock Station"]
        );
        assert_eq!(place.name.as_deref(), Some("Mock Station"));
        assert_eq!(place.jurisdiction.as_deref(), Some("Mock Authority"));
        assert_eq!(place.armistice, Some(false));

        // idle: no destination, ETA or distance (proto3 optional, left out)
        let idle = Snapshot::from_json(&json::to_json(&mock::frame(&s, 10.0, &state)));
        let q = idle.ship.unwrap().quantum.unwrap();
        assert_eq!(q.state, QuantumState::Idle);
        assert_eq!((q.destination, q.eta_s, q.distance_m), (None, None, None));
        // shields off: the shld lamp reads minor
        let off = mock::MockState {
            shield_generators: false,
            ..Default::default()
        };
        let snap = Snapshot::from_json(&json::to_json(&mock::frame(&s, 10.0, &off)));
        let shld = snap
            .ship
            .unwrap()
            .lamps
            .into_iter()
            .find(|l| l.key == "shld");
        assert_eq!(shld.map(|l| l.level), Some(LampLevel::Minor));
    }

    #[test]
    fn absent_blocks_are_none_or_empty() {
        let f = json!({"actor": {"state": {}}, "vehicle": {"state": {"name": "X"}}});
        let snap = Snapshot::from_json(&f);
        assert_eq!(snap.place, None);
        assert_eq!(snap.actor, ActorInfo::default());
        assert_eq!((snap.vitals.hunger, snap.vitals.thirst), (None, None));
        let ship = snap.ship.unwrap();
        assert!(ship.lamps.is_empty() && ship.power_off.is_empty() && !ship.power_known);
        assert_eq!(ship.countermeasures, None);
        assert_eq!(ship.quantum, None);
        assert_eq!(
            (ship.heading, ship.altitude, ship.g_peak, ship.g_safe),
            (None, None, None, None)
        );
        // a gauge with max 0 or without max is no value
        let f = json!({"actor": {"vitals": {"hunger": {"current": 5.0, "max": 0.0},
                                             "thirst": {"current": 5.0}}}});
        let v = Snapshot::from_json(&f).vitals;
        assert_eq!((v.hunger, v.thirst), (None, None));
        // over max is clamped to full
        let f = json!({"actor": {"vitals": {"hunger": {"current": 120.0, "max": 100.0}}}});
        assert_eq!(Snapshot::from_json(&f).vitals.hunger, Some(1.0));
    }

    #[test]
    fn client_perf_with_and_without_displayinfo() {
        // No `game.debug` (the displayinfo line is off, or the game was not restarted).
        let f = json!({"actor": {"state": {}}, "game": {"state": "GAME_STATE_IN_GAME"}});
        assert_eq!(Snapshot::from_json(&f).perf, None);
        assert_eq!(Snapshot::from_json(&json!({})).perf, None);
        // The block with the values.
        let f = json!({"game": {"debug": {"fps": 59.94, "frame_time_ms": 16.68,
            "gpu_ms": 12.04, "shard_id": "test_euw1a_1_007",
            "server": {"fps": 30.0}}}});
        let p = Snapshot::from_json(&f).perf.unwrap();
        assert_eq!(
            (p.fps, p.frame_time_ms, p.gpu_ms),
            (Some(59.9), Some(16.7), Some(12.0))
        );
        assert_eq!(p.shard_id.as_deref(), Some("test_euw1a_1_007"));
        assert_eq!(p.shard_short.as_deref(), Some("EUW1A · 007"));
        assert!(p.any());
        // Zero, negative, the sentinel and non-numbers are no value, never 0; the server fps
        // is not the client's.
        let f = json!({"game": {"debug": {"fps": 0.0, "frame_time_ms": -1.0,
            "gpu_ms": 1e31, "shard_id": "", "server": {"fps": 30.0}}}});
        let p = Snapshot::from_json(&f).perf.unwrap();
        assert_eq!(p, ClientPerf::default());
        assert!(!p.any());
        let f = json!({"game": {"debug": {"fps": "60"}}});
        assert_eq!(Snapshot::from_json(&f).perf.unwrap().fps, None);
        // A value that rounds to 0 is no value either (never shown as 0).
        let f = json!({"game": {"debug": {"fps": 0.04, "frame_time_ms": 0.3}}});
        let p = Snapshot::from_json(&f).perf.unwrap();
        assert_eq!((p.fps, p.frame_time_ms), (None, Some(0.3)));
        // From the mock frame (the synthetic schema has the fields).
        let s = mock::schema();
        let j = json::to_json(&mock::frame(&s, 0.0, &mock::MockState::default()));
        let p = Snapshot::from_json(&j).perf.unwrap();
        assert_eq!(p.fps, Some(60.0));
        assert_eq!(p.shard_short.as_deref(), Some("USE1B · 001"));
    }

    #[test]
    fn altitude_and_heading_rules() {
        let ship = |ins: serde_json::Value| {
            Snapshot::from_json(&json!({"vehicle": {"state": {"flight": {"instruments": ins}}}}))
                .ship
                .unwrap()
        };
        // FLT_MAX altitude and radar altitude: deep space, and a heading of 0 means nothing
        let s =
            ship(json!({"altitude": 3.4028235e38, "radar_altitude": 3.4028235e38, "heading": 0.0}));
        assert_eq!((s.altitude, s.heading), (None, None));
        // no altitude but a real heading is kept
        assert_eq!(ship(json!({"heading": 359.6})).heading, Some(0));
        assert_eq!(ship(json!({"heading": 271.4})).heading, Some(271));
        // altitude wins over radar altitude; radar altitude when altitude is absent
        let s = ship(json!({"altitude": 1234.4, "radar_altitude": 99.0, "heading": 0.0}));
        assert_eq!((s.altitude, s.heading), (Some(1234.0), Some(0)));
        assert_eq!(ship(json!({"radar_altitude": 99.6})).altitude, Some(100.0));
        assert_eq!(ship(json!({"g_meter": {"max": 6.26}})).g_peak, Some(6.3));
    }

    #[test]
    fn quantum_block_without_ratios_reads_zero() {
        let f = json!({"vehicle": {"state": {"quantum_travel": {"state": "QUANTUM_TRAVEL_STATE_ALIGNING"}}}});
        let q = Snapshot::from_json(&f).ship.unwrap().quantum.unwrap();
        assert_eq!(
            (q.state, q.spool, q.calibration),
            (QuantumState::Aligning, 0.0, 0.0)
        );
        // a state outside the five is no block
        for st in ["QUANTUM_TRAVEL_STATE_UNSPECIFIED", "SOMETHING"] {
            let f = json!({"vehicle": {"state": {"quantum_travel": {"state": st, "spool_ratio": 0.5}}}});
            assert_eq!(Snapshot::from_json(&f).ship.unwrap().quantum, None, "{st}");
        }
        // negative ETA and distance are no value; a long name is folded and cut
        let f = json!({"vehicle": {"state": {"quantum_travel": {
            "state": "QUANTUM_TRAVEL_STATE_TRAVELING", "spool_ratio": 1.7,
            "eta_seconds": -1.0, "remaining_distance_m": -5.0,
            "destination": {"display_name": format!("  Mock   {}", "x".repeat(60))}}}}});
        let q = Snapshot::from_json(&f).ship.unwrap().quantum.unwrap();
        assert_eq!((q.spool, q.eta_s, q.distance_m), (1.0, None, None));
        let d = q.destination.unwrap();
        assert!(d.starts_with("Mock x") && d.chars().count() == 48);
    }

    #[test]
    fn lamp_levels() {
        for (raw, want) in [
            ("ANNUNCIATOR_STATE_OFF", (LampLevel::Off, false)),
            ("ANNUNCIATOR_STATE_NOMINAL", (LampLevel::Nominal, false)),
            ("ANNUNCIATOR_STATE_MINOR_ON", (LampLevel::Minor, false)),
            ("ANNUNCIATOR_STATE_MINOR_FLASHING", (LampLevel::Minor, true)),
            ("ANNUNCIATOR_STATE_MAJOR_ON", (LampLevel::Major, false)),
            ("ANNUNCIATOR_STATE_MAJOR_FLASHING", (LampLevel::Major, true)),
            ("ANNUNCIATOR_STATE_UNSPECIFIED", (LampLevel::Unknown, false)),
            (
                "ANNUNCIATOR_STATE_SOMETHING_NEW",
                (LampLevel::Unknown, false),
            ),
            ("", (LampLevel::Unknown, false)),
        ] {
            assert_eq!(lamp_level(raw), want, "{raw}");
        }
        // only the keys the frame has, in cockpit order; a number the schema does not name is unknown
        let f = json!({"vehicle": {"state": {"annunciators": {
            "misl": "ANNUNCIATOR_STATE_MAJOR_FLASHING", "pwr": "ANNUNCIATOR_STATE_OFF", "radr": 7}}}});
        let lamps = Snapshot::from_json(&f).ship.unwrap().lamps;
        let got: Vec<_> = lamps
            .iter()
            .map(|l| (l.key.as_str(), l.level, l.flashing))
            .collect();
        assert_eq!(
            got,
            [
                ("pwr", LampLevel::Off, false),
                ("radr", LampLevel::Unknown, false),
                ("misl", LampLevel::Major, true)
            ]
        );
    }

    #[test]
    fn power_off_order_and_countermeasures() {
        let f = json!({
            "vehicle": {"state": {"power": {
                "gravity_generators": false, "engines": false, "powerplants": true,
                "shield_emitters": false, "sensors": "x"}}},
            "weapons": {"countermeasures": [
                {"type": "COUNTERMEASURE_TYPE_NOISE", "amount": 3},
                {"type": "COUNTERMEASURE_TYPE_DECOY", "amount": 1.5},
                {"type": "COUNTERMEASURE_TYPE_OTHER", "amount": 9}]}
        });
        let ship = Snapshot::from_json(&f).ship.unwrap();
        assert_eq!(
            ship.power_off,
            ["engines", "shield_emitters", "gravity_generators"]
        );
        assert!(ship.power_known);
        assert_eq!(
            ship.countermeasures,
            Some(Countermeasures {
                decoy: None,
                noise: Some(3)
            })
        );
        let f = json!({"vehicle": {"state": {"power": {"sensors": 1}}}});
        assert!(!Snapshot::from_json(&f).ship.unwrap().power_known);
    }

    #[test]
    fn seat_labels() {
        let cases = [
            (
                "MOCK_Ship_Seat_Pilot_12345678",
                Some("MOCK_Ship"),
                Some("Pilot"),
            ),
            (
                "MOCK_Ship_Seat_Pilot_123456789012",
                Some("MOCK_Ship"),
                Some("Pilot"),
            ),
            (
                "mock_ship_Turret_Top_123456",
                Some("MOCK_Ship"),
                Some("Turret Top"),
            ),
            ("Copilot_Chair", Some("MOCK_Ship"), Some("Copilot Chair")),
            ("MOCK_Ship_Seat_12345678", Some("MOCK_Ship"), None),
            ("Seat_Gunner_12345", None, Some("Gunner 12345")),
        ];
        for (raw, class, want) in cases {
            assert_eq!(seat_label(raw, class).as_deref(), want, "{raw}");
        }
        assert_eq!(
            seat_label(&"a_".repeat(40), None).unwrap().chars().count(),
            40
        );
    }

    #[test]
    fn actor_and_place() {
        let f = json!({"actor": {"state": {
            "locomotion": "ACTOR_LOCOMOTION_STATE_UNSPECIFIED",
            "operator_mode": "ACTOR_OPERATOR_MODE_COMBAT",
            "crime_stat": 3,
            "location": {"hierarchy": [
                {"display_name": "Mock  System"}, {"display_name": "  "}, {"id": "x"},
                {"display_name": "Mock Moon"}],
                "armistice_zone": true}}}});
        let snap = Snapshot::from_json(&f);
        assert_eq!(snap.actor.locomotion, None);
        assert_eq!(snap.actor.operator_mode.as_deref(), Some("guns"));
        assert_eq!(snap.actor.crime_stat, Some(3));
        let p = snap.place.unwrap();
        assert_eq!(p.path, ["Mock System", "Mock Moon"]);
        assert_eq!(p.name.as_deref(), Some("Mock Moon"));
        assert_eq!((p.jurisdiction, p.armistice), (None, Some(true)));
        // an empty location block is a place with nothing known
        let f = json!({"actor": {"state": {"location": {}}}});
        assert_eq!(Snapshot::from_json(&f).place, Some(Place::default()));
        let f = json!({"actor": {"state": {"operator_mode": "ACTOR_OPERATOR_MODE_UNSPECIFIED"}}});
        assert_eq!(Snapshot::from_json(&f).actor.operator_mode, None);
    }

    #[test]
    fn num_rules() {
        let f = json!({
            "actor": {"vitals": {"heart_rate": 60.123456, "gravity": true,
                                  "health": {"current": "x"}}},
            "vehicle": {"state": {"flight": {"instruments": {"speed": 3.4028235e38}}}}
        });
        let snap = Snapshot::from_json(&f);
        assert_eq!(snap.vitals.heart_rate, Some(60.1235));
        assert_eq!(snap.vitals.gravity, None);
        assert_eq!(snap.vitals.health, None);
        assert_eq!(snap.ship.unwrap().speed, None);
        assert_eq!(Snapshot::from_json(&json!({})), Snapshot::default());
    }

    #[test]
    fn throttle_ten_hz() {
        let mut t = Throttle::default();
        let t0 = Instant::now();
        assert!(t.admit(t0));
        assert!(!t.admit(t0 + Duration::from_millis(50)));
        assert_eq!(t.next_at(t0 + Duration::from_millis(50)), t0 + UI_INTERVAL);
        assert!(t.admit(t0 + UI_INTERVAL));
        // 20 Hz in for one second: at most 10 out.
        let mut t = Throttle::default();
        let out = (0..20)
            .filter(|i| t.admit(t0 + Duration::from_millis(50 * i)))
            .count();
        assert_eq!(out, 10);
    }
}
