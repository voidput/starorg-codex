//! Threat model T16: the rules that keep built-in code inside the plugin model (the press
//! origin, the broker) rest on `unsafe_code = "forbid"`. Every crate under `crates/` must take
//! the workspace lints. The app crate (`app/src-tauri`) is not under `crates/`; it denies
//! unsafe code with two named exceptions, pinned elsewhere.

use std::path::Path;

#[test]
fn every_crate_takes_the_workspace_lints() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut checked = 0;
    let mut missing = Vec::new();
    for entry in std::fs::read_dir(&crates).unwrap() {
        let manifest = entry.unwrap().path().join("Cargo.toml");
        if !manifest.is_file() {
            continue;
        }
        let doc: toml::Table = std::fs::read_to_string(&manifest).unwrap().parse().unwrap();
        checked += 1;
        let ok = doc
            .get("lints")
            .and_then(|l| l.get("workspace"))
            .and_then(|w| w.as_bool())
            == Some(true);
        if !ok {
            missing.push(manifest.display().to_string());
        }
    }
    assert!(
        checked >= 10,
        "found only {checked} crates under {crates:?}"
    );
    assert!(
        missing.is_empty(),
        "crates without `[lints] workspace = true`: {missing:?}"
    );
}
