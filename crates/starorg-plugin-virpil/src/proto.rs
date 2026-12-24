//! The only module that can make a report (spec "Command allowlist").
//!
//! Protocol facts used here, and where each is written down:
//!
//! | Fact | Source |
//! |---|---|
//! | Vendor `0x3344`; the LED interface is USB interface 1, usage page `0xFF00` | v2-plugin-framework.md 5.1; v2-virpil-leds.md "Detection" |
//! | Report id `0x02`, 37 bytes with the id: id, command, address (2 bytes), length, 32-byte buffer | v2-plugin-framework.md 5.1 |
//! | 38 and 39 bytes as the length probe after 37 | v2-virpil-leds.md "Detection" step 5 |
//! | One byte per LED, indexed by address; `0x00` leaves the LED to the firmware; anything else is an override with 2 bits each of red, green, blue | v2-plugin-framework.md 5.1 |
//! | "Off" (an override with no light) and "firmware" are two different values | v2-virpil-leds.md "Measured" #10 |
//! | Every frame that worked used the first address and no length value | v2-virpil-leds.md "Measured" #6 |
//! | The identity read is set, wait 100 ms, get | v2-virpil-leds.md "Measured" #4 |
//! | Three commands only: identity read, LED frame (per family), reset; no aux command | v2-virpil-leds.md "Command allowlist", "Measured" #7 |
//!
//! Not in any spec, so not in this file: the command byte of each of the three commands, the
//! identity read's address and length, where the codes sit in the identity reply, the bit
//! order of the colour channels in an LED byte, what tells an override apart from `0x00`, and
//! the flash report. They live in the owner's notes until the provenance question (spec
//! Open 1) is decided and V0 is done. Until then [`Layout::MEASURED`] is `None`, nothing can
//! be encoded, and the driver lights nothing.

use std::fmt;
use std::time::Duration;

/// The vendor id of every Virpil device.
pub const VENDOR: u16 = 0x3344;
/// The usage page of the LED interface.
pub const USAGE_PAGE: u16 = 0xff00;
/// The USB interface number of the LED interface.
pub const INTERFACE: i32 = 1;
/// The one report id the crate knows. There is no constant for another.
pub const REPORT_ID: u8 = 0x02;
/// LEDs one frame carries (the 32-byte buffer).
pub const LED_SLOTS: usize = 32;
/// Between the identity request and reading the reply. All measured reads used 100 ms; a
/// shorter wait is untested.
pub const IDENTITY_WAIT: Duration = Duration::from_millis(100);

/// The longest report, id included.
const MAX_LEN: usize = 39;
/// Bytes before the LED buffer in a body: command, address (2), length.
const HEADER: usize = 4;

/// A report's length, id included. 37 first; 38 and 39 only when the OS refuses the shorter
/// one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ReportLen {
    L37,
    L38,
    L39,
}

impl ReportLen {
    /// In the order the probe tries them.
    pub const PROBE: [ReportLen; 3] = [ReportLen::L37, ReportLen::L38, ReportLen::L39];

    /// Bytes with the report id.
    pub const fn total(self) -> usize {
        match self {
            ReportLen::L37 => 37,
            ReportLen::L38 => 38,
            ReportLen::L39 => 39,
        }
    }

    /// Bytes without the report id: what `DeviceIo` takes.
    pub const fn body(self) -> usize {
        self.total() - 1
    }

    pub const fn next(self) -> Option<ReportLen> {
        match self {
            ReportLen::L37 => Some(ReportLen::L38),
            ReportLen::L38 => Some(ReportLen::L39),
            ReportLen::L39 => None,
        }
    }
}

/// Which LED frame command a device takes. Aux is not here: it was never driven (spec
/// "Measured" #7), so the codec cannot express it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Family {
    Panel,
    PrimeGrip,
    OlderGrip,
}

impl Family {
    pub const ALL: [Family; 3] = [Family::Panel, Family::PrimeGrip, Family::OlderGrip];

