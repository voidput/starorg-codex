//! `installed.toml`, the package folders and the check at load
//! (`docs/plans/specs/plugin-sandbox.md` sections 13 and 16).

use std::path::{Path, PathBuf};

use starorg_plugin_api::{PluginId, Version};

use crate::installed::{
    Installed, InstalledEntry, InstalledError, PACKAGE_FILE, install, installed_path, load,
    package_dir, uninstall,
};
use crate::package::{Package, PackageError, read_package};
use crate::package_tests::{PACKAGE, SIG, expected, keys};

fn v(text: &str) -> Version {
    Version::parse(text).unwrap()
}

fn id() -> PluginId {
    PluginId::parse("com.example.lights").unwrap()
}

fn package() -> Package {
    read_package(PACKAGE, SIG, &expected(), &keys()).unwrap()
}

fn caps() -> Vec<String> {
    vec!["net".into(), "storage".into(), "net".into()]
}

fn entry(version: &str) -> InstalledEntry {
    InstalledEntry {
        version: v(version),
        sha256: [9; 32],
        capabilities: vec![],
    }
}

/// A data folder inside a parent the test can walk, so a write outside it would show.
fn data_dir() -> (tempfile::TempDir, PathBuf) {
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("data");
    std::fs::create_dir(&data).unwrap();
    (root, data)
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        out.push(p.clone());
        if e.file_type().unwrap().is_dir() {
            walk(&p, out);
        }
    }
}

#[test]
fn install_load_and_uninstall() {
    let (_root, data) = data_dir();
    let mut installed = Installed::read(&data).unwrap();
    assert_eq!(installed, Installed::default());
    install(&data, &mut installed, &package(), &caps()).unwrap();

    let got = installed.get(&id()).unwrap().clone();
    assert_eq!(got.version, v("1.2.0"));
    assert_eq!(got.sha256, crate::package::sha256(PACKAGE));
    assert_eq!(got.capabilities, ["net", "storage"]);
    assert_eq!(installed.floor(&id()), Some(v("1.2.0")));
    // What was written reads back the same.
    assert_eq!(Installed::read(&data).unwrap(), installed);

    let loaded = load(&data, &installed, &id()).unwrap();
    assert_eq!(loaded.sha256, got.sha256);
    let dir = package_dir(&data, &id(), v("1.2.0"));
    assert_eq!(std::fs::read(dir.join(PACKAGE_FILE)).unwrap(), PACKAGE);
    assert!(dir.join("assets/icon.svg").is_file());

    uninstall(&data, &mut installed, &id()).unwrap();
    assert!(installed.get(&id()).is_none());
    assert!(!data.join("plugins/packages/com.example.lights").exists());
    assert_eq!(
        load(&data, &installed, &id()).unwrap_err(),
        InstalledError::NotInstalled
    );
    assert_eq!(
        uninstall(&data, &mut installed, &id()).unwrap_err(),
        InstalledError::NotInstalled
    );
}

#[test]
fn an_update_removes_the_old_version_folder() {
    let (_root, data) = data_dir();
    let old = data.join("plugins/packages/com.example.lights/1.0.0");
    std::fs::create_dir_all(&old).unwrap();
    std::fs::write(old.join(PACKAGE_FILE), b"old").unwrap();
    let mut installed = Installed::default();
    installed.record(id(), entry("1.0.0")).unwrap();
    install(&data, &mut installed, &package(), &[]).unwrap();
    assert!(!old.exists());
    assert_eq!(installed.get(&id()).unwrap().version, v("1.2.0"));
    assert!(load(&data, &installed, &id()).is_ok());
}

