//! The refinery orders file on the real backend (contract/refinery.rs): beside `app.json` in the
//! app's config folder.

use super::RealBackend;
use crate::contract::refinery::{REFINERY_FILE, RefineryBackend, RefineryStore};

impl RefineryBackend for RealBackend {
    fn refinery_store(&self) -> RefineryStore<'_> {
        RefineryStore::File(self.dirs().config.join(REFINERY_FILE))
    }
}
