//! What a restore would change, and the restore: the whole copy or chosen files of it, into the
//! channel it came from or another one.
//!
//! In this order, and nothing is written before the last step: the game must be closed; every
//! file of the copy must be whole; every target must be a file a copy may hold, inside the
//! install or the player's shared `user/` folder with links followed; the files must still be the
//! ones the player was shown; and a copy of the files in place, holding each one that is about to be
//! replaced, must be on disk.

use std::path::{Path, PathBuf};

use starorg_core::fsutil;
use starorg_core::paths::resolve_ci;

use super::files::{self, Patience, USER_CFG, leads_to_never, valid_path};
use super::store::{self, About, Copy, Saved};
use super::{ChannelDir, Reason, Set, known_name, user_dir};
use crate::contract::types::Build;

/// Where a restore writes: one channel of an install.
#[derive(Debug, Clone)]
pub struct Target {
    channel: ChannelDir,
    /// The channels whose files these are: this one, and those that share its `user/`.
    pub with: Vec<ChannelDir>,
    /// Real folders a target may be in.
    roots: Vec<PathBuf>,
    user: Option<PathBuf>,
}

impl Target {
    /// `root`: the install's folder. The channel's own `user/` counts as its real folder too,
    /// also when it is a link to another drive (shared by channels or not): copies are taken
    /// from it, so a restore must go back there. Links inside either that lead anywhere else
    /// are still refused.
    pub fn new(root: &Path, channels: &[ChannelDir], channel: &str) -> Option<Target> {
        let channel = channels
            .iter()
            .find(|c| c.name.eq_ignore_ascii_case(channel))?
            .clone();
        let user = user_dir(&channel.dir);
        let real = |d: &Path| fsutil::canonicalize(d).ok();
        let own = real(&channel.dir);
        let mut with = vec![channel.clone()];
        for c in channels.iter().filter(|c| c.name != channel.name) {
            if (own.is_some() && real(&c.dir) == own)
                || (user.is_some() && user_dir(&c.dir) == user)
            {
                with.push(c.clone());
            }
        }
        let mut roots = vec![real(root)?];
        roots.extend(user.clone());
        Some(Target {
            channel,
            with,
            roots,
            user,
        })
    }

    pub fn name(&self) -> &str {
        &self.channel.name
    }

    /// Everything of this channel, its shared `user/` too: what the copy before a restore holds.
    /// Filed with the channel's own copies, it names every channel whose files it holds: putting
    /// it back changes those that share the `user/` folder too.
    fn set(&self) -> Set {
        Set {
            key: super::key_of(&self.channel.name),
            channels: self.with.iter().map(|c| c.name.clone()).collect(),
            user: self.user.clone(),
            cfg_dir: Some(self.channel.dir.clone()),
        }
    }

    /// Where a file of a copy goes, links followed.
    fn place(&self, path: &str) -> Result<Place, Refusal> {
        if !valid_path(path) {
            return Err(Refusal::Path);
        }
        let parts: Vec<&str> = path.split('/').collect();
        let r = resolve_ci(&self.channel.dir, &parts).map_err(|_| Refusal::Spelling)?;
        let mut missing = Vec::new();
        let mut at = r.path.as_path();
        for _ in r.existing..r.total {
            missing.push(at.file_name().ok_or(Refusal::Path)?.to_owned());
            at = at.parent().ok_or(Refusal::Path)?;
        }
        let here = at.to_path_buf();
        // A link to nothing is listed and has no real path: refused, as any other link out.
        let mut real = fsutil::canonicalize(&here).map_err(|_| Refusal::Link)?;
        if !missing.is_empty() && !real.is_dir() {
            return Err(Refusal::Path);
        }
        real.extend(missing.iter().rev());
        match self.roots.iter().find(|root| real.starts_with(root)) {
            Some(root) if !leads_to_never(&real, root) => {}
            _ => return Err(Refusal::Link),
        }
        let now = if r.exists() {
            if !real.is_file() {
                return Err(Refusal::Path);
            }
            let bytes = fsutil::read_limited(&real, files::MAX_FILE)
                .ok()
                .flatten()
                .ok_or(Refusal::Unreadable)?;
            Some(bytes)
        } else {
            None
        };
        // The path as the game's own folders spell it: how the copy before the restore names it.
        let spelled = if path == USER_CFG {
            USER_CFG.to_string()
        } else {
            let below = r
                .path
                .strip_prefix(&self.channel.dir)
                .map_err(|_| Refusal::Path)?;
            std::iter::once(files::USER.to_string())
                .chain(
                    below
                        .iter()
                        .skip(1)
                        .map(|c| c.to_string_lossy().into_owned()),
                )
                .collect::<Vec<_>>()
                .join("/")
        };
        Ok(Place { real, spelled, now })
    }
}

