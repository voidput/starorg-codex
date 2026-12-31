//! StarOrg Codex desktop app: a thin Tauri 2 shell over `starorg-core` (spec 3.1, 9).

pub mod autostart;
pub mod bridge;
pub mod commands;
pub mod contract;
pub mod deeplink;
pub mod designer;
pub mod devices;
pub mod display;
pub mod draft_display;
pub mod fleetlink;
pub mod game_overlay;
pub mod gpu;
pub mod hotkeys;
pub mod joysticks;
pub mod lan;
pub mod main_monitor;
pub mod mcp;
pub mod monitor_models;
pub mod navlink;
pub mod navlive;
pub mod openlink;
pub mod overlay;
pub mod packs;
pub mod pluginlink;
pub mod plugins;
pub mod relay;
pub mod served_assets;
pub mod settings_backup;
pub mod signal_feed;
pub mod stream_hold;
pub mod telemetry;
pub mod telemetry_dial;
pub mod telemetry_hub;
pub mod timers;
pub mod tokens;
pub mod tradelog;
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
        // The windows holding the live telemetry stream (the Live screen, the display).
        .manage(contract::telemetry::ScreenHolds::default())
        // The `starorg-codex://open/...` link waiting for the UI (crate::openlink).
        .manage(openlink::PendingOpen::<contract::open::OpenLink>::default())
        // The ship list of a `starorg-codex://fleet/import` link, likewise (crate::fleetlink).
        .manage(openlink::PendingOpen::<contract::open::FleetLink>::default())
        // The question of a `starorg-codex://plugin/...` link (crate::pluginlink).
        .manage(pluginlink::LinkDesk::default())
        // The watch over an assistant's cockpit drafts, while its switch is on.
        .manage(contract::design_drafts::DraftsWatch::default())
        // An assistant's draft on one of the player's displays, before it is saved.
        .manage(draft_display::DraftDisplay::default())
        // A telemetry display and the game overlay's window may call only their own commands
        // (display.rs `guard`).
        .invoke_handler(display::guard(contract_handler![
            commands::list_channels,
            commands::app_info
        ]))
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
    std::sync::Arc<contract::real::jobfeed::JobFeed>,
    tray::TraySlot,
    Background,
) {
    let slot = contract::real::DialogSlot::default();
    #[cfg(feature = "mock-backend")]
    {
        // Slow enough to see progress in the window, fast enough not to annoy.
        let b = contract::mock::MockBackend::new(std::time::Duration::from_millis(250));
        let tray = b.tray_slot();
        let state = BackendState::new(b);
        {
            state.0.plugins_attach(std::sync::Arc::downgrade(&state.0));
            // Device lights (crate::devices): the tick starts; nothing lights while the
            // devices switch is off.
            devices_attach(&state.0);
        }
        (
            state,
            slot,
            update::HostSlot::default(),
            Default::default(),
            tray,
            Box::new(|| {}),
        )
    }
    #[cfg(not(feature = "mock-backend"))]
    {
        let mut cfg = contract::real::RealConfig::from_env()
            .unwrap_or_else(|e| panic!("StarOrg Codex cannot start: {e}"));
        cfg.dialogs = slot.clone();
        let b = std::sync::Arc::new(contract::real::RealBackend::new(cfg));
        // "Start with the PC": only the app itself reaches this system's autostart.
        b.autostart_slot().put(autostart::system());
        // Pre-0.3.0 `starorg-strings` folders: said once in Activity, never touched.
        b.say_old_folders(starorg_core::old_folders::find());
        // The plugin host (crate::plugins): its built-ins reach the backend from now on.
        {
            use contract::plugins::PluginBackend;
            let shared: std::sync::Arc<dyn contract::Backend> = b.clone();
            b.plugins_attach(std::sync::Arc::downgrade(&shared));
            // Device lights (crate::devices): the tick starts; nothing lights while the
            // devices switch is off.
            devices_attach(&shared);
        }
        let host = b.update_host();
        let feed = b.job_feed();
        let tray = b.tray_slot();
        let bg = b.clone();
        let background: Background = Box::new(move || {
            // Leftover extraction folders, the cache folder's cap, unfinished patch-repo previews
            // and an assistant's old cockpit drafts, off the start-up path.
            let house = bg.clone();
            let _ = std::thread::Builder::new()
                .name("starorg-storage".into())
                .spawn(move || {
                    house.patch_repo_housekeeping();
                    house.design_drafts_housekeeping();
                    house.storage_housekeeping()
                });
            // "Sync automatically after game exit" (Settings -> Online and privacy -> StarOrg Tools): a cheap
            // check every 20 s that does nothing unless that switch, the network switch and
            // a sign-in are all on.
            std::thread::Builder::new()
                .name("starorg-auto-sync".into())
                .spawn(move || {
                    loop {
                        std::thread::sleep(std::time::Duration::from_secs(20));
                        bg.starorg_auto_tick();
                        // "Send new blueprints automatically" (Dumper's Repo): does nothing
                        // unless both switches are on and a key is saved.
                        bg.dumpers_auto_tick();
                    }
                })
                .expect("cannot start the StarOrg sync watcher");
        });
        (BackendState(b), slot, host, feed, tray, background)
    }
}

