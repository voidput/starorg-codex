//! "Start StarOrg Codex when the PC starts" (Settings > Look and window, and setup's Starting up
//! step). Off by default.
//!
//! - Linux: an XDG autostart entry of our own, [`ENTRY`], in the user's config folder. It names
//!   the AppImage file, not the folder it is mounted at while it runs; a deb, rpm or portable copy
//!   names its program. Flatpak and Snap: not available, as neither may write there.
//! - Windows: a value in the user's Run key, [`RUN_VALUE`]. Task Manager and Settings > Apps >
//!   Startup keep their own off switch beside it, which is read and never changed.
//! - The Microsoft Store build: not available yet (it needs a startup task in the package).
//!
//! What is shown is what the system has now, never a setting of ours: an entry of a moved or
//! another copy is said ([`AutostartState::OtherCopy`]), and so is one the desktop has switched off.
//! Only our own entry is ever written over or removed: on Linux a file of our name without our
//! [`MARKER`] is somebody else's and stays.
//!
//! The folder and the registry are parameters, so tests use temporary folders and a fake. The
//! backend reaches the real ones through an [`AutostartSlot`] that only [`crate::run`] fills.

use crate::contract::types::{AutostartState, AutostartStatus};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

/// The entry's file name in `autostart/`.
pub const ENTRY: &str = "starorg-codex-autostart.desktop";
/// The line that says the entry is ours.
pub const MARKER: &str = "X-StarOrg-Codex=autostart";
/// The Run key's value (the product name: the installer's uninstall takes it out too).
pub const RUN_VALUE: &str = "StarOrg Codex";
/// Windows starts no Run command longer than this.
const RUN_MAX: usize = 260;
const ENTRY_LIMIT: u64 = 64 * 1024;

#[cfg(any(target_os = "linux", test))]
const PACKAGED: &str =
    "Not available in this package. Add it in your desktop's autostart settings.";
const STORE: &str = "Not available in the Microsoft Store version yet.";
const ELSEWHERE: &str = "Not available on this system.";

/// This system's autostart.
pub trait AutostartHost: Send + Sync {
    fn status(&self) -> AutostartStatus;
    /// `Err`: nothing changed, and why in words for the player.
    fn set(&self, on: bool) -> Result<AutostartStatus, String>;
}

/// Filled once by the app; empty in tests: not available.
#[derive(Default, Clone)]
pub struct AutostartSlot(Arc<OnceLock<Box<dyn AutostartHost>>>);

impl AutostartSlot {
    pub fn put(&self, h: Box<dyn AutostartHost>) {
        let _ = self.0.set(h);
    }

    pub fn status(&self) -> AutostartStatus {
        self.0
            .get()
            .map_or_else(|| unavailable(ELSEWHERE), |h| h.status())
    }

    pub fn set(&self, on: bool) -> Result<AutostartStatus, String> {
        match self.0.get() {
            Some(h) => h.set(on),
            None => Err(ELSEWHERE.into()),
        }
    }
}

fn unavailable(why: impl Into<String>) -> AutostartStatus {
    AutostartStatus {
        available: false,
        reason: Some(why.into()),
        state: AutostartState::Off,
        command: None,
        this: None,
    }
}

/// The state of an entry that starts `program`, for a copy that would write `this`.
fn found(program: Option<String>, this: String, off_in_system: bool) -> AutostartStatus {
    let state = match &program {
        None => AutostartState::Off,
        Some(_) if off_in_system => AutostartState::OffInSystem,
        Some(p) if *p == this => AutostartState::On,
        Some(_) => AutostartState::OtherCopy,
    };
    AutostartStatus {
        available: true,
        reason: None,
        state,
        command: program,
        this: Some(this),
    }
}