struct Place {
    real: PathBuf,
    spelled: String,
    now: Option<Vec<u8>>,
}

/// Why a restore was refused. Nothing was written, but for [`Refusal::Half`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    GameRunning,
    /// The copy is not whole.
    Damaged,
    /// A file asked for is not in the copy.
    NotInCopy,
    /// Not a path a copy may hold, or a folder where a file must go.
    Path,
    /// Two files or folders differ only in upper and lower case.
    Spelling,
    /// A link that leads out of the install and the channel's `user/` folder, or to nothing.
    Link,
    /// The file in place cannot be read, so no copy of it can be kept.
    Unreadable,
    /// The copy of the files in place was not made.
    NoCopyBefore,
    /// The files changed since the player was shown them.
    Stale,
    /// A write failed; everything written before it was put back.
    Write(Option<&'static str>),
    /// A write failed and not everything could be put back: `before` has the files as they were;
    /// `None`: there were none, and files of the copy are left in place.
    Half {
        before: Option<String>,
    },
}

/// What putting one file back does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// The file in place is the same.
    Same,
    /// The file in place is replaced.
    Replaced,
    /// There is no such file now.
    Added,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub path: String,
    pub change: Change,
    pub size: u64,
    /// When the file in place was last written, Unix seconds.
    pub now_time: Option<u64>,
}

/// A copy against the files in place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comparison {
    pub lines: Vec<Line>,
    /// Files in place that the copy does not have. A restore leaves them.
    pub extra: u32,
    /// Names the files as they are now; a restore must bring it back.
    pub stamp: String,
}

pub fn compare(target: &Target, copy: &Copy, patience: Patience) -> Result<Comparison, Refusal> {
    let mut lines = Vec::new();
    let mut stamp = vec![copy.id.clone(), target.name().to_string()];
    let mut met = Vec::new();
    for f in &copy.manifest.files {
        let p = target.place(&f.path)?;
        let sha = p.now.as_deref().map(fsutil::sha256_hex);
        let now_time = p.now.as_ref().and_then(|_| {
            let t = std::fs::metadata(&p.real).ok()?.modified().ok()?;
            Some(t.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs())
        });
        stamp.push(format!("{} {}", f.path, sha.as_deref().unwrap_or("-")));
        lines.push(Line {
            path: f.path.clone(),
            change: match &sha {
                None => Change::Added,
                Some(s) if *s == f.sha256 => Change::Same,
                Some(_) => Change::Replaced,
            },
            size: f.size,
            now_time,
        });
        met.push(p.spelled.to_lowercase());
    }
    // Only the kinds of file the copy is of: a shared copy says nothing about USER.cfg.
    let has = |cfg: bool| {
        copy.manifest
            .files
            .iter()
            .any(|f| (f.path == USER_CFG) == cfg)
    };
    let mut set = target.set();
    if !has(false) {
        set.user = None;
    }
    if !has(true) {
        set.cfg_dir = None;
    }
    let extra = files::read(&set, patience)
        .files
        .iter()
        .filter(|f| !met.contains(&f.path.to_lowercase()))
        .count() as u32;
    Ok(Comparison {
        lines,
        extra,
        stamp: fsutil::sha256_hex(stamp.join("\n").as_bytes())[..16].to_string(),
    })
}

/// What a restore did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Restored {
    /// Files written.
    pub written: Vec<String>,
    /// Files that were the same already.
    pub same: u32,
    /// The copy of the files in place from before; `None` when nothing had to be written.
    pub before: Option<Copy>,
}

pub struct Restore<'a> {
    pub target: &'a Target,
    pub copy: &'a Copy,
    /// The files to put back; `None`: all of them.
    pub files: Option<&'a [String]>,
    /// [`Comparison::stamp`] of what the player was shown.
    pub stamp: &'a str,
    /// The app's copies of this install.
    pub root: &'a Path,
    pub now: u64,
    pub app_version: &'a str,
    pub build: Option<Build>,
    pub patience: Patience,
    /// Whether the game runs on one of the target's channels.
    pub running: &'a dyn Fn() -> bool,
}

