//! Read-only views for the real backend: Strings queries, previews, patch views, doctor and
//! redacted diagnostics.

use super::RealBackend;
use super::convert::{kebab, path_text};
use super::table::Table;
use crate::contract::types::*;
use starorg_core::apply::{self, Target};
use starorg_core::backup;
use starorg_core::blueprints;
use starorg_core::fsutil;
use starorg_core::patch::{self, LoadedPatch};
use starorg_core::paths::resolve_ci;
use starorg_core::state::INTENT_JSON;
use starorg_core::usercfg;

// ---------------------------------------------------------------------------------------
// Strings
// ---------------------------------------------------------------------------------------

/// The key the `quest-items` patch preview shows (the Decryption Key's description).
const QUEST_PATCH_SAMPLE: &str = "Kaboos_DecryptioKeycard1_desc";

/// Preview label and the line that shows it, per kind of item fact.
const FACT_SAMPLES: [(&str, &str); 4] = [
    ("Paint", "\\nFits: "),
    ("Commodity (law)", "\\nIllegal in: "),
    ("Food, drink or medicine", "\\nRestores: "),
    ("Armour or clothing", "\\nStorage: "),
];

/// The row's result has a WHERE TO GET block (Normal, Detailed) or `Get:` line (Short)
/// its stock text did not.
fn has_obtain(r: &StringRow) -> bool {
    let header = starorg_core::enhance::obtain::HEADER;
    let new = |m: &str| r.result.contains(m) && !r.original.contains(m);
    new(header) || new("Get:")
}

/// A name key (`item_NameX`, `vehicle_NameX_short`), where name tags and ship names land.
fn is_name(key: &str) -> bool {
    let k = starorg_core::ini::strip_flag_suffix(key).to_ascii_lowercase();
    k.contains("_name") && !k.contains("_desc")
}

/// A few changed rows per category (at most two: a description and a name), as the in-game
/// preview shows them; the UI shows those of the open section.
pub fn preview(t: &Table) -> Vec<PreviewItem> {
    preview_rows(&t.rows)
}

