//! Every tool on synthetic datasets, the stdio round trip and the HTTP transport.
//!
//! The datasets are small hand-written ones in the shapes the extraction writes; no game
//! data. A fake extractor serves them per channel, so the lazy extract-then-cache path runs
//! too (and counts how often it ran).

use serde_json::{Value, json};
use starorg_core::blueprints::{self, Characters, OwnedSet, Source};
use starorg_mcp::protocol::Server;
use starorg_mcp::store::{ChannelSource, StoreConfig};
use starorg_mcp::worker::{Extractor, Measurement};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

const CAN: &str = "LootGeneration/CanGenerateAsLoot";

fn datasets(ptu: bool) -> BTreeMap<&'static str, Value> {
    let fs9_name = if ptu { "FS-9 LMG Mk II" } else { "FS-9 LMG" };
    let mut d = BTreeMap::new();
    d.insert(
        "game-item-tags",
        json!({"_build": "4.10", "items": [
            {"name": fs9_name, "className": "behr_lmg_ballistic_01", "id": "id-fs9", "type": "WeaponPersonal", "subType": "Medium", "manufacturer": "BEHR",
             "tags": [CAN, "LootGeneration/LootRarity/Common", "Manufacturer/Behring", "Weapon/FPS/Stocked/LMG/FS-9"], "ammoItems": ["behr_lmg_ballistic_01_mag"]},
            {"name": "Verdict LMG", "className": "ksar_lmg_energy_01", "id": "id-verdict", "type": "WeaponPersonal",
             "tags": [CAN, "LootGeneration/LootRarity/Common", "Manufacturer/KastakArms", "Weapon/FPS/Stocked/LMG/Verdict"]},
            {"name": "FS-9 Magazine", "className": "behr_lmg_ballistic_01_mag", "id": "id-mag", "type": "WeaponAttachment", "subType": "Magazine", "tags": ["Manufacturer/Behring"]},
            {"name": "Door", "className": "door_01", "id": "id-door", "type": "Door", "tags": []},
            // Synthetic harvestables and a craftable rifle (names and numbers invented).
            {"name": "Zz Bogleaf", "className": "Harvestable_ZzBogleaf", "id": "id-bogleaf", "type": "Misc", "subType": "Harvestable", "tags": []},
            {"name": "Zz Mirecap", "className": "Carryable_1SCU_Zz_Mirecap", "id": "id-mirecap-1", "type": "Cargo", "tags": []},
            {"name": "Zz Mirecap", "className": "Carryable_2SCU_Zz_Mirecap", "id": "id-mirecap-2", "type": "Cargo", "tags": []},
            {"name": "Zz Mirecap", "className": "Carryable_4SCU_Zz_Mirecap", "id": "id-mirecap-4", "type": "Cargo", "tags": []},
            {"name": "Zz Mirecap", "className": "Harvestable_ZzMirecap", "id": "id-mirecap", "type": "Misc", "subType": "Harvestable", "tags": []},
            {"name": "Zz Glowreed", "className": "Harvestable_ZzGlowreed", "id": "id-glowreed", "type": "Misc", "subType": "Harvestable", "tags": []},
            {"name": "Zz Grit", "className": "Harvestable_Mineral_1H_ZzGrit", "id": "id-grit", "type": "Misc", "subType": "Harvestable", "tags": []},
            {"name": "Zz Test Rifle", "className": "zz_rifle_test_01", "id": "id-zzrifle", "type": "WeaponPersonal", "subType": "Medium", "tags": []},
            {"name": "Zz Test Knife", "className": "zz_knife_test_01", "id": "id-zzknife", "type": "WeaponPersonal", "subType": "Knife", "tags": []},
            // A prop without a name before the item it packs, and a module that shares a word
            // with a ship.
            {"name": "Carryable_packaging_zzstim_1", "className": "Carryable_packaging_zzstim_1", "id": "id-zzpack", "type": "Misc", "tags": []},
            {"name": "ZzStim (Hemozal)", "className": "crlf_zzstim_01", "id": "id-zzstim", "type": "Misc", "tags": []},
            {"name": "Vaux-Q7 Module", "className": "Mining_Module_Vaux_Zz", "id": "id-vauxq7", "type": "MiningModifier", "tags": []}
        ]}),
    );
    d.insert(
        "game-ships",
        json!({"_build": "4.10", "vehicles": [
            {"name": "Aegis Gladius", "displayName": "Aegis Gladius", "recordName": "EntityClassDefinition.AEGS_Gladius", "id": "id-gladius", "manufacturer": "aegs", "role": "Light Fighter", "size": 2, "crewSize": 1, "flight": {"scmSpeed": 220, "boostSpeed": 1200}, "totals": {"cargoScu": 0},
             "loadout": {"quantumDrives": [{"item": "QDRV_ZZ_S01_Quasar", "name": "Quasar", "size": 1}], "coolers": [{"item": "COOL_ZZ", "name": "Chill", "size": 1, "count": 2}], "armor": {"item": "ARMR_ZZ", "name": "Hull Armor", "size": 1}}},
            {"name": "Anvil Arrow", "displayName": "Anvil Arrow", "recordName": "EntityClassDefinition.ANVL_Arrow", "id": "id-arrow", "manufacturer": "anvl", "role": "Light Fighter", "size": 2, "crewSize": 1, "flight": {"scmSpeed": if ptu { 240 } else { 230 }, "boostSpeed": 1250}, "totals": {"cargoScu": 6},
             "loadout": {"cargoGrids": [{"item": "CargoGrid_ZZ", "size": 1}]}},
            {"name": "Zz Q7 Hauler", "displayName": "Zz Q7 Hauler", "recordName": "EntityClassDefinition.ZZ_Hauler_Q7", "id": "id-q7", "manufacturer": "zz", "role": "Freight", "size": 5, "totals": {"cargoScu": 696}},
            {"name": "Zz Q7 Hauler Military", "displayName": "Zz Q7 Hauler Military", "recordName": "EntityClassDefinition.ZZ_Hauler_Q7_Mil", "id": "id-q7m", "manufacturer": "zz", "role": "Freight", "size": 5, "totals": {"cargoScu": 468}}
        ]}),
    );
    d.insert(
        "game-fps-weapons",
        json!({"weapons": [
            {"name": fs9_name, "recordName": "EntityClassDefinition.behr_lmg_ballistic_01", "id": "id-fs9", "kind": "ranged", "damagePerShot": 18, "fireRate": 750},
            {"name": "Verdict LMG", "recordName": "EntityClassDefinition.ksar_lmg_energy_01", "id": "id-verdict", "kind": "ranged", "damagePerShot": 12, "fireRate": 900},
            {"name": "Zz Test Rifle", "recordName": "EntityClassDefinition.zz_rifle_test_01", "id": "id-zzrifle", "kind": "ranged", "size": 2},
            {"name": "Zz Test Knife", "recordName": "EntityClassDefinition.zz_knife_test_01", "id": "id-zzknife", "kind": "melee", "size": 1}
        ]}),
    );
    d.insert(
        "game-weapons",
        json!({"shipWeapons": [
            {"name": "M5A Cannon", "recordName": "EntityClassDefinition.BEHR_LaserCannon_S3", "id": "id-m5a", "class": "ship", "type": "WeaponGun", "subType": "Gun", "size": 3, "manufacturer": "BEHR", "dps": 683.63, "range": 2404},
            {"name": "Deadbolt III Cannon", "recordName": "EntityClassDefinition.KRIG_BallisticCannon_S3", "id": "id-deadbolt", "class": "ship", "type": "WeaponGun", "subType": "Gun", "size": 3, "manufacturer": "KRIG", "dps": 512.5, "range": 2200},
            {"name": "Acme Mining Laser S1", "recordName": "EntityClassDefinition.Mining_Laser_ACME_S1", "id": "id-ml1", "class": "ship", "type": "WeaponMining", "subType": "Gun", "size": 1,
             "modes": [{"name": "Beam", "kind": "beam", "dps": 2000}, {"name": "Beam", "kind": "beam", "dps": 1500}]}
        ], "fpsWeapons": [
            {"name": "Zz Test Rifle", "recordName": "EntityClassDefinition.zz_rifle_test_01", "id": "id-zzrifle", "class": "fps", "type": "WeaponPersonal", "size": 2,
             "dps": 100, "alpha": 10, "fireRate": 600, "range": 500, "ammoCapacity": 30, "ammo": {"damagePerShot": 10, "capacity": 30}}
        ], "missiles": []}),
    );
    d.insert(
        "game-npc-loadouts",
        json!({"actors": [
            {"class": "PU_Human_Enemy_GroundCombat_NPC_GenericCriminal_Grunt", "name": "Generic criminal grunt",
             "faction": "genericcriminal", "lootable": true, "wear": {"min": 0.0, "max": 0.5}, "fixed": [], "groups": [],
             "items": [{"item": "behr_lmg_ballistic_01", "slot": "Primary weapon", "chance": 0.5},
                       {"item": "zz_thin_shirt", "slot": "Torso", "chance": 0.15},
                       {"item": "zz_thick_coat", "slot": "Torso", "chance": 0.3}]},
            {"class": "PU_Human-Glasstown-Shopkeeper-Male_01", "name": "Glasstown shopkeeper",
             "lootable": true, "wear": {"min": 0.0, "max": 0.5}, "fixed": [], "groups": [],
             "items": [{"item": "zz_town_hat", "slot": "Head", "chance": 1.0}]}
        ], "groups": [], "byItem": {"behr_lmg_ballistic_01": ["PU_Human_Enemy_GroundCombat_NPC_GenericCriminal_Grunt"],
            "zz_thin_shirt": ["PU_Human_Enemy_GroundCombat_NPC_GenericCriminal_Grunt"],
            "zz_thick_coat": ["PU_Human_Enemy_GroundCombat_NPC_GenericCriminal_Grunt"],
            "zz_town_hat": ["PU_Human-Glasstown-Shopkeeper-Male_01"]}, "byLootTable": {}}),
    );
    d.insert(
        "game-mining",
        json!({"mineableElements": [
            {"name": "Raw_Quantainium", "recordName": "MineableElement.Quantainium_Raw", "id": "e1",
             "instability": 1000, "resistance": 0.95, "optimalWindowMidpoint": 0.5, "optimalWindowThinness": 2.3},
            {"name": "Sadaryx", "recordName": "MineableElement.MinableElement_FPS_Sadaryx", "id": "e2", "instability": 200, "resistance": 0}
        ], "miningModules": []}),
    );
    // Ship guns and components; item-tags above holds none of them (as on LIVE, where it
    // lists only the few with loot tags).
    d.insert(
        "game-ship-components",
        json!({"_build": "4.10", "weapons": [
            {"name": "M5A Cannon", "recordName": "EntityClassDefinition.BEHR_LaserCannon_S3", "id": "id-m5a", "category": "weapons", "type": "WeaponGun", "subType": "Gun", "size": 3, "manufacturer": "BEHR", "power": 1.3},
            {"name": "Deadbolt III Cannon", "recordName": "EntityClassDefinition.KRIG_BallisticCannon_S3", "id": "id-deadbolt", "category": "weapons", "type": "WeaponGun", "subType": "Gun", "size": 3, "manufacturer": "KRIG", "power": 1.1},
            {"name": "WEAP_Template", "isTemplate": true, "recordName": "EntityClassDefinition.WEAP_Template", "id": "id-tpl", "type": "WeaponGun"}
        ], "quantumDrives": [
            {"name": "Quasar", "recordName": "EntityClassDefinition.QDRV_ZZ_S01_Quasar", "id": "id-quasar", "type": "QuantumDrive", "size": 1,
             "stats": {"driveSpeed": 100000000.0, "stageOneAccelRate": 10000000.0, "spoolUpTime": 5.0, "cooldownTime": 7.0, "quantumFuelRequirement": 0.01}}
        ], "shields": [
            {"name": "5SA 'Rhada'", "recordName": "EntityClassDefinition.SHLD_BEHR_S01_5SA_SCItem", "id": "id-rhada", "type": "Shield", "size": 1, "manufacturer": "BEHR"}
        ], "summary": {"weapons": 3, "shields": 1}}),
    );
    d.insert(
        "game-loot",
        json!({"tables": [{"name": "Crate_Weapons", "version": "v1", "lootArchetypes": [{"archetype": "Arch_Weapons", "weight": 1}]}],
               "archetypes": [{"name": "Arch_Weapons", "primaryOrGroup": {"entries": [{"name": "LMG", "tag": "Weapon/FPS/Stocked/LMG", "weight": 1}]}}],
               "filters": [], "secondaryChoices": []}),
    );
    d.insert(
        "game-item-sources",
        json!({"areas": [
            {"name": "caves/loot_caves", "configs": [{"name": "Weapons Small", "spawnTags": [], "slots": [
                {"entity": "crate_small", "entityName": "Weapons Crate", "weight": 3, "loot": {"table": "Crate_Weapons", "version": "v1", "maxResults": 2}},
                {"entity": "rack_fs9", "weight": 1, "contains": ["behr_lmg_ballistic_01"]}]}]},
            {"name": "v3slotpreset_rockcracker", "configs": [{"name": "Sadaryx minable", "spawnTags": [], "slots": [
                {"entity": "mineablerock_fps_sadaryx", "weight": 1}]}]}
        ], "contractAwards": [
            {"generator": "TheCollector", "contract": "TheCollector_FS9", "item": "behr_lmg_ballistic_01", "amount": 1,
             "title": "Big Gun For Favours", "titleKey": "TheCollector_FS9_Title"},
            {"generator": "TheCollector", "contract": "TheCollector_Dev", "item": "behr_lmg_ballistic_01", "amount": 9,
             "notForRelease": true}
        ]}),
    );
    d.insert(
        "game-blueprints",
        json!({"blueprints": [
            {"name": "BP_FS9", "recordName": "CraftingBlueprintRecord.BP_FS9", "id": "bp-fs9", "displayName": "FS-9 LMG", "produces": "behr_lmg_ballistic_01",
             "rewardedBy": [{"mission": "Eliminate the Boss", "contract": "Bounty_Elite_Stanton", "pool": "BP_REWARDS_A", "chance": 1}]},
            {"name": "BP_Verdict", "recordName": "CraftingBlueprintRecord.BP_Verdict", "id": "bp-verdict", "displayName": "Verdict LMG", "produces": "ksar_lmg_energy_01"},
            {"name": "Zz Test Rifle", "recordName": "CraftingBlueprintRecord.BP_ZZ_RIFLE", "id": "bp-zzrifle", "displayName": "Zz Test Rifle", "produces": "zz_rifle_test_01",
             "tiers": [{"craftTimeSeconds": 60, "costs": [{"kind": "choice", "count": 3, "label": "ASPECTS", "slot": "ASPECTS", "options": [
                {"kind": "choice", "count": 1, "label": "Frame", "slot": "FRAME", "modifiers": [
                    {"property": "gpp_weapon_recoil_kick", "kind": "factor", "ranges": [{"startQuality": 0, "endQuality": 1000, "atStart": 1.25, "atEnd": 0.75}]}],
                 "options": [{"kind": "resource", "resource": "Zzium", "scu": 0.01}]},
                {"kind": "choice", "count": 1, "label": "Stock", "slot": "STOCK:", "modifiers": [
                    {"property": "gpp_weapon_recoil_kick", "kind": "factor", "ranges": [{"startQuality": 0, "endQuality": 1000, "atStart": 1.25, "atEnd": 0.75}]}],
                 "options": [{"kind": "resource", "resource": "Zzium", "scu": 0.01}]},
                {"kind": "choice", "count": 1, "label": "Barrel", "slot": "BARREL:", "modifiers": [
                    {"property": "gpp_weapon_damage", "kind": "factor", "ranges": [{"startQuality": 0, "endQuality": 1000, "atStart": 0.9, "atEnd": 1.1}]},
                    {"property": "gpp_weapon_firerate", "kind": "factor", "ranges": [{"startQuality": 0, "endQuality": 1000, "atStart": 0.8, "atEnd": 1.2}]}],
                 "options": [{"kind": "resource", "resource": "Zzium", "scu": 0.01}]}
             ]}]}]}
        ], "rewardPools": [
            {"name": "BP_REWARDS_A", "blueprints": [{"blueprint": "BP_FS9", "weight": 1}, {"blueprint": "BP_Verdict", "weight": 3}]},
            {"name": "BP_REWARDS_ORPHAN", "blueprints": [{"blueprint": "BP_Verdict", "weight": 1}]}
        ], "summary": {"blueprints": 3, "withModifiers": 1}}),
    );
    d.insert(
        "game-wikelo-trades",
        json!({"trades": [{"name": "ZzTrade_Gun", "contracts": ["ZzTrade_Gun"],
            "handIns": [{"item": "harvestable_zzbogleaf", "amount": 20}, {"item": "Zzium", "amount": 24, "kind": "resource"}]}]}),
    );
    d.insert(
        "game-mining-spawns",
        json!({"rocks": [
            {"rock": "MineableRock_FPS_Sadaryx", "kind": "hand", "ores": [{"element": "minableelement_fps_sadaryx"}]},
            {"rock": "MineableRock_AsteroidRare_Quantainium", "kind": "ship", "tier": "Rare", "deposit": "Zz Quantainium", "signature": 3500, "ores": [{"element": "quantainium_raw"}]}
        ], "oreSpawns": [
            {"ore": "quantainium_raw", "location": "Stanton1", "system": "Stanton", "body": "Hurston",
             "rock": "MineableRock_AsteroidRare_Quantainium", "kind": "ship", "spawnShare": 0.12},
            // Presets with no body: their `system` is the key's stem, as extracted.
            {"ore": "quantainium_raw", "location": "Lagrange_B", "system": "Lagrange",
             "rock": "MineableRock_AsteroidRare_Quantainium", "kind": "ship", "spawnShare": 0.02},
            {"ore": "quantainium_raw", "location": "AaronHalo", "system": "Aaronhalo", "body": "Aaron Halo",
             "rock": "MineableRock_AsteroidRare_Quantainium", "kind": "ship", "spawnShare": 0.01}
        ], "locations": [
            {"key": "Stanton1", "starmapRecord": "StarMapObject.Stanton1", "bodySize": 999000, "entries": []},
            {"key": "Zeta1", "system": "Zeta", "body": "Zeta Prime", "entries": [
                {"group": "Harvestables", "harvestable": "plant_zzbogleaf", "spawnShare": 7.5,
                 "cluster": {"preset": "Cluster_Zz", "probability": 1, "minSize": 2, "maxSize": 4, "meanSize": 3, "sizes": []}}]},
            {"key": "Zeta3", "system": "Zeta", "body": "Zeta III", "source": "planetFile", "entries": [
                {"group": "PlanetResources", "harvestable": "zz_mirecap", "ground": "Zz Marsh", "density": 50},
                {"group": "PlanetResources", "harvestable": "zz_stone", "rock": "MineableRock_ZzStone", "kind": "ship", "tier": "Rare",
                 "deposit": "@items_zz_stone", "signature": 1700, "ground": "zz_granite", "density": 0.03}]}
        ]}),
    );
    d.insert(
        "game-bodies",
        json!({"_schema": "game-bodies@1", "bodies": [
            {"key": "stanton1", "starmapRecord": "StarMapObject.Stanton1", "radius": 1000000, "gravity": -9.81,
             "atmosphere": {"height": 80000, "pressure": 0.9, "stateSource": "template", "model": {"surfaceDensity": 0.9831}}},
            {"key": "zeta3", "name": "Zeta III", "system": "Zeta", "atmosphere": {}},
            {"key": "zeta4", "name": "Zeta IV", "system": "Zeta", "atmosphere": {}}
        ], "planetResources": [
            {"name": "zz_mirecap", "minable": false, "resource": "g-1", "bodies": ["zeta3"]},
            {"name": "zz_glowreed", "minable": false, "resource": "g-2", "bodies": ["zeta4"]}
        ], "summary": {"bodies": 3, "withModel": 1}}),
    );
    d.insert(
        "game-commodities",
        json!({"resources": [
            {"name": "Sadaryx", "recordName": "ResourceType.Sadaryx", "quality": {"tier": "FPSMineable",
             "distribution": {"min": 201, "max": 1000, "mean": 201, "stddev": 298},
             "bands": [{"start": 0, "end": 399, "value": 258}, {"start": 400, "end": 1000, "value": 700}]}},
            {"name": "Raw_Quantainium", "recordName": "ResourceType.Raw_Quantainium", "quality": {"tier": "Legendary",
             "distribution": {"min": 0, "max": 1000, "mean": 500, "stddev": 100},
             "locationOverrides": [{"location": "Pyro System", "min": 0, "max": 1000, "mean": 600, "stddev": 100}],
             "bands": [{"start": 0, "end": 499, "value": 250}, {"start": 500, "end": 1000, "value": 750}]}},
            {"name": "Laranite", "recordName": "ResourceType.Laranite", "id": "AAAAAAAA-0000-4000-8000-00000000000a", "displayName": "Laranite"}
        ], "items": [
            {"name": "Laranite_Cargo_1SCU", "resource": "Laranite", "displayName": "Laranite"}
        ]}),
    );
    d.insert(
        "game-missions",
        json!({"missions": [
            {"name": "Eliminate the Boss", "recordName": "MissionBrokerEntry.PU_EliminateBoss", "id": "m1", "title": "Eliminate the Boss", "giver": "Bounty Hunters Guild", "type": "mercenary", "reward": 14000, "currency": "UEC", "lawful": true},
            {"name": "Deliver Cargo", "recordName": "MissionBrokerEntry.PU_Deliver", "id": "m2", "title": "Deliver Cargo", "giver": "Covalex", "type": "delivery", "reward": 5000, "currency": "UEC", "lawful": true}
        ]}),
    );
    // Synthetic contracts: three variants of one bounty (two alike, one at another place
    // that needs another rank), an unlock chain, and one not for release.
    let bounty = |place: &str, min: &str, rep: f64| {
        json!({"generator": "Zz_BHG", "handler": "Zz_BHG_Career", "debugName": format!("ZzBounty_{place}_{min}"), "id": format!("c-{place}-{min}"),
               "title": "Zz Bounty", "contractor": "Zz Hunters Guild", "missionType": "bountyhunter",
               "availability": {"onceOnly": false, "hasPersonalCooldown": true, "personalCooldownTime": 30},
               "standing": {"faction": "FactionReputation_Lawful_ZzHuntersGuild", "scope": "ZzScope",
                            "minStanding": format!("SReputationStandingParams.Zz_{min}"), "maxStanding": "SReputationStandingParams.Zz_Top"},
               "requires": {"localities": [place], "completedTags": [{"required": ["tag-intro"], "requiredCount": 1}],
                            "reputation": [{"faction": "FactionReputation_Unlawful_ZzOutlaws", "scope": "ZzScope", "minStanding": "SReputationStandingParams.Zz_Rookie", "exclude": true}]},
               "results": {"calculatedReward": true, "reputation": [{"faction": "FactionReputation_Lawful_ZzHuntersGuild", "scope": "ZzScope", "amount": rep}],
                           "items": [{"item": "behr_lmg_ballistic_01", "amount": 1}], "blueprintPools": [{"pool": "BP_REWARDS_A", "chance": 0.5}]}})
    };
    d.insert(
        "game-contracts",
        json!({"contracts": [
            bounty("ZzAlpha", "Rookie", 50.0),
            bounty("ZzBeta", "Rookie", 50.0),
            bounty("ZzAlpha", "Veteran", 400.0),
            {"generator": "Zz_BHG", "handler": "Zz_BHG_Intro", "debugName": "ZzIntro", "id": "c-intro", "title": "Zz Intro Course", "contractor": "Zz Hunters Guild",
             "availability": {"onceOnly": true}, "results": {"fixedReward": {"reward": 1000, "currencyType": "UEC"}, "completionTags": [{"tag": "tag-intro", "count": 1}], "badges": ["ZzBadge"]}},
            {"generator": "TheCollector", "handler": "Zz_Collector", "debugName": "ZzTrade_Gun", "id": "c-trade", "title": "Zz Gun For Weeds", "contractor": "Wikelo",
             "availability": {}, "results": {"items": [{"item": "behr_lmg_ballistic_01", "amount": 1}]}},
            {"generator": "Zz_BHG", "handler": "Zz_Dev", "debugName": "ZzDev", "id": "c-dev", "title": "Zz Bounty", "notForRelease": true, "availability": {}}
        ], "localities": {}, "summary": {"contracts": 5}}),
    );
    d.insert(
        "game-reputation",
        json!({"standings": [
            {"name": "Zz_Rookie", "recordName": "SReputationStandingParams.Zz_Rookie", "id": "s1", "displayName": "Rookie", "organisation": "Zz", "minReputation": 0},
            {"name": "Zz_Veteran", "recordName": "SReputationStandingParams.Zz_Veteran", "id": "s2", "displayName": "Veteran", "organisation": "Zz", "minReputation": 5000},
            {"name": "Zz_Top", "recordName": "SReputationStandingParams.Zz_Top", "id": "s3", "displayName": "Top Hunter", "organisation": "Zz", "minReputation": 20000}
        ], "byOrganisation": {}, "summary": {"standings": 3}}),
    );
    // Synthetic law, refining, starmap and rule datasets.
    d.insert(
        "game-law",
        json!({"crimes": [
            {"name": "ZzTrespass", "displayName": "Zz Trespassing", "category": "misdemeanours", "triggers": ["ZzEnter"],
             "parameters": {"isFelony": false, "escalatedPaymentFineMultiplier": 64, "lifetime": 168, "coolOffTime": 5}},
            {"name": "ZzMurder", "displayName": "Zz Murder", "category": "felonies", "triggers": [], "parameters": {"isFelony": true, "felonyMerits": 3000, "lifetime": 168}}
        ], "jurisdictions": [
            {"name": "ZzCorp", "displayName": "Zz Corporation", "parent": "uee", "respectsParentLaws": true, "isPrison": false, "baseFine": 125,
             "maxStolenGoodsPossessionScu": 1, "crimes": [{"crime": "ZzTrespass"}], "prohibitedGoods": ["zzweed"],
             "controlledSubstanceClasses": [{"commodities": [], "maxPossessionScu": 0.125}, {"commodities": ["zzdust"], "maxPossessionScu": 0.125}, {"commodities": [], "maxPossessionScu": 0.125}]}
        ], "summary": {"crimes": 2}}),
    );
    d.insert(
        "game-refining",
        json!({"processes": [
            {"name": "ZzSlow", "displayName": "Zz Slow Method", "ratings": {"yield": "High", "cost": "Low", "speed": "Slow", "yieldRank": 3, "costRank": 1, "speedRank": 1}},
            {"name": "ZzFast", "displayName": "Zz Fast Method", "ratings": {"yield": "Low", "cost": "High", "speed": "Fast", "yieldRank": 1, "costRank": 3, "speedRank": 3}}
        ], "refinables": [{"raw": "Ore_Zzite", "rawDisplayName": "Zzite (Ore)", "refined": "Zzite", "refinedDisplayName": "Zzite", "group": "Metal"}],
           "workloadTiers": [{"level": "Low", "text": "Quiet."}], "settings": {"refiningQualityUnitMultiplier": 2}, "summary": {"processes": 2}}),
    );
    d.insert(
        "game-starmap",
        json!({"locations": [
            {"name": "ZzPlanet", "recordName": "StarMapObject.ZzPlanet", "displayName": "Zz Prime", "type": "Planet", "system": "ZzSystem", "jurisdiction": "ZzCorp",
             "position": {"x": 0.0, "y": 0.0, "z": 0.0}},
            {"name": "ZzCity", "recordName": "StarMapObject.ZzCity", "displayName": "Zz City", "type": "LandingZone", "system": "ZzSystem", "parent": "StarMapObject.ZzPlanet",
             "local": {"x": 1.0, "y": 2.0, "z": 3.0}},
            {"name": "ZzStation", "recordName": "StarMapObject.ZzStation", "displayName": "Zz Station", "type": "Manmade", "system": "ZzSystem",
             "position": {"x": 30000000000.0, "y": 40000000000.0, "z": 0.0}},
            {"name": "YyPlanet", "recordName": "StarMapObject.YyPlanet", "displayName": "Yy Prime", "type": "Planet", "system": "YySystem", "position": {"x": 1.0, "y": 0.0, "z": 0.0}}
        ], "byType": {}, "summary": {"locations": 4}}),
    );
    d.insert(
        "game-salvage",
        json!({"structural": {"vehicleFractureForceScale": 0.25}, "repairBeam": {"hitsPerSecond": 10}, "summary": {"records": 2}}),
    );
    d.insert(
        "game-quantum",
        json!({"rules": {"minimumAltitudeForQuantum": 2000}, "summary": {"records": 1}}),
    );
    d.insert(
        "game-cargo",
        json!({"manifests": [], "loading": {"cargoDeckLoadingTimePerSCU": 0.024}, "byCategory": {}, "summary": {"manifests": 0}}),
    );
    d.insert(
        "game-paints",
        json!({"paints": [{"className": "Paint_Zz_Red", "vehicles": [{"className": "ZZ_A", "name": "Zz Alpha"}]}],
               "byVehicle": {"ZZ_A": ["Paint_Zz_Red"]}, "summary": {"paints": 1}}),
    );
    d.insert(
        "game-consumables",
        json!({"consumables": [{"recordName": "EntityClassDefinition.Zz_Bar", "stats": {"Hunger": 21}}],
               "subtypes": {}, "summary": {"consumables": 1}}),
    );
    d.insert(
        "game-strings-english",
        json!({"language": "english", "strings": {
            "item_NameBEHR_LMG_FS9": fs9_name,
            "item_DescBEHR_LMG_FS9": "A light machine gun.",
            "vehicle_NameAEGS_Gladius": "Aegis Gladius"
        }}),
    );
    d
}

