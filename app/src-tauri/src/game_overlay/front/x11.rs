//! Which X window is in front, for "Only while the game is in front" on Linux
//! (docs/plans/specs/game-overlay.md, "Game in front on Linux").
//!
//! The game runs under Proton, so its window is an X window, also on a Wayland desktop (XWayland).
//! The window manager names the X window that has the focus in `_NET_ACTIVE_WINDOW` on the root,
//! and none while a Wayland window has it. This speaks just enough of the X protocol to read that,
//! over the local socket, with no library: requests are answered or refused in the stream (no
//! process-wide error handler, as Xlib would need), and every read has a deadline, so a stuck X
//! server can never hold the overlay's thread. Only open while the game runs and the switch is on.

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

/// A read or write that takes longer gives up the connection.
const DEADLINE: Duration = Duration::from_millis(300);
const PROPERTY_CHANGE: u32 = 0x0040_0000;
const PROPERTY_NOTIFY: u8 = 28;
const ANY: u32 = 0;

/// What the matcher looks at, read from the window in front.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Seen {
    /// `_NET_WM_PID`.
    pub pid: Option<u32>,
    /// `WM_CLASS`: instance and class.
    pub class: Vec<String>,
}

/// Where the X server listens for display `:n` (`DISPLAY` is `:0`, `:0.0` or `unix:0`); another
/// host is not looked at.
pub fn display_number(display: &str) -> Option<u32> {
    let rest = display
        .strip_prefix("unix:")
        .or_else(|| display.strip_prefix(':'))?;
    rest.split('.').next()?.parse().ok()
}

/// The `MIT-MAGIC-COOKIE-1` of display `n` in an Xauthority file: an entry of this host (or any
/// host) and this display (or any display), the first that fits.
pub fn cookie(file: &[u8], host: &str, n: u32) -> Option<Vec<u8>> {
    let mut at = 0;
    let field = |at: &mut usize| -> Option<Vec<u8>> {
        let len = usize::from(u16::from_be_bytes(file.get(*at..*at + 2)?.try_into().ok()?));
        let v = file.get(*at + 2..*at + 2 + len)?.to_vec();
        *at += 2 + len;
        Some(v)
    };
    let mut found = None;
    while at < file.len() {
        let family = u16::from_be_bytes(file.get(at..at + 2)?.try_into().ok()?);
        at += 2;
        let address = field(&mut at)?;
        let number = field(&mut at)?;
        let name = field(&mut at)?;
        let data = field(&mut at)?;
        let this_host = family == 0xffff || (family == 256 && address == host.as_bytes());
        let this_display = number.is_empty() || number == n.to_string().as_bytes();
        if this_host && this_display && name == b"MIT-MAGIC-COOKIE-1" && found.is_none() {
            found = Some(data);
        }
    }
    found
}

fn pad(n: usize) -> usize {
    (4 - n % 4) % 4
}

/// The connection setup: little endian, protocol 11.0, the cookie when there is one.
pub fn setup_request(cookie: Option<&[u8]>) -> Vec<u8> {
    let name: &[u8] = if cookie.is_some() {
        b"MIT-MAGIC-COOKIE-1"
    } else {
        b""
    };
    let data = cookie.unwrap_or_default();
    let mut out = vec![b'l', 0];
    out.extend(11u16.to_le_bytes());
    out.extend(0u16.to_le_bytes());
    out.extend((name.len() as u16).to_le_bytes());
    out.extend((data.len() as u16).to_le_bytes());
    out.extend([0, 0]);
    for part in [name, data] {
        out.extend(part);
        out.extend(std::iter::repeat_n(0, pad(part.len())));
    }
    out
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// The root window of the first screen, from the setup's answer after its 8-byte head.
pub fn root_of(body: &[u8]) -> Option<u32> {
    let vendor = usize::from(u16_at(body, 16)?);
    let formats = usize::from(*body.get(21)?);
    u32_at(body, 32 + vendor + pad(vendor) + 8 * formats)
}

/// `_NET_WM_PID` and `WM_CLASS` as the window carries them.
pub fn seen_of(pid: &[u8], class: &[u8]) -> Seen {
    Seen {
        pid: u32_at(pid, 0).filter(|p| *p != 0),
        class: class
            .split(|b| *b == 0)
            .filter(|s| !s.is_empty())
            .map(|s| String::from_utf8_lossy(s).into_owned())
            .collect(),
    }
}

/// An X connection that reads the window in front.
pub struct X {
    sock: UnixStream,
    seq: u16,
    root: u32,
    active: u32,
    pid: u32,
    class: u32,
    /// The window manager names the active window (EWMH).
    pub tells: bool,
    /// `_NET_ACTIVE_WINDOW` changed since it was read last.
    stale: bool,
    last: Option<(u32, Seen)>,
}

fn connect_socket(n: u32) -> std::io::Result<UnixStream> {
    let path = format!("/tmp/.X11-unix/X{n}");
    UnixStream::connect(&path).or_else(|e| {
        use std::os::linux::net::SocketAddrExt;
        let addr = std::os::unix::net::SocketAddr::from_abstract_name(path.as_bytes())?;
        UnixStream::connect_addr(&addr).map_err(|_| e)
    })
}

fn xauthority() -> Option<Vec<u8>> {
    let path = std::env::var_os("XAUTHORITY")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".Xauthority")))?;
    std::fs::read(path).ok()
}

