//! Synthetic schema and frames for tests and the UI preview (port of sc-telemetry `mock.py`
//! and the `FakeTrigger` in `server.py`). No CIG data: the schema is written here by hand
//! and holds only the fields the [`crate::frames::Snapshot`] and the trigger path read,
//! with the field names of sc-telemetry's public docs (`docs/telemetry/api-spec.md` §3).
//! Field numbers and enum numbers are our own and need not match the game's: everything
//! here goes by name.

use crate::schema::{Schema, SchemaOrigin};
use crate::trigger::{TriggerOutcome, TriggerStatus, TriggerableAction};
use prost_reflect::prost_types::field_descriptor_proto::{Label, Type};
use prost_reflect::prost_types::{
    DescriptorProto, EnumDescriptorProto, EnumValueDescriptorProto, FieldDescriptorProto,
    FileDescriptorProto, MethodDescriptorProto, OneofDescriptorProto, ServiceDescriptorProto,
};
use prost_reflect::{DynamicMessage, Kind, ReflectMessage, Value};
use std::collections::HashMap;
use std::time::{Duration, Instant};

const PKG: &str = "sc.game.telemetry.v1";

/// One field: name, number, type, and the type name for a message or enum field.
struct F(&'static str, i32, Type, &'static str);

fn field(f: &F, repeated: bool) -> FieldDescriptorProto {
    let F(name, number, ty, type_name) = *f;
    FieldDescriptorProto {
        name: Some(name.into()),
        number: Some(number),
        label: Some(if repeated {
            Label::Repeated
        } else {
            Label::Optional
        } as i32),
        r#type: Some(ty as i32),
        type_name: (!type_name.is_empty()).then(|| format!(".{PKG}.{type_name}")),
        ..Default::default()
    }
}

fn msg(name: &str, fields: &[F]) -> DescriptorProto {
    msg_rep(name, fields, &[])
}

/// A message whose fields named in `repeated` are lists.
fn msg_rep(name: &str, fields: &[F], repeated: &[&str]) -> DescriptorProto {
    DescriptorProto {
        name: Some(name.into()),
        field: fields
            .iter()
            .map(|f| field(f, repeated.contains(&f.0)))
            .collect(),
        ..Default::default()
    }
}

