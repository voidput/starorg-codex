//! Where a harvestable grows: the plants, fungi and the like picked by hand, which are not
//! rocks and so not in [`super::mined`].
//!
//! Two datasets place them, joined here by name:
//!
//! - `game-mining-spawns` `locations[].entries[]` without a `rock`: a provider preset's
//!   harvestable (`plant_zz`, with a spawn share and patch size), or a row of a body's planet
//!   file (`source: planetFile`, with the ground it grows on and a density);
//! - `game-bodies` `planetResources[]` with `minable: false`: the planet resource library and
//!   the bodies (`bodies[].key`) whose planet file places each one.
//!
//! No record links an item (`Harvestable_Zz`) to a preset or a library entry, so the join is
//! by name: both sides lower-cased, the `harvestable_` / `plant_` prefixes dropped and only
//! letters and digits kept (`Harvestable_SunsetBerry`, `plant_sunsetberry`, `sunset_berry`
//! are one), with a looser second match that also drops `the` (`heart_of_woods`,
//! `HeartoftheWoods`).

use super::bodies::GameBodies;
use super::mined::MiningSpawns;
use serde::Serialize;

const PREFIXES: &[&str] = &["harvestable_base_", "harvestable_", "plant_", "scrap_"];

/// "Harvestable_SunsetBerry" -> "sunsetberry"; "plant_prota" -> "prota". Letters and digits
/// only, lower case.
pub fn harvest_core(s: &str) -> String {
    let s = s.rsplit('.').next().unwrap_or(s).trim().to_lowercase();
    let mut s = s.as_str();
    for p in PREFIXES {
        if let Some(rest) = s.strip_prefix(p) {
            s = rest;
            break;
        }
    }
    s.chars().filter(char::is_ascii_alphanumeric).collect()
}

/// Whether two cores name one harvestable: equal, or equal once `the` is dropped.
fn same(a: &str, b: &str) -> bool {
    !a.is_empty() && (a == b || a.replace("the", "") == b.replace("the", ""))
}

/// One body where a harvestable grows.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HarvestPlace {
    /// Readable body name (`Hurston`), else the key.
    pub body: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system: Option<String>,
    /// The spawn location's key, or the body's planet file name.
    pub key: String,
    /// `spawn table` (a provider preset), `spawn table, scrap` (a scrap pickup the table
    /// rolls, such as `scrap_compboard`), `planet file` (the body's planet file rows), or
    /// `resource library` (only `game-bodies` names the body).
    pub from: &'static str,
    /// Spawn tables only: the entry's weight in its group, summed over entries. Comparable
    /// only between spawn-table rows.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spawn_share: Option<f64>,
    /// Spawn tables only: fewest and most placed together in one spawn.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub patch: Option<[f64; 2]>,
    /// Planet files only: the grounds it grows on, as the file names them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub grounds: Vec<String>,
    /// Planet files only: the highest density the file gives it (unit not stated).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub density: Option<f64>,
}

