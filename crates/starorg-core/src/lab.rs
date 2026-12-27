//! Links to StarOrg Lab (`https://lab.starorg.tools`), shared by the app ("Open in Lab") and the
//! MCP server's map links. Pure text: nothing here opens a link or uses the network.
//!
//! Every id goes in only when it is plain (letters, digits, `_`, `-`), so a value from outside
//! can never add a parameter or change the page. The Lab has LIVE and PTU data only: any other
//! channel gives no link.

use crate::ini::StockIni;
use crate::model::{GameData, WeaponClass, is_placeholder_name, short_name};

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

/// Armor slots of the Lab's Personal kit page, with the game's `AttachDef.Type`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArmorSlot {
    Undersuit,
    Helmet,
    Core,
    Arms,
    Legs,
    Backpack,
}

impl ArmorSlot {
    const fn id(self) -> &'static str {
        match self {
            Self::Undersuit => "undersuit",
            Self::Helmet => "helmet",
            Self::Core => "core",
            Self::Arms => "arms",
            Self::Legs => "legs",
            Self::Backpack => "backpack",
        }
    }

    /// `Char_Armor_Torso` -> the core slot; `None` for anything that is not armor.
    pub fn of_type(item_type: &str) -> Option<Self> {
        const TYPES: &[(&str, ArmorSlot)] = &[
            ("Char_Armor_Undersuit", ArmorSlot::Undersuit),
            ("Char_Armor_Helmet", ArmorSlot::Helmet),
            ("Char_Armor_Torso", ArmorSlot::Core),
            ("Char_Armor_Arms", ArmorSlot::Arms),
            ("Char_Armor_Legs", ArmorSlot::Legs),
            ("Char_Armor_Backpack", ArmorSlot::Backpack),
        ];
        TYPES
            .iter()
            .find(|(t, _)| t.eq_ignore_ascii_case(item_type))
            .map(|(_, s)| *s)
    }
}

/// Weapon slots of the Lab's Personal kit page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GunSlot {
    Primary,
    Sidearm,
}

/// An item the Lab has a page for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Item {
    /// Missiles & countermeasures, with the missile picked.
    Missile,
    /// Personal kit, with the piece worn.
    Armor(ArmorSlot),
    /// Personal kit, with the weapon carried and under test.
    Gun(GunSlot),
}

/// The item class a record stands for: a blueprint's product, else the record itself.
pub fn item_class(gd: &GameData, record: &str) -> String {
    let short = short_name(record);
    gd.blueprints
        .iter()
        .find(|b| b.short_name().eq_ignore_ascii_case(short))
        .and_then(|b| b.produces.as_deref())
        .map_or(short, short_name)
        .to_string()
}

/// What the Lab can open for an item class, by the same rules the Lab builds its lists with, so
/// a record it left out (a template, a grenade, a prop, a rocket) gets no link. The Lab's pages
/// take no ship weapon in their address, so those have none either.
pub fn item(gd: &GameData, stock: &StockIni, class: &str) -> Option<Item> {
    let class = plain(short_name(class))?;
    let is = |record: &str| short_name(record).eq_ignore_ascii_case(class);
    if let Some(m) = gd.missiles.iter().find(|m| is(&m.item.record_name)) {
        return (!m.item.is_template && !m.is_bomb && m.tracking_signal.is_some())
            .then(|| missile_id(class))
            .flatten()
            .map(|_| Item::Missile);
    }
    if let Some(w) = gd.weapons.iter().find(|w| is(&w.item.record_name)) {
        let sub = w.item.sub_type.as_deref()?;
        let known = ["Small", "Medium", "Large", "Gadget", "Gun"].contains(&sub);
        if w.class != WeaponClass::Fps || w.item.is_template || w.mass.is_none() || !known {
            return None;
        }
        let small = w.item.size? <= 1 && sub != "Gun";
        return Some(Item::Gun(if small {
            GunSlot::Sidearm
        } else {
            GunSlot::Primary
        }));
    }
    let n = gd
        .item_names
        .iter()
        .find(|n| n.class.eq_ignore_ascii_case(class))?;
    let slot = ArmorSlot::of_type(&n.kind)?;
    let name = stock.value(n.name.trim_start_matches('@'))?;
    (!is_placeholder_name(Some(name))).then_some(Item::Armor(slot))
}

/// The Lab's missile id: the record in lower case. It lists `misl_` records only.
fn missile_id(record: &str) -> Option<String> {
    let id = plain(record)?.to_ascii_lowercase();
    (id.starts_with("misl_") && !id.contains("template")).then_some(id)
}

