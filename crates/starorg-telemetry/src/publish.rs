//! Views to signal batches (spec: `docs/plans/specs/v2-signals.md`, section 7).
//!
//! Pure: every function takes views this crate already builds and returns a
//! [`Batch`](starorg_signals::Batch). The app hands the batch to the bus. Nothing here reads a
//! file, a clock or a lock.
//!
//! No `identity.*` signal is filled, and neither are the two `mission.tracked` text signals:
//! a handle, a balance, a ship's name, a shard or a contract title never enters a batch.

use serde_json::Value as Json;
use starorg_core::telemetry::watches::WATCHES;
use starorg_signals::{Batch, Family, Kind, SignalId, State, Value};

use crate::alerts::{Alert, Rule, Severity};
use crate::context::{ContextView, Mode};
use crate::controls::{self, GroupState, Index};
use crate::frames::{Frame, LAMP_KEYS, LampLevel, QuantumState, Ship, num};
use crate::gamelog::marks::{self, LogNow, LogPlace, Mark, Marks, Slot};
use crate::gamelog::missions::MissionsView;
use crate::gamelog::missions::cooldowns::{MissionCooldowns, ReadyStage, ready_stage};
use crate::gamelog::missions::health::{HealthLevel, ServerNet};
use crate::guns::GunState;
use crate::sent::{self, Sent};
use crate::shields::{FACE_SLOTS, Recharge};

/// Map group id to signal id, in map order. A pin test holds the two tables together.
pub const CONTROL_SIGNALS: [(&str, &str); 35] = [
    ("lights", "control.lights"),
    ("gear", "control.gear"),
    ("vtol", "control.vtol"),
    ("transform", "control.transform"),
    ("gsafe", "control.ifcs.g_safe"),
    ("esp", "control.ifcs.esp"),
    ("prox", "control.ifcs.proximity_assist"),
    ("decoupled", "control.ifcs.decoupled"),
    ("speed_limiter", "control.ifcs.speed_limiter"),
    ("gravity_comp", "control.ifcs.gravity_comp"),
    ("stability", "control.ifcs.stability"),
    ("ifcs_core", "control.ifcs.core"),
    ("wind_comp", "control.ifcs.wind_comp"),
    ("command", "control.ifcs.command"),
    ("master", "control.master_mode"),
    ("power", "control.power.main"),
    ("power_shields", "control.power.shields"),
    ("power_thrusters", "control.power.thrusters"),
    ("power_weapons", "control.power.weapons"),
    ("light_amp", "control.light_amp"),
    ("adv_hud", "control.adv_hud"),
    ("doors", "control.doors"),
    ("door_locks", "control.door_locks"),
    ("gmeter", "control.g_meter"),
    ("qdrive", "control.quantum_drive"),
    ("radar", "control.radar"),
    ("gimbals", "control.weapons.gimbals"),
    ("magnified_ui", "control.weapons.magnified_ui"),
    ("stagger", "control.weapons.stagger"),
    ("pip_fade", "control.weapons.pip_fade"),
    ("prec_lines", "control.weapons.precision_lines"),
    ("pip_lag", "control.weapons.pip_lag"),
    ("pip_single", "control.weapons.pip_single"),
    ("operator", "control.operator_mode"),
    ("operator_guns", "control.operator_guns"),
];

/// The families [`frame_batch`] fills. A stale stream clears these and leaves the mission
/// and `game.log.*` signals, which come from Game.log (`Publisher::frames_stale`).
pub const FRAME_FAMILIES: [Family; 5] = [
    Family::Control,
    Family::Ship,
    Family::Alert,
    Family::Game,
    Family::Actor,
];

/// The map's label for a part that is moving (VTOL, transform); the signal key is `MOVING`.
pub const MOVING_LABEL: &str = "...";
pub const MOVING_KEY: &str = "MOVING";

/// The signal key of a map label: `NAV · SPOOLING` is `NAV`, `MAJOR!` is `MAJOR`, `...` is
/// `MOVING`. The second value: the label carried a flashing mark.
pub fn label_key(label: &str) -> (&str, bool) {
    let base = label.split(" · ").next().unwrap_or(label);
    let (base, flashing) = match base.strip_suffix('!') {
        Some(b) => (b, true),
        None => (base, false),
    };
    if base == MOVING_LABEL {
        (MOVING_KEY, flashing)
    } else {
        (base, flashing)
    }
}

fn sig(id: &str) -> SignalId {
    SignalId::of(id).unwrap_or_else(|| panic!("{id} is in the signal catalogue"))
}

/// A state value with one of the signal's own keys; `N/A` for a key the catalogue does not
/// list (a new enum value in a newer build).
fn state_value(id: SignalId, key: &str, on: Option<bool>, caution: bool, pending: bool) -> Value {
    let Kind::State { keys } = id.def().kind else {
        return Value::NotAvailable;
    };
    match keys.iter().copied().find(|k| *k == key) {
        Some(key) => Value::State(State {
            key,
            on,
            caution,
            pending,
        }),
        None => Value::NotAvailable,
    }
}

