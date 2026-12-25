//! Paired devices and the one secret they are derived from.
//!
//! - The master secret `M` (32 bytes from the OS random source) is the only secret at rest:
//!   in the OS keyring through the app's token store ([`crate::tokens::Slot::LanMaster`]; an
//!   owner-only file where there is no keyring). It is made at the first pairing, read once
//!   and kept in memory while the app runs, and replaced by "Remove all".
//! - A device's key is `K_d = HMAC(M, "codex-lan/v1/device|" + id)`, worked out when needed
//!   and never stored on the PC (a MAC key must be recomputable, so hashing at rest does not
//!   apply).
//! - The device list is `lan-devices.json` in the app's config folder, written owner-only:
//!   id, name, when added, when last seen (to the minute), the actions and screens switches, the
//!   cockpit screen the PC set for it and how it was paired. No key and no address.

use crate::tokens::{Slot, TokenStore};
use serde::{Deserialize, Serialize};
use starorg_lan::crypto::{hex, hmac_sha256, random_bytes, unhex};
use std::path::PathBuf;
use std::sync::Arc;

/// Paired devices at most.
pub const MAX_DEVICES: usize = 8;
/// A device name's longest form, in characters.
pub const NAME_MAX: usize = 32;
/// `last_seen_ms` is written at most this often.
pub const SEEN_EVERY_MS: u64 = 60_000;

const FILE_VERSION: u32 = 1;

/// One paired device as stored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub added_ms: u64,
    pub last_seen_ms: Option<u64>,
    pub allow_actions: bool,
    /// "Screens on this device" (`super::screens`); off for a device paired before there was one.
    #[serde(default)]
    pub screens: bool,
    /// The cockpit screen the PC set for it; `None`: the device chooses. A value that is no
    /// screen's id reads as `None`.
    #[serde(default, deserialize_with = "screen_or_none")]
    pub screen: Option<String>,
    /// Goes up each time the PC sets [`Self::screen`], the same one again included: the device
    /// opens a choice once per number (0: never set).
    #[serde(default, deserialize_with = "rev_or_zero")]
    pub screen_rev: u32,
    pub paired_by: String,
}

fn screen_or_none<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    Ok(serde_json::Value::deserialize(d)?
        .as_str()
        .filter(|s| super::screens::valid_ref(s))
        .map(str::to_owned))
}

fn rev_or_zero<'de, D: serde::Deserializer<'de>>(d: D) -> Result<u32, D::Error> {
    Ok(serde_json::Value::deserialize(d)?
        .as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .unwrap_or(0))
}

#[derive(Serialize, Deserialize)]
struct FileBody {
    version: u32,
    devices: Vec<Device>,
}

/// A device name as stored: trimmed, at most [`NAME_MAX`] characters, with control, format
/// (bidi overrides, zero-width and the like) and separator characters dropped and every other
/// space made a plain one; `None` when nothing visible is left. The name reaches the PC's
/// dialog and Activity lines.
pub fn clean_name(raw: &str) -> Option<String> {
    let s: String = raw
        .chars()
        .filter(|c| !c.is_control() && !is_format_or_separator(*c))
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .take(NAME_MAX)
        .collect();
    let s = s.trim().to_owned();
    (!s.is_empty()).then_some(s)
}

/// Unicode's format characters (Cf) and the line and paragraph separators (Zl, Zp), plus the
/// invisible fillers that render as nothing. Listed by hand: no Unicode tables in this crate.
fn is_format_or_separator(c: char) -> bool {
    matches!(c as u32,
        0x00AD | 0x034F | 0x061C | 0x115F | 0x1160 | 0x17B4 | 0x17B5 | 0x180E | 0x3164 | 0xFEFF
        | 0xFFA0
        | 0x0600..=0x0605 | 0x06DD | 0x070F | 0x0890..=0x0891 | 0x08E2
        | 0x180B..=0x180F | 0x200B..=0x200F | 0x2028..=0x202E | 0x2060..=0x206F
        | 0xFE00..=0xFE0F | 0xFFF0..=0xFFFB
        | 0x110BD | 0x110CD | 0x13430..=0x1343F | 0x1BCA0..=0x1BCA3 | 0x1D173..=0x1D17A
        | 0xE0000..=0xE0FFF)
}

