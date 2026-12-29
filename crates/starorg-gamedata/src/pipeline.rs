//! Records -> scoped domains -> datasets (port of the parse half of
//! `sc-gamedata/src/pipeline.ts`).
//!
//! `sc-gamedata` first runs `starbreaker dcb extract --filter <glob>` once per filter of
//! every registered domain, then hands each domain the extracted records its own filters
//! match. Both steps matter for an exact match and both are reproduced by [`scope`]:
//!
//! 1. extraction: StarBreaker's `glob_match`, **case-sensitive**, against the DataCore
//!    file name *with* its `.xml` extension, over the union of every TypeScript domain's
//!    filters ([`GOLDEN_EXTRACTION_FILTERS`]);
//! 2. scoping: `sc-gamedata`'s own glob, **case-insensitive**, against the record path
//!    *without* extension, over the domain's filters.

use crate::domain::{DeclaredFiles, Domain, DomainError, FileSource, ParseContext, declared_files};
use crate::glob::{Glob, matches_any};
use crate::localization::Localization;
use crate::output;
use crate::records::{GameRecord, RecordSet, RecordSource, file_order};
use rayon::prelude::*;
use serde_json::Value;

/// Every filter of every domain in the `sc-gamedata` registry that produced the golden
/// dumps (build 4.10.200.58746), i.e. everything its extraction pulled from the DataCore,
/// plus the filters of domains sc-gamedata added since (`game-bodies`: the room air,
/// `roomsystem/atmospherestatetemplates`, `gascompositiontemplates`, `gasparams`, and the
/// planet class in `entities/environment`; `game-wikelo-trades`: the faction records of its
/// reputation rewards, `factions/factionreputation`, and the blueprint pools it names, `crafting/blueprintrewards`;
/// `game-contracts`: the localities contracts require, `missiondata/pu_missionlocality`). No other ported domain's filters reach those.
/// A ported domain's `filters()` must be a subset; a test checks the registry.
pub const GOLDEN_EXTRACTION_FILTERS: &[&str] = &[
    "**/ammoparams/**",
    "**/cargomanifest/**",
    "**/commodityconfiguration/**",
    "**/consumabletypesdatabase/**",
    "**/contracts/contractgenerator/**",
    "**/contracts/contractscenarios/**",
    "**/contracts/contracttemplates/**",
    "**/crafting/**",
    "**/crafting/blueprintrewards/**",
    "**/crafting/globalparams/**",
    "**/crafting/qualitydistribution/**",
    "**/crafting/qualityquantization/**",
    "**/damage/**",
    "**/entities/commodities/**",
    "**/entities/environment/**",
    "**/entities/groundvehicles/**",
    "**/entities/mineable/**",
    "**/entities/monitoredzone",
    "**/entities/scitem/**",
    "**/entities/scitem/carryables/**",
    "**/entities/scitem/carryables/1h/**",
    "**/entities/scitem/characters/human/**",
    "**/entities/scitem/characters/human/armor/**",
    "**/entities/scitem/characters/human/clothing/**",
    "**/entities/scitem/characters/human/starwear/**",
    "**/entities/scitem/consumables/**",
    "**/entities/scitem/doors/**",
    "**/entities/scitem/ships/**",
    "**/entities/scitem/ships/weapons/**",
    "**/entities/scitem/vehicles/**",
    "**/entities/scitem/weapons/**",
    "**/entities/spaceships/**",
    "**/factions/factionreputation/**",
    "**/globalcargoloadingparams/**",
    "**/globalquantumdriveparams/**",
    "**/globalshopparams/**",
    "**/harvestable/**",
    "**/inventorycontainers/**",
    "**/lawsystem/infractiondefinitions/**",
    "**/lawsystem/jurisdictions/**",
    "**/lootgeneration/**",
    "**/mining/**",
    "**/mission_entities/monitorzonejammer",
    "**/missionbroker/**",
    "**/missiondata/pu_missionlocality/**",
    "**/refiningprocess/**",
    "**/reputation/**",
    "**/resourcetypedatabase/**",
    "**/roomsystem/atmospherestatetemplates/**",
    "**/roomsystem/gascompositiontemplates/**",
    "**/roomsystem/gasparams/**",
    "**/scitemmanufacturer/**",
    "**/sglobalsalvagerepairbeamparams/**",
    "**/starmap/**",
    "**/starmap/pu/*",
    "**/starmapamenitytypes/**",
    "**/starmapobject/**",
    "**/tagdatabase/**",
    "**/vehiclesalvageglobalparams/**",
];

