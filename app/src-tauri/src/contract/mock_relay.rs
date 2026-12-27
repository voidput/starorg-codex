//! The telemetry relay on the mock backend: the same host ([`crate::relay::RelayHost`]) over
//! stand-ins (`crate::relay::fake`): settings in memory, an in-memory token store, a sign-in
//! that returns a synthetic token, and a publisher that connects to nothing. The mock's
//! synthetic telemetry stream never feeds it, so nothing is ever "sent". With See my team on it
//! answers [`sample_team`], made-up teammates in every state a row can have.

use super::mock::MockBackend;
use super::types::CmdResult;
use crate::contract::relay::{RelayBackend, RelayHelpKey, RelayTeam};
use serde_json::{Value, json};
use starorg_relay::team::Book;

impl RelayBackend for MockBackend {
    fn relay_host(&self) -> &crate::relay::RelayHost {
        &self.relay
    }

    fn relay_telemetry_on(&self) -> bool {
        self.telemetry_settings_enabled()
    }

    fn relay_team(&self) -> CmdResult<RelayTeam> {
        let host = self.relay();
        if host.on() && host.status().settings.team {
            return Ok(sample_team());
        }
        host.team_for_window()
    }
}

/// Ten made-up members, one just gone, and a called target, through the real reader: every row state (in a
/// ship, on foot, not shared, waiting, stale, left) and every life state.
pub fn sample_team() -> RelayTeam {
    const NOW: i64 = 1_800_000_000_000;
    const EARLIER: i64 = NOW - 42_000;
    let vitals = |health: f64| json!({"vitals": {"health": {"current": health, "max": 100.0}, "oxygen": {"current": 1.0, "max": 1.0}}});
    let ship = |class: &str, hull: f64, shield: f64| {
        json!({"shared": ["ship", "pilot", "location"], "actor": vitals(100.0),
            "vehicle": {"state": {"class_name": class, "health": hull, "shields": {"level": shield},
                "flight": {"instruments": {"hydrogen_fuel": 0.8, "quantum_fuel": 0.55}}}}})
    };
    let foot = |health: f64, life: Option<(&str, u32)>| {
        let mut f = json!({"shared": ["ship", "pilot", "location"], "actor": vitals(health)});
        if let Some((state, age)) = life {
            f["actor"]["life"] = json!({"state": state, "age_s": age});
        }
        f
    };
    let member = |frame: Value, ts: i64, ship: &str, place: &str| {
        json!({"frame": {"ts": ts, "data": frame},
            "signals": {"ts": ts, "data": {"own_ship": {"display": ship}, "zone": {"text": place}, "armistice": false}},
            "session": {"ts": ts, "data": {"system": "Stanton"}}})
    };
    let mut calls = member(foot(0.0, Some(("downed", 42))), NOW, "", "Daymar");
    calls["help"] = json!({"ts": NOW - 20_000, "data":
        {"v": 1, "ttl_s": 120, "place": "Daymar", "system": "Stanton"}});
    let at = starorg_relay::team::Instant::now();
    let mut b = Book::default();
    b.connecting();
    b.welcomed(Some("Test Pilot"), None, true);
    let say = |b: &mut Book, m: Value| b.take(&m.to_string(), at);
    say(
        &mut b,
        json!({"op": "snap", "now": NOW,
        "room": {"owner": "9", "priority": {"topic": "targets", "id": "Example_Target", "name": "Juno", "ts": NOW - 130_000}},
        "topics": {"targets": [{"id": "Example_Target", "data": {"status": "hostile"}}],
            // Squads as the relay's web page writes them (docs/plans/specs/relay-squads.md).
            "squads": [
                {"id": "s:alpha", "exp": NOW + 600_000, "data": {"kind": "squad", "name": "Alpha", "type": "command", "parent": ""}},
                {"id": "s:bravo", "exp": NOW + 600_000, "data": {"kind": "squad", "name": "Bravo", "type": "flight", "parent": "alpha"}},
                {"id": "m:test-pilot", "exp": NOW + 600_000, "data": {"kind": "member", "name": "Test Pilot", "squad": "alpha"}},
                {"id": "m:juno", "exp": NOW + 600_000, "data": {"kind": "member", "name": "Juno", "squad": "alpha", "lead": true}},
                {"id": "m:mara", "exp": NOW + 600_000, "data": {"kind": "member", "name": "Mara", "squad": "bravo", "lead": true}},
                {"id": "m:ibis", "exp": NOW + 600_000, "data": {"kind": "member", "name": "Ibis", "squad": "bravo"}}
            ]},
        "members": {
            "Test Pilot": member(ship("RSI_Perseus", 0.87, 1.0), NOW, "RSI Perseus", "Area18"),
            "Juno": member(ship("AEGS_Gladius", 0.22, 0.0), NOW, "Aegis Gladius", "Area18"),
            "Mara": calls,
            "Ibis": member(foot(0.0, Some(("down", 9))), NOW, "", "Daymar"),
            "Orin": member(foot(0.0, Some(("dead", 75))), NOW, "", "Daymar"),
            "Pax": member(foot(64.0, None), NOW, "", "Lorville"),
            "Quill": {"frame": {"ts": NOW, "data": {"shared": ["location"]}}},
            "Sable": member(ship("ANVL_Carrack", 1.0, 1.0), EARLIER, "Anvil Carrack", "Hurston"),
            "Tamsin": {},
            "Vesper": {}
        }}),
    );
    // Who hosts comes with the next change of a member; one leaves.
    say(
        &mut b,
        json!({"op": "state", "member": "Juno", "by": "9", "kind": "session", "ts": NOW, "data": {"system": "Stanton"}}),
    );
    say(&mut b, json!({"op": "bye", "member": "Vesper"}));
    RelayTeam {
        team: b.team(at),
        help: RelayHelpKey {
            ready: true,
            left_s: None,
            place: Some("Area18".into()),
            system: Some("Stanton".into()),
            why_off: None,
        },
    }
}
