//! Synthetic builds only: made-up names and numbers.

use super::*;
use crate::blueprints::OwnedEntry;
use crate::model::{
    Blueprint, BlueprintPool, BlueprintPoolEntry, BlueprintReward, BlueprintTier, Component,
    Contract, Flight, LocKeys, ShipLoc, Totals,
};

const STOCK: &[u8] = b"\xEF\xBB\xBFvehicle_NameSYN_Alpha=Synthetic Alpha\r\n\
vehicle_NameSYN_Bravo=Synthetic Bravo\r\n\
item_NameShieldA=Filler Shield\r\n\
item_NameCoolerA=Filler Cooler\r\n\
item_NameTwin=Filler Twin\r\n\
title_a=Filler Patrol\r\n\
title_b=Filler Escort\r\n\
title_c=Filler Patrol\r\n";

fn stock() -> StockIni {
    StockIni::parse(STOCK.to_vec())
}

fn component(class: &str, id: &str, key: &str, hp: f64) -> Component {
    Component {
        item: ItemIdentity {
            record_name: format!("EntityClassDefinition.{class}"),
            id: id.into(),
            loc: LocKeys {
                name: Some(format!("@{key}")),
                ..LocKeys::default()
            },
            ..ItemIdentity::default()
        },
        category: "shields".into(),
        stats: BTreeMap::from([("MaxShieldHealth".into(), hp)]),
        ..Component::default()
    }
}

fn blueprint(record: &str, id: &str, makes: &str, key: &str) -> Blueprint {
    Blueprint {
        record_name: format!("CraftingBlueprintRecord.{record}"),
        id: id.into(),
        produces: Some(makes.into()),
        produces_name_key: Some(key.into()),
        tiers: vec![BlueprintTier {
            craft_time_seconds: Some(90.0),
        }],
        ..Blueprint::default()
    }
}

fn contract(title: &str, chance: f64) -> Contract {
    Contract {
        id: format!("c-{title}"),
        debug_name: format!("dbg_{title}"),
        title_key: Some(format!("@{title}")),
        blueprint_rewards: vec![BlueprintReward {
            pool: "pool".into(),
            chance: Some(chance),
        }],
        ..Contract::default()
    }
}

fn ship(record: &str, scm: f64) -> Ship {
    let item = |i: &str, n: f64| LoadoutItem {
        item: i.into(),
        count: Some(n),
        ..LoadoutItem::default()
    };
    Ship {
        record_name: format!("EntityClassDefinition.{record}"),
        loc: ShipLoc {
            name: Some(format!("@vehicle_Name{record}")),
            ..ShipLoc::default()
        },
        flight: Some(Flight {
            scm_speed: Some(scm),
            ..Flight::default()
        }),
        totals: Some(Totals {
            cargo_scu: Some(8.0),
            ..Totals::default()
        }),
        loadout: Some(Loadout {
            shields: vec![item("Shield_A", 2.0)],
            coolers: vec![item("Cooler_A", 1.0), item("No_Name", 1.0)],
            ..Loadout::default()
        }),
        ..Ship::default()
    }
}

fn data() -> GameData {
    GameData {
        ships: vec![ship("SYN_Alpha", 200.0), ship("SYN_Bravo", 150.0)],
        components: vec![
            component("Shield_A", "SH-1", "item_NameShieldA", 5000.0),
            component("Cooler_A", "co-1", "item_NameCoolerA", 0.0),
        ],
        blueprints: vec![
            blueprint("bp_shield", "BP-1", "Shield_A", "item_NameShieldA"),
            blueprint("bp_cooler", "bp-2", "Cooler_A", "item_NameCoolerA"),
            blueprint("bp_twin_a", "bp-3", "Twin_A", "item_NameTwin"),
            blueprint("bp_twin_b", "bp-4", "Twin_B", "item_NameTwin"),
        ],
        blueprint_pools: vec![BlueprintPool {
            name: "pool".into(),
            blueprints: vec![BlueprintPoolEntry {
                blueprint: "bp_shield".into(),
                weight: Some(1.0),
            }],
        }],
        contracts: vec![contract("title_a", 1.0)],
        ..GameData::default()
    }
}

