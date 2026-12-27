//! The mock's patch repos (spec patch-repos): the official repo, published and pinned, with
//! two patches (one opt-in, one that replaces the built-in `syn-typo-cargo`), and one added
//! repo with a waiting update and a skipped file. The Add dialog, reviews, accept and remove
//! change this state, so the screens work without a backend. Nothing is downloaded; names,
//! commits and text are invented.

use super::types::*;
use starorg_core::source::patch_repo::{MAX_ADDED_REPOS, OFFICIAL_KEY, RepoAddr, RepoToken};

/// The official repo's heading (as the real backend has it).
pub const OFFICIAL_HEADING: &str = "Official StarOrg Codex patches";
/// The built-in patch the official repo's copy replaces.
pub const REPLACED: &str = "syn-typo-cargo";
/// The added repo the mock starts with.
pub const ADDED_KEY: &str = "someorg/synthetic-pack";
/// The time every mock check and pin reads.
const CHECKED: &str = "2026-11-14T21:30:05Z";

const OFFICIAL_PIN: &str = "1111111111111111111111111111111111111111";
const ADDED_PIN: &str = "2222222222222222222222222222222222222222";
const ADDED_CANDIDATE: &str = "3333333333333333333333333333333333333333";
/// The commit a Fetch in the Add dialog gives.
const PREVIEW_COMMIT: &str = "4444444444444444444444444444444444444444";

#[derive(Debug, Clone)]
pub(crate) struct MockRepo {
    pub view: PatchRepoView,
    /// The pinned patches (`enabled` = their default).
    pub patches: Vec<PatchView>,
    /// What accepting the waiting candidate brings.
    pub next: Option<(RepoReview, Vec<PatchView>)>,
}

#[derive(Debug, Clone)]
pub(crate) struct RepoMock {
    pub repos: Vec<MockRepo>,
    /// Fetched in the Add dialog, not added yet; `true`: with an access token.
    pub previews: Vec<(RepoReview, Vec<PatchView>, bool)>,
}

fn pin(commit: &str, date: &str) -> RepoPinView {
    RepoPinView {
        commit: commit.into(),
        date: date.into(),
    }
}

fn option(id: &str, title: &str, d: &str, default: bool) -> PatchOptionView {
    PatchOptionView {
        id: id.into(),
        title: title.into(),
        description: d.into(),
        default,
        enabled: default,
    }
}

fn repo_patch(repo: &str, id: &str, title: &str, d: &str, default_on: bool) -> PatchView {
    PatchView {
        id: format!("{repo}/{id}"),
        title: title.into(),
        description: d.into(),
        keys: 1,
        origin: PatchOrigin::Repo,
        state: PatchState::Applies,
        enabled: default_on,
        repo: Some(repo.into()),
        replaces_builtin: false,
        default_on,
        overridden_by: Vec::new(),
        options: Vec::new(),
    }
}

fn change(field: &str, old: Option<&str>, new: Option<&str>) -> RepoFieldChange {
    RepoFieldChange {
        field: field.into(),
        old: old.map(str::to_string),
        new: new.map(str::to_string),
    }
}

/// Every field of a new one-entry `set` patch, as a first review lists it.
fn new_entry(key: &str, value: &str, guard: &str) -> RepoEntryDiff {
    RepoEntryDiff {
        entry: "loc:0".into(),
        key: key.into(),
        op: "set".into(),
        fields: vec![
            change("key", None, Some(key)),
            change("op", None, Some("set")),
            change("value", None, Some(value)),
            change("expect_sha256", None, Some(guard)),
        ],
    }
}

fn repo_view(key: &str, heading: &str, url: &str, enabled: bool) -> PatchRepoView {
    PatchRepoView {
        key: key.into(),
        official: key == OFFICIAL_KEY,
        heading: heading.into(),
        url: url.into(),
        declared_name: None,
        description: String::new(),
        enabled,
        private: false,
        published: true,
        pin: None,
        candidate: None,
        checked_at: Some(CHECKED.into()),
        error: None,
        load_error: None,
        skipped: Vec::new(),
        patches: 0,
        config_error: None,
    }
}

