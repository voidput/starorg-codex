//! The telemetry display window (docs/plans/specs/telemetry-display-window.md): a second
//! window for a touch panel such as the Corsair Xeneon Edge (2560x720, or 720x2560
//! upright), opened and closed from the Live telemetry page.
//!
//! - Up to [`Slot::COUNT`] of them ([`Slot`]): labels [`DISPLAY_LABELS`], read back by the strict
//!   [`slot_of`]. Slot 1 is the first display ([`DISPLAY_LABEL`]); each slot has its own status,
//!   mode, reopen, zoom and hold on the stream, and exactly the same permissions.
//! - Page `index.html?window=display`, with `&slot=2` to `6` for the others (the webview picks its
//!   root by that query). Its own capability (`capabilities/telemetry-display.json`) adds only window
//!   dragging, resize dragging, fullscreen and close to `core:default`; its frame is set from
//!   Rust (`telemetry_display_mode`), never from the webview.
//! - Its webview zoom follows the window's short side ([`zoom_for`]), set from Rust at creation
//!   and on every resize or scale change, so the panels' 11.5-13 px type reads at 16 px and more
//!   on the Edge. Settings -> Interface size stays the main window's.
//! - Three modes ([`DisplayMode`]): Windowed (the OS title bar and resize edges), Borderless
//!   (no frame: the bar's handle moves it, invisible edges in the page resize it) and
//!   Fullscreen. The frame (windowed or borderless) is remembered apart from fullscreen, so
//!   leaving fullscreen goes back to it. A first-ever open is Windowed; a display opened before
//!   modes existed stays Borderless ([`frame_for`]). [`set_mode`] switches a window that is
//!   open: live, or under Wayland by reopening it at its size ([`mode_plan`]).
//! - Size, position, fullscreen and monitor come from the display's own last state (the webview
//!   keeps them; the app has no window-state store). [`sanitize`] clamps the size, keeps a
//!   position only on a current monitor, and restores fullscreen only where the window can be
//!   put on the monitor it was on: a monitor of that name, the only one of that name (on Linux
//!   the name is the model), or the one a display set names by its name and place
//!   ([`MonitorAt`]). Otherwise it opens windowed at the saved size. Under Wayland a client
//!   cannot place a window, but it can ask for fullscreen on one output: the display does, and
//!   leaves fullscreen when the desktop put it on another one ([`check_landed`]: it could be the
//!   game's). A window never moved opens
//!   at [`DEFAULT_SIZE`], smaller on a small screen ([`default_size`]).
//! - Its live data is the main window's: the stream's events go to every window. It holds the
//!   stream while open; a closed window runs no JS, so [`on_window_event`] releases its hold.
//! - The main window closed for real closes them all (the app exits as before); hidden to the
//!   tray, they stay.

use crate::contract::BackendState;
use crate::contract::telemetry::{ScreenHolds, release_for, status_changed};
use serde::{Deserialize, Serialize};
use tauri::{Emitter, Manager};

/// The first display's label (slot 1).
pub const DISPLAY_LABEL: &str = "telemetry-display";
/// The label of every slot, in order. The capability lists the same ones, spelled out.
pub const DISPLAY_LABELS: [&str; Slot::COUNT] = [
    DISPLAY_LABEL,
    "telemetry-display-2",
    "telemetry-display-3",
    "telemetry-display-4",
    "telemetry-display-5",
    "telemetry-display-6",
];
/// Event name of [`DisplayStatus`]: the display opened or closed.
pub const DISPLAY_EVENT: &str = "telemetry-display";
/// The page it loads (main.ts picks the display's root by the query).
pub const DISPLAY_URL: &str = "index.html?window=display";
pub const DISPLAY_TITLE: &str = "StarOrg Codex telemetry display";
/// Default inner size (logical px), for a window that was never moved: three quarters of the
/// Edge, where the cockpit fits without scrolling ([`default_size`] makes it smaller on a
/// small screen).
pub const DEFAULT_SIZE: (f64, f64) = (1920.0, 540.0);
pub const MIN_SIZE: (f64, f64) = (640.0, 240.0);
pub const MAX_SIZE: (f64, f64) = (7680.0, 4320.0);
pub(crate) const MAIN_LABEL: &str = "main";
/// Whether a tap or click on a display makes it the active window. Not on Windows: the game lets
/// go of the mouse when it stops being the active window, so a tap on the touch panel left the
/// cursor on that screen. There the window is built `WS_EX_NOACTIVATE`; it keeps its taskbar
/// button, which (like opening it by hand) still gives it the keyboard.
const TAP_TAKES_FOCUS: bool = !cfg!(windows);

/// One display window: 1 to [`Slot::COUNT`]. A number outside that never becomes a slot, so no
/// command can name another window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub struct Slot(u8);

impl Slot {
    /// How many displays there can be. Each open one is a webview of its own and gets every event;
    /// one that is not open costs nothing. The capability, [`DISPLAY_LABELS`] and TS
    /// `DISPLAY_SLOTS` follow it (`the_capability_and_the_window_list_the_same_displays`).
    pub const COUNT: usize = 6;
    pub const FIRST: Self = Self(1);

    pub fn all() -> impl Iterator<Item = Self> {
        (1..=Self::COUNT as u8).map(Self)
    }

    pub fn label(self) -> &'static str {
        DISPLAY_LABELS[self.index()]
    }

    fn index(self) -> usize {
        usize::from(self.0) - 1
    }

    /// The page it loads: slot 1's is the one display's of before.
    fn url(self) -> String {
        match self.0 {
            1 => DISPLAY_URL.to_owned(),
            n => format!("{DISPLAY_URL}&slot={n}"),
        }
    }

    /// Its title: a number from the second on, so a desktop's window rule can tell them apart.
    fn title(self) -> String {
        match self.0 {
            1 => DISPLAY_TITLE.to_owned(),
            n => format!("{DISPLAY_TITLE} {n}"),
        }
    }
}

impl Default for Slot {
    fn default() -> Self {
        Self::FIRST
    }
}

impl TryFrom<u8> for Slot {
    type Error = String;
    fn try_from(n: u8) -> Result<Self, String> {
        Self::all()
            .find(|s| s.0 == n)
            .ok_or_else(|| format!("a display is 1 to {}, not {n}", Self::COUNT))
    }
}

impl From<Slot> for u8 {
    fn from(s: Slot) -> u8 {
        s.0
    }
}

/// The display a window label names, if it is exactly one of [`DISPLAY_LABELS`] (TS twin:
/// `slotOf` in `app/src/lib/display.ts`).
pub fn slot_of(label: &str) -> Option<Slot> {
    Slot::all().find(|s| s.label() == label)
}

/// WebView2's browser arguments for every app window (Windows only; other platforms ignore
/// them). Tauri's default as wry 0.58 builds it (`--disable-features=msWebOOUI,msPdfOOUI,
/// msSmartScreenProtection`, plus `--autoplay-policy=no-user-gesture-required` since wry's
/// `autoplay` is on), written down so that alert sounds never depend on a gesture: the display
/// window opened with the game is never focused or tapped, and its audio must start anyway.
/// Setting the option replaces wry's default, and every window sharing the WebView2 user data
/// folder must pass the same arguments or WebView2 refuses to create it: the main window gets
/// this from tauri.conf.json (`additionalBrowserArgs`, a test keeps the two equal), the display
/// from its builder.
pub const WEBVIEW_BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --autoplay-policy=no-user-gesture-required";

/// The window's frame when it is not fullscreen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DisplayFrame {
    /// The OS title bar, its buttons and resize edges.
    Windowed,
    /// No frame (the touch panel's look): the bar's handle moves it.
    Borderless,
}

/// What the display window shows: its frame, or fullscreen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DisplayMode {
    Windowed,
    Borderless,
    Fullscreen,
}

impl DisplayMode {
    /// The mode of a window with this frame, fullscreen or not.
    pub fn of(frame: DisplayFrame, fullscreen: bool) -> Self {
        match (fullscreen, frame) {
            (true, _) => Self::Fullscreen,
            (false, DisplayFrame::Windowed) => Self::Windowed,
            (false, DisplayFrame::Borderless) => Self::Borderless,
        }
    }
}

/// `telemetry_display_open`: the display's last state, as it saved it (all optional).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DisplayOpenRequest {
    /// Inner size, logical px.
    pub width: Option<f64>,
    pub height: Option<f64>,
    /// Outer position, physical px (`None` where the OS gives none, as on Wayland).
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub fullscreen: bool,
    /// The monitor's name as Tauri reports it (on Linux its model, not its connector).
    pub monitor: Option<String>,
    /// The frame it had (`None`: saved before modes existed, or never opened; [`frame_for`]).
    #[serde(default)]
    pub frame: Option<DisplayFrame>,
    /// The monitor a display set (or the monitor choice) names; it wins over `monitor`.
    #[serde(default)]
    pub on: Option<MonitorAt>,
}

/// A monitor chosen by name and place (its origin in physical px): two of one model differ by
/// their place.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MonitorAt {
    pub name: Option<String>,
    pub x: f64,
    pub y: f64,
}

/// `telemetry_display_mode`: the mode wanted, and the display's last state as it saved it (a
/// reopen while fullscreen opens at that size).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DisplayModeRequest {
    pub mode: DisplayMode,
    #[serde(default)]
    pub saved: DisplayOpenRequest,
}

/// Whether one display window is open (the Live page's button and [`DISPLAY_EVENT`]), and its
/// mode while open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisplayStatus {
    pub slot: Slot,
    pub open: bool,
    /// `None` while closed.
    pub mode: Option<DisplayMode>,
}