/// Device lights reach the shared backend from now on (`crate::devices`).
fn devices_attach(b: &std::sync::Arc<dyn contract::Backend>) {
    let link = crate::plugins::BackendLink::default();
    let _ = link.set(std::sync::Arc::downgrade(b));
    b.devices_runtime().attach(link);
}

/// What the app says, in a message box, when started as root or elevated.
pub const ELEVATED_MESSAGE: &str = "StarOrg Codex does not run as root or as administrator: \
     files it wrote then could be ones only an administrator can fix, and a link planted in \
     your folders could point it at a system file.\n\nClose this and start StarOrg Codex \
     normally (not with sudo or \"Run as administrator\").";

/// What the app says when it could not check whether it runs elevated (Windows: `whoami.exe`
/// did not run, e.g. blocked by AppLocker or WDAC). It refuses then too, to be safe.
pub const ELEVATION_UNKNOWN_MESSAGE: &str = "StarOrg Codex could not check whether it runs \
     as administrator (whoami.exe did not run; a policy such as AppLocker may block it), so it \
     does not start, to be safe.\n\nAllow C:\\Windows\\System32\\whoami.exe for your user, or \
     ask your administrator to.";

/// The message box text for this refusal.
fn elevated_message() -> &'static str {
    if starorg_core::fsutil::elevation_unknown() {
        ELEVATION_UNKNOWN_MESSAGE
    } else {
        ELEVATED_MESSAGE
    }
}