impl X {
    /// The display of `DISPLAY`, or `None`: no X here, or it refused.
    pub fn connect() -> Option<Self> {
        let n = display_number(&std::env::var("DISPLAY").ok()?)?;
        let host = std::fs::read_to_string("/proc/sys/kernel/hostname").unwrap_or_default();
        let cookie = xauthority().and_then(|f| cookie(&f, host.trim(), n));
        Self::over(connect_socket(n).ok()?, cookie.as_deref())
    }

    /// The setup and the first questions over `sock`.
    pub fn over(mut sock: UnixStream, cookie: Option<&[u8]>) -> Option<Self> {
        sock.set_read_timeout(Some(DEADLINE)).ok()?;
        sock.set_write_timeout(Some(DEADLINE)).ok()?;
        sock.write_all(&setup_request(cookie)).ok()?;
        let mut head = [0u8; 8];
        sock.read_exact(&mut head).ok()?;
        let mut body = vec![0u8; usize::from(u16_at(&head, 6)?) * 4];
        sock.read_exact(&mut body).ok()?;
        if head[0] != 1 {
            return None;
        }
        let mut x = Self {
            sock,
            seq: 0,
            root: root_of(&body)?,
            active: 0,
            pid: 0,
            class: 67, // WM_CLASS, predefined
            tells: false,
            stale: true,
            last: None,
        };
        x.active = x.atom("_NET_ACTIVE_WINDOW")?;
        x.pid = x.atom("_NET_WM_PID")?;
        let supported = x.atom("_NET_SUPPORTED")?;
        let list = x.property(x.root, supported, 2048)?.unwrap_or_default();
        x.tells = list
            .as_chunks::<4>()
            .0
            .iter()
            .any(|c| u32::from_le_bytes(*c) == x.active);
        let root = x.root;
        let mut req = vec![2, 0];
        req.extend(4u16.to_le_bytes());
        req.extend(root.to_le_bytes());
        req.extend(0x800u32.to_le_bytes());
        req.extend(PROPERTY_CHANGE.to_le_bytes());
        x.send(&req)?;
        Some(x)
    }

    fn send(&mut self, req: &[u8]) -> Option<u16> {
        self.sock.write_all(req).ok()?;
        self.seq = self.seq.wrapping_add(1);
        Some(self.seq)
    }

    /// One message: 32 bytes, and what a reply carries after them.
    fn message(&mut self) -> Option<Vec<u8>> {
        self.message_from(Vec::new())
    }

    /// [`Self::message`], of which `got` came already.
    fn message_from(&mut self, got: Vec<u8>) -> Option<Vec<u8>> {
        let mut m = got;
        let at = m.len();
        m.resize(32, 0);
        self.sock.read_exact(&mut m[at..]).ok()?;
        if m[0] == 1 || m[0] & 0x7f == 35 {
            let more = u32_at(&m, 4)? as usize * 4;
            let at = m.len();
            m.resize(at + more, 0);
            self.sock.read_exact(&mut m[at..]).ok()?;
        }
        Some(m)
    }

    fn note(&mut self, m: &[u8]) {
        if m[0] & 0x7f == PROPERTY_NOTIFY && u32_at(m, 8) == Some(self.active) {
            self.stale = true;
        }
    }

