//! The audit list (spec section 7): the newest entries in memory, per app run.
//!
//! It holds ids, names and counts: never a signal value, a frame, a token or a path. A
//! failure's own text stays in the plugin's row; the entry says only where it came from.

use std::collections::VecDeque;

use starorg_plugin_api::PluginId;

/// Entries kept.
pub const AUDIT_ENTRIES: usize = 500;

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
    ring: VecDeque<AuditEntry>,
}

impl Audit {
    pub(crate) fn push(&mut self, at_secs: u64, plugin: &PluginId, kind: AuditKind, what: &str) {
        let at = utc(at_secs);
        if let Some(last) = self.ring.back_mut()
            && last.plugin == *plugin
            && last.kind == kind
            && last.what == what
        {
            last.count = last.count.saturating_add(1);
            last.at = at;
            return;
        }
        if self.ring.len() == AUDIT_ENTRIES {
            self.ring.pop_front();
        }
        self.ring.push_back(AuditEntry {
            at,
            plugin: plugin.clone(),
            kind,
            what: what.to_string(),
            count: 1,
        });
    }

    pub(crate) fn entries(&self) -> Vec<AuditEntry> {
        self.ring.iter().cloned().collect()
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
    fn equal_entries_in_a_row_merge_and_the_ring_caps() {
        let a = PluginId::parse("com.example.a").unwrap();
        let b = PluginId::parse("com.example.b").unwrap();
        let mut audit = Audit::default();
        audit.push(10, &a, AuditKind::Denied, "control.*");
        audit.push(11, &a, AuditKind::Denied, "control.*");
        audit.push(12, &b, AuditKind::Denied, "control.*");
        audit.push(13, &a, AuditKind::Denied, "control.*");
        let e = audit.entries();
        assert_eq!(e.len(), 3);
        assert_eq!(e[0].count, 2);
        assert_eq!(e[0].at, utc(11));
        assert_eq!(e[2].count, 1);
        for i in 0..2 * AUDIT_ENTRIES {
            audit.push(20, &a, AuditKind::Started, &format!("n{i}"));
        }
        let e = audit.entries();
        assert_eq!(e.len(), AUDIT_ENTRIES);
        assert_eq!(e[0].what, format!("n{AUDIT_ENTRIES}"));
        assert_eq!(
            e.last().unwrap().what,
            format!("n{}", 2 * AUDIT_ENTRIES - 1)
        );
    }
}
