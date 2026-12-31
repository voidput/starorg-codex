//! System tray, close/minimize to tray and start minimized (Settings -> Look and window).
//!
//! The switches are `[window]` in `config.toml` (`starorg_core::config::WindowPrefs`),
//! all off by default: then there is no tray icon and the window behaves as it always did.
//! The icon exists only while at least one switch is on, the game overlay's switch is on (its
//! menu has the overlay's Show/Hide), or the app was started with [`MINIMIZED_FLAG`]; it is added
//! and removed when they change, no restart needed. An icon there for the overlay alone changes
//! nothing of what closing or minimizing the window does.
//!
//! The window must never become unreachable. Hiding happens only while the icon is there, and
//! when it cannot be made (Linux without an AppIndicator library or without a tray in the
//! panel, or any build error) close quits, minimize minimizes and "Start minimized" starts
//! minimized to the taskbar. "Start minimized" can also be asked for on the taskbar
//! (`start_to_taskbar`), with or without a tray. A failed icon never panics the app: the Linux library is looked
//! for before it is loaded, and the build runs under `catch_unwind` on the main thread.
//!
//! Like the native dialogs, the backend exists before the Tauri app, so the app puts its
//! [`TrayHost`] into a [`TraySlot`] the backend shares.

use starorg_core::config::WindowPrefs;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

/// Command-line flag: start without showing the window, once, whatever the setting says.
pub const MINIMIZED_FLAG: &str = "--minimized";

/// The app was started with [`MINIMIZED_FLAG`].
pub fn minimized_flag(args: &[std::ffi::OsString]) -> bool {
    args.iter().skip(1).any(|a| a == MINIMIZED_FLAG)
}

/// What the backend asks of the app shell.
pub trait TrayHost: Send + Sync {
    /// Make the tray icon match `prefs`. Returns whether a tray can be shown here.
    fn apply(&self, prefs: WindowPrefs) -> bool;
    /// Whether a tray can be shown here (an icon is there, or one could be made).
    fn available(&self) -> bool;
}

/// Set once in the Tauri `setup` hook; shared with the backend. Empty (tests, the browser
/// mock): nothing to do and a tray counts as available.
#[derive(Default, Clone)]
pub struct TraySlot(Arc<OnceLock<Box<dyn TrayHost>>>);

impl TraySlot {
    pub fn set(&self, h: impl TrayHost + 'static) {
        let _ = self.0.set(Box::new(h));
    }

    pub fn get(&self) -> Option<&dyn TrayHost> {
        self.0.get().map(|b| b.as_ref())
    }

    pub fn apply(&self, prefs: WindowPrefs) -> bool {
        self.get().is_none_or(|h| h.apply(prefs))
    }

    pub fn available(&self) -> bool {
        self.get().is_none_or(|h| h.available())
    }
}

/// The window's label in `tauri.conf.json`.
const MAIN: &str = "main";
const TRAY_ID: &str = "starorg-tray";
const MENU_SHOW: &str = "starorg-tray-show";
const MENU_QUIT: &str = "starorg-tray-quit";
const MENU_OVERLAY: &str = "starorg-tray-overlay";

/// The menu's "Game overlay" item as the game overlay's status asks for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverlayItem {
    pub text: &'static str,
    /// It does what `--overlay toggle` does now. The tray never turns the overlay's switch on:
    /// that is the player's consent, given in the app.
    pub enabled: bool,
    /// Not hidden by the player.
    pub checked: bool,
}

/// [`OverlayItem`] of a status of the game overlay.
pub fn overlay_item(st: &crate::contract::game_overlay::GameOverlayStatus) -> OverlayItem {
    use crate::game_overlay::plan::NotShown;
    let (text, enabled) = match st.reason {
        _ if !st.prefs.enabled => ("Game overlay (off in the app)", false),
        Some(NotShown::Stopped) => ("Game overlay (stopped, restart the app)", false),
        Some(NotShown::GameNotRunning) => ("Game overlay (waiting for the game)", false),
        Some(NotShown::TelemetryOff) => ("Game overlay (Live telemetry is off)", false),
        Some(NotShown::NoDesign) => ("Game overlay (no overlay chosen)", false),
        Some(NotShown::LibraryMissing) => ("Game overlay (needs gtk-layer-shell)", false),
        Some(NotShown::LibraryTooOld) => ("Game overlay (gtk-layer-shell is too old)", false),
        Some(NotShown::DesktopCannot) => ("Game overlay (not on this desktop)", false),
        Some(NotShown::PageFailed | NotShown::Error) => {
            ("Game overlay (failed, try again in the app)", false)
        }
        _ => ("Game overlay", true),
    };
    OverlayItem {
        text,
        enabled,
        checked: enabled && st.reason != Some(NotShown::Hidden),
    }
}

