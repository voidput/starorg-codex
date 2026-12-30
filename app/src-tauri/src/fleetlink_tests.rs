//! The ship list link (crate::fleetlink): the strict parser and its caps, the routing test, the
//! pending list, the Activity lines, what the importer reads of an accepted list, and that the TS
//! mirror and the docs say the same. Synthetic links and made-up names only; no window.

use super::*;
use crate::contract::open::{FLEET_LINK_EVENT, OpenLink};
use crate::deeplink::{MAX_LINK, PENDING_TTL};
use starorg_core::fleet::import;
use std::path::Path;
use std::time::Duration;

const BASE: &str = "starorg-codex://fleet/import?ships=";

fn parse(list: &str) -> Result<FleetLink, FleetRefusal> {
    parse_fleet_link(&format!("{BASE}{list}"))
}

fn ships(list: &str) -> Vec<String> {
    parse(list)
        .unwrap_or_else(|e| panic!("{list}: {e:?}"))
        .ships
}

// ---------------------------------------------------------------------------------------
// The parser
// ---------------------------------------------------------------------------------------

#[test]
fn accepted_lists() {
    for (list, want) in [
        (
            "Arrow,2x%20Cutlass%20Black",
            vec!["Arrow", "2x Cutlass Black"],
        ),
        ("Arrow", vec!["Arrow"]),
        // Split before decoding: an encoded comma is a part of its name.
        ("Kite%2C%20Long,Pike", vec!["Kite, Long", "Pike"]),
        ("A%2cB", vec!["A,B"]),
        // Not form data: a plus is a plus.
        ("2x+Kite,A%2BB", vec!["2x+Kite", "A+B"]),
        // Decoded once.
        ("Kite%2520", vec!["Kite%20"]),
        ("Kite%2526%3D%26%23", vec!["Kite%26=&#"]),
        // `=` and `?` are nothing special after the first `=`.
        ("a=b?c", vec!["a=b?c"]),
        ("%C3%89toile,\u{c9}toile", vec!["Étoile", "Étoile"]),
        // Trimmed; blank entries are no entries.
        ("%20Arrow%20,,%20,Pike,", vec!["Arrow", "Pike"]),
        // The same name twice stays twice: the importer counts them.
        ("Arrow,Arrow", vec!["Arrow", "Arrow"]),
    ] {
        assert_eq!(ships(list), want, "{list}");
    }
    let any_case = format!("  STARORG-CODEX://Fleet/import?ships=Arrow{}", ' ');
    assert_eq!(parse_fleet_link(&any_case).unwrap().ships, ["Arrow"]);
}

#[test]
fn the_url_parser_changes_nothing_of_a_list() {
    // A valid list reads the same in the URL parser's form.
    let raw = format!("{BASE}Arrow,2x Cutlass Black,\u{c9}toile,A%2CB+C");
    let url = String::from(tauri::Url::parse(&raw).unwrap());
    assert_ne!(url, raw);
    assert_eq!(parse_fleet_link(&url), parse_fleet_link(&raw));
    assert!(parse_fleet_link(&raw).is_ok());
}

#[test]
fn other_links_are_refused() {
    for raw in [
        "",
        "not a link",
        "starorg-codex:fleet/import?ships=Arrow",
        "https://fleet/import?ships=Arrow",
        "starorg-codex://fleets/import?ships=Arrow",
        "starorg-codex://fleet:80/import?ships=Arrow",
        "starorg-codex://user@fleet/import?ships=Arrow",
        "starorg-codex://user:pw@fleet/import?ships=Arrow",
        "starorg-codex://fleet?ships=Arrow",
        "starorg-codex://fleet/?ships=Arrow",
        "starorg-codex://fleet/Import?ships=Arrow",
        "starorg-codex://fleet/import/?ships=Arrow",
        "starorg-codex://fleet//import?ships=Arrow",
        "starorg-codex://fleet/./import?ships=Arrow",
        "starorg-codex://fleet/x/../import?ships=Arrow",
        "starorg-codex://fleet/import/now?ships=Arrow",
        "starorg-codex://fleet/imp%6Frt?ships=Arrow",
        "starorg-codex://fleet/clear?ships=Arrow",
        "starorg-codex://fleet/import?ships=Arrow#",
        "starorg-codex://fleet/import?ships=Arrow#x",
        "starorg-codex://fleet/import#?ships=Arrow",
    ] {
        assert_eq!(
            parse_fleet_link(raw),
            Err(FleetRefusal::NotAFleetLink),
            "{raw}"
        );
    }
}

