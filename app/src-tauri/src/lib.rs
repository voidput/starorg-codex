//! StarOrg Codex desktop app: a thin Tauri 2 shell over `starorg-core` (spec 3.1, 9).

pub mod commands;
pub mod contract;
pub mod gpu;
pub mod mcp;
pub mod telemetry;
pub mod tokens;
pub mod tray;
pub mod uiscale;
pub mod update;

#[cfg(test)]
mod contrast_tests;

use commands::DiscoveryConfig;
use contract::BackendState;

/// The app with its state and commands, generic over the runtime so tests can use
/// `tauri::test::mock_builder()`.
pub fn builder<R: tauri::Runtime>(
    b: tauri::Builder<R>,
    discovery: DiscoveryConfig,
    backend: BackendState,
) -> tauri::Builder<R> {
    b.manage(discovery)
        .manage(backend)
        .invoke_handler(contract_handler![
            commands::list_channels,
            commands::app_info
        ])
}

/// The backend the app runs with: the real one over starorg-core, or the in-memory mock with
/// the non-default `mock-backend` feature. The other values receive the native dialogs, the
/// update opener/installer and the tray icon once the app exists.
fn backend() -> (
    BackendState,
    contract::real::DialogSlot,
    update::HostSlot,
    tray::TraySlot,
) {
    let slot = contract::real::DialogSlot::default();
    #[cfg(feature = "mock-backend")]
    {
        // Slow enough to see progress in the window, fast enough not to annoy.
        let b = contract::mock::MockBackend::new(std::time::Duration::from_millis(250));
        let tray = b.tray_slot();
        (
            BackendState::new(b),
            slot,
            update::HostSlot::default(),
            tray,
        )
    }
    #[cfg(not(feature = "mock-backend"))]
    {
        // Before anything reads the app folders: the one-time move of the pre-0.3.0
        // `starorg-strings` folders (starorg_core::legacy), reported in Activity below.
        let migration = starorg_core::legacy::migrate_from_env();
        let mut cfg = contract::real::RealConfig::from_env()
            .unwrap_or_else(|e| panic!("StarOrg Codex cannot start: {e}"));
        cfg.dialogs = slot.clone();
        let b = std::sync::Arc::new(contract::real::RealBackend::new(cfg));
        b.log_folder_migration(&migration);
        // Leftover extraction folders and the cache folder's cap, off the start-up path.
        let house = b.clone();
        let _ = std::thread::Builder::new()
            .name("starorg-storage".into())
            .spawn(move || house.storage_housekeeping());
        let host = b.update_host();
        let tray = b.tray_slot();
        // "Sync automatically after game exit" (Settings -> StarOrg Tools): a cheap check
        // every 20 s that does nothing unless that switch, the network switch and a sign-in
        // are all on.
        let watch = b.clone();
        std::thread::Builder::new()
            .name("starorg-auto-sync".into())
            .spawn(move || {
                loop {
                    std::thread::sleep(std::time::Duration::from_secs(20));
                    watch.starorg_auto_tick();
                }
            })
            .expect("cannot start the StarOrg sync watcher");
        (BackendState(b), slot, host, tray)
    }
}

/// Start the GUI. [`gpu::apply`] must already have run (see `main.rs`).
pub fn run() {
    let (state, dialogs, update_host, tray_slot) = backend();
    // `--minimized`: start without showing the window this once (Settings -> Window).
    let minimized = tray::minimized_flag(&std::env::args_os().collect::<Vec<_>>());
    let app = builder(tauri::Builder::default(), DiscoveryConfig::default(), state)
        .plugin(tauri_plugin_dialog::init())
        // Close and minimize to the tray, only while a switch is on and the icon is there.
        .on_window_event(tray::on_window_event);
    // Used from Rust only (update::host); the webview has no updater permission. The key
    // comes from updater-public-key.txt, not from tauri.conf.json. Not in the Store
    // flavour: the Store updates that build, and nothing there may replace the app.
    #[cfg(not(feature = "store"))]
    let app = app.plugin(
        tauri_plugin_updater::Builder::new()
            .pubkey(update::host::UPDATER_PUBKEY.trim())
            .build(),
    );
    app.setup(move |app| {
        dialogs.set(contract::real::TauriDialogs(app.handle().clone()));
        update_host.set(update::host::TauriUpdateHost(app.handle().clone()));
        // Settings -> Window: the tray icon (only while a switch is on) and how the window
        // starts. A read error counts as all off: the window shows as always.
        use tauri::Manager;
        let prefs = app
            .state::<BackendState>()
            .0
            .window_settings()
            .map(|w| w.prefs())
            .unwrap_or_default();
        // Settings -> Appearance -> Interface size, before the page has loaded: no visible
        // jump at start-up. A read error counts as 100%.
        let scale = app
            .state::<BackendState>()
            .0
            .get_settings()
            .map(|s| s.appearance.ui_scale)
            .unwrap_or(contract::types::DEFAULT_UI_SCALE);
        uiscale::apply(app.handle(), scale);
        let st = tray::init(app.handle(), prefs, minimized);
        tray_slot.set(tray::TauriTray::new(app.handle().clone(), st));
        Ok(())
    })
    .build(tauri::generate_context!())
    .expect("error while building StarOrg Codex")
    .run(|app, event| {
        // The local MCP server (docs/mcp.md) and a live telemetry stream stop with the app.
        if let tauri::RunEvent::Exit = event {
            use tauri::Manager;
            let b = app.state::<BackendState>().0.clone();
            let _ = b.set_mcp_enabled(contract::types::McpToggle { enabled: false });
            let _ = b.telemetry_stop();
        }
    });
}

