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
pub mod lab;
pub mod lock;
pub mod memlimit;
pub mod merge;
pub mod model;
pub mod old_folders;
pub mod palette;
pub mod patch;
pub mod patch_news;
pub mod paths;
pub mod relay_plugin;
pub mod running;
pub mod schema_corrections;
pub mod selfexe;
pub mod source;
pub mod starorg;
pub mod state;
pub mod storage;
pub mod telemetry;
pub mod timers;
pub mod usercfg;
pub mod validate;

/// Version of the generated text. `applied.json` records it; status reports
/// `Stale (enhancer update)` when the recorded one differs, so users re-apply after an
/// update that changes what is written. A bump needs an [`OUTPUT_NOTES`] entry.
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
/// 21 = items whose name key ends in `,P` (or is otherwise not the exact key the record names)
/// read their real name from the game's files, as the published data has it. About 125 armour,
/// clothing and undersuit descriptions gain WHERE TO GET lines (`Loot:`, `Buy:`, `Carried by:`)
/// they were left out of for having no name, and the `Carried by:` counts include those items.
/// Only where the game data is read on this computer; text made from published data is the same.
/// 22 = five kinds of lines, each its own setting, on in Everything only (spec
/// item-text-data): bombs, bomb slots, launch delay and countermeasures in stat blocks
/// (`ordnance`), `Fits:` on paints (`paint_ships`), `Illegal in:` and `Controlled:` on
/// commodities (`law`), `Restores:` and `Effects:` on consumables (`consumables`), `Storage:`
/// on armour and clothing (`containers`).
pub const OUTPUT_VERSION: u32 = 22;

/// What is new in the generated text, per [`OUTPUT_VERSION`], in words for players: status
/// shows them under the `enhancer update` reason ([`output_notes`]). Every version above 1
/// needs an entry; a bump without one fails `output_notes_cover_every_version`. Say only what
/// the history above supports.
pub const OUTPUT_NOTES: &[(u32, &[&str])] = &[
    (2, &["No stat blocks on shared placeholder text"]),
    (
        3,
        &["[Owned] and [BP Owned] count each blueprint when several share a name"],
    ),
    (4, &["[Owned] is coloured (the game's blue) by default"]),
    (5, &["Quest items say which missions use them (Used in:)"]),
    (6, &["WHERE TO GET blocks on items (on in Recommended)"]),
    (
        7,
        &["Names for items the game leaves unnamed; no raw @keys or placeholders"],
    ),
    (
        8,
        &["WHERE TO GET sell prices for commodities (on in Everything)"],
    ),
    (
        9,
        &["Descriptions for items the game leaves without one, taken from a sibling item"],
    ),
    (
        10,
        &["WHERE TO GET ore quality for Aluminum and Stileron ore"],
    ),
    (
        11,
        &["MISSION DETAILS: values per difficulty, rank, standing and system"],
    ),
    (12, &["SPAWNS: the ships a contract spawns"]),
    (
        13,
        &[
            "WHERE TO GET on ship components, ship weapons and missiles without colour tags (the loadout screen printed them)",
        ],
    ),
    (
        14,
        &["MISSION DETAILS: reputation needed, CrimeStat range, cooldown and respawn times"],
    ),
    (
        15,
        &["Self-repair time in component and ship weapon stat blocks"],
    ),
    (16, &["The Self-repair line is on in Recommended"]),
    (
        17,
        &["Contract text the game fills in while playing is left as stock (no blank Local titles)"],
    ),
    (
        18,
        &["MISSION DETAILS: every faction's reputation, losses and failures"],
    ),
    (
        19,
        &["[N Rep] shows each faction's gain; Affinity lines in MISSION DETAILS"],
    ),
    (
        20,
        &[
            "[BP Owned] on contract titles when you own every blueprint",
            "Carried by: which NPC groups carry an item",
            "Stat blocks and WHERE TO GET no longer land inside an item's or vehicle's name",
        ],
    ),
    (
        21,
        &["WHERE TO GET on about 125 more armour and clothing items"],
    ),
    (
        22,
        &[
            "Bombs, bomb racks and countermeasures in stat blocks (on in Everything)",
            "Ships a paint fits, where goods are illegal, what food and medicine do, storage of clothing (on in Everything)",
        ],
    ),
];

/// The [`OUTPUT_NOTES`] lines of the versions in `(from, to]`, newest version first.
pub fn output_notes(from: u32, to: u32) -> Vec<&'static str> {
    OUTPUT_NOTES
        .iter()
        .rev()
        .filter(|(v, _)| *v > from && *v <= to)
        .flat_map(|(_, lines)| lines.iter().copied())
        .collect()
}

/// [`output_notes`] cut to at most `max` lines at a version boundary (a version's lines stay
/// together; the newest version is always whole), and how many lines were left out.
pub fn output_notes_capped(from: u32, to: u32, max: usize) -> (Vec<&'static str>, usize) {
    let mut out: Vec<&'static str> = Vec::new();
    let mut left = 0;
    for (v, lines) in OUTPUT_NOTES.iter().rev() {
        if *v <= from || *v > to {
            continue;
        }
        if left == 0 && (out.is_empty() || out.len() + lines.len() <= max) {
            out.extend(lines.iter().copied());
        } else {
            left += lines.len();
        }
    }
    (out, left)
}

#[cfg(test)]
mod output_notes_tests {
    use super::*;

    /// Bumping [`OUTPUT_VERSION`] needs a line in [`OUTPUT_NOTES`] saying what is new.
    #[test]
    fn output_notes_cover_every_version() {
        let versions: Vec<u32> = OUTPUT_NOTES.iter().map(|(v, _)| *v).collect();
        assert_eq!(
            versions,
            (2..=OUTPUT_VERSION).collect::<Vec<_>>(),
            "one OUTPUT_NOTES entry per OUTPUT_VERSION above 1, in order"
        );
        for (v, lines) in OUTPUT_NOTES {
            assert!(!lines.is_empty(), "version {v} has no notes");
            for l in *lines {
                assert!(!l.trim().is_empty() && l.len() <= 120, "{v}: {l:?}");
            }
        }
    }

    #[test]
    fn output_notes_take_the_versions_after_the_recorded_one() {
        assert!(output_notes(OUTPUT_VERSION, OUTPUT_VERSION).is_empty());
        let one = output_notes(19, 20);
        assert_eq!(one.len(), 3);
        assert_eq!(
            one[0],
            "[BP Owned] on contract titles when you own every blueprint"
        );
        // The cap keeps a version's lines together: 20 (3 lines) fits, 19 + 18 do not both.
        let (shown, left) = output_notes_capped(17, 20, 4);
        assert_eq!((shown.len(), left), (4, 1));
        let (shown, left) = output_notes_capped(18, 20, 3);
        assert_eq!((shown.len(), left), (3, 1), "19 is not cut into");
        let (shown, left) = output_notes_capped(1, 20, 5);
        assert_eq!(shown.len() + left, output_notes(1, 20).len());
        assert!(shown.len() <= 5);
        assert_eq!(
            output_notes_capped(19, 20, 1).0.len(),
            3,
            "the newest version whole"
        );
        let two = output_notes(18, 20);
        assert_eq!(two.len(), 4);
        assert_eq!(two[3], OUTPUT_NOTES[17].1[0], "newest first");
    }
}
