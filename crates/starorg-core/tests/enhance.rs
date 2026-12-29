//! Golden and targeted tests for the enhancement generators (spec 5, 6, 13).
//!
//! Fixtures are synthetic (`tests/fixtures/enhance/`, made by `make_fixtures.py`): made-up
//! records and filler prose, no CIG text. The expected strings below are written from the
//! spec's format table and examples, not copied from output.
//!
//! Regenerate the golden file with `UPDATE_GOLDEN=1 cargo test -p starorg-core --test enhance`.

use starorg_core::enhance::check::check_file_with;
use starorg_core::enhance::owned::{NoneOwned, OwnedList};
use starorg_core::enhance::profile::Profile;
use starorg_core::enhance::{Category, Generated, Reason, generate, render};
use starorg_core::ini::StockIni;
use starorg_core::model::GameData;
use std::path::Path;

fn fixture() -> (GameData, StockIni) {
    let d = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/enhance");
    let gd: GameData =
        serde_json::from_str(&std::fs::read_to_string(d.join("gamedata.json")).unwrap()).unwrap();
    let stock = StockIni::parse(std::fs::read(d.join("strings.ini")).unwrap());
    (gd, stock)
}

fn owned() -> OwnedList {
    OwnedList::from_names(["[P-S3] Filler rifle"])
}

fn run(p: &Profile) -> (Generated, StockIni) {
    let (gd, stock) = fixture();
    let g = generate(&gd, &stock, p, &owned());
    (g, stock)
}

/// Final value of `key` after rendering.
fn value(g: &Generated, stock: &StockIni, key: &str) -> Option<String> {
    let line = stock.find(key).ok()?;
    let e = g.edits.get(&line)?;
    Some(e.value(stock.value_at(line).unwrap()))
}

fn added(g: &Generated, stock: &StockIni, key: &str) -> String {
    let line = stock.find(key).unwrap();
    g.edits
        .get(&line)
        .map(|e| e.generated_part())
        .unwrap_or_default()
}

fn block(lines: &[&str]) -> String {
    format!("\\n\\n--- STATS ---\\n{}", lines.join("\\n"))
}

#[test]
fn golden_snapshot() {
    let (g, stock) = run(&Profile::default());
    let mut text = String::new();
    for e in g.edits.values() {
        text.push_str(&format!(
            "[{}] {} <- {}\n{}={}\n\n",
            e.category.name(),
            e.key,
            e.record.as_deref().unwrap_or("-"),
            e.key,
            e.value(stock.value_at(e.line).unwrap())
        ));
    }
    for a in g.added.values() {
        text.push_str(&format!(
            "[{}] {} <- {} (added, {})\n{}={}\n\n",
            a.category.name(),
            a.key,
            a.record.as_deref().unwrap_or("-"),
            a.rule,
            a.key,
            a.value
        ));
    }
    text.push_str(&serde_json::to_string_pretty(&g.coverage).unwrap());
    text.push('\n');
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/enhance/golden.txt");
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(&path, &text).unwrap();
    }
    let want = std::fs::read_to_string(&path).expect("golden file; run with UPDATE_GOLDEN=1");
    assert_eq!(
        text, want,
        "golden output changed; review and UPDATE_GOLDEN=1"
    );
}

#[test]
fn component_blocks_follow_the_spec_examples() {
    let (g, stock) = run(&Profile::default());
    assert_eq!(
        added(&g, &stock, "item_DescSHLD_ZETA_S01_Wall"),
        block(&[
            "Shield HP: 7,480  |  Regen: 1,346 HP/s",
            "Delay: 8.5s when down  |  4.2s when damaged",
            "Resist: Phys 0–25%  |  Energy 0–10%  |  Dist 0–90%",
            "Power draw: 2 PU/s",
            "Signatures: EM 500  |  IR 0",
            "Component HP: 300  |  Max distortion: 2,450",
        ])
    );
    assert_eq!(
        added(&g, &stock, "item_DescQDRV_ZETA_S01_Hop"),
        block(&[
            "Speed: 301 Mm/s  |  Spool: 8s  |  Cooldown: 16.5s",
            "Fuel: 0.0054 per Gm",
            "Accel: stage 1 6,936,600  |  stage 2 10,494,000",
            "Calibration: 1,000/s  |  Needs 5,000–10,000",
            "Power draw: 2 PU/s",
            "Signatures: EM 15,000  |  IR 0",
            "Component HP: 170  |  Max distortion: 2,600",
        ])
    );
    // Zero regen and zero damaged delay are left out; a draw below 1 keeps a decimal.
    assert_eq!(
        added(&g, &stock, "item_DescSHLD_ZETA_S02_Dome"),
        block(&[
            "Shield HP: 12,000",
            "Delay: 10s when down",
            "Power draw: 0.4 PU/s"
        ])
    );
    assert!(added(&g, &stock, "item_DescPOWR_ZETA_S01_Glow").contains("Output: 20 PU/s"));
    assert!(added(&g, &stock, "item_DescCOOL_ZETA_S01_Chill").contains("Cooling: 46 CR/s"));
    // Radar: the detection line is left out (labels not confirmed).
    let radar = added(&g, &stock, "item_DescRADR_ZETA_S01_Ear");
    assert!(radar.contains("Ping cooldown: 2.5s") && !radar.contains("Detects"));
    assert_eq!(
        added(&g, &stock, "item_DescMRCK_ZETA_S03_Quad"),
        block(&["Slots: 4× S3"])
    );
    // Common-only category with two lines; one with a single line gets nothing.
    assert_eq!(
        added(&g, &stock, "item_DescLFSP_ZETA_S01_Air"),
        block(&["Power draw: 1 PU/s", "Component HP: 100"])
    );
    assert_eq!(added(&g, &stock, "item_DescTHRS_ZETA_Main"), "");
    // Trailing `\n` and spaces of the stock prose are trimmed before the block.
    let v = value(&g, &stock, "item_DescSHLD_ZETA_S01_Wall").unwrap();
    assert!(v.contains("made-up part.\\n\\n--- STATS ---"), "{v}");
}

#[test]
fn weapon_blocks_and_reference_values() {
    let (g, stock) = run(&Profile::default());
    // Spec 13: 102.5 × 900 RPM = 1,537.5 DPS; 1,251 m/s × 3.2 s = 4,003 m.
    assert_eq!(
        added(&g, &stock, "item_DescZETA_BallisticGatling_S5"),
        block(&[
            "Damage: 102.5 Phys  |  DPS: 1,537.5",
            "Fire rate: 900 RPM  |  Mode: Auto",
            "Velocity: 1,251 m/s  |  Range: 4 km",
            "Ammo: 5,004",
            "Power draw: 0.1 PU/s",
            "Signatures: EM 36  |  IR 0",
            "Component HP: 1,650",
        ])
    );
    // Spec 5.4 example: capacitor weapon, sequence of single shots labelled Semi.
    assert_eq!(
        added(&g, &stock, "item_DescZETA_LaserCannon_S2"),
        block(&[
            "Damage: 225.4 Energy  |  DPS: 375.7",
            "Fire rate: 100 RPM  |  Mode: Semi",
            "Velocity: 1,184 m/s  |  Range: 3 km",
            "Capacitor: 90 per shot  |  Regen: 1,125/s after 1.4s",
            "Power draw: 2 PU/s",
            "Signatures: EM 41  |  IR 0",
            "Component HP: 550",
        ])
    );
    assert!(
        added(&g, &stock, "item_DescZETA_Scatter_S3")
            .contains("Damage: 49.5 ×8 Energy  |  DPS: 264")
    );
    assert!(
        added(&g, &stock, "item_DescZETA_Mixed_S1")
            .contains("Damage: 120 Phys + 30 Energy  |  DPS: 1,500")
    );
    // Tools: no damage, fire rate, velocity or ammo lines.
    let tractor = added(&g, &stock, "item_DescZETA_TractorBeam_S1");
    assert_eq!(
        tractor,
        block(&[
            "Power draw: 3 PU/s",
            "Signatures: EM 200  |  IR 0",
            "Component HP: 500"
        ])
    );
    let mining = added(&g, &stock, "item_DescZETA_MiningLaser_S1");
    assert!(
        mining
            .contains("Modifiers: Instability +35%  |  Resistance +25%  |  Optimal window +40%\\n")
    );
    assert!(!mining.contains("DPS") && !mining.contains("Velocity"));
}

#[test]
fn fps_weapon_blocks() {
    let (g, stock) = run(&Profile::default());
    assert_eq!(
        added(&g, &stock, "item_Desczeta_pistol_01"),
        block(&[
            "Damage: 60 Phys  |  DPS: 180",
            "Fire rate: 180 RPM  |  Mode: Semi",
            "Velocity: 550 m/s  |  Range: 1.1 km",
            "Full damage to 55 m  |  then -0.20 per m  |  Min: 35",
            "Magazine: 6  |  Weight: 1.3 kg",
        ])
    );
    // Spec 13: a 300/900 RPM rifle headlines at 900 RPM, never Semi.
    let rifle = added(&g, &stock, "item_Desczeta_rifle_01");
    assert!(
        rifle.contains("Fire rate: 900 RPM  |  Mode: Auto / Semi / Burst 3"),
        "{rifle}"
    );
    // No falloff line when the per-metre drop is zero.
    assert!(!added(&g, &stock, "item_Desczeta_shotgun_01").contains("Full damage"));
    assert!(
        added(&g, &stock, "item_Desczeta_smg_energy_01")
            .contains("DPS: 275 Energy\\nMode: Beam\\nRange: 25 m")
    );
    // FPS tools get no block.
    assert_eq!(added(&g, &stock, "item_Desczeta_medgun_01"), "");
}

#[test]
fn missile_blocks() {
    let (g, stock) = run(&Profile::default());
    assert_eq!(
        added(&g, &stock, "item_DescMISL_S02_IR_ZETA_Spark"),
        block(&[
            "Damage: 1,700 Phys  |  Blast radius: 3 m",
            "Tracking: Infrared  |  Lock: 1.5s",
            "Lock range: 1.8–10 km",
            "Speed: 1,250 m/s  |  Lifetime: 30s",
            "Component HP: 25",
        ])
    );
    assert!(added(&g, &stock, "item_DescMISL_S03_EM_ZETA_Bolt").starts_with(
        "\\n\\n--- STATS ---\\nDamage: 27,000 (12,500 Phys + 14,500 Energy)  |  Blast radius: 10 m\\nTracking: Electromagnetic  |  Lock: 2s\\nLock range: 50 m–15 km"
    ));
    let bomb = added(&g, &stock, "item_DescBOMB_S03_ZETA_Drop");
    assert!(
        bomb.contains("Damage: 27,000 Phys  |  Blast radius: 40 m")
            && !bomb.contains("Tracking")
            && !bomb.contains("Lock")
    );
}

#[test]
fn ship_blocks() {
    let (g, stock) = run(&Profile::default());
    assert_eq!(
        added(&g, &stock, "vehicle_DescZETA_Gladiator"),
        block(&[
            "Role: Light Fighter  |  Career: Combat  |  Crew: 1",
            "Size: 21 × 16.5 × 5.5 m",
            "SCM: 226 m/s  |  Max: 1,193 m/s",
            "Boost: 520 m/s fwd  |  268 m/s back",
            "Pitch: 71°/s  |  Yaw: 63°/s  |  Roll: 195°/s",
            "Guns: 2× S3, 1× S2  |  Missiles: 4× S3",
            "Shields: 2× S1  |  Power: 1× S1  |  Coolers: 2× S1  |  QD: 1× S1",
            "Armor HP: 3,300",
            "Damage taken: Phys 0.75x  |  Energy 0.60x  |  Dist 1.00x  |  Therm 1.00x",
            "Cargo: 12 SCU  |  H2 fuel: 28 SCU  |  QT fuel: 1.2 SCU",
        ])
    );
    // Spec 13 reference: the Prowler controller gives pitch 38, roll 110, yaw 32.
    let prowl = added(&g, &stock, "vehicle_DescZETA_Prowl");
    assert!(prowl.contains("Pitch: 38°/s  |  Yaw: 32°/s  |  Roll: 110°/s"));
    // Tractor beams are not guns.
    assert!(prowl.contains("Guns: 2× S5\\n"), "{prowl}");
    let hauler = added(&g, &stock, "vehicle_DescZETA_Hauler");
    assert!(
        hauler.contains("Guns: 8× S4\\nShields: 2× S3\\n") && hauler.contains("Cargo: 456 SCU")
    );
    // Unresolvable role is left out; size-0 items keep their size.
    let buggy = added(&g, &stock, "vehicle_DescZETA_Buggy");
    assert!(buggy.contains("Career: Combat  |  Crew: 1") && !buggy.contains("Role:"));
    assert!(buggy.contains("Shields: 1× S0"));
    assert_eq!(added(&g, &stock, "vehicle_DescZETA_Bare"), "");
    // The AI copy that shares the key is skipped: the player hull's numbers are written.
    assert!(added(&g, &stock, "vehicle_DescZETA_Scout").contains("SCM: 250 m/s"));
}

