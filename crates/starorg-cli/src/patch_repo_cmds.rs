//! `patches repos [add|remove|enable|disable|accept]` and `patches check` (spec patch-repos,
//! Command line).
//!
//! - **No network.** The CLI links no HTTP client and never connects. `patches repos` shows
//!   what the app downloaded (`patch-repos.json` and the store); `add` only records the
//!   entry, switched off and without a pin, so the app shows the review before anything
//!   from that repository can apply.
//! - **Every change** goes through the core functions, which hold the patch-repos lock (the
//!   app takes the same one).
//! - **Remote text is untrusted.** Names, titles and values from a repository are printed
//!   quoted ([`q`]), and every message that can hold its text (errors of a check or of a
//!   file, entry names) with its control characters escaped ([`plain`]), so a repository
//!   cannot drive the terminal or forge lines in a CI log.
//! - **`patches check <dir>`** reads only the folder it is given, never the app folders, and
//!   applies the rules and limits of a download. The official repository's CI runs it.
//!   `--strings <file>` also runs every patch against that game text
//!   ([`crate::patch_text_check`]).

use crate::apply_cmds::ctx;
use crate::commands::{JSON_SCHEMA, fail};
use crate::{GlobalOpts, PatchesCmd, ReposCmd, exit};
use serde::Serialize;
use serde_json::json;
use starorg_core::appdirs::AppDirs;
use starorg_core::config::{Config, RepoEntry};
use starorg_core::fsutil;
use starorg_core::patch::{LoadedPatch, PatchFileError, PatchOrigin};
use starorg_core::source::patch_repo::{
    self as repo, FieldChange, OFFICIAL_KEY, OFFICIAL_REPO_ID, PinRef, RepoAddr, RepoDiff, RepoSet,
    RepoState, RepoStore,
};
use std::path::Path;
use std::process::ExitCode;

/// The official repo's heading, as in the app: its declared name is never shown.
const OFFICIAL_HEADING: &str = "Official StarOrg Codex patches";
/// Shown before an added repo is recorded; the app's Add dialog says the same.
const ADD_NOTICE: &str =
    "The author of a patch repository can change the game's text. Add only one you trust.";

/// ` (built-in)`, ` (official)`, ` (official, replaces built-in)`, ` (<owner>/<name>)`, or
/// nothing for an own patch.
pub(crate) fn origin_note(p: &LoadedPatch) -> String {
    match &p.origin {
        PatchOrigin::Builtin => " (built-in)".into(),
        PatchOrigin::User { .. } => String::new(),
        PatchOrigin::Repo { key, .. } if key == OFFICIAL_KEY && p.replaces_builtin => {
            " (official, replaces built-in)".into()
        }
        PatchOrigin::Repo { key, .. } if key == OFFICIAL_KEY => " (official)".into(),
        PatchOrigin::Repo { key, .. } => format!(" ({key})"),
    }
}

pub fn run(g: &GlobalOpts, cmd: PatchesCmd) -> ExitCode {
    match cmd {
        PatchesCmd::Check { dir, strings } => check(g, &dir, strings.as_deref()),
        PatchesCmd::Repos { cmd } => {
            let c = match ctx(g) {
                Ok(c) => c,
                Err(e) => return e,
            };
            let dirs = &c.dirs;
            match cmd {
                None => list(g, dirs),
                Some(ReposCmd::Add { url }) => add(g, dirs, &url),
                Some(ReposCmd::Remove { url }) => remove(g, dirs, &url),
                Some(ReposCmd::Enable { url }) => switch(g, dirs, &url, true),
                Some(ReposCmd::Disable { url }) => switch(g, dirs, &url, false),
                Some(ReposCmd::Accept { url, commit, yes }) => {
                    accept(g, dirs, &url, commit.as_deref(), yes)
                }
            }
        }
    }
}

/// A printable form of text a repository chose: quoted, control characters escaped.
fn q(s: &str) -> String {
    format!("{s:?}")
}

/// A message that may hold a repository's text (an error, an entry name), unquoted, with
/// every control character escaped: `\x1b` is printed as `\u{1b}`, a newline as `\n`.
pub(crate) fn plain(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_control() {
                c.escape_default().to_string()
            } else {
                c.to_string()
            }
        })
        .collect()
}