impl DisplayStatus {
    pub const fn closed(slot: Slot) -> Self {
        Self {
            slot,
            open: false,
            mode: None,
        }
    }
    fn open(slot: Slot, mode: DisplayMode) -> Self {
        Self {
            slot,
            open: true,
            mode: Some(mode),
        }
    }
}

/// The frame a window opens with: the one saved; none saved but a size (a display opened
/// before modes existed: it was borderless) Borderless; nothing saved (a first-ever open)
/// Windowed, so it can be sized with the OS's own edges before going borderless.
pub fn frame_for(req: &DisplayOpenRequest) -> DisplayFrame {
    match req.frame {
        Some(f) => f,
        None if req.width.is_some() || req.height.is_some() => DisplayFrame::Borderless,
        None => DisplayFrame::Windowed,
    }
}

/// How the frame changes in [`mode_plan`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameChange {
    Keep,
    /// `set_decorations` on the open window.
    Live(DisplayFrame),
    /// Close the window and open it again with this frame, at its size.
    Reopen(DisplayFrame),
}

/// The steps from a window's state to `target`: fullscreen on or off (`None`: as it is) and
/// the frame. Under Wayland (`wayland`) the frame is never changed live: GTK makes a
/// borderless window there with an empty custom title bar (so KWin draws no frame of its own),
/// and turning decorations back on later shows no title bar; a window made with decorations and
/// turned borderless can keep the compositor's frame. So the window is opened again with the
/// new frame. Elsewhere (X11, Windows, macOS) `set_decorations` applies at once.
pub fn mode_plan(
    frame: DisplayFrame,
    fullscreen: bool,
    target: DisplayMode,
    wayland: bool,
) -> (Option<bool>, FrameChange) {
    let want = match target {
        DisplayMode::Fullscreen => return ((!fullscreen).then_some(true), FrameChange::Keep),
        DisplayMode::Windowed => DisplayFrame::Windowed,
        DisplayMode::Borderless => DisplayFrame::Borderless,
    };
    let fs = fullscreen.then_some(false);
    let change = if want == frame {
        FrameChange::Keep
    } else if wayland {
        FrameChange::Reopen(want)
    } else {
        FrameChange::Live(want)
    };
    (fs, change)
}

/// A monitor as [`sanitize`] sees it: name and rectangle in physical px.
#[derive(Debug, Clone, PartialEq)]
pub struct MonitorRect {
    pub name: Option<String>,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl MonitorRect {
    fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.width && y < self.y + self.height
    }
}

/// The monitor of `monitors` the request names for fullscreen: the one at the chosen place with
/// the chosen name ([`MonitorAt`]), else the only one with the name; none when it is not there or
/// two share the name.
fn named_monitor(req: &DisplayOpenRequest, monitors: &[MonitorRect]) -> Option<usize> {
    let name = match &req.on {
        Some(on) => {
            let near = |a: f64, b: f64| (a - b).abs() < 1.0;
            let at = monitors
                .iter()
                .position(|m| m.name == on.name && near(m.x, on.x) && near(m.y, on.y));
            if at.is_some() {
                return at;
            }
            on.name.as_deref()
        }
        None => req.monitor.as_deref(),
    }
    .filter(|n| !n.is_empty())?;
    let mut it = monitors
        .iter()
        .enumerate()
        .filter(|(_, m)| m.name.as_deref() == Some(name));
    match (it.next(), it.next()) {
        (Some((i, _)), None) => Some(i),
        _ => None,
    }
}

/// A point on monitor `i` that is on no other one, for `set_fullscreen_on_monitor` (it takes the
/// first monitor holding the point). Under Wayland the rectangles are each monitor's logical ones
/// times its own scale, so with mixed scales one can lie over another's origin.
pub fn own_point(monitors: &[MonitorRect], i: usize) -> Option<(f64, f64)> {
    let m = monitors.get(i)?;
    let steps = [0.0, 0.25, 0.5, 0.75, 1.0];
    let along = |from: f64, len: f64, t: f64| from + ((len - 1.0).max(0.0) * t).round();
    steps
        .iter()
        .flat_map(|&ty| steps.iter().map(move |&tx| (tx, ty)))
        .map(|(tx, ty)| (along(m.x, m.width, tx), along(m.y, m.height, ty)))
        .find(|&(x, y)| {
            m.contains(x, y)
                && !monitors
                    .iter()
                    .enumerate()
                    .any(|(j, o)| j != i && o.contains(x, y))
        })
}

/// Where and how the window opens.
#[derive(Debug, Clone, PartialEq)]
pub struct Placement {
    /// Inner size, logical px.
    pub width: f64,
    pub height: f64,
    /// Outer position, physical px; `None`: centred.
    pub position: Option<(f64, f64)>,
    /// Fullscreen on this monitor (an index into the monitors given).
    pub fullscreen_on: Option<usize>,
    /// The frame ([`frame_for`]).
    pub frame: DisplayFrame,
}

fn size(v: Option<f64>, default: f64, min: f64, max: f64) -> f64 {
    match v {
        Some(v) if v.is_finite() => v.clamp(min, max).round(),
        _ => default,
    }
}

/// [`DEFAULT_SIZE`] on a screen of this logical size: at most nine tenths of its width, in the
/// Edge's 32:9, never under [`MIN_SIZE`]. Unknown screen: [`DEFAULT_SIZE`].
pub fn default_size(screen: Option<(f64, f64)>) -> (f64, f64) {
    let Some((w, _)) = screen.filter(|(w, h)| w.is_finite() && h.is_finite() && *w > 0.0) else {
        return DEFAULT_SIZE;
    };
    let width = (w * 0.9).floor().clamp(MIN_SIZE.0, DEFAULT_SIZE.0);
    let height = (width * 9.0 / 32.0).round().max(MIN_SIZE.1);
    (width, height)
}

/// The saved state made safe for the monitors there are now. `can_place`: the window system
/// lets the app put a window on a monitor (false under Wayland). `default`: the size of a
/// window never moved ([`default_size`]).
pub fn sanitize(
    req: &DisplayOpenRequest,
    monitors: &[MonitorRect],
    can_place: bool,
    default: (f64, f64),
) -> Placement {
    let width = size(req.width, default.0, MIN_SIZE.0, MAX_SIZE.0);
    let height = size(req.height, default.1, MIN_SIZE.1, MAX_SIZE.1);
    let position = match (req.x, req.y) {
        (Some(x), Some(y))
            if can_place
                && x.is_finite()
                && y.is_finite()
                && monitors.iter().any(|m| m.contains(x, y)) =>
        {
            Some((x.round(), y.round()))
        }
        _ => None,
    };
    let fullscreen_on = if req.fullscreen {
        // Not placeable (Wayland): only on a monitor that can be named without a doubt.
        named_monitor(req, monitors).filter(|&i| can_place || own_point(monitors, i).is_some())
    } else {
        None
    };
    Placement {
        width,
        height,
        position,
        fullscreen_on,
        frame: frame_for(req),
    }
}

/// The webview zoom for a window of this logical size: its short side over 480, from 1 to 3,
/// in steps of 0.05. 2560x720 and 720x2560 give 1.5 (a 1707x480 or 480x1707 page); 1280x360
/// gives 1 (as the main window). Mirrored in `app/src/lib/display.ts` (`zoomFor`).
pub fn zoom_for(width: f64, height: f64) -> f64 {
    if !(width.is_finite() && height.is_finite()) {
        return 1.0;
    }
    let short = width.min(height);
    if short <= 0.0 {
        return 1.0;
    }
    ((short / 480.0).clamp(1.0, 3.0) * 20.0).round() / 20.0
}

/// Zoom the display's webview for its size now.
fn apply_zoom<R: tauri::Runtime>(w: &tauri::WebviewWindow<R>) {
    let (Ok(sf), Ok(s)) = (w.scale_factor(), w.inner_size()) else {
        return;
    };
    if sf > 0.0 {
        let _ = w.set_zoom(zoom_for(f64::from(s.width) / sf, f64::from(s.height) / sf));
    }
}

/// How the unfocused open (the open when the game starts) builds the window: shown by the
/// builder itself, never `show()`n or focused afterwards. Windows activates a window shown
/// after it was built (tao clears its no-focus marker at the end of creation), so the place and
/// the fullscreen go into the builder too.
#[derive(Debug, Clone, PartialEq)]
pub struct UnfocusedPlan {
    /// Outer position in logical px for the builder (the saved physical place divided by the
    /// scale of the monitor it is on); `None`: centred.
    pub position: Option<(f64, f64)>,
    /// Fullscreen from the builder, on the monitor `position` is on. Note: tao activates a
    /// window that goes fullscreen on Windows either way (builder or later), so a display set
    /// to open fullscreen still takes the focus there.
    pub fullscreen: bool,
}

/// The builder's place for an unfocused open of `p` (`scales[i]` is `monitors[i]`'s scale).
pub fn unfocused_plan(p: &Placement, monitors: &[MonitorRect], scales: &[f64]) -> UnfocusedPlan {
    let scale_at = |i: usize| {
        scales
            .get(i)
            .copied()
            .filter(|s| s.is_finite() && *s > 0.0)
            .unwrap_or(1.0)
    };
    if let Some((i, r)) = p
        .fullscreen_on
        .and_then(|i| monitors.get(i).map(|r| (i, r)))
    {
        let s = scale_at(i);
        return UnfocusedPlan {
            position: Some((r.x / s, r.y / s)),
            fullscreen: true,
        };
    }
    let position = p.position.map(|(x, y)| {
        let s = monitors
            .iter()
            .position(|m| m.contains(x, y))
            .map_or(1.0, scale_at);
        (x / s, y / s)
    });
    UnfocusedPlan {
        position,
        fullscreen: false,
    }
}

