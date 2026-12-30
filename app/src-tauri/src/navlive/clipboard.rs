//! Reads the clipboard for one thing: the position line the game puts there for `/showlocation`.
//!
//! The clipboard can hold anything, a password too. So a [`Reader`] gives out a position or
//! nothing: every other text is dropped in the function that read it, before anything else of the
//! app sees it. It is not kept, compared, logged or sent. At most [`MAX_TEXT`] bytes of it are ever
//! read, and text a password manager marked as secret is not read where the system says so (the
//! `wl-clipboard` tool and Windows).
//!
//! What was on the clipboard before a reader started is ignored: nobody knows when it was copied,
//! and a planet turns by hundreds of metres a second.
//!
//! | System | How |
//! |---|---|
//! | Wayland | `wl-paste --watch`: told of each change, the window needs no focus |
//! | X11, and Wayland desktops without that | `xclip` or `xsel`, asked twice a second |
//! | Windows | the clipboard's change number, asked ten times a second; its text only on a change |

use std::time::Duration;

use starorg_nav::Vec3;
use starorg_nav::parse::{MAX_TEXT, showlocation};

/// Gives the positions copied since it was opened.
pub trait Reader: Send {
    /// Waits up to `wait` for a position copied now. `Err`: this reader works no more.
    fn next(&mut self, wait: Duration) -> Result<Option<Vec3>, Gone>;
}

/// The reader cannot go on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gone;

/// The position in raw clipboard bytes. The bytes go no further.
fn position(bytes: &[u8]) -> Option<Vec3> {
    if bytes.len() > MAX_TEXT {
        return None;
    }
    showlocation(std::str::from_utf8(bytes).ok()?.trim_matches('\0'))
}

/// The reader for this desktop; `None`: there is no way to read the clipboard here.
pub fn open() -> Option<Box<dyn Reader>> {
    #[cfg(windows)]
    return Some(Box::new(windows_reader::Clipboard::new()));
    #[cfg(target_os = "linux")]
    return unix::open(&unix::Tools::default());
    #[cfg(not(any(windows, target_os = "linux")))]
    None
}

#[cfg(target_os = "linux")]
pub mod unix {
    use std::ffi::OsString;
    use std::io::Read;
    use std::process::{Child, Stdio};
    use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
    use std::time::Instant;

    use super::*;
    use crate::gpu::clean_command;

    /// What `wl-paste` tells in this time after it starts was on the clipboard before.
    const BEFORE: Duration = Duration::from_millis(700);
    /// How often `xclip` or `xsel` is asked.
    const EVERY: Duration = Duration::from_millis(500);
    /// Longest wait for their answer: the owner of the clipboard may be stuck.
    const ANSWER: Duration = Duration::from_secs(1);

    /// The programs, by name or path.
    pub struct Tools {
        pub wl_paste: OsString,
        pub xclip: OsString,
        pub xsel: OsString,
        pub wayland: bool,
        pub x11: bool,
    }

    impl Default for Tools {
        fn default() -> Self {
            let set = |k: &str| std::env::var_os(k).is_some_and(|v| !v.is_empty());
            Tools {
                wl_paste: "wl-paste".into(),
                xclip: "xclip".into(),
                xsel: "xsel".into(),
                wayland: set("WAYLAND_DISPLAY"),
                x11: set("DISPLAY"),
            }
        }
    }

    pub fn open(t: &Tools) -> Option<Box<dyn Reader>> {
        if t.wayland
            && let Some(w) = Watch::start(&t.wl_paste)
        {
            return Some(Box::new(w));
        }
        if t.x11 {
            let ask = [
                (&t.xclip, &["-o", "-selection", "clipboard"][..]),
                (&t.xsel, &["-o", "-b"][..]),
            ];
            return ask.into_iter().find_map(|(program, args)| {
                Some(Box::new(Ask::start(program, args)?) as Box<dyn Reader>)
            });
        }
        None
    }