struct FakeExtractor {
    runs: AtomicUsize,
    by_p4k: Mutex<BTreeMap<PathBuf, bool>>,
}

impl Extractor for FakeExtractor {
    fn extract(&self, p4k: &Path, dataset: &str, out: &Path) -> Result<Measurement, String> {
        self.runs.fetch_add(1, Ordering::SeqCst);
        let ptu = *self.by_p4k.lock().unwrap().get(p4k).unwrap_or(&false);
        let v = datasets(ptu)
            .remove(dataset)
            .ok_or_else(|| format!("no fixture for {dataset}"))?;
        let text = v.to_string();
        std::fs::write(out.join(format!("{dataset}.json")), &text).map_err(|e| e.to_string())?;
        Ok(Measurement {
            dataset: dataset.into(),
            seconds: 0.01,
            peak_rss_bytes: Some(1 << 20),
            bytes: text.len() as u64,
            warnings: 0,
            sha256: None,
        })
    }
}

struct World {
    _t: tempfile::TempDir,
    root: PathBuf,
    fake: Arc<FakeExtractor>,
}

impl World {
    fn new() -> Self {
        let t = tempfile::tempdir().unwrap();
        let root = t.path().to_path_buf();
        let fake = Arc::new(FakeExtractor {
            runs: AtomicUsize::new(0),
            by_p4k: Mutex::new(BTreeMap::new()),
        });
        for ch in ["LIVE", "PTU"] {
            let d = root.join("game").join(ch);
            std::fs::create_dir_all(d.join("Data/Localization/english")).unwrap();
            std::fs::write(d.join("Data.p4k"), ch).unwrap();
            fake.by_p4k
                .lock()
                .unwrap()
                .insert(d.join("Data.p4k"), ch == "PTU");
        }
        // The text StarOrg Codex applied to LIVE (its sha is in our outputs list).
        let applied = "\u{feff}item_NameBEHR_LMG_FS9=FS-9 LMG [Owned]\r\nitem_DescBEHR_LMG_FS9=A light machine gun.\r\n";
        std::fs::write(
            root.join("game/LIVE/Data/Localization/english/global.ini"),
            applied,
        )
        .unwrap();
        // Owned blueprints of two characters.
        let data = root.join("data/LIVE");
        let mut chars = Characters::default();
        chars.seen("111", None, "Pilot_A", Some("2026-11-10T00:00:00Z"));
        chars.seen("222", None, "Pilot_B", Some("2026-11-01T00:00:00Z"));
        blueprints::save_characters(&data, &chars).unwrap();
        let mut set = OwnedSet::new(Some("111"));
        set.add(
            "FS-9 LMG",
            Source {
                kind: "log".into(),
                time: None,
                marked: None,
                file: None,
            },
        );
        blueprints::save_set(&data, &set).unwrap();
        // UEX price files the user supplied.
        let uex = root.join("cache/uex");
        std::fs::create_dir_all(&uex).unwrap();
        std::fs::write(
            uex.join("uex-item-prices.json"),
            json!({"_fetched": "2026-11-14T00:00:00Z", "prices": [
                {"item_name": "FS-9 LMG", "item_uuid": "id-fs9", "id_terminal": 1, "terminal_name": "Guns Ruin", "price_buy": 7029, "date_modified": 1794268800},
                {"item_name": "FS-9 LMG", "item_uuid": "id-fs9", "id_terminal": 2, "terminal_name": "Dumper's GrimHEX", "price_buy": 6900, "date_modified": 1788220800},
                {"item_name": "M5A Cannon", "item_uuid": "id-m5a", "id_terminal": 2, "terminal_name": "Dumper's GrimHEX", "price_buy": 78262, "date_modified": 1794268800}
            ]})
            .to_string(),
        )
        .unwrap();
        std::fs::write(
            uex.join("uex-terminals.json"),
            json!({"terminals": [
                {"id": 1, "nickname": "Guns Ruin", "displayname": "Ruin Station", "orbit_name": "Terminus", "star_system_name": "Pyro"},
                {"id": 2, "nickname": "Dumper's GrimHEX", "displayname": "Grim HEX", "moon_name": "Yela", "orbit_name": "Crusader", "star_system_name": "Stanton"}
            ]})
            .to_string(),
        )
        .unwrap();
        // Ship and vehicle prices (`mcp --online` keeps these beside the item prices).
        std::fs::write(
            uex.join("uex-vehicle-prices.json"),
            json!({"_fetched": "2026-12-19T00:00:00.000Z",
                "purchases": [
                    {"vehicle_name": "Zz Rover", "id_terminal": 2, "terminal_name": "Dumper's GrimHEX", "price_buy": 90720, "date_modified": 1797666552},
                    {"vehicle_name": "Zz Rover", "id_terminal": 1, "terminal_name": "Guns Ruin", "price_buy": 88000},
                    {"vehicle_name": "Zz Rover Mk II", "id_terminal": 1, "terminal_name": "Guns Ruin", "price_buy": 120000}
                ],
                "rentals": [
                    {"vehicle_name": "Zz Rover", "id_terminal": 2, "terminal_name": "Dumper's GrimHEX", "price_rent": 3100}
                ]})
            .to_string(),
        )
        .unwrap();
        // Commodity kiosk prices: three buy laranite, one pays nothing, one name is unknown.
        std::fs::write(
            uex.join("uex-commodity-prices.json"),
            json!({"_fetched": "2026-11-21T09:00:00.000Z", "prices": [
                {"commodity_name": "Laranite", "id_terminal": 1, "terminal_name": "Guns Ruin", "price_sell": 8700, "date_modified": 1794268800},
                {"commodity_name": "Laranite", "id_terminal": 2, "terminal_name": "Dumper's GrimHEX", "price_sell": 9612, "date_modified": 1794268800},
                {"commodity_name": "Laranite", "id_terminal": 3, "terminal_name": "TDD Area 18", "price_buy": 9900},
                {"commodity_name": "Sadaryx", "id_terminal": 1, "terminal_name": "Guns Ruin", "price_sell": 41},
                {"commodity_name": "Unobtainium", "id_terminal": 1, "terminal_name": "Guns Ruin", "price_sell": 5}
            ]})
            .to_string(),
        )
        .unwrap();
        Self { _t: t, root, fake }
    }

    fn config(&self) -> StoreConfig {
        let ch = |name: &str, build: &str, data: bool| ChannelSource {
            name: name.into(),
            p4k: self.root.join("game").join(name).join("Data.p4k"),
            build: Some(build.into()),
            dir: self.root.join("game").join(name),
            data_dir: data.then(|| self.root.join("data").join(name)),
            dump_only: false,
        };
        let applied = std::fs::read(
            self.root
                .join("game/LIVE/Data/Localization/english/global.ini"),
        )
        .unwrap();
        use sha2::Digest;
        let sha: String = sha2::Sha256::digest(&applied)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        StoreConfig {
            channels: vec![
                ch("LIVE", "4.10.200.58746", true),
                ch("PTU", "5.0.0.1", false),
            ],
            default_channel: None,
            cache_dir: self.root.join("cache"),
            uex_dir: Some(self.root.join("cache/uex")),
            our_outputs: vec![sha],
            extractor: self.fake.clone(),
            cache_cap: None,
            prebuilt: None,
            serve_dumps: true,
            published: None,
            uex_api: None,
            wiki_api: None,
            designs: Some(starorg_core::appdirs::AppDirs::under(&self.root)),
        }
    }

    fn server(&self) -> Server {
        starorg_mcp::server(self.config(), None)
    }
}

fn call(s: &Server, name: &str, args: Value) -> (bool, Value) {
    let mut log = Vec::new();
    let r = s
        .handle(
            &json!({"jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": {"name": name, "arguments": args}}),
            &mut log,
        )
        .unwrap();
    let res = &r["result"];
    let text = res["content"][0]["text"].as_str().unwrap_or_default();
    let err = res["isError"].as_bool().unwrap_or(true);
    let v = serde_json::from_str(text).unwrap_or(Value::String(text.into()));
    (err, v)
}

fn ok(s: &Server, name: &str, args: Value) -> Value {
    let (err, v) = call(s, name, args.clone());
    assert!(!err, "{name} {args}: {v}");
    v
}