/// The switches as the window events read them, plus what the tray is doing.
#[derive(Default)]
pub struct TrayState {
    prefs: Mutex<WindowPrefs>,
    /// Started with [`MINIMIZED_FLAG`]: the icon stays for this run.
    flag: bool,
    /// The icon is there now.
    icon: AtomicBool,
    /// Building the icon panicked (a library that cannot load): never tried again.
    broken: AtomicBool,
    /// "Quit" from the tray menu: closing must not be turned into hiding.
    quitting: AtomicBool,
    /// The game overlay's switch is on: an icon for its menu item.
    overlay_on: AtomicBool,
    /// The "Game overlay" item as it is drawn now.
    overlay: Mutex<Option<OverlayItem>>,
    /// The start on the taskbar: 1 from its minimize until the window reports it, 2 until the
    /// window comes back. "Minimize to tray" leaves the window on the taskbar meanwhile.
    on_taskbar: AtomicU8,
}

/// What [`TrayState`] decides, kept apart from Tauri so it can be tested.
impl TrayState {
    pub fn new(prefs: WindowPrefs, flag: bool) -> Self {
        TrayState {
            prefs: Mutex::new(prefs),
            flag,
            ..Default::default()
        }
    }

    fn prefs(&self) -> WindowPrefs {
        *self.prefs.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn set_prefs(&self, p: WindowPrefs) {
        *self.prefs.lock().unwrap_or_else(|p| p.into_inner()) = p;
    }

    /// An icon is wanted: a switch is on, the game overlay's too, or the flag was given.
    pub fn wants_icon(&self) -> bool {
        self.flag || self.prefs().any() || self.overlay_on.load(Ordering::SeqCst)
    }

    /// A new status of the game overlay: whether the icon must come or go, and the item to draw
    /// when it changed.
    pub fn overlay_status(
        &self,
        st: &crate::contract::game_overlay::GameOverlayStatus,
    ) -> (bool, Option<OverlayItem>) {
        let on = st.prefs.enabled;
        let icon_changes = self.overlay_on.swap(on, Ordering::SeqCst) != on;
        let item = overlay_item(st);
        let mut drawn = self.overlay.lock().unwrap_or_else(|p| p.into_inner());
        let changed = drawn.as_ref() != Some(&item);
        *drawn = Some(item.clone());
        (icon_changes, changed.then_some(item))
    }

    fn overlay_now(&self) -> OverlayItem {
        self.overlay
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
            .unwrap_or(OverlayItem {
                text: "Game overlay (off in the app)",
                enabled: false,
                checked: false,
            })
    }

    fn has_icon(&self) -> bool {
        self.icon.load(Ordering::SeqCst)
    }

    /// Closing the window hides it (only while the icon is there to bring it back).
    pub fn close_hides(&self) -> bool {
        self.prefs().close_to_tray && self.has_icon() && !self.quitting.load(Ordering::SeqCst)
    }

    /// Minimizing the window hides it (only while the icon is there).
    pub fn minimize_hides(&self) -> bool {
        self.prefs().minimize_to_tray && self.has_icon()
    }

    /// The window was resized, minimized (or not) now: whether to hide it in the tray. The
    /// app's own start on the taskbar is no minimize of the player's.
    fn resized(&self, minimized: bool) -> bool {
        match (self.on_taskbar.load(Ordering::SeqCst), minimized) {
            (0, _) => minimized && self.minimize_hides(),
            (at, true) => {
                if at == 1 {
                    self.on_taskbar.store(2, Ordering::SeqCst);
                }
                false
            }
            (at, false) => {
                if at == 2 {
                    self.on_taskbar.store(0, Ordering::SeqCst);
                }
                false
            }
        }
    }

    /// How the window starts.
    pub fn start(&self) -> Start {
        if !(self.flag || self.prefs().start_minimized) {
            Start::Shown
        } else if self.has_icon() && !self.prefs().start_to_taskbar {
            Start::Tray
        } else {
            Start::Taskbar
        }
    }
}

/// How the window starts (see [`TrayState::start`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Start {
    Shown,
    /// Hidden; the tray icon brings it back.
    Tray,
    /// No tray here, or asked for: minimized to the taskbar.
    Taskbar,
}

