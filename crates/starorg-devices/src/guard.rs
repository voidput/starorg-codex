//! The write guard (spec section 5, task D6): every call a driver makes passes, in this
//! order, the never-send list, the grant, the size check and the rate cap.

use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::io::{DeviceIo, HidGrant, IoError, MAX_REPORT, RawIo, Refusal};

/// Milliseconds on some monotonic clock. Injected so tests do not sleep.
pub type MsClock = Arc<dyn Fn() -> u64 + Send + Sync>;

/// Writes (and reads) a second per device, and the burst.
pub const RATE_PER_SEC: u64 = 20;
pub const BURST: u64 = 5;

/// How long a call that must not be dropped (a `release`) waits for a token at most, in real
/// time, before it gives up with `Limited`. With a real clock a token comes within 50 ms.
pub const WAIT_LIMIT: Duration = Duration::from_secs(2);

/// A report nothing may send, for any tier, built-in or not (threat model R34). Keyed by
/// vendor, usage page and report id; where one report id carries several commands, the body
/// must also start with `prefix` (empty: every body).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReportPattern {
    pub vendor: u16,
    pub usage_page: u16,
    pub report: u8,
    pub prefix: &'static [u8],
}

impl ReportPattern {
    pub fn matches(&self, vendor: u16, usage_page: u16, report: u8, body: &[u8]) -> bool {
        self.vendor == vendor
            && self.usage_page == usage_page
            && self.report == report
            && body.starts_with(self.prefix)
    }
}

/// The never-send list. Entries are added by driver specs (the Virpil flash report:
/// v2-virpil-leds.md, with the driver). It is checked before the grant, so no manifest can
/// switch an entry off.
///
/// Empty: no spec in the repository gives the flash report's id or bytes (they stay in the
/// owner's notes, v2-virpil-leds.md "Non-goals"). An entry made up here could miss the real
/// report, so the Virpil interface is closed the other way round, by [`ONLY`]: everything
/// that is not the one report shape the specs define is refused there, the flash report
/// included, whatever its id.
pub const NEVER: &[ReportPattern] = &[];

/// The only report shapes allowed on one interface. Where an interface's vendor and usage page
/// are listed here, a call that fits none of the shapes listed for them is refused as
/// [`Refusal::NeverSend`], before the grant, for every tier: no manifest can widen it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReportShape {
    pub vendor: u16,
    pub usage_page: u16,
    pub report: u8,
    /// Body lengths (report id not counted) a set-feature may have.
    pub set_bodies: &'static [usize],
    /// The longest read (report id not counted).
    pub max_read: usize,
}

/// Allowlisted shapes (threat model R34, T12).
///
/// Virpil, vendor `0x3344`, LED interface usage page `0xFF00`: report `0x02` only, 37 bytes
/// with the id on current firmware, 38 and 39 as the length probe for Windows
/// (v2-plugin-framework.md 5.1; v2-virpil-leds.md "Detection" step 5). Bodies are those
/// lengths less the id byte; a read is at most one such report.
pub const ONLY: &[ReportShape] = &[ReportShape {
    vendor: 0x3344,
    usage_page: 0xff00,
    report: 0x02,
    set_bodies: &[36, 37, 38],
    max_read: 38,
}];

/// The report id of an unnumbered report. Always refused (see [`Guard::check_set`]).
pub const UNNUMBERED: u8 = 0x00;

/// A set (with its body length) or a get (with the length asked).
#[derive(Clone, Copy)]
enum Call {
    Set(usize),
    Get(usize),
}

fn milli_now() -> MsClock {
    let start = Instant::now();
    Arc::new(move || start.elapsed().as_millis() as u64)
}

/// The system's monotonic clock in milliseconds.
pub fn system_clock() -> MsClock {
    milli_now()
}

/// What the guard refused and dropped, for the device's row and the audit list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GuardCounts {
    pub refused: u64,
    pub dropped: u64,
}

/// Called with ids only (`hid:never_send ffff:ff00 report 0x02`), never bytes.
pub type AuditFn = Arc<dyn Fn(&str) + Send + Sync>;

/// A token bucket in thousandths of a token.
struct Bucket {
    milli: u64,
    at: u64,
}

impl Bucket {
    const FULL: u64 = BURST * 1000;

    fn take(&mut self, now: u64) -> bool {
        let gained = now.saturating_sub(self.at).saturating_mul(RATE_PER_SEC);
        self.milli = self.milli.saturating_add(gained).min(Bucket::FULL);
        self.at = now.max(self.at);
        if self.milli >= 1000 {
            self.milli -= 1000;
            true
        } else {
            false
        }
    }
}

/// The checks for one opened interface.
pub struct Guard {
    vendor: u16,
    usage_page: u16,
    reports: Vec<u8>,
    never: &'static [ReportPattern],
    only: &'static [ReportShape],
    bucket: Bucket,
    clock: MsClock,
    audit: Option<AuditFn>,
    counts: GuardCounts,
}

