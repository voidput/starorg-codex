//! `telemetry_signals`: the signal bus's latest values for the webview (the panel designer's
//! renderer, docs/plans/specs/v2-panel-designer.md section 4; the bus,
//! docs/plans/specs/v2-signals.md section 5). Mirrored in `app/src/lib/contract/telemetry.ts`
//! (`TelemetrySignals`, `SignalWire`).
//!
//! `alert.*` comes from the host's own store for the user's screens
//! (`SignalFeed::screens`): it says what the rules see with Notifications Off too, while the bus
//! reads `N/A` then. `N/A` here is a rule the user switched off.
//!
//! Every signal of class `Plain` is in the answer, by id; an `Identity` signal never is (the
//! handle, the wallet balance, the ship's own name, the shard, the location, the tracked
//! contract's texts), with one exception: `nav.*` ([`OwnScreens::position`]), which the user
//! switches on for their own screens and devices. The bus is read for every source (game, replay, mock), as the Live screen
//! shows whichever stream runs.
//!
//! Encoding of a value (`SignalWire`), small and tagged where JSON alone cannot tell:
//!
//! | Bus value | JSON |
//! |---|---|
//! | `NoData` | `null` |
//! | `NoShip` | `{ "special": "no_ship" }` |
//! | `NotAvailable` (N/A) | `{ "special": "na" }` |
//! | `Bool` | `true` / `false` |
//! | `Number`, `Count`, `TimeMs` | a number |
//! | `Text` | a string |
//! | `State` | `{ "key", "on", "pending", "caution" }` (`on` null for a group of more than two states) |
//! | `Ratios` | a list of numbers, 0..1, two decimals |
//! | `Alert` (a level) | `{ "active", "value" }` (`value` null when the rule read none) |
//! | `Pulse` | `{ "count" }` |
//!
//! A number that is not finite reads N/A (the bus never stores one; this is a second guard).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};
use starorg_signals::{Bus, CATALOGUE_VERSION, Class, Family, SignalId, Sources, Value};

/// `special` of N/A.
pub const SPECIAL_NA: &str = "na";
/// `special` of NO SHIP.
pub const SPECIAL_NO_SHIP: &str = "no_ship";

/// `telemetry_signals`: every plain signal's latest value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TelemetrySignals {
    /// The catalogue version of this build (`starorg_signals::CATALOGUE_VERSION`).
    pub version: u32,
    /// The bus's sequence number: unchanged means no value changed since the last answer.
    pub seq: u64,
    /// When this answer was made (Unix ms).
    pub at_ms: u64,
    /// Signal id to its value (see the module comment for the encoding).
    pub values: BTreeMap<String, Json>,
    /// The live values of the sandboxed plugins that run, by `plugin.<slug>.<name>`, encoded as
    /// above. Only in the answer for this PC's own windows (empty there while no plugin has any);
    /// absent in every other, where a part on one reads "Not shown here". They are never on the
    /// bus and never in `values` (docs/plans/specs/plugin-sandbox.md 22.11).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plugin_values: Option<BTreeMap<String, Json>>,
    /// Where the player is and goes and the quantum floor there, by `pc.*` (`super::pc_values`),
    /// encoded as above. Only in the answer for this PC's own windows (always there, `null` where
    /// there is nothing); absent in every other, where a part on one reads "Not shown here". They
    /// are never on the bus and never in `values` (docs/plans/specs/v2-panel-designer.md).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pc_values: Option<BTreeMap<String, Json>>,
    /// The server the player is on, by `pc.shard`, `pc.region` and so on (`super::server_values`), encoded
    /// as above, with `{ "special": "needs_log" }` while "Read Game.log events" is off. Only for the
    /// player's own screens on this PC: in the answer for its windows (always there), and the
    /// overlay over the game is given the same values. Absent in every other answer, where a part on
    /// one reads "Not shown here". Never on the bus and never in `values`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server_values: Option<BTreeMap<String, Json>>,
}

