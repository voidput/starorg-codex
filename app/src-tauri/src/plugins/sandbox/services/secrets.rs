//! The sign-in the app keeps for a sandboxed plugin (spec 22.15.8): in the system's keyring and
//! nowhere else, one entry for each slot, name and host. A file says which entries there are, by
//! their hashes alone, so that all of them can be deleted when the plugin is gone. It also says
//! that the user signed out: with a keyring that does not delete an entry then, the plugin does
//! not get it after a restart either, and every start tries to delete it again.
//!
//! A plugin stores only what stands in the answer to its own exchange. It is handed the token
//! at its next start; the window and the log never see it.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use starorg_core::fsutil;
use starorg_plugin_api::wasm::{Action, MAX_TOKEN, Opaque, SecretName, valid_token_shape};
use starorg_plugin_host::sandbox::{Cx, Outcome, Service, StopCause};

use super::server::Place;
use super::signin::SignInDesk;
use super::{Audit, Rate, in_background, lock};
use crate::tokens::{self, Keyring, Slot};

/// Sets and deletes a minute (spec 22.4).
pub const CHANGES_PER_MINUTE: usize = 6;
/// Longest wait for the keyring at a start. Without an answer the plugin starts signed out.
const LOAD: Duration = Duration::from_secs(5);
/// A larger list is not one of ours.
const MAX_LIST: u64 = 4096;

const TOKEN: &str = "token";
/// In the list beside the entries: what they hold is not the plugin's any more.
const SIGNED_OUT: &str = "signed_out";

const NOT_GONE: &str = "Your system's password store (keyring) did not delete the plugin's \
                        sign-in. The plugin does not get it any more, and it is deleted as soon as \
                        the password store lets it. Unlock the password store and try again.";
/// The marker could not be written either.
const NOT_GONE_NOW: &str = "Your system's password store (keyring) did not delete the plugin's \
                            sign-in, and that could not be noted on this PC. The plugin does not \
                            get it any more while the app runs. Unlock the password store and try \
                            again.";
const LIST_DAMAGED: &str = "The list of this plugin's stored sign-ins did not read. StarOrg \
                            Codex deleted the ones it knew; your system's password store \
                            (keyring) may still hold another one.";

/// What is kept for one slot.
pub struct Vault {
    slot: &'static str,
    /// `None`: no data folder, so nothing is kept.
    list: Option<PathBuf>,
    keyring: Arc<dyn Keyring>,
    /// Held during every change and read, so that they go one after another.
    busy: Mutex<BTreeSet<u128>>,
    /// Counts the changes that were asked for: one that a later one overtook is not made.
    asked: AtomicU64,
    /// The user signed out: whatever the keyring still says, the plugin does not get it. The list
    /// says the same, for the next run of the app.
    signed_out: AtomicBool,
}

/// The entries there are.
#[derive(Clone, Default)]
struct Entries {
    ids: BTreeSet<u128>,
    signed_out: bool,
}

enum List {
    Ids(Entries),
    Damaged,
}

impl Vault {
    pub fn new(slot: &'static str, data: Option<PathBuf>, keyring: Arc<dyn Keyring>) -> Vault {
        Vault {
            slot,
            list: data.map(|d| d.join("plugins/secrets").join(format!("{slot}.json"))),
            keyring,
            busy: Mutex::default(),
            asked: AtomicU64::new(0),
            signed_out: AtomicBool::new(false),
        }
    }

    fn entry(&self, host: &str) -> u128 {
        tokens::plugin_secret(&[self.slot, TOKEN, host])
    }