/// Can this desktop show a tray icon at all? Linux: an AppIndicator library must be there
/// (tray-icon loads it with `dlopen` and panics without it) and something in the session must
/// show StatusNotifierItem icons (else the icon is invisible on GNOME without the extension).
/// Windows and macOS always have a tray.
pub fn platform_has_tray() -> bool {
    #[cfg(target_os = "linux")]
    {
        linux::appindicator_present() && linux::status_notifier_watcher()
    }
    #[cfg(not(target_os = "linux"))]
    {
        true
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use std::path::{Path, PathBuf};

    /// The names tray-icon (libappindicator-sys) loads, in its order.
    pub(super) const LIBS: &[&str] = &["libayatana-appindicator3.so.1", "libappindicator3.so.1"];

    pub(super) fn appindicator_present() -> bool {
        let dirs = search_dirs(
            std::env::var_os("LD_LIBRARY_PATH").as_deref(),
            std::env::var_os("APPDIR").as_deref(),
            Path::new("/etc/ld.so.conf"),
        );
        found_in(&dirs, LIBS)
    }

    pub(super) fn found_in(dirs: &[PathBuf], libs: &[&str]) -> bool {
        dirs.iter().any(|d| libs.iter().any(|l| d.join(l).exists()))
    }

    /// Where the dynamic loader looks: `LD_LIBRARY_PATH`, an AppImage's own folders,
    /// `/etc/ld.so.conf` (with its `include`s) and the usual system folders.
    pub(super) fn search_dirs(
        ld_library_path: Option<&std::ffi::OsStr>,
        appdir: Option<&std::ffi::OsStr>,
        ld_so_conf: &Path,
    ) -> Vec<PathBuf> {
        let multiarch = format!("{}-linux-gnu", std::env::consts::ARCH);
        let mut out: Vec<PathBuf> = Vec::new();
        if let Some(p) = ld_library_path {
            out.extend(std::env::split_paths(p).filter(|p| !p.as_os_str().is_empty()));
        }
        if let Some(a) = appdir {
            let a = Path::new(a);
            for sub in ["usr/lib", "usr/lib64", "lib", "lib64"] {
                out.push(a.join(sub));
                out.push(a.join(sub).join(&multiarch));
            }
        }
        conf_dirs(ld_so_conf, 0, &mut out);
        for base in ["/lib", "/usr/lib", "/lib64", "/usr/lib64", "/usr/local/lib"] {
            out.push(PathBuf::from(base));
            out.push(Path::new(base).join(&multiarch));
        }
        out
    }

    /// Folders listed in an `ld.so.conf`-style file; `include` lines with a `*` in the file
    /// name are expanded in their folder.
    fn conf_dirs(file: &Path, depth: u32, out: &mut Vec<PathBuf>) {
        if depth > 4 {
            return;
        }
        let Ok(text) = std::fs::read_to_string(file) else {
            return;
        };
        for line in text.lines() {
            let line = line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            if let Some(pat) = line.strip_prefix("include") {
                for pat in pat.split_whitespace() {
                    let pat = match Path::new(pat) {
                        p if p.is_absolute() => p.to_path_buf(),
                        p => file.parent().unwrap_or(Path::new("/")).join(p),
                    };
                    for f in expand(&pat) {
                        conf_dirs(&f, depth + 1, out);
                    }
                }
            } else if line.starts_with('/') {
                out.push(PathBuf::from(line));
            }
        }
    }

    /// `dir/prefix*suffix` -> the matching files, sorted; a path without `*` as it is.
    fn expand(pat: &Path) -> Vec<PathBuf> {
        let name = pat
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let Some((pre, suf)) = name.split_once('*') else {
            return vec![pat.to_path_buf()];
        };
        let Some(dir) = pat.parent() else {
            return Vec::new();
        };
        let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| {
                let n = e.file_name().to_string_lossy().into_owned();
                n.len() >= pre.len() + suf.len() && n.starts_with(pre) && n.ends_with(suf)
            })
            .map(|e| e.path())
            .collect();
        v.sort();
        v
    }

    /// A StatusNotifierWatcher on the session bus: the panel shows AppIndicator icons.
    pub(super) fn status_notifier_watcher() -> bool {
        use dbus::blocking::Connection;
        let Ok(c) = Connection::new_session() else {
            return false;
        };
        let p = c.with_proxy(
            "org.freedesktop.DBus",
            "/org/freedesktop/DBus",
            std::time::Duration::from_millis(500),
        );
        let r: Result<(bool,), _> = p.method_call(
            "org.freedesktop.DBus",
            "NameHasOwner",
            ("org.kde.StatusNotifierWatcher",),
        );
        r.map(|(b,)| b).unwrap_or(false)
    }
}