#[test]
fn name_tags() {
    let (g, stock) = run(&Profile::default());
    let v = |k| value(&g, &stock, k);
    assert_eq!(
        v("item_NameSHLD_ZETA_S01_Wall").as_deref(),
        Some("[MIL-S1-B] Filler Wall")
    );
    assert_eq!(
        v("item_NameSHLD_ZETA_S02_Dome").as_deref(),
        Some("[STH-S2-C] Filler Dome")
    );
    assert_eq!(
        v("item_NameRADR_ZETA_S01_Ear").as_deref(),
        Some("[CMP-S1-D] Filler Ear")
    );
    // No class line in the description: the element is dropped.
    assert_eq!(
        v("item_NameCOOL_ZETA_S01_Chill").as_deref(),
        Some("[S1-A] Filler Chill")
    );
    assert_eq!(
        v("item_NameMRCK_ZETA_S03_Quad").as_deref(),
        Some("[S3] Filler Quad")
    );
    assert_eq!(v("item_NameLFSP_ZETA_S01_Air"), None);
    assert_eq!(
        v("item_NameZETA_BallisticGatling_S5").as_deref(),
        Some("[P-S5] Filler BallisticGatling")
    );
    assert_eq!(
        v("item_NameZETA_LaserCannon_S2").as_deref(),
        Some("[E-S2] Filler LaserCannon")
    );
    assert_eq!(
        v("item_NameZETA_RocketPod_S1").as_deref(),
        Some("[S1] Filler RocketPod")
    );
    assert_eq!(v("item_NameZETA_TractorBeam_S1"), None);
    assert_eq!(
        v("item_NameMISL_S02_IR_ZETA_Spark").as_deref(),
        Some("[IR-S2] Filler Spark")
    );
    assert_eq!(
        v("item_NameMISL_S01_CS_ZETA_Dart").as_deref(),
        Some("[CS-S1] Filler Dart")
    );
    assert_eq!(
        v("item_NameBOMB_S03_ZETA_Drop").as_deref(),
        Some("[B-S3] Filler Drop")
    );
    // FPS weapons and ships get no tag in v1.
    assert_eq!(v("item_Namezeta_pistol_01"), None);
    assert_eq!(v("vehicle_NameZETA_Gladiator"), None);

    // Tool tags and suffix placement are profile switches.
    let mut p = Profile::default();
    p.tags.tool_size_tag = true;
    p.tags.missiles.placement = "suffix".into();
    let (g, stock) = run(&p);
    assert_eq!(
        value(&g, &stock, "item_NameZETA_TractorBeam_S1").as_deref(),
        Some("[S1] Filler TractorBeam")
    );
    assert_eq!(
        value(&g, &stock, "item_NameMISL_S02_IR_ZETA_Spark").as_deref(),
        Some("Filler Spark [IR-S2]")
    );
}

/// Spec 4.5/13: the Bengal S6 gatling reuses the APAR S4 keys; with no patch the namesake
/// rule gives both keys to APAR, so the APAR text shows APAR stats.
#[test]
fn bengal_and_apar_under_the_namesake_rule() {
    let (g, stock) = run(&Profile::default());
    let desc = added(&g, &stock, "item_DescAPAR_BallisticGatling_S4");
    assert!(
        desc.contains("DPS: 1,266") && !desc.contains("3,333"),
        "{desc}"
    );
    assert_eq!(
        value(&g, &stock, "item_NameAPAR_BallisticGatling_S4").as_deref(),
        Some("[P-S4] Filler BallisticGatling")
    );
    assert!(
        g.edits
            .values()
            .all(|e| e.record.as_deref() != Some("Bengal_BallisticGatling_S6"))
    );
}

#[test]
fn shared_keys_same_text_and_contested() {
    let (g, stock) = run(&Profile::default());
    // Two paint variants with equal stats: written once.
    assert!(added(&g, &stock, "item_DescCOOL_ZETA_S02_Frost").contains("Cooling: 60 CR/s"));
    // Two records with different stats and no namesake: left as stock, reported.
    assert_eq!(added(&g, &stock, "item_DescPOWR_ZETA_Twin"), "");
    let c = g.coverage.get(Category::Components);
    assert_eq!(c.left_for(Reason::ContendersDiffer), 1);
    assert!(
        g.coverage
            .contested
            .iter()
            .any(|x| x.key == "item_DescPOWR_ZETA_Twin"
                && x.records == ["POWR_ZETA_S02_TwinA", "POWR_ZETA_S02_TwinB"])
    );
    // A missile whose name key is not in stock gets no entry (its name is unresolved, so
    // it counts as a placeholder).
    assert_eq!(
        g.coverage
            .get(Category::MissileTags)
            .left_for(Reason::Placeholder),
        1
    );
    assert!(
        g.edits
            .values()
            .all(|e| e.record.as_deref() != Some("MISL_S01_IR_ZETA_Ghost"))
    );
}

#[test]
fn mission_titles() {
    let (g, stock) = run(&Profile::default());
    let v = |k| value(&g, &stock, k);
    // Trailing `\n` and spaces trimmed before the tags.
    assert_eq!(
        v("zeta_haul_title").as_deref(),
        Some("Filler Haul <EM4>[BP]</EM4> <EM4>[150 Rep]</EM4>")
    );
    assert_eq!(
        v("zeta_bounty_title").as_deref(),
        Some("Filler Bounty <EM4>[BP?]</EM4> <EM4>[100–300 Rep]</EM4>")
    );
    assert_eq!(
        v("zeta_patrol_title").as_deref(),
        Some("Filler Patrol <EM4>[8,000 Rep]</EM4>")
    );
    // Format keys and work-in-progress contracts are skipped.
    assert_eq!(v("zeta_format_title"), None);
    assert_eq!(v("zeta_wip_title"), None);
    assert_eq!(
        g.coverage
            .get(Category::MissionTitles)
            .left_for(Reason::FormatKey),
        1
    );
    // Plain tags when the EM option is off.
    let mut p = Profile::default();
    p.mission.title_em = false;
    p.mission.title_reputation = false;
    let (g, stock) = run(&p);
    assert_eq!(
        value(&g, &stock, "zeta_haul_title").as_deref(),
        Some("Filler Haul [BP]")
    );
    assert_eq!(value(&g, &stock, "zeta_patrol_title"), None);
}

#[test]
fn mission_descriptions() {
    let (g, stock) = run(&Profile::default());
    assert_eq!(
        added(&g, &stock, "zeta_haul_desc"),
        [
            "\\n\\n<EM3>BLUEPRINTS</EM3>",
            "- Filler pistol",
            "- Filler rifle <EM4>[Owned]</EM4>",
            "- [MIL-S1-B] Filler Wall",
            "",
            "<EM3>ITEM REWARDS</EM3>",
            "- Filler Scrip ×3",
            "",
            "<EM3>MISSION DETAILS</EM3>",
            "<EM4>Blueprint reward:</EM4> Guaranteed",
            "<EM4>Reputation:</EM4> 150",
            "<EM4>Failure:</EM4> -1,000",
            "<EM4>Requires:</EM4> Filler Junior, 1,000 rep",
            "<EM4>Type:</EM4> Chain, Once only",
        ]
        .join("\\n")
    );
    // Variants: one sub-header per pool, labelled by difficulty; part of the group has no
    // pool; the chance never puts a letter after `%`.
    let bounty = added(&g, &stock, "zeta_bounty_desc");
    assert!(
        bounty.starts_with("\\n\\n<EM3>BLUEPRINTS</EM3>\\nNot every offer with this title awards one\\n<EM4>[Easy]</EM4>\\n- Filler pistol\\n"),
        "{bounty}"
    );
    assert!(
        bounty.contains("<EM4>[Hard]</EM4>\\n- Filler lmg\\n- [E-S3] Filler Scatter\\n"),
        "{bounty}"
    );
    assert!(bounty.contains("<EM4>Blueprint reward:</EM4> Some variants only\\n<EM4>Reputation:</EM4> 100–300\\n<EM4>Requires:</EM4> Filler Senior, 9,000 rep"));
    // A key used as a title never gets a body; LOC_EMPTY is skipped.
    assert!(!added(&g, &stock, "zeta_patrol_title").contains("MISSION DETAILS"));
    assert_eq!(
        added(&g, &stock, "zeta_patrol_desc"),
        "\\n\\n<EM3>MISSION DETAILS</EM3>\\n<EM4>Reputation:</EM4> 8,000"
    );
    // Open tail: still appended, and counted.
    assert!(!added(&g, &stock, "zeta_open_desc").is_empty());
    assert_eq!(g.coverage.get(Category::MissionDescriptions).open_tail, 1);
    // CIG's stray close stays; our text is appended.
    assert!(
        value(&g, &stock, "zeta_stray_desc")
            .unwrap()
            .starts_with("Filler prose with a stray </EM4> close\\n\\n<EM3>MISSION DETAILS")
    );
    // No owned set: no markers.
    let (gd, stock) = fixture();
    let g = generate(&gd, &stock, &Profile::default(), &NoneOwned);
    assert!(!added(&g, &stock, "zeta_haul_desc").contains("[Owned]"));
}

#[test]
fn chances_print_percent_at_line_end() {
    let (mut gd, stock) = fixture();
    for c in gd.contracts.iter_mut() {
        if c.debug_name == "Zeta_Bounty_Free" {
            // Its name says Hard (the difficulty profile is not a label source).
            c.debug_name = "Zeta_Bounty_Free_Hard".into();
            c.blueprint_rewards = vec![starorg_core::model::BlueprintReward {
                pool: "BP_POOL_B".into(),
                chance: Some(0.5),
            }];
        }
    }
    let g = generate(&gd, &stock, &Profile::default(), &NoneOwned);
    let b = added(&g, &stock, "zeta_bounty_desc");
    // The variants differ and the difficulty tells them apart: one line each, so every `%`
    // still ends its line.
    assert!(
        b.contains("<EM4>Blueprint reward (Easy):</EM4> 25%\\n"),
        "{b}"
    );
    assert!(
        b.contains("<EM4>Blueprint reward (Hard):</EM4> 50%\\n"),
        "{b}"
    );
    // The note under BLUEPRINTS says the same, with the `%` at the end of its line.
    assert!(
        b.starts_with("\\n\\n<EM3>BLUEPRINTS</EM3>\\nAwarded by chance: 25–50%\\n"),
        "{b}"
    );
}

#[test]
fn render_keeps_the_file_shape() {
    let (g, stock) = run(&Profile::everything());
    let bytes = render(&stock, &g).unwrap();
    assert_eq!(check_file_with(&stock, &bytes, g.added.len()), Ok(()));
    let text = std::str::from_utf8(&bytes).unwrap();
    assert!(text.starts_with('\u{feff}'));
    assert!(text.contains("\r\nui_unrelated,P=Unrelated filler\r\n"));
    // Missing names: new keys after the last stock line, stock lines untouched.
    assert!(
        text.ends_with(
            "\r\nitem_Name_zeta_suit_01_01_02=Filler Suit\r\nitem_NameZetaCrate_S4=Zeta Crate S4\r\n"
        ),
        "{}",
        &text[text.len() - 200..]
    );
    // Branding is on in Everything.
    assert!(
        text.contains("Frontend_PU_Version=Filler version\\nText enhanced with StarOrg Codex v")
    );
    assert_eq!(g.warnings, vec![]);
}