fn preview_rows(rows: &[StringRow]) -> Vec<PreviewItem> {
    // Category, description label, name label (Name tags and ship names).
    const WANT: &[(&str, &str, Option<&str>)] = &[
        ("ships", "Ship description", Some("Ship name")),
        ("components", "Ship component", Some("Component name")),
        ("ship-weapons", "Ship weapon", Some("Ship weapon name")),
        ("fps-weapons", "Personal weapon", None),
        ("missiles", "Missile", Some("Missile name")),
        ("missions", "Contract", None),
    ];
    let item = |r: &StringRow, label: &str, cat: &str| PreviewItem {
        key: r.key.clone(),
        label: label.into(),
        category: cat.into(),
        original: r.original.clone(),
        result: r.result.clone(),
    };
    let changed = |r: &&StringRow| r.source != StringSource::Unmodified;
    let mut out = Vec::new();
    for (cat, label, name) in WANT {
        let first = |want_name: bool| {
            rows.iter()
                .filter(changed)
                .find(|r| r.category == *cat && is_name(&r.key) == want_name)
        };
        // Contracts: any changed row (titles are names too); the rest a description first.
        let desc = if name.is_some() || *cat == "fps-weapons" {
            first(false)
        } else {
            rows.iter().filter(changed).find(|r| r.category == *cat)
        };
        if let Some(r) = desc {
            out.push(item(r, label, cat));
        }
        if let Some(n) = name
            && let Some(r) = first(true)
        {
            out.push(item(r, n, cat));
        }
    }
    // A contract with a blueprint list, so the marker colours show; one with an
    // `[Owned]` line first.
    let lists = || {
        rows.iter()
            .filter(changed)
            .filter(|r| r.category == "missions" && r.result.contains("BLUEPRINTS"))
    };
    if let Some(r) = lists()
        .find(|r| r.result.contains("[Owned]"))
        .or_else(|| lists().next())
        && !out.iter().any(|x| x.key == r.key)
    {
        out.push(item(r, "Contract description", "missions"));
    }
    // Quest items: an automatic `Used in:` hint and the hand-written mission hint of the
    // `quest-items` patch (the Decryption Key; addendum §13).
    if let Some(r) = rows.iter().filter(changed).find(|r| {
        r.category == "items" && r.source == StringSource::Enhanced && r.result.contains("Used in:")
    }) {
        out.push(item(r, "Quest item", "quest-hints"));
    }
    if let Some(r) = rows.iter().filter(changed).find(|r| {
        r.source == StringSource::Patched
            && starorg_core::ini::strip_flag_suffix(&r.key).eq_ignore_ascii_case(QUEST_PATCH_SAMPLE)
    }) {
        out.push(item(r, "Quest item (mission hint)", "quest-hints"));
    }
    // Where to get (spec obtain-hints): a personal weapon whose WHERE TO GET block follows
    // its stats, then an ore or commodity (its block owns the key: category `items`).
    let obtain = |r: &&StringRow| r.source == StringSource::Enhanced && has_obtain(r);
    for (cat, label, extra) in [
        ("fps-weapons", "Weapon (where to get)", None),
        ("items", "Ore (where to get)", Some("Mined")),
    ] {
        let pick = |strict: bool| {
            rows.iter().filter(changed).filter(obtain).find(|r| {
                r.category == cat
                    && extra.is_none_or(|x| !strict || r.result.contains(x))
                    && !out.iter().any(|x: &PreviewItem| x.key == r.key)
            })
        };
        // No mined ore in the cached data (commodities not extracted yet): any item, named as such.
        if let Some(r) = pick(true) {
            out.push(item(r, label, "obtain-hints"));
        } else if let Some(r) = pick(false) {
            let label = if extra.is_some() {
                "Item (where to get)"
            } else {
                label
            };
            out.push(item(r, label, "obtain-hints"));
        }
    }
    // Item facts (spec item-text-data): one example per kind that is on.
    for (label, marker) in FACT_SAMPLES {
        if let Some(r) = rows.iter().filter(changed).find(|r| {
            let new = r.result.contains(marker) && !r.original.contains(marker);
            new && r.source == StringSource::Enhanced && !out.iter().any(|x| x.key == r.key)
        }) {
            out.push(item(r, label, "item-facts"));
        }
    }
    // Missing names (spec missing-names): a key stock lacks, shown as the game showed it.
    if let Some(r) = rows
        .iter()
        .filter(changed)
        .find(|r| r.original.is_empty() && r.category == "items" && is_name(&r.key))
    {
        out.push(PreviewItem {
            key: r.key.clone(),
            label: "Item name (missing in stock)".into(),
            category: "missing-names".into(),
            original: format!("@{}", r.key),
            result: r.result.clone(),
        });
    }
    let test = starorg_core::enhance::profile::COLOUR_TEST_KEY;
    if let Some(r) = rows
        .iter()
        .filter(changed)
        .find(|r| starorg_core::ini::strip_flag_suffix(&r.key).eq_ignore_ascii_case(test))
    {
        out.push(item(r, "Colour test", "ui"));
    }
    out
}

// ---------------------------------------------------------------------------------------
// Patches
// ---------------------------------------------------------------------------------------

fn state_of(p: &LoadedPatch, t: Option<&Table>) -> PatchState {
    if !p.enabled {
        return PatchState::Disabled;
    }
    t.and_then(|t| t.summary.iter().find(|s| s.id == p.qid))
        .map(|s| super::convert::patch_state(&s.state))
        .unwrap_or(PatchState::NoData)
}