/// A device id: 16 lower-case hex characters.
pub fn valid_id(id: &str) -> bool {
    id.len() == 16
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The device list and the master secret.
pub struct Devices {
    file: Option<PathBuf>,
    tokens: Arc<dyn TokenStore>,
    list: Vec<Device>,
    loaded: bool,
    master: Option<[u8; 32]>,
    /// A removal or a switch turned off is in memory but not in the file (its save failed): the
    /// next request of any device or write of the list tries again; until one succeeds, a restart
    /// brings back what the file says.
    unsaved: bool,
}

/// [`Devices::remove`] took the device out of memory but could not write the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoveUnsaved {
    pub name: String,
    pub error: String,
}

impl Devices {
    /// `file`: `lan-devices.json` (`None`: memory only, the mock and tests).
    pub fn new(file: Option<PathBuf>, tokens: Arc<dyn TokenStore>) -> Self {
        Self {
            file,
            tokens,
            list: Vec::new(),
            loaded: false,
            master: None,
            unsaved: false,
        }
    }

    fn load(&mut self) {
        if self.loaded {
            return;
        }
        self.loaded = true;
        let Some(path) = &self.file else { return };
        let Ok(text) = std::fs::read_to_string(path) else {
            return;
        };
        if let Ok(body) = serde_json::from_str::<FileBody>(&text)
            && body.version == FILE_VERSION
        {
            self.list = body
                .devices
                .into_iter()
                .filter(|d| valid_id(&d.id))
                .filter_map(|mut d| {
                    d.name = clean_name(&d.name)?;
                    Some(d)
                })
                .take(MAX_DEVICES)
                .collect();
        }
    }

    /// Write the whole list (a removal or a switch-off whose save failed goes in with it).
    fn save(&mut self) -> Result<(), String> {
        let r = self.write();
        if r.is_ok() {
            self.unsaved = false;
        }
        r
    }

    fn write(&self) -> Result<(), String> {
        let Some(path) = &self.file else {
            return Ok(());
        };
        let body = FileBody {
            version: FILE_VERSION,
            devices: self.list.clone(),
        };
        let text = serde_json::to_vec_pretty(&body).map_err(|e| e.to_string())?;
        let dir = path.parent().unwrap_or(path);
        crate::tokens::write_private(dir, path, &text)
            .map_err(|e| format!("the device list could not be saved: {e}"))
    }

    pub fn list(&mut self) -> Vec<Device> {
        self.load();
        self.list.clone()
    }

    pub fn get(&mut self, id: &str) -> Option<Device> {
        self.load();
        self.list.iter().find(|d| d.id == id).cloned()
    }

    pub fn is_full(&mut self) -> bool {
        self.load();
        self.list.len() >= MAX_DEVICES
    }

    /// A new device: id from the OS random source.
    pub fn add(&mut self, name: &str, paired_by: &str, now_ms: u64) -> Result<Device, String> {
        self.load();
        if self.list.len() >= MAX_DEVICES {
            return Err(format!(
                "{MAX_DEVICES} devices are paired already; remove one first."
            ));
        }
        let id = hex(&random_bytes::<8>()?);
        let d = Device {
            id,
            name: clean_name(name).unwrap_or_else(|| "Device".into()),
            added_ms: now_ms,
            last_seen_ms: None,
            allow_actions: false,
            screens: false,
            screen: None,
            screen_rev: 0,
            paired_by: paired_by.to_owned(),
        };
        self.list.push(d.clone());
        if let Err(e) = self.save() {
            self.list.pop();
            return Err(e);
        }
        Ok(d)
    }

