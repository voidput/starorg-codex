//! The link handler (crate::deeplink): the command line, the start-up
//! registration rules, and how each kind of link arrives. Synthetic links and paths
//! only; no window, no registry, no xdg-mime.

use super::*;
use crate::contract::mock::MockBackend;
use std::path::Path;

const LINK: &str = "starorg-codex://open/loot?q=a";
const LINK_B: &str = "starorg-codex://open/loot?q=b";

fn args(a: &[&str]) -> Vec<OsString> {
    a.iter().map(OsString::from).collect()
}

// ---------------------------------------------------------------------------------------
// The command line
// ---------------------------------------------------------------------------------------

#[test]
fn worker_calls_are_workers_and_never_links() {
    for w in WORKER_SUBCOMMANDS {
        assert_eq!(classify(&args(&["app", w, "--p4k", "/x"])), Launch::Worker);
        // A link after a worker name is the worker's (unknown) argument, never a link.
        assert_eq!(classify(&args(&["app", w, LINK])), Launch::Worker);
    }
    // The worker names are exactly the ones worker_main runs.
    assert!(WORKER_SUBCOMMANDS.contains(&"extract-worker"));
    assert!(WORKER_SUBCOMMANDS.contains(&starorg_mcp::worker::WORKER_ARG));
    // worker_main leaves a link launch to the window, and refuses a link as a worker argument
    // without running anything.
    assert_eq!(crate::worker_main(&args(&["app", LINK])), None);
    assert_eq!(crate::worker_main(&args(&["app"])), None);
    assert_eq!(
        crate::worker_main(&args(&["app", "extract-worker", LINK])),
        Some(2)
    );
}

#[test]
fn minimized_and_plain_starts() {
    assert_eq!(
        classify(&args(&["app"])),
        Launch::Window {
            minimized: false,
            link: LinkArg::None
        }
    );
    assert_eq!(
        classify(&args(&["app", "--minimized"])),
        Launch::Window {
            minimized: true,
            link: LinkArg::None
        }
    );
}

#[test]
fn a_link_alone_is_a_link() {
    assert_eq!(
        classify(&args(&["app", LINK])),
        Launch::Window {
            minimized: false,
            link: LinkArg::Link(LINK.into())
        }
    );
    // Any case of the scheme; whether it is a valid one is looked at later.
    assert_eq!(
        classify(&args(&["app", "Starorg-Codex:whatever"])),
        Launch::Window {
            minimized: false,
            link: LinkArg::Link("Starorg-Codex:whatever".into())
        }
    );
}

#[test]
fn a_link_with_other_arguments_is_refused() {
    for a in [
        args(&["app", "--minimized", LINK]),
        args(&["app", LINK, "--minimized"]),
        args(&["app", LINK, "junk"]),
        args(&["app", LINK, LINK_B]),
    ] {
        let Launch::Window { link, .. } = classify(&a) else {
            panic!("{a:?}");
        };
        assert!(matches!(link, LinkArg::WithOthers(_)), "{a:?}");
    }
    let Launch::Window { minimized, link } = classify(&args(&["app", "--minimized", LINK])) else {
        panic!()
    };
    assert!(minimized);
    assert_eq!(link, LinkArg::WithOthers(LINK.len()));
    // Other arguments that are not links: no link.
    assert_eq!(
        classify(&args(&["app", "--safe-gpu", "https://www.example.org"])),
        Launch::Window {
            minimized: false,
            link: LinkArg::None
        }
    );
}

#[test]
fn the_plugin_takes_well_formed_links_and_the_callback_the_rest() {
    assert!(plugin_takes(LINK));
    assert!(plugin_takes("starorg-codex://elsewhere/join?v=1"));
    assert!(plugin_takes("STARORG-CODEX://elsewhere/join?v=1"));
    assert!(!plugin_takes("starorg-codexx://open/loot"));
    assert!(!plugin_takes("starorg-codex"));
    assert!(!plugin_takes("https://www.example.org"));
}

