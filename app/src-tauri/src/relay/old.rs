//! What the built-in relay of 2.0 to 2.2 left on this PC, for the relay as a plugin
//! (docs/plans/specs/relay-plugin.md, section 6): the settle of `[relay]` at every start, the note
//! and the import question, each asked once, and "Remove saved relay sign-in".
//!
//! Never: a `resume`, a consent, or sharing taken over; a request to anybody; the keyring opened
//! without the user's own answer. The settings half is [`starorg_core::relay_plugin::old`].

use super::*;
use crate::contract::relay_slot::{RelayImport, RelaySlot, RelaySlotAnswer};
use starorg_core::appdirs::AppDirs;
use starorg_core::config::Config;
use starorg_core::relay_plugin::old;
use starorg_plugin_host::sandbox::PackageState;

const OLD_SLOTS: [Slot; 2] = [Slot::RelayToken, Slot::RelayDoor];

pub struct OldRelay {
    dirs: AppDirs,
    /// The keyring itself, with the two entries of the built-in relay.
    keyring: Arc<dyn TokenStore>,
    /// The plugin's own secrets, one for each address and room.
    plugin: Arc<dyn TokenStore>,
    marks: SignedOutFile,
    plugin_marks: SignedOutFile,
    /// One change at a time.
    one: Mutex<()>,
}

/// What an old entry is, as far as its record says.
struct Entry {
    origin: Option<String>,
    /// `None`: not a record that can be taken over.
    text: Option<String>,
}

fn entry(slot: Slot, raw: String) -> Entry {
    let raw = Secret::new(raw);
    let origin = match slot {
        Slot::RelayToken => RelayHost::parse_kept(&raw).map(|k| k.origin),
        _ => serde_json::from_str::<DoorRecord>(raw.expose_secret())
            .ok()
            .filter(|d| matches!(d.kind.as_str(), "password" | "invite"))
            .filter(|d| starorg_relay::normalize_label(&d.room).is_some())
            .and_then(|d| RelayAddress::parse_setting(&d.origin).ok())
            .map(|r| r.origin().to_string()),
    };
    Entry {
        text: origin.is_some().then(|| raw.expose_secret().to_string()),
        origin,
    }
}

/// The marks; ones that cannot be read are every relay signed out.
fn read(marks: &SignedOutFile) -> Vec<String> {
    marks.load().unwrap_or_else(|_| vec![ANY_RELAY.to_string()])
}

/// Every relay signed out of, in both files. `false`: neither could be written.
fn mark_every_relay(marks: &SignedOutFile) -> bool {
    let mut all = read(marks);
    mark_out(&mut all, ANY_RELAY);
    // Both: the second is read with the first, so a lost or damaged one changes nothing.
    let written = [&marks.path, &marks.backup].map(|p| write_marks(p, &all).is_ok());
    written.contains(&true)
}

impl OldRelay {
    pub fn new(
        dirs: AppDirs,
        token_dir: &std::path::Path,
        keyring: Arc<dyn TokenStore>,
        plugin: Arc<dyn TokenStore>,
        plugin_marks: SignedOutFile,
    ) -> Self {
        Self {
            marks: SignedOutFile {
                path: dirs.data.join("relay-signed-out.json"),
                backup: token_dir.join("relay-signed-out.json"),
            },
            dirs,
            keyring,
            plugin,
            plugin_marks,
            one: Mutex::default(),
        }
    }

    /// At every start, before anything of the relay may run. The line for Activity.
    pub fn settle(&self) -> Option<(LogLevel, String)> {
        match old::settle_old_relay(&self.dirs) {
            Ok(false) => None,
            Ok(true) => Some((
                LogLevel::Info,
                "Telemetry relay: it is a plugin now; what the relay of 2.0 to 2.2 had switched \
                 on is off, and its address and room are kept"
                    .into(),
            )),
            Err(e) => Some((
                LogLevel::Warn,
                format!(
                    "Telemetry relay: config.toml could not be saved ({e}); going back to 2.0 to \
                     2.2 may share again"
                ),
            )),
        }
    }

    fn slot(&self, package: Option<PackageState>) -> RelaySlot {
        let cfg = Config::load(&self.dirs).unwrap_or_default();
        let ready = package == Some(PackageState::Ready);
        let m = old::migration(&cfg, ready);
        let host = RelayAddress::parse_setting(&m.address);
        RelaySlot {
            slot: true,
            note: m.note && package == Some(PackageState::NotInstalled),
            import: m.import.then(|| RelayImport {
                relay: host.map_or_else(|_| m.address.clone(), |r| r.host().to_string()),
                room: m.room.clone(),
            }),
            saved_sign_in: m.saved,
            left_in_keyring: m.left,
        }
    }

