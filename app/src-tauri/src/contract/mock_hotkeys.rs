//! The global keys on the mock backend: settings in memory. `npm run dev`'s own mock is
//! `app/src/lib/contract/mock-hotkeys.ts`.

use super::mock::MockBackend;
use crate::contract::hotkeys::HotkeyBackend;
use crate::contract::types::CmdResult;
use starorg_core::config::HotkeyPrefs;
use std::sync::{Mutex, PoisonError};

#[derive(Default)]
pub struct HotkeyMock {
    host: crate::hotkeys::Host,
    prefs: Mutex<HotkeyPrefs>,
}

impl HotkeyBackend for MockBackend {
    fn hotkeys_host(&self) -> &crate::hotkeys::Host {
        &self.hotkeys.host
    }

    fn hotkeys_prefs(&self) -> HotkeyPrefs {
        let p = self.hotkeys.prefs.lock();
        p.unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn hotkeys_update(
        &self,
        change: &dyn Fn(&HotkeyPrefs) -> CmdResult<HotkeyPrefs>,
    ) -> CmdResult<HotkeyPrefs> {
        let mut p = self
            .hotkeys
            .prefs
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        *p = change(&p)?;
        Ok(p.clone())
    }
}
