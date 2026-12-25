//! The cockpit layouts file on the real backend (contract/cockpit.rs): beside `app.json` in the
//! app's config folder.

use super::{APP_JSON, RealBackend};
use crate::contract::cockpit::{COCKPIT_LAYOUTS_FILE, CockpitBackend, CockpitStore};

impl CockpitBackend for RealBackend {
    fn cockpit_store(&self) -> CockpitStore<'_> {
        // The same folder `app.json` is read from and written to.
        let app_json = self.dirs().config.join(APP_JSON);
        CockpitStore::File(app_json.with_file_name(COCKPIT_LAYOUTS_FILE))
    }
}
