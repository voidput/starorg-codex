//! Patch repos in the real backend (spec patch-repos): the repo list, the checks, the Add
//! dialog, reviews and Copy to own patches, over [`starorg_core::source::patch_repo`].
//!
//! - **Requests** go through the source's [`SourceFactory::patch_repo_transport`] (GitHub
//!   for the app, an in-memory one in tests) and only while the master switch is on.
//!   Nothing is requested for the official repo by a backend without its id
//!   ([`RealBackend::with_official_repo_id`]; the default is the compiled-in id).
//! - **When.** The frontend asks for a check at app start (after the one-time notice) and
//!   when the Patches screen opens (`start`, `screen`: only repos that are due, see
//!   [`patch_repo::pick_due`]), and on Check now (`manual`: no wait, but never while
//!   GitHub's request limit is used up). Switching a repo on checks it; the Add dialog's
//!   Fetch and a first review download one. The command-line tool never connects.
//! - **Private repos.** One access token per repo, in the token store ([`Slot::patch_repo`]);
//!   `config.toml` holds only `private = true`. A token reaches one transport, made for that
//!   repo's address, and nothing else: no log line, view or error holds it. The Add dialog's
//!   token waits in memory ([`RepoTokens`]) until Add stores it. Without its token a private
//!   repo is not requested at all.
//! - **Every change** (records, store, `[patch_repos]` in `config.toml`) goes through the
//!   core functions, which hold the patch-repos lock; no request runs under it. A check stops
//!   between requests when a switch goes off or after [`CHECK_BUDGET`] (`keep_going`; tests
//!   set their own budget with [`RealBackend::with_repo_check_budget`]).
//! - **Stale reviews.** Add and Accept update name the commit shown; when the candidate is
//!   another one by then, nothing is done and the error is [`ErrorCode::Stale`], on which the
//!   dialogs load the review again.
//! - **Activity** gets check failures, new official pins with their count line, official
//!   patches whose default changed, waiting updates, and every add, accept and remove.

use super::convert::err;
use super::*;
use crate::tokens::{Slot, TokenStore};
use starorg_core::source::patch_repo::{
    self as repo, CheckResult, OFFICIAL_KEY, PatchRepoTransport, PinRef, RepoAddr, RepoDiff,
    RepoError, RepoRecord, RepoSet, RepoState, RepoStore, RepoTarget, RepoToken,
};
use std::collections::HashMap;

/// The official repo's heading: fixed, its declared name is never shown.
pub const OFFICIAL_HEADING: &str = "Official StarOrg Codex patches";
/// Longest one repo check may take before it stops between two requests.
pub const CHECK_BUDGET: std::time::Duration = std::time::Duration::from_secs(60);
/// `preview_patch_repo` and friends while the master switch is off.
pub const DOWNLOAD_OFF: &str = "Turn on \"Download text fixes from patch repositories\" under Settings > Online and privacy first.";

/// The error of a private repo whose token is not on this PC.
const TOKEN_MISSING: &str = "its access token is not on this PC; paste it again with Change token";

/// The error of an Add whose Fetch had a token that is no longer held.
const TOKEN_FORGOTTEN: &str = "The access token is no longer held (it is kept for a few minutes \
     after Fetch, and forgotten when Add fails). Paste it and press Fetch again.";

/// How long a token given at Fetch waits for its Add.
pub const WAITING_TOKEN_TTL: std::time::Duration = std::time::Duration::from_secs(10 * 60);

/// A token given at Fetch, waiting for its Add. `token: None` is a preview that had one,
/// now forgotten (expired, or an Add failed): its Add is refused, never done as public.
struct Waiting {
    token: Option<RepoToken>,
    at: std::time::Instant,
    /// Which Fetch gave it ([`RepoTokens::wait`]).
    fetch: u64,
    /// The commit that Fetch showed; Add of another commit does not get this token.
    commit: Option<String>,
}

/// The access tokens of private repos.
pub(super) struct RepoTokens {
    store: Arc<dyn TokenStore>,
    /// Given in the Add dialog, by repo key: not stored until Add, used by nothing else.
    waiting: Mutex<HashMap<String, Waiting>>,
    pub(super) ttl: std::time::Duration,
    /// Numbers each Fetch, so one Fetch's end never touches a newer Fetch's token.
    fetches: std::sync::atomic::AtomicU64,
}

impl RepoTokens {
    pub(super) fn new(store: Arc<dyn TokenStore>) -> Self {
        Self {
            store,
            waiting: Mutex::default(),
            ttl: WAITING_TOKEN_TTL,
            fetches: Default::default(),
        }
    }

    fn waiting(&self) -> MutexGuard<'_, HashMap<String, Waiting>> {
        self.waiting.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Fetch of `key` with `token`, or without one (what waited before is dropped). Returns
    /// this Fetch's number, for [`Self::fetched`] and [`Self::fetch_failed`].
    fn wait(&self, key: &str, token: Option<RepoToken>) -> u64 {
        let fetch = self
            .fetches
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let mut w = self.waiting();
        match token {
            Some(t) => {
                w.insert(
                    key.to_string(),
                    Waiting {
                        token: Some(t),
                        at: std::time::Instant::now(),
                        fetch,
                        commit: None,
                    },
                );
            }
            None => {
                w.remove(key);
            }
        }
        fetch
    }

