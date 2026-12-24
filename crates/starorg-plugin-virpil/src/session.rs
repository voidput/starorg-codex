//! One open device (tasks V5 to V7): identity, frame building, the reset rules, the length
//! probe, the "written to" marker and the last frame sent.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use starorg_devices::{
    ColourDepth, Descriptor, DeviceDriver, DeviceId, DeviceIo, DriverError, Group, IoError,
    MsClock, Output, OutputFrame, OutputId, OutputKind, OutputState, Rgb8,
};
use starorg_plugin_api::Storage;

use crate::proto::{
    Command, Family, IDENTITY_WAIT, LED_SLOTS, Layout, Led, LedBuffer, REPORT_ID, ReportLen,
};
use crate::table::{Kind, Resolved, Status, Table};

/// At most one LED frame per this many milliseconds; changes that come closer together are
/// merged (the registry hands the newest frame on its next try).
pub const FRAME_GAP_MS: u64 = 100;

/// The nominal 0..=255 value of each of the four levels per channel. The two middle levels are
/// not checked by eye yet (R1 item 4b); evenly spaced until they are.
pub const LEVELS: [u8; 4] = [0, 85, 170, 255];

/// What the model name says for a device we cannot drive.
pub const UNKNOWN_MODEL: &str = "Virpil device (not supported yet)";

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The diagnostics lines of one device (spec "First connect"). No serial: the key the
/// report shows is [`DeviceId::model`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Diag {
    /// The table's model id, when one matched.
    pub model: Option<String>,
    /// `measured`, `untested`, `unknown` or `no_leds`.
    pub status: &'static str,
    pub leds: usize,
    /// The report length in use (id included), once one worked.
    pub report_len: Option<u8>,
    pub frames: u64,
    pub resets: u64,
    /// The class of the last error ([`error_class`]).
    pub last_error: Option<&'static str>,
}

/// What every session of one plugin run shares.
#[derive(Default)]
pub struct Shared {
    /// Untested devices the user cleared with "Try this device".
    tried: Mutex<BTreeSet<DeviceId>>,
    diag: Mutex<BTreeMap<DeviceId, Diag>>,
}

impl Shared {
    pub fn set_tried(&self, id: &DeviceId, on: bool) {
        let mut t = lock(&self.tried);
        if on {
            t.insert(id.clone());
        } else {
            t.remove(id);
        }
    }

    pub fn tried(&self, id: &DeviceId) -> bool {
        lock(&self.tried).contains(id)
    }

    /// Per device, keyed without the serial. Two units of one model with no serial share a
    /// line.
    pub fn diagnostics(&self) -> Vec<(String, Diag)> {
        lock(&self.diag)
            .iter()
            .map(|(id, d)| (id.model().to_string(), d.clone()))
            .collect()
    }

    fn update(&self, id: &DeviceId, f: impl FnOnce(&mut Diag)) {
        f(lock(&self.diag).entry(id.clone()).or_default());
    }
}

/// The class of an error for the diagnostics report and the device card: `permission`,
/// `gone`, `refused`, `busy`, `limited`, `other` or `protocol`.
pub fn error_class(e: &DriverError) -> &'static str {
    match e {
        DriverError::Io(IoError::NoAccess) => "permission",
        DriverError::Io(IoError::Gone) => "gone",
        DriverError::Io(IoError::Refused(_)) => "refused",
        DriverError::Io(IoError::Busy) => "busy",
        DriverError::Io(IoError::Limited) => "limited",
        DriverError::Io(IoError::Other(_)) => "other",
        DriverError::Protocol(_) => "protocol",
    }
}

/// Everything a session needs from outside. One per plugin run; cheap to clone.
#[derive(Clone)]
pub struct Env {
    /// `None` until the byte layout is measured in: nothing is sent at all.
    pub layout: Option<Layout>,
    pub table: Arc<Table>,
    /// The plugin's storage, for the marker. Without it nothing is ever written.
    pub storage: Option<Storage>,
    pub shared: Arc<Shared>,
    /// Waits between the identity request and the reply (on the device's worker thread).
    pub sleep: Arc<dyn Fn(Duration) + Send + Sync>,
    /// Milliseconds, for the frame gap.
    pub clock: MsClock,
}

/// What this session can drive.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Target {
    /// Nothing measured, no identity, or no entry: listed, never written to.
    Unknown,
    NoLeds,
    Leds {
        family: Family,
        addresses: Vec<u8>,
        /// Driven only after "Try this device".
        untested: bool,
    },
}