/// The real host over the app handle.
pub struct TauriTray<R: tauri::Runtime> {
    app: tauri::AppHandle<R>,
    state: Arc<TrayState>,
}

impl<R: tauri::Runtime> TauriTray<R> {
    pub fn new(app: tauri::AppHandle<R>, state: Arc<TrayState>) -> Self {
        TauriTray { app, state }
    }
}

impl<R: tauri::Runtime> TrayHost for TauriTray<R> {
    fn apply(&self, prefs: WindowPrefs) -> bool {
        self.state.set_prefs(prefs);
        sync(&self.app, &self.state)
    }

    fn available(&self) -> bool {
        self.state.has_icon() || (!self.state.broken.load(Ordering::SeqCst) && platform_has_tray())
    }
}

/// Add or remove the icon to match the state, on the main thread (the setup hook is on it;
/// a settings command waits for it). Returns whether a tray can be shown here.
pub fn sync<R: tauri::Runtime>(app: &tauri::AppHandle<R>, state: &Arc<TrayState>) -> bool {
    let (tx, rx) = std::sync::mpsc::channel();
    let (a, s) = (app.clone(), state.clone());
    if app
        .run_on_main_thread(move || {
            let _ = tx.send(sync_on_main(&a, &s));
        })
        .is_err()
    {
        return state.has_icon();
    }
    rx.recv_timeout(std::time::Duration::from_secs(10))
        .unwrap_or_else(|_| state.has_icon())
}

fn sync_on_main<R: tauri::Runtime>(app: &tauri::AppHandle<R>, state: &TrayState) -> bool {
    let want = state.wants_icon();
    let has = app.tray_by_id(TRAY_ID).is_some();
    if want && !has {
        if state.broken.load(Ordering::SeqCst) || !platform_has_tray() {
            state.icon.store(false, Ordering::SeqCst);
            return false;
        }
        let item = state.overlay_now();
        let built = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| build(app, &item)));
        let ok = match built {
            Ok(Ok(())) => true,
            Ok(Err(e)) => {
                eprintln!("StarOrg Codex: no tray icon: {e}");
                false
            }
            Err(_) => {
                eprintln!("StarOrg Codex: no tray icon (the tray library failed to load)");
                state.broken.store(true, Ordering::SeqCst);
                false
            }
        };
        state.icon.store(ok, Ordering::SeqCst);
        if !ok {
            show_main(app);
        }
        ok
    } else if !want && has {
        drop(app.remove_tray_by_id(TRAY_ID));
        state.icon.store(false, Ordering::SeqCst);
        // Nothing may stay hidden without the icon; a window in sight is left where it is (the
        // overlay's switch turned off in it must not pull it forward).
        show_if_hidden(app);
        !state.broken.load(Ordering::SeqCst) && platform_has_tray()
    } else {
        state.icon.store(has, Ordering::SeqCst);
        has || (!state.broken.load(Ordering::SeqCst) && platform_has_tray())
    }
}

