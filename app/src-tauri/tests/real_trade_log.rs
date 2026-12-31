//! The Trade log on the real backend over a synthetic fake install in a temp folder: off by default
//! and one key in `config.toml`; the active channel's log followed with Live telemetry off; older
//! logs on request only; Clear; and that no amount or id leaves the page's own commands. Made-up
//! ids and amounts only.

use starorg_codex_app::contract::Backend;
use starorg_codex_app::contract::plugins::*;
use starorg_codex_app::contract::real::{DialogSlot, RealBackend, RealConfig, SourceFactory};
use starorg_codex_app::contract::telemetry::TelemetryBackend;
use starorg_codex_app::contract::trade_log::*;
use starorg_codex_app::contract::types::StorageAreaId;
use starorg_core::appdirs::AppDirs;
use starorg_core::apply::Ctx;
use starorg_core::config::Config;
use starorg_core::discovery::{DiscoveryEnv, DiscoveryRequest};
use starorg_core::source::GameSource;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

const ID: &str = "tools.starorg.tradelog";
const COMMODITY: &str = "aaaaaaaa-0000-4000-8000-00000000000a";

struct NoSource;
impl SourceFactory for NoSource {
    fn source(&self, _: &AppDirs) -> Result<Box<dyn GameSource>, String> {
        Err("no extraction in these tests".into())
    }
}

struct Fake {
    _t: tempfile::TempDir,
    game: PathBuf,
    dirs: AppDirs,
    backend: Arc<RealBackend>,
    /// The plugins hold it weakly.
    _shared: Arc<dyn Backend>,
}

/// One request, `minute` minutes past three on 2 January 2026.
fn line(minute: u32, side: &str, total: u32) -> String {
    let (what, quantity, mode) = match side {
        "Buy" => ("price", "800.000000 cSCU", ""),
        _ => ("amount", "8", " transactionMode[ResourceContainer]"),
    };
    format!(
        "<2026-01-02T03:{minute:02}:05.000Z> [Notice] <CEntityComponentCommodityUIProvider::\
         SendCommodity{side}Request> Sending SShopCommodity{side}Request - playerId[770001] \
         shopId[770002] shopName[SCShop_Test_Admin] kioskId[770003] {what}[{total}.000000] \
         resourceGUID[{COMMODITY}] autoLoading[1] quantity[{quantity}]{mode} [Team_Test]\r\n"
    )
}

/// `default`: the app's default channel. Never LIVE: a game that runs on the machine of the tests
/// would count for it.
fn fake(default: Option<&str>) -> Fake {
    let t = tempfile::tempdir().unwrap();
    let base = std::fs::canonicalize(t.path()).unwrap();
    let game = base.join("games/StarCitizen");
    for (channel, branch) in [
        ("PTU", "sc-alpha-5.0.0-ptu"),
        ("EPTU", "sc-alpha-5.0.0-eptu"),
    ] {
        let d = game.join(channel);
        std::fs::create_dir_all(d.join("Data")).unwrap();
        std::fs::create_dir_all(d.join("logbackups")).unwrap();
        std::fs::write(d.join("Data.p4k"), b"fake archive").unwrap();
        std::fs::write(
            d.join("build_manifest.id"),
            format!(
                r#"{{"Data":{{"Branch":"{branch}","RequestedP4ChangeNum":"13189690","Version":"5.0.0.1"}}}}"#
            ),
        )
        .unwrap();
    }
    std::fs::write(
        game.join("PTU/Game.log"),
        line(10, "Buy", 61_003) + &line(20, "Sell", 72_005),
    )
    .unwrap();
    std::fs::write(game.join("PTU/logbackups/old.log"), line(1, "Buy", 43_001)).unwrap();
    std::fs::write(game.join("EPTU/Game.log"), line(30, "Buy", 54_007)).unwrap();
    let dirs = AppDirs::under(&base.join("app"));
    let mut cfg = Config::load(&dirs).unwrap();
    cfg.default_channel = default.map(Into::into);
    cfg.save(&dirs).unwrap();
    let backend = Arc::new(RealBackend::new(RealConfig {
        ctx: Ctx::new(dirs.clone(), "0.0.0-test", "test"),
        discovery: DiscoveryRequest {
            game_dir: Some(game.clone()),
            prefix: None,
        },
        env: DiscoveryEnv::from_process(),
        source: Arc::new(NoSource),
        dialogs: DialogSlot::default(),
    }));
    let shared: Arc<dyn Backend> = backend.clone();
    backend.plugins_attach(Arc::downgrade(&shared));
    Fake {
        _t: t,
        game,
        dirs,
        backend,
        _shared: shared,
    }
}

impl Fake {
    fn switch(&self, on: bool) {
        let r = self
            .backend
            .plugin_set_enabled(PluginSetRequest {
                id: ID.into(),
                enabled: on,
                confirm: false,
            })
            .unwrap();
        assert_eq!(r.outcome, PluginSetOutcome::Done);
    }

    fn view(&self) -> TradeLogView {
        self.backend
            .trade_log_view(TradeLogRequest::default())
            .unwrap()
    }

