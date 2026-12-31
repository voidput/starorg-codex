//! Live telemetry on the real backend (experimental) against a synthetic fake install: the
//! 5.0 gate, the `[experimental]` switches in `config.toml`, the `USER.cfg` lines written and
//! taken out again, and a stream that finds no game on a closed loopback port. The schema is
//! the synthetic one (`starorg_telemetry::mock`), put in the cache folder as if it had been
//! read from the exe; no CIG file and no real game are involved.

use starorg_codex_app::contract::Backend;
use starorg_codex_app::contract::real::{DialogSlot, RealBackend, RealConfig, SourceFactory};
use starorg_codex_app::contract::telemetry::*;
use starorg_codex_app::contract::types::*;
use starorg_core::appdirs::AppDirs;
use starorg_core::apply::Ctx;
use starorg_core::discovery::{DiscoveryEnv, DiscoveryRequest};
use starorg_core::source::GameSource;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

struct NoSource;
impl SourceFactory for NoSource {
    fn source(&self, _: &AppDirs) -> Result<Box<dyn GameSource>, String> {
        Err("no extraction in these tests".into())
    }
}

struct Fake {
    _t: tempfile::TempDir,
    lib: PathBuf,
    dirs: AppDirs,
    backend: RealBackend,
}

const PTU_CHANGE: u64 = 13189690;
const CFG: &str = "g_language = english\r\nr_width = 2560\r\n";

