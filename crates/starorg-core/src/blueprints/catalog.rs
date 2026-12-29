//! Blueprint display names to match imported names against (addendum §4).
//!
//! The real catalog is [`GameDataCatalog`]: the English display name of each blueprint's
//! output item (spec 6.1: `CraftingBlueprintRecord` → produced entity → its name key →
//! the stock `global.ini` text). Tests and the hidden `--test-catalog` option use
//! [`ListCatalog`].

use super::normalize;
use crate::enhance::stock_name;
use crate::ini::StockIni;
use crate::model::GameData;
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogEntry {
    /// Blueprint record id (GUID or record name).
    pub id: String,
    /// Record short name (`BP_CRAFT_...`).
    pub record: String,
    /// English display name of the produced item.
    pub name: String,
}

pub trait BlueprintCatalog {
    fn blueprints(&self) -> Vec<CatalogEntry>;
}

/// Blueprints of one build: `GameData` records, named through the stock text of the same
/// build, with the built-in name patches on top ([`crate::patch::builtin_item_names`]: a
/// curated name for a missing one, the real name for one CIG swapped with a sibling's). A
/// blueprint whose produced item still has no name is left out (it cannot be matched by name).
pub struct GameDataCatalog<'a> {
    pub game_data: &'a GameData,
    pub stock: &'a StockIni,
}

impl<'a> GameDataCatalog<'a> {
    pub fn new(game_data: &'a GameData, stock: &'a StockIni) -> Self {
        Self { game_data, stock }
    }
}

impl BlueprintCatalog for GameDataCatalog<'_> {
    fn blueprints(&self) -> Vec<CatalogEntry> {
        let fixed = crate::patch::builtin_item_names(self.stock);
        self.game_data
            .blueprints
            .iter()
            .filter_map(|bp| {
                let key = bp.produces_name_key.as_deref();
                let patched = key
                    .and_then(crate::model::loc_key)
                    .and_then(|k| fixed.get(&crate::ini::fold_key(k)));
                let name = match patched {
                    Some(v) => v.as_str(),
                    None => stock_name(self.stock, key)?,
                };
                let id = if bp.id.is_empty() {
                    bp.short_name().to_string()
                } else {
                    bp.id.clone()
                };
                Some(CatalogEntry {
                    id,
                    record: bp.short_name().to_string(),
                    name: name.to_string(),
                })
            })
            .collect()
    }
}

/// A fixed list (tests, and the hidden `--test-catalog` CLI option).
#[derive(Debug, Clone, Default)]
pub struct ListCatalog(pub Vec<CatalogEntry>);

impl ListCatalog {
    /// One blueprint per line: `id<TAB>name`, or just `name` (the name is then the id).
    /// Blank lines and lines starting with `#` are skipped.
    pub fn parse(text: &str) -> Self {
        let entries = text
            .lines()
            .map(str::trim_end)
            .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
            .map(|l| match l.split_once('\t') {
                Some((id, name)) => CatalogEntry {
                    id: id.trim().to_string(),
                    record: id.trim().to_string(),
                    name: name.trim().to_string(),
                },
                None => CatalogEntry {
                    id: l.trim().to_string(),
                    record: l.trim().to_string(),
                    name: l.trim().to_string(),
                },
            })
            .collect();
        Self(entries)
    }
}

impl BlueprintCatalog for ListCatalog {
    fn blueprints(&self) -> Vec<CatalogEntry> {
        self.0.clone()
    }
}

/// Finds the blueprint behind an owned name the build does not have, because another text mod
/// was installed when the game logged it: the notification shows that mod's text.
///
/// - `S1A Slipstream`: class letter, size and grade before the name. The size also tells
///   blueprints that share a name apart.
/// - `Slipstream [STH-S1-A]`: the same after the name.
/// - `@item_Name_mrai_flightsuit_01_07_12`: the name key itself, for an item without a name.
/// - `WhiteHot Racing Helmet`: that mod's own name for an item stock leaves unnamed.
///
/// A name the build does have is never touched (`M3A Cannon` is a real one), and a name that
/// could be several blueprints is left alone.
#[derive(Debug, Clone, Default)]
pub struct Resolver {
    /// Normalised name -> (id, lower-case record).
    by_name: BTreeMap<String, Vec<(String, String)>>,
    /// Normalised name -> display name.
    display: BTreeMap<String, String>,
    /// Lower-case record short name -> (id, normalised name).
    by_record: BTreeMap<String, (String, String)>,
}

/// A blueprint [`Resolver::resolve`] found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    pub id: String,
    /// Normalised name in this build.
    pub key: String,
    /// Display name in this build.
    pub name: String,
    /// No other blueprint of the build has that name.
    pub unique: bool,
}

impl Resolver {
    pub fn new(entries: impl IntoIterator<Item = CatalogEntry>) -> Self {
        let mut out = Self::default();
        for e in entries {
            let key = normalize(&e.name);
            if key.is_empty() {
                continue;
            }
            let record = e.record.to_ascii_lowercase();
            out.by_record
                .insert(record.clone(), (e.id.clone(), key.clone()));
            out.display.entry(key.clone()).or_insert(e.name);
            let ids = out.by_name.entry(key).or_default();
            if !ids.iter().any(|(id, _)| *id == e.id) {
                ids.push((e.id, record));
            }
        }
        out
    }

