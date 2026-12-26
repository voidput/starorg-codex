//! An assistant's drafts on the real backend (contract/design_drafts.rs): the folder in the app's
//! data, only while the player's switch in `config.toml` is on.

use super::RealBackend;
use crate::contract::design_drafts::DesignDraftsBackend;
use crate::contract::types::{JobKind, LogLevel};
use starorg_mcp::designs::{allowed, drafts::Drafts};

impl DesignDraftsBackend for RealBackend {
    fn design_drafts_folder(&self) -> Option<Drafts> {
        allowed(self.dirs()).then(|| Drafts::new(self.dirs()))
    }
}

impl RealBackend {
    /// Removes drafts and answers older than 14 days: once at the app's start and when the switch
    /// is turned off (every new draft does it too). Also with the switch off, when nothing else
    /// looks at the folder.
    pub fn design_drafts_housekeeping(&self) {
        if let Err(e) = Drafts::new(self.dirs()).clean_up() {
            self.log(
                LogLevel::Warn,
                Some(JobKind::Mcp),
                None,
                &format!("Old cockpit drafts were not removed: {}", e.0),
            );
        }
    }
}
