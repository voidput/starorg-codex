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
//!   position only on a current monitor, and restores fullscreen only on the monitor of that
//!   name: never on an unknown one, where it could cover the game. Wayland gives a client no
//!   position: there it opens windowed at the saved size.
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
/// Default inner size (logical px): a quarter of the Edge, for a window that was never moved.
pub const DEFAULT_SIZE: (f64, f64) = (1280.0, 360.0);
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
    /// The monitor's name as the OS reports it.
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

/// The saved state made safe for the monitors there are now.
pub fn sanitize(req: &DisplayOpenRequest, monitors: &[MonitorRect]) -> Placement {
    let width = size(req.width, DEFAULT_SIZE.0, MIN_SIZE.0, MAX_SIZE.0);
    let height = size(req.height, DEFAULT_SIZE.1, MIN_SIZE.1, MAX_SIZE.1);
    let position = match (req.x, req.y) {
        (Some(x), Some(y))
            if x.is_finite() && y.is_finite() && monitors.iter().any(|m| m.contains(x, y)) =>
        {
            Some((x.round(), y.round()))
        }
        _ => None,
    };
    let fullscreen_on = match (&req.monitor, req.fullscreen) {
        (Some(name), true) => monitors
            .iter()
            .position(|m| m.name.as_deref() == Some(name.as_str())),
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
    let p = sanitize(req, &rects);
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

/// `tauri::Builder::on_window_event` for the display (zoom, release) and for the main window
/// (a real close closes the display too).
pub fn on_window_event<R: tauri::Runtime>(w: &tauri::Window<R>, e: &tauri::WindowEvent) {
    let app = w.app_handle();
    match (w.label(), e) {
        (
            DISPLAY_LABEL,
            tauri::WindowEvent::Resized(_) | tauri::WindowEvent::ScaleFactorChanged { .. },
        ) => {
            if let Some(wv) = app.get_webview_window(DISPLAY_LABEL) {
                apply_zoom(&wv);
            }
        }
        (DISPLAY_LABEL, tauri::WindowEvent::Destroyed) => released(app),
        (MAIN_LABEL, tauri::WindowEvent::Destroyed) => {
            close(app);
        }
        _ => {}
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
        let p = sanitize(&saved, &desk());
        assert_eq!((p.width, p.height), (2560.0, 720.0));
        assert_eq!(p.position, Some((0.0, 1440.0)));
        assert_eq!(p.fullscreen_on, Some(1));
        // The Edge unplugged: no position there, and never fullscreen on another monitor.
        let p = sanitize(&saved, &desk()[..1]);
        assert_eq!(p.position, None, "off-screen: centred");
        assert_eq!(p.fullscreen_on, None);
        // Nothing saved: the default size, centred, windowed.
        let p = sanitize(&DisplayOpenRequest::default(), &desk());
        assert_eq!((p.width, p.height), DEFAULT_SIZE);
        assert_eq!((p.position, p.fullscreen_on), (None, None));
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