    /// Fetch `fetch` showed `commit`: its token is for an Add of that commit only.
    fn fetched(&self, key: &str, fetch: u64, commit: &str) {
        if let Some(w) = self.waiting().get_mut(key).filter(|w| w.fetch == fetch) {
            w.commit = Some(commit.to_string());
        }
    }

    /// Fetch `fetch` failed: its token goes, a newer Fetch's stays.
    fn fetch_failed(&self, key: &str, fetch: u64) {
        let mut w = self.waiting();
        if w.get(key).is_some_and(|x| x.fetch == fetch) {
            w.remove(key);
        }
    }

    fn forget(&self, key: &str) {
        self.waiting().remove(key);
    }

    /// Add's look: taken out (so it is forgotten whatever Add does). `None`: Fetch had no
    /// token; `Some(None)`: it had one that is no longer held.
    fn take(&self, key: &str, commit: &str) -> Option<Option<RepoToken>> {
        let w = self.waiting().remove(key)?;
        Some(
            w.token
                .filter(|_| w.at.elapsed() < self.ttl && w.commit.as_deref() == Some(commit)),
        )
    }

    /// A failed Add of a preview that had a token: a later Add of it is refused.
    fn forgotten(&self, key: &str) {
        self.waiting().insert(
            key.to_string(),
            Waiting {
                token: None,
                at: std::time::Instant::now(),
                fetch: u64::MAX,
                commit: None,
            },
        );
    }

    fn save(&self, key: &str, token: &RepoToken) -> CmdResult<()> {
        self.store
            .set(Slot::patch_repo(key), token.reveal())
            .map(|_| ())
            .map_err(|e| internal(format!("The access token could not be saved: {e}")))
    }

    fn delete(&self, key: &str) -> CmdResult<()> {
        self.store.delete(Slot::patch_repo(key)).map_err(|e| {
            internal(format!(
                "The access token could not be deleted from {}; nothing was changed. Try again.",
                e.kept_in
            ))
        })
    }
}

/// A token as typed: `None` when there is none.
fn token_arg(t: Option<&str>) -> CmdResult<Option<RepoToken>> {
    t.filter(|t| !t.trim().is_empty())
        .map(|t| RepoToken::parse(t).map_err(|e| invalid(sentence(&e))))
        .transpose()
}

fn pin_view(p: &PinRef) -> RepoPinView {
    RepoPinView {
        commit: p.commit.clone(),
        date: p.date.clone(),
    }
}

fn issues(e: &[patch::PatchFileError]) -> Vec<PatchFileIssue> {
    e.iter()
        .map(|e| PatchFileIssue {
            name: e.name.clone(),
            error: e.error.clone(),
        })
        .collect()
}

/// A check's failure as an error of the command that asked for it.
fn repo_err(e: RepoError) -> AppError {
    let code = match &e {
        RepoError::Refused(_) | RepoError::Moved(_) => ErrorCode::Invalid,
        RepoError::NotFound(_) => ErrorCode::NotFound,
        RepoError::RateLimited { .. } | RepoError::Network(_) => ErrorCode::Busy,
        RepoError::Stopped(_) => ErrorCode::Cancelled,
        RepoError::Io(_) => ErrorCode::Internal,
    };
    let mut out = err(code, e.to_string());
    if let RepoError::RateLimited { reset: Some(r) } = e {
        out.detail = Some(fsutil::rfc3339(r));
    }
    out
}

fn invalid(m: impl Into<String>) -> AppError {
    err(ErrorCode::Invalid, m)
}

/// Core's message as the app shows it: a capital first letter and a full stop, as the Add
/// dialog's own address check reads ("Only addresses like ... are accepted.").
fn sentence(m: &str) -> String {
    let mut c = m.chars();
    let Some(first) = c.next() else {
        return String::new();
    };
    let stop = if m.ends_with('.') { "" } else { "." };
    format!("{}{}{stop}", first.to_uppercase(), c.as_str())
}

/// Core's accept error: [`ErrorCode::Stale`] when the candidate is no longer the commit shown.
fn accept_err(e: String) -> AppError {
    if e == repo::CANDIDATE_CHANGED {
        err(
            ErrorCode::Stale,
            "The update changed since you looked at it.",
        )
    } else {
        invalid(e)
    }
}

/// An added repo's address from its key (`<owner>/<name>`), refusing anything else.
fn added_addr(key: &str) -> CmdResult<RepoAddr> {
    if key == OFFICIAL_KEY {
        return Err(invalid(
            "The official repository is always there; it can only be switched off.",
        ));
    }
    RepoAddr::parse(&format!("https://github.com/{key}"))
        .ok()
        .filter(|a| a.key() == key)
        .ok_or_else(|| invalid(format!("{key:?} is not a patch repository")))
}

fn diff_view(d: RepoDiff) -> RepoDiffView {
    let change = |f: repo::FieldChange| RepoFieldChange {
        field: f.field,
        old: f.old,
        new: f.new,
    };
    RepoDiffView {
        changed: d.changed,
        new: d.new,
        removed: d.removed,
        patches: d
            .patches
            .into_iter()
            .map(|p| RepoPatchDiff {
                id: p.id,
                title: p.title,
                kind: match p.kind {
                    repo::DiffKind::New => RepoDiffKind::New,
                    repo::DiffKind::Removed => RepoDiffKind::Removed,
                    repo::DiffKind::Changed => RepoDiffKind::Changed,
                },
                builds: p.builds,
                default_on: p.default_on,
                fields: p.fields.into_iter().map(change).collect(),
                entries: p
                    .entries
                    .into_iter()
                    .map(|e| RepoEntryDiff {
                        entry: e.entry,
                        key: e.key,
                        op: e.op,
                        fields: e.fields.into_iter().map(change).collect(),
                    })
                    .collect(),
            })
            .collect(),
        defaults: d
            .defaults
            .into_iter()
            .map(|c| RepoDefaultChange { id: c.id, on: c.on })
            .collect(),
        unreadable: issues(&d.unreadable),
    }
}