/// One bus value as JSON (the table in the module comment).
pub fn encode(v: &Value) -> Json {
    let special = |s: &str| json!({ "special": s });
    match v {
        Value::NoData => Json::Null,
        Value::NoShip => special(SPECIAL_NO_SHIP),
        Value::NotAvailable => special(SPECIAL_NA),
        Value::Bool(b) => json!(b),
        Value::State(s) => json!({
            "key": s.key,
            "on": s.on,
            "pending": s.pending,
            "caution": s.caution,
        }),
        Value::Number(n) if n.is_finite() => json!(n),
        Value::Number(_) => special(SPECIAL_NA),
        Value::Count(c) => json!(c),
        // f32 to f64 would show 0.8199999928474426: two decimals, as the bus rounds them.
        Value::Ratios(r) => Json::Array(
            r.iter()
                .map(|x| {
                    let x = f64::from(*x);
                    json!(if x.is_finite() {
                        (x * 100.0).round() / 100.0
                    } else {
                        0.0
                    })
                })
                .collect(),
        ),
        Value::Alert { active, value } => json!({
            "active": active,
            "value": value.filter(|v| v.is_finite()),
        }),
        Value::Pulse { count } => json!({ "count": count }),
        Value::TimeMs(t) => json!(t),
        Value::Text(t) => json!(&**t),
    }
}

/// For a counter: a signal that has a value while whatever counts it runs. The Game.log reader
/// ("Read Game.log events"), the missions kept from it ("Missions"), or the alert rules.
fn counted_by(id: SignalId) -> Option<&'static str> {
    if !id.def().kind.is_pulse() {
        return None;
    }
    Some(match id.as_str() {
        "alert.contract_ready" => "mission.active.count",
        // Rules on a line of Game.log alone.
        "alert.leaving_armistice"
        | "alert.session_join"
        | "alert.session_dropped"
        | "alert.session_hub_down"
        | "alert.session_hub_up"
        | "alert.session_queue"
        | "alert.qt_arrived"
        | "alert.corpse"
        | "alert.refinery_done"
        | "alert.injury_severe"
        | "alert.injury_moderate"
        | "alert.injury_minor" => "game.log.disconnects",
        s if s.starts_with("game.log.") => "game.log.disconnects",
        s if s.starts_with("alert.") => "alert.active.count",
        _ => return None,
    })
}

/// What the user's own screens get beside the bus.
#[derive(Clone, Copy)]
pub struct OwnScreens<'a> {
    /// Their `alert.*` (`SignalFeed::screens`).
    pub alerts: &'a Bus,
    /// A recording plays: it has no Game.log and no missions, whatever the switches say.
    pub replay: bool,
    /// The user shows Navigation on these screens (its own switch, off by default). Without it
    /// `nav.*` is not in the answer at all, which a panel shows as hidden.
    pub position: bool,
}

