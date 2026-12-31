//! The server the player is on, for the panels on the player's own screens on this PC alone
//! (docs/plans/specs/v2-panel-designer.md, "The server you are on, on your own screens"): this
//! PC's own windows, as [`super::pc_values`], and the overlay over the game, as a relay's
//! teammates. Never on the signal bus and in no catalogue: `identity.shard` and
//! `identity.shard_id` are other values, which no panel ever gets.
//!
//! | Id | Value |
//! |---|---|
//! | `pc.shard` | the shard's short name, `USE1B · 020` |
//! | `pc.region` | the region's name, `US East` |
//! | `pc.server` | both in one line, `US East · shard 020` |
//! | `pc.region.code` | `USE1B` |
//! | `pc.shard.number` | `020`, as the game writes it |
//! | `pc.shard.id` | the whole id, as the game writes it |
//! | `pc.channel` | `LIVE`, `PTU` |
//! | `pc.server.time` | seconds on this shard: since the join, or since the game changed the shard |
//! | `pc.queue.eta` | the login queue's own estimate, seconds |
//!
//! `null`: on no server, or nothing says which. `needs_log`: "Read Game.log events" is off.
//! Mirrored by `app/src/lib/designer/serverValues.ts`. A stream, a device, the bridge, the relay,
//! the MCP server and a recording get none (`tests_plugins.rs` guards the answers and the sources).

use std::collections::BTreeMap;

use serde_json::{Value as Json, json};
use starorg_signals::Value;

use super::signals::encode;
use crate::telemetry::{Seen, ServerSeen};

pub use crate::designer::panel_overlay::SERVER_IDS;

/// `special` of a value that waits for "Read Game.log events".
const SPECIAL_NEEDS_LOG: &str = "needs_log";

/// Every id, always.
pub fn block(s: &ServerSeen) -> BTreeMap<String, Json> {
    let one = |v: &Seen| match v {
        Seen::Nothing => Json::Null,
        Seen::NeedsLog => json!({ "special": SPECIAL_NEEDS_LOG }),
        Seen::Recording => encode(&Value::NotAvailable),
        Seen::Name(n) => encode(&Value::Text(n.as_str().into())),
        Seen::Secs(s) => encode(&Value::Number(*s as f64)),
    };
    let values = [
        &s.shard,
        &s.region,
        &s.line,
        &s.code,
        &s.number,
        &s.id,
        &s.channel,
        &s.time,
        &s.queue_eta,
    ];
    let ids = SERVER_IDS.iter().map(|id| (*id).to_owned());
    ids.zip(values.map(one)).collect()
}

/// Made up, for a Preview over the game.
pub fn sample() -> BTreeMap<String, Json> {
    let name = |s: &str| Seen::Name(s.into());
    block(&ServerSeen {
        shard: name("MOCK1A \u{b7} 001"),
        region: name("Mock Region"),
        line: name("Mock Region \u{b7} shard 001"),
        code: name("MOCK1A"),
        number: name("001"),
        id: name("mock_mock1a_00000000_001"),
        channel: name("MOCK"),
        time: Seen::Secs(4_980),
        queue_eta: Seen::Secs(90),
    })
}

/// Tests: the game runs on `host` with "Read Game.log events" on, and its (made-up) log, in the
/// folder returned, says the player joined `shard`.
#[cfg(test)]
pub(crate) fn test_on_server(
    host: &crate::telemetry::TelemetryHost,
    shard: &str,
) -> (tempfile::TempDir, u64) {
    use starorg_telemetry::live::{LinkStatus, LiveEvent};
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("Game.log"), test_join(shard)).unwrap();
    let sink: crate::telemetry::Sink = std::sync::Arc::new(|_| {});
    let target = crate::contract::types::ChannelRef {
        install: "a".into(),
        channel: "LIVE".into(),
    };
    let s = host.test_live_game(target, &sink);
    assert!(host.test_forward(&sink, s, LiveEvent::Status(LinkStatus::Connected)));
    host.set_gamelog(
        Some(crate::telemetry::GameLogSource::Channel(dir.path().into())),
        false,
        false,
        false,
    );
    test_until(host, "the join", |v| matches!(v.shard, Seen::Name(_)));
    (dir, s)
}

