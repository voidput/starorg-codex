//! The open link (crate::openlink): the strict parser, the routing test, the pending link and
//! the Activity lines, and that the TS mirror names the same screens and event. Synthetic links
//! only; no window.

use super::*;
use crate::contract::types::LogLevel;
use std::path::Path;
use std::time::Duration;

fn ok(link: &str) -> OpenLink {
    parse_open_link(link).unwrap_or_else(|e| panic!("{link}: {e:?}"))
}

fn link(screen: OpenScreen, q: &str) -> OpenLink {
    OpenLink {
        screen,
        q: q.into(),
    }
}

// ---------------------------------------------------------------------------------------
// The parser
// ---------------------------------------------------------------------------------------

#[test]
fn accepts_the_documented_examples() {
    assert_eq!(
        ok("starorg-codex://open/blueprints?q=P8-AR%20Rifle"),
        link(OpenScreen::Blueprints, "P8-AR Rifle")
    );
    assert_eq!(
        ok("starorg-codex://open/mining?q=Quantainium"),
        link(OpenScreen::Mining, "Quantainium")
    );
    assert_eq!(
        ok("starorg-codex://open/loot?q=Compboard"),
        link(OpenScreen::Loot, "Compboard")
    );
}

#[test]
fn every_screen_name_is_accepted() {
    for s in OpenScreen::ALL {
        let l = ok(&format!("starorg-codex://open/{}?q=x", s.name()));
        assert_eq!(l.screen, s);
        assert_eq!(OpenScreen::from_name(s.name()), Some(s));
    }
    assert_eq!(
        ok("starorg-codex://open/missions").screen,
        OpenScreen::Missions
    );
}

#[test]
fn accepted_forms() {
    for (raw, want) in [
        // No query, an empty one, an empty q: the screen only.
        ("starorg-codex://open/wikelo", link(OpenScreen::Wikelo, "")),
        ("starorg-codex://open/wikelo?", link(OpenScreen::Wikelo, "")),
        (
            "starorg-codex://open/wikelo?q=",
            link(OpenScreen::Wikelo, ""),
        ),
        (
            "starorg-codex://open/wikelo?q=%20%20",
            link(OpenScreen::Wikelo, ""),
        ),
        // Form decoding: `+` is a space; trimmed; Unicode kept.
        (
            "starorg-codex://open/shops?q=+Medical+Pen+",
            link(OpenScreen::Shops, "Medical Pen"),
        ),
        (
            "starorg-codex://open/commodities?q=%C3%A9lan%20%26%20co",
            link(OpenScreen::Commodities, "élan & co"),
        ),
        // Scheme, host and screen in any case; the whole link trimmed.
        (
            "  STARORG-CODEX://OPEN/Blueprints?q=Arclight  ",
            link(OpenScreen::Blueprints, "Arclight"),
        ),
        ("Starorg-Codex://Open/LOOT?q=a", link(OpenScreen::Loot, "a")),
    ] {
        assert_eq!(ok(raw), want, "{raw}");
    }
}

#[test]
fn the_search_is_at_most_200_characters() {
    let q = "é".repeat(MAX_QUERY); // 400 bytes, 200 characters
    let enc: String = q.bytes().map(|b| format!("%{b:02X}")).collect();
    assert_eq!(
        ok(&format!("starorg-codex://open/loot?q={enc}")).q,
        q,
        "characters are counted, not bytes"
    );
    let long = "a".repeat(MAX_QUERY + 1);
    assert_eq!(
        parse_open_link(&format!("starorg-codex://open/loot?q={long}")),
        Err(OpenRefusal::QueryTooLong)
    );
    // Counted after trimming.
    assert!(
        parse_open_link(&format!(
            "starorg-codex://open/loot?q=%20{}%20",
            "a".repeat(MAX_QUERY)
        ))
        .is_ok()
    );
}

#[test]
fn an_oversize_link_is_refused_before_parsing() {
    let raw = format!(
        "starorg-codex://open/loot?q={}",
        "a".repeat(crate::deeplink::MAX_LINK)
    );
    assert_eq!(parse_open_link(&raw), Err(OpenRefusal::TooLong));
}

#[test]
fn unknown_screens_are_refused() {
    for raw in [
        "starorg-codex://open",
        "starorg-codex://open/",
        "starorg-codex://open/?q=x",
        "starorg-codex://open/settings?q=x",
        "starorg-codex://open/tele-missions",
        "starorg-codex://open/strings?q=x",
        "starorg-codex://open/blueprints/?q=x",
        "starorg-codex://open/blueprints/extra",
        "starorg-codex://open//blueprints",
        "starorg-codex://open/blue%70rints",
        "starorg-codex://open/blueprints%00",
    ] {
        assert_eq!(
            parse_open_link(raw),
            Err(OpenRefusal::UnknownScreen),
            "{raw}"
        );
    }
}

