//! Which program is in front. Windows can say; Wayland tells no one, and X11 is not asked.

/// Whether [`window`] can tell here.
pub const CAN_TELL: bool = cfg!(windows);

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

/// The process id of the program in front. Should the overlay's `own` window ever get there, it is
/// the program `before` it: hidden for that, the overlay would come and go for ever.
pub fn program(seen: Option<(isize, u32)>, own: Option<isize>, before: Option<u32>) -> Option<u32> {
    match seen {
        Some((w, _)) if Some(w) == own => before,
        other => other.map(|(_, pid)| pid),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_overlay_in_front_counts_as_the_program_before_it_and_the_app_does_not() {
        let (game, overlay, app) = ((10, 7), (20, 99), (30, 99));
        let own = Some(overlay.0);
        assert_eq!(program(Some(game), own, None), Some(7));
        assert_eq!(program(Some(overlay), own, Some(7)), Some(7));
        assert_eq!(program(Some(app), own, Some(7)), Some(99), "same process");
        assert_eq!(program(None, own, Some(7)), None);
        assert_eq!(program(Some(overlay), None, Some(7)), Some(99));
    }
}