    /// "Use your saved relay settings?" answered with yes. `Err`: nothing was changed but copies
    /// that are written again next time; the question stays open.
    fn import(&self) -> Result<&'static str, String> {
        let cfg = Config::load(&self.dirs).map_err(|e| e.to_string())?;
        if !old::migration(&cfg, true).import {
            return Err("there is nothing to take over any more".into());
        }
        let mut entries = Vec::new();
        for slot in OLD_SLOTS {
            let raw = self.keyring.get(slot);
            let raw = raw.map_err(|_| "the keyring did not answer; unlock it and try again")?;
            entries.push((slot, raw.map(|(text, _)| entry(slot, text))));
        }
        let (marks, plugin_marks) = (read(&self.marks), read(&self.plugin_marks));
        for (slot, e) in &entries {
            if let Some(Entry {
                origin: Some(origin),
                text: Some(text),
            }) = e
                && !marked_out(&marks, Some(origin))
                && !marked_out(&plugin_marks, Some(origin))
            {
                self.plugin
                    .set(*slot, text)
                    .map_err(|_| "the sign-in could not be kept in the keyring; try again")?;
            }
        }
        if !old::answer_import(&self.dirs, true)? {
            return Err("there is nothing to take over any more".into());
        }
        // From here on the answer stands, whatever the keyring says.
        let mut marks = marks;
        let mut left = false;
        for (slot, e) in entries {
            if self.keyring.delete(slot).is_err() {
                left = true;
                let origin = e.and_then(|e| e.origin);
                mark_out(&mut marks, origin.as_deref().unwrap_or(ANY_RELAY));
            }
        }
        if !left {
            return Ok("your saved relay settings are in the plugin; sharing is off");
        }
        let marked = self.marks.save_sign_out(&marks).is_ok();
        let noted = old::set_old_left(&self.dirs, true).is_ok();
        Ok(if marked && noted {
            "your saved relay settings are in the plugin; sharing is off. The old sign-in could \
             not be removed from the keyring; it is marked as signed out"
        } else {
            "your saved relay settings are in the plugin; sharing is off. The old sign-in could \
             not be removed from the keyring, nor marked as signed out: use Remove saved relay \
             sign-in"
        })
    }

    /// The built-in relay's two entries, both marks, and the room id. The marks first: they are
    /// what counts when the keyring refuses or loses a delete.
    fn forget(&self) -> Result<(), String> {
        let marked = mark_every_relay(&self.marks);
        let mut kept = None;
        for slot in OLD_SLOTS {
            if let Err(e) = self.keyring.delete(slot) {
                kept = Some(e.kept_in);
            }
        }
        let _ = old::set_old_left(&self.dirs, kept.is_some());
        old::forget_old_room_id(&self.dirs)
            .map_err(|e| format!("The room id could not be removed from config.toml: {e}"))?;
        match (kept, marked) {
            (None, true) => Ok(()),
            (Some(place), true) => Err(format!(
                "The saved sign-in could not be removed from {place}. It is marked as signed out \
                 and will not be used. Unlock the keyring and try again."
            )),
            (Some(place), false) => Err(format!(
                "The saved sign-in could not be removed from {place}, and the sign-out could not \
                 be saved. StarOrg Codex 2.0 to 2.2 could use it again. Unlock the keyring and try \
                 again."
            )),
            (None, false) => Err(
                "The saved sign-in was removed as far as this session can tell, but the sign-out \
                 could not be saved in the app's folders. Try again once they can be written."
                    .into(),
            ),
        }
    }
}

impl RelayHost {
    fn old(&self) -> CmdResult<&OldRelay> {
        self.old_relay().ok_or_else(not_available)
    }

    /// What the window asks or offers about the settings of 2.0 to 2.2.
    pub fn slot_facts(&self) -> RelaySlot {
        match self.old() {
            Ok(o) if self.available() => o.slot(self.package()),
            _ => RelaySlot::default(),
        }
    }

    pub fn slot_answer(&self, answer: RelaySlotAnswer) -> CmdResult<RelaySlot> {
        let old = self.old()?;
        let one = lock(&old.one);
        let failed = |e: String| err(ErrorCode::Internal, format!("Not saved: {e}."));
        let line = match answer {
            RelaySlotAnswer::NoteSeen => {
                old::note_seen(&old.dirs).map_err(failed)?;
                None
            }
            RelaySlotAnswer::StartFresh => {
                old::answer_import(&old.dirs, false).map_err(failed)?;
                None
            }
            RelaySlotAnswer::UseSaved => {
                if self.package() != Some(PackageState::Ready) {
                    return Err(err(
                        ErrorCode::Invalid,
                        "Install the Telemetry relay plugin first.",
                    ));
                }
                let said = self.change(|| {
                    let said = old.import();
                    self.drop_cache();
                    said
                });
                Some(said.map_err(failed)?)
            }
            RelaySlotAnswer::ForgetAddress => {
                if self.package() == Some(PackageState::Ready) {
                    return Err(err(
                        ErrorCode::Invalid,
                        "The Telemetry relay plugin is still installed.",
                    ));
                }
                old::forget_relay_plugin_address(&old.dirs).map_err(failed)?;
                None
            }
        };
        drop(one);
        if let Some(line) = line {
            self.state()
                .note(LogLevel::Info, format!("Telemetry relay: {line}"));
        }
        self.changed();
        Ok(self.slot_facts())
    }

    /// "Remove saved relay sign-in": what 2.0 to 2.2 kept and what the plugin has. Needs no
    /// plugin; sharing and See my team end. The gate stays closed until the plugin host's next
    /// pass opens it again.
    pub fn forget_saved(&self) -> CmdResult<RelaySlot> {
        let old = self.old()?;
        let one = lock(&old.one);
        // Of the plugin: the same order, marks first.
        let marked = mark_every_relay(&old.plugin_marks);
        let plugin = self.plugin_removed();
        self.drop_cache();
        let done = old.forget();
        drop(one);
        let plugin = plugin.and_then(|()| {
            marked.then_some(()).ok_or_else(|| {
                "The sign-out of the plugin could not be saved in the app's folders.".to_string()
            })
        });
        let failed = [done.err(), plugin.err()];
        let failed: Vec<String> = failed.into_iter().flatten().collect();
        let failed = failed.join(" ");
        self.state().note(
            if failed.is_empty() {
                LogLevel::Info
            } else {
                LogLevel::Warn
            },
            if failed.is_empty() {
                "Telemetry relay: the saved relay sign-in was removed".into()
            } else {
                format!("Telemetry relay: {failed}")
            },
        );
        self.changed();
        if failed.is_empty() {
            Ok(self.slot_facts())
        } else {
            Err(err(ErrorCode::Internal, failed))
        }
    }
}