fn number(v: Option<f64>) -> Value {
    v.map_or(Value::NotAvailable, Value::Number)
}

fn count(v: Option<u32>) -> Value {
    v.map_or(Value::NotAvailable, Value::Count)
}

fn time(v: Option<i64>) -> Value {
    v.map_or(Value::NotAvailable, Value::TimeMs)
}

fn flag(v: Option<bool>) -> Value {
    v.map_or(Value::NotAvailable, Value::Bool)
}

fn text(v: Option<&str>) -> Value {
    v.filter(|s| !s.is_empty())
        .map_or(Value::NotAvailable, |s| Value::Text(s.into()))
}

// ---- control ------------------------------------------------------------------------------

/// One group's signal value.
pub fn control_value(id: SignalId, state: GroupState) -> Value {
    match state {
        GroupState::NoData => Value::NoData,
        GroupState::NoShip => Value::NoShip,
        GroupState::Absent => Value::NotAvailable,
        GroupState::Known { state, caution } => match (state.value, id.def().kind) {
            (Some(n), Kind::Number { .. }) => Value::Number(n),
            _ => {
                let (key, flashing) = label_key(&state.label);
                state_value(id, key, state.on, caution, state.pending || flashing)
            }
        },
    }
}

fn controls(batch: &mut Batch, index: &Index, raw: Option<&Json>) {
    for (group, id) in CONTROL_SIGNALS {
        let id = sig(id);
        let value = match index.map.groups.iter().find(|g| g.id == group) {
            Some(g) => control_value(id, controls::group_state(g, raw)),
            None => Value::NotAvailable,
        };
        batch.set(id, value);
    }
}

/// What this app last sent for the switches the game does not report. Without a vehicle there is
/// nothing it could be about.
fn last_sent(batch: &mut Batch, ship: bool, sent: Sent) {
    for (s, on) in sent::SWITCHES.iter().zip(sent.0) {
        let id = sig(s.signal);
        let key = match on {
            None => sent::NONE,
            Some(true) => s.on,
            Some(false) => s.off,
        };
        let value = match ship {
            true => state_value(id, key, on, false, false),
            false => Value::NoShip,
        };
        batch.set(id, value);
    }
}

/// [`last_sent`] alone, between two frames: right after a press.
pub fn sent_batch(sent: Sent) -> Batch {
    let mut batch = Batch::new();
    last_sent(&mut batch, true, sent);
    batch
}

// ---- ship ---------------------------------------------------------------------------------

const SHIP_SIGNALS: [&str; 75] = [
    "ship.speed",
    "ship.vertical_speed",
    "ship.heading",
    "ship.altitude",
    "ship.g",
    "ship.g_peak",
    "ship.hull",
    "ship.shield",
    "ship.shield.faces",
    "ship.fuel.hydrogen",
    "ship.fuel.quantum",
    "ship.boost",
    "ship.vehicle_type",
    "ship.class",
    "ship.lamp.pwr",
    "ship.lamp.wpn",
    "ship.lamp.thr",
    "ship.lamp.shld",
    "ship.lamp.cool",
    "ship.lamp.qdrv",
    "ship.lamp.radr",
    "ship.lamp.prox",
    "ship.lamp.hit",
    "ship.lamp.misl",
    "ship.countermeasures.decoy",
    "ship.countermeasures.noise",
    "ship.quantum.state",
    "ship.quantum.spool",
    "ship.quantum.calibration",
    "ship.quantum.eta",
    "ship.altitude_radar",
    "ship.atmosphere",
    "ship.landed",
    "ship.boost.engaged",
    "ship.boost.critical",
    "ship.guns.total",
    "ship.guns.ready",
    "ship.power.coolers",
    "ship.power.life_support",
    "ship.power.sensors",
    "ship.power.shield_emitters",
    "ship.power.gravity_generators",
    "ship.quantum.distance",
    "ship.quantum.progress",
    "ship.quantum.floor",
    "ship.cruise",
    "ship.gun1.name",
    "ship.gun1.state",
    "ship.gun2.name",
    "ship.gun2.state",
    "ship.gun3.name",
    "ship.gun3.state",
    "ship.gun4.name",
    "ship.gun4.state",
    "ship.gun5.name",
    "ship.gun5.state",
    "ship.gun6.name",
    "ship.gun6.state",
    "ship.gun7.name",
    "ship.gun7.state",
    "ship.gun8.name",
    "ship.gun8.state",
    "ship.quantum.destination_kind",
    "ship.face1.recharge",
    "ship.face1.recharge_in",
    "ship.face2.recharge",
    "ship.face2.recharge_in",
    "ship.face3.recharge",
    "ship.face3.recharge_in",
    "ship.face4.recharge",
    "ship.face4.recharge_in",
    "ship.face5.recharge",
    "ship.face5.recharge_in",
    "ship.face6.recharge",
    "ship.face6.recharge_in",
];