    /// Change a device's name or switch; `Ok(false)` when there is no such device. A failed
    /// save puts the device back as it was (a rename or turning actions on that the PC shows
    /// as failed is not in effect), except a revoke: turning "Allow actions" off stays off in
    /// memory even when the file cannot be written, and is tried again ([`Self::unsaved`]), so
    /// a revoke fails closed like `remove`
    /// (the caller still ends the device's sessions and reports the error).
    pub fn update(
        &mut self,
        id: &str,
        name: Option<&str>,
        allow_actions: Option<bool>,
    ) -> Result<bool, String> {
        self.load();
        let Some(i) = self.list.iter().position(|d| d.id == id) else {
            return Ok(false);
        };
        let before = self.list[i].clone();
        let d = &mut self.list[i];
        if let Some(n) = name.and_then(clean_name) {
            d.name = n;
        }
        if let Some(a) = allow_actions {
            d.allow_actions = a;
        }
        if let Err(e) = self.save() {
            let revoke = before.allow_actions && allow_actions == Some(false);
            self.list[i] = before;
            if revoke {
                self.list[i].allow_actions = false;
                self.unsaved = true;
            }
            return Err(e);
        }
        Ok(true)
    }

    /// Flip a device's screens switch; `Ok(false)` when there is no such device. A failed save
    /// leaves it off: turning it on is not in effect, turning it off is, and is tried again
    /// ([`Self::unsaved`]).
    pub fn set_screens(&mut self, id: &str, on: bool) -> Result<bool, String> {
        self.load();
        let Some(i) = self.list.iter().position(|d| d.id == id) else {
            return Ok(false);
        };
        if self.list[i].screens == on && !self.unsaved {
            return Ok(true);
        }
        self.list[i].screens = on;
        if let Err(e) = self.save() {
            self.list[i].screens = false;
            self.unsaved |= !on;
            return Err(e);
        }
        Ok(true)
    }

    /// Set the cockpit screen of a device (`None`: the device chooses) under a new number;
    /// `Ok(None)` when there is no such device, else the device as it is now. A failed save
    /// leaves the choice and its number as they were.
    pub fn set_screen(
        &mut self,
        id: &str,
        screen: Option<String>,
    ) -> Result<Option<Device>, String> {
        self.load();
        let Some(i) = self.list.iter().position(|d| d.id == id) else {
            return Ok(None);
        };
        let before = self.list[i].clone();
        let d = &mut self.list[i];
        d.screen = screen;
        d.screen_rev = d.screen_rev.checked_add(1).unwrap_or(1);
        if let Err(e) = self.save() {
            self.list[i] = before;
            return Err(e);
        }
        Ok(Some(self.list[i].clone()))
    }

    /// Remove a device; its name when it was there. A failed save keeps it removed in memory
    /// (fails closed) and is retried by the next write of the list ([`Self::unsaved`]).
    pub fn remove(&mut self, id: &str) -> Result<Option<String>, RemoveUnsaved> {
        self.load();
        let Some(i) = self.list.iter().position(|d| d.id == id) else {
            return Ok(None);
        };
        let d = self.list.remove(i);
        if let Err(error) = self.save() {
            self.unsaved = true;
            return Err(RemoveUnsaved {
                name: d.name,
                error,
            });
        }
        Ok(Some(d.name))
    }

    /// A removal or a switch turned off is not in the file yet.
    pub fn unsaved(&self) -> bool {
        self.unsaved
    }

    /// Note a signed request at `now` (written at most once a minute per device).
    pub fn seen(&mut self, id: &str, now_ms: u64) {
        self.load();
        let Some(d) = self.list.iter_mut().find(|d| d.id == id) else {
            return;
        };
        if d.last_seen_ms
            .is_some_and(|t| now_ms.saturating_sub(t) < SEEN_EVERY_MS)
        {
            // Not due, unless a removal or a switch-off still waits to be written.
            if self.unsaved {
                let _ = self.save();
            }
            return;
        }
        d.last_seen_ms = Some(now_ms - now_ms % SEEN_EVERY_MS);
        let _ = self.save();
    }

    /// Remove every device and the master secret (a new one is made at the next pairing).
    pub fn clear(&mut self) -> Result<usize, String> {
        self.load();
        let n = self.list.len();
        self.list.clear();
        self.save()?;
        self.master = None;
        self.tokens
            .delete(Slot::LanMaster)
            .map_err(|e| format!("the pairing secret could not be removed: {e}"))?;
        Ok(n)
    }