    fn read_list(&self) -> List {
        use std::io::Read;
        let Some(path) = &self.list else {
            return List::Ids(Entries::default());
        };
        let file = match fsutil::open_retry(path) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return List::Ids(Entries::default());
            }
            Err(_) => return List::Damaged,
        };
        let mut text = String::new();
        let id = |s: &String| u128::from_str_radix(s, 16).ok();
        file.take(MAX_LIST)
            .read_to_string(&mut text)
            .ok()
            .and_then(|_| serde_json::from_str::<Vec<String>>(&text).ok())
            .and_then(|mut v| {
                let all = v.len();
                v.retain(|s| s != SIGNED_OUT);
                Some(Entries {
                    signed_out: v.len() < all,
                    ids: v.iter().map(id).collect::<Option<_>>()?,
                })
            })
            .map_or(List::Damaged, List::Ids)
    }

    /// Without an entry there is no list, and nothing to be signed out of.
    fn write_list(&self, entries: &Entries) -> bool {
        let Some(path) = &self.list else { return false };
        if entries.ids.is_empty() {
            return match std::fs::remove_file(path) {
                Ok(()) => true,
                Err(e) => e.kind() == std::io::ErrorKind::NotFound,
            };
        }
        let mut ids: Vec<String> = entries.ids.iter().map(|i| format!("{i:032x}")).collect();
        ids.extend(entries.signed_out.then(|| SIGNED_OUT.into()));
        path.parent()
            .is_some_and(|p| std::fs::create_dir_all(p).is_ok())
            && serde_json::to_vec(&ids).is_ok_and(|b| fsutil::write_atomic(path, &b).is_ok())
    }

    /// Is anything kept? Asks the list, never the keyring.
    pub fn has_any(&self) -> bool {
        match self.read_list() {
            List::Ids(e) => !e.ids.is_empty(),
            List::Damaged => true,
        }
    }

    /// Deletes these entries and takes them off the list. `false`: some are still there.
    fn drop_entries(&self, ids: &BTreeSet<u128>, listed: &mut Entries) -> bool {
        let mut all = true;
        for id in ids {
            if tokens::delete_from_keyring(&*self.keyring, Slot::PluginSecret(*id)).is_ok() {
                listed.ids.remove(id);
            } else {
                all = false;
            }
        }
        self.write_list(listed) && all
    }

    /// The token kept for `host`. What was kept for another host is deleted: the package that
    /// signed in there was replaced. So is everything after a sign-out that the keyring did not
    /// carry out, and then there is no token. Blocking.
    pub fn load(&self, host: &str) -> Option<String> {
        let mut known = lock(&self.busy);
        let own = self.entry(host);
        if let List::Ids(mut entries) = self.read_list() {
            if entries.signed_out {
                known.extend(&entries.ids);
                let all = entries.ids.clone();
                self.drop_entries(&all, &mut entries);
                return None;
            }
            let others = entries.ids.iter().copied().filter(|i| *i != own);
            let others: BTreeSet<u128> = others.collect();
            if !others.is_empty() {
                self.drop_entries(&others, &mut entries);
            }
            if !entries.ids.contains(&own) {
                return None;
            }
        }
        known.insert(own);
        if self.signed_out.load(Ordering::SeqCst) {
            return None;
        }
        let token = self.keyring.get(Slot::PluginSecret(own)).ok()?;
        valid_token_shape(&token).then_some(token)
    }

    /// A change that is about to be made; one asked for later overtakes it.
    fn ask(&self) -> u64 {
        self.asked.fetch_add(1, Ordering::SeqCst) + 1
    }

    pub fn asked_so_far(&self) -> u64 {
        self.asked.load(Ordering::SeqCst)
    }

    /// As [`Vault::ask`], for a change that was checked while the count was `seen`. `None`:
    /// something was asked for since, so the check says nothing any more.
    pub fn change_after(&self, seen: u64) -> Option<u64> {
        let (now, order) = (seen + 1, Ordering::SeqCst);
        let ok = self.asked.compare_exchange(seen, now, order, order);
        ok.is_ok().then_some(now)
    }

    fn is_due(&self, turn: u64) -> bool {
        self.asked_so_far() == turn
    }

    /// Keeps `token` for `host`, unless something later was asked for. `false`: it is not kept.
    fn set(&self, turn: u64, host: &str, token: &str) -> bool {
        let mut known = lock(&self.busy);
        if !self.is_due(turn) {
            return true;
        }
        let id = self.entry(host);
        let slot = Slot::PluginSecret(id);
        known.insert(id);
        let List::Ids(mut entries) = self.read_list() else {
            return false;
        };
        entries.ids.insert(id);
        // On the list first: an entry that is not on it could never be deleted.
        if !self.write_list(&entries) {
            return false;
        }
        // Some Secret Service setups accept a write and lose it.
        let mut kept = self.keyring.set(slot, token).is_ok()
            && self.keyring.get(slot).is_ok_and(|t| t == token);
        if kept && entries.signed_out {
            // Only a new sign-in ends a sign-out.
            entries.signed_out = false;
            kept = self.write_list(&entries);
            entries.signed_out = !kept;
        }
        if kept {
            self.signed_out.store(false, Ordering::SeqCst);
        } else {
            self.drop_entries(&BTreeSet::from([id]), &mut entries);
        }
        kept
    }

    /// A sign-in that is there already.
    #[cfg(test)]
    pub fn put(&self, host: &str, token: &str) {
        self.put_after(host, token, || {});
    }

    /// `before` happens between the plugin's ask and the write.
    #[cfg(test)]
    pub fn put_after(&self, host: &str, token: &str, before: impl FnOnce()) {
        let turn = self.ask();
        before();
        assert!(self.set(turn, host, token));
    }

    /// The plugin gives its own up.
    fn delete(&self, turn: u64, host: &str) -> bool {
        let _one = lock(&self.busy);
        if !self.is_due(turn) {
            return true;
        }
        match self.read_list() {
            List::Ids(mut entries) => {
                self.drop_entries(&BTreeSet::from([self.entry(host)]), &mut entries)
            }
            List::Damaged => false,
        }
    }

    /// Everything kept for this slot, for whatever host: the user signs out, or the plugin is
    /// gone. A change that was asked for before is not made any more. Blocking.
    pub fn forget(&self) -> Result<(), String> {
        self.ask();
        let known = lock(&self.busy);
        // After the lock: a change that was being made is over.
        self.signed_out.store(true, Ordering::SeqCst);
        let (ids, damaged) = match self.read_list() {
            List::Ids(e) => (e.ids, false),
            List::Damaged => (known.clone(), true),
        };
        let all = ids.clone();
        let mut entries = Entries {
            ids,
            signed_out: true,
        };
        // Before the keyring is asked: the app can be closed while that waits for a password.
        let mut noted = self.write_list(&entries);
        // What is still there stays on the list, for the next try.
        if !self.drop_entries(&all, &mut entries) {
            noted = noted || matches!(self.read_list(), List::Ids(e) if e.signed_out);
            return Err(if noted { NOT_GONE } else { NOT_GONE_NOW }.into());
        }
        match damaged {
            true => Err(LIST_DAMAGED.into()),
            false => Ok(()),
        }
    }
}