/// A monitor's name; `None` for none and for an empty one (KWin's virtual outputs): that names
/// nothing.
pub(crate) fn monitor_name(m: &tauri::Monitor) -> Option<String> {
    m.name().filter(|n| !n.is_empty()).cloned()
}

fn rects(monitors: &[tauri::Monitor]) -> Vec<MonitorRect> {
    monitors
        .iter()
        .map(|m| {
            let (p, s) = (m.position(), m.size());
            MonitorRect {
                name: monitor_name(m),
                x: f64::from(p.x),
                y: f64::from(p.y),
                width: f64::from(s.width),
                height: f64::from(s.height),
            }
        })
        .collect()
}

/// A window's frame now (decorated or not).
fn frame_now<R: tauri::Runtime>(w: &tauri::WebviewWindow<R>) -> DisplayFrame {
    if w.is_decorated().unwrap_or(false) {
        DisplayFrame::Windowed
    } else {
        DisplayFrame::Borderless
    }
}

fn mode_now<R: tauri::Runtime>(w: &tauri::WebviewWindow<R>) -> DisplayMode {
    DisplayMode::of(frame_now(w), w.is_fullscreen().unwrap_or(false))
}

pub fn status<R: tauri::Runtime>(app: &tauri::AppHandle<R>, slot: Slot) -> DisplayStatus {
    app.get_webview_window(slot.label())
        .map_or(DisplayStatus::closed(slot), |w| {
            DisplayStatus::open(slot, mode_now(&w))
        })
}

/// One open display as `telemetry_display_windows` lists it: its mode and the monitor it is on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DisplayWindow {
    pub slot: Slot,
    pub mode: DisplayMode,
    /// `None` when the system does not say.
    pub monitor: Option<DisplayMonitor>,
}

/// The open displays, by slot.
pub fn windows<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> Vec<DisplayWindow> {
    // Asked once, and only when a window says which monitor it is on.
    let all = std::cell::OnceCell::new();
    Slot::all()
        .filter_map(|slot| {
            let w = app.get_webview_window(slot.label())?;
            let monitor = w.current_monitor().ok().flatten().and_then(|m| {
                let at = rects(std::slice::from_ref(&m)).pop()?;
                let same = |l: &&DisplayMonitor| {
                    (&l.name, l.x, l.y, l.width) == (&at.name, at.x, at.y, at.width)
                };
                let all = all.get_or_init(|| monitors_now(app).monitors);
                all.iter().find(same).cloned()
            });
            Some(DisplayWindow {
                slot,
                mode: mode_now(&w),
                monitor,
            })
        })
        .collect()
}

/// One monitor as `telemetry_display_monitors` lists it (Cockpits > Display settings, the monitor
/// choice). Rectangle in physical px, `scale` its scale factor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DisplayMonitor {
    /// The name Tauri reports, which saved places and sets are matched by (on Windows a device
    /// path); `None` when it has none.
    pub name: Option<String>,
    /// What the player reads ([`crate::monitor_models`]); `None` when nothing names it.
    #[serde(default)]
    pub model: Option<String>,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub scale: f64,
    /// The desktop's main one (`crate::main_monitor`).
    pub primary: bool,
    /// The pixels it really has, for the player to read: under Wayland `width` and `height` are
    /// GTK's, by a scale rounded up.
    pub pixel_width: u32,
    pub pixel_height: u32,
}

/// `telemetry_display_monitors`: the monitors there are now, and whether the app may put a
/// window on one (`can_place` false under Wayland: the desktop places windows; only fullscreen
/// can name its monitor there).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DisplayMonitors {
    pub monitors: Vec<DisplayMonitor>,
    pub can_place: bool,
}

/// The monitors in [`DisplayMonitors`] form; `main` is the primary one's index, `found` the models
/// the system tells apart from the monitors' names.
pub fn monitor_list(
    monitors: &[MonitorRect],
    scales: &[f64],
    main: Option<usize>,
    pixels: &[(u32, u32)],
    found: &[crate::monitor_models::Found],
    can_place: bool,
) -> DisplayMonitors {
    DisplayMonitors {
        monitors: monitors
            .iter()
            .enumerate()
            .map(|(i, m)| {
                let of_rect = (m.width as u32, m.height as u32);
                let (pixel_width, pixel_height) = pixels.get(i).copied().unwrap_or(of_rect);
                DisplayMonitor {
                    name: m.name.clone(),
                    model: crate::monitor_models::model(m.name.as_deref(), found),
                    x: m.x,
                    y: m.y,
                    width: m.width,
                    height: m.height,
                    scale: scales
                        .get(i)
                        .copied()
                        .filter(|s| s.is_finite() && *s > 0.0)
                        .unwrap_or(1.0),
                    primary: main == Some(i),
                    pixel_width,
                    pixel_height,
                }
            })
            .collect(),
        can_place,
    }
}

/// The monitors now, for the main window's monitor choice.
pub fn monitors_now<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> DisplayMonitors {
    let now = crate::main_monitor::now(app);
    let scales: Vec<f64> = now.list.iter().map(|m| m.scale_factor()).collect();
    let can_place = crate::gpu::session_now() != crate::gpu::Session::Wayland;
    let found = crate::monitor_models::found();
    monitor_list(
        &rects(&now.list),
        &scales,
        now.main,
        &now.pixels,
        &found,
        can_place,
    )
}

/// Where a reopen ([`set_mode`] under Wayland) is. The window's hold on the stream is kept
/// throughout (same label); only a failed or cancelled reopen lets go of it.
#[derive(Debug, Clone, Default, PartialEq)]
enum ReopenPhase {
    /// No reopen.
    #[default]
    Idle,
    /// The old window is closing; it opens again with this request once it is gone.
    Closing(Box<DisplayOpenRequest>),
    /// The old window is gone and the new one is being opened (off the event loop).
    Opening,
    /// Closed by hand (or the main window went) while [`Opening`](Self::Opening): no new
    /// window, or close it as soon as it is there.
    Cancelled,
}

impl ReopenPhase {
    /// The window is switched by reopening it with `req`.
    fn start(&mut self, req: DisplayOpenRequest) {
        *self = Self::Closing(Box::new(req));
    }

    /// The display window was destroyed: the request to open it again with, if a reopen is
    /// pending ([`Opening`](Self::Opening) then); otherwise none (let go of the stream).
    fn destroyed(&mut self) -> Option<DisplayOpenRequest> {
        match std::mem::take(self) {
            Self::Closing(req) => {
                *self = Self::Opening;
                Some(*req)
            }
            _ => None,
        }
    }

    /// [`close`] by hand. A window that is closing for a reopen just closes (its `Destroyed`
    /// lets go); one being opened again is cancelled. `window_there`: a display window exists.
    fn cancel(&mut self, window_there: bool) {
        match self {
            Self::Closing(_) => *self = Self::Idle,
            Self::Opening if !window_there => *self = Self::Cancelled,
            _ => {}
        }
    }

    /// The reopen thread, once it has waited for the old window: true to open the new one;
    /// false (back to idle, let go) when the reopen was cancelled or the old window is still
    /// there (`old_gone` false: `open` would only bring the dying window to the front).
    fn may_open(&mut self, old_gone: bool) -> bool {
        let go = *self == Self::Opening && old_gone;
        if !go {
            *self = Self::Idle;
        }
        go
    }

    /// The new window is open: true when the reopen was cancelled meanwhile (close it again).
    fn opened(&mut self) -> bool {
        std::mem::take(self) == Self::Cancelled
    }
}

/// One phase per slot.
#[derive(Default)]
struct Reopen([std::sync::Mutex<ReopenPhase>; Slot::COUNT]);

fn reopen_slot<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    slot: Slot,
) -> std::sync::MutexGuard<'_, ReopenPhase> {
    if app.try_state::<Reopen>().is_none() {
        app.manage(Reopen::default());
    }
    app.state::<Reopen>().inner().0[slot.index()]
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Switch the open display `slot` to `mode` (`saved`: its last state, as it saved it, for a reopen
/// while fullscreen). Closed: nothing. Tells the windows ([`DISPLAY_EVENT`]) unless it reopens
/// (the new window's open does).
pub fn set_mode<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    slot: Slot,
    mode: DisplayMode,
    saved: &DisplayOpenRequest,
) -> DisplayStatus {
    let wayland = crate::gpu::session_now() == crate::gpu::Session::Wayland;
    set_mode_on(app, slot, mode, saved, wayland)
}

/// [`set_mode`] on a session that is Wayland or not (`wayland`), so tests reach both branches.
pub(crate) fn set_mode_on<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    slot: Slot,
    mode: DisplayMode,
    saved: &DisplayOpenRequest,
    wayland: bool,
) -> DisplayStatus {
    let Some(w) = app.get_webview_window(slot.label()) else {
        return DisplayStatus::closed(slot);
    };
    let frame = frame_now(&w);
    let fullscreen = w.is_fullscreen().unwrap_or(false);
    let (fs, change) = mode_plan(frame, fullscreen, mode, wayland);
    if let FrameChange::Reopen(f) = change {
        let mut req = DisplayOpenRequest {
            fullscreen: false,
            frame: Some(f),
            ..saved.clone()
        };
        // Windowed now: its size now (fresher than the saved one); no position under Wayland.
        if let (false, Ok(sf), Ok(s)) = (fullscreen, w.scale_factor(), w.inner_size())
            && sf > 0.0
            && s.width > 0
            && s.height > 0
        {
            req.width = Some(f64::from(s.width) / sf);
            req.height = Some(f64::from(s.height) / sf);
        }
        reopen_slot(app, slot).start(req);
        if w.close().is_err() {
            *reopen_slot(app, slot) = ReopenPhase::Idle;
        }
        return DisplayStatus::open(slot, DisplayMode::of(f, false));
    }
    if let Some(on) = fs {
        let _ = w.set_fullscreen(on);
    }
    let frame = match change {
        FrameChange::Live(f) => {
            let _ = w.set_decorations(f == DisplayFrame::Windowed);
            f
        }
        _ => frame,
    };
    let st = DisplayStatus::open(slot, DisplayMode::of(frame, fs.unwrap_or(fullscreen)));
    let _ = app.emit(DISPLAY_EVENT, st);
    st
}

