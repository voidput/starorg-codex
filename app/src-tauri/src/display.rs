//! The telemetry display window (docs/plans/specs/telemetry-display-window.md): a second,
//! borderless window for a touch panel such as the Corsair Xeneon Edge (2560x720, or 720x2560
//! upright), opened and closed from the Live telemetry page.
//!
//! - Label [`DISPLAY_LABEL`], page `index.html?window=display` (the webview picks its root by
//!   that query). Its own capability (`capabilities/telemetry-display.json`) adds only window
//!   dragging, fullscreen and close to `core:default`.
//! - Its webview zoom follows the window's short side ([`zoom_for`]), set from Rust at creation
//!   and on every resize or scale change, so the panels' 11.5-13 px type reads at 16 px and more
//!   on the Edge. Settings -> Interface size stays the main window's.
//! - Size, position, fullscreen and monitor come from the display's own last state (the webview
//!   keeps them; the app has no window-state store). [`sanitize`] clamps the size, keeps a
//!   position only on a current monitor, and restores fullscreen only where the window can be
//!   put on the monitor it was on: a monitor of that name, the only one of that name (on Linux
//!   the name is the model, so two alike are told apart by nothing), and not under Wayland,
//!   where a client cannot place a window and the compositor would pick the output (it could
//!   be the game's). Otherwise it opens windowed at the saved size. A window never moved opens
//!   at [`DEFAULT_SIZE`], smaller on a small screen ([`default_size`]).
//! - Its live data is the main window's: the stream's events go to every window. It holds the
//!   stream while open; a closed window runs no JS, so [`on_window_event`] releases its hold.
//! - The main window closed for real closes it too (the app exits as before); hidden to the
//!   tray, it stays.

use crate::contract::BackendState;
use crate::contract::telemetry::{ScreenHolds, release_for, status_changed};
use serde::{Deserialize, Serialize};
use tauri::{Emitter, Manager};

/// The window's label.
pub const DISPLAY_LABEL: &str = "telemetry-display";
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
const MAIN_LABEL: &str = "main";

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
}

/// Whether the display window is open (the Live page's button and [`DISPLAY_EVENT`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisplayStatus {
    pub open: bool,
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
    let named = |name: &str| {
        let mut it = monitors
            .iter()
            .enumerate()
            .filter(|(_, m)| m.name.as_deref() == Some(name));
        match (it.next(), it.next()) {
            (Some((i, _)), None) => Some(i),
            _ => None,
        }
    };
    let fullscreen_on = match (&req.monitor, req.fullscreen && can_place) {
        (Some(name), true) => named(name),
        _ => None,
    };
    Placement {
        width,
        height,
        position,
        fullscreen_on,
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

fn monitors<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> Vec<(MonitorRect, tauri::Monitor)> {
    app.available_monitors()
        .unwrap_or_default()
        .into_iter()
        .map(|m| {
            let (p, s) = (m.position(), m.size());
            (
                MonitorRect {
                    name: m.name().cloned(),
                    x: f64::from(p.x),
                    y: f64::from(p.y),
                    width: f64::from(s.width),
                    height: f64::from(s.height),
                },
                m,
            )
        })
        .collect()
}

pub fn status<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> DisplayStatus {
    DisplayStatus {
        open: app.get_webview_window(DISPLAY_LABEL).is_some(),
    }
}

/// Open the display (or bring it to the front when it is open).
pub fn open<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    req: &DisplayOpenRequest,
) -> tauri::Result<DisplayStatus> {
    if let Some(w) = app.get_webview_window(DISPLAY_LABEL) {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return Ok(DisplayStatus { open: true });
    }
    let mons = monitors(app);
    let rects: Vec<MonitorRect> = mons.iter().map(|(r, _)| r.clone()).collect();
    let screen = app.primary_monitor().ok().flatten().map(|m| {
        let s = m.size().to_logical::<f64>(m.scale_factor());
        (s.width, s.height)
    });
    let can_place = crate::gpu::session_now() != crate::gpu::Session::Wayland;
    let p = sanitize(req, &rects, can_place, default_size(screen));
    let mut b = tauri::WebviewWindowBuilder::new(
        app,
        DISPLAY_LABEL,
        tauri::WebviewUrl::App(DISPLAY_URL.into()),
    )
    .title(DISPLAY_TITLE)
    .decorations(false)
    .resizable(true)
    .inner_size(p.width, p.height)
    .min_inner_size(MIN_SIZE.0, MIN_SIZE.1)
    .visible(false);
    if p.position.is_none() {
        b = b.center();
    }
    let w = b.build()?;
    if let Some((x, y)) = p.position {
        let _ = w.set_position(tauri::PhysicalPosition::new(x as i32, y as i32));
    }
    if let Some((r, _)) = p.fullscreen_on.and_then(|i| mons.get(i)) {
        // Onto the remembered monitor first: fullscreen covers the monitor the window is on.
        let _ = w.set_position(tauri::PhysicalPosition::new(r.x as i32, r.y as i32));
        let _ = w.set_fullscreen(true);
    }
    apply_zoom(&w);
    let _ = w.show();
    let _ = w.set_focus();
    let _ = app.emit(DISPLAY_EVENT, DisplayStatus { open: true });
    Ok(DisplayStatus { open: true })
}

