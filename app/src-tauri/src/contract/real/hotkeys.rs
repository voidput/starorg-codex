//! The global keys on the real backend: `config.toml` `[hotkeys]`.

use super::RealBackend;
use crate::contract::hotkeys::HotkeyBackend;
use crate::contract::types::CmdResult;
use starorg_core::config::{Config, HotkeyPrefs, hotkey_prefs, set_hotkey_prefs};

impl HotkeyBackend for RealBackend {
    fn hotkeys_host(&self) -> &crate::hotkeys::Host {
        &self.hotkeys
    }

    fn hotkeys_prefs(&self) -> HotkeyPrefs {
        hotkey_prefs(&self.config())
    }

    fn hotkeys_update(
        &self,
        change: &dyn Fn(&HotkeyPrefs) -> CmdResult<HotkeyPrefs>,
    ) -> CmdResult<HotkeyPrefs> {
        let _cfg = self.config_lock();
        let mut cfg = Config::load(self.dirs()).map_err(super::io)?;
        let old = hotkey_prefs(&cfg);
        let new = change(&old)?;
        if new != old {
            set_hotkey_prefs(&mut cfg, &new);
            cfg.save(self.dirs()).map_err(super::io)?;
        }
        Ok(new)
    }
}
