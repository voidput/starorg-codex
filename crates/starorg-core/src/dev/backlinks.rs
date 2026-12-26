//! "Referenced by" for the explorer (addendum Q-D2): which records name a record. The dev
//! worker scans the build once and keeps the links as sorted index pairs; the app's mock
//! builds the same from its own records.

use super::explorer::{ExplorerIndex, SearchHit};
use super::record::REF_KEY;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Most links kept: 8 bytes each, so 48 MB at worst (the worker's smallest limit is 1.5 GB).
pub const MAX_LINKS: usize = 6_000_000;
/// Most referencing records in one reply.
pub const MAX_PAGE: usize = 100;

/// Every link of a build: (referenced record, referencing record), index entries, sorted.
#[derive(Debug, Clone, Default)]
pub struct Backlinks {
    pairs: Vec<(u32, u32)>,
    /// The scan stopped at [`MAX_LINKS`]: some references are missing.
    pub partial: bool,
}

impl Backlinks {
    pub fn new(mut pairs: Vec<(u32, u32)>, partial: bool) -> Self {
        pairs.retain(|(to, from)| to != from);
        pairs.sort_unstable();
        pairs.dedup();
        pairs.shrink_to_fit();
        Self { pairs, partial }
    }

    pub fn len(&self) -> usize {
        self.pairs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.pairs.is_empty()
    }

    /// The records that reference entry `to`.
    pub fn of(&self, to: usize) -> impl Iterator<Item = usize> + '_ {
        let to = to as u32;
        let at = self.pairs.partition_point(|p| p.0 < to);
        self.pairs[at..]
            .iter()
            .take_while(move |p| p.0 == to)
            .map(|p| p.1 as usize)
    }
}

/// One record that references the open one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Referrer {
    #[serde(flatten)]
    pub hit: SearchHit,
    /// What the record reads as, when it has a readable name.
    pub label: Option<String>,
    /// JSON pointer of the first reference in it; `None` when it was not looked up.
    pub pointer: Option<String>,
    /// References to the open record in it (0 when not looked up).
    pub places: u32,
}

/// One page of "Referenced by", by type then name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReferrerPage {
    /// Records that reference it, over every page.
    pub total: u32,
    pub items: Vec<Referrer>,
    /// The build has more links than are kept: the total may be too low.
    pub partial: bool,
}

/// The page's entries (index numbers with their hits), by type, then name.
pub fn page(
    ix: &ExplorerIndex,
    links: &Backlinks,
    to: usize,
    offset: usize,
    limit: usize,
) -> (u32, Vec<(usize, SearchHit)>) {
    let mut from: Vec<usize> = links.of(to).collect();
    from.sort_by_cached_key(|&i| {
        ix.entry(i)
            .map(|e| (e.struct_type.to_lowercase(), e.name.to_lowercase(), i))
    });
    let total = from.len() as u32;
    let items = from
        .into_iter()
        .skip(offset)
        .take(limit.min(MAX_PAGE))
        .filter_map(|i| {
            let e = ix.entry(i)?;
            Some((
                i,
                SearchHit {
                    guid: e.guid.clone(),
                    name: e.name.clone(),
                    struct_type: e.struct_type.clone(),
                    path: e.path.clone(),
                    main: e.main,
                },
            ))
        })
        .collect();
    (total, items)
}

/// Where `v` (a record as our sink writes it) names `guid`: the pointer of the first place and
/// how many there are. The record's own id does not count.
pub fn places(v: &Value, guid: &str) -> (Option<String>, u32) {
    fn go(v: &Value, guid: &str, at: &mut String, first: &mut Option<String>, n: &mut u32) {
        let mut hit = |at: &str| {
            *n += 1;
            if first.is_none() {
                *first = Some(at.to_string());
            }
        };
        match v {
            Value::String(s) if s.eq_ignore_ascii_case(guid) => hit(at),
            Value::Object(m) => {
                // A reference, or a link to a record inside another file: the node itself.
                let id = m
                    .get(REF_KEY)
                    .or_else(|| m.get("_RecordPath_").and_then(|_| m.get("_RecordId_")));
                if let Some(id) = id {
                    if id.as_str().is_some_and(|s| s.eq_ignore_ascii_case(guid)) {
                        hit(at);
                    }
                    return;
                }
                for (k, x) in m {
                    if k == "_RecordId_" {
                        continue;
                    }
                    let len = at.len();
                    at.push('/');
                    at.push_str(&k.replace('~', "~0").replace('/', "~1"));
                    go(x, guid, at, first, n);
                    at.truncate(len);
                }
            }
            Value::Array(a) => {
                for (i, x) in a.iter().enumerate() {
                    let len = at.len();
                    at.push('/');
                    at.push_str(&i.to_string());
                    go(x, guid, at, first, n);
                    at.truncate(len);
                }
            }
            _ => {}
        }
    }
    let (mut first, mut n) = (None, 0);
    go(v, guid, &mut String::new(), &mut first, &mut n);
    (first, n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn links_are_sorted_once_each_and_never_to_itself() {
        let b = Backlinks::new(vec![(2, 5), (1, 4), (2, 3), (2, 5), (2, 2)], false);
        assert_eq!(b.len(), 3);
        assert_eq!(b.of(2).collect::<Vec<_>>(), [3, 5]);
        assert_eq!(b.of(1).collect::<Vec<_>>(), [4]);
        assert_eq!(b.of(9).count(), 0);
    }

    #[test]
    fn places_find_references_file_links_and_plain_ids() {
        let v = json!({
            "_RecordId_": "aa",
            "_RecordValue_": {
                "Maker": { "_ref": "BB", "name": "x" },
                "a/b": [{ "_RecordPath_": "p", "_RecordId_": "bb" }, 3, "bb"],
            }
        });
        assert_eq!(
            places(&v, "bb"),
            (Some("/_RecordValue_/Maker".to_string()), 3)
        );
        assert_eq!(places(&v, "aa"), (None, 0));
        let only = json!({ "a/b": ["bb"] });
        assert_eq!(places(&only, "bb"), (Some("/a~1b/0".to_string()), 1));
    }
}