pub fn patch_view(p: &LoadedPatch, t: Option<&Table>) -> PatchView {
    let (origin, repo) = match &p.origin {
        patch::PatchOrigin::Builtin => (PatchOrigin::BuiltIn, None),
        patch::PatchOrigin::User { .. } => (PatchOrigin::User, None),
        patch::PatchOrigin::Repo { key, .. } => (PatchOrigin::Repo, Some(key.clone())),
    };
    PatchView {
        id: p.qid.clone(),
        title: p.file.title.clone(),
        description: p.file.description.clone(),
        keys: (p.file.loc.len() + p.file.data.len()) as u32,
        origin,
        state: state_of(p, t),
        enabled: p.enabled,
        repo,
        replaces_builtin: p.replaces_builtin,
        default_on: p.default_on,
        overridden_by: t
            .filter(|_| p.enabled)
            .and_then(|t| t.overridden_by.get(&p.qid))
            .cloned()
            .unwrap_or_default(),
        options: p
            .file
            .options
            .iter()
            .map(|o| PatchOptionView {
                id: o.id.clone(),
                title: o.title.clone(),
                description: o.description.clone(),
                default: o.default,
                enabled: p.option_on(&o.id),
            })
            .collect(),
    }
}

fn range(b: &patch::Builds) -> Option<String> {
    let v = match (b.game_min.as_str(), b.game_max.as_str()) {
        ("", "") => None,
        (lo, "") => Some(format!("{lo} and later")),
        ("", hi) => Some(format!("up to {hi}")),
        (lo, hi) => Some(format!("{lo} - {hi}")),
    };
    let c = match (b.change_min, b.change_max) {
        (0, 0) => None,
        (lo, 0) => Some(format!("change {lo} and later")),
        (0, hi) => Some(format!("up to change {hi}")),
        (lo, hi) => Some(format!("changes {lo} - {hi}")),
    };
    match (v, c) {
        (None, None) => None,
        (Some(v), None) => Some(v),
        (None, Some(c)) => Some(c),
        (Some(v), Some(c)) => Some(format!("{v}, {c}")),
    }
}

fn reason(s: PatchState) -> &'static str {
    match s {
        PatchState::Applies => "The stock text of this build still needs it, so the patch applies.",
        PatchState::NotNeeded => "This build already has the fix; the patch changes nothing.",
        PatchState::Retired => "Every entry is already fixed in this build; the patch is retired.",
        PatchState::TargetChanged => {
            "The stock text changed since the patch was written; it was left out."
        }
        PatchState::NothingToAdd => "There is nothing to add for this build.",
        PatchState::Missing => "A key or record the patch needs is not in this build.",
        PatchState::OutOfRange => "This build is outside the range the patch is written for.",
        PatchState::Conflict => "Another layer writes the same key; the patch was left out.",
        PatchState::Overridden => {
            "A patch later in the order (your own, or a repository listed after this one) writes the same key and is used instead."
        }
        PatchState::Disabled => "Switched off in this channel's profile.",
        PatchState::Checking => "Checking this build...",
        PatchState::NoData => {
            "Game data of this build has not been read yet; apply (or Preview changes) shows the outcome."
        }
    }
}

pub fn patch_detail(p: &LoadedPatch, t: Option<&Table>) -> PatchDetail {
    let view = patch_view(p, t);
    let examples = p
        .file
        .loc
        .iter()
        .filter_map(|l| {
            let t = t?;
            let (_, r) = t.row(&l.key)?;
            // A key the patch adds: the game showed the raw key before.
            let added = l.op == patch::LocOp::Add && r.original.is_empty();
            Some(PatchExample {
                key: r.key.clone(),
                before: if added {
                    format!("@{}", r.key)
                } else {
                    r.original.clone()
                },
                after: r.result.clone(),
            })
        })
        .take(10)
        .collect();
    PatchDetail {
        kind: if p.file.loc.is_empty() { "data" } else { "loc" }.into(),
        range: range(&p.file.builds),
        reason: match view.overridden_by.as_slice() {
            [] => reason(view.state).into(),
            by => format!(
                "{} writes the same key and comes later in the order, so it is used instead.",
                by.join(", ")
            ),
        },
        patch: view,
        examples,
    }
}