// ---------------------------------------------------------------------------------------
// Registration rules
// ---------------------------------------------------------------------------------------

const OWN: &str = "starorg-codex-app-handler.desktop";

#[test]
fn linux_registers_dev_and_portable_runs_only() {
    let dev = Path::new("/home/someone/src/target/debug/starorg-codex-app");
    assert_eq!(
        linux_decision(dev, false, false, Some("\n"), OWN),
        Registration::Register
    );
    // Ours already: refreshed (the program may have moved).
    assert_eq!(
        linux_decision(dev, false, false, Some(&format!("{OWN}\n")), OWN),
        Registration::Register
    );
    // An installed copy's handler is never taken over.
    assert!(matches!(
        linux_decision(dev, false, false, Some("StarOrg Codex.desktop\n"), OWN),
        Registration::Skip(_)
    ));
    // Packaged installs register through their .desktop file.
    assert!(matches!(
        linux_decision(
            Path::new("/usr/bin/starorg-codex-app"),
            false,
            false,
            Some(""),
            OWN
        ),
        Registration::Skip(_)
    ));
    assert!(matches!(
        linux_decision(
            Path::new("/opt/sc/starorg-codex-app"),
            false,
            false,
            Some(""),
            OWN
        ),
        Registration::Skip(_)
    ));
    // An AppImage registers wherever its mount is.
    assert_eq!(
        linux_decision(
            Path::new("/usr/bin/starorg-codex-app"),
            true,
            false,
            Some(""),
            OWN
        ),
        Registration::Register
    );
    // Flatpak, Snap, or no xdg-mime: nothing.
    assert!(matches!(
        linux_decision(dev, false, true, Some(""), OWN),
        Registration::Skip(_)
    ));
    assert!(matches!(
        linux_decision(dev, false, false, None, OWN),
        Registration::Skip(_)
    ));
}

#[test]
fn windows_never_takes_over_an_installed_handler() {
    let portable = r"D:\Tools\StarOrg\starorg-codex-app.exe";
    let installed = r"C:\Users\someone\AppData\Local\StarOrg Codex\starorg-codex-app.exe";
    let yes = |_: &str| true;
    let no = |_: &str| false;
    assert_eq!(
        windows_decision(false, portable, None, yes),
        Registration::Register
    );
    assert!(matches!(
        windows_decision(false, portable, Some(installed), yes),
        Registration::Skip(_)
    ));
    // The handler names a program that is gone: taken over.
    assert_eq!(
        windows_decision(false, portable, Some(installed), no),
        Registration::Register
    );
    assert!(matches!(
        windows_decision(false, portable, Some(&portable.to_uppercase()), yes),
        Registration::Skip("already registered")
    ));
    // The Store build and anything inside a package: never.
    assert!(matches!(
        windows_decision(true, portable, None, yes),
        Registration::Skip(_)
    ));
    assert!(matches!(
        windows_decision(
            false,
            r"C:\Program Files\WindowsApps\Example.StarOrgCodex_1.3.1.0_x64__abc\starorg-codex-app.exe",
            None,
            yes
        ),
        Registration::Skip(_)
    ));
}