fn parse_addr(g: &GlobalOpts, url: &str) -> Result<RepoAddr, ExitCode> {
    RepoAddr::parse(url.trim()).map_err(|e| fail(g, exit::USAGE, "usage", &e))
}

fn load_config(g: &GlobalOpts, dirs: &AppDirs) -> Result<Config, ExitCode> {
    Config::load(dirs).map_err(|e| fail(g, exit::ERROR, "config", &e.to_string()))
}

fn load_state(g: &GlobalOpts, dirs: &AppDirs) -> Result<RepoState, ExitCode> {
    RepoState::load(dirs).map_err(|e| fail(g, exit::ERROR, "io", &e.to_string()))
}

/// An added repo that is in `config.toml` (and passes its checks), or a not-found exit.
fn listed(g: &GlobalOpts, dirs: &AppDirs, addr: &RepoAddr) -> Result<bool, ExitCode> {
    let cfg = load_config(g, dirs)?;
    cfg.patch_repos
        .added()
        .0
        .into_iter()
        .find(|(a, _)| a == addr)
        .map(|(_, on)| on)
        .ok_or_else(|| {
            fail(
                g,
                exit::NOT_FOUND,
                "not-found",
                &format!("{} is not in the list of patch repositories", addr.key()),
            )
        })
}

fn stored_set(dirs: &AppDirs, key: &str, pin: &PinRef) -> Result<RepoSet, String> {
    RepoStore::new(dirs)
        .open(key, pin)
        .and_then(|f| repo::load_set(&f))
}

// ---------------------------------------------------------------------------------------
// patches repos
// ---------------------------------------------------------------------------------------

#[derive(Serialize)]
struct RepoRow {
    key: String,
    url: String,
    official: bool,
    enabled: bool,
    /// False for the official repo while the app does not request it yet.
    published: bool,
    pin: Option<PinRef>,
    candidate: Option<PinRef>,
    checked_at: Option<String>,
    error: Option<String>,
    /// Files of the pinned commit that were skipped, with their error.
    skipped: Vec<PatchFileError>,
    patches: usize,
    /// Read with an access token (kept by the app, in the system keyring).
    private: bool,
    /// The name the repo gives itself (added repos only).
    declared_name: Option<String>,
}

fn row(dirs: &AppDirs, st: &RepoState, addr: &RepoAddr, enabled: bool, private: bool) -> RepoRow {
    let key = addr.key();
    let official = key == OFFICIAL_KEY;
    let rec = st.repos.get(&key).cloned().unwrap_or_default();
    let set = rec.pin.as_ref().map(|p| {
        // A file no accepted review showed does not apply: skipped, not counted.
        stored_set(dirs, &key, p).map(|mut s| {
            let held = repo::hold_unreviewed(&key, &rec, &mut s);
            s.errors.extend(
                held.into_iter()
                    .map(|n| PatchFileError::new(n, repo::NEEDS_REVIEW)),
            );
            s
        })
    });
    let (patches, skipped, declared_name, load_error) = match set {
        Some(Ok(s)) => (
            s.patches.len(),
            s.errors,
            Some(s.manifest.name).filter(|n| !official && !n.is_empty()),
            None,
        ),
        Some(Err(e)) => (0, Vec::new(), None, Some(e)),
        None => (0, Vec::new(), None, None),
    };
    let error = match rec.error.as_str() {
        "" => load_error,
        repo::RATE_LIMITED if rec.rate_reset > 0 => Some(format!(
            "{} until {}",
            repo::RATE_LIMITED,
            fsutil::rfc3339(rec.rate_reset)
        )),
        e => Some(e.to_string()),
    };
    RepoRow {
        url: addr.url(),
        official,
        enabled,
        published: !official || OFFICIAL_REPO_ID.is_some(),
        pin: rec.pin,
        candidate: rec.candidate,
        checked_at: (rec.checked_at > 0).then(|| fsutil::rfc3339(rec.checked_at)),
        error,
        skipped,
        patches,
        private,
        declared_name,
        key,
    }
}