/// "Add patch": a one-entry loc patch (spec 4.5).
pub fn patch_toml(id: &str, req: &NewPatch) -> String {
    let op = match req.op {
        LocOp::Set => "set",
        LocOp::Append => "append",
        LocOp::Prepend => "prepend",
        LocOp::Replace => "replace",
    };
    let q = |s: &str| toml::Value::String(s.to_string()).to_string();
    let mut t = format!(
        "schema = 1\nid = {}\ntitle = {}\ndescription = {}\n\n[[loc]]\nkey = {}\nop = {}\n",
        q(id),
        q(req.title.trim()),
        q(req.description.trim()),
        q(req.key.trim()),
        q(op)
    );
    if let Some(f) = &req.find {
        t.push_str(&format!("find = {}\n", q(f)));
    }
    t.push_str(&format!("value = {}\n", q(&req.value)));
    t
}

// ---------------------------------------------------------------------------------------
// Doctor and diagnostics
// ---------------------------------------------------------------------------------------

fn chk(level: CheckLevel, label: impl Into<String>, detail: Option<String>) -> DoctorCheck {
    DoctorCheck {
        level,
        label: label.into(),
        detail,
    }
}

/// The doctor's "App folders" line, and a warning when `STARORG_CACHE_DIR` is set but ignored
/// (never silently: the user would believe the caches are kept apart).
fn folder_checks(
    dirs: &starorg_core::appdirs::AppDirs,
    over: &starorg_core::appdirs::CacheOverride,
) -> Vec<DoctorCheck> {
    let mut v = vec![chk(
        CheckLevel::Info,
        "App folders",
        Some(format!(
            "config {}, data {}, cache {}{}",
            dirs.config.display(),
            dirs.data.display(),
            dirs.cache.display(),
            if over.used() == Some(dirs.cache.as_path()) {
                format!(" (set by {})", starorg_core::appdirs::CACHE_ENV)
            } else {
                String::new()
            }
        )),
    )];
    if let Some(w) = over.warning() {
        v.push(chk(
            CheckLevel::Warn,
            "Cache folder setting ignored",
            Some(w),
        ));
    }
    v
}

