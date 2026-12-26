//! Options: a plugin's extra switches, kept by the app's store, read by the plugin and the app.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use starorg_signals::Bus;

use crate::testing::{Log, Scripted, manifest};
use crate::{Host, HostOptions, OptionStore, Registry};

const ID: &str = "com.example.tools";

#[derive(Default)]
struct Mem(Mutex<BTreeMap<(String, String), bool>>);

impl OptionStore for Mem {
    fn get(&self, plugin: &str, key: &str) -> Option<bool> {
        self.0
            .lock()
            .unwrap()
            .get(&(plugin.into(), key.into()))
            .copied()
    }
    fn set(&self, plugin: &str, key: &str, on: bool) -> Result<(), String> {
        self.0
            .lock()
            .unwrap()
            .insert((plugin.into(), key.into()), on);
        Ok(())
    }
}

const SETTINGS: &str = "[settings.exports]\ntype = \"bool\"\nlabel = \"Exports\"\nhelp = \"Big ones.\"\ndefault = false\n\
                        [settings.sounds]\ntype = \"bool\"\nlabel = \"Sounds\"\ndefault = true\n\
                        [settings.level]\ntype = \"int\"\nlabel = \"Level\"\ndefault = 2\n";

fn host(store: Option<Arc<Mem>>) -> (Host, Arc<Scripted>) {
    let log = Log::default();
    let p = Scripted::new(manifest(ID, "sink", &[], false, SETTINGS), &log);
    p.set_switch(true);
    let mut r = Registry::new();
    r.register_builtin(p.clone());
    let h = Host::with_options(
        r.seal().unwrap(),
        Bus::new(),
        HostOptions {
            clock: Some(Arc::new(|| 1_798_000_000)),
            options: store.map(|s| s as Arc<dyn OptionStore>),
            ..HostOptions::default()
        },
    );
    (h, p)
}

#[test]
fn options_are_the_bool_settings_with_their_defaults_until_set() {
    let store = Arc::new(Mem::default());
    let (h, p) = host(Some(store.clone()));
    let row = h.list().plugins.into_iter().find(|x| x.id == ID).unwrap();
    let keys: Vec<(&str, bool)> = row.options.iter().map(|o| (o.key.as_str(), o.on)).collect();
    // In key order; the int field is not an option.
    assert_eq!(keys, [("exports", false), ("sounds", true)]);
    assert_eq!(row.options[0].help.as_deref(), Some("Big ones."));
    assert_eq!(h.option(ID, "exports"), Some(false));
    assert_eq!(h.option(ID, "level"), None);

    let list = h.set_option(ID, "exports", true).unwrap();
    let row = list.plugins.iter().find(|x| x.id == ID).unwrap();
    assert!(row.options.iter().any(|o| o.key == "exports" && o.on));
    assert_eq!(store.get(ID, "exports"), Some(true));
    assert_eq!(h.option(ID, "exports"), Some(true));
    // The plugin reads the same value through its context; an unknown key is off.
    let ctx = p.ctx().unwrap();
    assert!(ctx.option("exports"));
    assert!(ctx.option("sounds"));
    assert!(!ctx.option("level"));
    assert!(!ctx.option("nope"));
    // Changing an option keeps the plugin as it was.
    assert!(row.enabled);
}

#[test]
fn unknown_keys_and_a_host_without_a_store_are_refused() {
    let (h, _) = host(Some(Arc::new(Mem::default())));
    assert!(h.set_option(ID, "level", true).is_err());
    assert!(h.set_option(ID, "nope", true).is_err());
    assert!(h.set_option("com.example.other", "exports", true).is_err());
    let (h, _) = host(None);
    assert!(h.set_option(ID, "exports", true).is_err());
    assert_eq!(h.option(ID, "sounds"), Some(true));
}