fn added_update() -> (RepoReview, Vec<PatchView>) {
    let review = RepoReview {
        key: ADDED_KEY.into(),
        url: format!("https://github.com/{ADDED_KEY}"),
        commit: ADDED_CANDIDATE.into(),
        date: "2026-11-13T09:00:00Z".into(),
        declared_name: Some("Synthetic label pack".into()),
        description: "Shorter labels for synthetic components.".into(),
        diff: RepoDiffView {
            changed: 1,
            new: 1,
            removed: 0,
            patches: vec![
                RepoPatchDiff {
                    id: "syn-short-labels".into(),
                    title: "Short component labels".into(),
                    kind: RepoDiffKind::Changed,
                    builds: "game 4.10.0 and later".into(),
                    default_on: false,
                    fields: Vec::new(),
                    entries: vec![RepoEntryDiff {
                        entry: "loc:0".into(),
                        key: "item_NameSYN_Cooler_S2_00001".into(),
                        op: "set".into(),
                        fields: vec![
                            change("value", Some("Cooler S2"), Some("Cooler 2")),
                            change("expect_sha256", Some(&"a".repeat(64)), None),
                        ],
                    }],
                },
                RepoPatchDiff {
                    id: "syn-short-ships".into(),
                    title: "Short ship labels".into(),
                    kind: RepoDiffKind::New,
                    builds: "any build".into(),
                    default_on: true,
                    fields: vec![
                        change("title", None, Some("Short ship labels")),
                        change("builds", None, Some("any build")),
                    ],
                    entries: vec![new_entry(
                        "vehicle_NameSYN_Ship_00000",
                        "Ship 0",
                        &"b".repeat(64),
                    )],
                },
            ],
            defaults: vec![RepoDefaultChange {
                id: "syn-short-labels".into(),
                on: false,
            }],
            unreadable: vec![PatchFileIssue {
                name: "broken.patch.toml".into(),
                error: "patches from a repository may change text only".into(),
            }],
        },
    };
    let patches = vec![
        repo_patch(
            ADDED_KEY,
            "syn-short-labels",
            "Short component labels",
            "Drops the size word from synthetic cooler names.",
            false,
        ),
        repo_patch(
            ADDED_KEY,
            "syn-short-ships",
            "Short ship labels",
            "Short names for synthetic ships.",
            true,
        ),
    ];
    (review, patches)
}

impl Default for RepoMock {
    fn default() -> Self {
        let mut official = repo_view(
            OFFICIAL_KEY,
            OFFICIAL_HEADING,
            "https://github.com/voidput/starorg-codex-patches",
            true,
        );
        official.description = "Text fixes between app releases.".into();
        official.pin = Some(pin(OFFICIAL_PIN, "2026-11-12T10:00:00Z"));
        official.patches = 2;
        let mut added = repo_view(
            ADDED_KEY,
            ADDED_KEY,
            &format!("https://github.com/{ADDED_KEY}"),
            true,
        );
        added.declared_name = Some("Synthetic label pack".into());
        added.description = "Shorter labels for synthetic components.".into();
        added.pin = Some(pin(ADDED_PIN, "2026-11-05T09:00:00Z"));
        added.candidate = Some(pin(ADDED_CANDIDATE, "2026-11-13T09:00:00Z"));
        added.skipped = vec![PatchFileIssue {
            name: "broken.patch.toml".into(),
            error: "patches from a repository may change text only".into(),
        }];
        added.patches = 1;
        Self {
            repos: vec![
                MockRepo {
                    view: official,
                    patches: vec![PatchView {
                        // Two options (schema 2): each its own switch inside the patch.
                        options: vec![
                            option(
                                "short",
                                "Short names",
                                "Synthetic ores get a three-letter name.",
                                true,
                            ),
                            option(
                                "mark",
                                "Mark the pure ore",
                                "The pure ore gets !! around its name.",
                                false,
                            ),
                        ],
                        ..repo_patch(
                            OFFICIAL_KEY,
                            "syn-pure-ore",
                            "Pure ore names",
                            "Drops the word \"Raw\" from synthetic ore names (taste, off by default).",
                            false,
                        )
                    }],
                    next: None,
                },
                MockRepo {
                    view: added,
                    patches: vec![repo_patch(
                        ADDED_KEY,
                        "syn-short-labels",
                        "Short component labels",
                        "Drops the size word from synthetic cooler names.",
                        true,
                    )],
                    next: Some(added_update()),
                },
            ],
            previews: Vec::new(),
        }
    }
}

fn not_found(m: String) -> AppError {
    AppError::new(ErrorCode::NotFound, m)
}

