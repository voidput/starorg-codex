//! Tests of overlay_design.rs: the cases shared with TypeScript, and what a page gets.

use super::*;

fn fixture() -> Json {
    serde_json::from_str(include_str!("../../../../fixtures/overlay-design.json")).unwrap()
}

/// Numbers as `f64`, so 1 and 1.0 are the same.
fn norm(v: &Json) -> Json {
    match v {
        Json::Number(n) => json!(n.as_f64().unwrap()),
        Json::Array(a) => a.iter().map(norm).collect(),
        Json::Object(o) => o.iter().map(|(k, v)| (k.clone(), norm(v))).collect(),
        v => v.clone(),
    }
}

/// A design as the TypeScript side writes it, without its kind.
fn written(d: &Design) -> Json {
    let pages: Vec<Json> = d
        .pages
        .iter()
        .map(|p| {
            let parts: Vec<Json> = p
                .parts
                .iter()
                .map(|x| {
                    let mut j = json!({"id": x.id, "x": x.at[0], "y": x.at[1], "w": x.at[2], "h": x.at[3], "effect": x.effect});
                    match &x.panel {
                        Some(r) => j["panel"] = json!(r),
                        None => j["alerts"] = json!(true),
                    }
                    if let Some(r) = &x.show {
                        j["show"] = rules::to_json(r);
                    }
                    if x.scale != 1.0 {
                        j["scale"] = json!(x.scale);
                    }
                    if x.bare {
                        j["bare"] = json!(true);
                    }
                    if let Some(o) = x.party {
                        j["party"] = o.to_json();
                    }
                    j
                })
                .collect();
            let mut j = json!({"id": p.id, "name": p.name, "parts": parts});
            if let Some(l) = &p.look {
                j["look"] = json!(l);
            }
            j
        })
        .collect();
    let mut j = json!({"id": d.id, "name": d.name, "w": d.w, "h": d.h, "look": d.look, "crime_stat": d.privacy.crime_stat, "sound": d.sound, "pages": pages});
    if d.follow_maker {
        j["follow_maker"] = json!(true);
    }
    if let Some(i) = &d.instrument {
        j["instrument"] = json!(i);
    }
    if let Some(l) = &d.logic {
        let rules: Vec<Json> = l
            .rules
            .iter()
            .map(|(r, p)| json!({"when": rules::to_json(r), "page": p}))
            .collect();
        j["logic"] =
            json!({"on": l.on, "rules": rules, "default": l.default, "wait_ms": l.wait_ms});
    }
    j
}

#[test]
fn a_saved_design_reads_as_in_typescript() {
    let f = fixture();
    for c in f["read"].as_array().unwrap() {
        let d = read("overlay-1", &c["input"]).unwrap();
        assert_eq!(norm(&written(&d)), norm(&c["read"]), "{}", c["name"]);
    }
    for v in f["not_a_design"].as_array().unwrap() {
        assert!(read("overlay-1", v).is_none(), "{v}");
    }
}

#[test]
fn a_rule_reads_a_served_value_as_in_typescript() {
    for c in fixture()["rule_values"].as_array().unwrap() {
        assert_eq!(rule_value(&c["wire"]).unwrap_or(Json::Null), c["reads"]);
    }
}

