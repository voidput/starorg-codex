//! The mock device (spec section 6): a transport and two drivers with no hardware behind them.
//! It records every report it is sent and every frame rendered, and can be told to fail.
//! Compiled in always (small, no I/O); only tests and the app's mock backend register it.
//! Synthetic ids only: vendor `0xffff`.
//!
//! | Mock | Identity | Outputs |
//! |---|---|---|
//! | Test panel | `ffff:0001:ff00/SN-0001` | 10 indicators, RGB 2 bits, two layout groups |
//! | Test strip | `ffff:0002:ff00` (no serial) | 4 on/off indicators, one 8-step level, one 6-character text |
//!
//! Wire format of the mock drivers (made up, for the guard and the transport only): report
//! `0x01` reads 2 bytes of identity (`b'P'` or `b'S'`, then the unit's number); report `0x02` carries
//! one byte per output; report `0x03` with an empty body is the release.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use crate::driver::{DeviceDriver, DriverError, DriverSpec, HidMatch, OutputFrame};
use crate::io::{DeviceIo, HidGrant, Interface, IoError, RawIo, Transport};
use crate::kinds::{ColourDepth, Descriptor, Group, Output, OutputId, OutputKind, OutputState};

pub const VENDOR: u16 = 0xffff;
pub const PANEL: u16 = 0x0001;
pub const STRIP: u16 = 0x0002;
pub const USAGE_PAGE: u16 = 0xff00;
pub const PANEL_SERIAL: &str = "SN-0001";
pub const REPORT_IDENTITY: u8 = 0x01;
pub const REPORT_FRAME: u8 = 0x02;
pub const REPORT_RELEASE: u8 = 0x03;
/// The 2-bit RGB levels of the test panel, as if measured.
pub const PANEL_LEVELS: [u8; 4] = [0, 85, 170, 255];

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One thing the mock saw, per unit path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MockEvent {
    Open,
    Set {
        report: u8,
        body: Vec<u8>,
    },
    Get {
        report: u8,
        len: usize,
    },
    /// A frame a mock driver rendered: `(output, state)` for every output.
    Frame(Vec<(String, OutputState)>),
    Release,
}

#[derive(Default)]
struct Unit {
    iface: Option<Interface>,
    plugged: bool,
    fail_open: Option<IoError>,
    fail_io: Option<IoError>,
    events: Vec<MockEvent>,
    /// Scripted answers to a get-feature, by report id (a unit plugged with
    /// [`MockTransport::plug_as`]).
    replies: Vec<(u8, Vec<u8>)>,
}

#[derive(Default)]
struct State {
    units: Vec<Unit>,
    blocked: bool,
    /// Calls waiting behind `blocked` now.
    waiting: usize,
    enumerated: usize,
    opened: usize,
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    wake: Condvar,
}

/// The mock transport. Clone it to keep a handle for the test.
#[derive(Clone, Default)]
pub struct MockTransport {
    shared: Arc<Shared>,
}

impl MockTransport {
    pub fn new() -> MockTransport {
        MockTransport::default()
    }

    /// Plugs in a unit; returns its path (`mock:<n>`).
    pub fn plug(&self, product: u16, serial: Option<&str>) -> String {
        let mut st = lock(&self.shared.state);
        let path = format!("mock:{}", st.units.len());
        st.units.push(Unit {
            iface: Some(Interface {
                vendor: VENDOR,
                product,
                usage_page: USAGE_PAGE,
                interface: 1,
                serial: serial.map(str::to_string),
                path: path.clone(),
            }),
            plugged: true,
            ..Unit::default()
        });
        path
    }

    /// Plugs in a unit with any identity, for another driver's tests (synthetic serials
    /// only). It answers a get-feature with what [`Self::reply`] scripted, else nothing; the
    /// mock drivers do not match it unless its vendor is [`VENDOR`].
    pub fn plug_as(
        &self,
        vendor: u16,
        product: u16,
        usage_page: u16,
        interface: i32,
        serial: Option<&str>,
    ) -> String {
        let mut st = lock(&self.shared.state);
        let path = format!("mock:{}", st.units.len());
        st.units.push(Unit {
            iface: Some(Interface {
                vendor,
                product,
                usage_page,
                interface,
                serial: serial.map(str::to_string),
                path: path.clone(),
            }),
            plugged: true,
            ..Unit::default()
        });
        path
    }

    /// What this unit answers to a get-feature of `report` from now on.
    pub fn reply(&self, path: &str, report: u8, body: &[u8]) {
        self.with(path, |u| {
            u.replies.retain(|(r, _)| *r != report);
            u.replies.push((report, body.to_vec()));
        });
    }

    /// The test panel, `ffff:0001:ff00/SN-0001`.
    pub fn plug_panel(&self) -> String {
        self.plug(PANEL, Some(PANEL_SERIAL))
    }

    /// The test strip, `ffff:0002:ff00`, no serial.
    pub fn plug_strip(&self) -> String {
        self.plug(STRIP, None)
    }

