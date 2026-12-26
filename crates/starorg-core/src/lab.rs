//! Links to StarOrg Lab (`https://lab.starorg.tools`), shared by the app ("Open in Lab") and the
//! MCP server's map links. Pure text: nothing here opens a link or uses the network.
//!
//! Every id goes in only when it is plain (letters, digits, `_`, `-`), so a value from outside
//! can never add a parameter or change the page. The Lab has LIVE and PTU data only: any other
//! channel gives no link.

const BASE: &str = "https://lab.starorg.tools";

/// The Lab pages that take a ship.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShipPage {
    /// Time to kill, with the ship as the target.
    TimeToKill,
    /// Missiles & countermeasures, with the ship as the target.
    Missiles,
    /// Fire targets.
    FireTargets,
}

impl ShipPage {
    const fn file(self) -> &'static str {
        match self {
            Self::TimeToKill => "ttk.html",
            Self::Missiles => "ordnance.html",
            Self::FireTargets => "fire.html",
        }
    }
}

/// `LIVE` / `PTU` as the Lab spells them; `None` for a channel it has no data of.
pub fn channel(name: &str) -> Option<&'static str> {
    if name.eq_ignore_ascii_case("live") {
        Some("live")
    } else if name.eq_ignore_ascii_case("ptu") {
        Some("ptu")
    } else {
        None
    }
}

/// The id when it is plain, else `None`.
fn plain(id: &str) -> Option<&str> {
    (!id.is_empty()
        && id.len() <= 128
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'))
    .then_some(id)
}

/// A ship's page. `record` is the ship's record name without its type (`AEGS_Gladius`), which
/// is the Lab's ship id.
pub fn ship(ch: &str, page: ShipPage, record: &str) -> Option<String> {
    Some(format!(
        "{BASE}/{}?channel={}&ship={}",
        page.file(),
        channel(ch)?,
        plain(record)?
    ))
}

/// What a map link opens on. The map reads its view from the query string and drops values it
/// does not know, so a link to a place it lacks still opens the system.
#[derive(Debug, Clone, Default)]
pub struct MapView<'a> {
    pub system: Option<&'a str>,
    /// A starmap record (`StarMapObject.Stanton1_Lorville`) or its bare name.
    pub place: Option<&'a str>,
    /// Open the place's surface (a planet or moon).
    pub surface: bool,
    /// An ore element (`quantainium_raw`), shown on the mining tab.
    pub ore: Option<&'a str>,
}

/// `StarMapObject.Stanton1` -> `Stanton1`; anything but a plain id -> None.
fn map_id(record: &str) -> Option<&str> {
    plain(record.strip_prefix("StarMapObject.").unwrap_or(record))
}

/// `gold_ore` / `quantainium_raw` -> the map's ore id (`gold`, `quantainium`; it spells
/// aluminium the British way).
fn map_ore(element: &str) -> Option<String> {
    let e = element.to_ascii_lowercase();
    let base = e
        .strip_suffix("_ore")
        .or_else(|| e.strip_suffix("_raw"))
        .unwrap_or(&e);
    let base = if base == "aluminum" {
        "aluminium"
    } else {
        base
    };
    plain(base).map(str::to_string)
}

/// A link to the map. A value that is not plain is left out.
pub fn map(ch: &str, v: &MapView<'_>) -> Option<String> {
    let mut q = vec![format!("channel={}", channel(ch)?)];
    if let Some(sys) = v.system.and_then(map_id) {
        q.push(format!("sys={sys}"));
    }
    if let Some(id) = v.place.and_then(map_id) {
        q.push(format!("sel={id}"));
        if v.surface {
            q.push(format!("surf={id}"));
        }
    }
    if let Some(ore) = v.ore.and_then(map_ore) {
        q.push("tab=mining".into());
        q.push(format!("ore={ore}"));
    } else if v.surface {
        q.push("tab=mining".into());
    }
    Some(format!("{BASE}/map.html?{}", q.join("&")))
}

/// The map's mining tab on one ore; unlike [`map`], no link at all when the ore is not plain.
pub fn ore(ch: &str, element: &str) -> Option<String> {
    map_ore(element)?;
    map(
        ch,
        &MapView {
            ore: Some(element),
            ..MapView::default()
        },
    )
}

/// The map on a system, and on one place in it. Unlike [`map`], no link at all when an id is
/// not plain: the player asked for this place, not for the map.
pub fn place(ch: &str, system: &str, record: Option<&str>) -> Option<String> {
    map_id(system)?;
    if let Some(r) = record {
        map_id(r)?;
    }
    map(
        ch,
        &MapView {
            system: Some(system),
            place: record,
            ..MapView::default()
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ship_links_name_page_channel_and_record() {
        assert_eq!(
            ship("LIVE", ShipPage::TimeToKill, "AEGS_Gladius").as_deref(),
            Some("https://lab.starorg.tools/ttk.html?channel=live&ship=AEGS_Gladius")
        );
        assert_eq!(
            ship("ptu", ShipPage::Missiles, "AEGS_Gladius").as_deref(),
            Some("https://lab.starorg.tools/ordnance.html?channel=ptu&ship=AEGS_Gladius")
        );
        assert_eq!(
            ship("LIVE", ShipPage::FireTargets, "AEGS_Gladius").as_deref(),
            Some("https://lab.starorg.tools/fire.html?channel=live&ship=AEGS_Gladius")
        );
    }

    #[test]
    fn no_link_for_other_channels_or_odd_ids() {
        assert_eq!(ship("EPTU", ShipPage::TimeToKill, "AEGS_Gladius"), None);
        for bad in ["", "a&b=c", "../x", "a b", "a#b", &"a".repeat(129)] {
            assert_eq!(ship("LIVE", ShipPage::TimeToKill, bad), None, "{bad}");
            assert_eq!(ore("LIVE", bad), None, "{bad}");
        }
        assert_eq!(ore("TECH-PREVIEW", "gold_ore"), None);
    }

    #[test]
    fn place_links_carry_channel_system_and_place_only() {
        let lorville = "StarMapObject.Stanton1_Lorville";
        assert_eq!(
            place("LIVE", "Stanton", Some(lorville)).as_deref(),
            Some(
                "https://lab.starorg.tools/map.html?channel=live&sys=Stanton&sel=Stanton1_Lorville"
            )
        );
        assert_eq!(
            place("PTU", "Pyro", None).as_deref(),
            Some("https://lab.starorg.tools/map.html?channel=ptu&sys=Pyro")
        );
        assert_eq!(place("EPTU", "Stanton", Some(lorville)), None);
        for bad in ["", "a&b=c", "Pyro I", "a#b", &"a".repeat(129)] {
            assert_eq!(place("LIVE", bad, Some(lorville)), None, "{bad}");
            assert_eq!(place("LIVE", "Stanton", Some(bad)), None, "{bad}");
        }
    }

    #[test]
    fn ore_links_use_the_maps_ids() {
        assert_eq!(
            ore("LIVE", "quantainium_raw").as_deref(),
            Some("https://lab.starorg.tools/map.html?channel=live&tab=mining&ore=quantainium")
        );
        assert_eq!(ore("PTU", "aluminum_ore"), ore("PTU", "aluminium"));
    }
}
