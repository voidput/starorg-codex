//! H16: per-plugin storage. Synthetic ids, keys and values only.

use std::sync::Arc;

use starorg_plugin_api::StorageError;
use starorg_signals::Bus;

use crate::testing::{Log, Scripted, manifest};
use crate::{AuditKind, Host, HostOptions, Registry};

const LIGHTS: &str = "com.example.lights";
const PANEL: &str = "com.example.panel";
const NONE: &str = "com.example.none";

struct Fx {
    dir: tempfile::TempDir,
    lights: Arc<Scripted>,
    panel: Arc<Scripted>,
    none: Arc<Scripted>,
    host: Host,
}

fn fx() -> Fx {
    let log = Log::default();
    let lights = Scripted::new(
        manifest(
            LIGHTS,
            "device",
            &[],
            false,
            "[capabilities]\nstorage = \"64B\"\n",
        ),
        &log,
    );
    let panel = Scripted::new(
        manifest(
            PANEL,
            "device",
            &[],
            false,
            "[capabilities]\nstorage = \"1KiB\"\n",
        ),
        &log,
    );
    let none = Scripted::new(manifest(NONE, "device", &[], false, ""), &log);
    let mut r = Registry::new();
    for p in [&lights, &panel, &none] {
        p.set_switch(true);
        r.register_builtin(p.clone());
    }
    let dir = tempfile::tempdir().unwrap();
    let host = Host::with_options(
        r.seal().unwrap(),
        Bus::new(),
        HostOptions {
            clock: Some(Arc::new(|| 1_798_000_000)),
            storage_dir: Some(dir.path().join("plugins")),
            ..HostOptions::default()
        },
    );
    Fx {
        dir,
        lights,
        panel,
        none,
        host,
    }
}

#[test]
fn the_cap_is_the_file_size_and_shrinking_always_works() {
    let f = fx();
    let s = f.lights.ctx().unwrap().storage().unwrap();
    // Header line (25 bytes) plus "a=0123456789\n" (13).
    s.set("a", "0123456789").unwrap();
    assert_eq!(s.usage().unwrap(), (38, 64));
    s.set("b", "0123456789").unwrap();
    assert_eq!(s.usage().unwrap(), (51, 64));
    // Exactly at the cap is fine; one byte over is not.
    s.set("c", "0123456789").unwrap();
    assert_eq!(s.usage().unwrap(), (64, 64));
    assert_eq!(
        s.set("d", "x"),
        Err(StorageError::Full {
            needed: 68,
            cap: 64
        })
    );
    assert_eq!(s.get("d").unwrap(), None);
    // Removing a key and overwriting with a shorter value are allowed.
    s.remove("a").unwrap();
    s.set("b", "1").unwrap();
    assert_eq!(s.get("b").unwrap().as_deref(), Some("1"));
    let file = f.dir.path().join("plugins").join(format!("{LIGHTS}.kv"));
    assert!(std::fs::metadata(&file).unwrap().len() <= 64);
    // Keys and values are checked.
    assert_eq!(s.set("Bad Key", "x"), Err(StorageError::BadKey));
    assert_eq!(s.set("k", "two\nlines"), Err(StorageError::BadValue));
    assert_eq!(s.get(&"k".repeat(65)), Err(StorageError::BadKey));
}

#[test]
fn one_plugin_cannot_read_another_plugins_keys() {
    let f = fx();
    let a = f.lights.ctx().unwrap().storage().unwrap();
    let b = f.panel.ctx().unwrap().storage().unwrap();
    a.set("device.marker", "written").unwrap();
    b.set("device.marker", "other").unwrap();
    assert_eq!(a.get("device.marker").unwrap().as_deref(), Some("written"));
    assert_eq!(b.get("device.marker").unwrap().as_deref(), Some("other"));
    assert_eq!(a.keys().unwrap(), ["device.marker"]);
    // A key cannot name a path.
    assert_eq!(b.get(&format!("../{LIGHTS}")), Err(StorageError::BadKey));
    // No `storage` in the manifest: refused and audited.
    assert!(f.none.ctx().unwrap().storage().is_err());
    assert!(
        f.host.audit().iter().any(|e| e.kind == AuditKind::Denied
            && e.plugin.as_str() == NONE
            && e.what == "storage")
    );
}

#[test]
fn storage_lasts_across_starts_ends_with_the_start_and_is_removed_with_the_plugin() {
    let f = fx();
    let s = f.lights.ctx().unwrap().storage().unwrap();
    s.set("device.marker", "written").unwrap();
    f.host.set_enabled(LIGHTS, false, true);
    // The handle of the old start reaches nothing.
    assert_eq!(s.get("device.marker"), Err(StorageError::NotRunning));
    f.host.set_enabled(LIGHTS, true, true);
    let s2 = f.lights.ctx().unwrap().storage().unwrap();
    assert_eq!(s2.get("device.marker").unwrap().as_deref(), Some("written"));
    // Not while it runs.
    assert!(f.host.remove_storage(LIGHTS).is_err());
    f.host.set_enabled(LIGHTS, false, true);
    f.host.remove_storage(LIGHTS).unwrap();
    let file = f.dir.path().join("plugins").join(format!("{LIGHTS}.kv"));
    assert!(!file.exists());
    f.host.set_enabled(LIGHTS, true, true);
    let s3 = f.lights.ctx().unwrap().storage().unwrap();
    assert_eq!(s3.keys().unwrap(), Vec::<String>::new());
    // The other plugin's file is untouched.
    let p = f.panel.ctx().unwrap().storage().unwrap();
    p.set("k", "v").unwrap();
    f.host.set_enabled(LIGHTS, false, true);
    f.host.remove_storage(LIGHTS).unwrap();
    assert_eq!(p.get("k").unwrap().as_deref(), Some("v"));
}