/// Close the display, if open (its `Destroyed` event releases its hold).
pub fn close<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> DisplayStatus {
    if let Some(w) = app.get_webview_window(DISPLAY_LABEL) {
        let _ = w.close();
    }
    DisplayStatus { open: false }
}

/// The display window closed: let go of the stream (it stops if no other window holds it) and
/// tell the windows. Runs off the event loop; the backend's stop can take a moment.
pub fn released<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    let _ = app.emit(DISPLAY_EVENT, DisplayStatus { open: false });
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
        if release_for(b.as_ref(), &holds, DISPLAY_LABEL).is_ok() {
            status_changed(&app, DISPLAY_LABEL);
        }
    });
}

/// What [`on_window_event`] does for a window event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reaction {
    /// The display was resized or moved to another scale: zoom again.
    Zoom,
    /// The display closed: let go of the stream.
    Release,
    /// The main window closed for real: close the display too.
    CloseDisplay,
    Nothing,
}

/// The reaction to event `e` of the window `label`.
pub fn reaction(label: &str, e: &tauri::WindowEvent) -> Reaction {
    match (label, e) {
        (
            DISPLAY_LABEL,
            tauri::WindowEvent::Resized(_) | tauri::WindowEvent::ScaleFactorChanged { .. },
        ) => Reaction::Zoom,
        (DISPLAY_LABEL, tauri::WindowEvent::Destroyed) => Reaction::Release,
        (MAIN_LABEL, tauri::WindowEvent::Destroyed) => Reaction::CloseDisplay,
        _ => Reaction::Nothing,
    }
}

/// `tauri::Builder::on_window_event` for the display (zoom, release) and for the main window
/// (a real close closes the display too).
pub fn on_window_event<R: tauri::Runtime>(w: &tauri::Window<R>, e: &tauri::WindowEvent) {
    let app = w.app_handle();
    match reaction(w.label(), e) {
        Reaction::Zoom => {
            if let Some(wv) = app.get_webview_window(DISPLAY_LABEL) {
                apply_zoom(&wv);
            }
        }
        Reaction::Release => released(app),
        Reaction::CloseDisplay => {
            close(app);
        }
        Reaction::Nothing => {}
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
    fn never_fullscreen_where_the_window_cannot_be_put_on_its_monitor() {
        let saved = DisplayOpenRequest {
            width: Some(2560.0),
            height: Some(720.0),
            x: Some(0.0),
            y: Some(1440.0),
            fullscreen: true,
            monitor: Some("MOCK-EDGE".into()),
        };
        // Wayland: the compositor picks the output, maybe the game's. Windowed, saved size.
        let p = sanitize(&saved, &desk(), false, DEFAULT_SIZE);
        assert_eq!(p.fullscreen_on, None, "no fullscreen under Wayland");
        assert_eq!(p.position, None, "no position under Wayland");
        assert_eq!((p.width, p.height), (2560.0, 720.0));
        // Two monitors of one name (Linux names a monitor by its model): which one is unknown.
        let mut twins = desk();
        twins[0].name = Some("MOCK-EDGE".into());
        let p = sanitize(&saved, &twins, true, DEFAULT_SIZE);
        assert_eq!(p.fullscreen_on, None, "two alike: never fullscreen");
        assert_eq!(p.position, Some((0.0, 1440.0)), "the position still holds");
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
        assert_eq!(reaction(DISPLAY_LABEL, &resized), Reaction::Zoom);
        assert_eq!(reaction(DISPLAY_LABEL, &E::Destroyed), Reaction::Release);
        assert_eq!(reaction(MAIN_LABEL, &E::Destroyed), Reaction::CloseDisplay);
        assert_eq!(reaction(MAIN_LABEL, &resized), Reaction::Nothing);
        assert_eq!(reaction("other", &E::Destroyed), Reaction::Nothing);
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
    fn capabilities_stay_minimal() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("capabilities");
        let read = |f: &str| -> serde_json::Value {
            serde_json::from_str(&std::fs::read_to_string(dir.join(f)).unwrap()).unwrap()
        };
        let main = read("default.json");
        assert_eq!(main["windows"], serde_json::json!(["main"]));
        assert_eq!(main["permissions"], serde_json::json!(["core:default"]));
        let display = read("telemetry-display.json");
        assert_eq!(display["windows"], serde_json::json!([DISPLAY_LABEL]));
        assert_eq!(
            display["permissions"],
            serde_json::json!([
                "core:default",
                "core:window:allow-start-dragging",
                "core:window:allow-set-fullscreen",
                "core:window:allow-close"
            ])
        );
        let files: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(files.len(), 2, "no other capability: {files:?}");
    }
}