#[test]
fn the_program_in_a_shell_open_command() {
    assert_eq!(
        command_program(r#""C:\a b\starorg-codex-app.exe" "%1""#),
        Some(r"C:\a b\starorg-codex-app.exe")
    );
    assert_eq!(
        command_program(r#"C:\x\app.exe "%1""#),
        Some(r"C:\x\app.exe")
    );
    assert_eq!(command_program(r#""""#), None);
    assert_eq!(command_program(""), None);
}

// ---------------------------------------------------------------------------------------
// The scheme in every place
// ---------------------------------------------------------------------------------------

#[test]
fn the_scheme_is_the_same_everywhere() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let conf: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(root.join("tauri.conf.json")).unwrap())
            .unwrap();
    assert_eq!(
        conf["plugins"]["deep-link"]["desktop"]["schemes"],
        serde_json::json!([SCHEME])
    );
    let desktop = std::fs::read_to_string(root.join("linux/starorg-codex-app.desktop")).unwrap();
    assert!(desktop.contains(&format!("MimeType=x-scheme-handler/{SCHEME};")));
    assert!(desktop.contains("Exec=starorg-codex-app %u"));
    let msix = std::fs::read_to_string(root.join("../scripts/msix.ts")).unwrap();
    assert!(msix.contains(&format!("URL_SCHEME = '{SCHEME}'")));
    // The strictest Store schema rule: [a-z][-a-z0-9.+]{1,38}.
    assert!(SCHEME.len() >= 2 && SCHEME.len() <= 39);
    assert!(SCHEME.starts_with(|c: char| c.is_ascii_lowercase()));
    assert!(
        SCHEME
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "-.+".contains(c))
    );
}

#[test]
fn no_webview_permission_for_the_link_plugins() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let caps = std::fs::read_to_string(root.join("capabilities/default.json")).unwrap();
    assert!(!caps.contains("deep-link") && !caps.contains("single-instance"));
}

// ---------------------------------------------------------------------------------------
// Stream overlay links (acting on them: contract/tests_overlay.rs)
// ---------------------------------------------------------------------------------------

#[test]
fn exactly_three_overlay_links_exist() {
    assert_eq!(
        parse_overlay_link("starorg-codex://overlay/sample"),
        Ok(OverlayLink::Sample)
    );
    assert_eq!(
        parse_overlay_link("starorg-codex://overlay/sample-off"),
        Ok(OverlayLink::SampleOff)
    );
    assert_eq!(
        parse_overlay_link(" STARORG-CODEX://OVERLAY/test-alert\n"),
        Ok(OverlayLink::TestAlert)
    );
    for bad in [
        "starorg-codex://overlay",
        "starorg-codex://overlay/",
        "starorg-codex://overlay/Sample",
        "starorg-codex://overlay/sample/",
        "starorg-codex://overlay/sample/extra",
        "starorg-codex://overlay/enable",
        "starorg-codex://overlay/configure?enabled=true&port=1",
        "starorg-codex://overlay/sample?on=false",
        "starorg-codex://overlay/sample?",
        "starorg-codex://overlay/sample#x",
        "starorg-codex://overlay:8768/sample",
        "starorg-codex://user@overlay/sample",
        "starorg-codex://overlays/sample",
        "starorg-codex://elsewhere/sample",
        "starorg-codex:overlay/sample",
        "https://overlay/sample",
    ] {
        assert!(parse_overlay_link(bad).is_err(), "{bad}");
    }
    let long = format!("starorg-codex://overlay/sample{}", " ".repeat(MAX_LINK));
    assert_eq!(parse_overlay_link(&long), Err("it is too long"));
}

#[test]
fn only_the_overlay_host_is_an_overlay_link() {
    for l in [
        "starorg-codex://overlay",
        "starorg-codex://overlay/sample",
        "StarOrg-Codex://Overlay/anything?a=x",
        "starorg-codex://overlay?x",
        "starorg-codex://overlay#x",
        " starorg-codex://overlay/test-alert ",
    ] {
        assert!(is_overlay_link(l), "{l}");
    }
    for l in [
        LINK,
        "starorg-codex://overlays/sample",
        "starorg-codex://overlay.example/sample",
        "starorg-codex://overlay:1/sample",
        "starorg-codex://elsewhere/join?x=starorg-codex://overlay/sample",
        "starorg-codex:overlay/sample",
        "",
    ] {
        assert!(!is_overlay_link(l), "{l}");
    }
    // The plugin hands every one of the three over itself (one arrival per launch).
    assert!(plugin_takes("starorg-codex://overlay/sample"));
}

