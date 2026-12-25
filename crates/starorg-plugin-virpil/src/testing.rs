//! Test support: the fake port, an in-memory plugin storage, and the synthetic report bytes.
//! Synthetic ids and the synthetic layout only ([`Layout::SYNTHETIC`]).

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use starorg_devices::{DeviceId, DeviceIo, IoError, MsClock};
use starorg_plugin_api::{Storage, StorageBackend, StorageError};

use crate::proto::Layout;
use crate::session::{Env, Shared};
use crate::table::Table;

/// One call the fake port saw.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Call {
    Set(u8, Vec<u8>),
    Get(u8, usize),
}

/// A `DeviceIo` that records every report, plays back a scripted identity reply, and can
/// refuse body lengths, refuse everything, or hold writes back like the cap.
#[derive(Default)]
pub struct FakePort {
    pub calls: Vec<Call>,
    pub reply: Vec<u8>,
    /// Body lengths the "OS" refuses with `Other`.
    pub refuse_lens: Vec<usize>,
    /// Every call fails with this.
    pub fail: Option<IoError>,
    /// Set-features fail with `Limited` (nothing recorded).
    pub limited: bool,
}

impl FakePort {
    pub fn with_reply(reply: &[u8]) -> FakePort {
        FakePort {
            reply: reply.to_vec(),
            ..FakePort::default()
        }
    }

    /// The bodies set, in order.
    pub fn sets(&self) -> Vec<Vec<u8>> {
        self.calls
            .iter()
            .filter_map(|c| match c {
                Call::Set(_, b) => Some(b.clone()),
                Call::Get(..) => None,
            })
            .collect()
    }

    pub fn take(&mut self) -> Vec<Call> {
        std::mem::take(&mut self.calls)
    }
}

impl DeviceIo for FakePort {
    fn set_feature(&mut self, report: u8, body: &[u8]) -> Result<(), IoError> {
        if let Some(e) = &self.fail {
            return Err(e.clone());
        }
        if self.refuse_lens.contains(&body.len()) {
            return Err(IoError::Other("invalid argument".into()));
        }
        if self.limited {
            return Err(IoError::Limited);
        }
        self.calls.push(Call::Set(report, body.to_vec()));
        Ok(())
    }

    fn get_feature(&mut self, report: u8, len: usize) -> Result<Vec<u8>, IoError> {
        if let Some(e) = &self.fail {
            return Err(e.clone());
        }
        self.calls.push(Call::Get(report, len));
        let mut r = self.reply.clone();
        r.truncate(len);
        Ok(r)
    }
}

/// Plugin storage in memory. Clone it to look inside.
#[derive(Clone, Default)]
pub struct MemStorage(pub Arc<Mutex<BTreeMap<String, String>>>);

impl StorageBackend for MemStorage {
    fn get(&self, key: &str) -> Result<Option<String>, StorageError> {
        Ok(self.0.lock().unwrap().get(key).cloned())
    }
    fn set(&self, key: &str, value: &str) -> Result<(), StorageError> {
        self.0.lock().unwrap().insert(key.into(), value.into());
        Ok(())
    }
    fn remove(&self, key: &str) -> Result<(), StorageError> {
        self.0.lock().unwrap().remove(key);
        Ok(())
    }
    fn keys(&self) -> Result<Vec<String>, StorageError> {
        Ok(self.0.lock().unwrap().keys().cloned().collect())
    }
    fn usage(&self) -> Result<(u64, u64), StorageError> {
        Ok((0, 65536))
    }
}

impl MemStorage {
    pub fn storage(&self) -> Storage {
        Storage::new(Arc::new(self.clone()))
    }

    pub fn len(&self) -> usize {
        self.0.lock().unwrap().len()
    }
}

/// A test table: one measured panel (codes 1/2, three LEDs, two labelled groups), one measured
/// Prime grip (codes 1/3, nine LEDs by address), an untested grip model (codes 1/4), a no-LED
/// product, and an older-grip family rule (grip 9).
pub const TEST_TABLE: &str = r#"
schema = 1
[[model]]
id = "test-panel"
name = "Test panel"
family = "panel"
status = "measured"
measured = { date = "2000-01-01", os = "linux" }
match = { base = 1, grip = 2 }
leds = [
  { address = 0, label = "A", group = "Top" },
  { address = 1, label = "B", group = "Top" },
  { address = 2, label = "C", group = "Bottom" },
]

