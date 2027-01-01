//! Catalogue version 10: 365 signals. Version 1 has 151 (control 35, ship 30, alert 54,
//! mission 10, game 15, identity 7); version 2 adds 36 (actor 11, ship 16, mission 9), all
//! plain, from data the frames and the Game.log fold already carry; version 3 adds 81
//! (`game.log.*`), all plain; version 4 adds 18, all plain: two alerts (pull up,
//! heart rate) and the name and state of the seat's first eight guns; version 5 adds 6, all
//! plain: the three injury alerts and the injuries Game.log reported; version 6 adds 30 (`nav.*`),
//! all identity class: they tell where the player is; version 7 adds 27: the light at the
//! destination (`nav.sun*`, identity like the rest of `nav.*`) and the hangar and zone timers
//! (`timers.*`, plain: built-in names and this PC's clock); version 8 adds 1, plain: what sort of
//! place a jump ends at; version 9 adds 12, plain: when each of the first six shield faces starts
//! to recharge; version 10 adds 3, plain: what this app last sent for the doors, their locks and
//! VTOL, which the game does not report. Append only: a new signal goes
//! at the end with `since` set to the bumped [`CATALOGUE_VERSION`](crate::CATALOGUE_VERSION).
//!
//! The control rows of version 1 follow the groups of `crates/starorg-telemetry/data/action_state_map.json`
//! and the alert rows the rules of `alerts.default.json`; pin tests in `starorg-telemetry`
//! hold the two together (spec task S6).

use crate::catalogue::{Class, Family, Kind, Severity, SignalDef, Unit};

const fn def(id: &'static str, family: Family, kind: Kind) -> SignalDef {
    SignalDef {
        id,
        family,
        kind,
        class: Class::Plain,
        since: 1,
        verified: true,
        needs_ship: false,
        retired: None,
    }
}

const fn number(unit: Unit, min: Option<f64>, max: Option<f64>, step: f64) -> Kind {
    Kind::Number {
        unit,
        min,
        max,
        step,
    }
}

/// 0..1 in steps of 0.01.
const RATIO: Kind = number(Unit::Ratio, Some(0.0), Some(1.0), 0.01);

// --- control ---------------------------------------------------------------------------

const OFF_ON: &[&str] = &["OFF", "ON"];
/// An IFCS assist: off, switched on but not acting, acting.
const ASSIST: &[&str] = &["OFF", "ARMED", "ON"];
/// A warning lamp read as a control. Flashing is the `pending` flag, not a key.
const ANNUNCIATOR: &[&str] = &["OFF", "NOM", "MINOR", "MAJOR"];

