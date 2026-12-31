//! Global keys (docs/plans/specs/hotkeys.md): a key pressed anywhere, the game in front included,
//! runs one of a closed list of the app's own [`Action`]s. Off by default. No action presses a key,
//! sends anything to the game or turns a feature on.
//!
//! Who holds the keys ([`Route`]):
//!
//! - **Windows and X11**: the system hands this program the keys it asked for ([`direct`]).
//! - **Wayland**: no program may listen to keys; the desktop holds them and tells the app
//!   ([`portal`], `org.freedesktop.portal.GlobalShortcuts`). The player confirms and changes them in
//!   the desktop's own window.
//!
//! Neither sees any other key: nothing is logged, and no device under `/dev/input` is opened.

pub mod combo;
#[cfg(any(windows, target_os = "linux"))]
mod direct;
#[cfg(target_os = "linux")]
mod portal;

use combo::Combo;
use serde::{Deserialize, Serialize};
use starorg_core::config::HotkeyPrefs;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, Weak};
use std::time::{Duration, Instant};

/// What a key can do. Its id is in `config.toml` and in the desktop's own list of shortcuts: never
/// renamed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Action {
    /// What `--overlay toggle` does.
    OverlayToggle,
    /// Build on screen on the chosen overlay; pressed again it ends, with what was built kept.
    OverlayBuild,
    /// The app to the front, with the overlay editor open on the chosen overlay.
    OverlayEditor,
}

impl Action {
    pub const ALL: [Action; 3] = [
        Action::OverlayToggle,
        Action::OverlayBuild,
        Action::OverlayEditor,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Action::OverlayToggle => "overlay-toggle",
            Action::OverlayBuild => "overlay-build",
            Action::OverlayEditor => "overlay-editor",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.id() == id)
    }

    /// In the desktop's own list of shortcuts.
    pub fn label(self) -> &'static str {
        match self {
            Action::OverlayToggle => "Show or hide the game overlay",
            Action::OverlayBuild => "Build the overlay on screen",
            Action::OverlayEditor => "Open the overlay editor",
        }
    }

    pub fn default_key(self) -> &'static str {
        match self {
            Action::OverlayToggle => "Ctrl+Alt+O",
            Action::OverlayBuild => "Ctrl+Alt+B",
            Action::OverlayEditor => "Ctrl+Alt+E",
        }
    }
}

/// Every action with its key; `None`: the player wants none.
pub type Keys = Vec<(Action, Option<Combo>)>;