#[test]
fn every_written_path_is_under_data() {
    let (root, data) = data_dir();
    let mut installed = Installed::default();
    install(&data, &mut installed, &package(), &caps()).unwrap();
    // A second install of the same version writes nothing else either.
    install(&data, &mut installed, &package(), &caps()).unwrap();
    let mut all = Vec::new();
    walk(root.path(), &mut all);
    for p in &all {
        assert!(p.starts_with(&data), "{p:?} is outside the data folder");
    }
    let mut got: Vec<String> = all
        .iter()
        .filter(|p| **p != data)
        .map(|p| {
            p.strip_prefix(&data)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/")
        })
        .collect();
    got.sort();
    let mut want: Vec<String> = [
        "plugins",
        "plugins/installed.toml",
        "plugins/packages",
        "plugins/packages/com.example.lights",
        "plugins/packages/com.example.lights/1.2.0",
        "plugins/packages/com.example.lights/1.2.0/package.scplugin",
        "plugins/packages/com.example.lights/1.2.0/plugin.toml",
        "plugins/packages/com.example.lights/1.2.0/plugin.wasm",
        "plugins/packages/com.example.lights/1.2.0/LICENSE",
        "plugins/packages/com.example.lights/1.2.0/THIRD_PARTY_NOTICES.md",
        "plugins/packages/com.example.lights/1.2.0/assets",
        "plugins/packages/com.example.lights/1.2.0/assets/icon.svg",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    want.sort();
    assert_eq!(got, want);

    uninstall(&data, &mut installed, &id()).unwrap();
    let mut all = Vec::new();
    walk(root.path(), &mut all);
    for p in &all {
        assert!(p.starts_with(&data), "{p:?} is outside the data folder");
    }
}

/// A folder of the layout replaced by a link to somewhere outside: refused, nothing written
/// there.
#[cfg(unix)]
#[test]
fn every_written_path_is_under_data_with_a_planted_link() {
    for planted in [
        "plugins",
        "plugins/packages",
        "plugins/packages/com.example.lights",
    ] {
        let (root, data) = data_dir();
        let outside = root.path().join("outside");
        std::fs::create_dir(&outside).unwrap();
        let at = data.join(planted);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&outside, &at).unwrap();
        let mut installed = Installed::default();
        assert_eq!(
            install(&data, &mut installed, &package(), &[]).unwrap_err(),
            InstalledError::NotUnderData,
            "{planted}"
        );
        assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 0, "{planted}");
        assert_eq!(installed, Installed::default());
    }
    // installed.toml itself a link: not written through, not read.
    let (root, data) = data_dir();
    let outside = root.path().join("outside.toml");
    std::fs::write(&outside, b"made up").unwrap();
    std::fs::create_dir(data.join("plugins")).unwrap();
    std::os::unix::fs::symlink(&outside, installed_path(&data)).unwrap();
    let mut installed = Installed::default();
    assert_eq!(
        install(&data, &mut installed, &package(), &[]).unwrap_err(),
        InstalledError::NotUnderData
    );
    assert_eq!(std::fs::read(&outside).unwrap(), b"made up");
    assert_eq!(
        Installed::read(&data).unwrap_err(),
        InstalledError::NotUnderData
    );
}

#[test]
fn changed_file_after_install() {
    type Change = fn(&Path, &Path);
    let changes: [(&str, Change); 8] = [
        ("wasm changed", |dir, _| {
            std::fs::write(dir.join("plugin.wasm"), b"\0asm\x01\0\0\x01").unwrap()
        }),
        ("manifest changed", |dir, _| {
            std::fs::write(dir.join("plugin.toml"), b"[plugin]\n").unwrap()
        }),
        ("package changed", |dir, _| {
            let mut b = std::fs::read(dir.join(PACKAGE_FILE)).unwrap();
            if let Some(x) = b.last_mut() {
                *x ^= 1;
            }
            std::fs::write(dir.join(PACKAGE_FILE), b).unwrap()
        }),
        ("file removed", |dir, _| {
            std::fs::remove_file(dir.join("LICENSE")).unwrap()
        }),
        ("icon removed", |dir, _| {
            std::fs::remove_dir_all(dir.join("assets")).unwrap()
        }),
        ("file added", |dir, _| {
            std::fs::write(dir.join("extra.wasm"), b"x").unwrap()
        }),
        ("file added in assets", |dir, _| {
            std::fs::write(dir.join("assets/other.svg"), b"x").unwrap()
        }),
        ("hash in installed.toml changed", |_, data| {
            let path = installed_path(data);
            let text = std::fs::read_to_string(&path).unwrap();
            let hash = crate::package::hex(&crate::package::sha256(PACKAGE));
            std::fs::write(&path, text.replace(&hash, &"0".repeat(64))).unwrap()
        }),
    ];
    for (what, change) in changes {
        let (_root, data) = data_dir();
        let mut installed = Installed::default();
        install(&data, &mut installed, &package(), &[]).unwrap();
        assert!(load(&data, &installed, &id()).is_ok(), "{what}");
        change(&package_dir(&data, &id(), v("1.2.0")), &data);
        let installed = Installed::read(&data).unwrap();
        assert_eq!(
            load(&data, &installed, &id()).unwrap_err(),
            InstalledError::ChangedFile,
            "{what}"
        );
    }
}

#[cfg(unix)]
#[test]
fn changed_file_after_install_by_a_link() {
    let (root, data) = data_dir();
    let mut installed = Installed::default();
    install(&data, &mut installed, &package(), &[]).unwrap();
    let dir = package_dir(&data, &id(), v("1.2.0"));
    let outside = root.path().join("plugin.wasm");
    std::fs::copy(dir.join("plugin.wasm"), &outside).unwrap();
    std::fs::remove_file(dir.join("plugin.wasm")).unwrap();
    std::os::unix::fs::symlink(&outside, dir.join("plugin.wasm")).unwrap();
    assert_eq!(
        load(&data, &installed, &id()).unwrap_err(),
        InstalledError::ChangedFile
    );
}

