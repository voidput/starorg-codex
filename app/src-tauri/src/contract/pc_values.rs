//! This PC's own values: where the player is and goes and the quantum floor there, for the panels
//! in this PC's own windows alone (docs/plans/specs/v2-panel-designer.md, "The names of places, on
//! this PC only"). They go one way: [`block`] into the answer of
//! `TelemetryBackend::telemetry_signals` (`TelemetrySignals::pc_values`). Never on the signal bus,
//! in no catalogue, and in no answer for a device, an overlay, the bridge, the relay, the MCP
//! server or a recording; a part on one there reads "Not shown here"
//! (`tests_plugins.rs` guards both the answers and the sources).
//!
//! | Id | Value |
//! |---|---|
//! | `pc.place` | the inner two names of the place and the jurisdiction, " · " between |
//! | `pc.place.full` | the whole path |
//! | `pc.destination` | the quantum destination's name |
//! | `pc.qt.floor`, `pc.qt.air`, `pc.qt.min` | metres |
//! | `pc.qt.body` | the body the floor is of |
//! | `pc.qt.read` | false while the build's game data is not read |
//!
//! `null`: no data. Mirrored by `app/src/lib/designer/pcValues.ts`; the place's text is
//! `placeText` of `app/src/lib/telemetry.ts` (one fixture for both: `fixtures/place-text.json`).

use std::collections::BTreeMap;

use serde_json::Value as Json;
use starorg_signals::Value;
use starorg_telemetry::frames::Place;

use super::signals::encode;
use crate::telemetry::Whereabouts;

/// The whole path and its short form (the inner two names), each with the jurisdiction after it.
fn place_text(p: &Place) -> Option<(String, String)> {
    let line = |names: &[String]| {
        names
            .iter()
            .chain(p.jurisdiction.as_ref().filter(|j| !j.is_empty()))
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(" \u{b7} ")
    };
    let full = line(&p.path);
    let short = line(&p.path[p.path.len().saturating_sub(2)..]);
    (!full.is_empty()).then_some((full, short))
}

/// Every id, always: the block's absence is what a part elsewhere reads "Not shown here" from.
pub fn block(w: &Whereabouts) -> BTreeMap<String, Json> {
    let text = |t: Option<String>| t.map_or(Value::NoData, |t| Value::Text(t.into()));
    let number = |n: Option<f64>| n.map_or(Value::NoData, Value::Number);
    let (full, short) = match w.place.as_ref().and_then(place_text) {
        Some((full, short)) => (Some(full), Some(short)),
        // The cheap line of Game.log, as the display's bar falls back to it.
        None => (None, w.log_line.clone()),
    };
    let floor = w.floor.as_ref();
    [
        ("pc.place", text(short)),
        ("pc.place.full", text(full)),
        ("pc.destination", text(w.destination.clone())),
        ("pc.qt.floor", number(floor.map(|f| f.floor_m))),
        ("pc.qt.body", text(floor.map(|f| f.body.clone()))),
        ("pc.qt.air", number(floor.and_then(|f| f.air_m))),
        ("pc.qt.min", number(floor.and_then(|f| f.min_m))),
        ("pc.qt.read", w.data_read.map_or(Value::NoData, Value::Bool)),
    ]
    .into_iter()
    .map(|(id, v)| (id.to_owned(), encode(&v)))
    .collect::<BTreeMap<_, _>>()
}