#[test]
fn parameters_other_than_q_are_refused() {
    for raw in [
        "starorg-codex://open/loot?q=a&x=1",
        "starorg-codex://open/loot?x=1",
        "starorg-codex://open/loot?Q=a",
        "starorg-codex://open/loot?q=a&apply=1",
        "starorg-codex://open/loot?q=a&",
    ] {
        let r = parse_open_link(raw);
        // A trailing `&` is an empty pair the decoder drops: accepted, nothing extra.
        if raw.ends_with('&') {
            assert_eq!(r, Ok(link(OpenScreen::Loot, "a")), "{raw}");
        } else {
            assert_eq!(r, Err(OpenRefusal::ExtraParameter), "{raw}");
        }
    }
    assert_eq!(
        parse_open_link("starorg-codex://open/loot?q=a&q=b"),
        Err(OpenRefusal::DuplicateQuery)
    );
}

#[test]
fn control_and_invisible_characters_are_refused() {
    for q in [
        "a%00b",
        "a%0Ab",
        "%1B[31m",
        "a%7Fb",
        "a%C2%85b",
        "a%E2%80%AEb",
        "a%E2%80%8Bb",
        "%EF%BB%BFa",
    ] {
        assert_eq!(
            parse_open_link(&format!("starorg-codex://open/loot?q={q}")),
            Err(OpenRefusal::BadCharacters),
            "{q}"
        );
    }
    // A raw newline or tab in the link is stripped by the URL parser, never decoded into q.
    assert_eq!(ok("starorg-codex://open/loot?q=a\tb").q, "ab");
}

#[test]
fn other_links_are_not_open_links() {
    for raw in [
        "",
        "starorg-codex:open/loot",
        "starorg-codex://relay/join?v=1",
        "starorg-codex://opener/loot",
        "starorg-codex://open:8080/loot",
        "starorg-codex://user@open/loot",
        "starorg-codex://user:pw@open/loot",
        "starorg-codex://open/loot#q=a",
        "starorg-codex://open/loot?q=a#x",
        "https://open/loot?q=a",
        "other://open/loot?q=a",
        "not a link",
    ] {
        assert_eq!(
            parse_open_link(raw),
            Err(OpenRefusal::NotAnOpenLink),
            "{raw}"
        );
    }
}

#[test]
fn routing_picks_the_open_host_only() {
    for raw in [
        "starorg-codex://open/loot?q=a",
        "starorg-codex://open",
        "starorg-codex://open?q=a",
        "starorg-codex://open#x",
        "  STARORG-CODEX://OPEN/loot",
        // Routed here, then refused here (not a relay link either).
        "starorg-codex://open/settings",
    ] {
        assert!(is_open_link(raw), "{raw}");
    }
    for raw in [
        "starorg-codex://relay/join?v=1",
        "starorg-codex://opener/loot",
        "starorg-codex://open.example/loot",
        "starorg-codex:open/loot",
        "https://open/loot",
        "starorg-codex://",
    ] {
        assert!(!is_open_link(raw), "{raw}");
    }
    // A relay join link is never an open link, and the relay parser refuses open links.
    assert!(starorg_relay::parse_join_link("starorg-codex://open/loot?q=a").is_err());
}

#[test]
fn the_link_payload_is_screen_and_q() {
    let v = serde_json::to_value(link(OpenScreen::Missions, "Ruto")).unwrap();
    assert_eq!(v, serde_json::json!({ "screen": "missions", "q": "Ruto" }));
    for s in OpenScreen::ALL {
        assert_eq!(
            serde_json::to_value(s).unwrap(),
            serde_json::json!(s.name())
        );
    }
}

// ---------------------------------------------------------------------------------------
// The pending link and the Activity lines
// ---------------------------------------------------------------------------------------

#[test]
fn the_pending_link_latest_wins_once_and_expires() {
    let p = PendingOpen::default();
    let t = Instant::now();
    assert!(p.offer_at(link(OpenScreen::Loot, "a"), t));
    assert!(
        !p.offer_at(link(OpenScreen::Loot, "a"), t),
        "same link: one arrival"
    );
    assert!(p.offer_at(link(OpenScreen::Shops, "b"), t));
    assert_eq!(p.take_at(t), Some(link(OpenScreen::Shops, "b")));
    assert_eq!(p.take_at(t), None, "taken once");
    // Taken: the same link again is a new arrival.
    assert!(p.offer_at(link(OpenScreen::Shops, "b"), t));
    let later = t + crate::deeplink::PENDING_TTL + Duration::from_secs(1);
    assert_eq!(p.take_at(later), None, "expired");
    // The same link after the TTL is new again.
    assert!(p.offer_at(link(OpenScreen::Loot, "a"), t));
    assert!(p.offer_at(link(OpenScreen::Loot, "a"), later));
}