/// What `starorg-codex doctor` checks, as sections. Counts only for personal data.
pub fn doctor(b: &RealBackend) -> DoctorReport {
    let dirs = b.dirs();
    let mut app = folder_checks(dirs, &starorg_core::appdirs::cache_override());
    if fsutil::is_elevated() {
        app.push(chk(
            CheckLevel::Error,
            "Running as root or elevated: apply refuses to run",
            None,
        ));
    }
    let found = b.installs();
    let mut installs = Vec::new();
    let mut paths = Vec::new();
    let mut tools = Vec::new();
    if found.is_empty() {
        installs.push(chk(
            CheckLevel::Warn,
            "No Star Citizen install found",
            Some("Choose the folder in the setup wizard.".into()),
        ));
    }
    for f in &found {
        installs.push(chk(
            CheckLevel::Ok,
            format!("Install found by {}", f.label),
            Some(path_text(&f.install.root)),
        ));
        for ch in &f.install.channels {
            let t = Target::new(&f.install, f.id.clone(), ch);
            let s = b.summary(f, ch);
            let state = match &s.status {
                ApplyState::Applied => "applied".to_string(),
                ApplyState::Stale { reasons } => format!("stale ({})", reasons.join(", ")),
                ApplyState::ChangedByAnotherTool { tool } => {
                    format!("changed by {}", tool.as_deref().unwrap_or("another tool"))
                }
                ApplyState::NotApplied => "not applied".into(),
            };
            installs.push(chk(
                if s.build_error.is_some() {
                    CheckLevel::Warn
                } else {
                    CheckLevel::Info
                },
                format!(
                    "{}: {}, {}",
                    ch.name,
                    if s.set_up { "set up" } else { "not set up" },
                    state
                ),
                s.build_error.clone().or_else(|| s.build.version.clone()),
            ));
            if let Ok(ini) = apply::locate_ini(&ch.dir) {
                let dir = ini.real.parent().map(|p| p.to_path_buf());
                let mut d = dir.clone();
                while let Some(x) = d.clone() {
                    if x.is_dir() {
                        break;
                    }
                    d = x.parent().map(|p| p.to_path_buf());
                }
                let writable = d
                    .as_deref()
                    .and_then(|d| std::fs::metadata(d).ok())
                    .is_some_and(|m| !m.permissions().readonly());
                paths.push(chk(
                    if writable {
                        CheckLevel::Ok
                    } else {
                        CheckLevel::Error
                    },
                    format!(
                        "{}/Data/Localization/english is {}",
                        ch.name,
                        if writable { "writable" } else { "not writable" }
                    ),
                    ini.is_link
                        .then(|| format!("global.ini -> {}", ini.real.display())),
                ));
            }
            if let Ok(c) = usercfg::locate(&ch.dir)
                && c.is_link
            {
                paths.push(chk(
                    CheckLevel::Info,
                    format!("{}/USER.cfg is a link", ch.name),
                    Some(format!("-> {}", c.real.display())),
                ));
            }
            if let Some(tool) = &s.foreign_tool {
                tools.push(chk(
                    CheckLevel::Warn,
                    format!("{}: loose global.ini written by {tool}", ch.name),
                    None,
                ));
            }
            if matches!(resolve_ci(&ch.dir, &[".starstrings_version"]), Ok(r) if r.exists()) {
                tools.push(chk(
                    CheckLevel::Warn,
                    format!("{}: .starstrings_version file", ch.name),
                    None,
                ));
            }
            if let Ok(r) = resolve_ci(&ch.dir, &["Data", "languages.ini"])
                && r.exists()
                && std::fs::metadata(&r.path).is_ok_and(|m| m.len() == 0)
            {
                tools.push(chk(
                    CheckLevel::Warn,
                    format!("{}: empty Data/languages.ini", ch.name),
                    Some("Use the launcher's Verify files to restore it.".into()),
                ));
            }
            if f.id.is_some() && t.data_dir(dirs).join(INTENT_JSON).exists() {
                installs.push(chk(
                    CheckLevel::Warn,
                    format!(
                        "{}: an interrupted apply is waiting to be finished",
                        ch.name
                    ),
                    None,
                ));
            }
            if f.id.is_some() {
                let data = t.data_dir(dirs);
                let n = backup::list(&data).len();
                let chars = blueprints::load_characters(&data)
                    .map(|c| c.characters.len())
                    .unwrap_or(0);
                installs.push(chk(
                    CheckLevel::Info,
                    format!("{}: {n} backups, {chars} characters", ch.name),
                    None,
                ));
            }
        }
    }
    let set = patch::load_patches(dirs, patch::PatchSwitches::default(), None);
    let mut patches = vec![chk(
        CheckLevel::Info,
        format!("{} patches loaded", set.patches.len()),
        None,
    )];
    for e in &set.errors {
        // A file for a newer app is not broken: said, not warned about.
        patches.push(chk(
            if e.newer_app {
                CheckLevel::Info
            } else {
                CheckLevel::Warn
            },
            format!("Patch {} skipped", e.name),
            Some(e.error.clone()),
        ));
    }
    let hooks = b.hooks_view();
    let mut hook_checks = vec![chk(
        CheckLevel::Info,
        if hooks.cli_on_path {
            "starorg-codex is on PATH"
        } else {
            "starorg-codex is not on PATH (the launch hooks call it)"
        },
        None,
    )];
    for s in &hooks.scripts {
        hook_checks.push(chk(
            match &s.status {
                HookState::Current => CheckLevel::Ok,
                // A block from before 0.3 may still run: a warning, with the way on.
                HookState::Broken { why } if why.as_str() == starorg_core::hooks::OLD_BLOCK => {
                    CheckLevel::Warn
                }
                HookState::Broken { .. } => CheckLevel::Error,
                HookState::Outdated => CheckLevel::Warn,
                _ => CheckLevel::Info,
            },
            format!("{}: {}", kebab(&s.kind), kebab_state(&s.status)),
            s.path.clone(),
        ));
    }
    DoctorReport {
        sections: vec![
            DoctorSection {
                title: "App".into(),
                checks: app,
            },
            DoctorSection {
                title: "Installs".into(),
                checks: installs,
            },
            DoctorSection {
                title: "Paths".into(),
                checks: paths,
            },
            DoctorSection {
                title: "Other tools".into(),
                checks: if tools.is_empty() {
                    vec![chk(CheckLevel::Ok, "No traces of other tools", None)]
                } else {
                    tools
                },
            },
            DoctorSection {
                title: "Patches".into(),
                checks: patches,
            },
            DoctorSection {
                title: "Launch hooks".into(),
                checks: hook_checks,
            },
        ],
    }
}