#[test]
fn lifecycle_and_schemas() {
    let w = World::new();
    let s = w.server();
    let mut log = Vec::new();
    let init = s
        .handle(
            &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-03-26", "capabilities": {}, "clientInfo": {"name": "t", "version": "1"}}}),
            &mut log,
        )
        .unwrap();
    assert_eq!(init["result"]["protocolVersion"], "2025-03-26");
    assert_eq!(init["result"]["serverInfo"]["name"], "starorg-codex");
    assert!(init["result"]["capabilities"]["tools"].is_object());
    // Unknown versions get the newest; notifications get no answer.
    let init2 = s
        .handle(&json!({"jsonrpc": "2.0", "id": 2, "method": "initialize", "params": {"protocolVersion": "1999-01-01"}}), &mut log)
        .unwrap();
    assert_eq!(init2["result"]["protocolVersion"], "2025-06-18");
    assert!(
        s.handle(
            &json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
            &mut log
        )
        .is_none()
    );
    assert_eq!(
        s.handle(
            &json!({"jsonrpc": "2.0", "id": 3, "method": "ping"}),
            &mut log
        )
        .unwrap()["result"],
        json!({})
    );
    assert_eq!(
        s.handle(
            &json!({"jsonrpc": "2.0", "id": 4, "method": "nope"}),
            &mut log
        )
        .unwrap()["error"]["code"],
        -32601
    );
    assert_eq!(
        s.handle_text("{not json", &mut log).unwrap()["error"]["code"],
        -32700
    );

    let list = s
        .handle(
            &json!({"jsonrpc": "2.0", "id": 5, "method": "tools/list"}),
            &mut log,
        )
        .unwrap();
    let tools = list["result"]["tools"].as_array().unwrap();
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(
        names,
        [
            "search",
            "item",
            "where_to_buy",
            "shop_inventory",
            "where_found",
            "where_mined",
            "scan_signature",
            "contract",
            "reputation",
            "law",
            "refine",
            "travel",
            "cargo",
            "rules",
            "voice_guide",
            "planet",
            "site",
            "reward_pools",
            "how_to_obtain",
            "blueprint",
            "wikelo",
            "mission",
            "compare",
            "string",
            "diff",
            "builds",
            "datasets",
            "dataset_search",
            "dataset_read",
            "status"
        ]
    );
    for t in tools {
        let schema = &t["inputSchema"];
        assert_eq!(schema["type"], "object", "{}", t["name"]);
        assert_eq!(schema["additionalProperties"], false);
        assert_eq!(
            schema["properties"]["channel"]["enum"],
            json!(["LIVE", "PTU"])
        );
        for r in schema["required"].as_array().unwrap() {
            assert!(
                schema["properties"][r.as_str().unwrap()].is_object(),
                "{}: {r}",
                t["name"]
            );
        }
        assert_eq!(t["annotations"]["readOnlyHint"], true);
        assert_eq!(t["annotations"]["openWorldHint"], false);
        assert!(!t["description"].as_str().unwrap().is_empty());
    }
    // Nothing was extracted to answer the lifecycle.
    assert_eq!(w.fake.runs.load(Ordering::SeqCst), 0);
    let unknown = s
        .handle(&json!({"jsonrpc": "2.0", "id": 6, "method": "tools/call", "params": {"name": "write_file", "arguments": {}}}), &mut log)
        .unwrap();
    assert_eq!(unknown["error"]["code"], -32602);
}

#[test]
fn search_and_item() {
    let w = World::new();
    let s = w.server();
    let v = ok(&s, "search", json!({"query": "fs9"}));
    assert_eq!(v["channel"], "LIVE");
    assert_eq!(v["rows"][0]["key"], "behr_lmg_ballistic_01");
    let ships = ok(
        &s,
        "search",
        json!({"query": "light fighter", "kind": "ship"}),
    );
    assert_eq!(ships["total"], 2);
    assert!(
        ships["rows"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["kind"] == "ship")
    );
    // Paging.
    let p1 = ok(&s, "search", json!({"query": "lmg", "limit": 1}));
    assert_eq!(p1["rows"].as_array().unwrap().len(), 1);
    let p2 = ok(
        &s,
        "search",
        json!({"query": "lmg", "limit": 1, "cursor": p1["nextCursor"]}),
    );
    assert_ne!(p1["rows"][0]["key"], p2["rows"][0]["key"]);
    // World furniture only with all.
    let door = ok(&s, "search", json!({"query": "door"}));
    assert_eq!(door["total"], 0, "{door}");
    assert_eq!(
        ok(&s, "search", json!({"query": "door", "all": true}))["total"],
        1
    );

    let it = ok(&s, "item", json!({"key": "behr_lmg_ballistic_01"}));
    assert_eq!(it["item"]["name"], "FS-9 LMG");
    assert_eq!(it["item"]["loot"]["canLoot"], true);
    assert_eq!(it["stats"]["dataset"], "game-fps-weapons");
    assert_eq!(it["stats"]["record"]["fireRate"], 750);
    let ship = ok(&s, "item", json!({"key": "AEGS_Gladius"}));
    assert_eq!(ship["item"]["kind"], "ship");
    // Parts counted with their counts; the loadout as short lines per category.
    assert_eq!(ship["stats"]["loadoutPorts"], 4);
    assert_eq!(ship["stats"]["loadout"]["coolers"], json!(["Chill S1 x2"]));
    assert_eq!(ship["stats"]["loadout"]["armor"], json!(["Hull Armor S1"]));
    // An argument a tool does not take is refused and named.
    let (err, v) = call(&s, "item", json!({"key": "AEGS_Gladius", "nmae": "x"}));
    assert!(err);
    assert!(v.as_str().unwrap().contains("nmae"), "{v}");
    // A typo finds the closest name.
    assert_eq!(
        ok(&s, "item", json!({"key": "verdcit"}))["item"]["key"],
        "ksar_lmg_energy_01"
    );
    // Each dataset was extracted once, then served from the cache.
    let runs = w.fake.runs.load(Ordering::SeqCst);
    ok(&s, "search", json!({"query": "verdict"}));
    ok(&s, "item", json!({"key": "behr_lmg_ballistic_01"}));
    assert_eq!(w.fake.runs.load(Ordering::SeqCst), runs);
}

#[test]
fn a_name_not_found_is_marked_inexact() {
    let w = World::new();
    let s = w.server();
    // Exact names and class names carry no marker.
    for (tool, args) in [
        ("item", json!({"key": "Verdict LMG"})),
        ("item", json!({"key": "behr_lmg_ballistic_01"})),
        // Every word asked is in the name: a match, not a guess.
        ("item", json!({"key": "gladius"})),
        ("where_to_buy", json!({"item": "FS-9 LMG"})),
        ("where_found", json!({"item": "FS-9 LMG"})),
        ("how_to_obtain", json!({"item": "FS-9 LMG"})),
    ] {
        let v = ok(&s, tool, args.clone());
        assert!(v.get("inexact").is_none(), "{tool} {args}: {v}");
    }
    // A typo: the closest item answers, and says it is not what was asked.
    let it = ok(&s, "item", json!({"key": "verdcit"}));
    assert_eq!(it["item"]["key"], "ksar_lmg_energy_01");
    assert_eq!(it["inexact"]["asked"], "verdcit");
    assert_eq!(it["inexact"]["used"]["key"], "ksar_lmg_energy_01");
    assert!(it["inexact"]["others"].is_array());
    assert!(
        it["inexact"]["note"]
            .as_str()
            .unwrap()
            .contains("closest match")
    );
    for tool in ["where_to_buy", "where_found", "how_to_obtain"] {
        let v = ok(&s, tool, json!({"item": "Verdcit LMG"}));
        assert_eq!(v["inexact"]["asked"], "Verdcit LMG", "{tool}: {v}");
        assert_eq!(v["inexact"]["used"]["name"], "Verdict LMG", "{tool}");
        if tool != "how_to_obtain" {
            assert_eq!(v["results"][0]["item"]["key"], "ksar_lmg_energy_01");
        }
    }
    let c = ok(
        &s,
        "compare",
        json!({"keys": ["behr_lmg_ballistic_01", "verdcit"]}),
    );
    assert_eq!(c["inexact"][0]["asked"], "verdcit");
    assert_eq!(c["inexact"].as_array().unwrap().len(), 1);
    // Nothing close at all is still an error that points at search.
    let (err, v) = call(&s, "where_to_buy", json!({"item": "zzzzqqqq"}));
    assert!(err);
    assert!(v.as_str().unwrap().contains("search"));
}

#[test]
fn ship_weapons_and_components_item_tags_lacks() {
    let w = World::new();
    let s = w.server();
    // search finds them (from game-ship-components), not templates.
    let v = ok(&s, "search", json!({"query": "m5a cannon"}));
    assert_eq!(v["rows"][0]["key"], "BEHR_LaserCannon_S3");
    assert_eq!(
        ok(&s, "search", json!({"query": "rhada"}))["rows"][0]["key"],
        "SHLD_BEHR_S01_5SA_SCItem"
    );
    assert_eq!(
        ok(&s, "search", json!({"query": "WEAP_Template", "all": true}))["rows"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["key"] == "WEAP_Template")
            .count(),
        0
    );
    // item by name and by class name; stats from game-weapons.
    for key in ["M5A Cannon", "BEHR_LaserCannon_S3", "behr_lasercannon_s3"] {
        let it = ok(&s, "item", json!({"key": key}));
        assert_eq!(it["item"]["key"], "BEHR_LaserCannon_S3", "{key}");
        assert_eq!(it["item"]["type"], "WeaponGun");
        assert!(it.get("inexact").is_none(), "{key}: {it}");
        assert_eq!(it["stats"]["dataset"], "game-weapons");
        assert_eq!(it["stats"]["record"]["dps"], 683.63);
    }
    let sh = ok(&s, "item", json!({"key": "5SA 'Rhada'"}));
    assert_eq!(sh["stats"]["dataset"], "game-ship-components");
    // where_to_buy: the cannon's own UEX row (matched by uuid), not some other item.
    let buy = ok(&s, "where_to_buy", json!({"item": "M5A Cannon"}));
    assert_eq!(buy["matches"], 1);
    assert!(buy.get("inexact").is_none());
    assert_eq!(buy["results"][0]["item"]["key"], "BEHR_LaserCannon_S3");
    assert_eq!(
        buy["results"][0]["app"],
        "starorg-codex://open/shops?q=M5A%20Cannon"
    );
    assert_eq!(buy["results"][0]["shops"]["rows"][0]["priceBuy"], 78262);
    assert_eq!(
        buy["results"][0]["shops"]["rows"][0]["terminal"],
        "Dumper's GrimHEX"
    );
    let how = ok(&s, "how_to_obtain", json!({"item": "M5A Cannon"}));
    assert_eq!(how["results"][0]["rows"][0]["method"], "buy");
    // Words match too, and compare works across the two cannons.
    assert_eq!(
        ok(&s, "where_to_buy", json!({"item": "deadbolt iii"}))["results"][0]["item"]["key"],
        "KRIG_BallisticCannon_S3"
    );
    let c = ok(
        &s,
        "compare",
        json!({"keys": ["M5A Cannon", "Deadbolt III Cannon"]}),
    );
    let rows = c["rows"]["rows"].as_array().unwrap();
    let dps = rows.iter().find(|r| r["field"] == "dps").unwrap();
    assert_eq!(dps["values"], json!([683.63, 512.5]));
    assert!(c.get("inexact").is_none());
}

#[test]
fn shop_inventory_lists_one_shop_by_category() {
    let w = World::new();
    let s = w.server();
    let v = ok(
        &s,
        "shop_inventory",
        json!({"terminal": "Dumper's GrimHEX"}),
    );
    assert_eq!(v["shop"]["id"], 2);
    assert_eq!(v["shop"]["location"], "Grim HEX, Yela, Crusader");
    assert_eq!(v["shop"]["system"], "Stanton");
    // The cannon is in ship-components only: linked there, a ship weapon.
    let rows = &v["items"]["rows"];
    assert_eq!(v["items"]["total"], 2);
    assert_eq!(rows[0]["name"], "FS-9 LMG");
    assert_eq!(rows[0]["category"], "fps-weapons");
    assert_eq!(rows[0]["key"], "behr_lmg_ballistic_01");
    assert_eq!(rows[0]["priceBuy"], 6900);
    assert_eq!(rows[1]["category"], "ship-weapons");
    assert_eq!(rows[1]["key"], "BEHR_LaserCannon_S3");
    assert_eq!(v["categories"][1]["label"], "Ship weapons");
    assert!(
        v["linkedWith"]
            .as_str()
            .unwrap()
            .starts_with("LIVE 4.10.200.58746")
    );
    assert!(v.get("notes").is_none());
    // A category, an id.
    let g = ok(
        &s,
        "shop_inventory",
        json!({"terminal": "2", "category": "Ship weapons"}),
    );
    assert_eq!(g["items"]["total"], 1);
    assert_eq!(g["category"], "ship-weapons");
    assert!(
        call(
            &s,
            "shop_inventory",
            json!({"terminal": "2", "category": "boats"})
        )
        .0
    );
    // A word of the place.
    let many = ok(&s, "shop_inventory", json!({"terminal": "ruin"}));
    assert_eq!(many["shop"]["name"], "Guns Ruin");
    assert!(call(&s, "shop_inventory", json!({"terminal": "nowhere at all"})).0);
    assert!(call(&s, "shop_inventory", json!({})).0);

    // Without the UEX files: a note, not an error.
    std::fs::remove_file(w.root.join("cache/uex/uex-terminals.json")).unwrap();
    let none = ok(&s, "shop_inventory", json!({"terminal": "Guns Ruin"}));
    assert!(none["notes"][0].as_str().unwrap().contains("no shop data"));
}

#[test]
fn shop_directory_for_the_app_reads_only_cached_item_data() {
    let w = World::new();
    let t = starorg_mcp::tools::Tools::new(starorg_mcp::store::Store::new(w.config()));
    // Nothing extracted yet: UEX names, no links, nothing extracted for this.
    let d = t.shop_directory(Some("LIVE"));
    assert_eq!(serde_json::to_value(d.state).unwrap(), json!("ready"));
    assert_eq!((d.shop_count, d.item_count), (2, 3));
    assert!(d.linked.is_none());
    assert_eq!(w.fake.runs.load(Ordering::SeqCst), 0);
    let names: Vec<&str> = d.systems.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["Pyro", "Stanton"]);
    // The item search works on UEX names before any item data is read.
    let r = t.shop_item_search(Some("LIVE"), "fs-9", None);
    let best = r.item.as_ref().expect("a match");
    assert!(
        best.record.is_none() && best.key.starts_with("uex:"),
        "{best:?}"
    );
    assert!(!r.offers.is_empty());
    assert_eq!(w.fake.runs.load(Ordering::SeqCst), 0);
    // After a tool extracted item-tags, rows link.
    let s = starorg_mcp::server(w.config(), None);
    ok(&s, "item", json!({"key": "behr_lmg_ballistic_01"}));
    let i = t.shop_items(Some("LIVE"), 2);
    assert_eq!(i.shop.as_ref().unwrap().name, "Dumper's GrimHEX");
    assert_eq!(
        i.items[0].record.as_ref().unwrap().guid,
        "id-fs9",
        "{:?}",
        i.items
    );
    assert!(i.linked.is_some());
    // Linked now: the item keys on its class name, its shops cheapest first.
    let r = t.shop_item_search(Some("LIVE"), "FS-9 LMG", None);
    assert_eq!(r.item.as_ref().unwrap().key, "behr_lmg_ballistic_01");
    assert!(r.offers.windows(2).all(
        |w| w[0].price_buy.unwrap_or(f64::INFINITY) <= w[1].price_buy.unwrap_or(f64::INFINITY)
    ));
    // Ship-components not cached yet: the cannon keeps UEX's name, unlinked.
    let cannon = |i: &starorg_mcp::shops::ShopItems| {
        i.items
            .iter()
            .find(|r| r.name == "M5A Cannon")
            .unwrap()
            .record
            .clone()
    };
    assert!(cannon(&i).is_none());
    assert!(!t.shop_directory(Some("LIVE")).ship_items);
    // "Read game data" warms it; then the cannon links.
    t.warm_shop_links("LIVE").unwrap();
    assert!(t.shop_directory(Some("LIVE")).ship_items);
    assert_eq!(
        cannon(&t.shop_items(Some("LIVE"), 2)).unwrap().class_name,
        "BEHR_LaserCannon_S3"
    );
    assert!(t.warm_shop_links("NOPE").is_err());
    // No channel at all: still the shops.
    assert_eq!(t.shop_directory(Some("NOPE")).shop_count, 2);
    std::fs::remove_file(w.root.join("cache/uex/uex-item-prices.json")).unwrap();
    let gone = t.shop_directory(Some("LIVE"));
    assert_eq!(serde_json::to_value(gone.state).unwrap(), json!("missing"));
    assert!(gone.folder.unwrap().ends_with("uex"));
    assert!(t.shop_items(None, 2).shop.is_none());
    let gone = t.shop_item_search(Some("LIVE"), "fs-9", None);
    assert_eq!(serde_json::to_value(gone.state).unwrap(), json!("missing"));
    assert!(gone.items.is_empty() && gone.offers.is_empty());
}

#[test]
fn loot_screen_reads_only_cached_data() {
    use starorg_mcp::loot::{LootDataState, LootView};
    let w = World::new();
    let t = starorg_mcp::tools::Tools::new(starorg_mcp::store::Store::new(w.config()));
    // Nothing cached: missing, and nothing extracted for it.
    let l = t.loot_list(Some("LIVE"), LootView::Areas);
    assert_eq!(l.state, LootDataState::Missing);
    assert_eq!(w.fake.runs.load(Ordering::SeqCst), 0);
    // After a tool extracted the loot datasets (as "Read game data" does).
    let s = starorg_mcp::server(w.config(), None);
    ok(&s, "where_found", json!({"item": "FS-9 LMG"}));
    let runs = w.fake.runs.load(Ordering::SeqCst);
    let areas = t.loot_list(Some("LIVE"), LootView::Areas);
    assert_eq!(areas.state, LootDataState::Ready);
    assert_eq!(areas.build.as_deref(), Some("LIVE 4.10.200.58746"));
    assert_eq!(areas.rows.len(), 1, "{:?}", areas.rows);
    assert_eq!(areas.rows[0].id, "caves/loot_caves");
    assert_eq!(areas.rows[0].group, "Caves");
    let items = t.loot_list(Some("LIVE"), LootView::Items);
    let names: Vec<&str> = items.rows.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["FS-9 LMG", "Verdict LMG"]);
    let q = starorg_mcp::loot::DetailQuery::default();
    let cave = t.loot_detail(Some("LIVE"), LootView::Areas, "caves/loot_caves", &q);
    assert_eq!(cave.total, 2);
    let rows: Vec<_> = cave.rows().collect();
    assert_eq!(rows.len(), 2, "{:?}", cave.groups);
    assert!(cave.groups.windows(2).all(|w| w[0].best >= w[1].best));
    let fs9 = t.loot_detail(Some("LIVE"), LootView::Items, "behr_lmg_ballistic_01", &q);
    assert_eq!(fs9.record.as_ref().unwrap().guid, "id-fs9");
    assert_eq!(fs9.rows().next().unwrap().name, "Caves");
    assert_eq!(fs9.groups[0].label, "Caves");
    // The tool did not read the NPC loadouts either: `carriedBy` says they are not read.
    let by = &ok(&s, "where_found", json!({"item": "FS-9 LMG"}))["results"][0]["carriedBy"];
    assert!(
        by["unavailable"].as_str().unwrap().contains("not read"),
        "{by}"
    );
    // Reading the lists again extracts nothing more; the worn gear is not read yet.
    assert_eq!(w.fake.runs.load(Ordering::SeqCst), runs);
    assert_eq!(areas.gear, LootDataState::Missing);
    assert_eq!(
        t.loot_list(Some("NOPE"), LootView::Items).state,
        LootDataState::Missing
    );
    // "Read game data" adds the NPC gear; the screen is built again with its rows.
    t.warm_npc_gear("LIVE").unwrap();
    assert_eq!(w.fake.runs.load(Ordering::SeqCst), runs + 1);
    let areas = t.loot_list(Some("LIVE"), LootView::Areas);
    assert_eq!(areas.gear, LootDataState::Ready);
    let grunt = areas
        .rows
        .iter()
        .find(|r| starorg_mcp::loot::is_gear(&r.id) && r.id.ends_with("_Grunt"))
        .unwrap();
    assert_eq!(grunt.name, "Grunt (Criminals)");
    let fs9 = t.loot_detail(Some("LIVE"), LootView::Items, "behr_lmg_ballistic_01", &q);
    assert!(
        fs9.group(starorg_mcp::loot::GEAR_KIND).is_some(),
        "{:?}",
        fs9.groups
    );
    // The tools now name the NPCs that carry it (no place: the data has none).
    let s = starorg_mcp::server(w.config(), None);
    let found = ok(&s, "where_found", json!({"item": "FS-9 LMG"}));
    let by = &found["results"][0]["carriedBy"];
    assert_eq!(by["total"], 1, "{by}");
    assert_eq!(by["groups"][0]["via"][0], "worn");
    assert!(by["groups"][0]["chance"].as_f64().unwrap() > 0.0);
    assert!(
        by["where"]
            .as_str()
            .unwrap()
            .contains("not in the game data")
    );
    let how = ok(&s, "how_to_obtain", json!({"item": "FS-9 LMG"}));
    assert_eq!(how["results"][0]["carriedBy"], *by);
    // Cached: no second extraction (how_to_obtain read its reward datasets).
    let runs = w.fake.runs.load(Ordering::SeqCst);
    t.warm_npc_gear("LIVE").unwrap();
    assert_eq!(w.fake.runs.load(Ordering::SeqCst), runs);
    assert!(t.warm_npc_gear("NOPE").is_err());
}