/// A system where it cannot be changed, with the reason.
struct Unavailable(&'static str);

impl AutostartHost for Unavailable {
    fn status(&self) -> AutostartStatus {
        unavailable(self.0)
    }
    fn set(&self, _: bool) -> Result<AutostartStatus, String> {
        Err(self.0.into())
    }
}

/// This PC's autostart. Reads and writes nothing until it is asked.
pub fn system() -> Box<dyn AutostartHost> {
    if cfg!(feature = "store") {
        return Box::new(Unavailable(STORE));
    }
    #[cfg(target_os = "linux")]
    {
        linux_host()
    }
    #[cfg(windows)]
    {
        Box::new(RunEntry {
            key: UserRun,
            exe: std::env::current_exe().ok(),
        })
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        Box::new(Unavailable(ELSEWHERE))
    }
}

#[cfg(target_os = "linux")]
fn linux_host() -> Box<dyn AutostartHost> {
    let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty());
    if Path::new("/.flatpak-info").exists() || var("FLATPAK_ID").is_some() || var("SNAP").is_some()
    {
        return Box::new(Unavailable(PACKAGED));
    }
    let Some(dir) = autostart_dir(var("XDG_CONFIG_HOME").as_deref(), var("HOME").as_deref()) else {
        return Box::new(Unavailable("Your config folder was not found."));
    };
    Box::new(DesktopEntry {
        dir,
        program: this_program(
            var("APPIMAGE").as_deref(),
            var("APPDIR").as_deref(),
            std::env::current_exe().ok().as_deref(),
        ),
    })
}

// ---- Linux: the desktop entry ------------------------------------------------------------------

/// `$XDG_CONFIG_HOME/autostart` (an absolute path, as its spec asks), else `~/.config/autostart`.
pub fn autostart_dir(xdg: Option<&OsStr>, home: Option<&OsStr>) -> Option<PathBuf> {
    xdg.map(Path::new)
        .filter(|p| p.is_absolute())
        .map(|p| p.join("autostart"))
        .or_else(|| {
            home.map(Path::new)
                .filter(|p| p.is_absolute())
                .map(|p| p.join(".config/autostart"))
        })
}

/// The file to start: the AppImage when this program runs from one, else the program itself. An
/// `APPIMAGE` left over from another program that started this one (its `APPDIR` does not hold
/// us) does not count.
pub fn this_program(
    appimage: Option<&OsStr>,
    appdir: Option<&OsStr>,
    exe: Option<&Path>,
) -> Option<PathBuf> {
    let ours = match (appdir, exe) {
        (Some(d), Some(e)) => e.starts_with(d),
        _ => true,
    };
    appimage
        .map(PathBuf::from)
        .filter(|p| ours && p.is_absolute())
        .or_else(|| exe.map(Path::to_path_buf))
}

/// The `Exec` value that starts `program` with no arguments: quoted as the Desktop Entry
/// Specification asks, `%` doubled (it starts a field code), then escaped as every string value.
pub fn exec_value(program: &str) -> String {
    let mut quoted = String::from("\"");
    for c in program.chars() {
        match c {
            '\\' | '"' | '`' | '$' => quoted.extend(['\\', c]),
            '%' => quoted.push_str("%%"),
            c => quoted.push(c),
        }
    }
    quoted.push('"');
    let mut out = String::new();
    for c in quoted.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

/// The program of an `Exec` value: [`exec_value`] read back, and an unquoted one of a hand edit.
pub fn exec_program(value: &str) -> Option<String> {
    let mut plain = String::new();
    let mut it = value.trim().chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            plain.push(c);
            continue;
        }
        match it.next()? {
            's' => plain.push(' '),
            'n' => plain.push('\n'),
            'r' => plain.push('\r'),
            't' => plain.push('\t'),
            '\\' => plain.push('\\'),
            other => plain.extend(['\\', other]),
        }
    }
    let mut out = String::new();
    let quoted = plain.starts_with('"');
    let mut it = plain.chars().skip(usize::from(quoted)).peekable();
    let mut closed = !quoted;
    while let Some(c) = it.next() {
        match c {
            '"' if quoted => {
                closed = true;
                break;
            }
            '\\' if quoted => out.push(it.next()?),
            c if !quoted && c.is_whitespace() => break,
            '%' if it.peek() == Some(&'%') => {
                it.next();
                out.push('%');
            }
            c => out.push(c),
        }
    }
    (closed && !out.is_empty()).then_some(out)
}

fn entry_text(program: &str) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName=StarOrg Codex\nExec={}\nTerminal=false\n{MARKER}\n",
        exec_value(program)
    )
}