type FakeChannel = (&'static str, &'static str, u64, &'static str);
const LIVE_4_10: FakeChannel = ("LIVE", "sc-alpha-4.10.0", 13165946, "4.10.200.58746");
const PTU_5_0: FakeChannel = ("PTU", "sc-alpha-5.0.0-ptu", PTU_CHANGE, "5.0.0.1");

fn fake() -> Fake {
    fake_with(&[LIVE_4_10, PTU_5_0])
}

/// Never dial a real game that may be listening on this PC (2942 to 2945, 50051): the fixed
/// candidates become closed ports of our own.
fn hermetic_ports() {
    let closed: Vec<u16> = (0..5)
        .map(|_| {
            std::net::TcpListener::bind("127.0.0.1:0")
                .unwrap()
                .local_addr()
                .unwrap()
                .port()
        })
        .collect();
    starorg_core::telemetry::discover::test_set_fixed_ports(Some(closed));
}

fn fake_with(channels: &[FakeChannel]) -> Fake {
    hermetic_ports();
    let t = tempfile::tempdir().unwrap();
    let base = std::fs::canonicalize(t.path()).unwrap();
    let lib = base.join("games/StarCitizen");
    for &(ch, branch, change, version) in channels {
        let d = lib.join(ch);
        std::fs::create_dir_all(d.join("Data")).unwrap();
        std::fs::write(d.join("Data.p4k"), b"fake archive").unwrap();
        std::fs::write(
            d.join("build_manifest.id"),
            format!(
                r#"{{"Data":{{"Branch":"{branch}","RequestedP4ChangeNum":"{change}","Version":"{version}"}}}}"#
            ),
        )
        .unwrap();
        std::fs::write(d.join("USER.cfg"), CFG).unwrap();
    }
    let dirs = AppDirs::under(&base.join("app"));
    let backend = RealBackend::new(RealConfig {
        ctx: Ctx::new(dirs.clone(), "0.0.0-test", "test"),
        discovery: DiscoveryRequest {
            game_dir: Some(lib.clone()),
            prefix: None,
        },
        env: DiscoveryEnv::from_process(),
        source: Arc::new(NoSource),
        dialogs: DialogSlot::default(),
    });
    Fake {
        _t: t,
        lib,
        dirs,
        backend,
    }
}

impl Fake {
    fn r(&self, ch: &str) -> ChannelRef {
        ChannelRef {
            install: self.backend.overview().unwrap().installs[0].id.clone(),
            channel: ch.into(),
        }
    }

    fn configure(
        &self,
        ch: Option<&str>,
        s: TelemetrySettings,
    ) -> CmdResult<TelemetryConfigureResult> {
        self.backend.telemetry_configure(TelemetryConfigureRequest {
            target: ch.map(|c| self.r(c)),
            settings: s,
            replace_other: false,
        })
    }

    fn cfg(&self, ch: &str) -> String {
        std::fs::read_to_string(self.lib.join(ch).join("USER.cfg")).unwrap()
    }
}

fn on(port: u16, triggers: bool) -> TelemetrySettings {
    TelemetrySettings {
        enabled: true,
        port,
        triggers,
        record: false,
        gamelog: false,
        people: false,
        sessions: false,
        missions: false,
    }
}

fn off() -> TelemetrySettings {
    TelemetrySettings {
        enabled: false,
        ..on(2942, false)
    }
}

#[test]
fn offered_for_the_5_0_channel_only_and_off_by_default() {
    let f = fake();
    let s = f.backend.telemetry_status().unwrap();
    assert!(!s.settings.enabled);
    assert_eq!(s.settings.port, 2942);
    assert!(!s.mock);
    let ch = |n: &str| s.channels.iter().find(|c| c.channel == n).unwrap().clone();
    assert!(ch("PTU").offered);
    assert!(!ch("LIVE").offered);
    assert!(ch("LIVE").reason.unwrap().contains("4.10.0"));
    assert_eq!(ch("PTU").telemetry_line.state, CvarState::Missing);
    assert!(!ch("PTU").exe_found);
    // Looking writes nothing.
    assert!(!f.dirs.config_toml().exists());
}

#[test]
fn switching_on_writes_config_and_user_cfg_and_off_takes_them_out() {
    let f = fake();
    let e = f.configure(Some("LIVE"), on(2942, false)).unwrap_err();
    assert_eq!(e.code, ErrorCode::Invalid);
    assert!(!f.dirs.config_toml().exists(), "nothing saved for LIVE");
    assert_eq!(f.cfg("LIVE"), CFG);

    let r = f.configure(Some("PTU"), on(50123, false)).unwrap();
    assert_eq!(
        r.telemetry_line.as_ref().unwrap().outcome,
        LineOutcome::Written
    );
    assert_eq!(
        r.triggers_line.as_ref().unwrap().outcome,
        LineOutcome::NotOurs
    );
    assert_eq!(
        r.displayinfo_line.as_ref().unwrap().outcome,
        LineOutcome::Written
    );
    let cfg = f.cfg("PTU");
    assert!(cfg.starts_with(CFG), "other lines stay: {cfg:?}");
    assert!(cfg.contains("server.game.telemetry.enabled = 1"));
    assert!(cfg.contains("server.game.telemetry.debug.displayinfo = 1\r\n"));
    assert!(!cfg.contains("trigger.actions"));
    let ptu = |s: &TelemetryStatus| {
        s.channels
            .iter()
            .find(|c| c.channel == "PTU")
            .unwrap()
            .clone()
    };
    assert_eq!(ptu(&r.status).displayinfo_line.state, CvarState::Set);
    let toml = std::fs::read_to_string(f.dirs.config_toml()).unwrap();
    assert!(
        toml.contains("[experimental]") && toml.contains("telemetry_port = 50123"),
        "{toml}"
    );
    // Not streaming: the game's default address; the stored port is one dial candidate.
    assert_eq!(r.status.endpoint, "127.0.0.1:2942");
    assert!(
        r.status.env_help.contains("GRPC_CLIENT_SERVER_PORT 2942")
            || r.status.env_help.contains("GRPC_CLIENT_SERVER_PORT=2942")
    );

    let r = f.configure(Some("PTU"), on(50123, true)).unwrap();
    assert_eq!(r.triggers_line.unwrap().outcome, LineOutcome::Written);
    assert!(
        f.cfg("PTU")
            .contains("server.game.telemetry.trigger.actions.enabled = 1")
    );

    let r = f.configure(None, off()).unwrap();
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    assert_eq!(f.cfg("PTU"), CFG, "all three lines taken out again");
    assert!(!f.backend.telemetry_status().unwrap().settings.enabled);
}

/// Telemetry already on from a build without the displayinfo line: the status shows it
/// missing, and the next configure under the same switch (any save in Settings) adds it
/// without a switch off and on. The user's own `= 0` is never replaced, not even with
/// "Replace". A passphrase line in USER.cfg never shows in a status or result.
#[test]
fn the_displayinfo_line_is_added_to_an_existing_setup_and_never_over_the_users_value() {
    let f = fake();
    // The state an older build left: the two older lines and their ledgers, no displayinfo
    // line and no ledger for it.
    use starorg_core::usercfg::{self, TELEMETRY_DISPLAYINFO};
    f.configure(Some("PTU"), on(50051, true)).unwrap();
    let real = usercfg::locate(&f.lib.join("PTU")).unwrap().real;
    usercfg::delete_ledger_for(&f.dirs, &real, &TELEMETRY_DISPLAYINFO).unwrap();
    let older = f
        .cfg("PTU")
        .replace(&format!("{}\r\n", TELEMETRY_DISPLAYINFO.line), "");
    std::fs::write(f.lib.join("PTU/USER.cfg"), &older).unwrap();
    let ptu = |s: &TelemetryStatus| {
        s.channels
            .iter()
            .find(|c| c.channel == "PTU")
            .unwrap()
            .clone()
    };
    let st = f.backend.telemetry_status().unwrap();
    assert_eq!(ptu(&st).telemetry_line.state, CvarState::Set);
    assert_eq!(ptu(&st).displayinfo_line.state, CvarState::Missing);
    let r = f.configure(Some("PTU"), on(50051, true)).unwrap();
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    assert_eq!(r.telemetry_line.unwrap().outcome, LineOutcome::AlreadySet);
    assert_eq!(r.triggers_line.unwrap().outcome, LineOutcome::AlreadySet);
    assert_eq!(r.displayinfo_line.unwrap().outcome, LineOutcome::Written);
    assert_eq!(ptu(&r.status).displayinfo_line.state, CvarState::Set);
    // Game actions off: displayinfo stays.
    f.configure(Some("PTU"), on(50051, false)).unwrap();
    assert!(f.cfg("PTU").contains("debug.displayinfo = 1"));
    f.configure(None, off()).unwrap();
    assert_eq!(f.cfg("PTU"), CFG);

    // The user's own value, and a passphrase line (synthetic).
    let theirs = format!(
        "{CFG}server.game.telemetry.debug.displayinfo = 0\r\nserver.game.telemetry.passphrase = synthetic-not-a-secret\r\n"
    );
    std::fs::write(f.lib.join("PTU/USER.cfg"), &theirs).unwrap();
    for replace in [false, true] {
        let r = f
            .backend
            .telemetry_configure(TelemetryConfigureRequest {
                target: Some(f.r("PTU")),
                settings: on(50051, false),
                replace_other: replace,
            })
            .unwrap();
        let d = r.displayinfo_line.clone().unwrap();
        assert_eq!(d.outcome, LineOutcome::NeedsDecision);
        assert_eq!(d.value.as_deref(), Some("0"));
        let l = ptu(&r.status).displayinfo_line;
        assert_eq!((l.state, l.value.as_deref()), (CvarState::Other, Some("0")));
        let json = serde_json::to_string(&r).unwrap();
        assert!(!json.contains("synthetic-not-a-secret"), "{json}");
    }
    assert!(f.cfg("PTU").contains("debug.displayinfo = 0\r\n"));
    assert!(!f.cfg("PTU").contains("debug.displayinfo = 1"));
    f.configure(None, off()).unwrap();
    assert_eq!(f.cfg("PTU"), theirs, "their lines stay as they were");
}

#[test]
fn an_explicit_other_value_is_replaced_only_after_asking() {
    let f = fake();
    std::fs::write(
        f.lib.join("PTU/USER.cfg"),
        format!("{CFG}server.game.telemetry.enabled = 0\r\n"),
    )
    .unwrap();
    let r = f.configure(Some("PTU"), on(2942, false)).unwrap();
    let l = r.telemetry_line.unwrap();
    assert_eq!(l.outcome, LineOutcome::NeedsDecision);
    assert_eq!(l.value.as_deref(), Some("0"));
    assert!(f.cfg("PTU").contains("enabled = 0"));
    let r = f
        .backend
        .telemetry_configure(TelemetryConfigureRequest {
            target: Some(f.r("PTU")),
            settings: on(2942, false),
            replace_other: true,
        })
        .unwrap();
    assert_eq!(r.telemetry_line.unwrap().outcome, LineOutcome::Written);
    assert!(f.cfg("PTU").contains("server.game.telemetry.enabled = 1"));
    f.configure(None, off()).unwrap();
    assert!(
        f.cfg("PTU").contains("server.game.telemetry.enabled = 0"),
        "the user's line is back"
    );
}

#[test]
fn the_lines_follow_the_target_channel_and_triggers_off_takes_them_out_everywhere() {
    // LIVE and PTU both on 5.0: the lines are only ever in the target's USER.cfg.
    let f = fake_with(&[("LIVE", "sc-alpha-5.0.0", 13165946, "5.0.0.2"), PTU_5_0]);
    f.configure(Some("PTU"), on(2942, true)).unwrap();
    assert!(f.cfg("PTU").contains("trigger.actions.enabled = 1"));

    // Another channel, game actions off: PTU keeps neither line.
    let r = f.configure(Some("LIVE"), on(2942, false)).unwrap();
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    assert_eq!(f.cfg("PTU"), CFG, "both lines left PTU");
    let live = f.cfg("LIVE");
    assert!(live.contains("server.game.telemetry.enabled = 1"));
    assert!(!live.contains("trigger.actions"), "{live:?}");

    // Game actions on for LIVE, then back to PTU with them still on: LIVE is clean.
    f.configure(Some("LIVE"), on(2942, true)).unwrap();
    f.configure(Some("PTU"), on(2942, true)).unwrap();
    assert_eq!(f.cfg("LIVE"), CFG);
    assert!(f.cfg("PTU").contains("trigger.actions.enabled = 1"));

    // Off with no target named: every channel clean.
    f.configure(None, off()).unwrap();
    assert_eq!(f.cfg("PTU"), CFG);
    assert_eq!(f.cfg("LIVE"), CFG);
}

#[test]
fn a_user_cfg_that_cannot_be_changed_leaves_the_switches_as_they_were() {
    let f = fake();
    // Larger than the 1 MiB the app edits.
    let pad = "; padding\r\n".repeat(120_000);
    let big = format!("{CFG}{pad}");
    std::fs::write(f.lib.join("PTU/USER.cfg"), &big).unwrap();
    let e = f.configure(Some("PTU"), on(2942, true)).unwrap_err();
    assert_eq!(e.code, ErrorCode::Busy);
    assert!(e.message.contains("USER.cfg not changed"), "{}", e.message);
    assert!(
        !f.backend.telemetry_status().unwrap().settings.enabled,
        "the switch stays off"
    );
    assert_eq!(f.cfg("PTU"), big);

    // On already, then game actions refused: telemetry stays on, game actions stay off.
    std::fs::write(f.lib.join("PTU/USER.cfg"), CFG).unwrap();
    f.configure(Some("PTU"), on(2942, false)).unwrap();
    let grown = format!("{}{pad}", f.cfg("PTU"));
    std::fs::write(f.lib.join("PTU/USER.cfg"), &grown).unwrap();
    assert!(f.configure(Some("PTU"), on(2942, true)).is_err());
    let s = f.backend.telemetry_status().unwrap().settings;
    assert!(s.enabled && !s.triggers, "{s:?}");
    assert_eq!(f.cfg("PTU"), grown);
}

fn sink() -> (Sink, mpsc::Receiver<TelemetryEvent>) {
    let (tx, rx) = mpsc::channel();
    let tx = Mutex::new(tx);
    let s: Sink = Arc::new(move |ev| {
        let _ = tx.lock().unwrap().send(ev);
    });
    (s, rx)
}

fn state(ev: &TelemetryEvent) -> Option<String> {
    ev.status.as_ref().map(|s| {
        serde_json::to_value(s).unwrap()["state"]
            .as_str()
            .unwrap()
            .to_string()
    })
}

#[test]
fn without_an_exe_or_a_cached_schema_the_stream_says_no_schema() {
    let f = fake();
    let (s, rx) = sink();
    assert_eq!(
        f.backend
            .telemetry_start(f.r("PTU"), s.clone())
            .unwrap_err()
            .code,
        ErrorCode::Invalid,
        "off by default"
    );
    f.configure(Some("PTU"), on(2942, false)).unwrap();
    let st = f.backend.telemetry_start(f.r("PTU"), s).unwrap();
    assert_eq!(
        serde_json::to_value(&st.link).unwrap()["state"],
        serde_json::json!("no_schema")
    );
    let ev = rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(state(&ev).as_deref(), Some("no_schema"));
    f.backend.telemetry_stop().unwrap();
}

#[test]
fn a_cached_schema_streams_loopback_and_reports_the_game_not_running() {
    let f = fake();
    // A closed port on 127.0.0.1: nothing listens there.
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    f.configure(Some("PTU"), on(port, false)).unwrap();
    // The synthetic schema in the cache, as a first start would have left it.
    let dir = starorg_core::storage::telemetry_dir(&f.dirs);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join(format!("sc-alpha-5.0.0-ptu-{PTU_CHANGE}.fds")),
        starorg_telemetry::mock::schema().to_set_bytes(),
    )
    .unwrap();
    let (s, rx) = sink();
    let st = f.backend.telemetry_start(f.r("PTU"), s).unwrap();
    assert_eq!(st.streaming, Some(f.r("PTU")));
    let schema = st.schema.unwrap();
    assert_eq!(schema.origin, "cache");
    assert_eq!(schema.key, format!("sc-alpha-5.0.0-ptu-{PTU_CHANGE}"));
    let mut seen = Vec::new();
    while seen.len() < 2 {
        let ev = rx.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_eq!(ev.session, st.session);
        seen.extend(state(&ev));
    }
    assert_eq!(seen, ["connecting", "game_not_running"]);
    // Settings > Storage counts the schema.
    let storage = f.backend.storage_measure().unwrap();
    let area = storage
        .areas
        .iter()
        .find(|a| a.id == StorageAreaId::Telemetry)
        .unwrap();
    assert!(area.bytes > 0 && area.in_cache);
    // Triggers stay refused while their switch is off; the actions list is empty without a game.
    let r = f
        .backend
        .telemetry_trigger(TelemetryTriggerRequest {
            action: "v_lights".into(),
            hold_ms: None,
            confirmed: true,
        })
        .unwrap();
    assert_eq!(r.refused.unwrap().reason, "disabled");
    let a = f.backend.telemetry_actions().unwrap();
    assert!(a.actions.is_empty());
    assert!(a.error.is_some(), "the game did not answer");
    // Switching off stops the stream.
    let r = f.configure(None, off()).unwrap();
    assert_eq!(r.status.streaming, None);
}