impl Guard {
    /// The checks for an interface of `vendor` and `usage_page` under these grants. Only the
    /// report ids of the grants that match the interface count.
    pub fn new(vendor: u16, usage_page: u16, grants: &[HidGrant], clock: MsClock) -> Guard {
        Guard::with_never(vendor, usage_page, grants, clock, NEVER)
    }

    pub(crate) fn with_never(
        vendor: u16,
        usage_page: u16,
        grants: &[HidGrant],
        clock: MsClock,
        never: &'static [ReportPattern],
    ) -> Guard {
        let mut reports: Vec<u8> = grants
            .iter()
            .filter(|g| g.vendor == vendor && g.usage_page == usage_page)
            .flat_map(|g| g.feature_reports.iter().copied())
            .collect();
        reports.sort_unstable();
        reports.dedup();
        let now = clock();
        Guard {
            vendor,
            usage_page,
            reports,
            never,
            only: ONLY,
            bucket: Bucket {
                milli: Bucket::FULL,
                at: now,
            },
            clock,
            audit: None,
            counts: GuardCounts::default(),
        }
    }

    pub fn set_audit(&mut self, audit: AuditFn) {
        self.audit = Some(audit);
    }

    pub fn counts(&self) -> &GuardCounts {
        &self.counts
    }

    fn refuse(&mut self, why: Refusal, report: u8) -> IoError {
        self.counts.refused += 1;
        if let Some(a) = &self.audit {
            a(&format!(
                "hid:{} {:04x}:{:04x} report 0x{report:02x}",
                why.as_str(),
                self.vendor,
                self.usage_page
            ));
        }
        IoError::Refused(why)
    }

    /// Whether the call fits the [`ONLY`] shapes of this interface (true where none are
    /// listed for it).
    fn shape_ok(&self, report: u8, call: Call) -> bool {
        let mut listed = self
            .only
            .iter()
            .filter(|s| s.vendor == self.vendor && s.usage_page == self.usage_page)
            .peekable();
        if listed.peek().is_none() {
            return true;
        }
        listed.any(|s| {
            s.report == report
                && match call {
                    Call::Set(n) => s.set_bodies.contains(&n),
                    Call::Get(n) => n <= s.max_read,
                }
        })
    }

    /// The checks for a set-feature: report id 0, never-send and the allowed shapes, grant,
    /// size.
    pub fn check_set(&mut self, report: u8, body: &[u8]) -> Result<(), IoError> {
        self.check(report, body, Call::Set(body.len()), 0)
    }

    /// The checks for a get-feature of `len` bytes.
    pub fn check_get(&mut self, report: u8, len: usize) -> Result<(), IoError> {
        self.check(report, &[], Call::Get(len), len)
    }

    /// Never-send (with the allowed shapes), grant and size, in that order.
    fn check(&mut self, report: u8, body: &[u8], call: Call, len: usize) -> Result<(), IoError> {
        let (vendor, page) = (self.vendor, self.usage_page);
        // Report id 0 is an unnumbered report: the firmware dispatches on the body's first
        // byte, which neither the grant nor a never-send pattern keyed on a report id sees.
        // No device entry can declare unnumbered reports yet, so 0 is refused for every tier.
        if report == UNNUMBERED
            || self
                .never
                .iter()
                .any(|p| p.matches(vendor, page, report, body))
            || !self.shape_ok(report, call)
        {
            return Err(self.refuse(Refusal::NeverSend, report));
        }
        if self.reports.binary_search(&report).is_err() {
            return Err(self.refuse(Refusal::NotGranted, report));
        }
        if body.len() > MAX_REPORT || len > MAX_REPORT {
            return Err(self.refuse(Refusal::TooLong, report));
        }
        Ok(())
    }

    /// One token, or `Limited` (counted). With `wait`, waits for one instead (a release).
    pub fn token(&mut self, wait: bool) -> Result<(), IoError> {
        if self.bucket.take((self.clock)()) {
            return Ok(());
        }
        if wait {
            let until = Instant::now() + WAIT_LIMIT;
            while Instant::now() < until {
                std::thread::sleep(Duration::from_millis(5));
                if self.bucket.take((self.clock)()) {
                    return Ok(());
                }
            }
        }
        self.counts.dropped += 1;
        Err(IoError::Limited)
    }
}

/// A driver's port: the raw interface behind the guard.
pub struct Port {
    raw: Box<dyn RawIo>,
    guard: Guard,
    /// Calls wait for a token instead of being dropped (set while a `release` runs).
    pub(crate) wait: bool,
}

impl Port {
    pub fn new(raw: Box<dyn RawIo>, guard: Guard) -> Port {
        Port {
            raw,
            guard,
            wait: false,
        }
    }