#[test]
fn a_description_that_points_at_a_name_gets_no_stat_block() {
    // CIG points a few items' description at their own name key. The game shows that key
    // wherever it names the item (lists, notifications), so the stat block stays out and the
    // name tag still goes on the name.
    let (mut gd, stock) = fixture();
    let c = gd
        .components
        .iter_mut()
        .find(|c| c.item.loc.name.as_deref() == Some("@item_NamePOWR_ZETA_S01_Glow"))
        .unwrap();
    c.item.loc.desc = c.item.loc.name.clone();
    let g = generate(&gd, &stock, &Profile::default(), &owned());
    let v = value(&g, &stock, "item_NamePOWR_ZETA_S01_Glow").unwrap();
    assert!(!v.contains("STATS"), "{v}");
    assert!(v.ends_with("Filler Glow"), "{v}");
    assert_eq!(
        g.coverage
            .get(Category::Components)
            .left_for(Reason::NameKey),
        1
    );
    assert!(value(&g, &stock, "item_DescPOWR_ZETA_S01_Glow").is_none());
}

#[test]
fn a_title_key_that_names_an_entity_gets_no_title_tag() {
    // A contract title key that is also an entity's name (a vehicle CIG named with the
    // title of the contract awarding it): a `[N Rep]` tag would show in the vehicle's name.
    let (mut gd, stock) = fixture();
    let g = generate(&gd, &stock, &Profile::default(), &owned());
    let tagged = g
        .edits
        .values()
        .find(|e| e.category == Category::MissionTitles)
        .expect("a tagged title")
        .key
        .clone();
    let before = g.coverage.get(Category::MissionTitles);
    gd.item_names.push(starorg_core::model::ItemName {
        class: "test_title_vehicle".into(),
        name: format!("@{tagged}"),
        desc: None,
        kind: "NOITEM_Vehicle".into(),
    });
    let g = generate(&gd, &stock, &Profile::default(), &owned());
    assert!(value(&g, &stock, &tagged).is_none(), "{tagged}");
    let after = g.coverage.get(Category::MissionTitles);
    assert_eq!(after.left_for(Reason::NameKey), 1);
    assert_eq!(after.written + 1, before.written);
}

#[test]
fn profile_switches() {
    // Nothing generated: byte-identical.
    let (g, stock) = run(&Profile::off());
    assert!(g.edits.is_empty());
    assert_eq!(render(&stock, &g).unwrap(), stock.as_bytes());
    // Minimal: name tags only.
    let (g, _) = run(&Profile::minimal());
    assert!(g.edits.values().all(|e| matches!(
        e.category,
        Category::ComponentTags | Category::ShipWeaponTags | Category::MissileTags
    )));
    assert!(g.count(Category::ComponentTags) > 0);
    // Stats above prose, a line switched off, another header.
    let p = Profile {
        stats_above: true,
        header: "STATS".into(),
        lines_off: ["components.signatures".to_string()].into(),
        ..Profile::default()
    };
    let (g, stock) = run(&p);
    let v = value(&g, &stock, "item_DescPOWR_ZETA_S01_Glow").unwrap();
    assert!(
        v.starts_with(
            "STATS\\nOutput: 20 PU/s\\nComponent HP: 140\\n\\n------\\n\\nItem Type: Filler"
        ),
        "{v}"
    );
}

#[test]
fn coverage_thresholds_and_baseline() {
    let (g, _) = run(&Profile::default());
    let base = g.coverage.baseline();
    assert!(base.contested.is_empty());
    assert!(g.coverage.baseline_failures(&base).is_empty());
    let mut low = base.clone();
    low.categories.get_mut(&Category::Ships).unwrap().written += 10;
    assert_eq!(g.coverage.baseline_failures(&low).len(), 1);
    // The fixture contains a contested key on purpose: components miss the 5% ceiling.
    let fails = g.coverage.threshold_failures();
    assert!(
        fails
            .iter()
            .any(|f| f.starts_with("components: contenders-differ")),
        "{fails:?}"
    );
}

#[test]
fn colour_settings_on_markers_titles_and_lists() {
    let (gd, stock) = fixture();
    let mut p = Profile::default();
    p.mission.owned_em = 4;
    p.mission.missing_marker = true;
    p.mission.missing_em = 2;
    p.mission.variant_em = 5;
    p.mission.reward_em = 1;
    p.mission.header_em = 0;
    p.mission.label_em = 3;
    p.mission.title_rep_em = 0;
    let g = generate(&gd, &stock, &p, &owned());
    let haul = added(&g, &stock, "zeta_haul_desc");
    assert!(
        haul.starts_with(
            "\\n\\nBLUEPRINTS\\n- Filler pistol <EM2>[Missing]</EM2>\\n- Filler rifle <EM4>[Owned]</EM4>\\n- [MIL-S1-B] Filler Wall <EM2>[Missing]</EM2>\\n\\nITEM REWARDS\\n- <EM1>Filler Scrip</EM1> ×3\\n\\nMISSION DETAILS\\n<EM3>Blueprint reward:</EM3> Guaranteed"
        ),
        "{haul}"
    );
    let bounty = added(&g, &stock, "zeta_bounty_desc");
    assert!(bounty.contains("\\n<EM5>[Easy]</EM5>\\n"), "{bounty}");
    assert_eq!(
        value(&g, &stock, "zeta_haul_title").as_deref(),
        Some("Filler Haul <EM4>[BP]</EM4> [150 Rep]")
    );
    // Whole owned line in the marker's colour, the marker not wrapped twice.
    p.mission.owned_line = true;
    let g = generate(&gd, &stock, &p, &owned());
    assert!(
        added(&g, &stock, "zeta_haul_desc").contains("\\n- <EM4>Filler rifle [Owned]</EM4>\\n"),
        "{}",
        added(&g, &stock, "zeta_haul_desc")
    );
    // No owned set: no [Missing] on every line.
    let g = generate(&gd, &stock, &p, &NoneOwned);
    let haul = added(&g, &stock, "zeta_haul_desc");
    assert!(
        !haul.contains("[Missing]") && !haul.contains("[Owned]"),
        "{haul}"
    );
    // `[Owned]` off: neither marker colour shows.
    p.mission.owned_marker = false;
    let g = generate(&gd, &stock, &p, &owned());
    assert!(!added(&g, &stock, "zeta_haul_desc").contains("[Owned]"));
}

/// `[Ace]` (`title_ace`) is off by default; on, it follows the other tags of a title whose
/// contract can bring an ace pilot, and no other title gets it.
#[test]
fn ace_title_tag_is_off_by_default() {
    let (mut gd, stock) = fixture();
    let p = Profile::default();
    assert!(!p.mission.title_ace);
    let title = |gd: &GameData, p: &Profile| {
        let g = generate(gd, &stock, p, &NoneOwned);
        value(&g, &stock, "zeta_haul_title").unwrap()
    };
    let plain = title(&gd, &p);
    let mut on = Profile::default();
    on.mission.title_ace = true;
    // No contract of the title can bring one: nothing added.
    assert_eq!(title(&gd, &on), plain);
    let mut tagged = 0;
    for c in &mut gd.contracts {
        if c.title_key.as_deref() == Some("@zeta_haul_title") {
            c.ace_chance = Some(0.25);
            tagged += 1;
        }
    }
    assert!(tagged > 0);
    assert_eq!(title(&gd, &p), plain, "off by default");
    assert_eq!(title(&gd, &on), format!("{plain} <EM4>[Ace]</EM4>"));
}

#[test]
fn bp_owned_title_tag() {
    let (gd, stock) = fixture();
    let all = OwnedList::from_names(["Filler pistol", "Filler rifle", "Filler Wall"]);
    // On by default: owning everything the contract can award shows in the title.
    let mut p = Profile::default();
    assert!(p.mission.title_owned);
    let g = generate(&gd, &stock, &p, &all);
    assert_eq!(
        value(&g, &stock, "zeta_haul_title").as_deref(),
        Some("Filler Haul <EM4>[BP Owned]</EM4> <EM4>[150 Rep]</EM4>")
    );
    // Switched off: owning everything changes nothing in the title.
    let mut off = Profile::default();
    off.mission.title_owned = false;
    let g = generate(&gd, &stock, &off, &all);
    assert_eq!(
        value(&g, &stock, "zeta_haul_title").as_deref(),
        Some("Filler Haul <EM4>[BP]</EM4> <EM4>[150 Rep]</EM4>")
    );
    // No owned set known (a new user): the plain tags, never [BP Owned].
    let g = generate(&gd, &stock, &p, &NoneOwned);
    assert_eq!(
        value(&g, &stock, "zeta_haul_title").as_deref(),
        Some("Filler Haul <EM4>[BP]</EM4> <EM4>[150 Rep]</EM4>")
    );
    let empty = OwnedList::from_names(Vec::<&str>::new());
    let g = generate(&gd, &stock, &p, &empty);
    assert!(
        !value(&g, &stock, "zeta_haul_title")
            .unwrap()
            .contains("[BP Owned]")
    );
    // `[BP?]` (only some variants award a blueprint): owning every blueprint of every
    // variant puts the owned tag in its place, as the setting says; one missing keeps it.
    let g = generate(&gd, &stock, &p, &all);
    assert!(
        value(&g, &stock, "zeta_bounty_title")
            .unwrap()
            .contains("[BP?]")
    );
    let every = OwnedList::from_names([
        "Filler pistol",
        "Filler rifle",
        "Filler Wall",
        "Filler lmg",
        "Filler Scatter",
    ]);
    let g = generate(&gd, &stock, &p, &every);
    assert!(
        value(&g, &stock, "zeta_bounty_title")
            .unwrap()
            .contains("[BP Owned]")
    );
    // Without the blueprint title tag there is no owned tag either.
    let mut no_bp = Profile::default();
    no_bp.mission.title_blueprint = false;
    let g = generate(&gd, &stock, &no_bp, &all);
    assert!(
        !value(&g, &stock, "zeta_haul_title")
            .unwrap()
            .contains("[BP")
    );
    // Something still to get: the usual tag.
    let g = generate(&gd, &stock, &p, &owned());
    assert_eq!(
        value(&g, &stock, "zeta_haul_title").as_deref(),
        Some("Filler Haul <EM4>[BP]</EM4> <EM4>[150 Rep]</EM4>")
    );
    let g = generate(&gd, &stock, &p, &NoneOwned);
    assert!(
        value(&g, &stock, "zeta_bounty_title")
            .unwrap()
            .contains("[BP?]")
    );
    // Its colour is the blueprint tag's; plain when title colours are off.
    p.mission.title_bp_em = 2;
    let g = generate(&gd, &stock, &p, &all);
    assert!(
        value(&g, &stock, "zeta_haul_title")
            .unwrap()
            .contains(" <EM2>[BP Owned]</EM2> ")
    );
    p.mission.title_em = false;
    let g = generate(&gd, &stock, &p, &all);
    assert_eq!(
        value(&g, &stock, "zeta_haul_title").as_deref(),
        Some("Filler Haul [BP Owned] [150 Rep]")
    );
}

#[test]
fn colour_test_line() {
    let (g, stock) = run(&Profile::default());
    assert_eq!(value(&g, &stock, "mG_ContractsMgr_Select"), None);
    assert_eq!(g.count(Category::ColourTest), 0);
    let p = Profile {
        colour_test: true,
        ..Profile::default()
    };
    let (g, stock) = run(&p);
    assert_eq!(
        value(&g, &stock, "mG_ContractsMgr_Select").as_deref(),
        Some(
            "Filler select prompt. Colour test: <EM1>EM1</EM1> <EM2>EM2</EM2> <EM3>EM3</EM3> <EM4>EM4</EM4> <EM5>EM5</EM5>"
        )
    );
    assert_eq!(g.count(Category::ColourTest), 1);
    // One string only, and the rest of the output is as without it.
    let (plain, _) = run(&Profile::default());
    assert_eq!(g.edits.len(), plain.edits.len() + 1);
    let bytes = render(&stock, &g).unwrap();
    assert_eq!(check_file_with(&stock, &bytes, g.added.len()), Ok(()));
}