fn invalid(m: impl Into<String>) -> AppError {
    AppError::new(ErrorCode::Invalid, m)
}

/// Whether a token was given, with the real backend's check of its shape.
fn given_token(token: Option<&str>) -> CmdResult<bool> {
    match token.filter(|t| !t.trim().is_empty()) {
        None => Ok(false),
        Some(t) => RepoToken::parse(t).map(|_| true).map_err(invalid),
    }
}

impl RepoMock {
    pub fn view(&self, download: bool) -> PatchReposView {
        PatchReposView {
            download,
            repos: self.repos.iter().map(|r| r.view.clone()).collect(),
            rate_limited_until: None,
        }
    }

    fn get(&mut self, key: &str) -> CmdResult<&mut MockRepo> {
        self.repos
            .iter_mut()
            .find(|r| r.view.key == key)
            .ok_or_else(|| not_found(format!("{key} is not in the list.")))
    }

    /// Whether the official copy of [`REPLACED`] is in use (its repo is on).
    pub fn replaces(&self) -> bool {
        self.repos
            .iter()
            .any(|r| r.view.official && r.view.enabled && r.view.pin.is_some())
    }

    /// The pinned patches of every repo that is on, with this profile's switches.
    pub fn patches(&self, p: &Profile) -> Vec<PatchView> {
        self.repos
            .iter()
            .filter(|r| r.view.enabled && r.view.pin.is_some())
            .flat_map(|r| r.patches.iter().cloned())
            .map(|mut v| {
                let has = |l: &[String]| l.contains(&v.id);
                v.enabled = !has(&p.patches_disabled) && (has(&p.patches_enabled) || v.default_on);
                if !v.enabled {
                    v.state = PatchState::Disabled;
                }
                let qid = v.id.clone();
                for o in &mut v.options {
                    let q = starorg_core::patch::option_qid(&qid, &o.id);
                    o.enabled = !p.patches_disabled.contains(&q)
                        && (p.patches_enabled.contains(&q) || o.default);
                }
                v
            })
            .collect()
    }

    pub fn set_enabled(&mut self, key: &str, on: bool) -> CmdResult<()> {
        let r = self.get(key)?;
        if on && r.view.pin.is_none() {
            return Err(invalid("Review it first: it has no reviewed content yet."));
        }
        r.view.enabled = on;
        Ok(())
    }

    /// Check now and the automatic checks: nothing new in the mock, the time moves on.
    pub fn check(&mut self, key: Option<&str>) {
        for r in &mut self.repos {
            if r.view.enabled && key.is_none_or(|k| k == r.view.key) {
                r.view.checked_at = Some(CHECKED.into());
                r.view.error = None;
            }
        }
    }

    /// Saves nothing: the mock only keeps whether there is a token.
    pub fn set_token(&mut self, key: &str, token: Option<&str>) -> CmdResult<()> {
        if key == OFFICIAL_KEY {
            return Err(invalid("The official repository is public."));
        }
        let private = given_token(token)?;
        self.get(key)?.view.private = private;
        Ok(())
    }

    /// What Test answers: the token's shape is checked, nothing is asked or kept.
    pub fn test_token(&self, key: &str, token: Option<&str>) -> CmdResult<String> {
        if key == OFFICIAL_KEY {
            return Err(invalid("The official repository is public."));
        }
        let r = self
            .repos
            .iter()
            .find(|r| r.view.key == key)
            .ok_or_else(|| {
                AppError::new(ErrorCode::NotFound, format!("{key} is not in the list."))
            })?;
        if !given_token(token)? && !r.view.private {
            return Err(invalid("Paste the access token to test."));
        }
        Ok(format!(
            "GitHub let the token read {key}: newest commit 1a2b3c4 (2026-11-14)."
        ))
    }

