//! The rounds of a draft before the current one: `<id>.round-<n>.json`, the draft's file as it was
//! (docs/plans/specs/mcp-cockpit-designs.md, "Live drafts, comments and a draft on a display").
//! [`Drafts::put`] and [`Drafts::go_back`] keep the round they replace; the [`KEPT`] highest stay.
//! History is a convenience: failing to keep a round never fails the new one.

use super::drafts::{
    DRAFT_FORMAT, Draft, Drafts, MAX_DRAFT_BYTES, VERSION, clean_text, valid_draft_id,
};
use crate::store::{ToolResult, tool_err};
use serde::Deserialize;
use serde::de::IgnoredAny;
use starorg_core::fsutil;
use std::path::PathBuf;

/// Earlier rounds kept of one draft.
pub const KEPT: usize = 5;
/// Characters of a round's name in the list.
const MAX_NAME: usize = 200;

/// An earlier round as a list shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptRound {
    pub round: u32,
    /// Unix seconds.
    pub updated: u64,
    pub name: String,
}

/// The number in `round-<n>`: no zero, no leading zeros.
pub(super) fn round_number(s: &str) -> Option<u32> {
    let n = s.strip_prefix("round-")?;
    let plain = n.bytes().all(|b| b.is_ascii_digit()) && !n.starts_with('0');
    n.parse().ok().filter(|_| plain)
}

impl Drafts {
    pub(super) fn round_file(&self, id: &str, round: u32) -> ToolResult<PathBuf> {
        if !valid_draft_id(id) || round == 0 {
            return tool_err("that is no version of a draft");
        }
        Ok(self.dir.join(format!("{id}.round-{round}.json")))
    }

    /// The numbers of the kept rounds in the folder, highest first.
    pub(super) fn round_numbers(&self, id: &str) -> ToolResult<Vec<u32>> {
        let (files, _) = self.files(|name| {
            let rest = name.strip_suffix(".json")?.strip_prefix(id)?;
            round_number(rest.strip_prefix('.')?)
        })?;
        let mut out: Vec<u32> = files.into_iter().map(|(n, _)| n).collect();
        out.sort_unstable_by(|a, b| b.cmp(a));
        Ok(out)
    }

    /// Keeps `d`, which is about to be replaced, and drops what is over the cap. The caller holds
    /// the lock.
    pub(super) fn keep_round(&self, d: &Draft) -> ToolResult<()> {
        self.write(&self.round_file(&d.id, d.round)?, d, MAX_DRAFT_BYTES)?;
        let mut kept = 0;
        for n in self.round_numbers(&d.id)? {
            kept += usize::from(n <= d.round);
            if n > d.round || kept > KEPT {
                self.delete(&self.round_file(&d.id, n)?)?;
            }
        }
        Ok(())
    }

    /// The rounds before the current one, newest first. One that cannot be read is left out.
    pub fn rounds(&self, d: &Draft) -> Vec<KeptRound> {
        /// A round's file without its document, which the list does not need.
        #[derive(Deserialize)]
        struct Head {
            format: String,
            version: u32,
            id: String,
            round: u32,
            updated: u64,
            name: String,
            #[allow(dead_code)]
            document: IgnoredAny,
        }
        self.round_numbers(&d.id)
            .unwrap_or_default()
            .into_iter()
            .filter(|n| *n < d.round)
            .take(KEPT)
            .filter_map(|n| {
                let b = Self::bytes(&self.round_file(&d.id, n).ok()?, MAX_DRAFT_BYTES).ok()??;
                let h: Head = serde_json::from_slice(&b).ok()?;
                let fits = h.format == DRAFT_FORMAT
                    && h.version == VERSION
                    && h.id == d.id
                    && h.round == n;
                fits.then_some(KeptRound {
                    round: n,
                    updated: h.updated,
                    name: clean_text(&h.name, MAX_NAME),
                })
            })
            .collect()
    }

    /// One earlier round of a draft that waits; `None` when it is not kept (any more).
    pub fn read_round(&self, id: &str, round: u32) -> ToolResult<Option<Draft>> {
        let path = self.round_file(id, round)?;
        let Some(now) = self.read(id)? else {
            return Ok(None);
        };
        if round >= now.round {
            return Ok(None);
        }
        let Some(b) = Self::bytes(&path, MAX_DRAFT_BYTES)? else {
            return Ok(None);
        };
        match Self::parsed(&b, id) {
            Some(d) if d.round == round && d.kind == now.kind => Ok(Some(d)),
            _ => tool_err("that version cannot be read"),
        }
    }

    /// The player goes back: the content of round `to` becomes a new round after `round`, which has
    /// to be the current one still. `None`, and nothing written, when it is not or the draft is
    /// gone.
    pub fn go_back(&self, id: &str, round: u32, to: u32) -> ToolResult<Option<Draft>> {
        self.round_file(id, to)?;
        let _lock = self.locked()?;
        let Some(now) = self.read(id)?.filter(|d| d.round == round) else {
            return Ok(None);
        };
        let Some(old) = self.read_round(id, to)? else {
            return tool_err("that version is not kept any more");
        };
        let d = Draft {
            created: now.created,
            updated: fsutil::unix_now(),
            round: now.round.saturating_add(1),
            restored: Some(to),
            ..old
        };
        let _ = self.keep_round(&now);
        self.write_draft(&d)?;
        Ok(Some(d))
    }
}
