//! Which window is in front on KDE Plasma (Wayland), for "Only while the game is in front"
//! (docs/plans/specs/game-overlay.md, "Game in front on Linux").
//!
//! A game run by a Wayland Wine is a native Wayland window: the X server never sees it ([`super::x11`]
//! then names only KWin's stand-in). KWin itself knows every window, so while the game runs and the
//! switch is on a small script is loaded into it over the session bus: it reports the window that
//! gets the focus (and the one that has it, once at load) to this connection's unique name. The
//! script lives in the runtime folder (`XDG_RUNTIME_DIR`, readable by KWin, never inside an
//! AppImage's mount); nothing is installed into KWin's scripts folder, nothing written to its
//! settings. It is unloaded when the watch ends ([`Kwin`] dropped), and any one of ours left by a
//! killed app is unloaded before the next is loaded. A script left loaded is harmless: the unique
//! name it reports to is never given again, so its calls go nowhere.
//!
//! What it sends: the window's process id, its class, resource name and desktop file name, and
//! whether it is the app's own overlay window. The app keeps only game / its own overlay / other.

use dbus::Message;
use dbus::channel::{BusType, Channel};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The script's name in KWin: one of ours at a time.
pub const PLUGIN: &str = "starorg-codex-front";
/// The object and interface the script calls on this connection.
pub const PATH: &str = "/front";
pub const IFACE: &str = "tools.starorg.codex.Front";
pub const METHOD: &str = "Active";
/// A call to KWin, and the first report after the script runs, that takes longer gives up.
const DEADLINE: Duration = Duration::from_secs(1);
const FILE_PREFIX: &str = "starorg-codex-front-";

/// The window that has the focus, as KWin reports it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Active {
    pub pid: Option<u32>,
    /// `resourceClass`, `resourceName`, `desktopFileName` (a Wayland window's app id).
    pub names: Vec<String>,
    /// The app's own window with the overlay's title.
    pub overlay: bool,
}

/// The script, reporting to `bus` (this connection's unique name). `me` and `title` find the
/// overlay's own window: its title goes nowhere.
pub fn script(bus: &str, me: u32, title: &str) -> String {
    let q = |s: &str| serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into());
    format!(
        "// StarOrg Codex: which window is in front, for its game overlay. Unloaded when it stops.\n\
const BUS = {bus}, PATH = {path}, IFACE = {iface}, METHOD = {method}, ME = {me}, TITLE = {title};\n\
function text(v) {{ return v === undefined || v === null ? \"\" : String(v); }}\n\
function report(w) {{\n\
    if (!w) {{ callDBus(BUS, PATH, IFACE, METHOD, \"\", \"\", \"\", \"\", \"\"); return; }}\n\
    const overlay = w.pid === ME && w.caption === TITLE ? \"1\" : \"\";\n\
    callDBus(BUS, PATH, IFACE, METHOD, text(w.pid), text(w.resourceClass), text(w.resourceName),\n\
        text(w.desktopFileName), overlay);\n\
}}\n\
workspace.windowActivated.connect(report);\n\
report(workspace.activeWindow);\n",
        bus = q(bus),
        path = q(PATH),
        iface = q(IFACE),
        method = q(METHOD),
        title = q(title),
    )
}

/// A report of the script: `Some` for a call to our method with its five strings.
pub fn active_of(m: &Message) -> Option<Active> {
    if m.interface().as_deref() != Some(IFACE) || m.member().as_deref() != Some(METHOD) {
        return None;
    }
    let (pid, class, name, desktop, overlay): (String, String, String, String, String) =
        m.read5().ok()?;
    Some(Active {
        pid: pid.parse().ok().filter(|p| *p != 0),
        names: [class, name, desktop]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect(),
        overlay: overlay == "1",
    })
}

/// The script in KWin, and the connection it reports to.
pub struct Kwin {
    chan: Channel,
    file: PathBuf,
    last: Option<Active>,
}

