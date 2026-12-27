//! The real [`Desk`] and [`Source`] of the game overlay's host: Tauri's window through
//! [`Surface`], and the app's backend.

use super::host::{Desk, Host, Msg, Screen, Source};
use super::{Area, LABEL, PAGE, Place, Support, Surface, front, on_monitors, supported};
use crate::contract::Backend;
use crate::contract::cockpit::{CockpitDoc, CockpitFileState, CockpitLayoutsView};
use crate::contract::game_overlay::{
    GAME_OVERLAY_ARRANGE_EVENT, GAME_OVERLAY_EVENT, GAME_OVERLAY_PAGE_EVENT,
    GameOverlayArrangeMessage, GameOverlayStatus,
};
use crate::contract::telemetry::TelemetryBackend;
use crate::contract::types::CmdResult;
use crate::display::WEBVIEW_BROWSER_ARGS;
use crate::overlay::designs::fresh_alerts;
use crate::overlay::link_of;
use crate::telemetry_hub::HubAlert;
use serde_json::{Value as Json, json};
use starorg_core::config::GameOverlayPrefs;
use starorg_core::running::{Exe, scan};
use std::collections::BTreeMap;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, Runtime};

struct TauriDesk<R: Runtime> {
    app: AppHandle<R>,
    surface: Option<Surface<R>>,
    back: Sender<Msg>,
    /// The monitors are watched (from the first window on).
    watched: bool,
    /// The overlay window's own handle.
    own: Option<isize>,
    /// Which window is in front.
    front: front::Watch,
    /// The window in front before the overlay's own.
    back_to: Option<isize>,
    /// From here on KWin has read the rule [`Desk::shut_rule`] changed.
    rule_read: Option<Instant>,
}

impl<R: Runtime> TauriDesk<R> {
    fn on_surface(
        &self,
        f: impl FnOnce(&Surface<R>) -> Result<(), super::OverlayError>,
    ) -> Result<(), String> {
        let s = self.surface.as_ref().ok_or("the overlay window is gone")?;
        f(s).map_err(|e| e.to_string())
    }

    /// A window shown before KWin read the changed rule would get the focus and keep it.
    fn wait_for_rule(&mut self) {
        if let Some(t) = self.rule_read.take() {
            std::thread::sleep(t.saturating_duration_since(Instant::now()));
        }
    }
}

impl<R: Runtime> Desk for TauriDesk<R> {
    fn support(&mut self) -> Result<Support, String> {
        supported(&self.app).map_err(|e| e.to_string())
    }

    fn screens(&mut self) -> Vec<Screen> {
        let now = crate::main_monitor::now(&self.app);
        now.list
            .iter()
            .enumerate()
            .map(|(i, m)| Screen {
                name: crate::display::monitor_name(m),
                at: (i64::from(m.position().x), i64::from(m.position().y)),
                area: Area::of(m),
                primary: now.main == Some(i),
            })
            .collect()
    }

    fn can_front(&self) -> bool {
        self.front.can_tell()
    }

    fn game_in_front(&mut self, game: &[u32]) -> Option<bool> {
        self.front.game_in_front(game, self.own)
    }

    fn front_idle(&mut self) {
        self.front.let_go();
    }

