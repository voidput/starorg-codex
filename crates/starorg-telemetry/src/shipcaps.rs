//! Ship capabilities (can this ship mine, salvage, refuel ...) from the game data already in
//! memory: a port of `derive_caps` and the variant merge of sc-telemetry `shipcaps.py`.
//!
//! The game answers OK to `v_set_mining_mode` and the other operator modes even on hulls
//! without the hardware, and telemetry lists only guns, so capability comes from game data.
//! Pure: no files, no environment variable, no cache and no download (the source's file
//! candidates, mtime polling, cache file and hub fetch are not ported). Keyed like the
//! source: telemetry `vehicle.state.class_name` == record name minus
//! `EntityClassDefinition.`. Not ported either: the salvage dataset's ship list and an
//! upstream `capabilities` object (codex's ship model carries neither).

use crate::controls::CapLookup;
use serde::{Deserialize, Serialize};
use starorg_core::model::Ship;
use std::collections::BTreeMap;

/// Capability names, in the source's order. `cargo_scu` rides along as a number.
pub const CAPS: [&str; 11] = [
    "mining", "salvage", "refuel", "tractor", "guns", "scan", "quantum", "qed", "emp", "missiles",
    "cargo",
];

const RECORD_PREFIX: &str = "EntityClassDefinition.";

/// What a ship class can do. `false` means "not in the game data", not "proven absent".
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct ShipCaps {
    pub mining: bool,
    pub salvage: bool,
    pub refuel: bool,
    pub tractor: bool,
    pub guns: bool,
    pub scan: bool,
    pub quantum: bool,
    /// Quantum enforcement (interdiction).
    pub qed: bool,
    pub emp: bool,
    pub missiles: bool,
    pub cargo: bool,
    /// Total cargo in SCU, 2 decimals, when the data has it.
    pub cargo_scu: Option<f64>,
}

impl ShipCaps {
    /// A capability by name; `None` for a name that is not one.
    pub fn get(&self, cap: &str) -> Option<bool> {
        Some(match cap {
            "mining" => self.mining,
            "salvage" => self.salvage,
            "refuel" => self.refuel,
            "tractor" => self.tractor,
            "guns" => self.guns,
            "scan" => self.scan,
            "quantum" => self.quantum,
            "qed" => self.qed,
            "emp" => self.emp,
            "missiles" => self.missiles,
            "cargo" => self.cargo,
            _ => return None,
        })
    }

    /// Two variants sharing a class: a capability is there if either has it; the larger SCU.
    pub fn merge(self, o: Self) -> Self {
        Self {
            mining: self.mining || o.mining,
            salvage: self.salvage || o.salvage,
            refuel: self.refuel || o.refuel,
            tractor: self.tractor || o.tractor,
            guns: self.guns || o.guns,
            scan: self.scan || o.scan,
            quantum: self.quantum || o.quantum,
            qed: self.qed || o.qed,
            emp: self.emp || o.emp,
            missiles: self.missiles || o.missiles,
            cargo: self.cargo || o.cargo,
            cargo_scu: match (self.cargo_scu, o.cargo_scu) {
                (Some(a), Some(b)) => Some(a.max(b)),
                (a, b) => a.or(b),
            },
        }
    }
}

impl CapLookup for ShipCaps {
    fn cap(&self, name: &str) -> Option<bool> {
        self.get(name)
    }
}

/// `EntityClassDefinition.RSI_Perseus` -> `RSI_Perseus` (== telemetry `class_name`).
pub fn class_of(record_name: &str) -> Option<&str> {
    let r = record_name.trim();
    (!r.is_empty()).then(|| r.strip_prefix(RECORD_PREFIX).unwrap_or(r))
}

fn positive(v: Option<f64>) -> bool {
    v.is_some_and(|n| n > 0.0)
}

/// One ship's capabilities from its stock loadout. `role` is the ship's role text when the
/// caller has it resolved (`Light Mining`); without it the role loc key is searched instead.
pub fn derive(ship: &Ship, role: Option<&str>) -> ShipCaps {
    let role = role
        .or(ship.loc.role.as_deref())
        .unwrap_or("")
        .to_lowercase();
    let lo = ship.loadout.clone().unwrap_or_default();
    let has_type = |t: &str| lo.weapons.iter().any(|w| w.item_type.as_deref() == Some(t));
    let cargo_scu = ship
        .totals
        .as_ref()
        .and_then(|t| t.cargo_scu)
        .filter(|n| *n > 0.0)
        .map(|n| (n * 100.0).round() / 100.0);
    ShipCaps {
        mining: has_type("WeaponMining") || role.contains("mining"),
        // not weapon names: "Salvaged Repeater" is a gun
        salvage: role.contains("salvage"),
        refuel: role.contains("refuel"),
        tractor: has_type("TractorBeam"),
        guns: has_type("WeaponGun") || positive(lo.turrets),
        scan: !lo.radars.is_empty(),
        quantum: !lo.quantum_drives.is_empty(),
        qed: !lo.quantum_enforcement.is_empty(),
        emp: has_type("EMP"),
        missiles: positive(lo.missile_racks),
        cargo: cargo_scu.is_some() || !lo.cargo_grids.is_empty(),
        cargo_scu,
    }
}

/// Capabilities per ship class (variants sharing a class merged).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CapTable(BTreeMap<String, ShipCaps>);