/// What an entry says, from its `[Desktop Entry]` group.
#[derive(Debug, Default, PartialEq, Eq)]
struct Entry {
    ours: bool,
    program: Option<String>,
    /// `Hidden=true`, or GNOME's own switch.
    off: bool,
}

fn read_entry(text: &str) -> Entry {
    let mut e = Entry::default();
    let mut inside = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            inside = line == "[Desktop Entry]";
            continue;
        }
        let Some((k, v)) = line.split_once('=').filter(|_| inside) else {
            continue;
        };
        match (k.trim_end(), v.trim_start()) {
            ("X-StarOrg-Codex", "autostart") => e.ours = true,
            ("Exec", v) => e.program = exec_program(v),
            ("Hidden", "true") | ("X-GNOME-Autostart-enabled", "false") => e.off = true,
            _ => {}
        }
    }
    e
}

/// The autostart entry in `dir`, for a copy whose file is `program`.
pub struct DesktopEntry {
    pub dir: PathBuf,
    pub program: Option<PathBuf>,
}

impl DesktopEntry {
    fn file(&self) -> PathBuf {
        self.dir.join(ENTRY)
    }

    fn this(&self) -> Result<String, String> {
        self.program
            .as_deref()
            .ok_or("The program's own path is not known.")?
            .to_str()
            .map(str::to_owned)
            .ok_or_else(|| "The program's path is not plain text, so no entry can name it.".into())
    }

    /// The entry there now, only when it is ours; `Err` for a file that is not, or not readable.
    fn read(&self) -> Result<Option<Entry>, String> {
        let file = self.file();
        let bytes = starorg_core::fsutil::read_limited(&file, ENTRY_LIMIT)
            .map_err(|e| format!("{} could not be read: {e}", file.display()))?;
        let Some(bytes) = bytes else {
            return Ok(None);
        };
        let e = read_entry(&String::from_utf8_lossy(&bytes));
        if e.ours {
            Ok(Some(e))
        } else {
            Err(format!(
                "{} is there and StarOrg Codex did not make it, so it is left alone. Move it away to use this switch.",
                file.display()
            ))
        }
    }
}

impl AutostartHost for DesktopEntry {
    fn status(&self) -> AutostartStatus {
        let (this, entry) = match (self.this(), self.read()) {
            (Ok(t), Ok(e)) => (t, e),
            (Err(why), _) | (_, Err(why)) => return unavailable(why),
        };
        match entry {
            None => found(None, this, false),
            // Ours, with an Exec line nobody can read: some program, not this one.
            Some(e) => found(Some(e.program.unwrap_or_default()), this, e.off),
        }
    }

    fn set(&self, on: bool) -> Result<AutostartStatus, String> {
        let there = self.read()?;
        let file = self.file();
        let failed = |e: std::io::Error| format!("{} was not changed: {e}", file.display());
        if on {
            let text = entry_text(&self.this()?);
            starorg_core::fsutil::write_atomic(&file, text.as_bytes()).map_err(failed)?;
        } else if there.is_some() {
            std::fs::remove_file(&file).map_err(failed)?;
        }
        Ok(self.status())
    }
}

// ---- Windows: the Run key ----------------------------------------------------------------------

/// The user's Run key, for [`RUN_VALUE`] only.
pub trait RunKey: Send + Sync {
    fn get(&self) -> Option<String>;
    fn set(&self, command: &str) -> Result<(), String>;
    fn remove(&self) -> Result<(), String>;
    /// Task Manager and Settings > Apps > Startup have it switched off.
    fn switched_off(&self) -> bool;
}

/// Windows notes its own switch as a few bytes: an odd first one is off.
pub fn approved_off(bytes: &[u8]) -> bool {
    bytes.first().is_some_and(|b| b & 1 == 1)
}

pub struct RunEntry<K: RunKey> {
    pub key: K,
    pub exe: Option<PathBuf>,
}