#[test]
fn a_vehicle_name_answers_its_sellers_not_its_parts() {
    let w = World::new();
    let s = w.server();
    for q in ["Zz Rover", "ZZCO Zz Rover", "ZZCO_Zz_Rover"] {
        let buy = ok(&s, "where_to_buy", json!({"item": q}));
        assert_eq!(buy["vehicle"]["vehicle"], "Zz Rover", "{q}");
        let rows = &buy["vehicle"]["buy"]["shops"];
        assert_eq!(rows.as_array().unwrap().len(), 2);
        assert_eq!(rows[0]["terminal"], "Guns Ruin");
        assert_eq!(rows[0]["price"], 88000);
        assert_eq!(rows[1]["location"], "Grim HEX, Yela, Crusader, Stanton");
        assert_eq!(rows[1]["updated"], "2026-12-19");
        assert_eq!(buy["vehicle"]["rent"]["shops"][0]["price"], 3100);
        assert_eq!(buy["results"].as_array().unwrap().len(), 0);
        assert!(buy.get("inexact").is_none());
    }
    // In one place: that place's sellers, and the cheapest elsewhere.
    let at = ok(
        &s,
        "where_to_buy",
        json!({"item": "Zz Rover", "place": "Yela"}),
    );
    let b = &at["vehicle"]["buy"];
    assert_eq!(b["shops"].as_array().unwrap().len(), 1);
    assert_eq!(b["shopsElsewhere"], 1);
    assert_eq!(b["cheapestElsewhere"]["terminal"], "Guns Ruin");
    let how = ok(&s, "how_to_obtain", json!({"item": "Zz Rover Mk II"}));
    assert_eq!(how["vehicle"]["vehicle"], "Zz Rover Mk II");
    // An item stays an item.
    let item = ok(&s, "where_to_buy", json!({"item": "FS-9 LMG"}));
    assert!(item.get("vehicle").is_none());
}

#[test]
fn where_to_buy_found_and_how_to_obtain() {
    let w = World::new();
    let s = w.server();
    let buy = ok(&s, "where_to_buy", json!({"item": "FS-9 LMG"}));
    let shops = &buy["results"][0]["shops"]["rows"];
    assert_eq!(shops[0]["terminal"], "Dumper's GrimHEX");
    assert_eq!(shops[0]["priceBuy"], 6900);
    assert_eq!(shops[0]["location"], "Grim HEX, Yela, Crusader, Stanton");
    assert!(buy.get("notes").is_none());
    let at = ok(
        &s,
        "where_to_buy",
        json!({"item": "FS-9 LMG", "place": "ruin station"}),
    );
    assert_eq!(at["results"][0]["shops"]["total"], 1);
    assert_eq!(at["results"][0]["shopsElsewhere"], 1);
    let inv = ok(&s, "where_to_buy", json!({"place": "grim hex"}));
    assert_eq!(inv["terminals"]["rows"][0]["items"][0]["name"], "FS-9 LMG");
    assert!(call(&s, "where_to_buy", json!({})).0);

    let found = ok(&s, "where_found", json!({"item": "behr_lmg_ballistic_01"}));
    // One row per area, its best spawn: the crate (3 of 4 spawns, 2 rolls) beats the rack.
    let areas = &found["results"][0]["areas"]["rows"];
    assert_eq!(found["results"][0]["areas"]["total"], 1);
    assert_eq!(areas[0]["area"], "caves: loot caves");
    assert_eq!(areas[0]["kind"], "loot");
    assert_eq!(areas[0]["container"], "Weapons Crate");
    assert_eq!(areas[0]["oddsPerBox"], 0.5625);
    assert_eq!(areas[0]["spawnPoint"], "Weapons Small");
    assert_eq!(areas[0]["slotShare"], 0.75);
    assert!(areas[0].get("spawn_point").is_none(), "keys are camelCase");

    // Sadaryx has no spawn table: only the Rock Cracker spot places it.
    let mined = ok(&s, "where_mined", json!({"ore": "Sadaryx"}));
    let r = &mined["results"][0];
    assert_eq!(r["name"], "Sadaryx");
    assert_eq!(r["belts"]["total"], 0);
    assert_eq!(r["spots"]["rows"][0]["place"], "Rock Cracker, Nyx");
    assert_eq!(r["spots"]["rows"][0]["slotShare"], 1.0);
    let q = ok(&s, "where_mined", json!({"ore": "quantainium"}));
    assert_eq!(q["results"][0]["belts"]["rows"][0]["body"], "Hurston");
    let ql = &q["results"][0]["quality"];
    assert_eq!(ql["tier"], "Legendary");
    assert_eq!(ql["overrides"][0]["location"], "Pyro System");
    assert_eq!(ql["steps"][1]["shown"], 750.0);
    assert!((ql["steps"][0]["share"].as_f64().unwrap() - 0.5).abs() < 0.01);
    assert_eq!(
        ok(&s, "where_mined", json!({"ore": "FS-9 LMG"}))["matches"],
        0
    );
    assert!(q.get("inexact").is_none(), "an exact name: {q}");
    // The scanner: one rock, a cluster of two, a number nothing adds up to, and the table.
    let one = ok(&s, "scan_signature", json!({"signature": 3500}));
    assert_eq!(one["matches"][0]["rocks"], 1);
    assert_eq!(one["matches"][0]["names"], json!(["Zz Quantainium"]));
    assert_eq!(one["matches"][0]["site"], "asteroid");
    assert_eq!(one["matches"][0]["holds"][0], "Quantainium", "{one}");
    let two = ok(&s, "scan_signature", json!({"signature": "7,000"}));
    assert_eq!(two["matches"][0]["rocks"], 2);
    assert!(two.get("inexact").is_none());
    let off = ok(&s, "scan_signature", json!({"signature": 3490}));
    assert_eq!(off["matches"][0]["off"], -10.0);
    assert!(off["inexact"].is_string());
    let table = ok(&s, "scan_signature", json!({}));
    assert_eq!(
        table["total"], 1,
        "the rock without a signature is not listed"
    );
    assert_eq!(ok(&s, "scan_signature", json!({"ore": "gold"}))["total"], 0);
    assert!(call(&s, "scan_signature", json!({"signature": -1})).0);
    // A misspelt ore is answered with the closest one, and says so; an item's name is not.
    let typo = ok(&s, "where_mined", json!({"ore": "quantanium"}));
    assert_eq!(typo["matches"], 1, "{typo}");
    assert_eq!(typo["results"][0]["name"], "Quantainium");
    assert_eq!(typo["inexact"]["asked"], "quantanium");
    assert_eq!(typo["inexact"]["used"]["name"], "Quantainium");
    assert!(typo["inexact"]["others"].is_array());
    let none = ok(&s, "where_mined", json!({"ore": "FS-9 LMG"}));
    assert!(none.get("inexact").is_none(), "{none}");
    assert!(call(&s, "where_mined", json!({})).0);

    let how = ok(
        &s,
        "how_to_obtain",
        json!({"item": "FS-9 LMG", "owned_by": "Pilot_A"}),
    );
    let rows = how["results"][0]["rows"].as_array().unwrap();
    let methods: Vec<&str> = rows.iter().map(|r| r["method"].as_str().unwrap()).collect();
    assert_eq!(methods, ["buy", "buy", "contract", "craft", "loot",]);
    assert_eq!(how["results"][0]["blueprints"][0]["owned"], true);
    assert_eq!(how["ownedBy"]["characters"], json!(["Pilot_A"]));
    let other = ok(
        &s,
        "how_to_obtain",
        json!({"item": "FS-9 LMG", "owned_by": "Pilot_B"}),
    );
    assert_eq!(other["results"][0]["blueprints"][0]["owned"], false);
    // active = the newest session's character (Pilot_A).
    let active = ok(
        &s,
        "how_to_obtain",
        json!({"item": "FS-9 LMG", "owned_by": "active"}),
    );
    assert_eq!(active["ownedBy"]["characters"], json!(["Pilot_A"]));
    // A pool's blueprints owned, and the ones still missing; the same on contracts.
    let pool = ok(
        &s,
        "reward_pools",
        json!({"query": "rewards_a", "owned_by": "Pilot_A"}),
    );
    assert_eq!(pool["pools"]["rows"][0]["owned"], "1/2", "{pool}");
    assert_eq!(pool["pools"]["rows"][0]["missing"], json!(["Verdict LMG"]));
    assert_eq!(pool["ownedBy"]["characters"], json!(["Pilot_A"]));
    let c = ok(
        &s,
        "contract",
        json!({"query": "zz bounty", "owned_by": "Pilot_B"}),
    );
    assert_eq!(
        c["contracts"]["rows"][0]["gives"]["blueprintPools"][0]["owned"],
        "0/2"
    );
    // PTU has no app data folder: owned_by is an error there, not a guess.
    assert!(
        call(
            &s,
            "how_to_obtain",
            json!({"item": "FS-9 LMG", "owned_by": "any", "channel": "PTU"})
        )
        .0
    );
}

#[test]
fn mission_compare_string_diff_status() {
    let w = World::new();
    let s = w.server();
    let m = ok(&s, "mission", json!({"query": "boss"}));
    assert_eq!(
        m["missions"]["rows"][0]["recordName"],
        "MissionBrokerEntry.PU_EliminateBoss"
    );
    assert_eq!(
        m["contracts"]["rows"][0]["contract"],
        "Bounty_Elite_Stanton"
    );
    let bp = &m["contracts"]["rows"][0]["blueprints"][0];
    assert_eq!(bp["name"], "FS-9 LMG");
    assert_eq!(bp["pool"], "BP_REWARDS_A");
    assert_eq!(
        (
            bp["chance"].as_f64(),
            bp["weight"].as_f64(),
            bp["poolWeight"].as_f64()
        ),
        (Some(1.0), Some(1.0), Some(4.0))
    );
    // The pool itself, found by a blueprint in it, a contract, or its name.
    for q in ["fs-9", "bounty elite", "rewards_a"] {
        let p = ok(&s, "reward_pools", json!({"query": q}));
        let row = &p["pools"]["rows"][0];
        assert_eq!(row["pool"], "BP_REWARDS_A", "{q}: {p}");
        assert_eq!(row["blueprintCount"], 2);
        assert_eq!(row["awardedBy"][0]["contract"], "Bounty_Elite_Stanton");
        assert_eq!(row["awardedBy"][0]["chance"], 1.0);
    }
    let p = ok(&s, "reward_pools", json!({"query": "fs-9"}));
    let first = &p["pools"]["rows"][0]["blueprints"][0];
    assert_eq!(first["name"], "FS-9 LMG");
    assert_eq!(
        (first["weight"].as_f64(), first["share"].as_f64()),
        (Some(1.0), Some(0.25))
    );
    // A pool nothing awards from says so, after the ones with a source.
    let p = ok(&s, "reward_pools", json!({"query": "verdict"}));
    let rows = p["pools"]["rows"].as_array().unwrap();
    assert_eq!(rows.last().unwrap()["pool"], "BP_REWARDS_ORPHAN");
    assert!(rows.last().unwrap()["note"].is_string());
    assert_eq!(
        ok(&s, "reward_pools", json!({"query": "nothing here"}))["pools"]["total"],
        0
    );
    // Contracts: needs and gives, alike variants merged, sorted by the rank needed.
    let c = ok(&s, "contract", json!({"query": "zz bounty"}));
    let rows = c["contracts"]["rows"].as_array().unwrap();
    assert_eq!(c["contracts"]["total"], 2, "{c}");
    let first = &rows[0];
    assert_eq!(first["variants"], 2);
    assert_eq!(first["where"], json!(["ZzAlpha", "ZzBeta"]));
    let st = &first["needs"]["standing"];
    assert_eq!(st["faction"], "Zz Hunters Guild");
    assert_eq!(st["from"]["rank"], "Rookie");
    assert_eq!(st["from"]["rep"].as_f64(), Some(0.0));
    assert_eq!(st["to"]["rank"], "Top Hunter");
    assert_eq!(first["needs"]["reputation"][0]["faction"], "Zz Outlaws");
    assert_eq!(first["needs"]["reputation"][0]["not"], true);
    assert_eq!(
        first["needs"]["completed"][0],
        json!({"count": 1, "of": ["Zz Intro Course"]})
    );
    assert_eq!(first["gives"]["payout"], "calculated");
    assert_eq!(
        first["gives"]["reputation"][0]["amount"].as_f64(),
        Some(50.0)
    );
    assert_eq!(first["gives"]["items"][0]["item"], "FS-9 LMG");
    assert_eq!(first["gives"]["blueprintPools"][0]["chance"], 0.5);
    assert_eq!(first["cooldown"], 30);
    assert_eq!(rows[1]["needs"]["standing"]["from"]["rank"], "Veteran");
    assert_eq!(
        rows[1]["gives"]["reputation"][0]["amount"].as_f64(),
        Some(400.0)
    );
    // Matched by contractor; a fixed payout, once only, a badge.
    let intro = ok(&s, "contract", json!({"query": "intro hunters"}));
    let row = &intro["contracts"]["rows"][0];
    assert_eq!(row["gives"]["payout"]["amount"], 1000);
    assert_eq!(row["onceOnly"], true);
    assert_eq!(row["gives"]["badges"], json!(["ZzBadge"]));
    // Not for release only when asked.
    let all = ok(
        &s,
        "contract",
        json!({"query": "zz bounty", "unreleased": true}),
    );
    assert_eq!(all["contracts"]["total"], 3);
    assert_eq!(
        ok(&s, "contract", json!({"query": "nothing here"}))["contracts"]["total"],
        0
    );
    // What finishing the intro unlocks.
    assert_eq!(row["unlocks"]["contracts"], json!(["Zz Bounty"]));
    let collector = ok(&s, "mission", json!({"query": "collector"}));
    assert_eq!(
        collector["contracts"]["rows"][0]["items"][0]["item"],
        "behr_lmg_ballistic_01"
    );
    // Found by its title too, which the row carries; unfinished content says so.
    let titled = ok(&s, "mission", json!({"query": "big gun favours"}));
    assert_eq!(titled["contracts"]["total"], 1);
    let row = &titled["contracts"]["rows"][0];
    assert_eq!(row["contract"], "TheCollector_FS9");
    assert_eq!(row["title"], "Big Gun For Favours");
    assert!(row.get("notForRelease").is_none());
    assert_eq!(
        ok(&s, "mission", json!({"query": "collector_dev"}))["contracts"]["rows"][0]["notForRelease"],
        true
    );
    assert_eq!(
        ok(&s, "mission", json!({"query": "cargo", "type": "delivery"}))["missions"]["total"],
        1
    );

    let c = ok(
        &s,
        "compare",
        json!({"keys": ["behr_lmg_ballistic_01", "ksar_lmg_energy_01"]}),
    );
    let rows = c["rows"]["rows"].as_array().unwrap();
    let fire = rows.iter().find(|r| r["field"] == "fireRate").unwrap();
    assert_eq!(fire["values"], json!([750, 900]));
    let ships = ok(
        &s,
        "compare",
        json!({"keys": ["AEGS_Gladius", "ANVL_Arrow"]}),
    );
    assert!(
        ships["rows"]["rows"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["field"] == "flight.scmSpeed")
    );
    assert!(call(&s, "compare", json!({"keys": ["one"]})).0);

    let st = ok(&s, "string", json!({"key": "item_NameBEHR_LMG_FS9"}));
    assert_eq!(st["string"]["stock"], "FS-9 LMG");
    assert_eq!(st["string"]["enhanced"], "FS-9 LMG [Owned]");
    let same = ok(&s, "string", json!({"key": "item_DescBEHR_LMG_FS9"}));
    assert!(same["string"].get("enhanced").is_none());
    let found = ok(&s, "string", json!({"search": "gladius"}));
    assert_eq!(found["strings"]["total"], 1);
    assert!(call(&s, "string", json!({"key": "no_such_key"})).0);
    // PTU has no applied file: stock only.
    let ptu = ok(
        &s,
        "string",
        json!({"key": "item_NameBEHR_LMG_FS9", "channel": "PTU"}),
    );
    assert_eq!(ptu["string"]["stock"], "FS-9 LMG Mk II");
    assert!(ptu["note"].as_str().unwrap().contains("nothing applied"));

    let d = ok(&s, "diff", json!({"dataset": "items", "to": "PTU"}));
    assert_eq!(d["summary"]["items"]["changed"], 1);
    assert_eq!(d["changes"]["rows"][0]["key"], "id-fs9");
    assert_eq!(d["changes"]["rows"][0]["fields"][0]["path"], "name");
    let ds = ok(&s, "diff", json!({"dataset": "strings", "to": "PTU"}));
    assert_eq!(ds["summary"]["strings"]["changed"], 1);
    let ships = ok(
        &s,
        "diff",
        json!({"dataset": "ships", "to": "PTU", "match": "arrow"}),
    );
    assert_eq!(ships["changes"]["total"], 1);
    assert!(call(&s, "diff", json!({"dataset": "items"})).0);
    assert!(call(&s, "diff", json!({"dataset": "nonsense", "to": "PTU"})).0);
    assert!(
        call(
            &s,
            "diff",
            json!({"dataset": "items", "from_build": "0.0.0"})
        )
        .0
    );

    let status = ok(&s, "status", json!({}));
    let live = &status["channels"][0];
    assert_eq!(live["default"], true);
    let cached = live["cached"][0]["datasets"].as_array().unwrap();
    assert!(cached.contains(&json!("game-item-tags")));
    assert!(live["cached"][0]["extraction"]["game-item-tags"]["peakRssBytes"].is_number());
    assert_eq!(status["uexPresent"], true);
}

#[test]
fn bad_arguments_are_tool_errors_not_crashes() {
    let w = World::new();
    let s = w.server();
    assert!(call(&s, "search", json!({})).0);
    assert!(
        call(
            &s,
            "search",
            json!({"query": "x", "channel": "TECH-PREVIEW"})
        )
        .0
    );
    assert!(call(&s, "search", json!({"query": "x", "cursor": "abc"})).0);
    assert!(call(&s, "search", json!({"query": "x", "kind": "boat"})).0);
    assert!(call(&s, "where_found", json!({"item": "zzzzqqqq"})).0);
    // A failed extraction is an error for that call; the server keeps answering.
    let mut cfg = w.config();
    struct Failing;
    impl Extractor for Failing {
        fn extract(&self, _: &Path, d: &str, _: &Path) -> Result<Measurement, String> {
            Err(format!("cannot read {d}"))
        }
    }
    cfg.extractor = Arc::new(Failing);
    cfg.cache_dir = w.root.join("other-cache");
    let s2 = starorg_mcp::server(cfg, None);
    let (err, v) = call(&s2, "search", json!({"query": "fs9"}));
    assert!(err);
    assert!(v.as_str().unwrap().contains("cannot read"));
    assert!(!call(&s2, "status", json!({})).0);
}

