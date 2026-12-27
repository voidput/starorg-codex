//! Schema corrections: changes between two builds of a dataset that come from how the data is
//! read, not from the game (`docs/plans/specs/flight-model-blocks.md`, "Change tracking").
//!
//! When the two sides of a diff carry different `_schema` versions of a dataset and
//! [`SCHEMA_CORRECTIONS`] has a row for that pair, changes under the row's path prefixes are
//! not counted: a record whose only differences are corrections counts as the same, and the
//! answer carries one line saying how many records that was and why ([`SchemaCorrection::note`]).
//! Both diffs use this table: the MCP `diff` tool (`starorg-mcp`) and Developer mode's Diff
//! (the app, over [`crate::dev::diff`] results: [`correct_sources`]).
//!
//! A file with no `_schema` counts as version 1 (the lowest; files before stamps existed).
//! Inert until a file of a newer version exists: today every dataset is at version 1.
//!
//! **Kept out of [`crate::dev`] on purpose**: `dev` is part of every dataset's cache key
//! (`crates/starorg-mcp/build.rs`: the extraction path names it), so a change there extracts
//! every dataset again for every user. Nothing on the extraction path may name this module.

use crate::dev::dataset::Dataset;
use crate::dev::diff::{FieldChange, RecordState, TableDiff};
use serde_json::Value;

/// One reading change of a dataset between two schema versions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SchemaCorrection {
    /// `game-ships`.
    pub dataset: &'static str,
    pub from: u32,
    pub to: u32,
    /// Dotted paths whose change is a correction: relative to a record (`flight.boost`), or
    /// `<collection>.<key>` for a dataset-level object (`rules.flightModel`). Matched whole
    /// segment by segment: `flight.boost` covers `flight.boost.durationEstimate`, not
    /// `flight.boostSpeedForward`.
    pub prefixes: &'static [&'static str],
    /// Why, in one line.
    pub reason: &'static str,
}

/// Every known correction. Add a row in the same change that bumps a dataset's schema in a
/// way that moves values without the game changing them.
pub const SCHEMA_CORRECTIONS: &[SchemaCorrection] = &[SchemaCorrection {
    dataset: "game-ships",
    from: 1,
    to: 2,
    prefixes: &[
        "flight.boost",
        "flight.boostCapacitor",
        "flight.boostModel",
        "flight.boostNew",
        "flight.boostLegacy",
        "flight.newModel",
        "flight.positiveLinearTimeToFullSpeed",
        "flight.negativeLinearTimeToFullSpeed",
        "flight.pitchYawLimiterType",
        "flight.linearLimiterType",
        "rules.flightModel",
    ],
    reason: "boost is now read from the parameter block in effect; the game did not change these values",
}];

/// `game-ships` of `game-ships.json` (Developer mode names datasets by file).
fn dataset_of(name: &str) -> &str {
    name.strip_suffix(".json").unwrap_or(name)
}

/// The version a `_schema` value names for `dataset`: 1 when there is none, `None` when it
/// names another dataset or no number.
pub fn version_of(dataset: &str, schema: Option<&str>) -> Option<u32> {
    let Some(s) = schema else { return Some(1) };
    s.strip_prefix(dataset_of(dataset))?
        .strip_prefix('@')?
        .parse()
        .ok()
}

/// The `_schema` of a dataset document.
pub fn schema_in(doc: &Value) -> Option<&str> {
    doc.get("_schema").and_then(Value::as_str)
}

/// The correction between two sides whose `_schema` values are `a` and `b`, when they differ
/// and a row covers exactly that pair (either order).
pub fn between(
    dataset: &str,
    a: Option<&str>,
    b: Option<&str>,
) -> Option<&'static SchemaCorrection> {
    let name = dataset_of(dataset);
    let (va, vb) = (version_of(name, a)?, version_of(name, b)?);
    if va == vb {
        return None;
    }
    let (lo, hi) = (va.min(vb), va.max(vb));
    SCHEMA_CORRECTIONS
        .iter()
        .find(|c| c.dataset == name && c.from == lo && c.to == hi)
}

impl SchemaCorrection {
    /// Whether a path (its segments) lies under one of the prefixes.
    pub fn covers(&self, segments: &[&str]) -> bool {
        self.prefixes.iter().any(|p| {
            let n = p.split('.').count();
            segments.len() >= n && p.split('.').zip(segments).all(|(x, y)| x == *y)
        })
    }

    /// [`Self::covers`] of a dotted path (`flight.boost.durationEstimate`, `a.b[2].c`: an
    /// index ends its segment).
    pub fn covers_dotted(&self, path: &str) -> bool {
        let segs: Vec<&str> = path
            .split('.')
            .map(|s| s.split('[').next().unwrap_or(s))
            .collect();
        self.covers(&segs)
    }

    /// A record with every path under the prefixes taken out (prefixes relative to a record).
    pub fn strip(&self, record: &Value) -> Value {
        let mut v = record.clone();
        for p in self.prefixes {
            let segs: Vec<&str> = p.split('.').collect();
            let (last, parents) = segs.split_last().expect("a prefix has a segment");
            let pointer: String = parents.iter().map(|s| format!("/{s}")).collect();
            if let Some(m) = v.pointer_mut(&pointer).and_then(Value::as_object_mut) {
                m.remove(*last);
            }
        }
        v
    }

    /// `"<n> records differ only by a data correction (game-ships@1 to @2): <reason>"`.
    pub fn note(&self, n: usize) -> String {
        format!(
            "{n} {} only by a data correction ({}@{} to @{}): {}",
            if n == 1 {
                "record differs"
            } else {
                "records differ"
            },
            self.dataset,
            self.from,
            self.to,
            self.reason
        )
    }
}