/// The last state sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Last {
    /// After a failed write.
    Unknown,
    Sent(LedBuffer),
}

/// One open device. It is the [`DeviceDriver`] the registry runs on the device's worker.
pub struct Session {
    env: Env,
    id: Option<DeviceId>,
    len: Option<ReportLen>,
    target: Target,
    last: Last,
    last_frame_at: Option<u64>,
}

/// The output id of an address.
pub fn output_id(address: u8) -> OutputId {
    OutputId::new(&format!("led.{address}")).expect("led.N is a valid output id")
}

/// The address of an output id this driver made.
fn address_of(id: &OutputId) -> Option<u8> {
    id.as_str()
        .strip_prefix("led.")
        .and_then(|n| n.parse::<u8>().ok())
        .filter(|a| usize::from(*a) < LED_SLOTS)
}

/// The nearest of the four levels.
fn level(v: u8) -> u8 {
    ((u16::from(v) * 3 + 127) / 255) as u8
}

fn led_of(state: &OutputState) -> Led {
    match state {
        OutputState::Off => Led::OFF,
        OutputState::Colour(Rgb8 { r, g, b }) => Led::rgb(level(*r), level(*g), level(*b)),
        // Release, and kinds an indicator does not take, are the firmware's.
        _ => Led::Firmware,
    }
}

fn marker_key(id: &DeviceId) -> String {
    // FNV-1a over the id's text: a fixed-length key with no serial in it.
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in id.to_string().bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("written:{h:016x}")
}

fn indicator(address: u8, label: String) -> Output {
    Output {
        id: output_id(address),
        kind: OutputKind::Indicator {
            colour: ColourDepth::Rgb {
                bits: 2,
                levels: LEVELS.to_vec(),
            },
        },
        label,
    }
}

impl Session {
    pub fn new(env: Env) -> Session {
        Session {
            env,
            id: None,
            len: None,
            target: Target::Unknown,
            last: Last::Unknown,
            last_frame_at: None,
        }
    }

    fn all_firmware(&self) -> LedBuffer {
        match &self.target {
            Target::Leds { addresses, .. } => LedBuffer::for_addresses(addresses),
            _ => LedBuffer::for_addresses(&[]),
        }
    }

    fn diag(&self, f: impl FnOnce(&mut Diag)) {
        if let Some(id) = &self.id {
            self.env.shared.update(id, f);
        }
    }

    fn fail(&mut self, e: DriverError) -> DriverError {
        if e != DriverError::Io(IoError::Limited) {
            let class = error_class(&e);
            self.diag(|d| d.last_error = Some(class));
        }
        e
    }

    /// Whether the marker says we wrote to this device and never reset it. A marker that
    /// cannot be read counts as set.
    fn marker_set(&self) -> bool {
        match (&self.env.storage, &self.id) {
            (Some(s), Some(id)) => !matches!(s.get(&marker_key(id)), Ok(None)),
            _ => false,
        }
    }

    fn set_marker(&mut self) -> Result<(), DriverError> {
        let saved = match (&self.env.storage, &self.id) {
            (Some(s), Some(id)) => s.set(&marker_key(id), "1").is_ok(),
            _ => false,
        };
        if saved {
            Ok(())
        } else {
            // Nothing is written that a crash could leave behind unrecorded.
            Err(self.fail(DriverError::Io(IoError::Other(
                "the written-to marker could not be saved".into(),
            ))))
        }
    }

    fn clear_marker(&self) {
        if let (Some(s), Some(id)) = (&self.env.storage, &self.id) {
            // If this fails the marker stays: the next open resets once more. Harmless.
            let _ = s.remove(&marker_key(id));
        }
    }

    /// Sends one command. The first set-feature on a device tries 37 bytes, then 38, then 39
    /// when the OS refuses the length (`Other`); the length that worked is kept. Any other
    /// error is not retried with another length.
    fn send(
        &mut self,
        layout: &Layout,
        io: &mut dyn DeviceIo,
        cmd: &Command,
    ) -> Result<(), DriverError> {
        let mut len = self.len.unwrap_or(ReportLen::L37);
        loop {
            let r = layout
                .encode(cmd, len)
                .map_err(|e| DriverError::Protocol(e.to_string()))?;
            match io.set_feature(r.id(), r.body()) {
                Ok(()) => {
                    if self.len.is_none() {
                        self.len = Some(len);
                        let total = len.total() as u8;
                        self.diag(|d| d.report_len = Some(total));
                    }
                    return Ok(());
                }
                Err(IoError::Other(_)) if self.len.is_none() && len.next().is_some() => {
                    len = len.next().unwrap_or(len);
                }
                Err(e) => return Err(DriverError::Io(e)),
            }
        }
    }