/// `starorg-codex-app extract-worker --p4k <P> --out <DIR> [--ini-only] [--keyrefs]`: the extraction
/// worker the real backend starts (spec 3.3), the same protocol as the CLI's hidden
/// subcommand. Returns the exit code, or `None` when the arguments are not a worker call.
pub fn worker_main(args: &[std::ffi::OsString]) -> Option<i32> {
    use std::path::{Path, PathBuf};
    // `dev-worker --p4k <P>` (or `--dcb <F> [--ini <F>]`): the Developer mode explorer
    // (addendum 7.2). Read only; exports go only to paths from a native save dialog.
    if args.get(1).map(|a| a.as_os_str()) == Some("dev-worker".as_ref()) {
        // The memory limit the app put on it (addendum 7.18): 90% watchdog + hard cap above it.
        starorg_core::memlimit::arm_from_env();
        // Its priority and thread cap (starorg_core::background).
        starorg_core::background::arm_from_env();
        return Some(match starorg_data::devworker::parse_args(&args[2..]) {
            Ok(input) => starorg_data::devworker::run(&input),
            Err(e) => {
                eprintln!("dev-worker: {e}");
                2
            }
        });
    }
    // `asset-worker --p4k <P>`: the Developer mode files, sounds and models (addendum 7.16).
    // Read only; outputs go only to the asset cache or paths from a native dialog.
    if args.get(1).map(|a| a.as_os_str()) == Some("asset-worker".as_ref()) {
        starorg_core::memlimit::arm_from_env();
        starorg_core::background::arm_from_env();
        return Some(match starorg_data::assetworker::parse_args(&args[2..]) {
            Ok(a) => starorg_data::assetworker::run(&a),
            Err(e) => {
                eprintln!("asset-worker: {e}");
                2
            }
        });
    }
    // The local MCP server's extraction worker: one dataset per process (docs/mcp.md).
    if let Some(code) = starorg_mcp::worker::worker_main(args) {
        return Some(code);
    }
    if args.get(1).map(|a| a.as_os_str()) != Some("extract-worker".as_ref()) {
        return None;
    }
    let mut p4k: Option<PathBuf> = None;
    let mut out: Option<PathBuf> = None;
    let mut ini_only = false;
    let mut keyrefs = false;
    let mut it = args[2..].iter();
    while let Some(a) = it.next() {
        match a.to_str() {
            Some("--p4k") => p4k = it.next().map(PathBuf::from),
            Some("--out") => out = it.next().map(PathBuf::from),
            Some("--ini-only") => ini_only = true,
            Some("--keyrefs") => keyrefs = true,
            _ => {
                eprintln!("extract-worker: unknown argument {}", a.to_string_lossy());
                return Some(2);
            }
        }
    }
    let (Some(p4k), Some(out)) = (p4k, out) else {
        eprintln!("extract-worker: needs --p4k and --out");
        return Some(2);
    };
    // The worker writes only below --out; never inside the game or its prefix.
    let out_abs = starorg_core::fsutil::canonical_lenient(&out);
    let p4k_abs = starorg_core::fsutil::canonical_lenient(&p4k);
    let mut protected: Vec<PathBuf> = p4k_abs
        .parent()
        .filter(|d| d.join("build_manifest.id").is_file())
        .map(Path::to_path_buf)
        .into_iter()
        .collect();
    protected.extend(starorg_core::discovery::enclosing_wine_prefix(&p4k_abs));
    if let Some(r) = protected.iter().find(|r| out_abs.starts_with(r)) {
        eprintln!(
            "extract-worker: --out {} is inside {}; refusing",
            out_abs.display(),
            r.display()
        );
        return Some(2);
    }
    // The caller's priority, thread cap and deadline (starorg_core::background).
    starorg_core::background::arm_from_env();
    Some(starorg_data::worker::run_opts(
        &p4k,
        &out,
        starorg_data::worker::TestHook::None,
        starorg_data::extract::Options {
            ini_only,
            keyrefs: keyrefs && !ini_only,
        },
    ))
}
