//! Dumper's Repo upload in the real backend (spec dumpers-repo-upload): the sync key, "Sync
//! now" and the run that sends new unlocks, over [`starorg_net::dumpers`].
//!
//! - Nothing is sent while the Dumper's Repo plugin is off (`network-off`): its switch is
//!   `network.dumpers` (plugins/dumpers).
//! - The key lives in [`crate::tokens`] (keyring entry `dumpers-repo`, or
//!   `dumpers-repo.token`); `app.json` keeps only where it is. It is never returned, logged
//!   or put in an error.
//! - LIVE's owned blueprints only (HOTFIX shares them), every character's and the
//!   unattributed ones. What each name came to is in `dumpers.json` beside them; a new or
//!   removed key starts it over.

use super::convert::err;
use super::dev::lock_or;
use super::*;
use crate::tokens::Slot;
use starorg_core::blueprints::{self, OwnedSet};
use starorg_net::dumpers::{self as net, DumpersError, DumpersTransport, Item, Ledger};
use std::collections::BTreeSet;
use std::time::{Duration, Instant};

pub const LEDGER_FILE: &str = "dumpers.json";
const CHANNEL: &str = "LIVE";

/// What the upload needs from outside; tests swap the transport.
pub struct DumpersDeps {
    pub transport: Arc<dyn DumpersTransport>,
    /// Waited between two single uploads, to stay under the site's limit a minute.
    pub pause: Duration,
    /// Held while a run is on: a second one is `busy`.
    running: Mutex<()>,
    /// The automatic run waits until then after a failure.
    hold: Mutex<Option<Instant>>,
}

impl Default for DumpersDeps {
    fn default() -> Self {
        Self::with(Arc::new(net::HttpTransport::new()), net::PAUSE)
    }
}

impl DumpersDeps {
    pub fn with(transport: Arc<dyn DumpersTransport>, pause: Duration) -> Self {
        Self {
            transport,
            pause,
            running: Mutex::new(()),
            hold: Mutex::new(None),
        }
    }
}

/// In `app.json` (no secrets).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct DumpersCard {
    store: Option<TokenStoreKind>,
    last_sync: Option<String>,
    last_error: Option<String>,
}

impl RealBackend {
    pub(super) fn dumpers_view(&self) -> DumpersStatus {
        let card = self.app_file().dumpers;
        DumpersStatus {
            key_set: card.store.is_some(),
            store: card.store,
            last_sync: card.last_sync,
            last_error: card.last_error,
        }
    }

    /// LIVE of the first set-up install.
    fn dumpers_target(&self) -> Option<Found> {
        self.installs()
            .into_iter()
            .find(|f| f.id.is_some() && f.install.channel(CHANNEL).is_some())
    }

    pub(super) fn save_dumpers_key(&self, req: DumpersKeyRequest) -> CmdResult<DumpersStatus> {
        let key = net::clean_key(req.key.as_deref().unwrap_or(""))
            .map_err(|m| err(ErrorCode::Invalid, m))?;
        let Ok(_running) = self.dumpers.running.try_lock() else {
            return Err(err(ErrorCode::Busy, "A Dumper's Repo upload is running"));
        };
        // The record of what went where belongs to the old account.
        if let Some(f) = self.dumpers_target() {
            let file = self.data_dir(&f, f.channel(CHANNEL)?).join(LEDGER_FILE);
            if file.exists() {
                std::fs::remove_file(&file).map_err(|e| {
                    err(
                        ErrorCode::Internal,
                        format!("cannot reset the upload record: {e}"),
                    )
                })?;
            }
        }
        *lock_or(&self.dumpers.hold) = None;
        let tokens = self.starorg.tokens.clone();
        let mut a = self.app_file();
        match key {
            Some(k) => {
                let kind = tokens
                    .set(Slot::Dumpers, &k)
                    .map_err(|e| err(ErrorCode::Internal, format!("Sync key not saved: {e}")))?;
                a.dumpers = DumpersCard {
                    store: Some(kind),
                    ..DumpersCard::default()
                };
                self.save_app_file(&a)?;
            }
            None => {
                // Forgotten here even when the keyring refuses the delete.
                let removed = tokens.delete(Slot::Dumpers);
                a.dumpers = DumpersCard::default();
                self.save_app_file(&a)?;
                if let Err(e) = removed {
                    let place = e.kept_in.place();
                    return Err(err(
                        ErrorCode::Internal,
                        format!(
                            "Sync key no longer used, but it could not be removed from {place} ({e}); remove it there by hand"
                        ),
                    ));
                }
            }
        }
        Ok(self.dumpers_view())
    }