fn kebab_state(s: &HookState) -> String {
    match s {
        HookState::Absent => "not installed".into(),
        HookState::Current => "installed".into(),
        HookState::Outdated => "outdated".into(),
        HookState::Broken { why } if why.as_str() == starorg_core::hooks::OLD_BLOCK => {
            format!("old block ({why})")
        }
        HookState::Broken { why } => format!("broken ({why})"),
        HookState::Missing => "no script".into(),
    }
}

/// Personal values to replace, longest first: home folder, user name, character names,
/// geids of every channel (addendum §3), StarOrg account names and the handles live
/// telemetry's Game.log reader holds.
fn secrets(b: &RealBackend) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for var in ["HOME", "USERPROFILE"] {
        if let Some(h) = std::env::var_os(var).filter(|v| !v.is_empty()) {
            let h = h.to_string_lossy().into_owned();
            if h.len() > 1 {
                out.push((h, "~".into()));
            }
        }
    }
    for var in ["USER", "USERNAME", "LOGNAME"] {
        if let Ok(u) = std::env::var(var)
            && u.len() >= 3
        {
            out.push((u, "<user>".into()));
        }
    }
    for f in b.installs() {
        if f.id.is_none() {
            continue;
        }
        for ch in &f.install.channels {
            let data = b.data_dir(&f, ch);
            if let Ok(c) = blueprints::load_characters(&data) {
                for (geid, c) in c.characters {
                    out.push((geid, "<geid>".into()));
                    if c.name.len() >= 2 {
                        out.push((c.name, "<character>".into()));
                    }
                    if let Some(a) = c.account_id {
                        out.push((a, "<account>".into()));
                    }
                }
            }
        }
    }
    // StarOrg Tools account cards: the user name and the orgs (named in sync log lines).
    for acc in b.app_file().starorg.values() {
        if let Some(u) = acc.user.as_ref().filter(|u| u.len() >= 2) {
            out.push((u.clone(), "<starorg-user>".into()));
        }
        for g in &acc.guilds {
            out.push((g.id.clone(), "<org-id>".into()));
            if g.name.len() >= 2 {
                out.push((g.name.clone(), "<org>".into()));
            }
        }
    }
    // Live telemetry's People panel: every handle Game.log named this session, yours too
    // (memory only; never logged, but a line could still quote one).
    for h in b.telemetry.gamelog_handles() {
        if h.len() >= 2 {
            out.push((h, "<handle>".into()));
        }
    }
    out.sort_by(|a, b| (b.0.len(), &b.0).cmp(&(a.0.len(), &a.0)));
    out.dedup_by(|a, b| a.0 == b.0);
    out
}

pub fn redact(b: &RealBackend, text: &str) -> (String, u32) {
    let mut out = text.to_string();
    let mut n = 0u32;
    for (from, to) in secrets(b) {
        let c = out.matches(from.as_str()).count() as u32;
        if c > 0 {
            out = out.replace(from.as_str(), &to);
            n += c;
        }
    }
    (out, n)
}