/// The reopen phase by name, for the contract tests.
#[cfg(test)]
pub(crate) fn reopen_phase<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    slot: Slot,
) -> &'static str {
    match *reopen_slot(app, slot) {
        ReopenPhase::Idle => "idle",
        ReopenPhase::Closing(_) => "closing",
        ReopenPhase::Opening => "opening",
        ReopenPhase::Cancelled => "cancelled",
    }
}

/// The display `slot` was destroyed: open it again if a reopen is pending, else let go.
fn display_gone<R: tauri::Runtime>(app: &tauri::AppHandle<R>, slot: Slot) {
    let pending = reopen_slot(app, slot).destroyed();
    match pending {
        Some(req) => reopen(app, slot, req),
        None => released(app, slot),
    }
}

/// The old window is gone: open it again (`req`), keeping its hold; let go if it is still
/// there after 2 s, if the reopen was cancelled meanwhile ([`close`]) or if the open fails.
/// Off the event loop (as the open command), once the manager has let go of the old label.
fn reopen<R: tauri::Runtime>(app: &tauri::AppHandle<R>, slot: Slot, req: DisplayOpenRequest) {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut gone = false;
        for _ in 0..100 {
            if app.get_webview_window(slot.label()).is_none() {
                gone = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        if !reopen_slot(&app, slot).may_open(gone) {
            released(&app, slot);
            return;
        }
        let opened = open(&app, slot, &req, true);
        let cancelled = reopen_slot(&app, slot).opened();
        match opened {
            // Closed while it opened: close the new one too (its Destroyed lets go).
            Ok(_) if cancelled => {
                if let Some(w) = app.get_webview_window(slot.label()) {
                    let _ = w.close();
                }
            }
            Ok(_) => {}
            Err(_) => released(&app, slot),
        }
    });
}

/// What the request opens on the monitors there are now: the placement, the monitors, and
/// whether the app can place windows here (not under Wayland).
fn placement<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    req: &DisplayOpenRequest,
) -> (Placement, Vec<MonitorRect>, Vec<f64>, bool) {
    let now = crate::main_monitor::now(app);
    let rects = rects(&now.list);
    let scales: Vec<f64> = now.list.iter().map(|m| m.scale_factor()).collect();
    let screen = now.main.map(|i| {
        let m = &now.list[i];
        let s = m.size().to_logical::<f64>(m.scale_factor());
        (s.width, s.height)
    });
    let can_place = crate::gpu::session_now() != crate::gpu::Session::Wayland;
    let p = sanitize(req, &rects, can_place, default_size(screen));
    (p, rects, scales, can_place)
}

/// Open the display `slot` where the request says, also when it is open already (a display set):
/// an open window is closed and opened again there, keeping its hold on the stream. Blocks up to
/// 3 s while an earlier reopen of it finishes: not on the event loop.
pub fn place<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    slot: Slot,
    req: &DisplayOpenRequest,
    focus: bool,
) -> tauri::Result<DisplayStatus> {
    let mut closing = None;
    for _ in 0..150 {
        // Looked up before the lock; the phase is asked and set under it, so a reopen that
        // begins in between is waited for and not written over.
        let w = app.get_webview_window(slot.label());
        {
            let mut phase = reopen_slot(app, slot);
            if !matches!(*phase, ReopenPhase::Opening | ReopenPhase::Cancelled) {
                if w.is_some() {
                    phase.start(req.clone());
                }
                closing = w;
                break;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let Some(w) = closing else {
        return open(app, slot, req, focus);
    };
    if let Err(e) = w.close() {
        *reopen_slot(app, slot) = ReopenPhase::Idle;
        return Err(e);
    }
    // As asked; the reopened window tells what it became.
    Ok(DisplayStatus::open(
        slot,
        DisplayMode::of(frame_for(req), req.fullscreen),
    ))
}

/// Open the display `slot` (or bring it to the front when it is open). `focus` false (the open
/// when the game starts): built unfocused and never focused, so the game keeps the keyboard; an
/// open display is left as it is.
pub fn open<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    slot: Slot,
    req: &DisplayOpenRequest,
    focus: bool,
) -> tauri::Result<DisplayStatus> {
    if let Some(w) = app.get_webview_window(slot.label()) {
        if focus {
            let _ = w.unminimize();
            let _ = w.show();
            let _ = w.set_focus();
        }
        return Ok(DisplayStatus::open(slot, mode_now(&w)));
    }
    let (p, rects, scales, can_place) = placement(app, req);
    // Under Wayland fullscreen names its output on the built window; the builder cannot.
    let cover = p.fullscreen_on.filter(|_| !can_place);
    let st = DisplayStatus::open(slot, DisplayMode::of(p.frame, p.fullscreen_on.is_some()));
    if !focus {
        let plan = unfocused_plan(&p, &rects, &scales);
        let mut b = tauri::WebviewWindowBuilder::new(
            app,
            slot.label(),
            tauri::WebviewUrl::App(slot.url().into()),
        )
        .title(slot.title())
        .decorations(p.frame == DisplayFrame::Windowed)
        .resizable(true)
        .inner_size(p.width, p.height)
        .min_inner_size(MIN_SIZE.0, MIN_SIZE.1)
        .additional_browser_args(WEBVIEW_BROWSER_ARGS)
        .focused(false)
        .focusable(TAP_TAKES_FOCUS)
        .fullscreen(plan.fullscreen && cover.is_none())
        .visible(true);
        b = match plan.position {
            Some((x, y)) => b.position(x, y),
            None => b.center(),
        };
        let w = b.build()?;
        opened(app, slot);
        if let Some(i) = cover {
            cover_monitor(&w, slot, &rects, i);
        }
        apply_zoom(&w);
        let _ = app.emit(DISPLAY_EVENT, st);
        return Ok(st);
    }
    let mut b = tauri::WebviewWindowBuilder::new(
        app,
        slot.label(),
        tauri::WebviewUrl::App(slot.url().into()),
    )
    .title(slot.title())
    .decorations(p.frame == DisplayFrame::Windowed)
    .resizable(true)
    .inner_size(p.width, p.height)
    .min_inner_size(MIN_SIZE.0, MIN_SIZE.1)
    .additional_browser_args(WEBVIEW_BROWSER_ARGS)
    .focusable(TAP_TAKES_FOCUS)
    .visible(false);
    if p.position.is_none() {
        b = b.center();
    }
    let w = b.build()?;
    opened(app, slot);
    if let Some((x, y)) = p.position {
        let _ = w.set_position(tauri::PhysicalPosition::new(x as i32, y as i32));
    }
    if let Some(i) = cover {
        cover_monitor(&w, slot, &rects, i);
    } else if let Some(r) = p.fullscreen_on.and_then(|i| rects.get(i)) {
        // Onto the remembered monitor first: fullscreen covers the monitor the window is on.
        let _ = w.set_position(tauri::PhysicalPosition::new(r.x as i32, r.y as i32));
        let _ = w.set_fullscreen(true);
    }
    apply_zoom(&w);
    let _ = w.show();
    let _ = w.set_focus();
    let _ = app.emit(DISPLAY_EVENT, st);
    Ok(st)
}

/// A new window of `slot` is there: a reopen left waiting for a window that went before it asked
/// must not open one more later.
fn opened<R: tauri::Runtime>(app: &tauri::AppHandle<R>, slot: Slot) {
    let mut phase = reopen_slot(app, slot);
    if matches!(*phase, ReopenPhase::Closing(_)) {
        *phase = ReopenPhase::Idle;
    }
}

/// Fullscreen on monitor `i` under Wayland, checked afterwards ([`check_landed`]).
fn cover_monitor<R: tauri::Runtime>(
    w: &tauri::WebviewWindow<R>,
    slot: Slot,
    monitors: &[MonitorRect],
    i: usize,
) {
    if let (Some((x, y)), Some(r)) = (own_point(monitors, i), monitors.get(i))
        && w.set_fullscreen_on_monitor(tauri::PhysicalPosition::new(x, y))
            .is_ok()
    {
        check_landed(w, slot, (r.x, r.y));
    }
}

/// A Wayland desktop may take the output only as a wish. Watch where the window went for 3 s: on
/// another monitor (it could be the game's) it leaves fullscreen, and the windows are told.
fn check_landed<R: tauri::Runtime>(w: &tauri::WebviewWindow<R>, slot: Slot, want: (f64, f64)) {
    let w = w.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut elsewhere = false;
        for _ in 0..30 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            if !w.is_fullscreen().unwrap_or(false) {
                continue;
            }
            elsewhere = match w.current_monitor() {
                Ok(Some(m)) => {
                    let p = m.position();
                    (f64::from(p.x), f64::from(p.y)) != want
                }
                _ => continue,
            };
            if !elsewhere {
                return;
            }
        }
        if elsewhere {
            let _ = w.set_fullscreen(false);
            let mode = DisplayMode::of(frame_now(&w), false);
            let _ = w
                .app_handle()
                .emit(DISPLAY_EVENT, DisplayStatus::open(slot, mode));
        }
    });
}

/// Close the display `slot`, if open (its `Destroyed` event releases its hold).
pub fn close<R: tauri::Runtime>(app: &tauri::AppHandle<R>, slot: Slot) -> DisplayStatus {
    let w = app.get_webview_window(slot.label());
    // A close by hand ends a reopen in progress, also between the old window and the new one.
    reopen_slot(app, slot).cancel(w.is_some());
    if let Some(w) = w {
        let _ = w.close();
    }
    DisplayStatus::closed(slot)
}