/// `_schema` of a Developer mode dataset (its `_schema` metadata).
fn dataset_schema(d: &Dataset) -> Option<&str> {
    d.info
        .meta
        .iter()
        .find(|f| f.key == "_schema")
        .map(|f| f.value.as_str())
}

/// The correction between two Developer mode sides of a dataset.
pub fn between_datasets(
    dataset: &str,
    a: Option<&Dataset>,
    b: Option<&Dataset>,
) -> Option<&'static SchemaCorrection> {
    let (a, b) = (a?, b?);
    between(dataset, dataset_schema(a), dataset_schema(b))
}

/// Segments of a JSON-pointer field path (`/flight/boost/x`), unescaped.
fn pointer_segments(p: &str) -> Vec<String> {
    p.split('/')
        .skip(1)
        .map(|s| s.replace("~1", "/").replace("~0", "~"))
        .collect()
}

/// Whether a Developer mode field change of record `id` in `table` is a correction: its path
/// relative to the record, or for a key/value row (`{key, value}`: a dataset-level object
/// such as `rules`) `<table>.<id>.<path under value>`.
fn covers_pointer(c: &SchemaCorrection, table: &str, id: &str, pointer: &str) -> bool {
    let segs = pointer_segments(pointer);
    let refs: Vec<&str> = segs.iter().map(String::as_str).collect();
    if c.covers(&refs) {
        return true;
    }
    if refs.first() == Some(&"value") {
        let mut q = vec![table, id];
        q.extend_from_slice(&refs[1..]);
        return c.covers(&q);
    }
    false
}

/// Apply a correction to one table's diff: changed fields under its prefixes are dropped, and
/// a record left with none counts as the same; a key/value row added or removed whole under a
/// prefix (`rules` / `flightModel`) is dropped. Returns how many records became the same.
pub fn correct_table(c: &SchemaCorrection, td: &mut TableDiff) -> usize {
    let table = td.summary.table.clone();
    let mut corrected = 0usize;
    let (mut added, mut removed) = (0u32, 0u32);
    td.records.retain_mut(|r| {
        if r.state != RecordState::Changed {
            // A dataset-level object row the new reading adds (`rules.flightModel`).
            let whole = c.covers(&[table.as_str(), r.id.as_str()]);
            match r.state {
                RecordState::Added if whole => added += 1,
                RecordState::Removed if whole => removed += 1,
                _ => {}
            }
            return !whole;
        }
        let id = r.id.clone();
        r.fields.retain(|f| !covers_pointer(c, &table, &id, f));
        if r.fields.is_empty() {
            corrected += 1;
            false
        } else {
            true
        }
    });
    td.summary.added -= added;
    td.summary.removed -= removed;
    if corrected > 0 {
        td.summary.changed -= corrected as u32;
        td.summary.same += corrected as u32;
        // The order `diff_table` gives: changed (most fields first), added, removed.
        let rank = |s: RecordState| match s {
            RecordState::Changed => 0,
            RecordState::Added => 1,
            RecordState::Removed => 2,
        };
        td.records.sort_by(|x, y| {
            rank(x.state)
                .cmp(&rank(y.state))
                .then(y.fields.len().cmp(&x.fields.len()))
                .then(x.id.cmp(&y.id))
        });
    }
    corrected
}

/// Apply [`SCHEMA_CORRECTIONS`] to the result of [`crate::dev::diff::diff_sources`] over the
/// same two sides, keeping its order (most changed first). Returns one note per corrected
/// dataset ([`SchemaCorrection::note`]); empty when nothing was corrected.
pub fn correct_sources(
    tables: &mut [TableDiff],
    a: &[(String, &Dataset)],
    b: &[(String, &Dataset)],
) -> Vec<String> {
    fn find<'a>(side: &[(String, &'a Dataset)], n: &str) -> Option<&'a Dataset> {
        side.iter().find(|x| x.0 == n).map(|x| x.1)
    }
    let mut per: Vec<(&'static SchemaCorrection, String, usize)> = Vec::new();
    for td in tables.iter_mut() {
        let ds = td.summary.dataset.clone();
        let Some(c) = between_datasets(&ds, find(a, &ds), find(b, &ds)) else {
            continue;
        };
        let n = correct_table(c, td);
        match per.iter_mut().find(|x| x.1 == ds) {
            Some(x) => x.2 += n,
            None => per.push((c, ds, n)),
        }
    }
    if per.is_empty() {
        return Vec::new();
    }
    // The order `diff_sources` gives, for the counts as they are now.
    tables.sort_by(|x, y| {
        y.summary
            .weight()
            .cmp(&x.summary.weight())
            .then(x.summary.dataset.cmp(&y.summary.dataset))
            .then(x.summary.table.cmp(&y.summary.table))
    });
    per.into_iter()
        .filter(|x| x.2 > 0)
        .map(|(c, _, n)| c.note(n))
        .collect()
}

/// [`correct_table`] of one table diffed again (another identity column), with the two
/// sides' datasets; nothing when no correction lies between them.
pub fn correct_one(td: &mut TableDiff, a: Option<&Dataset>, b: Option<&Dataset>) {
    if let Some(c) = between_datasets(&td.summary.dataset, a, b) {
        correct_table(c, td);
    }
}

/// Drop the corrections from one record's field changes (Developer mode's record view), so a
/// record listed for a real change shows only that.
pub fn retain_real_changes(
    changes: &mut Vec<FieldChange>,
    dataset: &str,
    table: &str,
    id: &str,
    a: Option<&Dataset>,
    b: Option<&Dataset>,
) {
    if let Some(c) = between_datasets(dataset, a, b) {
        changes.retain(|f| !covers_pointer(c, table, id, &f.path));
    }
}

#[cfg(test)]
#[path = "schema_corrections_tests.rs"]
mod tests;
