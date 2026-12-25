//! An assistant's drafts on the real backend (contract/design_drafts.rs): the folder in the app's
//! data, only while the player's switch in `config.toml` is on.

use super::RealBackend;
use crate::contract::design_drafts::DesignDraftsBackend;
use starorg_mcp::designs::{allowed, drafts::Drafts};

impl DesignDraftsBackend for RealBackend {
    fn design_drafts_folder(&self) -> Option<Drafts> {
        allowed(self.dirs()).then(|| Drafts::new(self.dirs()))
    }
}