    /// `None` when the build has the name itself, or nothing (or no single blueprint) fits.
    pub fn resolve(&self, name: &str) -> Option<Resolved> {
        let name = normalize(name);
        if self.by_name.contains_key(&name) {
            return None;
        }
        if let Some(k) = name.strip_prefix('@') {
            let k = k.split(',').next().unwrap_or(k);
            let k = k.strip_prefix("item_name").unwrap_or(k);
            let k = k.strip_suffix("_name").unwrap_or(k);
            let record = format!("bp_craft_{}", k.trim_start_matches('_'));
            let (id, key) = self.by_record.get(&record)?;
            return Some(self.found(id, key));
        }
        if let Some((size, rest)) = split_mod_prefix(&name).or_else(|| split_mod_suffix(&name)) {
            let all = self.by_name.get(rest)?;
            let one = match all.as_slice() {
                [one] => one,
                _ => {
                    let mut fit = all.iter().filter(|(_, r)| record_size(r) == Some(size));
                    let one = fit.next()?;
                    if fit.next().is_some() {
                        return None;
                    }
                    one
                }
            };
            return Some(self.found(&one.0, rest));
        }
        let (paint, item) = name.split_once(" racing ")?;
        if !matches!(item, "helmet" | "flight suit") {
            return None;
        }
        let key = format!("neutrino racing {item} {paint}");
        match self.by_name.get(&key)?.as_slice() {
            [(id, _)] => Some(self.found(id, &key)),
            _ => None,
        }
    }

    fn found(&self, id: &str, key: &str) -> Resolved {
        Resolved {
            id: id.to_string(),
            key: key.to_string(),
            name: self.display.get(key).cloned().unwrap_or_default(),
            unique: self.by_name.get(key).is_some_and(|v| v.len() == 1),
        }
    }
}

/// `s1a slipstream` -> (1, `slipstream`); the name is normalised already.
fn split_mod_prefix(name: &str) -> Option<(u8, &str)> {
    let (tag, rest) = name.split_once(' ')?;
    let size = tag
        .strip_prefix(['c', 'i', 'm', 'r', 's'])?
        .strip_suffix(['a', 'b', 'c', 'd'])?;
    let digits = (1..=2).contains(&size.len()) && size.bytes().all(|b| b.is_ascii_digit());
    (digits && !rest.is_empty()).then(|| size.parse().ok().map(|n| (n, rest)))?
}

/// `slipstream [sth-s1-a]` -> (1, `slipstream`); the name is normalised already.
fn split_mod_suffix(name: &str) -> Option<(u8, &str)> {
    let (rest, tag) = name.strip_suffix(']')?.rsplit_once(" [")?;
    let mut parts = tag.split('-');
    let (class, size, grade) = (parts.next()?, parts.next()?, parts.next()?);
    let size = size.strip_prefix('s')?;
    let ok = parts.next().is_none()
        && (2..=4).contains(&class.len())
        && class.bytes().all(|b| b.is_ascii_lowercase())
        && (1..=2).contains(&size.len())
        && size.bytes().all(|b| b.is_ascii_digit())
        && matches!(grade, "a" | "b" | "c" | "d");
    if !ok || rest.is_empty() {
        return None;
    }
    Some((size.parse().ok()?, rest))
}

/// `bp_craft_radr_chco_s03_broudspec` -> 3.
fn record_size(record: &str) -> Option<u8> {
    record
        .split('_')
        .filter_map(|p| p.strip_prefix('s'))
        .find(|p| p.len() == 2 && p.bytes().all(|b| b.is_ascii_digit()))?
        .parse()
        .ok()
}

/// Normalised name → candidate ids (sorted, unique).
pub fn index(catalog: &dyn BlueprintCatalog) -> BTreeMap<String, Vec<String>> {
    let mut m: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for e in catalog.blueprints() {
        let k = normalize(&e.name);
        if k.is_empty() {
            continue;
        }
        let ids = m.entry(k).or_default();
        if !ids.contains(&e.id) {
            ids.push(e.id);
        }
    }
    for ids in m.values_mut() {
        ids.sort();
    }
    m
}