    /// The answer to request `seq`: `Ok(reply)`, `Err(())` when refused; `None`: the connection
    /// is gone. Events on the way are noted.
    fn reply(&mut self, seq: u16) -> Option<Result<Vec<u8>, ()>> {
        loop {
            let m = self.message()?;
            match m[0] {
                0 | 1 if u16_at(&m, 2) == Some(seq) => {
                    return Some(if m[0] == 1 { Ok(m) } else { Err(()) });
                }
                0 | 1 => {}
                _ => self.note(&m),
            }
        }
    }

    fn atom(&mut self, name: &str) -> Option<u32> {
        let mut req = vec![16, 0];
        req.extend(((8 + name.len() + pad(name.len())) as u16 / 4).to_le_bytes());
        req.extend((name.len() as u16).to_le_bytes());
        req.extend([0, 0]);
        req.extend(name.as_bytes());
        req.extend(std::iter::repeat_n(0, pad(name.len())));
        let seq = self.send(&req)?;
        u32_at(&self.reply(seq)?.ok()?, 8)
    }

    /// Property `prop` of `window` (at most `words` 32-bit words). `Some(None)`: refused (the
    /// window went), `None`: the connection is gone.
    fn property(&mut self, window: u32, prop: u32, words: u32) -> Option<Option<Vec<u8>>> {
        let mut req = vec![20, 0];
        req.extend(6u16.to_le_bytes());
        for v in [window, prop, ANY, 0, words] {
            req.extend(v.to_le_bytes());
        }
        let seq = self.send(&req)?;
        Some(self.reply(seq)?.ok().map(|r| {
            let format = usize::from(r[1]);
            let n = u32_at(&r, 16).unwrap_or(0) as usize * format / 8;
            r.get(32..32 + n).unwrap_or_default().to_vec()
        }))
    }

    /// Events that came since the last look, without waiting.
    fn drain(&mut self) -> Option<()> {
        // At most this many a look: a desktop that floods the root with changes cannot hold it.
        for _ in 0..256 {
            self.sock.set_nonblocking(true).ok()?;
            let mut first = [0u8; 32];
            let got = self.sock.read(&mut first);
            self.sock.set_nonblocking(false).ok()?;
            let n = match got {
                Ok(0) => return None,
                Ok(n) => n,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => return Some(()),
                Err(_) => return None,
            };
            let m = self.message_from(first[..n].to_vec())?;
            self.note(&m);
        }
        // Still more: read the window again rather than trust the cache.
        self.stale = true;
        Some(())
    }