impl RealBackend {
    fn repo_config(&self) -> CmdResult<config::PatchRepos> {
        Config::load(self.dirs()).map(|c| c.patch_repos).map_err(io)
    }

    fn repo_state(&self) -> CmdResult<RepoState> {
        RepoState::load(self.dirs()).map_err(io)
    }

    /// The parsed set of one stored commit.
    fn stored_set(&self, key: &str, pin: &PinRef) -> Result<RepoSet, String> {
        RepoStore::new(self.dirs())
            .open(key, pin)
            .and_then(|f| repo::load_set(&f))
    }

    /// The pinned set of `key`, when there is a pin and it reads.
    fn pinned_set(&self, key: &str) -> Option<RepoSet> {
        let st = RepoState::load(self.dirs()).ok()?;
        let pin = st.repos.get(key)?.pin.clone()?;
        self.stored_set(key, &pin).ok()
    }

    /// Stops a check between two requests when the master switch (or, with `key`, that
    /// repo's switch) goes off, and once `deadline` has passed.
    fn keep_going(
        &self,
        key: Option<&str>,
        deadline: std::time::Instant,
    ) -> impl Fn() -> Result<(), String> + '_ {
        let key = key.map(str::to_string);
        let budget = self.repo_check_budget.as_secs();
        move || {
            if std::time::Instant::now() >= deadline {
                return Err(format!(
                    "the check took longer than {budget} seconds and was stopped"
                ));
            }
            let cfg = Config::load(self.dirs())
                .map_err(|e| e.to_string())?
                .patch_repos;
            if !cfg.download {
                return Err("downloading patches was switched off".into());
            }
            let on = match key.as_deref() {
                None => true,
                Some(OFFICIAL_KEY) => cfg.official,
                Some(k) => cfg.added().0.iter().any(|(a, on)| *on && a.key() == k),
            };
            if on {
                Ok(())
            } else {
                Err("the repository was switched off".into())
            }
        }
    }

    /// When a check that starts now must stop.
    fn check_deadline(&self) -> std::time::Instant {
        std::time::Instant::now() + self.repo_check_budget
    }

    /// How `addr` is reached: with `given` (the Add dialog's Fetch), else with its saved
    /// token when it is private, else without. A private repo whose token is missing is an
    /// error, never a request without it. A token waiting for Add is never used here.
    fn transport(
        &self,
        addr: &RepoAddr,
        given: Option<RepoToken>,
    ) -> CmdResult<Arc<dyn PatchRepoTransport + Send + Sync>> {
        let key = addr.key();
        let token = match given {
            Some(t) => Some(t),
            None if self.repo_config()?.is_private(addr) => Some(
                self.repo_tokens
                    .store
                    .get(Slot::patch_repo(&key))
                    .ok()
                    .flatten()
                    .and_then(|(t, _)| RepoToken::parse(&t).ok())
                    .ok_or_else(|| invalid(sentence(TOKEN_MISSING)))?,
            ),
            None => None,
        };
        let source = &self.cfg.source;
        match token {
            Some(t) => source.private_patch_repo_transport(addr.clone(), t),
            None => source.patch_repo_transport(),
        }
        .ok_or_else(|| {
            err(
                ErrorCode::NetworkOff,
                "No network transport for patch repos.",
            )
        })
    }

    /// A private repo's store folder, made readable by its owner only before anything is
    /// downloaded into it (Unix; on Windows the app's data folder is the user's already).
    fn owner_only_store(&self, key: &str) {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let d = self.dirs().patch_repos_dir().join(repo::store_folder(key));
            let made = std::fs::create_dir_all(&d).and_then(|()| {
                std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o700))
            });
            if let Err(e) = made {
                self.log(
                    LogLevel::Warn,
                    None,
                    None,
                    &format!("{key}: its download folder could not be made private: {e}"),
                );
            }
        }
        #[cfg(not(unix))]
        let _ = key;
    }

    /// One repo's row from its record and pinned set.
    fn repo_row(
        &self,
        st: &RepoState,
        key: &str,
        addr: &RepoAddr,
        enabled: bool,
        private: bool,
    ) -> PatchRepoView {
        let official = key == OFFICIAL_KEY;
        let rec = st.repos.get(key).cloned().unwrap_or_default();
        let set = rec.pin.as_ref().map(|p| {
            // A file no accepted review showed does not apply: skipped, not counted.
            self.stored_set(key, p).map(|mut s| {
                let held = repo::hold_unreviewed(key, &rec, &mut s);
                s.errors.extend(
                    held.into_iter()
                        .map(|n| patch::PatchFileError::new(n, repo::NEEDS_REVIEW)),
                );
                s
            })
        });
        let (declared_name, description, skipped, patches, load_error) = match &set {
            Some(Ok(s)) => (
                (!official && !s.manifest.name.is_empty()).then(|| s.manifest.name.clone()),
                s.manifest.description.clone(),
                issues(&s.errors),
                s.patches.len() as u32,
                None,
            ),
            Some(Err(e)) => (None, String::new(), Vec::new(), 0, Some(e.clone())),
            None => (None, String::new(), Vec::new(), 0, None),
        };
        PatchRepoView {
            key: key.to_string(),
            official,
            heading: if official {
                OFFICIAL_HEADING.into()
            } else {
                format!("{}/{}", addr.owner, addr.name)
            },
            url: addr.url(),
            declared_name,
            description,
            enabled,
            private,
            published: !official || self.official_repo_id.is_some(),
            pin: rec.pin.as_ref().map(pin_view),
            candidate: rec.candidate.as_ref().map(pin_view),
            checked_at: (rec.checked_at > 0).then(|| fsutil::rfc3339(rec.checked_at)),
            error: Some(rec.error.clone()).filter(|e| !e.is_empty()),
            load_error,
            skipped,
            patches,
            config_error: None,
        }
    }

    pub(super) fn patch_repos_view(&self) -> CmdResult<PatchReposView> {
        let cfg = self.repo_config()?;
        let st = self.repo_state()?;
        let mut repos = vec![self.repo_row(
            &st,
            OFFICIAL_KEY,
            &RepoAddr::official(),
            cfg.official,
            false,
        )];
        let (added, bad) = cfg.added();
        for (addr, on) in &added {
            repos.push(self.repo_row(&st, &addr.key(), addr, *on, cfg.is_private(addr)));
        }
        for b in bad {
            repos.push(PatchRepoView {
                key: b.name.clone(),
                official: false,
                heading: b.name.clone(),
                url: b.name.clone(),
                declared_name: None,
                description: String::new(),
                enabled: false,
                private: false,
                published: true,
                pin: None,
                candidate: None,
                checked_at: None,
                error: None,
                load_error: None,
                skipped: Vec::new(),
                patches: 0,
                config_error: Some(b.error),
            });
        }
        Ok(PatchReposView {
            download: cfg.download,
            repos,
            rate_limited_until: repo::rate_limited_until(&st, fsutil::unix_now())
                .map(fsutil::rfc3339),
        })
    }

    /// Check `targets` in order; failures are logged, a rate limit ends the run.
    fn run_checks(&self, targets: Vec<RepoTarget>) -> CmdResult<()> {
        for t in targets {
            let heading = if t.official {
                OFFICIAL_HEADING.to_string()
            } else {
                t.key.clone()
            };
            let transport = match self.transport(&t.addr, None) {
                Ok(x) => x,
                Err(e) if e.code == ErrorCode::NetworkOff => return Err(e),
                // A private repo without its token: said on its row, the others go on.
                Err(e) => {
                    self.log(
                        LogLevel::Warn,
                        None,
                        None,
                        &format!("{heading}: {}", e.message),
                    );
                    repo::record_failure(
                        self.dirs(),
                        &t.key,
                        fsutil::unix_now(),
                        &RepoError::Refused(e.message),
                    )
                    .map_err(io)?;
                    continue;
                }
            };
            let old = self.pinned_set(&t.key);
            let pinned = RepoState::load(self.dirs())
                .ok()
                .and_then(|s| s.repos.get(&t.key)?.pin.clone());
            let go = self.keep_going(Some(&t.key), self.check_deadline());
            let got = repo::check_one(
                self.dirs(),
                transport.as_ref(),
                &t,
                self.official_repo_id,
                fsutil::unix_now(),
                &go,
            );
            match got {
                Ok(CheckResult::NotPublished | CheckResult::Unchanged) => {}
                Ok(CheckResult::Pinned(pin)) => self.log_official_pin(&t.key, &pin, old.as_ref()),
                // The pin's own commit raised again: no update, files held for a review.
                Ok(CheckResult::Candidate(pin))
                    if pinned.as_ref().is_some_and(|p| p.commit == pin.commit) =>
                {
                    self.log(
                        LogLevel::Info,
                        None,
                        None,
                        &format!(
                            "{heading}: files this app can read now are waiting for your review"
                        ),
                    )
                }
                Ok(CheckResult::Candidate(pin)) => self.log(
                    LogLevel::Info,
                    None,
                    None,
                    &format!(
                        "{heading}: an update ({}) is waiting for your review",
                        repo::short_commit(&pin.commit)
                    ),
                ),
                Ok(CheckResult::Restored(pin)) => self.log(
                    LogLevel::Info,
                    None,
                    None,
                    &format!(
                        "{heading}: the pinned files ({}) were downloaded again",
                        repo::short_commit(&pin.commit)
                    ),
                ),
                Err(RepoError::Stopped(m)) => {
                    self.log(LogLevel::Warn, None, None, &format!("{heading}: {m}"))
                }
                Err(e @ RepoError::RateLimited { .. }) => {
                    self.log(LogLevel::Warn, None, None, &format!("{heading}: {e}"));
                    break;
                }
                Err(e) => self.log(LogLevel::Warn, None, None, &format!("{heading}: {e}")),
            }
        }
        Ok(())
    }

    /// A new official pin: the count line, and each patch whose default changed (a patch
    /// that leaves `opt_in` turns on for people who never chose).
    fn log_official_pin(&self, key: &str, pin: &PinRef, old: Option<&RepoSet>) {
        let Ok(new) = self.stored_set(key, pin) else {
            return;
        };
        let d = repo::diff_sets(old, &new);
        self.log(
            LogLevel::Info,
            None,
            None,
            &format!(
                "{OFFICIAL_HEADING}: new content ({}) in use: {}",
                repo::short_commit(&pin.commit),
                d.count_line()
            ),
        );
        for c in &d.defaults {
            self.log(
                LogLevel::Info,
                None,
                None,
                &format!(
                    "Official patch {} is now {} by default",
                    c.id,
                    if c.on { "on" } else { "off" }
                ),
            );
        }
    }

    /// The repos that are on, in order: official (when the app has its id), then added.
    fn repo_targets(&self, cfg: &config::PatchRepos) -> Vec<RepoTarget> {
        let mut out = Vec::new();
        if cfg.official && self.official_repo_id.is_some() {
            out.push(RepoTarget::official());
        }
        out.extend(
            cfg.added()
                .0
                .into_iter()
                .filter(|(_, on)| *on)
                .map(|(a, _)| RepoTarget::added(a)),
        );
        out
    }

    pub(super) fn check_repos(&self, req: RepoCheckRequest) -> CmdResult<PatchReposView> {
        let cfg = self.repo_config()?;
        if !cfg.download {
            return self.patch_repos_view();
        }
        let on = self.repo_targets(&cfg);
        let targets: Vec<RepoTarget> = match (req.reason, req.key.as_deref()) {
            (RepoCheckReason::Manual, Some(k)) => {
                let t: Vec<RepoTarget> = on.into_iter().filter(|t| t.key == k).collect();
                if t.is_empty() && k != OFFICIAL_KEY {
                    return Err(invalid(format!("{k} is switched off; it is not checked.")));
                }
                t
            }
            (RepoCheckReason::Manual, None) => on,
            (_, key) => {
                let st = self.repo_state()?;
                let keys: Vec<&str> = on.iter().map(|t| t.key.as_str()).collect();
                let due = repo::pick_due(&st, &keys, fsutil::unix_now());
                on.into_iter()
                    .filter(|t| due.contains(&t.key) && key.is_none_or(|k| k == t.key))
                    .collect()
            }
        };
        self.run_checks(targets)?;
        self.patch_repos_view()
    }

    pub(super) fn set_repo_enabled(&self, req: RepoEnableRequest) -> CmdResult<PatchReposView> {
        let dirs = self.dirs();
        let heading = if req.key == OFFICIAL_KEY {
            repo::update_config(dirs, |p| {
                p.official = req.enabled;
                Ok(())
            })
            .map_err(io)?;
            OFFICIAL_HEADING.to_string()
        } else {
            let addr = added_addr(&req.key)?;
            let key = req.key.clone();
            repo::update_config(dirs, |p| {
                let pinned = RepoState::load(dirs)
                    .map_err(|e| e.to_string())?
                    .repos
                    .get(&key)
                    .is_some_and(|r| r.pin.is_some());
                if req.enabled && !pinned {
                    return Err("Review it first: it has no reviewed content yet.".into());
                }
                let e = p
                    .repo
                    .iter_mut()
                    .find(|e| RepoAddr::parse(&e.url).is_ok_and(|a| a == addr))
                    .ok_or_else(|| format!("{key} is not in the list"))?;
                e.enabled = req.enabled;
                Ok(())
            })
            .map_err(invalid)?;
            req.key.clone()
        };
        self.log(
            LogLevel::Info,
            None,
            None,
            &format!(
                "Patch repository {heading} switched {}",
                if req.enabled { "on" } else { "off" }
            ),
        );
        if req.enabled {
            return self.check_repos(RepoCheckRequest {
                key: Some(req.key),
                reason: RepoCheckReason::Manual,
            });
        }
        self.patch_repos_view()
    }

    /// The waiting candidate of `key` against its pin as it applies (nothing at a first add):
    /// a pinned file no accepted review showed is new here.
    fn review_of(&self, key: &str, addr: &RepoAddr, rec: &RepoRecord) -> CmdResult<RepoReview> {
        let cand = rec.candidate.as_ref().ok_or_else(|| {
            err(
                ErrorCode::NotFound,
                format!("No update of {key} is waiting."),
            )
        })?;
        let new = self.stored_set(key, cand).map_err(invalid)?;
        let old = repo::review_base(self.dirs(), key, rec);
        Ok(RepoReview {
            key: key.to_string(),
            url: addr.url(),
            commit: cand.commit.clone(),
            date: cand.date.clone(),
            declared_name: Some(new.manifest.name.clone()).filter(|n| !n.is_empty()),
            description: new.manifest.description.clone(),
            diff: diff_view(repo::diff_sets(old.as_ref(), &new)),
        })
    }

    /// Download `addr` into a candidate (master switch only: the repo may be off or not in
    /// the list yet) and return its record.
    fn fetch_candidate(&self, addr: &RepoAddr, given: Option<RepoToken>) -> CmdResult<RepoRecord> {
        if !self.repo_config()?.download {
            return Err(err(ErrorCode::NetworkOff, DOWNLOAD_OFF));
        }
        let transport = self.transport(addr, given)?;
        let target = RepoTarget::added(addr.clone());
        let go = self.keep_going(None, self.check_deadline());
        repo::check_one(
            self.dirs(),
            transport.as_ref(),
            &target,
            None,
            fsutil::unix_now(),
            &go,
        )
        .map_err(repo_err)?;
        Ok(self
            .repo_state()?
            .repos
            .get(&target.key)
            .cloned()
            .unwrap_or_default())
    }

    pub(super) fn preview_repo(&self, req: RepoUrlRequest) -> CmdResult<RepoReview> {
        let addr = RepoAddr::parse(req.url.trim()).map_err(|e| invalid(sentence(&e)))?;
        if addr.is_official() {
            return Err(invalid("It is already there as the official repository."));
        }
        let cfg = self.repo_config()?;
        let (added, _) = cfg.added();
        if added.iter().any(|(a, _)| *a == addr) {
            return Err(invalid(format!("{} is already in the list.", addr.key())));
        }
        if added.len() >= repo::MAX_ADDED_REPOS {
            return Err(invalid(format!(
                "At most {} repositories can be added.",
                repo::MAX_ADDED_REPOS
            )));
        }
        let key = addr.key();
        let token = token_arg(req.token.as_deref())?;
        // This Fetch's token, or none: never one from an earlier try. It waits for Add only;
        // the Fetch itself is given it directly.
        if token.is_some() {
            self.owner_only_store(&key);
        }
        let fetch = self.repo_tokens.wait(&key, token.clone());
        let got = self
            .fetch_candidate(&addr, token)
            .and_then(|rec| self.review_of(&key, &addr, &rec));
        match &got {
            Ok(r) => self.repo_tokens.fetched(&key, fetch, &r.commit),
            Err(_) => self.repo_tokens.fetch_failed(&key, fetch),
        }
        got
    }

    pub(super) fn cancel_preview(&self, req: RepoKeyRequest) -> CmdResult<()> {
        added_addr(&req.key)?;
        self.repo_tokens.forget(&req.key);
        repo::preview_cancel(self.dirs(), &req.key).map_err(io)
    }

    /// Add: the waiting token is taken out first, so it is forgotten on every way out; when
    /// Add fails, a later Add of the same preview is refused (it asks for the token again).
    pub(super) fn add_repo(&self, req: RepoCommitRequest) -> CmdResult<PatchReposView> {
        let addr = added_addr(&req.key)?;
        let waiting = self.repo_tokens.take(&req.key, &req.commit);
        let had_token = waiting.is_some();
        let got = self.add_repo_with(&req, &addr, waiting);
        if got.is_err() && had_token {
            self.repo_tokens.forgotten(&req.key);
        }
        got
    }

    fn add_repo_with(
        &self,
        req: &RepoCommitRequest,
        addr: &RepoAddr,
        held: Option<Option<RepoToken>>,
    ) -> CmdResult<PatchReposView> {
        let addr = addr.clone();
        let waiting = self
            .repo_state()?
            .repos
            .get(&req.key)
            .and_then(|r| r.candidate.clone());
        if waiting.as_ref().map(|c| c.commit.as_str()) != Some(req.commit.as_str()) {
            return Err(err(
                ErrorCode::Stale,
                "The repository changed since you looked at it.",
            ));
        }
        let token = match held {
            None => None,
            Some(t) => Some(t.ok_or_else(|| invalid(TOKEN_FORGOTTEN))?),
        };
        // The entry first, saying `private` when there is a token, then the token: a stop
        // between the two leaves an entry whose token is missing (its row says so), never a
        // stored token that no entry names. A record with an entry is never pruned as an
        // unfinished preview.
        let url = addr.url();
        let added = repo::update_config(self.dirs(), |p| {
            let (list, _) = p.added();
            if list.iter().any(|(a, _)| *a == addr) {
                return Ok(false);
            }
            if list.len() >= repo::MAX_ADDED_REPOS {
                return Err(format!(
                    "At most {} repositories can be added.",
                    repo::MAX_ADDED_REPOS
                ));
            }
            p.repo.push(config::RepoEntry {
                url: url.clone(),
                enabled: false,
                private: token.is_some(),
                extra: Default::default(),
            });
            Ok(true)
        })
        .map_err(invalid)?;
        let drop_entry = || {
            let _ = repo::update_config(self.dirs(), |p| {
                p.repo
                    .retain(|e| RepoAddr::parse(&e.url).map_or(true, |a| a != addr));
                Ok(())
            });
        };
        // Listed meanwhile (another window, the command line): that entry is not ours, and a
        // token stored under it could be one nothing names; it is forgotten, never stored.
        let token = token.filter(|_| added);
        if let Some(t) = &token
            && let Err(e) = self.repo_tokens.save(&req.key, t)
        {
            drop_entry();
            return Err(e);
        }
        if token.is_some() {
            self.owner_only_store(&req.key);
        }
        if let Err(e) = repo::accept(self.dirs(), &req.key, &req.commit) {
            if added {
                drop_entry();
                if token.is_some() {
                    let _ = self.repo_tokens.delete(&req.key);
                }
            }
            return Err(accept_err(e));
        }
        self.log(
            LogLevel::Info,
            None,
            None,
            &format!(
                "Added patch repository {} at {} (switched off)",
                req.key,
                repo::short_commit(&req.commit)
            ),
        );
        self.patch_repos_view()
    }

    pub(super) fn review_repo(&self, req: RepoKeyRequest) -> CmdResult<RepoReview> {
        let addr = added_addr(&req.key)?;
        let rec = self
            .repo_state()?
            .repos
            .get(&req.key)
            .cloned()
            .unwrap_or_default();
        if rec.candidate.is_some() {
            return self.review_of(&req.key, &addr, &rec);
        }
        if rec.pin.is_some() {
            return Err(err(
                ErrorCode::NotFound,
                format!("No update of {} is waiting.", req.key),
            ));
        }
        // Added by the command-line tool: nothing was ever downloaded.
        if !self
            .repo_config()?
            .added()
            .0
            .iter()
            .any(|(a, _)| *a == addr)
        {
            return Err(err(
                ErrorCode::NotFound,
                format!("{} is not in the list.", req.key),
            ));
        }
        let rec = self.fetch_candidate(&addr, None)?;
        self.review_of(&req.key, &addr, &rec)
    }

    pub(super) fn accept_repo(&self, req: RepoCommitRequest) -> CmdResult<PatchReposView> {
        added_addr(&req.key)?;
        repo::accept(self.dirs(), &req.key, &req.commit).map_err(accept_err)?;
        self.log(
            LogLevel::Info,
            None,
            None,
            &format!(
                "Accepted the update of {} ({})",
                req.key,
                repo::short_commit(&req.commit)
            ),
        );
        self.patch_repos_view()
    }

    pub(super) fn remove_repo(&self, req: RepoKeyRequest) -> CmdResult<PatchReposView> {
        let addr = added_addr(&req.key)?;
        // The token slot first, on every remove (the `private` flag may have been lost from
        // config.toml). A private repo stays when its token cannot be deleted. A public one
        // goes anyway (a locked keyring must not keep it): Activity says how to delete a
        // token that may be left.
        let unchecked = if self.repo_config()?.is_private(&addr) {
            self.repo_tokens.delete(&req.key)?;
            false
        } else {
            self.repo_tokens.delete(&req.key).is_err()
        };
        repo::remove(self.dirs(), &req.key).map_err(invalid)?;
        if unchecked {
            self.log(
                LogLevel::Warn,
                None,
                None,
                &format!(
                    "{}: an access token saved for this address, if there ever was one, could \
                     not be checked (the keyring did not answer). To delete it later, unlock \
                     the keyring, add the repository again and remove it, or use Delete token \
                     in its Access token dialog.",
                    req.key
                ),
            );
        }
        self.log(
            LogLevel::Info,
            None,
            None,
            &format!("Removed patch repository {}", req.key),
        );
        self.patch_repos_view()
    }

    /// Save a listed repo's token (it is private from then on), or delete it.
    pub(super) fn set_repo_token(&self, req: RepoTokenRequest) -> CmdResult<PatchReposView> {
        let addr = added_addr(&req.key)?;
        let token = token_arg(req.token.as_deref())?;
        let cfg = self.repo_config()?;
        if !cfg.added().0.iter().any(|(a, _)| *a == addr) {
            return Err(err(
                ErrorCode::NotFound,
                format!("{} is not in the list.", req.key),
            ));
        }
        match &token {
            Some(t) => self.repo_tokens.save(&req.key, t)?,
            None => self.repo_tokens.delete(&req.key)?,
        }
        let private = token.is_some();
        if private {
            self.owner_only_store(&req.key);
        }
        let set = repo::update_config(self.dirs(), |p| {
            for e in &mut p.repo {
                if RepoAddr::parse(&e.url).is_ok_and(|a| a == addr) {
                    e.private = private;
                }
            }
            Ok(())
        });
        if let Err(e) = set {
            if private && !cfg.is_private(&addr) {
                let _ = self.repo_tokens.delete(&req.key);
            }
            return Err(io(e));
        }
        self.log(
            LogLevel::Info,
            None,
            None,
            &format!(
                "{}: access token {}",
                req.key,
                if private { "saved" } else { "deleted" }
            ),
        );
        self.patch_repos_view()
    }

    /// Test a listed repo's access with the token given, or with the saved one when none is
    /// given: two requests (the repository, its newest commit), nothing stored but a rate
    /// limit GitHub reports (so no other request is made before its reset).
    pub(super) fn test_repo_token(&self, req: RepoTokenRequest) -> CmdResult<String> {
        let addr = added_addr(&req.key)?;
        let cfg = self.repo_config()?;
        if !cfg.download {
            return Err(err(ErrorCode::NetworkOff, DOWNLOAD_OFF));
        }
        if !cfg.added().0.iter().any(|(a, _)| *a == addr) {
            return Err(err(
                ErrorCode::NotFound,
                format!("{} is not in the list.", req.key),
            ));
        }
        let now = fsutil::unix_now();
        if let Some(until) = repo::rate_limited_until(&self.repo_state()?, now) {
            return Err(repo_err(RepoError::RateLimited { reset: Some(until) }));
        }
        let transport = match token_arg(req.token.as_deref())? {
            Some(t) => self
                .cfg
                .source
                .private_patch_repo_transport(addr.clone(), t)
                .ok_or_else(|| {
                    err(
                        ErrorCode::NetworkOff,
                        "No network transport for patch repos.",
                    )
                })?,
            None if cfg.is_private(&addr) => self.transport(&addr, None)?,
            None => return Err(invalid("Paste the access token to test.")),
        };
        // The same identity check as a download: the name, and the id once one was stored.
        let known_id = self
            .repo_state()?
            .repos
            .get(&req.key)
            .and_then(|r| r.repo_id);
        let want = format!("{}/{}", addr.owner, addr.name);
        let asked = transport.repo(&addr).and_then(|info| {
            if info.full_name.to_ascii_lowercase() != want || known_id.is_some_and(|i| i != info.id)
            {
                return Err(RepoError::Refused(
                    "this is not the repository you added".into(),
                ));
            }
            transport.head_commit(&addr)
        });
        match asked {
            Ok(c) => Ok(format!(
                "GitHub let the token read {}: newest commit {} ({}).",
                req.key,
                repo::short_commit(&c.sha),
                if c.date.is_empty() {
                    "no date"
                } else {
                    c.date.as_str()
                }
            )),
            Err(e) => {
                if matches!(e, RepoError::RateLimited { .. }) {
                    repo::record_failure(self.dirs(), &req.key, now, &e).map_err(io)?;
                }
                Err(repo_err(e))
            }
        }
    }

    pub(super) fn copy_to_own(&self, req: PatchRef) -> CmdResult<PatchView> {
        let mut f = self.resolve(&req.target)?;
        self.register(&mut f)?;
        let ch = f.channel(&req.target.channel)?;
        let mut prof = self.get_profile(req.target.clone())?;
        let set = patch::load_patches(
            self.dirs(),
            patch::PatchSwitches {
                disabled: &prof.patches_disabled,
                enabled: &prof.patches_enabled,
            },
            ch.build.as_ref(),
        );
        let lp = set
            .patches
            .iter()
            .find(|p| p.qid == req.id)
            .ok_or_else(|| err(ErrorCode::NotFound, format!("no patch {}", req.id)))?;
        if !matches!(lp.origin, patch::PatchOrigin::Repo { .. }) {
            return Err(invalid(
                "Only patches from a repository are copied; this one can be edited or exported.",
            ));
        }
        let base = format!("user-{}", lp.file.id);
        let taken = |id: &str| {
            set.patches.iter().any(|p| p.qid == id)
                || patch::user_patch_path(self.dirs(), id).exists()
        };
        let id = std::iter::once(base.clone())
            .chain((2..).map(|n| format!("{base}-{n}")))
            .find(|id| !taken(id))
            .expect("an unused id");
        let mut file = lp.file.clone();
        file.id = id.clone();
        file.title = format!("{} (copy)", file.title);
        file.revision = 0;
        let text = toml::to_string(&file).map_err(internal)?;
        patch::parse_patch(&format!("{id}.patch.toml"), &text)
            .map_err(|e| internal(format!("the copy does not read back: {e}")))?;
        std::fs::create_dir_all(self.dirs().user_patches()).map_err(io)?;
        fsutil::write_atomic(&patch::user_patch_path(self.dirs(), &id), text.as_bytes())
            .map_err(io)?;
        // The repo patch goes off here only; elsewhere both are on and the copy wins by the
        // order.
        switch_patch(&mut prof, lp, false);
        self.save_profile(SaveProfileRequest {
            target: req.target.clone(),
            profile: prof,
        })?;
        self.log(
            LogLevel::Info,
            None,
            Some(&ch.name),
            &format!(
                "Copied {} to your own patch {id}; the repository's copy is off in {}",
                req.id, ch.name
            ),
        );
        self.patch_states(req.target)?
            .into_iter()
            .find(|v| v.id == id)
            .ok_or_else(|| internal("the copy was not loaded"))
    }

    /// At app start: records of previews the person never finished, and store folders no
    /// record names, are deleted, and a review is raised for a pinned file that reads only
    /// now (after an upgrade). Not on a timer.
    pub fn patch_repo_housekeeping(&self) {
        let dirs = self.dirs();
        if !dirs.patch_repos_json().exists() && !dirs.patch_repos_dir().exists() {
            return;
        }
        // An unreadable config.toml could make every added repo look unlisted: skip.
        let Ok(cfg) = self.repo_config() else {
            return;
        };
        let keys: Vec<String> = cfg.added().0.iter().map(|(a, _)| a.key()).collect();
        let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
        if let Err(e) = repo::prune_orphans(dirs, &keys) {
            self.log(
                LogLevel::Warn,
                None,
                None,
                &format!("Patch repositories: {e}"),
            );
        }
        match repo::raise_held_reviews(dirs) {
            Ok(raised) => {
                for k in raised {
                    self.log(
                        LogLevel::Info,
                        None,
                        None,
                        &format!("{k}: files this app can read now are waiting for your review"),
                    );
                }
            }
            Err(e) => self.log(
                LogLevel::Warn,
                None,
                None,
                &format!("Patch repositories: {e}"),
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn token(c: &str) -> RepoToken {
        RepoToken::parse(&format!("github_pat_{}", c.repeat(24))).unwrap()
    }

    /// Review fix (3): a waiting token belongs to its own Fetch and the commit it showed.
    #[test]
    fn a_waiting_token_belongs_to_its_fetch_and_commit() {
        let t = RepoTokens::new(Arc::new(crate::tokens::MemoryStore::default()));
        let (a, b) = (token("a"), token("b"));
        let first = t.wait("o/r", Some(a));
        let second = t.wait("o/r", Some(b.clone()));
        // The first Fetch fails after the second began: the second's token stays.
        t.fetch_failed("o/r", first);
        t.fetched("o/r", second, &"1".repeat(40));
        assert_eq!(t.take("o/r", &"1".repeat(40)), Some(Some(b.clone())));
        // Add of another commit than the one its Fetch showed: not this token.
        let n = t.wait("o/r", Some(b));
        t.fetched("o/r", n, &"1".repeat(40));
        assert_eq!(t.take("o/r", &"2".repeat(40)), Some(None));
        // The first Fetch's result arriving late changes nothing either.
        let n = t.wait("o/r", Some(token("c")));
        t.fetched("o/r", first, &"3".repeat(40));
        t.fetched("o/r", n, &"4".repeat(40));
        assert!(matches!(t.take("o/r", &"4".repeat(40)), Some(Some(_))));
    }
}