    fn with<R>(&self, path: &str, f: impl FnOnce(&mut Unit) -> R) -> Option<R> {
        let mut st = lock(&self.shared.state);
        st.units
            .iter_mut()
            .find(|u| u.iface.as_ref().is_some_and(|i| i.path == path))
            .map(f)
    }

    pub fn unplug(&self, path: &str) {
        self.with(path, |u| u.plugged = false);
    }

    pub fn replug(&self, path: &str) {
        self.with(path, |u| u.plugged = true);
    }

    /// The next opens of this unit fail with `e` (`NoAccess`, `Busy`); `None` clears it.
    pub fn fail_open(&self, path: &str, e: Option<IoError>) {
        self.with(path, |u| u.fail_open = e);
    }

    /// Every report to this unit fails with `e` (`Gone` mid-session); `None` clears it.
    pub fn fail_io(&self, path: &str, e: Option<IoError>) {
        self.with(path, |u| u.fail_io = e);
    }

    /// While blocked, every report waits (a slow device), so changes pile up behind it.
    pub fn block(&self, on: bool) {
        lock(&self.shared.state).blocked = on;
        self.shared.wake.notify_all();
    }

    /// Calls waiting behind [`Self::block`] now.
    pub fn waiting(&self) -> usize {
        lock(&self.shared.state).waiting
    }

    /// How often the units were listed and how often one was opened (tried or not).
    pub fn looked(&self) -> (usize, usize) {
        let st = lock(&self.shared.state);
        (st.enumerated, st.opened)
    }

    /// Everything this unit saw, then cleared.
    pub fn take(&self, path: &str) -> Vec<MockEvent> {
        self.with(path, |u| std::mem::take(&mut u.events))
            .unwrap_or_default()
    }

    /// Only the frames this unit's driver rendered, then everything is cleared.
    pub fn frames(&self, path: &str) -> Vec<Vec<(String, OutputState)>> {
        self.take(path)
            .into_iter()
            .filter_map(|e| match e {
                MockEvent::Frame(f) => Some(f),
                _ => None,
            })
            .collect()
    }

    fn record(&self, path: &str, e: MockEvent) {
        self.with(path, |u| u.events.push(e));
    }

    /// The driver spec of the test panel and strip, for plugin `owner`.
    pub fn driver(&self, owner: &str) -> DriverSpec {
        let t = self.clone();
        DriverSpec {
            owner: owner.to_string(),
            grants: vec![grant()],
            matches: vec![HidMatch {
                vendor: VENDOR,
                product: None,
                usage_page: USAGE_PAGE,
                interface: None,
            }],
            make: Arc::new(move || {
                Box::new(MockDriver {
                    t: t.clone(),
                    path: None,
                    desc: None,
                })
            }),
        }
    }
}

/// The `hid` grant the mock drivers need.
pub fn grant() -> HidGrant {
    HidGrant {
        vendor: VENDOR,
        usage_page: USAGE_PAGE,
        feature_reports: vec![REPORT_IDENTITY, REPORT_FRAME, REPORT_RELEASE],
    }
}

struct MockIo {
    t: MockTransport,
    path: String,
}

impl MockIo {
    fn gate(&self) -> Result<(), IoError> {
        let mut st = lock(&self.t.shared.state);
        let held = st.blocked;
        if held {
            st.waiting += 1;
        }
        while st.blocked {
            st = self
                .t
                .shared
                .wake
                .wait_timeout(st, Duration::from_millis(50))
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        if held {
            st.waiting -= 1;
        }
        let unit = st
            .units
            .iter()
            .find(|u| u.iface.as_ref().is_some_and(|i| i.path == self.path));
        match unit {
            Some(u) if !u.plugged => Err(IoError::Gone),
            Some(u) => match &u.fail_io {
                Some(e) => Err(e.clone()),
                None => Ok(()),
            },
            None => Err(IoError::Gone),
        }
    }
}

impl RawIo for MockIo {
    fn set_feature(&mut self, report: u8, body: &[u8]) -> Result<(), IoError> {
        self.gate()?;
        self.t.record(
            &self.path,
            MockEvent::Set {
                report,
                body: body.to_vec(),
            },
        );
        Ok(())
    }

    fn get_feature(&mut self, report: u8, len: usize) -> Result<Vec<u8>, IoError> {
        self.gate()?;
        self.t.record(&self.path, MockEvent::Get { report, len });
        let scripted = self
            .t
            .with(&self.path, |u| {
                u.replies
                    .iter()
                    .find(|(r, _)| *r == report)
                    .map(|(_, b)| b.clone())
            })
            .flatten();
        if let Some(body) = scripted {
            return Ok(body);
        }
        let unit = lock(&self.t.shared.state)
            .units
            .iter()
            .enumerate()
            .find_map(|(n, u)| {
                u.iface
                    .as_ref()
                    .filter(|i| i.path == self.path)
                    .map(|i| (n, i.product))
            });
        match (report, unit) {
            (REPORT_IDENTITY, Some((n, PANEL))) => Ok(vec![b'P', n as u8]),
            (REPORT_IDENTITY, Some((n, STRIP))) => Ok(vec![b'S', n as u8]),
            _ => Ok(Vec::new()),
        }
    }
}

impl Transport for MockTransport {
    fn enumerate(&self) -> Result<Vec<Interface>, IoError> {
        let mut st = lock(&self.shared.state);
        st.enumerated += 1;
        Ok(st
            .units
            .iter()
            .filter(|u| u.plugged)
            .filter_map(|u| u.iface.clone())
            .collect())
    }

