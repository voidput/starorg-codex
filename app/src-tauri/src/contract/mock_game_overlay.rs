//! The game overlay on the mock backend: its settings in memory. Without the host's thread
//! (contract tests) the commands answer from them; `npm run dev`'s own mock is
//! `app/src/lib/contract/mock-game-overlay.ts`.

use super::mock::MockBackend;
use crate::contract::game_overlay::{GameFov, GameFovRequest, GameOverlayBackend};
use crate::contract::types::{CmdResult, LogLevel};
use starorg_core::config::GameOverlayPrefs;

/// The line to bind in the samples: no real path.
pub const MOCK_COMMAND: &str = "starorg-codex-app --overlay toggle";

impl GameOverlayBackend for MockBackend {
    fn game_overlay_host(&self) -> &crate::game_overlay::Host {
        self.telemetry.game_overlay()
    }

    fn game_overlay_prefs(&self) -> GameOverlayPrefs {
        self.tele().game_overlay.clone()
    }

    fn game_overlay_save(&self, prefs: &GameOverlayPrefs) -> CmdResult<()> {
        self.tele().game_overlay = prefs.clone();
        Ok(())
    }

    fn game_overlay_telemetry_on(&self) -> bool {
        self.tele().settings.enabled
    }

    fn game_overlay_activity(&self, line: &str, warn: bool) {
        let level = if warn { LogLevel::Warn } else { LogLevel::Info };
        self.log(level, None, None, line);
    }

    fn game_overlay_fov(&self, _req: GameFovRequest) -> CmdResult<GameFov> {
        // 105 in the game's options on a 16:9 screen.
        Ok(GameFov {
            vertical: Some(72.49),
        })
    }

    fn game_overlay_command(&self) -> String {
        MOCK_COMMAND.into()
    }
}
