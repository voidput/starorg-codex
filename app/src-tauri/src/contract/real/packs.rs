//! Content packs on the real backend (`crate::contract::packs`): the store in the app's data
//! folder (`<data>/packs`), native dialogs for Add from a file or a folder and for Export,
//! the alert sound settings from `config.toml`, the own sound library and the saved layouts
//! file (read only, to say what would dangle).

use super::{FileFilter, RealBackend, io};
use crate::contract::packs::{PackDocument, PackKind, PacksBackend};
use crate::contract::types::CmdResult;
use crate::packs::store::Store;
use starorg_core::config::Config;
use starorg_core::telemetry::sound_library::{Library, SoundFile};
use starorg_core::telemetry::sounds::SoundSettings;
use std::path::PathBuf;

const PACK_FILTER: FileFilter = FileFilter {
    name: "StarOrg Codex pack",
    extensions: &["codexpack"],
};

impl RealBackend {
    fn own_library(&self) -> Library {
        Library::new(starorg_core::storage::telemetry_sounds_dir(self.dirs()))
    }
}

impl PacksBackend for RealBackend {
    fn packs_store(&self) -> Store {
        Store::in_data(&self.dirs().data)
    }

    fn packs_pick(&self, folder: bool) -> Option<PathBuf> {
        let d = self.cfg.dialogs.get()?;
        if folder {
            d.pick_folder("Add a pack from a folder")
        } else {
            d.pick_file("Add a pack (.codexpack)", PACK_FILTER)
        }
    }

    fn packs_save_to(&self, file_name: &str) -> Option<PathBuf> {
        self.cfg
            .dialogs
            .get()?
            .save_file("Export pack", file_name, PACK_FILTER)
    }

    fn packs_sound_settings(&self) -> CmdResult<SoundSettings> {
        let cfg = Config::load(self.dirs()).map_err(io)?;
        Ok(starorg_core::telemetry::alert_settings(&cfg).sounds)
    }

    fn packs_own_sounds(&self) -> Vec<SoundFile> {
        self.own_library().list()
    }

    fn packs_own_sound(&self, id: &str) -> Option<Vec<u8>> {
        self.own_library().read(id).ok().map(|(_, b)| b)
    }

    fn packs_plugin_documents(&self, kind: PackKind) -> Vec<PackDocument> {
        use crate::contract::plugins::PluginBackend;
        self.plugins_packages()
            .map(|p| p.documents(kind))
            .unwrap_or_default()
    }

    fn packs_changed(&self) {
        self.telemetry
            .set_installed_packs(self.packs_store().sound_index());
    }

    fn packs_layouts(&self) -> Option<crate::contract::cockpit::CockpitDoc> {
        crate::contract::telemetry::TelemetryBackend::telemetry_cockpit_doc(self)
    }
}