/// Three words and no more: a link or a path beside the flag is a launch like any other.
#[test]
fn the_overlay_flag_is_read_exactly() {
    use crate::game_overlay::Switch;
    for (word, s) in [
        ("toggle", Switch::Toggle),
        ("show", Switch::Show),
        ("hide", Switch::Hide),
    ] {
        let a = args(&["app", "--overlay", word]);
        assert_eq!(classify(&a), Launch::Overlay(s));
    }
    for a in [
        &["app", "--overlay"][..],
        &["app", "--overlay", "on"],
        &["app", "--overlay", "TOGGLE"],
        &["app", "--overlay", "toggle", LINK],
        &["app", "--overlay=toggle"],
        &["app", "toggle", "--overlay"],
    ] {
        assert!(!matches!(classify(&args(a)), Launch::Overlay(_)), "{a:?}");
    }
}

/// Pressed in the game with the app not running, the key must not put the app over it.
#[test]
fn a_first_launch_by_the_overlay_flag_shows_no_window() {
    for word in ["toggle", "show", "hide"] {
        assert!(starts_hidden(&args(&["app", "--overlay", word])));
    }
    assert!(starts_hidden(&args(&["app", "--minimized"])));
    assert!(starts_hidden(&args(&["app", "--safe-gpu", "--minimized"])));
    for a in [&["app"][..], &["app", LINK], &["app", "--overlay", "on"]] {
        assert!(!starts_hidden(&args(a)), "{a:?}");
    }
}

// ---------------------------------------------------------------------------------------
// A ship list through the app shell (crate::fleetlink)
// ---------------------------------------------------------------------------------------

const SHIPS: &str = "starorg-codex://fleet/import?ships=Arrow,2x%20Kite";

/// The app without a window, and how often each link event was sent.
struct Shell {
    app: tauri::App<tauri::test::MockRuntime>,
    fleet: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    open: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    seen: std::sync::atomic::AtomicUsize,
}

impl Shell {
    fn new() -> Self {
        use crate::contract::open::{FLEET_LINK_EVENT, OPEN_LINK_EVENT};
        use std::sync::atomic::Ordering;
        use tauri::Listener;
        use tauri::test::{mock_builder, mock_context, noop_assets};
        let app = crate::builder(
            mock_builder(),
            crate::commands::DiscoveryConfig::default(),
            crate::contract::BackendState::new(MockBackend::default()),
        )
        .build(mock_context(noop_assets()))
        .unwrap();
        let count = |event: &str| {
            let n = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let seen = n.clone();
            app.listen_any(event, move |_| {
                seen.fetch_add(1, Ordering::SeqCst);
            });
            n
        };
        let (fleet, open) = (count(FLEET_LINK_EVENT), count(OPEN_LINK_EVENT));
        let s = Shell {
            app,
            fleet,
            open,
            seen: Default::default(),
        };
        s.log();
        s
    }

    /// Another start with this link, as the plugins hand it over: the open-url event for a URL
    /// they take, then the single-instance callback.
    fn second_instance(&self, link: &str) {
        if let Ok(u) = tauri::Url::parse(link)
            && u.scheme() == SCHEME
        {
            on_url(self.app.handle(), u.as_str());
        }
        on_second_instance(self.app.handle(), vec!["app".into(), link.into()]);
    }

    /// What the page would fetch.
    fn list(&self) -> Option<Vec<String>> {
        use tauri::Manager;
        self.app
            .state::<crate::openlink::PendingOpen<crate::contract::open::FleetLink>>()
            .take_at(Instant::now())
            .map(|l| l.ships)
    }

    fn open_link(&self) -> Option<crate::contract::open::OpenLink> {
        use tauri::Manager;
        self.app
            .state::<crate::openlink::PendingOpen>()
            .take_at(Instant::now())
    }

    /// Events sent so far: ship lists, open links.
    fn events(&self) -> (usize, usize) {
        use std::sync::atomic::Ordering::SeqCst;
        (self.fleet.load(SeqCst), self.open.load(SeqCst))
    }