/// Tests: a readout for every one of [`SERVER_IDS`].
#[cfg(test)]
pub(crate) fn test_parts() -> Json {
    let row =
        |(i, id): (usize, &&str)| json!({"kind": "readout", "at": [0, 2 * i, 24, 2], "signal": id});
    SERVER_IDS.iter().enumerate().map(row).collect()
}

#[cfg(test)]
fn test_join(shard: &str) -> String {
    format!(
        "<2027-01-15T08:00:00.000Z> [Notice] <Join PU> address[203.0.113.7] port[64090] shard[{shard}] locationId[7] [Login]\n"
    )
}

#[cfg(test)]
fn test_until(
    host: &crate::telemetry::TelemetryHost,
    what: &str,
    ok: impl Fn(&ServerSeen) -> bool,
) -> u64 {
    let t = std::time::Instant::now();
    loop {
        let (n, v) = host.latest_server();
        if ok(&v) {
            return n;
        }
        assert!(t.elapsed().as_secs() < 20, "timed out: {what}: {v:?}");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telemetry::TelemetryHost;
    use starorg_telemetry::frames::ClientPerf;
    use starorg_telemetry::live::{LinkStatus, LiveEvent};
    use std::io::Write;
    use std::time::Duration;

    fn name(s: &str) -> Seen {
        Seen::Name(s.into())
    }

    #[test]
    fn both_ids_always_with_a_name_or_why_there_is_none() {
        let v = block(&ServerSeen::default());
        assert_eq!(v.len(), SERVER_IDS.len());
        assert!(v.values().all(Json::is_null));
        for id in v.keys() {
            assert!(starorg_signals::SignalId::of(id).is_none(), "{id}");
        }
        let v = block(&ServerSeen {
            shard: name("USE1B \u{b7} 020"),
            region: Seen::NeedsLog,
            time: Seen::Secs(61),
            queue_eta: Seen::Recording,
            ..Default::default()
        });
        assert_eq!(v["pc.shard"], json!("USE1B \u{b7} 020"));
        assert_eq!(v["pc.region"], json!({"special": "needs_log"}));
        assert_eq!(v["pc.server.time"], json!(61.0));
        assert_eq!(v["pc.queue.eta"], json!({"special": "na"}));
        // Each under its own id.
        let s = sample();
        for (id, want) in [
            ("pc.server", json!("Mock Region \u{b7} shard 001")),
            ("pc.region.code", json!("MOCK1A")),
            ("pc.shard.number", json!("001")),
            ("pc.shard.id", json!("mock_mock1a_00000000_001")),
            ("pc.channel", json!("MOCK")),
        ] {
            assert_eq!(s[id], want, "{id}");
        }
    }

    /// The log wins, and a server change, a leave, a drop and the game closing each clear it.
    #[test]
    fn the_log_says_which_server_and_nothing_old_stays() {
        let host = TelemetryHost::default();
        let (dir, s) = test_on_server(&host, "mock_use1b_1_020");
        let sink: crate::telemetry::Sink = std::sync::Arc::new(|_| {});
        let say = |body: &str| {
            let mut f = std::fs::OpenOptions::new()
                .append(true)
                .open(dir.path().join("Game.log"))
                .unwrap();
            writeln!(f, "<2027-01-15T08:10:00.000Z> {body}").unwrap();
        };
        // The frames still name another server: never shown beside or instead of the log's.
        let mut old = super::super::pc_values::test_frame("Mock Station", "Mock Moon", 1.0);
        old.snapshot.perf = Some(ClientPerf {
            shard_id: Some("mock_apse2a_1_111".into()),
            ..Default::default()
        });
        let frame = || host.keep_for_tests(&old, Duration::ZERO, None);
        frame();
        let (n, v) = host.latest_server();
        assert_eq!(
            (v.shard, v.region, v.line, v.code, v.number, v.id, v.channel),
            (
                name("USE1B \u{b7} 020"),
                name("US East"),
                name("US East \u{b7} shard 020"),
                name("USE1B"),
                name("020"),
                name("mock_use1b_1_020"),
                name("LIVE"),
            )
        );
        assert!(matches!(v.time, Seen::Secs(_)), "{:?}", v.time);
        assert_eq!(v.queue_eta, Seen::Nothing);

        say("[Notice] <Update Shard Id> New Shard Id: mock_euw1a_2_007.");
        let m = test_until(&host, "the other server", |v| {
            v.shard == name("EUW1A \u{b7} 007") && v.region == name("EU West")
        });
        assert!(m > n, "the window sees that it changed");

        say("Loading screen for Frontend_Main : abc closed after 1.0 seconds");
        // In the menu the channel is all there is, and the queue's estimate once there is a queue.
        let menu = ServerSeen {
            channel: name("LIVE"),
            ..Default::default()
        };
        test_until(&host, "the menu", |v| *v == menu);
        frame();
        assert_eq!(host.latest_server().1, menu);
        say(
            "[Notice] <AccountLoginQueueStatus> Queue: queue name pu - position 12 - eta (seconds) 90 [Login]",
        );
        test_until(&host, "the queue", |v| v.queue_eta == Seen::Secs(90));
        assert_eq!(host.latest_server().1.shard, Seen::Nothing);

        say(test_join("mock_use1b_1_020")
            .split_once("> ")
            .unwrap()
            .1
            .trim());
        test_until(&host, "joined again", |v| {
            v.shard == name("USE1B \u{b7} 020") && v.queue_eta == Seen::Nothing
        });
        // The game closed: at once, though the log's last line is the join.
        assert!(host.test_forward(&sink, s, LiveEvent::Status(LinkStatus::GameNotRunning)));
        frame();
        assert_eq!(host.latest_server().1, ServerSeen::default());
        assert!(host.test_forward(&sink, s, LiveEvent::Status(LinkStatus::Connected)));
        assert_eq!(host.latest_server().1.shard, name("USE1B \u{b7} 020"));
        host.stop();
        assert_eq!(host.latest_server().1, ServerSeen::default());
    }

    #[test]
    fn without_the_log_the_frames_name_the_shard_and_the_region_asks_for_the_log() {
        let host = TelemetryHost::default();
        let (_dir, _) = test_on_server(&host, "mock_use1b_1_020");
        host.set_gamelog(None, false, false, false);
        // No frame: nothing says anything, and no switch is named.
        let v = host.latest_server().1;
        assert_eq!((v.shard, v.region), (Seen::Nothing, Seen::Nothing));
        let mut f = super::super::pc_values::test_frame("Mock Station", "Mock Moon", 1.0);
        host.keep_for_tests(&f, Duration::ZERO, None);
        let v = host.latest_server().1;
        assert_eq!((v.shard, v.region), (Seen::NeedsLog, Seen::NeedsLog));
        assert_eq!((v.time, v.line), (Seen::NeedsLog, Seen::NeedsLog));
        assert_eq!(v.channel, name("LIVE"), "known without the log");
        let mut named = |id: Option<&str>| {
            f.snapshot.perf = Some(ClientPerf {
                shard_id: id.map(str::to_owned),
                ..Default::default()
            });
            host.keep_for_tests(&f, Duration::ZERO, None);
            host.latest_server().1
        };
        let v = named(Some("mock_euw1a_2_007"));
        assert_eq!(
            (v.shard, v.code, v.number, v.id),
            (
                name("EUW1A \u{b7} 007"),
                name("EUW1A"),
                name("007"),
                name("mock_euw1a_2_007")
            )
        );
        for of_the_log in [v.region, v.line, v.time, v.queue_eta] {
            assert_eq!(of_the_log, Seen::NeedsLog);
        }
        assert_eq!(
            named(Some("mock_use1b_1_020")).shard,
            name("USE1B \u{b7} 020")
        );
        // An id of another shape is its id alone, never passed off as a name; none is none.
        let v = named(Some("madeupidwithoutparts"));
        assert_eq!(
            (v.shard, v.id),
            (Seen::Nothing, name("madeupidwithoutparts"))
        );
        assert_eq!(named(Some("203.0.113.7:64090")).id, Seen::NeedsLog);
        assert_eq!(named(None).shard, Seen::NeedsLog);
        named(Some("mock_use1b_1_020"));
        host.keep_for_tests(&f, Duration::from_secs(10), None);
        let stale = host.latest_server().1;
        assert_eq!((stale.shard, stale.id), (Seen::Nothing, Seen::Nothing));
        host.stop();
    }
}