/// Guns with signals of their own.
const GUN_SLOTS: usize = 8;

/// The [`crate::frames::POWER_KEYS`] with no control group of their own.
const POWER_SIGNALS: [&str; 5] = [
    "coolers",
    "life_support",
    "sensors",
    "shield_emitters",
    "gravity_generators",
];

/// How much of a quantum jump is done. The game sends only the distance left, so it counts
/// from the longest distance seen while traveling; a jump already under way when the stream
/// began counts from there. One per stream, stepped once a frame.
#[derive(Debug, Clone, Default)]
pub struct JumpProgress {
    longest: Option<f64>,
}

impl JumpProgress {
    /// 0..1 while traveling with a distance; `None` otherwise (and the next jump starts anew).
    pub fn step(&mut self, ship: Option<&Ship>) -> Option<f64> {
        let left = ship
            .and_then(|s| s.quantum.as_ref())
            .filter(|q| q.state == QuantumState::Traveling)
            .and_then(|q| q.distance_m);
        let Some(left) = left else {
            // A frame of the jump without its distance keeps the start.
            let traveling = ship
                .and_then(|s| s.quantum.as_ref())
                .is_some_and(|q| q.state == QuantumState::Traveling);
            if !traveling {
                self.longest = None;
            }
            return None;
        };
        let longest = self.longest.map_or(left, |l| l.max(left));
        self.longest = Some(longest);
        (longest > 0.0).then(|| (1.0 - left / longest).clamp(0.0, 1.0))
    }
}

/// Over or under the body's estimated quantum floor; `None` where the cockpit shows nothing
/// either (no body, no altitude, not a spaceship, a jump aligning or under way).
fn quantum_floor(frame: &Frame) -> Option<&'static str> {
    let s = frame.snapshot.ship.as_ref()?;
    if s.vehicle_type.as_deref().is_some_and(|t| t != "ship") {
        return None;
    }
    if s.quantum
        .as_ref()
        .is_some_and(|q| matches!(q.state, QuantumState::Aligning | QuantumState::Traveling))
    {
        return None;
    }
    let floor = frame.qt_floor.as_ref()?.floor_m;
    let altitude = crate::qtfloor::altitude_of(&frame.raw)?;
    (floor.is_finite() && floor > 0.0).then_some(if altitude >= floor { "clear" } else { "low" })
}

/// The ship values the snapshot does not hold, read from the frame itself (the snapshot goes to
/// the screens and the bridge as it is, so it did not grow for these).
fn ship_more(batch: &mut Batch, frame: &Frame, jump: Option<f64>, recharge: &[Recharge]) {
    let mut set = |id: &str, v: Value| {
        batch.set(sig(id), v);
    };
    let raw = &frame.raw;
    let vs = &raw["vehicle"]["state"];
    let ins = &vs["flight"]["instruments"];
    set("ship.altitude_radar", number(num(ins, &["radar_altitude"])));
    set(
        "ship.atmosphere",
        number(num(ins, &["atmospheric_density"]).filter(|d| *d >= 0.0)),
    );
    set(
        "ship.landed",
        flag(vs["flight"]["state"]["is_landed"].as_bool()),
    );
    set(
        "ship.boost.engaged",
        flag(ins["boost"]["engaged"].as_bool()),
    );
    set(
        "ship.boost.critical",
        flag(ins["boost"]["critical"].as_bool()),
    );
    // Some seats send an empty list: not reported, not "no guns".
    let guns = raw["weapons"]["weapons"]
        .as_array()
        .filter(|l| !l.is_empty());
    set(
        "ship.guns.total",
        count(guns.map(|l| l.len().min(u32::MAX as usize) as u32)),
    );
    let ready = guns
        .filter(|l| l.iter().any(|g| g["ready_to_fire"].is_boolean()))
        .map(|l| {
            l.iter()
                .filter(|g| {
                    g["ready_to_fire"].as_bool() == Some(true)
                        && g["is_powered"].as_bool() != Some(false)
                })
                .count() as u32
        });
    set("ship.guns.ready", count(ready));
    for i in 0..GUN_SLOTS {
        let gun = frame.guns.get(i);
        let id = |part: &str| sig(&format!("ship.gun{}.{part}", i + 1));
        set(id("name").as_str(), text(gun.map(|g| g.name.as_str())));
        let state = match gun {
            Some(g) => state_value(
                id("state"),
                g.state.key(),
                None,
                g.state == GunState::Off,
                false,
            ),
            None => Value::NotAvailable,
        };
        set(id("state").as_str(), state);
    }
    for i in 0..FACE_SLOTS {
        let face = recharge.get(i).copied();
        let id = sig(&format!("ship.face{}.recharge", i + 1));
        set(
            id.as_str(),
            face.map_or(Value::NotAvailable, |r| {
                state_value(id, r.key(), None, false, false)
            }),
        );
        let left = face.and_then(Recharge::seconds).map(f64::from);
        set(&format!("ship.face{}.recharge_in", i + 1), number(left));
    }
    for key in POWER_SIGNALS {
        let id = sig(&format!("ship.power.{key}"));
        let value = match vs["power"][key].as_bool() {
            // Off is worth a look, as for the switches the map holds; many ships have no
            // gravity generator and always send false for it.
            Some(on) => state_value(
                id,
                if on { "ON" } else { "OFF" },
                Some(on),
                !on && key != "gravity_generators",
                false,
            ),
            None => Value::NotAvailable,
        };
        set(id.as_str(), value);
    }
    let quantum = frame
        .snapshot
        .ship
        .as_ref()
        .and_then(|s| s.quantum.as_ref());
    set(
        "ship.quantum.distance",
        number(quantum.and_then(|q| q.distance_m)),
    );
    set(
        "ship.quantum.destination_kind",
        match quantum.and_then(|q| q.destination.as_deref()) {
            Some(name) => state_value(
                sig("ship.quantum.destination_kind"),
                crate::destination::kind_of(name),
                None,
                false,
                false,
            ),
            None => Value::NotAvailable,
        },
    );
    set("ship.quantum.progress", number(jump));
    set(
        "ship.quantum.floor",
        match quantum_floor(frame) {
            Some(key) => state_value(sig("ship.quantum.floor"), key, None, key == "low", false),
            None => Value::NotAvailable,
        },
    );
    let cruise = &vs["flight"]["settings"]["ifcs_cruise_mode"];
    set(
        "ship.cruise",
        flag(
            match (cruise["active"].as_bool(), cruise["enabled"].as_bool()) {
                (Some(true), _) => Some(true),
                (_, Some(false)) => Some(false),
                (active, _) => active,
            },
        ),
    );
}

