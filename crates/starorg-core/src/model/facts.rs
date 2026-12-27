//! Facts about items and commodities that come from the gamedata datasets: which ships a
//! paint fits, where a commodity is illegal, what a consumable does, what a worn item holds.
//! The neutral input of the `item-facts` generator (spec item-text-data).
//!
//! Like [`super::ObtainHints`], which carries it, it is filled by a caller that has the
//! datasets and holds names and numbers only, never CIG prose. Keys are entity classes or
//! resource names, lower case.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ItemFacts {
    /// Ships a paint fits, by paint class: display names, each once.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub paint_ships: BTreeMap<String, Vec<String>>,
    /// What the law says about a commodity, by resource name.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub law: BTreeMap<String, LawFact>,
    /// What eating, drinking or injecting the whole item does.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub consumables: BTreeMap<String, ConsumableFact>,
    /// Storage of a worn item, in micro-SCU.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub storage: BTreeMap<String, f64>,
}

impl ItemFacts {
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Entries in all four maps.
    pub fn len(&self) -> usize {
        self.paint_ships.len() + self.law.len() + self.consumables.len() + self.storage.len()
    }
}

/// Jurisdictions by display name. Only what a jurisdiction lists itself: whether it also
/// follows its parent's laws is not worked out.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LawFact {
    /// Where it is prohibited.
    pub illegal_in: Vec<String>,
    /// Where it is a controlled substance: the most SCU one may carry, and the places.
    pub limits: Vec<(f64, Vec<String>)>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ConsumableFact {
    pub hunger: Option<f64>,
    pub thirst: Option<f64>,
    pub health: Option<f64>,
    pub stun: Option<f64>,
    /// Added to the blood drug level.
    pub blood_drug: Option<f64>,
    /// Readable effect names, with seconds where the data gives a time.
    pub effects: Vec<(String, Option<f64>)>,
}

/// Which facts a profile asks for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FactsWanted {
    pub paint_ships: bool,
    pub law: bool,
    pub consumables: bool,
    pub storage: bool,
}

impl FactsWanted {
    pub fn any(self) -> bool {
        self.paint_ships || self.law || self.consumables || self.storage
    }
}