#[test]
fn stdio_round_trip() {
    let w = World::new();
    let s = w.server();
    let input = [
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "t", "version": "1"}}}),
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
        json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "search", "arguments": {"query": "gladius"}}}),
    ]
    .iter()
    .map(Value::to_string)
    .collect::<Vec<_>>()
    .join("\n")
        + "\n\n";
    let mut out = Vec::new();
    let mut seen = Vec::new();
    starorg_mcp::stdio::serve(&s, input.as_bytes(), &mut out, |h| {
        seen.push(h.method.clone())
    })
    .unwrap();
    let lines: Vec<Value> = String::from_utf8(out)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(
        lines.len(),
        3,
        "one answer per request, none for the notification"
    );
    assert_eq!(lines[0]["id"], 1);
    assert_eq!(lines[1]["id"], 2);
    let text = lines[2]["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("AEGS_Gladius"));
    assert_eq!(seen, ["initialize", "tools/list", "tools/call"]);
}

mod http {
    use super::*;
    use starorg_mcp::http::{HttpServer, RequestLog, new_token};
    use std::io::{Read, Write};
    use std::net::TcpStream;

    fn send(addr: std::net::SocketAddr, raw: &str) -> (u16, String, String) {
        let mut s = TcpStream::connect(addr).unwrap();
        s.write_all(raw.as_bytes()).unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        let (head, body) = out.split_once("\r\n\r\n").unwrap_or((&out, ""));
        let status = head.split_whitespace().nth(1).unwrap().parse().unwrap();
        (status, head.to_string(), body.to_string())
    }

    fn post(
        addr: std::net::SocketAddr,
        token: Option<&str>,
        extra: &str,
        body: &str,
    ) -> (u16, String, String) {
        let auth = token
            .map(|t| format!("Authorization: Bearer {t}\r\n"))
            .unwrap_or_default();
        send(
            addr,
            &format!(
                "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\n{auth}{extra}Content-Type: application/json\r\nAccept: application/json, text/event-stream\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            ),
        )
    }

    #[test]
    fn needs_the_token_binds_loopback_and_stops() {
        let w = World::new();
        let token = new_token().unwrap();
        let log: Arc<Mutex<Vec<RequestLog>>> = Arc::default();
        let l2 = log.clone();
        let mut srv = HttpServer::start(
            w.server(),
            0,
            token.clone(),
            Some(Arc::new(move |r| l2.lock().unwrap().push(r))),
        )
        .unwrap();
        let addr = srv.addr();
        assert!(addr.ip().is_loopback(), "bound to {addr}");
        assert!(srv.url().starts_with("http://127.0.0.1:"));
        let init = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"1"}}}"#;

        // No token, a wrong token: 401, and the body never reached the server.
        let (st, head, _) = post(addr, None, "", init);
        assert_eq!(st, 401);
        assert!(head.contains("WWW-Authenticate: Bearer"));
        assert_eq!(post(addr, Some("0000"), "", init).0, 401);
        assert_eq!(post(addr, Some(&token[..63]), "", init).0, 401);

        // With it: initialize, a session id, then a tool call in that session.
        let (st, head, body) = post(addr, Some(&token), "", init);
        assert_eq!(st, 200, "{body}");
        let v: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(v["result"]["serverInfo"]["name"], "starorg-codex");
        let sid = head
            .lines()
            .find_map(|l| l.strip_prefix("Mcp-Session-Id: "))
            .unwrap()
            .to_string();
        let hdr = format!("Mcp-Session-Id: {sid}\r\nMCP-Protocol-Version: 2025-06-18\r\n");
        let (st, _, body) = post(
            addr,
            Some(&token),
            &hdr,
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"search","arguments":{"query":"fs9"}}}"#,
        );
        assert_eq!(st, 200);
        let v: Value = serde_json::from_str(&body).unwrap();
        assert!(
            v["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("behr_lmg_ballistic_01")
        );
        // A notification: 202, no body.
        assert_eq!(
            post(
                addr,
                Some(&token),
                &hdr,
                r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#
            )
            .0,
            202
        );
        // Wrong path, GET, bad version, unknown session, browser origin, not JSON.
        assert_eq!(send(addr, &format!("POST /other HTTP/1.1\r\nAuthorization: Bearer {token}\r\nContent-Length: 0\r\n\r\n")).0, 404);
        assert_eq!(
            send(
                addr,
                &format!("GET /mcp HTTP/1.1\r\nAuthorization: Bearer {token}\r\n\r\n")
            )
            .0,
            405
        );
        assert_eq!(
            post(
                addr,
                Some(&token),
                "MCP-Protocol-Version: 1999-01-01\r\n",
                init
            )
            .0,
            400
        );
        assert_eq!(
            post(addr, Some(&token), "Mcp-Session-Id: nope\r\n", init).0,
            404
        );
        assert_eq!(
            post(addr, Some(&token), "Origin: https://evil.example\r\n", init).0,
            403
        );
        assert_eq!(
            post(
                addr,
                Some(&token),
                "Origin: http://localhost:1420\r\n",
                init
            )
            .0,
            200
        );
        assert_eq!(post(addr, Some(&token), "", "{nope").0, 400);
        // Ending the session.
        assert_eq!(send(addr, &format!("DELETE /mcp HTTP/1.1\r\nAuthorization: Bearer {token}\r\nMcp-Session-Id: {sid}\r\n\r\n")).0, 200);
        assert_eq!(post(addr, Some(&token), &hdr, init).0, 404);

        // Refused before the token checked out: counted, not logged one by one.
        let entries = log.lock().unwrap().clone();
        assert!(entries.iter().all(|e| e.status != 401 && e.status != 403));
        assert_eq!(srv.refused(), 4);
        assert!(
            entries
                .iter()
                .any(|e| e.tool.as_deref() == Some("search") && e.ok)
        );

        srv.stop();
        assert!(
            TcpStream::connect(addr).is_err(),
            "still listening after stop"
        );
    }

    #[test]
    fn a_panicking_connection_frees_its_slot() {
        // The first 12 requests panic inside the connection thread (more than the 8 slots);
        // the server must still answer afterwards instead of a permanent 503.
        let w = World::new();
        let n = Arc::new(AtomicUsize::new(0));
        let n2 = n.clone();
        let token = new_token().unwrap();
        let srv = HttpServer::start(
            w.server(),
            0,
            token.clone(),
            Some(Arc::new(move |_| {
                if n2.fetch_add(1, Ordering::SeqCst) < 12 {
                    panic!("test: request hook fails");
                }
            })),
        )
        .unwrap();
        let addr = srv.addr();
        // With the token, so the request reaches the hook (a refused one is only counted).
        let raw = format!(
            "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nContent-Length: 2\r\n\r\n{{}}"
        );
        // A panicked request gets no answer (empty read); 503 = no free slot; 415 = answered.
        let status = || {
            let mut s = TcpStream::connect(addr).unwrap();
            s.write_all(raw.as_bytes()).unwrap();
            let mut out = String::new();
            let _ = s.read_to_string(&mut out);
            out.split_whitespace()
                .nth(1)
                .and_then(|c| c.parse::<u16>().ok())
        };
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            match status() {
                Some(415) => break,
                None | Some(503) => {}
                Some(other) => panic!("unexpected {other}"),
            }
            assert!(std::time::Instant::now() < deadline, "slots never freed");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(n.load(Ordering::SeqCst) > 12);
    }

    #[test]
    fn dropping_the_server_stops_it() {
        let w = World::new();
        let srv = HttpServer::start(w.server(), 0, new_token().unwrap(), None).unwrap();
        let addr = srv.addr();
        drop(srv);
        assert!(TcpStream::connect(addr).is_err());
    }
}

#[test]
fn commodities_for_the_app_read_only_cached_data_and_build_once() {
    use starorg_mcp::commodities::CommodityDataState as S;
    let w = World::new();
    let t = starorg_mcp::tools::Tools::new(starorg_mcp::store::Store::new(w.config()));
    // Nothing cached: not read, and nothing is extracted for it.
    let d = t.commodity_list(Some("LIVE"));
    assert_eq!(d.state, S::NotRead);
    assert!(d.commodities.is_empty() && d.market.loaded);
    assert_eq!(
        d.market.fetched.as_deref(),
        Some("2026-11-21T09:00:00.000Z")
    );
    assert_eq!(
        t.commodity_detail(Some("LIVE"), "Laranite").state,
        S::NotRead
    );
    assert_eq!(w.fake.runs.load(Ordering::SeqCst), 0);
    assert_eq!(t.commodity_list(None).state, S::NoChannel);
    assert!(
        t.commodity_names("LIVE").is_none(),
        "not read, not extracted"
    );
    assert_eq!(w.fake.runs.load(Ordering::SeqCst), 0);
    assert_eq!(t.commodity_list(Some("NOPE")).state, S::NoChannel);
    // "Read game data" (here: the hints, which read the same datasets) fills the cache.
    t.obtain_hints("LIVE").unwrap();
    let runs = w.fake.runs.load(Ordering::SeqCst);
    let d = t.commodity_list(Some("LIVE"));
    assert_eq!(d.state, S::Ready);
    assert!(d.build.as_deref().unwrap().starts_with("LIVE "));
    let names: Vec<&str> = d.commodities.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["Laranite", "Raw_Quantainium", "Sadaryx"]);
    let by_id = t.commodity_names("LIVE").unwrap();
    assert_eq!(by_id["aaaaaaaa-0000-4000-8000-00000000000a"], "Laranite");
    assert!(t.commodity_names("NOPE").is_none());
    assert!(d.commodities.iter().all(|c| c.group == "Other"));
    // Laranite: cargo and prices on both sides; not mined anywhere the data knows.
    let lar = t
        .commodity_detail(Some("LIVE"), "ResourceType.Laranite")
        .commodity
        .unwrap();
    assert_eq!(lar.cargo[0].class_name, "Laranite_Cargo_1SCU");
    let sells: Vec<(&str, f64)> = lar
        .market
        .sell
        .iter()
        .map(|k| (k.terminal.as_str(), k.price))
        .collect();
    assert_eq!(sells, [("Dumper's GrimHEX", 9612.0), ("Guns Ruin", 8700.0)]);
    assert_eq!(lar.market.buy[0].price, 9900.0);
    assert_eq!(lar.mined, Some(Vec::new()));
    // Sadaryx: quality and loot-area spots.
    let sad = t
        .commodity_detail(Some("LIVE"), "Sadaryx")
        .commodity
        .unwrap();
    assert_eq!(sad.quality.unwrap().steps[0].shown, 258.0);
    assert!(!sad.mined.unwrap()[0].spots.is_empty());
    let q = t
        .commodity_detail(Some("LIVE"), "ResourceType.Raw_Quantainium")
        .commodity
        .unwrap();
    assert_eq!(
        q.mined.unwrap()[0].belts[0].body.as_deref(),
        Some("Hurston")
    );
    // Unknown id: ready, but no commodity.
    let none = t.commodity_detail(Some("LIVE"), "Unobtainium");
    assert!(none.state == S::Ready && none.commodity.is_none());
    // Nothing was extracted for the screen.
    assert_eq!(w.fake.runs.load(Ordering::SeqCst), runs);
    // Without the commodity prices: the market says so, the rest stays.
    std::fs::remove_file(w.root.join("cache/uex/uex-commodity-prices.json")).unwrap();
    let gone = t
        .commodity_detail(Some("LIVE"), "Laranite")
        .commodity
        .unwrap();
    assert!(!gone.market.loaded && gone.market.sell.is_empty());
    assert!(!gone.cargo.is_empty());
    assert!(!t.commodity_list(Some("LIVE")).market.loaded);
}

/// Stamp `dataset` of `dir` as made by other extraction code (another version of the app).
fn stamp_other_code(dir: &std::path::Path, dataset: &str) {
    let p = starorg_mcp::stamps::path(dir, dataset);
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
    v["code"] = json!("0000000000000000");
    std::fs::write(&p, v.to_string()).unwrap();
}

/// The same shared-cache case on every other cached-data screen: Wikelo, Plan materials,
/// Loot (and its NPC gear), the Shops note and the Mining tab's partial line say "needs
/// reading again", not "not read yet", while the files are there.
#[test]
fn every_cached_data_screen_tells_outdated_from_not_read() {
    use starorg_mcp::loot::{LootDataState, LootView};
    use starorg_mcp::wikelo::WikeloState;
    let w = World::new();
    let fresh = || starorg_mcp::tools::Tools::new(starorg_mcp::store::Store::new(w.config()));
    let t = fresh();
    let s = starorg_mcp::server(w.config(), None);
    ok(&s, "where_found", json!({"item": "FS-9 LMG"}));
    t.warm_wikelo("LIVE").unwrap();
    t.warm_npc_gear("LIVE").unwrap();
    t.warm_shop_links("LIVE").unwrap();
    assert_eq!(t.wikelo_list(Some("LIVE")).state, WikeloState::Ready);
    assert_eq!(
        t.loot_list(Some("LIVE"), LootView::Areas).state,
        LootDataState::Ready
    );
    assert!(t.shop_directory(Some("LIVE")).ship_items);
    let store = starorg_mcp::store::Store::new(w.config());
    let dir = store.build_dir(store.channel(Some("LIVE")).unwrap());
    // Nothing refused yet: never outdated.
    assert!(!fresh().shop_directory(Some("LIVE")).items_outdated);

    for d in [
        "game-wikelo-trades",
        "game-blueprints",
        "game-loot",
        "game-ship-components",
    ] {
        stamp_other_code(&dir, d);
    }
    let t = fresh();
    assert_eq!(t.wikelo_list(Some("LIVE")).state, WikeloState::Outdated);
    assert_eq!(
        t.wikelo_detail(Some("LIVE"), "x").state,
        WikeloState::Outdated
    );
    assert_eq!(
        t.plan_materials(Some("LIVE"), &["x".into()]).state,
        WikeloState::Outdated
    );
    assert_eq!(
        t.loot_list(Some("LIVE"), LootView::Items).state,
        LootDataState::Outdated
    );
    let q = starorg_mcp::loot::DetailQuery::default();
    assert_eq!(
        t.loot_detail(Some("LIVE"), LootView::Areas, "caves/loot_caves", &q)
            .state,
        LootDataState::Outdated
    );
    let shops = t.shop_directory(Some("LIVE"));
    assert!(!shops.ship_items && shops.items_outdated);

    // Gone instead: not read, as before.
    for d in [
        "game-wikelo-trades",
        "game-blueprints",
        "game-loot",
        "game-ship-components",
    ] {
        std::fs::remove_file(starorg_mcp::stamps::file(&dir, d)).unwrap();
    }
    let t = fresh();
    assert_eq!(t.wikelo_list(Some("LIVE")).state, WikeloState::Missing);
    assert_eq!(
        t.plan_materials(Some("LIVE"), &["x".into()]).state,
        WikeloState::Missing
    );
    assert_eq!(
        t.loot_list(Some("LIVE"), LootView::Items).state,
        LootDataState::Missing
    );
    assert!(!t.shop_directory(Some("LIVE")).items_outdated);
}

/// The Mining tab's "Not read yet" line: a refused spawns dataset is outdated, not unread.
#[test]
fn mining_partial_datasets_refused_are_outdated() {
    let w = World::new();
    let fresh = || starorg_mcp::tools::Tools::new(starorg_mcp::store::Store::new(w.config()));
    fresh().obtain_hints("LIVE").unwrap();
    let store = starorg_mcp::store::Store::new(w.config());
    let dir = store.build_dir(store.channel(Some("LIVE")).unwrap());
    let ds = "game-mining-spawns";
    store
        .file_in(store.channel(Some("LIVE")).unwrap(), &dir, ds, true)
        .unwrap();
    assert!(fresh().mining_list(Some("LIVE")).spawns_read);
    assert!(!fresh().mining_list(Some("LIVE")).partial_outdated);
    stamp_other_code(&dir, ds);
    let m = fresh().mining_list(Some("LIVE"));
    assert!(
        !m.spawns_read && m.partial_outdated,
        "{:?}",
        (m.spawns_read, m.partial_outdated)
    );
}

/// Owner report 2026-12-21: the Commodities and Mining tabs asked to "Read game data" while
/// the data was cached. Every copy of the app on a computer (installed release, its
/// game-launch hook, a test build) shares one cache folder; a dataset the other one wrote
/// with other extraction code is refused here, and the screen said "not read". It says
/// "outdated" now (cached but unusable, reading again fixes it), and the activity log says
/// why, once.
#[test]
fn a_cached_dataset_this_version_cannot_use_is_outdated_not_unread() {
    use starorg_mcp::commodities::CommodityDataState as S;
    let w = World::new();
    let log = Arc::new(Mutex::new(Vec::<String>::new()));
    let fresh = || {
        let l = log.clone();
        starorg_mcp::tools::Tools::new(
            starorg_mcp::store::Store::new(w.config())
                .with_notify(Arc::new(move |m| l.lock().unwrap().push(m))),
        )
    };
    let t = fresh();
    t.obtain_hints("LIVE").unwrap();
    assert_eq!(t.commodity_list(Some("LIVE")).state, S::Ready);
    let store = starorg_mcp::store::Store::new(w.config());
    let dir = store.build_dir(store.channel(Some("LIVE")).unwrap());
    let stamp_path = starorg_mcp::stamps::path(&dir, "game-commodities");
    let ours = std::fs::read_to_string(&stamp_path).unwrap();
    assert_eq!(store.refused(&dir, "game-commodities"), None);

    // Another version of the app read it (its stamp names other code).
    let mut other: Value = serde_json::from_str(&ours).unwrap();
    other["code"] = json!("0000000000000000");
    std::fs::write(&stamp_path, other.to_string()).unwrap();
    let why = store.refused(&dir, "game-commodities").unwrap();
    assert_eq!(why, starorg_mcp::store::Refusal::OtherCode);
    assert!(why.describe("game-commodities").contains("another version"));
    let runs = w.fake.runs.load(Ordering::SeqCst);
    let t = fresh();
    log.lock().unwrap().clear();
    for _ in 0..3 {
        assert_eq!(t.commodity_list(Some("LIVE")).state, S::Outdated);
    }
    assert_eq!(
        t.commodity_detail(Some("LIVE"), "Laranite").state,
        S::Outdated
    );
    assert_eq!(t.mining_list(Some("LIVE")).state, S::Outdated);
    assert_eq!(t.mining_detail(Some("LIVE"), "Sadaryx").state, S::Outdated);
    // Nothing extracted or overwritten for a screen; said once, not on every refresh.
    assert_eq!(w.fake.runs.load(Ordering::SeqCst), runs);
    let said: Vec<String> = log
        .lock()
        .unwrap()
        .iter()
        .filter(|m| m.contains("game-commodities"))
        .cloned()
        .collect();
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(
        said[0].contains("another version of StarOrg Codex"),
        "{said:?}"
    );

    // Stamped for this version but not loadable into its types (another shape): outdated too.
    let file = starorg_mcp::stamps::file(&dir, "game-commodities");
    std::fs::write(&file, r#"{"resources": 5}"#).unwrap();
    starorg_mcp::stamps::write(&dir, "game-commodities", starorg_mcp::stamps::LOCAL, None).unwrap();
    assert_eq!(store.refused(&dir, "game-commodities"), None);
    let t = fresh();
    log.lock().unwrap().clear();
    assert_eq!(t.commodity_list(Some("LIVE")).state, S::Outdated);
    assert_eq!(t.commodity_list(Some("LIVE")).state, S::Outdated);
    let said = log.lock().unwrap().clone();
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(
        said[0].contains("cannot use its cached game-commodities"),
        "{said:?}"
    );

    // Gone: not read (nothing to explain).
    std::fs::remove_file(&file).unwrap();
    let t = fresh();
    assert_eq!(t.commodity_list(Some("LIVE")).state, S::NotRead);
    assert_eq!(t.mining_list(Some("LIVE")).state, S::NotRead);

    // Reading the game data again takes it for this version: ready.
    t.obtain_hints("LIVE").unwrap();
    assert_eq!(fresh().commodity_list(Some("LIVE")).state, S::Ready);
}

#[test]
fn mining_tab_reads_cached_data_and_adds_physics_once_read() {
    use starorg_mcp::mining::{CommodityDataState as S, Grade, Tool};
    let w = World::new();
    let t = starorg_mcp::tools::Tools::new(starorg_mcp::store::Store::new(w.config()));
    // Nothing cached: not read, and nothing is extracted for it.
    assert_eq!(t.mining_list(Some("LIVE")).state, S::NotRead);
    assert_eq!(t.mining_detail(Some("LIVE"), "Sadaryx").state, S::NotRead);
    assert_eq!(w.fake.runs.load(Ordering::SeqCst), 0);
    assert_eq!(t.mining_list(None).state, S::NoChannel);
    assert_eq!(t.mining_detail(Some("NOPE"), "x").state, S::NoChannel);
    // The Where to get datasets: places and quality, no physics or lasers yet.
    t.obtain_hints("LIVE").unwrap();
    let runs = w.fake.runs.load(Ordering::SeqCst);
    let d = t.mining_list(Some("LIVE"));
    assert_eq!(d.state, S::Ready);
    assert!(d.build.as_deref().unwrap().starts_with("LIVE "));
    let names: Vec<&str> = d.minerals.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names, ["Raw_Quantainium", "Sadaryx"]);
    assert!(!d.physics && !d.lasers_read);
    assert!(d.spawns_read && d.spots_read);
    let q = t
        .mining_detail(Some("LIVE"), "ResourceType.Raw_Quantainium")
        .mineral
        .unwrap();
    let p = &q.places[0];
    assert_eq!(p.body.as_deref(), Some("Hurston"));
    // game-bodies is not read yet: the star map size stands in for the radius.
    let b = p.body_info.as_ref().unwrap();
    assert_eq!((b.radius, b.pressure), (Some(999_000.0), None));
    assert_eq!(p.quality.override_location, None);
    assert!(p.difficulty.is_none());
    assert_eq!(p.recommendation.tool, Tool::Ship);
    assert!(
        p.recommendation
            .reason
            .contains("resistance and laser power not known")
    );
    assert_eq!(q.overrides[0].places, 0, "no Pyro place in the data");
    let sad = t.mining_detail(Some("LIVE"), "Sadaryx").mineral.unwrap();
    assert!(sad.places.is_empty() && !sad.spots.is_empty());
    assert_eq!(
        w.fake.runs.load(Ordering::SeqCst),
        runs,
        "nothing extracted"
    );
    // "Read game data" adds the physics and the lasers; the index is built again.
    t.warm_mining("LIVE").unwrap();
    let d = t.mining_list(Some("LIVE"));
    assert!(d.physics && d.lasers_read);
    assert_eq!(d.lasers[0].max, 2000.0);
    let q = t
        .mining_detail(Some("LIVE"), "quantainium_raw")
        .mineral
        .unwrap();
    let p = &q.places[0];
    assert_eq!(p.difficulty.as_ref().unwrap().grade, Grade::Hard);
    assert_eq!(p.recommendation.options[0].power, Some(2000.0));
    // ... and the bodies: Hurston's radius, gravity and air.
    let b = p.body_info.as_ref().unwrap();
    assert_eq!(
        (b.radius, b.gravity, b.pressure, b.surface_density),
        (Some(1e6), Some(9.81), Some(0.9), Some(0.9831))
    );
    assert!((p.recommendation.options[0].effective.unwrap() - 100.0).abs() < 1e-6);
    assert!(t.warm_mining("NOPE").is_err());
    let none = t.mining_detail(Some("LIVE"), "Unobtainium");
    assert!(none.state == S::Ready && none.mineral.is_none());
}

