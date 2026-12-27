//! The timers file on the real backend (contract/timers.rs): beside `app.json` in the app's config
//! folder.

use super::RealBackend;
use crate::contract::timers::{TIMERS_FILE, TimersBackend, TimersStore};

impl TimersBackend for RealBackend {
    fn timers_store(&self) -> TimersStore<'_> {
        TimersStore::File(self.dirs().config.join(TIMERS_FILE))
    }
}