fn list(g: &GlobalOpts, dirs: &AppDirs) -> ExitCode {
    // A pinned file that reads only now (after an upgrade) waits for its own review.
    let _ = repo::raise_held_reviews(dirs);
    let cfg = match load_config(g, dirs) {
        Ok(c) => c.patch_repos,
        Err(e) => return e,
    };
    let st = match load_state(g, dirs) {
        Ok(s) => s,
        Err(e) => return e,
    };
    let (added, ignored) = cfg.added();
    let mut rows = vec![row(dirs, &st, &RepoAddr::official(), cfg.official, false)];
    rows.extend(
        added
            .iter()
            .map(|(a, on)| row(dirs, &st, a, *on, cfg.is_private(a))),
    );
    let limited = repo::rate_limited_until(&st, fsutil::unix_now()).map(fsutil::rfc3339);
    if g.json {
        println!(
            "{}",
            json!({ "schema": JSON_SCHEMA, "download": cfg.download, "repos": rows,
                    "ignored": ignored, "rate_limited_until": limited })
        );
        return ExitCode::from(exit::OK);
    }
    if g.quiet {
        for i in &ignored {
            eprintln!("ignored entry {}: {}", q(&i.name), plain(&i.error));
        }
        return ExitCode::from(exit::OK);
    }
    println!(
        "Download patches from patch repositories: {}",
        if cfg.download {
            "on"
        } else {
            "off (patches already downloaded keep applying)"
        }
    );
    if let Some(t) = &limited {
        println!("GitHub's request limit is used up until {t}; the app asks again after that.");
    }
    for r in &rows {
        let state = if !r.published {
            "not published yet".to_string()
        } else {
            match &r.pin {
                Some(p) => format!(
                    "pinned {} ({}), {} patches",
                    repo::short_commit(&p.commit),
                    p.date,
                    r.patches
                ),
                None if r.official => "nothing downloaded yet".into(),
                None => "not reviewed yet (review it in the app)".into(),
            }
        };
        let name = if r.official {
            format!("{OFFICIAL_KEY} ({OFFICIAL_HEADING})")
        } else {
            r.key.clone()
        };
        println!(
            "{name:<40} {:<3} {state}",
            if r.enabled { "on" } else { "off" }
        );
        println!("    {}{}", r.url, if r.private { " (private)" } else { "" });
        if let Some(n) = &r.declared_name {
            println!("    calls itself {}", q(n));
        }
        if let Some(c) = &r.candidate {
            println!(
                "    update waiting: {} ({}); review it with: starorg-codex patches repos accept {}",
                repo::short_commit(&c.commit),
                c.date,
                r.url
            );
        }
        if let Some(e) = &r.error {
            println!("    last error: {}", plain(e));
        }
        for s in &r.skipped {
            println!("    skipped {}: {}", q(&s.name), plain(&s.error));
        }
    }
    for i in &ignored {
        eprintln!("ignored entry {}: {}", q(&i.name), plain(&i.error));
    }
    ExitCode::from(exit::OK)
}

fn add(g: &GlobalOpts, dirs: &AppDirs, url: &str) -> ExitCode {
    let addr = match parse_addr(g, url) {
        Ok(a) => a,
        Err(e) => return e,
    };
    if addr.is_official() {
        return fail(
            g,
            exit::ERROR,
            "invalid",
            "already there as the official repository",
        );
    }
    let canonical = addr.url();
    let r = repo::update_config(dirs, |p| {
        if p.repo
            .iter()
            .any(|e| RepoAddr::parse(&e.url).is_ok_and(|a| a == addr))
        {
            return Err(format!("{} is already in the list", addr.key()));
        }
        if p.added().0.len() >= repo::MAX_ADDED_REPOS {
            return Err(format!(
                "at most {} repositories can be added",
                repo::MAX_ADDED_REPOS
            ));
        }
        p.repo.push(RepoEntry {
            url: canonical.clone(),
            enabled: false,
            private: false,
            extra: Default::default(),
        });
        Ok(())
    });
    if let Err(e) = r {
        return fail(g, exit::ERROR, "invalid", &plain(&e));
    }
    if g.json {
        println!(
            "{}",
            json!({ "schema": JSON_SCHEMA, "key": addr.key(), "url": canonical, "enabled": false,
                    "reviewed": false, "notice": ADD_NOTICE })
        );
    } else if !g.quiet {
        println!("{ADD_NOTICE}");
        println!("  {canonical}");
        println!(
            "Added {}, switched off and not reviewed yet. The app shows its content for review \
             (Patches -> Review) before anything from it can apply.",
            addr.key()
        );
    }
    ExitCode::from(exit::OK)
}

