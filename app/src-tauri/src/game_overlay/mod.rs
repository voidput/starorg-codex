//! The window of the game overlay: a transparent webview over the running game that never takes
//! focus and lets every click and key through (issue #179). Nothing is injected into the game.
//!
//! [`Surface`] is the whole interface: [`Surface::init`], `place`, `show`, `hide`, `close`, and
//! [`supported`] with the reason when this desktop cannot do it. When it shows, what its page is
//! told and what is remembered belong to its one caller, [`Host`].
//!
//! How it gets over the game ([`Route`]):
//!
//! - **Layer shell** (Wayland): gtk-layer-shell makes the window a layer surface, which the
//!   compositor keeps over fullscreen windows. The library is opened at run time
//!   (`layer_shell.rs`) and has to take the GTK window before it is realised. tao realises a
//!   window when it is first shown and a webview is packed into it without that, so a window built
//!   with `visible(false)` is still free when `build` returns: that is where [`Surface::init`]
//!   does it, and no window of our own or moved container is needed.
//! - **KWin rule** (KDE without the library): a normal window with an empty input region, plus a
//!   rule in the player's KWin settings that only their own button installs (`kwin_rule.rs`).
//! - **Plain** (X11 and Windows): Tauri's transparent, always-on-top, click-through window.
//!
//! The player's own button or global key lets it take the pointer, and keys, for a while: Arrange on screen
//! ([`Surface::pointer`], `arrange.rs`). Everywhere else it takes nothing.
//!
//! tao's own `set_ignore_cursor_events` is not used on Linux: it panics on a window that was
//! never shown and leaves one pixel in the corner that takes clicks.

pub mod arrange;
mod desk;
pub mod fit;
pub mod front;
mod host;
#[cfg(target_os = "linux")]
pub mod kwin_rule;
#[cfg(target_os = "linux")]
mod layer_shell;
pub mod plan;

pub use desk::{FindGame, find_game};
pub use host::{Ask, Host, Switch};

use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;
use tauri::{Manager, Runtime, WebviewWindow, WebviewWindowBuilder};

/// The window's label: its capability, its own command list and its events go by it.
pub const LABEL: &str = "game-overlay";
/// Its page, a Vite entry of its own.
pub const PAGE: &str = "game-overlay.html";

/// The window's title. Nobody sees it, but the KWin rule finds the window by it.
pub const TITLE: &str = "StarOrg Codex game overlay";

/// A rectangle in logical px over all monitors (what GTK and the compositor count in).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Area {
    /// A monitor as Tauri reports it: physical px, by its own scale.
    pub fn of(m: &tauri::Monitor) -> Self {
        let scale = if m.scale_factor() > 0.0 {
            m.scale_factor()
        } else {
            1.0
        };
        let logical = |v: f64| (v / scale).round() as i32;
        Self {
            x: logical(f64::from(m.position().x)),
            y: logical(f64::from(m.position().y)),
            width: logical(f64::from(m.size().width)),
            height: logical(f64::from(m.size().height)),
        }
    }
}

/// Where the window goes: a monitor, and a rectangle on it counted from the monitor's corner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    pub monitor: Area,
    pub on: Area,
}

impl Place {
    /// All of `monitor`.
    pub fn whole(monitor: Area) -> Self {
        Self {
            monitor,
            on: Area {
                x: 0,
                y: 0,
                ..monitor
            },
        }
    }

    /// The rectangle over all monitors, cut to its own monitor and never empty.
    pub fn area(&self) -> Area {
        let (m, on) = (self.monitor, self.on);
        let cut = |at: i32, len: i32, room: i32| {
            let room = room.max(1);
            let at = at.clamp(0, room - 1);
            (at, len.clamp(1, room - at))
        };
        let (x, width) = cut(on.x, on.width, m.width);
        let (y, height) = cut(on.y, on.height, m.height);
        Area {
            x: m.x + x,
            y: m.y + y,
            width,
            height,
        }
    }
}