    fn rows(&self) -> Vec<TradeLogRow> {
        self.view().ledger.unwrap().rows
    }

    fn until(&self, what: &str, ok: impl Fn(&Self) -> bool) {
        let end = Instant::now() + Duration::from_secs(40);
        while !ok(self) {
            assert!(Instant::now() < end, "{what}: {:?}", self.view().status);
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn file(&self) -> PathBuf {
        starorg_core::storage::trade_log_dir(&self.dirs).join("trades.json")
    }

    fn config(&self) -> String {
        std::fs::read_to_string(self.dirs.config_toml()).unwrap_or_default()
    }
}

#[test]
fn off_by_default_and_nothing_is_read() {
    let f = fake(Some("PTU"));
    let l = f.backend.plugins_list().unwrap();
    let p = l.plugins.iter().find(|p| p.id == ID).unwrap();
    assert!(!p.enabled && p.experimental);
    let e = f
        .backend
        .trade_log_view(TradeLogRequest::default())
        .unwrap_err();
    assert_eq!(e.message, "Trade log is off.");
    std::thread::sleep(Duration::from_millis(100));
    assert!(!f.file().exists());
    assert!(!f.config().contains("trade_log"));
}

#[test]
fn it_follows_the_default_channel_without_live_telemetry_and_stops_with_the_switch() {
    let f = fake(Some("PTU"));
    f.switch(true);
    assert!(f.config().contains("trade_log = true"));
    assert!(!f.backend.telemetry_status().unwrap().settings.enabled);
    f.until("the log", |f| f.rows().len() == 2);
    let v = f.view();
    assert_eq!(v.status.channel.as_deref(), Some("PTU"));
    assert_eq!(v.status.old_logs.state, TradeLogOldState::Idle);
    let l = v.ledger.unwrap();
    assert_eq!(l.rows[0].result.as_ref().unwrap().result, Some(11_002));
    assert_eq!(l.rows[0].name, "Unknown commodity (aaaaaaaa)");

    // The older log only on request.
    f.backend.trade_log_read_old().unwrap();
    f.until("the older log", |f| {
        f.view().status.old_logs.state == TradeLogOldState::Done
    });
    assert_eq!(f.rows().len(), 3);

    f.switch(false);
    assert!(!f.config().contains("trade_log"));
    std::fs::write(
        f.game.join("PTU/Game.log"),
        line(10, "Buy", 61_003) + &line(20, "Sell", 72_005) + &line(40, "Buy", 99_009),
    )
    .unwrap();
    std::thread::sleep(Duration::from_millis(1_500));
    let text = std::fs::read_to_string(f.file()).unwrap();
    assert!(text.contains("61003") && !text.contains("99009"));
    for id in ["770001", "770002", "770003", "Unknown commodity"] {
        assert!(!text.contains(id), "{id}");
    }
}

#[test]
fn another_default_channel_is_followed_soon() {
    let f = fake(Some("PTU"));
    f.switch(true);
    f.until("PTU", |f| f.rows().len() == 2);
    let mut cfg = Config::load(&f.dirs).unwrap();
    cfg.default_channel = Some("EPTU".into());
    cfg.save(&f.dirs).unwrap();
    f.until("EPTU", |f| {
        let v = f.view();
        v.status.channel.as_deref() == Some("EPTU") && v.ledger.unwrap().rows.len() == 1
    });
    let ptu = f
        .backend
        .trade_log_view(TradeLogRequest {
            channel: Some("PTU".into()),
            have: None,
        })
        .unwrap();
    assert_eq!(ptu.ledger.unwrap().rows.len(), 2, "kept");
}

#[test]
fn clear_empties_the_file_and_no_amount_is_in_activity_or_the_report() {
    let f = fake(Some("PTU"));
    f.switch(true);
    f.until("the log", |f| f.rows().len() == 2);
    let storage = f.backend.storage_status().unwrap();
    let area = |s: &starorg_codex_app::contract::types::StorageStatus| {
        s.areas
            .iter()
            .find(|a| a.id == StorageAreaId::TradeLog)
            .unwrap()
            .clone()
    };
    assert!(area(&storage).bytes > 0 && !area(&storage).in_cache);
    f.backend.trade_log_clear().unwrap();
    assert!(f.rows().is_empty());
    // The same log again, from its start: the Clear holds.
    f.switch(false);
    f.switch(true);
    f.until("following", |f| {
        f.view().status.reader == TradeLogReader::Following
    });
    assert!(f.rows().is_empty());

    let activity = format!("{:?}", f.backend.activity(500).unwrap());
    assert!(activity.contains("Trade log: cleared"), "{activity}");
    let report = f.backend.export_diagnostics().unwrap();
    let audit = format!("{:?}", f.backend.plugins_audit().unwrap());
    let list = format!("{:?}", f.backend.plugins_list().unwrap());
    let report = format!("{report:?}");
    assert!(report.contains(ID));
    for text in [&activity, &report, &audit, &list] {
        for word in ["61003", "72005", "11002", COMMODITY, "SCShop"] {
            assert!(!text.contains(word), "{word}");
        }
    }
}