fn enumeration(name: &str, prefix: &str, values: &[&str]) -> EnumDescriptorProto {
    EnumDescriptorProto {
        name: Some(name.into()),
        value: values
            .iter()
            .enumerate()
            .map(|(i, v)| EnumValueDescriptorProto {
                name: Some(format!("{prefix}{v}")),
                number: Some(i as i32),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

/// Make the named fields proto3 `optional` (presence: left out of the JSON when not set), as
/// the game's schema does for `altitude`, `eta_seconds` and `remaining_distance_m`. Each is a
/// synthetic one-field oneof, declared after the message's real oneofs.
fn optional(mut d: DescriptorProto, names: &[&str]) -> DescriptorProto {
    for name in names {
        let idx = d.oneof_decl.len() as i32;
        let f = d
            .field
            .iter_mut()
            .find(|f| f.name.as_deref() == Some(*name))
            .expect("the optional field exists");
        f.proto3_optional = Some(true);
        f.oneof_index = Some(idx);
        d.oneof_decl.push(OneofDescriptorProto {
            name: Some(format!("_{name}")),
            ..Default::default()
        });
    }
    d
}

fn file(name: &str, deps: &[&str]) -> FileDescriptorProto {
    FileDescriptorProto {
        name: Some(name.into()),
        package: Some(PKG.into()),
        dependency: deps.iter().map(|d| (*d).into()).collect(),
        syntax: Some("proto3".into()),
        ..Default::default()
    }
}

/// The synthetic `types.proto` and `api.proto` (the same split as the game's).
pub fn file_descriptor_protos() -> Vec<FileDescriptorProto> {
    use Type::{Bool, Double, Enum, Float, Int64, Message, String as Str, Uint32};
    let mut types = file("sc/game/telemetry/v1/types.proto", &[]);
    types.enum_type = vec![
        enumeration(
            "ActorLocomotionState",
            "ACTOR_LOCOMOTION_STATE_",
            &["UNSPECIFIED", "ON_FOOT", "SEATED"],
        ),
        enumeration(
            "VehicleMasterModeKind",
            "VEHICLE_MASTER_MODE_",
            &["UNSPECIFIED", "NAVIGATION", "SCM", "STEALTH"],
        ),
        enumeration(
            "VehicleComponentDeploymentState",
            "VEHICLE_COMPONENT_DEPLOYMENT_STATE_",
            &[
                "UNSPECIFIED",
                "RETRACTED",
                "DEPLOYING",
                "DEPLOYED",
                "RETRACTING",
            ],
        ),
        enumeration(
            "ActorOperatorMode",
            "ACTOR_OPERATOR_MODE_",
            &[
                "UNSPECIFIED",
                "INACTIVE",
                "FLIGHT",
                "COMBAT",
                "SCANNING",
                "MINING",
                "QUANTUM_NAVIGATION",
                "REFUEL",
                "SALVAGE",
            ],
        ),
        enumeration(
            "AnnunciatorState",
            "ANNUNCIATOR_STATE_",
            &[
                "UNSPECIFIED",
                "OFF",
                "NOMINAL",
                "MINOR_ON",
                "MINOR_FLASHING",
                "MAJOR_ON",
                "MAJOR_FLASHING",
            ],
        ),
        enumeration(
            "ActorCrewRole",
            "ACTOR_CREW_ROLE_",
            &["UNSPECIFIED", "PILOT", "GUNNER", "CREW"],
        ),
        enumeration(
            "VehicleType",
            "VEHICLE_TYPE_",
            &["UNSPECIFIED", "SPACESHIP", "GROUND", "GRAVLEV", "BOAT"],
        ),
        enumeration(
            "QuantumTravelState",
            "QUANTUM_TRAVEL_STATE_",
            &[
                "UNSPECIFIED",
                "OFF",
                "IDLE",
                "ALIGNING",
                "TRAVELING",
                "COOLDOWN",
            ],
        ),
        enumeration(
            "CountermeasureType",
            "COUNTERMEASURE_TYPE_",
            &["UNSPECIFIED", "DECOY", "NOISE"],
        ),
        enumeration(
            "DoorOpenState",
            "DOOR_OPEN_STATE_",
            &["UNSPECIFIED", "OPENED", "CLOSED"],
        ),
        enumeration(
            "DoorLockState",
            "DOOR_LOCK_STATE_",
            &["UNSPECIFIED", "LOCKED", "UNLOCKED"],
        ),
        enumeration(
            "TriggerGameActionStatus",
            "TRIGGER_GAME_ACTION_STATUS_",
            &[
                "UNSPECIFIED",
                "OK",
                "UNKNOWN_ACTION",
                "MAP_INACTIVE",
                "RATE_LIMITED",
                "FAILED",
                "HOLD_NOT_ALLOWED",
                "FILTERED",
            ],
        ),
    ];
    types.message_type = vec![
        msg(
            "Gauge",
            &[F("current", 1, Float, ""), F("max", 2, Float, "")],
        ),
        msg(
            "ActorVitals",
            &[
                F("health", 1, Message, "Gauge"),
                F("oxygen", 2, Message, "Gauge"),
                F("body_temperature", 3, Message, "Gauge"),
                F("heart_rate", 4, Float, ""),
                F("gravity", 5, Float, ""),
                F("hunger", 6, Message, "Gauge"),
                F("thirst", 7, Message, "Gauge"),
            ],
        ),
        msg(
            "LocationName",
            &[F("id", 1, Str, ""), F("display_name", 2, Str, "")],
        ),
        msg_rep(
            "ActorLocation",
            &[
                F("hierarchy", 1, Message, "LocationName"),
                F("jurisdiction", 2, Message, "LocationName"),
                F("armistice_zone", 3, Bool, ""),
            ],
            &["hierarchy"],
        ),
        msg(
            "ActorState",
            &[
                F("locomotion", 1, Enum, "ActorLocomotionState"),
                F("seat_name", 2, Str, ""),
                F("uec_balance", 3, Int64, ""),
                F("operator_mode", 4, Enum, "ActorOperatorMode"),
                F("crew_role", 5, Enum, "ActorCrewRole"),
                F("crime_stat", 6, Uint32, ""),
                F("location", 7, Message, "ActorLocation"),
            ],
        ),
        msg(
            "Actor",
            &[
                F("vitals", 1, Message, "ActorVitals"),
                F("state", 2, Message, "ActorState"),
            ],
        ),
        msg_rep(
            "VehicleShields",
            &[F("level", 1, Float, ""), F("faces", 2, Float, "")],
            &["faces"],
        ),
        msg(
            "VehicleMasterMode",
            &[
                F("mode", 1, Enum, "VehicleMasterModeKind"),
                F("spooled", 2, Bool, ""),
            ],
        ),
        msg(
            "VehicleBoost",
            &[
                F("engaged", 1, Bool, ""),
                F("output", 2, Float, ""),
                F("reserves", 3, Float, ""),
            ],
        ),
        optional(
            msg(
                "VehicleFlightInstruments",
                &[
                    F("speed", 1, Float, ""),
                    F("hydrogen_fuel", 2, Float, ""),
                    F("quantum_fuel", 3, Float, ""),
                    F("g_meter", 4, Message, "Gauge"),
                    F("boost", 5, Message, "VehicleBoost"),
                    F("altitude", 6, Float, ""),
                    F("vertical_speed_indicator", 7, Float, ""),
                    F("heading", 8, Float, ""),
                    F("radar_altitude", 9, Float, ""),
                ],
            ),
            &["altitude"],
        ),
        msg(
            "VehicleFlightState",
            &[
                F("is_landed", 1, Bool, ""),
                F("gear", 2, Enum, "VehicleComponentDeploymentState"),
                F("vtol", 3, Enum, "VehicleComponentDeploymentState"),
                F("transformation", 4, Enum, "VehicleComponentDeploymentState"),
            ],
        ),
        msg(
            "Availability",
            &[F("enabled", 1, Bool, ""), F("active", 2, Bool, "")],
        ),
        msg(
            "VehicleFlightSettings",
            &[
                F("ifcs_g_safe", 1, Message, "Availability"),
                F("ifcs_esp", 2, Message, "Availability"),
                F("ifcs_coupled", 3, Message, "Availability"),
                F("ifcs_proximity_assist", 4, Message, "Availability"),
                F("ifcs_speed_limiter", 5, Message, "Availability"),
                F("ifcs_gravity_compensation", 6, Message, "Availability"),
                F("ifcs_stability", 7, Message, "Availability"),
                F("ifcs_core", 8, Message, "Availability"),
                F("ifcs_wind_compensation", 9, Message, "Availability"),
                F("ifcs_command_behaviour", 10, Message, "Availability"),
                F("flight_light_amplification", 11, Bool, ""),
                F("advanced_hud_enabled_nav", 12, Bool, ""),
                F("advanced_hud_enabled_scm", 13, Bool, ""),
            ],
        ),
        msg(
            "VehicleFlight",
            &[
                F("state", 1, Message, "VehicleFlightState"),
                F("instruments", 2, Message, "VehicleFlightInstruments"),
                F("settings", 3, Message, "VehicleFlightSettings"),
            ],
        ),
        msg(
            "VehiclePower",
            &[
                F("engines", 1, Bool, ""),
                F("shield_generators", 2, Bool, ""),
                F("powerplants", 3, Bool, ""),
                F("weapons", 4, Bool, ""),
                F("coolers", 5, Bool, ""),
                F("life_support", 6, Bool, ""),
                F("sensors", 7, Bool, ""),
                F("shield_emitters", 8, Bool, ""),
                F("gravity_generators", 9, Bool, ""),
            ],
        ),
        msg(
            "VehicleAnnunciators",
            &[
                F("qdrv", 1, Enum, "AnnunciatorState"),
                F("radr", 2, Enum, "AnnunciatorState"),
                F("pwr", 3, Enum, "AnnunciatorState"),
                F("wpn", 4, Enum, "AnnunciatorState"),
                F("thr", 5, Enum, "AnnunciatorState"),
                F("shld", 6, Enum, "AnnunciatorState"),
                F("cool", 7, Enum, "AnnunciatorState"),
                F("prox", 8, Enum, "AnnunciatorState"),
                F("hit", 9, Enum, "AnnunciatorState"),
                F("misl", 10, Enum, "AnnunciatorState"),
            ],
        ),
        optional(
            msg(
                "VehicleQuantumTravel",
                &[
                    F("state", 1, Enum, "QuantumTravelState"),
                    F("spool_ratio", 2, Float, ""),
                    F("calibration_ratio", 3, Float, ""),
                    F("destination", 4, Message, "LocationName"),
                    F("eta_seconds", 5, Float, ""),
                    F("remaining_distance_m", 6, Double, ""),
                ],
            ),
            &["eta_seconds", "remaining_distance_m"],
        ),
        msg(
            "VehicleDoors",
            &[
                F("open_state", 1, Enum, "DoorOpenState"),
                F("lock_state", 2, Enum, "DoorLockState"),
            ],
        ),
        msg(
            "VehicleState",
            &[
                F("name", 1, Str, ""),
                F("class_name", 2, Str, ""),
                F("health", 3, Float, ""),
                F("lights_enabled", 4, Bool, ""),
                F("shields", 5, Message, "VehicleShields"),
                F("master_mode", 6, Message, "VehicleMasterMode"),
                F("power", 7, Message, "VehiclePower"),
                F("flight", 8, Message, "VehicleFlight"),
                F("annunciators", 9, Message, "VehicleAnnunciators"),
                F("doors", 10, Message, "VehicleDoors"),
                F("type", 11, Enum, "VehicleType"),
                F("quantum_travel", 12, Message, "VehicleQuantumTravel"),
            ],
        ),
        msg("Vehicle", &[F("state", 1, Message, "VehicleState")]),
        // `game.debug` (GameDebugInfo): only the values the session card and the client perf
        // line read; the game sends the block only with its debug display switch on
        // (UNVERIFIED: never seen in a frame).
        msg(
            "NetworkStats",
            &[
                F("ping_ms", 1, Float, ""),
                F("packet_loss_percent", 2, Float, ""),
            ],
        ),
        msg("ServerPerformance", &[F("fps", 1, Float, "")]),
        msg(
            "GameDebugInfo",
            &[
                F("fps", 1, Float, ""),
                F("frame_time_ms", 2, Float, ""),
                F("gpu_ms", 5, Float, ""),
                F("network", 7, Message, "NetworkStats"),
                F("server", 8, Message, "ServerPerformance"),
                F("shard_id", 10, Str, ""),
            ],
        ),
        msg("GameFrame", &[F("debug", 5, Message, "GameDebugInfo")]),
        msg(
            "WeaponSettings",
            &[
                F("gimbals_locked", 1, Bool, ""),
                F("magnified_ui", 2, Bool, ""),
                F("staggered_fire", 3, Bool, ""),
                F("use_fading_pips", 4, Bool, ""),
                F("precision_lines", 5, Bool, ""),
                F("use_lag_pips", 6, Bool, ""),
                F("use_single_pips", 7, Bool, ""),
            ],
        ),
        msg(
            "Weapon",
            &[
                F("name", 1, Str, ""),
                F("is_powered", 2, Bool, ""),
                F("ready_to_fire", 3, Bool, ""),
            ],
        ),
        msg(
            "Countermeasures",
            &[
                F("type", 1, Enum, "CountermeasureType"),
                F("amount", 2, Uint32, ""),
            ],
        ),
        msg_rep(
            "Weapons",
            &[
                F("settings", 1, Message, "WeaponSettings"),
                F("weapons", 2, Message, "Weapon"),
                F("countermeasures", 3, Message, "Countermeasures"),
            ],
            &["weapons", "countermeasures"],
        ),
        msg_rep(
            "TriggerableAction",
            &[
                F("action_name", 1, Str, ""),
                F("category", 2, Str, ""),
                F("holdable", 3, Bool, ""),
            ],
            &[],
        ),
    ];

    let mut api = file(crate::MARKER, &["sc/game/telemetry/v1/types.proto"]);
    let mut trigger_req = msg(
        "TriggerGameActionRequest",
        &[F("action_name", 1, Str, ""), F("hold_ms", 2, Uint32, "")],
    );
    // `optional uint32 hold_ms = 2;`: proto3 optional is a synthetic one-field oneof.
    trigger_req.field[1].proto3_optional = Some(true);
    trigger_req.field[1].oneof_index = Some(0);
    trigger_req.oneof_decl = vec![OneofDescriptorProto {
        name: Some("_hold_ms".into()),
        ..Default::default()
    }];
    api.message_type = vec![
        msg("TelemetryStreamRequest", &[]),
        msg(
            "TelemetryStreamResponse",
            &[
                F("actor", 1, Message, "Actor"),
                F("vehicle", 2, Message, "Vehicle"),
                F("weapons", 3, Message, "Weapons"),
                F("game", 4, Message, "GameFrame"),
            ],
        ),
        msg("ListTriggerableActionsRequest", &[]),
        msg_rep(
            "ListTriggerableActionsResponse",
            &[F("actions", 1, Message, "TriggerableAction")],
            &["actions"],
        ),
        trigger_req,
        msg(
            "TriggerGameActionResponse",
            &[
                F("status", 1, Enum, "TriggerGameActionStatus"),
                F("message", 2, Str, ""),
            ],
        ),
    ];
    let method = |name: &str, input: &str, output: &str, stream: bool| MethodDescriptorProto {
        name: Some(name.into()),
        input_type: Some(format!(".{PKG}.{input}")),
        output_type: Some(format!(".{PKG}.{output}")),
        server_streaming: stream.then_some(true),
        ..Default::default()
    };
    api.service = vec![ServiceDescriptorProto {
        name: Some("GameTelemetryService".into()),
        method: vec![
            method(
                "TelemetryStream",
                "TelemetryStreamRequest",
                "TelemetryStreamResponse",
                true,
            ),
            method(
                "ListTriggerableActions",
                "ListTriggerableActionsRequest",
                "ListTriggerableActionsResponse",
                false,
            ),
            method(
                "TriggerGameAction",
                "TriggerGameActionRequest",
                "TriggerGameActionResponse",
                false,
            ),
        ],
        ..Default::default()
    }];
    vec![types, api]
}

/// The synthetic schema (key `mock`).
pub fn schema() -> Schema {
    Schema::from_files(file_descriptor_protos(), "mock", SchemaOrigin::Synthetic)
        .expect("the synthetic schema is valid")
}

/// Set a field by a dotted path, creating the messages on the way. Enum fields take the
/// value name as a [`Value::String`]. Unknown paths are ignored (a schema without the field).
pub fn set_path(msg: &mut DynamicMessage, path: &str, value: Value) {
    let mut cur = msg;
    let mut parts = path.split('.').peekable();
    while let Some(name) = parts.next() {
        let Some(fd) = cur.descriptor().get_field_by_name(name) else {
            return;
        };
        if parts.peek().is_none() {
            let value = match (fd.kind(), value) {
                (Kind::Enum(e), Value::String(s)) => match e.get_value_by_name(&s) {
                    Some(v) => Value::EnumNumber(v.number()),
                    None => return,
                },
                (_, v) => v,
            };
            let _ = cur.try_set_field(&fd, value);
            return;
        }
        let Some(next) = cur.get_field_mut(&fd).as_message_mut() else {
            return;
        };
        cur = next;
    }
}

/// Vehicle state a mock trigger can flip (mock.py `STATE`, plus one field per kind of the
/// action-state map so every kind shows in the preview).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MockState {
    pub lights_enabled: bool,
    pub gear_deployed: bool,
    pub shield_generators: bool,
    pub vtol_deployed: bool,
    pub doors_open: bool,
    pub doors_locked: bool,
    /// `ifcs_g_safe` enabled (and active while enabled).
    pub gsafe: bool,
    /// `ifcs_coupled` disabled.
    pub decoupled: bool,
    pub speed_limiter: bool,
    pub weapons_power: bool,
    pub gimbals_locked: bool,
    pub lag_pips: bool,
    /// `actor.state.operator_mode` without the `ACTOR_OPERATOR_MODE_` prefix.
    pub operator_mode: &'static str,
}

impl Default for MockState {
    fn default() -> Self {
        Self {
            lights_enabled: true,
            gear_deployed: false,
            shield_generators: true,
            vtol_deployed: false,
            doors_open: false,
            doors_locked: true,
            gsafe: true,
            decoupled: false,
            speed_limiter: true,
            weapons_power: true,
            gimbals_locked: false,
            lag_pips: false,
            operator_mode: "FLIGHT",
        }
    }
}

/// One plausible frame at `t` seconds (mock.py `frame`, the fields of the synthetic schema).
pub fn frame(schema: &Schema, t: f64, state: &MockState) -> DynamicMessage {
    let desc = schema
        .method("TelemetryStream")
        .expect("schema has TelemetryStream")
        .output();
    let mut m = DynamicMessage::new(desc);
    let s = f64::sin;
    let f = |v: f64| Value::F32(v as f32);
    let e = |v: &str| Value::String(v.into());
    let gravity = 1.0 + 3.5 * s(t / 4.0).max(0.0);
    let set = set_path;
    set(
        &mut m,
        "actor.vitals.health.current",
        f(80.0 + 20.0 * s(t / 9.0)),
    );
    set(&mut m, "actor.vitals.health.max", f(100.0));
    set(
        &mut m,
        "actor.vitals.oxygen.current",
        f(0.7 + 0.3 * s(t / 13.0)),
    );
    set(&mut m, "actor.vitals.oxygen.max", f(1.0));
    set(
        &mut m,
        "actor.vitals.body_temperature.current",
        f(37.0 + 0.6 * s(t / 7.0)),
    );
    set(&mut m, "actor.vitals.body_temperature.max", f(100.0));
    set(
        &mut m,
        "actor.vitals.heart_rate",
        f(78.0 + 25.0 * (0.5 + 0.5 * s(t / 5.0))),
    );
    set(&mut m, "actor.vitals.gravity", f(gravity));
    set(
        &mut m,
        "actor.state.locomotion",
        e("ACTOR_LOCOMOTION_STATE_SEATED"),
    );
    set(
        &mut m,
        "actor.state.seat_name",
        e("MOCK_Gladius_Seat_Pilot_100000000001"),
    );
    set(&mut m, "actor.state.uec_balance", Value::I64(1_284_550));
    set(&mut m, "actor.state.crew_role", e("ACTOR_CREW_ROLE_PILOT"));
    set(&mut m, "actor.state.crime_stat", Value::U32(1));
    // food and drink fall slowly over each hour (never low enough for a default alert)
    set(
        &mut m,
        "actor.vitals.hunger.current",
        f(82.0 - (t % 3600.0) / 360.0),
    );
    set(&mut m, "actor.vitals.hunger.max", f(100.0));
    set(
        &mut m,
        "actor.vitals.thirst.current",
        f(64.0 - (t % 3600.0) / 240.0),
    );
    set(&mut m, "actor.vitals.thirst.max", f(100.0));
    location(&mut m, state);

    let vs = "vehicle.state";
    set(&mut m, &format!("{vs}.name"), e("Mock Gladius"));
    set(&mut m, &format!("{vs}.class_name"), e("MOCK_Gladius"));
    set(&mut m, &format!("{vs}.type"), e("VEHICLE_TYPE_SPACESHIP"));
    set(
        &mut m,
        &format!("{vs}.health"),
        f(0.75 + 0.25 * s(t / 17.0)),
    );
    set(
        &mut m,
        &format!("{vs}.lights_enabled"),
        Value::Bool(state.lights_enabled),
    );
    set(
        &mut m,
        &format!("{vs}.shields.level"),
        f(0.5 + 0.5 * s(t / 6.0)),
    );
    let faces = (0..4)
        .map(|k| f((0.6 + 0.4 * s(t / 3.0 + f64::from(k))).clamp(0.0, 1.0)))
        .collect();
    set(&mut m, &format!("{vs}.shields.faces"), Value::List(faces));
    let mode = if (t / 15.0) as i64 % 2 == 1 {
        "VEHICLE_MASTER_MODE_SCM"
    } else {
        "VEHICLE_MASTER_MODE_NAVIGATION"
    };
    set(&mut m, &format!("{vs}.master_mode.mode"), e(mode));
    set(
        &mut m,
        &format!("{vs}.master_mode.spooled"),
        Value::Bool(true),
    );
    set(&mut m, &format!("{vs}.power.engines"), Value::Bool(true));
    set(
        &mut m,
        &format!("{vs}.power.shield_generators"),
        Value::Bool(state.shield_generators),
    );
    set(
        &mut m,
        &format!("{vs}.flight.state.is_landed"),
        Value::Bool(false),
    );
    let gear = if state.gear_deployed {
        "VEHICLE_COMPONENT_DEPLOYMENT_STATE_DEPLOYED"
    } else {
        "VEHICLE_COMPONENT_DEPLOYMENT_STATE_RETRACTED"
    };
    set(&mut m, &format!("{vs}.flight.state.gear"), e(gear));
    let ins = format!("{vs}.flight.instruments");
    set(
        &mut m,
        &format!("{ins}.speed"),
        f(180.0 + 120.0 * s(t / 4.0)),
    );
    set(
        &mut m,
        &format!("{ins}.hydrogen_fuel"),
        f((1.0 - (t % 300.0) / 300.0).max(0.0)),
    );
    set(&mut m, &format!("{ins}.quantum_fuel"), f(0.82));
    set(&mut m, &format!("{ins}.g_meter.current"), f(gravity));
    // the running peak of `gravity` since t = 0 (it tops out at 4.5 G at t = 2π)
    let peak = if t / 4.0 >= std::f64::consts::FRAC_PI_2 {
        4.5
    } else {
        gravity.max(1.0)
    };
    set(&mut m, &format!("{ins}.g_meter.max"), f(peak));
    set(
        &mut m,
        &format!("{ins}.boost.engaged"),
        Value::Bool(s(t / 4.0) > 0.6),
    );
    set(
        &mut m,
        &format!("{ins}.boost.output"),
        f(s(t / 4.0).max(0.0)),
    );
    set(
        &mut m,
        &format!("{ins}.boost.reserves"),
        f(0.5 + 0.5 * s(t / 8.0)),
    );
    // `altitude` (proto3 optional) is left out, so the radar altitude is what shows.
    set(
        &mut m,
        &format!("{ins}.radar_altitude"),
        f(850.0 + 100.0 * s(t / 30.0)),
    );
    set(
        &mut m,
        &format!("{ins}.vertical_speed_indicator"),
        f(50.0 * s(t / 6.0)),
    );
    set(&mut m, &format!("{ins}.heading"), f((t * 12.0) % 360.0));
    controls(&mut m, t, state);
    quantum(&mut m, t);
    countermeasures(&mut m);
    // The debug values (package C's server card): steady, plainly synthetic.
    set(&mut m, "game.debug.network.ping_ms", f(48.0));
    set(&mut m, "game.debug.network.packet_loss_percent", f(0.2));
    set(&mut m, "game.debug.server.fps", f(28.5));
    // The player's own game (displayinfo): a plainly synthetic shard id.
    set(&mut m, "game.debug.fps", f(60.0 + 2.0 * s(t / 5.0)));
    set(&mut m, "game.debug.frame_time_ms", f(16.5));
    set(&mut m, "game.debug.gpu_ms", f(11.25));
    set(
        &mut m,
        "game.debug.shard_id",
        Value::String("mock_use1b_0_001".into()),
    );
    m
}

/// A message of `name` in the schema's package.
fn new_msg(m: &DynamicMessage, name: &str) -> Option<DynamicMessage> {
    m.descriptor()
        .parent_pool()
        .get_message_by_name(&format!("{PKG}.{name}"))
        .map(DynamicMessage::new)
}

fn location_name(m: &DynamicMessage, display: &str) -> Option<Value> {
    let mut n = new_msg(m, "LocationName")?;
    set_path(&mut n, "id", Value::String(display.replace(' ', "")));
    set_path(&mut n, "display_name", Value::String(display.into()));
    Some(Value::Message(n))
}

/// `actor.state.location`: a fake place, outer to inner; armistice while the gear is down.
fn location(m: &mut DynamicMessage, st: &MockState) {
    let path: Vec<Value> = ["Mock System", "Mock Star", "Mock Planet", "Mock Station"]
        .iter()
        .filter_map(|d| location_name(m, d))
        .collect();
    set_path(m, "actor.state.location.hierarchy", Value::List(path));
    if let Some(j) = location_name(m, "Mock Authority") {
        set_path(m, "actor.state.location.jurisdiction", j);
    }
    set_path(
        m,
        "actor.state.location.armistice_zone",
        Value::Bool(st.gear_deployed),
    );
}

/// The quantum phase at `t` (a 90 s cycle): idle 50 s, aligning 10 s, traveling 20 s,
/// cooldown 10 s.
pub fn quantum_phase(t: f64) -> (&'static str, f64) {
    let p = t.rem_euclid(90.0);
    match p {
        p if p < 50.0 => ("IDLE", p),
        p if p < 60.0 => ("ALIGNING", p - 50.0),
        p if p < 80.0 => ("TRAVELING", p - 60.0),
        p => ("COOLDOWN", p - 80.0),
    }
}

/// `vehicle.state.quantum_travel` through [`quantum_phase`]: spool and calibration rise
/// while aligning; a trip of 20 s and 240 000 km to "Mock Station".
fn quantum(m: &mut DynamicMessage, t: f64) {
    let q = "vehicle.state.quantum_travel";
    let (state, into) = quantum_phase(t);
    set_path(
        m,
        &format!("{q}.state"),
        Value::String(format!("QUANTUM_TRAVEL_STATE_{state}")),
    );
    let (spool, calibration) = match state {
        "ALIGNING" => (into / 10.0, (into / 8.0).min(1.0)),
        "TRAVELING" => (1.0, 1.0),
        _ => (0.0, 0.0),
    };
    set_path(m, &format!("{q}.spool_ratio"), Value::F32(spool as f32));
    set_path(
        m,
        &format!("{q}.calibration_ratio"),
        Value::F32(calibration as f32),
    );
    if state == "TRAVELING" {
        let left = 20.0 - into;
        if let Some(d) = location_name(m, "Mock Station") {
            set_path(m, &format!("{q}.destination"), d);
        }
        set_path(m, &format!("{q}.eta_seconds"), Value::F32(left as f32));
        set_path(
            m,
            &format!("{q}.remaining_distance_m"),
            Value::F64(240_000_000.0 * left / 20.0),
        );
    }
}

/// 24 decoys and 12 noise.
fn countermeasures(m: &mut DynamicMessage) {
    let list = [("DECOY", 24u32), ("NOISE", 12)]
        .iter()
        .filter_map(|(kind, n)| {
            let mut c = new_msg(m, "Countermeasures")?;
            set_path(
                &mut c,
                "type",
                Value::String(format!("COUNTERMEASURE_TYPE_{kind}")),
            );
            set_path(&mut c, "amount", Value::U32(*n));
            Some(Value::Message(c))
        })
        .collect();
    set_path(m, "weapons.countermeasures", Value::List(list));
}

const DEPLOY: &str = "VEHICLE_COMPONENT_DEPLOYMENT_STATE_";

/// The fields the action-state map reads beyond the snapshot (crate::controls): IFCS
/// availability objects, a spooling flag after each master-mode switch, annunciator enums,
/// doors, weapon settings and guns, the operator mode and the g-meter peak.
fn controls(m: &mut DynamicMessage, t: f64, st: &MockState) {
    let set = set_path;
    let b = Value::Bool;
    let e = |v: String| Value::String(v);
    let vs = "vehicle.state";
    // spooling for the first 3 s of each 15 s master-mode phase
    set(m, &format!("{vs}.master_mode.spooled"), b(t % 15.0 >= 3.0));
    let vtol = if st.vtol_deployed {
        "DEPLOYED"
    } else {
        "RETRACTED"
    };
    set(
        m,
        &format!("{vs}.flight.state.vtol"),
        e(format!("{DEPLOY}{vtol}")),
    );
    let fs = format!("{vs}.flight.settings");
    let avail = |m: &mut DynamicMessage, name: &str, enabled: bool, active: bool| {
        set(m, &format!("{fs}.{name}.enabled"), b(enabled));
        set(m, &format!("{fs}.{name}.active"), b(active));
    };
    avail(m, "ifcs_g_safe", st.gsafe, st.gsafe);
    avail(m, "ifcs_esp", true, true);
    avail(m, "ifcs_coupled", !st.decoupled, !st.decoupled);
    avail(m, "ifcs_proximity_assist", true, false);
    avail(m, "ifcs_speed_limiter", st.speed_limiter, st.speed_limiter);
    avail(m, "ifcs_gravity_compensation", true, true);
    avail(m, "ifcs_stability", true, true);
    avail(m, "ifcs_core", true, true);
    avail(m, "ifcs_wind_compensation", false, false);
    avail(m, "ifcs_command_behaviour", true, false);
    set(m, &format!("{fs}.flight_light_amplification"), b(false));
    set(m, &format!("{fs}.advanced_hud_enabled_nav"), b(true));
    set(m, &format!("{fs}.advanced_hud_enabled_scm"), b(false));
    set(m, &format!("{vs}.power.powerplants"), b(true));
    set(m, &format!("{vs}.power.weapons"), b(st.weapons_power));
    for k in ["coolers", "life_support", "sensors", "shield_emitters"] {
        set(m, &format!("{vs}.power.{k}"), b(true));
    }
    set(m, &format!("{vs}.power.gravity_generators"), b(false));
    // Lamps: nominal, but the quantum drive flashes minor while aligning, shields read minor
    // while their generators are off, and proximity flashes minor 3 s of every 60 s. None of
    // these fires a default alert rule (those wait for MAJOR on prox, hit and misl).
    for k in crate::frames::LAMP_KEYS {
        let lamp = match k {
            "qdrv" if quantum_phase(t).0 == "ALIGNING" => "MINOR_FLASHING",
            "shld" if !st.shield_generators => "MINOR_ON",
            "prox" if t.rem_euclid(60.0) < 3.0 => "MINOR_FLASHING",
            _ => "NOMINAL",
        };
        set(
            m,
            &format!("{vs}.annunciators.{k}"),
            e(format!("ANNUNCIATOR_STATE_{lamp}")),
        );
    }
    let open = if st.doors_open { "OPENED" } else { "CLOSED" };
    set(
        m,
        &format!("{vs}.doors.open_state"),
        e(format!("DOOR_OPEN_STATE_{open}")),
    );
    let lock = if st.doors_locked {
        "LOCKED"
    } else {
        "UNLOCKED"
    };
    set(
        m,
        &format!("{vs}.doors.lock_state"),
        e(format!("DOOR_LOCK_STATE_{lock}")),
    );
    set(
        m,
        "actor.state.operator_mode",
        e(format!("ACTOR_OPERATOR_MODE_{}", st.operator_mode)),
    );
    set(m, "weapons.settings.gimbals_locked", b(st.gimbals_locked));
    set(m, "weapons.settings.use_lag_pips", b(st.lag_pips));
    set(m, "weapons.settings.magnified_ui", b(false));
    set(m, "weapons.settings.staggered_fire", b(true));
    set(m, "weapons.settings.use_fading_pips", b(true));
    set(m, "weapons.settings.precision_lines", b(false));
    set(m, "weapons.settings.use_single_pips", b(false));
    let guns = st.operator_mode == "COMBAT";
    if let Some(weapon) = m
        .descriptor()
        .parent_pool()
        .get_message_by_name(&format!("{PKG}.Weapon"))
    {
        // The class with the item's number behind it, as the game names them.
        let list = (0..2)
            .map(|i| {
                let mut w = DynamicMessage::new(weapon.clone());
                let name = ["MOCK_LaserRepeater_S2_1", "MOCK_BallisticGatling_S3_2"][i];
                set(&mut w, "name", Value::String(name.into()));
                set(&mut w, "is_powered", b(st.weapons_power));
                set(&mut w, "ready_to_fire", b(guns));
                Value::Message(w)
            })
            .collect();
        set(m, "weapons.weapons", Value::List(list));
    }
}

/// The actions the mock lists (server.py `FAKE_FALLBACK`).
pub fn actions() -> Vec<TriggerableAction> {
    let a = |name: &str, category: &str, holdable: bool| TriggerableAction {
        action_name: name.into(),
        category: category.into(),
        holdable,
    };
    vec![
        a("v_lights", "lights_controller", false),
        a("v_lights_on", "lights_controller", false),
        a("v_lights_off", "lights_controller", false),
        a("v_toggle_landing_system", "spaceship_movement", false),
        a("v_deploy_landing_system", "spaceship_movement", false),
        a("v_retract_landing_system", "spaceship_movement", false),
        a("v_power_toggle_shields", "spaceship_power", false),
        a("v_power_set_shields_on", "spaceship_power", false),
        a("v_power_set_shields_off", "spaceship_power", false),
        a("v_power_set_off", "spaceship_power", false),
        a("v_power_toggle_weapons", "spaceship_power", false),
        a("v_power_set_thrusters_off", "spaceship_power", false),
        a("v_self_destruct", "spaceship_general", false),
        a("v_invoke_ping", "spaceship_radar", true),
        a("toggle_flashlight", "player", false),
        // one or more of every kind in the action-state map (crate::controls)
        a("v_vtol_toggle", "spaceship_movement", false),
        a("v_ifcs_toggle_gforce_safety", "spaceship_movement", false),
        a("v_ifcs_toggle_esp", "spaceship_movement", false),
        a(
            "v_ifcs_vector_decoupling_toggle",
            "spaceship_movement",
            false,
        ),
        a("v_ifcs_speed_limiter_toggle", "spaceship_movement", false),
        a(
            "v_ifcs_proximity_assist_toggle",
            "spaceship_movement",
            false,
        ),
        a("v_ifcs_reset_gmeter_max", "spaceship_movement", false),
        a("v_master_mode_cycle", "spaceship_general", false),
        a("v_master_mode_set_nav", "spaceship_general", false),
        a("v_master_mode_set_scm", "spaceship_general", false),
        a("v_flight_advanced_hud_toggle", "spaceship_hud", false),
        a("v_toggle_all_doors", "spaceship_general", false),
        a("v_toggle_all_doorlocks", "spaceship_general", false),
        a("v_open_all_doors", "spaceship_general", false),
        a("v_close_all_doors", "spaceship_general", false),
        a("v_lock_all_doors", "spaceship_general", false),
        a("v_unlock_all_doors", "spaceship_general", false),
        a("v_vtol_on", "spaceship_movement", false),
        a("v_vtol_off", "spaceship_movement", false),
        a("v_toggle_qdrive_engagement", "spaceship_quantum", false),
        a("v_weapon_gimbals_state_toggle", "spaceship_weapons", false),
        a("v_weapon_pip_toggle_lead_lag", "spaceship_weapons", false),
        a("v_set_flight_mode", "spaceship_operator_modes", false),
        a("v_set_guns_mode", "spaceship_operator_modes", false),
        a("v_set_scan_mode", "spaceship_operator_modes", false),
        a("v_set_mining_mode", "spaceship_operator_modes", false),
        a("v_set_salvage_mode", "spaceship_operator_modes", false),
        a("v_jettison_volatile_cargo", "spaceship_general", false),
        a("emote_wave", "player", false),
    ]
}

/// Stand-in for the game's `TriggerGameAction` (server.py `FakeTrigger`): answers like the
/// game and flips [`MockState`] for the light, gear and shield actions. Nothing reaches a game.
#[derive(Debug, Clone)]
pub struct MockGame {
    pub state: MockState,
    actions: Vec<TriggerableAction>,
    last: HashMap<String, Instant>,
    /// The game's own debounce (under 1 s; api-spec §3.3).
    pub debounce: Duration,
}

impl Default for MockGame {
    fn default() -> Self {
        Self {
            state: MockState::default(),
            actions: actions(),
            last: HashMap::new(),
            debounce: Duration::from_millis(500),
        }
    }
}

impl MockGame {
    pub fn actions(&self) -> &[TriggerableAction] {
        &self.actions
    }

    pub fn trigger(&mut self, name: &str, hold_ms: Option<u32>, now: Instant) -> TriggerOutcome {
        let out = |status, message: &str| TriggerOutcome {
            status,
            message: format!("mock: {message}"),
        };
        let Some(a) = self.actions.iter().find(|a| a.action_name == name) else {
            return out(TriggerStatus::UnknownAction, "not in allowlist");
        };
        if hold_ms.is_some() && !a.holdable {
            return out(TriggerStatus::HoldNotAllowed, "not holdable");
        }
        if self
            .last
            .get(name)
            .is_some_and(|t| now.saturating_duration_since(*t) < self.debounce)
        {
            return out(TriggerStatus::RateLimited, "too soon");
        }
        self.last.insert(name.to_owned(), now);
        let st = &mut self.state;
        let mode = match name {
            "v_set_flight_mode" => Some("FLIGHT"),
            "v_set_guns_mode" => Some("COMBAT"),
            "v_set_scan_mode" => Some("SCANNING"),
            "v_set_mining_mode" => Some("MINING"),
            "v_set_salvage_mode" => Some("SALVAGE"),
            _ => None,
        };
        if let Some(mode) = mode {
            // like the game: OK even for a mode the ship lacks
            st.operator_mode = mode;
        }
        let toggles: [(&mut bool, [&str; 3]); 11] = [
            (
                &mut st.lights_enabled,
                ["v_lights", "v_lights_on", "v_lights_off"],
            ),
            (
                &mut st.gear_deployed,
                [
                    "v_toggle_landing_system",
                    "v_deploy_landing_system",
                    "v_retract_landing_system",
                ],
            ),
            (
                &mut st.shield_generators,
                [
                    "v_power_toggle_shields",
                    "v_power_set_shields_on",
                    "v_power_set_shields_off",
                ],
            ),
            (
                &mut st.vtol_deployed,
                ["v_vtol_toggle", "v_vtol_on", "v_vtol_off"],
            ),
            (
                &mut st.doors_open,
                [
                    "v_toggle_all_doors",
                    "v_open_all_doors",
                    "v_close_all_doors",
                ],
            ),
            (
                &mut st.doors_locked,
                [
                    "v_toggle_all_doorlocks",
                    "v_lock_all_doors",
                    "v_unlock_all_doors",
                ],
            ),
            (
                &mut st.gsafe,
                [
                    "v_ifcs_toggle_gforce_safety",
                    "v_ifcs_gsafe_on",
                    "v_ifcs_gsafe_off",
                ],
            ),
            (
                &mut st.decoupled,
                [
                    "v_ifcs_vector_decoupling_toggle",
                    "v_ifcs_vector_decoupling_on",
                    "v_ifcs_vector_decoupling_off",
                ],
            ),
            (
                &mut st.speed_limiter,
                [
                    "v_ifcs_speed_limiter_toggle",
                    "v_ifcs_speed_limiter_on",
                    "v_ifcs_speed_limiter_off",
                ],
            ),
            (
                &mut st.weapons_power,
                [
                    "v_power_toggle_weapons",
                    "v_power_set_weapons_on",
                    "v_power_set_weapons_off",
                ],
            ),
            (
                &mut st.gimbals_locked,
                [
                    "v_weapon_gimbals_state_toggle",
                    "v_weapon_gimbals_state_set_locked",
                    "v_weapon_gimbals_state_set_unlocked",
                ],
            ),
        ];
        if let Some(lag) = match name {
            "v_weapon_pip_toggle_lead_lag" => Some(!st.lag_pips),
            "v_weapon_pip_set_lag" => Some(true),
            "v_weapon_pip_set_lead" => Some(false),
            _ => None,
        } {
            st.lag_pips = lag;
        }
        for (flag, [toggle, on, off]) in toggles {
            if name == toggle {
                *flag = !*flag;
            } else if name == on {
                *flag = true;
            } else if name == off {
                *flag = false;
            }
        }
        out(TriggerStatus::Ok, "accepted")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synthetic_schema_builds() {
        let s = schema();
        assert_eq!(s.origin(), SchemaOrigin::Synthetic);
        assert_eq!(s.service().methods().len(), 3);
        let f = frame(&s, 3.0, &MockState::default());
        assert!(f.get_field_by_name("vehicle").is_some());
    }

    #[test]
    fn mock_frame_shows_every_kind_of_the_action_state_map() {
        use crate::controls::{self, Alert, Kind};
        let s = schema();
        let idx = controls::embedded();
        let mut state = MockState::default();
        let mut kinds = std::collections::BTreeSet::new();
        for (t, mode) in [(5.0, "COMBAT"), (16.0, "SCANNING"), (41.0, "FLIGHT")] {
            state.operator_mode = mode;
            let raw = crate::json::to_json(&frame(&s, t, &state));
            for a in actions() {
                let Some((g, _)) = idx.get(&a.action_name) else {
                    continue;
                };
                let v = controls::action_state(idx, &a.action_name, Some(&raw), None, Alert::Auto)
                    .expect("a mapped action has a view");
                assert!(
                    v.reason.is_none(),
                    "{} at t={t}: {:?}",
                    a.action_name,
                    v.reason
                );
                kinds.insert(format!("{:?}", g.kind));
            }
        }
        for k in [
            Kind::Bool,
            Kind::Enum,
            Kind::Availability,
            Kind::Annunciator,
            Kind::Value,
            Kind::AnyBool,
        ] {
            assert!(kinds.contains(&format!("{k:?}")), "{k:?}");
        }
        // mode switches flip the operator group and the guns fan-out
        let raw = crate::json::to_json(&frame(&s, 5.0, &MockState::default()));
        let v =
            controls::action_state(idx, "v_set_guns_mode", Some(&raw), None, Alert::Auto).unwrap();
        assert_eq!((v.text.as_str(), v.lit), ("NOT GUNS", false));
        let v = controls::action_state(idx, "v_master_mode_cycle", Some(&raw), None, Alert::Auto)
            .unwrap();
        assert_eq!(v.text, "NAV");
        let raw = crate::json::to_json(&frame(&s, 1.0, &MockState::default()));
        let v = controls::action_state(idx, "v_master_mode_cycle", Some(&raw), None, Alert::Auto)
            .unwrap();
        assert_eq!(v.text, "NAV · SPOOLING");
    }

    #[test]
    fn mock_game_flips_control_states() {
        let mut g = MockGame::default();
        let t0 = Instant::now();
        for n in [
            "v_toggle_all_doors",
            "v_set_guns_mode",
            "v_weapon_pip_toggle_lead_lag",
            "v_ifcs_toggle_gforce_safety",
        ] {
            assert_eq!(g.trigger(n, None, t0).status, TriggerStatus::Ok, "{n}");
        }
        assert!(g.state.doors_open && g.state.lag_pips && !g.state.gsafe);
        assert_eq!(g.state.operator_mode, "COMBAT");
        let raw = crate::json::to_json(&frame(&schema(), 5.0, &g.state));
        let idx = crate::controls::embedded();
        let v = crate::controls::action_state(
            idx,
            "v_set_guns_mode",
            Some(&raw),
            None,
            Default::default(),
        )
        .unwrap();
        assert_eq!((v.text.as_str(), v.lit), ("GUNS", true));
        let v = crate::controls::action_state(
            idx,
            "v_toggle_all_doors",
            Some(&raw),
            None,
            Default::default(),
        )
        .unwrap();
        assert_eq!((v.text.as_str(), v.caution), ("OPEN", true));
        // every name the mock lists is unique
        let names: std::collections::BTreeSet<_> =
            actions().into_iter().map(|a| a.action_name).collect();
        assert_eq!(names.len(), actions().len());
    }

    #[test]
    fn mock_game_flips_state_and_debounces() {
        let mut g = MockGame::default();
        let t0 = Instant::now();
        assert_eq!(g.trigger("v_lights", None, t0).status, TriggerStatus::Ok);
        assert!(!g.state.lights_enabled);
        assert_eq!(
            g.trigger("v_lights", None, t0).status,
            TriggerStatus::RateLimited
        );
        assert_eq!(
            g.trigger("v_deploy_landing_system", None, t0).status,
            TriggerStatus::Ok
        );
        assert!(g.state.gear_deployed);
        assert_eq!(
            g.trigger("v_lights", Some(500), t0 + Duration::from_secs(2))
                .status,
            TriggerStatus::HoldNotAllowed
        );
        assert_eq!(
            g.trigger("nope", None, t0).status,
            TriggerStatus::UnknownAction
        );
        assert_eq!(
            g.trigger("v_invoke_ping", Some(1500), t0).status,
            TriggerStatus::Ok
        );
    }
}
