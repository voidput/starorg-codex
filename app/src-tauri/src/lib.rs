//! StarOrg Codex desktop app: a thin Tauri 2 shell over `starorg-core` (spec 3.1, 9).

pub mod bridge;
pub mod commands;
pub mod contract;
pub mod deeplink;
pub mod gpu;
pub mod mcp;
pub mod relay;
pub mod telemetry;
pub mod telemetry_hub;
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

/// Background work the backend starts once this process is the app (in `setup`): a second
/// instance, which only hands a link or a launch to the first and exits, never starts it.
type Background = Box<dyn FnOnce() + Send>;

/// The backend the app runs with: the real one over starorg-core, or the in-memory mock with
/// the non-default `mock-backend` feature. The other values receive the native dialogs, the
/// update opener/installer and the tray icon once the app exists.
fn backend() -> (
    BackendState,
    contract::real::DialogSlot,
    update::HostSlot,
    tray::TraySlot,
    Background,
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
            Box::new(|| {}),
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
        let host = b.update_host();
        let tray = b.tray_slot();
        let bg = b.clone();
        let background: Background = Box::new(move || {
            // Leftover extraction folders and the cache folder's cap, off the start-up path.
            let house = bg.clone();
            let _ = std::thread::Builder::new()
                .name("starorg-storage".into())
                .spawn(move || house.storage_housekeeping());
            // "Sync automatically after game exit" (Settings -> StarOrg Tools): a cheap
            // check every 20 s that does nothing unless that switch, the network switch and
            // a sign-in are all on.
            std::thread::Builder::new()
                .name("starorg-auto-sync".into())
                .spawn(move || {
                    loop {
                        std::thread::sleep(std::time::Duration::from_secs(20));
                        bg.starorg_auto_tick();
                    }
                })
                .expect("cannot start the StarOrg sync watcher");
        });
        (BackendState(b), slot, host, tray, background)
    }
}

/// Start the GUI. [`gpu::apply`] must already have run (see `main.rs`).
pub fn run() {
    let (state, dialogs, update_host, tray_slot, background) = backend();
    // `--minimized`: start without showing the window this once (Settings -> Window).
    let minimized = tray::minimized_flag(&std::env::args_os().collect::<Vec<_>>());
    // Single-instance first (its docs: before any other plugin), then deep-link: a second
    // launch (a `starorg-codex://` link, or the app started again) hands its arguments to
    // this process and exits before `setup`. Both from Rust only, no webview permission.
    let single = tauri_plugin_single_instance::Builder::new()
        .callback(|app, args, _cwd| deeplink::on_second_instance(app, args));
    // A dev build answers on its own session-bus name (Linux), so it runs next to an
    // installed copy instead of handing everything to it.
    #[cfg(all(debug_assertions, target_os = "linux"))]
    let single = single.dbus_id("tools.starorg.codex.dev");
    let app = builder(tauri::Builder::default(), DiscoveryConfig::default(), state)
        .plugin(single.build())
        .plugin(tauri_plugin_deep_link::init())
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
        // This process is the app (a second instance has exited by now).
        background();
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
        // The telemetry relay (crate::relay): its status goes to the window. Nothing starts
        // here unless every condition of a share already holds (it needs a live game stream,
        // so in practice nothing starts at launch).
        {
            use tauri::Emitter;
            let b = app.state::<BackendState>().0.clone();
            let handle = app.handle().clone();
            b.relay_host().set_emitter(std::sync::Arc::new(
                move |e: contract::relay::RelayEvent| {
                    let _ = handle.emit(contract::relay::RELAY_EVENT, e);
                },
            ));
            b.relay_host().set_telemetry_on(b.relay_telemetry_on());
        }
        // The telemetry bridge's stream with the screen closed (off by default): starts here
        // only when Live telemetry and the bridge switch were both left on. Off the start-up
        // path (a first stream of a build reads the schema from the exe).
        {
            let b = app.state::<BackendState>().0.clone();
            // The bridge's routes read through the backend (game data, alert settings); a
            // weak link, so the server never keeps the backend alive.
            let weak: crate::bridge::BackendRef = std::sync::Arc::downgrade(&b) as _;
            b.telemetry_host().bridge().attach_backend(weak);
            let _ = std::thread::Builder::new()
                .name("starorg-telemetry-bridge-sync".into())
                .spawn(move || {
                    let _ = b.telemetry_bridge_sync();
                });
        }
        // The `starorg-codex://relay/join` link (crate::deeplink): the one this process was
        // started with, later ones, and the scheme's registration for dev and portable runs.
        // After the tray, so a link brings a window that started hidden to the front.
        deeplink::at_setup(app.handle());
        Ok(())
    })
    .build(tauri::generate_context!())
    .expect("error while building StarOrg Codex")
    .run(|app, event| {
        // The local MCP server (docs/mcp.md), a live telemetry stream and the telemetry
        // relay's connection stop with the app.
        if let tauri::RunEvent::Exit = event {
            use tauri::Manager;
            let b = app.state::<BackendState>().0.clone();
            let _ = b.set_mcp_enabled(contract::types::McpToggle { enabled: false });
            contract::relay::RelayBackend::relay_host(b.as_ref()).shutdown();
            // For good: the telemetry bridge's own stream and its loopback server stop too,
            // and neither starts again.
            b.telemetry_shutdown();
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