/// Where the harvestable some name names grows: every body whose spawn table or planet file
/// places it, spawn tables by share first. `names` are what the harvestable is called (an
/// item's class name and display name, or a word asked); empty when none matches.
pub fn where_harvested(
    spawns: Option<&MiningSpawns>,
    bodies: Option<&GameBodies>,
    names: &[&str],
) -> Vec<HarvestPlace> {
    let cores: Vec<String> = names
        .iter()
        .map(|n| harvest_core(n))
        .filter(|c| !c.is_empty())
        .collect();
    let named = |s: &str| {
        let c = harvest_core(s);
        cores.iter().any(|k| same(k, &c))
    };
    let body_of =
        |key: &str| bodies.and_then(|b| b.bodies.iter().find(|x| x.key.eq_ignore_ascii_case(key)));
    let mut out: Vec<HarvestPlace> = Vec::new();
    for place in spawns.map(|s| s.locations.as_slice()).unwrap_or_default() {
        let planet_file = place.source.as_deref() == Some("planetFile");
        for e in &place.entries {
            // A spawn table also rolls salvage without a rock: only its plant presets and
            // scrap pickups are picked up by hand. A planet file's non-rock rows all are.
            let lower = e
                .harvestable
                .as_deref()
                .unwrap_or_default()
                .to_ascii_lowercase();
            let scrap = !planet_file && lower.starts_with("scrap_");
            let plant =
                |h: &str| planet_file || scrap || h.to_ascii_lowercase().starts_with("plant_");
            if e.rock.is_some()
                || !e
                    .harvestable
                    .as_deref()
                    .is_some_and(|h| plant(h) && named(h))
            {
                continue;
            }
            let i = match out
                .iter()
                .position(|p| p.key.eq_ignore_ascii_case(&place.key))
            {
                Some(i) => i,
                None => {
                    let b = body_of(&place.key);
                    out.push(HarvestPlace {
                        body: place
                            .body
                            .clone()
                            .or_else(|| b.and_then(|b| b.name.clone()))
                            .unwrap_or_else(|| place.key.clone()),
                        system: place
                            .system
                            .clone()
                            .or_else(|| b.and_then(|b| b.system.clone())),
                        key: place.key.clone(),
                        from: if planet_file {
                            "planet file"
                        } else if scrap {
                            "spawn table, scrap"
                        } else {
                            "spawn table"
                        },
                        spawn_share: None,
                        patch: None,
                        grounds: Vec::new(),
                        density: None,
                    });
                    out.len() - 1
                }
            };
            let p = &mut out[i];
            if let Some(s) = e.spawn_share {
                p.spawn_share = Some(p.spawn_share.unwrap_or(0.0) + s);
            }
            if let Some(c) = e.cluster {
                p.patch = Some(match p.patch {
                    Some([a, b]) => [a.min(c.min_size), b.max(c.max_size)],
                    None => [c.min_size, c.max_size],
                });
            }
            if let Some(g) = e.ground.as_deref().filter(|g| !g.is_empty())
                && !p.grounds.iter().any(|x| x == g)
            {
                p.grounds.push(g.to_string());
            }
            if let Some(d) = e.density {
                p.density = Some(p.density.map_or(d, |x: f64| x.max(d)));
            }
        }
    }
    // The resource library adds the bodies the spawns dataset does not list (an older
    // extraction, or a body whose planet file rows it does not carry).
    for r in bodies
        .map(|b| b.planet_resources.as_slice())
        .unwrap_or_default()
    {
        if r.minable == Some(true) || !r.name.as_deref().is_some_and(named) {
            continue;
        }
        for key in &r.bodies {
            if out.iter().any(|p| p.key.eq_ignore_ascii_case(key)) {
                continue;
            }
            let b = body_of(key);
            out.push(HarvestPlace {
                body: b
                    .and_then(|b| b.name.clone())
                    .unwrap_or_else(|| key.clone()),
                system: b.and_then(|b| b.system.clone()),
                key: key.clone(),
                from: "resource library",
                spawn_share: None,
                patch: None,
                grounds: Vec::new(),
                density: None,
            });
        }
    }
    for p in &mut out {
        p.spawn_share = p.spawn_share.map(|s| (s * 1e4).round() / 1e4);
    }
    out.sort_by(|a, b| {
        b.spawn_share
            .unwrap_or(-1.0)
            .total_cmp(&a.spawn_share.unwrap_or(-1.0))
            .then_with(|| a.body.cmp(&b.body))
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Synthetic: a plant in two spawn tables, another only in a planet file and the
    /// library, a third only in the library, and a rock that is not a harvestable.
    fn spawns() -> MiningSpawns {
        serde_json::from_value(json!({"locations": [
            {"key": "Zeta1", "system": "Zeta", "body": "Zeta Prime", "entries": [
                {"harvestable": "plant_bogleaf", "spawnShare": 4.5, "cluster": {"minSize": 2, "maxSize": 3, "meanSize": 2.5}},
                {"harvestable": "plant_bogleaf", "spawnShare": 1.5, "cluster": {"minSize": 5, "maxSize": 10, "meanSize": 7.5}},
                {"harvestable": "mining_zz", "rock": "MineableRock_Zz", "kind": "ship", "spawnShare": 9},
                {"harvestable": "salvage_zzhull", "spawnShare": 3},
                {"harvestable": "scrap_zzboard", "spawnShare": 2}
            ]},
            {"key": "Zeta2", "system": "Zeta", "entries": [
                {"harvestable": "plant_bogleaf", "spawnShare": 20}
            ]},
            {"key": "Zeta3", "source": "planetFile", "entries": [
                {"harvestable": "mire_cap", "ground": "Wet Mud", "density": 10},
                {"harvestable": "mire_cap", "ground": "Shallow Pond", "density": 100},
                {"harvestable": "zzite", "rock": "MineableRock_Zzite"}
            ]}
        ]}))
        .unwrap()
    }

    fn bodies() -> GameBodies {
        serde_json::from_value(json!({
            "bodies": [
                {"key": "zeta2", "name": "Zeta Minor", "system": "Zeta"},
                {"key": "zeta3", "name": "Zeta III", "system": "Zeta"},
                {"key": "zeta4", "name": "Zeta IV", "system": "Zeta"}
            ],
            "planetResources": [
                {"name": "mire_cap", "minable": false, "bodies": ["zeta3"]},
                {"name": "glow_of_the_reed", "minable": false, "bodies": ["zeta4"]},
                {"name": "zzite", "minable": true, "bodies": ["zeta3"]}
            ]
        }))
        .unwrap()
    }

    #[test]
    fn cores() {
        assert_eq!(harvest_core("Harvestable_SunsetBerry"), "sunsetberry");
        assert_eq!(harvest_core("plant_sunsetberry"), "sunsetberry");
        assert_eq!(harvest_core("sunset_berry"), "sunsetberry");
        assert_eq!(
            harvest_core("EntityClassDefinition.harvestable_base_Zz"),
            "zz"
        );
        assert!(same("heartofthewoods", "heartofwoods"));
        assert!(!same("", ""));
    }

    #[test]
    fn spawn_tables_only_sum_shares_and_patches() {
        let r = where_harvested(
            Some(&spawns()),
            Some(&bodies()),
            &["Harvestable_Bogleaf", "Bog Leaf"],
        );
        let keys: Vec<&str> = r.iter().map(|p| p.key.as_str()).collect();
        assert_eq!(keys, ["Zeta2", "Zeta1"], "share first");
        // Body name from the location, else from game-bodies.
        assert_eq!(
            (r[0].body.as_str(), r[0].system.as_deref()),
            ("Zeta Minor", Some("Zeta"))
        );
        assert_eq!(r[1].body, "Zeta Prime");
        assert_eq!(r[1].from, "spawn table");
        assert_eq!(r[1].spawn_share, Some(6.0));
        assert_eq!(r[1].patch, Some([2.0, 10.0]));
    }

    #[test]
    fn planet_file_and_library_make_one_row() {
        let r = where_harvested(Some(&spawns()), Some(&bodies()), &["Harvestable_MireCap"]);
        assert_eq!(r.len(), 1, "{r:?}");
        let p = &r[0];
        assert_eq!((p.body.as_str(), p.from), ("Zeta III", "planet file"));
        assert_eq!(p.grounds, ["Wet Mud", "Shallow Pond"]);
        assert_eq!(p.density, Some(100.0));
        assert_eq!(p.spawn_share, None);
    }

    #[test]
    fn library_only_and_the_looser_match() {
        let r = where_harvested(
            Some(&spawns()),
            Some(&bodies()),
            &["Harvestable_GlowoftheReed"],
        );
        assert_eq!(r.len(), 1);
        assert_eq!(
            (r[0].body.as_str(), r[0].from),
            ("Zeta IV", "resource library")
        );
        // Without game-bodies: the spawn tables alone.
        assert!(where_harvested(Some(&spawns()), None, &["Harvestable_GlowoftheReed"]).is_empty());
        // Without the spawns: the library alone, the planet file row becomes a library row.
        let r = where_harvested(None, Some(&bodies()), &["mire cap"]);
        assert_eq!(
            (r[0].body.as_str(), r[0].from),
            ("Zeta III", "resource library")
        );
    }

    #[test]
    fn rocks_and_unknown_names_are_not_harvestables() {
        assert!(where_harvested(Some(&spawns()), Some(&bodies()), &["zzite"]).is_empty());
        assert!(
            where_harvested(
                Some(&spawns()),
                Some(&bodies()),
                &["MineableRock_Zz", "mining_zz"]
            )
            .is_empty()
        );
        assert!(where_harvested(Some(&spawns()), Some(&bodies()), &["Nothing Here"]).is_empty());
        // Salvage in a spawn table has no rock either, and is not a plant.
        assert!(where_harvested(Some(&spawns()), Some(&bodies()), &["salvage zzhull"]).is_empty());
        // A scrap pickup is found by its item name, marked as scrap.
        let scrap = where_harvested(Some(&spawns()), Some(&bodies()), &["Zzboard"]);
        assert_eq!(scrap.len(), 1, "{scrap:?}");
        assert_eq!(scrap[0].from, "spawn table, scrap");
        assert!(where_harvested(Some(&spawns()), Some(&bodies()), &[]).is_empty());
    }
}
