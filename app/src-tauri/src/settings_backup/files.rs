//! What a copy holds: everything under a channel's `user/` folder but the left-out folders, and
//! its `USER.cfg`. Paths in a copy use `/` and start with `user/`, or are `USER.cfg`.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use starorg_core::fsutil;
use starorg_core::paths::resolve_ci;

use super::Set;

/// `USER.cfg` in a copy.
pub const USER_CFG: &str = "USER.cfg";
/// The first part of every other path in a copy.
pub const USER: &str = "user";

/// A larger file is left out: a settings file is some kilobytes, a crash dump is not.
pub const MAX_FILE: u64 = 16 << 20;
/// Guards against a `user/` that holds something else altogether; a real one is under 1 MB.
pub const MAX_TOTAL: u64 = 256 << 20;
pub const MAX_FILES: usize = 5000;
const MAX_DEPTH: usize = 24;

/// Folders and files that are never copied and never written, wherever they are under `user/`:
/// recordings, captures, and the launcher's sign-in.
const NEVER: [&str; 6] = [
    "combatrecordings",
    "autoperfcaptures",
    "accounts",
    "rsilauncher",
    "launcher store.json",
    "logindata.json",
];

/// Whether a file or folder name is on the never list.
pub fn never(name: &str) -> bool {
    NEVER.iter().any(|n| n.eq_ignore_ascii_case(name))
}

/// Whether a path from a `copy.json` or a request is one a copy may hold. Everything that is
/// written or deleted by such a path goes through this first.
pub fn valid_path(path: &str) -> bool {
    if path == USER_CFG {
        return true;
    }
    let Some(rest) = path.strip_prefix("user/") else {
        return false;
    };
    path.len() <= 1024
        && rest.split('/').count() <= MAX_DEPTH
        && rest.split('/').all(|c| {
            !c.is_empty()
                && c != "."
                && c != ".."
                && !never(c)
                && !c.contains(['\\', ':'])
                && !c.chars().any(char::is_control)
        })
}

/// One file as it was read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadFile {
    pub path: String,
    pub bytes: Vec<u8>,
    pub sha256: String,
}

/// What was read of a set.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Read {
    /// Sorted by path.
    pub files: Vec<ReadFile>,
    /// Files left out because they are too large.
    pub too_large: u32,
    /// Files that could not be read (held open by the game, no right to read them).
    pub unread: u32,
    /// A file changed while it was read, twice.
    pub changing: bool,
}

/// How long files held open are waited for: once per copy run ([`Wait`]), however many there
/// are, then each is tried again once.
#[derive(Debug, Clone, Copy)]
pub struct Patience(pub Duration);

impl Default for Patience {
    fn default() -> Self {
        Self(Duration::from_secs(2))
    }
}

/// The one wait of a copy run for files held open ([`read_in`]): the first set that needs it
/// waits, later ones of the same run do not.
#[derive(Debug)]
pub struct Wait {
    patience: Patience,
    waited: bool,
}

impl Wait {
    pub fn new(patience: Patience) -> Self {
        Self {
            patience,
            waited: false,
        }
    }

    fn once(&mut self) {
        if !self.waited {
            self.waited = true;
            std::thread::sleep(self.patience.0);
        }
    }
}

struct Walk<'w> {
    out: Read,
    total: u64,
    wait: &'w mut Wait,
    /// The real `user/` folder.
    base: PathBuf,
    /// Real folders on the way down: a link back up is not followed.
    above: Vec<PathBuf>,
    /// Files that could not be read the first time (the game holds them open): tried again
    /// once, after one shared wait.
    later: Vec<(PathBuf, String)>,
}

/// Reads the files of a set. Links are followed; one that leads into a left-out folder is not.
pub fn read(set: &Set, patience: Patience) -> Read {
    read_in(set, &mut Wait::new(patience))
}