#[test]
fn recordings_are_listed_replayed_deleted_and_counted_by_storage() {
    let f = fake();
    f.configure(Some("PTU"), on(2942, false)).unwrap();
    // "Record sessions": its own switch, saved in config.toml, off by default.
    assert!(!f.backend.telemetry_status().unwrap().settings.record);
    let st = f
        .backend
        .telemetry_record(TelemetryRecordRequest { on: true })
        .unwrap();
    assert!(st.settings.record);
    let toml = std::fs::read_to_string(f.dirs.config_toml()).unwrap();
    assert!(toml.contains("telemetry_record = true"), "{toml}");
    // A synthetic recording, as a stream would have written it.
    let dir = starorg_core::storage::telemetry_recordings_dir(&f.dirs);
    let schema = starorg_telemetry::mock::schema();
    let caps = starorg_telemetry::record::Caps {
        interval: Duration::ZERO,
        ..Default::default()
    };
    let t0 = 1_795_437_296_000u64;
    let mut r = starorg_telemetry::record::Recorder::create(&dir, "PTU", "mock", t0, caps).unwrap();
    for i in 0..20u64 {
        let raw = starorg_telemetry::json::to_json(&starorg_telemetry::mock::frame(
            &schema,
            i as f64 / 4.0,
            &starorg_telemetry::mock::MockState::default(),
        ));
        assert!(r.frame(t0 + i * 250, &raw));
    }
    let name = r.finish().unwrap();
    std::fs::write(dir.join("notes.txt"), "not ours").unwrap();
    let list = f.backend.telemetry_recordings().unwrap();
    assert_eq!(list.items.len(), 1, "only our files");
    assert_eq!(list.items[0].name, name);
    assert_eq!(list.items[0].duration_ms, Some(4750));
    assert_eq!(list.max_files, 20);
    // Settings > Storage: its own area, outside the cache and its cap.
    let storage = f.backend.storage_measure().unwrap();
    let area = storage
        .areas
        .iter()
        .find(|a| a.id == StorageAreaId::TelemetryRecordings)
        .unwrap();
    assert_eq!(area.files, 2, "the folder as a whole");
    assert!(area.bytes >= list.items[0].bytes && !area.in_cache);
    // Replayed into the screen.
    let (s, rx) = sink();
    let st = f
        .backend
        .telemetry_replay_start(TelemetryRecordingRef { name: name.clone() }, s)
        .unwrap();
    assert!(st.streaming.is_none());
    assert_eq!(st.replay.as_ref().unwrap().duration_ms, 4750);
    let ev = rx.recv_timeout(Duration::from_secs(5)).unwrap();
    let frame = ev.frame.expect("a frame");
    assert_eq!(frame.received_ms, t0);
    assert!(frame.snapshot.ship.is_some());
    let e = f
        .backend
        .telemetry_recording_delete(TelemetryRecordingRef { name: name.clone() })
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::Busy, "playing");
    let bad = f
        .backend
        .telemetry_replay_start(
            TelemetryRecordingRef {
                name: "../config.jsonl".into(),
            },
            sink().0,
        )
        .unwrap_err();
    assert_eq!(bad.code, ErrorCode::Invalid);
    f.backend.telemetry_stop().unwrap();
    let list = f
        .backend
        .telemetry_recording_delete(TelemetryRecordingRef { name })
        .unwrap();
    assert!(list.items.is_empty());
    assert!(dir.join("notes.txt").is_file());
}

