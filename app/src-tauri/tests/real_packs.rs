//! Content packs on the real backend (docs/plans/specs/v2-content-packs.md): a `.codexpack`
//! picked in the (fake) dialog is previewed without a write, installed into `<data>/packs`
//! only (every other file of the app's folders byte for byte the same), handed to the designer,
//! removed with what dangles (a saved layout that uses its look), and an export from the user's
//! own sound reads back. Synthetic only: generated tones, a made-up look and panel.

use starorg_codex_app::contract::packs::*;
use starorg_codex_app::contract::real::{
    DialogSlot, Dialogs, FileFilter, RealBackend, RealConfig, SourceFactory,
};
use starorg_core::appdirs::AppDirs;
use starorg_core::apply::Ctx;
use starorg_core::discovery::{DiscoveryEnv, DiscoveryRequest};
use starorg_core::source::GameSource;
use starorg_core::telemetry::sound_library::{Library, synth_wav};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

struct NoSource;
impl SourceFactory for NoSource {
    fn source(&self, _: &AppDirs) -> Result<Box<dyn GameSource>, String> {
        Err("no extraction in these tests".into())
    }
}

#[derive(Default)]
struct Answers {
    file: Option<PathBuf>,
    save: Option<PathBuf>,
}

struct FixedDialogs(Arc<Mutex<Answers>>);
impl Dialogs for FixedDialogs {
    fn pick_folder(&self, _: &str) -> Option<PathBuf> {
        None
    }
    fn pick_file(&self, _: &str, _: FileFilter) -> Option<PathBuf> {
        self.0.lock().unwrap().file.clone()
    }
    fn save_file(&self, _: &str, _: &str, _: FileFilter) -> Option<PathBuf> {
        self.0.lock().unwrap().save.clone()
    }
}

fn pack_zip() -> Vec<u8> {
    let manifest = serde_json::json!({
        "format": "starorg-codex-pack", "version": 1, "id": "example.night-flight",
        "name": "Night flight", "pack_version": "1.0.0", "author": "Example",
        "license": "CC-BY-4.0", "kinds": ["sounds", "look", "panel"]
    });
    let files: Vec<(&str, Vec<u8>)> = vec![
        ("pack.json", serde_json::to_vec(&manifest).unwrap()),
        ("sounds/missile_locked.wav", synth_wav(150, 8000)),
        ("looks/dim-red.json", br#"{"name":"Dim red"}"#.to_vec()),
        (
            "panels/speed.json",
            br#"{"name":"Speed","elements":[]}"#.to_vec(),
        ),
    ];
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (n, b) in files {
        z.start_file(n, zip::write::SimpleFileOptions::default())
            .unwrap();
        z.write_all(&b).unwrap();
    }
    z.finish().unwrap().into_inner()
}

/// Every file under `dir`, `data/packs` left out.
fn snapshot(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            let rel = p
                .strip_prefix(dir)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if rel == "data/packs" {
                continue;
            }
            if p.is_dir() {
                stack.push(p);
            } else {
                out.push((rel, std::fs::read(&p).unwrap()));
            }
        }
    }
    out.sort();
    out
}

