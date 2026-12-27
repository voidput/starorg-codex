//! What the app's Ctrl+K search finds in a build: ships, missions, blueprints and (Developer
//! mode) the other named game records. Built once from the cached game data; a search is a scan
//! over the folded names and never reads a file.

use crate::blueprints::finder::{CatalogItem, readable_title};
use crate::enhance::missions::{groups, record_label, usable};
use crate::fleet::Hull;
use crate::ini::StockIni;
use crate::model::{Contract, GameData, is_placeholder_name};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashSet};

/// Hits of one group at most, whatever is asked for.
pub const MAX_PER_GROUP: usize = 20;
/// Shorter searches answer nothing: they match nearly everything.
pub const MIN_QUERY: usize = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum HitKind {
    Ship,
    Mission,
    Blueprint,
    /// An item of the Shops screen.
    ShopItem,
    /// An item of the Loot screen.
    LootItem,
    /// A game record, opened in the Explorer (Developer mode).
    Record,
}

/// Where a hit opens, with what the screen needs to select it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(tag = "to", rename_all = "kebab-case")]
pub enum HitTarget {
    /// The Ships screen, every ship of the build.
    Ship { hull: String },
    /// A mission that awards blueprints: Blueprints, the Plan view's missions.
    BlueprintMission {
        title: String,
        record: String,
        generator: String,
    },
    /// Any other mission: its title in Strings.
    MissionText { key: String },
    /// `BlueprintRow::key`.
    Blueprint { key: String },
    /// `ShopItemMatch::key`.
    ShopItem { key: String },
    /// `LootSummary::id`.
    LootItem { id: String },
    /// The full record name (`EntityClassDefinition.<class>`): the Explorer finds no short ones.
    Record { name: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hit {
    pub name: String,
    /// What tells it from another with the same name; may be empty.
    pub detail: String,
    pub target: HitTarget,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HitGroup {
    pub kind: HitKind,
    /// Everything that matches, over the hits listed.
    pub total: u32,
    /// Best match first.
    pub hits: Vec<Hit>,
}

/// Lower case, every run of other characters one space.
pub fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_alphanumeric() {
            out.extend(c.to_lowercase());
        } else if !out.is_empty() && !out.ends_with(' ') {
            out.push(' ');
        }
    }
    out.truncate(out.trim_end().len());
    out
}

/// How well a folded text answers a folded query; smaller is better, `None` = not at all.
pub fn rank(text: &str, query: &str) -> Option<u8> {
    if query.is_empty() {
        return None;
    }
    if text == query {
        return Some(0);
    }
    if text.starts_with(query) {
        return Some(1);
    }
    if text
        .match_indices(query)
        .any(|(i, _)| text[..i].ends_with(' '))
    {
        return Some(2);
    }
    query.split(' ').all(|w| text.contains(w)).then_some(3)
}

#[derive(Debug, Clone)]
struct Entry {
    kind: HitKind,
    /// The folded name, and what else finds it.
    name: String,
    also: String,
    hit: Hit,
}

/// The searchable names of one build.
#[derive(Debug, Clone, Default)]
pub struct PaletteIndex {
    entries: Vec<Entry>,
}

impl PaletteIndex {
    /// `records`: also every named item record, for the Explorer.
    pub fn build(
        gd: &GameData,
        stock: &StockIni,
        hulls: &[Hull],
        blueprints: &[CatalogItem],
        records: bool,
    ) -> Self {
        let mut x = Self::default();
        for h in hulls {
            let mut detail = vec![if h.ground { "Ground vehicle" } else { "Ship" }.to_string()];
            detail.extend(h.maker.as_ref().map(|m| m.to_uppercase()));
            x.add(
                HitKind::Ship,
                h.name.trim(),
                &format!(
                    "{} {}",
                    h.short.as_deref().unwrap_or_default(),
                    h.record.as_deref().unwrap_or_default()
                ),
                detail.join(", "),
                HitTarget::Ship {
                    hull: h.hull.clone(),
                },
            );
        }
        x.missions(gd, stock, blueprints);
        for b in blueprints {
            let mut detail = vec![b.type_label.clone().unwrap_or_else(|| "Blueprint".into())];
            detail.extend(b.size.map(|s| format!("S{s}")));
            detail.extend(b.class.clone());
            detail.extend(b.manufacturer_name.clone().or(b.manufacturer.clone()));
            x.add(
                HitKind::Blueprint,
                &b.name,
                &b.record,
                detail.join(", "),
                HitTarget::Blueprint {
                    key: b.id.to_lowercase(),
                },
            );
        }
        for i in gd.item_names.iter().filter(|_| records) {
            let name = stock.value(i.name.trim_start_matches('@'));
            let named = !is_placeholder_name(name);
            x.add(
                HitKind::Record,
                name.filter(|_| named).unwrap_or(&i.class).trim(),
                &i.class,
                if named { &i.class } else { &i.kind }.to_string(),
                HitTarget::Record {
                    name: format!("EntityClassDefinition.{}", i.class),
                },
            );
        }
        x
    }