/// Filters of the domains this repository adds beyond `sc-gamedata` (no golden dump to
/// match), extracted on top of [`GOLDEN_EXTRACTION_FILTERS`]. No ported domain's own filters
/// reach these paths, so they change no ported dataset (a test checks).
pub const NATIVE_EXTRACTION_FILTERS: &[&str] = &["**/actor/actors/**", "**/loadoutkits/**"];

/// Indices (into `source.metas()`) of the records a domain with `filters` is handed, in
/// `sc-gamedata` load order.
pub fn scope(source: &dyn RecordSource, filters: &[&str]) -> Vec<usize> {
    let extracted: Vec<Glob> = GOLDEN_EXTRACTION_FILTERS
        .iter()
        .chain(NATIVE_EXTRACTION_FILTERS)
        .map(|g| Glob::case_sensitive(g))
        .collect();
    let own: Vec<Glob> = filters.iter().map(|g| Glob::new(g)).collect();
    let metas = source.metas();
    let mut picked: Vec<usize> = (0..metas.len())
        .into_par_iter()
        .filter(|&i| {
            let m = &metas[i];
            extracted.iter().any(|g| g.is_match(&m.file_name)) && matches_any(&m.record_path, &own)
        })
        .collect();
    picked.sort_by(|&a, &b| file_order(&metas[a].record_path, &metas[b].record_path));
    picked
}

/// Load the scoped records (in parallel). Records that fail to export or are not
/// envelopes are skipped with a warning, as `loadRecords` skips unreadable files.
pub fn load(source: &dyn RecordSource, indices: &[usize]) -> (RecordSet, Vec<String>) {
    load_pruned(source, indices, &|_| {})
}

/// [`load`], passing each record through `prune` as soon as it is read, so only the pruned
/// records are ever held together ([`Domain::prune`]).
pub fn load_pruned(
    source: &dyn RecordSource,
    indices: &[usize],
    prune: &(dyn Fn(&mut GameRecord) + Sync),
) -> (RecordSet, Vec<String>) {
    let loaded: Vec<Result<Option<GameRecord>, String>> = indices
        .par_iter()
        .map(|&i| {
            source.load(i).map(|r| {
                r.map(|mut r| {
                    prune(&mut r);
                    r
                })
            })
        })
        .collect();
    let mut records = Vec::with_capacity(loaded.len());
    let mut warnings = Vec::new();
    for (r, &i) in loaded.into_iter().zip(indices) {
        match r {
            Ok(Some(rec)) => records.push(rec),
            Ok(None) => {}
            Err(e) => warnings.push(format!("{}: {e}", source.metas()[i].name)),
        }
    }
    (RecordSet::new(records), warnings)
}

/// Everything a run needs besides the domains.
pub struct Game<'a> {
    pub records: &'a dyn RecordSource,
    pub localization: &'a Localization,
    pub files: &'a dyn FileSource,
    /// `_build` (from `build_manifest.id`); omitted from the header when `None`.
    pub build: Option<String>,
}

/// One dataset, ready to write.
pub struct Dataset {
    /// `game-manufacturers`
    pub name: &'static str,
    /// The full file content as a value (header included).
    pub value: Value,
    pub warnings: Vec<String>,
}

impl Dataset {
    /// The file text, exactly as `sc-gamedata` writes it.
    pub fn to_json(&self) -> String {
        output::to_js_json(&self.value)
    }
}

/// Run one domain. It sees only the archive files it declares; reading another, or one that
/// does not match its checksum, is an error, never a dataset with a hole.
pub fn run(domain: &dyn Domain, game: &Game<'_>, extracted: &str) -> Result<Dataset, DomainError> {
    let indices = scope(game.records, domain.filters());
    let (set, mut warnings) = load_pruned(game.records, &indices, &|r| domain.prune(r));
    if set.is_empty() {
        warnings.push(format!(
            "{}: none of the loaded records match its filters ({}).",
            domain.name(),
            domain.filters().join(", ")
        ));
    }
    if domain.needs_localization() && game.localization.is_empty() {
        warnings.push(format!(
            "{}: no localization loaded, so display names will come out as @keys.",
            domain.name()
        ));
    }
    let files = DeclaredFiles::new(game.files, &declared_files(domain));
    let ctx = ParseContext::new(&set, game.localization, &files);
    let body = domain.parse(&ctx);
    files.check()?;
    let body = body?;
    warnings.extend(ctx.take_warnings());
    warnings.extend(empty_collection_warnings(domain.name(), &body));
    Ok(Dataset {
        name: domain.name(),
        value: output::envelope(body, extracted, game.build.as_deref()),
        warnings,
    })
}