/// The end of Activity as the report has it, newest first.
pub fn recent_log<'a>(log: impl DoubleEndedIterator<Item = &'a LogEntry>) -> String {
    let mut text = String::from("## Recent log\n");
    for e in log.rev().take(50) {
        let message = crate::pluginlink::for_report(&e.message);
        text.push_str(&format!("{} {} {message}\n", e.time, kebab(&e.level)));
    }
    text
}

pub fn diagnostics(b: &RealBackend) -> Diagnostics {
    let mut text = format!(
        "StarOrg Codex {} diagnostics ({})\n\n",
        b.ctx().app_version,
        std::env::consts::OS
    );
    for sec in doctor(b).sections {
        text.push_str(&format!("## {}\n", sec.title));
        for c in sec.checks {
            text.push_str(&format!("[{}] {}", kebab(&c.level), c.label));
            if let Some(d) = c.detail {
                text.push_str(&format!(" ({d})"));
            }
            text.push('\n');
        }
        text.push('\n');
    }
    text.push_str(&crate::plugins::diagnostics_section(
        b.plugins_runtime().host(),
    ));
    text.push_str(&crate::plugins::packages_section(
        b.plugins_runtime().host(),
        b.plugins_runtime().packages(),
    ));
    text.push_str(&crate::devices::diagnostics_section(b));
    // Content packs: ids, versions and kinds only (a pack's name or text could be anything).
    let packs = crate::contract::packs::PacksBackend::packs_store(b).diagnostics();
    text.push_str("## Content packs\n");
    if packs.is_empty() {
        text.push_str("none\n");
    }
    for l in packs {
        text.push_str(&l);
        text.push('\n');
    }
    text.push('\n');
    text.push_str(&recent_log(b.mem().log.iter()));
    let (text, redacted) = redact(b, &text);
    let stamp = fsutil::stamp(fsutil::unix_now());
    Diagnostics {
        file_name: format!("starorg-codex-diagnostics-{stamp}.txt"),
        text,
        redacted,
    }
}

#[cfg(test)]
mod tests {
    use super::preview_rows;
    use crate::contract::types::{StringRow, StringSource};

    fn row(key: &str, category: &str, original: &str, result: &str) -> StringRow {
        StringRow {
            key: key.into(),
            original: original.into(),
            result: result.into(),
            source: StringSource::Enhanced,
            category: category.into(),
            group: String::new(),
            group_label: String::new(),
            manufacturer: None,
            size: None,
            owner: None,
            owners: 0,
            other_owners: None,
        }
    }

    #[test]
    fn preview_has_a_weapon_and_an_ore_with_where_to_get() {
        let stats = "A rifle.\\n\\n--- STATS ---\\nDamage: 18";
        let rows = vec![
            row("item_DescA", "fps-weapons", "A rifle.", stats),
            row(
                "item_DescB",
                "fps-weapons",
                "B rifle.",
                &format!("{stats}\\n\\n<EM3>WHERE TO GET</EM3>\\n<EM4>Loot:</EM4> Locker"),
            ),
            row(
                "items_commodities_box_desc",
                "items",
                "A box.",
                "A box.\\n\\n<EM4>Get:</EM4> Loot (Rare)",
            ),
            row(
                "items_commodities_ore_desc",
                "items",
                "An ore.",
                "An ore.\\n\\nWHERE TO GET\\nMined: Lyria",
            ),
        ];
        let p = preview_rows(&rows);
        let got: Vec<(&str, &str)> = p
            .iter()
            .filter(|i| i.category == "obtain-hints")
            .map(|i| (i.key.as_str(), i.label.as_str()))
            .collect();
        assert_eq!(
            got,
            [
                ("item_DescB", "Weapon (where to get)"),
                ("items_commodities_ore_desc", "Ore (where to get)"),
            ]
        );
        // The plain personal-weapon sample stays the first fps row.
        assert!(super::is_name("item_NameA,P") && !super::is_name("item_DescA"));
        assert!(
            p.iter()
                .any(|i| i.key == "item_DescA" && i.category == "fps-weapons")
        );
        // No ore: any item with a block; stock text with the words is no block.
        let rows = vec![
            row("item_DescC", "items", "Get: it", "Get: it\\n\\nstats"),
            rows[2].clone(),
        ];
        let p = preview_rows(&rows);
        let keys: Vec<&str> = p
            .iter()
            .filter(|i| i.category == "obtain-hints")
            .map(|i| i.key.as_str())
            .collect();
        assert_eq!(keys, ["items_commodities_box_desc"]);
    }