    /// Missions by title: each one that awards blueprints (Blueprints shows it), then every
    /// other title once.
    fn missions(&mut self, gd: &GameData, stock: &StockIni, blueprints: &[CatalogItem]) {
        let mut paying: BTreeMap<HitTarget, (u32, Vec<String>)> = BTreeMap::new();
        for m in blueprints
            .iter()
            .flat_map(|b| b.earn.iter().flatten())
            .map(|e| &e.mission)
        {
            let Some(title) = m.title.clone() else {
                continue;
            };
            let t = HitTarget::BlueprintMission {
                title,
                record: m.record.clone(),
                generator: m.generator.clone(),
            };
            paying
                .entry(t)
                .or_insert_with(|| (0, m.reputation.clone()))
                .0 += 1;
        }
        let mut titles: HashSet<String> = HashSet::new();
        for (target, (n, factions)) in paying {
            let HitTarget::BlueprintMission { title, record, .. } = &target else {
                continue;
            };
            titles.insert(fold(title));
            let mut detail = vec![format!("{n} blueprint{}", if n == 1 { "" } else { "s" })];
            detail.extend(factions.first().cloned());
            let (title, record) = (title.clone(), record.clone());
            self.add(
                HitKind::Mission,
                &title,
                &record,
                detail.join(", "),
                target.clone(),
            );
        }
        let contracts: Vec<&Contract> = gd.contracts.iter().filter(|c| usable(c)).collect();
        let mut seen: BTreeSet<String> = BTreeSet::new();
        for (key, group) in groups(&contracts, |c| c.title_key.as_ref()).values() {
            let Some(text) = stock.value(key).filter(|t| !is_placeholder_name(Some(t))) else {
                continue;
            };
            let title = readable_title(text);
            let folded = fold(&title);
            if folded.is_empty() || titles.contains(&folded) || !seen.insert(folded) {
                continue;
            }
            self.add(
                HitKind::Mission,
                title.trim(),
                &record_label(group),
                "Mission text".into(),
                HitTarget::MissionText { key: key.clone() },
            );
        }
    }