fn summary(build: &str, gd: &GameData) -> Summary {
    Summary::of(build, build, gd, &stock())
}

fn owned_entry(name: &str, ids: Vec<String>, ambiguous: bool) -> OwnedEntry {
    OwnedEntry {
        name: name.to_string(),
        ids,
        ambiguous,
        favorite: false,
        sources: Vec::new(),
    }
}

fn owned(names: &[(&str, &[&str])]) -> Owned {
    let mut set = OwnedSet::new(Some("1"));
    for (name, ids) in names {
        set.entries.insert(
            normalize(name),
            owned_entry(name, ids.iter().map(|i| i.to_string()).collect(), false),
        );
    }
    let mut o = Owned::default();
    o.add_hull("vehicle_namesyn_alpha");
    o.add_blueprints(&set);
    o
}

fn all() -> Owned {
    owned(&[("Filler Shield", &["bp-1"]), ("Filler Cooler", &[])])
}

fn file(builds: Vec<Summary>) -> File {
    let mut f = File::default();
    builds.into_iter().for_each(|b| f.note(b));
    f
}

fn lines(r: &Report) -> Vec<String> {
    let t = |v: &Option<String>| v.clone().unwrap_or("-".into());
    r.rows
        .iter()
        .flat_map(|r| {
            let head = format!("{}: {:?}", r.name, r.state);
            std::iter::once(head).chain(
                r.changes
                    .iter()
                    .map(|c| format!("  {:?} {}: {} > {}", c.part, c.label, t(&c.old), t(&c.new))),
            )
        })
        .collect()
}

fn slot(id: &str) -> Slot {
    Slot {
        id: id.into(),
        text: format!("{id} text"),
    }
}

#[test]
fn only_owned_things_and_only_real_changes_are_listed() {
    let mut new = data();
    new.ships[0] = ship("SYN_Alpha", 210.0);
    new.ships[1] = ship("SYN_Bravo", 999.0);
    new.ships[0].loadout.as_mut().unwrap().shields[0].count = Some(1.0);
    new.components[0].stats = BTreeMap::from([("MaxShieldHealth".into(), 5500.0)]);
    new.blueprints[0].tiers[0].craft_time_seconds = Some(150.0);
    new.contracts = vec![contract("title_a", 0.25), contract("title_b", 1.0)];
    let f = file(vec![summary("1.0", &data()), summary("1.1", &new)]);
    let r = f.report("1.1", &all()).unwrap();
    assert_eq!((r.from.as_str(), r.to.as_str()), ("1.0", "1.1"));
    assert_eq!((r.ships, r.blueprints), (1, 2));
    assert_eq!(
        lines(&r),
        [
            "Synthetic Alpha: Changed",
            "  Stats SCM speed: 200 m/s > 210 m/s",
            "  Loadout Filler Shield: 2x > 1x",
            "Filler Shield: Changed",
            "  Stats Shield health: 5,000 HP > 5,500 HP",
            "  Recipe Craft time: 1 min 30 s > 2 min 30 s",
            "  Sources Filler Escort: - > Guaranteed",
            "  Sources Filler Patrol: Guaranteed > 25%",
        ]
    );
    assert_eq!(r.rows[0].changes[0].percent, Some(5.0));
    // Recipes were read for neither build; prices for neither either, which is no gap.
    assert_eq!(r.not_compared, [Part::Recipe]);
    // Nothing of anyone's: nothing to say.
    let none = f.report("1.1", &Owned::default()).unwrap();
    assert!(none.rows.is_empty() && none.not_compared.is_empty());
}