    #[test]
    fn preview_shows_an_added_name_against_its_raw_key() {
        let rows = vec![
            row("item_NameStock", "items", "Stock", "Stock"),
            row("item_Name_suit_01_02", "items", "", "Pilot Suit"),
        ];
        let p = preview_rows(&rows);
        let got: Vec<(&str, &str, &str)> = p
            .iter()
            .filter(|i| i.category == "missing-names")
            .map(|i| (i.key.as_str(), i.original.as_str(), i.result.as_str()))
            .collect();
        assert_eq!(
            got,
            [(
                "item_Name_suit_01_02",
                "@item_Name_suit_01_02",
                "Pilot Suit"
            )]
        );
    }
}

#[cfg(test)]
mod name_tests {
    use super::preview_rows;
    use crate::contract::types::{StringRow, StringSource};

    fn row(key: &str, category: &str) -> StringRow {
        StringRow {
            key: key.into(),
            original: "a".into(),
            result: "b".into(),
            source: StringSource::Enhanced,
            category: category.into(),
            group: String::new(),
            group_label: String::new(),
            manufacturer: None,
            size: None,
            owner: None,
            owners: 0,
            other_owners: None,
        }
    }

    #[test]
    fn tagged_categories_get_a_description_and_a_name() {
        let rows = vec![
            row("item_NameCooler", "components"),
            row("item_DescCooler", "components"),
            row("item_NameGun", "ship-weapons"),
            row("vehicle_DescFighter", "ships"),
        ];
        let got: Vec<(String, String)> = preview_rows(&rows)
            .into_iter()
            .map(|i| (i.key, i.label))
            .collect();
        let want = [
            ("vehicle_DescFighter", "Ship description"),
            ("item_DescCooler", "Ship component"),
            ("item_NameCooler", "Component name"),
            ("item_NameGun", "Ship weapon name"),
        ];
        assert_eq!(got, want.map(|(k, l)| (k.to_string(), l.to_string())));
    }
}

#[cfg(test)]
mod cache_folder_tests {
    use super::folder_checks;
    use crate::contract::types::CheckLevel;
    use starorg_core::appdirs::{AppDirs, CacheOverride};

    #[test]
    fn the_doctor_says_where_the_cache_folder_comes_from() {
        let t = tempfile::tempdir().unwrap();
        let dirs = AppDirs::under(t.path());
        let unset = folder_checks(&dirs, &CacheOverride::Unset);
        assert_eq!(unset.len(), 1);
        assert!(!unset[0].detail.as_deref().unwrap().contains("set by"));
        let used = folder_checks(&dirs, &CacheOverride::Used(dirs.cache.clone()));
        assert_eq!(used.len(), 1);
        assert!(
            used[0]
                .detail
                .as_deref()
                .unwrap()
                .ends_with("(set by STARORG_CACHE_DIR)"),
            "{used:?}"
        );
        let ignored = folder_checks(
            &dirs,
            &CacheOverride::Ignored {
                value: "cache-test".into(),
                why: "not an absolute path".into(),
            },
        );
        assert_eq!(ignored.len(), 2);
        assert!(!ignored[0].detail.as_deref().unwrap().contains("set by"));
        assert_eq!(ignored[1].level, CheckLevel::Warn);
        assert!(
            ignored[1]
                .detail
                .as_deref()
                .unwrap()
                .contains("STARORG_CACHE_DIR is set but ignored"),
            "{ignored:?}"
        );
    }
}
