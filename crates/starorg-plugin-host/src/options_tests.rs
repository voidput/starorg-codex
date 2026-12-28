//! Options: a plugin's extra switches, kept by the app's store, read by the plugin and the app.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use starorg_signals::Bus;

use crate::testing::{Log, Scripted, manifest};
use crate::{Host, HostOptions, OptionStore, Registry};

const ID: &str = "com.example.tools";

#[derive(Default)]
struct Mem(
    Mutex<BTreeMap<(String, String), bool>>,
    Mutex<BTreeMap<(String, String), String>>,
);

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
    fn get_choice(&self, plugin: &str, key: &str) -> Option<String> {
        self.1
            .lock()
            .unwrap()
            .get(&(plugin.into(), key.into()))
            .cloned()
    }
    fn set_choice(&self, plugin: &str, key: &str, value: &str) -> Result<(), String> {
        self.1
            .lock()
            .unwrap()
            .insert((plugin.into(), key.into()), value.into());
        Ok(())
    }
}

const SETTINGS: &str = "[settings.exports]\ntype = \"bool\"\nlabel = \"Exports\"\nhelp = \"Big ones.\"\ndefault = false\n\
                        [settings.sounds]\ntype = \"bool\"\nlabel = \"Sounds\"\ndefault = true\n\
                        [settings.level]\ntype = \"int\"\nlabel = \"Level\"\ndefault = 2\n\
                        [settings.near]\ntype = \"enum\"\nlabel = \"Near\"\noptions = [\"Off\", \"1 km\", \"2 km\"]\ndefault = \"2 km\"\n";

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
    // In key order; the int field is not an option, the enum field is a choice.
    assert_eq!(
        keys,
        [("exports", false), ("near", false), ("sounds", true)]
    );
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

#[test]
fn a_choice_reads_its_default_until_picked_and_takes_only_its_own_values() {
    let store = Arc::new(Mem::default());
    let (h, p) = host(Some(store.clone()));
    let row = h.list().plugins.into_iter().find(|x| x.id == ID).unwrap();
    let near = row.options.iter().find(|o| o.key == "near").unwrap();
    assert_eq!(near.choices, ["Off", "1 km", "2 km"]);
    assert_eq!(near.value.as_deref(), Some("2 km"), "the default");
    assert!(
        row.options
            .iter()
            .filter(|o| o.key != "near")
            .all(|o| o.choices.is_empty() && o.value.is_none())
    );
    assert_eq!(h.choice(ID, "near").as_deref(), Some("2 km"));
    assert_eq!(h.choice(ID, "exports"), None);
    let ctx = p.ctx().unwrap();
    assert_eq!(ctx.choice("near").as_deref(), Some("2 km"));

    let list = h.set_choice(ID, "near", "Off").unwrap();
    let row = list.plugins.iter().find(|x| x.id == ID).unwrap();
    assert!(
        row.options
            .iter()
            .any(|o| o.key == "near" && o.value.as_deref() == Some("Off"))
    );
    assert_eq!(ctx.choice("near").as_deref(), Some("Off"), "read live");
    assert!(h.set_choice(ID, "near", "3 km").is_err());
    assert!(h.set_choice(ID, "exports", "Off").is_err());
    assert!(h.set_option(ID, "near", true).is_err());
    // A saved value the manifest no longer lists reads as the default.
    store.set_choice(ID, "near", "9 km").unwrap();
    assert_eq!(h.choice(ID, "near").as_deref(), Some("2 km"));
    let (h, _) = host(None);
    assert!(h.set_choice(ID, "near", "Off").is_err());
    assert_eq!(h.choice(ID, "near").as_deref(), Some("2 km"));
}
