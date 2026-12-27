//! Which program is in front. Windows says. On KDE Plasma (Wayland) KWin says, through a script
//! it runs while the game runs ([`kwin`]): it sees native Wayland windows, a game under a Wayland
//! Wine among them. Elsewhere on Linux, and when that fails, the X server says which X window has
//! the focus (the game under Proton is one, also on a Wayland desktop), and none while a Wayland
//! window has it ([`x11`]). Where none of it can be told the overlay stays shown.

#[cfg(target_os = "linux")]
pub mod kwin;
#[cfg(target_os = "linux")]
pub mod x11;

/// Whether this build may tell, before the desktop was asked ([`Watch::can_tell`] knows).
pub const CAN_TELL: bool = cfg!(any(windows, target_os = "linux"));

/// The window class Wine gives a window of `StarCitizen.exe` (instance and class alike).
pub const GAME_CLASS: &str = "starcitizen.exe";

/// A window name (X class, Wayland app id) that is the game's, in any case.
pub fn is_game_name(n: &str) -> bool {
    n.eq_ignore_ascii_case(GAME_CLASS) || n.eq_ignore_ascii_case("starcitizen")
}

/// Whether the window KWin reports in front is the game's: `None` for the overlay's own window
/// (the program before it). The app's other windows count as other windows. The game's: a
/// process [`starorg_core::running::scan`] found, or a class or app id of the game's exe. No
/// window (the desktop has the focus): not the game.
#[cfg(target_os = "linux")]
pub fn kwin_is_game(a: &kwin::Active, game: &[u32], me: u32) -> Option<bool> {
    if a.overlay && a.pid == Some(me) {
        return None;
    }
    Some(a.pid.is_some_and(|p| game.contains(&p)) || a.names.iter().any(|n| is_game_name(n)))
}

/// The window in front and its process id.
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn window() -> Option<(isize, u32)> {
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    let mut pid = 0;
    // SAFETY: no arguments; the handle may be null or go stale, which the next call reports by
    // leaving `pid` at 0.
    let window = unsafe { GetForegroundWindow() };
    // SAFETY: `pid` lives until the call returns.
    unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    (pid != 0).then_some((window.0 as isize, pid))
}

#[cfg(not(windows))]
pub fn window() -> Option<(isize, u32)> {
    None
}

/// Whether the X window in front is the game's: `None` when it is the app's own (the overlay on
/// an X desktop), which counts as the program before it. Window 0: a Wayland window has the
/// focus, never the game's. The game's: a process [`starorg_core::running::scan`] found
/// (`_NET_WM_PID` is the Wine process of `StarCitizen.exe`), or, where pids do not match (a
/// sandboxed Steam has its own pid namespace), the class Wine gives it.
#[cfg(target_os = "linux")]
pub fn x_is_game(window: u32, seen: &x11::Seen, game: &[u32], me: u32) -> Option<bool> {
    if window == 0 {
        return Some(false);
    }
    if seen.pid == Some(me) {
        return None;
    }
    Some(seen.pid.is_some_and(|p| game.contains(&p)) || seen.class.iter().any(|c| is_game_name(c)))
}

/// The desktop's word on the window in front, kept between looks.
#[derive(Default)]
pub struct Watch {
    /// KWin's script, on KDE Plasma (Wayland): asked first.
    #[cfg(target_os = "linux")]
    kwin: Option<kwin::Kwin>,
    /// KWin's script failed (or there is no KWin): not tried again before this.
    #[cfg(target_os = "linux")]
    kwin_retry_at: Option<std::time::Instant>,
    #[cfg(target_os = "linux")]
    x: Option<x11::X>,
    /// The X server was asked: whether it can tell.
    #[cfg(target_os = "linux")]
    told: Option<bool>,
    /// A lost or refused connection is tried again from here on.
    #[cfg(target_os = "linux")]
    retry_at: Option<std::time::Instant>,
    /// The verdict of the last look, for the app's own window in front.
    before: Option<bool>,
}

#[cfg(target_os = "linux")]
const RETRY: std::time::Duration = std::time::Duration::from_secs(10);