    /// The name in `data/devices.toml`.
    pub const fn name(self) -> &'static str {
        match self {
            Family::Panel => "panel",
            Family::PrimeGrip => "prime-grip",
            Family::OlderGrip => "older-grip",
        }
    }

    const fn index(self) -> usize {
        match self {
            Family::Panel => 0,
            Family::PrimeGrip => 1,
            Family::OlderGrip => 2,
        }
    }
}

/// One LED in a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Led {
    /// Left to the firmware: the user's own profile colour shows.
    #[default]
    Firmware,
    /// Ours. Each channel `0..=3`; all zero is "off".
    Override { r: u8, g: u8, b: u8 },
}

impl Led {
    pub const OFF: Led = Led::Override { r: 0, g: 0, b: 0 };

    /// An override, each channel cut to 2 bits.
    pub const fn rgb(r: u8, g: u8, b: u8) -> Led {
        Led::Override {
            r: if r > 3 { 3 } else { r },
            g: if g > 3 { 3 } else { g },
            b: if b > 3 { 3 } else { b },
        }
    }

    pub const fn is_override(self) -> bool {
        matches!(self, Led::Override { .. })
    }
}

/// The 32 LEDs of one frame. Only the addresses it was made for can be set.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct LedBuffer {
    leds: [Led; LED_SLOTS],
    allowed: u32,
}

impl fmt::Debug for LedBuffer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let set: Vec<(usize, Led)> = self
            .leds
            .iter()
            .enumerate()
            .filter(|(_, l)| l.is_override())
            .map(|(a, l)| (a, *l))
            .collect();
        f.debug_struct("LedBuffer")
            .field("overrides", &set)
            .finish()
    }
}

/// An address outside the model's entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotAnAddress(pub u8);

impl LedBuffer {
    /// Every LED left to the firmware; only `addresses` (each below 32) can be set later. An
    /// address of 32 or more is ignored.
    pub fn for_addresses(addresses: &[u8]) -> LedBuffer {
        let allowed = addresses
            .iter()
            .filter(|a| usize::from(**a) < LED_SLOTS)
            .fold(0u32, |m, a| m | (1 << a));
        LedBuffer {
            leds: [Led::Firmware; LED_SLOTS],
            allowed,
        }
    }

    pub fn set(&mut self, address: u8, led: Led) -> Result<(), NotAnAddress> {
        if usize::from(address) >= LED_SLOTS || self.allowed & (1 << address) == 0 {
            return Err(NotAnAddress(address));
        }
        self.leds[usize::from(address)] = led;
        Ok(())
    }

    pub fn get(&self, address: u8) -> Led {
        self.leds
            .get(usize::from(address))
            .copied()
            .unwrap_or_default()
    }

    pub fn leds(&self) -> &[Led; LED_SLOTS] {
        &self.leds
    }

    /// Every LED is the firmware's.
    pub fn all_firmware(&self) -> bool {
        self.leds.iter().all(|l| *l == Led::Firmware)
    }

    /// Some LED overridden in `before` is the firmware's here (a per-LED release).
    pub fn releases_from(&self, before: &LedBuffer) -> bool {
        self.leds
            .iter()
            .zip(before.leds.iter())
            .any(|(now, was)| *now == Led::Firmware && was.is_override())
    }
}

/// The three commands, and no other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// One fixed request: the builder takes no address, so no other memory can be read.
    IdentityRead,
    LedFrame {
        family: Family,
        leds: LedBuffer,
    },
    ResetLeds,
}

/// A report ready for `DeviceIo::set_feature`. Only this module makes one.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Report {
    bytes: [u8; MAX_LEN],
    len: u8,
}

impl fmt::Debug for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Report({:02x?})", &self.bytes[..usize::from(self.len)])
    }
}

impl Report {
    pub fn id(&self) -> u8 {
        self.bytes[0]
    }

    /// The body after the report id.
    pub fn body(&self) -> &[u8] {
        &self.bytes[1..usize::from(self.len)]
    }

    pub fn length(&self) -> ReportLen {
        match self.len {
            37 => ReportLen::L37,
            38 => ReportLen::L38,
            _ => ReportLen::L39,
        }
    }
}