/// A made-up frame of a player at `place`, flying to `destination`, over `floor` metres.
#[cfg(test)]
pub(crate) fn test_frame(
    place: &str,
    destination: &str,
    floor: f64,
) -> starorg_telemetry::frames::Frame {
    use serde_json::json;
    use starorg_telemetry::frames::{Quantum, QuantumState, Ship, Snapshot};
    starorg_telemetry::frames::Frame {
        seq: 1,
        received_ms: 1,
        snapshot: Snapshot {
            ship: Some(Ship {
                quantum: Some(Quantum {
                    state: QuantumState::Idle,
                    spool: 0.0,
                    calibration: 0.0,
                    destination: Some(destination.into()),
                    eta_s: None,
                    distance_m: None,
                }),
                ..Default::default()
            }),
            place: Some(Place {
                path: vec!["Mock System".into(), "Mock Planet".into(), place.into()],
                name: Some(place.into()),
                ..Default::default()
            }),
            ..Default::default()
        },
        raw: json!({}),
        qt_floor: Some(starorg_telemetry::qtfloor::QtFloor {
            id: "mock".into(),
            body: "Mock Planet".into(),
            floor_m: floor,
            air_m: Some(floor),
            min_m: None,
        }),
        qt_no_data: false,
        guns: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telemetry::TelemetryHost;
    use serde_json::json;
    use std::time::Duration;

    #[test]
    fn the_place_reads_as_the_app_writes_it() {
        let f: Json =
            serde_json::from_str(include_str!("../../../../fixtures/place-text.json")).unwrap();
        let cases = f["cases"].as_array().unwrap();
        assert!(cases.len() >= 6);
        for c in cases {
            let p = c["place"].as_object().map(|p| Place {
                path: serde_json::from_value(p["path"].clone()).unwrap(),
                name: None,
                jurisdiction: p["jurisdiction"].as_str().map(str::to_owned),
                armistice: None,
            });
            let got = block(&Whereabouts {
                place: p,
                ..Default::default()
            });
            assert_eq!(got["pc.place"], c["short"], "{}", c["name"]);
            assert_eq!(got["pc.place.full"], c["full"], "{}", c["name"]);
        }
    }

    #[test]
    fn the_block_has_every_id_with_a_value_or_null() {
        let none = block(&Whereabouts::default());
        assert_eq!(none.len(), 8);
        assert!(none.values().all(Json::is_null));
        for id in none.keys() {
            assert!(id.starts_with("pc."));
            assert!(starorg_signals::SignalId::of(id).is_none(), "{id}");
        }
        let host = TelemetryHost::default();
        host.keep_for_tests(
            &test_frame("Mock Station", "Mock Moon", 3200.0),
            Duration::ZERO,
            None,
        );
        let got = block(&host.latest_whereabouts().1);
        assert_eq!(
            json!(got),
            json!({
                "pc.place": "Mock Planet · Mock Station",
                "pc.place.full": "Mock System · Mock Planet · Mock Station",
                "pc.destination": "Mock Moon",
                "pc.qt.floor": 3200.0,
                "pc.qt.body": "Mock Planet",
                "pc.qt.air": 3200.0,
                "pc.qt.min": null,
                "pc.qt.read": true,
            })
        );
        // The build's data is not read: said, and no floor.
        let mut f = test_frame("Mock Station", "Mock Moon", 1.0);
        (f.qt_floor, f.qt_no_data) = (None, true);
        host.keep_for_tests(&f, Duration::ZERO, None);
        let got = block(&host.latest_whereabouts().1);
        assert_eq!(got["pc.qt.read"], json!(false));
        assert_eq!(got["pc.qt.floor"], Json::Null);
        // Only where the frame names no place, Game.log's line; it is no path.
        let w = Whereabouts {
            log_line: Some("Mock System".into()),
            ..Default::default()
        };
        assert_eq!(block(&w)["pc.place"], json!("Mock System"));
        assert_eq!(block(&w)["pc.place.full"], Json::Null);
    }

    #[test]
    fn the_number_grows_with_a_change_and_a_stale_frame_says_nothing() {
        let host = TelemetryHost::default();
        assert_eq!(host.latest_whereabouts(), (0, Whereabouts::default()));
        let f = test_frame("Mock Station", "Mock Moon", 3200.0);
        host.keep_for_tests(&f, Duration::ZERO, None);
        let (one, w) = host.latest_whereabouts();
        assert!(w.place.is_some() && one == 1);
        host.keep_for_tests(&f, Duration::ZERO, None);
        assert_eq!(host.latest_whereabouts().0, one, "the same again");
        host.keep_for_tests(
            &test_frame("Mock Outpost", "Mock Moon", 3200.0),
            Duration::ZERO,
            None,
        );
        assert_eq!(host.latest_whereabouts().0, 2);
        // The age rule of the control states; a replay that no longer runs is under it too.
        let old = Duration::from_secs_f64(starorg_telemetry::controls::STALE_S + 1.0);
        for replay in [None, Some(99)] {
            host.keep_for_tests(&f, old, replay);
            assert_eq!(host.latest_whereabouts(), (3, Whereabouts::default()));
        }
        host.keep_for_tests(&f, Duration::ZERO, None);
        assert_eq!(
            host.latest_whereabouts().0,
            4,
            "never back to an earlier number"
        );
    }
}