fn remove(g: &GlobalOpts, dirs: &AppDirs, url: &str) -> ExitCode {
    let addr = match parse_addr(g, url) {
        Ok(a) => a,
        Err(e) => return e,
    };
    if addr.is_official() {
        return fail(
            g,
            exit::ERROR,
            "invalid",
            "the official repository cannot be removed; switch it off with `patches repos disable`",
        );
    }
    let key = addr.key();
    let known = match (load_config(g, dirs), load_state(g, dirs)) {
        (Ok(c), Ok(s)) => {
            s.repos.contains_key(&key)
                || c.patch_repos
                    .repo
                    .iter()
                    .any(|e| RepoAddr::parse(&e.url).is_ok_and(|a| a == addr))
        }
        (Err(e), _) | (_, Err(e)) => return e,
    };
    if !known {
        return fail(
            g,
            exit::NOT_FOUND,
            "not-found",
            &format!("{key} is not in the list of patch repositories"),
        );
    }
    // The access token is in the system keyring, which only the app opens: a private repo is
    // refused, decided under the lock the removal holds.
    match repo::remove_public(dirs, &key) {
        Ok(()) => {}
        Err(e) if e == repo::PRIVATE_REMOVE_IN_APP => {
            return fail(
                g,
                exit::ERROR,
                "invalid",
                &format!(
                    "{key} is private; remove it in the app (Patches), which also deletes its access token"
                ),
            );
        }
        Err(e) => return fail(g, exit::ERROR, "io", &plain(&e)),
    }
    if g.json {
        println!(
            "{}",
            json!({ "schema": JSON_SCHEMA, "key": key, "removed": true })
        );
    } else if !g.quiet {
        println!("Removed {key}, its downloaded files and its patch switches.");
    }
    ExitCode::from(exit::OK)
}

fn switch(g: &GlobalOpts, dirs: &AppDirs, url: &str, on: bool) -> ExitCode {
    let addr = match parse_addr(g, url) {
        Ok(a) => a,
        Err(e) => return e,
    };
    let key = addr.key();
    let r = if addr.is_official() {
        repo::update_config(dirs, |p| {
            p.official = on;
            Ok(())
        })
    } else {
        if let Err(e) = listed(g, dirs, &addr) {
            return e;
        }
        repo::update_config(dirs, |p| {
            let pinned = RepoState::load(dirs)
                .map_err(|e| e.to_string())?
                .repos
                .get(&key)
                .is_some_and(|r| r.pin.is_some());
            if on && !pinned {
                return Err(format!(
                    "{key} has no reviewed content yet; review it in the app first (Patches -> Review)"
                ));
            }
            let e = p
                .repo
                .iter_mut()
                .find(|e| RepoAddr::parse(&e.url).is_ok_and(|a| a == addr))
                .ok_or_else(|| format!("{key} is not in the list of patch repositories"))?;
            e.enabled = on;
            Ok(())
        })
    };
    if let Err(e) = r {
        return fail(g, exit::ERROR, "invalid", &plain(&e));
    }
    let word = if on { "on" } else { "off" };
    if g.json {
        println!(
            "{}",
            json!({ "schema": JSON_SCHEMA, "key": key, "enabled": on })
        );
    } else if !g.quiet {
        println!("{key} is switched {word}; re-apply a channel to use the change.");
    }
    ExitCode::from(exit::OK)
}

// ---------------------------------------------------------------------------------------
// patches repos accept
// ---------------------------------------------------------------------------------------

