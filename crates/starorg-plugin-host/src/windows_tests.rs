//! What only Windows does: a file that another program has open is not renamed, replaced or
//! removed, and one that is open without sharing is not opened a second time. A virus scanner, a
//! backup or a sync client does either for a moment.

use std::fs::File;
use std::os::windows::fs::OpenOptionsExt;
use std::path::Path;
use std::thread::JoinHandle;
use std::time::Duration;

use starorg_plugin_api::PluginId;

use crate::SpaceFile;
use crate::installed::{Given, Installed, InstalledError, Origin, install, load, uninstall};
use crate::package::read_package;
use crate::package_tests::{PACKAGE, SIG, expected, keys};
use crate::saved::{self, DataState};

/// Opens `path` as a program that shares it with nobody.
pub(crate) fn hold(path: &Path) -> File {
    let mut how = std::fs::OpenOptions::new();
    how.read(true).share_mode(0).open(path).unwrap()
}

/// [`hold`], let go after a moment.
fn hold_a_moment(path: &Path) -> JoinHandle<()> {
    let held = hold(path);
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(150));
        drop(held);
    })
}

fn id() -> PluginId {
    PluginId::parse("com.example.lights").unwrap()
}

fn put(data: &Path, installed: &mut Installed) -> Result<(), InstalledError> {
    let package = read_package(PACKAGE, SIG, &expected(), &keys()).unwrap();
    let given = Given {
        capabilities: Vec::new(),
        off: Vec::new(),
        origin: Origin::Index,
        listed: true,
        installed_at: 0,
        data_limit: None,
    };
    install(data, installed, &package, given)
}

#[test]
fn a_file_held_for_a_moment_is_waited_for() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    let mut installed = Installed::default();
    put(data, &mut installed).unwrap();
    let folder = data.join("plugins/packages/com.example.lights/1.2.0");
    for name in ["plugin.wasm", "package.scplugin"] {
        let held = hold_a_moment(&folder.join(name));
        load(data, &installed, &id()).unwrap();
        held.join().unwrap();
    }
    // The list is replaced.
    let held = hold_a_moment(&data.join("plugins/installed.toml"));
    put(data, &mut installed).unwrap();
    held.join().unwrap();
    assert_eq!(Installed::read(data).unwrap(), installed);

    let file = SpaceFile::new(&data.join("plugins"), &id());
    let mut map = std::collections::BTreeMap::from([("a".to_string(), "1".to_string())]);
    file.write(&map).unwrap();
    let kv = data.join("plugins/com.example.lights.kv");
    let held = hold_a_moment(&kv);
    map.insert("b".into(), "2".into());
    file.write(&map).unwrap();
    held.join().unwrap();
    assert_eq!(file.read().unwrap(), map);
    let held = hold_a_moment(&kv);
    saved::delete_saved(data, &id()).unwrap();
    held.join().unwrap();
    assert!(!kv.exists());

    let held = hold_a_moment(&folder.join("LICENSE"));
    uninstall(data, &mut installed, &id()).unwrap();
    held.join().unwrap();
    assert!(!data.join("plugins/packages/com.example.lights").exists());
}

/// The new version is in the list: an old file that will not go is no error of the install.
#[test]
fn an_old_version_that_is_in_use_is_removed_later() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    let old = data.join("plugins/packages/com.example.lights/1.0.0");
    std::fs::create_dir_all(&old).unwrap();
    std::fs::write(old.join("package.scplugin"), "old").unwrap();
    let mut installed = Installed::default();
    let held = hold(&old.join("package.scplugin"));
    put(data, &mut installed).unwrap();
    assert!(old.exists());
    load(data, &installed, &id()).unwrap();
    drop(held);
    put(data, &mut installed).unwrap();
    assert!(!old.exists());
    let left = std::fs::read_dir(old.parent().unwrap()).unwrap();
    assert_eq!(left.count(), 1);
}

/// A database that a backup reads is not a damaged one: it stays where it is.
#[test]
fn a_database_in_use_is_not_damaged() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    let folder = data.join("plugins/data/com.example.lights");
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("data.db");
    std::fs::write(&file, vec![b'x'; 4096]).unwrap();
    let state = || saved::data_state(data, &id(), 1);
    assert_eq!(state(), DataState::Damaged);
    let held = hold(&file);
    assert_eq!(state(), DataState::Ok);
    saved::start_empty(data, &id()).unwrap();
    drop(held);
    assert_eq!(state(), DataState::Damaged);
    assert!(!folder.join("damaged.db").exists());
}