/// Forms the URL parser tidies into a valid link: every one is refused as it was sent.
const TIDIED: &[&str] = &[
    "starorg-codex://fleet/./import?ships=Arrow",
    "starorg-codex://fleet/x/../import?ships=Arrow",
    "starorg-codex://fleet/%2e/import?ships=Arrow",
    "starorg-codex://fleet:/import?ships=Arrow",
    "starorg-codex://@fleet/import?ships=Arrow",
    "starorg-codex://:@fleet/import?ships=Arrow",
    "starorg-codex://fl\teet/import?ships=Arrow",
    "starorg-codex://fleet/imp\nort?ships=Arrow",
];

#[test]
fn what_the_url_parser_would_tidy_is_refused_and_logged_as_a_list() {
    for raw in TIDIED {
        // The reason the command line is read and not the plugin's form.
        let url = tauri::Url::parse(raw).unwrap();
        assert_eq!(url.as_str(), format!("{BASE}Arrow"), "{raw:?}");
        assert!(parse_fleet_link(url.as_str()).is_ok());
        assert_eq!(
            parse_fleet_link(raw),
            Err(FleetRefusal::NotAFleetLink),
            "{raw:?}"
        );
    }
    // Both forms take the same route; a port or a user is a refused list, not a relay link.
    for raw in TIDIED.iter().copied().chain([
        "starorg-codex://fleet:80/import?ships=Arrow",
        "starorg-codex://user:pw@FLEET/import?ships=Arrow",
    ]) {
        let url = tauri::Url::parse(raw).unwrap();
        assert!(is_fleet_link(raw) && is_fleet_link(url.as_str()), "{raw:?}");
        assert!(parse_fleet_link(raw).is_err(), "{raw:?}");
    }
}

/// `app/tests/fixtures/fleet-link-starts.json`: how an entry may start, read by
/// `app/tests/fleetlink.test.ts` too.
#[test]
fn an_entry_starts_as_the_page_expects() {
    let v: serde_json::Value =
        serde_json::from_str(include_str!("../../tests/fixtures/fleet-link-starts.json")).unwrap();
    for (key, accepted) in [("accepted", true), ("refused", false)] {
        let all = v[key].as_array().unwrap();
        assert!(!all.is_empty());
        for entry in all {
            let entry = entry.as_str().unwrap();
            let encoded: String = entry.bytes().map(|b| format!("%{b:02X}")).collect();
            assert_eq!(parse(&encoded).is_ok(), accepted, "{entry}");
        }
    }
}

#[test]
fn exactly_one_key() {
    for query in [
        "ships=Arrow&ships=Pike",
        "ships=Arrow&merge=1",
        "merge=1&ships=Arrow",
        "ships=Arrow&",
        "&ships=Arrow",
        "list=Arrow",
        "Ships=Arrow",
        "sh%69ps=Arrow",
        "=Arrow",
        "Arrow",
    ] {
        assert_eq!(
            parse_fleet_link(&format!("starorg-codex://fleet/import?{query}")),
            Err(FleetRefusal::Keys),
            "{query}"
        );
    }
}

#[test]
fn no_list_is_refused() {
    for raw in [
        "starorg-codex://fleet/import",
        "starorg-codex://fleet/import?",
        "starorg-codex://fleet/import?ships",
        "starorg-codex://fleet/import?ships=",
        "starorg-codex://fleet/import?ships=,,",
        "starorg-codex://fleet/import?ships=%20,%20%20",
    ] {
        assert_eq!(parse_fleet_link(raw), Err(FleetRefusal::NoShips), "{raw}");
    }
}