    fn open(&mut self, place: &Place, n: u64) -> Result<(), String> {
        // The last one's label is free once the event loop has seen it go.
        for _ in 0..100 {
            if self.app.get_webview_window(LABEL).is_none() {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let url = tauri::WebviewUrl::App(PAGE.into());
        let builder = tauri::WebviewWindowBuilder::new(&self.app, LABEL, url)
            .additional_browser_args(WEBVIEW_BROWSER_ARGS);
        let s = Surface::init(&self.app, builder, place).map_err(|e| e.to_string())?;
        // The desktop closes it (its monitor went away): never by itself, the host does it.
        let back = self.back.clone();
        s.window().on_window_event(move |e| {
            match e {
                tauri::WindowEvent::CloseRequested { api, .. } => api.prevent_close(),
                tauri::WindowEvent::Destroyed => {}
                _ => return,
            }
            let _ = back.send(Msg::WindowGone(n));
        });
        if !std::mem::replace(&mut self.watched, true) {
            let back = self.back.clone();
            let _ = on_monitors(&self.app, move || {
                let _ = back.send(Msg::Monitors);
            });
        }
        let back = self.back.clone();
        let told = s.on_page_gone(move || {
            let _ = back.send(Msg::PageGone(n));
        });
        if let Err(e) = told {
            let _ = s.close();
            return Err(e.to_string());
        }
        self.own = s.handle();
        self.surface = Some(s);
        self.wait_for_rule();
        Ok(())
    }

    fn place(&mut self, place: &Place, keys: bool) -> Result<(), String> {
        self.on_surface(|s| s.place(place, keys))?;
        if !keys {
            self.wait_for_rule();
        }
        Ok(())
    }

    fn commands(&mut self, open: bool) {
        crate::display::arranging(open);
    }

    fn can_keys(&mut self) -> bool {
        self.surface
            .as_ref()
            .is_some_and(|s| s.can_keys().unwrap_or(false))
    }

    fn pointer(&mut self, on: bool) -> Result<(), String> {
        let s = self.surface.as_mut().ok_or("the overlay window is gone")?;
        s.pointer(on).map_err(|e| e.to_string())
    }

    fn keys(&mut self, on: bool) -> Result<(), String> {
        let done = self.on_surface(|s| s.keys(on));
        if !on {
            front::give_back(self.own, self.back_to.take());
        }
        done
    }

    #[cfg(target_os = "linux")]
    fn shut_rule(&mut self) -> Result<(), String> {
        use super::kwin_rule::{READ_AGAIN, rules_file, shut_keys};
        if rules_file()
            .and_then(|f| shut_keys(&f))
            .map_err(|e| e.to_string())?
        {
            self.rule_read = Some(Instant::now() + READ_AGAIN);
        }
        Ok(())
    }

    #[cfg(not(target_os = "linux"))]
    fn shut_rule(&mut self) -> Result<(), String> {
        Ok(())
    }

    #[cfg(target_os = "linux")]
    fn focus_back(&mut self) -> Result<(), String> {
        self.on_surface(Surface::focus_back)
    }

    #[cfg(not(target_os = "linux"))]
    fn focus_back(&mut self) -> Result<(), String> {
        Ok(())
    }

    fn renew(&mut self) -> bool {
        if let Some((w, _)) = front::window()
            && Some(w) != self.own
        {
            self.back_to = Some(w);
        }
        self.surface.as_ref().is_some_and(Surface::renew)
    }

    fn to_main(&mut self, m: &GameOverlayArrangeMessage) {
        let to = tauri::EventTarget::webview_window(crate::display::MAIN_LABEL);
        let _ = self.app.emit_to(to, GAME_OVERLAY_ARRANGE_EVENT, m);
    }

    fn focus_main(&mut self) {
        if let Some(w) = self.app.get_webview_window(crate::display::MAIN_LABEL) {
            let _ = w.unminimize();
            let _ = w.show();
            let _ = w.set_focus();
        }
    }

    fn show(&mut self) -> Result<(), String> {
        self.on_surface(Surface::show)
    }

    fn hide(&mut self) -> Result<(), String> {
        self.on_surface(Surface::hide)
    }

    fn close(&mut self) {
        self.own = None;
        if let Some(s) = self.surface.take() {
            let _ = s.close();
        }
        crate::display::arranging(false);
    }

    fn send(&mut self, kind: &str, data: Json) {
        let to = tauri::EventTarget::webview_window(LABEL);
        let _ = self.app.emit_to(
            to,
            GAME_OVERLAY_PAGE_EVENT,
            json!({ "kind": kind, "data": data }),
        );
    }

    #[cfg(target_os = "linux")]
    fn rule(&mut self, place: Option<&Place>) -> Result<(), String> {
        use super::kwin_rule::{install, remove, rules_file};
        rules_file()
            .and_then(|f| match place {
                Some(p) => install(&f, p.area()),
                None => remove(&f),
            })
            .map_err(|e| e.to_string())
    }

    #[cfg(not(target_os = "linux"))]
    fn rule(&mut self, _place: Option<&Place>) -> Result<(), String> {
        Err("there is no KWin here".into())
    }

    fn status(&mut self, s: &GameOverlayStatus) {
        let _ = self.app.emit(GAME_OVERLAY_EVENT, s);
        crate::tray::overlay_status(&self.app, s);
    }
}

/// Finds the running game: the process ids of `StarCitizen.exe`.
pub type FindGame = fn() -> Vec<u32>;

pub fn find_game() -> Vec<u32> {
    scan()
        .into_iter()
        // Windows without a process list answers with process 0.
        .filter(|s| s.exe == Exe::Game && s.pid != 0)
        .map(|s| s.pid)
        .collect()
}

struct AppSource {
    backend: Weak<dyn Backend>,
    game: FindGame,
}

impl AppSource {
    fn with<T: Default>(&self, f: impl FnOnce(&dyn Backend) -> T) -> T {
        self.backend
            .upgrade()
            .map_or_else(T::default, |b| f(b.as_ref()))
    }
}

/// The designs, unless the file is damaged or a newer version's: then it reads as empty, and every
/// design would count as deleted.
fn readable(v: CockpitLayoutsView) -> Option<CockpitDoc> {
    matches!(v.state, CockpitFileState::None | CockpitFileState::Ok).then_some(v.doc)
}

impl Source for AppSource {
    fn prefs(&self) -> GameOverlayPrefs {
        self.with(|b| b.game_overlay_prefs())
    }

    fn save(&self, p: &GameOverlayPrefs) -> CmdResult<()> {
        self.backend
            .upgrade()
            .map_or(Ok(()), |b| b.game_overlay_save(p))
    }

    fn command(&self) -> String {
        self.with(|b| b.game_overlay_command())
    }

    fn telemetry_on(&self) -> bool {
        self.with(|b| b.game_overlay_telemetry_on())
    }

    fn doc(&self) -> Option<CockpitDoc> {
        let b = self.backend.upgrade()?;
        readable(b.cockpit_layouts_get().ok()?)
    }

    fn values(&self) -> BTreeMap<String, Json> {
        self.with(|b| {
            let mut v = b
                .telemetry_signals_served()
                .map(|s| s.values)
                .unwrap_or_default();
            // Where the player is: only with Navigation's "Show my position over the game" on.
            v.extend(b.telemetry_position_values(crate::navlive::Show::Overlay));
            v
        })
    }

    fn position(&self) -> bool {
        self.with(|b| b.telemetry_position(crate::navlive::Show::Overlay))
    }

    fn team_here(&self) -> bool {
        self.with(|b| {
            b.relay_team().is_ok_and(|t| {
                t.team.link == starorg_relay::team::TeamLink::Live
                    && t.team.members.iter().any(|m| !m.me)
            })
        })
    }

    fn link(&self) -> &'static str {
        self.backend
            .upgrade()
            .map_or("idle", |b| link_of(&b.telemetry_host().hub(), false))
    }

    fn last_alert(&self) -> u64 {
        self.with(|b| b.telemetry_host().hub().alert_last_id())
    }

    fn alerts(&self, seen: u64, last: u64) -> Vec<HubAlert> {
        self.with(|b| {
            let t: &(dyn TelemetryBackend + Send + Sync) = b;
            fresh_alerts(Some(t), &b.telemetry_host().hub(), seen, last)
        })
    }

    fn game(&self) -> Vec<u32> {
        (self.game)()
    }

    fn stream_changed(&self) {
        let Some(b) = self.backend.upgrade() else {
            return;
        };
        // A stream's start can take seconds; the window does not wait for it.
        let _ = std::thread::Builder::new()
            .name("starorg-game-overlay-stream".into())
            .spawn(move || b.telemetry_bridge_sync());
    }

    fn activity(&self, line: &str, warn: bool) {
        self.with(|b| b.game_overlay_activity(line, warn));
    }
}

impl Host {
    /// Start the overlay's thread for the running app. With the switch off it sleeps until the
    /// player asks for something.
    pub fn run<R: Runtime>(&self, app: &AppHandle<R>, backend: &Arc<dyn Backend>, game: FindGame) {
        // A script a killed app left in KWin goes now, off the start-up path.
        #[cfg(target_os = "linux")]
        let _ = std::thread::Builder::new()
            .name("starorg-overlay-kwin-clear".into())
            .spawn(front::kwin::clear_stale);
        let app = app.clone();
        let source = AppSource {
            backend: Arc::downgrade(backend),
            game,
        };
        let desk = move |back| TauriDesk {
            app,
            surface: None,
            back,
            watched: false,
            own: None,
            front: front::Watch::default(),
            back_to: None,
            rule_read: None,
        };
        self.start(desk, source);
    }

    /// The app's main window is closed for good: the overlay goes with it, so it never keeps the
    /// app alive. On the event loop's thread.
    pub fn close_with_main<R: Runtime>(&self, app: &AppHandle<R>) {
        self.stop();
        if let Some(w) = app.get_webview_window(LABEL) {
            let _ = w.destroy();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_that_cannot_be_used_is_no_answer_and_no_file_is_an_empty_one() {
        let of = |state| {
            readable(CockpitLayoutsView {
                doc: CockpitDoc::empty(),
                state,
            })
        };
        assert!(of(CockpitFileState::Ok).is_some() && of(CockpitFileState::None).is_some());
        assert!(of(CockpitFileState::Damaged).is_none() && of(CockpitFileState::Newer).is_none());
    }
}