impl Kwin {
    /// On a Wayland session whose KWin is on the session bus; `None` anywhere else, or when the
    /// script does not report in time.
    pub fn start(me: u32, title: &str) -> Option<Kwin> {
        std::env::var_os("WAYLAND_DISPLAY")?;
        let dir = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?);
        let mut chan = Channel::get_private(BusType::Session).ok()?;
        chan.register().ok()?;
        Kwin::over(chan, &dir, me, title)
    }

    /// [`Kwin::start`] over a registered connection.
    pub fn over(chan: Channel, dir: &Path, me: u32, title: &str) -> Option<Kwin> {
        if !kwin_present(&chan) {
            return None;
        }
        // Ours left by a killed app: its file and its script.
        clear_files(dir, None);
        let _ = scripting(&chan, "unloadScript", PLUGIN);
        let file = dir.join(format!("{FILE_PREFIX}{me}.js"));
        let bus = chan.unique_name()?.to_owned();
        std::fs::write(&file, script(&bus, me, title)).ok()?;
        // From here on, dropping it unloads the script and removes the file.
        let mut k = Kwin {
            chan,
            file,
            last: None,
        };
        let id = k.load()?;
        k.call(
            "org.kde.KWin",
            &format!("/Scripting/Script{id}"),
            "org.kde.kwin.Script",
            "run",
        )?;
        let end = Instant::now() + DEADLINE;
        while k.last.is_none() {
            let left = end.checked_duration_since(Instant::now())?;
            let m = k.chan.blocking_pop_message(left).ok()??;
            k.take(m);
        }
        Some(k)
    }

    fn load(&self) -> Option<i32> {
        let m = Message::new_method_call(
            "org.kde.KWin",
            "/Scripting",
            "org.kde.kwin.Scripting",
            "loadScript",
        )
        .ok()?
        .append2(self.file.to_string_lossy().into_owned(), PLUGIN);
        let id: i32 = self
            .chan
            .send_with_reply_and_block(m, DEADLINE)
            .ok()?
            .read1()
            .ok()?;
        (id >= 0).then_some(id)
    }

    fn call(&self, dest: &str, path: &str, iface: &str, method: &str) -> Option<()> {
        let m = Message::new_method_call(dest, path, iface, method).ok()?;
        self.chan
            .send_with_reply_and_block(m, DEADLINE)
            .ok()
            .map(|_| ())
    }

    /// A message for us: a report is kept and answered; anything else asked of us is refused.
    fn take(&mut self, m: Message) {
        if let Some(a) = active_of(&m) {
            self.last = Some(a);
            if !m.get_no_reply() {
                let _ = self.chan.send(m.method_return());
            }
        } else if let Some(reply) = dbus::channel::default_reply(&m) {
            let _ = self.chan.send(reply);
        }
    }

    /// The window in front now; `None`: the bus went away.
    pub fn front(&mut self) -> Option<Active> {
        self.chan.read_write(Some(Duration::ZERO)).ok()?;
        if !self.chan.is_connected() {
            return None;
        }
        for _ in 0..256 {
            let Some(m) = self.chan.pop_message() else {
                break;
            };
            self.take(m);
        }
        self.last.clone()
    }
}

impl Drop for Kwin {
    fn drop(&mut self) {
        let _ = scripting(&self.chan, "unloadScript", PLUGIN);
        let _ = std::fs::remove_file(&self.file);
    }
}

/// `org.kde.KWin` has an owner on this bus.
fn kwin_present(chan: &Channel) -> bool {
    Message::new_method_call(
        "org.freedesktop.DBus",
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "NameHasOwner",
    )
    .ok()
    .map(|m| m.append1("org.kde.KWin"))
    .and_then(|m| chan.send_with_reply_and_block(m, DEADLINE).ok())
    .and_then(|r| r.read1::<bool>().ok())
    .unwrap_or(false)
}

/// `org.kde.kwin.Scripting.<method>(name)`.
fn scripting(chan: &Channel, method: &str, name: &str) -> Option<bool> {
    let m = Message::new_method_call(
        "org.kde.KWin",
        "/Scripting",
        "org.kde.kwin.Scripting",
        method,
    )
    .ok()?
    .append1(name);
    chan.send_with_reply_and_block(m, DEADLINE)
        .ok()?
        .read1()
        .ok()
}