/// How the window gets over the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Route {
    LayerShell,
    KwinRule,
    Plain,
}

/// Why the best way is not open here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Reason {
    /// gtk-layer-shell is not installed.
    LibraryMissing,
    /// It is installed but too old (before 0.6).
    LibraryTooOld,
    /// This desktop has no layer surfaces (GNOME).
    DesktopCannot,
}

/// What [`supported`] answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Support {
    /// How the overlay can be shown; `None`: not at all.
    pub route: Option<Route>,
    /// Why it is not the layer shell on Wayland.
    pub reason: Option<Reason>,
    /// The player has to install the KWin rule first (`kwin_rule::install`).
    pub needs_rule: bool,
}

impl Support {
    /// Whether the window can be shown now.
    pub fn ready(&self) -> bool {
        self.route.is_some() && !self.needs_rule
    }
}

/// What the decision needs to know; read by [`supported`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Probe {
    wayland: bool,
    /// The library: `Ok` with the compositor's answer, or why it is not there.
    layer_shell: Result<bool, Reason>,
    kwin: bool,
    gnome: bool,
    rule_installed: bool,
}

/// Pure; see the tests.
fn decide(p: Probe) -> Support {
    let on = |route| Support {
        route: Some(route),
        reason: None,
        needs_rule: false,
    };
    if !p.wayland {
        return on(Route::Plain);
    }
    let reason = match p.layer_shell {
        Ok(true) => return on(Route::LayerShell),
        // KWin has layer surfaces: this is another compositor, whatever the desktop is called, and
        // a KWin rule would do nothing there.
        Ok(false) => {
            return Support {
                route: None,
                reason: Some(Reason::DesktopCannot),
                needs_rule: false,
            };
        }
        // Installing the library would not help there, so do not say so.
        Err(_) if p.gnome => Reason::DesktopCannot,
        Err(why) => why,
    };
    Support {
        route: p.kwin.then_some(Route::KwinRule),
        reason: Some(reason),
        needs_rule: p.kwin && !p.rule_installed,
    }
}