impl CapTable {
    /// From ships and their resolved role text (when known).
    pub fn build<'a>(ships: impl IntoIterator<Item = (&'a Ship, Option<&'a str>)>) -> Self {
        let mut t: BTreeMap<String, ShipCaps> = BTreeMap::new();
        for (ship, role) in ships {
            let Some(cls) = class_of(&ship.record_name) else {
                continue;
            };
            let caps = derive(ship, role);
            t.entry(cls.to_owned())
                .and_modify(|c| *c = c.merge(caps))
                .or_insert(caps);
        }
        Self(t)
    }

    /// The capabilities of a telemetry `class_name`, if the game data knows the class.
    pub fn get(&self, class_name: &str) -> Option<&ShipCaps> {
        self.0.get(class_name)
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[cfg(test)]
mod tests {
    //! Ports of sc-telemetry `tests/test_shipcaps.py` (derivation cases). Synthetic ships.
    use super::*;
    use starorg_core::model::{Loadout, LoadoutItem, Totals};

    fn item(ty: &str) -> LoadoutItem {
        LoadoutItem {
            item: format!("TEST_{ty}"),
            item_type: Some(ty.into()),
            ..Default::default()
        }
    }

    fn plain(name: &str) -> LoadoutItem {
        LoadoutItem {
            item: name.into(),
            ..Default::default()
        }
    }

    fn ship(cls: &str, lo: Option<Loadout>, scu: Option<f64>) -> Ship {
        Ship {
            record_name: format!("EntityClassDefinition.{cls}"),
            loadout: lo,
            totals: scu.map(|s| Totals {
                cargo_scu: Some(s),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    fn miner() -> Ship {
        ship(
            "TEST_Miner",
            Some(Loadout {
                weapons: vec![item("WeaponMining"), item("WeaponGun")],
                radars: vec![plain("RADR_X")],
                quantum_drives: vec![plain("QDRV_X")],
                turrets: Some(3.0),
                ..Default::default()
            }),
            None,
        )
    }

    fn gunship() -> Ship {
        let mut gun = item("WeaponGun");
        gun.item = "TEST_Salvaged_Repeater".into();
        ship(
            "TEST_Gunship",
            Some(Loadout {
                weapons: vec![gun, item("EMP")],
                missile_racks: Some(2.0),
                quantum_enforcement: vec![plain("QED_X")],
                radars: vec![plain("R")],
                ..Default::default()
            }),
            None,
        )
    }

    #[test]
    fn class_of_strips_the_record_prefix() {
        assert_eq!(
            class_of("EntityClassDefinition.TEST_Ship"),
            Some("TEST_Ship")
        );
        assert_eq!(class_of("TEST_Other"), Some("TEST_Other"));
        assert_eq!(class_of("  "), None);
        assert_eq!(class_of(""), None);
    }

    #[test]
    fn derive_miner_gunship_salvager_tanker() {
        let m = derive(&miner(), Some("Light Mining"));
        assert!(m.mining && m.guns && m.scan && m.quantum);
        assert!(!(m.salvage || m.refuel || m.tractor || m.qed || m.emp || m.missiles || m.cargo));
        assert_eq!(m.cargo_scu, None);
        let g = derive(&gunship(), Some("Heavy Gunship"));
        assert!(g.guns && g.emp && g.missiles && g.qed && !g.mining);
        assert!(
            !g.salvage,
            "a salvaged repeater is a gun, not a salvage head"
        );
        let salvager = ship(
            "TEST_Salvager",
            Some(Loadout {
                weapons: vec![item("TractorBeam")],
                cargo_grids: vec![plain("GRID")],
                ..Default::default()
            }),
            Some(12.0),
        );
        let s = derive(&salvager, Some("Light Salvage"));
        assert!(s.salvage && s.tractor && s.cargo && !s.guns);
        assert_eq!(s.cargo_scu, Some(12.0));
        let tanker = ship(
            "TEST_Tanker",
            Some(Loadout {
                cargo_grids: vec![plain("GRID")],
                ..Default::default()
            }),
            None,
        );
        let t = derive(&tanker, Some("Heavy Refueling"));
        assert!(t.refuel && t.cargo);
        assert_eq!(t.cargo_scu, None, "a grid without an SCU total");
        assert_eq!(
            derive(&ship("TEST_Bare", None, None), None),
            ShipCaps::default()
        );
        assert_eq!(
            derive(&ship("TEST_Odd", None, Some(1.234_567)), None).cargo_scu,
            Some(1.23)
        );
    }

    #[test]
    fn role_only_mining_and_role_loc_key_fallback() {
        let roc = ship("TEST_Roc", Some(Loadout::default()), None);
        assert!(derive(&roc, Some("Mining")).mining);
        let mut keyed = roc.clone();
        keyed.loc.role = Some("@vehicle_focus_mining".into());
        assert!(derive(&keyed, None).mining);
        assert!(
            !derive(&keyed, Some("Freight")).mining,
            "resolved text wins over the key"
        );
    }

    #[test]
    fn table_merges_variants_by_class() {
        let a = ship(
            "TEST_Miner",
            Some(Loadout {
                weapons: vec![item("WeaponGun")],
                ..Default::default()
            }),
            None,
        );
        let b = ship("TEST_Miner", miner().loadout, Some(4.0));
        let junk = Ship::default();
        let t = CapTable::build([
            (&a, None),
            (&b, Some("Starter")),
            (&gunship(), None),
            (&junk, None),
        ]);
        assert_eq!(t.len(), 2);
        let e = t.get("TEST_Miner").unwrap();
        assert!(e.guns && e.mining && e.cargo);
        assert_eq!(e.cargo_scu, Some(4.0));
        assert!(t.get("TEST_Unknown").is_none());
        assert_eq!(e.cap("mining"), Some(true));
        assert_eq!(e.cap("nonsense"), None);
        for c in CAPS {
            assert!(e.get(c).is_some(), "{c}");
        }
    }
}