// ---- actor --------------------------------------------------------------------------------

/// The player's body and the air around it. The handle, the balance, the seat's name and the
/// place are never read here.
fn actor(batch: &mut Batch, frame: &Frame) {
    let mut set = |id: &str, v: Value| {
        batch.set(sig(id), v);
    };
    let v = &frame.snapshot.vitals;
    let ratio = |x: Option<f64>| number(x.map(|x| x.clamp(0.0, 1.0)));
    // 0..100 in the frame; oxygen is 0..1 already.
    set("actor.health", ratio(v.health.map(|h| h / 100.0)));
    set("actor.oxygen", ratio(v.oxygen));
    set("actor.heart_rate", number(v.heart_rate));
    set("actor.body_temperature", number(v.body_temperature));
    set("actor.gravity", number(v.gravity));
    set("actor.food", ratio(v.hunger));
    set("actor.drink", ratio(v.thirst));
    let a = &frame.raw["actor"];
    set(
        "actor.intoxication",
        count(
            a["vitals"]["intoxication_level"]
                .as_u64()
                .and_then(|n| u32::try_from(n).ok()),
        ),
    );
    let env = &a["environment"];
    set(
        "actor.environment.temperature",
        number(num(env, &["external_temperature"])),
    );
    set(
        "actor.environment.radiation",
        number(num(env, &["ambient_radiation_rate"]).map(|r| r.max(0.0))),
    );
    set(
        "actor.environment.breathable",
        flag(env["breathable_atmosphere"].as_bool()),
    );
}