    fn add(&mut self, kind: HitKind, name: &str, also: &str, detail: String, target: HitTarget) {
        if name.is_empty() {
            return;
        }
        self.entries.push(Entry {
            kind,
            name: fold(name),
            also: fold(also),
            hit: Hit {
                name: name.to_string(),
                detail,
                target,
            },
        });
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Groups with a hit, in [`HitKind`] order, each with its best `per_group` hits.
    pub fn search(&self, query: &str, per_group: usize) -> Vec<HitGroup> {
        let q = fold(query);
        if q.chars().count() < MIN_QUERY {
            return vec![];
        }
        let mut by: BTreeMap<HitKind, Vec<(u8, &Entry)>> = BTreeMap::new();
        for e in &self.entries {
            // A match on the record name or short name comes after any match on the name.
            let r = rank(&e.name, &q).or_else(|| rank(&e.also, &q).map(|r| r + 4));
            if let Some(r) = r {
                by.entry(e.kind).or_default().push((r, e));
            }
        }
        by.into_iter()
            .map(|(kind, mut v)| {
                v.sort_by(|(ra, a), (rb, b)| {
                    (ra, a.name.len(), &a.name, &a.hit.detail).cmp(&(
                        rb,
                        b.name.len(),
                        &b.name,
                        &b.hit.detail,
                    ))
                });
                HitGroup {
                    kind,
                    total: v.len() as u32,
                    hits: v
                        .into_iter()
                        .take(per_group.min(MAX_PER_GROUP))
                        .map(|(_, e)| e.hit.clone())
                        .collect(),
                }
            })
            .collect()
    }
}

/// The best of a screen's own list (Shops, Loot) as a group; `None` without a match.
pub fn group_of<T>(
    kind: HitKind,
    rows: impl IntoIterator<Item = T>,
    query: &str,
    per_group: usize,
    name: impl Fn(&T) -> &str,
    hit: impl Fn(&T) -> Hit,
) -> Option<HitGroup> {
    let q = fold(query);
    if q.chars().count() < MIN_QUERY {
        return None;
    }
    let mut v: Vec<(u8, String, T)> = rows
        .into_iter()
        .filter_map(|r| {
            let n = fold(name(&r));
            Some((rank(&n, &q)?, n, r))
        })
        .collect();
    v.sort_by(|a, b| (a.0, a.1.len(), &a.1).cmp(&(b.0, b.1.len(), &b.1)));
    (!v.is_empty()).then(|| HitGroup {
        kind,
        total: v.len() as u32,
        hits: v
            .iter()
            .take(per_group.min(MAX_PER_GROUP))
            .map(|x| hit(&x.2))
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fleet::Catalog;
    use crate::model::{Blueprint, BlueprintPool, BlueprintPoolEntry, BlueprintReward, ItemName};

    fn stock() -> StockIni {
        StockIni::parse(
            b"\xEF\xBB\xBFitem_a=Frost Cooler\r\nitem_b=<= PLACEHOLDER =>\r\n\
              t_haul=Haul for ~mission(Contractor)\r\nt_hunt=Hunt the Frost Gang\r\n"
                .to_vec(),
        )
    }

    fn contract(id: &str, title: &str, pool: Option<&str>) -> Contract {
        Contract {
            id: id.into(),
            debug_name: format!("Debug_{id}"),
            generator: "gen".into(),
            title_key: Some(format!("@{title}")),
            blueprint_rewards: pool
                .map(|p| BlueprintReward {
                    pool: p.into(),
                    chance: None,
                })
                .into_iter()
                .collect(),
            ..Contract::default()
        }
    }

    fn data() -> GameData {
        GameData {
            item_names: vec![
                ItemName {
                    class: "syn_cooler_a".into(),
                    name: "@item_a".into(),
                    desc: None,
                    kind: "Cooler".into(),
                },
                ItemName {
                    class: "syn_frost_b".into(),
                    name: "@item_b".into(),
                    desc: None,
                    kind: "Cooler".into(),
                },
            ],
            contracts: vec![
                contract("1", "t_haul", None),
                contract("2", "t_haul", None),
                contract("3", "t_hunt", Some("pool_x")),
                Contract {
                    not_for_release: true,
                    ..contract("4", "t_hunt", None)
                },
            ],
            blueprints: vec![Blueprint {
                record_name: "CraftingBlueprintRecord.BP_CRAFT_Frost".into(),
                id: "AAAA".into(),
                produces_name_key: Some("@item_a".into()),
                ..Blueprint::default()
            }],
            blueprint_pools: vec![BlueprintPool {
                name: "pool_x".into(),
                blueprints: vec![BlueprintPoolEntry {
                    blueprint: "BP_CRAFT_Frost".into(),
                    weight: None,
                }],
            }],
            ..GameData::default()
        }
    }

    fn index(records: bool) -> PaletteIndex {
        let (gd, stock) = (data(), stock());
        let bps = crate::blueprints::finder::catalog(&gd, &stock, None);
        let mut hulls = Catalog::build(&gd, &stock).hulls;
        hulls.push(Hull {
            hull: "vehicle_NameSYN_Frostbite".into(),
            name: "Synthetic Frostbite ".into(),
            short: None,
            short_key: None,
            maker: Some("syn".into()),
            flyable: true,
            ground: false,
            npc_shared: 0,
            namesake: true,
            cargo_scu: None,
            record: Some("SYN_Frostbite".into()),
        });
        PaletteIndex::build(&gd, &stock, &hulls, &bps, records)
    }

    #[test]
    fn ranks_exact_then_prefix_then_word_then_words_anywhere() {
        assert_eq!(rank("frost cooler", "frost cooler"), Some(0));
        assert_eq!(rank("frost cooler", "frost"), Some(1));
        assert_eq!(rank("frost cooler", "cool"), Some(2));
        assert_eq!(rank("frost cooler", "ooler ros"), Some(3));
        assert_eq!(rank("frost cooler", "frost x"), None);
        assert_eq!(rank("frost", ""), None);
        assert_eq!(fold("  A03 \"Canuto\"  Rifle "), "a03 canuto rifle");
    }

    #[test]
    fn one_word_finds_every_kind_in_order_and_records_only_when_asked() {
        let kinds = |records| -> Vec<HitKind> {
            index(records)
                .search("frost", 5)
                .iter()
                .map(|g| g.kind)
                .collect()
        };
        assert_eq!(
            kinds(false),
            [HitKind::Ship, HitKind::Mission, HitKind::Blueprint]
        );
        assert_eq!(kinds(true).last(), Some(&HitKind::Record));
        // The placeholder name is not shown: its class is.
        let records = index(true).search("frost", 5).pop().unwrap();
        assert_eq!(records.total, 2);
        let b = records.hits.iter().find(|h| h.name == "syn_frost_b");
        // It opens: the Explorer looks a record up by its full name, whatever its case.
        let Some(HitTarget::Record { name }) = b.map(|h| &h.target) else {
            panic!("{records:?}");
        };
        let entry = |guid: &str, name: &str, ty: &str| crate::dev::explorer::Entry {
            guid: guid.into(),
            name: name.into(),
            struct_type: ty.into(),
            path: format!("libs/foundry/records/{guid}.xml"),
            main: true,
            tag: None,
        };
        let ix = crate::dev::explorer::ExplorerIndex::new(vec![
            entry("a1", "AmmoParams.SYN_Frost_B", "AmmoParams"),
            entry(
                "a2",
                "EntityClassDefinition.SYN_Frost_B",
                "EntityClassDefinition",
            ),
        ]);
        assert_eq!(ix.find(name), Some(1), "{name}");
    }

    #[test]
    fn missions_open_in_blueprints_when_they_award_one_else_in_strings() {
        let x = index(false);
        let hunt = &x.search("hunt the", 5)[0].hits[0];
        assert!(
            matches!(&hunt.target, HitTarget::BlueprintMission { title, .. } if title == "Hunt the Frost Gang"),
            "{hunt:?}"
        );
        // Two contracts with one title are one mission.
        let haul = &x.search("haul", 5)[0];
        assert_eq!(haul.total, 1);
        assert_eq!(haul.hits[0].name, "Haul for [Contractor]");
        assert_eq!(
            haul.hits[0].target,
            HitTarget::MissionText {
                key: "t_haul".into()
            }
        );
    }

    #[test]
    fn groups_are_capped_and_say_how_many_there_are() {
        let rows: Vec<String> = (0..30).map(|i| format!("Frost item {i}")).collect();
        let hit = |s: &&String| Hit {
            name: s.to_string(),
            detail: String::new(),
            target: HitTarget::ShopItem { key: s.to_string() },
        };
        let g = group_of(HitKind::ShopItem, &rows, "frost", 5, |s| s.as_str(), hit).unwrap();
        assert_eq!((g.total, g.hits.len()), (30, 5));
        assert!(group_of(HitKind::ShopItem, &rows, "f", 5, |s| s.as_str(), hit).is_none());
        assert!(group_of(HitKind::ShopItem, &rows, "zzz", 5, |s| s.as_str(), hit).is_none());
        assert!(index(true).search("f", 5).is_empty());
    }
}