/// Start the GUI. [`gpu::apply`] must already have run (see `main.rs`).
///
/// As root or elevated it refuses to start: a message box and exit, before the backend
/// exists (it tidies caches and can sync at start, so "refuse only the
/// writers" would leave those running elevated). Worker processes never get here: they
/// follow the app that started them, and started by hand they write only to the `--out`
/// folder (or dialog path) they are given.
pub fn run() {
    let context = tauri::generate_context!();
    if starorg_core::fsutil::elevation_blocks_apply() {
        refuse_elevated(context);
        return;
    }
    // Settings from before 0.3 that nothing has moved: stop before the backend creates the
    // new, empty folders (starorg_core::old_folders::waiting).
    #[cfg(not(feature = "mock-backend"))]
    {
        let waiting = starorg_core::old_folders::waiting_now();
        if !waiting.is_empty() {
            stop_for_old_folders(context, waiting);
            return;
        }
    }
    let (state, dialogs, update_host, job_feed, tray_slot, background) = backend();
    // `--minimized` (Settings -> Look and window) and `--overlay` (a key pressed in the game): start
    // without showing the window this once.
    let minimized = deeplink::starts_hidden(&std::env::args_os().collect::<Vec<_>>());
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
        // Close and minimize to the tray, only while a switch is on and the icon is there; the
        // telemetry display's zoom and release, and its close with the main window.
        .on_window_event(|w, e| {
            tray::on_window_event(w, e);
            display::on_window_event(w, e);
        });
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
        // Every job step reaches the window, also from commands that take no progress
        // callback ("Read game data"), with the dataset being read as its detail.
        let handle = app.handle().clone();
        job_feed.set_sink(std::sync::Arc::new(move |p| {
            use tauri::Emitter;
            let _ = handle.emit(contract::types::JOB_EVENT, p);
        }));
        // Settings -> Look and window: the tray icon (only while a switch is on) and how the window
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
        // The telemetry relay (crate::relay): its status goes to the window. Nothing joins a
        // room here: what was left on is asked about first (`settle_launch`), and a share
        // needs a live game stream anyway.
        {
            use tauri::Emitter;
            let b = app.state::<BackendState>().0.clone();
            let handle = app.handle().clone();
            b.relay_host().set_emitter(std::sync::Arc::new(
                move |e: contract::relay::RelayEvent| {
                    let _ = handle.emit(contract::relay::RELAY_EVENT, e);
                },
            ));
            // See my team: the window is told that something changed and asks for it; what
            // happened to a teammate is an alert of this PC's windows only.
            let handle = app.handle().clone();
            b.relay_host()
                .set_team_emitter(std::sync::Arc::new(move || {
                    let _ = handle.emit(contract::relay::RELAY_TEAM_EVENT, ());
                }));
            let weak = std::sync::Arc::downgrade(&b);
            b.relay_host()
                .set_on_teammate(std::sync::Arc::new(move |kind| {
                    if let Some(b) = weak.upgrade() {
                        b.telemetry_host().team_alert(kind);
                    }
                }));
            // The reconnect question and the leave clock: the window reads the status.
            let handle = app.handle().clone();
            b.relay_host().set_ask_emitter(std::sync::Arc::new(move || {
                let _ = handle.emit(contract::relay::RELAY_ASK_EVENT, ());
            }));
            // Before anything may start: a room left on when the app closed is switched off
            // and asked about (or, with "Reconnect by myself", switched on again).
            // With the sandboxed plugin that is done when its gate opens (`relay::slot`).
            #[cfg(not(feature = "relay-plugin"))]
            b.relay_host().settle_launch();
            b.relay_host().sync_telemetry_on(|| b.relay_telemetry_on());
            // Sharing left on in 1.x: off, and the window asks (reads config.toml only).
            b.relay_host().settle_update();
            // A switch left on with nothing set up behind it goes off (may ask the keyring).
            let host = b.relay_host().clone();
            let _ = std::thread::Builder::new()
                .name("starorg-relay-left-on".into())
                .spawn(move || host.settle_left_on());
        }
        // The Plugins list (crate::plugins): the whole list goes to the window after every
        // host pass that changed it.
        {
            use tauri::Emitter;
            let shared = app.state::<BackendState>().0.clone();
            // Weak: the host is the backend's own.
            let b = std::sync::Arc::downgrade(&shared);
            let handle = app.handle().clone();
            shared.plugins_host().set_sink(std::sync::Arc::new(
                move |l: &starorg_plugin_host::PluginList| {
                    let Some(b) = b.upgrade() else {
                        return;
                    };
                    let _ = handle.emit(contract::plugins::PLUGINS_EVENT, b.plugin_list(l));
                    // A plugin's looks, panels and screens came or went: as for a pack.
                    if b.plugins_packages().is_some_and(|p| p.documents_changed()) {
                        let _ = handle.emit(contract::packs::PACKS_EVENT, ());
                    }
                },
            ));
        }
        // The hangar and zone timers' alerts (crate::timers): each that comes due goes to every
        // window, with no stream and no game needed. Off until the player turns a timer's on.
        {
            use tauri::Emitter;
            let handle = app.handle().clone();
            timers::start(
                std::sync::Arc::downgrade(&app.state::<BackendState>().0),
                std::sync::Arc::new(move |a| {
                    let _ = handle.emit(contract::timers::TIMER_ALERTS_EVENT, a);
                }),
            );
            // The same timers as `timers.*` on the signal bus, for the Designer's Timers part.
            timers::signals::start(std::sync::Arc::downgrade(&app.state::<BackendState>().0));
        }
        // Device lights (crate::devices): a device came, went or changed state, or a light's
        // shown state changed; the window reads the list again.
        {
            use tauri::Emitter;
            let b = app.state::<BackendState>().0.clone();
            let handle = app.handle().clone();
            b.devices_runtime().set_sink(std::sync::Arc::new(
                move |e: &contract::devices::DevicesEvent| {
                    let _ = handle.emit(contract::devices::DEVICES_EVENT, e);
                },
            ));
        }
        // The telemetry bridge's stream with the screen closed (off by default): starts here
        // only when Live telemetry and the bridge switch were both left on. Off the start-up
        // path (a first stream of a build reads the schema from the exe).
        {
            let b = app.state::<BackendState>().0.clone();
            // The bridge's routes read through the backend (game data, alert settings); a
            // weak link, so the server never keeps the backend alive.
            let weak: crate::bridge::BackendRef = std::sync::Arc::downgrade(&b) as _;
            b.telemetry_host().bridge().attach_backend(weak.clone());
            // LAN view (crate::lan; nothing happens in a build without it): its served views
            // read through the backend, its pages come from the app's own built files, its
            // pairing requests reach the window.
            {
                use tauri::Emitter;
                let lan = b.telemetry_host().lan();
                lan.attach_backend(weak.clone());
                // A paired device's event stream holds the live stream as the telemetry
                // bridge does (started with the Live page closed, released with the last one).
                let hold = weak.clone();
                lan.set_on_hold(std::sync::Arc::new(move || {
                    if let Some(b) = hold.upgrade() {
                        let _ = b.telemetry_bridge_sync();
                    }
                }));
                // A refused pairing attempt: one Activity line (no code, no address).
                let act = std::sync::Arc::downgrade(&b);
                lan.set_activity(std::sync::Arc::new(move |line: &str, warn: bool| {
                    if let Some(b) = act.upgrade() {
                        b.lan_activity(line, warn);
                    }
                }));
                lan.set_assets(std::sync::Arc::new(crate::lan::assets::TauriAssets(
                    app.handle().clone(),
                )));
                let handle = app.handle().clone();
                lan.set_emitter(std::sync::Arc::new(move |e: contract::lan::LanEvent| {
                    let _ = handle.emit(contract::lan::LAN_EVENT, e);
                }));
            }
            // The stream overlay (crate::overlay; nothing happens in a build without it): its
            // pump reads through the backend, its pages come from the app's own built files.
            {
                use tauri::Emitter;
                let o = b.telemetry_host().overlay();
                o.attach_backend(std::sync::Arc::downgrade(&b) as _);
                // The relay's teammates, for a panel source with its Teammates switch on.
                let team = std::sync::Arc::downgrade(&b);
                o.set_team(move || {
                    team.upgrade()
                        .map(|b| contract::relay::RelayBackend::relay(b.as_ref()).team())
                        .unwrap_or_default()
                });
                // An OBS page's event stream holds the live stream as a LAN view device does
                // (crate::stream_hold: the first page starts it, the last one leaving lets go
                // after the grace).
                let hold = std::sync::Arc::downgrade(&b);
                o.set_on_hold(std::sync::Arc::new(move || {
                    if let Some(b) = hold.upgrade() {
                        let _ = b.telemetry_bridge_sync();
                    }
                }));
                o.set_assets(std::sync::Arc::new(crate::lan::assets::TauriAssets(
                    app.handle().clone(),
                )));
                let handle = app.handle().clone();
                o.set_emitter(std::sync::Arc::new(
                    move |e: contract::overlay::OverlayEvent| {
                        let _ = handle.emit(contract::overlay::OVERLAY_EVENT, e);
                    },
                ));
            }
            // The game overlay (crate::game_overlay): its thread sleeps while its switch is off.
            b.telemetry_host()
                .game_overlay()
                .run(app.handle(), &b, crate::game_overlay::find_game);
            // The global keys (crate::hotkeys): none is held while their switch is off.
            b.hotkeys_host().run(app.handle(), &b);
            let _ = std::thread::Builder::new()
                .name("starorg-telemetry-bridge-sync".into())
                .spawn(move || {
                    let _ = b.telemetry_bridge_sync();
                    // A phone, an OBS page or lights that wait for a game: when the game of
                    // another set-up channel starts, they get that one.
                    let b = std::sync::Arc::downgrade(&b);
                    loop {
                        std::thread::sleep(std::time::Duration::from_secs(5));
                        let Some(b) = b.upgrade() else { return };
                        if b.telemetry_host().closed() {
                            return;
                        }
                        b.telemetry_background_follow();
                    }
                });
        }
        // The `starorg-codex://relay/join` link (crate::deeplink): the one this process was
        // started with, later ones, and the scheme's registration for dev and portable runs.
        // After the tray, so a link brings a window that started hidden to the front.
        deeplink::at_setup(app.handle());
        Ok(())
    })
    .build(context)
    .expect("error while building StarOrg Codex")
    .run(|app, event| {
        // The local MCP server (docs/mcp.md), a live telemetry stream and the telemetry
        // relay's connection stop with the app.
        if let tauri::RunEvent::Exit = event {
            use tauri::Manager;
            let b = app.state::<BackendState>().0.clone();
            // First: its thread reads the stream. It is gone already when the main window closed.
            b.telemetry_host()
                .game_overlay()
                .shutdown(std::time::Duration::from_secs(1));
            contract::relay::RelayBackend::relay_host(b.as_ref()).shutdown();
            // Device lights release every device before the plugin host stops Live telemetry
            // and the device plugin (devices spec D18).
            contract::devices::DeviceBackend::devices_runtime(b.as_ref()).shutdown();
            // The plugin host stops its plugins in reverse start order (MCP, the bridge, Live
            // telemetry), each once, and starts nothing again. The calls below stay: they are
            // no-ops for what the host already stopped and cover a plugin it never started.
            contract::plugins::PluginBackend::plugins_host(b.as_ref()).shutdown();
            let _ = b.set_mcp_enabled(contract::types::McpToggle { enabled: false });
            // For good: the telemetry bridge's own stream and its loopback server stop too,
            // and neither starts again.
            b.telemetry_shutdown();
            let _ = b.telemetry_stop();
        }
    });
}