#[test]
fn every_colour_setting_writes_valid_markup() {
    use starorg_core::enhance::check::tokens;
    let (gd, stock) = fixture();
    let all = OwnedList::from_names(["Filler pistol", "Filler rifle", "Filler Wall"]);
    for n in 0..=5u8 {
        for line in [false, true] {
            let mut p = Profile::everything();
            p.colour_test = true;
            let m = &mut p.mission;
            m.title_owned = true;
            m.owned_line = line;
            m.missing_marker = true;
            for e in [
                &mut m.header_em,
                &mut m.label_em,
                &mut m.title_bp_em,
                &mut m.title_rep_em,
                &mut m.owned_em,
                &mut m.missing_em,
                &mut m.variant_em,
                &mut m.reward_em,
            ] {
                *e = n;
            }
            for owned in [
                &all as &dyn starorg_core::enhance::owned::OwnedBlueprints,
                &owned(),
            ] {
                let g = generate(&gd, &stock, &p, owned);
                for e in g.edits.values() {
                    let part = e.generated_part();
                    assert!(tokens(&part).em_balanced(), "{n}: {part}");
                }
                for (c, cov) in &g.coverage.categories {
                    assert_eq!(cov.left_for(Reason::DroppedByValidation), 0, "{n} {c:?}");
                }
                let bytes = render(&stock, &g).unwrap();
                assert_eq!(check_file_with(&stock, &bytes, g.added.len()), Ok(()));
            }
        }
    }
}

#[test]
fn same_named_blueprints_are_marked_only_when_all_agree() {
    let (gd, stock) = fixture();
    let ids = |ids: &[&str]| {
        let entries: serde_json::Map<String, serde_json::Value> = ids
            .iter()
            .map(|id| {
                (
                    id.to_string(),
                    serde_json::json!({"name": "-", "ids": [id]}),
                )
            })
            .collect();
        let mut o =
            OwnedList::from_json(&serde_json::json!({ "entries": entries }).to_string()).unwrap();
        o.names.insert("filler pistol".into());
        o
    };
    let mut p = Profile::default();
    p.mission.title_owned = true;
    p.mission.missing_marker = true;
    let body = |g: &Generated| added(g, &stock, "zeta_twin_desc");
    // Core owned, helmet not: one "Filler Twin" bullet with neither marker, and no
    // [BP Owned] in the title.
    let g = generate(&gd, &stock, &p, &ids(&["bp-bp_craft_zeta_twin_core"]));
    assert!(
        body(&g).contains("\\n- Filler pistol <EM4>[Owned]</EM4>\\n- Filler Twin\\n\\n"),
        "{}",
        body(&g)
    );
    assert_eq!(
        value(&g, &stock, "zeta_twin_title").as_deref(),
        Some("Filler Twin Job <EM4>[BP]</EM4> <EM4>[100 Rep]</EM4>")
    );
    // Both owned: marked, and the title says so.
    let g = generate(
        &gd,
        &stock,
        &p,
        &ids(&["bp-bp_craft_zeta_twin_core", "bp-bp_craft_zeta_twin_helmet"]),
    );
    assert!(
        body(&g).contains("\\n- Filler Twin <EM4>[Owned]</EM4>"),
        "{}",
        body(&g)
    );
    assert!(
        value(&g, &stock, "zeta_twin_title")
            .unwrap()
            .contains("[BP Owned]")
    );
    // Neither owned: [Missing].
    let g = generate(&gd, &stock, &p, &ids(&[]));
    assert!(
        body(&g).contains("\\n- Filler Twin [Missing]"),
        "{}",
        body(&g)
    );
    // Only the shared name is listed: cannot tell which, so no marker either way.
    let g = generate(&gd, &stock, &p, &OwnedList::from_names(["Filler Twin"]));
    assert!(
        body(&g).contains("\\n- Filler pistol [Missing]\\n- Filler Twin\\n\\n"),
        "{}",
        body(&g)
    );
    assert!(
        !value(&g, &stock, "zeta_twin_title")
            .unwrap()
            .contains("Owned")
    );
}

#[test]
fn quest_hints_on_and_off() {
    let (g, stock) = run(&Profile::default());
    assert_eq!(
        added(&g, &stock, "item_DescZETA_Chip"),
        "\\n\\n<EM4>Used in:</EM4> Filler Heist · Stanton",
        "runtime titles and unreleased uses are left out; EM tags of the title are dropped"
    );
    assert_eq!(
        added(&g, &stock, "item_DescZETA_Part_1_a"),
        "\\n\\n<EM4>Used in:</EM4>\\n- Filler Haul · Stanton\\n- Filler Patrol · Pyro, Stanton",
        "a variant sharing the key is fine"
    );
    for key in [
        "item_DescZETA_Ore",
        "item_DescZETA_Trinket",
        "item_DescZETA_Datapad",
    ] {
        assert_eq!(added(&g, &stock, key), "", "{key}");
    }
    assert_eq!(g.count(Category::QuestHints), 2);
    assert!(
        g.edits
            .values()
            .all(|e| !e.key.to_ascii_uppercase().starts_with("LOC_")),
        "never a LOC_* key"
    );

    let p = Profile {
        quest_hints: false,
        ..Profile::default()
    };
    let (off, _) = run(&p);
    assert_eq!(off.count(Category::QuestHints), 0);
    assert_eq!(off.edits.len(), g.edits.len() - 2);
    assert!(!Profile::minimal().quest_hints);
    let bytes = render(&stock, &g).unwrap();
    assert_eq!(check_file_with(&stock, &bytes, g.added.len()), Ok(()));
}

/// Mission rewards read item names through the name chain (spec missing-names): a reward
/// whose stock name is a placeholder shows the generated name, and a curated one when the
/// patch set has it; the placeholder line itself is renamed.
#[test]
fn rewards_use_the_name_chain() {
    let (mut gd, stock) = fixture();
    let text = String::from_utf8(stock.as_bytes().to_vec()).unwrap();
    let stock = StockIni::parse(
        text.replace(
            "item_NameZETA_Scrip=Filler Scrip",
            "item_NameZETA_Scrip=<= PLACEHOLDER =>",
        )
        .into_bytes(),
    );
    gd.item_names.push(starorg_core::model::ItemName {
        class: "ZETA_Scrip".into(),
        name: "@item_NameZETA_Scrip".into(),
        desc: None,
        kind: "Misc".into(),
    });
    let p = Profile::default();
    let rewards = |g: &Generated| {
        let v = value(g, &stock, "zeta_haul_desc").unwrap();
        v.split("ITEM REWARDS")
            .nth(1)
            .unwrap_or_default()
            .to_string()
    };
    let g = generate(&gd, &stock, &p, &owned());
    assert!(rewards(&g).contains("ZETA Scrip"), "{}", rewards(&g));
    assert_eq!(
        value(&g, &stock, "item_NameZETA_Scrip").as_deref(),
        Some("ZETA Scrip")
    );
    let curated = [("item_namezeta_scrip".to_string(), "Zeta Credit".to_string())]
        .into_iter()
        .collect();
    let g = starorg_core::enhance::generate_named(&gd, &stock, &p, &owned(), None, None, &curated);
    assert!(rewards(&g).contains("Zeta Credit"), "{}", rewards(&g));
    // Its own line keeps the generated name: the patch replaces it in merge.
    assert_eq!(
        value(&g, &stock, "item_NameZETA_Scrip").as_deref(),
        Some("ZETA Scrip")
    );
}

/// Contracts shaped like the LIVE salvage groups (one description key over several
/// variants), with filler keys and names.
mod variants {
    use super::*;
    use starorg_core::model::{Contract, ReputationReward};

    fn contract(name: &str, desc: &str, rep: f64) -> Contract {
        Contract {
            generator: "Gen_Var".into(),
            debug_name: name.into(),
            id: format!("c-{name}"),
            title_key: Some("@var_title".into()),
            description_key: Some(format!("@{desc}")),
            reputation: vec![ReputationReward {
                faction: Some("f_var".into()),
                faction_name_key: Some("@var_faction".into()),
                amount: rep,
                on_success: true,
                on_failure: false,
                scope: None,
            }],
            ..Default::default()
        }
    }

    /// The fixture plus `contracts` and stock lines for their keys.
    fn run_with(contracts: Vec<Contract>) -> (Generated, StockIni) {
        run_full(contracts, &Profile::default(), |_| {})
    }

    /// [`run_with`] with a profile and a change to the game data.
    fn run_full(
        contracts: Vec<Contract>,
        p: &Profile,
        edit: impl FnOnce(&mut GameData),
    ) -> (Generated, StockIni) {
        let (mut gd, _) = fixture();
        gd.contracts.extend(contracts);
        edit(&mut gd);
        let d = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/enhance");
        let mut bytes = std::fs::read(d.join("strings.ini")).unwrap();
        for l in [
            "var_title=Filler Salvage",
            "var_faction=Filler Holdings",
            "var_faction2=Filler Union",
            "var_shared=Filler shared prose.",
            "var_hard=Filler hard prose.",
            "var_none=Filler none prose.",
            "var_ship_a=Filler Wasp",
            "var_ship_b=Filler Hornetfly",
            "var_ship_c=Filler Moth",
            "var_ship_d=Filler Barge",
            "var_rt_title=~mission(Contractor|FillerTitle)",
            "var_rt_title2=  ~mission(title) ",
            "var_rt_desc,P=~mission(Description)",
            "var_rt_desc2=~mission(Title)~mission(Item)",
            "var_mixed_title=~mission(Contractor|FillerTitle) - ~mission(Reward)",
            "var_long_title=Filler Salvage Needed (Med. Special Order of Filler Parts and Pieces)",
        ] {
            bytes.extend_from_slice(format!("{l}\r\n").as_bytes());
        }
        let stock = StockIni::parse(bytes);
        let g = generate(&gd, &stock, p, &NoneOwned);
        (g, stock)
    }

    #[test]
    fn shared_key_lists_reputation_per_difficulty_and_the_systems() {
        let mut cs = Vec::new();
        for sys in ["Nyx", "PyroRegionA", "Stanton1"] {
            for (d, rep) in [("VeryEasy", 100.0), ("Easy", 100.0), ("Medium", 150.0)] {
                cs.push(contract(
                    &format!("Var_{sys}_Lawful_Salvage_{d}"),
                    "var_shared",
                    rep,
                ));
            }
            cs.push(contract(
                &format!("Var_{sys}_Lawful_Salvage_Hard"),
                "var_hard",
                200.0,
            ));
        }
        let (g, stock) = run_with(cs);
        let b = added(&g, &stock, "var_shared");
        assert!(
            b.contains(
                "<EM4>Reputation (Filler Holdings):</EM4> 100 (Very Easy, Easy) · 150 (Medium)\\n"
            ),
            "{b}"
        );
        assert!(
            b.contains("<EM4>Systems:</EM4> Stanton, Pyro, Nyx\\n"),
            "{b}"
        );
        assert!(
            b.ends_with("<EM4>Shared text:</EM4> shown on 9 contracts (Very Easy, Easy, Medium)"),
            "{b}"
        );
        // The Hard split has its own key: one value, no per-variant list.
        let h = added(&g, &stock, "var_hard");
        assert!(
            h.contains("<EM4>Reputation (Filler Holdings):</EM4> 200\\n"),
            "{h}"
        );
        assert!(!h.contains(" · "), "{h}");
        // The title stays short: the range over every variant.
        assert_eq!(added(&g, &stock, "var_title"), " <EM4>[100–200 Rep]</EM4>");
    }

    #[test]
    fn single_letter_difficulty_and_rank_labels() {
        let (g, stock) = run_with(vec![
            contract("Var_Industrial_Levski_E_001", "var_shared", 100.0),
            contract("Var_Industrial_Levski_M_001", "var_shared", 100.0),
            contract("Var_Industrial_Levski_H_001", "var_shared", 150.0),
            contract("Var_ShipSalvage_Nyx_Rank0_RMCSmall", "var_hard", 100.0),
            contract("Var_ShipSalvage_Nyx_Rank1_RMCMedium", "var_hard", 100.0),
            contract("Var_ShipSalvage_Nyx_Rank2_RMCLarge", "var_hard", 150.0),
        ]);
        let b = added(&g, &stock, "var_shared");
        assert!(
            b.contains("</EM4> 100 (Easy, Medium) · 150 (Hard)\\n"),
            "{b}"
        );
        let h = added(&g, &stock, "var_hard");
        assert!(
            h.contains("</EM4> 100 (Rank 0, Rank 1) · 150 (Rank 2)\\n"),
            "{h}"
        );
    }

