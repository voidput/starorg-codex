//! Parts that left the app. A design that still has one opens, saves and imports as before,
//! without it: an element of these kinds is not read, nor is a place that holds one of these
//! built-in panels. Nothing is said of it, and an empty page is a page. The same lists as
//! `app/src/lib/designer/retired.ts`.

use serde_json::Value;

pub const RETIRED_KINDS: [&str; 5] = ["party", "squad", "fleet", "target", "help"];
pub const RETIRED_PANELS: [&str; 7] = [
    "builtin-party",
    "builtin-party-compact",
    "builtin-party-strip",
    "builtin-my-squad",
    "builtin-fleet",
    "builtin-called-target",
    "builtin-need-help",
];

pub fn is_retired_kind(kind: &str) -> bool {
    RETIRED_KINDS.contains(&kind)
}

pub fn is_retired_panel(id: &str) -> bool {
    RETIRED_PANELS.contains(&id)
}

fn retired(v: &Value) -> bool {
    v.as_str().is_some_and(is_retired_panel)
}

fn pages(design: &mut Value) -> impl Iterator<Item = &mut Value> {
    let pages = design.get_mut("pages").and_then(Value::as_array_mut);
    pages.into_iter().flatten()
}

/// A stored design without the places of panels that left. A place with tabs keeps its others.
pub(super) fn drop_places(design: &mut Value) {
    for page in pages(design) {
        let mut gone = Vec::new();
        if let Some(places) = page.get_mut("panels").and_then(Value::as_array_mut) {
            places.retain_mut(|p| {
                if let Some(tabs) = p.get_mut("tabs").and_then(Value::as_array_mut) {
                    tabs.retain(|t| !retired(t));
                }
                if !retired(&p["panel"]) {
                    return true;
                }
                let tabs = p.get_mut("tabs").and_then(Value::as_array_mut);
                let next = tabs.filter(|t| !t.is_empty());
                if let Some(next) = next.map(|t| t.remove(0)) {
                    p["panel"] = next;
                    return true;
                }
                gone.push(p["id"].clone());
                false
            });
        }
        let forms = page.get_mut("forms").and_then(Value::as_object_mut);
        for items in forms.into_iter().flat_map(|f| f.values_mut()) {
            if let Some(items) = items.as_array_mut() {
                items.retain(|i| !gone.contains(&i["p"]));
            }
        }
    }
}

/// The same for an overlay design.
pub(super) fn drop_parts(overlay: &mut Value) {
    for page in pages(overlay) {
        if let Some(parts) = page.get_mut("parts").and_then(Value::as_array_mut) {
            parts.retain(|p| !retired(&p["panel"]));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_stored_design_keeps_everything_else() {
        let mut d = json!({"name": "Mine", "pages": [{"id": "a", "panels": [
            {"id": "x", "panel": "builtin-party"},
            {"id": "y", "panel": "builtin-fleet", "tabs": ["builtin-party", "builtin-speed", "p-1"]},
            {"id": "z", "panel": "p-1"}],
            "forms": {"wide": [{"p": "x", "x": 0}, {"p": "y", "x": 1}, {"p": "z", "x": 2}]}}]});
        drop_places(&mut d);
        assert_eq!(
            d,
            json!({"name": "Mine", "pages": [{"id": "a", "panels": [
                {"id": "y", "panel": "builtin-speed", "tabs": ["p-1"]},
                {"id": "z", "panel": "p-1"}],
                "forms": {"wide": [{"p": "y", "x": 1}, {"p": "z", "x": 2}]}}]})
        );
        let mut o =
            json!({"pages": [{"parts": [{"id": "a", "panel": "builtin-party-strip"}]}, {}]});
        drop_parts(&mut o);
        assert_eq!(o, json!({"pages": [{"parts": []}, {}]}));
    }

    /// None is offered any more, and TypeScript drops the same ones.
    #[test]
    fn the_lists_are_the_windows_and_nothing_offers_them() {
        use crate::designs::{drafts::Kind, guide};
        let app = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app");
        let ts = std::fs::read_to_string(app.join("src/lib/designer/retired.ts")).unwrap();
        let list = |name: &str| -> Vec<&str> {
            let (_, rest) = ts
                .split_once(&format!("{name}: readonly string[] = ["))
                .unwrap();
            let items = rest.split_once(']').unwrap().0.split(',');
            items.map(|s| s.trim().trim_matches('\'')).collect()
        };
        assert_eq!(list("RETIRED_KINDS"), RETIRED_KINDS);
        assert_eq!(list("RETIRED_PANELS"), RETIRED_PANELS);
        for k in RETIRED_KINDS {
            assert!(
                !guide::table(guide::part("elements")).contains_key(k),
                "{k}"
            );
        }
        for id in RETIRED_PANELS {
            assert!(!guide::ready_made(Kind::Panel).contains_key(id), "{id}");
        }
    }
}