#[test]
fn bad_encoding_refuses_the_whole_link() {
    for list in [
        "Arrow,%",
        "Arrow,%2",
        "Arrow%zz",
        "Arrow%+1",
        "Arrow%2,0",
        "%C3",
        "%FF",
        "%C0%AF",
        "%ED%A0%80",
        "%%41",
        "%\u{e9}1",
    ] {
        assert_eq!(parse(list), Err(FleetRefusal::BadEncoding), "{list}");
    }
}

#[test]
fn control_bidi_and_invisible_characters_are_refused() {
    for list in [
        "a%00b",
        "Arrow%0APike",
        "Arrow%0D%0A",
        "a%09b",
        "%1B[31m",
        "a%7Fb",
        "a%C2%85b",
        "a%E2%80%A8b",
        "a%E2%80%A9b",
        "a%E2%80%AEb",
        "a%E2%81%A6b",
        "a%E2%80%8Bb",
        "a%E2%80%8Fb",
        "%EF%BB%BFa",
        "a%C2%ADb",
        "a%E3%85%A4b",
        "a%EF%B8%8Fb",
        "a%F3%A0%81%81b",
        // As they are, not encoded.
        "Arrow\nPike",
        "a\tb",
        "a\u{202e}b",
    ] {
        assert_eq!(parse(list), Err(FleetRefusal::BadCharacters), "{list:?}");
    }
}

#[test]
fn the_caps() {
    let list = |n: usize| vec!["ab"; n].join(",");
    assert_eq!(ships(&list(MAX_ENTRIES)).len(), MAX_ENTRIES);
    assert_eq!(
        parse(&list(MAX_ENTRIES + 1)),
        Err(FleetRefusal::TooManyShips)
    );
    // Characters, not bytes, after trimming.
    let long = "é".repeat(MAX_ENTRY);
    assert_eq!(ships(&format!("%20{long}%20")), [long.as_str()]);
    assert_eq!(parse(&format!("{long}é")), Err(FleetRefusal::EntryTooLong));
    // The whole link, in bytes.
    let fill = |n: usize| {
        let entry = "a".repeat(MAX_ENTRY);
        let mut s = format!("{BASE}{}", vec![entry; 30].join(","));
        s.truncate(n);
        s
    };
    assert_eq!(fill(MAX_LINK).len(), MAX_LINK);
    assert!(parse_fleet_link(&fill(MAX_LINK)).is_ok());
    assert_eq!(
        parse_fleet_link(&fill(MAX_LINK + 1)),
        Err(FleetRefusal::TooLong)
    );
    // The reasons name the caps.
    let says = |r: FleetRefusal, n: usize| assert!(r.reason().contains(&format!(" {n} ")));
    says(FleetRefusal::TooManyShips, MAX_ENTRIES);
    says(FleetRefusal::EntryTooLong, MAX_ENTRY);
}

#[test]
fn no_entry_can_vanish_in_the_importer() {
    // What the importer would take for a comment, a JSON file or nothing at all is refused.
    for list in [
        "Arrow,%23Pike",
        "%20%23Pike",
        "[Arrow",
        "%7BArrow",
        "%2C",
        "%22Kite%22",
        "-",
    ] {
        assert_eq!(parse(list), Err(FleetRefusal::NotAName), "{list}");
    }
    // Every accepted entry is a row of its own; a count outside 1 to 999 is none, so the entry
    // stays whole and comes out as a name nothing matches.
    let got = ships(
        "Arrow,2x%20Kite,Pike%20x3,999x%20Lantern,1000x%20Lantern,999999999x%20Arrow,\
         99999999999999999999x%20Arrow,0x%20Arrow,2x,2x%20%23Kite",
    );
    let read = import::parse(got.join("\n").as_bytes(), None).unwrap();
    assert_eq!(read.format, import::Format::Text);
    assert_eq!((read.total, read.skipped), (got.len(), 0));
    let rows: Vec<(u32, &str)> = read
        .rows
        .iter()
        .map(|r| (r.count, r.name.as_str()))
        .collect();
    assert_eq!(
        rows,
        [
            (1, "Arrow"),
            (2, "Kite"),
            (3, "Pike"),
            (999, "Lantern"),
            (1, "1000x Lantern"),
            (1, "999999999x Arrow"),
            (1, "99999999999999999999x Arrow"),
            (1, "0x Arrow"),
            (1, "2x"),
            (2, "#Kite"),
        ]
    );
    // The most a link can ask for stays far inside the counter.
    assert!(MAX_ENTRIES * 999 < u32::MAX as usize);
}