    #[test]
    fn system_only_difference_and_no_separating_label() {
        let mut a = contract("Var_Nyx_Thing", "var_shared", 100.0);
        a.systems = vec!["Nyx".into()];
        let mut b = contract("Var_Pyro_Thing", "var_shared", 150.0);
        b.systems = vec!["Pyro".into()];
        let (g, stock) = run_with(vec![
            a,
            b,
            contract("Var_Alpha", "var_none", 100.0),
            contract("Var_Beta", "var_none", 300.0),
        ]);
        let s = added(&g, &stock, "var_shared");
        assert!(s.contains("</EM4> 150 (Pyro) · 100 (Nyx)\\n"), "{s}");
        assert!(s.contains("<EM4>Systems:</EM4> Pyro, Nyx\\n"), "{s}");
        // Told apart by system, which has its own line: no list after the count.
        assert!(
            s.ends_with("<EM4>Shared text:</EM4> shown on 2 contracts"),
            "{s}"
        );
        // Nothing tells these apart: keep the range, never a made-up label.
        let n = added(&g, &stock, "var_none");
        assert!(
            n.contains("<EM4>Reputation (Filler Holdings):</EM4> 100–300\\n"),
            "{n}"
        );
        assert!(n.ends_with("shown on 2 contracts"), "{n}");
    }

    #[test]
    fn requires_and_failure_per_variant() {
        let mut e = contract("Var_Bounty_Easy", "var_shared", 100.0);
        e.min_standing = Some("Standing_Jr".into());
        let mut h = contract("Var_Bounty_Hard", "var_shared", 300.0);
        h.min_standing = Some("Standing_Sr".into());
        h.reputation.push(ReputationReward {
            faction: Some("f_var".into()),
            faction_name_key: Some("@var_faction".into()),
            amount: -500.0,
            on_success: false,
            on_failure: true,
            scope: None,
        });
        let (g, stock) = run_with(vec![e, h]);
        let b = added(&g, &stock, "var_shared");
        assert!(b.contains("</EM4> 100 (Easy) · 300 (Hard)\\n"), "{b}");
        assert!(
            b.contains("<EM4>Failure:</EM4> none (Easy) · -500 (Hard)\\n"),
            "{b}"
        );
        assert!(
            b.contains("<EM4>Requires:</EM4> Filler Junior, 1,000 rep (Easy) · Filler Senior, 9,000 rep (Hard)\\n"),
            "{b}"
        );
    }

    fn rep(faction: &str, key: Option<&str>, amount: f64, on_success: bool) -> ReputationReward {
        ReputationReward {
            faction: Some(faction.into()),
            faction_name_key: key.map(str::to_string),
            amount,
            on_success,
            on_failure: !on_success,
            scope: None,
        }
    }

    /// A career-board style group: the company listed first in the record, the guild second,
    /// amounts that differ on the higher tier.
    fn board(name: &str, company: f64, guild: f64) -> Contract {
        let mut c = contract(name, "var_shared", company);
        c.reputation.push(rep(
            "factionreputation_guild_var",
            Some("@var_faction2"),
            guild,
            true,
        ));
        c
    }

    /// Recommended with both reputation settings of spec mission-rep-toggles off: the text
    /// of before.
    fn legacy() -> Profile {
        let mut p = Profile::default();
        p.mission.title_rep_factions = false;
        p.mission.rep_affinity = false;
        p
    }

    #[test]
    fn every_faction_gets_a_line_guild_first_and_the_title_shows_the_largest() {
        let (g, stock) = run_full(
            vec![
                board("Var_Board_Easy", 100.0, 100.0),
                board("Var_Board_Hard", 175.0, 150.0),
            ],
            &legacy(),
            |_| {},
        );
        let b = added(&g, &stock, "var_shared");
        assert!(
            b.contains(
                "<EM4>Reputation (Filler Union):</EM4> 100 (Easy) · 150 (Hard)\\n\
                 <EM4>Reputation (Filler Holdings):</EM4> 100 (Easy) · 175 (Hard)\\n"
            ),
            "{b}"
        );
        // One tag, the largest gain of any faction: never longer than before.
        assert_eq!(added(&g, &stock, "var_title"), " <EM4>[100–175 Rep]</EM4>");
    }

    #[test]
    fn equal_gains_keep_the_title_and_one_gain_keeps_the_line() {
        let (g, stock) = run_with(vec![board("Var_Board_Easy", 50.0, 50.0)]);
        assert_eq!(added(&g, &stock, "var_title"), " <EM4>[50 Rep]</EM4>");
        let b = added(&g, &stock, "var_shared");
        assert!(
            b.contains("<EM4>Reputation (Filler Union):</EM4> 50\\n<EM4>Reputation (Filler Holdings):</EM4> 50"),
            "{b}"
        );
    }

    #[test]
    fn a_rival_loss_on_success_reads_as_a_loss_after_the_gains() {
        let mut a = contract("Var_Hunt_Easy", "var_shared", 400.0);
        a.reputation.insert(
            0,
            rep(
                "factionreputation_unlawful_var_rival",
                None,
                -190_500.0,
                true,
            ),
        );
        let (g, stock) = run_with(vec![a]);
        let b = added(&g, &stock, "var_shared");
        assert!(
            b.contains(
                "<EM4>Reputation (Filler Holdings):</EM4> 400\\n\
                 <EM4>Reputation loss (Var Rival):</EM4> 190,500"
            ),
            "{b}"
        );
        // A loss never makes the title tag.
        assert_eq!(added(&g, &stock, "var_title"), " <EM4>[400 Rep]</EM4>");
    }

    #[test]
    fn the_title_shows_the_larger_gain_listed_second() {
        // The guild's gain is the larger and comes second in the record.
        let (g, stock) = run_full(
            vec![board("Var_Board_Easy", 200.0, 400.0)],
            &legacy(),
            |_| {},
        );
        assert_eq!(added(&g, &stock, "var_title"), " <EM4>[400 Rep]</EM4>");
    }

    #[test]
    fn title_rep_factions_shows_each_faction_guild_first() {
        let cs = || {
            vec![
                board("Var_Board_Easy", 100.0, 100.0),
                board("Var_Board_Hard", 175.0, 150.0),
            ]
        };
        // Each faction's own range over the variants, the guild (listed second) first.
        let (g, stock) = run_with(cs());
        assert_eq!(
            added(&g, &stock, "var_title"),
            " <EM4>[100–150 / 100–175 Rep]</EM4>"
        );
        // Off: the largest, as before; the descriptions do not depend on it.
        let mut p = Profile::default();
        p.mission.title_rep_factions = false;
        let (g2, stock2) = run_full(cs(), &p, |_| {});
        assert_eq!(
            added(&g2, &stock2, "var_title"),
            " <EM4>[100–175 Rep]</EM4>"
        );
        assert_eq!(
            added(&g, &stock, "var_shared"),
            added(&g2, &stock2, "var_shared")
        );
        // One contract, guild paying the larger amount second in the record.
        let (g, stock) = run_with(vec![board("Var_Board_Easy", 200.0, 400.0)]);
        assert_eq!(
            added(&g, &stock, "var_title"),
            " <EM4>[400 / 200 Rep]</EM4>"
        );
    }

    #[test]
    fn title_rep_factions_equal_one_or_many_factions_read_as_before() {
        // Equal amounts collapse; one faction is the tag of before.
        let (g, stock) = run_with(vec![board("Var_Board_Easy", 50.0, 50.0)]);
        assert_eq!(added(&g, &stock, "var_title"), " <EM4>[50 Rep]</EM4>");
        let (g, stock) = run_with(vec![
            contract("Var_Hunt_Easy", "var_shared", 100.0),
            contract("Var_Hunt_Hard", "var_shared", 300.0),
        ]);
        assert_eq!(added(&g, &stock, "var_title"), " <EM4>[100–300 Rep]</EM4>");
        // Three factions that differ: the largest (TITLE_REP_FACTIONS_MAX is 2). A loss
        // never counts.
        let mut c = board("Var_Board_Easy", 100.0, 200.0);
        c.reputation
            .push(rep("factionreputation_lawful_var_third", None, 300.0, true));
        c.reputation.push(rep(
            "factionreputation_unlawful_var_rival",
            None,
            -900.0,
            true,
        ));
        let (g, stock) = run_with(vec![c]);
        assert_eq!(added(&g, &stock, "var_title"), " <EM4>[300 Rep]</EM4>");
        let mut c = board("Var_Board_Easy", 100.0, 200.0);
        c.reputation.push(rep(
            "factionreputation_unlawful_var_rival",
            None,
            -900.0,
            true,
        ));
        let (g, stock) = run_with(vec![c]);
        assert_eq!(
            added(&g, &stock, "var_title"),
            " <EM4>[200 / 100 Rep]</EM4>"
        );
    }

    #[test]
    fn title_rep_factions_three_paying_factions_read_as_the_largest() {
        // Counted by factions, not by distinct amounts: three paying factions with two
        // amounts (equal ones next to each other or not after sorting) show the largest.
        let third = |company: f64, guild: f64, third: f64| {
            let mut c = board("Var_Board_Easy", company, guild);
            c.reputation
                .push(rep("factionreputation_lawful_var_third", None, third, true));
            c
        };
        for (company, guild, t, want) in [
            (100.0, 100.0, 300.0, " <EM4>[300 Rep]</EM4>"),
            (100.0, 300.0, 100.0, " <EM4>[300 Rep]</EM4>"),
            (300.0, 100.0, 100.0, " <EM4>[300 Rep]</EM4>"),
            (100.0, 100.0, 100.0, " <EM4>[100 Rep]</EM4>"),
        ] {
            let (g, stock) = run_with(vec![third(company, guild, t)]);
            assert_eq!(
                added(&g, &stock, "var_title"),
                want,
                "{company} {guild} {t}"
            );
        }
    }

    #[test]
    fn title_rep_factions_range_leaves_a_loss_out() {
        // The company gains on one variant and loses on the other: its part is the gain
        // alone, never a range down to the loss.
        let (g, stock) = run_with(vec![
            board("Var_Board_Easy", 100.0, 200.0),
            board("Var_Board_Hard", -50.0, 300.0),
        ]);
        assert_eq!(
            added(&g, &stock, "var_title"),
            " <EM4>[200–300 / 100 Rep]</EM4>"
        );
    }

    #[test]
    fn title_rep_factions_keeps_a_long_title_short() {
        use starorg_core::enhance::missions::TITLE_SPLIT_MAX_CHARS;
        let long = |c: Contract| Contract {
            title_key: Some("@var_long_title".into()),
            ..c
        };
        let stock_title = "Filler Salvage Needed (Med. Special Order of Filler Parts and Pieces)";
        // The tags as written, EM tags left out: ` [175 / 400 Rep]` would pass the cap.
        assert!(stock_title.len() + " [175 / 400 Rep]".len() > TITLE_SPLIT_MAX_CHARS);
        assert!(stock_title.len() + " [400 Rep]".len() <= TITLE_SPLIT_MAX_CHARS);
        let (g, stock) = run_with(vec![long(board("Var_Board_Easy", 400.0, 175.0))]);
        assert_eq!(added(&g, &stock, "var_long_title"), " <EM4>[400 Rep]</EM4>");
    }

    fn scoped(faction: &str, key: Option<&str>, amount: f64, scope: &str) -> ReputationReward {
        ReputationReward {
            scope: Some(scope.into()),
            ..rep(faction, key, amount, true)
        }
    }

    #[test]
    fn rep_affinity_gets_its_own_line_and_the_standing_counts() {
        // The affinity entry listed before the standing (the record order is no rule), on
        // two variants that differ.
        let mk = |name: &str, aff: f64, standing: f64| {
            let mut c = contract(name, "var_shared", 0.0);
            c.reputation = vec![
                scoped(
                    "f_var",
                    Some("@var_faction"),
                    aff,
                    "reputationscope_affinity",
                ),
                scoped(
                    "f_var",
                    Some("@var_faction"),
                    standing,
                    "reputationscope_test",
                ),
            ];
            c
        };
        let cs = || {
            vec![
                mk("Var_Hunt_Easy", 50.0, 100.0),
                mk("Var_Hunt_Hard", 100.0, 400.0),
            ]
        };
        let (g, stock) = run_with(cs());
        let b = added(&g, &stock, "var_shared");
        assert!(
            b.contains(
                "<EM4>Reputation (Filler Holdings):</EM4> 100 (Easy) · 400 (Hard)\\n\
                 <EM4>Affinity (Filler Holdings):</EM4> 50 (Easy) · 100 (Hard)\\n"
            ),
            "{b}"
        );
        // The title counts the standing only.
        assert_eq!(added(&g, &stock, "var_title"), " <EM4>[100–400 Rep]</EM4>");
        // Off: the first entry of the faction, whatever its scope, as before.
        let (g, stock) = run_full(cs(), &legacy(), |_| {});
        let b = added(&g, &stock, "var_shared");
        assert!(
            b.contains("<EM4>Reputation (Filler Holdings):</EM4> 50 (Easy) · 100 (Hard)\\n"),
            "{b}"
        );
        assert!(!b.contains("Affinity"), "{b}");
        assert_eq!(added(&g, &stock, "var_title"), " <EM4>[50–100 Rep]</EM4>");
    }

