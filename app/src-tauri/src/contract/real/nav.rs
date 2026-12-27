//! Navigation on the real backend: its switch in `config.toml`. The places are inside the app.

use std::sync::Arc;

use starorg_core::config::Config;

use super::joysticks::{set_switch, switch_of};
use super::{RealBackend, io};
use crate::contract::nav::NavBackend;
use crate::contract::types::CmdResult;
use crate::navlive::NavHost;

const KEY: &str = "navigation";

impl NavBackend for RealBackend {
    fn nav_switch(&self) -> bool {
        switch_of(&self.config(), KEY)
    }

    fn nav_set_switch(&self, on: bool) -> CmdResult<()> {
        let _cfg = self.config_lock();
        let mut cfg = Config::load(self.dirs()).map_err(io)?;
        set_switch(&mut cfg, KEY, on);
        cfg.save(self.dirs()).map_err(io)
    }

    fn nav_now_ms(&self) -> i64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(0))
    }

    fn nav_host(&self) -> &Arc<NavHost> {
        &self.nav
    }
}