#[test]
fn sources_card_is_typed_and_exact() {
    let w = World::new();
    let t = starorg_mcp::tools::Tools::new(starorg_mcp::store::Store::new(w.config()));
    let gun = t
        .sources("LIVE", "EntityClassDefinition.behr_lmg_ballistic_01")
        .unwrap();
    let loot = gun.loot.unwrap();
    assert_eq!(loot.name, "FS-9 LMG");
    assert_eq!(loot.container_total, 1);
    assert_eq!(loot.containers[0].container, "Weapons Crate");
    assert_eq!(loot.containers[0].kind, "loot");
    assert_eq!(loot.containers[0].odds_per_box, 0.5625);
    assert!(gun.mined.is_empty());
    let buy = gun.buy.unwrap();
    assert!(buy.loaded && buy.folder.is_some());
    assert_eq!(buy.total, 2);
    assert_eq!(buy.offers[0].terminal, "Dumper's GrimHEX");
    assert_eq!(buy.offers[0].price_buy, 6900.0);
    assert_eq!(buy.offers[1].location, "Ruin Station, Terminus, Pyro");
    let ore = t.sources("LIVE", "ResourceType.Sadaryx").unwrap();
    assert!(ore.loot.is_none() && ore.buy.is_none());
    assert_eq!(ore.quality.len(), 1);
    assert_eq!(ore.quality[0].steps[0].shown, 258.0);
    assert!(gun.quality.is_empty());
    assert_eq!(
        ore.mined[0].spots[0].place.as_deref(),
        Some("Rock Cracker, Nyx")
    );
    // No fuzzy match: a near name is no item.
    let none = t.sources("LIVE", "behr_lmg_ballistic").unwrap();
    assert!(none.loot.is_none() && none.mined.is_empty());
    // Sell prices: only for a resource (or cargo holding one), best first.
    assert!(gun.sell.is_none() && none.sell.is_none());
    let lar = t
        .sources("LIVE", "ResourceType.Laranite")
        .unwrap()
        .sell
        .unwrap();
    assert!(lar.loaded);
    assert_eq!(
        (lar.resource.as_str(), lar.name.as_str()),
        ("ResourceType.Laranite", "Laranite")
    );
    let got: Vec<(&str, f64)> = lar
        .offers
        .iter()
        .map(|o| (o.terminal.as_str(), o.price_sell))
        .collect();
    assert_eq!(got, [("Dumper's GrimHEX", 9612.0), ("Guns Ruin", 8700.0)]);
    assert_eq!(lar.total, 2);
    assert_eq!(lar.offers[1].location, "Ruin Station, Terminus, Pyro");
    assert_eq!(lar.fetched.as_deref(), Some("2026-11-21T09:00:00.000Z"));
    let cargo = t
        .sources("LIVE", "EntityClassDefinition.Laranite_Cargo_1SCU")
        .unwrap();
    assert_eq!(cargo.sell.unwrap().offers.len(), 2);
    let sad = ore.sell.unwrap();
    assert_eq!(sad.offers[0].price_sell, 41.0);
    // Without the file: the section says so.
    std::fs::remove_file(w.root.join("cache/uex/uex-commodity-prices.json")).unwrap();
    let gone = t
        .sources("LIVE", "ResourceType.Laranite")
        .unwrap()
        .sell
        .unwrap();
    assert!(!gone.loaded && gone.offers.is_empty());
}

#[test]
fn obtain_hints_cover_items_and_mined_resources() {
    let w = World::new();
    let t = starorg_mcp::tools::Tools::new(starorg_mcp::store::Store::new(w.config()));
    let b = t.obtain_hints("LIVE").unwrap();
    assert!(b.warnings.is_empty(), "{:?}", b.warnings);
    let h = &b.hints;
    assert!(h.desc.is_empty(), "apply fills desc from its own GameData");
    // The gun: one container kind in the caves (loot and the fixed rack merge into one
    // place row each), shops from the UEX files, cheapest first, names only.
    let fs9 = &h.items["behr_lmg_ballistic_01"];
    assert_eq!(fs9.loot_count(), fs9.loot.len());
    assert!(
        fs9.loot.iter().all(|l| l.place.as_deref() == Some("Caves")),
        "{:?}",
        fs9.loot
    );
    assert!(fs9.loot.iter().any(|l| l.contents == "Weapons Crate"));
    assert!(
        fs9.loot
            .iter()
            .all(|l| l.odds.is_some_and(|o| o > 0.0 && o <= 1.0))
    );
    let shops: Vec<&str> = fs9.shops.iter().map(|s| s.terminal.as_str()).collect();
    assert_eq!(shops, ["Dumper's GrimHEX", "Guns Ruin"]);
    assert_eq!(fs9.shops[0].system.as_deref(), Some("Stanton"));
    assert!(fs9.mined.is_empty() && fs9.quality.is_none());
    // An item with no source has no entry; a non-lootable one neither.
    assert!(!h.items.contains_key("door_01"));
    assert!(!h.items.contains_key("behr_lmg_ballistic_01_mag"));
    // Resources by lower-case name: belts (body, system, kind) and spots, quality.
    let q = &h.items["raw_quantainium"];
    assert_eq!(q.mined[0].place, "Hurston");
    assert_eq!(q.mined[0].system.as_deref(), Some("Stanton"));
    assert_eq!(q.mined[0].kind.as_deref(), Some("ship"));
    let qh = q.quality.as_ref().unwrap();
    assert_eq!((qh.min, qh.max, qh.mean), (0.0, 1000.0, 500.0));
    assert_eq!(qh.overrides[0].place, "Pyro System");
    let s = &h.items["sadaryx"];
    assert_eq!(s.mined[0].place, "Rock Cracker, Nyx");
    assert_eq!(s.mined[0].kind.as_deref(), Some("hand"));
    assert_eq!(s.quality.as_ref().unwrap().mean, 201.0);
    // Sell lines per resource, best first, with the fetch time; the match rate.
    let lar = &h.items["laranite"];
    let sells: Vec<(&str, f64)> = lar
        .sells
        .iter()
        .map(|s| (s.terminal.as_str(), s.price))
        .collect();
    assert_eq!(sells, [("Dumper's GrimHEX", 9612.0), ("Guns Ruin", 8700.0)]);
    assert_eq!(lar.sells[0].place.as_deref(), Some("Grim HEX"));
    assert_eq!(lar.sells[0].system.as_deref(), Some("Stanton"));
    assert_eq!(lar.sells_count(), 2);
    assert_eq!(h.items["sadaryx"].sells[0].price, 41.0);
    assert!(fs9.sells.is_empty());
    assert_eq!(
        h.prices_fetched.as_deref(),
        Some("2026-11-21T09:00:00.000Z")
    );
    let m = b.sell_match.as_ref().unwrap();
    assert_eq!((m.commodities, m.matched), (3, 2));
    assert_eq!(m.unmatched, ["Unobtainium"]);
    // Kept in memory: no second extraction.
    let runs = w.fake.runs.load(Ordering::SeqCst);
    let again = t.obtain_hints("LIVE").unwrap();
    assert_eq!(again.items, b.items);
    assert_eq!(w.fake.runs.load(Ordering::SeqCst), runs);
    // Kept on disk: a new store (an app restart) reads the file, even where it could not
    // build the hints again (mining cannot be extracted, yet no warning and no extraction).
    let dir = w.root.join("cache/LIVE");
    let file = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .map(|e| {
            starorg_mcp::stamps::data_dir(&e.path()).join(format!(
                "obtain-hints.{}.json",
                starorg_mcp::stamps::hints_key()
            ))
        })
        .find(|p| p.exists())
        .expect("obtain-hints.<key>.json in the build folder's keyed folder");
    struct NoExtract;
    impl Extractor for NoExtract {
        fn extract(&self, _: &Path, d: &str, _: &Path) -> Result<Measurement, String> {
            Err(format!("{d}: no extraction expected"))
        }
    }
    let mut cfg = w.config();
    cfg.extractor = Arc::new(NoExtract);
    let restarted = starorg_mcp::tools::Tools::new(starorg_mcp::store::Store::new(cfg))
        .obtain_hints("LIVE")
        .unwrap();
    assert!(restarted.warnings.is_empty(), "{:?}", restarted.warnings);
    assert_eq!(restarted.hints, b.hints);
    assert!(file.exists());
    // A fresh price file counts at once, though the rest stays cached.
    let f = w.root.join("cache/uex/uex-commodity-prices.json");
    std::fs::write(&f, json!({"_fetched": "2026-11-22T09:00:00.000Z", "prices": [
        {"commodity_name": "Laranite", "id_terminal": 1, "terminal_name": "Guns Ruin", "price_sell": 9999}
    ]}).to_string()).unwrap();
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
    std::fs::File::options()
        .write(true)
        .open(&f)
        .unwrap()
        .set_modified(later)
        .unwrap();
    let fresh = t.obtain_hints("LIVE").unwrap();
    assert_eq!(fresh.hints.items["laranite"].sells[0].price, 9999.0);
    assert_eq!(
        fresh.hints.prices_fetched.as_deref(),
        Some("2026-11-22T09:00:00.000Z")
    );
    assert!(
        !fresh
            .hints
            .items
            .get("sadaryx")
            .is_some_and(|s| !s.sells.is_empty())
    );
    assert_eq!(w.fake.runs.load(Ordering::SeqCst), runs);
    // Without the file: no sell lines, the rest as before.
    std::fs::remove_file(&f).unwrap();
    let none = t.obtain_hints("LIVE").unwrap();
    assert!(none.hints.items.values().all(|i| i.sells.is_empty()));
    assert!(none.hints.prices_fetched.is_none() && none.sell_match.is_none());
}

/// Owner report 2026-12-22: the installed 1.11 (its launch hooks read only stored WHERE TO
/// GET hints) and a newer build sharing the cache folder each made the other's stored hints
/// "not built yet" again (one hints file, tagged with every stamp in the folder), so every
/// channel stayed stale. Two versions of the code now build their hints once each and keep
/// them while the other reads and builds its own.
#[test]
fn two_code_versions_keep_their_where_to_get_hints_built() {
    let w = World::new();
    let fresh = || starorg_mcp::tools::Tools::new(starorg_mcp::store::Store::new(w.config()));
    let versions = ["1.11", "1.12"];
    for v in versions {
        starorg_mcp::stamps::with_code_variant(v, || {
            assert!(fresh().stored_obtain_hints("LIVE").is_none(), "{v}");
            let b = fresh().obtain_hints("LIVE").unwrap();
            assert!(b.warnings.is_empty(), "{v}: {:?}", b.warnings);
        });
    }
    let runs = w.fake.runs.load(Ordering::SeqCst);
    for _ in 0..2 {
        for v in versions {
            starorg_mcp::stamps::with_code_variant(v, || {
                let t = fresh();
                let stored = t.stored_obtain_hints("LIVE");
                assert!(
                    stored.is_some(),
                    "{v}: the hooks would leave WHERE TO GET out"
                );
                assert_eq!(t.obtain_hints("LIVE").unwrap().hints, stored.unwrap().hints);
            });
        }
    }
    assert_eq!(
        w.fake.runs.load(Ordering::SeqCst),
        runs,
        "nothing extracted again"
    );
}

#[test]
fn obtain_hints_keep_what_did_not_fail() {
    // Mining spawns cannot be extracted: loot and shops stay, mining lines go, and the
    // partial answer is not kept (the next call tries again).
    struct NoMining(Arc<FakeExtractor>);
    impl Extractor for NoMining {
        fn extract(&self, p4k: &Path, d: &str, out: &Path) -> Result<Measurement, String> {
            if d == "game-mining-spawns" {
                return Err("Extracting game-mining-spawns may need about 1.4 GB".into());
            }
            self.0.extract(p4k, d, out)
        }
    }
    let w = World::new();
    let mut cfg = w.config();
    cfg.extractor = Arc::new(NoMining(w.fake.clone()));
    let t = starorg_mcp::tools::Tools::new(starorg_mcp::store::Store::new(cfg));
    let b = t.obtain_hints("LIVE").unwrap();
    assert_eq!(b.warnings.len(), 1, "{:?}", b.warnings);
    assert!(b.warnings[0].starts_with("mining and quality lines left out"));
    assert!(b.hints.items.contains_key("behr_lmg_ballistic_01"));
    assert!(!b.hints.items.contains_key("raw_quantainium"));
    // Only the cache: a dataset never extracted is a warning, not an extraction.
    let w2 = World::new();
    let t2 = starorg_mcp::tools::Tools::new(starorg_mcp::store::Store::new(w2.config()));
    let c = t2.obtain_hints_with("LIVE", false).unwrap();
    assert_eq!(w2.fake.runs.load(Ordering::SeqCst), 0);
    assert!(c.hints.items.is_empty());
    assert_eq!(c.warnings.len(), 2, "{:?}", c.warnings);
    // An unknown channel is an error.
    assert!(t.obtain_hints("NOPE").is_err());
}

/// The NPC loadouts are read by "Read game data" (and an apply); a build that only reads the
/// cache may not have them: hints built without them
/// are complete (a note, not a warning), so they are stored and the background job does
/// not build them again after every game exit; once the loadouts appear they are built
/// again with the carried-by lines.
#[test]
fn obtain_hints_without_npc_loadouts_are_kept_and_rebuilt_when_they_appear() {
    use std::sync::atomic::AtomicBool;
    struct NoGear(Arc<FakeExtractor>, Arc<AtomicBool>);
    impl Extractor for NoGear {
        fn extract(&self, p4k: &Path, d: &str, out: &Path) -> Result<Measurement, String> {
            if d == "game-npc-loadouts" && !self.1.load(Ordering::SeqCst) {
                return Err("not this time".into());
            }
            self.0.extract(p4k, d, out)
        }
    }
    let w = World::new();
    let allow = Arc::new(AtomicBool::new(false));
    let cfg = || {
        let mut c = w.config();
        c.extractor = Arc::new(NoGear(w.fake.clone(), allow.clone()));
        c
    };
    let t = starorg_mcp::tools::Tools::new(starorg_mcp::store::Store::new(cfg()));
    let b = t.obtain_hints("LIVE").unwrap();
    assert!(b.warnings.is_empty(), "{:?}", b.warnings);
    assert_eq!(b.notes.len(), 1, "{:?}", b.notes);
    assert!(b.notes[0].starts_with("carried-by lines left out"));
    assert!(b.hints.items.values().all(|o| o.carried.is_empty()));
    // Stored: a restart reads it, nothing is built again.
    assert!(t.stored_obtain_hints("LIVE").is_some());
    let fresh = starorg_mcp::tools::Tools::new(starorg_mcp::store::Store::new(cfg()));
    let runs = w.fake.runs.load(Ordering::SeqCst);
    assert_eq!(
        fresh.obtain_hints_with("LIVE", false).unwrap().notes.len(),
        1
    );
    assert_eq!(w.fake.runs.load(Ordering::SeqCst), runs);
    // "Read game data" reads the loadouts: the same tools build the hints again, now with
    // the carried-by lines, and drop the note.
    allow.store(true, Ordering::SeqCst);
    t.warm_npc_gear("LIVE").unwrap();
    let again = t.obtain_hints_with("LIVE", false).unwrap();
    assert!(again.notes.is_empty(), "{:?}", again.notes);
    assert!(again.warnings.is_empty(), "{:?}", again.warnings);
    assert!(
        again.hints.items.values().any(|o| !o.carried.is_empty()),
        "no carried line"
    );
    // A line alone makes a block only over the item's bar (an item of no known type: 25%);
    // a town NPC's hat has no line, so no entry at all.
    let items = &again.hints.items;
    assert!(items.values().all(|o| !o.is_empty()));
    assert!(items.contains_key("zz_thick_coat"));
    assert!(!items.contains_key("zz_thin_shirt"));
    assert!(!items.contains_key("zz_town_hat"));
    // A restart reads the new answer from disk.
    assert!(fresh.stored_obtain_hints("LIVE").unwrap().notes.is_empty());
}