    /// The Activity lines since the last look.
    fn log(&self) -> Vec<String> {
        use std::sync::atomic::Ordering::SeqCst;
        let all = backend(self.app.handle()).unwrap().activity(1000).unwrap();
        let seen = self.seen.swap(all.len(), SeqCst);
        let new = all.len() - seen;
        all.into_iter().take(new).rev().map(|e| e.message).collect()
    }
}

#[test]
fn a_ship_list_from_a_second_start_is_one_arrival() {
    let s = Shell::new();
    s.second_instance(SHIPS);
    assert_eq!(s.events(), (1, 0));
    // The same link again before the page fetched it: the same arrival.
    s.second_instance(SHIPS);
    assert_eq!(s.events(), (1, 0));
    let log = s.log();
    assert_eq!(log.len(), 1, "{log:?}");
    assert!(log[0].starts_with("Link: a ship list with 2 entries"));
    assert_eq!(s.list().unwrap(), ["Arrow", "2x Kite"]);
    assert_eq!(s.list(), None, "taken once");
    s.second_instance(SHIPS);
    assert_eq!(s.events(), (2, 0), "clicked again after it was taken");
}

#[test]
fn a_ship_list_is_read_as_it_was_sent_on_every_path() {
    // The plugin's form of these is a valid link; what was sent is none.
    for raw in [
        "starorg-codex://fleet/x/../import?ships=Arrow",
        "starorg-codex://fleet:/import?ships=Arrow",
        "starorg-codex://@fleet/import?ships=Arrow",
        "starorg-codex://user@fleet/import?ships=Arrow",
        "starorg-codex://fleet:80/import?ships=Arrow",
    ] {
        let s = Shell::new();
        s.second_instance(raw);
        let url = tauri::Url::parse(raw).unwrap();
        for link in first_links(raw.into(), Some(vec![url])) {
            deliver(s.app.handle(), &link);
        }
        assert_eq!((s.events(), s.list()), ((0, 0), None), "{raw}");
        let log = s.log();
        assert_eq!(log.len(), 2, "one line per start: {log:?}");
        for l in log {
            assert!(l.starts_with("Link: a ship list link was ignored"), "{l}");
            assert!(!l.contains("Arrow"));
        }
    }
}

#[test]
fn a_cold_start_with_a_ship_list_holds_it_for_the_page() {
    let s = Shell::new();
    let links = first_links(SHIPS.into(), Some(vec![tauri::Url::parse(SHIPS).unwrap()]));
    assert_eq!(links, [SHIPS]);
    deliver(s.app.handle(), &links[0]);
    assert_eq!(s.events(), (1, 0));
    assert_eq!(s.list().unwrap().len(), 2);
    // Other links keep the plugin's form; one it does not take is read as it is.
    let open = "STARORG-CODEX://open/loot?q=a b";
    let url = tauri::Url::parse(open).unwrap();
    assert_eq!(
        first_links(open.into(), Some(vec![url.clone()])),
        [url.as_str()]
    );
    assert_eq!(
        first_links("starorg-codex:x".into(), None),
        ["starorg-codex:x"]
    );
}

/// A kind of link the app does not have: one line that tells nothing of it, and the window is not
/// told.
#[test]
fn an_unknown_link_is_ignored_with_one_line() {
    let s = Shell::new();
    let long = format!("starorg-codex://secret/{}", "y".repeat(2 * MAX_LINK));
    for raw in [
        "starorg-codex://secret/join?v=1&room=secret",
        "starorg-codex://",
        &long,
    ] {
        s.second_instance(raw);
        let line = dropped_line(raw.len(), Dropped::Unknown);
        assert!(!line.contains("secret"), "{line}");
        assert_eq!(s.log(), [line]);
    }
    assert_eq!(s.events(), (0, 0));
    assert!(s.list().is_none() && s.open_link().is_none());
}

