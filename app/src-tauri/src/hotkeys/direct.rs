//! Windows (`RegisterHotKey`) and an X11 desktop (`XGrabKey`), through Tauri's global-shortcut
//! plugin: the system hands over the keys asked for and no others. The plugin is loaded at the
//! first start, so a player who never turns the keys on never has it.

use super::{Action, Back, Grab, KeyLive, Keys, Live, Route, State};
use std::sync::Mutex;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

pub(super) struct Direct<R: tauri::Runtime> {
    app: tauri::AppHandle<R>,
    loaded: Mutex<bool>,
}

impl<R: tauri::Runtime> Direct<R> {
    pub(super) fn new(app: &tauri::AppHandle<R>) -> Self {
        Self {
            app: app.clone(),
            loaded: Mutex::new(false),
        }
    }

    /// The plugin makes its (Windows: hidden) window on the thread that loads it, which has to be
    /// the event loop's.
    fn load(&self) -> Result<(), String> {
        let mut loaded = super::lock(&self.loaded);
        if *loaded {
            return Ok(());
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let app = self.app.clone();
        self.app
            .run_on_main_thread(move || {
                let plugin = tauri_plugin_global_shortcut::Builder::new().build();
                let _ = tx.send(app.plugin(plugin).map_err(|e| e.to_string()));
            })
            .map_err(|e| e.to_string())?;
        rx.recv().map_err(|e| e.to_string())??;
        *loaded = true;
        Ok(())
    }
}

impl<R: tauri::Runtime> Grab for Direct<R> {
    fn route(&self) -> Route {
        Route::Direct
    }

    fn start(&self, keys: Keys, back: Back) {
        if let Err(e) = self.load() {
            back.live(Live::failed(format!(
                "The system gives no global keys: {e}"
            )));
            return;
        }
        let hold = |a: Action, accel: &str| {
            let back = back.clone();
            self.app
                .global_shortcut()
                .on_shortcut(accel, move |_, _, e| {
                    back.key(a, e.state == ShortcutState::Pressed);
                })
        };
        let keys = keys
            .into_iter()
            .map(|(a, combo)| {
                let error = combo
                    .and_then(|c| hold(a, &c.accelerator()).err())
                    .map(|e| {
                        eprintln!("hotkeys: {}: {e}", a.id());
                        "Another program has this key, or your system keeps it. Pick a different one.".to_owned()
                    });
                (a, KeyLive { shown: None, error })
            })
            .collect();
        back.live(Live {
            state: State::On,
            keys,
            ..Default::default()
        });
    }

    fn stop(&self) {
        if *super::lock(&self.loaded)
            && let Err(e) = self.app.global_shortcut().unregister_all()
        {
            eprintln!("hotkeys: not let go: {e}");
        }
    }
}