const fn control(id: &'static str, keys: &'static [&'static str], verified: bool) -> SignalDef {
    SignalDef {
        verified,
        needs_ship: true,
        ..def(id, Family::Control, Kind::State { keys })
    }
}

// --- ship ------------------------------------------------------------------------------

const fn ship(id: &'static str, kind: Kind) -> SignalDef {
    SignalDef {
        needs_ship: true,
        ..def(id, Family::Ship, kind)
    }
}

/// Flashing is the `pending` flag.
const LAMP: Kind = Kind::State {
    keys: &["off", "nominal", "minor", "major", "unknown"],
};

/// A power switch as the frame has it.
const SWITCH: Kind = Kind::State { keys: OFF_ON };

// --- alert -----------------------------------------------------------------------------

const fn level(id: &'static str, severity: Severity) -> SignalDef {
    def(id, Family::Alert, Kind::AlertLevel { severity })
}

const fn pulse(id: &'static str, severity: Severity) -> SignalDef {
    def(id, Family::Alert, Kind::AlertPulse { severity })
}

const WARN: Severity = Severity::Warn;
const CRIT: Severity = Severity::Critical;
const INFO: Severity = Severity::Info;

// --- mission, game, identity -----------------------------------------------------------

const fn mission(id: &'static str, kind: Kind) -> SignalDef {
    def(id, Family::Mission, kind)
}

const fn game(id: &'static str, kind: Kind) -> SignalDef {
    def(id, Family::Game, kind)
}

/// The player's body and surroundings: numbers only, never a name or a place.
const fn actor(id: &'static str, kind: Kind) -> SignalDef {
    def(id, Family::Actor, kind)
}

/// Added in catalogue version 2.
const fn v2(d: SignalDef) -> SignalDef {
    SignalDef { since: 2, ..d }
}

/// Added in catalogue version 3, from Game.log.
const fn log(id: &'static str, kind: Kind) -> SignalDef {
    SignalDef {
        since: 3,
        ..game(id, kind)
    }
}

/// Added in catalogue version 4.
const fn v4(d: SignalDef) -> SignalDef {
    SignalDef { since: 4, ..d }
}

/// Added in catalogue version 5.
const fn v5(d: SignalDef) -> SignalDef {
    SignalDef { since: 5, ..d }
}

/// A signal of catalogue version 9.
const fn v9(def: SignalDef) -> SignalDef {
    SignalDef { since: 9, ..def }
}

/// A signal of catalogue version 10.
const fn v10(def: SignalDef) -> SignalDef {
    SignalDef { since: 10, ..def }
}

/// What a shield face waits for: `at_least` from nothing, `estimate` the same with a shield that
/// may not be the fitted one.
const RECHARGE: Kind = Kind::State {
    keys: &["none", "counting", "at_least", "estimate", "waiting"],
};

/// Added in catalogue version 6, from the Navigation plugin. Never plain: a way to a known place
/// tells where the player is.
const fn nav(id: &'static str, kind: Kind) -> SignalDef {
    SignalDef {
        since: 6,
        ..unverified(identity(def(id, Family::Nav, kind)))
    }
}

/// Added in catalogue version 7 to the Navigation plugin's own family: identity like the rest of it.
const fn nav7(id: &'static str, kind: Kind) -> SignalDef {
    SignalDef {
        since: 7,
        ..nav(id, kind)
    }
}

/// Added in catalogue version 7: the hangar and zone timers, worked out from this PC's clock with no
/// stream. Their names are the built-in ones, or an own countdown's length: never the player's words.
const fn timer(id: &'static str, kind: Kind) -> SignalDef {
    SignalDef {
        since: 7,
        ..def(id, Family::Timers, kind)
    }
}

/// A door: the hangars or the vault.
const DOOR: Kind = Kind::State {
    keys: &["closed", "open"],
};
/// One of the next timers: a door, or a countdown running, ready or fallen in.
const TIMER_STATE: Kind = Kind::State {
    keys: &["closed", "open", "running", "ready", "imploded"],
};

/// A compass direction.
const COMPASS: Kind = number(Unit::Degrees, Some(0.0), Some(360.0), 1.0);
/// Along the ground.
const GROUND: Kind = number(Unit::Meters, Some(0.0), None, 1.0);

/// What the frame says about one gun: no heat, no ammunition.
const GUN: Kind = Kind::State {
    keys: &["ready", "not_ready", "off", "unknown"],
};

const SECONDS: Kind = number(Unit::Seconds, Some(0.0), None, 1.0);

const fn unverified(d: SignalDef) -> SignalDef {
    SignalDef {
        verified: false,
        ..d
    }
}

const fn identity(d: SignalDef) -> SignalDef {
    SignalDef {
        class: Class::Identity,
        ..d
    }
}

const fn ident(id: &'static str, kind: Kind) -> SignalDef {
    identity(def(id, Family::Identity, kind))
}

const fn text(max_chars: u16) -> Kind {
    Kind::Text { max_chars }
}

pub(crate) static TABLE: &[SignalDef] = &[
    // control (35): the state of a group, not of one button.
    control("control.lights", OFF_ON, true),
    control(
        "control.gear",
        &["UP", "DEPLOYING", "DOWN", "RETRACTING"],
        true,
    ),
    control("control.vtol", &["OFF", "MOVING", "ON"], false),
    control(
        "control.transform",
        &["STOWED", "MOVING", "DEPLOYED"],
        false,
    ),
    control("control.ifcs.g_safe", ASSIST, true),
    control("control.ifcs.esp", ASSIST, true),
    control("control.ifcs.proximity_assist", ASSIST, false),
    control("control.ifcs.decoupled", &["COUPLED", "DECOUPLED"], true),
    control("control.ifcs.speed_limiter", ASSIST, false),
    control("control.ifcs.gravity_comp", ASSIST, false),
    control("control.ifcs.stability", ASSIST, false),
    control("control.ifcs.core", ASSIST, false),
    control("control.ifcs.wind_comp", ASSIST, false),
    control("control.ifcs.command", ASSIST, false),
    // Spooling is the `pending` flag.
    control("control.master_mode", &["NAV", "SCM", "STEALTH"], true),
    control("control.power.main", OFF_ON, false),
    control("control.power.shields", OFF_ON, true),
    control("control.power.thrusters", OFF_ON, true),
    control("control.power.weapons", OFF_ON, true),
    control("control.light_amp", OFF_ON, true),
    control("control.adv_hud", OFF_ON, false),
    control("control.doors", &["OPEN", "CLOSED"], false),
    control("control.door_locks", &["LOCKED", "UNLOCKED"], false),
    SignalDef {
        needs_ship: true,
        ..def(
            "control.g_meter",
            Family::Control,
            number(Unit::G, None, None, 0.1),
        )
    },
    control("control.quantum_drive", ANNUNCIATOR, false),
    control("control.radar", ANNUNCIATOR, false),
    control("control.weapons.gimbals", &["FREE", "LOCKED"], true),
    control("control.weapons.magnified_ui", OFF_ON, false),
    control("control.weapons.stagger", OFF_ON, false),
    control("control.weapons.pip_fade", OFF_ON, false),
    control("control.weapons.precision_lines", OFF_ON, false),
    control("control.weapons.pip_lag", &["LEAD", "LAG"], true),
    control("control.weapons.pip_single", &["GROUP", "SINGLE"], false),
    SignalDef {
        needs_ship: false,
        ..control(
            "control.operator_mode",
            &[
                "NONE", "FLIGHT", "GUNS", "TURRET", "MISSILE", "SCAN", "MINING", "QUANTUM",
                "REFUEL", "SALVAGE",
            ],
            true,
        )
    },
    SignalDef {
        needs_ship: false,
        ..control("control.operator_guns", &["NOT GUNS", "GUNS"], true)
    },
    // ship (30): instrument readings. A fact a control group already reads is not repeated.
    ship("ship.speed", number(Unit::MetersPerSecond, None, None, 1.0)),
    ship(
        "ship.vertical_speed",
        number(Unit::MetersPerSecond, None, None, 1.0),
    ),
    ship(
        "ship.heading",
        number(Unit::Degrees, Some(0.0), Some(360.0), 1.0),
    ),
    ship("ship.altitude", number(Unit::Meters, None, None, 10.0)),
    ship("ship.g", number(Unit::G, None, None, 0.1)),
    ship("ship.g_peak", number(Unit::G, None, None, 0.1)),
    ship("ship.hull", RATIO),
    ship("ship.shield", RATIO),
    ship("ship.shield.faces", Kind::Ratios { max_len: 8 }),
    ship("ship.fuel.hydrogen", RATIO),
    ship("ship.fuel.quantum", RATIO),
    ship("ship.boost", RATIO),
    ship(
        "ship.vehicle_type",
        Kind::State {
            keys: &["ship", "ground", "gravlev", "boat"],
        },
    ),
    // A model, not a name the player chose.
    ship("ship.class", text(64)),
    ship("ship.lamp.pwr", LAMP),
    ship("ship.lamp.wpn", LAMP),
    ship("ship.lamp.thr", LAMP),
    ship("ship.lamp.shld", LAMP),
    ship("ship.lamp.cool", LAMP),
    ship("ship.lamp.qdrv", LAMP),
    ship("ship.lamp.radr", LAMP),
    ship("ship.lamp.prox", LAMP),
    ship("ship.lamp.hit", LAMP),
    ship("ship.lamp.misl", LAMP),
    ship("ship.countermeasures.decoy", Kind::Count),
    ship("ship.countermeasures.noise", Kind::Count),
    ship(
        "ship.quantum.state",
        Kind::State {
            keys: &["off", "idle", "aligning", "traveling", "cooldown"],
        },
    ),
    ship("ship.quantum.spool", RATIO),
    ship("ship.quantum.calibration", RATIO),
    unverified(ship(
        "ship.quantum.eta",
        number(Unit::Seconds, Some(0.0), None, 1.0),
    )),
    // alert (51): 36 frame rules, 12 event rules, 3 summaries.
    level("alert.boost_low", WARN),
    level("alert.boost_empty", WARN),
    level("alert.hydrogen_low", WARN),
    level("alert.hydrogen_critical", CRIT),
    level("alert.quantum_low", WARN),
    level("alert.shields_low", WARN),
    level("alert.shield_face_down", WARN),
    level("alert.shield_emitters_lost", CRIT),
    level("alert.hull_half", WARN),
    level("alert.hull_critical", CRIT),
    level("alert.missile_lock", WARN),
    level("alert.missile_locked", WARN),
    level("alert.missile_incoming", CRIT),
    level("alert.hit_warning", WARN),
    level("alert.proximity_warning", WARN),
    level("alert.oxygen_low", CRIT),
    level("alert.health_half", WARN),
    level("alert.health_low", CRIT),
    level("alert.hunger_low", WARN),
    level("alert.hunger_critical", CRIT),
    level("alert.thirst_low", WARN),
    level("alert.thirst_critical", CRIT),
    level("alert.radiation", WARN),
    level("alert.radiation_critical", CRIT),
    level("alert.body_cold", WARN),
    level("alert.body_cold_critical", CRIT),
    level("alert.body_hot", WARN),
    level("alert.body_hot_critical", CRIT),
    level("alert.unbreathable", WARN),
    level("alert.gear_overspeed", WARN),
    level("alert.g_load", WARN),
    level("alert.decoys_empty", WARN),
    level("alert.noise_empty", WARN),
    level("alert.crimestat_raised", WARN),
    level("alert.crimestat_high", CRIT),
    level("alert.server_fps_low", WARN),
    level("alert.ping_high", WARN),
    level("alert.packet_loss", WARN),
    pulse("alert.leaving_armistice", INFO),
    pulse("alert.session_join", INFO),
    pulse("alert.session_dropped", WARN),
    pulse("alert.session_hub_down", WARN),
    pulse("alert.session_hub_up", INFO),
    pulse("alert.session_queue", INFO),
    pulse("alert.qt_arrived", INFO),
    pulse("alert.you_died", CRIT),
    pulse("alert.you_down", CRIT),
    pulse("alert.corpse", INFO),
    pulse("alert.contract_ready", INFO),
    pulse("alert.refinery_done", INFO),
    level("alert.qt_available", INFO),
    def("alert.active.count", Family::Alert, Kind::Count),
    def(
        "alert.active.severity",
        Family::Alert,
        Kind::State {
            keys: &["none", "info", "warn", "critical"],
        },
    ),
    def("alert.fired", Family::Alert, Kind::Pulse),
    // mission (10). The two text fields can hold a contract title: identity class.
    mission("mission.active.count", Kind::Count),
    mission("mission.tracked.objectives_done", Kind::Count),
    mission("mission.tracked.objectives_total", Kind::Count),
    mission("mission.tracked.ends_at", Kind::TimeMs),
    identity(mission("mission.tracked.title", text(96))),
    identity(mission("mission.tracked.objective", text(160))),
    mission("mission.cooldown.running.count", Kind::Count),
    mission("mission.cooldown.next_ready_at", Kind::TimeMs),
    mission(
        "mission.server.health",
        Kind::State {
            keys: &["ok", "degraded", "bad", "unknown"],
        },
    ),
    mission(
        "mission.server.score",
        number(Unit::None, Some(0.0), Some(100.0), 1.0),
    ),
    // game (15): the stream's own state and the player's context.
    game(
        "game.link",
        Kind::State {
            keys: &[
                "off",
                "starting",
                "connecting",
                "waiting",
                "streaming",
                "stale",
                "ended",
            ],
        },
    ),
    game("game.running", Kind::Bool),
    game("game.channel", text(24)),
    game(
        "game.mode",
        Kind::State {
            keys: &[
                "offline", "loading", "menu", "onfoot", "eva", "pilot", "gunner", "crew",
            ],
        },
    ),
    game("game.in_ship", Kind::Bool),
    game("game.on_foot", Kind::Bool),
    game("game.locomotion", text(24)),
    game("game.armistice", Kind::Bool),
    game("game.crime_stat", Kind::Count),
    unverified(game(
        "game.perf.fps",
        number(Unit::FramesPerSecond, Some(0.0), None, 1.0),
    )),
    unverified(game(
        "game.perf.frame_time",
        number(Unit::Milliseconds, Some(0.0), None, 0.1),
    )),
    unverified(game(
        "game.perf.gpu_time",
        number(Unit::Milliseconds, Some(0.0), None, 0.1),
    )),
    unverified(game(
        "game.net.ping",
        number(Unit::Milliseconds, Some(0.0), None, 1.0),
    )),
    unverified(game(
        "game.net.packet_loss",
        number(Unit::Percent, Some(0.0), Some(100.0), 0.1),
    )),
    unverified(game(
        "game.net.server_fps",
        number(Unit::FramesPerSecond, Some(0.0), None, 1.0),
    )),
    // identity (7): each needs its own grant, by exact id.
    ident("identity.handle", text(64)),
    ident("identity.balance", number(Unit::Credits, None, None, 1.0)),
    ident("identity.ship_name", text(64)),
    ident("identity.seat", text(40)),
    ident("identity.shard", text(16)),
    ident("identity.shard_id", text(64)),
    ident("identity.location", text(48)),
    // ---- version 2 ----
    // actor (11): `actor.vitals` and `actor.environment` of the frame.
    v2(actor("actor.health", RATIO)),
    v2(actor("actor.oxygen", RATIO)),
    v2(actor(
        "actor.heart_rate",
        number(Unit::BeatsPerMinute, Some(0.0), None, 1.0),
    )),
    v2(actor(
        "actor.body_temperature",
        number(Unit::Celsius, None, None, 0.1),
    )),
    v2(actor("actor.gravity", number(Unit::G, None, None, 0.1))),
    // 1 is full, as the game's own meters.
    v2(actor("actor.food", RATIO)),
    v2(actor("actor.drink", RATIO)),
    v2(unverified(actor("actor.intoxication", Kind::Count))),
    v2(actor(
        "actor.environment.temperature",
        number(Unit::Celsius, None, None, 1.0),
    )),
    v2(unverified(actor(
        "actor.environment.radiation",
        number(Unit::None, Some(0.0), None, 0.1),
    ))),
    v2(actor("actor.environment.breathable", Kind::Bool)),
    // ship (16). `ship.altitude` is the datum's height, or the radar's without one; this is
    // always the height over the ground below.
    v2(ship(
        "ship.altitude_radar",
        number(Unit::Meters, None, None, 1.0),
    )),
    v2(ship(
        "ship.atmosphere",
        number(Unit::KilogramsPerCubicMeter, Some(0.0), None, 0.01),
    )),
    v2(ship("ship.landed", Kind::Bool)),
    v2(ship("ship.boost.engaged", Kind::Bool)),
    // The reserve is spent and has to refill.
    v2(ship("ship.boost.critical", Kind::Bool)),
    v2(ship("ship.guns.total", Kind::Count)),
    // Ready to fire and not without power.
    v2(ship("ship.guns.ready", Kind::Count)),
    // The power switches no control group reads.
    v2(ship("ship.power.coolers", SWITCH)),
    v2(unverified(ship("ship.power.life_support", SWITCH))),
    v2(ship("ship.power.sensors", SWITCH)),
    v2(ship("ship.power.shield_emitters", SWITCH)),
    v2(ship("ship.power.gravity_generators", SWITCH)),
    v2(unverified(ship(
        "ship.quantum.distance",
        number(Unit::Meters, Some(0.0), None, 1000.0),
    ))),
    // Of the longest distance seen in this jump: the game sends only what is left.
    v2(unverified(ship("ship.quantum.progress", RATIO))),
    // Over or under the estimated lowest altitude for quantum travel. The height itself is
    // left out: with the altitude it names the body, and a place is identity class.
    v2(unverified(ship(
        "ship.quantum.floor",
        Kind::State {
            keys: &["clear", "low"],
        },
    ))),
    v2(unverified(ship("ship.cruise", Kind::Bool))),
    // mission (9): counts of the Game.log fold. No amount: a wallet change stays out.
    v2(mission("mission.tracked.present", Kind::Bool)),
    v2(mission(
        "mission.session.play_time",
        number(Unit::Seconds, Some(0.0), None, 1.0),
    )),
    v2(mission("mission.session.accepted", Kind::Count)),
    v2(mission("mission.session.completed", Kind::Count)),
    v2(mission("mission.session.not_completed", Kind::Count)),
    v2(mission("mission.session.deaths", Kind::Count)),
    v2(mission("mission.session.disconnects", Kind::Count)),
    v2(mission("mission.session.blueprints", Kind::Count)),
    v2(mission("mission.session.ships_lost", Kind::Count)),
    // ---- version 3 ----
    // game.log (81): the Game.log fold as events, times, counts and states, all plain. Each
    // event is a pulse and the seconds since the newest one; none says who, where, which ship
    // or which contract. A stale stream leaves them: they do not come from a frame.
    log("game.log.contract_accepted", Kind::Pulse),
    log("game.log.contract_accepted.since", SECONDS),
    log("game.log.contract_completed", Kind::Pulse),
    log("game.log.contract_completed.since", SECONDS),
    log("game.log.contract_failed", Kind::Pulse),
    log("game.log.contract_failed.since", SECONDS),
    log("game.log.contract_shared", Kind::Pulse),
    log("game.log.contract_shared.since", SECONDS),
    log("game.log.blueprint_received", Kind::Pulse),
    log("game.log.blueprint_received.since", SECONDS),
    log("game.log.spawned", Kind::Pulse),
    log("game.log.spawned.since", SECONDS),
    log("game.log.respawned", Kind::Pulse),
    log("game.log.respawned.since", SECONDS),
    log("game.log.ship_destroyed", Kind::Pulse),
    log("game.log.ship_destroyed.since", SECONDS),
    log("game.log.ship_lost", Kind::Pulse),
    log("game.log.ship_lost.since", SECONDS),
    log("game.log.quantum_routed", Kind::Pulse),
    log("game.log.quantum_routed.since", SECONDS),
    log("game.log.quantum_arrived", Kind::Pulse),
    log("game.log.quantum_arrived.since", SECONDS),
    log("game.log.armistice_entered", Kind::Pulse),
    log("game.log.armistice_entered.since", SECONDS),
    log("game.log.armistice_left", Kind::Pulse),
    log("game.log.armistice_left.since", SECONDS),
    log("game.log.monitored_entered", Kind::Pulse),
    log("game.log.monitored_entered.since", SECONDS),
    log("game.log.monitored_left", Kind::Pulse),
    log("game.log.monitored_left.since", SECONDS),
    log("game.log.jurisdiction_changed", Kind::Pulse),
    log("game.log.jurisdiction_changed.since", SECONDS),
    log("game.log.refinery_done", Kind::Pulse),
    log("game.log.refinery_done.since", SECONDS),
    log("game.log.session_joined", Kind::Pulse),
    log("game.log.session_joined.since", SECONDS),
    log("game.log.session_left", Kind::Pulse),
    log("game.log.session_left.since", SECONDS),
    log("game.log.disconnected", Kind::Pulse),
    log("game.log.disconnected.since", SECONDS),
    log("game.log.atc_called", Kind::Pulse),
    log("game.log.atc_called.since", SECONDS),
    log("game.log.in_session", Kind::Bool),
    log(
        "game.log.place",
        Kind::State {
            keys: &["menu", "game", "arena"],
        },
    ),
    log("game.log.session_time", SECONDS),
    log("game.log.queue_position", Kind::Count),
    log("game.log.ships_nearby", Kind::Count),
    log("game.log.disconnects", Kind::Count),
    // One of a fixed list of words and its number ("Contract accepted (3)").
    log("game.log.last_event", text(40)),
    // The user's own watches (8): what matched is never here, only that, how often and when.
    log("game.log.watch1", Kind::Pulse),
    log("game.log.watch1.count", Kind::Count),
    log("game.log.watch1.since", SECONDS),
    log("game.log.watch1.active", Kind::Bool),
    log("game.log.watch2", Kind::Pulse),
    log("game.log.watch2.count", Kind::Count),
    log("game.log.watch2.since", SECONDS),
    log("game.log.watch2.active", Kind::Bool),
    log("game.log.watch3", Kind::Pulse),
    log("game.log.watch3.count", Kind::Count),
    log("game.log.watch3.since", SECONDS),
    log("game.log.watch3.active", Kind::Bool),
    log("game.log.watch4", Kind::Pulse),
    log("game.log.watch4.count", Kind::Count),
    log("game.log.watch4.since", SECONDS),
    log("game.log.watch4.active", Kind::Bool),
    log("game.log.watch5", Kind::Pulse),
    log("game.log.watch5.count", Kind::Count),
    log("game.log.watch5.since", SECONDS),
    log("game.log.watch5.active", Kind::Bool),
    log("game.log.watch6", Kind::Pulse),
    log("game.log.watch6.count", Kind::Count),
    log("game.log.watch6.since", SECONDS),
    log("game.log.watch6.active", Kind::Bool),
    log("game.log.watch7", Kind::Pulse),
    log("game.log.watch7.count", Kind::Count),
    log("game.log.watch7.since", SECONDS),
    log("game.log.watch7.active", Kind::Bool),
    log("game.log.watch8", Kind::Pulse),
    log("game.log.watch8.count", Kind::Count),
    log("game.log.watch8.since", SECONDS),
    log("game.log.watch8.active", Kind::Bool),
    // ---- version 4 ----
    v4(level("alert.pull_up", CRIT)),
    v4(level("alert.heart_rate_high", WARN)),
    // The seat's first eight guns, in the game's order: the model's name (never the number of
    // the item itself) and its state.
    v4(ship("ship.gun1.name", text(48))),
    v4(ship("ship.gun1.state", GUN)),
    v4(ship("ship.gun2.name", text(48))),
    v4(ship("ship.gun2.state", GUN)),
    v4(ship("ship.gun3.name", text(48))),
    v4(ship("ship.gun3.state", GUN)),
    v4(ship("ship.gun4.name", text(48))),
    v4(ship("ship.gun4.state", GUN)),
    v4(ship("ship.gun5.name", text(48))),
    v4(ship("ship.gun5.state", GUN)),
    v4(ship("ship.gun6.name", text(48))),
    v4(ship("ship.gun6.state", GUN)),
    v4(ship("ship.gun7.name", text(48))),
    v4(ship("ship.gun7.state", GUN)),
    v4(ship("ship.gun8.name", text(48))),
    v4(ship("ship.gun8.state", GUN)),
    // ---- version 5 ----
    // Injuries (6): the HUD's injury notices from Game.log, your own body like the vitals. Body
    // parts, severities and tiers only; a part is no longer shown 30 minutes after its notice.
    v5(pulse("alert.injury_severe", CRIT)),
    v5(pulse("alert.injury_moderate", WARN)),
    v5(pulse("alert.injury_minor", INFO)),
    // "TORSO T1 · L ARM T3", worst first; empty without any.
    v5(game("game.log.injuries", text(64))),
    v5(game("game.log.injuries.count", Kind::Count)),
    v5(game(
        "game.log.injuries.worst",
        Kind::State {
            keys: &["none", "minor", "other", "moderate", "severe"],
        },
    )),
    // ---- version 6 ----
    // nav (30): the way to one destination. `estimate`: moved on from the last fix by telemetry.
    nav(
        "nav.quality",
        Kind::State {
            keys: &["none", "fix", "estimate", "poor"],
        },
    ),
    nav(
        "nav.step",
        Kind::State {
            keys: &["pick", "locate", "travel", "fly", "again", "arrived"],
        },
    ),
    nav("nav.dest", text(80)),
    nav("nav.dest.body", text(40)),
    nav("nav.distance", GROUND),
    nav("nav.bearing", COMPASS),
    // Right is positive.
    nav(
        "nav.turn",
        number(Unit::Degrees, Some(-180.0), Some(180.0), 1.0),
    ),
    nav("nav.eta", SECONDS),
    nav("nav.altitude_diff", number(Unit::Meters, None, None, 1.0)),
    nav("nav.fix_age", SECONDS),
    nav("nav.heading", COMPASS),
    nav(
        "nav.speed",
        number(Unit::MetersPerSecond, Some(0.0), None, 1.0),
    ),
    // The nearest places of the body, nearest first.
    nav("nav.near1.name", text(64)),
    nav("nav.near1.distance", GROUND),
    nav("nav.near1.bearing", COMPASS),
    nav("nav.near2.name", text(64)),
    nav("nav.near2.distance", GROUND),
    nav("nav.near2.bearing", COMPASS),
    nav("nav.near3.name", text(64)),
    nav("nav.near3.distance", GROUND),
    nav("nav.near3.bearing", COMPASS),
    nav("nav.near4.name", text(64)),
    nav("nav.near4.distance", GROUND),
    nav("nav.near4.bearing", COMPASS),
    nav("nav.near5.name", text(64)),
    nav("nav.near5.distance", GROUND),
    nav("nav.near5.bearing", COMPASS),
    nav("nav.near6.name", text(64)),
    nav("nav.near6.distance", GROUND),
    nav("nav.near6.bearing", COMPASS),
    // ---- version 7 ----
    // The light at the destination (4), for a level horizon. Rise and set are the next ones; they
    // read N/A where the light never changes (a pole, a body that does not turn).
    nav7(
        "nav.sun",
        Kind::State {
            keys: &["dark", "light"],
        },
    ),
    nav7("nav.sun.rise", Kind::TimeMs),
    nav7("nav.sun.set", Kind::TimeMs),
    // One day there, sunrise to sunrise.
    nav7("nav.sun.day", SECONDS),
    // timers (23): the executive hangars, the vault door and the started countdowns. `at` is when
    // the state changes next (a countdown: when it ends); the rest of the time is counted on screen.
    timer("timers.hangar", DOOR),
    timer("timers.hangar.at", Kind::TimeMs),
    timer("timers.vault", DOOR),
    timer("timers.vault.at", Kind::TimeMs),
    // The vault door once started, and the countdowns started: how many, before the slots below.
    timer("timers.count", Kind::Count),
    // Those, the first to change first.
    timer("timers.next1.name", text(48)),
    timer("timers.next1.state", TIMER_STATE),
    timer("timers.next1.at", Kind::TimeMs),
    timer("timers.next2.name", text(48)),
    timer("timers.next2.state", TIMER_STATE),
    timer("timers.next2.at", Kind::TimeMs),
    timer("timers.next3.name", text(48)),
    timer("timers.next3.state", TIMER_STATE),
    timer("timers.next3.at", Kind::TimeMs),
    timer("timers.next4.name", text(48)),
    timer("timers.next4.state", TIMER_STATE),
    timer("timers.next4.at", Kind::TimeMs),
    timer("timers.next5.name", text(48)),
    timer("timers.next5.state", TIMER_STATE),
    timer("timers.next5.at", Kind::TimeMs),
    timer("timers.next6.name", text(48)),
    timer("timers.next6.state", TIMER_STATE),
    timer("timers.next6.at", Kind::TimeMs),
    // ---- version 8 ----
    // What sort of place the jump ends at. A word only: the name would tell where the player goes.
    SignalDef {
        since: 8,
        ..unverified(ship(
            "ship.quantum.destination_kind",
            Kind::State {
                keys: &["marker", "world", "station", "surface", "rocks"],
            },
        ))
    },
    // ---- version 9 ----
    // When a shield face starts to recharge, worked out from its levels and the build's shield
    // values (`starorg-telemetry`, `shields.rs`): the game sends neither.
    v9(ship("ship.face1.recharge", RECHARGE)),
    v9(ship("ship.face1.recharge_in", SECONDS)),
    v9(ship("ship.face2.recharge", RECHARGE)),
    v9(ship("ship.face2.recharge_in", SECONDS)),
    v9(ship("ship.face3.recharge", RECHARGE)),
    v9(ship("ship.face3.recharge_in", SECONDS)),
    v9(ship("ship.face4.recharge", RECHARGE)),
    v9(ship("ship.face4.recharge_in", SECONDS)),
    v9(ship("ship.face5.recharge", RECHARGE)),
    v9(ship("ship.face5.recharge_in", SECONDS)),
    v9(ship("ship.face6.recharge", RECHARGE)),
    v9(ship("ship.face6.recharge_in", SECONDS)),
    // ---- version 10 ----
    // What this app itself last sent from the seat the player is in (`starorg-telemetry`,
    // `sent.rs`), for switches the game does not report. Never what is so: a screen says "Last
    // sent" with it. `NONE`: nothing yet.
    v10(control(
        "control.sent.doors",
        &["NONE", "OPEN", "CLOSED"],
        true,
    )),
    v10(control(
        "control.sent.door_locks",
        &["NONE", "LOCKED", "UNLOCKED"],
        true,
    )),
    v10(control("control.sent.vtol", &["NONE", "ON", "OFF"], true)),
];