    /// Run by `wl-paste` on each change, the clipboard on its input: one line out per change, never
    /// longer than the game's line can be. When the app is gone the line cannot be written, and
    /// `wl-paste` is stopped with it.
    fn script() -> String {
        format!(
            "[ \"$CLIPBOARD_STATE\" = sensitive ] && exit 0; trap '' PIPE; \
             {{ head -c {} | tr '\\000\\r\\n' '   '; echo; }} 2>/dev/null || kill \"$PPID\"",
            MAX_TEXT + 1
        )
    }

    /// `wl-paste --watch`.
    pub struct Watch {
        child: Child,
        found: Receiver<Vec3>,
    }

    impl Watch {
        /// `None`: no such program, or this desktop does not tell of clipboard changes (GNOME): the
        /// program ends at once then.
        pub fn start(program: &OsString) -> Option<Watch> {
            let mut child = clean_command(program)
                .args(["--type", "text", "--watch", "sh", "-c", &script()])
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .ok()?;
            let mut out = child.stdout.take()?;
            let (tx, found) = channel();
            let started = Instant::now();
            std::thread::Builder::new()
                .name("starorg-nav-paste".into())
                .spawn(move || {
                    let mut line = Vec::with_capacity(MAX_TEXT + 1);
                    let mut one = [0u8; 256];
                    while let Ok(n @ 1..) = out.read(&mut one) {
                        for b in &one[..n] {
                            if *b != b'\n' {
                                // One more than allowed is kept: enough to refuse it.
                                if line.len() <= MAX_TEXT {
                                    line.push(*b);
                                }
                                continue;
                            }
                            let at = position(&line);
                            line.fill(0);
                            line.clear();
                            if let Some(at) = at.filter(|_| started.elapsed() > BEFORE)
                                && tx.send(at).is_err()
                            {
                                return;
                            }
                        }
                        one.fill(0);
                    }
                })
                .ok()?;
            let mut w = Watch { child, found };
            std::thread::sleep(BEFORE);
            matches!(w.child.try_wait(), Ok(None)).then_some(w)
        }
    }

    impl Reader for Watch {
        fn next(&mut self, wait: Duration) -> Result<Option<Vec3>, Gone> {
            match self.found.recv_timeout(wait) {
                Ok(at) => Ok(Some(at)),
                Err(RecvTimeoutError::Timeout) => Ok(None),
                Err(RecvTimeoutError::Disconnected) => Err(Gone),
            }
        }
    }

    impl Drop for Watch {
        fn drop(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }

    /// `xclip` or `xsel`, asked again and again. Only the last position is remembered, to see a new
    /// one; the line of two `/showlocation` is never the same, as the planet turns under it.
    pub struct Ask {
        program: OsString,
        args: &'static [&'static str],
        last: Option<Vec3>,
    }

    impl Ask {
        /// `None`: no such program.
        fn start(program: &OsString, args: &'static [&'static str]) -> Option<Ask> {
            let mut a = Ask {
                program: program.clone(),
                args,
                last: None,
            };
            a.last = a.ask().ok()?;
            Some(a)
        }