    /// The owned blueprints of `data`, each with its record key when game data gives one.
    fn dumpers_items(&self, f: &Found, ch: &Channel, data: &Path, extract: bool) -> Vec<Item> {
        // Record keys by record id and by normalised display name.
        let mut by_id: HashMap<String, String> = HashMap::new();
        let mut by_name: HashMap<String, BTreeSet<String>> = HashMap::new();
        let loaded = if extract {
            self.loaded(f, ch, true).ok()
        } else {
            f.id.clone()
                .and_then(|id| self.mem().data.get(&(id, ch.name.clone())).cloned())
        };
        if let Some(d) = &loaded {
            for b in &d.game_data.blueprints {
                by_id.insert(b.id.clone(), b.record_name.clone());
            }
            let catalog = GameDataCatalog::new(&d.game_data, &d.stock);
            for e in blueprints::catalog::BlueprintCatalog::blueprints(&catalog) {
                if let Some(key) = by_id.get(&e.id) {
                    by_name
                        .entry(blueprints::normalize(&e.name))
                        .or_default()
                        .insert(key.clone());
                }
            }
        }
        let mut sets: Vec<OwnedSet> = blueprints::load_characters(data)
            .unwrap_or_default()
            .characters
            .keys()
            .filter_map(|g| blueprints::load_set(data, g).ok())
            .collect();
        sets.extend(blueprints::load_unattributed(data).ok());
        let mut items: BTreeMap<String, Item> = BTreeMap::new();
        for (key, e) in sets.into_iter().flat_map(|s| s.entries) {
            let record = match e.ids.as_slice() {
                [id] if !e.ambiguous => by_id.get(id).cloned(),
                _ => by_name
                    .get(&key)
                    .filter(|s| s.len() == 1)
                    .and_then(|s| s.first().cloned()),
            };
            let item = items.entry(key.clone()).or_insert(Item {
                key,
                name: e.name,
                record: None,
            });
            item.record = item.record.take().or(record);
        }
        // A blueprint marked by hand is filed under its id, one from the logs under its name: the
        // same blueprint both ways is sent once, as the one from the logs (it may be sent
        // already). Without game data to tell, one from the logs of that name stands for it.
        let by_hand = |i: &Item| i.key.starts_with(blueprints::MANUAL_KEY);
        let mut seen = BTreeSet::new();
        let logs = items.values().filter(|i| !by_hand(i));
        logs.chain(items.values().filter(|i| by_hand(i)))
            .filter(|i| match &i.record {
                Some(r) => seen.insert(r.clone()),
                None => !by_hand(i) || !items.contains_key(&blueprints::normalize(&i.name)),
            })
            .cloned()
            .collect()
    }