/// The bus's latest values, identity-class signals left out (but see [`OwnScreens::position`]). `own`: for the user's own screens
/// (`None` for any other reader, which gets the bus as it is).
pub fn view(bus: &Bus, own: Option<OwnScreens<'_>>, at_ms: u64) -> TelemetrySignals {
    let values = SignalId::all()
        .filter(|id| match id.def().class {
            Class::Plain => true,
            Class::Identity => id.def().family == Family::Nav && own.is_some_and(|o| o.position),
        })
        .map(|id| {
            let read = |id: SignalId| {
                own.filter(|_| id.def().family == Family::Alert)
                    .map_or(bus, |o| o.alerts)
                    .latest(id, Sources::ALL)
                    .value
            };
            // A counter on the bus has no value before its first count. For a screen that is 0
            // while someone counts, and no data while nobody does ("none yet" would be a guess).
            let counted = counted_by(id)
                .and_then(SignalId::of)
                .map(|s| read(s) != Value::NoData);
            let value = match (counted, read(id)) {
                (Some(true), Value::NoData) => Value::Pulse { count: 0 },
                (Some(false), _) if own.is_some() => Value::NoData,
                (_, v) => v,
            };
            let from_log = id.def().family == Family::Mission
                || id.as_str().starts_with("game.log.")
                || counted_by(id).is_some_and(|s| s != "alert.active.count");
            let value = match value {
                Value::NoData if from_log && own.is_some_and(|o| o.replay) => Value::NotAvailable,
                v => v,
            };
            (id.as_str().to_owned(), encode(&value))
        })
        .collect();
    TelemetrySignals {
        version: CATALOGUE_VERSION,
        // Both only grow: the sum stands still exactly while neither changes.
        seq: bus.seq() + own.map_or(0, |o| o.alerts.seq()),
        at_ms,
        values,
        plugin_values: None,
        pc_values: None,
        server_values: None,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use starorg_signals::{Batch, Source, State};
    use std::sync::Arc;

    fn id(s: &str) -> SignalId {
        SignalId::of(s).unwrap_or_else(|| panic!("{s}"))
    }

    /// A bus with every kind of value set, identity values included (also the samples').
    pub(crate) fn seeded_bus() -> Bus {
        let bus = Bus::new();
        let p = bus.publisher("test", &Family::ALL).unwrap();
        let e = p.begin(Source::Mock, 1_795_000_000_000);
        let mut b = Batch::new();
        b.set(
            id("control.gear"),
            Value::State(State {
                key: "DOWN",
                on: Some(true),
                caution: true,
                pending: false,
            }),
        )
        .set(id("control.lights"), Value::NoShip)
        .set(id("control.vtol"), Value::NotAvailable)
        .set(id("ship.speed"), Value::Number(212.0))
        .set(id("ship.hull"), Value::Number(0.82))
        .set(
            id("ship.shield.faces"),
            Value::Ratios(Arc::from([0.82f32, 0.5])),
        )
        .set(id("ship.class"), Value::Text("SYN_Ship_001".into()))
        .set(id("ship.countermeasures.decoy"), Value::Count(12))
        .set(id("game.in_ship"), Value::Bool(true))
        .set(
            id("alert.hull_half"),
            Value::Alert {
                active: false,
                value: None,
            },
        )
        .set(
            id("mission.tracked.ends_at"),
            Value::TimeMs(1_795_000_600_000),
        )
        .set(id("identity.handle"), Value::Text("Synthetic_Pilot".into()))
        .set(id("identity.balance"), Value::Number(987_654_321.0))
        .set(
            id("identity.ship_name"),
            Value::Text("Synthetic Name".into()),
        )
        .set(id("identity.shard"), Value::Text("SYN-SHARD-7".into()))
        .set(
            id("identity.location"),
            Value::Text("Synthetic Moon".into()),
        )
        .set(
            id("mission.tracked.title"),
            Value::Text("Synthetic contract".into()),
        )
        .pulse(id("alert.qt_arrived"));
        p.publish(e, Source::Mock, 1_795_000_000_100, b);
        assert_eq!(bus.rejected(), 0, "every value fits its signal");
        // The values stay when the publisher goes.
        drop(p);
        bus
    }

    #[test]
    fn every_kind_has_its_encoding() {
        let v = view(&seeded_bus(), None, 7);
        let g = |k: &str| v.values.get(k).cloned().unwrap_or_else(|| panic!("{k}"));
        assert_eq!(v.version, CATALOGUE_VERSION);
        assert_eq!(v.at_ms, 7);
        assert!(v.seq > 0);
        assert_eq!(
            g("control.gear"),
            json!({"key": "DOWN", "on": true, "pending": false, "caution": true})
        );
        assert_eq!(g("control.lights"), json!({"special": "no_ship"}));
        assert_eq!(g("control.vtol"), json!({"special": "na"}));
        assert_eq!(g("control.door_locks"), Json::Null, "no data");
        assert_eq!(g("ship.speed"), json!(212.0));
        assert_eq!(g("ship.hull"), json!(0.82));
        assert_eq!(g("ship.shield.faces"), json!([0.82, 0.5]));
        assert_eq!(g("ship.class"), json!("SYN_Ship_001"));
        assert_eq!(g("ship.countermeasures.decoy"), json!(12));
        assert_eq!(g("game.in_ship"), json!(true));
        assert_eq!(
            g("alert.hull_half"),
            json!({"active": false, "value": null})
        );
        assert_eq!(g("alert.qt_arrived"), json!({"count": 1}));
        assert_eq!(g("mission.tracked.ends_at"), json!(1_795_000_600_000i64));
        assert_eq!(
            g("game.link"),
            json!({"key": "off", "on": null, "pending": false, "caution": false})
        );
        assert_eq!(encode(&Value::Number(f64::NAN)), json!({"special": "na"}));
    }

    /// Canary: a bus seeded with identity values (the wallet balance among them) gives none of
    /// them, by id or by value.
    #[test]
    fn identity_signals_never_reach_the_webview() {
        let v = view(&seeded_bus(), None, 7);
        let text = serde_json::to_string(&v).unwrap();
        for d in starorg_signals::catalogue::signals() {
            if d.class == Class::Identity {
                assert!(!v.values.contains_key(d.id), "{}", d.id);
            }
        }
        assert!(!text.contains("identity."));
        for leak in [
            "987654321",
            "Synthetic_Pilot",
            "Synthetic Name",
            "SYN-SHARD-7",
            "Synthetic Moon",
            "Synthetic contract",
        ] {
            assert!(!text.contains(leak), "{leak} reached the webview");
        }
        let plain = starorg_signals::catalogue::signals()
            .iter()
            .filter(|d| d.class == Class::Plain)
            .count();
        assert_eq!(v.values.len(), plain, "every plain signal is there");
    }
}