impl Watch {
    /// Whether this desktop tells which window is in front.
    pub fn can_tell(&self) -> bool {
        #[cfg(target_os = "linux")]
        return self.kwin.is_some()
            || self.told.unwrap_or_else(|| {
                std::env::var("DISPLAY")
                    .ok()
                    .and_then(|d| x11::display_number(&d))
                    .is_some()
            })
            || (self.kwin_retry_at.is_none() && std::env::var_os("WAYLAND_DISPLAY").is_some());
        #[cfg(not(target_os = "linux"))]
        CAN_TELL
    }

    /// Whether the game is in front; `None`: it cannot be told now.
    #[cfg(target_os = "linux")]
    pub fn game_in_front(&mut self, game: &[u32], _own: Option<isize>) -> Option<bool> {
        let me = std::process::id();
        let now = std::time::Instant::now();
        // `x11`: the X server only (the nested proof reads both ways).
        let x_only = std::env::var_os("STARORG_FRONT_ROUTE").is_some_and(|r| r == "x11");
        if !x_only && self.kwin.is_none() && self.kwin_retry_at.is_none_or(|t| now >= t) {
            self.kwin = kwin::Kwin::start(me, super::TITLE);
            self.kwin_retry_at = self.kwin.is_none().then(|| now + RETRY);
        }
        if let Some(k) = self.kwin.as_mut() {
            if let Some(a) = k.front() {
                let now = kwin_is_game(&a, game, me).or(self.before);
                self.before = now;
                return now;
            }
            self.kwin = None;
            self.kwin_retry_at = Some(now + RETRY);
        }
        self.x_in_front(game, me)
    }

    #[cfg(target_os = "linux")]
    fn x_in_front(&mut self, game: &[u32], me: u32) -> Option<bool> {
        if self.x.is_none() {
            if self.retry_at.is_some_and(|t| std::time::Instant::now() < t) {
                return None;
            }
            self.x = x11::X::connect();
            self.told = Some(self.x.as_ref().is_some_and(|x| x.tells));
            if !self.told.unwrap_or(false) {
                self.x = None;
                self.retry_at = Some(std::time::Instant::now() + RETRY);
                return None;
            }
        }
        let Some((w, seen)) = self.x.as_mut()?.front() else {
            self.x = None;
            self.retry_at = Some(std::time::Instant::now() + RETRY);
            return None;
        };
        let now = x_is_game(w, &seen, game, me).or(self.before);
        self.before = now;
        now
    }

    #[cfg(not(target_os = "linux"))]
    pub fn game_in_front(&mut self, game: &[u32], own: Option<isize>) -> Option<bool> {
        let now = win_is_game(window(), own, self.before, game);
        self.before = now;
        now
    }

    /// Not watched now (the game ended, the switch is off): the connection goes.
    pub fn let_go(&mut self) {
        #[cfg(target_os = "linux")]
        {
            // Dropping it unloads KWin's script.
            self.kwin = None;
            self.kwin_retry_at = None;
            self.x = None;
            self.retry_at = None;
        }
        self.before = None;
    }
}

/// Give the front back to window `to`, when `own` has it.
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn give_back(own: Option<isize>, to: Option<isize>) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow;
    if let (Some((now, _)), Some(to)) = (window(), to)
        && Some(now) == own
    {
        // SAFETY: a window handle; one that went stale is refused.
        let _ = unsafe { SetForegroundWindow(HWND(to as _)) };
    }
}

/// The desktop does it as the window goes.
#[cfg(not(windows))]
pub fn give_back(_own: Option<isize>, _to: Option<isize>) {}

