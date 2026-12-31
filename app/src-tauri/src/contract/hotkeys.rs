//! The app's global keys in contract form (docs/plans/specs/hotkeys.md): types, the
//! [`HotkeyBackend`] half of the backend and the commands; [`crate::hotkeys::Host`] holds the keys.
//! Mirrored in `app/src/lib/contract/hotkeys.ts`.
//!
//! Off by default, and only the main window may ask: a display, the overlay's window, the bridge, the
//! LAN view and MCP have no way here.

use super::types::*;
use super::{BackendState, run};
use crate::hotkeys::combo::{BadCombo, Combo};
use crate::hotkeys::{Action, Host, Route, State, keys};
use serde::{Deserialize, Serialize};
use starorg_core::config::HotkeyPrefs;
use std::collections::BTreeMap;

/// Event name of [`HotkeysStatus`], on each change.
pub const HOTKEYS_EVENT: &str = "hotkeys-status";
/// Event name of an [`Action`] the main window carries out, to that window only.
pub const HOTKEY_EVENT: &str = "hotkey";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HotkeyRow {
    pub action: Action,
    /// The player's key, or the default; `None`: none. With [`Route::Portal`] only what the app
    /// suggests: [`Self::shown`] counts.
    pub key: Option<String>,
    pub default: String,
    /// The key as the desktop names it ([`Route::Portal`], while on).
    pub shown: Option<String>,
    pub error: Option<String>,
}

/// The answer of every command here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HotkeysStatus {
    pub enabled: bool,
    /// `None`: this system gives no global keys, or the app does not run yet.
    pub route: Option<Route>,
    pub state: State,
    pub error: Option<String>,
    /// `hotkeys_configure` opens a window of the desktop.
    pub can_configure: bool,
    pub rows: Vec<HotkeyRow>,
}

/// `hotkeys_set`: what is absent stays.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HotkeysSetRequest {
    #[serde(default)]
    pub enabled: Option<bool>,
    /// `null`: the default key; empty text: none.
    #[serde(default)]
    pub keys: BTreeMap<Action, Option<String>>,
}

/// `prefs` with `req`, all or nothing. A key that is its default is not kept.
pub fn changed(prefs: &HotkeyPrefs, req: &HotkeysSetRequest) -> CmdResult<HotkeyPrefs> {
    let bad = |m: String| AppError::new(ErrorCode::Invalid, m);
    let mut p = prefs.clone();
    p.enabled = req.enabled.unwrap_or(p.enabled);
    for (a, k) in &req.keys {
        let k = match k.as_deref() {
            None => None,
            Some("") => Some(String::new()),
            Some(k) => Some(
                Combo::parse(k)
                    .map_err(|e| {
                        bad(match e {
                            BadCombo::Unknown => "The app cannot use this key.".into(),
                            BadCombo::NoModifier => {
                                "Hold Ctrl, Alt or Super with it: alone the key belongs to the game."
                                    .into()
                            }
                        })
                    })?
                    .text(),
            ),
        };
        match k.filter(|k| k != a.default_key()) {
            Some(k) => p.keys.insert(a.id().into(), k),
            None => p.keys.remove(a.id()),
        };
    }
    if !req.keys.is_empty() {
        let all = keys(&p);
        for (n, (a, k)) in all.iter().enumerate() {
            let twin = all[..n].iter().find(|(_, other)| k.is_some() && other == k);
            if let Some((other, _)) = twin {
                return Err(bad(format!(
                    "\"{}\" and \"{}\" cannot have the same key.",
                    other.label(),
                    a.label()
                )));
            }
        }
    }
    Ok(p)
}

/// The global keys' half of the backend.
pub trait HotkeyBackend {
    fn hotkeys_host(&self) -> &Host;
    /// `[hotkeys]` as saved.
    fn hotkeys_prefs(&self) -> HotkeyPrefs;
    /// Read, change and save `[hotkeys]` in one go; an error saves nothing.
    fn hotkeys_update(
        &self,
        change: &dyn Fn(&HotkeyPrefs) -> CmdResult<HotkeyPrefs>,
    ) -> CmdResult<HotkeyPrefs>;

    fn hotkeys_status(&self) -> CmdResult<HotkeysStatus> {
        let p = self.hotkeys_prefs();
        let (route, live) = (self.hotkeys_host().route(), self.hotkeys_host().live());
        let rows = keys(&p)
            .into_iter()
            .map(|(action, k)| {
                let l = live.keys.get(&action).cloned().unwrap_or_default();
                HotkeyRow {
                    action,
                    key: k.map(|k| k.text()),
                    default: action.default_key().into(),
                    shown: l.shown,
                    error: l.error,
                }
            })
            .collect();
        Ok(HotkeysStatus {
            enabled: p.enabled,
            route,
            state: live.state,
            error: live.error,
            can_configure: live.can_configure,
            rows,
        })
    }

    /// Turned on again while on: "Try again".
    fn hotkeys_set(&self, req: HotkeysSetRequest) -> CmdResult<HotkeysStatus> {
        let p = self.hotkeys_update(&|p| changed(p, &req))?;
        self.hotkeys_host().apply(&p);
        self.hotkeys_status()
    }

    /// The desktop's own window for the keys, where it has one.
    fn hotkeys_configure(&self) -> CmdResult<HotkeysStatus> {
        self.hotkeys_host().configure();
        self.hotkeys_status()
    }

    /// The player said no in the desktop's window.
    fn hotkeys_refused(&self) {
        let off = HotkeysSetRequest {
            enabled: Some(false),
            ..Default::default()
        };
        if let Err(e) = self.hotkeys_set(off) {
            eprintln!("hotkeys: the switch stayed on: {}", e.message);
        }
        self.hotkeys_host().tell();
    }
}

macro_rules! hotkey_commands {
    ($( $name:ident ( $($arg:ident : $ty:ty),* ) ;)*) => {
        $(
            #[tauri::command(rename_all = "snake_case")]
            pub async fn $name(
                state: tauri::State<'_, BackendState>,
                $($arg: $ty),*
            ) -> CmdResult<HotkeysStatus> {
                run(&state, move |b| b.$name($($arg),*)).await
            }
        )*
    };
}

hotkey_commands! {
    hotkeys_status();
    hotkeys_set(req: HotkeysSetRequest);
    hotkeys_configure();
}