    pub fn guard(&self) -> &Guard {
        &self.guard
    }

    pub fn guard_mut(&mut self) -> &mut Guard {
        &mut self.guard
    }
}

impl DeviceIo for Port {
    fn set_feature(&mut self, report: u8, body: &[u8]) -> Result<(), IoError> {
        self.guard.check_set(report, body)?;
        self.guard.token(self.wait)?;
        self.raw.set_feature(report, body)
    }

    fn get_feature(&mut self, report: u8, len: usize) -> Result<Vec<u8>, IoError> {
        self.guard.check_get(report, len)?;
        self.guard.token(self.wait)?;
        let mut reply = self.raw.get_feature(report, len)?;
        // Bounded: never more than asked, whatever the transport gave.
        reply.truncate(len);
        Ok(reply)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::*;

    type Reports = Vec<(u8, Vec<u8>)>;

    #[derive(Default, Clone)]
    struct Sent(Arc<Mutex<Reports>>);

    struct Raw(Sent, usize);

    impl RawIo for Raw {
        fn set_feature(&mut self, report: u8, body: &[u8]) -> Result<(), IoError> {
            self.0.0.lock().unwrap().push((report, body.to_vec()));
            Ok(())
        }
        fn get_feature(&mut self, _report: u8, _len: usize) -> Result<Vec<u8>, IoError> {
            // A hostile device answers with more than asked.
            Ok(vec![0xaa; self.1])
        }
    }

    const FLASH: &[ReportPattern] = &[ReportPattern {
        vendor: 0xffff,
        usage_page: 0xff00,
        report: 0x02,
        prefix: &[0xf1],
    }];

    fn clock() -> (Arc<AtomicU64>, MsClock) {
        let t = Arc::new(AtomicU64::new(1_000));
        let c = t.clone();
        (t, Arc::new(move || c.load(Ordering::SeqCst)))
    }

    fn port(
        grants: &[HidGrant],
        reply: usize,
    ) -> (Port, Sent, Arc<AtomicU64>, Arc<Mutex<Vec<String>>>) {
        let sent = Sent::default();
        let (t, c) = clock();
        let mut g = Guard::with_never(0xffff, 0xff00, grants, c, FLASH);
        let audit = Arc::new(Mutex::new(Vec::new()));
        let a = audit.clone();
        g.set_audit(Arc::new(move |w: &str| {
            a.lock().unwrap().push(w.to_string())
        }));
        (
            Port::new(Box::new(Raw(sent.clone(), reply)), g),
            sent,
            t,
            audit,
        )
    }

    fn grant(reports: &[u8]) -> HidGrant {
        HidGrant {
            vendor: 0xffff,
            usage_page: 0xff00,
            feature_reports: reports.to_vec(),
        }
    }

    #[test]
    fn the_never_send_list_wins_over_a_grant() {
        let (mut p, sent, _, audit) = port(&[grant(&[0x02])], 8);
        assert_eq!(
            p.set_feature(0x02, &[0xf1, 0x00]),
            Err(IoError::Refused(Refusal::NeverSend))
        );
        // The same report id with another command goes through.
        p.set_feature(0x02, &[0x10, 0x00]).unwrap();
        assert_eq!(sent.0.lock().unwrap().len(), 1);
        assert_eq!(
            audit.lock().unwrap().as_slice(),
            ["hid:never_send ffff:ff00 report 0x02"]
        );
        assert_eq!(p.guard().counts().refused, 1);
    }

    #[test]
    fn an_unlisted_report_or_another_interface_is_refused() {
        let (mut p, sent, _, _) = port(&[grant(&[0x02])], 8);
        assert_eq!(
            p.set_feature(0x03, &[1]),
            Err(IoError::Refused(Refusal::NotGranted))
        );
        assert_eq!(
            p.get_feature(0x03, 4),
            Err(IoError::Refused(Refusal::NotGranted))
        );
        // A grant for another usage page does not count for this interface.
        let other = HidGrant {
            usage_page: 0xff01,
            ..grant(&[0x05])
        };
        let (mut q, _, _, _) = port(&[other], 8);
        assert_eq!(
            q.set_feature(0x05, &[1]),
            Err(IoError::Refused(Refusal::NotGranted))
        );
        assert!(sent.0.lock().unwrap().is_empty());
    }

    #[test]
    fn sizes_are_capped_and_reads_are_bounded() {
        let (mut p, _, _, _) = port(&[grant(&[0x02])], 200);
        assert_eq!(
            p.set_feature(0x02, &[0; MAX_REPORT + 1]),
            Err(IoError::Refused(Refusal::TooLong))
        );
        assert_eq!(
            p.get_feature(0x02, MAX_REPORT + 1),
            Err(IoError::Refused(Refusal::TooLong))
        );
        p.set_feature(0x02, &[0; MAX_REPORT]).unwrap();
        // The device answered 200 bytes; the driver gets what it asked for.
        assert_eq!(p.get_feature(0x02, 7).unwrap().len(), 7);
        assert_eq!(p.get_feature(0x02, 0).unwrap().len(), 0);
    }

    #[test]
    fn report_id_zero_is_refused_even_when_granted() {
        // An unnumbered report puts the firmware's dispatch byte in the body, so a grant of 0
        // could reach any report and a never-send pattern keyed on the real id would miss it.
        let (mut p, sent, _, audit) = port(&[grant(&[0x00, 0x02])], 8);
        assert_eq!(
            p.set_feature(0x00, &[0x02, 0x00]),
            Err(IoError::Refused(Refusal::NeverSend))
        );
        assert_eq!(
            p.get_feature(0x00, 4),
            Err(IoError::Refused(Refusal::NeverSend))
        );
        assert!(sent.0.lock().unwrap().is_empty());
        assert_eq!(
            audit.lock().unwrap().as_slice(),
            [
                "hid:never_send ffff:ff00 report 0x00",
                "hid:never_send ffff:ff00 report 0x00"
            ]
        );
    }

    #[test]
    fn a_large_clock_jump_refills_the_burst_without_overflow() {
        let (t, c) = clock();
        let mut g = Guard::new(0xffff, 0xff00, &[grant(&[0x02])], c);
        t.store(u64::MAX, Ordering::SeqCst);
        for _ in 0..BURST {
            assert_eq!(g.token(false), Ok(()));
        }
        assert_eq!(g.token(false), Err(IoError::Limited));
    }

    #[test]
    fn the_virpil_interface_takes_only_the_allowlisted_shape() {
        let virpil = HidGrant {
            vendor: 0x3344,
            usage_page: 0xff00,
            // A grant listing more report ids does not widen the shape.
            feature_reports: vec![0x01, 0x02, 0x03],
        };
        let (_, c) = clock();
        let mut g = Guard::new(0x3344, 0xff00, &[virpil], c);
        for n in [36, 37, 38] {
            assert_eq!(g.check_set(0x02, &vec![0; n]), Ok(()), "{n}");
        }
        for n in [0, 1, 35, 39, 64] {
            assert_eq!(
                g.check_set(0x02, &vec![0; n]),
                Err(IoError::Refused(Refusal::NeverSend)),
                "{n}"
            );
        }
        for r in [0x00, 0x01, 0x03, 0xff] {
            assert_eq!(
                g.check_set(r, &[0; 36]),
                Err(IoError::Refused(Refusal::NeverSend))
            );
            assert_eq!(g.check_get(r, 8), Err(IoError::Refused(Refusal::NeverSend)));
        }
        assert_eq!(g.check_get(0x02, 38), Ok(()));
        assert_eq!(
            g.check_get(0x02, 39),
            Err(IoError::Refused(Refusal::NeverSend))
        );
        // Another usage page of the same vendor (the joystick) has no shape list, so only the
        // grant applies there: nothing is granted on it.
        let (_, c) = clock();
        let mut j = Guard::new(0x3344, 0x0001, &[], c);
        assert_eq!(
            j.check_set(0x02, &[0; 36]),
            Err(IoError::Refused(Refusal::NotGranted))
        );
    }

    #[test]
    fn the_cap_is_twenty_a_second_with_a_burst_of_five() {
        let (mut p, sent, t, _) = port(&[grant(&[0x02])], 8);
        for i in 0..5 {
            p.set_feature(0x02, &[i]).unwrap();
        }
        assert_eq!(p.set_feature(0x02, &[5]), Err(IoError::Limited));
        assert_eq!(p.guard().counts().dropped, 1);
        // 50 ms is one token.
        t.fetch_add(49, Ordering::SeqCst);
        assert_eq!(p.set_feature(0x02, &[6]), Err(IoError::Limited));
        t.fetch_add(1, Ordering::SeqCst);
        p.set_feature(0x02, &[7]).unwrap();
        // A long pause refills the burst, not more.
        t.fetch_add(60_000, Ordering::SeqCst);
        for i in 0..5 {
            p.set_feature(0x02, &[10 + i]).unwrap();
        }
        assert_eq!(p.set_feature(0x02, &[20]), Err(IoError::Limited));
        // Reads share the bucket.
        assert_eq!(p.get_feature(0x02, 4), Err(IoError::Limited));
        let bodies: Vec<u8> = sent.0.lock().unwrap().iter().map(|s| s.1[0]).collect();
        assert_eq!(bodies, [0, 1, 2, 3, 4, 7, 10, 11, 12, 13, 14]);
        assert_eq!(p.guard().counts().dropped, 4);
    }
}