/// The display `slot` closed: let go of the stream (it stops if no other window holds it) and
/// tell the windows. Runs off the event loop; the backend's stop can take a moment.
pub fn released<R: tauri::Runtime>(app: &tauri::AppHandle<R>, slot: Slot) {
    let _ = app.emit(DISPLAY_EVENT, DisplayStatus::closed(slot));
    crate::draft_display::display_closed(app, slot);
    let (Some(b), Some(holds)) = (
        app.try_state::<BackendState>(),
        app.try_state::<ScreenHolds>(),
    ) else {
        return;
    };
    let b = b.0.clone();
    let holds = holds.inner().clone();
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        if release_for(b.as_ref(), &holds, slot.label()).is_ok() {
            status_changed(&app, slot.label());
        }
    });
}

/// What [`on_window_event`] does for a window event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reaction {
    /// A display was resized or moved to another scale: zoom it again.
    Zoom(Slot),
    /// A display closed: let go of its hold on the stream.
    Release(Slot),
    /// The main window closed for real: close every display too.
    CloseDisplays,
    Nothing,
}

/// The reaction to event `e` of the window `label`.
pub fn reaction(label: &str, e: &tauri::WindowEvent) -> Reaction {
    use tauri::WindowEvent as E;
    match (slot_of(label), e) {
        (Some(s), E::Resized(_) | E::ScaleFactorChanged { .. }) => Reaction::Zoom(s),
        (Some(s), E::Destroyed) => Reaction::Release(s),
        (None, E::Destroyed) if label == MAIN_LABEL => Reaction::CloseDisplays,
        _ => Reaction::Nothing,
    }
}

/// `tauri::Builder::on_window_event` for a display (zoom, release) and for the main window
/// (a real close closes every display too).
pub fn on_window_event<R: tauri::Runtime>(w: &tauri::Window<R>, e: &tauri::WindowEvent) {
    let app = w.app_handle();
    match reaction(w.label(), e) {
        Reaction::Zoom(slot) => {
            if let Some(wv) = app.get_webview_window(slot.label()) {
                apply_zoom(&wv);
            }
        }
        Reaction::Release(slot) => display_gone(app, slot),
        Reaction::CloseDisplays => {
            if let Some(b) = app.try_state::<BackendState>() {
                b.0.telemetry_host().game_overlay().close_with_main(app);
            }
            for slot in Slot::all() {
                close(app, slot);
            }
        }
        Reaction::Nothing => {}
    }
}

// ---- Commands it may call ------------------------------------------------------------------

/// The app commands a display window may call: `display-commands.json` (one list, also read
/// by the display renders, which fail when the window calls anything else). Tauri's
/// capabilities grant this app's commands to every window alike (no AppManifest command
/// list), so [`guard`] refuses the rest for every display's label in Rust: script in the display
/// cannot reach the LAN devices, the store, the settings or any other command.
fn display_commands() -> &'static [String] {
    &display_list().commands
}

fn display_list() -> &'static Listed {
    static LIST: std::sync::OnceLock<Listed> = std::sync::OnceLock::new();
    LIST.get_or_init(|| listed(include_str!("../display-commands.json")))
}

/// The same for the game overlay's window (`game-overlay-commands.json`): it says that it listens
/// and reads the teammates. Nothing it can call sends anything. `arranging` counts only while the
/// player arranges it on screen ([`arranging`]).
fn game_overlay_commands() -> &'static Listed {
    static LIST: std::sync::OnceLock<Listed> = std::sync::OnceLock::new();
    LIST.get_or_init(|| listed(include_str!("../game-overlay-commands.json")))
}

#[derive(Deserialize, Default)]
struct Listed {
    commands: Vec<String>,
    #[serde(default)]
    arranging: Vec<String>,
    /// Refused while an assistant's draft is on the display ([`crate::draft_display`]).
    #[serde(default)]
    draft_blocks: Vec<String>,
}

/// A broken list refuses everything from the window (the tests below catch it).
fn listed(file: &str) -> Listed {
    serde_json::from_str(file).unwrap_or_default()
}

/// The player arranges the game overlay on screen. Set by its host alone
/// (`game_overlay/host.rs`).
static ARRANGING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Open or shut the few commands the overlay's window may call only while it is arranged.
pub(crate) fn arranging(on: bool) {
    ARRANGING.store(on, std::sync::atomic::Ordering::SeqCst);
}

/// Whether the window `label` may call the app command `cmd`: every command from the other
/// windows, the listed ones from a display and from the game overlay. A label that only starts
/// like one of theirs gets no more than they do.
pub fn display_may_call(label: &str, cmd: &str) -> bool {
    may_call(
        label,
        cmd,
        ARRANGING.load(std::sync::atomic::Ordering::SeqCst),
    )
}

fn may_call(label: &str, cmd: &str, arranging: bool) -> bool {
    let has = |list: &[String]| list.iter().any(|c| c == cmd);
    if label.starts_with(DISPLAY_LABEL) {
        has(display_commands())
    } else if label.starts_with(crate::game_overlay::LABEL) {
        let its = game_overlay_commands();
        has(&its.commands)
            || (arranging && label == crate::game_overlay::LABEL && has(&its.arranging))
    } else {
        true
    }
}

