//! The link handler (crate::deeplink): the pending-link store, the command line, the
//! start-up registration rules, and that a link turns nothing on. Synthetic links and paths
//! only; no window, no registry, no xdg-mime.

use super::*;
use crate::contract::mock::MockBackend;
use crate::contract::relay::{RelayBackend, RelayGroups, RelayLinkRequest, RelaySettings};
use crate::contract::telemetry::TelemetryBackend;
use std::path::Path;

const LINK: &str = "starorg-codex://relay/join?v=1&relay=https%3A%2F%2Frelay.example.org&room=alpha&invite=0123456789abcdef0123456789abcdef";
const LINK_B: &str = "starorg-codex://relay/join?v=1&relay=https%3A%2F%2Frelay.example.net&room=bravo&invite=fedcba9876543210fedcba9876543210";
const INVITE: &str = "0123456789abcdef0123456789abcdef";

fn args(a: &[&str]) -> Vec<OsString> {
    a.iter().map(OsString::from).collect()
}

// ---------------------------------------------------------------------------------------
// The pending link
// ---------------------------------------------------------------------------------------

#[test]
fn the_latest_link_wins() {
    let p = PendingLinks::default();
    let t = Instant::now();
    assert_eq!(p.offer_at(LINK.into(), t), Offer::New);
    assert_eq!(
        p.offer_at(LINK_B.into(), t + Duration::from_secs(1)),
        Offer::New
    );
    assert_eq!(
        p.take_at(t + Duration::from_secs(2)).as_deref(),
        Some(LINK_B)
    );
}

#[test]
fn the_same_link_twice_is_one_arrival() {
    // The single-instance callback and the plugin's open-url event see one launch.
    let p = PendingLinks::default();
    let t = Instant::now();
    assert_eq!(p.offer_at(LINK.into(), t), Offer::New);
    assert_eq!(p.offer_at(LINK.into(), t), Offer::Same);
    // Once fetched, the same link clicked again is a new arrival.
    assert!(p.take_at(t).is_some());
    assert_eq!(p.offer_at(LINK.into(), t), Offer::New);
}

#[test]
fn a_pending_link_expires_after_ten_minutes() {
    let p = PendingLinks::default();
    let t = Instant::now();
    p.offer_at(LINK.into(), t);
    assert!(p.is_pending_at(t + PENDING_TTL - Duration::from_secs(1)));
    assert!(!p.is_pending_at(t + PENDING_TTL));
    assert_eq!(p.take_at(t + PENDING_TTL), None);
    // An expired link offered again is new.
    p.offer_at(LINK.into(), t);
    assert_eq!(p.offer_at(LINK.into(), t + PENDING_TTL), Offer::New);
}

#[test]
fn fetching_or_dismissing_clears_it() {
    let p = PendingLinks::default();
    let t = Instant::now();
    p.offer_at(LINK.into(), t);
    assert_eq!(p.take_at(t).as_deref(), Some(LINK));
    assert_eq!(p.take_at(t), None, "cleared when fetched");
    p.offer_at(LINK.into(), t);
    p.dismiss();
    assert!(!p.is_pending_at(t));
    assert_eq!(p.take_at(t), None, "cleared when dismissed");
}

// ---------------------------------------------------------------------------------------
// Checking a link
// ---------------------------------------------------------------------------------------

#[test]
fn only_a_valid_join_link_is_held() {
    assert_eq!(check_link(LINK).as_deref(), Ok(LINK));
    assert_eq!(check_link(&format!("  {LINK}\n")).as_deref(), Ok(LINK));
    // The URL parser's form: the same link from argv and from the plugin compare equal.
    assert_eq!(
        check_link(&LINK.replacen("starorg-codex", "STARORG-CODEX", 1)).as_deref(),
        Ok(LINK)
    );
    for bad in [
        "",
        "https://relay.example.org/#room=alpha",
        "starorg-codex://relay/join?v=2&relay=https%3A%2F%2Frelay.example.org&room=alpha&invite=0123456789abcdef0123456789abcdef",
        "starorg-codex://relay/join?v=1&relay=http%3A%2F%2Frelay.example.org&room=alpha&invite=0123456789abcdef0123456789abcdef",
        "starorg-codex://relay/join?v=1&relay=https%3A%2F%2Frelay.example.org&room=alpha&invite=nothex",
        "starorg-codex://relay/joinx?v=1&relay=https%3A%2F%2Frelay.example.org&room=alpha&invite=0123456789abcdef0123456789abcdef",
    ] {
        assert!(check_link(bad).is_err(), "{bad}");
    }
}