/// The pipeline's "silent empties are how bad data ships" warnings.
fn empty_collection_warnings(name: &str, body: &serde_json::Map<String, Value>) -> Vec<String> {
    let counts: Vec<(&String, usize)> = body
        .iter()
        .filter(|(k, _)| k.as_str() != "summary")
        .filter_map(|(k, v)| match v {
            Value::Array(a) => Some((k, a.len())),
            Value::Object(o) => Some((k, o.len())),
            _ => None,
        })
        .collect();
    if counts.iter().all(|(_, n)| *n == 0) {
        return vec![format!(
            "{name}: produced no data at all. Its record selectors likely no longer match."
        )];
    }
    let empty: Vec<&str> = counts
        .iter()
        .filter(|(_, n)| *n == 0)
        .map(|(k, _)| k.as_str())
        .collect();
    if empty.is_empty() {
        Vec::new()
    } else {
        vec![format!("{name}: empty collection(s): {}", empty.join(", "))]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::FixtureSource;
    use serde_json::json;

    fn source() -> FixtureSource {
        let env = |name: &str, path: &str| {
            json!({"_RecordName_": name, "_RecordId_": name, "_RecordPath_": path,
                   "_RecordValue_": {"_Type_": "T"}})
        };
        FixtureSource::from_envelopes(vec![
            env("T.b", "libs/foundry/records/scitemmanufacturer/b.xml"),
            env("T.a", "libs/foundry/records/scitemmanufacturer/a.xml"),
            env("T.sub", "libs/foundry/records/scitemmanufacturer/a/x.xml"),
            env("T.upper", "libs/foundry/records/SCItemManufacturer/u.xml"),
            env("T.other", "libs/foundry/records/elsewhere/o.xml"),
            env("T.zone", "libs/foundry/records/entities/monitoredzone.xml"),
        ])
        .unwrap()
    }

    #[test]
    fn scope_reproduces_extraction_then_filtering() {
        let s = source();
        let names = |filters: &[&str]| -> Vec<String> {
            scope(&s, filters)
                .into_iter()
                .map(|i| s.metas()[i].name.clone())
                .collect()
        };
        // Load order: a.json < a/x.json < b.json. The upper-case directory was never
        // extracted (StarBreaker's glob is case-sensitive), though our filter would match.
        assert_eq!(
            names(&["**/scitemmanufacturer/**"]),
            vec!["T.a", "T.sub", "T.b"]
        );
        // Not extracted by any golden filter.
        assert!(names(&["**/elsewhere/**"]).is_empty());
        // `**/entities/monitoredzone` matches the path without `.xml` only, so it never
        // selected anything at extraction time.
        assert!(names(&["**/entities/monitoredzone"]).is_empty());
    }

    /// A domain that reads a file it does not declare, and ignores the refusal.
    struct Sneaky;
    impl Domain for Sneaky {
        fn name(&self) -> &'static str {
            "game-sneaky"
        }
        fn description(&self) -> &'static str {
            ""
        }
        fn filters(&self) -> &'static [&'static str] {
            &["**/scitemmanufacturer/**"]
        }
        fn parse(
            &self,
            ctx: &ParseContext<'_>,
        ) -> Result<serde_json::Map<String, Value>, DomainError> {
            assert!(ctx.files.names().is_empty());
            let _ = ctx.files.read("Data\\Libs\\x.xml");
            Ok(serde_json::Map::new())
        }
    }

    #[test]
    fn a_dataset_that_reads_an_undeclared_entry_fails() {
        let mut files = crate::fixtures::MemFiles::default();
        files.insert("Data\\Libs\\x.xml", vec![1]);
        let game = Game {
            records: &source(),
            localization: &Localization::new(),
            files: &files,
            build: None,
        };
        let e = run(&Sneaky, &game, "now").err().unwrap().to_string();
        assert!(e.contains("x.xml") && e.contains("declared"), "{e}");
    }

    #[test]
    fn empty_warnings() {
        let mut body = serde_json::Map::new();
        body.insert("rows".into(), json!([]));
        body.insert("summary".into(), json!({"n": 0}));
        assert_eq!(empty_collection_warnings("d", &body).len(), 1);
        body.insert("more".into(), json!([1]));
        assert_eq!(
            empty_collection_warnings("d", &body),
            vec!["d: empty collection(s): rows"]
        );
    }
}