    /// Gives every LED back; clears the marker. The last frame is then all "firmware".
    fn reset(&mut self, layout: &Layout, io: &mut dyn DeviceIo) -> Result<(), DriverError> {
        match self.send(layout, io, &Command::ResetLeds) {
            Ok(()) => {
                self.last = Last::Sent(self.all_firmware());
                self.clear_marker();
                self.diag(|d| d.resets += 1);
                Ok(())
            }
            Err(e @ DriverError::Io(IoError::Limited)) => Err(e),
            Err(e) => {
                self.last = Last::Unknown;
                Err(self.fail(e))
            }
        }
    }

    fn descriptor(
        &self,
        name: String,
        addresses: &[u8],
        labels: Option<&[crate::table::LedEntry]>,
    ) -> Descriptor {
        let mut outputs = Vec::new();
        let mut layout: Vec<Group> = Vec::new();
        for &a in addresses {
            let entry = labels.and_then(|l| l.iter().find(|e| e.address == a));
            let label =
                entry.map_or_else(|| format!("LED {}", u16::from(a) + 1), |e| e.label.clone());
            let group = entry
                .and_then(|e| e.group.clone())
                .unwrap_or_else(|| "LEDs".to_string());
            outputs.push(indicator(a, label));
            match layout.iter_mut().find(|g| g.name == group) {
                Some(g) => g.outputs.push(output_id(a)),
                None => layout.push(Group {
                    name: group,
                    outputs: vec![output_id(a)],
                }),
            }
        }
        Descriptor {
            model: name,
            outputs,
            inputs: Vec::new(),
            layout,
            mapped: labels.is_some(),
        }
    }

    fn unknown(&mut self) -> Descriptor {
        self.target = Target::Unknown;
        self.diag(|d| {
            d.model = None;
            d.status = "unknown";
            d.leds = 0;
        });
        self.descriptor(UNKNOWN_MODEL.to_string(), &[], None)
    }

    /// The identity read: set the request, wait, get the reply.
    fn identity(
        &mut self,
        layout: &Layout,
        io: &mut dyn DeviceIo,
    ) -> Result<crate::proto::Identity, DriverError> {
        self.send(layout, io, &Command::IdentityRead)
            .map_err(|e| self.fail(e))?;
        (self.env.sleep)(IDENTITY_WAIT);
        let len = self.len.unwrap_or(ReportLen::L37);
        let reply = io
            .get_feature(REPORT_ID, layout.identity_reply_len(len))
            .map_err(|e| self.fail(DriverError::Io(e)))?;
        layout
            .parse_identity(&reply)
            .map_err(|e| self.fail(DriverError::Protocol(e.to_string())))
    }
}

impl DeviceDriver for Session {
    fn opened(&mut self, id: &DeviceId) {
        self.id = Some(id.clone());
    }