/// The menu's "Game overlay" item of the icon there now, to change it in place.
struct OverlayMenuItem<R: tauri::Runtime>(Mutex<Option<tauri::menu::CheckMenuItem<R>>>);

fn build<R: tauri::Runtime>(app: &tauri::AppHandle<R>, item: &OverlayItem) -> tauri::Result<()> {
    use tauri::Manager;
    use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
    use tauri::tray::TrayIconBuilder;
    let show = MenuItem::with_id(app, MENU_SHOW, "Show StarOrg Codex", true, None::<&str>)?;
    let overlay = CheckMenuItem::with_id(
        app,
        MENU_OVERLAY,
        item.text,
        item.enabled,
        item.checked,
        None::<&str>,
    )?;
    let quit = MenuItem::with_id(app, MENU_QUIT, "Quit", true, None::<&str>)?;
    let line = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&show, &line, &overlay, &line, &quit])?;
    if let Some(held) = app.try_state::<OverlayMenuItem<R>>() {
        *held.0.lock().unwrap_or_else(|p| p.into_inner()) = Some(overlay.clone());
    }
    let mut b = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip("StarOrg Codex")
        .menu(&menu)
        .show_menu_on_left_click(false);
    if let Some(icon) = app.default_window_icon() {
        b = b.icon(icon.clone());
    }
    // The returned handle is kept in the app's resource table until `remove_tray_by_id`.
    b.build(app).map(|_| ())
}

/// Bring the main window back: shown, not minimized, focused.
pub fn show_main<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    use tauri::Manager;
    if let Some(w) = app.get_webview_window(MAIN) {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

/// [`show_main`] when the window is hidden or minimized; else nothing.
fn show_if_hidden<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    use tauri::Manager;
    if let Some(w) = app.get_webview_window(MAIN)
        && (!w.is_visible().unwrap_or(true) || w.is_minimized().unwrap_or(false))
    {
        show_main(app);
    }
}

/// The game overlay's status changed: the icon comes or goes with its switch, and the menu's
/// item follows (set in place: the menu of a Linux AppIndicator is a GTK menu, which shows a
/// change the next time it opens). From the overlay's own thread.
pub fn overlay_status<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    st: &crate::contract::game_overlay::GameOverlayStatus,
) {
    use tauri::Manager;
    let Some(state) = app.try_state::<Arc<TrayState>>() else {
        return;
    };
    let state = state.inner().clone();
    let (icon, item) = state.overlay_status(st);
    if icon {
        // Not waited for: the overlay's thread goes on.
        let a = app.clone();
        let _ = app.run_on_main_thread(move || {
            sync_on_main(&a, &state);
        });
    } else if let Some(item) = item {
        let a = app.clone();
        let _ = app.run_on_main_thread(move || set_item(&a, &item));
    }
}

/// Draw the menu's "Game overlay" item as `item` says.
fn set_item<R: tauri::Runtime>(app: &tauri::AppHandle<R>, item: &OverlayItem) {
    use tauri::Manager;
    let Some(held) = app.try_state::<OverlayMenuItem<R>>() else {
        return;
    };
    if let Some(i) = held.0.lock().unwrap_or_else(|p| p.into_inner()).as_ref() {
        let _ = i.set_text(item.text);
        let _ = i.set_enabled(item.enabled);
        let _ = i.set_checked(item.checked);
    }
}

/// Left click on the icon: show the window, or hide it when it is in front.
fn toggle_main<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    use tauri::Manager;
    let Some(w) = app.get_webview_window(MAIN) else {
        return;
    };
    let shown = w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false);
    if shown {
        let _ = w.hide();
    } else {
        show_main(app);
    }
}

