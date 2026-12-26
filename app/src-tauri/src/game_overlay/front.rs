//! Which program is in front. Windows can say; Wayland tells no one, and X11 is not asked.

/// Whether [`process`] can tell here.
pub const CAN_TELL: bool = cfg!(windows);

/// The process id of the window in front.
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn process() -> Option<u32> {
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    let mut pid = 0;
    // SAFETY: no arguments; the handle may be null or go stale, which the next call reports by
    // leaving `pid` at 0.
    let window = unsafe { GetForegroundWindow() };
    // SAFETY: `pid` lives until the call returns.
    unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    (pid != 0).then_some(pid)
}

#[cfg(not(windows))]
pub fn process() -> Option<u32> {
    None
}