#[test]
fn order_missing_values_and_rounding_are_no_changes() {
    let mut new = data();
    new.ships.reverse();
    new.blueprints.reverse();
    new.components.reverse();
    let l = new.ships[1].loadout.as_mut().unwrap();
    l.coolers.reverse();
    // A number and a name one build leaves out (a redacted value), and rounding noise.
    new.ships[1].totals = None;
    new.ships[1].flight.as_mut().unwrap().scm_speed = Some(200.001);
    let r = file(vec![summary("1.0", &data()), summary("1.1", &new)])
        .report("1.1", &all())
        .unwrap();
    assert_eq!(lines(&r), Vec::<String>::new());
    // A build without contracts (not read) loses no missions.
    let mut bare = data();
    bare.contracts.clear();
    let r = file(vec![summary("1.0", &data()), summary("1.1", &bare)])
        .report("1.1", &all())
        .unwrap();
    assert!(r.rows.is_empty());
    assert_eq!(r.not_compared, [Part::Recipe, Part::Sources]);
}

#[test]
fn a_ship_or_blueprint_that_left_or_is_new_is_said() {
    let mut without = data();
    without.ships.remove(0);
    without.blueprints.remove(0);
    let (a, b) = (summary("1.0", &data()), summary("1.1", &without));
    let gone = file(vec![a.clone(), b.clone()]);
    let r = gone.report("1.1", &all()).unwrap();
    assert_eq!(
        lines(&r),
        ["Synthetic Alpha: Removed", "Filler Shield: Removed"]
    );
    let r = file(vec![b, a]).report("1.0", &all()).unwrap();
    assert_eq!(
        lines(&r),
        ["Synthetic Alpha: Added", "Filler Shield: Added"]
    );
}

#[test]
fn recipes_and_prices_compare_when_both_builds_have_them() {
    let costs = |slots: &[(&str, &str)], price: f64| Costs {
        recipes: Some(HashMap::from([(
            "bp-1".to_string(),
            slots
                .iter()
                .map(|(k, v)| (k.to_string(), slot(v)))
                .collect::<Recipe>(),
        )])),
        prices: Some(HashMap::from([("bp-1".to_string(), price)])),
        prices_from: Some(format!("{price}")),
    };
    let mut f = file(vec![summary("1.0", &data())]);
    assert!(f.add_costs(
        "1.0",
        costs(&[("Frame", "iron:1"), ("Wire", "gold:1")], 1000.0)
    ));
    f.note(summary("1.1", &data()));
    let r = f.report("1.1", &all()).unwrap();
    assert_eq!(r.not_compared, [Part::Recipe, Part::Price]);
    assert!(!f.add_costs("9.9", Costs::default()));
    f.add_costs(
        "1.1",
        costs(&[("Wire", "gold:1"), ("Frame", "iron:2")], 1005.0),
    );
    let r = f.report("1.1", &all()).unwrap();
    assert!(r.not_compared.is_empty());
    assert_eq!(
        lines(&r),
        [
            "Filler Shield: Changed",
            "  Recipe Frame: iron:1 text > iron:2 text"
        ],
        "half a percent on a price is noise"
    );
    f.add_costs(
        "1.1",
        costs(&[("Wire", "gold:1"), ("Frame", "iron:1")], 1500.0),
    );
    let r = f.report("1.1", &all()).unwrap();
    assert_eq!(
        lines(&r)[1],
        "  Price Cheapest shop price: 1,000 aUEC > 1,500 aUEC"
    );
    // Read again: the recipes and prices it had stay.
    f.note(summary("1.1", &data()));
    assert!(f.get("1.1").unwrap().has_recipes());
    assert_eq!(f.report("1.1", &all()).unwrap(), r);
}