/// Set up in the `setup` hook: the state, the menu and click handlers (once, for every icon
/// this run makes), the icon itself and how the window starts.
pub fn init<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    prefs: WindowPrefs,
    flag: bool,
) -> Arc<TrayState> {
    use tauri::Manager;
    let state = Arc::new(TrayState::new(prefs, flag));
    app.manage(state.clone());
    app.manage(OverlayMenuItem::<R>(Mutex::new(None)));
    let s = state.clone();
    app.on_menu_event(move |app, e| match e.id().as_ref() {
        MENU_SHOW => show_main(app),
        // The same way as a second launch with `--overlay toggle`. The item's tick follows the
        // status that comes back, not the click.
        MENU_OVERLAY => {
            crate::deeplink::to_overlay(app, crate::game_overlay::Switch::Toggle);
            if let Some(item) = s.overlay.lock().unwrap_or_else(|p| p.into_inner()).clone() {
                set_item(app, &item);
            }
        }
        MENU_QUIT => {
            s.quitting.store(true, Ordering::SeqCst);
            // The normal exit path: RunEvent::Exit still stops the MCP server and telemetry.
            app.exit(0);
        }
        _ => {}
    });
    // Windows and macOS. A Linux AppIndicator reports no clicks: any click opens the menu.
    app.on_tray_icon_event(|app, e| {
        use tauri::tray::{MouseButton, MouseButtonState, TrayIconEvent};
        if e.id().as_ref() != TRAY_ID {
            return;
        }
        if let TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        } = e
        {
            toggle_main(app);
        }
    });
    sync(app, &state);
    if let Some(w) = app.get_webview_window(MAIN) {
        match state.start() {
            Start::Shown => {}
            Start::Tray => {
                let _ = w.hide();
            }
            Start::Taskbar => {
                state.on_taskbar.store(1, Ordering::SeqCst);
                let _ = w.minimize();
            }
        }
    }
    state
}

