//! The game overlay on the real backend (docs/plans/specs/game-overlay.md): the host
//! ([`crate::game_overlay::Host`]) does the work over `config.toml` `[game_overlay]`.

use super::RealBackend;
use crate::contract::game_overlay::{GameFov, GameFovRequest, GameOverlayBackend};
use crate::contract::types::{CmdResult, LogLevel};
use starorg_core::config::{Config, GameOverlayPrefs};

impl GameOverlayBackend for RealBackend {
    fn game_overlay_host(&self) -> &crate::game_overlay::Host {
        self.telemetry.game_overlay()
    }

    fn game_overlay_prefs(&self) -> GameOverlayPrefs {
        starorg_core::config::game_overlay_prefs(&self.config())
    }

    fn game_overlay_save(&self, prefs: &GameOverlayPrefs) -> CmdResult<()> {
        let _cfg = self.config_lock();
        let mut cfg = Config::load(self.dirs()).map_err(super::io)?;
        starorg_core::config::set_game_overlay_prefs(&mut cfg, prefs);
        cfg.save(self.dirs()).map_err(super::io)
    }

    fn game_overlay_telemetry_on(&self) -> bool {
        starorg_core::telemetry::settings(&self.config()).enabled
    }

    fn game_overlay_activity(&self, line: &str, warn: bool) {
        let level = if warn { LogLevel::Warn } else { LogLevel::Info };
        self.log(level, None, None, line);
    }

    fn game_overlay_fov(&self, req: GameFovRequest) -> CmdResult<GameFov> {
        let f = self.resolve(&req.channel)?;
        let c = f.channel(&req.channel.channel)?;
        Ok(GameFov {
            vertical: starorg_core::telemetry::field_of_view(&c.dir),
        })
    }
}