    fn describe(&mut self, io: &mut dyn DeviceIo) -> Result<Descriptor, DriverError> {
        // Nothing measured, or no identity to key the marker by: no byte goes out.
        let (Some(layout), Some(id)) = (self.env.layout, self.id.clone()) else {
            return Ok(self.unknown());
        };
        let table = self.env.table.clone();
        if let Some(m) = table.no_leds_product(id.product) {
            // Open 6: a product our table marks as having no LEDs gets no identity read.
            self.target = Target::NoLeds;
            let name = m.name.clone();
            let mid = m.id.clone();
            self.diag(|d| {
                d.model = Some(mid);
                d.status = "no_leds";
                d.leds = 0;
            });
            return Ok(self.descriptor(name, &[], None));
        }
        // We wrote to it and never reset (a crash, a power cut): reset before anything else.
        // The target is not known yet, so the last frame is set from it below.
        if self.marker_set() {
            self.reset(&layout, io)?;
        }
        let ident = self.identity(&layout, io)?;
        let desc = match table.resolve(Some(&ident), id.product) {
            Resolved::Unknown => return Ok(self.unknown()),
            Resolved::Model(m) => match m.kind() {
                Kind::NoLeds => {
                    self.target = Target::NoLeds;
                    let mid = m.id.clone();
                    self.diag(|d| {
                        d.model = Some(mid);
                        d.status = "no_leds";
                        d.leds = 0;
                    });
                    self.descriptor(m.name.clone(), &[], None)
                }
                Kind::Leds(family) => {
                    let addresses = m.addresses();
                    let untested = m.status == Status::Untested;
                    let name = if untested {
                        format!("{} (untested)", m.name)
                    } else {
                        m.name.clone()
                    };
                    let (mid, n, st) = (m.id.clone(), addresses.len(), m.status.as_str());
                    self.diag(|d| {
                        d.model = Some(mid);
                        d.status = st;
                        d.leds = n;
                    });
                    let desc = self.descriptor(name, &addresses, m.leds.as_deref());
                    self.target = Target::Leds {
                        family,
                        addresses,
                        untested,
                    };
                    desc
                }
            },
            Resolved::Family(family) => {
                // Every address the frame can carry; a tester's mapping trims the list.
                let addresses: Vec<u8> = (0..LED_SLOTS as u8).collect();
                let n = addresses.len();
                self.diag(|d| {
                    d.model = None;
                    d.status = "untested";
                    d.leds = n;
                });
                let name = format!("Virpil {} (untested)", family.name().replace('-', " "));
                let desc = self.descriptor(name, &addresses, None);
                self.target = Target::Leds {
                    family,
                    addresses,
                    untested: true,
                };
                desc
            }
        };
        // Either never written, or reset just now: the device shows its own colours.
        self.last = Last::Sent(self.all_firmware());
        Ok(desc)
    }

    fn render(&mut self, io: &mut dyn DeviceIo, frame: &OutputFrame) -> Result<(), DriverError> {
        let (Some(layout), Some(id)) = (self.env.layout, self.id.clone()) else {
            return Ok(());
        };
        let Target::Leds {
            family,
            addresses,
            untested,
        } = self.target.clone()
        else {
            return Ok(());
        };
        if (untested && !self.env.shared.tried(&id)) || !layout.drives(family) {
            return Ok(());
        }
        let mut buffer = LedBuffer::for_addresses(&addresses);
        for (oid, state) in frame.states {
            if let Some(a) = address_of(oid) {
                // An output outside the entry cannot be set; the descriptor never lists one.
                let _ = buffer.set(a, led_of(state));
            }
        }
        if self.last == Last::Sent(buffer) {
            return Ok(());
        }
        if buffer.all_firmware() {
            return self.reset(&layout, io);
        }
        let now = (self.env.clock)();
        if self
            .last_frame_at
            .is_some_and(|t| now.saturating_sub(t) < FRAME_GAP_MS)
        {
            // Latest wins: the registry hands the newest frame on its next try.
            return Err(DriverError::Io(IoError::Limited));
        }
        let need_reset = match self.last {
            Last::Unknown => self.marker_set(),
            // A per-LED release needs the reset until R1 item 3a shows a plain "firmware"
            // value releases an LED.
            Last::Sent(before) => buffer.releases_from(&before),
        };
        if need_reset {
            self.reset(&layout, io)?;
        }
        self.set_marker()?;
        match self.send(
            &layout,
            io,
            &Command::LedFrame {
                family,
                leds: buffer,
            },
        ) {
            Ok(()) => {
                self.last = Last::Sent(buffer);
                self.last_frame_at = Some(now);
                self.diag(|d| d.frames += 1);
                Ok(())
            }
            Err(e @ DriverError::Io(IoError::Limited)) => Err(e),
            Err(e) => {
                self.last = Last::Unknown;
                Err(self.fail(e))
            }
        }
    }

    fn release(&mut self, io: &mut dyn DeviceIo) -> Result<(), DriverError> {
        let Some(layout) = self.env.layout else {
            return Ok(());
        };
        if !matches!(self.target, Target::Leds { .. }) {
            return Ok(());
        }
        // Nothing of ours shows: no write. (A marker left by an earlier run was dealt with by
        // the reset in `describe`, so the last frame is enough to know.)
        if matches!(self.last, Last::Sent(b) if b.all_firmware()) {
            return Ok(());
        }
        self.reset(&layout, io)
    }
}