    /// One run. `manual` ("Sync now") reads game data for the record keys and retries the
    /// names the site could not place.
    fn dumpers_run(&self, manual: bool) -> CmdResult<DumpersSyncReport> {
        if !self.settings().network.dumpers {
            return Err(err(ErrorCode::NetworkOff, super::super::DUMPERS_OFF));
        }
        let Ok(_running) = self.dumpers.running.try_lock() else {
            return Err(err(ErrorCode::Busy, "A Dumper's Repo upload is running"));
        };
        let no_key = || {
            err(
                ErrorCode::Invalid,
                "Save your Dumper's Repo sync key first.",
            )
        };
        if self.app_file().dumpers.store.is_none() {
            return Err(no_key());
        }
        let key = self
            .starorg
            .tokens
            .get(Slot::Dumpers)
            .map_err(|e| {
                err(
                    ErrorCode::Internal,
                    format!("cannot read the sync key: {e}"),
                )
            })?
            .ok_or_else(no_key)?
            .0;
        // A key of the BP Dumper saved by an earlier build: asking with it only counts as a
        // failed sign-in.
        if let Err(m) = net::clean_key(&key) {
            return Err(err(ErrorCode::Invalid, m));
        }
        let f = self.dumpers_target().ok_or_else(|| {
            err(
                ErrorCode::NeedsDecision,
                format!("{CHANNEL} is not set up yet"),
            )
        })?;
        let ch = f.channel(CHANNEL)?;
        self.scan(&f, ch);
        let data = self.data_dir(&f, ch);
        let items = self.dumpers_items(&f, ch, &data, manual);
        let file = data.join(LEDGER_FILE);
        let mut ledger: Ledger = std::fs::read(&file)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let before = ledger.clone();
        let job =
            manual.then(|| self.job_start(JobKind::Sync, None, 1, "Uploading to Dumper's Repo"));
        // The plugin's switch, asked again before every request: off mid-run stops the rest.
        let still_on = || self.settings().network.dumpers;
        let (rep, failed) = net::sync(
            self.dumpers.transport.as_ref(),
            &key,
            &items,
            &mut ledger,
            manual,
            self.dumpers.pause,
            &still_on,
        );
        // Kept before the failure is reported: what went through is not sent again.
        if ledger != before {
            let saved = serde_json::to_vec_pretty(&ledger)
                .map_err(std::io::Error::other)
                .and_then(|b| fsutil::write_atomic(&file, &b));
            if let Err(e) = saved {
                self.log(
                    LogLevel::Warn,
                    Some(JobKind::Sync),
                    None,
                    &format!("Dumper's Repo upload record not saved: {e}"),
                );
            }
        }
        let summary = format!(
            "Dumper's Repo: {} added, {} already there, {} to mark by hand, {} unknown",
            rep.added,
            rep.already,
            rep.ambiguous.len(),
            rep.unknown.len()
        );
        // Turned off mid-run: a plain stop, not a failure (no hold, no error kept on the card).
        if failed == Some(DumpersError::Stopped) {
            let msg = DumpersError::Stopped.to_string();
            self.log(LogLevel::Info, Some(JobKind::Sync), None, &msg);
            if let Some(j) = job {
                self.job_end(j, JobPhase::Cancelled, &msg, None);
            }
            return Err(err(ErrorCode::NetworkOff, msg));
        }
        let quiet = !manual && failed.is_none() && rep == net::Report::default();
        if !quiet {
            let mut a = self.app_file();
            a.dumpers.last_error = failed.as_ref().map(ToString::to_string);
            if failed.is_none() {
                a.dumpers.last_sync = Some(fsutil::rfc3339(fsutil::unix_now()));
            }
            self.save_app_file(&a)?;
        }
        if let Some(e) = failed {
            // DumpersError text never holds the key (starorg_net::dumpers).
            let msg = e.to_string();
            let wait = match e {
                DumpersError::Unauthorized
                | DumpersError::Forbidden(_)
                | DumpersError::ClientRefused => Duration::from_secs(24 * 3600),
                _ => Duration::from_secs(600),
            };
            *lock_or(&self.dumpers.hold) = Instant::now().checked_add(wait);
            self.log(LogLevel::Warn, Some(JobKind::Sync), None, &msg);
            if let Some(j) = job {
                self.job_end(j, JobPhase::Failed, &msg, None);
            }
            let code = match e {
                DumpersError::Unauthorized | DumpersError::Forbidden(_) => ErrorCode::Invalid,
                DumpersError::RateLimited => ErrorCode::Busy,
                _ => ErrorCode::Internal,
            };
            return Err(err(code, msg));
        }
        *lock_or(&self.dumpers.hold) = None;
        if !quiet {
            self.log(LogLevel::Info, Some(JobKind::Sync), None, &summary);
        }
        if let Some(j) = job {
            self.job_end(j, JobPhase::Done, &summary, None);
        }
        Ok(DumpersSyncReport {
            added: rep.added,
            already: rep.already,
            ambiguous: rep.ambiguous,
            unknown: rep.unknown,
            status: self.dumpers_view(),
        })
    }

    pub(super) fn dumpers_sync_impl(&self) -> CmdResult<DumpersSyncReport> {
        self.dumpers_run(true)
    }

    /// "Send new blueprints automatically": call it every few seconds. It reads LIVE's new
    /// log lines and sends what has no outcome yet; with nothing new, no request is made.
    pub fn dumpers_auto_tick(&self) {
        let n = self.settings().network;
        if !n.dumpers
            || !n.dumpers_auto
            || self.app_file().dumpers.store.is_none()
            || lock_or(&self.dumpers.hold).is_some_and(|t| Instant::now() < t)
        {
            return;
        }
        let set_up = self.dumpers_target().is_some_and(|f| {
            f.install
                .channel(CHANNEL)
                .is_some_and(|c| self.is_set_up(&f, c))
        });
        if set_up {
            // A failure is logged and held in `dumpers_run`.
            let _ = self.dumpers_run(false);
        }
    }
}