#[test]
fn a_hotfix_does_not_hide_the_patch_before_it() {
    let mut patch = data();
    patch.ships[0] = ship("SYN_Alpha", 210.0);
    let mut f = file(vec![
        summary("1.0", &data()),
        summary("1.1", &patch),
        summary("1.2", &patch),
    ]);
    let r = f.report("1.2", &all()).unwrap();
    assert_eq!((r.from.as_str(), r.rows.len()), ("1.0", 1));
    // Past the cap the build that equals the next one goes, not the oldest.
    let mut other = patch.clone();
    other.ships[1] = ship("SYN_Bravo", 1.0);
    f.note(summary("1.3", &other));
    let kept: Vec<&str> = f.builds.iter().map(|b| b.build.as_str()).collect();
    assert_eq!(kept, ["1.0", "1.2", "1.3"]);
    // Nothing changed for the player anywhere: the last build before it is named.
    let f = file(vec![summary("1.0", &data()), summary("1.1", &data())]);
    let r = f.report("1.1", &all()).unwrap();
    assert_eq!((r.from.as_str(), r.rows.len()), ("1.0", 0));
    // One build only: nothing to compare with.
    let f = file(vec![summary("1.0", &data())]);
    assert_eq!(f.report("1.0", &all()), None);
}

#[test]
fn ownership_follows_the_blueprints_page() {
    let mut new = data();
    for b in &mut new.blueprints {
        b.tiers[0].craft_time_seconds = Some(10.0);
    }
    let f = file(vec![summary("1.0", &data()), summary("1.1", &new)]);
    let ids = |o: &Owned| -> Vec<String> {
        let r = f.report("1.1", o).unwrap();
        r.rows
            .into_iter()
            .filter(|r| r.what == What::Blueprint)
            .map(|r| r.id)
            .collect()
    };
    assert!(
        ids(&owned(&[("Filler Twin", &[])])).is_empty(),
        "a name two blueprints have says nothing"
    );
    assert_eq!(ids(&owned(&[("Filler Twin", &["BP-4"])])), ["bp-4"]);
    let entry = |id: &str, ambiguous| owned_entry("Filler Shield", vec![id.into()], ambiguous);
    let mut set = OwnedSet::new(None);
    set.entries
        .insert("filler shield".into(), entry("bp-1", true));
    let mut o = Owned::default();
    o.add_blueprints(&set);
    assert!(ids(&o).is_empty(), "an ambiguous import matches none");
    let mut set = OwnedSet::new(None);
    set.entries
        .insert(format!("{MANUAL_KEY}gone"), entry("gone", false));
    let mut o = Owned::default();
    o.add_blueprints(&set);
    assert!(ids(&o).is_empty(), "marked by hand: that one or none");
}

#[test]
fn the_file_round_trips_drops_other_rules_and_keeps_to_its_cap() {
    let t = tempfile::tempdir().unwrap();
    let dirs = AppDirs::under(t.path());
    let p = path(&dirs, "../in stall", "live");
    assert_eq!(p.file_name().unwrap(), "___in_stall-LIVE.json.gz");
    assert_eq!(File::load(&p), File::default());
    let f = file(vec![summary("1.0", &data())]);
    f.save(&p).unwrap();
    assert_eq!(File::load(&p), f);
    assert!(File::load(&p).has("1.0", "1.0") && !f.has("1.0", "2"));

    let mut old = f.clone();
    old.facts.0 += 1;
    old.save(&p).unwrap();
    assert_eq!(File::load(&p), File::default(), "made by other rules");
    // Another game data schema: kept while it summarises the same, as a cache entry is.
    let of_schema = |schema| {
        let mut o = f.clone();
        o.facts.1 = schema;
        o.save(&p).unwrap();
        File::load(&p).has("1.0", "1.0")
    };
    assert!(of_schema(EARLIER_SCHEMA_FROM));
    assert!(!of_schema(EARLIER_SCHEMA_FROM - 1), "it gave other values");
    assert!(!of_schema(GAMEDATA_SCHEMA + 1), "a newer app's");
    std::fs::write(&p, b"not gzip").unwrap();
    assert_eq!(File::load(&p), File::default());

    // Over the cap: without the missions first, then not at all.
    let mut many = data();
    many.contracts = (0..400)
        .map(|i| Contract {
            title_key: None,
            id: format!("c-{i}"),
            debug_name: format!("dbg_{}", fsutil::sha256_hex(&[i as u8, (i >> 8) as u8])),
            ..contract("x", 1.0)
        })
        .collect();
    let f = file(vec![summary("1.0", &many)]);
    assert!(f.builds[0].blueprints["bp-1"].sources.len() > 300);
    f.save_within(&p, 4_000).unwrap();
    let small = File::load(&p);
    assert!(!small.builds[0].missions && small.builds[0].blueprints["bp-1"].sources.is_empty());
    assert_eq!(small.builds[0].ships, f.builds[0].ships);
    assert!(f.save_within(&p, 10).is_err());
}