fn ship(batch: &mut Batch, ship: Option<&Ship>) {
    let Some(s) = ship else {
        for id in SHIP_SIGNALS {
            batch.set(sig(id), Value::NoShip);
        }
        return;
    };
    let mut set = |id: &str, v: Value| {
        batch.set(sig(id), v);
    };
    set("ship.speed", number(s.speed));
    set("ship.vertical_speed", number(s.vsi));
    set("ship.heading", number(s.heading.map(f64::from)));
    set("ship.altitude", number(s.altitude));
    set("ship.g", number(s.g));
    set("ship.g_peak", number(s.g_peak));
    set("ship.hull", number(s.hull));
    set("ship.shield", number(s.shield));
    set(
        "ship.shield.faces",
        if s.shield_faces.is_empty() {
            Value::NotAvailable
        } else {
            Value::Ratios(s.shield_faces.iter().map(|x| *x as f32).collect())
        },
    );
    set("ship.fuel.hydrogen", number(s.hydrogen_fuel));
    set("ship.fuel.quantum", number(s.quantum_fuel));
    set("ship.boost", number(s.boost));
    set(
        "ship.vehicle_type",
        match s.vehicle_type.as_deref() {
            Some(t) => state_value(sig("ship.vehicle_type"), t, None, false, false),
            None => Value::NotAvailable,
        },
    );
    set("ship.class", text(s.class_name.as_deref()));
    for key in LAMP_KEYS {
        let id = sig(&format!("ship.lamp.{key}"));
        let value = match s.lamps.iter().find(|l| l.key == key) {
            Some(l) => {
                let level = match l.level {
                    LampLevel::Off => "off",
                    LampLevel::Nominal => "nominal",
                    LampLevel::Minor => "minor",
                    LampLevel::Major => "major",
                    LampLevel::Unknown => "unknown",
                };
                state_value(id, level, None, false, l.flashing)
            }
            None => Value::NotAvailable,
        };
        set(id.as_str(), value);
    }
    let cm = s.countermeasures;
    set(
        "ship.countermeasures.decoy",
        count(cm.and_then(|c| c.decoy)),
    );
    set(
        "ship.countermeasures.noise",
        count(cm.and_then(|c| c.noise)),
    );
    match &s.quantum {
        Some(q) => {
            let key = match q.state {
                QuantumState::Off => "off",
                QuantumState::Idle => "idle",
                QuantumState::Aligning => "aligning",
                QuantumState::Traveling => "traveling",
                QuantumState::Cooldown => "cooldown",
            };
            set(
                "ship.quantum.state",
                state_value(sig("ship.quantum.state"), key, None, false, false),
            );
            set("ship.quantum.spool", Value::Number(q.spool));
            set("ship.quantum.calibration", Value::Number(q.calibration));
            set("ship.quantum.eta", number(q.eta_s.map(f64::from)));
        }
        None => {
            for id in [
                "ship.quantum.state",
                "ship.quantum.spool",
                "ship.quantum.calibration",
                "ship.quantum.eta",
            ] {
                set(id, Value::NotAvailable);
            }
        }
    }
}

// ---- alert --------------------------------------------------------------------------------

/// What the alert engine knows after it read a frame. `None` in [`FrameInput`]: the engine
/// is not told of (Notifications off, a replay), and every `alert.*` reads `N/A`.
#[derive(Debug, Clone, Copy)]
pub struct AlertInput<'a> {
    /// The engine's rules, with the user's changes applied.
    pub rules: &'a [Rule],
    /// `AlertEngine::active_now`.
    pub holding: &'a [String],
    /// What the engine returned for this frame.
    pub fired: &'a [Alert],
}

fn alert_ids() -> impl Iterator<Item = SignalId> {
    SignalId::all().filter(|id| id.def().family == Family::Alert)
}

fn severity_key(s: Option<Severity>) -> &'static str {
    match s {
        None => "none",
        Some(Severity::Info) => "info",
        Some(Severity::Warn) => "warn",
        Some(Severity::Critical) => "critical",
    }
}

fn alerts(batch: &mut Batch, input: Option<AlertInput<'_>>) {
    let Some(a) = input else {
        // A pulse keeps its count: it is a counter, and nothing fires while the engine is off.
        for id in alert_ids().filter(|id| !id.def().kind.is_pulse()) {
            batch.set(id, Value::NotAvailable);
        }
        return;
    };
    let rule = |name: &str| a.rules.iter().find(|r| r.id == name && r.enabled);
    for id in alert_ids() {
        if !matches!(id.def().kind, Kind::AlertLevel { .. }) {
            continue;
        }
        let name = &id.as_str()["alert.".len()..];
        let value = if rule(name).is_some() {
            // The engine keeps a rule's reading only in the alert it fires, so a level
            // carries no number yet: one that shows for a single frame would be noise.
            Value::Alert {
                active: a.holding.iter().any(|h| h == name),
                value: None,
            }
        } else {
            Value::NotAvailable
        };
        batch.set(id, value);
    }
    let held = a.holding.iter().filter_map(|h| rule(h));
    batch.set(
        sig("alert.active.count"),
        Value::Count(held.clone().count() as u32),
    );
    batch.set(
        sig("alert.active.severity"),
        state_value(
            sig("alert.active.severity"),
            severity_key(held.map(|r| r.severity).max()),
            None,
            false,
            false,
        ),
    );
    alert_pulses(batch, a.fired);
}

/// The `alert.*` signals alone (the user's own screens, whatever Notifications says).
pub fn alert_batch(input: AlertInput<'_>) -> Batch {
    let mut batch = Batch::new();
    alerts(&mut batch, Some(input));
    batch
}

/// One pulse of `alert.fired` for each alert, and one of `alert.<rule>` when the rule is an
/// event rule. Test alerts and Game.log sounds are not alerts and count nowhere. Also the
/// whole batch for the event alerts of the Game.log thread.
pub fn alert_pulses(batch: &mut Batch, fired: &[Alert]) {
    for f in fired
        .iter()
        .filter(|f| !f.test && !f.sound_only && !f.local_only)
    {
        batch.pulse(sig("alert.fired"));
        if let Some(id) = SignalId::of(&format!("alert.{}", f.rule))
            && matches!(id.def().kind, Kind::AlertPulse { .. })
        {
            batch.pulse(id);
        }
    }
}