impl<K: RunKey> RunEntry<K> {
    fn this(&self) -> Result<String, String> {
        let exe = self
            .exe
            .as_deref()
            .and_then(Path::to_str)
            .ok_or("The program's own path is not known.")?;
        Ok(exe.strip_prefix(r"\\?\").unwrap_or(exe).to_owned())
    }
}

impl<K: RunKey> AutostartHost for RunEntry<K> {
    fn status(&self) -> AutostartStatus {
        let this = match self.this() {
            Ok(t) => t,
            Err(why) => return unavailable(why),
        };
        let program = self.key.get().map(|c| {
            let p = crate::deeplink::command_program(&c).unwrap_or_default();
            // Windows paths do not tell upper from lower case.
            if p.to_lowercase() == this.to_lowercase() {
                this.clone()
            } else {
                p.to_owned()
            }
        });
        let off = program.is_some() && self.key.switched_off();
        found(program, this, off)
    }

    fn set(&self, on: bool) -> Result<AutostartStatus, String> {
        if on {
            let command = format!("\"{}\"", self.this()?);
            if command.encode_utf16().count() > RUN_MAX {
                return Err(
                    "The program's folder path is too long for Windows to start it.".into(),
                );
            }
            self.key.set(&command)?;
        } else if self.key.get().is_some() {
            self.key.remove()?;
        }
        Ok(self.status())
    }
}

/// `HKEY_CURRENT_USER`'s own keys.
#[cfg(windows)]
struct UserRun;

#[cfg(windows)]
impl UserRun {
    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const APPROVED: &str =
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
}

#[cfg(windows)]
impl RunKey for UserRun {
    fn get(&self) -> Option<String> {
        let key = windows_registry::CURRENT_USER.open(Self::RUN).ok()?;
        key.get_string(RUN_VALUE).ok()
    }
    fn set(&self, command: &str) -> Result<(), String> {
        windows_registry::CURRENT_USER
            .create(Self::RUN)
            .and_then(|k| k.set_string(RUN_VALUE, command))
            .map_err(|e| format!("Windows did not save it: {e}"))
    }
    fn remove(&self) -> Result<(), String> {
        windows_registry::CURRENT_USER
            .create(Self::RUN)
            .and_then(|k| k.remove_value(RUN_VALUE))
            .map_err(|e| format!("Windows did not remove it: {e}"))
    }
    fn switched_off(&self) -> bool {
        windows_registry::CURRENT_USER
            .open(Self::APPROVED)
            .and_then(|k| k.get_value(RUN_VALUE))
            .is_ok_and(|v| approved_off(&v))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    fn entry(dir: &Path, program: &str) -> DesktopEntry {
        DesktopEntry {
            dir: dir.join("autostart"),
            program: Some(program.into()),
        }
    }

    fn state(h: &dyn AutostartHost) -> AutostartState {
        h.status().state
    }

    #[test]
    fn exec_is_quoted_escaped_and_read_back() {
        assert_eq!(exec_value("/opt/a b/app"), "\"/opt/a b/app\"");
        assert_eq!(exec_value("/x/100%/app"), "\"/x/100%%/app\"");
        // The quoting's own backslash is doubled once more by the string escape.
        assert_eq!(exec_value("/x/$y"), r#""/x/\\$y""#);
        assert_eq!(exec_value(r#"/x/"q""#), r#""/x/\\"q\\"""#);
        assert_eq!(exec_value(r"/x/\"), r#""/x/\\\\""#);
        for p in [
            "/home/pilot/Apps/StarOrg-Codex.AppImage",
            "/a b/c'd/100% `x` $HOME \\ \"q\"/app",
            "/tab\there/line\nbreak/%f/%%/app",
            "/überall/星/app",
        ] {
            let v = exec_value(p);
            assert!(!v.contains('\n') && !v.contains('\t'), "one line: {v:?}");
            assert_eq!(exec_program(&v).as_deref(), Some(p));
        }
        // By hand: unquoted, with arguments.
        assert_eq!(
            exec_program("/usr/bin/app --minimized").as_deref(),
            Some("/usr/bin/app")
        );
        assert_eq!(exec_program("\"/never/closed"), None);
        assert_eq!(exec_program(""), None);
    }

    #[cfg(unix)]
    #[test]
    fn the_folder_is_the_users_config_folder() {
        let o = |s: &'static str| Some(OsStr::new(s));
        let at = |x, h| autostart_dir(x, h);
        assert_eq!(at(o("/c"), o("/h")), Some("/c/autostart".into()));
        assert_eq!(at(None, o("/h")), Some("/h/.config/autostart".into()));
        assert_eq!(at(o("rel"), o("/h")), Some("/h/.config/autostart".into()));
        assert_eq!(at(None, None), None);
    }

    #[cfg(unix)]
    #[test]
    fn an_appimage_is_named_by_its_file_not_its_mount() {
        let o = |s: &'static str| Some(OsStr::new(s));
        let exe = Some(Path::new("/tmp/.mount_x/usr/bin/app"));
        assert_eq!(
            this_program(o("/apps/S.AppImage"), o("/tmp/.mount_x"), exe),
            Some("/apps/S.AppImage".into())
        );
        // Started from another program's AppImage: its variables are not ours.
        assert_eq!(
            this_program(
                o("/apps/Other.AppImage"),
                o("/tmp/.mount_other"),
                Some(Path::new("/usr/bin/app"))
            ),
            Some("/usr/bin/app".into())
        );
        assert_eq!(
            this_program(None, None, Some(Path::new("/usr/bin/app"))),
            Some("/usr/bin/app".into())
        );
        assert_eq!(this_program(None, None, None), None);
    }

    #[test]
    fn on_writes_our_entry_and_off_removes_it() {
        let t = tempfile::tempdir().unwrap();
        let e = entry(t.path(), "/apps/My $tuff/S 100%.AppImage");
        assert_eq!(state(&e), AutostartState::Off);
        assert!(!e.dir.exists(), "reading makes nothing");
        assert_eq!(e.set(false).unwrap().state, AutostartState::Off);
        let s = e.set(true).unwrap();
        assert_eq!(s.state, AutostartState::On);
        assert_eq!(s.command, s.this);
        let text = std::fs::read_to_string(e.file()).unwrap();
        assert!(text.starts_with("[Desktop Entry]\nType=Application\nName=StarOrg Codex\n"));
        assert!(text.contains(MARKER) && text.contains("Terminal=false"));
        assert_eq!(e.set(false).unwrap().state, AutostartState::Off);
        assert!(!e.file().exists());
        assert_eq!(std::fs::read_dir(&e.dir).unwrap().count(), 0);
    }

    #[test]
    fn another_or_moved_copy_is_said_and_pointed_here_on_request() {
        let t = tempfile::tempdir().unwrap();
        entry(t.path(), "/old/S.AppImage").set(true).unwrap();
        let e = entry(t.path(), "/new/S.AppImage");
        let s = e.status();
        assert_eq!(s.state, AutostartState::OtherCopy);
        assert_eq!(s.command.as_deref(), Some("/old/S.AppImage"));
        assert_eq!(s.this.as_deref(), Some("/new/S.AppImage"));
        assert_eq!(e.set(true).unwrap().state, AutostartState::On);
    }

    #[test]
    fn switched_off_in_the_desktop_is_said_and_on_turns_it_back() {
        for line in ["Hidden=true", "X-GNOME-Autostart-enabled=false"] {
            let t = tempfile::tempdir().unwrap();
            let e = entry(t.path(), "/apps/S.AppImage");
            e.set(true).unwrap();
            let mut text = std::fs::read_to_string(e.file()).unwrap();
            text.push_str(line);
            std::fs::write(e.file(), &text).unwrap();
            assert_eq!(state(&e), AutostartState::OffInSystem, "{line}");
            assert_eq!(e.set(true).unwrap().state, AutostartState::On);
            // In another group it means something else.
            let other = format!(
                "{}\n[Desktop Action x]\n{line}\n",
                entry_text("/apps/S.AppImage")
            );
            std::fs::write(e.file(), other).unwrap();
            assert_eq!(state(&e), AutostartState::On);
        }
    }

    #[test]
    fn a_file_that_is_not_ours_stays() {
        let t = tempfile::tempdir().unwrap();
        let e = entry(t.path(), "/apps/S.AppImage");
        std::fs::create_dir_all(&e.dir).unwrap();
        let theirs = "[Desktop Entry]\nExec=/apps/S.AppImage\n";
        std::fs::write(e.file(), theirs).unwrap();
        let s = e.status();
        assert!(!s.available && s.reason.unwrap().contains(ENTRY));
        for on in [true, false] {
            assert!(e.set(on).unwrap_err().contains(ENTRY));
        }
        assert_eq!(std::fs::read_to_string(e.file()).unwrap(), theirs);
        // Another program's entry beside ours is never looked at.
        std::fs::remove_file(e.file()).unwrap();
        std::fs::write(e.dir.join("other.desktop"), theirs).unwrap();
        e.set(true).unwrap();
        e.set(false).unwrap();
        assert!(e.dir.join("other.desktop").exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_path_that_is_not_text_is_not_available() {
        use std::os::unix::ffi::OsStrExt;
        let t = tempfile::tempdir().unwrap();
        let e = DesktopEntry {
            dir: t.path().join("autostart"),
            program: Some(OsStr::from_bytes(b"/apps/\xff/S").into()),
        };
        assert!(!e.status().available);
        assert!(e.set(true).is_err() && !e.dir.exists());
    }

    #[derive(Default)]
    struct Fake {
        value: Mutex<Option<String>>,
        off: bool,
    }
    impl RunKey for Fake {
        fn get(&self) -> Option<String> {
            self.value.lock().unwrap().clone()
        }
        fn set(&self, c: &str) -> Result<(), String> {
            *self.value.lock().unwrap() = Some(c.into());
            Ok(())
        }
        fn remove(&self) -> Result<(), String> {
            *self.value.lock().unwrap() = None;
            Ok(())
        }
        fn switched_off(&self) -> bool {
            self.off
        }
    }

    fn run(exe: &str, value: Option<&str>, off: bool) -> RunEntry<Fake> {
        RunEntry {
            key: Fake {
                value: Mutex::new(value.map(Into::into)),
                off,
            },
            exe: Some(exe.into()),
        }
    }

    #[test]
    fn the_run_value_is_the_quoted_program() {
        let e = run(r"\\?\C:\Program Files\StarOrg Codex\app.exe", None, false);
        assert_eq!(state(&e), AutostartState::Off);
        let s = e.set(true).unwrap();
        assert_eq!(s.state, AutostartState::On);
        assert_eq!(
            e.key.get().as_deref(),
            Some(r#""C:\Program Files\StarOrg Codex\app.exe""#)
        );
        assert_eq!(e.set(false).unwrap().state, AutostartState::Off);
        assert_eq!(e.key.get(), None);
    }

    #[test]
    fn the_run_value_of_another_copy_or_switched_off_by_windows() {
        let old = Some(r#""D:\old\app.exe" --minimized"#);
        let e = run(r"C:\new\app.exe", old, false);
        let s = e.status();
        assert_eq!(s.state, AutostartState::OtherCopy);
        assert_eq!(s.command.as_deref(), Some(r"D:\old\app.exe"));
        let e = run(r"C:\New\App.exe", Some(r#""c:\new\app.EXE""#), false);
        assert_eq!(state(&e), AutostartState::On, "case does not count");
        // Windows' own switch is not ours to turn: still off after a press.
        let e = run(r"C:\a.exe", Some(r#""C:\a.exe""#), true);
        assert_eq!(e.set(true).unwrap().state, AutostartState::OffInSystem);
        assert!(approved_off(&[3, 0, 0]) && !approved_off(&[2, 0, 0]) && !approved_off(&[]));
        let long = format!(r"C:\{}\a.exe", "x".repeat(260));
        assert!(run(&long, None, false).set(true).is_err());
    }

    #[test]
    fn an_empty_slot_is_not_available() {
        let s = AutostartSlot::default();
        assert!(!s.status().available && s.set(true).is_err());
        s.put(Box::new(Unavailable(PACKAGED)));
        assert_eq!(s.status().reason.as_deref(), Some(PACKAGED));
        assert_eq!(s.set(true).unwrap_err(), PACKAGED);
        assert!(STORE.contains("Microsoft Store"));
    }
}