    #[test]
    fn rep_affinity_only_and_unnamed_faction_lines() {
        // A board contract whose company pays only affinity: no reputation line for it and no
        // part of the title; one unnamed faction keeps the plain labels.
        let mut c = board("Var_Board_Easy", 0.0, 150.0);
        c.reputation[0] = scoped(
            "f_var",
            Some("@var_faction"),
            75.0,
            "reputationscope_affinity",
        );
        let (g, stock) = run_with(vec![c]);
        let b = added(&g, &stock, "var_shared");
        assert!(
            b.contains(
                "<EM4>Reputation (Filler Union):</EM4> 150\\n<EM4>Affinity (Filler Holdings):</EM4> 75"
            ),
            "{b}"
        );
        assert!(!b.contains("Reputation (Filler Holdings)"), "{b}");
        assert_eq!(added(&g, &stock, "var_title"), " <EM4>[150 Rep]</EM4>");
        // A contract that gains no standing at all keeps its tag from the affinity (a
        // mission-giver contract), the same tag as with the setting off; a contract with a
        // standing gain next to it still counts only that.
        let aff_only = |name: &str, aff: f64| {
            let mut c = contract(name, "var_shared", 0.0);
            c.reputation = vec![scoped(
                "f_var",
                Some("@var_faction"),
                aff,
                "reputationscope_affinity",
            )];
            c
        };
        let (g, stock) = run_with(vec![aff_only("Var_Hunt_Easy", 500.0)]);
        assert_eq!(added(&g, &stock, "var_title"), " <EM4>[500 Rep]</EM4>");
        let (g2, stock2) = run_full(vec![aff_only("Var_Hunt_Easy", 500.0)], &legacy(), |_| {});
        assert_eq!(
            added(&g, &stock, "var_title"),
            added(&g2, &stock2, "var_title")
        );
        let mut both = contract("Var_Hunt_Hard", "var_shared", 0.0);
        both.reputation = vec![
            scoped(
                "f_var",
                Some("@var_faction"),
                900.0,
                "reputationscope_affinity",
            ),
            scoped("f_var", Some("@var_faction"), 200.0, "reputationscope_test"),
        ];
        let (g, stock) = run_with(vec![aff_only("Var_Hunt_Easy", 500.0), both]);
        assert_eq!(added(&g, &stock, "var_title"), " <EM4>[200–500 Rep]</EM4>");
        let mut u = contract("Var_Hunt_Easy", "var_shared", 0.0);
        u.reputation = vec![
            scoped("f_anon", None, 200.0, "reputationscope_test"),
            scoped("f_anon", None, 40.0, "reputationscope_affinity"),
        ];
        let (g, stock) = run_with(vec![u]);
        let b = added(&g, &stock, "var_shared");
        assert!(
            b.contains("<EM4>Reputation:</EM4> 200\\n<EM4>Affinity:</EM4> 40"),
            "{b}"
        );
    }

    #[test]
    fn one_faction_with_two_entries_keeps_the_first() {
        // Two scopes of one faction: the first entry, as before (no change for one faction).
        let mut a = contract("Var_Hunt_Easy", "var_shared", 25.0);
        a.reputation
            .push(rep("f_var", Some("@var_faction"), 50.0, true));
        let (g, stock) = run_with(vec![a]);
        assert_eq!(added(&g, &stock, "var_title"), " <EM4>[25 Rep]</EM4>");
        let b = added(&g, &stock, "var_shared");
        assert!(
            b.ends_with("<EM4>Reputation (Filler Holdings):</EM4> 25"),
            "{b}"
        );
    }

    #[test]
    fn a_loss_comes_after_the_gains_whatever_its_name() {
        // `f_a_rival` sorts before `f_var` by name; the loss still comes last.
        let mut a = contract("Var_Hunt_Easy", "var_shared", 400.0);
        a.reputation
            .insert(0, rep("f_a_rival", Some("@var_faction2"), -500.0, true));
        let (g, stock) = run_with(vec![a]);
        let b = added(&g, &stock, "var_shared");
        assert!(
            b.contains(
                "<EM4>Reputation (Filler Holdings):</EM4> 400\\n\
                 <EM4>Reputation loss (Filler Union):</EM4> 500"
            ),
            "{b}"
        );
    }

    #[test]
    fn a_faction_that_some_variants_pay_is_not_a_loss() {
        // Easy pays the faction, Hard takes from it: a signed line, not `Reputation loss`.
        let (g, stock) = run_with(vec![
            contract("Var_Hunt_Easy", "var_shared", 100.0),
            contract("Var_Hunt_Hard", "var_shared", -50.0),
        ]);
        let b = added(&g, &stock, "var_shared");
        assert!(!b.contains("Reputation loss"), "{b}");
        assert!(
            b.contains("<EM4>Reputation (Filler Holdings):</EM4> 100 (Easy) · -50 (Hard)"),
            "{b}"
        );
    }

    #[test]
    fn failure_losses_with_several_factions_get_a_line_each() {
        let mut a = board("Var_Board_Easy", 100.0, 100.0);
        a.reputation
            .push(rep("f_var", Some("@var_faction"), -300.0, false));
        a.reputation.push(rep(
            "factionreputation_guild_var",
            Some("@var_faction2"),
            -200.0,
            false,
        ));
        let (g, stock) = run_with(vec![a]);
        let b = added(&g, &stock, "var_shared");
        assert!(
            b.contains(
                "<EM4>Failure (Filler Union):</EM4> -200\\n<EM4>Failure (Filler Holdings):</EM4> -300"
            ),
            "{b}"
        );
    }

    #[test]
    fn letter_and_word_difficulties_and_two_tokens() {
        let (g, stock) = run_with(vec![
            contract("Var_Q_VE_001", "var_shared", 100.0),
            contract("Var_Q_VH_001", "var_shared", 200.0),
            contract("Var_Q_S_001", "var_shared", 300.0),
            contract("Var_W_VeryHard", "var_hard", 100.0),
            contract("Var_W_Super", "var_hard", 200.0),
            // Two difficulty tokens: no label, so the range stays and Shared text names none.
            contract("Var_Z_Easy_Hard", "var_none", 100.0),
            contract("Var_Z_Medium", "var_none", 300.0),
        ]);
        let b = added(&g, &stock, "var_shared");
        assert!(
            b.contains("</EM4> 100 (Very Easy) · 200 (Very Hard) · 300 (Super)\\n"),
            "{b}"
        );
        let h = added(&g, &stock, "var_hard");
        assert!(h.contains("</EM4> 100 (Very Hard) · 200 (Super)\\n"), "{h}");
        let n = added(&g, &stock, "var_none");
        assert!(n.contains("</EM4> 100–300\\n"), "{n}");
        assert!(
            n.ends_with("<EM4>Shared text:</EM4> shown on 2 contracts"),
            "{n}"
        );
    }

    #[test]
    fn a_range_never_gets_labels_that_contradict_it() {
        // Easy and Hard label every contract, but two Hard variants pay differently: the
        // range stays and Shared text lists no labels.
        let (g, stock) = run_with(vec![
            contract("Var_K_Easy", "var_shared", 100.0),
            contract("Var_K_Hard", "var_shared", 300.0),
            contract("Var_K2_Hard", "var_shared", 200.0),
            // Every line agrees: the labels say what the variants are.
            contract("Var_J_Easy", "var_hard", 100.0),
            contract("Var_J_Hard", "var_hard", 100.0),
        ]);
        let b = added(&g, &stock, "var_shared");
        assert!(b.contains("</EM4> 100–300\\n"), "{b}");
        assert!(b.ends_with("shown on 3 contracts"), "{b}");
        let h = added(&g, &stock, "var_hard");
        assert!(h.ends_with("shown on 2 contracts (Easy, Hard)"), "{h}");
    }

    #[test]
    fn combined_system_tokens() {
        let (g, stock) = run_with(vec![
            contract(
                "Refueling_PyroNyx_Both_CapitalBattle_Rank6",
                "var_shared",
                100.0,
            ),
            contract(
                "Refueling_Stanton_Both_CaptialReturnToSystem_Rank6",
                "var_shared",
                100.0,
            ),
            // One contract in two systems gets the line too.
            contract("Var_Run_Nyx/Stanton", "var_hard", 100.0),
            // A word that only starts with a system name is not one.
            contract("Var_Pyroclast_Stanton", "var_none", 100.0),
        ]);
        let b = added(&g, &stock, "var_shared");
        assert!(
            b.contains("<EM4>Systems:</EM4> Stanton, Pyro, Nyx\\n"),
            "{b}"
        );
        let h = added(&g, &stock, "var_hard");
        assert!(h.contains("<EM4>Systems:</EM4> Stanton, Nyx"), "{h}");
        assert!(!added(&g, &stock, "var_none").contains("Systems:"));
    }

    #[test]
    fn duplicate_debug_names_count_as_contracts() {
        let mut twin = contract("Var_Dup_Easy", "var_shared", 100.0);
        twin.generator = "Gen_Other".into();
        let (g, stock) = run_with(vec![
            contract("Var_Dup_Easy", "var_shared", 100.0),
            twin,
            contract("Var_Dup_Hard", "var_shared", 200.0),
        ]);
        let b = added(&g, &stock, "var_shared");
        assert!(b.contains("</EM4> 100 (Easy) · 200 (Hard)\\n"), "{b}");
        assert!(b.ends_with("shown on 3 contracts (Easy, Hard)"), "{b}");
    }

    #[test]
    fn inline_labels_are_cut_at_max_list() {
        let mut p = Profile::default();
        p.mission.max_list = 2;
        let (g, stock) = run_full(
            vec![
                contract("Var_L_VeryEasy", "var_shared", 100.0),
                contract("Var_L_Easy", "var_shared", 100.0),
                contract("Var_L_Medium", "var_shared", 100.0),
                contract("Var_L_Hard", "var_shared", 200.0),
            ],
            &p,
            |_| {},
        );
        let b = added(&g, &stock, "var_shared");
        assert!(
            b.contains("</EM4> 100 (Very Easy, Easy and 1 more) · 200 (Hard)\\n"),
            "{b}"
        );
        assert!(
            b.ends_with("shown on 4 contracts (Very Easy, Easy and 2 more)"),
            "{b}"
        );
    }

    #[test]
    fn standing_labels_with_the_faction_when_names_clash() {
        let mut a = contract("Var_Gig_A", "var_shared", 100.0);
        a.min_standing = Some("Standing_Jr".into());
        let mut b = contract("Var_Gig_B", "var_shared", 200.0);
        b.min_standing = Some("Standing_Jr2".into());
        b.reputation[0].faction_name_key = Some("@var_faction2".into());
        let mut c = contract("Var_Job_A", "var_hard", 100.0);
        c.min_standing = Some("Standing_Jr".into());
        let mut d = contract("Var_Job_B", "var_hard", 200.0);
        d.min_standing = Some("Standing_Sr".into());
        let (g, stock) = run_full(vec![a, b, c, d], &Profile::default(), |gd| {
            gd.reputation_standings
                .push(starorg_core::model::ReputationStanding {
                    name: "Standing_Jr2".into(),
                    record_name: "SReputationStandingParams.Standing_Jr2".into(),
                    display_name_key: Some("@rep_standing_jr".into()),
                    min_reputation: Some(1000.0),
                    ..Default::default()
                });
        });
        let s = added(&g, &stock, "var_shared");
        assert!(
            s.contains(
                "</EM4> 100 (Filler Junior (Filler Holdings)) · 200 (Filler Junior (Filler Union))\\n"
            ),
            "{s}"
        );
        let h = added(&g, &stock, "var_hard");
        assert!(
            h.contains("</EM4> 100 (Filler Junior) · 200 (Filler Senior)\\n"),
            "{h}"
        );
        assert!(
            h.ends_with("shown on 2 contracts (Filler Junior, Filler Senior)"),
            "{h}"
        );
    }