// ---------------------------------------------------------------------------------------
// Routing, the pending list and the Activity lines
// ---------------------------------------------------------------------------------------

#[test]
fn routing_picks_the_fleet_host_only() {
    for raw in [
        "starorg-codex://fleet/import?ships=Arrow",
        "starorg-codex://fleet",
        "starorg-codex://fleet?x",
        "starorg-codex://fleet#x",
        " STARORG-CODEX://FLEET/anything",
    ] {
        assert!(is_fleet_link(raw), "{raw}");
        assert!(!crate::openlink::is_open_link(raw), "{raw}");
        assert!(!crate::navlink::is_nav_link(raw), "{raw}");
        assert!(!crate::deeplink::is_overlay_link(raw), "{raw}");
        assert!(starorg_relay::parse_join_link(raw).is_err(), "{raw}");
    }
    for raw in [
        "starorg-codex://fleets/import",
        "starorg-codex://open/loot",
        "starorg-codex://nav/go",
        "starorg-codex://relay/join",
        "starorg-codex://overlay/sample",
        "starorg-codex:fleet/import",
        "https://fleet/import",
    ] {
        assert!(!is_fleet_link(raw), "{raw}");
    }
    // The plugin takes it, so its open-url event is the one arrival of a second start.
    assert!(crate::deeplink::plugin_takes(&format!("{BASE}Arrow")));
}

#[test]
fn the_pending_list_latest_wins_once_and_expires() {
    let p = PendingOpen::default();
    let t = Instant::now();
    let give = |list: &str, at: Instant| receive_at(&p, &format!("{BASE}{list}"), at, |_, _| {});
    assert!(give("Arrow", t));
    assert!(!give("Arrow", t), "same list: one arrival");
    assert!(!give("%41rrow", t), "the same list written otherwise");
    assert!(give("Pike", t));
    assert!(!give("Kite&x=1", t), "refused: the held list stays");
    assert_eq!(p.take_at(t).unwrap().ships, ["Pike"]);
    assert_eq!(p.take_at(t), None, "taken once");
    assert!(give("Pike", t), "taken: the same link is a new arrival");
    let later = t + PENDING_TTL + Duration::from_secs(1);
    assert_eq!(p.take_at(later), None, "expired");
    assert!(give("Pike", t));
    assert!(give("Pike", later), "new again after the time limit");
}

#[test]
fn activity_lines_count_and_never_name() {
    let p = PendingOpen::default();
    let line = |raw: &str| {
        let mut lines = Vec::new();
        receive_at(&p, raw, Instant::now(), |l, m| lines.push((l, m)));
        lines
    };
    let raw = format!("{BASE}Secretship,2x%20Hiddenname");
    let got = line(&raw);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].0, LogLevel::Info);
    assert!(got[0].1.contains("2 entries"), "{got:?}");
    assert!(line(&raw).is_empty(), "seen twice: no second line");
    let one = line(&format!("{BASE}Secretship"));
    assert!(one[0].1.contains("1 entry "), "{one:?}");

    let mut all = vec![got, one];
    for list in [
        "Secretship&Hiddenname=1",
        "Secretship%0A",
        "Secretship,%ZZ",
        "Secretship,%23Hiddenname",
        "Secretship#Hiddenname",
    ] {
        let raw = format!("{BASE}{list}");
        let got = line(&raw);
        assert_eq!(got.len(), 1, "{list}");
        assert_eq!(got[0].0, LogLevel::Warn);
        let why = parse_fleet_link(&raw).unwrap_err().reason();
        assert!(got[0].1.contains(&format!("({} characters)", raw.len())));
        assert!(got[0].1.contains(why));
        all.push(got);
    }
    for (_, l) in all.into_iter().flatten() {
        for part in ["Secretship", "Hiddenname", "starorg-codex:", "ships="] {
            assert!(!l.contains(part), "{l}");
        }
    }
}