#[test]
fn a_pack_file_is_previewed_installed_handed_over_removed_and_an_export_reads_back() {
    let t = tempfile::tempdir().unwrap();
    let base = std::fs::canonicalize(t.path()).unwrap();
    let root = base.join("app");
    let dirs = AppDirs::under(&root);
    let answers = Arc::new(Mutex::new(Answers::default()));
    let slot = DialogSlot::default();
    slot.set(FixedDialogs(answers.clone()));
    let b = RealBackend::new(RealConfig {
        ctx: Ctx::new(dirs.clone(), "0.0.0-test", "test"),
        discovery: DiscoveryRequest {
            game_dir: Some(base.join("no-game")),
            prefix: None,
        },
        env: DiscoveryEnv::from_process(),
        source: Arc::new(NoSource),
        dialogs: slot,
    });
    // The user's own sound, chosen for an alert, and a saved layout file.
    std::fs::create_dir_all(&dirs.config).unwrap();
    let lib = Library::new(starorg_core::storage::telemetry_sounds_dir(&dirs));
    let own = lib
        .add(&synth_wav(200, 8000), "SECRET_HANDLE beep")
        .unwrap();
    std::fs::write(
        dirs.config_toml(),
        format!(
            "[experimental.telemetry_rule_sounds]\nmissile_locked = \"file:{}\"\n",
            own.id
        ),
    )
    .unwrap();
    std::fs::write(dirs.config.join("cockpit-layouts.json"), "{}").unwrap();

    // Cancelled dialog: nothing.
    assert!(b.packs_preview_file().unwrap().is_none());
    let file = base.join("example.night-flight.codexpack");
    std::fs::write(&file, pack_zip()).unwrap();
    answers.lock().unwrap().file = Some(file);
    let before = snapshot(&root);
    let p = b.packs_preview_file().unwrap().unwrap();
    assert_eq!(
        p.pack.kinds,
        vec![PackKind::Sounds, PackKind::Look, PackKind::Panel]
    );
    assert!(
        !dirs.data.join("packs").exists(),
        "a preview writes nothing"
    );
    let s = b
        .packs_install(PackInstallRequest {
            token: p.token,
            replace: false,
        })
        .unwrap();
    assert_eq!(snapshot(&root), before, "install writes only <data>/packs");
    assert!(dirs.data.join("packs/installed.json").is_file());
    assert!(
        dirs.data
            .join("packs/example.night-flight/1.0.0/looks/dim-red.json")
            .is_file()
    );

    // The designer's hand-off.
    let docs = b
        .packs_documents(PackDocumentsRequest {
            kind: PackKind::Look,
            preview: None,
        })
        .unwrap();
    assert_eq!(docs.len(), 1);
    assert_eq!(docs[0].text, r#"{"name":"Dim red"}"#);
    let look_id = s.packs[0]
        .docs
        .iter()
        .find(|d| d.kind == PackKind::Look)
        .unwrap()
        .id
        .clone()
        .unwrap();
    assert_eq!(docs[0].id, look_id);

    // Remove: the saved layout that uses the look dangles; the layouts file stays as it is.
    let layouts = format!(
        r#"{{"v":1,"rev":1,"layouts":[{{"kind":"design","name":"Flight","hints":{{"look":"{look_id}"}}}}]}}"#
    );
    std::fs::write(dirs.config.join("cockpit-layouts.json"), &layouts).unwrap();
    let plan = b
        .packs_remove_plan(PackRef {
            id: "example.night-flight".into(),
        })
        .unwrap();
    assert_eq!(
        plan.dangling,
        [
            "The design \"Flight\" uses the look \"Dim red\": it is drawn in the default look instead."
        ]
    );
    // The diagnostics report names the pack by id, version and kinds only.
    let d = starorg_codex_app::contract::Backend::export_diagnostics(&b).unwrap();
    assert!(
        d.text
            .contains("example.night-flight 1.0.0 (sounds, look, panel)"),
        "{}",
        d.text
    );
    assert!(!d.text.contains("Night flight") && !d.text.contains("Dim red"));
    let before_remove = snapshot(&root);
    b.packs_remove(PackRef {
        id: "example.night-flight".into(),
    })
    .unwrap();
    assert!(!dirs.data.join("packs/example.night-flight").exists());
    assert_eq!(
        snapshot(&root),
        before_remove,
        "remove writes only <data>/packs"
    );
    assert_eq!(
        std::fs::read_to_string(dirs.config.join("cockpit-layouts.json")).unwrap(),
        layouts
    );

    // Export from the own sound the config names.
    let opts = b.packs_export_options().unwrap();
    let mine = opts
        .sounds
        .iter()
        .find(|s| s.source == PackExportSource::Own)
        .unwrap();
    assert_eq!((mine.alert.as_str(), mine.ticked), ("missile_locked", true));
    let out = base.join("out/my.sounds.codexpack");
    std::fs::create_dir_all(out.parent().unwrap()).unwrap();
    answers.lock().unwrap().save = Some(out.clone());
    let r = b
        .packs_export(PackExportRequest {
            id: "my.sounds".into(),
            name: "My sounds".into(),
            version: "1.0.0".into(),
            author: "Me".into(),
            license: "CC0-1.0".into(),
            about: String::new(),
            sounds: vec![PackExportPick {
                alert: "missile_locked".into(),
                source: PackExportSource::Own,
                file: Some(own.id.clone()),
                pack: None,
                data: None,
            }],
            docs: vec![],
        })
        .unwrap()
        .unwrap();
    assert_eq!(r.file_name, "my.sounds.codexpack");
    let bytes = std::fs::read(&out).unwrap();
    let hay = String::from_utf8_lossy(&bytes);
    assert!(!hay.contains("SECRET_HANDLE") && !hay.contains(&own.id));
    let back = starorg_codex_app::packs::read_bytes(bytes, None).unwrap();
    assert_eq!(back.sounds.len(), 1);
    assert_eq!(back.sounds[0].0.alert, "missile_locked");
}