#[test]
fn activity_lines_never_carry_the_search() {
    let p = PendingOpen::default();
    let mut lines = Vec::new();
    let got = receive_at(
        &p,
        "starorg-codex://open/blueprints?q=SecretSearch",
        Instant::now(),
        |l, m| lines.push((l, m)),
    );
    assert_eq!(got, Some(link(OpenScreen::Blueprints, "SecretSearch")));
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].0, LogLevel::Info);
    assert!(lines[0].1.contains("Blueprints"), "{lines:?}");
    assert!(!lines[0].1.contains("SecretSearch"));

    // The same link again before the UI took it: nothing new, no line.
    let mut again = Vec::new();
    assert_eq!(
        receive_at(
            &p,
            "starorg-codex://open/blueprints?q=SecretSearch",
            Instant::now(),
            |l, m| again.push((l, m)),
        ),
        None
    );
    assert!(again.is_empty());

    let raw = "starorg-codex://open/blueprints?q=SecretSearch&x=1";
    let mut refused = Vec::new();
    assert_eq!(
        receive_at(&p, raw, Instant::now(), |l, m| refused.push((l, m))),
        None
    );
    assert_eq!(refused.len(), 1);
    assert_eq!(refused[0].0, LogLevel::Warn);
    assert!(
        refused[0]
            .1
            .contains(&format!("({} characters)", raw.len()))
    );
    assert!(refused[0].1.contains(OpenRefusal::ExtraParameter.reason()));
    assert!(!refused[0].1.contains("SecretSearch"));
    // The refused link did not replace the held one.
    assert_eq!(
        p.take_at(Instant::now()),
        Some(link(OpenScreen::Blueprints, "SecretSearch"))
    );
}

#[test]
fn an_open_link_works_without_the_relay_and_touches_nothing_of_it() {
    use crate::contract::mock::MockBackend;
    use crate::contract::relay::{RelayBackend, RelaySettings};
    use crate::contract::telemetry::TelemetryBackend;
    for available in [false, true] {
        let b = MockBackend::default().with_relay_available(available);
        let host = b.relay_host().clone();
        let p = PendingOpen::default();
        let got = receive_at(
            &p,
            "starorg-codex://open/missions?q=x",
            Instant::now(),
            |l, m| host.log_line(l, m),
        );
        assert_eq!(got, Some(link(OpenScreen::Missions, "x")));
        // No relay link held, nothing turned on or saved.
        assert!(!host.links().is_pending_at(Instant::now()));
        let s = b.relay_status().unwrap();
        assert_eq!(s.settings, RelaySettings::default());
        assert!(!b.telemetry_status().unwrap().settings.enabled);
        let lines: Vec<String> = host.take_log().into_iter().map(|(_, l)| l).collect();
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].starts_with("Link: opened Missions & stats"));
    }
}

// ---------------------------------------------------------------------------------------
// The TS mirror and the docs
// ---------------------------------------------------------------------------------------

#[test]
fn the_ts_mirror_names_the_same_screens_event_and_command() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/lib");
    let ts = std::fs::read_to_string(root.join("contract/open.ts")).unwrap();
    let names: Vec<String> = OpenScreen::ALL
        .iter()
        .map(|s| format!("'{}'", s.name()))
        .collect();
    assert!(
        ts.contains(&format!("OpenScreen = {};", names.join(" | "))),
        "OpenScreen union"
    );
    assert!(
        ts.contains(&format!("OPEN_SCREENS = [{}]", names.join(", "))),
        "OPEN_SCREENS"
    );
    let event = crate::contract::open::OPEN_LINK_EVENT;
    assert!(ts.contains(&format!("OPEN_LINK_EVENT = '{event}'")));
    let client = std::fs::read_to_string(root.join("contract/client.ts")).unwrap();
    assert!(client.contains(&format!("OPEN_LINK_EVENT = '{event}'")));
    for n in crate::contract::open::OPEN_COMMAND_NAMES {
        assert!(crate::contract::COMMAND_NAMES.contains(n), "{n}");
        assert!(ts.contains(&format!("{n}:")), "{n} in OpenCommandMap");
    }
    // Every link screen has its sidebar screen in the UI's map.
    let ui = std::fs::read_to_string(root.join("openlink.ts")).unwrap();
    for s in OpenScreen::ALL {
        assert!(ui.contains(&format!("  {}: '", s.name())), "{}", s.name());
    }
}

#[test]
fn the_user_guide_describes_the_grammar() {
    let docs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs");
    let guide = std::fs::read_to_string(docs.join("user-guide.md")).unwrap();
    assert!(guide.contains("## Links that open a screen"));
    for s in OpenScreen::ALL {
        assert!(guide.contains(&format!("`{}`", s.name())), "{}", s.name());
    }
    assert!(guide.contains(&MAX_QUERY.to_string()));
}