#[test]
fn a_fleet_link_works_without_the_relay_and_imports_nothing() {
    use crate::contract::Backend;
    use crate::contract::mock::MockBackend;
    use crate::contract::relay::{RelayBackend, RelaySettings};
    use crate::contract::telemetry::TelemetryBackend;
    for available in [false, true] {
        let b = MockBackend::default().with_relay_available(available);
        let before = serde_json::to_value(b.get_settings().unwrap()).unwrap();
        let host = b.relay_host().clone();
        let p = PendingOpen::default();
        assert!(receive_at(
            &p,
            &format!("{BASE}Arrow"),
            Instant::now(),
            |l, m| host.log_line(l, m)
        ));
        assert!(!host.links().is_pending_at(Instant::now()));
        assert_eq!(b.relay_status().unwrap().settings, RelaySettings::default());
        assert!(!b.telemetry_status().unwrap().settings.enabled);
        assert_eq!(
            serde_json::to_value(b.get_settings().unwrap()).unwrap(),
            before
        );
        let lines: Vec<String> = host.take_log().into_iter().map(|(_, l)| l).collect();
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].starts_with("Link: a ship list with 1 entry"));
    }
}

#[test]
fn a_held_list_and_a_held_open_link_do_not_replace_each_other() {
    // Two states of the app, by type.
    let (lists, opens) = (
        PendingOpen::<FleetLink>::default(),
        PendingOpen::<OpenLink>::default(),
    );
    let t = Instant::now();
    assert!(receive_at(&lists, &format!("{BASE}Arrow"), t, |_, _| {}));
    let open = "starorg-codex://open/loot?q=a";
    assert!(crate::openlink::receive_at(&opens, open, t, |_, _| {}).is_some());
    assert!(lists.take_at(t).is_some() && opens.take_at(t).is_some());
}

// ---------------------------------------------------------------------------------------
// The app shell, the TS mirror and the docs
// ---------------------------------------------------------------------------------------

#[test]
fn the_event_carries_no_list_and_only_the_main_window_may_take_it() {
    let shell = include_str!("deeplink.rs");
    assert!(shell.contains("app.emit(FLEET_LINK_EVENT, ())"));
    let cmd = "open_pending_fleet_link";
    assert!(crate::display::display_may_call("main", cmd));
    for label in [crate::display::DISPLAY_LABEL, crate::game_overlay::LABEL] {
        assert!(!crate::display::display_may_call(label, cmd), "{label}");
    }
}

#[test]
fn the_ts_mirror_and_the_docs_say_the_same() {
    let app = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let read = |p: &str| std::fs::read_to_string(app.join(p)).unwrap();
    let event = format!("FLEET_LINK_EVENT = '{FLEET_LINK_EVENT}'");
    assert!(read("src/lib/contract/open.ts").contains(&event));
    assert!(read("src/lib/contract/client.ts").contains(&event));
    let ui = read("src/lib/fleetlink.ts");
    assert!(ui.contains(&format!("MAX_LINK_SHIPS = {MAX_ENTRIES};")));
    assert!(ui.contains(&format!("MAX_LINK_SHIP = {MAX_ENTRY};")));
    let minutes = PENDING_TTL.as_secs() / 60;
    assert!(ui.contains(&format!("LINK_TTL_MS = {minutes} * 60_000;")));
    let guide = read("../docs/user-guide.md");
    let part = guide.split("### A ship list from a link").nth(1).unwrap();
    let part = part.split("\n## ").next().unwrap();
    assert!(part.contains(&format!("{MAX_ENTRIES} entries")));
    assert!(part.contains(&format!("{MAX_ENTRY} characters")));
    assert!(part.contains(&format!("{MAX_LINK} characters")));
    for doc in ["linux", "windows", "privacy", "user-guide"] {
        let text = read(&format!("../docs/{doc}.md"));
        assert!(text.contains("starorg-codex://fleet/import"), "{doc}");
    }
}