#[test]
fn every_item_number_has_a_label() {
    let mut gd = data();
    gd.components[0].power = Some(1.0);
    gd.components[0].health = Some(1.0);
    gd.weapons.push(crate::model::Weapon {
        item: ItemIdentity {
            id: "w".into(),
            ..ItemIdentity::default()
        },
        dps: Some(1.0),
        alpha: Some(1.0),
        range: Some(1.0),
        speed: Some(1.0),
        ..Default::default()
    });
    for s in by_guid(&gd).into_values().flatten() {
        assert!(STATS.iter().any(|(k, ..)| *k == s.key), "{}", s.key);
    }
    assert_eq!(
        value_text("driveSpeed", 283_046_000.0, Some("m/s")),
        "283,046 km/s"
    );
    assert_eq!(value_text("craft", 0.5, Some("s")), "1 s");
    assert_eq!(value_text("craft", 0.2, Some("s")), "0.2 s");
    assert_eq!(value_text("lockTime", 1.25, Some("s")), "1.25 s");
}

#[test]
fn shop_prices_are_the_cheapest_row_of_the_made_item() {
    let row = |record: Option<&'static str>, name: Option<&'static str>, price| ShopRow {
        record,
        name,
        price,
    };
    let mut gd = data();
    gd.components
        .push(component("Twin_A", "tw-a", "item_NameTwin", 1.0));
    gd.components
        .push(component("Twin_B", "tw-b", "item_NameTwin", 1.0));
    let p = cheapest_prices(
        &gd,
        &stock(),
        [
            row(Some("sh-1"), None, 1200.0),
            row(Some("SH-1"), Some("Other name"), 1000.0),
            // No offer, an item no blueprint makes, a name two blueprints' items have.
            row(Some("SH-1"), None, 0.0),
            row(Some("zz-9"), None, 5.0),
            row(None, Some("Filler Twin"), 7.0),
            row(Some("tw-b"), None, 8.0),
            // No record id: by name, when one blueprint makes it.
            row(None, Some("filler  cooler"), 300.0),
            // A row with a record id is never matched by its name.
            row(Some("co-other"), Some("Filler Cooler"), 1.0),
        ],
    );
    assert_eq!(
        p,
        HashMap::from([
            ("bp-1".to_string(), 1000.0),
            ("bp-2".to_string(), 300.0),
            ("bp-4".to_string(), 8.0)
        ])
    );
    assert!(cheapest_prices(&data(), &stock(), []).is_empty());
}