/// The codes of an identity reply.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Identity {
    pub base: u8,
    pub grip: u8,
    pub board: u8,
    pub side: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProtoError {
    /// The reply is shorter than the identity block.
    Short { got: usize, need: usize },
    /// No measured command for this family.
    NoCommand(Family),
}

impl fmt::Display for ProtoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ProtoError::Short { got, need } => {
                write!(f, "identity reply of {got} bytes, {need} needed")
            }
            ProtoError::NoCommand(fam) => write!(f, "no measured frame command for {}", fam.name()),
        }
    }
}

/// Where the codes sit in an identity reply (offsets into the body, report id not counted).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct IdentityLayout {
    base: usize,
    grip: usize,
    board: usize,
    side: usize,
}

impl IdentityLayout {
    /// The reply must be longer than the largest offset.
    const fn need(&self) -> usize {
        let mut m = self.base;
        if self.grip > m {
            m = self.grip;
        }
        if self.board > m {
            m = self.board;
        }
        if self.side > m {
            m = self.side;
        }
        m + 1
    }
}

/// How an override LED becomes one byte: a marker that makes it non-zero, and where each
/// 2-bit channel sits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct LedEncoding {
    flag: u8,
    r_shift: u8,
    g_shift: u8,
    b_shift: u8,
}

/// Every byte value the encoder needs that no spec gives. Measured values go here, each with a
/// comment on where it was measured, and nowhere else (spec "Command allowlist").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    /// The identity read's header: command, address (2), length. The rest of the body is zero.
    identity_request: [u8; HEADER],
    identity: IdentityLayout,
    /// The LED frame command per family, in [`Family::index`] order. `None`: not measured,
    /// never driven.
    frame_command: [Option<u8>; 3],
    /// The reset's header. The rest of the body is zero.
    reset: [u8; HEADER],
    led: LedEncoding,
}

impl Layout {
    /// The measured layout. `None` until the owner moves the byte values in from the notes
    /// (spec Open 1, R1 item 6). While it is `None` the driver sends nothing at all.
    pub const MEASURED: Option<Layout> = None;

    /// Made up for this crate's tests. Not the device's protocol: never sent to hardware (it
    /// exists only under `cfg(test)`, and the hardware tests use [`Self::MEASURED`]).
    #[cfg(test)]
    pub const SYNTHETIC: Layout = Layout {
        identity_request: [0xa1, 0x00, 0x00, 0x08],
        identity: IdentityLayout {
            base: 4,
            grip: 5,
            board: 6,
            side: 7,
        },
        frame_command: [Some(0xa2), Some(0xa3), Some(0xa4)],
        reset: [0xa5, 0x00, 0x00, 0x00],
        led: LedEncoding {
            flag: 0x40,
            r_shift: 4,
            g_shift: 2,
            b_shift: 0,
        },
    };

    /// A command byte of the allowlist (the first body byte of every report this layout
    /// encodes).
    pub fn commands(&self) -> Vec<u8> {
        let mut c = vec![self.identity_request[0], self.reset[0]];
        c.extend(self.frame_command.iter().flatten());
        c
    }

    /// Whether this family has a measured frame command.
    pub fn drives(&self, family: Family) -> bool {
        self.frame_command[family.index()].is_some()
    }

    /// The byte for one LED.
    pub fn led_byte(&self, led: Led) -> u8 {
        match led {
            Led::Firmware => 0x00,
            Led::Override { r, g, b } => {
                let e = self.led;
                e.flag | ((r & 3) << e.r_shift) | ((g & 3) << e.g_shift) | ((b & 3) << e.b_shift)
            }
        }
    }