    /// The master secret: kept in memory once read; made (and stored) when there is none
    /// and `create` is set.
    fn master(&mut self, create: bool) -> Result<Option<[u8; 32]>, String> {
        if let Some(m) = self.master {
            return Ok(Some(m));
        }
        if let Some((text, _)) = self.tokens.get(Slot::LanMaster)?
            && let Some(b) = unhex(text.trim())
            && let Ok(m) = <[u8; 32]>::try_from(b.as_slice())
        {
            self.master = Some(m);
            return Ok(Some(m));
        }
        if !create {
            return Ok(None);
        }
        let m = random_bytes::<32>()?;
        self.tokens.set(Slot::LanMaster, &hex(&m))?;
        self.master = Some(m);
        Ok(Some(m))
    }

    /// `K_d` of a listed device (`None` for an unknown device or no secret yet; an error when the
    /// secret's store could not be read, which says nothing about the device).
    pub fn key_of(&mut self, id: &str) -> Result<Option<[u8; 32]>, String> {
        if self.get(id).is_none() {
            return Ok(None);
        }
        Ok(self.master(false)?.map(|m| device_key(&m, id)))
    }

    /// `K_d` for a device being added now (makes the master secret if needed).
    pub fn key_for_new(&mut self, id: &str) -> Result<[u8; 32], String> {
        let m = self.master(true)?.ok_or("no pairing secret")?;
        Ok(device_key(&m, id))
    }
}

