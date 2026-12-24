//! Content packs on the mock backend: the real store ([`crate::packs::store`]) in a temporary
//! folder of this mock's own (removed with it), so the mock exercises the same container
//! checks. "Add from a file" and "Add from a folder" need no dialog: they write the synthetic
//! sample pack ([`sample_files`]: generated tones, a made-up look and panel) beside the store
//! and pick it; Export writes into the same folder. Settings and own sounds are the mock's
//! telemetry state, the saved layouts the mock's own document.

use super::mock::MockBackend;
use crate::contract::packs::PacksBackend;
use crate::contract::types::CmdResult;
use crate::packs::store::Store;
use starorg_core::telemetry::sound_library::{SoundFile, synth_wav};
use starorg_core::telemetry::sounds::SoundSettings;
use std::io::Write;
use std::path::PathBuf;

/// The sample pack's id.
pub const SAMPLE_ID: &str = "example.night-flight";

/// The mock's folder: `packs/` (the store), `picked/` (what the dialogs "pick"), `exports/`.
pub struct PacksMock {
    base: PathBuf,
}

impl PacksMock {
    pub fn new() -> Self {
        Self {
            base: std::env::temp_dir().join(format!(
                "starorg-codex-mock-packs-{}",
                starorg_core::fsutil::random_id(8)
            )),
        }
    }

    pub fn base(&self) -> &std::path::Path {
        &self.base
    }
}

impl Default for PacksMock {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for PacksMock {
    fn drop(&mut self) {
        if self.base.exists() {
            let _ = Store::new(self.base.join("packs")).remove_all();
            let _ = std::fs::remove_dir_all(&self.base);
        }
    }
}

/// The synthetic sample pack: two generated tones, a look, a panel and a screen.
pub fn sample_files() -> Vec<(String, Vec<u8>)> {
    let manifest = serde_json::json!({
        "format": "starorg-codex-pack",
        "version": 1,
        "id": SAMPLE_ID,
        "name": "Night flight",
        "pack_version": "1.0.0",
        "author": "Example",
        "license": "CC-BY-4.0",
        "about": "A dim red look, a speed panel, a two page screen and two short tones.",
        "kinds": ["look", "mfd", "panel", "sounds"],
        "sounds": { "kind": "tones" }
    });
    vec![
        (
            "pack.json".into(),
            serde_json::to_vec_pretty(&manifest).unwrap_or_default(),
        ),
        ("sounds/missile_locked.wav".into(), synth_wav(150, 8000)),
        ("sounds/hull_critical.wav".into(), synth_wav(300, 8000)),
        (
            "looks/dim-red.json".into(),
            include_bytes!("../../../../fixtures/pack-sample/looks/dim-red.json").to_vec(),
        ),
        (
            "panels/speed.json".into(),
            include_bytes!("../../../../fixtures/pack-sample/panels/speed.json").to_vec(),
        ),
        (
            "mfds/night-desk.json".into(),
            include_bytes!("../../../../fixtures/pack-sample/mfds/night-desk.json").to_vec(),
        ),
        (
            "LICENSE".into(),
            b"CC-BY-4.0. A synthetic sample pack.\n".to_vec(),
        ),
    ]
}

/// [`sample_files`] as a `.codexpack`.
pub fn sample_archive() -> Vec<u8> {
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let o = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .last_modified_time(zip::DateTime::default());
    for (n, b) in sample_files() {
        let _ = z.start_file(n, o);
        let _ = z.write_all(&b);
    }
    z.finish().map(|c| c.into_inner()).unwrap_or_default()
}

impl PacksBackend for MockBackend {
    fn packs_store(&self) -> Store {
        Store::new(self.packs.base.join("packs"))
    }

    fn packs_pick(&self, folder: bool) -> Option<PathBuf> {
        let picked = self.packs.base.join("picked");
        if folder {
            let root = picked.join("night-flight");
            for (n, b) in sample_files() {
                let p = root.join(&n);
                std::fs::create_dir_all(p.parent()?).ok()?;
                std::fs::write(&p, b).ok()?;
            }
            Some(root)
        } else {
            std::fs::create_dir_all(&picked).ok()?;
            let p = picked.join(format!("{SAMPLE_ID}.codexpack"));
            std::fs::write(&p, sample_archive()).ok()?;
            Some(p)
        }
    }

    fn packs_save_to(&self, file_name: &str) -> Option<PathBuf> {
        let dir = self.packs.base.join("exports");
        std::fs::create_dir_all(&dir).ok()?;
        Some(dir.join(file_name))
    }

    fn packs_sound_settings(&self) -> CmdResult<SoundSettings> {
        Ok(self.tele().alerts.sounds.clone())
    }

    fn packs_own_sounds(&self) -> Vec<SoundFile> {
        self.tele().sounds.iter().map(|(f, _)| f.clone()).collect()
    }

    fn packs_own_sound(&self, id: &str) -> Option<Vec<u8>> {
        self.tele()
            .sounds
            .iter()
            .find(|(f, _)| f.id == id)
            .map(|(_, b)| b.clone())
    }

    fn packs_layouts(&self) -> Option<crate::contract::cockpit::CockpitDoc> {
        crate::contract::telemetry::TelemetryBackend::telemetry_cockpit_doc(self)
    }

    fn packs_changed(&self) {
        self.telemetry
            .set_installed_packs(self.packs_store().sound_index());
    }
}