    /// The crime-stat range: one value when the variants agree, per variant when they
    /// differ, and no line for contracts that have none.
    #[test]
    fn crime_stat_range() {
        let stat = |min, max| Some(starorg_core::model::CrimeStat { min, max });
        let mut e = contract("Var_C_Easy", "var_shared", 100.0);
        e.crime_stat = stat(0.0, 2.0);
        let mut h = contract("Var_C_Hard", "var_shared", 100.0);
        h.crime_stat = stat(0.0, 2.0);
        let (g, stock) = run_with(vec![e.clone(), h.clone()]);
        let b = added(&g, &stock, "var_shared");
        assert!(b.contains("<EM4>CrimeStat:</EM4> up to 2\\n"), "{b}");

        h.crime_stat = stat(1.0, 5.0);
        let (g, stock) = run_with(vec![e, h]);
        let b = added(&g, &stock, "var_shared");
        assert!(
            b.contains("<EM4>CrimeStat:</EM4> up to 2 (Easy) · 1–5 (Hard)\\n"),
            "{b}"
        );

        let (g, stock) = run_with(vec![contract("Var_C_None", "var_shared", 100.0)]);
        assert!(!added(&g, &stock, "var_shared").contains("CrimeStat"));
    }

    /// Cooldown and respawn: one value when the variants agree, per variant when they
    /// differ, long waits in hours and days, and no line for contracts without one.
    #[test]
    fn cooldown_and_respawn() {
        let wait = |minutes, variation| Some(starorg_core::model::Wait { minutes, variation });
        let mut e = contract("Var_W_Easy", "var_shared", 100.0);
        e.cooldown = wait(5.0, 5.0);
        e.respawn = wait(5.0, 2.0);
        let mut h = contract("Var_W_Hard", "var_shared", 100.0);
        h.cooldown = wait(5.0, 5.0);
        h.respawn = wait(5.0, 2.0);
        let (g, stock) = run_with(vec![e.clone(), h.clone()]);
        let b = added(&g, &stock, "var_shared");
        assert!(b.contains("<EM4>Cooldown:</EM4> 5 ± 5 min\\n"), "{b}");
        assert!(b.contains("<EM4>Respawn:</EM4> 5 ± 2 min\\n"), "{b}");

        h.cooldown = wait(60.0, 5.0);
        h.respawn = wait(2880.0, 0.0);
        let (g, stock) = run_with(vec![e, h]);
        let b = added(&g, &stock, "var_shared");
        assert!(
            b.contains("<EM4>Cooldown:</EM4> 5 ± 5 min (Easy) · 1 h ± 5 min (Hard)\\n"),
            "{b}"
        );
        assert!(
            b.contains("<EM4>Respawn:</EM4> 5 ± 2 min (Easy) · 2 d (Hard)\\n"),
            "{b}"
        );

        // No label tells these two apart: the shortest and longest wait.
        let mut x = contract("Var_W_X", "var_shared", 100.0);
        x.cooldown = wait(15.0, 0.0);
        let mut y = contract("Var_W_Y", "var_shared", 100.0);
        y.cooldown = wait(105.0, 0.0);
        let (g, stock) = run_with(vec![x, y]);
        let b = added(&g, &stock, "var_shared");
        assert!(
            b.contains("<EM4>Cooldown:</EM4> 15 min–1 h 45 min\\n"),
            "{b}"
        );

        let (g, stock) = run_with(vec![contract("Var_W_None", "var_shared", 100.0)]);
        let b = added(&g, &stock, "var_shared");
        assert!(!b.contains("Cooldown") && !b.contains("Respawn"), "{b}");
    }

    #[test]
    fn unresolved_standing_is_not_known() {
        let mut e = contract("Var_R_Easy", "var_shared", 100.0);
        e.min_standing = Some("Standing_Gone".into());
        let mut h = contract("Var_R_Hard", "var_shared", 100.0);
        h.min_standing = Some("Standing_Sr".into());
        let (g, stock) = run_with(vec![e, h]);
        let b = added(&g, &stock, "var_shared");
        assert!(
            b.contains(
                "<EM4>Requires:</EM4> not known (Easy) · Filler Senior, 9,000 rep (Hard)\\n"
            ),
            "{b}"
        );
    }

    #[test]
    fn details_off_drops_the_section() {
        let mut p = Profile::default();
        p.mission.details = false;
        let (g, stock) = run_full(
            vec![
                contract("Var_D_Easy", "var_shared", 100.0),
                contract("Var_D_Hard", "var_shared", 200.0),
            ],
            &p,
            |_| {},
        );
        assert!(!added(&g, &stock, "var_shared").contains("MISSION DETAILS"));
    }

    /// A title or description that is only `~mission(...)` placeholders is filled in by the
    /// game at run time (guild-hall Local missions): it renders byte-identical to stock, with
    /// no title tag and no MISSION DETAILS, while a normal title still gets its tags.
    #[test]
    fn runtime_mission_values_stay_stock() {
        let with = |name: &str, title: &str, desc: &str| {
            let mut c = contract(name, desc, 100.0);
            c.title_key = Some(format!("@{title}"));
            c
        };
        let (g, stock) = run_with(vec![
            with("Var_Rt_A", "var_rt_title", "var_rt_desc"),
            with("Var_Rt_B", "var_rt_title2", "var_rt_desc2"),
            with("Var_Mixed", "var_mixed_title", "var_none"),
            contract("Var_Plain", "var_shared", 150.0),
        ]);
        let out = StockIni::parse(render(&stock, &g).unwrap());
        for key in [
            "var_rt_title",
            "var_rt_title2",
            "var_rt_desc",
            "var_rt_desc2",
        ] {
            assert_eq!(added(&g, &stock, key), "", "{key}");
            let line = stock.find(key).unwrap();
            assert_eq!(out.key_at(line), stock.key_at(line), "{key}");
            assert_eq!(out.value_at(line), stock.value_at(line), "{key}");
        }
        let titles = g.coverage.get(Category::MissionTitles);
        assert_eq!(titles.left_for(Reason::RuntimeText), 2);
        let descs = g.coverage.get(Category::MissionDescriptions);
        assert_eq!(descs.left_for(Reason::RuntimeText), 2);
        // A normal title and description keep their text.
        assert_eq!(added(&g, &stock, "var_title"), " <EM4>[150 Rep]</EM4>");
        assert!(added(&g, &stock, "var_shared").contains("MISSION DETAILS"));
        // Text around the placeholders (" - ") is not a runtime value: unchanged behaviour.
        assert_eq!(
            added(&g, &stock, "var_mixed_title"),
            " <EM4>[100 Rep]</EM4>"
        );
        assert!(added(&g, &stock, "var_none").contains("MISSION DETAILS"));
    }

    mod spawns {
        use super::*;
        use starorg_core::model::{Ship, SpawnGroup, SpawnOption, SpawnRole, SpawnSlot};

        const SMALLEST: &str = "Missions/MissionType/Salvage/AvailableToSalvage/Smallest";
        const LARGE: &str = "Missions/MissionType/Salvage/AvailableToSalvage/Large";

        fn option(selector: &[&str], ships: &[&str], amount: f64) -> SpawnOption {
            SpawnOption {
                selector: selector.iter().map(|s| s.to_string()).collect(),
                applied: vec!["AI/Ship/SpawnFlags/PoweredOff".into()],
                amount,
                weight: 1.0,
                ships: ships.iter().map(|s| s.to_string()).collect(),
                ..Default::default()
            }
        }

        fn group(
            variable: &str,
            name: &str,
            role: SpawnRole,
            options: Vec<SpawnOption>,
        ) -> SpawnGroup {
            SpawnGroup {
                variable: variable.into(),
                name: name.into(),
                role,
                slots: vec![SpawnSlot { options }],
            }
        }

        fn salvage(name: &str, desc: &str, selector: &str, ships: &[&str]) -> Contract {
            let mut o = option(&[selector], ships, 1.0);
            o.damage = Some("salvagecontractor_lightdamage".into());
            o.applied
                .push("AI/CargoManifest/General/Value/LowValue".into());
            let mut c = contract(name, desc, 100.0);
            c.spawns = vec![group(
                "SalvageSpawnDescription_BP",
                "SalvageableShip",
                SpawnRole::Target,
                vec![o],
            )];
            c
        }

        /// Ships with filler name keys, and an unnamed (placeholder) one.
        fn ships(gd: &mut GameData) {
            for (class, key) in [
                ("FILL_Wasp_Unmanned_Salvage", Some("@var_ship_a")),
                ("FILL_Hornetfly", Some("@var_ship_b")),
                ("FILL_Moth", Some("@var_ship_c")),
                ("FILL_Barge", Some("@var_ship_d")),
                ("FILL_Template", Some("@LOC_PLACEHOLDER")),
            ] {
                let mut s = Ship {
                    record_name: format!("EntityClassDefinition.{class}"),
                    ..Default::default()
                };
                s.loc.name = key.map(str::to_string);
                gd.ships.push(s);
            }
        }

        fn run(contracts: Vec<Contract>, p: &Profile) -> (Generated, StockIni) {
            run_full(contracts, p, ships)
        }

        #[test]
        fn salvage_target_per_variant() {
            let (g, stock) = run(
                vec![
                    salvage(
                        "Var_Sv_VeryEasy",
                        "var_shared",
                        SMALLEST,
                        &["fill_wasp_unmanned_salvage"],
                    ),
                    salvage(
                        "Var_Sv_Easy",
                        "var_shared",
                        SMALLEST,
                        &["fill_wasp_unmanned_salvage"],
                    ),
                    salvage(
                        "Var_Sv_Hard",
                        "var_shared",
                        LARGE,
                        &["fill_barge", "fill_template"],
                    ),
                    // Every variant the same: one line.
                    salvage(
                        "Var_T_Easy",
                        "var_hard",
                        SMALLEST,
                        &["fill_wasp_unmanned_salvage"],
                    ),
                    salvage(
                        "Var_T_Hard",
                        "var_hard",
                        SMALLEST,
                        &["fill_wasp_unmanned_salvage"],
                    ),
                ],
                &Profile::default(),
            );
            let b = added(&g, &stock, "var_shared");
            assert!(
                b.contains(
                    "\\n\\n<EM3>SPAWNS</EM3>\\n<EM4>Salvage target (Very Easy, Easy):</EM4> Filler Wasp (smallest, light damage, cargo: low value)\\n<EM4>Salvage target (Hard):</EM4> Filler Barge (large, light damage, cargo: low value)\\n\\n<EM3>MISSION DETAILS</EM3>"
                ),
                "{b}"
            );
            let h = added(&g, &stock, "var_hard");
            assert!(
                h.contains("<EM3>SPAWNS</EM3>\\n<EM4>Salvage target:</EM4> Filler Wasp (smallest, light damage, cargo: low value)\\n\\n"),
                "{h}"
            );
        }

        #[test]
        fn waves_counts_caps_and_role_order() {
            let mut c = contract("Var_W_Easy", "var_shared", 100.0);
            let mut wave = option(
                &["AI/Faction/Criminal"],
                &[
                    "fill_wasp_unmanned_salvage",
                    "fill_hornetfly",
                    "fill_moth",
                    "fill_barge",
                ],
                2.0,
            );
            wave.applied = vec![
                "AI/SkillDefinitions/Description/HumanPilot40".into(),
                "AI/CargoManifest/General/Value/HighValue".into(),
            ];
            let mut wave2 = wave.clone();
            wave2.amount = 3.0;
            wave2.applied[0] = "AI/SkillDefinitions/Description/HumanPilot60".into();
            let mut friend = option(&["AI/Faction/Civilians"], &["fill_moth"], 1.0);
            friend.applied = vec!["AI/CargoManifest/General/PopulationVariation/Full Cargo".into()];
            c.spawns = vec![
                group("WaveShips_BP", "Wave1", SpawnRole::Hostile, vec![wave]),
                group("WaveShips_BP", "Wave2", SpawnRole::Hostile, vec![wave2]),
                group(
                    "AttackedShipSpawnDescriptions_BP",
                    "ShipToDefend",
                    SpawnRole::Escort,
                    vec![friend],
                ),
            ];
            let mut p = Profile::default();
            p.mission.max_list = 3;
            let (g, stock) = run(vec![c], &p);
            let b = added(&g, &stock, "var_shared");
            assert!(
                b.contains(
                    "<EM3>SPAWNS</EM3>\\n<EM4>Friendly:</EM4> Filler Moth (cargo: full cargo)\\n<EM4>Hostiles (Wave 1):</EM4> 2 ships · Filler Barge, Filler Hornetfly, Filler Moth and 1 more (pilot skill 40)\\n<EM4>Hostiles (Wave 2):</EM4> 3 ships · Filler Barge, Filler Hornetfly, Filler Moth and 1 more (pilot skill 60)\\n"
                ),
                "{b}"
            );
        }