    /// The X window in front (0: none, a Wayland window has the focus) and what it says of
    /// itself. Read again only after `_NET_ACTIVE_WINDOW` changed. `None`: the connection is gone.
    pub fn front(&mut self) -> Option<(u32, Seen)> {
        self.drain()?;
        if !self.stale
            && let Some(last) = &self.last
        {
            return Some(last.clone());
        }
        self.stale = false;
        let (root, active) = (self.root, self.active);
        let w = self
            .property(root, active, 1)?
            .and_then(|v| u32_at(&v, 0))
            .unwrap_or(0);
        let seen = if w == 0 {
            Seen::default()
        } else {
            let pid = self.property(w, self.pid, 1)?.unwrap_or_default();
            let class = self.property(w, self.class, 64)?.unwrap_or_default();
            seen_of(&pid, &class)
        };
        self.last = Some((w, seen));
        self.last.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn displays_of_this_host_only() {
        assert_eq!(display_number(":0"), Some(0));
        assert_eq!(display_number(":1.0"), Some(1));
        assert_eq!(display_number("unix:2"), Some(2));
        assert_eq!(display_number("example.org:0"), None);
        assert_eq!(display_number(""), None);
        assert_eq!(display_number(":x"), None);
    }

    fn entry(family: u16, addr: &str, num: &str, name: &str, data: &[u8]) -> Vec<u8> {
        let mut out = family.to_be_bytes().to_vec();
        for f in [addr.as_bytes(), num.as_bytes(), name.as_bytes(), data] {
            out.extend((f.len() as u16).to_be_bytes());
            out.extend(f);
        }
        out
    }

    #[test]
    fn the_cookie_of_this_host_and_display() {
        let file = [
            entry(256, "other", "0", "MIT-MAGIC-COOKIE-1", b"no"),
            entry(256, "here", "1", "MIT-MAGIC-COOKIE-1", b"one"),
            entry(256, "here", "0", "XDM-AUTHORIZATION-1", b"xdm"),
            entry(256, "here", "0", "MIT-MAGIC-COOKIE-1", b"yes"),
        ]
        .concat();
        assert_eq!(cookie(&file, "here", 0).as_deref(), Some(&b"yes"[..]));
        assert_eq!(cookie(&file, "here", 1).as_deref(), Some(&b"one"[..]));
        assert_eq!(cookie(&file, "here", 5), None);
        // KWin's XWayland: any host, any display.
        let wild = entry(0xffff, "", "", "MIT-MAGIC-COOKIE-1", b"kwin");
        assert_eq!(cookie(&wild, "here", 3).as_deref(), Some(&b"kwin"[..]));
        // Cut short: nothing, no panic.
        assert_eq!(cookie(&file[..file.len() - 2], "here", 0), None);
    }

    #[test]
    fn the_setup_is_padded_to_words() {
        let r = setup_request(Some(&[1; 16]));
        assert_eq!(&r[..6], &[b'l', 0, 11, 0, 0, 0]);
        assert_eq!(u16_at(&r, 6), Some(18));
        assert_eq!(r.len(), 12 + 20 + 16);
        assert_eq!(setup_request(None).len(), 12);
    }

    #[test]
    fn the_root_after_vendor_and_formats() {
        let mut b = vec![0u8; 32];
        b[16] = 5; // vendor "Xorg!" padded to 8
        b[21] = 2; // two formats
        b.extend(b"Xorg!\0\0\0");
        b.extend([0u8; 16]);
        b.extend(0x1234u32.to_le_bytes());
        assert_eq!(root_of(&b), Some(0x1234));
        assert_eq!(root_of(&b[..40]), None);
    }

    #[test]
    fn pid_and_class_as_the_window_carries_them() {
        let s = seen_of(
            &4242u32.to_le_bytes(),
            b"starcitizen.exe\0starcitizen.exe\0",
        );
        assert_eq!(s.pid, Some(4242));
        assert_eq!(s.class, ["starcitizen.exe", "starcitizen.exe"]);
        assert_eq!(seen_of(&[], b""), Seen::default());
        assert_eq!(seen_of(&0u32.to_le_bytes(), b"\0").pid, None);
    }

    /// A stand-in X server: answers the setup, three atoms, the root's list, and then each
    /// GetProperty from `answers` in turn (`None`: refused, as for a window that went). Says
    /// what it was asked.
    fn server(
        mut s: UnixStream,
        answers: Vec<Option<Vec<u8>>>,
        events: std::sync::mpsc::Receiver<()>,
    ) -> Vec<u8> {
        let mut asked = Vec::new();
        let mut head = [0u8; 12];
        s.read_exact(&mut head).unwrap();
        let (name, data) = (
            usize::from(u16_at(&head, 6).unwrap()),
            usize::from(u16_at(&head, 8).unwrap()),
        );
        let mut rest = vec![0u8; name + pad(name) + data + pad(data)];
        s.read_exact(&mut rest).unwrap();
        let mut body = vec![0u8; 32];
        body.extend(0x100u32.to_le_bytes());
        let mut reply = vec![1, 0, 11, 0, 0, 0];
        reply.extend(((body.len() / 4) as u16).to_le_bytes());
        reply.extend(&body);
        s.write_all(&reply).unwrap();
        let (mut seq, mut answers) = (0u16, answers.into_iter());
        let atoms = [301u32, 302, 303]; // active, pid, supported
        s.set_read_timeout(Some(Duration::from_millis(50))).unwrap();
        loop {
            if events.try_recv().is_ok() {
                let mut e = vec![PROPERTY_NOTIFY, 0];
                e.extend(seq.to_le_bytes());
                e.extend(0x100u32.to_le_bytes());
                e.extend(301u32.to_le_bytes());
                e.resize(32, 0);
                s.write_all(&e).unwrap();
            }
            let mut h = [0u8; 4];
            match s.read_exact(&mut h) {
                Ok(()) => {}
                Err(e)
                    if e.kind() == std::io::ErrorKind::WouldBlock
                        || e.kind() == std::io::ErrorKind::TimedOut =>
                {
                    continue;
                }
                Err(_) => return asked,
            }
            let mut more = vec![0u8; usize::from(u16_at(&h, 2).unwrap()) * 4 - 4];
            s.read_exact(&mut more).unwrap();
            seq = seq.wrapping_add(1);
            asked.push(h[0]);
            let mut out = vec![1, 32];
            out.extend(seq.to_le_bytes());
            match h[0] {
                16 => {
                    out.extend(0u32.to_le_bytes());
                    out.extend(atoms[(seq - 1) as usize].to_le_bytes());
                }
                20 if seq == 4 => {
                    let list: Vec<u8> = [9u32, 301].iter().flat_map(|a| a.to_le_bytes()).collect();
                    out.extend(2u32.to_le_bytes());
                    out.extend([0u8; 8]);
                    out.extend(2u32.to_le_bytes());
                    out.resize(32, 0);
                    out.extend(list);
                }
                20 => match answers.next().flatten() {
                    Some(v) => {
                        let words = v.len().div_ceil(4);
                        if v.len() % 4 != 0 || v.len() < 4 {
                            out[1] = 8;
                        }
                        out.extend((words as u32).to_le_bytes());
                        out.extend([0u8; 8]);
                        let n = if out[1] == 8 { v.len() } else { v.len() / 4 };
                        out.extend((n as u32).to_le_bytes());
                        out.resize(32, 0);
                        out.extend(&v);
                        out.resize(32 + words * 4, 0);
                    }
                    None => {
                        out = vec![0, 3];
                        out.extend(seq.to_le_bytes());
                        out.resize(32, 0);
                    }
                },
                _ => continue,
            }
            out.resize(out.len().max(32), 0);
            s.write_all(&out).unwrap();
        }
    }

    #[test]
    fn it_reads_the_window_in_front_and_again_only_after_a_change() {
        let (a, b) = UnixStream::pair().unwrap();
        let (tell, events) = std::sync::mpsc::channel();
        let answers = vec![
            Some(0x0040_0001u32.to_le_bytes().to_vec()),
            Some(4242u32.to_le_bytes().to_vec()),
            Some(b"starcitizen.exe\0starcitizen.exe\0".to_vec()),
            // After the change: the window went before its pid was read.
            Some(0x0040_0002u32.to_le_bytes().to_vec()),
            None,
            None,
            // Then a Wayland window has the focus.
            Some(0u32.to_le_bytes().to_vec()),
        ];
        let srv = std::thread::spawn(move || server(b, answers, events));
        let mut x = X::over(a, Some(b"cookie")).expect("the setup");
        assert!(x.tells, "_NET_ACTIVE_WINDOW is in _NET_SUPPORTED");
        let (w, seen) = x.front().unwrap();
        assert_eq!(w, 0x0040_0001);
        assert_eq!(
            seen,
            Seen {
                pid: Some(4242),
                class: vec!["starcitizen.exe".into(), "starcitizen.exe".into()]
            }
        );
        // No change: the cache, no question.
        assert_eq!(x.front().unwrap().0, 0x0040_0001);
        tell.send(()).unwrap();
        std::thread::sleep(Duration::from_millis(120));
        let (w, seen) = x.front().unwrap();
        assert_eq!(
            (w, seen),
            (0x0040_0002, Seen::default()),
            "refused: no pid, no class"
        );
        tell.send(()).unwrap();
        std::thread::sleep(Duration::from_millis(120));
        assert_eq!(x.front().unwrap(), (0, Seen::default()));
        drop(x);
        // Atoms, the list, the event mask (no reply), then 3 + 3 + 1 properties: no more.
        assert_eq!(
            srv.join().unwrap(),
            [16, 16, 16, 20, 2, 20, 20, 20, 20, 20, 20, 20]
        );
    }

    #[test]
    fn a_server_that_refuses_or_says_nothing_gives_no_connection() {
        let (a, mut b) = UnixStream::pair().unwrap();
        let t = std::thread::spawn(move || {
            let mut head = [0u8; 12];
            b.read_exact(&mut head).unwrap();
            let mut no = vec![0u8, 4, 11, 0, 0, 0, 1, 0];
            no.extend(b"no!!");
            b.write_all(&no).unwrap();
            b
        });
        assert!(X::over(a, None).is_none());
        let _ = t.join();
        let (a, _quiet) = UnixStream::pair().unwrap();
        let t0 = std::time::Instant::now();
        assert!(X::over(a, None).is_none());
        assert!(t0.elapsed() < Duration::from_secs(2), "the deadline holds");
    }
}