    /// Builds the report for `cmd` at length `len`. Bytes past the 36-byte body (lengths 38
    /// and 39) are zero.
    pub fn encode(&self, cmd: &Command, len: ReportLen) -> Result<Report, ProtoError> {
        let mut bytes = [0u8; MAX_LEN];
        bytes[0] = REPORT_ID;
        match cmd {
            Command::IdentityRead => bytes[1..=HEADER].copy_from_slice(&self.identity_request),
            Command::ResetLeds => bytes[1..=HEADER].copy_from_slice(&self.reset),
            Command::LedFrame { family, leds } => {
                let cmd =
                    self.frame_command[family.index()].ok_or(ProtoError::NoCommand(*family))?;
                // Address 0 and no length value: the only frames seen working.
                bytes[1] = cmd;
                for (slot, led) in bytes[1 + HEADER..1 + HEADER + LED_SLOTS]
                    .iter_mut()
                    .zip(leds.leds())
                {
                    *slot = self.led_byte(*led);
                }
            }
        }
        Ok(Report {
            bytes,
            len: len.total() as u8,
        })
    }

    /// How many body bytes to read back for the identity reply at this length.
    pub fn identity_reply_len(&self, len: ReportLen) -> usize {
        len.body()
    }

    /// Reads the codes from a reply (report id not included). Checks the length before every
    /// read and never indexes past the buffer (threat model R33).
    pub fn parse_identity(&self, reply: &[u8]) -> Result<Identity, ProtoError> {
        let l = self.identity;
        let need = l.need();
        let at = |i: usize| reply.get(i).copied();
        match (at(l.base), at(l.grip), at(l.board), at(l.side)) {
            (Some(base), Some(grip), Some(board), Some(side)) => Ok(Identity {
                base,
                grip,
                board,
                side,
            }),
            _ => Err(ProtoError::Short {
                got: reply.len(),
                need,
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use starorg_devices::{Guard, HidGrant, IoError, NEVER, Refusal};

    use super::*;

    const L: Layout = Layout::SYNTHETIC;

    fn every_command() -> Vec<Command> {
        let mut leds = LedBuffer::for_addresses(&(0..32).collect::<Vec<u8>>());
        for a in 0..32u8 {
            leds.set(a, Led::rgb(a % 4, (a / 4) % 4, (a / 16) % 4))
                .unwrap();
        }
        let mut cmds = vec![Command::IdentityRead, Command::ResetLeds];
        for family in Family::ALL {
            cmds.push(Command::LedFrame {
                family,
                leds: LedBuffer::for_addresses(&[]),
            });
            cmds.push(Command::LedFrame { family, leds });
        }
        cmds
    }

    fn virpil_guard() -> Guard {
        let grant = HidGrant {
            vendor: VENDOR,
            usage_page: USAGE_PAGE,
            feature_reports: vec![REPORT_ID],
        };
        Guard::new(VENDOR, USAGE_PAGE, &[grant], Arc::new(|| 0))
    }

    #[test]
    fn every_command_and_family_encodes_to_report_two_and_an_allowed_command() {
        let allowed = L.commands();
        for cmd in every_command() {
            for len in ReportLen::PROBE {
                let r = L.encode(&cmd, len).unwrap();
                assert_eq!(r.id(), REPORT_ID, "{cmd:?}");
                assert_eq!(r.body().len(), len.body());
                assert_eq!(r.length(), len);
                assert!(allowed.contains(&r.body()[0]), "{cmd:?}");
                // Bytes past the 36-byte body are zero.
                assert!(r.body()[36..].iter().all(|b| *b == 0));
            }
        }
    }

    #[test]
    fn no_encoded_report_matches_the_never_send_list_or_leaves_the_allowed_shape() {
        // Threat model T12: whatever the encoder makes passes the never-send list and the
        // allowed shapes of `starorg-devices`, and so cannot be the flash report.
        let mut g = virpil_guard();
        for cmd in every_command() {
            for len in ReportLen::PROBE {
                let r = L.encode(&cmd, len).unwrap();
                assert!(
                    !NEVER
                        .iter()
                        .any(|p| p.matches(VENDOR, USAGE_PAGE, r.id(), r.body())),
                    "{cmd:?}"
                );
                assert_eq!(g.check_set(r.id(), r.body()), Ok(()), "{cmd:?}");
            }
        }
        // And anything of another shape is refused there.
        assert_eq!(
            g.check_set(0x03, &[0; 36]),
            Err(IoError::Refused(Refusal::NeverSend))
        );
    }

    #[test]
    fn a_frame_is_command_address_zero_no_length_then_one_byte_per_led() {
        let mut leds = LedBuffer::for_addresses(&[0, 1, 2, 9]);
        leds.set(0, Led::rgb(3, 0, 0)).unwrap();
        leds.set(1, Led::OFF).unwrap();
        leds.set(9, Led::rgb(1, 2, 3)).unwrap();
        let r = L
            .encode(
                &Command::LedFrame {
                    family: Family::Panel,
                    leds,
                },
                ReportLen::L37,
            )
            .unwrap();
        let mut want = vec![0xa2, 0, 0, 0];
        let mut buf = [0u8; 32];
        buf[0] = 0x40 | (3 << 4);
        buf[1] = 0x40;
        buf[9] = 0x40 | (1 << 4) | (2 << 2) | 3;
        want.extend_from_slice(&buf);
        assert_eq!(r.body(), want.as_slice());
    }

    #[test]
    fn firmware_is_zero_and_every_override_is_another_distinct_byte() {
        let mut layouts = vec![L];
        layouts.extend(Layout::MEASURED);
        for l in layouts {
            assert_eq!(l.led_byte(Led::Firmware), 0x00);
            let mut seen = std::collections::BTreeSet::new();
            for r in 0..4 {
                for g in 0..4 {
                    for b in 0..4 {
                        let byte = l.led_byte(Led::rgb(r, g, b));
                        assert_ne!(byte, 0x00, "{r} {g} {b}");
                        assert!(seen.insert(byte), "{r} {g} {b}");
                    }
                }
            }
        }
    }

    #[test]
    fn an_address_outside_the_entry_cannot_be_set() {
        let mut leds = LedBuffer::for_addresses(&[0, 1, 40]);
        assert_eq!(leds.set(2, Led::OFF), Err(NotAnAddress(2)));
        assert_eq!(leds.set(32, Led::OFF), Err(NotAnAddress(32)));
        assert_eq!(leds.set(40, Led::OFF), Err(NotAnAddress(40)));
        assert_eq!(leds.set(255, Led::OFF), Err(NotAnAddress(255)));
        leds.set(1, Led::OFF).unwrap();
        assert_eq!(leds.get(1), Led::OFF);
        assert_eq!(leds.get(200), Led::Firmware);
    }

    #[test]
    fn a_family_without_a_measured_command_encodes_nothing() {
        let mut l = L;
        l.frame_command[Family::OlderGrip.index()] = None;
        assert!(!l.drives(Family::OlderGrip));
        let cmd = Command::LedFrame {
            family: Family::OlderGrip,
            leds: LedBuffer::for_addresses(&[]),
        };
        assert_eq!(
            l.encode(&cmd, ReportLen::L37),
            Err(ProtoError::NoCommand(Family::OlderGrip))
        );
    }

    #[test]
    fn identity_replies_short_long_and_empty_give_an_error_never_a_panic() {
        // Synthetic reply: four leading bytes, then base, grip, board, side.
        let good = [0, 0, 0, 0, 0x11, 0x22, 0x33, 0x44];
        assert_eq!(
            L.parse_identity(&good),
            Ok(Identity {
                base: 0x11,
                grip: 0x22,
                board: 0x33,
                side: 0x44
            })
        );
        let mut long = good.to_vec();
        long.extend([0xff; 60]);
        assert_eq!(L.parse_identity(&long), L.parse_identity(&good));
        for n in 0..good.len() {
            assert_eq!(
                L.parse_identity(&good[..n]),
                Err(ProtoError::Short { got: n, need: 8 }),
                "{n}"
            );
        }
        // Every length up to the longest read, every fill byte: no panic.
        for n in 0..=64 {
            for fill in [0x00, 0x7f, 0xff] {
                let _ = L.parse_identity(&vec![fill; n]);
            }
        }
    }

    #[test]
    fn lengths_count_the_report_id() {
        assert_eq!(ReportLen::L37.body(), 36);
        assert_eq!(ReportLen::L39.total(), 39);
        assert_eq!(ReportLen::L37.next(), Some(ReportLen::L38));
        assert_eq!(ReportLen::L39.next(), None);
    }
}