#[test]
fn page_logic_steps_as_in_typescript() {
    for c in fixture()["follow"].as_array().unwrap() {
        let ids: Vec<&str> = c["pages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p.as_str().unwrap())
            .collect();
        let pages: Vec<Json> = ids.iter().map(|p| json!({"id": p, "parts": []})).collect();
        let d = read(
            "overlay-1",
            &json!({"kind": "overlay", "pages": pages, "logic": c["logic"]}),
        )
        .unwrap();
        let mut s = Follow {
            shown: ids[0].into(),
            pending: None,
        };
        for step in c["steps"].as_array().unwrap() {
            let values: BTreeMap<String, Json> =
                serde_json::from_value(step["values"].clone()).unwrap();
            s = follow(&d, s, &values, step["t"].as_i64().unwrap());
            assert_eq!(s.shown, step["shown"], "{} at {}", c["name"], step["t"]);
        }
    }
}

/// Page logic shows the second page; the design is saved with it off and served again: the first
/// page shows, as the editor says, not the one logic showed last.
#[test]
fn with_page_logic_off_the_first_page_shows() {
    let made = |on: bool| {
        let d = read(
            "overlay-1",
            &json!({"kind": "overlay", "pages": [{"id": "a", "parts": []}, {"id": "b", "parts": []}],
                "logic": {"on": on, "rules": [{"when": {"signal": "game.on_foot", "is": true}, "page": "b"}], "wait_ms": 0}}),
        )
        .unwrap();
        serve(d, &BTreeMap::new(), &BTreeMap::new())
    };
    let v = values(json!({"game.link": {"key": "streaming"}, "game.on_foot": true}));
    let (f, now) = view(&made(true), Follow::default(), &v, true, 0);
    assert_eq!(now.page, "b");
    let (_, now) = view(&made(false), f, &v, true, 1);
    assert_eq!(now.page, "a");
    // No logic at all: the same.
    let mut d = made(true).design;
    d.logic = None;
    let s = serve(d, &BTreeMap::new(), &BTreeMap::new());
    let (_, now) = view(
        &s,
        Follow {
            shown: "b".into(),
            pending: None,
        },
        &v,
        true,
        2,
    );
    assert_eq!(now.page, "a");
}

fn design(parts: Json, more: Json) -> Design {
    let mut v = json!({"kind": "overlay", "name": "T", "pages": [{"id": "a", "parts": parts}]});
    for (k, x) in more.as_object().unwrap() {
        v[k] = x.clone();
    }
    read("overlay-1", &v).unwrap()
}

fn panel(elements: Json) -> Json {
    json!({"format": "starorg-codex-panel", "version": 1, "name": "T", "size": {"default": [8, 6]}, "elements": elements})
}

fn values(v: Json) -> BTreeMap<String, Json> {
    serde_json::from_value(v).unwrap()
}

#[test]
fn caps_hold_on_a_hostile_design() {
    let part = |i: usize| json!({"id": format!("p{i}"), "panel": "builtin-speed", "x": 0, "y": 0, "w": 0.1, "h": 0.1});
    let page =
        |i: usize| json!({"id": format!("g{i}"), "parts": (0..5000).map(part).collect::<Vec<_>>()});
    let rule = json!({"when": {"signal": "game.on_foot", "is": true}, "page": "g0"});
    let d = read(
        "overlay-1",
        &json!({"kind": "overlay", "name": "x".repeat(9000), "pages": (0..50).map(page).collect::<Vec<_>>(), "logic": {"rules": vec![rule; 500]}}),
    )
    .unwrap();
    assert_eq!(d.pages.len(), MAX_PAGES);
    assert!(d.pages.iter().all(|p| p.parts.len() == MAX_PARTS));
    assert_eq!(d.logic.as_ref().unwrap().rules.len(), MAX_LOGIC_RULES);
    assert_eq!(d.name.len(), 40);
    // Each panel is served once however often it is placed.
    let s = serve(d, &BTreeMap::new(), &BTreeMap::new());
    assert_eq!(s.config["panels"].as_array().unwrap().len(), 1);
}

#[test]
fn a_config_says_no_rule_no_action_and_leaves_out_a_panel_that_is_gone() {
    let at = json!({"x": 0, "y": 0, "w": 0.5, "h": 0.5});
    let mk = |id: &str, more: Json| {
        let mut v = at.clone();
        v["id"] = json!(id);
        for (k, x) in more.as_object().unwrap() {
            v[k] = x.clone();
        }
        v
    };
    let d = design(
        json!([
            mk(
                "mine",
                json!({"panel": "p-1", "show": {"signal": "ship.g", "above": 3}})
            ),
            mk(
                "ready",
                json!({"panel": "builtin-speed", "scale": 0.85, "bare": true})
            ),
            mk("gone", json!({"panel": "p-9"})),
            mk("cards", json!({"alerts": true, "bare": true}))
        ]),
        json!({"look": "l-1", "sound": true}),
    );
    let panels = values(json!({"p-1": panel(json!([
        {"kind": "button", "at": [0, 0, 12, 12], "action": "v_self_destruct", "state": "control.lights"},
        {"kind": "readout", "at": [12, 0, 12, 12], "signal": "identity.balance"}
    ]))}));
    let s = serve(d, &panels, &BTreeMap::new());
    let text = s.config.to_string();
    assert!(!text.contains("v_self_destruct") && !text.contains("action"));
    assert!(
        !text.contains("ship.g\"") && !text.contains("show"),
        "{text}"
    );
    let ids: Vec<&str> = s.config["pages"][0]["parts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["mine", "ready", "cards"]);
    // A part's own size reaches the page; at 1 it is left out, as an older build sent it.
    let parts = &s.config["pages"][0]["parts"];
    assert_eq!(parts[1]["scale"], 0.85);
    assert!(parts[0].get("scale").is_none());
    // "No box" too, and never on the alerts.
    assert_eq!(parts[1]["bare"], true);
    assert!(parts[0].get("bare").is_none() && parts[2].get("bare").is_none());
    assert_eq!(s.config["look"], json!({"builtin": "l-1"}));
    assert_eq!(s.config["sound"], true);
    // The built-in panel's own document came from the app's list.
    assert_eq!(s.config["panels"][1]["name"], "Speed");
}

/// A part's own party options reach the page as written (Build on screen); without them, none.
#[test]
fn a_parts_own_party_options_reach_the_page() {
    let at = |id: &str, more: Json| {
        let mut v =
            json!({"id": id, "panel": "builtin-speed", "x": 0.1, "y": 0.1, "w": 0.2, "h": 0.2});
        for (k, x) in more.as_object().unwrap() {
            v[k] = x.clone();
        }
        v
    };
    let d = design(
        json!([
            at(
                "own",
                json!({"party": {"hide_me": true, "my_squad_only": true}})
            ),
            at("plain", json!({}))
        ]),
        json!({}),
    );
    let s = serve(d, &BTreeMap::new(), &BTreeMap::new());
    let parts = &s.config["pages"][0]["parts"];
    assert_eq!(
        parts[0]["party"],
        json!({"hide_me": true, "squads": true, "my_squad_first": true, "my_squad_only": true})
    );
    assert!(parts[1].get("party").is_none());
}

/// A design serves no part about a relay's teammates, whatever its document asks for.
#[test]
fn teammates_are_in_no_design() {
    let d = design(
        json!([{"id": "a", "panel": "p-1", "x": 0, "y": 0, "w": 0.5, "h": 0.5}]),
        json!({"teammates": true}),
    );
    assert!(!d.privacy.teammates);
    let team = crate::designer::panel_overlay::TEAM_KINDS;
    let mut els: Vec<Json> = team
        .iter()
        .enumerate()
        .map(|(i, k)| json!({"kind": k, "at": [i * 4, 0, 4, 6], "label": "CANARY"}))
        .collect();
    els.push(json!({"kind": "text", "at": [0, 6, 6, 6], "text": "Kept"}));
    let s = serve(
        d,
        &values(json!({"p-1": panel(Json::Array(els))})),
        &BTreeMap::new(),
    );
    let text = s.config.to_string();
    assert!(text.contains("Kept"), "{text}");
    assert!(!text.contains("CANARY"), "{text}");
}

#[test]
fn values_are_those_of_the_parts_that_show() {
    let d = design(
        json!([
            {"id": "a", "panel": "p-1", "x": 0, "y": 0, "w": 0.5, "h": 0.5},
            {"id": "b", "panel": "p-2", "x": 0, "y": 0, "w": 0.5, "h": 0.5, "show": {"signal": "ship.quantum.state", "is": "traveling"}}
        ]),
        json!({}),
    );
    let panels = values(json!({
        "p-1": panel(json!([{"kind": "readout", "at": [0, 0, 12, 12], "signal": "ship.speed"}, {"kind": "readout", "at": [12, 0, 12, 12], "signal": "identity.balance"}])),
        "p-2": panel(json!([{"kind": "readout", "at": [0, 0, 12, 12], "signal": "ship.g"}]))
    }));
    let s = serve(d, &panels, &BTreeMap::new());
    let mut v = values(
        json!({"ship.speed": 200, "ship.g": 1, "identity.balance": 9876, "game.link": {"key": "streaming"}, "ship.quantum.state": {"key": "off"}, "ship.class": "x"}),
    );
    let (f, now) = view(&s, Follow::default(), &v, true, 0);
    assert_eq!(now.to_json(), json!({"page": "a", "parts": ["a"]}));
    let got = view_values(&s, &now, &v);
    assert_eq!(got.keys().collect::<Vec<_>>(), ["game.link", "ship.speed"]);
    v.insert("ship.quantum.state".into(), json!({"key": "traveling"}));
    let (f, now) = view(&s, f, &v, true, 1);
    assert_eq!(now.parts, ["a", "b"]);
    assert_eq!(
        view_values(&s, &now, &v).keys().collect::<Vec<_>>(),
        ["game.link", "ship.g", "ship.speed"],
        "the rule's own signal is not on the page"
    );
    // Nothing streams: nothing shows.
    let (_, now) = view(&s, f, &v, false, 2);
    assert!(now.parts.is_empty());
}

#[test]
fn with_crime_stat_off_a_rule_on_it_never_holds() {
    let parts = json!([{"id": "a", "alerts": true, "x": 0, "y": 0, "w": 0.5, "h": 0.5, "show": {"signal": "game.crime_stat", "above": 0}},
        {"id": "b", "panel": "builtin-speed", "x": 0, "y": 0, "w": 0.5, "h": 0.5, "show": {"signal": "alert.active.count", "above": 0}},
        {"id": "c", "panel": "builtin-speed", "x": 0, "y": 0, "w": 0.5, "h": 0.5, "show": {"signal": "identity.shard", "not": "x"}}]);
    let v = values(
        json!({"game.crime_stat": 3, "alert.crimestat_high": {"active": true, "value": null}, "alert.active.count": 1, "identity.shard": "s"}),
    );
    let show = |on: bool| {
        let d = design(parts.clone(), json!({"crime_stat": on}));
        let s = serve(d, &BTreeMap::new(), &BTreeMap::new());
        view(&s, Follow::default(), &v, true, 0).1.parts
    };
    assert!(show(false).is_empty());
    assert_eq!(show(true), ["a", "b"], "an identity rule never holds");
}

#[test]
fn a_part_can_ask_for_the_link_while_nothing_streams() {
    let d = design(
        json!([{"id": "a", "panel": "builtin-clocks", "x": 0, "y": 0, "w": 0.5, "h": 0.5, "show": {"any": [{"signal": "game.link", "is": "off"}, {"signal": "ship.speed", "above": 0}]}}]),
        json!({"follow_maker": true}),
    );
    let s = serve(d, &BTreeMap::new(), &BTreeMap::new());
    let v = values(json!({"game.link": {"key": "off"}, "ship.speed": 5}));
    assert_eq!(view(&s, Follow::default(), &v, false, 0).1.parts, ["a"]);
    let v = values(json!({"game.link": {"key": "stale"}, "ship.speed": 5}));
    assert!(view(&s, Follow::default(), &v, false, 0).1.parts.is_empty());
}

/// Where the player is never reaches a stream, whatever the design's file says: `read` ignores a
/// `position` key, and a navigation part then draws nothing and reads no `nav.*` value
/// (docs/plans/specs/nav-game-overlay.md, the sink table).
#[test]
fn a_design_that_says_position_still_streams_no_position() {
    let d = design(
        json!([
            {"id": "way", "panel": "builtin-nav-strip", "x": 0, "y": 0, "w": 0.4, "h": 0.15},
            {"id": "radar", "panel": "builtin-nav-radar", "x": 0.6, "y": 0, "w": 0.2, "h": 0.3},
            {"id": "own", "panel": "p-1", "x": 0, "y": 0.5, "w": 0.4, "h": 0.4}
        ]),
        json!({"position": true}),
    );
    assert!(!d.privacy.position, "a design as read is for a stream");
    let panels = values(json!({
        "p-1": panel(json!([{"kind": "readout", "at": [0, 0, 12, 12], "signal": "nav.distance"}, {"kind": "readout", "at": [12, 0, 12, 12], "signal": "ship.speed"}]))
    }));
    let s = serve(d, &panels, &BTreeMap::new());
    let text = s.config.to_string();
    assert!(
        !text.contains("nav_strip") && !text.contains("nav_radar"),
        "{text}"
    );
    // A readout of the position stays drawn as the design has it (its id is no position), but reads
    // nothing: no value of it is served.
    let read: Vec<&String> = s.ids.values().flatten().collect();
    assert!(read.iter().all(|id| !id.starts_with("nav.")), "{read:?}");
    let v = values(
        json!({"nav.distance": 1200, "nav.quality": {"key": "fix"}, "nav.bearing": 90, "ship.speed": 200, "game.link": {"key": "streaming"}}),
    );
    let (_, now) = view(&s, Follow::default(), &v, true, 0);
    let got = view_values(&s, &now, &v);
    assert!(got.keys().all(|k| !k.starts_with("nav.")), "{got:?}");
    assert!(got.contains_key("ship.speed"), "{got:?}");
}

/// Over the live game a part draws as its page draws it (team.ts `teamHidden`, nav.ts `navGone`):
/// an untitled team part with nothing of its own kind goes, one with something of it stays, and a
/// title of the player's own or another element keeps the panel.
#[test]
fn a_part_draws_over_the_game_as_its_page_draws_it() {
    let kinds = ["party", "fleet", "target", "help", "squad"];
    let at = |id: &str, p: &str| json!({"id": id, "panel": p, "x": 0, "y": 0, "w": 0.2, "h": 0.2});
    let mut parts: Vec<Json> = kinds.iter().map(|k| at(k, &format!("p-{k}"))).collect();
    parts.extend([
        at("titled", "p-titled"),
        at("mixed", "p-mixed"),
        at("way", "builtin-nav-strip"),
    ]);
    let mut panels: BTreeMap<String, Json> = kinds
        .iter()
        .map(|k| {
            let p = panel(json!([{"kind": k, "at": [0, 0, 12, 12]}]));
            (format!("p-{k}"), p)
        })
        .collect();
    let mut titled = panel(json!([{"kind": "party", "at": [0, 0, 12, 12]}]));
    titled["title"] = json!("Wing");
    panels.insert("p-titled".into(), titled);
    panels.insert(
        "p-mixed".into(),
        panel(json!([{"kind": "party", "at": [0, 0, 12, 12]}, {"kind": "text", "at": [12, 0, 12, 12], "text": "Hi"}])),
    );
    let mut d = design(Json::Array(parts), json!({}));
    (d.privacy.teammates, d.privacy.position) = (true, true);
    let s = serve(d, &panels, &BTreeMap::new());
    let none = BTreeMap::new();
    let draws = |part: &str, t: &Team| s.draws("a", part, &none, &|| Some(t.clone()));

    let full = crate::contract::mock_relay::sample_team().team;
    assert_eq!(full.link, TeamLink::Live);
    let mut alone = full.clone();
    alone.members.retain(|m| m.me);
    (alone.fleet, alone.target, alone.my_squad) = (Vec::new(), None, None);
    for k in kinds {
        assert!(draws(k, &full), "{k} with others");
        assert!(!draws(k, &alone), "{k} alone");
    }
    // Alone, but with something of its own kind: drawn.
    let mut a = alone.clone();
    a.my_squad = full.my_squad.clone();
    assert!(draws("squad", &a) && !draws("party", &a));
    let mut a = alone.clone();
    a.members[0].help = full.members.iter().find_map(|m| m.help.clone());
    assert!(draws("help", &a), "the player's own call");
    let mut a = alone.clone();
    a.target = full.target.clone();
    assert!(draws("target", &a));
    // Not live, or no relay: nothing.
    let mut lost = full.clone();
    lost.link = TeamLink::Lost;
    assert!(!draws("party", &lost));
    assert!(!s.draws("a", "party", &none, &|| None));
    // A title of the player's own, or another element: the panel stays.
    assert!(draws("titled", &alone) && draws("mixed", &alone));
    // Navigation: only with a destination.
    assert!(!draws("way", &alone));
    let to = values(json!({"nav.dest": "Synthetic Outpost"}));
    assert!(s.draws("a", "way", &to, &|| None));
}