/// Our script files in `dir`, all but `keep`.
fn clear_files(dir: &Path, keep: Option<&Path>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let n = e.file_name();
        let n = n.to_string_lossy();
        if n.starts_with(FILE_PREFIX) && n.ends_with(".js") && Some(e.path().as_path()) != keep {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// At the app's start: a script of ours that a killed app left in KWin goes, with its file. Only
/// when KWin is there; never waits longer than [`DEADLINE`] a call.
pub fn clear_stale() {
    if std::env::var_os("WAYLAND_DISPLAY").is_none() {
        return;
    }
    let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from) else {
        return;
    };
    clear_files(&dir, None);
    let Ok(mut chan) = Channel::get_private(BusType::Session) else {
        return;
    };
    if chan.register().is_err() || !kwin_present(&chan) {
        return;
    }
    if scripting(&chan, "isScriptLoaded", PLUGIN) == Some(true) {
        let _ = scripting(&chan, "unloadScript", PLUGIN);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[test]
    fn the_script_reports_to_us_only_and_quotes_what_it_is_given() {
        let s = script(":1.42", 77, "StarOrg Codex \"game\" overlay");
        assert!(s.contains(r#"const BUS = ":1.42""#));
        assert!(s.contains("ME = 77"));
        assert!(s.contains(r#"TITLE = "StarOrg Codex \"game\" overlay""#));
        assert!(s.contains("workspace.windowActivated.connect(report);"));
        assert!(s.contains("report(workspace.activeWindow);"));
        // One place it sends to, and no caption of any window.
        assert_eq!(s.matches("callDBus(").count(), 2);
        assert!(s.matches("callDBus(BUS,").count() == 2);
        assert!(!s.contains("text(w.caption)"));
    }

    fn report(args: [&str; 5]) -> Message {
        Message::new_method_call(":1.1", PATH, IFACE, METHOD)
            .unwrap()
            .append3(args[0], args[1], args[2])
            .append2(args[3], args[4])
    }

    #[test]
    fn a_report_reads_into_what_the_matcher_needs() {
        assert_eq!(
            active_of(&report([
                "4242",
                "starcitizen.exe",
                "starcitizen.exe",
                "",
                ""
            ])),
            Some(Active {
                pid: Some(4242),
                names: vec!["starcitizen.exe".into(), "starcitizen.exe".into()],
                overlay: false
            })
        );
        assert_eq!(
            active_of(&report(["", "", "", "", ""])),
            Some(Active::default())
        );
        assert_eq!(
            active_of(&report(["9", "", "", "", "1"])).map(|a| a.overlay),
            Some(true)
        );
        let other = Message::new_method_call(":1.1", PATH, IFACE, "Other").unwrap();
        assert_eq!(active_of(&other), None);
    }

    /// A private session bus, when this system has `dbus-daemon`.
    struct Bus {
        child: std::process::Child,
        address: String,
        _dir: tempfile::TempDir,
    }

    impl Bus {
        fn new() -> Option<Bus> {
            use std::io::BufRead;
            let dir = tempfile::tempdir().ok()?;
            let conf = dir.path().join("bus.conf");
            std::fs::write(
                &conf,
                format!(
                    "<busconfig><type>session</type><listen>unix:dir={}</listen>\
                     <policy context=\"default\"><allow send_destination=\"*\" eavesdrop=\"true\"/>\
                     <allow eavesdrop=\"true\"/><allow own=\"*\"/></policy></busconfig>",
                    dir.path().display()
                ),
            )
            .ok()?;
            let mut child = std::process::Command::new("dbus-daemon")
                .arg(format!("--config-file={}", conf.display()))
                .arg("--print-address")
                .arg("--nofork")
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::null())
                .spawn()
                .ok()?;
            let mut line = String::new();
            std::io::BufReader::new(child.stdout.take()?)
                .read_line(&mut line)
                .ok()?;
            Some(Bus {
                child,
                address: line.trim().to_owned(),
                _dir: dir,
            })
        }

        fn connect(&self) -> Channel {
            let mut c = Channel::open_private(&self.address).unwrap();
            c.register().unwrap();
            c
        }
    }

    impl Drop for Bus {
        fn drop(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }

    #[derive(Default)]
    struct Seen {
        calls: Vec<String>,
        script: String,
    }

    /// A stand-in KWin: answers the scripting calls; `run` reports `reports` to the name the
    /// script names, one after the other, `gap` apart.
    fn fake_kwin(
        bus: &Bus,
        reports: Vec<[&'static str; 5]>,
        seen: Arc<Mutex<Seen>>,
    ) -> std::thread::JoinHandle<()> {
        let chan = bus.connect();
        let name = Message::new_method_call(
            "org.freedesktop.DBus",
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
            "RequestName",
        )
        .unwrap()
        .append2("org.kde.KWin", 4u32);
        chan.send_with_reply_and_block(name, DEADLINE).unwrap();
        std::thread::spawn(move || {
            let end = Instant::now() + Duration::from_secs(10);
            while Instant::now() < end {
                let Ok(Some(m)) = chan.blocking_pop_message(Duration::from_millis(50)) else {
                    continue;
                };
                let member = m.member().map(|s| s.to_string()).unwrap_or_default();
                if m.msg_type() != dbus::MessageType::MethodCall {
                    continue;
                }
                seen.lock().unwrap().calls.push(member.clone());
                let reply = match member.as_str() {
                    "loadScript" => {
                        let (file, _): (String, String) = m.read2().unwrap();
                        seen.lock().unwrap().script = std::fs::read_to_string(file).unwrap();
                        m.method_return().append1(0i32)
                    }
                    "unloadScript" | "isScriptLoaded" => m.method_return().append1(true),
                    "run" => {
                        let _ = chan.send(m.method_return());
                        let s = seen.lock().unwrap().script.clone();
                        let to = s
                            .split("const BUS = \"")
                            .nth(1)
                            .unwrap()
                            .split('"')
                            .next()
                            .unwrap()
                            .to_owned();
                        for r in &reports {
                            let call = Message::new_method_call(to.as_str(), PATH, IFACE, METHOD)
                                .unwrap()
                                .append3(r[0], r[1], r[2])
                                .append2(r[3], r[4]);
                            let _ = chan.send(call);
                            std::thread::sleep(Duration::from_millis(100));
                        }
                        continue;
                    }
                    "quit" => return,
                    _ => m.method_return(),
                };
                let _ = chan.send(reply);
            }
        })
    }

    #[test]
    fn a_stand_in_kwin_reports_the_window_in_front_and_the_script_goes_with_the_watch() {
        let Some(bus) = Bus::new() else {
            eprintln!("no dbus-daemon here: skipped");
            return;
        };
        let seen = Arc::new(Mutex::new(Seen::default()));
        let fake = fake_kwin(
            &bus,
            vec![
                ["4242", "starcitizen.exe", "", "", ""],
                ["9", "firefox", "firefox", "firefox", ""],
            ],
            seen.clone(),
        );
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(format!("{FILE_PREFIX}1.js")), "stale").unwrap();
        let mut k = Kwin::over(bus.connect(), dir.path(), 77, "T").expect("it reports");
        assert_eq!(k.front().unwrap().pid, Some(4242), "the report at load");
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(k.front().unwrap().names, ["firefox", "firefox", "firefox"]);
        let file = dir.path().join(format!("{FILE_PREFIX}77.js"));
        assert!(file.exists() && !dir.path().join(format!("{FILE_PREFIX}1.js")).exists());
        drop(k);
        assert!(!file.exists(), "the file goes with it");
        let calls = seen.lock().unwrap().calls.clone();
        assert_eq!(
            calls,
            ["unloadScript", "loadScript", "run", "unloadScript"],
            "a stale one first, ours last"
        );
        let quit = Message::new_method_call("org.kde.KWin", "/", "x.y", "quit").unwrap();
        let _ = bus.connect().send(quit);
        let _ = fake.join();
    }

    #[test]
    fn a_kwin_that_never_reports_or_no_kwin_at_all_gives_none_in_time_and_leaves_nothing() {
        let Some(bus) = Bus::new() else {
            eprintln!("no dbus-daemon here: skipped");
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let t = Instant::now();
        assert!(
            Kwin::over(bus.connect(), dir.path(), 77, "T").is_none(),
            "no KWin on the bus"
        );
        assert!(t.elapsed() < Duration::from_millis(500));
        let seen = Arc::new(Mutex::new(Seen::default()));
        let fake = fake_kwin(&bus, vec![], seen.clone());
        let t = Instant::now();
        assert!(Kwin::over(bus.connect(), dir.path(), 77, "T").is_none());
        assert!(t.elapsed() < DEADLINE + Duration::from_millis(500));
        assert_eq!(
            std::fs::read_dir(dir.path()).unwrap().count(),
            0,
            "no file left"
        );
        assert_eq!(
            seen.lock().unwrap().calls.last().map(String::as_str),
            Some("unloadScript")
        );
        let quit = Message::new_method_call("org.kde.KWin", "/", "x.y", "quit").unwrap();
        let _ = bus.connect().send(quit);
        let _ = fake.join();
    }
}