pub(super) struct Step {
    pub(super) real: PathBuf,
    pub(super) spelled: String,
    pub(super) path: String,
    pub(super) bytes: Vec<u8>,
    pub(super) now: Option<Vec<u8>>,
}

impl Restore<'_> {
    pub fn run(&self) -> Result<Restored, Refusal> {
        if (self.running)() {
            return Err(Refusal::GameRunning);
        }
        let all: Vec<String> = match self.files {
            None => self
                .copy
                .manifest
                .files
                .iter()
                .map(|f| f.path.clone())
                .collect(),
            Some(some) => some.to_vec(),
        };
        if all.is_empty() {
            return Err(Refusal::NotInCopy);
        }
        let mut steps: Vec<Step> = Vec::new();
        let mut same = 0;
        for path in all {
            if steps.iter().any(|s| s.path == path) {
                continue;
            }
            if !self.copy.manifest.files.iter().any(|f| f.path == path) {
                return Err(Refusal::NotInCopy);
            }
            let bytes = self.copy.read(&path).ok_or(Refusal::Damaged)?;
            let p = self.target.place(&path)?;
            if p.now.as_ref() == Some(&bytes) {
                same += 1;
                continue;
            }
            // Two names for one file: whichever came last would win.
            if steps.iter().any(|s| s.real == p.real) {
                return Err(Refusal::Link);
            }
            steps.push(Step {
                real: p.real,
                spelled: p.spelled,
                path,
                bytes,
                now: p.now,
            });
        }
        if compare(self.target, self.copy, self.patience)?.stamp != self.stamp {
            return Err(Refusal::Stale);
        }
        if steps.is_empty() {
            return Ok(Restored {
                written: Vec::new(),
                same,
                before: None,
            });
        }
        let before = self.before(&steps)?;
        // The copy took a moment: the game may have started.
        if (self.running)() {
            return Err(Refusal::GameRunning);
        }
        for (i, s) in steps.iter().enumerate() {
            if fsutil::write_atomic(&s.real, &s.bytes).is_err() {
                return Err(undo(&steps[..i], s, before.as_ref()));
            }
        }
        Ok(Restored {
            written: steps.into_iter().map(|s| s.path).collect(),
            same,
            before,
        })
    }

    /// The copy of the files in place. It must hold every file that is about to be replaced, as
    /// it is now. `None`: there is no file in place at all.
    fn before(&self, steps: &[Step]) -> Result<Option<Copy>, Refusal> {
        let set = self.target.set();
        let read = files::read(&set, self.patience);
        for s in steps {
            if let Some(now) = &s.now
                && !read
                    .files
                    .iter()
                    .any(|f| f.path.eq_ignore_ascii_case(&s.spelled) && f.bytes == *now)
            {
                return Err(Refusal::NoCopyBefore);
            }
        }
        let about = About {
            set: set.key,
            channels: set.channels,
            reason: Reason::BeforeRestore,
            now: self.now,
            app_version: self.app_version.to_string(),
            build: self.build.clone(),
        };
        match store::save(self.root, &about, &read) {
            Ok(Saved::New(c) | Saved::Same(c)) => Ok(Some(c)),
            Ok(Saved::Nothing) => Ok(None),
            Err(_) => Err(Refusal::NoCopyBefore),
        }
    }
}

/// Takes back what was `written` before the step `failed`, and says how that went.
pub(super) fn undo(written: &[Step], failed: &Step, before: Option<&Copy>) -> Refusal {
    if written.iter().filter(|s| !put_back(s)).count() == 0 {
        return Refusal::Write(known_name(&failed.path));
    }
    Refusal::Half {
        before: before.map(|b| b.id.clone()),
    }
}

/// Undoes one written step: the file as it was, or no file again.
fn put_back(s: &Step) -> bool {
    match &s.now {
        Some(bytes) => fsutil::write_atomic(&s.real, bytes).is_ok(),
        None => match fsutil::remove_retry(&s.real) {
            Err(e) => e.kind() == std::io::ErrorKind::NotFound,
            Ok(()) => true,
        },
    }
}