/// A stream does not load the build's game data for its shields: only a frame with shield faces has
/// them read, and the countdown then uses the ship's own shield.
#[test]
fn the_ships_shield_is_read_from_the_cache_when_a_frame_has_shield_faces() {
    use starorg_core::cache::{self, KeyInputs};
    use starorg_core::model::GameData;
    use starorg_core::source::{Loaded, Origin};
    use starorg_signals::{SignalId, Sources, Value};
    let f = fake();
    f.configure(Some("PTU"), on(2942, false)).unwrap();
    let install = f.r("PTU").install;
    let channel = starorg_core::discovery::Channel::read(&f.lib.join("PTU")).unwrap();
    let inputs = KeyInputs::local(&channel.fingerprint().unwrap(), "test");
    let entry = f.dirs.channel_cache(&install, "PTU");
    let min_keys = Ctx::new(f.dirs.clone(), "0.0.0-test", "test").min_stock_keys;
    let store = || {
        let mut stock = b"\xEF\xBB\xBF".to_vec();
        for i in 0..min_keys + 10 {
            stock.extend_from_slice(format!("filler_key_{i}=Filler {i}\r\n").as_bytes());
        }
        let game_data = GameData {
            components: vec![
                serde_json::from_value(serde_json::json!({
                    "recordName": "EntityClassDefinition.TEST_Shield", "category": "shields", "size": 1,
                    "stats": {"DamagedRegenDelay": 6.0, "DownedRegenDelay": 12.0}}))
                .unwrap(),
            ],
            ships: vec![
                serde_json::from_value(serde_json::json!({
                    "recordName": "EntityClassDefinition.TEST_Ship",
                    "loadout": {"shields": [{"item": "TEST_Shield"}]}}))
                .unwrap(),
            ],
            ..GameData::default()
        };
        let loaded = Loaded {
            base_ini: stock,
            game_data,
            keyrefs: None,
            origin: Origin::LocalExtraction {
                starbreaker_commit: "test".into(),
            },
            warnings: Vec::new(),
        };
        cache::store(&entry, &inputs, &loaded, min_keys).unwrap();
    };
    let record = |t0: u64, faces: &dyn Fn(u64) -> Vec<f64>| {
        let dir = starorg_core::storage::telemetry_recordings_dir(&f.dirs);
        let caps = starorg_telemetry::record::Caps {
            interval: Duration::ZERO,
            ..Default::default()
        };
        let mut r =
            starorg_telemetry::record::Recorder::create(&dir, "PTU", "mock", t0, caps).unwrap();
        for i in 0..60u64 {
            let faces = faces(i);
            let hit = if i == 20 { "MAJOR_FLASHING" } else { "NOMINAL" };
            assert!(r.frame(
                t0 + i * 100,
                &serde_json::json!({"vehicle": {"state": {
                    "name": "Test", "class_name": "TEST_Ship",
                    "shields": {"level": 0.9, "faces": faces},
                    "power": {"shield_generators": true, "shield_emitters": true},
                    "annunciators": {"hit": format!("ANNUNCIATOR_STATE_{hit}")}}}}),
            ));
        }
        r.finish().unwrap()
    };
    let play = |name: String| {
        let (s, rx) = sink();
        f.backend
            .telemetry_replay_start(TelemetryRecordingRef { name }, s)
            .unwrap();
        rx
    };

    // No faces: a broken entry, which a read would throw away, stays as it is.
    store();
    let broken = entry.join(inputs.key()).join("meta.json");
    let good = std::fs::read(&broken).unwrap();
    std::fs::write(&broken, "{").unwrap();
    let rx = play(record(1_795_437_296_000, &|_| Vec::new()));
    for _ in 0..5 {
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
    }
    f.backend.telemetry_stop().unwrap();
    assert!(broken.is_file(), "the game data was read");
    std::fs::write(&broken, good).unwrap();

    // With faces: 6 s after a hit, by the cached build's shield.
    let _rx = play(record(1_795_437_396_000, &|i| {
        vec![if i < 20 { 1.0 } else { 0.6 }, 1.0]
    }));
    let left = || {
        f.backend
            .telemetry_host()
            .signal_bus()
            .latest(
                SignalId::of("ship.face1.recharge_in").unwrap(),
                Sources::ALL,
            )
            .value
    };
    let mut seen = Vec::new();
    for _ in 0..1_000 {
        if let Value::Number(n) = left() {
            seen.push(n);
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(
        seen.first().is_some_and(|n| (3.0..=6.0).contains(n)),
        "{seen:?}"
    );
    f.backend.telemetry_stop().unwrap();
}

/// The next Game.log view that passes `ok`, within 10 s.
fn gamelog_until(
    rx: &mpsc::Receiver<TelemetryEvent>,
    ok: impl Fn(&GameLogView) -> bool,
) -> Box<GameLogView> {
    let end = std::time::Instant::now() + Duration::from_secs(10);
    loop {
        let left = end.saturating_duration_since(std::time::Instant::now());
        let ev = rx.recv_timeout(left).expect("a Game.log view in time");
        if let Some(g) = ev.gamelog
            && ok(&g)
        {
            return g;
        }
    }
}

#[test]
fn game_log_events_follow_the_channel_log_and_handles_stay_out_of_activity_and_diagnostics() {
    let f = fake();
    // Synthetic lines only. The own handle is "StarCitizen", a word the fake install's path
    // holds, so the diagnostics text shows whether held handles are replaced.
    let note = "[Notice] <SHUDEvent_OnNotification> Added notification \"";
    let tail = ": \" [1] to queue. New queue size: 1";
    let log = f.lib.join("PTU").join("Game.log");
    std::fs::write(
        &log,
        format!(
            "Log started on Mon Nov 23 10:00:00 2026\r\n\
             <2026-11-23T10:00:01.000Z> [Notice] <Legacy login response> [CIG-net] User Login Success - Handle[StarCitizen] - Time[1]\r\n\
             <2026-11-23T10:00:02.000Z> [Notice] <Join PU> address[203.0.113.9] port[64000] shard[ptu_use1b_1_020] locationId[1]\r\n\
             <2026-11-23T10:00:03.000Z> {note}New Member Joined\r\n\
             <2026-11-23T10:00:03.000Z> TestPilot_B has joined the party.{tail}\r\n"
        ),
    )
    .unwrap();
    let mut s = on(2942, false);
    s.gamelog = true;
    s.people = true;
    f.configure(Some("PTU"), s).unwrap();
    let (sink, rx) = sink();
    // No exe and no cached schema: the stream says no_schema, Game.log is read anyway.
    let st = f.backend.telemetry_start(f.r("PTU"), sink).unwrap();
    assert_eq!(
        serde_json::to_value(&st.link).unwrap()["state"],
        serde_json::json!("no_schema")
    );
    let g = gamelog_until(&rx, |g| {
        g.people.as_ref().is_some_and(|p| p.counts.total == 1)
    });
    assert!(g.found && g.source == "game_log");
    assert_eq!(g.session.shard.as_deref(), Some("ptu_use1b_1_020"));
    let p = g.people.unwrap();
    assert_eq!(p.people[0].name, "TestPilot_B");
    assert_eq!(p.self_name.as_deref(), Some("StarCitizen"));
    assert!(
        !serde_json::to_string(&g.events)
            .unwrap()
            .contains("TestPilot")
    );
    assert!(
        !serde_json::to_string(&g.session)
            .unwrap()
            .contains("203.0.113.9")
    );

    // Lines added later are read (only the new bytes); the handle is closed at once.
    let mut fh = std::fs::OpenOptions::new().append(true).open(&log).unwrap();
    std::io::Write::write_all(
        &mut fh,
        b"<2026-11-23T10:00:09.000Z> [Notice] <SHUDEvent_OnNotification> Added notification \"Entering Armistice Zone - Combat Prohibited: \" [2] to queue.\r\n",
    )
    .unwrap();
    drop(fh);
    let g = gamelog_until(&rx, |g| g.signals.armistice);
    assert_eq!(g.signals.zone.as_ref().unwrap().kind, "armistice");

    // No handle in the Activity log; the diagnostics text replaces every one held.
    let activity = f.backend.activity(500).unwrap();
    assert!(
        activity
            .iter()
            .all(|e| !e.message.contains("TestPilot") && !e.message.contains("Handle[")),
        "{activity:?}"
    );
    let d = f.backend.export_diagnostics().unwrap();
    assert!(!d.text.contains("StarCitizen"), "{}", d.text);
    assert!(d.text.contains("<handle>"), "{}", d.text);

    // Clear forgets everyone; People off drops the roster; off stops the reader.
    let v = f.backend.telemetry_people_clear().unwrap().unwrap();
    assert!(v.people.unwrap().people.is_empty());
    s.people = false;
    f.configure(Some("PTU"), s).unwrap();
    let g = gamelog_until(&rx, |g| g.people.is_none());
    assert!(g.found);
    assert!(
        f.backend
            .telemetry_gamelog()
            .unwrap()
            .unwrap()
            .people
            .is_none()
    );
    f.backend.telemetry_stop().unwrap();
    assert_eq!(f.backend.telemetry_gamelog().unwrap(), None);
    let d = f.backend.export_diagnostics().unwrap();
    assert!(
        d.text.contains("StarCitizen"),
        "nothing held any more, nothing replaced"
    );
}

#[test]
fn shard_stints_from_game_log_and_its_backups_go_to_the_history_file_once() {
    let f = fake();
    let ch = f.lib.join("PTU");
    let header = "Log started on Mon Nov 23 09:00:00 2026\r\nFileVersion: 9.9.0.1\r\nExecutable: C:\\Games\\StarCitizen\\PTU\\Bin64\\StarCitizen.exe\r\n";
    let join = |ts: &str, shard: &str| {
        format!(
            "<{ts}> [Notice] <Join PU> address[203.0.113.9] port[64000] shard[{shard}] locationId[1]\r\n"
        )
    };
    // An older log in logbackups: one stint that dropped.
    std::fs::create_dir_all(ch.join("logbackups")).unwrap();
    std::fs::write(
        ch.join("logbackups").join("Game Build(1) 23 Nov 26 (09 00 00).log"),
        format!(
            "{header}{}<2026-11-23T09:20:00.000Z> [Notice] <Channel Disconnected> cause=3 reason=\"Remote Disconnect - player inactive\" gamerules=\"SC_Default\" remoteAddr=203.0.113.9:64000 nickname=\"TestPilot_Self\" uptime_secs=1195.0\r\n",
            join("2026-11-23T09:00:05.000Z", "ptu_use1b_1_020")
        ),
    )
    .unwrap();
    // The live Game.log: a stint that ended at the menu.
    std::fs::write(
        ch.join("Game.log"),
        format!(
            "{}{}<2026-11-23T10:30:00.000Z> Loading screen for Frontend_Main : x closed after 3.0 seconds\r\n",
            header.replace("09:00:00", "10:00:00"),
            join("2026-11-23T10:00:05.000Z", "ptu_euw1a_1_007")
        ),
    )
    .unwrap();
    let dir = starorg_core::storage::telemetry_sessions_dir(&f.dirs);
    // Game.log events alone: the Events panel, but no history written and no backup read.
    let mut s = on(2942, false);
    s.gamelog = true;
    f.configure(Some("PTU"), s).unwrap();
    let (s0, rx0) = sink();
    f.backend.telemetry_start(f.r("PTU"), s0).unwrap();
    let g = gamelog_until(&rx0, |g| g.found);
    assert_eq!(g.sessions_rev, 0);
    std::thread::sleep(Duration::from_millis(1000));
    let v = f.backend.telemetry_sessions().unwrap();
    assert!(v.items.is_empty() && v.backfill_pending == 0, "{v:?}");
    assert!(!dir.join("history.json").exists());
    f.backend.telemetry_stop().unwrap();
    // Nor the long-term totals beside it (package D): they follow the same switch.
    assert!(!dir.join("usage.json").exists());
    let u = f.backend.telemetry_usage().unwrap();
    assert_eq!(u.usage.launches, 0);
    assert!(u.path.as_deref().is_some_and(|p| p.ends_with("usage.json")));
    // "Shard history", its own switch.
    s.sessions = true;
    f.configure(Some("PTU"), s).unwrap();
    let (s1, _rx) = sink();
    f.backend.telemetry_start(f.r("PTU"), s1).unwrap();
    let end = std::time::Instant::now() + Duration::from_secs(10);
    let v = loop {
        let v = f.backend.telemetry_sessions().unwrap();
        if v.items.len() >= 2 && v.backfill_pending == 0 {
            break v;
        }
        assert!(std::time::Instant::now() < end, "{v:?}");
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(v.items.len(), 2);
    assert_eq!(v.items[0].shard, "ptu_euw1a_1_007", "newest first");
    assert_eq!(v.items[0].left_reason, Some(LeftReason::Leave));
    assert_eq!(v.items[1].left_reason, Some(LeftReason::Dropped));
    assert!(v.items[1].dropped);
    let text = std::fs::read_to_string(dir.join("history.json")).unwrap();
    for bad in ["203.0.113", "64000", "TestPilot", "inactive"] {
        assert!(!text.contains(bad), "{bad} in {text}");
    }
    // Read again (Game.log from its start, the backup already marked): nothing new.
    f.backend.telemetry_stop().unwrap();
    let (s2, _rx2) = sink();
    f.backend.telemetry_start(f.r("PTU"), s2).unwrap();
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(f.backend.telemetry_sessions().unwrap().items.len(), 2);
    f.backend.telemetry_stop().unwrap();
    // Settings > Storage: its own area, outside the cache; Clear empties it.
    let area = |f: &Fake| {
        f.backend
            .storage_measure()
            .unwrap()
            .areas
            .into_iter()
            .find(|a| a.id == StorageAreaId::TelemetrySessions)
            .unwrap()
    };
    let a = area(&f);
    assert!(a.bytes > 0 && !a.in_cache, "{a:?}");
    assert!(
        f.backend
            .telemetry_sessions_clear()
            .unwrap()
            .items
            .is_empty()
    );
    assert!(area(&f).bytes < a.bytes);
    assert!(f.backend.telemetry_sessions().unwrap().items.is_empty());
    // The same Clear empties the totals and writes when they count from.
    let u = f.backend.telemetry_usage().unwrap();
    assert!(
        u.usage.ships.is_empty() && u.usage.since_ms.is_some(),
        "{u:?}"
    );
    let text = std::fs::read_to_string(dir.join("usage.json")).unwrap();
    for bad in ["203.0.113", "ptu_euw1a", "TestPilot"] {
        assert!(!text.contains(bad), "{bad} in {text}");
    }
    // And stays cleared: the reader starts again and folds the same Game.log from its start,
    // and the backup shows up again under another name (as the live log does once rotated).
    std::fs::copy(
        ch.join("Game.log"),
        ch.join("logbackups")
            .join("Game Build(1) 23 Nov 26 (10 00 00).log"),
    )
    .unwrap();
    let (s3, rx3) = sink();
    f.backend.telemetry_start(f.r("PTU"), s3).unwrap();
    let _ = gamelog_until(&rx3, |g| g.found);
    // At least 1.5 s (three polls: the backup copy is read in by then), and until no backup
    // is left to read.
    let t = std::time::Instant::now();
    while f.backend.telemetry_sessions().unwrap().backfill_pending > 0
        || t.elapsed() < Duration::from_millis(1500)
    {
        assert!(t.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(100));
    }
    let v = f.backend.telemetry_sessions().unwrap();
    assert!(v.items.is_empty(), "cleared rows came back: {v:?}");
    f.backend.telemetry_stop().unwrap();
}

#[test]
fn mission_runs_from_game_log_and_its_backups_go_to_the_run_history_once_and_a_clear_holds() {
    let f = fake();
    let ch = f.lib.join("PTU");
    let header = "Log started on Mon Nov 23 09:00:00 2026\r\n";
    let join = |ts: &str| {
        format!(
            "<{ts}> [Notice] <Join PU> address[203.0.113.9] port[64000] shard[ptu_use1b_1_020] locationId[1]\r\n"
        )
    };
    // Synthetic lines and fake mission ids only.
    let run = |ts_a: &str, ts_e: &str, mid: &str, title: &str, ct: &str| {
        format!(
            "<{ts_a}> [Notice] <SHUDEvent_OnNotification> Added notification \"Contract Accepted:  {title}: \" [3] to queue. New queue size: 1, MissionId: [{mid}], ObjectiveId: [] [Team_X][Missions]\r\n\
             <{ts_a}> [Notice] <CLocalMissionPhaseMarker::CreateMarker> Creating objective marker: missionId [{mid}], generator name [Test_Generator], contract [Test_Bounty_Easy_0], contractDefinitionId[x], objectiveId [y]\r\n\
             <{ts_e}> [Notice] <EndMission> Ending mission for player. MissionId[{mid}] Player[TestPilot_Self] PlayerId[1] CompletionType[{ct}] Reason[Mission Ended] [Team_X]\r\n"
        )
    };
    std::fs::create_dir_all(ch.join("logbackups")).unwrap();
    std::fs::write(
        ch.join("logbackups")
            .join("Game Build(1) 23 Nov 26 (09 00 00).log"),
        format!(
            "{header}{}{}",
            join("2026-11-23T09:00:05.000Z"),
            run(
                "2026-11-23T09:01:00.000Z",
                "2026-11-23T09:11:00.000Z",
                "11111111-aaaa-4bbb-8ccc-000000000001",
                // A title naming a (synthetic) player: never written.
                "Bounty on TestPilot_Target",
                "Complete"
            )
        ),
    )
    .unwrap();
    std::fs::write(
        ch.join("Game.log"),
        format!(
            "{}{}{}",
            header.replace("09:00:00", "10:00:00"),
            join("2026-11-23T10:00:05.000Z"),
            run(
                "2026-11-23T10:01:00.000Z",
                "2026-11-23T10:05:00.000Z",
                "22222222-aaaa-4bbb-8ccc-000000000002",
                "Test Delivery",
                "Abandon"
            )
        ),
    )
    .unwrap();
    let dir = starorg_core::storage::telemetry_missions_dir(&f.dirs);
    // Game.log events alone: no mission history written, no backup read for it.
    let mut s = on(2942, false);
    s.gamelog = true;
    f.configure(Some("PTU"), s).unwrap();
    let (s0, rx0) = sink();
    f.backend.telemetry_start(f.r("PTU"), s0).unwrap();
    let _ = gamelog_until(&rx0, |g| g.found);
    std::thread::sleep(Duration::from_millis(1000));
    assert_eq!(f.backend.telemetry_missions().unwrap(), None);
    assert!(!dir.join("runs.json").exists());
    f.backend.telemetry_stop().unwrap();
    // "Missions" on: the live run and the backup's run, once each.
    s.missions = true;
    f.configure(Some("PTU"), s).unwrap();
    let (s1, _rx1) = sink();
    f.backend.telemetry_start(f.r("PTU"), s1).unwrap();
    let end = std::time::Instant::now() + Duration::from_secs(10);
    let v = loop {
        // The two views at one history revision: the history read before and after the
        // missions view, and read again when the reader wrote in between.
        let h = f.backend.telemetry_mission_history().unwrap();
        let m = f.backend.telemetry_missions().unwrap();
        let again = f.backend.telemetry_mission_history().unwrap().revision;
        if again == h.revision
            && h.items.len() >= 2
            && m.as_ref().is_some_and(|m| m.backfill_pending == 0)
        {
            assert_eq!(m.unwrap().history_rev, h.revision);
            break h;
        }
        assert!(std::time::Instant::now() < end, "{h:?}");
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(v.items.len(), 2);
    assert_eq!(
        (v.items[0].result, v.items[1].result),
        (MissionResult::Abandon, MissionResult::Complete),
        "newest end first"
    );
    // No title is kept (it can name a player); no game data is read here to fill one in.
    assert!(v.items.iter().all(|r| r.title.is_none()), "{v:?}");
    assert_eq!(v.items[0].contract.as_deref(), Some("Test_Bounty_Easy"));
    let text = std::fs::read_to_string(dir.join("runs.json")).unwrap();
    for bad in [
        "203.0.113",
        "TestPilot",
        "11111111-aaaa",
        "22222222-aaaa",
        "ptu_use1b",
    ] {
        assert!(!text.contains(bad), "{bad} in {text}");
    }
    // Read again: nothing new (the backup is marked read, the keys are known).
    f.backend.telemetry_stop().unwrap();
    let (s2, _rx2) = sink();
    f.backend.telemetry_start(f.r("PTU"), s2).unwrap();
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(
        f.backend.telemetry_mission_history().unwrap().items.len(),
        2
    );
    // Clear holds: the same logs read again, the backup under another name too.
    assert!(
        f.backend
            .telemetry_mission_history_clear()
            .unwrap()
            .items
            .is_empty()
    );
    f.backend.telemetry_stop().unwrap();
    std::fs::copy(
        ch.join("Game.log"),
        ch.join("logbackups")
            .join("Game Build(1) 23 Nov 26 (10 00 00).log"),
    )
    .unwrap();
    let (s3, rx3) = sink();
    f.backend.telemetry_start(f.r("PTU"), s3).unwrap();
    let _ = gamelog_until(&rx3, |g| g.found);
    let t = std::time::Instant::now();
    while f
        .backend
        .telemetry_missions()
        .unwrap()
        .is_none_or(|m| m.backfill_pending > 0)
        || t.elapsed() < Duration::from_millis(1500)
    {
        assert!(t.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(100));
    }
    let h = f.backend.telemetry_mission_history().unwrap();
    assert!(h.items.is_empty(), "cleared runs came back: {h:?}");
    f.backend.telemetry_stop().unwrap();
}

#[test]
fn the_bridge_switch_and_port_are_saved_in_config_and_off_by_default() {
    let f = fake();
    let st = f.backend.telemetry_bridge_status().unwrap();
    assert_eq!(st.state, TelemetryBridgeState::Off);
    assert_eq!(st.settings.port, 8765);
    let e = f
        .backend
        .telemetry_bridge_configure(TelemetryBridgeSettings {
            enabled: true,
            port: 2942,
        })
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::Invalid, "Live telemetry's own port");
    assert!(!f.dirs.config_toml().exists(), "nothing saved");
    let st = f
        .backend
        .telemetry_bridge_configure(TelemetryBridgeSettings {
            enabled: true,
            port: 8766,
        })
        .unwrap();
    assert_eq!(
        st.state,
        TelemetryBridgeState::Waiting,
        "Live telemetry is off"
    );
    let toml = std::fs::read_to_string(f.dirs.config_toml()).unwrap();
    assert!(
        toml.contains("[bridge]")
            && toml.contains("enabled = true")
            && toml.contains("port = 8766"),
        "{toml}"
    );
    f.backend
        .telemetry_bridge_configure(TelemetryBridgeSettings {
            enabled: false,
            port: 8765,
        })
        .unwrap();
    let toml = std::fs::read_to_string(f.dirs.config_toml()).unwrap_or_default();
    assert!(!toml.contains("[bridge]"), "defaults are no key: {toml}");
    // Nothing listened, so Activity has no bridge line.
    let activity = f.backend.activity(500).unwrap();
    assert!(
        activity
            .iter()
            .all(|e| !e.message.starts_with("Telemetry bridge")),
        "{activity:?}"
    );
}

#[test]
fn bridge_key_presses_and_approvals_are_saved_in_config_and_noted() {
    let f = fake();
    let st = f.backend.telemetry_bridge_status().unwrap();
    assert!(!st.triggers.allow_triggers && st.triggers.approved.is_empty());
    let st = f
        .backend
        .telemetry_bridge_triggers(TelemetryBridgeTriggers {
            allow_triggers: true,
            approved: vec!["v_self_destruct".into(), "v_eject".into()],
        })
        .unwrap();
    assert_eq!(st.triggers.approved, ["v_eject", "v_self_destruct"]);
    assert!(!st.settings.enabled, "the bridge's own switch stays off");
    let toml = std::fs::read_to_string(f.dirs.config_toml()).unwrap();
    assert!(
        toml.contains("allow_triggers = true")
            && toml.contains("approved = [")
            && toml.contains("\"v_eject\"")
            && toml.find("\"v_eject\"") < toml.find("\"v_self_destruct\""),
        "{toml}"
    );
    let lines: Vec<String> = f
        .backend
        .activity(500)
        .unwrap()
        .into_iter()
        .map(|e| e.message)
        .filter(|m| m.starts_with("Telemetry bridge"))
        .collect();
    assert_eq!(lines.len(), 2, "{lines:?}");
    // Off again: no key left.
    f.backend
        .telemetry_bridge_triggers(TelemetryBridgeTriggers {
            allow_triggers: false,
            approved: Vec::new(),
        })
        .unwrap();
    let toml = std::fs::read_to_string(f.dirs.config_toml()).unwrap_or_default();
    assert!(!toml.contains("[bridge]"), "defaults are no key: {toml}");
}

/// `Dialogs` that always picks one file.
struct PickOne(PathBuf);
impl starorg_codex_app::contract::real::Dialogs for PickOne {
    fn pick_folder(&self, _: &str) -> Option<PathBuf> {
        None
    }
    fn pick_file(
        &self,
        _: &str,
        _: starorg_codex_app::contract::real::FileFilter,
    ) -> Option<PathBuf> {
        Some(self.0.clone())
    }
    fn save_file(
        &self,
        _: &str,
        _: &str,
        _: starorg_codex_app::contract::real::FileFilter,
    ) -> Option<PathBuf> {
        None
    }
}

/// Alert sounds (docs/plans/specs/alert-sounds.md): a picked file is checked and copied into the
/// data folder, read back by id only, chosen in config.toml, and deleting it puts the choice
/// back to the default. The sound is a tiny wav made in code; no audio file is in the repo.
#[test]
fn an_imported_sound_is_copied_read_by_id_and_deleting_it_restores_the_default() {
    use starorg_core::telemetry::sound_library::synth_wav;
    let t = tempfile::tempdir().unwrap();
    let base = std::fs::canonicalize(t.path()).unwrap();
    let src = base.join("Klaxon.wav");
    std::fs::write(&src, synth_wav(250, 8000)).unwrap();
    let dirs = AppDirs::under(&base.join("app"));
    let slot = DialogSlot::default();
    slot.set(PickOne(src.clone()));
    let b = RealBackend::new(RealConfig {
        ctx: Ctx::new(dirs.clone(), "0.0.0-test", "test"),
        discovery: DiscoveryRequest {
            game_dir: None,
            prefix: None,
        },
        env: DiscoveryEnv::from_process(),
        source: Arc::new(NoSource),
        dialogs: slot,
    });
    assert!(b.telemetry_sounds().unwrap().files.is_empty());
    let lib = b.telemetry_sound_import().unwrap();
    let f = lib.files[0].clone();
    assert_eq!(
        (f.name.as_str(), f.format, f.duration_ms),
        ("Klaxon", TelemetrySoundFormat::Wav, 250)
    );
    // A copy: the original can go.
    std::fs::remove_file(&src).unwrap();
    let copy = starorg_core::storage::telemetry_sounds_dir(&dirs).join(format!("{}.wav", f.id));
    assert!(copy.is_file(), "{}", copy.display());
    let d = b
        .telemetry_sound_data(TelemetrySoundRef { id: f.id.clone() })
        .unwrap();
    assert_eq!(d.mime, "audio/wav");
    for bad in ["../config", "Klaxon", "", "0000000000000000"] {
        let e = b
            .telemetry_sound_data(TelemetrySoundRef { id: bad.into() })
            .unwrap_err();
        assert!(
            matches!(e.code, ErrorCode::NotFound | ErrorCode::Invalid),
            "{bad}: {:?}",
            e.code
        );
    }
    // The same file again is refused, not copied twice.
    std::fs::write(&src, synth_wav(250, 8000)).unwrap();
    assert!(b.telemetry_sound_import().is_err());
    // Renamed, then chosen for critical alerts.
    let lib = b
        .telemetry_sound_rename(TelemetrySoundRename {
            id: f.id.clone(),
            name: "  Horn  ".into(),
        })
        .unwrap();
    assert_eq!(lib.files[0].name, "Horn");
    let mut a = b.telemetry_alerts().unwrap().settings;
    a.notifications = TelemetryNotifications::InAppSound;
    a.sounds.critical = TelemetrySoundChoice::File { file: f.id.clone() };
    let saved = b.telemetry_alerts_configure(a).unwrap().settings;
    // The quick Mute writes that switch only, from what is saved (not a window's copy).
    let m = b
        .telemetry_alerts_mute(TelemetryAlertsMute {
            muted: true,
            critical_only: None,
        })
        .unwrap()
        .settings;
    assert!(m.sounds.muted);
    assert!(
        std::fs::read_to_string(dirs.config_toml())
            .unwrap()
            .contains("muted")
    );
    let m = b
        .telemetry_alerts_mute(TelemetryAlertsMute {
            muted: false,
            critical_only: None,
        })
        .unwrap()
        .settings;
    assert_eq!(m, saved);
    // A panel's sound mode: Critical only and On also choose "In app + sound"; Off is Mute.
    let mut quiet = saved.clone();
    quiet.notifications = TelemetryNotifications::Off;
    b.telemetry_alerts_configure(quiet).unwrap();
    let mode = |muted, critical_only| {
        b.telemetry_alerts_mute(TelemetryAlertsMute {
            muted,
            critical_only,
        })
        .unwrap()
        .settings
    };
    assert_eq!(mode(true, None).notifications, TelemetryNotifications::Off);
    let only = mode(false, Some(true));
    assert_eq!(only.notifications, TelemetryNotifications::InAppSound);
    assert!(only.sounds.critical_only && !only.sounds.muted);
    let off = mode(true, None);
    assert!(off.sounds.muted && off.sounds.critical_only);
    assert_eq!(off.notifications, TelemetryNotifications::InAppSound);
    assert_eq!(mode(false, Some(false)), saved);
    let toml = std::fs::read_to_string(dirs.config_toml()).unwrap();
    assert!(
        toml.contains(&format!("telemetry_sound_critical = \"file:{}\"", f.id)),
        "{toml}"
    );
    assert!(
        !toml.contains("telemetry_sound_warn"),
        "defaults are no key: {toml}"
    );
    // Deleting it: gone from the folder, and critical back to its tone.
    let lib = b
        .telemetry_sound_delete(TelemetrySoundRef { id: f.id.clone() })
        .unwrap();
    assert!(lib.files.is_empty());
    assert!(!copy.exists());
    let s = b.telemetry_alerts().unwrap().settings.sounds;
    assert_eq!(
        s.critical,
        TelemetrySoundChoice::Tone {
            tone: "critical".into()
        }
    );
    let toml = std::fs::read_to_string(dirs.config_toml()).unwrap();
    assert!(!toml.contains("telemetry_sound_critical"), "{toml}");
}

/// The real backend's own side of the port choice (`config.toml`): "Keep" pins the Settings
/// port for one log port, a configure with the same port keeps the pin, a new port typed in
/// Settings drops it (a pinned wrong port is undone from Settings), and "Use" saves the log's
/// port with no pin. No stream runs: nothing is dialled.
#[test]
fn the_port_pin_is_saved_in_config_and_a_new_settings_port_drops_it() {
    let f = fake();
    let toml = || std::fs::read_to_string(f.dirs.config_toml()).unwrap();
    let keep = |log_port| {
        f.backend
            .telemetry_port_choice(TelemetryPortChoiceRequest {
                choice: TelemetryPortChoice::KeepSettings,
                log_port,
            })
            .unwrap()
    };
    f.configure(Some("PTU"), on(2950, false)).unwrap();
    assert_eq!(f.backend.telemetry_port_kept_over(), None);
    assert!(!toml().contains("telemetry_port_pinned"), "{}", toml());

    let s = keep(43123);
    assert_eq!((s.settings.port, s.port_kept_over), (2950, Some(43123)));
    assert_eq!(f.backend.telemetry_port_kept_over(), Some(43123));
    assert!(
        toml().contains("telemetry_port_pinned = true")
            && toml().contains("telemetry_port_dismissed = 43123")
            && toml().contains("telemetry_port = 2950"),
        "{}",
        toml()
    );
    // The same port saved again (another switch changed): the pin stays.
    let r = f
        .configure(
            Some("PTU"),
            TelemetrySettings {
                gamelog: true,
                ..on(2950, false)
            },
        )
        .unwrap();
    assert_eq!(r.status.port_kept_over, Some(43123));
    assert_eq!(f.backend.telemetry_port_kept_over(), Some(43123));
    // A new port typed in Settings: a new choice, the pin goes.
    let r = f.configure(Some("PTU"), on(2960, false)).unwrap();
    assert_eq!(
        (r.status.settings.port, r.status.port_kept_over),
        (2960, None)
    );
    assert_eq!(f.backend.telemetry_port_kept_over(), None);
    assert!(!toml().contains("telemetry_port_pinned"), "{}", toml());

    // "Use 43123": saved to Settings, no pin.
    keep(43123);
    let s = f
        .backend
        .telemetry_port_choice(TelemetryPortChoiceRequest {
            choice: TelemetryPortChoice::UseLog,
            log_port: 43123,
        })
        .unwrap();
    assert_eq!((s.settings.port, s.port_kept_over), (43123, None));
    assert!(
        toml().contains("telemetry_port = 43123") && !toml().contains("telemetry_port_pinned"),
        "{}",
        toml()
    );
    // Nothing of the user's own to keep (the app's earlier default): refused, nothing saved.
    f.configure(Some("PTU"), on(50051, false)).unwrap();
    let e = f
        .backend
        .telemetry_port_choice(TelemetryPortChoiceRequest {
            choice: TelemetryPortChoice::KeepSettings,
            log_port: 43123,
        })
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::Invalid);
    assert_eq!(f.backend.telemetry_port_kept_over(), None);
}

/// A token store whose delete can be refused (a locked keyring item), in memory: never the
/// real keyring of the PC running the tests.
#[derive(Default)]
struct Refusing {
    inner: starorg_codex_app::tokens::MemoryStore,
    refuse: std::sync::atomic::AtomicBool,
}

impl starorg_codex_app::tokens::TokenStore for Refusing {
    fn get(
        &self,
        slot: starorg_codex_app::tokens::Slot,
    ) -> Result<Option<(String, TokenStoreKind)>, String> {
        self.inner.get(slot)
    }
    fn set(
        &self,
        slot: starorg_codex_app::tokens::Slot,
        token: &str,
    ) -> Result<TokenStoreKind, String> {
        self.inner.set(slot, token)
    }
    fn delete(
        &self,
        slot: starorg_codex_app::tokens::Slot,
    ) -> Result<(), starorg_codex_app::tokens::DeleteError> {
        if self.refuse.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(starorg_codex_app::tokens::DeleteError::new(
                starorg_codex_app::tokens::KeptIn::Keyring,
                "keyring: the item is locked (synthetic)",
            ));
        }
        self.inner.delete(slot)
    }
}

/// "Remember passphrase on this PC" on the real backend: the switch and where the passphrases
/// are go to `app.json` (no key while off or empty), never a value; a Forget the store refuses
/// keeps Forget offered (`saved`) and says the passphrase comes back while the switch is on.
#[test]
fn remember_passphrase_is_saved_in_app_json_without_a_value_and_a_refused_forget_can_be_retried() {
    use starorg_codex_app::contract::real::StarOrgDeps;
    use starorg_codex_app::tokens::TokenStore;
    let Fake {
        _t,
        lib,
        dirs,
        backend,
    } = fake();
    let store = Arc::new(Refusing::default());
    let backend = backend.with_starorg(StarOrgDeps {
        tokens: store.clone(),
        ..StarOrgDeps::local(
            "http://127.0.0.1:9",
            Arc::new(|_: &str| Err("no browser in these tests".to_string())),
        )
    });
    let f = Fake {
        _t,
        lib,
        dirs,
        backend,
    };
    let app_json = || std::fs::read_to_string(f.dirs.config.join("app.json")).unwrap_or_default();
    const SECRET: &str = "synthetic-remembered-secret";
    let memory = || f.backend.telemetry_status().unwrap().passphrase_memory;
    assert_eq!(memory(), TelemetryPassphraseMemory::default());

    let s = f
        .backend
        .telemetry_passphrase_remember(TelemetryPassphraseRememberRequest { on: true })
        .unwrap();
    assert!(s.passphrase_memory.remember && !s.passphrase_memory.saved);
    let key = |k: &str| -> Option<serde_json::Value> {
        serde_json::from_str::<serde_json::Value>(&app_json())
            .ok()
            .and_then(|v| v.get(k).cloned())
    };
    assert_eq!(
        key("telemetry_remember_passphrase"),
        Some(serde_json::json!(true))
    );
    assert_eq!(key("telemetry_passphrase"), None);

    // A passphrase remembered earlier (the store holds it; app.json only says where).
    starorg_codex_app::telemetry_dial::remember::save(
        &*store,
        "inst/PTU",
        &starorg_telemetry::client::Passphrase::new(SECRET).unwrap(),
    )
    .unwrap();
    f.backend
        .telemetry_passphrase_remember(TelemetryPassphraseRememberRequest { on: true })
        .unwrap();

    // The store refuses the delete: an error saying it comes back while the switch is on, and
    // Forget stays offered.
    store
        .refuse
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let e = f.backend.telemetry_passphrase_forget().unwrap_err();
    assert!(
        e.message.contains("the keyring") && e.message.contains("read from there again"),
        "{}",
        e.message
    );
    let m = memory();
    assert!(m.remember);
    assert!(m.saved);
    assert_eq!(m.store, Some(TokenStoreKind::Keyring));
    assert_eq!(
        key("telemetry_passphrase"),
        Some(serde_json::json!("keyring"))
    );
    // Retried once the store lets it go: gone, and no key left in app.json.
    store
        .refuse
        .store(false, std::sync::atomic::Ordering::SeqCst);
    f.backend.telemetry_passphrase_forget().unwrap();
    let m = memory();
    assert!(m.remember);
    assert!(!m.saved);
    assert!(m.store.is_none());
    assert!(
        store
            .get(starorg_codex_app::tokens::Slot::TelemetryPassphrase)
            .unwrap()
            .is_none()
    );
    assert_eq!(key("telemetry_passphrase"), None);

    // Off: stored as no key.
    f.backend
        .telemetry_passphrase_remember(TelemetryPassphraseRememberRequest { on: false })
        .unwrap();
    assert_eq!(memory(), TelemetryPassphraseMemory::default());
    assert_eq!(key("telemetry_remember_passphrase"), None);
    // Never a value in app.json, config.toml or Activity.
    let toml = std::fs::read_to_string(f.dirs.config_toml()).unwrap_or_default();
    let log = f.backend.activity(500).unwrap();
    assert!(!app_json().contains(SECRET) && !toml.contains(SECRET));
    assert!(log.iter().all(|l| !l.message.contains(SECRET)));
}

/// The Live page's stream of a channel whose telemetry line the app does not read as set goes
/// on for the stream overlay when the page closes (it was stopped before: the overlay's wish
/// was only ever "the channel with the line", so the page's stream did not match it), and no
/// stream starts for a channel that was never set up. The overlay holds it only while an OBS
/// page is connected. Real backend, with the overlay built in.
#[cfg(feature = "overlay")]
#[test]
fn the_overlay_keeps_the_pages_stream_when_the_screen_lets_go() {
    use starorg_codex_app::contract::overlay::{
        OverlayBackend, OverlayConfigureRequest, OverlayState,
    };
    let f = fake_with(&[PTU_5_0]);
    // A closed port on 127.0.0.1: nothing listens there (no game is dialled).
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    f.configure(Some("PTU"), on(port, false)).unwrap();
    let dir = starorg_core::storage::telemetry_dir(&f.dirs);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join(format!("sc-alpha-5.0.0-ptu-{PTU_CHANGE}.fds")),
        starorg_telemetry::mock::schema().to_set_bytes(),
    )
    .unwrap();
    // The telemetry line taken out of USER.cfg by hand: no channel is set up.
    std::fs::write(f.lib.join("PTU").join("USER.cfg"), CFG).unwrap();
    // The overlay on a free port of our own (never the default one a running app may hold).
    let overlay_port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let s = f
        .backend
        .overlay_configure(OverlayConfigureRequest {
            enabled: true,
            port: overlay_port,
        })
        .unwrap();
    assert_eq!(s.state, OverlayState::Listening, "{s:?}");
    let host = f.backend.telemetry_host();
    // Nothing starts for the overlay alone, and its card says why.
    assert!(
        host.target().is_none(),
        "never a channel that is not set up"
    );
    assert!(f.backend.overlay_status().unwrap().no_channel);
    // An OBS page of the overlay: its event stream open (the head read).
    let mut page = std::net::TcpStream::connect(("127.0.0.1", overlay_port)).unwrap();
    page.set_read_timeout(Some(std::time::Duration::from_secs(5)))
        .unwrap();
    {
        use std::io::{Read, Write};
        write!(
            page,
            "GET /o/ship-bar/events HTTP/1.1\r\nHost: 127.0.0.1:{overlay_port}\r\n\r\n"
        )
        .unwrap();
        let mut buf = [0u8; 256];
        assert!(page.read(&mut buf).unwrap() > 0);
    }
    let t0 = std::time::Instant::now();
    while f.backend.overlay_status().unwrap().streams == 0 {
        assert!(
            t0.elapsed() < std::time::Duration::from_secs(5),
            "the page is counted"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    // The sync the page's hold runs, here and now: what it does is done before looking.
    f.backend.telemetry_bridge_sync().unwrap();
    assert!(
        host.target().is_none(),
        "still none for a channel not set up"
    );
    // The Live page streams PTU anyway, then closes: the stream goes on for the overlay's page.
    let (s, _rx) = sink();
    let st = f.backend.telemetry_start(f.r("PTU"), s).unwrap();
    assert_eq!(st.streaming, Some(f.r("PTU")));
    let st = f.backend.telemetry_stop().unwrap();
    assert!(st.streaming.is_none(), "no screen any more");
    assert_eq!(host.target(), Some(f.r("PTU")), "kept for the overlay");
    assert!(!host.attached());
    assert!(!f.backend.overlay_status().unwrap().no_channel);
    let activity = f.backend.activity(500).unwrap();
    assert!(
        activity
            .iter()
            .all(|e| e.message != "Live telemetry: stopped"),
        "{activity:?}"
    );
    // The overlay off: the stream run for it alone stops.
    f.backend
        .overlay_configure(OverlayConfigureRequest {
            enabled: false,
            port: overlay_port,
        })
        .unwrap();
    assert!(host.target().is_none());
    drop(page);
}