#[test]
fn prices_change_only_when_both_builds_have_them() {
    let prices = |p: f64| Costs {
        recipes: None,
        prices: Some(HashMap::from([("bp-1".to_string(), p)])),
        prices_from: Some("uex 1".into()),
    };
    let price_rows = |f: &File| -> Vec<String> {
        let r = f.report("1.1", &all()).unwrap();
        lines(&r)
            .into_iter()
            .filter(|l| l.contains("Price"))
            .collect()
    };
    // Present for both: one change, with its percent.
    let mut f = file(vec![summary("1.0", &data())]);
    f.add_costs("1.0", prices(1000.0));
    f.note(summary("1.1", &data()));
    f.add_costs("1.1", prices(1100.0));
    let r = f.report("1.1", &all()).unwrap();
    assert_eq!(
        price_rows(&f),
        ["  Price Cheapest shop price: 1,000 aUEC > 1,100 aUEC"]
    );
    assert!(!r.not_compared.contains(&Part::Price));
    assert_eq!(f.get("1.1").unwrap().prices_from(), Some("uex 1"));
    assert_eq!(f.find("1.1", "1.1").unwrap().build, "1.1");
    assert!(f.find("1.1", "other key").is_none());
    let c = &r.rows[0].changes[0];
    assert!((c.percent.unwrap() - 10.0).abs() < 1e-9);
    // Missing for both (no UEX files): nothing said.
    let f = file(vec![summary("1.0", &data()), summary("1.1", &data())]);
    assert!(price_rows(&f).is_empty());
    assert!(
        !f.report("1.1", &all())
            .unwrap()
            .not_compared
            .contains(&Part::Price)
    );
    // One side only (the older build came from the cache): no price, named as not compared.
    let mut f = file(vec![summary("1.0", &data()), summary("1.1", &data())]);
    f.add_costs("1.1", prices(1100.0));
    assert!(price_rows(&f).is_empty());
    assert!(
        f.report("1.1", &all())
            .unwrap()
            .not_compared
            .contains(&Part::Price)
    );
}

#[test]
fn an_older_cached_build_goes_before_the_current_one() {
    let mut patch = data();
    patch.ships[0] = ship("SYN_Alpha", 210.0);
    // The current build is not noted yet: the older one waits for it.
    let mut f = File::default();
    assert!(!f.has_other("1.1"));
    assert!(f.note_earlier(summary("1.0", &data()), "1.1"));
    assert!(f.has_other("1.1"));
    f.note(summary("1.1", &patch));
    assert_eq!(f.report("1.1", &all()).unwrap().from, "1.0");
    // Noted first: the older one is put before it.
    let mut f = file(vec![summary("1.1", &patch)]);
    assert!(!f.has_other("1.1"));
    assert!(f.note_earlier(summary("1.0", &data()), "1.1"));
    let kept: Vec<&str> = f.builds.iter().map(|b| b.build.as_str()).collect();
    assert_eq!(kept, ["1.0", "1.1"]);
    assert_eq!(f.report("1.1", &all()).unwrap().rows.len(), 1);
    // The same build, or one already kept, is not taken again.
    assert!(!f.note_earlier(summary("1.1", &data()), "1.1"));
    assert!(!f.note_earlier(summary("1.0", &patch), "1.1"));
    assert_eq!(f.get("1.0").unwrap(), &summary("1.0", &data()));
}

#[test]
fn two_missions_with_one_title_stay_two() {
    let mut old = data();
    old.contracts = vec![contract("title_a", 1.0), contract("title_c", 1.0)];
    let mut new = old.clone();
    new.contracts[1] = contract("title_c", 0.25);
    let f = file(vec![summary("1.0", &old), summary("1.1", &new)]);
    assert_eq!(f.builds[0].blueprints["bp-1"].sources.len(), 2);
    let r = f.report("1.1", &all()).unwrap();
    assert_eq!(
        lines(&r),
        [
            "Filler Shield: Changed",
            "  Sources Filler Patrol: Guaranteed > 25%"
        ]
    );
    // The other way round: the change is still the one mission's.
    let mut swapped = old.clone();
    swapped.contracts[0] = contract("title_a", 0.25);
    let r = file(vec![summary("1.0", &old), summary("1.1", &swapped)])
        .report("1.1", &all())
        .unwrap();
    assert_eq!(lines(&r).len(), 2);
}