/// `K_d = HMAC(M, "codex-lan/v1/device|" + id)`.
pub fn device_key(master: &[u8; 32], id: &str) -> [u8; 32] {
    hmac_sha256(master, format!("codex-lan/v1/device|{id}").as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tokens::MemoryStore;

    #[test]
    fn names_are_cleaned_and_ids_checked() {
        assert_eq!(clean_name("  Tablet\u{7}  ").as_deref(), Some("Tablet"));
        assert_eq!(
            clean_name(&"x".repeat(80)).unwrap().chars().count(),
            NAME_MAX
        );
        assert!(clean_name(" \n ").is_none());
        // Bidi overrides, separators and zero-width characters go; a name of nothing visible
        // is no name.
        assert_eq!(
            clean_name("Phone\u{202e}enohP").as_deref(),
            Some("PhoneenohP")
        );
        assert_eq!(clean_name("a\u{2028}b").as_deref(), Some("ab"));
        assert_eq!(clean_name("a\u{00a0}b").as_deref(), Some("a b"));
        for blank in [
            "\u{200b}",
            "\u{200b}\u{2060}\u{feff}",
            " \u{3000} ",
            "\u{e0041}",
        ] {
            assert!(clean_name(blank).is_none(), "{blank:?}");
        }
        assert_eq!(clean_name("Tablet ✓").as_deref(), Some("Tablet ✓"));
        assert!(valid_id("0011223344556677"));
        assert!(!valid_id("0011223344556677aa"));
        assert!(!valid_id("001122334455667G"));
    }

    #[test]
    fn device_file_round_trip_has_no_secret_and_no_address() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("lan-devices.json");
        let tokens: Arc<dyn TokenStore> = Arc::new(MemoryStore::default());
        let mut d = Devices::new(Some(path.clone()), tokens.clone());
        let a = d.add("Phone", "qr", 1_000).unwrap();
        let key = d.key_for_new(&a.id).unwrap();
        d.update(&a.id, Some("Tablet"), Some(true)).unwrap();
        d.seen(&a.id, 125_000);
        let text = std::fs::read_to_string(&path).unwrap();
        let master = tokens.get(Slot::LanMaster).unwrap().unwrap().0;
        assert!(!text.contains(&master), "the secret is not in the file");
        assert!(!text.contains(&hex(&key)), "no device key in the file");
        assert!(!text.contains("192.168"), "no address");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
        let mut again = Devices::new(Some(path.clone()), tokens.clone());
        let back = again.get(&a.id).unwrap();
        assert_eq!(back.name, "Tablet");
        assert!(back.allow_actions);
        assert_eq!(back.last_seen_ms, Some(120_000));
        assert_eq!(
            again.key_of(&a.id).unwrap(),
            Some(key),
            "derived again from M"
        );
        assert_eq!(again.remove(&a.id).unwrap().as_deref(), Some("Tablet"));
        assert!(again.key_of(&a.id).unwrap().is_none());
    }

    /// A keyring that cannot be read (locked) is an error, never "not paired": the page would
    /// forget its key.
    #[test]
    fn an_unreadable_secret_is_not_an_unknown_device() {
        struct Locked;
        impl TokenStore for Locked {
            fn get(
                &self,
                _: Slot,
            ) -> Result<Option<(String, crate::contract::types::TokenStoreKind)>, String>
            {
                Err("locked".into())
            }
            fn set(
                &self,
                _: Slot,
                _: &str,
            ) -> Result<crate::contract::types::TokenStoreKind, String> {
                Err("locked".into())
            }
            fn delete(&self, _: Slot) -> Result<(), crate::tokens::DeleteError> {
                Ok(())
            }
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("lan-devices.json");
        let mut d = Devices::new(Some(path.clone()), Arc::new(MemoryStore::default()));
        let a = d.add("Tablet", "qr", 60_000).unwrap();
        let mut locked = Devices::new(Some(path), Arc::new(Locked));
        assert!(locked.get(&a.id).is_some());
        assert!(locked.key_of(&a.id).is_err());
        assert_eq!(locked.key_of("0011223344556677"), Ok(None));
    }

    #[test]
    fn a_failed_save_leaves_the_device_as_it_was() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("lan-devices.json");
        let tokens: Arc<dyn TokenStore> = Arc::new(MemoryStore::default());
        let mut d = Devices::new(Some(path.clone()), tokens);
        let a = d.add("Phone", "qr", 1_000).unwrap();
        d.update(&a.id, None, Some(true)).unwrap();
        // The file cannot be written any more (a folder in its place).
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        assert!(d.update(&a.id, Some("Tablet"), None).is_err());
        let now = d.get(&a.id).unwrap();
        assert!(now.allow_actions);
        assert_eq!(now.name, "Phone", "a failed rename is not in effect");
        // A revoke fails closed: off in memory even though the file still says on.
        assert!(d.update(&a.id, Some("Tablet"), Some(false)).is_err());
        let now = d.get(&a.id).unwrap();
        assert!(!now.allow_actions, "a failed revoke still revokes");
        assert_eq!(now.name, "Phone");
    }

    #[test]
    fn a_failed_save_does_not_turn_actions_on() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("lan-devices.json");
        let tokens: Arc<dyn TokenStore> = Arc::new(MemoryStore::default());
        let mut d = Devices::new(Some(path.clone()), tokens);
        let a = d.add("Phone", "qr", 1_000).unwrap();
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        assert!(d.update(&a.id, None, Some(true)).is_err());
        assert!(!d.get(&a.id).unwrap().allow_actions);
    }

    #[test]
    fn clear_replaces_the_master_secret() {
        let tokens: Arc<dyn TokenStore> = Arc::new(MemoryStore::default());
        let mut d = Devices::new(None, tokens.clone());
        let a = d.add("Phone", "code", 1).unwrap();
        let k1 = d.key_for_new(&a.id).unwrap();
        assert_eq!(d.clear().unwrap(), 1);
        assert!(tokens.get(Slot::LanMaster).unwrap().is_none());
        let b = d.add("Phone", "code", 2).unwrap();
        let k2 = d.key_for_new(&b.id).unwrap();
        assert_ne!(k1, k2);
        assert_ne!(device_key(&[0; 32], &a.id), device_key(&[0; 32], &b.id));
    }

    #[test]
    fn at_most_eight_devices() {
        let mut d = Devices::new(None, Arc::new(MemoryStore::default()));
        for i in 0..MAX_DEVICES {
            d.add(&format!("D{i}"), "qr", 1).unwrap();
        }
        assert!(d.is_full());
        assert!(d.add("one more", "qr", 1).is_err());
    }

    #[test]
    fn protocol_fixture_device_key() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/lan-crypto-vectors.json"
        );
        let v: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let p = &v["protocol"];
        let m: [u8; 32] = unhex(p["master_hex"].as_str().unwrap())
            .unwrap()
            .try_into()
            .unwrap();
        let k = device_key(&m, p["device"].as_str().unwrap());
        assert_eq!(hex(&k), p["device_key_hex"].as_str().unwrap());
    }
}