/// An item's page. `record` is the class name, the Lab's id in lower case.
pub fn item_page(ch: &str, item: Item, record: &str) -> Option<String> {
    let ch = channel(ch)?;
    let id = plain(record)?.to_ascii_lowercase();
    Some(match item {
        // An empty `attacker` means any ship: the page's own default could not carry every
        // missile and would swap it for one it can.
        Item::Missile => {
            let id = missile_id(&id)?;
            format!("{BASE}/ordnance.html?channel={ch}&attacker=&missile={id}")
        }
        Item::Armor(slot) => {
            let slot = slot.id();
            let kit = format!(r#"{{"v":1,"ch":"{ch}","armor":{{"{slot}":"{id}"}}}}"#);
            format!("{BASE}/kit.html?channel={ch}&k={}", base64url(&kit))
        }
        Item::Gun(slot) => {
            let (slot, view) = match slot {
                GunSlot::Primary => ("primary", String::new()),
                // The page tests the primary unless the view says otherwise.
                GunSlot::Sidearm => (
                    "sidearm",
                    format!("&s={}", base64url(r#"{"test":"sidearm"}"#)),
                ),
            };
            let kit = format!(r#"{{"v":1,"ch":"{ch}","guns":{{"{slot}":{{"id":"{id}"}}}}}}"#);
            format!("{BASE}/kit.html?channel={ch}&k={}{view}", base64url(&kit))
        }
    })
}

/// Base64 with the URL alphabet and no padding (RFC 4648 section 5).
fn base64url(s: &str) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(s.len().div_ceil(3) * 4);
    for c in s.as_bytes().chunks(3) {
        let n = c
            .iter()
            .chain([0, 0].iter())
            .take(3)
            .fold(0u32, |n, b| n << 8 | u32::from(*b));
        for i in 0..=c.len() {
            out.push(char::from(ABC[(n >> (18 - 6 * i) & 63) as usize]));
        }
    }
    out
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

/// The map on one surface site of its body, the link its "Copy link" gives for that view:
/// `sel=s:<body>:<site>` and the body's surface open. `site` is the map's own short id (hex);
/// ids are of one bake of the Lab's sites, so a later bake can leave the link on the system.
pub fn site(ch: &str, system: &str, body: &str, site: &str) -> Option<String> {
    let hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
    if !(6..=32).contains(&site.len()) || !site.bytes().all(hex) {
        return None;
    }
    Some(format!(
        "{BASE}/map.html?channel={}&sys={}&sel=s:{body}:{site}&surf={body}",
        channel(ch)?,
        map_id(system)?,
        body = plain(body)?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn site_links_open_the_surface_on_the_site() {
        assert_eq!(
            site("LIVE", "Nyx", "Nyx1", "4b6f7792ed").as_deref(),
            Some(
                "https://lab.starorg.tools/map.html?channel=live&sys=Nyx&sel=s:Nyx1:4b6f7792ed&surf=Nyx1"
            )
        );
        assert_eq!(site("TECH-PREVIEW", "Nyx", "Nyx1", "4b6f7792ed"), None);
        for bad in ["", "4b6f", "4B6F7792ED", "4b6f7792ed&x=1", &"a".repeat(33)] {
            assert_eq!(site("LIVE", "Nyx", "Nyx1", bad), None, "{bad}");
        }
        assert_eq!(site("LIVE", "Nyx", "Nyx 1", "4b6f7792ed"), None);
        assert_eq!(site("LIVE", "a&b", "Nyx1", "4b6f7792ed"), None);
    }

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
    fn base64url_matches_the_rfc() {
        for (t, b) in [
            ("", ""),
            ("f", "Zg"),
            ("fo", "Zm8"),
            ("foo", "Zm9v"),
            ("foobar", "Zm9vYmFy"),
            ("??>", "Pz8-"),
            ("???", "Pz8_"),
        ] {
            assert_eq!(base64url(t), b, "{t}");
        }
    }

    #[test]
    fn item_links_open_the_missile_or_wear_the_piece() {
        assert_eq!(
            item_page("LIVE", Item::Missile, "MISL_S02_IR_TEST").as_deref(),
            Some(
                "https://lab.starorg.tools/ordnance.html?channel=live&attacker=&missile=misl_s02_ir_test"
            )
        );
        // {"v":1,"ch":"ptu","armor":{"core":"syn_core_01"}}
        assert_eq!(
            item_page("PTU", Item::Armor(ArmorSlot::Core), "SYN_core_01").as_deref(),
            Some(
                "https://lab.starorg.tools/kit.html?channel=ptu&k=eyJ2IjoxLCJjaCI6InB0dSIsImFybW9yIjp7ImNvcmUiOiJzeW5fY29yZV8wMSJ9fQ"
            )
        );
        // {"v":1,"ch":"live","guns":{"sidearm":{"id":"syn_pistol_01"}}} and {"test":"sidearm"}
        assert_eq!(
            item_page("LIVE", Item::Gun(GunSlot::Sidearm), "syn_pistol_01").as_deref(),
            Some(
                "https://lab.starorg.tools/kit.html?channel=live&k=eyJ2IjoxLCJjaCI6ImxpdmUiLCJndW5zIjp7InNpZGVhcm0iOnsiaWQiOiJzeW5fcGlzdG9sXzAxIn19fQ&s=eyJ0ZXN0Ijoic2lkZWFybSJ9"
            )
        );
        for bad in ["", "a\"b", "a&b", "a b", &"a".repeat(129)] {
            for i in [
                Item::Missile,
                Item::Armor(ArmorSlot::Legs),
                Item::Gun(GunSlot::Primary),
            ] {
                assert_eq!(item_page("LIVE", i, bad), None, "{bad}");
            }
        }
        assert_eq!(item_page("LIVE", Item::Missile, "rckt_s02_test"), None);
        assert_eq!(item_page("LIVE", Item::Missile, "misl_template"), None);
        assert_eq!(
            item_page("EPTU", Item::Gun(GunSlot::Primary), "syn_rifle_01"),
            None
        );
    }

    #[test]
    fn items_the_lab_lists_and_nothing_else() {
        use crate::model::{Blueprint, ItemIdentity, ItemName, Missile, Weapon};
        let ident = |name: &str, sub: &str, size| ItemIdentity {
            record_name: format!("EntityClassDefinition.{name}"),
            sub_type: Some(sub.into()),
            size: Some(size),
            ..ItemIdentity::default()
        };
        let gun = |name, sub, size, class| Weapon {
            item: ident(name, sub, size),
            class,
            mass: Some(1.0),
            ..Weapon::default()
        };
        let armor = |class: &str, name: &str, kind: &str| ItemName {
            class: class.into(),
            name: name.into(),
            desc: None,
            kind: kind.into(),
        };
        let mut template = gun("syn_rifle_template", "Medium", 2, WeaponClass::Fps);
        template.item.is_template = true;
        let missile = |name, signal: Option<&str>| Missile {
            item: ident(name, "Missile", 2),
            tracking_signal: signal.map(str::to_string),
            ..Missile::default()
        };
        let gd = GameData {
            weapons: vec![
                gun("syn_rifle_01", "Medium", 2, WeaponClass::Fps),
                gun("syn_pistol_01", "Small", 1, WeaponClass::Fps),
                gun("syn_smg_01", "Gun", 1, WeaponClass::Fps),
                gun("syn_grenade_01", "Grenade", 1, WeaponClass::Fps),
                gun("SYN_Cannon_S3", "Gun", 3, WeaponClass::Ship),
                template,
            ],
            missiles: vec![
                missile("MISL_S02_IR_TEST", Some("Infrared")),
                missile("MISL_S02_DUMB_TEST", None),
                missile("RCKT_S02_TEST", Some("Infrared")),
            ],
            item_names: vec![
                armor("syn_core_01", "@item_core", "Char_Armor_Torso"),
                armor("syn_core_02", "@item_missing", "Char_Armor_Torso"),
                armor("syn_hat_01", "@item_core", "Char_Clothing_Hat"),
            ],
            blueprints: vec![Blueprint {
                record_name: "CraftingBlueprintRecord.BP_CRAFT_SYN_Rifle".into(),
                produces: Some("EntityClassDefinition.syn_rifle_01".into()),
                ..Blueprint::default()
            }],
            ..GameData::default()
        };
        let stock = StockIni::parse(b"\xEF\xBB\xBFitem_core=Test Core\r\n".to_vec());
        let of = |c: &str| item(&gd, &stock, c);
        assert_eq!(item_class(&gd, "BP_CRAFT_SYN_Rifle"), "syn_rifle_01");
        assert_eq!(
            item_class(&gd, "EntityClassDefinition.syn_hat_01"),
            "syn_hat_01"
        );
        assert_eq!(of("syn_rifle_01"), Some(Item::Gun(GunSlot::Primary)));
        assert_eq!(
            of("EntityClassDefinition.SYN_Pistol_01"),
            Some(Item::Gun(GunSlot::Sidearm))
        );
        assert_eq!(of("syn_smg_01"), Some(Item::Gun(GunSlot::Primary)));
        assert_eq!(of("misl_s02_ir_test"), Some(Item::Missile));
        assert_eq!(of("syn_core_01"), Some(Item::Armor(ArmorSlot::Core)));
        for none in [
            "syn_grenade_01",
            "SYN_Cannon_S3",
            "syn_rifle_template",
            "MISL_S02_DUMB_TEST",
            "RCKT_S02_TEST",
            "syn_core_02",
            "syn_hat_01",
            "nothing",
            "",
        ] {
            assert_eq!(of(none), None, "{none}");
        }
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