/// The keys of `p`. One that cannot be read is its default.
pub fn keys(p: &HotkeyPrefs) -> Keys {
    let default = |a: Action| Combo::parse(a.default_key()).ok();
    Action::ALL
        .into_iter()
        .map(|a| match p.keys.get(a.id()).map(String::as_str) {
            Some("") => (a, None),
            Some(k) => (a, Combo::parse(k).ok().or_else(|| default(a))),
            None => (a, default(a)),
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Route {
    /// The app asks the system for each key and may change it.
    Direct,
    /// The desktop holds the keys; the player changes them there.
    Portal,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum State {
    #[default]
    Off,
    /// Asked; on Wayland the desktop may show a window about it now.
    Starting,
    On,
    /// [`Live::error`] says why.
    Failed,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KeyLive {
    /// The key as the desktop names it ([`Route::Portal`]); `None`: it has none there.
    pub shown: Option<String>,
    pub error: Option<String>,
}

/// What the system answered.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Live {
    pub state: State,
    pub error: Option<String>,
    pub keys: BTreeMap<Action, KeyLive>,
    /// The desktop has a window to change the keys in.
    pub can_configure: bool,
}

impl Live {
    fn failed(why: impl Into<String>) -> Self {
        Live {
            state: State::Failed,
            error: Some(why.into()),
            ..Default::default()
        }
    }
}

/// One way to hold keys.
trait Grab: Send + Sync {
    fn route(&self) -> Route;
    /// Hold these keys and no others, until [`Self::stop`].
    fn start(&self, keys: Keys, back: Back);
    fn stop(&self);
    /// Ask the desktop for its window.
    fn configure(&self) {}
}

/// The app's side.
pub struct Hooks {
    pub act: Box<dyn Fn(Action) + Send + Sync>,
    pub changed: Box<dyn Fn() + Send + Sync>,
    /// The player said no in the desktop's window: the switch goes off, or every start would ask.
    pub refused: Box<dyn Fn() + Send + Sync>,
}

/// A key held down repeats on some systems; a release can get lost.
const HELD: Duration = Duration::from_secs(2);

#[derive(Default)]
struct Inner {
    grab: Option<Arc<dyn Grab>>,
    /// Goes up with each start and stop: what an older one still says counts no more.
    n: u64,
    live: Live,
    held: BTreeMap<Action, Instant>,
}

#[derive(Default)]
struct Shared {
    inner: Mutex<Inner>,
    /// One start or stop at a time.
    applying: Mutex<()>,
    hooks: OnceLock<Hooks>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The handle the backend holds. Before [`Host::attach`] (contract tests) it holds no key.
#[derive(Clone, Default)]
pub struct Host(Arc<Shared>);

/// The way back for one start of a [`Grab`].
#[derive(Clone)]
struct Back {
    shared: Weak<Shared>,
    n: u64,
}

impl Back {
    /// `false`: stopped, or started again since.
    #[cfg(target_os = "linux")]
    fn current(&self) -> bool {
        self.shared
            .upgrade()
            .is_some_and(|s| lock(&s.inner).n == self.n)
    }

    fn live(&self, live: Live) {
        let Some(s) = self.shared.upgrade() else {
            return;
        };
        {
            let mut i = lock(&s.inner);
            if i.n != self.n || i.live == live {
                return;
            }
            i.live = live;
        }
        if let Some(h) = s.hooks.get() {
            (h.changed)();
        }
    }

    #[cfg(target_os = "linux")]
    fn refused(&self) {
        if let Some(s) = self.shared.upgrade().filter(|_| self.current())
            && let Some(h) = s.hooks.get()
        {
            (h.refused)();
        }
    }

    fn key(&self, a: Action, down: bool) {
        self.key_at(a, down, Instant::now());
    }

    fn key_at(&self, a: Action, down: bool, now: Instant) {
        let Some(s) = self.shared.upgrade() else {
            return;
        };
        {
            let mut i = lock(&s.inner);
            if i.n != self.n {
                return;
            }
            if !down {
                i.held.remove(&a);
                return;
            }
            let before = i.held.insert(a, now);
            if before.is_some_and(|t| now.saturating_duration_since(t) < HELD) {
                return;
            }
        }
        if let Some(h) = s.hooks.get() {
            (h.act)(a);
        }
    }
}

impl Host {
    fn attach(&self, grab: Option<Arc<dyn Grab>>, hooks: Hooks) {
        lock(&self.0.inner).grab = grab;
        let _ = self.0.hooks.set(hooks);
    }

    /// Take, change or let go of the keys as `p` says. Blocks on the event loop's thread: never
    /// call it there.
    pub fn apply(&self, p: &HotkeyPrefs) {
        let _one = lock(&self.0.applying);
        let (grab, back) = {
            let mut i = lock(&self.0.inner);
            i.n += 1;
            i.held.clear();
            i.live = Live::default();
            let Some(g) = i.grab.clone() else {
                return;
            };
            if p.enabled {
                i.live.state = State::Starting;
            }
            let back = Back {
                shared: Arc::downgrade(&self.0),
                n: i.n,
            };
            (g, back)
        };
        grab.stop();
        if p.enabled {
            grab.start(keys(p), back);
        }
    }

    /// Every window hears the status as it is now.
    pub fn tell(&self) {
        if let Some(h) = self.0.hooks.get() {
            (h.changed)();
        }
    }

    pub fn configure(&self) {
        let g = lock(&self.0.inner).grab.clone();
        if let Some(g) = g {
            g.configure();
        }
    }

    pub fn route(&self) -> Option<Route> {
        lock(&self.0.inner).grab.as_ref().map(|g| g.route())
    }

    pub fn live(&self) -> Live {
        lock(&self.0.inner).live.clone()
    }

    /// In `setup`: from now on keys can be held; those of the settings are, off this thread.
    pub fn run<R: tauri::Runtime>(
        &self,
        app: &tauri::AppHandle<R>,
        backend: &Arc<dyn crate::contract::Backend>,
    ) {
        use tauri::Emitter;
        let weak = Arc::downgrade(backend);
        let (act, tell, no) = (app.clone(), app.clone(), weak.clone());
        let status = weak.clone();
        self.attach(
            system(app),
            Hooks {
                act: Box::new(move |a| run_action(&act, a)),
                changed: Box::new(move || {
                    if let Some(Ok(s)) = status.upgrade().map(|b| b.hotkeys_status()) {
                        let _ = tell.emit(crate::contract::hotkeys::HOTKEYS_EVENT, s);
                    }
                }),
                // Not on the caller's thread: it is the one that turning off ends.
                refused: Box::new(move || {
                    let b = no.clone();
                    std::thread::spawn(move || {
                        if let Some(b) = b.upgrade() {
                            b.hotkeys_refused();
                        }
                    });
                }),
            },
        );
        let host = self.clone();
        let _ = std::thread::Builder::new()
            .name("starorg-hotkeys-start".into())
            .spawn(move || {
                if let Some(b) = weak.upgrade() {
                    host.apply(&b.hotkeys_prefs());
                }
            });
    }
}

#[cfg(target_os = "linux")]
fn system<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> Option<Arc<dyn Grab>> {
    // The session's kind, not the window's: under XWayland a grab sees X windows' keys only.
    if std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty()) {
        return Some(Arc::new(portal::Portal::default()));
    }
    Some(Arc::new(direct::Direct::new(app)))
}

#[cfg(windows)]
fn system<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> Option<Arc<dyn Grab>> {
    Some(Arc::new(direct::Direct::new(app)))
}

#[cfg(not(any(windows, target_os = "linux")))]
fn system<R: tauri::Runtime>(_: &tauri::AppHandle<R>) -> Option<Arc<dyn Grab>> {
    None
}

/// Runs on the thread that saw the key (the event loop's, on Windows): nothing here waits.
fn run_action<R: tauri::Runtime>(app: &tauri::AppHandle<R>, a: Action) {
    use crate::game_overlay::{Ask, Switch};
    use tauri::{Emitter, Manager};
    let app = app.clone();
    let to_main = move |app: &tauri::AppHandle<R>| {
        let to = tauri::EventTarget::webview_window(crate::display::MAIN_LABEL);
        let _ = app.emit_to(to, crate::contract::hotkeys::HOTKEY_EVENT, a);
    };
    match a {
        Action::OverlayToggle => crate::deeplink::to_overlay(&app, Switch::Toggle),
        Action::OverlayBuild => {
            std::thread::spawn(move || {
                let Some(b) = app.try_state::<crate::contract::BackendState>() else {
                    return;
                };
                let host = b.0.telemetry_host().game_overlay();
                let building = matches!(host.ask(Ask::Status), Some(Ok(s)) if s.arrange.is_some());
                if building {
                    host.ask(Ask::ArrangeStop);
                } else {
                    // The main window has the designs and starts it, as its own button does.
                    to_main(&app);
                }
            });
        }
        Action::OverlayEditor => {
            crate::tray::show_main(&app);
            to_main(&app);
        }
    }
}

#[cfg(test)]
mod tests;