/// A `--commit` value: a commit's full id or its first 7 or more hex digits (any case),
/// lower-cased; `None` when it is not one.
fn commit_arg(given: &str) -> Option<String> {
    let given = given.trim().to_ascii_lowercase();
    ((7..=40).contains(&given.len()) && given.bytes().all(|b| b.is_ascii_hexdigit()))
        .then_some(given)
}

fn accept(g: &GlobalOpts, dirs: &AppDirs, url: &str, commit: Option<&str>, yes: bool) -> ExitCode {
    let addr = match parse_addr(g, url) {
        Ok(a) => a,
        Err(e) => return e,
    };
    if addr.is_official() {
        return fail(
            g,
            exit::ERROR,
            "invalid",
            "the official repository's updates are used without a review; there is nothing to accept",
        );
    }
    if let Err(e) = listed(g, dirs, &addr) {
        return e;
    }
    let key = addr.key();
    let commit = match commit.map(commit_arg) {
        Some(None) => {
            return fail(
                g,
                exit::USAGE,
                "usage",
                "--commit takes the commit's full id or its first 7 or more hex digits",
            );
        }
        Some(Some(c)) => Some(c),
        None => None,
    };
    let _ = repo::raise_held_reviews(dirs);
    let rec = match load_state(g, dirs) {
        Ok(s) => s.repos.get(&key).cloned().unwrap_or_default(),
        Err(e) => return e,
    };
    let Some(cand) = rec.candidate.clone() else {
        return fail(
            g,
            exit::NOT_FOUND,
            "not-found",
            &format!("no update of {key} is waiting"),
        );
    };
    let new = match stored_set(dirs, &key, &cand) {
        Ok(s) => s,
        Err(e) => return fail(g, exit::ERROR, "io", &plain(&e)),
    };
    if let Some(c) = &commit
        && !cand.commit.starts_with(c.as_str())
    {
        return fail(
            g,
            exit::ERROR,
            "stale",
            &format!(
                "the waiting update is {}, not {}; review it again",
                repo::short_commit(&cand.commit),
                c
            ),
        );
    }
    // Compared with the pin as it applies: a pinned file no accepted review showed is new.
    let old = repo::review_base(dirs, &key, &rec);
    let diff = repo::diff_sets(old.as_ref(), &new);
    let accepted = yes && {
        if let Err(e) = repo::accept(dirs, &key, &cand.commit) {
            return fail(g, exit::ERROR, "invalid", &plain(&e));
        }
        true
    };
    if g.json {
        println!(
            "{}",
            json!({ "schema": JSON_SCHEMA, "key": key, "url": addr.url(), "commit": cand.commit,
                    "date": cand.date, "declared_name": new.manifest.name,
                    "description": new.manifest.description, "first_review": rec.pin.is_none(),
                    "diff": diff, "accepted": accepted })
        );
        return ExitCode::from(exit::OK);
    }
    if !g.quiet {
        print_review(&key, &addr, &cand, &new, &diff);
        if accepted {
            println!(
                "Accepted {}: {key} now applies this commit where it is switched on.",
                repo::short_commit(&cand.commit)
            );
        } else {
            println!(
                "Nothing was changed. To accept this update, run it again with --yes: \
                 starorg-codex patches repos accept {} --commit {} --yes",
                addr.url(),
                repo::short_commit(&cand.commit)
            );
        }
    }
    ExitCode::from(exit::OK)
}

/// One field change: `field: old -> new`, with a dropped guard marked.
fn change_line(f: &FieldChange) -> String {
    let side = |v: &Option<String>| v.as_deref().map_or_else(|| "(none)".to_string(), q);
    let mut s = match (&f.old, &f.new) {
        (None, Some(n)) => format!("{}: {}", f.field, q(n)),
        _ => format!("{}: {} -> {}", f.field, side(&f.old), side(&f.new)),
    };
    if f.field == "expect_sha256" && f.old.is_some() && f.new.is_none() {
        s.push_str("  [guard dropped]");
    }
    s
}

