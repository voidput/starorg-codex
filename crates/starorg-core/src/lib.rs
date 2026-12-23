//! Core model, INI handling, discovery and the `GameSource` trait.
//!
//! This crate links no GTK, Tauri or HTTP client (spec 3.1). It reaches StarBreaker only
//! through [`source::GameSource`] implementations.

pub mod appdirs;
pub mod apply;
pub mod assetcache;
pub mod background;
pub mod backup;
pub mod blueprints;
pub mod build;
pub mod cache;
pub mod canon;
pub mod config;
pub mod dev;
pub mod discovery;
pub mod enhance;
pub mod first_seen;
pub mod fleet;
pub mod fsutil;
pub mod groups;
pub mod gz;
pub mod hooks;
pub mod ini;
pub mod legacy;
pub mod lock;
pub mod memlimit;
pub mod merge;
pub mod model;
pub mod patch;
pub mod paths;
pub mod running;
pub mod selfexe;
pub mod source;
pub mod starorg;
pub mod state;
pub mod storage;
pub mod telemetry;
pub mod usercfg;
pub mod validate;

/// Version of the generated text. `applied.json` records it; status reports
/// `Stale (enhancer update)` when the recorded one differs, so users re-apply after an
/// update that changes what is written.
///
/// **Bump only when the generated text changes for the same inputs** (same game data,
/// settings, patches, overrides, owned blueprints, ship names): a new or changed enhancement,
/// a changed default of a setting, a fix in the text or the merge. Do not bump for app
/// releases that leave the output as it was; the app version is recorded for information
/// only. Manifests written before this field existed (0.1.0) read as version 1.
///
/// History: 1 = 0.1.0; 2 = no stats in shared `LOC_*` sentinels or placeholder text;
/// 3 = same-named blueprints: ownership per blueprint, no false `[Owned]`/`[BP Owned]`;
/// 4 = `[Owned]` coloured by default (EM4, the game's blue);
/// 5 = quest items: `Used in:` hints from real mission references and the built-in
/// `quest-items` patch (Vanduul-Tech Smugglers hints);
/// 6 = obtain hints: WHERE TO GET blocks (on in Recommended), extending stat blocks;
/// 7 = missing names: added keys for entity names stock lacks (curated names from the
/// built-in `missing-names` patch, a tidier readable fallback), and generated text never
/// brings a raw `@key` or a placeholder;
/// 8 = commodity sell prices: the WHERE TO GET `sell` line (on in Everything);
/// 9 = missing descriptions: a sibling's stock description (colour paragraph cut) for
/// description keys stock lacks or holds as a placeholder, with stats and WHERE TO GET on it;
/// 10 = ore quality in WHERE TO GET for Aluminum and Stileron ore (the spawn data spells them
/// `aluminium_ore` and `sileron_ore`, which matched no resource before);
/// 11 = per-variant MISSION DETAILS: values per difficulty/rank/standing/system when a shared
/// description's variants differ, the reputation faction, `Systems:` and `Shared text:` (shown
/// on N contracts, labelled by the kind that split a line).
/// 12 = SPAWNS in mission descriptions: the ships a contract spawns (salvage targets,
/// hostiles, ships to protect), from its spawn groups and the vehicles their tags match.
/// 13 = WHERE TO GET on ship components, ship weapons and missiles has no EM tags: the
/// vehicle loadout screen prints them as written.
/// 14 = MISSION DETAILS: reputation needed as a number next to the standing (`Requires:`)
/// the crime-stat range a contract is offered in (`CrimeStat:`), `Cooldown:` and `Respawn:`; intro contracts get
/// the same blocks, and their item rewards count for WHERE TO GET `Reward:`.
/// 15 = `Self-repair:` line in component and ship weapon stat blocks: the seconds one
/// self-repair takes (`repair_time`, on in Recommended and Everything since 16, off in Minimal; lines
/// `components.repair` and `ship_weapons.repair`), and the optional `repair` element of the
/// component name tag.
/// 16 = the `Self-repair:` line is on in the Recommended preset (it was off there).
/// 17 = a stock value that is only `~mission(...)` placeholders (the game fills it in at run
/// time, e.g. `Local_description`) is left as stock: no title tags, MISSION DETAILS or other
/// text on it (blank Local mission titles and objectives in game).
/// 18 = every faction's reputation in MISSION DETAILS: one `Reputation (Faction):` line per
/// faction a contract pays (guild before company), on-success losses as `Reputation loss
/// (Faction):`, one `Failure (Faction):` line each when several lose; the `[N Rep]` title tag
/// shows the largest gain of any faction.
/// 19 = two reputation settings, on by default (spec mission-rep-toggles): the `[N Rep]` title
/// tag shows each faction's gain when they differ (`[250 / 425 Rep]`, guild first;
/// `title_rep_factions`), and MISSION DETAILS gets an `Affinity (Faction):` line for the
/// affinity scope, the reputation line and title tag counting the standing scope only
/// (`rep_affinity`; a contract that gains no standing keeps its tag from the affinity). Both
/// off: the text of 18.
/// 20 = `[BP Owned]` (`title_owned`) is on by default: a title whose every awardable blueprint
/// is owned reads `[BP Owned]` in place of `[BP]` / `[BP?]` once an owned set is known; and the
/// WHERE TO GET `Carried by:` line (`obtain.carried`, on wherever WHERE TO GET is): the NPC
/// groups whose bodies can hold the item (loadout or body loot), odds per body in Detailed. Stat
/// blocks, WHERE TO GET and contract title tags no longer go into a key the game shows as an
/// entity's name (an item whose description reference points at its name key, a contract title
/// key that also names a vehicle; coverage reason `name-key`): that name reads as stock again,
/// and an item takes its name tag. Variants sharing a description key whose `Carried by:` lines
/// differ show the groups all of them share, so the shared WHERE TO GET block is written again
/// (it was left stock as contested). A `<-=MISSING=->` description gets no stat block.
pub const OUTPUT_VERSION: u32 = 20;