/// Normalised blueprint names of a catalog, for [`super::logscan::Store::known_names`].
pub fn names(catalog: &dyn BlueprintCatalog) -> std::collections::BTreeSet<String> {
    index(catalog).into_keys().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_index() {
        let c =
            ListCatalog::parse("# test\nbp_a\tAlpha Helmet\n\nbp_b\talpha  helmet\nBeta Core\n");
        assert_eq!(c.0.len(), 3);
        let i = index(&c);
        assert_eq!(i["alpha helmet"], vec!["bp_a", "bp_b"]);
        assert_eq!(i["beta core"], vec!["Beta Core"]);
        let stock = StockIni::parse(b"\xEF\xBB\xBF".to_vec());
        assert!(index(&GameDataCatalog::new(&GameData::default(), &stock)).is_empty());
    }

    /// Names a text mod wrote into the log find their blueprint; real names stay.
    #[test]
    fn resolves_names_of_other_text_mods() {
        let e = |id: &str, record: &str, name: &str| CatalogEntry {
            id: id.into(),
            record: record.into(),
            name: name.into(),
        };
        let r = Resolver::new([
            e(
                "slip",
                "BP_CRAFT_POWR_TYDT_S01_Slipstream_SCItem",
                "Slipstream",
            ),
            e(
                "broad2",
                "BP_CRAFT_RADR_CHCO_S02_BroadSpec_Lite",
                "BroadSpec",
            ),
            e("broad3", "BP_CRAFT_RADR_CHCO_S03_BroudSpec", "BroadSpec"),
            e("cannon", "BP_CRAFT_KLWE_LaserCannon_S1", "M3A Cannon"),
            e("plain", "BP_CRAFT_Plain", "Cannon"),
            e(
                "suit",
                "BP_CRAFT_mrai_flightsuit_01_07_12",
                "Neutrino Racing Flight Suit BlackFire",
            ),
            e(
                "nozzle",
                "BP_CRAFT_Nozzle_FuelGiver_GRIN_NozzleVeryFast",
                "Lindstrom",
            ),
            e(
                "white",
                "BP_CRAFT_mrai_flightsuit_helmet_01_07_02",
                "Neutrino Racing Helmet WhiteHot",
            ),
        ]);
        let id = |n: &str| r.resolve(n).map(|x| x.id);
        assert_eq!(id("S1A Slipstream").as_deref(), Some("slip"));
        assert_eq!(id("I3B BroadSpec").as_deref(), Some("broad3"));
        assert_eq!(id("I2B BroadSpec").as_deref(), Some("broad2"));
        assert!(!r.resolve("I3B BroadSpec").unwrap().unique);
        assert_eq!(id("I4B BroadSpec"), None, "no blueprint of that size");
        assert_eq!(id("Slipstream [STH-S1-A]").as_deref(), Some("slip"));
        assert_eq!(id("BroadSpec [IND-S3-B]").as_deref(), Some("broad3"));
        assert_eq!(
            id("@item_Name_mrai_flightsuit_01_07_12").as_deref(),
            Some("suit")
        );
        assert_eq!(
            id("@Nozzle_FuelGiver_GRIN_NozzleVeryFast_Name").as_deref(),
            Some("nozzle")
        );
        assert_eq!(id("WhiteHot Racing Helmet").as_deref(), Some("white"));
        for n in [
            "Slipstream",
            "M3A Cannon",
            "BroadSpec",
            "X1A Slipstream",
            "S1E Slipstream",
            "S0 Helix",
            "S1A Unknown",
            "Slipstream [tail]",
            "Slipstream [STH-S1]",
            "Unknown [STH-S1-A]",
            "@item_Name_unknown",
            "RedHot Racing Helmet",
            "",
        ] {
            assert_eq!(id(n), None, "{n}");
        }
    }

    /// The built-in name fixes: the Antium Jet helmet stock-named after the core no longer
    /// shares its name, and the Maroon arms stock-named "Antium Helmet Jet" no longer takes
    /// the helmet's; a curated name names a blueprint whose item stock leaves unnamed.
    #[test]
    fn built_in_name_fixes_name_blueprints() {
        let stock = StockIni::parse(
            b"\xEF\xBB\xBFitem_Name_qrt_specialist_heavy_core_01_01_12=Antium Core Jet\r\n\
              item_Name_qrt_specialist_heavy_helmet_01_01_12=Antium Core Jet\r\n\
              item_Name_qrt_specialist_heavy_arms_01_01_13=Antium Helmet Jet\r\n"
                .to_vec(),
        );
        let bp = |id: &str, key: &str| crate::model::Blueprint {
            record_name: format!("BP_{id}"),
            id: id.into(),
            produces_name_key: Some(format!("@{key}")),
            ..Default::default()
        };
        let gd = GameData {
            blueprints: vec![
                bp("core", "item_Name_qrt_specialist_heavy_core_01_01_12"),
                bp("helmet", "item_Name_qrt_specialist_heavy_helmet_01_01_12"),
                bp("arms", "item_Name_qrt_specialist_heavy_arms_01_01_13"),
                bp("verdict", "item_Nameksar_lmg_energy_01"),
            ],
            ..Default::default()
        };
        let i = index(&GameDataCatalog::new(&gd, &stock));
        assert_eq!(i["antium core jet"], vec!["core"]);
        assert_eq!(i["antium helmet jet"], vec!["helmet"]);
        assert_eq!(i["antium arms maroon"], vec!["arms"]);
        assert_eq!(i["verdict lmg"], vec!["verdict"]);
        // CIG fixed the helmet: its own name wins, the entry retires.
        let fixed = StockIni::parse(
            b"\xEF\xBB\xBFitem_Name_qrt_specialist_heavy_helmet_01_01_12=Antium Helmet Jet II\r\n"
                .to_vec(),
        );
        let i = index(&GameDataCatalog::new(&gd, &fixed));
        assert_eq!(i["antium helmet jet ii"], vec!["helmet"]);
    }
}