    pub fn preview(&mut self, url: &str, token: Option<&str>) -> CmdResult<RepoReview> {
        let private = given_token(token)?;
        let addr = RepoAddr::parse(url.trim()).map_err(invalid)?;
        if addr.is_official() {
            return Err(invalid("It is already there as the official repository."));
        }
        let key = addr.key();
        if self.repos.iter().any(|r| r.view.key == key) {
            return Err(invalid(format!("{key} is already in the list.")));
        }
        if self.repos.len() > MAX_ADDED_REPOS {
            return Err(invalid(format!(
                "At most {MAX_ADDED_REPOS} repositories can be added."
            )));
        }
        let review = RepoReview {
            key: key.clone(),
            url: addr.url(),
            commit: PREVIEW_COMMIT.into(),
            date: "2026-11-14T08:00:00Z".into(),
            declared_name: Some("Synthetic org names".into()),
            description: "Org-specific labels (synthetic).".into(),
            diff: RepoDiffView {
                changed: 0,
                new: 1,
                removed: 0,
                patches: vec![RepoPatchDiff {
                    id: "syn-org-labels".into(),
                    title: "Org labels".into(),
                    kind: RepoDiffKind::New,
                    builds: "any build".into(),
                    default_on: true,
                    fields: vec![
                        change("title", None, Some("Org labels")),
                        change("builds", None, Some("any build")),
                    ],
                    entries: vec![new_entry("ui_SYN_Label_00007", "Org sign", &"c".repeat(64))],
                }],
                defaults: Vec::new(),
                unreadable: Vec::new(),
            },
        };
        let patches = vec![repo_patch(
            &key,
            "syn-org-labels",
            "Org labels",
            "Org-specific labels (synthetic).",
            true,
        )];
        self.previews.retain(|(r, ..)| r.key != key);
        self.previews.push((review.clone(), patches, private));
        Ok(review)
    }

    pub fn cancel(&mut self, key: &str) {
        self.previews.retain(|(r, ..)| r.key != key);
        if let Ok(r) = self.get(key) {
            r.next = None;
            r.view.candidate = None;
        }
    }

    pub fn add(&mut self, key: &str, commit: &str) -> CmdResult<()> {
        let i = self
            .previews
            .iter()
            .position(|(r, ..)| r.key == key && r.commit == commit)
            .ok_or_else(|| {
                AppError::new(
                    ErrorCode::Stale,
                    "The repository changed since you looked at it.",
                )
            })?;
        let (review, patches, private) = self.previews.remove(i);
        let mut view = repo_view(key, key, &review.url, false);
        view.declared_name = review.declared_name.clone();
        view.description = review.description.clone();
        view.pin = Some(pin(&review.commit, &review.date));
        view.patches = patches.len() as u32;
        view.private = private;
        self.repos.push(MockRepo {
            view,
            patches,
            next: None,
        });
        Ok(())
    }

    pub fn review(&self, key: &str) -> CmdResult<RepoReview> {
        if key == OFFICIAL_KEY {
            return Err(invalid(
                "The official repository is always there; it can only be switched off.",
            ));
        }
        self.repos
            .iter()
            .find(|r| r.view.key == key)
            .and_then(|r| r.next.as_ref())
            .map(|(r, _)| r.clone())
            .ok_or_else(|| not_found(format!("No update of {key} is waiting.")))
    }

    pub fn accept(&mut self, key: &str, commit: &str) -> CmdResult<()> {
        let r = self.get(key)?;
        match r.next.take() {
            Some((review, patches)) if review.commit == commit => {
                r.view.pin = Some(pin(&review.commit, &review.date));
                r.view.candidate = None;
                r.view.skipped = review.diff.unreadable.clone();
                r.view.patches = patches.len() as u32;
                r.patches = patches;
                Ok(())
            }
            other => {
                r.next = other;
                Err(AppError::new(
                    ErrorCode::Stale,
                    "The update changed since you looked at it.",
                ))
            }
        }
    }

    pub fn remove(&mut self, key: &str) -> CmdResult<()> {
        if key == OFFICIAL_KEY {
            return Err(invalid(
                "the official repository cannot be removed; switch it off instead",
            ));
        }
        self.get(key)?;
        self.repos.retain(|r| r.view.key != key);
        Ok(())
    }

    /// The repo patch `qid`, as listed now.
    pub fn find(&self, qid: &str) -> Option<PatchView> {
        self.repos
            .iter()
            .flat_map(|r| r.patches.iter())
            .find(|p| p.id == qid)
            .cloned()
    }
}

/// The real backend's switch rule on a contract profile: `disabled` wins, an opt-in patch
/// needs `enabled`, and switching off lists in `disabled` only what would be on otherwise.
pub fn switch(p: &mut Profile, qid: &str, default_on: bool, on: bool) {
    p.patches_enabled.retain(|x| x != qid);
    p.patches_disabled.retain(|x| x != qid);
    if on && !default_on {
        p.patches_enabled.push(qid.into());
    } else if !on && default_on {
        p.patches_disabled.push(qid.into());
    }
}