/// `tauri::Builder::on_window_event`: close and minimize to the tray when switched on.
pub fn on_window_event<R: tauri::Runtime>(w: &tauri::Window<R>, e: &tauri::WindowEvent) {
    use tauri::Manager;
    if w.label() != MAIN {
        return;
    }
    let Some(state) = w.try_state::<Arc<TrayState>>() else {
        return;
    };
    match e {
        tauri::WindowEvent::CloseRequested { api, .. } if state.close_hides() => {
            api.prevent_close();
            let _ = w.hide();
        }
        // There is no "minimized" event: minimizing resizes (Windows) or changes the window
        // state, which tao reports as a resize (Linux/X11).
        tauri::WindowEvent::Resized(_) if state.resized(w.is_minimized().unwrap_or(false)) => {
            let _ = w.hide();
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(close: bool, min: bool, start: bool) -> WindowPrefs {
        WindowPrefs {
            close_to_tray: close,
            minimize_to_tray: min,
            start_minimized: start,
            start_to_taskbar: false,
        }
    }

    #[test]
    fn start_on_the_taskbar_when_asked_for() {
        let taskbar = WindowPrefs {
            start_to_taskbar: true,
            ..p(false, false, true)
        };
        let s = TrayState::new(taskbar, false);
        assert!(!s.wants_icon(), "no icon only for that");
        assert_eq!(s.start(), Start::Taskbar);
        // An icon of another switch does not pull it into the tray.
        s.icon.store(true, Ordering::SeqCst);
        assert_eq!(s.start(), Start::Taskbar);
        // Also with the flag; and without either the window shows.
        let flag = WindowPrefs {
            start_minimized: false,
            ..taskbar
        };
        let s = TrayState::new(flag, true);
        s.icon.store(true, Ordering::SeqCst);
        assert_eq!(s.start(), Start::Taskbar);
        assert_eq!(TrayState::new(flag, false).start(), Start::Shown);
    }

    #[test]
    fn the_start_on_the_taskbar_is_not_hidden_by_minimize_to_tray() {
        let s = TrayState::new(p(false, true, true), false);
        s.icon.store(true, Ordering::SeqCst);
        s.on_taskbar.store(1, Ordering::SeqCst);
        // The window's first size may be reported before it is minimized.
        assert!(!s.resized(false));
        assert!(!s.resized(true) && !s.resized(true));
        // Brought back; from now on minimizing hides it as always.
        assert!(!s.resized(false));
        assert!(s.resized(true));
    }

    #[test]
    fn all_off_changes_nothing() {
        let s = TrayState::new(WindowPrefs::default(), false);
        assert!(!s.wants_icon());
        assert!(!s.close_hides() && !s.minimize_hides());
        assert_eq!(s.start(), Start::Shown);
    }

    #[test]
    fn hiding_needs_the_icon() {
        let s = TrayState::new(p(true, true, true), false);
        assert!(s.wants_icon());
        // No icon (no tray here, or it failed): close quits, minimize minimizes, the start
        // goes to the taskbar.
        assert!(!s.close_hides() && !s.minimize_hides());
        assert_eq!(s.start(), Start::Taskbar);
        s.icon.store(true, Ordering::SeqCst);
        assert!(s.close_hides() && s.minimize_hides());
        assert_eq!(s.start(), Start::Tray);
        // Quit from the tray menu closes for real.
        s.quitting.store(true, Ordering::SeqCst);
        assert!(!s.close_hides());
    }

    #[test]
    fn each_switch_alone() {
        let s = TrayState::new(p(false, true, false), false);
        s.icon.store(true, Ordering::SeqCst);
        assert!(!s.close_hides() && s.minimize_hides());
        assert_eq!(s.start(), Start::Shown);
        s.set_prefs(p(true, false, false));
        assert!(s.close_hides() && !s.minimize_hides());
        s.set_prefs(WindowPrefs::default());
        assert!(!s.wants_icon());
    }

    #[test]
    fn the_flag_starts_minimized_once() {
        let s = TrayState::new(WindowPrefs::default(), true);
        assert!(s.wants_icon());
        assert_eq!(s.start(), Start::Taskbar);
        s.icon.store(true, Ordering::SeqCst);
        assert_eq!(s.start(), Start::Tray);
        // The flag does not turn the other switches on.
        assert!(!s.close_hides() && !s.minimize_hides());
    }

    #[test]
    fn flag_is_read_after_the_program_name_only() {
        let a = |v: &[&str]| v.iter().map(std::ffi::OsString::from).collect::<Vec<_>>();
        assert!(minimized_flag(&a(&["app", "--minimized"])));
        assert!(minimized_flag(&a(&["app", "--safe-gpu", "--minimized"])));
        assert!(!minimized_flag(&a(&["app"])));
        assert!(!minimized_flag(&a(&["--minimized"])));
        assert!(!minimized_flag(&a(&["app", "--minimized=1"])));
    }

    #[test]
    fn the_flag_is_not_a_worker_call() {
        let a: Vec<std::ffi::OsString> = ["app", "--minimized"].iter().map(Into::into).collect();
        assert_eq!(crate::worker_main(&a), None);
    }

    fn status(
        enabled: bool,
        reason: Option<crate::game_overlay::plan::NotShown>,
    ) -> crate::contract::game_overlay::GameOverlayStatus {
        let mut st = crate::contract::game_overlay::GameOverlayStatus::idle(
            starorg_core::config::GameOverlayPrefs {
                enabled,
                ..Default::default()
            },
            true,
            String::new(),
        );
        st.reason = reason;
        st
    }

    #[test]
    fn the_overlay_switch_makes_an_icon_but_close_still_quits() {
        use crate::game_overlay::plan::NotShown;
        let s = TrayState::new(WindowPrefs::default(), false);
        let (icon, _) = s.overlay_status(&status(true, Some(NotShown::GameNotRunning)));
        assert!(icon && s.wants_icon());
        s.icon.store(true, Ordering::SeqCst);
        assert!(
            !s.close_hides() && !s.minimize_hides(),
            "the icon alone hides nothing"
        );
        assert_eq!(s.start(), Start::Shown);
        // The same status again: no change to make.
        assert_eq!(
            s.overlay_status(&status(true, Some(NotShown::GameNotRunning))),
            (false, None)
        );
        // Its switch off: the icon goes (no tray switch is on).
        let (icon, item) = s.overlay_status(&status(false, Some(NotShown::Off)));
        assert!(icon && !s.wants_icon());
        assert_eq!(item.unwrap().text, "Game overlay (off in the app)");
        // With Close to tray on, closing hides as before.
        s.set_prefs(p(true, false, false));
        assert!(s.wants_icon() && s.close_hides());
    }

    #[test]
    fn the_menu_item_follows_the_overlay() {
        use crate::game_overlay::plan::NotShown as N;
        let item = |on, r| overlay_item(&status(on, r));
        let it = |text, enabled, checked| OverlayItem {
            text,
            enabled,
            checked,
        };
        assert_eq!(
            item(false, Some(N::Off)),
            it("Game overlay (off in the app)", false, false)
        );
        assert_eq!(
            item(true, Some(N::GameNotRunning)),
            it("Game overlay (waiting for the game)", false, false)
        );
        assert_eq!(
            item(true, Some(N::Stopped)),
            it("Game overlay (stopped, restart the app)", false, false),
            "a fault stopped it: a click would go nowhere"
        );
        assert_eq!(item(true, None), it("Game overlay", true, true), "shown");
        assert_eq!(
            item(true, Some(N::Hidden)),
            it("Game overlay", true, false),
            "hidden by you"
        );
        // Nothing a click could show or hide: grey, with the reason.
        for (r, text) in [
            (N::TelemetryOff, "Game overlay (Live telemetry is off)"),
            (N::NoDesign, "Game overlay (no overlay chosen)"),
            (N::LibraryMissing, "Game overlay (needs gtk-layer-shell)"),
            (
                N::LibraryTooOld,
                "Game overlay (gtk-layer-shell is too old)",
            ),
            (N::DesktopCannot, "Game overlay (not on this desktop)"),
            (N::PageFailed, "Game overlay (failed, try again in the app)"),
            (N::Error, "Game overlay (failed, try again in the app)"),
        ] {
            assert_eq!(item(true, Some(r)), it(text, false, false), "{r:?}");
        }
        for r in [N::GameNotInFront, N::NothingToShow, N::Opening] {
            assert_eq!(
                item(true, Some(r)),
                it("Game overlay", true, true),
                "{r:?}: not hidden by you"
            );
        }
    }

    #[test]
    fn the_menu_toggles_the_way_the_flag_does() {
        // One path: the item calls the same function as a second launch with --overlay toggle.
        let src = include_str!("tray.rs");
        let toggle = "crate::deeplink::to_overlay(app, crate::game_overlay::Switch::Toggle)";
        assert_eq!(src.matches(toggle).count(), 2, "the call, and this test");
        let flag = include_str!("deeplink.rs");
        assert!(flag.contains("Launch::Overlay(s) => to_overlay(app, s)"));
        assert!(flag.contains("b.0.telemetry_host().game_overlay().switch(s);"));
    }

    #[test]
    fn empty_slot_counts_as_available() {
        let s = TraySlot::default();
        assert!(s.available() && s.apply(p(true, false, false)));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn library_search_reads_ld_so_conf_and_its_includes() {
        let t = tempfile::tempdir().unwrap();
        let lib = t.path().join("opt/lib");
        let d = t.path().join("conf.d");
        std::fs::create_dir_all(&lib).unwrap();
        std::fs::create_dir_all(&d).unwrap();
        let conf = t.path().join("ld.so.conf");
        std::fs::write(&conf, format!("include {}/*.conf\n", d.display())).unwrap();
        std::fs::write(d.join("x.conf"), format!("# c\n{}\n", lib.display())).unwrap();
        std::fs::write(d.join("x.txt"), "/nowhere\n").unwrap();
        let dirs = linux::search_dirs(None, None, &conf);
        assert!(dirs.contains(&lib));
        assert!(!dirs.iter().any(|p| p.as_os_str() == "/nowhere"));
        assert!(!linux::found_in(&dirs[..1], linux::LIBS));
        std::fs::write(lib.join("libappindicator3.so.1"), b"").unwrap();
        assert!(linux::found_in(&dirs, linux::LIBS));
        // LD_LIBRARY_PATH and an AppImage's folders come first.
        let dirs = linux::search_dirs(
            Some(std::ffi::OsStr::new("/a:/b")),
            Some(std::ffi::OsStr::new("/app")),
            &conf,
        );
        assert_eq!(dirs[0], std::path::PathBuf::from("/a"));
        assert!(dirs.contains(&std::path::PathBuf::from("/app/usr/lib")));
    }
}