// ---- game ---------------------------------------------------------------------------------

fn game(batch: &mut Batch, frame: &Frame, context: &ContextView, log_armistice: Option<bool>) {
    let mode = context.mode;
    batch.set(
        sig("game.mode"),
        state_value(sig("game.mode"), mode.as_str(), None, false, false),
    );
    batch.set(
        sig("game.in_ship"),
        Value::Bool(matches!(mode, Mode::Pilot | Mode::Gunner | Mode::Crew)),
    );
    batch.set(
        sig("game.on_foot"),
        Value::Bool(matches!(mode, Mode::Onfoot | Mode::Eva)),
    );
    let snap = &frame.snapshot;
    batch.set(
        sig("game.locomotion"),
        text(snap.actor.locomotion.as_deref()),
    );
    batch.set(
        sig("game.armistice"),
        flag(
            snap.place
                .as_ref()
                .and_then(|p| p.armistice)
                .or(log_armistice),
        ),
    );
    batch.set(sig("game.crime_stat"), count(snap.actor.crime_stat));
    let perf = snap.perf.as_ref();
    batch.set(sig("game.perf.fps"), number(perf.and_then(|p| p.fps)));
    batch.set(
        sig("game.perf.frame_time"),
        number(perf.and_then(|p| p.frame_time_ms)),
    );
    batch.set(
        sig("game.perf.gpu_time"),
        number(perf.and_then(|p| p.gpu_ms)),
    );
    let net = ServerNet::of(&frame.raw);
    batch.set(sig("game.net.ping"), number(net.and_then(|n| n.ping_ms)));
    batch.set(
        sig("game.net.packet_loss"),
        number(net.and_then(|n| n.packet_loss_pct)),
    );
    batch.set(
        sig("game.net.server_fps"),
        number(net.and_then(|n| n.server_fps)),
    );
}

// ---- the three batches --------------------------------------------------------------------

/// What one frame gives the bus.
#[derive(Debug, Clone, Copy)]
pub struct FrameInput<'a> {
    pub frame: &'a Frame,
    /// The committed context after this frame.
    pub context: &'a ContextView,
    pub alerts: Option<AlertInput<'a>>,
    /// The Game.log armistice flag, used when the frame has no location block. `None`: the
    /// Game.log reader is off.
    pub log_armistice: Option<bool>,
    /// [`JumpProgress::step`] of this frame.
    pub jump: Option<f64>,
    /// When each shield face starts to recharge ([`crate::shields::RechargeTracker`]); empty when
    /// nothing follows them.
    pub recharge: &'a [Recharge],
    /// What was last sent from this seat ([`crate::sent::LastSent::step`] of this frame).
    pub sent: Sent,
}

/// Every `control.*`, `ship.*` and `actor.*` signal, every `alert.*` level, and the frame part of
/// `game.*` (all but link, running and channel: [`link_batch`]).
pub fn frame_batch(index: &Index, input: FrameInput<'_>) -> Batch {
    let mut batch = Batch::new();
    let raw = Some(&input.frame.raw).filter(|r| !r.is_null());
    controls(&mut batch, index, raw);
    last_sent(&mut batch, input.frame.snapshot.ship.is_some(), input.sent);
    ship(&mut batch, input.frame.snapshot.ship.as_ref());
    if input.frame.snapshot.ship.is_some() {
        ship_more(&mut batch, input.frame, input.jump, input.recharge);
    }
    actor(&mut batch, input.frame);
    alerts(&mut batch, input.alerts);
    game(&mut batch, input.frame, input.context, input.log_armistice);
    batch
}