#[derive(Debug, thiserror::Error)]
pub enum OverlayError {
    #[error("this desktop cannot show a window over a game")]
    Unsupported,
    #[error("the KWin rule is not installed")]
    NeedsRule,
    #[error("the window could not become a layer surface")]
    NotTaken,
    #[error("the monitor is not there")]
    NoMonitor,
    #[error("the overlay window is gone")]
    Gone,
    #[cfg(target_os = "linux")]
    #[error(transparent)]
    Rule(#[from] kwin_rule::RuleError),
    #[error("the overlay's guard did not start: {0}")]
    Guard(#[from] std::io::Error),
    #[error(transparent)]
    Tauri(#[from] tauri::Error),
}

/// Whether and how this desktop can show the overlay. May be called from any thread; asks GTK on
/// its own.
pub fn supported<R: Runtime>(app: &tauri::AppHandle<R>) -> Result<Support, OverlayError> {
    #[cfg(target_os = "linux")]
    {
        let (tx, rx) = std::sync::mpsc::channel();
        app.run_on_main_thread(move || {
            let _ = tx.send(linux::probe());
        })?;
        rx.recv().map(decide).map_err(|_| OverlayError::Gone)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = app;
        Ok(decide(Probe {
            wayland: false,
            layer_shell: Err(Reason::DesktopCannot),
            kwin: false,
            gnome: false,
            rule_installed: false,
        }))
    }
}

/// The overlay's window. It stays hidden until [`Surface::show`]. Dropping this does not close
/// the window (Tauri keeps it by its label): call [`Surface::close`].
pub struct Surface<R: Runtime> {
    window: WebviewWindow<R>,
    route: Route,
    /// The window takes the pointer. Read each time it is mapped.
    takes: Arc<AtomicBool>,
    guard: Option<Guard>,
}

/// The host renews this each round; silent for longer, it hangs.
const GUARD: Duration = Duration::from_secs(5);

/// While the window takes the pointer, a thread that lets clicks through by itself when the host
/// no longer renews it: a host that hangs must not leave a window that eats every click.
struct Guard(Sender<()>);

impl Guard {
    fn start(fire: impl FnOnce() + Send + 'static) -> std::io::Result<Self> {
        let (tx, rx) = channel();
        std::thread::Builder::new()
            .name("starorg-game-overlay-guard".into())
            .spawn(move || watch(&rx, GUARD, fire))?;
        Ok(Self(tx))
    }

    /// False: it has let go already.
    fn renew(&self) -> bool {
        self.0.send(()).is_ok()
    }
}

/// Until the other end is dropped; `fire` once nothing came for `limit`.
fn watch(rx: &Receiver<()>, limit: Duration, fire: impl FnOnce()) {
    loop {
        match rx.recv_timeout(limit) {
            Ok(()) => {}
            Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => return fire(),
        }
    }
}

impl<R: Runtime> Surface<R> {
    /// Build `builder`'s window as the overlay at `place`, hidden. Its frame, focus, visibility
    /// and transparency are set here; the page, label and guards are the caller's. Not from a
    /// synchronous command on Windows (Tauri deadlocks building a window there).
    pub fn init<M: Manager<R>>(
        app: &tauri::AppHandle<R>,
        builder: WebviewWindowBuilder<'_, R, M>,
        place: &Place,
    ) -> Result<Self, OverlayError> {
        let support = supported(app)?;
        let route = support.route.ok_or(OverlayError::Unsupported)?;
        if support.needs_rule {
            return Err(OverlayError::NeedsRule);
        }
        let area = place.area();
        let window = builder
            .title(TITLE)
            .transparent(true)
            .decorations(false)
            .shadow(false)
            .resizable(false)
            .always_on_top(true)
            .visible_on_all_workspaces(true)
            .skip_taskbar(true)
            .focused(false)
            .focusable(false)
            // Must stay: a layer surface has to be set up before the window is realised.
            .visible(false)
            .inner_size(f64::from(area.width), f64::from(area.height))
            .build()?;
        let surface = Self {
            window,
            route,
            takes: Arc::default(),
            guard: None,
        };
        let ready = surface.prepare().and_then(|()| surface.place(place, false));
        if let Err(e) = ready {
            let _ = surface.close();
            return Err(e);
        }
        Ok(surface)
    }

    pub fn route(&self) -> Route {
        self.route
    }

    pub fn window(&self) -> &WebviewWindow<R> {
        &self.window
    }

    /// Whether the window takes the pointer. Off comes first at every end of arranging, and holds
    /// for every later map of the window. On, a [`Guard`] watches the caller ([`Self::renew`]).
    pub fn pointer(&mut self, on: bool) -> Result<(), OverlayError> {
        if on && self.guard.is_none() {
            self.guard = Some(Guard::start(self.let_go())?);
        }
        self.takes.store(on, Ordering::SeqCst);
        let done = self.set_pointer(on);
        if !on {
            // Only now: until the window let go, the guard may still have to.
            self.guard = None;
        }
        done
    }

    /// The caller is alive. False: the guard took the pointer and hid the window meanwhile.
    pub fn renew(&self) -> bool {
        self.guard.as_ref().is_none_or(Guard::renew)
    }

    /// Destroy the window and its page.
    pub fn close(self) -> Result<(), OverlayError> {
        Ok(self.window.destroy()?)
    }

    #[cfg(not(windows))]
    pub fn hide(&self) -> Result<(), OverlayError> {
        Ok(self.window.hide()?)
    }
}

/// Run `f` each time a monitor comes or goes. A surface goes with its monitor, and one that is back
/// within seconds leaves the list of monitors as it was. Windows keeps a window whatever its
/// monitor does, so nothing is told there.
pub fn on_monitors<R: Runtime>(
    app: &tauri::AppHandle<R>,
    f: impl Fn() + Clone + Send + 'static,
) -> Result<(), OverlayError> {
    #[cfg(target_os = "linux")]
    app.run_on_main_thread(move || {
        if let Some(d) = gtk::gdk::Display::default() {
            let g = f.clone();
            d.connect_monitor_added(move |_, _| g());
            d.connect_monitor_removed(move |_, _| f());
        }
    })?;
    #[cfg(not(target_os = "linux"))]
    let _ = (app, f);
    Ok(())
}

#[cfg(target_os = "linux")]
mod linux {
    use gtk::prelude::*;

    use super::*;

    /// On the GTK main thread.
    pub(super) fn probe() -> Probe {
        let wayland = gtk::gdk::Display::default().is_some_and(|d| d.backend().is_wayland());
        let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
        let is = |name: &str| desktop.split(':').any(|p| p.eq_ignore_ascii_case(name));
        Probe {
            wayland,
            layer_shell: match layer_shell::api() {
                Ok(api) => Ok(api.supported()),
                Err(layer_shell::LoadError::Missing) => Err(Reason::LibraryMissing),
                Err(layer_shell::LoadError::TooOld) => Err(Reason::LibraryTooOld),
            },
            kwin: is("KDE"),
            gnome: is("GNOME"),
            rule_installed: kwin_rule::rules_file().is_ok_and(|f| kwin_rule::installed(&f)),
        }
    }

    /// No click, touch or pointer motion lands in the window. A Wayland surface lives from map to
    /// unmap, and GDK tells the region only to the first one: a window hidden and shown again, or
    /// moved to another monitor, would take every click. So it is set again on each map, which
    /// comes before the surface's first picture.
    fn let_clicks_through(window: &gtk::ApplicationWindow, takes: &Arc<AtomicBool>) {
        shape(window, takes);
        let takes = takes.clone();
        window.connect_map(move |w| shape(w, &takes));
    }

    /// No region at all is the whole window.
    fn shape(w: &gtk::ApplicationWindow, takes: &AtomicBool) {
        let none = gtk::cairo::Region::create();
        w.input_shape_combine_region((!takes.load(Ordering::SeqCst)).then_some(&none));
        // The region goes out with the next picture.
        w.queue_draw();
    }

    fn set_keys(w: &gtk::ApplicationWindow, route: Route, on: bool) {
        w.set_accept_focus(on);
        if route == Route::LayerShell
            && let Ok(api) = layer_shell::api()
        {
            api.keys(w, on);
        }
    }

    fn monitor_at(area: Area) -> Option<gtk::gdk::Monitor> {
        let display = gtk::gdk::Display::default()?;
        (0..display.n_monitors())
            .filter_map(|i| display.monitor(i))
            .find(|m| {
                let g = m.geometry();
                (g.x(), g.y(), g.width(), g.height()) == (area.x, area.y, area.width, area.height)
            })
    }

    impl<R: Runtime> Surface<R> {
        /// Run `f` with the GTK window on its thread and wait for the answer.
        fn on_gtk<T: Send + 'static>(
            &self,
            f: impl FnOnce(&gtk::ApplicationWindow) -> Result<T, OverlayError> + Send + 'static,
        ) -> Result<T, OverlayError> {
            let (tx, rx) = std::sync::mpsc::channel();
            let window = self.window.clone();
            self.window.run_on_main_thread(move || {
                let _ = tx.send(
                    window
                        .gtk_window()
                        .map_err(OverlayError::from)
                        .and_then(|w| f(&w)),
                );
            })?;
            rx.recv().map_err(|_| OverlayError::Gone)?
        }

        pub(super) fn prepare(&self) -> Result<(), OverlayError> {
            let (route, takes) = (self.route, self.takes.clone());
            self.on_gtk(move |w| {
                let_clicks_through(w, &takes);
                if route == Route::LayerShell {
                    // tao's stand-in title bar would make GTK draw a frame of its own.
                    w.set_titlebar(None::<&gtk::Widget>);
                    let taken = layer_shell::api().is_ok_and(|api| api.init(w));
                    return taken.then_some(()).ok_or(OverlayError::NotTaken);
                }
                Ok(())
            })
        }

        pub(super) fn set_pointer(&self, _on: bool) -> Result<(), OverlayError> {
            let takes = self.takes.clone();
            self.on_gtk(move |w| {
                shape(w, &takes);
                Ok(())
            })
        }

        /// Whether keys can reach the window at all.
        pub fn can_keys(&self) -> Result<bool, OverlayError> {
            let route = self.route;
            self.on_gtk(move |_| {
                Ok(route != Route::LayerShell || layer_shell::api().is_ok_and(|a| a.can_keys()))
            })
        }

        /// Whether a click gives the window the keyboard. The focus is never asked for.
        pub fn keys(&self, on: bool) -> Result<(), OverlayError> {
            let route = self.route;
            self.on_gtk(move |w| {
                set_keys(w, route, on);
                Ok(())
            })
        }

        /// KWin leaves no window active when a layer surface goes with its monitor while it has the
        /// focus, and gives the focus back when one is hidden. So this one, click-through as ever,
        /// takes it once and is hidden again. Other windows need none of it.
        pub fn focus_back(&self) -> Result<(), OverlayError> {
            if self.route != Route::LayerShell {
                return Ok(());
            }
            let took = self.keys(true).and_then(|()| self.show()).and_then(|()| {
                for _ in 0..20 {
                    if self.on_gtk(|w| Ok(w.is_active()))? {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
                Ok(())
            });
            // Both, whatever came before.
            let shut = self.keys(false);
            let hidden = self.hide();
            took.and(shut).and(hidden)
        }

        /// What the [`Guard`] does: everything off and the window hidden, on the event loop, without
        /// the host. A window that is gone from the screen takes nothing, whatever the compositor
        /// still owes it.
        pub(super) fn let_go(&self) -> impl FnOnce() + Send + 'static {
            let (window, takes, route) = (self.window.clone(), self.takes.clone(), self.route);
            move || {
                takes.store(false, Ordering::SeqCst);
                crate::display::arranging(false);
                let on = window.clone();
                let _ = window.run_on_main_thread(move || {
                    if let Ok(w) = on.gtk_window() {
                        shape(&w, &takes);
                        set_keys(&w, route, false);
                        w.hide();
                    }
                });
            }
        }

        /// Move and size the window, shown or hidden. An error leaves it where it was. `keys`: a KWin
        /// rule lets it have the keyboard there ([`Self::keys`] does the rest).
        pub fn place(&self, place: &Place, keys: bool) -> Result<(), OverlayError> {
            let (area, monitor, route) = (place.area(), place.monitor, self.route);
            if route == Route::KwinRule
                && !kwin_rule::update(&kwin_rule::rules_file()?, area, keys)?
            {
                return Err(OverlayError::NeedsRule);
            }
            self.on_gtk(move |w| {
                if route == Route::LayerShell {
                    let on = monitor_at(monitor).ok_or(OverlayError::NoMonitor)?;
                    let api = layer_shell::api().map_err(|_| OverlayError::NotTaken)?;
                    api.place(w, &on, area.x - monitor.x, area.y - monitor.y);
                }
                // The way gtk-layer-shell names for a size of one's own; right for a window that
                // cannot be resized too.
                w.set_size_request(area.width, area.height);
                w.resize(1, 1);
                if route == Route::Plain {
                    w.move_(area.x, area.y);
                }
                Ok(())
            })
        }

        pub fn show(&self) -> Result<(), OverlayError> {
            Ok(self.window.show()?)
        }

        /// Windows only: nothing here tells what is in front.
        pub fn handle(&self) -> Option<isize> {
            None
        }

        /// Run `f` (on the GTK thread) each time the page's process ends by itself, a crash of
        /// the graphics driver for one. The app goes on and the window turns empty; whether to
        /// load the page again, and how often, is the caller's decision.
        pub fn on_page_gone(&self, f: impl Fn() + Send + 'static) -> Result<(), OverlayError> {
            Ok(self.window.with_webview(move |webview| {
                webview
                    .inner()
                    .connect_local("web-process-terminated", false, move |_| {
                        f();
                        None
                    });
            })?)
        }
    }
}

/// Windows (and macOS, which is not shipped). Not tried on Windows yet.
#[cfg(not(target_os = "linux"))]
impl<R: Runtime> Surface<R> {
    fn prepare(&self) -> Result<(), OverlayError> {
        Ok(self.window.set_ignore_cursor_events(true)?)
    }

    /// Whether keys can reach the window at all.
    pub fn can_keys(&self) -> Result<bool, OverlayError> {
        Ok(true)
    }

    #[cfg(windows)]
    pub(crate) fn set_pointer(&self, on: bool) -> Result<(), OverlayError> {
        use windows::Win32::UI::WindowsAndMessaging::WS_EX_TRANSPARENT;
        self.set_ex_style(WS_EX_TRANSPARENT.0, !on)
    }

    /// Whether a click gives the window the keyboard. The focus is never asked for.
    #[cfg(windows)]
    pub fn keys(&self, on: bool) -> Result<(), OverlayError> {
        use windows::Win32::UI::WindowsAndMessaging::WS_EX_NOACTIVATE;
        self.set_ex_style(WS_EX_NOACTIVATE.0, !on)
    }

    /// Set or clear `bits` of the window's extended style. Not by tao's own calls: it takes the
    /// window for hidden (see [`Self::show`]) and hides it at each change of a flag. It never learns
    /// of this, so whatever it writes later puts the window back to click-through.
    #[cfg(windows)]
    fn set_ex_style(&self, bits: u32, on: bool) -> Result<(), OverlayError> {
        let window = self.handle().ok_or(OverlayError::Gone)?;
        let (tx, rx) = channel();
        self.window.run_on_main_thread(move || {
            let _ = tx.send(ex_style(window, bits, on));
        })?;
        rx.recv()
            .ok()
            .filter(|done| *done)
            .map(drop)
            .ok_or(OverlayError::Gone)
    }

    #[cfg(windows)]
    pub(crate) fn let_go(&self) -> impl FnOnce() + Send + 'static {
        use windows::Win32::UI::WindowsAndMessaging::{
            SWP_HIDEWINDOW, WS_EX_NOACTIVATE, WS_EX_TRANSPARENT,
        };
        let (window, takes, handle) = (self.window.clone(), self.takes.clone(), self.handle());
        move || {
            takes.store(false, Ordering::SeqCst);
            crate::display::arranging(false);
            let _ = window.run_on_main_thread(move || {
                if let Some(h) = handle {
                    ex_style(h, WS_EX_TRANSPARENT.0 | WS_EX_NOACTIVATE.0, true);
                    set_shown_now(h, SWP_HIDEWINDOW);
                }
            });
        }
    }

    #[cfg(not(windows))]
    pub(crate) fn set_pointer(&self, on: bool) -> Result<(), OverlayError> {
        Ok(self.window.set_ignore_cursor_events(!on)?)
    }

    #[cfg(not(windows))]
    pub fn keys(&self, on: bool) -> Result<(), OverlayError> {
        Ok(self.window.set_focusable(on)?)
    }

    #[cfg(not(windows))]
    pub(crate) fn let_go(&self) -> impl FnOnce() + Send + 'static {
        let (window, takes) = (self.window.clone(), self.takes.clone());
        move || {
            takes.store(false, Ordering::SeqCst);
            crate::display::arranging(false);
            let _ = window.set_ignore_cursor_events(true);
            let _ = window.hide();
        }
    }

    /// Move and size the window, shown or hidden.
    pub fn place(&self, place: &Place, _keys: bool) -> Result<(), OverlayError> {
        let area = place.area();
        // The monitor's own scale turns its logical px back into the physical ones Windows uses.
        let monitor = self
            .window
            .available_monitors()?
            .into_iter()
            .find(|m| Area::of(m) == place.monitor)
            .ok_or(OverlayError::NoMonitor)?;
        let physical = |v: i32| (f64::from(v) * monitor.scale_factor()).round();
        self.window.set_position(tauri::PhysicalPosition::new(
            monitor.position().x + physical(area.x - place.monitor.x) as i32,
            monitor.position().y + physical(area.y - place.monitor.y) as i32,
        ))?;
        self.window.set_size(tauri::PhysicalSize::new(
            physical(area.width) as u32,
            physical(area.height) as u32,
        ))?;
        Ok(())
    }

    /// tao shows a window with `SW_SHOW` once it was created, which may take the focus from the
    /// game. So the window is shown, raised (a fullscreen game may have pushed it down) and hidden
    /// here, never activated, and tao is never told: it takes the window for hidden throughout.
    #[cfg(windows)]
    pub fn show(&self) -> Result<(), OverlayError> {
        self.set_shown(windows::Win32::UI::WindowsAndMessaging::SWP_SHOWWINDOW)
    }

    #[cfg(windows)]
    pub fn hide(&self) -> Result<(), OverlayError> {
        self.set_shown(windows::Win32::UI::WindowsAndMessaging::SWP_HIDEWINDOW)
    }

    #[cfg(windows)]
    fn set_shown(
        &self,
        how: windows::Win32::UI::WindowsAndMessaging::SET_WINDOW_POS_FLAGS,
    ) -> Result<(), OverlayError> {
        let window = self.handle().ok_or(OverlayError::Gone)?;
        let (tx, rx) = std::sync::mpsc::channel();
        // On the event loop, after the move and the resize `place` queued there.
        self.window.run_on_main_thread(move || {
            let _ = tx.send(set_shown_now(window, how));
        })?;
        match rx.recv() {
            Ok(true) => Ok(()),
            _ => Err(OverlayError::Gone),
        }
    }

    #[cfg(not(windows))]
    pub fn show(&self) -> Result<(), OverlayError> {
        self.window.show()?;
        Ok(self.window.set_always_on_top(true)?)
    }

    /// The window's handle, to know it among the windows in front.
    pub fn handle(&self) -> Option<isize> {
        #[cfg(windows)]
        return self.window.hwnd().ok().map(|h| h.0 as isize);
        #[cfg(not(windows))]
        None
    }

    /// Never told here yet: WebView2 reports a failed page process its own way.
    pub fn on_page_gone(&self, _f: impl Fn() + Send + 'static) -> Result<(), OverlayError> {
        Ok(())
    }
}

/// Show or hide `window` on top, never activated. On the event loop's thread.
#[cfg(windows)]
#[allow(unsafe_code)]
fn set_shown_now(
    window: isize,
    how: windows::Win32::UI::WindowsAndMessaging::SET_WINDOW_POS_FLAGS,
) -> bool {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos,
    };
    let flags = how | SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE;
    // SAFETY: plain numbers and a window handle; one that went stale is an error.
    unsafe { SetWindowPos(HWND(window as _), Some(HWND_TOPMOST), 0, 0, 0, 0, flags) }.is_ok()
}