fn print_review(key: &str, addr: &RepoAddr, cand: &PinRef, new: &RepoSet, d: &RepoDiff) {
    println!("Update of {key} ({})", addr.url());
    println!("  commit {} ({})", cand.commit, cand.date);
    if !new.manifest.name.is_empty() {
        println!("  calls itself {}", q(&new.manifest.name));
    }
    if !new.manifest.description.is_empty() {
        println!("  {}", q(&new.manifest.description));
    }
    println!("{}", d.count_line());
    for p in &d.patches {
        let kind = match p.kind {
            repo::DiffKind::New => "New",
            repo::DiffKind::Removed => "Removed",
            repo::DiffKind::Changed => "Changed",
        };
        println!(
            "{kind}: {} {} ({}{})",
            p.id,
            q(&p.title),
            p.builds,
            if p.default_on { "" } else { ", off by default" }
        );
        for f in &p.fields {
            println!("    {}", change_line(f));
        }
        for e in &p.entries {
            println!("    {} {} ({})", plain(&e.entry), q(&e.key), e.op);
            for f in &e.fields {
                println!("      {}", change_line(f));
            }
        }
    }
    for c in &d.defaults {
        println!(
            "Default changed: {} is now {} by default",
            c.id,
            if c.on { "on" } else { "off" }
        );
    }
    for u in &d.unreadable {
        println!("Could not be read: {}: {}", q(&u.name), plain(&u.error));
    }
}

// ---------------------------------------------------------------------------------------
// patches check
// ---------------------------------------------------------------------------------------

fn check(g: &GlobalOpts, dir: &Path, strings: Option<&Path>) -> ExitCode {
    use crate::patch_text_check as text_check;
    let text = match strings.map(text_check::read_game_text).transpose() {
        Ok(t) => t,
        Err(e) => return fail(g, exit::ERROR, "strings", &e),
    };
    let r = repo::check_dir(dir);
    let (repo_error, errors, count, unknown_opt_in) = match &r {
        Err(e) => (Some(e.clone()), Vec::new(), 0, Vec::new()),
        Ok(s) => {
            let unknown: Vec<String> = s
                .manifest
                .opt_in
                .iter()
                .filter(|id| !s.patches.iter().any(|(_, p, _)| &p.id == *id))
                .cloned()
                .collect();
            (None, s.errors.clone(), s.patches.len(), unknown)
        }
    };
    // Against the text: only the patches that passed the rules.
    let rows = match (&text, &r) {
        (Some(t), Ok(s)) => text_check::check_patches(&s.patches, t),
        _ => Vec::new(),
    };
    let failing = rows.iter().filter(|r| !r.ok).count();
    let ok = repo_error.is_none() && errors.is_empty() && failing == 0;
    let code = if ok { exit::OK } else { exit::ERROR };
    if g.json {
        let mut v = json!({ "schema": JSON_SCHEMA, "ok": ok, "repo_error": repo_error, "errors": errors,
                            "patches": count, "unknown_opt_in": unknown_opt_in });
        if let Some(t) = &text {
            v["strings"] = json!({ "format": t.format, "keys": t.stock.key_count() });
            v["entries"] = json!(rows);
            v["failing"] = json!(failing);
        }
        println!("{v}");
        return ExitCode::from(code);
    }
    if let Some(e) = &repo_error {
        eprintln!("refused: {}", plain(e));
    }
    for e in &errors {
        eprintln!("error in {}: {}", q(&e.name), plain(&e.error));
    }
    if !g.quiet {
        for id in &unknown_opt_in {
            println!(
                "note: opt_in names {}, which is no patch here (ignored)",
                q(id)
            );
        }
    }
    if let Some(t) = &text
        && repo_error.is_none()
    {
        // Quiet: only the entries that fail.
        let shown: Vec<_> = rows.iter().filter(|r| !g.quiet || !r.ok).cloned().collect();
        if !shown.is_empty() {
            text_check::print_table(&shown);
        }
        if !g.quiet {
            println!(
                "{}: {count} patches, {} entries checked against the {} ({} keys): {failing} failing",
                dir.display(),
                rows.len(),
                t.format,
                t.stock.key_count()
            );
        }
    } else if ok && !g.quiet {
        println!("{}: {count} patches, no errors", dir.display());
    }
    ExitCode::from(code)
}