/// Item facts (spec item-text-data): an apply extracts what its switches ask for and no more,
/// a preview reads only the cache, and the launch hooks leave what is not cached for later.
#[test]
fn item_facts_extract_only_what_is_asked_for() {
    use starorg_core::apply::OBTAIN_LATER;
    use starorg_core::model::FactsWanted;
    use starorg_mcp::hints::ToolsObtain;
    let w = World::new();
    let tools = || {
        let store = starorg_mcp::store::Store::new(w.config());
        Arc::new(starorg_mcp::tools::Tools::new(store))
    };
    let want = FactsWanted {
        paint_ships: true,
        law: true,
        ..Default::default()
    };
    let hooks = ToolsObtain::provider_stored(tools());
    assert!(!hooks.0.facts_ready("LIVE", want));
    let (f, left) = hooks.0.facts("LIVE", want);
    assert!(f.is_empty());
    assert_eq!(left.len(), 2, "{left:?}");
    assert!(left.iter().all(|l| l.contains(OBTAIN_LATER)), "{left:?}");
    let (f, left) = ToolsObtain::provider(tools(), false).0.facts("LIVE", want);
    assert!(f.is_empty() && left.len() == 2, "{left:?}");
    assert!(left[0].starts_with("paint ships left out: "), "{left:?}");
    assert_eq!(w.fake.runs.load(Ordering::SeqCst), 0);

    let apply = ToolsObtain::provider(tools(), true);
    let (f, left) = apply.0.facts("LIVE", want);
    assert!(left.is_empty(), "{left:?}");
    assert_eq!(f.paint_ships["paint_zz_red"], ["Zz Alpha"]);
    assert_eq!(f.law["zzweed"].illegal_in, ["Zz Corporation"]);
    let sap = vec![(0.125, vec!["Zz Corporation".to_string()])];
    assert_eq!(f.law["zzdust"].limits, sap);
    assert!(f.consumables.is_empty() && f.storage.is_empty());
    assert_eq!(w.fake.runs.load(Ordering::SeqCst), 2);

    // Cached now, also for the hooks; a kind asked for since is still left.
    let hooks = ToolsObtain::provider_stored(tools());
    assert!(hooks.0.facts_ready("LIVE", want));
    assert_eq!(hooks.0.facts("LIVE", want), (f, Vec::new()));
    let more = FactsWanted {
        consumables: true,
        ..want
    };
    assert!(!hooks.0.facts_ready("LIVE", more));

    // Out of time before it starts: nothing is extracted, and it is left for later.
    let past = std::time::Instant::now();
    let late = ToolsObtain::provider_until(tools(), true, Some(past));
    let (_, left) = late.0.facts("LIVE", more);
    assert!(left.iter().all(|l| l.contains(OBTAIN_LATER)), "{left:?}");
    assert_eq!(w.fake.runs.load(Ordering::SeqCst), 2);
}

/// The launch hooks' budget: one deadline for every dataset of the obtain hints, not one
/// timeout each. The "worker" sleeps far longer than the deadline; it is killed at the
/// deadline, no other dataset starts after it, nothing half-written is left, and the
/// partial answer is built again next time.
#[cfg(unix)]
#[test]
fn obtain_hints_share_one_deadline_and_stop_a_slow_worker() {
    use starorg_mcp::worker::ProcessExtractor;
    use std::time::{Duration, Instant};
    let w = World::new();
    let bin = w.root.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let exe = bin.join("slow-worker");
    std::fs::write(
        &exe,
        "#!/bin/sh\ncase \"$1\" in mcp-extract-worker) exec sleep 60;; esac\nexit 0\n",
    )
    .unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    // Another test's fork can briefly hold the new file open (ETXTBSY): run it once first.
    let mut tries = 0;
    while std::process::Command::new(&exe).status().is_err() && tries < 50 {
        tries += 1;
        std::thread::sleep(Duration::from_millis(20));
    }
    let budget = Duration::from_millis(1500);
    let deadline = Instant::now() + budget;
    let mut cfg = w.config();
    cfg.extractor = Arc::new(ProcessExtractor::new(exe).with_deadline(deadline));
    let t = starorg_mcp::tools::Tools::new(starorg_mcp::store::Store::new(cfg));
    let started = Instant::now();
    let b = t.obtain_hints_until("LIVE", true, Some(deadline)).unwrap();
    let took = started.elapsed();
    // Five datasets at 1.5 s each would be 7.5 s; one shared deadline is 1.5 s.
    assert!(
        took < budget + Duration::from_millis(1500),
        "took {took:?}, warnings {:?}",
        b.warnings
    );
    assert!(b.hints.items.is_empty());
    assert!(!b.warnings.is_empty());
    assert!(
        b.warnings
            .iter()
            .any(|w| w.contains("left for the next run")),
        "{:?}",
        b.warnings
    );
    // No dataset, no temp file, no stored partial answer.
    for d in walk(&w.root.join("cache")) {
        let name = d.file_name().unwrap().to_string_lossy().into_owned();
        assert!(
            !name.starts_with("game-")
                && !name.contains(".tmp")
                && !name.starts_with("obtain-hints"),
            "{} left behind",
            d.display()
        );
    }
    // After the deadline nothing starts at all.
    let started = Instant::now();
    assert!(t.obtain_hints_until("LIVE", true, Some(deadline)).is_err());
    assert!(started.elapsed() < Duration::from_millis(500));
}

/// Every file below `dir`.
fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            out.extend(walk(&p));
        } else {
            out.push(p);
        }
    }
    out
}

/// UEX answers for `starorg_net::uex::fetch_market`: Dumper's renamed, Laranite repriced.
struct FakeUex;

impl starorg_net::uex::UexTransport for FakeUex {
    fn get(
        &self,
        endpoint: &str,
        _token: Option<&str>,
    ) -> Result<starorg_net::uex::Answer, starorg_net::uex::UexError> {
        let data = match endpoint {
            "terminals" => json!([
                {"id": 1, "nickname": "Guns Ruin", "displayname": "Ruin Station", "orbit_name": "Terminus", "star_system_name": "Pyro", "is_available": 1, "is_available_live": 1},
                {"id": 2, "nickname": "Dumper's Depot", "displayname": "Grim HEX", "moon_name": "Yela", "orbit_name": "Crusader", "star_system_name": "Stanton", "is_available": 1, "is_available_live": 1}
            ]),
            "items_prices_all" => json!([
                {"item_name": "FS-9 LMG", "item_uuid": "id-fs9", "id_terminal": 2, "terminal_name": "Dumper's Depot", "price_buy": 6500, "date_modified": 1794268800}
            ]),
            "commodities_prices_all" => json!([
                {"commodity_name": "Laranite", "id_terminal": 2, "terminal_name": "Dumper's Depot", "price_sell": 12000, "date_modified": 1794268800}
            ]),
            other => panic!("unexpected endpoint {other}"),
        };
        Ok(starorg_net::uex::Answer {
            status: 200,
            body: serde_json::to_vec(&json!({"status": "ok", "data": data})).unwrap(),
        })
    }
}

#[test]
fn a_fetch_while_the_tools_run_refreshes_every_uex_answer() {
    let w = World::new();
    let t = starorg_mcp::tools::Tools::new(starorg_mcp::store::Store::new(w.config()));
    let gun = "EntityClassDefinition.behr_lmg_ballistic_01";
    let before = t.sources("LIVE", gun).unwrap().buy.unwrap();
    assert_eq!(before.offers[0].terminal, "Dumper's GrimHEX");
    let h = t.obtain_hints("LIVE").unwrap();
    assert_eq!(
        h.hints.items["behr_lmg_ballistic_01"].shops[0].terminal,
        "Dumper's GrimHEX"
    );
    let shop_names = |t: &starorg_mcp::tools::Tools| -> Vec<String> {
        t.shop_directory(Some("LIVE"))
            .systems
            .iter()
            .flat_map(|s| &s.locations)
            .flat_map(|l| &l.shops)
            .map(|s| s.name.clone())
            .collect()
    };
    assert!(shop_names(&t).contains(&"Dumper's GrimHEX".to_string()));
    let runs = w.fake.runs.load(Ordering::SeqCst);
    // "Fetch now" with the app's own code, then a newer modified time (a coarse clock may
    // give the old second).
    let uex = w.root.join("cache/uex");
    starorg_net::uex::fetch_market(&FakeUex, &uex, None).unwrap();
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
    for f in starorg_net::uex::FILES {
        std::fs::File::options()
            .write(true)
            .open(uex.join(f))
            .unwrap()
            .set_modified(later)
            .unwrap();
    }
    // Same Tools: the card, the shop tool and the in-game hints all see the new names.
    let buy = t.sources("LIVE", gun).unwrap().buy.unwrap();
    assert_eq!(buy.total, 1);
    assert_eq!(buy.offers[0].terminal, "Dumper's Depot");
    assert_eq!(buy.offers[0].price_buy, 6500.0);
    let lar = t
        .sources("LIVE", "ResourceType.Laranite")
        .unwrap()
        .sell
        .unwrap();
    assert_eq!(lar.offers[0].terminal, "Dumper's Depot");
    let h = t.obtain_hints("LIVE").unwrap();
    let fs9 = &h.hints.items["behr_lmg_ballistic_01"];
    let shops: Vec<&str> = fs9.shops.iter().map(|s| s.terminal.as_str()).collect();
    assert_eq!(shops, ["Dumper's Depot"]);
    assert_eq!(h.hints.items["laranite"].sells[0].price, 12000.0);
    let args = json!({"item": "FS-9 LMG"});
    let found = t.call("where_to_buy", args.as_object().unwrap()).unwrap();
    assert!(found.to_string().contains("Dumper's Depot"), "{found}");
    // The Shops screen's index follows the same stamp.
    let names = shop_names(&t);
    assert!(names.contains(&"Dumper's Depot".to_string()), "{names:?}");
    assert!(
        !names.contains(&"Dumper's GrimHEX".to_string()),
        "{names:?}"
    );
    let items = t.shop_items(Some("LIVE"), 2);
    assert_eq!(items.shop.unwrap().name, "Dumper's Depot");
    // Nothing extracted again: only the UEX-derived values were rebuilt.
    assert_eq!(w.fake.runs.load(Ordering::SeqCst), runs);
}

/// The generic dataset tools: every dataset with its collections (only what is cached is
/// opened), a search by names, and a record or a page of a collection.
#[test]
fn generic_dataset_tools() {
    let w = World::new();
    let s = w.server();
    // First use reads the dataset (extracted here by the fake).
    let found = ok(
        &s,
        "dataset_search",
        json!({"dataset": "ships", "query": "gladius"}),
    );
    assert_eq!(found["matches"]["total"], 1, "{found}");
    let m = &found["matches"]["rows"][0];
    assert_eq!(
        (m["collection"].as_str(), m["name"].as_str()),
        (Some("vehicles"), Some("Aegis Gladius"))
    );
    let key = m["key"].as_str().unwrap().to_string();
    let r = ok(
        &s,
        "dataset_read",
        json!({"dataset": "ships", "collection": "vehicles", "key": key}),
    );
    assert_eq!(r["record"]["role"], "Light Fighter");
    let page = ok(
        &s,
        "dataset_read",
        json!({"dataset": "ships", "collection": "vehicles", "limit": 1}),
    );
    assert_eq!(page["records"]["total"], 4);
    assert!(page["records"]["nextCursor"].is_string());
    // Any text field with `everywhere`: the role is not a name.
    let none = ok(
        &s,
        "dataset_search",
        json!({"dataset": "ships", "query": "light fighter"}),
    );
    assert_eq!(none["matches"]["total"], 0);
    let all = ok(
        &s,
        "dataset_search",
        json!({"dataset": "ships", "query": "light fighter", "everywhere": true}),
    );
    assert_eq!(all["matches"]["total"], 2);
    let list = ok(&s, "datasets", json!({}));
    let ships = list["datasets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["dataset"] == "ships")
        .unwrap();
    assert_eq!(ships["cached"], true);
    assert_eq!(ships["collections"][0]["name"], "vehicles");
    let (err, v) = call(
        &s,
        "dataset_read",
        json!({"dataset": "ships", "collection": "nope"}),
    );
    assert!(err && v.as_str().unwrap().contains("vehicles"), "{v}");
    // Offline: no published builds.
    let (err, v) = call(&s, "builds", json!({}));
    assert!(err && v.as_str().unwrap().contains("--online"), "{v}");
}

struct FakePublished;
impl starorg_mcp::online::Published for FakePublished {
    fn builds(&self) -> Result<Vec<starorg_mcp::online::PublishedBuild>, String> {
        let b = |build: &str, ch: &str| starorg_mcp::online::PublishedBuild {
            build: build.into(),
            channel: Some(ch.into()),
            title: format!("{ch} ({build})"),
            published: None,
        };
        Ok(vec![b("4.10.201.48085", "LIVE"), b("4.10.199.1", "LIVE")])
    }
}

/// Two published builds whose ships differ (Arrow faster in the newer one).
struct FakeDumps;
impl starorg_mcp::prebuilt::Prebuilt for FakeDumps {
    fn enabled(&self) -> bool {
        true
    }
    fn fetch(
        &self,
        _: &str,
        build: &str,
        dataset: &str,
    ) -> Result<starorg_mcp::prebuilt::Fetched, String> {
        if dataset != "game-ships" {
            return Err("not in this fake".into());
        }
        let speed = if build == "4.10.201.48085" { 250 } else { 230 };
        let doc = json!({"_build": build, "_schema": "game-ships@1", "vehicles": [
            {"name": "Anvil Arrow", "recordName": "EntityClassDefinition.ANVL_Arrow", "flight": {"scmSpeed": speed}}
        ], "byManufacturer": {}, "byRole": {}, "summary": {}});
        Ok(starorg_mcp::prebuilt::Fetched {
            tag: build.into(),
            revision: "r1-abc".into(),
            tag_ref: "ref".into(),
            bytes: doc.to_string().into_bytes(),
        })
    }
}

/// With --online: the builds tool lists the published builds, and diff compares two of them
/// (downloaded as published), whatever this machine has cached.
#[test]
fn builds_and_a_diff_between_published_builds() {
    let w = World::new();
    let mut cfg = w.config();
    cfg.published = Some(std::sync::Arc::new(FakePublished));
    cfg.prebuilt = Some(std::sync::Arc::new(FakeDumps));
    let s = starorg_mcp::server(cfg, None);
    let b = ok(&s, "builds", json!({}));
    assert_eq!(b["builds"]["total"], 2);
    assert_eq!(b["builds"]["rows"][0]["build"], "4.10.201.48085");
    let d = ok(
        &s,
        "diff",
        json!({"dataset": "ships", "from_build": "4.10.199.1", "to_build": "4.10.201.48085"}),
    );
    assert_eq!(d["from"], "LIVE 4.10.199.1 (published)");
    assert_eq!(d["to"], "LIVE 4.10.201.48085 (published)");
    assert_eq!(d["summary"]["vehicles"]["changed"], 1, "{d}");
    let (err, v) = call(
        &s,
        "diff",
        json!({"dataset": "ships", "from_build": "4.10.199.1", "to_build": "9.9.9.9"}),
    );
    assert!(
        err && v.as_str().unwrap().contains("not a published build"),
        "{v}"
    );
}

/// LIVE's ships as `game-ships@1` reads them (no stamp, boost from the switched-off block),
/// PTU's as `@2` would: the same game values plus the corrected boost fields, and with
/// `scm_changed` one real change (the Gladius faster).
struct SchemaSides {
    scm_changed: bool,
}
impl Extractor for SchemaSides {
    fn extract(&self, p4k: &Path, dataset: &str, out: &Path) -> Result<Measurement, String> {
        if dataset != "game-ships" {
            return Err("not in this fake".into());
        }
        let ptu = std::fs::read_to_string(p4k).unwrap() == "PTU";
        let ship = |name: &str, rec: &str, scm: u32, mult: f64, cap: u32| {
            let mut f =
                json!({"scmSpeed": scm, "boostSpeedForward": 520, "boostCapacitor": {"max": cap}});
            if ptu {
                f["boost"] = json!({"angVelocityMultiplier": {"x": mult, "y": mult, "z": mult}});
                f["boostModel"] = json!("legacy");
                f["boostNew"] = json!({"angVelocityMultiplier": {"x": 1.15, "y": 1.0, "z": 1.15}});
                f["newModel"] = json!({"positiveLinearTimeToFullSpeed": {"x": 1.85}});
            } else {
                f["positiveLinearTimeToFullSpeed"] = json!({"x": 1.85});
            }
            json!({"name": name, "recordName": rec, "flight": f})
        };
        let gladius_scm = if ptu && self.scm_changed { 230 } else { 200 };
        let (gm, cap) = if ptu { (1.2, 2800) } else { (1.0, 20) };
        let mut v = json!({"_build": "x", "vehicles": [
            ship("Gladius", "EntityClassDefinition.AEGS_Gladius", gladius_scm, gm, cap),
            ship("Cutlass Black", "EntityClassDefinition.DRAK_Cutlass_Black", 220, gm, cap),
        ], "byManufacturer": {}, "byRole": {}, "summary": {}});
        if ptu {
            v["_schema"] = json!("game-ships@2");
            v["rules"] = json!({"flightModel": {"enableNewModel": false}});
        }
        let text = v.to_string();
        std::fs::write(out.join("game-ships.json"), &text).map_err(|e| e.to_string())?;
        Ok(Measurement {
            dataset: dataset.into(),
            seconds: 0.01,
            peak_rss_bytes: None,
            bytes: text.len() as u64,
            warnings: 0,
            sha256: None,
        })
    }
}

/// Test 8 (MCP): `@1` against `@2` where only the corrected paths differ is no change, with
/// the correction named; a ship with a real `scmSpeed` change is listed with that alone.
#[test]
fn a_schema_correction_is_not_a_game_change_in_diff() {
    let w = World::new();
    let run = |scm_changed: bool| {
        let mut cfg = w.config();
        cfg.cache_dir = w.root.join(format!("cache-{scm_changed}"));
        cfg.extractor = std::sync::Arc::new(SchemaSides { scm_changed });
        let s = starorg_mcp::server(cfg, None);
        ok(&s, "diff", json!({"dataset": "ships", "to": "PTU"}))
    };
    let note = starorg_core::schema_corrections::SCHEMA_CORRECTIONS[0].note(2);
    let d = run(false);
    assert!(d["summary"].as_object().unwrap().is_empty(), "{d}");
    assert_eq!(d["changes"]["total"], 0, "{d}");
    assert_eq!(d["notes"][0], note, "{d}");
    assert_eq!(d["corrected"].as_array().unwrap().len(), 2, "{d}");
    // A real change besides: listed, with only that field.
    let d = run(true);
    assert_eq!(d["summary"]["vehicles"]["changed"], 1, "{d}");
    let rows = d["changes"]["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 1, "{d}");
    assert_eq!(rows[0]["name"], "Gladius");
    assert_eq!(
        rows[0]["fields"],
        json!([{"path": "flight.scmSpeed", "from": 200, "to": 230}])
    );
    assert_eq!(
        d["notes"][0],
        starorg_core::schema_corrections::SCHEMA_CORRECTIONS[0].note(1),
        "{d}"
    );
}

/// The fixtures written as the real worker writes them (`to_js_json`, which the store stamps
/// with `_schema`), or with `unstamped` behind a leading line break (the same values in a
/// layout the store leaves alone: the answers before the stamp existed).
struct Written {
    unstamped: bool,
}
impl Extractor for Written {
    fn extract(&self, p4k: &Path, dataset: &str, out: &Path) -> Result<Measurement, String> {
        let ptu = std::fs::read_to_string(p4k).unwrap() == "PTU";
        let v = datasets(ptu)
            .remove(dataset)
            .ok_or_else(|| format!("no fixture for {dataset}"))?;
        let mut text = starorg_gamedata::output::to_js_json(&v);
        if self.unstamped {
            text.insert(0, '\n');
        }
        std::fs::write(out.join(format!("{dataset}.json")), &text).map_err(|e| e.to_string())?;
        Ok(Measurement {
            dataset: dataset.into(),
            seconds: 0.01,
            peak_rss_bytes: None,
            bytes: text.len() as u64,
            warnings: 0,
            sha256: None,
        })
    }
}

/// Before and after the `_schema` stamp: the files differ by that line, the answers not at all
/// (ship stats, compare, item incl. `crafted`, where_to_buy shops and a vehicle's sellers).
#[test]
fn answers_are_byte_identical_with_and_without_the_schema_stamp() {
    let w = World::new();
    let calls: Vec<(&str, Value)> = vec![
        ("item", json!({"key": "AEGS_Gladius"})),
        ("item", json!({"key": "behr_lmg_ballistic_01"})),
        ("item", json!({"key": "Zz Test Rifle"})),
        ("item", json!({"key": "5SA 'Rhada'"})),
        ("compare", json!({"keys": ["AEGS_Gladius", "ANVL_Arrow"]})),
        (
            "compare",
            json!({"keys": ["AEGS_Gladius", "ANVL_Arrow"], "all": true}),
        ),
        (
            "compare",
            json!({"keys": ["behr_lmg_ballistic_01", "ksar_lmg_energy_01"]}),
        ),
        ("where_to_buy", json!({"item": "M5A Cannon"})),
        ("where_to_buy", json!({"item": "FS-9 LMG"})),
        ("where_to_buy", json!({"item": "Zz Rover"})),
        ("where_to_buy", json!({"place": "grim hex"})),
        ("how_to_obtain", json!({"item": "Zz Rover Mk II"})),
        (
            "dataset_read",
            json!({"dataset": "ships", "collection": "vehicles"}),
        ),
        ("diff", json!({"dataset": "ships", "to": "PTU"})),
    ];
    let answers = |unstamped: bool| {
        let mut cfg = w.config();
        cfg.cache_dir = w.root.join(format!("cache-stamp-{unstamped}"));
        cfg.extractor = std::sync::Arc::new(Written { unstamped });
        let s = starorg_mcp::server(cfg, None);
        let out: Vec<String> = calls
            .iter()
            .map(|(tool, args)| {
                let (err, v) = call(&s, tool, args.clone());
                assert!(!err, "{tool} {args}: {v}");
                v.to_string()
            })
            .collect();
        // The ships file as cached.
        let mut ships = String::new();
        for e in walk(&w.root.join(format!("cache-stamp-{unstamped}"))) {
            let n = e.file_name().unwrap().to_string_lossy().to_string();
            if n.starts_with("game-ships.") && n.ends_with(".json") {
                ships = std::fs::read_to_string(&e).unwrap();
            }
        }
        (out, ships)
    };
    let (before, ships_before) = answers(true);
    let (after, ships_after) = answers(false);
    assert!(!ships_before.contains("\"_schema\""), "{ships_before:.200}");
    assert!(
        ships_after.contains("\n  \"_schema\": \"game-ships@1\",\n"),
        "{ships_after:.200}"
    );
    for (i, (b, a)) in before.iter().zip(&after).enumerate() {
        assert_eq!(b, a, "{} {}", calls[i].0, calls[i].1);
    }
    assert_eq!(before.len(), calls.len());
}

struct FakeUexApi;
impl starorg_mcp::online::uex::UexApi for FakeUexApi {
    fn rows(&self, endpoint: &str) -> Result<Vec<Value>, String> {
        Ok(match endpoint {
            "commodities" => vec![json!({"id": 1, "name": "Laranite", "code": "LARA"})],
            "items?id_category=87" => vec![json!({"id": 7, "name": "Test Ore"})],
            "marketplace_listings?id_item=7" => vec![
                json!({"id_item": 7, "operation": "sell", "price": "500", "unit": "unit", "is_sold_out": 0, "date_added": 1_790_000_000}),
            ],
            _ => vec![],
        })
    }
    fn has_token(&self) -> bool {
        false
    }
}

struct FakeWiki;
impl starorg_mcp::online::wiki::WikiApi for FakeWiki {
    fn get(&self, _: &str) -> Result<Value, String> {
        Ok(json!({"query": {"search": [{"title": "Gladius", "snippet": "x"}]}}))
    }
}

/// The UEX and wiki tools are listed only when the server has them (--online), and answer
/// with their source and licence.
#[test]
fn online_tools_are_listed_only_online() {
    let w = World::new();
    let list = |s: &Server| -> Vec<String> {
        let mut log = Vec::new();
        let r = s
            .handle(
                &json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}),
                &mut log,
            )
            .unwrap();
        r["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap().to_string())
            .collect()
    };
    let offline = w.server();
    assert!(
        !list(&offline)
            .iter()
            .any(|n| n.starts_with("uex_") || n.starts_with("wiki_"))
    );
    // Not listed offline: the protocol refuses it as an unknown tool.
    let mut log = Vec::new();
    let r = offline
        .handle(
            &json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": "uex_commodities", "arguments": {}}}),
            &mut log,
        )
        .unwrap();
    assert!(
        r["error"]["message"]
            .as_str()
            .unwrap()
            .contains("unknown tool"),
        "{r}"
    );
    let mut cfg = w.config();
    cfg.uex_api = Some(std::sync::Arc::new(FakeUexApi));
    cfg.wiki_api = Some(std::sync::Arc::new(FakeWiki));
    let s = starorg_mcp::server(cfg, None);
    let names = list(&s);
    assert_eq!(names.iter().filter(|n| n.starts_with("uex_")).count(), 7);
    assert_eq!(names.iter().filter(|n| n.starts_with("wiki_")).count(), 4);
    let c = ok(&s, "uex_commodities", json!({}));
    assert_eq!(c["commodities"]["rows"][0]["name"], "Laranite");
    assert!(c["source"].as_str().unwrap().contains("UEX"));
    let r = ok(&s, "wiki_search", json!({"query": "gladius"}));
    assert_eq!(r["results"][0]["title"], "Gladius");
    assert!(r["licence"].as_str().unwrap().contains("CC BY-SA"));
}

/// Set the modified time of every file under `dir` to `secs` ago.
fn age_files(dir: &Path, secs: u64) {
    let t = std::time::SystemTime::now() - std::time::Duration::from_secs(secs);
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            age_files(&p, secs);
        } else {
            std::fs::File::options()
                .write(true)
                .open(&p)
                .unwrap()
                .set_modified(t)
                .unwrap();
        }
    }
}