/// Set or clear `bits` of `window`'s extended style; whether it has them so now.
#[cfg(windows)]
#[allow(unsafe_code)]
fn ex_style(window: isize, bits: u32, on: bool) -> bool {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{GWL_EXSTYLE, GetWindowLongW, SetWindowLongW};
    let window = HWND(window as _);
    // SAFETY: a window handle and plain numbers; one that went stale reads as 0 and changes
    // nothing.
    let read = || unsafe { GetWindowLongW(window, GWL_EXSTYLE) } as u32;
    let was = read();
    let next = if on { was | bits } else { was & !bits };
    // SAFETY: as above.
    unsafe { SetWindowLongW(window, GWL_EXSTYLE, next as i32) };
    was != 0 && read() == next
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_guard_fires_only_when_nobody_renews_it() {
        let (tx, rx) = channel();
        let (fired, seen) = channel();
        let limit = Duration::from_millis(300);
        let t = std::thread::spawn(move || {
            watch(&rx, limit, move || {
                let _ = fired.send(());
            });
        });
        for _ in 0..6 {
            std::thread::sleep(limit / 6);
            tx.send(()).unwrap();
        }
        assert!(seen.try_recv().is_err(), "renewed: longer than the limit");
        assert!(seen.recv_timeout(limit * 20).is_ok(), "then left alone");
        t.join().unwrap();
        assert!(tx.send(()).is_err(), "and the host learns of it");
        // Ended in order: nothing happens.
        let (tx, rx) = channel();
        drop(tx);
        watch(&rx, limit, || panic!("not after an orderly end"));
    }

    const WAYLAND: Probe = Probe {
        wayland: true,
        layer_shell: Ok(true),
        kwin: true,
        gnome: false,
        rule_installed: false,
    };

    #[test]
    fn layer_shell_comes_first_and_needs_no_rule() {
        let s = decide(WAYLAND);
        assert_eq!((s.route, s.reason), (Some(Route::LayerShell), None));
        assert!(s.ready());
    }

    #[test]
    fn kde_without_the_library_takes_the_rule_once_the_player_installed_it() {
        let mut p = Probe {
            layer_shell: Err(Reason::LibraryMissing),
            ..WAYLAND
        };
        let s = decide(p);
        assert_eq!(s.route, Some(Route::KwinRule));
        assert_eq!(s.reason, Some(Reason::LibraryMissing));
        assert!(s.needs_rule && !s.ready());
        p.rule_installed = true;
        assert!(decide(p).ready());
    }

    #[test]
    fn elsewhere_the_reason_says_what_would_help() {
        let p = Probe {
            kwin: false,
            layer_shell: Err(Reason::LibraryMissing),
            ..WAYLAND
        };
        let s = decide(p);
        assert_eq!((s.route, s.reason), (None, Some(Reason::LibraryMissing)));
        assert!(!s.ready());
        // On GNOME neither the library nor anything else helps.
        for layer_shell in [Err(Reason::LibraryMissing), Ok(false)] {
            let s = decide(Probe {
                gnome: true,
                layer_shell,
                ..p
            });
            assert_eq!((s.route, s.reason), (None, Some(Reason::DesktopCannot)));
        }
    }

    /// A desktop that calls itself KDE on a compositor without layer surfaces is not KWin.
    #[test]
    fn the_rule_is_offered_only_where_the_library_is_what_is_missing() {
        let s = decide(Probe {
            layer_shell: Ok(false),
            ..WAYLAND
        });
        assert_eq!((s.route, s.reason), (None, Some(Reason::DesktopCannot)));
        assert!(!s.needs_rule);
    }

    #[test]
    fn x11_and_windows_need_nothing() {
        let s = decide(Probe {
            wayland: false,
            layer_shell: Err(Reason::LibraryMissing),
            ..WAYLAND
        });
        assert_eq!((s.route, s.reason), (Some(Route::Plain), None));
        assert!(s.ready());
    }

    #[test]
    fn a_place_is_cut_to_its_monitor() {
        let monitor = Area {
            x: 1920,
            y: 100,
            width: 1000,
            height: 500,
        };
        assert_eq!(Place::whole(monitor).area(), monitor);
        let at = |x, y, width, height| {
            Place {
                monitor,
                on: Area {
                    x,
                    y,
                    width,
                    height,
                },
            }
            .area()
        };
        let a = |x, y, width, height| Area {
            x,
            y,
            width,
            height,
        };
        assert_eq!(at(10, 20, 300, 200), a(1930, 120, 300, 200));
        assert_eq!(at(900, 400, 300, 200), a(2820, 500, 100, 100));
        assert_eq!(at(-5, 9999, 0, 10), a(1920, 599, 1, 1));
    }
}
