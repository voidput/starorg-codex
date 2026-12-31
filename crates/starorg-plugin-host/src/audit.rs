//! The audit list (spec section 7): the newest entries in memory, per app run.
//!
//! It holds ids, names and counts: never a signal value, a frame, a token or a path. A
//! failure's own text stays in the plugin's row; the entry says only where it came from.

use std::collections::VecDeque;

use starorg_plugin_api::PluginId;

/// Entries kept.
pub const AUDIT_ENTRIES: usize = 500;
/// Of [`AUDIT_ENTRIES`], at most this many are refusals. Refusals live in a part of their own,
/// so no number of them evicts a start, a grant or a key press.
pub const AUDIT_DENIED: usize = 100;
/// Distinct refusal entries one plugin may hold; more are counted in one `<more refused>`
/// entry of that plugin.
pub const AUDIT_DENIED_PER_PLUGIN: usize = 16;
/// The `what` of a plugin's refusals past [`AUDIT_DENIED_PER_PLUGIN`].
pub const MORE_REFUSED: &str = "<more refused>";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AuditKind {
    Granted,
    Revoked,
    Denied,
    Started,
    Stopped,
    Failed,
    /// One per press (H15).
    Press,
    /// What a sandboxed plugin was given, as numbers.
    Counts,
}

impl AuditKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            AuditKind::Granted => "granted",
            AuditKind::Revoked => "revoked",
            AuditKind::Denied => "denied",
            AuditKind::Started => "started",
            AuditKind::Stopped => "stopped",
            AuditKind::Failed => "failed",
            AuditKind::Press => "press",
            AuditKind::Counts => "counts",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuditEntry {
    /// UTC, seconds (`2026-12-23T19:15:52Z`). For merged entries, the newest.
    pub at: String,
    pub plugin: PluginId,
    pub kind: AuditKind,
    /// A capability and scope (`signals:control.*`), a family, a frame class, a stop reason,
    /// or where a failure came from (`start`, `panic`, `report`).
    pub what: String,
    /// Equal entries in a row are merged.
    pub count: u32,
}

#[derive(Default)]
pub(crate) struct Audit {
    /// Everything but refusals, oldest first (by `seq`).
    kept: VecDeque<(u64, AuditEntry)>,
    /// Refusals, oldest first.
    denied: VecDeque<(u64, AuditEntry)>,
    seq: u64,
}

impl Audit {
    /// Equal entries (plugin, kind, what) anywhere in their part are merged: the count goes up
    /// and the entry moves to the newest place with the newest time.
    pub(crate) fn push(&mut self, at_secs: u64, plugin: &PluginId, kind: AuditKind, what: &str) {
        let at = utc(at_secs);
        self.seq += 1;
        let seq = self.seq;
        let (ring, cap) = if kind == AuditKind::Denied {
            (&mut self.denied, AUDIT_DENIED)
        } else {
            (&mut self.kept, AUDIT_ENTRIES - AUDIT_DENIED)
        };
        let same =
            |e: &AuditEntry, what: &str| e.plugin == *plugin && e.kind == kind && e.what == what;
        let mut what = what;
        if kind == AuditKind::Denied
            && !ring.iter().any(|(_, e)| same(e, what))
            && ring
                .iter()
                .filter(|(_, e)| e.plugin == *plugin && e.what != MORE_REFUSED)
                .count()
                >= AUDIT_DENIED_PER_PLUGIN
        {
            what = MORE_REFUSED;
        }
        if let Some(i) = ring.iter().position(|(_, e)| same(e, what)) {
            let (_, mut e) = ring.remove(i).expect("found above");
            e.count = e.count.saturating_add(1);
            e.at = at;
            ring.push_back((seq, e));
            return;
        }
        if ring.len() == cap {
            ring.pop_front();
        }
        ring.push_back((
            seq,
            AuditEntry {
                at,
                plugin: plugin.clone(),
                kind,
                what: what.to_string(),
                count: 1,
            },
        ));
    }

    /// Both parts, oldest first.
    pub(crate) fn entries(&self) -> Vec<AuditEntry> {
        let mut all: Vec<&(u64, AuditEntry)> = self.kept.iter().chain(&self.denied).collect();
        all.sort_by_key(|(seq, _)| *seq);
        all.into_iter().map(|(_, e)| e.clone()).collect()
    }
}

/// Unix seconds as `YYYY-MM-DDTHH:MM:SSZ` (proleptic Gregorian, UTC).
pub(crate) fn utc(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_text() {
        assert_eq!(utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(utc(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(utc(1_798_000_000), "2026-12-23T04:26:40Z");
        assert_eq!(utc(4_102_444_799), "2099-12-31T23:59:59Z");
    }

    #[test]
    fn equal_entries_merge_across_the_list_and_each_part_caps() {
        let a = PluginId::parse("com.example.a").unwrap();
        let b = PluginId::parse("com.example.b").unwrap();
        let mut audit = Audit::default();
        audit.push(10, &a, AuditKind::Denied, "control.*");
        audit.push(11, &a, AuditKind::Denied, "control.*");
        audit.push(12, &b, AuditKind::Denied, "control.*");
        audit.push(13, &a, AuditKind::Denied, "control.*");
        let e = audit.entries();
        assert_eq!(e.len(), 2);
        assert_eq!((e[0].plugin.as_str(), e[0].count), ("com.example.b", 1));
        assert_eq!((e[1].count, e[1].at.as_str()), (3, utc(13).as_str()));
        for i in 0..2 * AUDIT_ENTRIES {
            audit.push(20, &a, AuditKind::Started, &format!("n{i}"));
        }
        let e = audit.entries();
        let kept = AUDIT_ENTRIES - AUDIT_DENIED;
        assert_eq!(e.len(), kept + 2, "the refusals stay");
        assert_eq!(e[2].what, format!("n{}", 2 * AUDIT_ENTRIES - kept));
        assert_eq!(
            e.last().unwrap().what,
            format!("n{}", 2 * AUDIT_ENTRIES - 1)
        );
    }

    /// Review finding: two refusals alternated 600 times evicted starts, grants and presses.
    #[test]
    fn refusals_never_evict_other_entries() {
        let a = PluginId::parse("com.example.a").unwrap();
        let mut audit = Audit::default();
        audit.push(1, &a, AuditKind::Started, "start");
        audit.push(1, &a, AuditKind::Granted, "signals:control.*");
        audit.push(1, &a, AuditKind::Press, "api x done");
        for i in 0..600 {
            let what = if i % 2 == 0 { "alert.*" } else { "ship.*" };
            audit.push(2, &a, AuditKind::Denied, what);
        }
        // Many distinct refusals: one plugin holds a few entries, then one "more" entry.
        for i in 0..600 {
            audit.push(3, &a, AuditKind::Denied, &format!("control.x{i}"));
        }
        let e = audit.entries();
        for kind in [AuditKind::Started, AuditKind::Granted, AuditKind::Press] {
            assert!(e.iter().any(|x| x.kind == kind), "{kind:?} evicted");
        }
        let denied: Vec<_> = e.iter().filter(|x| x.kind == AuditKind::Denied).collect();
        assert!(denied.len() <= AUDIT_DENIED_PER_PLUGIN + 1);
        assert!(
            denied
                .iter()
                .any(|x| x.what == MORE_REFUSED && x.count > 500)
        );
    }
}
