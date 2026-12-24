//! The app's Commodities screen, Mining tab (`mining_list`, `mining_detail`): every mineable
//! resource of the build with its places, quality per place, rock physics and the laser
//! estimate, typed in [`starorg_gamedata::query::mining`]. [`crate::tools::Tools`] builds the
//! index once per build (and again once `game-mining` or `game-weapons` is read, which
//! "Read game data" extracts with [`crate::tools::Tools::warm_mining`]).

use serde::{Deserialize, Serialize};
use serde_json::Value;
pub use starorg_gamedata::query::bodies::{GameBodies, PlaceBody};
pub use starorg_gamedata::query::commodities::{CommodityDataState, CommodityRef};
pub use starorg_gamedata::query::mined::MinedSpot;
use starorg_gamedata::query::mined::{MiningSpawns, ScanMatch, scan_lookup};
pub use starorg_gamedata::query::mining::*;
pub use starorg_gamedata::query::quality::{QualityRange, QualityStep};

/// `mining_list`: every mineral, by name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MiningDirectory {
    pub state: CommodityDataState,
    /// The build the data is of (`LIVE 4.10.201.48085`).
    pub build: Option<String>,
    pub minerals: Vec<MineralSummary>,
    /// `game-mining` (resistance, instability, charge window) was read.
    pub physics: bool,
    /// `game-weapons` (mining laser power) was read.
    pub lasers_read: bool,
    /// The S1 and S2 mining lasers' power range.
    pub lasers: Vec<LaserClass>,
    /// `game-mining-spawns` was read (else no body or belt is known yet).
    pub spawns_read: bool,
    /// `game-item-sources` was read (else no hand-placed spot is known yet).
    pub spots_read: bool,
    /// Every body and belt with the resources that spawn there ("By place").
    #[serde(default)]
    pub places: Vec<PlaceSummary>,
    /// Of the datasets above that were not read (spawns, spots, rock physics), one or more is
    /// cached but this version of the app cannot use it (another version read it, say):
    /// reading the game data again fixes it. Set by the caller.
    #[serde(default)]
    pub partial_outdated: bool,
}

/// `mining_detail`: one mineral, `None` when the id names none.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MiningInfo {
    pub state: CommodityDataState,
    pub mineral: Option<MineralDetail>,
}

/// `mining_scan`: what a scanned RS signature can be ([`starorg_gamedata::query::mined::scan_lookup`], the same answer the
/// MCP tool `scan_signature` gives).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MiningScan {
    /// `NotRead` while the mining spawns are not read.
    pub state: CommodityDataState,
    pub signature: f64,
    /// False: nothing adds up to the number, `matches` are the closest, nearest first.
    pub exact: bool,
    pub matches: Vec<MiningScanMatch>,
}

/// One reading of the number: `rocks` rocks of `rock_signature` each.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MiningScanMatch {
    pub rocks: u32,
    pub rock_signature: f64,
    /// The number asked minus `rocks` times `rock_signature`; `None` on an exact match.
    pub off: Option<f64>,
    /// `ship`, `vehicle` or `hand`.
    pub kind: Option<String>,
    pub tier: Option<String>,
    /// `asteroid` or `surface`, when every rock of this signature is of that one site.
    pub site: Option<String>,
    /// What the scanner calls the rocks that share the signature, and how many more names.
    pub names: Vec<String>,
    pub more_names: u32,
    /// The ores they can hold, the largest expected share first, and how many more.
    pub holds: Vec<String>,
    pub more_holds: u32,
}

impl From<ScanMatch> for MiningScanMatch {
    fn from(m: ScanMatch) -> Self {
        let more = |n: Option<usize>| n.map_or(0, |n| u32::try_from(n).unwrap_or(u32::MAX));
        MiningScanMatch {
            rocks: m.rocks,
            rock_signature: m.row.signature,
            off: m.off,
            kind: m.row.kind,
            tier: m.row.tier,
            site: m.row.site.map(str::to_owned),
            names: m.row.names,
            more_names: more(m.row.more_names),
            holds: m.row.holds,
            more_holds: more(m.row.more_holds),
        }
    }
}

/// Highest signature looked up: far over the largest cluster, so a slip of the finger is no
/// lookup.
pub const SCAN_MAX: f64 = 1_000_000.0;

/// `mining_scan` over a build's spawn data; a number that is not above 0 or over [`SCAN_MAX`]
/// matches nothing.
pub fn scan(spawns: &MiningSpawns, signature: f64) -> MiningScan {
    let ok = signature.is_finite() && signature > 0.0 && signature <= SCAN_MAX;
    let (matches, guess) = if ok {
        scan_lookup(spawns, signature)
    } else {
        (Vec::new(), false)
    };
    MiningScan {
        state: CommodityDataState::Ready,
        signature: if ok { signature } else { 0.0 },
        exact: !guess && !matches.is_empty(),
        matches: matches.into_iter().map(Into::into).collect(),
    }
}

/// `mining_scan` without the data.
pub fn empty_scan(state: CommodityDataState, signature: f64) -> MiningScan {
    MiningScan {
        state,
        signature: if signature.is_finite() {
            signature
        } else {
            0.0
        },
        exact: false,
        matches: Vec::new(),
    }
}

/// The list without a channel or before the game data is read.
pub fn empty_directory(state: CommodityDataState) -> MiningDirectory {
    MiningDirectory {
        state,
        build: None,
        minerals: Vec::new(),
        physics: false,
        lasers_read: false,
        lasers: Vec::new(),
        spawns_read: false,
        spots_read: false,
        places: Vec::new(),
        partial_outdated: false,
    }
}

/// The list of a built index.
pub fn directory(ix: &MiningIndex, build: Option<String>) -> MiningDirectory {
    MiningDirectory {
        state: CommodityDataState::Ready,
        build,
        minerals: ix.summaries(),
        physics: ix.physics,
        lasers_read: ix.lasers_read,
        lasers: ix.lasers.clone(),
        spawns_read: ix.spawns_read,
        spots_read: ix.spots_read,
        places: places(ix),
        partial_outdated: false,
    }
}

/// The rows of `v[key]` that parse; the rest are left out.
pub fn rows<T: serde::de::DeserializeOwned>(v: &Value, key: &str) -> Vec<T> {
    v.get(key)
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|r| serde_json::from_value(r.clone()).ok())
                .collect()
        })
        .unwrap_or_default()
}