/// Whether the window in front (Windows: handle and process id) is the game's. Should the
/// overlay's `own` window ever get there, it is the program `before` it: hidden for that, the
/// overlay would come and go for ever. No window in front: not the game.
pub fn win_is_game(
    seen: Option<(isize, u32)>,
    own: Option<isize>,
    before: Option<bool>,
    game: &[u32],
) -> Option<bool> {
    match seen {
        Some((w, _)) if Some(w) == own => before,
        Some((_, pid)) => Some(game.contains(&pid)),
        None => Some(false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_overlay_in_front_counts_as_the_program_before_it_and_the_app_does_not() {
        let (game, overlay, app) = ((10, 7), (20, 99), (30, 99));
        let (own, pids) = (Some(overlay.0), [7]);
        assert_eq!(win_is_game(Some(game), own, None, &pids), Some(true));
        assert_eq!(
            win_is_game(Some(overlay), own, Some(true), &pids),
            Some(true)
        );
        assert_eq!(
            win_is_game(Some(app), own, Some(true), &pids),
            Some(false),
            "same process"
        );
        assert_eq!(win_is_game(None, own, Some(true), &pids), Some(false));
        assert_eq!(
            win_is_game(Some(overlay), None, Some(true), &pids),
            Some(false)
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn an_x_window_is_the_games_by_its_process_or_by_wines_class() {
        use x11::Seen;
        let me = 500;
        let seen = |pid: Option<u32>, class: &[&str]| Seen {
            pid,
            class: class.iter().map(|c| (*c).to_owned()).collect(),
        };
        let game = [4242, 4243];
        // Proton: the Wine process of StarCitizen.exe owns the window.
        assert_eq!(
            x_is_game(
                7,
                &seen(Some(4242), &["starcitizen.exe", "starcitizen.exe"]),
                &game,
                me
            ),
            Some(true)
        );
        // A sandboxed Steam: another pid namespace, Wine's class still says it.
        assert_eq!(
            x_is_game(
                7,
                &seen(Some(12), &["StarCitizen.exe", "StarCitizen.exe"]),
                &game,
                me
            ),
            Some(true)
        );
        assert_eq!(
            x_is_game(7, &seen(None, &["starcitizen.exe"]), &game, me),
            Some(true)
        );
        // The RSI Launcher, a browser under XWayland, Steam: not the game.
        assert_eq!(
            x_is_game(
                7,
                &seen(Some(9), &["rsi launcher.exe", "rsi launcher.exe"]),
                &game,
                me
            ),
            Some(false)
        );
        assert_eq!(
            x_is_game(7, &seen(Some(9), &["Navigator", "firefox"]), &game, me),
            Some(false)
        );
        assert_eq!(x_is_game(7, &seen(None, &[]), &game, me), Some(false));
        // A Wayland window has the focus: no X window in front.
        assert_eq!(x_is_game(0, &Seen::default(), &game, me), Some(false));
        // KDE Plasma names its own stand-in (0x200000) while a Wayland window has the focus: a
        // window with neither pid nor class. Another window, also when that is a Wayland game.
        assert_eq!(
            x_is_game(0x20_0000, &Seen::default(), &game, me),
            Some(false)
        );
        // The app's own X window (the overlay on an X desktop): the program before it.
        assert_eq!(
            x_is_game(7, &seen(Some(me), &["starorg-codex"]), &game, me),
            None
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_window_kwin_reports_is_the_games_by_its_process_class_or_app_id() {
        use kwin::Active;
        let me = 500;
        let game = [4242];
        let a = |pid: Option<u32>, names: &[&str], overlay: bool| Active {
            pid,
            names: names.iter().map(|n| (*n).to_owned()).collect(),
            overlay,
        };
        // A Wayland Wine: the process scan() found; or its app id.
        assert_eq!(
            kwin_is_game(&a(Some(4242), &[], false), &game, me),
            Some(true)
        );
        assert_eq!(
            kwin_is_game(&a(Some(77), &["StarCitizen.exe"], false), &game, me),
            Some(true)
        );
        assert_eq!(
            kwin_is_game(&a(Some(77), &["", "starcitizen"], false), &game, me),
            Some(true)
        );
        // Proton under XWayland, as KWin sees it: Wine's class.
        assert_eq!(
            kwin_is_game(
                &a(Some(77), &["starcitizen.exe", "starcitizen.exe"], false),
                &game,
                me
            ),
            Some(true)
        );
        // Other windows; the desktop with the focus.
        assert_eq!(
            kwin_is_game(
                &a(Some(9), &["firefox", "firefox", "firefox"], false),
                &game,
                me
            ),
            Some(false)
        );
        assert_eq!(
            kwin_is_game(&a(Some(9), &["rsi launcher.exe"], false), &game, me),
            Some(false)
        );
        assert_eq!(kwin_is_game(&Active::default(), &game, me), Some(false));
        // The overlay's own window: the program before it. The app's main window: another one.
        assert_eq!(
            kwin_is_game(&a(Some(me), &["starorg-codex"], true), &game, me),
            None
        );
        assert_eq!(
            kwin_is_game(&a(Some(me), &["starorg-codex"], false), &game, me),
            Some(false)
        );
        // Another process cannot pass for the overlay.
        assert_eq!(kwin_is_game(&a(Some(9), &[], true), &game, me), Some(false));
    }
}