/// `secret_set`, `secret_delete` and `start.secrets.token`.
pub struct SecretsService {
    vault: Arc<Vault>,
    desk: Arc<SignInDesk>,
    changes: Arc<Mutex<Rate>>,
    /// Where the plugin signs in.
    place: Place,
    /// The host is among the grants that are on.
    granted: bool,
    audit: Audit,
    changed: Arc<dyn Fn() + Send + Sync>,
}

impl SecretsService {
    pub fn new(
        vault: Arc<Vault>,
        desk: Arc<SignInDesk>,
        changes: Arc<Mutex<Rate>>,
        place: Place,
        audit: Audit,
        changed: Arc<dyn Fn() + Send + Sync>,
    ) -> SecretsService {
        SecretsService {
            vault,
            desk,
            changes,
            place,
            granted: false,
            audit,
            changed,
        }
    }

    /// `change` off the plugin's thread; it says whether it went through.
    fn soon(&self, change: impl FnOnce(&Vault) -> bool + Send + 'static) {
        let (vault, audit, changed) =
            (self.vault.clone(), self.audit.clone(), self.changed.clone());
        in_background(move || {
            if !change(&vault) {
                audit("secrets", &[("not_changed", 1)]);
            }
            changed();
        });
    }
}

impl Service for SecretsService {
    fn name(&self) -> &'static str {
        "secrets"
    }

    fn grants(&self) -> &'static [&'static str] {
        &["secrets"]
    }

    fn on_start(&mut self, cx: &mut Cx<'_>) {
        self.granted = self.place.is_granted(cx.granted);
    }

    fn start_token(&mut self) -> Option<Opaque<String>> {
        if !self.granted {
            return None;
        }
        let (vault, host) = (self.vault.clone(), self.place.host()?.to_string());
        let (tx, rx) = channel();
        std::thread::Builder::new()
            .name("plugin-secret".into())
            .spawn(move || {
                // Nobody waits any more after a timeout.
                let _ = tx.send(vault.load(&host));
            })
            .ok()?;
        rx.recv_timeout(LOAD).ok().flatten().map(Opaque)
    }

    fn on_action(&mut self, action: &Action, cx: &mut Cx<'_>) -> Outcome {
        if !matches!(
            action,
            Action::SecretSet { .. } | Action::SecretDelete { .. }
        ) {
            return Outcome::NotMine;
        }
        if !lock(&self.changes).take(cx.now) {
            return Outcome::Denied("rate_limited");
        }
        // Without an address nothing is granted, and there is nothing to give up.
        let host = self.place.host().map(str::to_string);
        match action {
            Action::SecretSet {
                name: SecretName::Token,
                value,
            } => {
                // Counted before the look at the answer: a sign-out in between empties the desk
                // first and then counts, so it is seen here or it overtakes this change.
                let seen = self.vault.asked_so_far();
                let good =
                    self.granted && valid_token_shape(&value.0) && self.desk.answered(&value.0);
                let turn = good.then(|| self.vault.change_after(seen)).flatten();
                let (Some(turn), Some(host)) = (turn, host) else {
                    return Outcome::Denied("not_from_the_exchange");
                };
                let token = value.0.clone();
                let desk = self.desk.clone();
                self.soon(move |v| {
                    let kept = v.set(turn, &host, &token);
                    desk.kept(kept);
                    kept
                });
            }
            _ => {
                if let Some(host) = host {
                    let turn = self.vault.ask();
                    self.soon(move |v| v.delete(turn, &host));
                }
            }
        }
        Outcome::Taken
    }

    fn on_stop(&mut self, _: StopCause) {}
}

/// Does `token` stand in the answer `body`: as a text of its JSON, or as all of it?
pub fn stands_in(body: &str, token: &str) -> bool {
    fn any(v: &serde_json::Value, token: &str) -> bool {
        use serde_json::Value as V;
        match v {
            V::String(s) => s == token,
            V::Array(a) => a.iter().any(|v| any(v, token)),
            V::Object(o) => o.values().any(|v| any(v, token)),
            _ => false,
        }
    }
    token.len() <= MAX_TOKEN
        && !token.is_empty()
        && (body.trim() == token
            || serde_json::from_str(body).is_ok_and(|v: serde_json::Value| any(&v, token)))
}