/// Wrap the app's invoke handler: a command the display window may not call is refused
/// (`invalid`, nothing runs) before it reaches its handler. Plugin commands (the window's
/// drag, resize, fullscreen and close) do not come here: its capability decides those.
/// While a display shows an assistant's draft, the commands by which a cockpit acts are refused too.
pub fn guard<R: tauri::Runtime>(
    handler: impl Fn(tauri::ipc::Invoke<R>) -> bool + Send + Sync + 'static,
) -> impl Fn(tauri::ipc::Invoke<R>) -> bool + Send + Sync + 'static {
    move |invoke: tauri::ipc::Invoke<R>| {
        let (w, cmd) = (invoke.message.webview_ref(), invoke.message.command());
        let refused = if !display_may_call(w.label(), cmd) {
            Some("This window cannot do this; use the main window.")
        } else if display_list().draft_blocks.iter().any(|c| c == cmd)
            && w.try_state::<crate::draft_display::DraftDisplay>()
                .is_some_and(|d| d.blocks(w.label()))
        {
            Some("This display shows a draft: its keys do nothing.")
        } else {
            None
        };
        if let Some(why) = refused {
            invoke
                .resolver
                .reject(crate::contract::types::AppError::new(
                    crate::contract::types::ErrorCode::Invalid,
                    why,
                ));
            return true;
        }
        handler(invoke)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mon(name: &str, x: f64, y: f64, w: f64, h: f64) -> MonitorRect {
        MonitorRect {
            name: Some(name.into()),
            x,
            y,
            width: w,
            height: h,
        }
    }

    /// A desk with a 2560x1440 main screen and a synthetic Edge below it.
    fn desk() -> Vec<MonitorRect> {
        vec![
            mon("MOCK-MAIN", 0.0, 0.0, 2560.0, 1440.0),
            mon("MOCK-EDGE", 0.0, 1440.0, 2560.0, 720.0),
        ]
    }

    fn placed(position: Option<(f64, f64)>, fullscreen_on: Option<usize>) -> Placement {
        Placement {
            width: 1280.0,
            height: 360.0,
            position,
            fullscreen_on,
            frame: DisplayFrame::Borderless,
        }
    }

    #[test]
    fn the_unfocused_open_puts_the_place_in_the_builder_in_logical_px() {
        // The Edge at 150%: its physical place is divided by its own scale.
        let plan = unfocused_plan(&placed(Some((300.0, 1500.0)), None), &desk(), &[1.0, 1.5]);
        assert_eq!(
            plan,
            UnfocusedPlan {
                position: Some((200.0, 1000.0)),
                fullscreen: false
            }
        );
        // On the main screen at 100%: unchanged.
        let plan = unfocused_plan(&placed(Some((40.0, 60.0)), None), &desk(), &[1.0, 1.5]);
        assert_eq!(plan.position, Some((40.0, 60.0)));
    }

    #[test]
    fn the_unfocused_open_is_centred_without_a_place_and_fullscreen_from_the_builder() {
        assert_eq!(
            unfocused_plan(&placed(None, None), &desk(), &[1.0, 1.0]),
            UnfocusedPlan {
                position: None,
                fullscreen: false
            }
        );
        // Fullscreen on the Edge: the builder goes to that monitor's origin and fullscreen.
        let plan = unfocused_plan(&placed(Some((10.0, 10.0)), Some(1)), &desk(), &[1.0, 2.0]);
        assert_eq!(
            plan,
            UnfocusedPlan {
                position: Some((0.0, 720.0)),
                fullscreen: true
            }
        );
        // A bad scale or a place off every monitor: scale 1.
        let plan = unfocused_plan(&placed(Some((9000.0, 9000.0)), None), &desk(), &[f64::NAN]);
        assert_eq!(plan.position, Some((9000.0, 9000.0)));
    }

    #[test]
    fn the_monitor_list_marks_the_main_one_and_mends_bad_scales() {
        let l = monitor_list(
            &desk(),
            &[1.25, f64::NAN],
            Some(0),
            &[(1600, 900)],
            &[],
            true,
        );
        assert_eq!(
            (l.monitors[0].pixel_width, l.monitors[0].pixel_height),
            (1600, 900)
        );
        assert_eq!(l.monitors[1].pixel_height, 720, "not told: the rectangle's");
        assert!(l.can_place);
        assert_eq!(l.monitors.len(), 2);
        assert_eq!(l.monitors[0].name.as_deref(), Some("MOCK-MAIN"));
        assert!(l.monitors[0].primary);
        assert_eq!(l.monitors[0].scale, 1.25);
        assert!(!l.monitors[1].primary);
        assert_eq!(
            l.monitors[1].scale, 1.0,
            "a scale that is not a number reads as 1"
        );
        assert_eq!((l.monitors[1].y, l.monitors[1].height), (1440.0, 720.0));
        // Two monitors of one name: only the main one is primary.
        let twins = vec![
            mon("SAME", 0.0, 0.0, 1920.0, 1080.0),
            mon("SAME", 1920.0, 0.0, 1920.0, 1080.0),
        ];
        let l = monitor_list(&twins, &[], Some(1), &[], &[], false);
        assert_eq!(
            l.monitors.iter().map(|m| m.primary).collect::<Vec<_>>(),
            [false, true]
        );
        assert!(!l.can_place);
        assert_eq!(l.monitors[0].scale, 1.0, "a missing scale reads as 1");
        let json = serde_json::to_value(&l).unwrap();
        assert_eq!(json["can_place"], serde_json::json!(false));
        assert_eq!(json["monitors"][1]["name"], serde_json::json!("SAME"));
    }

    #[test]
    fn zoom_follows_the_short_side() {
        assert_eq!(zoom_for(2560.0, 720.0), 1.5);
        assert_eq!(zoom_for(720.0, 2560.0), 1.5);
        assert_eq!(zoom_for(1920.0, 540.0), 1.15, "1.125 to the 0.05 step");
        assert_eq!(zoom_for(1280.0, 360.0), 1.0);
        assert_eq!(zoom_for(640.0, 240.0), 1.0, "never below 1");
        assert_eq!(zoom_for(7680.0, 4320.0), 3.0, "never above 3");
        assert_eq!(zoom_for(0.0, 0.0), 1.0);
        assert_eq!(zoom_for(f64::NAN, 720.0), 1.0);
    }

    #[test]
    fn sanitize_keeps_what_fits_and_centres_the_rest() {
        let saved = DisplayOpenRequest {
            width: Some(2560.0),
            height: Some(720.0),
            x: Some(0.0),
            y: Some(1440.0),
            fullscreen: true,
            monitor: Some("MOCK-EDGE".into()),
            frame: None,
            on: None,
        };
        let p = sanitize(&saved, &desk(), true, DEFAULT_SIZE);
        assert_eq!((p.width, p.height), (2560.0, 720.0));
        assert_eq!(p.position, Some((0.0, 1440.0)));
        assert_eq!(p.fullscreen_on, Some(1));
        // The Edge unplugged: no position there, and never fullscreen on another monitor.
        let p = sanitize(&saved, &desk()[..1], true, DEFAULT_SIZE);
        assert_eq!(p.position, None, "off-screen: centred");
        assert_eq!(p.fullscreen_on, None);
        // Nothing saved: the default size, centred, windowed.
        let p = sanitize(&DisplayOpenRequest::default(), &desk(), true, DEFAULT_SIZE);
        assert_eq!((p.width, p.height), DEFAULT_SIZE);
        assert_eq!((p.position, p.fullscreen_on), (None, None));
    }

    #[test]
    fn fullscreen_only_on_a_monitor_named_without_a_doubt() {
        let saved = DisplayOpenRequest {
            width: Some(2560.0),
            height: Some(720.0),
            x: Some(0.0),
            y: Some(1440.0),
            fullscreen: true,
            monitor: Some("MOCK-EDGE".into()),
            frame: None,
            on: None,
        };
        // Wayland: no position, but fullscreen can name its output.
        let p = sanitize(&saved, &desk(), false, DEFAULT_SIZE);
        assert_eq!(p.fullscreen_on, Some(1));
        assert_eq!(p.position, None, "no position under Wayland");
        assert_eq!((p.width, p.height), (2560.0, 720.0));
        // Two monitors of one name (Linux names a monitor by its model): which one is unknown.
        let mut twins = desk();
        twins[0].name = Some("MOCK-EDGE".into());
        let p = sanitize(&saved, &twins, true, DEFAULT_SIZE);
        assert_eq!(p.fullscreen_on, None, "two alike: never fullscreen");
        assert_eq!(p.position, Some((0.0, 1440.0)), "the position still holds");
        assert_eq!(
            sanitize(&saved, &twins, false, DEFAULT_SIZE).fullscreen_on,
            None
        );
        // A set names one of them by its place too.
        let at = |name: &str, y: f64| DisplayOpenRequest {
            on: Some(MonitorAt {
                name: Some(name.into()),
                x: 0.0,
                y,
            }),
            ..saved.clone()
        };
        for place in [true, false] {
            let on = |r: &DisplayOpenRequest, m: &[MonitorRect]| {
                sanitize(r, m, place, DEFAULT_SIZE).fullscreen_on
            };
            assert_eq!(on(&at("MOCK-EDGE", 0.0), &twins), Some(0));
            assert_eq!(on(&at("MOCK-EDGE", 1440.0), &twins), Some(1));
            assert_eq!(on(&at("MOCK-EDGE", 99.0), &twins), None, "neither place");
            assert_eq!(
                on(&at("MOCK-EDGE", 99.0), &desk()),
                Some(1),
                "moved on the desk, still the only one of its name"
            );
            assert_eq!(on(&at("MOCK-GONE", 1440.0), &desk()), None, "not there");
        }
        // Monitors with no name: by place only.
        let mut nameless = desk();
        nameless[0].name = None;
        nameless[1].name = None;
        let r = DisplayOpenRequest {
            on: Some(MonitorAt {
                name: None,
                x: 0.0,
                y: 1440.0,
            }),
            ..saved
        };
        assert_eq!(
            sanitize(&r, &nameless, false, DEFAULT_SIZE).fullscreen_on,
            Some(1)
        );
        assert_eq!(
            sanitize(&r, &nameless[..1], false, DEFAULT_SIZE).fullscreen_on,
            None
        );
    }

    #[test]
    fn slots_are_one_to_six_and_labels_are_read_strictly() {
        assert_eq!(
            Slot::all().map(Slot::label).collect::<Vec<_>>(),
            [
                "telemetry-display",
                "telemetry-display-2",
                "telemetry-display-3",
                "telemetry-display-4",
                "telemetry-display-5",
                "telemetry-display-6"
            ]
        );
        for s in Slot::all() {
            assert_eq!(slot_of(s.label()), Some(s));
            assert_eq!(Slot::try_from(u8::from(s)), Ok(s));
        }
        for bad in [
            "",
            "main",
            "telemetry-display-",
            "telemetry-display-0",
            "telemetry-display-1",
            "telemetry-display-7",
            "telemetry-display-02",
            "telemetry-display-2 ",
            " telemetry-display",
            "telemetry-display-22",
            "Telemetry-display-2",
            "telemetry-pop-1",
        ] {
            assert_eq!(slot_of(bad), None, "{bad:?}");
        }
        for bad in ["0", "7", "255", "256", "-1", "1.5", "\"1\"", "null"] {
            assert!(serde_json::from_str::<Slot>(bad).is_err(), "{bad}");
        }
        assert_eq!(
            serde_json::from_str::<Slot>("3").unwrap().label(),
            DISPLAY_LABELS[2]
        );
        // Slot 1 is the one display of before: same page, same title.
        assert_eq!(Slot::FIRST.url(), DISPLAY_URL);
        assert_eq!(Slot::FIRST.title(), DISPLAY_TITLE);
        let second = Slot::try_from(2).unwrap();
        assert_eq!(second.url(), "index.html?window=display&slot=2");
        assert_eq!(second.title(), "StarOrg Codex telemetry display 2");
    }

    #[test]
    fn a_monitors_own_point_is_on_no_other_one() {
        for i in 0..2 {
            let (x, y) = own_point(&desk(), i).unwrap();
            assert_eq!(desk().iter().position(|m| m.contains(x, y)), Some(i));
        }
        // Wayland, a 150 % screen (reported as scale 2) left of a 100 % one: in "physical" px
        // the first one's rectangle lies over the second one's origin.
        let mixed = vec![
            mon("A", 0.0, 0.0, 3414.0, 1920.0),
            mon("B", 1707.0, 0.0, 2560.0, 720.0),
        ];
        assert!(mixed[0].contains(1707.0, 0.0), "the origin would name A");
        let (x, y) = own_point(&mixed, 1).unwrap();
        assert_eq!(mixed.iter().position(|m| m.contains(x, y)), Some(1));
        // Wholly under another one (a mirror): never fullscreen there.
        let hidden = vec![
            mon("A", 0.0, 0.0, 2560.0, 1440.0),
            mon("B", 0.0, 0.0, 1920.0, 1080.0),
        ];
        assert_eq!(own_point(&hidden, 1), None);
        assert_eq!(own_point(&hidden, 7), None);
        let req = DisplayOpenRequest {
            fullscreen: true,
            monitor: Some("B".into()),
            ..Default::default()
        };
        assert_eq!(
            sanitize(&req, &hidden, false, DEFAULT_SIZE).fullscreen_on,
            None
        );
    }

    #[test]
    fn a_new_window_fits_a_small_screen() {
        assert_eq!(default_size(None), DEFAULT_SIZE);
        assert_eq!(default_size(Some((2560.0, 1440.0))), DEFAULT_SIZE);
        assert_eq!(default_size(Some((1920.0, 1080.0))), (1728.0, 486.0));
        assert_eq!(default_size(Some((1280.0, 720.0))), (1152.0, 324.0));
        assert_eq!(
            default_size(Some((600.0, 400.0))),
            MIN_SIZE,
            "never below the minimum"
        );
        assert_eq!(default_size(Some((f64::NAN, 1.0))), DEFAULT_SIZE);
        let p = sanitize(
            &DisplayOpenRequest::default(),
            &desk(),
            true,
            default_size(Some((1280.0, 720.0))),
        );
        assert_eq!((p.width, p.height), (1152.0, 324.0));
    }

    #[test]
    fn window_events_zoom_release_and_close() {
        use tauri::WindowEvent as E;
        let resized = E::Resized(tauri::PhysicalSize::new(2560, 720));
        for s in Slot::all() {
            assert_eq!(reaction(s.label(), &resized), Reaction::Zoom(s));
            assert_eq!(reaction(s.label(), &E::Destroyed), Reaction::Release(s));
        }
        assert_eq!(reaction(MAIN_LABEL, &E::Destroyed), Reaction::CloseDisplays);
        assert_eq!(reaction(MAIN_LABEL, &resized), Reaction::Nothing);
        assert_eq!(reaction("other", &E::Destroyed), Reaction::Nothing);
        assert_eq!(
            reaction("telemetry-display-7", &E::Destroyed),
            Reaction::Nothing
        );
    }

    #[test]
    fn the_edge_reads_alike_at_any_os_scale() {
        // Device px per CSS px = zoom x OS scale: the Edge's physical 720 px short side over
        // 480, whatever scale the OS gives it (the 11.5 px labels reach 17.25 device px).
        for sf in [1.0, 1.25, 1.5] {
            let (w, h) = (2560.0 / sf, 720.0 / sf);
            let device = zoom_for(w, h) * sf;
            assert!((device - 1.5).abs() < 0.04, "scale {sf}: {device}");
            assert!(
                (zoom_for(h, w) * sf - 1.5).abs() < 0.04,
                "upright, scale {sf}"
            );
        }
    }

    #[test]
    fn sanitize_clamps_sizes_and_drops_bad_numbers() {
        let p = sanitize(
            &DisplayOpenRequest {
                width: Some(10.0),
                height: Some(1e9),
                x: Some(f64::NAN),
                y: Some(5.0),
                fullscreen: true,
                monitor: None,
                frame: None,
                on: None,
            },
            &desk(),
            true,
            DEFAULT_SIZE,
        );
        assert_eq!((p.width, p.height), (MIN_SIZE.0, MAX_SIZE.1));
        assert_eq!(p.position, None);
        assert_eq!(p.fullscreen_on, None, "fullscreen needs a named monitor");
        let p = sanitize(
            &DisplayOpenRequest {
                width: Some(f64::INFINITY),
                height: None,
                x: Some(100.0),
                y: None,
                fullscreen: false,
                monitor: Some("MOCK-EDGE".into()),
                frame: None,
                on: None,
            },
            &desk(),
            true,
            DEFAULT_SIZE,
        );
        assert_eq!((p.width, p.height), DEFAULT_SIZE);
        assert_eq!(p.position, None, "half a position is none (Wayland)");
        assert_eq!(p.fullscreen_on, None, "not fullscreen when it was not");
    }

    #[test]
    fn a_first_open_is_windowed_and_an_old_display_stays_borderless() {
        use DisplayFrame::{Borderless, Windowed};
        assert_eq!(
            frame_for(&DisplayOpenRequest::default()),
            Windowed,
            "never opened"
        );
        let old = DisplayOpenRequest {
            width: Some(2560.0),
            height: Some(720.0),
            ..Default::default()
        };
        assert_eq!(frame_for(&old), Borderless, "saved before modes existed");
        for f in [Windowed, Borderless] {
            let req = DisplayOpenRequest {
                frame: Some(f),
                ..old.clone()
            };
            assert_eq!(frame_for(&req), f, "the saved frame wins");
            assert_eq!(sanitize(&req, &desk(), true, DEFAULT_SIZE).frame, f);
        }
        // The frame survives a fullscreen that is not restored (its monitor is gone): it opens in
        // that frame.
        let req = DisplayOpenRequest {
            fullscreen: true,
            monitor: Some("MOCK-EDGE".into()),
            frame: Some(Windowed),
            ..old
        };
        let p = sanitize(&req, &desk()[..1], false, DEFAULT_SIZE);
        assert_eq!((p.fullscreen_on, p.frame), (None, Windowed));
        // Old saves (no `frame` key) still parse.
        let json =
            r#"{"width":2560,"height":720,"x":null,"y":null,"fullscreen":false,"monitor":null}"#;
        let req: DisplayOpenRequest = serde_json::from_str(json).unwrap();
        assert_eq!(frame_for(&req), Borderless);
    }

    #[test]
    fn modes_switch_live_or_by_reopening_under_wayland() {
        use DisplayFrame::{Borderless, Windowed};
        use DisplayMode as M;
        use FrameChange::{Keep, Live, Reopen};
        // Same mode: nothing.
        assert_eq!(
            mode_plan(Borderless, false, M::Borderless, false),
            (None, Keep)
        );
        assert_eq!(mode_plan(Windowed, true, M::Fullscreen, true), (None, Keep));
        // Fullscreen keeps the frame, for when it is left.
        assert_eq!(
            mode_plan(Windowed, false, M::Fullscreen, false),
            (Some(true), Keep)
        );
        assert_eq!(
            mode_plan(Borderless, false, M::Fullscreen, true),
            (Some(true), Keep)
        );
        // Frame changes: live on X11, Windows and macOS; a reopen under Wayland.
        assert_eq!(
            mode_plan(Borderless, false, M::Windowed, false),
            (None, Live(Windowed))
        );
        assert_eq!(
            mode_plan(Windowed, false, M::Borderless, false),
            (None, Live(Borderless))
        );
        assert_eq!(
            mode_plan(Borderless, false, M::Windowed, true),
            (None, Reopen(Windowed))
        );
        assert_eq!(
            mode_plan(Windowed, false, M::Borderless, true),
            (None, Reopen(Borderless))
        );
        // Out of fullscreen into its own frame, or into the other one.
        assert_eq!(
            mode_plan(Borderless, true, M::Borderless, true),
            (Some(false), Keep)
        );
        assert_eq!(
            mode_plan(Borderless, true, M::Windowed, false),
            (Some(false), Live(Windowed))
        );
        assert_eq!(
            mode_plan(Windowed, true, M::Borderless, true),
            (Some(false), Reopen(Borderless))
        );
        // The mode a status reports.
        assert_eq!(DisplayMode::of(Windowed, false), M::Windowed);
        assert_eq!(DisplayMode::of(Borderless, false), M::Borderless);
        assert_eq!(DisplayMode::of(Windowed, true), M::Fullscreen);
        assert_eq!(
            serde_json::to_value(DisplayStatus::open(Slot::FIRST, M::Borderless)).unwrap(),
            serde_json::json!({ "slot": 1, "open": true, "mode": "borderless" })
        );
        assert_eq!(
            serde_json::to_value(DisplayStatus::closed(Slot(3))).unwrap(),
            serde_json::json!({ "slot": 3, "open": false, "mode": null })
        );
    }

    #[test]
    fn a_reopen_survives_the_old_window_and_a_close_cancels_it() {
        let req = DisplayOpenRequest {
            width: Some(1600.0),
            frame: Some(DisplayFrame::Windowed),
            ..DisplayOpenRequest::default()
        };
        // The happy path: closing, the old window destroyed (no release: reopen), opened.
        let mut p = ReopenPhase::default();
        p.start(req.clone());
        assert_eq!(p.destroyed(), Some(req.clone()));
        assert_eq!(p, ReopenPhase::Opening);
        assert!(p.may_open(true));
        assert!(!p.opened(), "not cancelled");
        assert_eq!(p, ReopenPhase::Idle);
        // A Destroyed with nothing pending lets go (a close by hand, or the main window's).
        assert_eq!(p.destroyed(), None);
        // Close by hand while the old window closes: no reopen, its Destroyed lets go.
        p.start(req.clone());
        p.cancel(true);
        assert_eq!(p, ReopenPhase::Idle);
        assert_eq!(p.destroyed(), None);
        // Close by hand (or the main window gone) after Destroyed, before the new window: cancelled.
        p.start(req.clone());
        let _ = p.destroyed();
        p.cancel(false);
        assert_eq!(p, ReopenPhase::Cancelled);
        assert!(!p.may_open(true), "no new window");
        assert_eq!(p, ReopenPhase::Idle);
        // ... or while the new one was being made: close it again.
        p.start(req.clone());
        let _ = p.destroyed();
        assert!(p.may_open(true));
        p.cancel(false);
        assert!(p.opened());
        assert_eq!(p, ReopenPhase::Idle);
        // The old window still there after the wait: no open (it would only raise the dying
        // window), back to idle and let go.
        p.start(req.clone());
        let _ = p.destroyed();
        assert!(!p.may_open(false));
        assert_eq!(p, ReopenPhase::Idle);
        // A close with no reopen changes nothing.
        p.cancel(true);
        p.cancel(false);
        assert_eq!(p, ReopenPhase::Idle);
    }

    #[test]
    fn the_display_may_call_only_its_listed_commands() {
        let listed = display_commands();
        assert!(listed.len() >= 10, "the list parsed: {listed:?}");
        for c in [
            "telemetry_status",
            "telemetry_actions",
            "telemetry_trigger",
            "telemetry_control_states",
            // The charts and trend lines of a screen design.
            "telemetry_history",
            "telemetry_start",
            "telemetry_stop",
            "telemetry_release",
            "telemetry_alerts_mute",
            "telemetry_display_mode",
            "app_switches_get",
            "app_switch_set",
        ] {
            for l in DISPLAY_LABELS {
                assert!(display_may_call(l, c), "{l}: {c}");
            }
        }
        for c in [
            "lan_device_update",
            "lan_pair_decide",
            "lan_configure",
            "telemetry_configure",
            "telemetry_alerts_configure",
            // Behind the app switches: never as they are (`contract::app_switches`).
            "set_relay_settings",
            "plugin_set_enabled",
            "game_overlay_set",
            "overlay_configure",
            "cockpit_layouts_save",
            "save_settings",
            "set_uex_token",
            "apply",
            "telemetry_display_open",
            "telemetry_display_close",
            "telemetry_display_windows",
            "no_such_command",
        ] {
            // A label that only looks like a display's gets no more than one.
            for l in DISPLAY_LABELS.into_iter().chain(["telemetry-display-7"]) {
                assert!(!display_may_call(l, c), "{l}: {c}");
            }
            assert!(display_may_call(MAIN_LABEL, c), "the main window keeps {c}");
        }
    }

    /// The game overlay's window reads and never acts: two commands, neither sends anything; three
    /// more while the player arranges it.
    #[test]
    fn the_game_overlay_may_call_its_two_commands_and_no_other() {
        let label = crate::game_overlay::LABEL;
        let its = game_overlay_commands();
        assert_eq!(its.commands, ["game_overlay_ready", "relay_team"]);
        assert_eq!(
            its.arranging,
            [
                "game_overlay_arrange_beat",
                "game_overlay_arrange_save",
                "game_overlay_arrange_end"
            ]
        );
        for c in crate::contract::COMMAND_NAMES {
            let always = its.commands.iter().any(|x| x == c);
            let then = its.arranging.iter().any(|x| x == c);
            assert_eq!(display_may_call(label, c), always, "{c}");
            assert_eq!(may_call(label, c, true), always || then, "{c}");
            for on in [false, true] {
                assert!(may_call(MAIN_LABEL, c, on), "the main window keeps {c}");
                assert_eq!(may_call("game-overlay-2", c, on), always, "{c}");
                // Nobody but the main window sets the overlay.
                if c.starts_with("game_overlay_") {
                    for l in DISPLAY_LABELS {
                        assert!(!may_call(l, c, on), "{l}: {c}");
                    }
                }
            }
        }
        let beat = "game_overlay_arrange_beat";
        arranging(true);
        assert!(display_may_call(label, beat));
        arranging(false);
        assert!(!display_may_call(label, beat));
        let cap: serde_json::Value =
            serde_json::from_str(include_str!("../capabilities/game-overlay.json")).unwrap();
        assert_eq!(cap["windows"], serde_json::json!([label]));
        assert_eq!(
            cap["permissions"],
            serde_json::json!(["core:event:allow-listen", "core:event:allow-unlisten"])
        );
    }

    #[test]
    fn every_window_gets_the_same_webview_args_with_autoplay() {
        // Setting the option replaces wry's default: keep every part of it.
        for part in [
            "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection",
            "--autoplay-policy=no-user-gesture-required",
        ] {
            assert!(WEBVIEW_BROWSER_ARGS.contains(part), "{part}");
        }
        // One set of arguments for the shared WebView2 user data folder: the windows in
        // tauri.conf.json pass exactly the display's.
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let windows = conf["app"]["windows"].as_array().unwrap();
        assert!(!windows.is_empty());
        for w in windows {
            assert_eq!(
                w["additionalBrowserArgs"].as_str(),
                Some(WEBVIEW_BROWSER_ARGS),
                "window {}",
                w["label"]
            );
        }
        // Every window builder in the app passes them: a window without would make WebView2
        // refuse it, or the others. Test modules (mock windows) are left out.
        fn scan(dir: &std::path::Path, bad: &mut Vec<String>, found: &mut usize) {
            for e in std::fs::read_dir(dir).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() {
                    scan(&p, bad, found);
                    continue;
                }
                let name = p.file_name().unwrap().to_string_lossy().into_owned();
                if !name.ends_with(".rs")
                    || name.starts_with("tests")
                    || name.ends_with("_tests.rs")
                {
                    continue;
                }
                let text = std::fs::read_to_string(&p).unwrap().replace("\r\n", "\n");
                // Up to the test module (a `#[cfg(test)]` helper above it is fine).
                let code = text.split("#[cfg(test)]\nmod ").next().unwrap_or("");
                for (i, _) in code.match_indices("WebviewWindowBuilder::new(") {
                    *found += 1;
                    let rest = &code[i..];
                    let upto = rest.find(".build()").unwrap_or(rest.len());
                    if !rest[..upto].contains(".additional_browser_args(WEBVIEW_BROWSER_ARGS)") {
                        bad.push(format!("{}", p.display()));
                    }
                }
            }
        }
        let (mut bad, mut found) = (Vec::new(), 0);
        scan(
            &std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut bad,
            &mut found,
        );
        assert!(
            found >= 3,
            "the display's two builders and the game overlay's"
        );
        assert!(
            bad.is_empty(),
            "a window builder without the arguments: {bad:?}"
        );
    }

    /// A new command for the displays has to be sorted: either it acts, and an assistant's draft
    /// must not reach it, or it belongs here.
    #[test]
    fn every_display_command_is_blocked_by_a_draft_or_does_not_act() {
        const ONLY_READS_OR_IS_THE_WINDOWS_OWN: [&str; 30] = [
            "get_settings",
            "telemetry_status",
            "telemetry_start",
            "telemetry_stop",
            "telemetry_release",
            "telemetry_display_status",
            "telemetry_display_mode",
            "telemetry_passphrase",
            "telemetry_passphrase_remember",
            "telemetry_actions",
            "telemetry_control_states",
            "telemetry_signals",
            "plugin_values",
            "telemetry_history",
            "telemetry_alerts",
            "telemetry_alerts_mute",
            // Also plays the alerts' sounds; a draft's sound key is inert in the window.
            "telemetry_sound_data",
            "packs_sound_data",
            "packs_documents",
            "telemetry_missions",
            "telemetry_mission_cooldowns",
            "telemetry_mission_history",
            "telemetry_sessions",
            "telemetry_usage",
            "cockpit_layouts_get",
            "relay_team",
            "timers_get",
            "design_draft_hide",
            "design_draft_on_display",
            "app_switches_get",
        ];
        let l = display_list();
        assert_eq!(
            l.draft_blocks,
            [
                "telemetry_trigger",
                "relay_need_help",
                "open_lab",
                "app_switch_set"
            ]
        );
        for c in &l.commands {
            let sorted = usize::from(l.draft_blocks.contains(c))
                + usize::from(ONLY_READS_OR_IS_THE_WINDOWS_OWN.contains(&c.as_str()));
            assert_eq!(sorted, 1, "{c}");
        }
    }

    #[test]
    fn every_listed_command_is_a_real_one() {
        for c in display_commands() {
            assert!(
                crate::contract::COMMAND_NAMES.contains(&c.as_str()),
                "{c} is not an app command"
            );
        }
    }

    /// One list on both sides: this one, the capability's and `DISPLAY_SLOTS` in
    /// `app/src/lib/display.ts` (tests/display.test.ts holds the same from there).
    #[test]
    fn the_capability_and_the_window_list_the_same_displays() {
        let cap: serde_json::Value =
            serde_json::from_str(include_str!("../capabilities/telemetry-display.json")).unwrap();
        assert_eq!(cap["windows"], serde_json::json!(DISPLAY_LABELS));
        let ts = include_str!("../../src/lib/display.ts");
        let slots: Vec<String> = Slot::all().map(|s| s.0.to_string()).collect();
        let line = format!(
            "export const DISPLAY_SLOTS = [{}] as const;",
            slots.join(", ")
        );
        assert!(ts.contains(&line), "display.ts has no {line:?}");
    }

    #[test]
    fn a_monitor_has_its_model_beside_the_name_it_is_matched_by() {
        let two = vec![
            mon(r"\\.\DISPLAY1", 0.0, 0.0, 2560.0, 1440.0),
            mon(r"\\.\DISPLAY4", 0.0, 1440.0, 2560.0, 720.0),
        ];
        let found = [crate::monitor_models::Found {
            device: r"\\.\DISPLAY4".into(),
            model: "MOCK EDGE".into(),
        }];
        let l = monitor_list(&two, &[], Some(0), &[], &found, true).monitors;
        assert_eq!(l[1].name.as_deref(), Some(r"\\.\DISPLAY4"), "unchanged");
        assert_eq!(l[1].model.as_deref(), Some("MOCK EDGE"));
        assert_eq!(l[0].model, None, "not told: the window says Monitor 1");
        // Linux: the name is the model.
        let l = monitor_list(&desk(), &[], Some(0), &[], &[], false).monitors;
        assert_eq!(l[1].model, l[1].name);
    }

    #[test]
    fn capabilities_stay_minimal() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("capabilities");
        let read = |f: &str| -> serde_json::Value {
            serde_json::from_str(&std::fs::read_to_string(dir.join(f)).unwrap()).unwrap()
        };
        let main = read("default.json");
        assert_eq!(main["windows"], serde_json::json!(["main"]));
        assert_eq!(main["permissions"], serde_json::json!(["core:default"]));
        let display = read("telemetry-display.json");
        // Spelled out, no glob: exactly the windows there can be, each with the same permissions.
        assert_eq!(
            display["windows"],
            serde_json::json!([
                "telemetry-display",
                "telemetry-display-2",
                "telemetry-display-3",
                "telemetry-display-4",
                "telemetry-display-5",
                "telemetry-display-6"
            ])
        );
        assert_eq!(display["windows"], serde_json::json!(DISPLAY_LABELS));
        assert_eq!(
            display["permissions"],
            serde_json::json!([
                "core:default",
                "core:window:allow-start-dragging",
                "core:window:allow-start-resize-dragging",
                "core:window:allow-set-fullscreen",
                "core:window:allow-close"
            ])
        );
        let files: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            files.len(),
            3,
            "the game overlay's and no other capability: {files:?}"
        );
    }
}