#[test]
fn open_and_place_links_still_go_their_own_way() {
    let s = Shell::new();
    s.second_instance("starorg-codex://open/loot?q=a");
    assert_eq!(s.events(), (0, 1));
    assert_eq!(s.open_link().unwrap().q, "a");
    // A place link, valid or not, is never a ship list.
    s.second_instance("starorg-codex://nav/go?nonsense=1");
    assert_eq!(s.events(), (0, 1));
    assert_eq!(s.list(), None);
    assert!(s.log().iter().all(|l| !l.contains("ship list")));
}

// ---------------------------------------------------------------------------------------
// A plugin link through the app shell (crate::pluginlink)
// ---------------------------------------------------------------------------------------

/// This build has no sandboxed plugin, so no link finds one. What can be seen from outside is
/// the same for every link that is counted: the window comes forward before one is looked for.
#[test]
fn a_plugin_link_is_one_arrival_and_leaves_one_quiet_line() {
    use crate::contract::plugin_links::{PLUGIN_LINK_EVENT, PluginLinkPending};
    use crate::pluginlink::{LinkDesk, PER_MINUTE};
    use std::sync::mpsc::channel;
    use tauri::{Listener, Manager};
    let s = Shell::new();
    let (tx, rx) = channel();
    let tx = std::sync::Mutex::new(tx);
    s.app.listen_any(PLUGIN_LINK_EVENT, move |e| {
        tx.lock().unwrap().send(e.payload().to_string()).unwrap();
    });
    let wait = || rx.recv_timeout(Duration::from_secs(20)).unwrap();
    let desk = s.app.state::<LinkDesk>().inner().clone();
    for link in [
        "starorg-codex://plugin/org.example.secret/show?a=secret",
        "starorg-codex://plugin/org.example.secret/show",
    ] {
        s.second_instance(link);
        assert_eq!(wait(), "null", "the event says nothing");
        assert_eq!(
            desk.pending(Instant::now()),
            Some(PluginLinkPending::Ignored)
        );
        let log = s.log();
        assert_eq!(log.len(), 1, "{log:?}");
        assert!(
            log[0].starts_with("Plugin link: ") && !log[0].contains("secret"),
            "{log:?}"
        );
    }
    // One that does not read as a plugin link is counted, and gets no further than its line.
    for link in [
        "starorg-codex://plugin/x/../org.example.secret/show",
        "starorg-codex://user@plugin/org.example.secret/show",
        "starorg-codex://plugin:80/org.example.secret/show?secret=%zz",
    ] {
        s.second_instance(link);
        let log = s.log();
        assert_eq!(log.len(), 1, "{log:?}");
        assert!(
            log[0].starts_with("Plugin link: one was ignored (") && !log[0].contains("secret"),
            "{log:?}"
        );
        assert_eq!(desk.pending(Instant::now()), None);
    }
    assert!(rx.try_recv().is_err(), "the window is not told");
    assert_eq!(s.events(), (0, 0));
    // More than a few in a minute do nothing at all; one line says so.
    for _ in 5..PER_MINUTE {
        s.second_instance("starorg-codex://plugin/org.example.a/show");
        wait();
    }
    s.log();
    for _ in 0..20 {
        s.second_instance("starorg-codex://plugin/org.example.a/show");
    }
    assert_eq!(s.log(), [crate::pluginlink::OVER_LINE]);
    assert!(rx.recv_timeout(Duration::from_millis(100)).is_err());
}

/// The strict check needs the text as it was sent: the URL parser would repair it first.
#[test]
fn a_plugin_link_is_read_as_it_was_sent() {
    let raw = "starorg-codex://plugin/x/../org.example.a/show";
    let url = tauri::Url::parse(raw).unwrap();
    assert_eq!(url.as_str(), "starorg-codex://plugin/org.example.a/show");
    assert!(command_line_only(raw) && command_line_only(url.as_str()));
    assert_eq!(first_links(raw.into(), Some(vec![url])), [raw]);
}
