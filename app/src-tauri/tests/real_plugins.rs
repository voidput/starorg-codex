//! The Plugins list on the real backend (docs/plans/specs/v2-plugin-host.md, H10 and H11)
//! against a synthetic fake install: the host is built with the backend, its list follows the
//! switches where they were in 1.x, and `config.toml` is never rewritten by the host. No real
//! game, no CIG file; the channels and builds are made up.

use starorg_codex_app::contract::Backend;
use starorg_codex_app::contract::plugins::*;
use starorg_codex_app::contract::real::{DialogSlot, RealBackend, RealConfig, SourceFactory};
use starorg_core::appdirs::AppDirs;
use starorg_core::apply::Ctx;
use starorg_core::discovery::{DiscoveryEnv, DiscoveryRequest};
use starorg_core::source::GameSource;
use std::path::PathBuf;
use std::sync::Arc;

struct NoSource;
impl SourceFactory for NoSource {
    fn source(&self, _: &AppDirs) -> Result<Box<dyn GameSource>, String> {
        Err("no extraction in these tests".into())
    }
}

#[allow(dead_code)]
struct Fake {
    _t: tempfile::TempDir,
    lib: PathBuf,
    dirs: AppDirs,
    backend: Arc<RealBackend>,
}

fn fake() -> Fake {
    // Never dial a real game that may be listening on this PC.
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
    let t = tempfile::tempdir().unwrap();
    let base = std::fs::canonicalize(t.path()).unwrap();
    let lib = base.join("games/StarCitizen");
    let d = lib.join("PTU");
    std::fs::create_dir_all(d.join("Data")).unwrap();
    std::fs::write(d.join("Data.p4k"), b"fake archive").unwrap();
    std::fs::write(
        d.join("build_manifest.id"),
        r#"{"Data":{"Branch":"sc-alpha-5.0.0-ptu","RequestedP4ChangeNum":"13189690","Version":"5.0.0.1"}}"#,
    )
    .unwrap();
    std::fs::write(d.join("USER.cfg"), "g_language = english\r\n").unwrap();
    let dirs = AppDirs::under(&base.join("app"));
    let backend = Arc::new(RealBackend::new(RealConfig {
        ctx: Ctx::new(dirs.clone(), "0.0.0-test", "test"),
        discovery: DiscoveryRequest {
            game_dir: Some(lib.clone()),
            prefix: None,
        },
        env: DiscoveryEnv::from_process(),
        source: Arc::new(NoSource),
        dialogs: DialogSlot::default(),
    }));
    Fake {
        _t: t,
        lib,
        dirs,
        backend,
    }
}

impl Fake {
    /// As `crate::run` does once the backend is shared.
    fn attach(&self) {
        let shared: Arc<dyn Backend> = self.backend.clone();
        self.backend.plugins_attach(Arc::downgrade(&shared));
    }
}

#[test]
fn the_host_is_built_with_the_backend_and_shuts_down_once() {
    let f = fake();
    f.attach();
    let l = f.backend.plugins_list().unwrap();
    assert_eq!(l.api, "1");
    assert_eq!(l.error, None);
    assert!(l.plugins.is_empty(), "no plugin is registered yet");
    assert!(f.backend.plugins_audit().unwrap().entries.is_empty());
    f.backend.plugins_host().shutdown();
    f.backend.plugins_host().shutdown();
    // After shutdown a switch is refused, never waited for.
    let r = f
        .backend
        .plugin_set_enabled(PluginSetRequest {
            id: "com.voidput.mcp".into(),
            enabled: true,
            confirm: false,
        })
        .unwrap();
    assert_eq!(r.outcome, PluginSetOutcome::Refused);
}