        #[test]
        fn unresolved_options_say_what_the_game_picks_from() {
            let (g, stock) = run(
                vec![
                    salvage("Var_U_Easy", "var_shared", SMALLEST, &[]),
                    // Only a placeholder-named hull matched: as good as none.
                    salvage("Var_U2_Easy", "var_hard", LARGE, &["fill_template"]),
                ],
                &Profile::default(),
            );
            let b = added(&g, &stock, "var_shared");
            assert!(
                b.contains("<EM4>Salvage target:</EM4> picked by the game from Salvage › Available to salvage › Smallest (smallest, light damage, cargo: low value)\\n"),
                "{b}"
            );
            assert!(
                added(&g, &stock, "var_hard")
                    .contains("picked by the game from Salvage › Available to salvage › Large")
            );
        }

        #[test]
        fn ace_pilot_chance_per_variant_or_one_value() {
            let hostile = |name: &str, desc: &str, ace: Option<f64>| {
                let mut c = contract(name, desc, 100.0);
                c.spawns = vec![group(
                    "WaveShips_BP",
                    "Wave1",
                    SpawnRole::Hostile,
                    vec![option(&["AI/Faction/Criminal"], &["fill_moth"], 1.0)],
                )];
                c.ace_chance = ace;
                c
            };
            let (g, stock) = run(
                vec![
                    // Very Easy has none: left off.
                    hostile("Var_A_VeryEasy", "var_shared", None),
                    hostile("Var_A_Easy", "var_shared", Some(0.05)),
                    hostile("Var_A_Hard", "var_shared", Some(0.2)),
                    hostile("Var_A_Super", "var_shared", Some(0.33)),
                    // Every variant the same: one value.
                    hostile("Var_B_Easy", "var_hard", Some(0.25)),
                    hostile("Var_B_Hard", "var_hard", Some(0.25)),
                ],
                &Profile::default(),
            );
            let b = added(&g, &stock, "var_shared");
            assert!(
                b.contains("<EM4>Hostiles:</EM4> Filler Moth\\n<EM4>Ace pilot chance (Easy):</EM4> 5%\\n<EM4>Ace pilot chance (Hard):</EM4> 20%\\n<EM4>Ace pilot chance (Super):</EM4> 33%\\n"),
                "{b}"
            );
            let h = added(&g, &stock, "var_hard");
            assert!(h.contains("<EM4>Ace pilot chance:</EM4> 25%\\n"), "{h}");
            assert!(g.warnings.is_empty(), "{:?}", g.warnings);
            // No ace chance: no line.
            let (g, stock) = run(
                vec![hostile("Var_C_Easy", "var_shared", None)],
                &Profile::default(),
            );
            assert!(!added(&g, &stock, "var_shared").contains("Ace pilot"));
        }

        #[test]
        fn spawns_switch() {
            let mut p = Profile::default();
            p.mission.spawns = false;
            let (g, stock) = run(
                vec![salvage(
                    "Var_O_Easy",
                    "var_shared",
                    SMALLEST,
                    &["fill_wasp_unmanned_salvage"],
                )],
                &p,
            );
            assert!(!added(&g, &stock, "var_shared").contains("SPAWNS"));
        }

        fn hostile(name: &str, ships: &[&str], amount: f64) -> SpawnGroup {
            group(
                "WaveShips_BP",
                name,
                SpawnRole::Hostile,
                vec![option(&["AI/Faction/Criminal"], ships, amount)],
            )
        }

        #[test]
        fn variants_with_different_group_sets() {
            let base = |name: &str| {
                salvage(
                    name,
                    "var_shared",
                    SMALLEST,
                    &["fill_wasp_unmanned_salvage"],
                )
            };
            let mut easy = base("Var_G_Easy");
            easy.spawns.push(hostile("Wave1", &["fill_moth"], 1.0));
            let mut hard = base("Var_G_Hard");
            hard.spawns.push(hostile("Wave1", &["fill_moth"], 1.0));
            hard.spawns.push(hostile("Wave2", &["fill_barge"], 2.0));
            // Only one variant has hostiles, unnamed: no group name, no "none" for the other.
            let e2 = base("Var_Q2_Easy");
            let mut h2 = base("Var_Q2_Hard");
            h2.spawns
                .insert(0, hostile("", &["fill_moth", "fill_template"], 1.0));
            let (g, stock) = run_full(vec![easy, hard], &Profile::default(), ships);
            let b = added(&g, &stock, "var_shared");
            assert!(
                b.contains(
                    "<EM4>Salvage target:</EM4> Filler Wasp (smallest, light damage, cargo: low value)\\n<EM4>Hostiles (Wave 1):</EM4> Filler Moth\\n<EM4>Hostiles (Wave 2; Hard):</EM4> 2 ships · Filler Barge\\n\\n"
                ),
                "{b}"
            );
            assert!(!b.contains("none"), "{b}");
            let mut e2 = e2;
            e2.description_key = Some("@var_hard".into());
            h2.description_key = Some("@var_hard".into());
            let (g, stock) = run_full(vec![e2, h2], &Profile::default(), ships);
            let h = added(&g, &stock, "var_hard");
            assert!(
                h.contains("<EM4>Salvage target:</EM4> Filler Wasp (smallest, light damage, cargo: low value)\\n<EM4>Hostiles (Hard):</EM4> Filler Moth\\n"),
                "{h}"
            );
            assert!(
                !h.contains("none") && !h.contains(")) ") && !h.contains(") ("),
                "{h}"
            );
        }

        #[test]
        fn counts_weights_any_ship_and_unknown_tags() {
            let mut c = contract("Var_N_Easy", "var_shared", 100.0);
            // Two groups under one line in one contract: their ships add up.
            c.spawns = vec![
                hostile("Wave1", &["fill_moth"], 2.0),
                hostile("Wave1", &["fill_moth"], 2.0),
            ];
            // One option holds most of the weight.
            let mut heavy = option(&["AI/Faction/Civilians"], &["fill_moth"], 1.0);
            heavy.weight = 3.0;
            let light = option(&["AI/Faction/Civilians"], &["fill_barge"], 1.0);
            c.spawns.push(group(
                "AlliedSpawnDescriptions_BP",
                "Allies",
                SpawnRole::Escort,
                vec![light, heavy],
            ));
            // The catch-all selector, and a query of unknown tags only.
            c.spawns.push(group(
                "CargoShip_BP",
                "",
                SpawnRole::Cargo,
                vec![option(
                    &["Missions/VehicleType/Ship"],
                    &["fill_moth", "fill_barge"],
                    1.0,
                )],
            ));
            let mut unknown = option(&[], &[], 1.0);
            unknown.unknown = vec!["0000-dead".into()];
            c.spawns.push(group(
                "MissionTargets_BP",
                "Target",
                SpawnRole::Target,
                vec![unknown],
            ));
            let (g, stock) = run(vec![c], &Profile::default());
            let b = added(&g, &stock, "var_shared");
            assert!(
                b.contains(
                    "<EM3>SPAWNS</EM3>\\n<EM4>Target:</EM4> picked by the game\\n<EM4>Cargo ship:</EM4> any ship\\n<EM4>Friendly:</EM4> mostly Filler Moth; or Filler Barge\\n<EM4>Hostiles:</EM4> 4 ships · Filler Moth\\n"
                ),
                "{b}"
            );
            assert!(!b.contains("dead"), "{b}");
        }
    }
}

/// Owns blueprints by id only (as an import that matched ids does).
struct ById(&'static str);
impl starorg_core::enhance::owned::OwnedBlueprints for ById {
    fn owns(&self, bp: &starorg_core::enhance::owned::BlueprintRef<'_>) -> bool {
        bp.id.eq_ignore_ascii_case(self.0)
    }
    fn known(&self) -> bool {
        true
    }
}

/// The fixture plus two same-named blueprints (different ids) in two pools that two variants
/// of the bounty award: their bullets differ only in what is owned, so tracking ownership
/// splits one list into variant sections.
fn twin_variants() -> (GameData, StockIni) {
    let (gd, stock) = fixture();
    let mut v = serde_json::to_value(&gd).unwrap();
    let bps = v["blueprints"].as_array_mut().unwrap();
    let pistol = bps
        .iter()
        .find(|b| b["id"] == "bp-bp_craft_zeta_pistol_01")
        .unwrap()
        .clone();
    for n in ["1", "2"] {
        let mut b = pistol.clone();
        b["id"] = format!("bp-twin-{n}").into();
        b["recordName"] = format!("CraftingBlueprintRecord.BP_TWIN_{n}").into();
        bps.push(b);
    }
    let pools = v["blueprintPools"].as_array_mut().unwrap();
    for n in ["1", "2"] {
        pools.push(serde_json::json!({ "name": format!("BP_POOL_T{n}"), "blueprints": [{ "blueprint": format!("BP_TWIN_{n}") }] }));
    }
    for c in v["contracts"].as_array_mut().unwrap() {
        let pool = match c["debugName"].as_str() {
            Some("Zeta_Bounty_Easy") => "BP_POOL_T1",
            Some("Zeta_Bounty_Hard") => "BP_POOL_T2",
            _ => continue,
        };
        c["blueprintRewards"] = serde_json::json!([{ "chance": 0.5, "pool": pool }]);
    }
    (serde_json::from_value(v).unwrap(), stock)
}

/// Status asks for a re-apply on a new owned set only when `Profile::uses_owned`. For every
/// combination of the switches that touch ownership where it says no, every owned set writes
/// the same text; a generator that starts reading the owned set under another switch fails
/// here (the status would say "up to date" over changed text).
#[test]
fn uses_owned_matches_what_the_owned_set_changes() {
    for (gd, stock) in [fixture(), twin_variants()] {
        let sets: Vec<Box<dyn starorg_core::enhance::owned::OwnedBlueprints>> = vec![
            Box::new(NoneOwned),
            Box::new(owned()),
            Box::new(ById("bp-twin-1")),
            Box::new(OwnedList::from_names([
                "Filler pistol",
                "Filler rifle",
                "Filler Wall",
                "Filler lmg",
                "Filler Scatter",
            ])),
        ];
        let text = |g: &Generated| -> Vec<(usize, String)> {
            g.edits
                .iter()
                .map(|(l, e)| (*l, e.value(stock.value_at(*l).unwrap())))
                .collect()
        };
        let mut used = 0;
        for bits in 0..64u32 {
            let on = |i: u32| bits & (1 << i) != 0;
            let mut p = Profile {
                missions: on(0),
                ..Default::default()
            };
            p.mission.blueprints = on(1);
            p.mission.title_blueprint = on(2);
            p.mission.owned_marker = on(3);
            p.mission.missing_marker = on(4);
            p.mission.title_owned = on(5);
            let outs: Vec<_> = sets
                .iter()
                .map(|o| text(&generate(&gd, &stock, &p, o.as_ref())))
                .collect();
            let changes = outs.windows(2).any(|w| w[0] != w[1]);
            assert!(
                !changes || p.uses_owned(),
                "switches {bits:06b}: the owned set changes the text but uses_owned is false"
            );
            used += usize::from(changes);
        }
        assert!(used > 0, "some switches show ownership");
    }
}

/// The case the review found: list markers off, no title tag, `title_owned` on (its
/// default): bullets still track ownership, so two variants whose pools differ only in what is
/// owned get their own sections. That is a text change, and `uses_owned` says so.
#[test]
fn owned_set_splits_variants_without_markers() {
    let (gd, stock) = twin_variants();
    let mut p = Profile::default();
    p.mission.owned_marker = false;
    p.mission.missing_marker = false;
    p.mission.title_blueprint = false;
    assert!(p.mission.title_owned && p.uses_owned());
    let a = added(
        &generate(&gd, &stock, &p, &NoneOwned),
        &stock,
        "zeta_bounty_desc",
    );
    let b = added(
        &generate(&gd, &stock, &p, &ById("bp-twin-1")),
        &stock,
        "zeta_bounty_desc",
    );
    assert_ne!(a, b, "{a}\n---\n{b}");
}