/// The plain `mission.*` signals. `missions` is `None` while "Missions" is off: all read
/// `N/A`. `cooldowns` is `None` when the host has no cooldown table for the channel.
pub fn mission_batch(
    missions: Option<&MissionsView>,
    cooldowns: Option<&MissionCooldowns>,
    now_ms: i64,
) -> Batch {
    let mut batch = Batch::new();
    let mut set = |id: &str, v: Value| {
        batch.set(sig(id), v);
    };
    match missions {
        Some(m) => {
            let t = &m.tracked_contract;
            set(
                "mission.active.count",
                Value::Count(m.active.len().min(u32::MAX as usize) as u32),
            );
            set(
                "mission.tracked.objectives_done",
                count(t.objectives_completed),
            );
            set(
                "mission.tracked.objectives_total",
                count(t.objectives_total),
            );
            set("mission.tracked.ends_at", time(t.ends_at_ms));
            let level = match m.health.level {
                HealthLevel::Ok => "ok",
                HealthLevel::Degraded => "degraded",
                HealthLevel::Bad => "bad",
                HealthLevel::Unknown => "unknown",
            };
            set(
                "mission.server.health",
                state_value(sig("mission.server.health"), level, None, false, false),
            );
            set(
                "mission.server.score",
                if m.health.level == HealthLevel::Unknown {
                    Value::NotAvailable
                } else {
                    Value::Number(f64::from(m.health.score))
                },
            );
            // Counts only: the names, the places and the amounts of the session stay out.
            set("mission.tracked.present", Value::Bool(t.present));
            let s = &m.summary;
            let c = &m.session.counts;
            set("mission.session.play_time", number(s.play_s));
            for (id, n) in [
                ("accepted", c.accepted),
                ("completed", c.complete),
                (
                    "not_completed",
                    c.fail
                        .saturating_add(c.abandon)
                        .saturating_add(c.withdrawn)
                        .saturating_add(c.expired),
                ),
                ("deaths", s.deaths),
                ("disconnects", s.disconnects),
                ("blueprints", s.blueprints),
                ("ships_lost", s.ships_lost),
            ] {
                set(&format!("mission.session.{id}"), Value::Count(n));
            }
        }
        None => {
            for id in [
                "mission.active.count",
                "mission.tracked.objectives_done",
                "mission.tracked.objectives_total",
                "mission.tracked.ends_at",
                "mission.server.health",
                "mission.server.score",
                "mission.tracked.present",
                "mission.session.play_time",
                "mission.session.accepted",
                "mission.session.completed",
                "mission.session.not_completed",
                "mission.session.deaths",
                "mission.session.disconnects",
                "mission.session.blueprints",
                "mission.session.ships_lost",
            ] {
                set(id, Value::NotAvailable);
            }
        }
    }
    match cooldowns.filter(|_| missions.is_some()) {
        Some(c) => {
            // Still running: not past its firm bound. The earliest time is only an estimate.
            let running = c.items.iter().filter(|i| {
                ready_stage(i.earliest_ms, i.latest_ms, now_ms) != Some(ReadyStage::Up)
            });
            set(
                "mission.cooldown.running.count",
                Value::Count(running.clone().count() as u32),
            );
            set(
                "mission.cooldown.next_ready_at",
                time(
                    running
                        .filter_map(|i| i.latest_ms.or(i.earliest_ms))
                        .filter(|t| *t > now_ms)
                        .min(),
                ),
            );
        }
        None => {
            set("mission.cooldown.running.count", Value::NotAvailable);
            set("mission.cooldown.next_ready_at", Value::NotAvailable);
        }
    }
    batch
}

// ---- game.log -----------------------------------------------------------------------------

/// An event the log told just now (`event`: a mark's key or `watch<n>`), for the event sounds.
/// `words` are fixed: a mark's, or "Game log watch 3".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogFired {
    pub event: String,
    pub words: String,
    pub t_ms: i64,
}

/// An event older than this (log time) counts and has its time, but is no pulse: a log read
/// from its start is not news ([`crate::alerts::EVENT_MAX_AGE_S`]).
const LOG_NEWS_MS: i64 = crate::alerts::EVENT_MAX_AGE_S as i64 * 1000;

/// The `game.log.*` signals of one Game.log reader. One per reader, stepped once a poll: at most
/// one pulse a signal each time, however many lines matched (`.count` has them all).
#[derive(Debug, Default)]
pub struct LogSignals {
    marks: [u64; marks::MARKS],
    watches: [u64; WATCHES],
    last: Vec<(SignalId, Value)>,
}