#[test]
fn lower_version() {
    let (_root, data) = data_dir();
    let mut installed = Installed::default();
    installed.record(id(), entry("1.3.0")).unwrap();
    // The installer refuses it and writes nothing.
    assert_eq!(
        install(&data, &mut installed, &package(), &[]).unwrap_err(),
        InstalledError::LowerVersion
    );
    assert!(!data.join("plugins").exists());
    // And the reader with the floor as its minimum.
    let mut e = expected();
    e.minimum = installed.floor(&id()).unwrap();
    assert_eq!(
        read_package(PACKAGE, SIG, &e, &keys()).unwrap_err(),
        PackageError::LowerVersion
    );
    // A record below the floor is refused too.
    assert_eq!(
        installed.record(id(), entry("1.2.9")).unwrap_err(),
        InstalledError::LowerVersion
    );
}

#[test]
fn lower_after_removal() {
    let (_root, data) = data_dir();
    let mut installed = Installed::default();
    installed.record(id(), entry("1.3.0")).unwrap();
    installed.write(&data).unwrap();
    uninstall(&data, &mut installed, &id()).unwrap();

    // The floor stays in the file after removal.
    let mut installed = Installed::read(&data).unwrap();
    assert!(installed.get(&id()).is_none());
    assert_eq!(installed.floor(&id()), Some(v("1.3.0")));
    assert_eq!(
        install(&data, &mut installed, &package(), &[]).unwrap_err(),
        InstalledError::LowerVersion
    );
    let mut e = expected();
    e.minimum = installed.floor(&id()).unwrap();
    assert_eq!(
        read_package(PACKAGE, SIG, &e, &keys()).unwrap_err(),
        PackageError::LowerVersion
    );

    // A reinstall of the version removed is allowed.
    let (_root, data) = data_dir();
    let mut installed = Installed::default();
    install(&data, &mut installed, &package(), &[]).unwrap();
    uninstall(&data, &mut installed, &id()).unwrap();
    let mut installed = Installed::read(&data).unwrap();
    assert_eq!(installed.floor(&id()), Some(v("1.2.0")));
    install(&data, &mut installed, &package(), &[]).unwrap();
}

#[test]
fn installed_toml_reads_strictly() {
    let hash = "ab".repeat(32);
    let good = format!(
        "format = 1\n\n[plugin.\"com.example.lights\"]\nversion = \"1.2.0\"\n\
         sha256 = \"{hash}\"\ncapabilities = [\"net\"]\n\n[seen]\n\
         \"com.example.gone\" = \"2.0.0\"\n\"com.example.lights\" = \"1.2.0\"\n"
    );
    let parsed = Installed::parse(&good).unwrap();
    assert_eq!(parsed.to_toml(), good);
    assert_eq!(
        parsed.floor(&PluginId::parse("com.example.gone").unwrap()),
        Some(v("2.0.0"))
    );

    let bad = [
        String::new(),
        "format = 2\n".to_string(),
        good.replace("format = 1", "format = 1\nextra = 1"),
        good.replace("capabilities", "caps"),
        good.replace(&hash, "AB"),
        good.replace(&hash, &"AB".repeat(32)),
        good.replace("[\"net\"]", "[\"Net\"]"),
        good.replace("[\"net\"]", "[\"a b\"]"),
        good.replace("version = \"1.2.0\"", "version = \"1.2\""),
        good.replace(
            "\"com.example.lights\" = \"1.2.0\"",
            "\"com.example.lights\" = \"1.1.0\"",
        ),
        good.replace("\"com.example.lights\" = \"1.2.0\"\n", ""),
        good.replace("[plugin.\"com.example.lights\"]", "[plugin.\"lights\"]"),
        "not toml [".to_string(),
    ];
    for text in bad {
        assert_eq!(
            Installed::parse(&text).unwrap_err(),
            InstalledError::Corrupt,
            "{text}"
        );
    }
}

#[test]
fn a_corrupt_or_huge_installed_toml_is_refused() {
    let (_root, data) = data_dir();
    std::fs::create_dir(data.join("plugins")).unwrap();
    std::fs::write(installed_path(&data), b"planted = [").unwrap();
    let e = Installed::read(&data).unwrap_err();
    assert_eq!(e, InstalledError::Corrupt);
    assert!(!e.to_string().contains("planted"));
    std::fs::write(
        installed_path(&data),
        vec![b'#'; crate::installed::MAX_INSTALLED_FILE as usize + 1],
    )
    .unwrap();
    assert_eq!(Installed::read(&data).unwrap_err(), InstalledError::TooBig);
}

#[test]
fn bad_capabilities_are_refused() {
    let (_root, data) = data_dir();
    let mut installed = Installed::default();
    for caps in [
        vec![String::new()],
        vec!["Net".to_string()],
        vec!["a\"b".to_string()],
        vec!["x".repeat(65)],
        (0..65).map(|i| format!("c{i}")).collect(),
    ] {
        assert_eq!(
            install(&data, &mut installed, &package(), &caps).unwrap_err(),
            InstalledError::BadCapability
        );
    }
    assert_eq!(installed, Installed::default());
}