#[test]
fn oversize_input_is_refused_before_parsing() {
    let huge = format!("{LINK}&pad={}", "x".repeat(MAX_LINK));
    assert_eq!(check_link(&huge), Err(Dropped::TooLong));
    assert_eq!(check_link(&"x".repeat(1 << 20)), Err(Dropped::TooLong));
}

#[test]
fn the_activity_line_gives_length_and_reason_only() {
    let host = MockBackend::default()
        .with_relay_available(true)
        .relay_host()
        .clone();
    let bad = "starorg-codex://relay/join?v=1&relay=https%3A%2F%2Fsecret-host.example.org&room=secret-room&invite=nothex";
    assert!(!receive_at(&host, bad, Instant::now()));
    let huge = format!("{LINK}&pad={}", "y".repeat(4000));
    assert!(!receive_at(&host, &huge, Instant::now()));
    let lines: Vec<String> = host.take_log().into_iter().map(|(_, l)| l).collect();
    assert_eq!(lines.len(), 2, "one line per dropped link: {lines:?}");
    assert!(lines[0].contains(&format!("({} characters)", bad.len())));
    assert!(lines[1].contains(&format!("({} characters)", huge.len())));
    assert!(lines[1].contains("too long"));
    for l in &lines {
        for part in [
            "secret-host",
            "secret-room",
            "nothex",
            "starorg-codex://",
            "yyyy",
        ] {
            assert!(!l.contains(part), "{part} in {l}");
        }
    }
    assert!(!host.links().is_pending_at(Instant::now()));
    // A valid link: held, one line, without the link.
    assert!(receive_at(&host, LINK, Instant::now()));
    assert!(
        !receive_at(&host, LINK, Instant::now()),
        "the same link again"
    );
    let lines: Vec<String> = host.take_log().into_iter().map(|(_, l)| l).collect();
    assert_eq!(lines.len(), 1);
    assert!(!lines[0].contains(INVITE) && !lines[0].contains("alpha"));
}

// ---------------------------------------------------------------------------------------
// A link turns nothing on
// ---------------------------------------------------------------------------------------

#[test]
fn a_link_enables_nothing_and_needs_the_users_confirmation() {
    let b = MockBackend::default().with_relay_available(true);
    let host = b.relay_host().clone();
    assert!(receive_at(&host, LINK, Instant::now()));
    // Held only: settings, door, sign-in and Live telemetry as before.
    let s = b.relay_host().settled_status();
    assert_eq!(s.settings, RelaySettings::default());
    assert_eq!(s.door, None);
    assert!(!s.sign_in.signed_in && !s.telemetry_on);
    assert!(!b.telemetry_status().unwrap().settings.enabled);

    // The UI fetches it for the dialog: the view never has the invite code.
    let p = b.relay_pending_link().unwrap().expect("pending");
    assert_eq!(p.link, LINK);
    let join = p.check.join.expect("a join view");
    assert_eq!(join.host, "relay.example.org");
    assert!(!serde_json::to_string(&join).unwrap().contains(INVITE));
    assert!(b.relay_pending_link().unwrap().is_none(), "cleared");
    // Fetching changed nothing either.
    let s = b.relay_host().settled_status();
    assert_eq!(s.settings, RelaySettings::default());
    assert!(!s.settings.enabled);
    assert_eq!(s.settings.groups, RelayGroups::none());

    // Dismissed: gone, nothing saved.
    assert!(receive_at(&host, LINK_B, Instant::now()));
    b.relay_dismiss_link().unwrap();
    assert!(b.relay_pending_link().unwrap().is_none());
    assert_eq!(b.relay_status().unwrap().settings, RelaySettings::default());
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
    // Any case of the scheme; validity is check_link's job.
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
        classify(&args(&["app", "--safe-gpu", "https://relay.example.org"])),
        Launch::Window {
            minimized: false,
            link: LinkArg::None
        }
    );
}