    fn open(&self, iface: &Interface) -> Result<Box<dyn RawIo>, IoError> {
        lock(&self.shared.state).opened += 1;
        let fail = self
            .with(&iface.path, |u| {
                if !u.plugged {
                    Some(IoError::Gone)
                } else {
                    u.fail_open.clone()
                }
            })
            .unwrap_or(Some(IoError::Gone));
        if let Some(e) = fail {
            return Err(e);
        }
        self.record(&iface.path, MockEvent::Open);
        Ok(Box::new(MockIo {
            t: self.clone(),
            path: iface.path.clone(),
        }))
    }
}

fn id(s: &str) -> OutputId {
    OutputId::new(s).expect("mock output ids are valid")
}

/// The test panel's descriptor.
pub fn panel_descriptor() -> Descriptor {
    let led = |i: usize| Output {
        id: id(&format!("led.{i}")),
        kind: OutputKind::Indicator {
            colour: ColourDepth::Rgb {
                bits: 2,
                levels: PANEL_LEVELS.to_vec(),
            },
        },
        label: format!("Light {}", i + 1),
    };
    Descriptor {
        model: "Test panel".into(),
        outputs: (0..10).map(led).collect(),
        inputs: Vec::new(),
        layout: vec![
            Group {
                name: "Left".into(),
                outputs: (0..5).map(|i| id(&format!("led.{i}"))).collect(),
            },
            Group {
                name: "Right".into(),
                outputs: (5..10).map(|i| id(&format!("led.{i}"))).collect(),
            },
        ],
        mapped: true,
    }
}

/// The test strip's descriptor.
pub fn strip_descriptor() -> Descriptor {
    let mut outputs: Vec<Output> = (0..4)
        .map(|i| Output {
            id: id(&format!("led.{i}")),
            kind: OutputKind::Indicator {
                colour: ColourDepth::OnOff,
            },
            label: format!("Light {}", i + 1),
        })
        .collect();
    outputs.push(Output {
        id: id("bar"),
        kind: OutputKind::Level { steps: 8 },
        label: "Bar".into(),
    });
    outputs.push(Output {
        id: id("text"),
        kind: OutputKind::Text { chars: 6 },
        label: "Text".into(),
    });
    let all = outputs.iter().map(|o| o.id.clone()).collect();
    Descriptor {
        model: "Test strip".into(),
        outputs,
        inputs: Vec::new(),
        layout: vec![Group {
            name: "Strip".into(),
            outputs: all,
        }],
        mapped: false,
    }
}

struct MockDriver {
    t: MockTransport,
    path: Option<String>,
    desc: Option<Descriptor>,
}

/// One byte per output: `0xff` release, else the state.
fn encode(state: &OutputState) -> u8 {
    match state {
        OutputState::Release => 0xff,
        OutputState::Off => 0,
        OutputState::Colour(c) => {
            let q = |v: u8| v / 85;
            (q(c.r) << 4) | (q(c.g) << 2) | q(c.b)
        }
        OutputState::Level(l) => (*l).min(0xfe) as u8,
        OutputState::Text(t) => t.len().min(0xfe) as u8,
    }
}

impl DeviceDriver for MockDriver {
    fn describe(&mut self, io: &mut dyn DeviceIo) -> Result<Descriptor, DriverError> {
        let reply = io.get_feature(REPORT_IDENTITY, 2)?;
        let desc = match reply.first() {
            Some(b'P') => panel_descriptor(),
            Some(b'S') => strip_descriptor(),
            _ => return Err(DriverError::Protocol("unknown model".into())),
        };
        // The second byte is the unit's number: the driver records under its path.
        self.path = reply.get(1).map(|n| format!("mock:{n}"));
        self.desc = Some(desc.clone());
        Ok(desc)
    }

    fn render(&mut self, io: &mut dyn DeviceIo, frame: &OutputFrame) -> Result<(), DriverError> {
        let body: Vec<u8> = frame.states.iter().map(|(_, s)| encode(s)).collect();
        io.set_feature(REPORT_FRAME, &body)?;
        if let Some(p) = &self.path {
            self.t.record(
                p,
                MockEvent::Frame(
                    frame
                        .states
                        .iter()
                        .map(|(o, s)| (o.to_string(), s.clone()))
                        .collect(),
                ),
            );
        }
        Ok(())
    }

    fn release(&mut self, io: &mut dyn DeviceIo) -> Result<(), DriverError> {
        io.set_feature(REPORT_RELEASE, &[])?;
        if let Some(p) = &self.path {
            self.t.record(p, MockEvent::Release);
        }
        Ok(())
    }
}