/// [`read`] with the wait of a whole copy run: several sets wait for files held open once.
pub fn read_in(set: &Set, wait: &mut Wait) -> Read {
    let mut w = Walk {
        out: Read::default(),
        total: 0,
        wait,
        base: set.user.clone().unwrap_or_default(),
        above: Vec::new(),
        later: Vec::new(),
    };
    if let Some(dir) = &set.cfg_dir
        && let Ok(r) = resolve_ci(dir, &[USER_CFG])
        && r.exists()
        && r.path.is_file()
    {
        w.file(&r.path, USER_CFG.into());
    }
    if let Some(user) = &set.user {
        w.folder(user, USER);
    }
    w.retry();
    let mut out = w.out;
    out.files.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

impl Walk<'_> {
    fn folder(&mut self, dir: &Path, rel: &str) {
        let Ok(real) = fsutil::canonicalize(dir) else {
            self.out.unread += 1;
            return;
        };
        if self.above.contains(&real)
            || self.above.len() >= MAX_DEPTH
            || leads_to_never(&real, &self.base)
        {
            return;
        }
        let Ok(list) = std::fs::read_dir(&real) else {
            self.out.unread += 1;
            return;
        };
        let mut names: Vec<_> = list.filter_map(Result::ok).map(|e| e.file_name()).collect();
        names.sort();
        self.above.push(real.clone());
        for name in names {
            let Some(name) = name.to_str() else {
                self.out.unread += 1;
                continue;
            };
            let path = format!("{rel}/{name}");
            if never(name) || own_temp(name) {
                continue;
            }
            if !valid_path(&path) {
                self.out.unread += 1;
                continue;
            }
            let at = real.join(name);
            match std::fs::metadata(&at) {
                Ok(m) if m.is_dir() => self.folder(&at, &path),
                Ok(m)
                    if m.is_file()
                        && fsutil::canonicalize(&at)
                            .is_ok_and(|r| !leads_to_never(&r, &self.base)) =>
                {
                    self.file(&at, path);
                }
                // A pipe or a device, a link to nothing or into a left-out folder.
                _ => {}
            }
        }
        self.above.pop();
    }

    /// Whether a file of `at`'s size still fits; counts it as too large or unread if not.
    fn fits(&mut self, at: &Path) -> bool {
        let size = std::fs::metadata(at).map_or(0, |m| m.len());
        if size > MAX_FILE {
            self.out.too_large += 1;
            return false;
        }
        if self.out.files.len() >= MAX_FILES || self.total + size > MAX_TOTAL {
            self.out.unread += 1;
            return false;
        }
        true
    }

    fn file(&mut self, at: &Path, path: String) {
        if !self.fits(at) {
            return;
        }
        match once(at) {
            Ok(r) => self.keep(at, path, r),
            // Gone since the folder was listed: the game replaced it.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            // Held open: tried again after the one wait of this read ([`Walk::retry`]), not
            // now, so many such files cost one wait while the copy lock is held.
            Err(_) => self.later.push((at.to_path_buf(), path)),
        }
    }

    /// One wait for all the files that could not be read, then one more try of each.
    fn retry(&mut self) {
        let later = std::mem::take(&mut self.later);
        if later.is_empty() {
            return;
        }
        self.wait.once();
        for (at, path) in later {
            if !self.fits(&at) {
                continue;
            }
            match once(&at) {
                Ok(r) => self.keep(&at, path, r),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(_) => self.out.unread += 1,
            }
        }
    }

    fn keep(&mut self, at: &Path, path: String, (bytes, steady): (Vec<u8>, bool)) {
        let (bytes, steady) = if steady {
            (bytes, true)
        } else {
            once(at).unwrap_or((bytes, false))
        };
        self.out.changing |= !steady;
        self.total += bytes.len() as u64;
        self.out.files.push(ReadFile {
            sha256: fsutil::sha256_hex(&bytes),
            path,
            bytes,
        });
    }
}

/// The bytes, and whether the file stayed as it was while they were read.
fn once(at: &Path) -> std::io::Result<(Vec<u8>, bool)> {
    let stamp = || -> Option<(u64, Option<SystemTime>)> {
        let m = std::fs::metadata(at).ok()?;
        Some((m.len(), m.modified().ok()))
    };
    let before = stamp();
    let bytes = fsutil::read_limited(at, MAX_FILE)?
        .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::NotFound))?;
    let same = before.is_some() && before == stamp();
    let whole = before.is_some_and(|(len, _)| len == bytes.len() as u64);
    Ok((bytes, same && whole))
}

/// Whether a real path is in a left-out folder. Inside `user` only the part below it counts: the
/// folders above are the player's own names.
pub fn leads_to_never(real: &Path, user: &Path) -> bool {
    real.strip_prefix(user)
        .unwrap_or(real)
        .components()
        .any(|c| c.as_os_str().to_str().is_some_and(never))
}

/// A half-written file of our own restore ([`fsutil::write_atomic`]'s name).
fn own_temp(name: &str) -> bool {
    name.starts_with('.') && name.contains(".tmp-")
}