#[test]
fn an_unreadable_file_is_never_overwritten() {
    let f = fx();
    let dir = f.dir.path().join("plugins");
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join(format!("{PANEL}.kv"));
    std::fs::write(&file, "not ours\n").unwrap();
    let s = f.panel.ctx().unwrap().storage().unwrap();
    assert!(matches!(s.get("k"), Err(StorageError::Io(_))));
    assert!(matches!(s.set("k", "v"), Err(StorageError::Io(_))));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "not ours\n");
}

#[test]
fn a_host_without_a_storage_folder_refuses() {
    let log = Log::default();
    let p = Scripted::new(
        manifest(
            LIGHTS,
            "device",
            &[],
            false,
            "[capabilities]\nstorage = \"64B\"\n",
        ),
        &log,
    );
    p.set_switch(true);
    let mut r = Registry::new();
    r.register_builtin(p.clone());
    let _host = Host::with_clock(r.seal().unwrap(), Bus::new(), Arc::new(|| 0));
    assert!(p.ctx().unwrap().storage().is_err());
}

/// Review finding: the temp file was written with `fs::write`, which follows a link planted at
/// its name.
#[cfg(unix)]
#[test]
fn a_planted_link_at_the_temp_name_is_never_written_through() {
    let f = fx();
    let s = f.lights.ctx().unwrap().storage().unwrap();
    let dir = f.dir.path().join("plugins");
    std::fs::create_dir_all(&dir).unwrap();
    let victim = f.dir.path().join("victim.txt");
    std::fs::write(&victim, "keep").unwrap();
    std::os::unix::fs::symlink(&victim, dir.join(format!("{LIGHTS}.kv.tmp"))).unwrap();
    s.set("a", "1").unwrap();
    assert_eq!(std::fs::read_to_string(&victim).unwrap(), "keep");
    assert_eq!(s.get("a").unwrap().as_deref(), Some("1"));
}

/// A handle of a stopped start writes nothing, also when it was waiting on the lock.
#[test]
fn a_write_never_lands_after_stop_or_remove() {
    let f = fx();
    let s = f.lights.ctx().unwrap().storage().unwrap();
    s.set("a", "1").unwrap();
    f.host.set_enabled(LIGHTS, false, true);
    assert_eq!(s.set("b", "2"), Err(StorageError::NotRunning));
    f.host.remove_storage(LIGHTS).unwrap();
    assert_eq!(s.set("c", "3"), Err(StorageError::NotRunning));
    let file = f.dir.path().join("plugins").join(format!("{LIGHTS}.kv"));
    assert!(!file.exists());
}

/// The built-ins moved from `com.voidput.*` to `tools.starorg.*`: a file saved under an old id
/// is read under the new one, a file already under the new name is kept, others are untouched.
#[test]
fn storage_saved_under_the_old_built_in_prefix_moves_to_the_new_one() {
    let dir = tempfile::tempdir().unwrap();
    let plugins = dir.path().join("plugins");
    std::fs::create_dir_all(&plugins).unwrap();
    let body = |v: &str| format!("starorg-plugin-storage 1\nk={v}\n");
    std::fs::write(plugins.join("com.voidput.virpil.kv"), body("old")).unwrap();
    std::fs::write(plugins.join("com.voidput.bridge.kv"), body("old")).unwrap();
    std::fs::write(plugins.join("tools.starorg.bridge.kv"), body("new")).unwrap();
    std::fs::write(plugins.join("com.example.lights.kv"), body("other")).unwrap();
    std::fs::write(plugins.join("com.voidput.kv"), body("odd")).unwrap();

    let log = Log::default();
    let virpil = Scripted::new(
        manifest(
            "tools.starorg.virpil",
            "device",
            &[],
            false,
            "[capabilities]\nstorage = \"1KiB\"\n",
        ),
        &log,
    );
    virpil.set_switch(true);
    let mut r = Registry::new();
    r.register_builtin(virpil.clone());
    let _host = Host::with_options(
        r.seal().unwrap(),
        Bus::new(),
        HostOptions {
            clock: Some(Arc::new(|| 1_798_000_000)),
            storage_dir: Some(plugins.clone()),
            ..HostOptions::default()
        },
    );
    let read = |n: &str| std::fs::read_to_string(plugins.join(n)).ok();
    assert_eq!(read("tools.starorg.virpil.kv"), Some(body("old")));
    assert_eq!(read("com.voidput.virpil.kv"), None);
    // The new name was already there: it wins, the old file stays as it was.
    assert_eq!(read("tools.starorg.bridge.kv"), Some(body("new")));
    assert_eq!(read("com.voidput.bridge.kv"), Some(body("old")));
    assert_eq!(read("com.example.lights.kv"), Some(body("other")));
    assert_eq!(read("com.voidput.kv"), Some(body("odd")));
}