[[model]]
id = "test-grip"
name = "Test grip"
family = "prime-grip"
status = "measured"
measured = { date = "2000-01-01", os = "linux" }
match = { base = 1, grip = 3 }
led_count = 9

[[model]]
id = "test-untested"
name = "Untested grip"
family = "prime-grip"
status = "untested"
match = { base = 1, grip = 4 }
led_count = 2

[[model]]
id = "test-pedals"
name = "Test pedals"
family = "none"
status = "untested"
usb_product = 0x00ee
led_count = 0

[[family]]
id = "older-grip"
status = "untested"
match = { grip = 9 }
"#;

/// A synthetic identity reply (synthetic layout: codes at bytes 4 to 7).
pub fn reply(base: u8, grip: u8) -> Vec<u8> {
    let mut r = vec![0u8; 36];
    r[4] = base;
    r[5] = grip;
    r
}

pub const PANEL_REPLY: fn() -> Vec<u8> = || reply(1, 2);
pub const GRIP_REPLY: fn() -> Vec<u8> = || reply(1, 3);

/// Synthetic id, vendor 0x3344, a made-up product and serial.
pub fn device(product: u16, serial: Option<&str>) -> DeviceId {
    DeviceId {
        vendor: 0x3344,
        product,
        usage_page: 0xff00,
        serial: serial.map(str::to_string),
    }
}

/// Synthetic bodies, written out byte by byte (not through the encoder).
pub fn identity_body(len: usize) -> Vec<u8> {
    let mut b = vec![0xa1, 0x00, 0x00, 0x08];
    b.resize(len, 0);
    b
}

pub fn reset_body(len: usize) -> Vec<u8> {
    let mut b = vec![0xa5, 0x00, 0x00, 0x00];
    b.resize(len, 0);
    b
}

/// A frame: command, address 0, no length, then `(address, byte)` set in the 32-byte buffer.
pub fn frame_body(cmd: u8, leds: &[(usize, u8)], len: usize) -> Vec<u8> {
    let mut b = vec![cmd, 0x00, 0x00, 0x00];
    let mut buf = [0u8; 32];
    for (a, v) in leds {
        buf[*a] = *v;
    }
    b.extend_from_slice(&buf);
    b.resize(len, 0);
    b
}

pub const PANEL_CMD: u8 = 0xa2;
pub const GRIP_CMD: u8 = 0xa3;
/// Synthetic LED bytes: 0x40 marks an override; red at bits 4-5, green 2-3, blue 0-1.
pub const RED: u8 = 0x40 | (3 << 4);
pub const GREEN: u8 = 0x40 | (3 << 2);
pub const BLUE: u8 = 0x40 | 3;
pub const OFF: u8 = 0x40;

/// A clock the test moves by hand.
pub fn clock() -> (Arc<AtomicU64>, MsClock) {
    let t = Arc::new(AtomicU64::new(1_000));
    let c = t.clone();
    (t, Arc::new(move || c.load(Ordering::SeqCst)))
}

/// Records every sleep instead of sleeping.
pub type Sleeps = Arc<Mutex<Vec<Duration>>>;

pub struct TestEnv {
    pub env: Env,
    pub storage: MemStorage,
    pub now: Arc<AtomicU64>,
    pub sleeps: Sleeps,
}

pub fn env(layout: Option<Layout>) -> TestEnv {
    let storage = MemStorage::default();
    let (now, clock) = clock();
    let sleeps: Sleeps = Arc::default();
    let s = sleeps.clone();
    TestEnv {
        env: Env {
            layout,
            table: Arc::new(Table::parse(TEST_TABLE).unwrap()),
            storage: Some(storage.storage()),
            shared: Arc::new(Shared::default()),
            sleep: Arc::new(move |d| s.lock().unwrap().push(d)),
            clock,
        },
        storage,
        now,
        sleeps,
    }
}