        fn ask(&self) -> Result<Option<Vec3>, Gone> {
            let mut child = clean_command(&self.program)
                .args(self.args)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|_| Gone)?;
            let out = child.stdout.take().ok_or(Gone)?;
            let (tx, rx) = channel();
            let reading = std::thread::Builder::new()
                .name("starorg-nav-paste".into())
                .spawn(move || {
                    let mut text = Vec::new();
                    let _ = out.take(MAX_TEXT as u64 + 1).read_to_end(&mut text);
                    let _ = tx.send(position(&text));
                    text.fill(0);
                });
            let at = reading
                .is_ok()
                .then(|| rx.recv_timeout(ANSWER).ok().flatten())
                .flatten();
            let _ = child.kill();
            let _ = child.wait();
            Ok(at)
        }
    }

    impl Reader for Ask {
        fn next(&mut self, wait: Duration) -> Result<Option<Vec3>, Gone> {
            let until = Instant::now() + wait;
            loop {
                std::thread::sleep(EVERY.min(wait));
                let at = self.ask()?;
                if at.is_some() && at != self.last {
                    self.last = at;
                    return Ok(at);
                }
                if Instant::now() >= until {
                    return Ok(None);
                }
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::os::unix::fs::PermissionsExt;
        use std::path::Path;

        const LINE: &str = "Coordinates: x:-1234.5 y:678.9 z:10.0";

        /// A stand-in program; the real clipboard is never read by a test.
        fn program(dir: &Path, name: &str, body: &str) -> OsString {
            let p = dir.join(name);
            std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
            p.into()
        }

        /// Acts as `wl-paste --type text --watch sh -c <script>`: one change per file `N` put in
        /// `dir/in`, its text on the script's input.
        fn wl_paste(dir: &Path) -> OsString {
            std::fs::create_dir_all(dir.join("in")).unwrap();
            program(
                dir,
                "wl-paste",
                &format!(
                    "[ \"$1 $2 $3 $4 $5\" = '--type text --watch sh -c' ] || exit 1\ncd '{}' || exit 1\n\
                     n=1; i=0; while [ $i -lt 400 ]; do\n\
                     if [ -e \"$n.ok\" ]; then sh -c \"$6\" < \"$n\"; n=$((n+1)); fi\n\
                     i=$((i+1)); sleep 0.05; done",
                    dir.join("in").display()
                ),
            )
        }

        fn copy(dir: &Path, n: usize, text: &[u8]) {
            std::fs::write(dir.join(format!("in/{n}")), text).unwrap();
            std::fs::write(dir.join(format!("in/{n}.ok")), "").unwrap();
        }

        const WAIT: Duration = Duration::from_secs(8);

        /// The watch on a stand-in program written a moment ago. Another test's thread that forks
        /// while the file is still open for writing holds it open in its child until that child
        /// runs its own program, and starting ours fails meanwhile ("text file busy"): tried again.
        fn started(paste: &OsString) -> Watch {
            for _ in 0..100 {
                if let Some(w) = Watch::start(paste) {
                    return w;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            panic!("the stand-in program never started");
        }

        #[test]
        fn wayland_gives_positions_only_and_nothing_from_before() {
            let dir = tempfile::tempdir().unwrap();
            let paste = wl_paste(dir.path());
            copy(dir.path(), 1, b"x:9 y:9 z:9");
            let mut r = started(&paste);
            copy(dir.path(), 2, b"hunter2");
            copy(dir.path(), 3, &[b'x'; 5_000]);
            copy(dir.path(), 4, &[0xff, 0, b'\n', b'x', b':', b'1']);
            copy(dir.path(), 5, LINE.as_bytes());
            assert_eq!(
                r.next(WAIT),
                Ok(Some(Vec3::new(-1234.5, 678.9, 10.0))),
                "the first position after the start, whatever came between"
            );
            assert_eq!(r.next(Duration::from_millis(200)), Ok(None));
        }

        #[test]
        fn what_a_password_manager_marks_is_not_read() {
            let out = std::process::Command::new("sh")
                .args(["-c", &script()])
                .env("CLIPBOARD_STATE", "sensitive")
                .stdin(Stdio::null())
                .output()
                .unwrap();
            assert!(out.stdout.is_empty());
        }

        #[test]
        fn a_desktop_that_tells_no_changes_is_asked_through_x11() {
            let dir = tempfile::tempdir().unwrap();
            let text = dir.path().join("text");
            std::fs::write(&text, "x:1 y:2 z:3").unwrap();
            let t = Tools {
                wl_paste: program(dir.path(), "wl-paste", "exit 1"),
                xclip: "starorg-no-such-program".into(),
                xsel: program(
                    dir.path(),
                    "xsel",
                    &format!("[ \"$*\" = '-o -b' ] && exec cat '{}'", text.display()),
                ),
                wayland: true,
                x11: true,
            };
            let mut r = open(&t).unwrap();
            assert_eq!(r.next(Duration::from_millis(1)), Ok(None), "from before");
            std::fs::write(&text, "hunter2").unwrap();
            assert_eq!(r.next(Duration::from_millis(1)), Ok(None));
            std::fs::write(&text, LINE).unwrap();
            let at = Some(Vec3::new(-1234.5, 678.9, 10.0));
            assert_eq!(r.next(WAIT), Ok(at));
            assert_eq!(r.next(Duration::from_millis(1)), Ok(None), "once");
        }

        #[test]
        fn without_a_program_there_is_no_reader() {
            let none = || OsString::from("starorg-no-such-program");
            let t = Tools {
                wl_paste: none(),
                xclip: none(),
                xsel: none(),
                wayland: true,
                x11: true,
            };
            assert!(open(&t).is_none());
        }
    }
}

#[cfg(windows)]
mod windows_reader {
    use super::*;
    use windows::Win32::Foundation::{HANDLE, HGLOBAL};
    use windows::Win32::System::DataExchange::{
        CloseClipboard, GetClipboardData, GetClipboardSequenceNumber, IsClipboardFormatAvailable,
        OpenClipboard, RegisterClipboardFormatW,
    };
    use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
    use windows::core::w;

    const CF_UNICODETEXT: u32 = 13;
    const EVERY: Duration = Duration::from_millis(100);

    /// Windows' clipboard: its change number says when to look.
    pub struct Clipboard {
        seen: u32,
    }

    impl Clipboard {
        pub fn new() -> Self {
            Clipboard { seen: changes() }
        }
    }

    impl Reader for Clipboard {
        fn next(&mut self, wait: Duration) -> Result<Option<Vec3>, Gone> {
            let until = std::time::Instant::now() + wait;
            loop {
                let now = changes();
                // Another program may have it open just now: the next round tries again.
                if now != self.seen
                    && let Some(text) = read()
                {
                    self.seen = now;
                    if let Some(at) = text.and_then(|t| position(t.as_bytes())) {
                        return Ok(Some(at));
                    }
                }
                if std::time::Instant::now() >= until {
                    return Ok(None);
                }
                std::thread::sleep(EVERY);
            }
        }
    }

    #[allow(unsafe_code)]
    fn changes() -> u32 {
        // SAFETY: takes nothing and only reads a counter.
        unsafe { GetClipboardSequenceNumber() }
    }

    /// The clipboard's text when it is short enough to be the line. `None`: another program has the
    /// clipboard open. `Some(None)`: no text, too long, or marked as not to be read.
    #[allow(unsafe_code)]
    fn read() -> Option<Option<String>> {
        struct Open;
        impl Drop for Open {
            fn drop(&mut self) {
                // SAFETY: made only after OpenClipboard succeeded on this thread.
                let _ = unsafe { CloseClipboard() };
            }
        }
        // SAFETY: plain calls; the clipboard is open until `_open` goes at the end.
        unsafe { OpenClipboard(None) }.ok()?;
        let _open = Open;
        // SAFETY: as above. The memory belongs to the clipboard and stays valid while it is open;
        // it is locked while read, and no more than GlobalSize bytes of it are.
        unsafe {
            // Password managers put this format beside their text.
            let secret =
                RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing"));
            if IsClipboardFormatAvailable(secret).is_ok() {
                return Some(None);
            }
            let Ok(HANDLE(p)) = GetClipboardData(CF_UNICODETEXT) else {
                return Some(None);
            };
            let mem = HGLOBAL(p);
            let units = GlobalSize(mem) / 2;
            let at = GlobalLock(mem).cast::<u16>();
            if at.is_null() {
                return Some(None);
            }
            let units = std::slice::from_raw_parts(at, units.min(MAX_TEXT + 1));
            let text = units
                .iter()
                .position(|c| *c == 0)
                .and_then(|end| String::from_utf16(&units[..end]).ok());
            let _ = GlobalUnlock(mem);
            Some(text)
        }
    }
}
