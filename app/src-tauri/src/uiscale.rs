//! Settings -> Appearance -> Interface size: the main window's webview zoom.
//!
//! Set from Rust only (start-up and `save_settings`), so the webview needs no zoom
//! permission. The webview's own zoom keeps CSS pixels consistent: `100vh`, media and
//! container queries, pointer coordinates and popover positions all follow it, which a CSS
//! `zoom` on the root does not guarantee in every engine.

use crate::contract::types::ui_scale_or_default;

/// The zoom factor for a saved interface size (percent); an unknown value counts as 100%.
pub fn factor(percent: u32) -> f64 {
    f64::from(ui_scale_or_default(percent)) / 100.0
}

/// Zoom the main window's webview. Without that window (tests, tray-only start before it
/// exists) or on a platform that cannot zoom, nothing happens.
pub fn apply<R: tauri::Runtime>(app: &tauri::AppHandle<R>, percent: u32) {
    use tauri::Manager;
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.set_zoom(factor(percent));
    }
}

#[cfg(test)]
mod tests {
    use super::factor;

    #[test]
    fn factor_follows_the_steps_and_falls_back_to_100() {
        assert_eq!(factor(100), 1.0);
        assert_eq!(factor(80), 0.8);
        assert_eq!(factor(125), 1.25);
        assert_eq!(factor(200), 2.0);
        assert_eq!(factor(0), 1.0);
        assert_eq!(factor(130), 1.0);
        assert_eq!(factor(500), 1.0);
    }
}