/// Review of the per-version cache: a version whose launch hooks read only its stored hints
/// for 8 days keeps them when another version then runs and tidies (its datasets were in
/// use, not idle).
#[test]
fn a_version_that_only_reads_its_stored_hints_keeps_them_past_a_week() {
    let w = World::new();
    let fresh = || starorg_mcp::tools::Tools::new(starorg_mcp::store::Store::new(w.config()));
    let v = |n: &str, f: &dyn Fn()| starorg_mcp::stamps::with_code_variant(n, f);
    v("installed", &|| {
        assert!(fresh().obtain_hints("LIVE").unwrap().warnings.is_empty());
        assert!(fresh().stored_obtain_hints("LIVE").is_some());
    });
    age_files(&w.root.join("cache/LIVE"), 8 * 24 * 3600);
    // The hook runs: it reads the stored hints only.
    v("installed", &|| {
        assert!(fresh().stored_obtain_hints("LIVE").is_some(), "hook");
    });
    v("dev", &|| {
        assert!(fresh().obtain_hints("LIVE").unwrap().warnings.is_empty());
    });
    v("installed", &|| {
        assert!(
            fresh().stored_obtain_hints("LIVE").is_some(),
            "the installed version's hooks would leave WHERE TO GET out again"
        );
    });
}

/// Review of the per-version cache: three dev builds in a row while the installed version is
/// idle for 2 hours leave the installed version's hints alone (a copy used within the week
/// is never evicted by count).
#[test]
fn three_dev_builds_in_a_row_leave_an_idle_installed_version_alone() {
    let w = World::new();
    let fresh = || starorg_mcp::tools::Tools::new(starorg_mcp::store::Store::new(w.config()));
    let v = |n: &str, f: &dyn Fn()| starorg_mcp::stamps::with_code_variant(n, f);
    v("installed", &|| {
        assert!(fresh().obtain_hints("LIVE").unwrap().warnings.is_empty());
    });
    age_files(&w.root.join("cache/LIVE"), 2 * 3600);
    for d in ["dev1", "dev2", "dev3"] {
        v(d, &|| {
            assert!(fresh().obtain_hints("LIVE").unwrap().warnings.is_empty());
        });
    }
    v("installed", &|| {
        assert!(
            fresh().stored_obtain_hints("LIVE").is_some(),
            "installed hints gone after three dev builds, 2 h idle"
        );
    });
}

/// Harvestables: where_found, how_to_obtain and where_mined join the spawn tables, the
/// planet files and the resource library, with body names.
#[test]
fn harvestables_are_found_where_they_grow() {
    let w = World::new();
    let s = w.server();
    // In a spawn table only.
    let f = ok(&s, "where_found", json!({"item": "Zz Bogleaf"}));
    let h = &f["results"][0]["harvested"];
    assert_eq!(h.as_array().unwrap().len(), 1, "{f}");
    assert_eq!(h[0]["body"], "Zeta Prime");
    assert_eq!(h[0]["system"], "Zeta");
    assert_eq!(h[0]["from"], "spawn table");
    assert_eq!(h[0]["spawnShare"], 7.5);
    assert_eq!(
        (h[0]["patch"][0].as_f64(), h[0]["patch"][1].as_f64()),
        (Some(2.0), Some(4.0))
    );
    // In a planet file and the library: one row. Asked by a name its commodity boxes share,
    // the harvestable is answered too.
    let f = ok(&s, "where_found", json!({"item": "Zz Mirecap"}));
    let r = f["results"].as_array().unwrap();
    assert_eq!(r.len(), 4, "the plant and three boxes: {f}");
    assert_eq!(
        r[0]["item"]["key"], "Harvestable_ZzMirecap",
        "the plant comes first"
    );
    let plant = r
        .iter()
        .find(|x| x["item"]["key"] == "Harvestable_ZzMirecap")
        .expect("the plant is answered");
    assert!(
        r.iter()
            .filter(|x| x["item"]["key"] != "Harvestable_ZzMirecap")
            .all(|x| x.get("harvested").is_none())
    );
    let h = &plant["harvested"];
    assert_eq!(h.as_array().unwrap().len(), 1, "{f}");
    assert_eq!(h[0]["body"], "Zeta III");
    assert_eq!(h[0]["from"], "planet file");
    assert_eq!(h[0]["grounds"], json!(["Zz Marsh"]));
    // In the library only: the body name comes from game-bodies.
    let f = ok(&s, "how_to_obtain", json!({"item": "Zz Glowreed"}));
    let h = &f["results"][0]["harvested"];
    assert_eq!(h[0]["body"], "Zeta IV", "{f}");
    assert_eq!(h[0]["from"], "resource library");
    // where_mined answers a plant too.
    let m = ok(&s, "where_mined", json!({"ore": "Zz Bogleaf"}));
    assert_eq!(m["matches"], 0);
    assert_eq!(m["harvested"][0]["body"], "Zeta Prime", "{m}");
    // A hand-mined mineral points to where_mined; a weapon has no harvested key.
    let g = ok(&s, "where_found", json!({"item": "Zz Grit"}));
    assert!(g["results"][0].get("harvested").is_none());
    assert!(
        g["results"][0]["seeAlso"]
            .as_str()
            .unwrap()
            .starts_with("where_mined")
    );
    let fs9 = ok(&s, "where_found", json!({"item": "FS-9 LMG"}));
    assert!(fs9["results"][0].get("harvested").is_none());
    // An ore keeps its answer without harvested.
    let q = ok(&s, "where_mined", json!({"ore": "quantainium"}));
    assert!(q.get("harvested").is_none());
}

/// item: an FPS weapon joins game-weapons' stats with game-fps-weapons'; a craftable item
/// has `crafted` with the combined slot modifiers and the stats they change.
#[test]
fn fps_weapon_stats_and_crafted_ranges() {
    let w = World::new();
    let s = w.server();
    let it = ok(&s, "item", json!({"key": "Zz Test Rifle"}));
    let st = &it["stats"];
    assert_eq!(st["dataset"], "game-weapons");
    assert_eq!(st["collection"], "fpsWeapons");
    assert_eq!(st["record"]["dps"], 100);
    assert_eq!(st["record"]["ammo"]["capacity"], 30);
    assert_eq!(
        st["record"]["kind"], "ranged",
        "joined from game-fps-weapons"
    );
    assert_eq!(st["joined"][0]["dataset"], "game-fps-weapons");
    let c = &it["crafted"];
    assert_eq!(
        c["blueprint"]["record"],
        "CraftingBlueprintRecord.BP_ZZ_RIFLE"
    );
    let prop = |p: &str| {
        c["properties"]
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["property"] == p)
            .cloned()
            .unwrap()
    };
    let kick = prop("gpp_weapon_recoil_kick");
    assert_eq!(kick["slots"], json!(["Frame", "Stock"]));
    assert_eq!(
        (kick["q0"].as_f64(), kick["q1000"].as_f64()),
        (Some(1.5625), Some(0.5625))
    );
    let stat = |k: &str| {
        c["stats"]
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["stat"] == k)
            .cloned()
            .unwrap()
    };
    assert_eq!(
        (stat("alpha")["min"].as_f64(), stat("alpha")["max"].as_f64()),
        (Some(9.0), Some(11.0))
    );
    assert_eq!(stat("fireRate")["q1000"].as_f64(), Some(720.0));
    assert_eq!(
        (stat("dps")["min"].as_f64(), stat("dps")["max"].as_f64()),
        (Some(72.0), Some(132.0))
    );
    assert!(
        c["rules"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r.as_str().unwrap().starts_with("inferred"))
    );
    assert!(c["statsNote"].as_str().unwrap().starts_with("inferred"));
    // A weapon only game-fps-weapons holds keeps that record; no blueprint, no crafted.
    let knife = ok(&s, "item", json!({"key": "zz_knife_test_01"}));
    assert_eq!(knife["stats"]["dataset"], "game-fps-weapons");
    assert!(knife["stats"].get("joined").is_none());
    assert!(knife.get("crafted").is_none());
    // A blueprint without modifiers says so.
    let fs9 = ok(&s, "item", json!({"key": "behr_lmg_ballistic_01"}));
    assert_eq!(
        fs9["crafted"]["note"],
        "the blueprint records no quality modifiers"
    );
    // compare shares the joined stats.
    let cmp = ok(
        &s,
        "compare",
        json!({"keys": ["zz_rifle_test_01", "behr_lmg_ballistic_01"], "all": true}),
    );
    assert!(
        cmp["rows"]["rows"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["field"] == "fireRate"),
        "{cmp}"
    );
}

#[test]
fn reputation_law_refine_travel_cargo_and_rules() {
    let w = World::new();
    let s = w.server();
    // Reputation: the ladder from the ranks contracts name, rep per contract.
    let r = ok(&s, "reputation", json!({"faction": "zz hunters"}));
    let row = &r["scopes"]["rows"][0];
    assert_eq!(row["scope"], "ZzScope", "{r}");
    let ranks: Vec<&str> = row["ranks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["rank"].as_str().unwrap())
        .collect();
    assert_eq!(ranks, ["Rookie", "Veteran", "Top Hunter"]);
    assert_eq!(row["repPerContract"]["min"].as_f64(), Some(50.0));
    assert_eq!(row["repPerContract"]["max"].as_f64(), Some(400.0));

    // Law: a crime, a jurisdiction, and a place's jurisdiction through its parent.
    let l = ok(&s, "law", json!({"crime": "trespass"}));
    assert_eq!(l["crimes"]["rows"][0]["crime"], "Zz Trespassing");
    assert_eq!(l["crimes"]["rows"][0]["escalatedFineMultiplier"], 64);
    let at = ok(&s, "law", json!({"at": "zz city"}));
    assert_eq!(at["place"], "Zz City");
    assert_eq!(at["jurisdiction"]["name"], "Zz Corporation");
    assert_eq!(at["jurisdiction"]["baseFine"], 125);
    assert_eq!(at["jurisdiction"]["localCrimes"], json!(["Zz Trespassing"]));
    assert!(ok(&s, "law", json!({}))["jurisdictions"].is_array());

    // Refining: best yield first, an ore's forms.
    let f = ok(&s, "refine", json!({"ore": "zzite"}));
    assert_eq!(f["methods"][0]["method"], "Zz Slow Method");
    assert_eq!(f["ores"][0]["refined"], "Zzite");

    // Travel: 50 Gm from the city (the planet's position) to the station; a ship's drive.
    let t = ok(
        &s,
        "travel",
        json!({"from": "zz city", "to": "zz station", "ship": "AEGS_Gladius"}),
    );
    assert_eq!(t["distance"]["gm"].as_f64(), Some(50.0), "{t}");
    assert_eq!(t["from"]["positionOf"], "Zz Prime");
    assert_eq!(t["quantum"]["drive"], "Quasar");
    // 5e10 m at 1e8 m/s with 1e7 m/s2: 500 + 10 s, plus 5 s spool.
    assert_eq!(t["quantum"]["seconds"].as_f64(), Some(515.0));
    let other = ok(&s, "travel", json!({"from": "zz prime", "to": "yy prime"}));
    assert!(other.get("distance").is_none());
    assert!(other["note"].as_str().unwrap().contains("jump"));

    // Cargo: a ship, and ships by capacity.
    let c = ok(&s, "cargo", json!({"ship": "ANVL_Arrow"}));
    assert_eq!(c["cargoScu"].as_f64(), Some(6.0));
    let list = ok(&s, "cargo", json!({"min_scu": 1}));
    assert_eq!(list["ships"]["total"], 3);

    // Planet: a planet file's ground layers with rocks and pickups; a spawn table's groups.
    let p = ok(&s, "planet", json!({"body": "zeta iii"}));
    let grounds = p["grounds"].as_array().unwrap();
    assert_eq!(grounds[0]["ground"], "Zz Marsh", "{p}");
    assert_eq!(grounds[0]["pickups"][0]["pickup"], "Zz Mirecap");
    assert_eq!(grounds[1]["rocks"][0]["rock"], "Zz Stone");
    assert_eq!(grounds[1]["rocks"][0]["signature"], 1700);
    let g = ok(&s, "planet", json!({"body": "zeta prime"}));
    assert_eq!(g["spawnGroups"][0]["entries"][0]["pickup"], "Zzbogleaf");
    assert!(call(&s, "planet", json!({"body": "nowhere"})).0);
    // Voice guide: player names only, alphabetical; Roman numerals get a say-form.
    let v = ok(
        &s,
        "voice_guide",
        json!({"kinds": ["ores", "harvestables", "bodies"]}),
    );
    let ores: Vec<&str> = v["names"]["ores"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|o| o["name"].as_str())
        .collect();
    assert!(ores.contains(&"Quantainium"), "{v}");
    let plants = v["names"]["harvestables"].as_array().unwrap();
    assert!(plants.contains(&json!("Zz Bogleaf")), "{v}");
    assert!(v["names"].get("ships").is_none());
    assert!(call(&s, "voice_guide", json!({"kinds": ["spells"]})).0);
    // Rules by topic; an unknown topic names the topics.
    assert_eq!(
        ok(&s, "rules", json!({"topic": "salvage"}))["repairBeam"]["hitsPerSecond"],
        10
    );
    assert_eq!(
        ok(&s, "rules", json!({"topic": "quantum"}))["rules"]["minimumAltitudeForQuantum"],
        2000
    );
}

/// The table over every tool, and the answers that were once wrong.
#[path = "tools/hardening.rs"]
mod hardening;
#[path = "tools/recipes.rs"]
mod recipes;
#[path = "tools/sites.rs"]
mod sites;
