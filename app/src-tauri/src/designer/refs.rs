//! Where the cockpit layouts document uses a panel or a look by its id: read from the
//! document's own fields (a design's look, its pages' looks and panels, the panel overlay
//! sources), never by matching text, so an id that only appears in a name or in a field of
//! something else counts for nothing. Used to say what removing a content pack leaves
//! pointing at nothing (`crate::contract::packs`).

use super::overlay_design;
use super::panel_overlay::{self, clean_text};
use crate::contract::cockpit::CockpitDoc;
use serde_json::Value as Json;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Item {
    Look,
    Panel,
}

/// One place that names the item. Names are cleaned for display.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    /// The design's own look.
    Design { design: String },
    /// A page's look, or a panel on the page (once a page, however often it is placed).
    Page { design: String, page: String },
    /// A panel overlay source.
    Overlay { name: String },
    /// An overlay design: its look, a page's, or a panel on it (once a design).
    OverlayDesign { name: String },
}

fn name(v: Option<&Json>, fallback: String) -> String {
    v.and_then(|v| clean_text(v, 40)).unwrap_or(fallback)
}

/// Every place `doc` uses `item` `id`, designs in order, then the overlay sources and
/// overlay designs by slot.
pub fn uses(doc: &CockpitDoc, item: Item, id: &str) -> Vec<Place> {
    let is = |v: Option<&Json>| v.and_then(Json::as_str) == Some(id);
    // The other panels of a place with tabs.
    let tab = |x: &Json| {
        x.get("tabs")
            .and_then(Json::as_array)
            .is_some_and(|a| a.iter().any(|t| is(Some(t))))
    };
    let mut out = Vec::new();
    for l in &doc.layouts {
        if l.get("kind").and_then(Json::as_str) != Some("design") {
            continue;
        }
        let design = name(l.get("name"), "Design".into());
        if item == Item::Look && is(l.get("hints").and_then(|h| h.get("look"))) {
            out.push(Place::Design {
                design: design.clone(),
            });
        }
        let pages = l.get("pages").and_then(Json::as_array);
        for (i, p) in pages.into_iter().flatten().enumerate() {
            let used = match item {
                Item::Look => is(p.get("look")),
                Item::Panel => p
                    .get("panels")
                    .and_then(Json::as_array)
                    .is_some_and(|a| a.iter().any(|x| is(x.get("panel")) || tab(x))),
            };
            if used {
                out.push(Place::Page {
                    design: design.clone(),
                    page: name(p.get("name"), format!("Page {}", i + 1)),
                });
            }
        }
    }
    for s in panel_overlay::sources(&doc.overlays) {
        let used = match item {
            Item::Look => s.look == id,
            Item::Panel => s.panel == id,
        };
        if used {
            out.push(Place::Overlay { name: s.name });
        }
    }
    for d in overlay_design::designs(&doc.overlay_designs) {
        let used = match item {
            Item::Look => d.look == id || d.pages.iter().any(|p| p.look.as_deref() == Some(id)),
            Item::Panel => d
                .pages
                .iter()
                .flat_map(|p| &p.parts)
                .any(|x| x.panel.as_deref() == Some(id)),
        };
        if used {
            out.push(Place::OverlayDesign { name: d.name });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const ID: &str = "00000000000000aa";

    fn doc() -> CockpitDoc {
        serde_json::from_value(json!({
            "v": 1, "rev": 3,
            // The id as text elsewhere is no use of it.
            "panels": { "panel-1a": { "name": ID, "elements": [{ "text": ID }] } },
            "looks": { "look-1a": { "name": ID } },
            "layouts": [
                { "kind": "design", "id": "d1", "name": "Flight\u{202e}\u{7} deck", "hints": { "look": ID },
                  "pages": [
                    { "id": ID, "name": "Main", "panels": [{ "id": ID, "panel": "builtin-speed" }, { "id": "p2", "panel": ID }, { "id": "p3", "panel": ID }] },
                    { "id": "b", "look": ID, "panels": [] }
                  ] },
                { "kind": "design", "id": ID, "name": ID, "hints": { "look": "hud" }, "pages": [] },
                { "kind": "later", "hints": { "look": ID }, "pages": "x" }
            ],
            "overlays": {
                "panel-1": { "name": "Stream", "panel": ID, "look": "hud" },
                "panel-2": { "name": ID, "panel": "panel-1a", "look": ID },
                "elsewhere": { "panel": ID }
            },
            "overlay_designs": {
                "overlay-1": { "kind": "overlay", "name": "Whole stream", "look": "hud",
                  "pages": [{ "id": "a", "parts": [{ "id": "x", "panel": ID, "x": 0, "y": 0, "w": 0.2, "h": 0.2 }] },
                            { "id": "b", "look": ID, "parts": [] }] }
            }
        }))
        .unwrap()
    }

    #[test]
    fn uses_are_read_from_their_own_fields() {
        let d = doc();
        assert_eq!(
            uses(&d, Item::Panel, ID),
            [
                Place::Page {
                    design: "Flight deck".into(),
                    page: "Main".into()
                },
                Place::Overlay {
                    name: "Stream".into()
                },
                Place::OverlayDesign {
                    name: "Whole stream".into()
                }
            ]
        );
        assert_eq!(
            uses(&d, Item::Look, ID),
            [
                Place::Design {
                    design: "Flight deck".into()
                },
                Place::Page {
                    design: "Flight deck".into(),
                    page: "Page 2".into()
                },
                Place::Overlay { name: ID.into() },
                Place::OverlayDesign {
                    name: "Whole stream".into()
                }
            ]
        );
        assert!(uses(&d, Item::Panel, "00000000000000ab").is_empty());
        assert!(uses(&CockpitDoc::empty(), Item::Look, ID).is_empty());
    }

    #[test]
    fn a_panel_behind_a_tab_is_used() {
        let d: CockpitDoc = serde_json::from_value(json!({
            "v": 1, "rev": 1,
            "layouts": [{ "kind": "design", "id": "d1", "name": "Deck", "pages": [
                { "id": "a", "name": "Main", "panels": [{ "id": "p1", "panel": "builtin-speed", "tabs": ["panel-1a", ID] }] },
                { "id": "b", "name": "Text", "panels": [{ "id": "p1", "panel": "builtin-speed", "tabs": ID }] }
            ] }]
        }))
        .unwrap();
        assert_eq!(
            uses(&d, Item::Panel, ID),
            [Place::Page {
                design: "Deck".into(),
                page: "Main".into()
            }]
        );
    }
}