/// The elevated start: no main window, no backend, no commands; one error message box, then
/// exit with code 1. Also on stderr for a terminal start.
fn refuse_elevated(mut context: tauri::Context<tauri::Wry>) {
    eprintln!(
        "starorg-codex-app: {}",
        starorg_core::fsutil::elevated_refusal()
    );
    context.config_mut().app.windows.clear();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
            let handle = app.handle().clone();
            app.dialog()
                .message(elevated_message())
                .title("StarOrg Codex")
                .kind(MessageDialogKind::Error)
                .show(move |_| handle.exit(1));
            Ok(())
        })
        .build(context)
        .expect("error while building StarOrg Codex")
        .run(|_, _| {});
}

/// The buttons of the old-folders stop ([`stop_for_old_folders`]).
pub const OLD_FOLDERS_QUIT: &str = "Quit";
pub const OLD_FOLDERS_FRESH: &str = "Start fresh anyway";

/// Settings from before 0.3 were never moved ([`starorg_core::old_folders::waiting`]): a
/// message box says what was found and how to keep it, and creates nothing. Quit (or closing
/// it) exits; "Start fresh anyway" asks again, then creates the new folders empty and restarts
/// the app, which then starts normally. The old folders are never read, moved or deleted.
#[cfg(not(feature = "mock-backend"))]
fn stop_for_old_folders(
    mut context: tauri::Context<tauri::Wry>,
    waiting: Vec<starorg_core::appdirs::OldFolder>,
) {
    use starorg_core::old_folders;
    let all = old_folders::find();
    let said = old_folders::stop_notice(&waiting, &all, old_folders::Asker::App);
    eprintln!("starorg-codex-app: {said}");
    context.config_mut().app.windows.clear();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(move |app| {
            use tauri_plugin_dialog::{
                DialogExt, MessageDialogButtons, MessageDialogKind, MessageDialogResult,
            };
            let handle = app.handle().clone();
            app.dialog()
                .message(said)
                .title("StarOrg Codex: old settings found")
                .kind(MessageDialogKind::Warning)
                .buttons(MessageDialogButtons::OkCancelCustom(
                    OLD_FOLDERS_QUIT.into(),
                    OLD_FOLDERS_FRESH.into(),
                ))
                .show_with_result(move |r| {
                    if r != MessageDialogResult::Custom(OLD_FOLDERS_FRESH.into()) {
                        handle.exit(0);
                        return;
                    }
                    let h = handle.clone();
                    handle
                        .dialog()
                        .message(
                            "Start with empty settings? StarOrg Codex creates new, empty \
                             folders and will not show the settings, blueprints and backups in \
                             the old folders. The old folders stay as they are; you can still \
                             move them later (quit StarOrg Codex, move the new folders aside, \
                             then follow the steps again).",
                        )
                        .title("StarOrg Codex: start fresh?")
                        .kind(MessageDialogKind::Warning)
                        .buttons(MessageDialogButtons::OkCancelCustom(
                            OLD_FOLDERS_FRESH.into(),
                            OLD_FOLDERS_QUIT.into(),
                        ))
                        .show(move |yes| {
                            if !yes {
                                h.exit(0);
                                return;
                            }
                            match old_folders::start_fresh(&waiting) {
                                Ok(()) => h.restart(),
                                Err(e) => {
                                    let h2 = h.clone();
                                    h.dialog()
                                        .message(format!("Could not create the new folders: {e}"))
                                        .title("StarOrg Codex")
                                        .kind(MessageDialogKind::Error)
                                        .show(move |_| h2.exit(1));
                                }
                            }
                        });
                });
            Ok(())
        })
        .build(context)
        .expect("error while building StarOrg Codex")
        .run(|_, _| {});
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