impl LogSignals {
    /// `contracts`: the missions fold's marks (`None`: "Missions" is off, those read `N/A`).
    /// `closed`: the game is gone (`gamelog::missions::game_closed`): counts stay, states and
    /// times read `N/A`. The batch is `None` when nothing changed.
    pub fn step(
        &mut self,
        now: &LogNow,
        contracts: Option<&Marks>,
        closed: bool,
        now_ms: i64,
    ) -> (Option<Batch>, Vec<LogFired>) {
        let mut out: Vec<(SignalId, Value)> = Vec::with_capacity(64);
        let mut batch = Batch::new();
        let mut fired = Vec::new();
        let mut set = |id: &str, v: Value| out.push((sig(id), v));
        let since = |s: Slot| {
            number(
                s.last_ms
                    .filter(|_| !closed)
                    .map(|t| ((now_ms - t).max(0) / 1000) as f64),
            )
        };
        let news = |s: Slot| s.last_ms.filter(|t| !closed && now_ms - t <= LOG_NEWS_MS);
        for (i, m) in Mark::ALL.into_iter().enumerate() {
            let key = m.key();
            let from = if m.from_missions() {
                contracts
            } else {
                Some(&now.marks)
            };
            let slot = from.map(|f| f.get(m)).unwrap_or_default();
            set(&format!("game.log.{key}.since"), since(slot));
            if slot.total > self.marks[i]
                && let Some(t_ms) = news(slot)
            {
                batch.pulse(sig(&format!("game.log.{key}")));
                fired.push(LogFired {
                    event: key.into(),
                    words: m.words().into(),
                    t_ms,
                });
            }
            self.marks[i] = slot.total;
        }
        let here = now.place.filter(|_| !closed);
        let on = matches!(here, Some(LogPlace::Game | LogPlace::Arena));
        set("game.log.in_session", flag((!closed).then_some(on)));
        set(
            "game.log.place",
            match here {
                Some(p) => state_value(sig("game.log.place"), p.key(), None, false, false),
                None => Value::NotAvailable,
            },
        );
        set(
            "game.log.session_time",
            number(
                now.joined_ms
                    .filter(|_| on)
                    .map(|t| ((now_ms - t).max(0) / 1000) as f64),
            ),
        );
        set(
            "game.log.queue_position",
            count(now.queue_position.filter(|_| !closed)),
        );
        set(
            "game.log.ships_nearby",
            count(on.then_some(now.ships_nearby)),
        );
        set("game.log.disconnects", Value::Count(now.disconnects));
        // The injuries the HUD reported: the player's own body, like the vitals. While the game
        // is gone they read N/A (nothing says what happened since); none is N/A too, with a
        // count of 0 and `none` as the worst.
        let inj = &now.injuries;
        set(
            "game.log.injuries",
            text((!closed).then_some(inj.text.as_str())),
        );
        set(
            "game.log.injuries.count",
            count((!closed).then_some(inj.count)),
        );
        set(
            "game.log.injuries.worst",
            if closed {
                Value::NotAvailable
            } else {
                state_value(
                    sig("game.log.injuries.worst"),
                    inj.worst.map_or("none", |w| w.key()),
                    None,
                    false,
                    false,
                )
            },
        );
        let last = [Some(&now.marks), contracts]
            .into_iter()
            .flatten()
            .filter_map(Marks::last)
            .max_by_key(|l| l.2);
        // The number tells two of the same apart: a list shows a line for each.
        let words = last.map(|(m, n, _)| format!("{} ({n})", m.words()));
        set("game.log.last_event", text(words.as_deref()));
        for (i, w) in now.watches.iter().enumerate() {
            let id = format!("game.log.watch{}", i + 1);
            // Not set up: `count` reads `N/A`, which is how a panel knows ("Needs a log watch").
            let slot = w.map(|w| w.hits).unwrap_or_default();
            set(&format!("{id}.count"), count(w.map(|w| w.hits.count)));
            set(&format!("{id}.since"), since(slot));
            set(
                &format!("{id}.active"),
                flag(w.map(|w| {
                    !closed
                        && w.hits
                            .last_ms
                            .is_some_and(|t| now_ms - t < i64::from(w.active_s) * 1000)
                })),
            );
            if slot.total > self.watches[i]
                && let Some(t_ms) = news(slot)
            {
                batch.pulse(sig(&id));
                fired.push(LogFired {
                    event: format!("watch{}", i + 1),
                    words: format!("Game log watch {}", i + 1),
                    t_ms,
                });
            }
            self.watches[i] = slot.total;
        }
        if batch.is_empty() && out == self.last {
            return (None, fired);
        }
        for (id, v) in &out {
            batch.set(*id, v.clone());
        }
        self.last = out;
        (Some(batch), fired)
    }
}

/// Every `game.log.*` value back to "no data": the reader stopped.
pub fn log_off_batch() -> Batch {
    let mut batch = Batch::new();
    for id in SignalId::all().filter(|id| id.def().from_log() && !id.def().kind.is_pulse()) {
        batch.set(id, Value::NoData);
    }
    batch
}

/// The stream's own state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Link {
    Off,
    Starting,
    Connecting,
    Waiting,
    Streaming,
    /// No frame for longer than `controls::STALE_S`.
    Stale,
    Ended,
}

impl Link {
    pub fn key(self) -> &'static str {
        match self {
            Link::Off => "off",
            Link::Starting => "starting",
            Link::Connecting => "connecting",
            Link::Waiting => "waiting",
            Link::Streaming => "streaming",
            Link::Stale => "stale",
            Link::Ended => "ended",
        }
    }
}

/// `game.link`, `game.running` and `game.channel`. `channel` is the stream's channel name
/// (`LIVE`), never a path.
pub fn link_batch(link: Link, channel: Option<&str>) -> Batch {
    let mut batch = Batch::new();
    batch.set(
        sig("game.link"),
        state_value(sig("game.link"), link.key(), None, false, false),
    );
    batch.set(sig("game.running"), Value::Bool(link == Link::Streaming));
    batch.set(sig("game.channel"), text(channel));
    batch
}

#[cfg(test)]
mod tests;