#[test]
fn the_plugin_takes_well_formed_links_and_the_callback_the_rest() {
    assert!(plugin_takes(LINK));
    assert!(plugin_takes("starorg-codex://relay/join?v=1"));
    assert!(plugin_takes("STARORG-CODEX://relay/join?v=1"));
    assert!(!plugin_takes("starorg-codexx://relay/join"));
    assert!(!plugin_takes("starorg-codex"));
    assert!(!plugin_takes("https://relay.example.org"));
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
// A build without the relay
// ---------------------------------------------------------------------------------------

#[test]
fn without_the_relay_a_link_is_ignored_with_one_line() {
    let b = MockBackend::default().with_relay_available(false);
    let host = b.relay_host().clone();
    assert!(!receive_at(&host, LINK, Instant::now()), "not held");
    assert!(!host.links().is_pending_at(Instant::now()));
    let lines: Vec<String> = host.take_log().into_iter().map(|(_, l)| l).collect();
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains("not available in this version"));
    assert!(lines[0].contains(&format!("({} characters)", LINK.len())));
    assert!(!lines[0].contains(INVITE) && !lines[0].contains("alpha"));
    // Nothing for the dialog, nothing changed.
    assert!(b.relay_pending_link().unwrap().is_none());
    let s = b.relay_host().settled_status();
    assert!(!s.available);
    assert_eq!(s.settings, RelaySettings::default());
    assert!(
        b.relay_accept_join(RelayLinkRequest { link: LINK.into() })
            .is_err()
    );
}

// ---------------------------------------------------------------------------------------
// The docs follow the release switch
// ---------------------------------------------------------------------------------------

/// No shipped build has the relay since 2.3 (owner, 2026-12-30): the pages that explain it say so
/// where they start on it, and that the separate plugin is not out yet.
#[test]
fn the_pages_say_the_relay_left_the_app() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let app = std::fs::read_to_string(root.join("app/src-tauri/Cargo.toml")).unwrap();
    let default = app.lines().find(|l| l.starts_with("default =")).unwrap();
    assert!(!default.contains("relay"), "{default}");
    assert!(default.contains("\"lan\"") && default.contains("\"overlay\""));
    for (page, heading) in [
        ("user-guide.md", "### Share with a relay\n"),
        ("privacy.md", "## Telemetry relay (off by default)\n"),
    ] {
        let text = std::fs::read_to_string(root.join("docs").join(page)).expect(page);
        let text = text.replace("\r\n", "\n");
        let part = text.split_once(heading).expect(page).1.trim_start();
        assert!(
            part.starts_with("**Not in this version.** The relay left the app in 2.3"),
            "docs/{page}"
        );
        let first: String = part.chars().take(1200).collect();
        assert!(first.contains("not out yet"), "docs/{page}");
    }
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
        "starorg-codex://relay/sample",
        "starorg-codex:overlay/sample",
        "https://overlay/sample",
    ] {
        assert!(parse_overlay_link(bad).is_err(), "{bad}");
    }
    let long = format!("starorg-codex://overlay/sample{}", " ".repeat(MAX_LINK));
    assert_eq!(parse_overlay_link(&long), Err("it is too long"));
}

#[test]
fn an_overlay_link_is_never_read_as_a_join_link() {
    for l in [
        "starorg-codex://overlay",
        "starorg-codex://overlay/sample",
        "StarOrg-Codex://Overlay/anything?relay=x",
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
        "starorg-codex://relay/join?x=starorg-codex://overlay/sample",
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
        Shell { app, fleet, open }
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

    fn log(&self) -> Vec<String> {
        let host = host(self.app.handle()).unwrap();
        host.take_log().into_iter().map(|(_, l)| l).collect()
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
