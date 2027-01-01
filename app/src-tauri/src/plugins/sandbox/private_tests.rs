//! Private plugins in the app (spec 22.15): keys, two rows and Developer tools, over the real
//! store, the real engine and a made-up keyring. Every key is made while the test runs.

use std::collections::BTreeMap;
use std::sync::Condvar;
use std::sync::atomic::AtomicBool;

use starorg_plugin_host::OptionStore;
use starorg_plugin_host::installed::time_text;
use starorg_plugin_host::private::PRIVATE_SLOTS;
use starorg_plugin_host::testkeys::TestKey;
use starorg_telemetry::gamelog::GameLog;

use super::super::super::plugin::SlotPlugin;
use super::super::super::private::{PRIVATE_ROWS, SystemSafe};
use super::super::super::services::secrets::Vault;
use super::super::super::services::signin::SignInParts;
use super::super::super::{PrivateRows, register_with};
use super::*;
use crate::contract::open::OpenScreen;
use crate::contract::plugin_links::*;
use crate::contract::types::CmdResult;
use crate::pluginlink::{LinkDesk, parse};
use crate::tokens::{Keyring, Slot};
use serde_json::json;

const OWN_ID: &str = "org.example.markerplugin";
const LABEL: &str = "marker label";
const HOST: &str = "api.marker.example.org";

/// `None`: no entry. `broken`: a system without a keyring.
#[derive(Default)]
struct MemKeyring {
    /// Behind the list of keys.
    entry: Mutex<Option<String>>,
    /// The sign-ins of the plugins.
    secrets: Mutex<BTreeMap<u128, Option<String>>>,
    broken: AtomicBool,
    /// It is locked and shows a prompt when the list of keys is asked for.
    prompt: Mutex<bool>,
    closed: Condvar,
}

/// Keeps every switch, except "sharing" while it refuses.
#[derive(Default)]
struct Switches {
    kept: MemOptions,
    refuses: AtomicBool,
    /// No switch of a package can be written.
    stuck: AtomicBool,
}

impl OptionStore for Switches {
    fn get(&self, plugin: &str, key: &str) -> Option<bool> {
        self.kept.get(plugin, key)
    }
    fn set(&self, plugin: &str, key: &str, on: bool) -> Result<(), String> {
        if key == "sharing" && self.refuses.load(Ordering::SeqCst) {
            return Err("made up".into());
        }
        if !["sharing", "enabled"].contains(&key) && self.stuck.load(Ordering::SeqCst) {
            return Err("made up".into());
        }
        self.kept.set(plugin, key, on)
    }
    fn keys(&self, plugin: &str) -> Vec<String> {
        self.kept.keys(plugin)
    }
}

impl MemKeyring {
    fn set_prompt(&self, on: bool) {
        *self.prompt.lock().unwrap() = on;
        self.closed.notify_all();
    }

    fn at<T>(
        &self,
        slot: Slot,
        f: impl FnOnce(&mut Option<String>) -> T,
    ) -> Result<T, keyring::Error> {
        if self.broken.load(Ordering::SeqCst) {
            return Err(keyring::Error::NoStorageAccess("made up".into()));
        }
        match slot {
            Slot::PrivatePluginKeys => Ok(f(&mut self.entry.lock().unwrap())),
            Slot::PluginSecret(id) => Ok(f(self.secrets.lock().unwrap().entry(id).or_default())),
            other => panic!("{other:?}"),
        }
    }

    /// The sign-ins that are there.
    fn secrets(&self) -> usize {
        self.secrets.lock().unwrap().values().flatten().count()
    }
}

impl Keyring for MemKeyring {
    fn get(&self, slot: Slot) -> Result<String, keyring::Error> {
        if matches!(slot, Slot::PrivatePluginKeys) {
            let prompt = self.prompt.lock().unwrap();
            drop(self.closed.wait_while(prompt, |open| *open).unwrap());
        }
        self.at(slot, |e| e.clone())?.ok_or(keyring::Error::NoEntry)
    }
    fn set(&self, slot: Slot, secret: &str) -> Result<(), keyring::Error> {
        self.at(slot, |e| *e = Some(secret.into()))
    }
    fn delete(&self, slot: Slot) -> Result<(), keyring::Error> {
        self.at(slot, |e| *e = None)
    }
    fn absent(&self, _: &keyring::Error) -> bool {
        true
    }
}

/// The app's two rows. Without the need of Live telemetry, which is not in this registry.
fn rows() -> &'static [SlotDef] {
    let without = |s: &SlotDef| {
        let needs = "requires = [\"tools.starorg.telemetry\"]";
        let stub = s.stub.replace(needs, "");
        assert_ne!(stub, s.stub);
        SlotDef {
            id: s.id,
            stub: stub.leak(),
            source: None,
            keys: &[],
            memory: s.memory,
            wasm: s.wasm,
            sent_per_day: s.sent_per_day,
        }
    };
    PRIVATE_ROWS.iter().map(without).collect::<Vec<_>>().leak()
}

struct Own {
    a: App,
    dir: tempfile::TempDir,
    developer: Arc<AtomicBool>,
    keyring: Arc<MemKeyring>,
    /// Every address the browser was given.
    opened: Arc<Mutex<Vec<String>>>,
    options: Arc<Switches>,
    plugins: Vec<Arc<SlotPlugin>>,
    key: TestKey,
}

fn own() -> Own {
    let dir = tempfile::tempdir().unwrap();
    own_over(
        TEST_SLOTS,
        dir,
        Arc::default(),
        Arc::default(),
        TestKey::new(),
    )
}

/// As the app is now: no slot for the official list's plugins.
fn own_alone() -> Own {
    let dir = tempfile::tempdir().unwrap();
    own_over(&[], dir, Arc::default(), Arc::default(), TestKey::new())
}

/// The app started over these files, keyring and switches.
fn own_over(
    listed: &'static [SlotDef],
    dir: tempfile::TempDir,
    keyring: Arc<MemKeyring>,
    options: Arc<Switches>,
    key: TestKey,
) -> Own {
    // Private plugins do not ask about it (spec 22.15).
    let developer = Arc::new(AtomicBool::new(false));
    let opened: Arc<Mutex<Vec<String>>> = Arc::default();
    let mut r = app_registry();
    let link = BackendLink::default();
    let private = PrivateRows {
        slots: rows(),
        safe: Arc::new(SystemSafe::with(keyring.clone())),
        sign_in: SignInParts {
            keyring: keyring.clone(),
            browser: {
                let opened = opened.clone();
                Arc::new(move |url| {
                    opened.lock().unwrap().push(url.into());
                    Ok(())
                })
            },
        },
    };
    let on = developer.clone();
    let slots = register_with(
        &mut r,
        listed,
        Some(private),
        Some(dir.path().to_path_buf()),
        Some(options.clone()),
        &link,
        Arc::new(move || on.load(Ordering::SeqCst)),
    );
    Own {
        plugins: slots.plugins.clone(),
        a: over(r, slots, link, options.clone()),
        dir,
        developer,
        keyring,
        opened,
        options,
        key,
    }
}

impl Own {
    /// The app ends and is started again.
    fn restart(self) -> Own {
        self.a.rt.shutdown();
        own_over(TEST_SLOTS, self.dir, self.keyring, self.options, self.key)
    }

    /// What the windows are told of the first private plugin, without asking.
    fn told(&self) -> Arc<Mutex<Vec<PluginPackage>>> {
        let told: Arc<Mutex<Vec<PluginPackage>>> = Arc::default();
        let (store, out) = (self.a.store.clone(), told.clone());
        self.a.rt.host().set_sink(Arc::new(move |_| {
            let package = store.package(PRIVATE_SLOTS[0]).unwrap();
            out.lock().unwrap().push(package);
        }));
        told
    }

    fn developer(&self, on: bool) {
        self.developer.store(on, Ordering::SeqCst);
        self.a.rt.host().refresh();
    }

    fn bundle(&self, own: &str, version: &str, caps: &str, start: &str) -> Vec<u8> {
        self.with_code(own, version, caps, &guest("", start, "", "(i64.const 0)"))
    }

    /// It asks for nothing, and brings its maker's key.
    fn with_key(&self, own: &str, version: &str, start: &str) -> Vec<u8> {
        let wasm = guest("", start, "", "(i64.const 0)");
        self.packed(own, version, "", &wasm, Some(&self.key.wrapped_pub()))
    }

    fn with_code(&self, own: &str, version: &str, caps: &str, wasm: &[u8]) -> Vec<u8> {
        self.packed(own, version, caps, wasm, None)
    }

    fn packed(
        &self,
        own: &str,
        version: &str,
        caps: &str,
        wasm: &[u8],
        key: Option<&str>,
    ) -> Vec<u8> {
        self.named("Marker name", own, version, caps, wasm, key)
    }

    /// With another name in the manifest; it asks for nothing.
    fn called(&self, name: &str, own: &str, version: &str) -> Vec<u8> {
        let wasm = guest("", WAITING, "", "(i64.const 0)");
        self.named(name, own, version, "", &wasm, None)
    }

    fn named(
        &self,
        name: &str,
        own: &str,
        version: &str,
        caps: &str,
        wasm: &[u8],
        key: Option<&str>,
    ) -> Vec<u8> {
        let manifest = format!(
            "[plugin]\nid = \"{own}\"\nname = \"{name}\"\ndescription = \"Marker text\"\n\
             version = \"{version}\"\napi = \"1\"\nkind = [\"sink\"]\n[capabilities]\n{caps}\n"
        );
        let members: [(&str, &[u8]); 4] = [
            ("plugin.toml", manifest.as_bytes()),
            ("plugin.wasm", wasm),
            ("LICENSE", b"Made up\n"),
            ("THIRD_PARTY_NOTICES.md", b"None.\n"),
        ];
        match key {
            Some(key) => self.key.bundle_with(version, &members, key),
            None => self.key.bundle(version, &members),
        }
    }

    fn review(&self, bundle: &[u8]) -> crate::contract::types::CmdResult<PluginReview> {
        let path = self.dir.path().join("picked.starorg");
        std::fs::write(&path, bundle).unwrap();
        self.a.desk.0.lock().unwrap().pick = Some(path);
        self.a.plugin_review_file().map(Option::unwrap)
    }

    fn add_key(&self) -> crate::contract::types::CmdResult<PluginList> {
        self.a.private_key_add(PrivateKeyAddRequest {
            key: self.key.line(),
            label: LABEL.into(),
        })
    }

    fn install(&self, bundle: &[u8]) -> PluginReview {
        let review = self.review(bundle).unwrap();
        self.a.answer(&[true, true]);
        let log = (!review.levels.is_empty()).then_some(PluginLogPick::Redacted);
        let ticket = review.ticket;
        let request = PluginInstallRequest { ticket, log };
        self.a.plugin_install(request).unwrap();
        review
    }

    fn row(&self, n: usize) -> Option<PluginInfo> {
        let rows = self.a.plugins_list().unwrap().plugins;
        rows.into_iter().find(|p| p.id == PRIVATE_SLOTS[n])
    }

    fn package(&self, n: usize) -> PluginPackage {
        self.row(n).unwrap().package.unwrap()
    }

    fn switch(&self, n: usize, on: bool) {
        self.a.rt.host().set_enabled(PRIVATE_SLOTS[n], on, true);
    }

    fn says(&self, n: usize, what: Option<&str>) {
        until(&format!("{n} says {what:?}"), || {
            self.row(n).is_some_and(|r| r.activity.as_deref() == what)
        });
    }

    fn kv(&self, n: usize) -> PathBuf {
        let name = format!("{}.kv", PRIVATE_SLOTS[n]);
        self.dir.path().join("plugins").join(name)
    }
}

const WAITING: &str = r#"[{"t":"status","state":"waiting"}]"#;
const LOUD: &str = "net = [\"api.marker.example.org\"]\nlog = \"redacted\"";

/// From the file dialog to a running plugin: nothing goes without the key and a yes in the
/// system's own dialog.
#[test]
fn private_install_needs_key_and_dialog() {
    let o = own();
    let bundle = o.bundle(OWN_ID, "1.0.0", LOUD, WAITING);
    assert_eq!(code(o.review(&bundle)), ErrorCode::Invalid);
    o.a.answer(&[false]);
    assert_eq!(code(o.add_key()), ErrorCode::Cancelled);
    assert_eq!(o.a.private_keys().unwrap().keys, []);
    o.a.answer(&[true]);
    o.add_key().unwrap();
    let keys = o.a.private_keys().unwrap();
    assert_eq!(
        (keys.state, keys.keys[0].label.as_str()),
        (PrivateKeysState::Ok, LABEL)
    );

    let review = o.review(&bundle).unwrap();
    assert_eq!(
        (review.standing.as_str(), review.origin),
        ("private", PluginPackageOrigin::Private)
    );
    assert_eq!(
        (review.id.as_str(), review.name.as_str()),
        (PRIVATE_SLOTS[0], "Marker name")
    );
    assert!(review.standing_text.contains(LABEL));
    let private = review.private.as_ref().unwrap();
    assert_eq!(
        (private.own_id.as_str(), private.same_version),
        (OWN_ID, false)
    );
    // Not the package's own text.
    assert!(!json!(review).to_string().contains("Marker text"));
    let picks: Vec<_> = review.levels.iter().map(|l| l.pick).collect();
    let (off, events) = (PluginLogPick::Off, PluginLogPick::Events);
    assert_eq!(picks, [off, events, PluginLogPick::Redacted]);
    let request = |ticket, log| PluginInstallRequest { ticket, log };
    // What is not offered cannot be asked for either.
    let raw =
        o.a.plugin_install(request(review.ticket, Some(PluginLogPick::Raw)));
    assert!(raw.is_err());
    // The first dialog of the two has a yes, the second does not.
    let review = o.review(&bundle).unwrap();
    o.a.answer(&[true]);
    let no =
        o.a.plugin_install(request(review.ticket, Some(PluginLogPick::Redacted)));
    assert_eq!(code(no), ErrorCode::Cancelled);
    assert_eq!(o.package(0).state, "not_installed");
    o.install(&bundle);
    let package = o.package(0);
    assert_eq!(package.state, "ready");
    let installed = package.installed.unwrap();
    assert_eq!(
        (installed.origin, installed.listed),
        (PluginPackageOrigin::Private, false)
    );
    let plugins = o.a.private_keys().unwrap().plugins;
    assert_eq!(
        (plugins[0].slot.as_str(), plugins[0].installed),
        (PRIVATE_SLOTS[0], true)
    );
    // Off until the user turns it on.
    assert!(!o.row(0).unwrap().enabled);
    // Nobody was asked about it, now or at a look.
    o.a.store.look(true);
    o.switch(0, true);
    assert_eq!(o.a.online.0.load(Ordering::SeqCst), 0);
    assert!(
        o.a.plugin_review_index(PluginIdRequest {
            id: PRIVATE_SLOTS[0].into()
        })
        .is_err()
    );
    o.a.rt.shutdown();
}

/// Developer tools has no say in private plugins: everything here is with it off, and turning it
/// on or off changes nothing.
#[test]
fn private_plugins_do_not_need_developer_tools() {
    let o = own();
    assert!(o.row(0).is_some() && o.row(1).is_some());
    // Without a list nobody asks the keyring.
    assert_eq!(o.a.private_keys().unwrap().keys, []);
    assert_eq!(*o.keyring.entry.lock().unwrap(), None);
    o.a.answer(&[true]);
    o.add_key().unwrap();
    o.install(&o.bundle(OWN_ID, "1.0.0", "", WAITING));
    o.switch(0, true);
    o.says(0, Some("Waiting"));
    let asked = o.a.asked();
    for on in [true, false] {
        o.developer(on);
        assert_eq!(o.package(0).state, "ready");
        o.says(0, Some("Waiting"));
        assert_eq!(o.row(0).unwrap().state, PluginStateInfo::Running);
    }
    assert_eq!(o.a.asked(), asked);
    o.a.rt.shutdown();
}

/// A file that brings its maker's key: one press, one yes, and it runs.
#[test]
fn a_file_with_its_makers_key_installs_after_one_yes() {
    let o = own();
    let bundle = o.with_key(OWN_ID, "1.0.0", WAITING);
    let review = o.review(&bundle).unwrap();
    let new_maker = review.private.unwrap().new_maker.unwrap();
    o.a.answer(&[false]);
    let request = |ticket| PluginInstallRequest { ticket, log: None };
    let no = o.a.plugin_install(request(review.ticket));
    assert_eq!(code(no), ErrorCode::Cancelled);
    assert_eq!(o.a.private_keys().unwrap().keys, []);
    assert!(!o.dir.path().join("plugins/private.toml").exists());

    let review = o.review(&bundle).unwrap();
    o.a.answer(&[true]);
    let asked = o.a.asked();
    o.a.plugin_install(request(review.ticket)).unwrap();
    assert_eq!(o.a.asked(), asked + 1);
    let keys = o.a.private_keys().unwrap();
    assert_eq!(keys.keys.len(), 1);
    assert_eq!(keys.keys[0].label, OWN_ID);
    // 16 groups of four digits.
    assert_eq!(new_maker.split(' ').count(), 16);
    assert_eq!(o.package(0).state, "ready");
    o.switch(0, true);
    o.says(0, Some("Waiting"));
    // The next version has nothing new about its maker.
    let next = o.review(&o.with_key(OWN_ID, "1.1.0", WAITING)).unwrap();
    assert_eq!(next.private.unwrap().new_maker, None);
    o.a.rt.shutdown();
}

#[test]
fn removing_a_key_uninstalls_what_it_signed() {
    let o = own();
    o.a.answer(&[true]);
    o.add_key().unwrap();
    o.install(&o.bundle(OWN_ID, "1.0.0", "", WAITING));
    o.switch(0, true);
    o.a.rt
        .host()
        .set_option(PRIVATE_SLOTS[0], "sharing", true)
        .unwrap();
    o.says(0, Some("Waiting"));
    let key_id = o.a.private_keys().unwrap().keys[0].key_id.clone();
    let saved = PluginSavedAnswer::Delete;
    let remove = PrivateKeyRemoveRequest { key_id, saved };
    o.a.answer(&[]);
    assert_eq!(
        code(o.a.private_key_remove(remove.clone())),
        ErrorCode::Cancelled
    );
    assert_eq!(o.package(0).state, "ready");
    o.a.answer(&[true]);
    o.a.private_key_remove(remove.clone()).unwrap();
    assert_eq!(o.package(0).state, "not_installed");
    let row = o.row(0).unwrap();
    assert_eq!((row.enabled, row.state), (false, PluginStateInfo::Off));
    assert_eq!(o.options.get(PRIVATE_SLOTS[0], "sharing"), Some(false));
    assert_eq!(code(o.a.private_key_remove(remove)), ErrorCode::Invalid);
    o.a.rt.shutdown();
}

/// Without a keyring there is no private plugin, and no file takes its place.
#[test]
fn without_a_keyring_nothing_is_added_and_nothing_runs() {
    let o = own();
    o.keyring.broken.store(true, Ordering::SeqCst);
    o.a.answer(&[true]);
    assert!(o.add_key().is_err());
    let keys = o.a.private_keys().unwrap();
    assert_eq!(keys.state, PrivateKeysState::NoKeyring);
    assert!(!keys.text.is_empty());
    assert!(!o.dir.path().join("plugins/private.toml").exists());

    // Not a list that somebody else wrote either.
    o.keyring.broken.store(false, Ordering::SeqCst);
    o.a.answer(&[true]);
    o.add_key().unwrap();
    o.install(&o.bundle(OWN_ID, "1.0.0", "", WAITING));
    let path = o.dir.path().join("plugins/private.toml");
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, text.replace(LABEL, "other label")).unwrap();
    assert_eq!(o.package(0).state, "private_keys_unreadable");
    assert_eq!(
        o.a.private_keys().unwrap().state,
        PrivateKeysState::Unreadable
    );
    let saved = PluginSavedAnswer::Keep;
    o.a.answer(&[true]);
    o.a.private_keys_start_anew(PrivateKeysAnewRequest { saved })
        .unwrap();
    assert_eq!(o.a.private_keys().unwrap().keys, []);
    assert_eq!(o.package(0).state, "not_installed");
    o.a.rt.shutdown();
}

/// A locked keyring waits for the user's password for as long as it takes: every other plugin
/// starts meanwhile, and this one when the keyring is open.
#[test]
fn a_keyring_that_waits_for_the_user_holds_up_no_other_plugin() {
    let o = own();
    o.a.answer(&[true]);
    o.add_key().unwrap();
    o.install(&o.bundle(OWN_ID, "1.0.0", "", WAITING));
    o.switch(0, true);
    o.says(0, Some("Waiting"));
    o.keyring.set_prompt(true);
    let o = o.restart();
    // One thread starts and stops every plugin of the app. It goes on with the others.
    let told = o.told();
    let host = o.a.rt.host();
    host.set_option(PRIVATE_SLOTS[1], "sharing", true).unwrap();
    until("the host works", || !told.lock().unwrap().is_empty());
    let began = Instant::now();
    for _ in 0..20 {
        assert_eq!(o.package(0).state, "needs_keyring");
    }
    o.a.store.look(false);
    assert!(began.elapsed() < Duration::from_secs(2));
    assert_eq!(
        o.a.private_keys().unwrap().state,
        PrivateKeysState::NoKeyring
    );
    o.keyring.set_prompt(false);
    // Nobody presses anything, and the window is told.
    until("it runs", || {
        let told = told.lock().unwrap();
        told.last().is_some_and(|p| p.state == "ready")
    });
    o.says(0, Some("Waiting"));
    o.a.rt.shutdown();
}

/// A keyring that said no is asked again by the user's "Try again" and by nothing else, and what
/// waited for it goes on then.
#[test]
fn try_again_asks_the_keyring_and_starts_what_waits() {
    let o = own();
    o.a.answer(&[true]);
    o.add_key().unwrap();
    o.install(&o.bundle(OWN_ID, "1.0.0", "", WAITING));
    o.switch(0, true);
    o.keyring.broken.store(true, Ordering::SeqCst);
    let o = o.restart();
    assert_eq!(o.package(0).state, "needs_keyring");
    o.keyring.broken.store(false, Ordering::SeqCst);
    o.a.store.look(false);
    assert_eq!(
        o.a.private_keys().unwrap().state,
        PrivateKeysState::NoKeyring
    );
    assert_eq!(o.package(0).state, "needs_keyring");
    let list = o.a.private_keys_retry().unwrap();
    let row = list.plugins.iter().find(|p| p.id == PRIVATE_SLOTS[0]);
    assert_eq!(row.unwrap().package.as_ref().unwrap().state, "ready");
    assert_eq!(o.a.private_keys().unwrap().keys.len(), 1);
    o.says(0, Some("Waiting"));
    o.a.rt.shutdown();
}

/// The section is there from the start, so that a file can be picked; with nothing installed no
/// row is.
#[test]
fn the_section_shows_before_anything_is_installed() {
    let o = own_alone();
    let l = o.a.plugins_list().unwrap();
    assert!(l.packages.is_some_and(|p| p.from_file));
    assert!(o.package(0).installed.is_none());
    o.a.rt.shutdown();
}

/// Nothing can repair the stop list in an app without a slot for the official list's plugins, so
/// a damaged one is no reason to stop, and no repair is offered.
#[test]
fn without_listed_slots_the_stop_list_is_not_read() {
    let o = own_alone();
    o.a.answer(&[true]);
    o.add_key().unwrap();
    let state = o.dir.path().join("plugins/index-state.json");
    std::fs::write(state, "damaged").unwrap();
    o.install(&o.bundle(OWN_ID, "1.0.0", "", WAITING));
    o.switch(0, true);
    o.says(0, Some("Waiting"));
    let info = o.a.plugins_list().unwrap().packages.unwrap();
    assert!(!info.stop_list_damaged);
    o.a.rt.shutdown();
}

/// The row of what a private plugin needs names it only while something is installed there.
#[test]
fn an_empty_slot_uses_nothing() {
    let o = own();
    o.a.answer(&[true]);
    o.add_key().unwrap();
    let users = || {
        let mut l = o.a.rt.host().list();
        let slots = l
            .plugins
            .iter()
            .filter(|p| PRIVATE_SLOTS.contains(&p.id.as_str()));
        let refs: Vec<_> = slots
            .map(|p| starorg_plugin_api::PluginRef {
                id: PluginId::parse(&p.id).unwrap(),
                name: p.name.clone(),
            })
            .collect();
        assert_eq!(refs.len(), 2);
        // As Live telemetry's, which is not in this registry.
        let first = l.plugins.iter_mut();
        let mut first = first.filter(|p| !PRIVATE_SLOTS.contains(&p.id.as_str()));
        first.next().unwrap().used_by = refs;
        let served = o.a.plugin_list(&l).plugins;
        let users = served.iter().flat_map(|p| &p.used_by);
        users.map(|r| r.id.clone()).collect::<Vec<_>>()
    };
    assert!(users().is_empty());
    o.install(&o.bundle(OWN_ID, "1.0.0", "", WAITING));
    assert_eq!(users(), [PRIVATE_SLOTS[0]]);
    o.a.rt.shutdown();
}

/// One step of a removal fails: the others are done all the same, and all is said.
#[test]
fn a_removal_does_every_step() {
    let o = own();
    o.a.answer(&[true]);
    o.add_key().unwrap();
    o.install(&o.bundle(OWN_ID, "1.0.0", SIGNS_IN, WAITING));
    o.signed_in(0);
    o.switch(0, true);
    let host = o.a.rt.host();
    host.set_option(PRIVATE_SLOTS[0], "sharing", true).unwrap();
    o.options.refuses.store(true, Ordering::SeqCst);
    o.keyring.broken.store(true, Ordering::SeqCst);
    let saved = PluginSavedAnswer::Delete;
    let id = PRIVATE_SLOTS[0].into();
    let gone = o.a.plugin_uninstall(PluginUninstallRequest { id, saved });
    let e = gone.unwrap_err().message;
    let (sign_in, options) = (e.find("password store"), e.find("options are kept"));
    assert!(sign_in.is_some() && sign_in < options, "{e}");
    let row = o.row(0).unwrap();
    assert!(!row.enabled && row.package.unwrap().installed.is_none());
    o.a.rt.shutdown();
}

/// The first saved bytes and the end of a sign-in change nothing in the host's own row. The
/// window hears of them all the same.
#[test]
fn the_window_is_told_what_only_the_page_shows() {
    let o = own();
    o.a.answer(&[true]);
    o.add_key().unwrap();
    let open = r#"{"t":"sign_in_open","challenge":"E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"}"#;
    let wasm = guest("", &keeps("x"), &format!("[{open}]"), "(call $answer)");
    o.install(&o.with_code(OWN_ID, "1.0.0", SIGNS_IN, &wasm));
    let told = o.told();
    let heard = |what: &str, of: &dyn Fn(&PluginPackage) -> bool| {
        until(what, || told.lock().unwrap().iter().any(of));
    };
    o.switch(0, true);
    heard("it saved something", &|p| {
        p.installed.as_ref().is_some_and(|i| i.saved_bytes > 0)
    });
    o.a.plugin_sign_in(Own::id(0)).unwrap();
    assert_eq!(o.package(0).sign_in_phase, PluginSignInPhase::Waiting);
    until("the browser opens", || o.opened.lock().unwrap().len() == 1);
    let url = tauri::Url::parse(&o.opened.lock().unwrap()[0]).unwrap();
    let q: BTreeMap<String, String> = url.query_pairs().into_owned().collect();
    let mut s = std::net::TcpStream::connect(format!("127.0.0.1:{}", q["port"])).unwrap();
    let path = starorg_plugin_api::manifest::DEFAULT_CALLBACK;
    let state = &q["state"];
    write!(s, "GET {path}?error=denied&state={state} HTTP/1.1\r\n\r\n").unwrap();
    heard("it was refused", &|p| {
        p.sign_in_phase == PluginSignInPhase::Refused
    });
    o.a.rt.shutdown();
}

/// Stores what it is started with a name for.
fn keeps(value: &str) -> String {
    format!(
        r#"[{{"t":"store_set","key":"k","value":"{value}"}},{{"t":"status","state":"waiting"}}]"#
    )
}

#[test]
fn two_private_plugins_share_nothing() {
    let o = own();
    o.a.answer(&[true]);
    o.add_key().unwrap();
    let storage = "storage = \"64KiB\"";
    for (n, own_id) in ["org.example.one", "org.example.two"]
        .into_iter()
        .enumerate()
    {
        let start = keeps(&format!("saved-by-{n}"));
        let review = o.install(&o.bundle(own_id, "1.0.0", storage, &start));
        assert_eq!(review.id, PRIVATE_SLOTS[n]);
    }
    o.switch(0, true);
    o.says(0, Some("Waiting"));
    assert!(!o.row(1).unwrap().enabled);
    o.a.rt
        .host()
        .set_option(PRIVATE_SLOTS[0], "sharing", true)
        .unwrap();
    assert!(!o.row(1).unwrap().options[0].on);
    o.switch(1, true);
    o.says(1, Some("Waiting"));
    for n in 0..2 {
        until("it is saved", || o.kv(n).exists());
        let text = std::fs::read_to_string(o.kv(n)).unwrap();
        assert!(text.contains(&format!("saved-by-{n}")));
        assert!(!text.contains(&format!("saved-by-{}", 1 - n)));
    }
    // One of them goes; the other neither stops nor loses a thing.
    let gone = PluginUninstallRequest {
        id: PRIVATE_SLOTS[0].into(),
        saved: PluginSavedAnswer::Delete,
    };
    o.a.plugin_uninstall(gone).unwrap();
    assert!(!o.kv(0).exists() && o.kv(1).exists());
    assert_eq!(o.row(1).unwrap().state, PluginStateInfo::Running);
    o.a.rt.shutdown();
}

#[test]
fn a_freed_slot_hands_nothing_to_the_next_plugin() {
    let o = own();
    o.a.answer(&[true]);
    o.add_key().unwrap();
    let storage = "storage = \"64KiB\"";
    o.install(&o.bundle("org.example.one", "3.0.0", storage, &keeps("saved-by-one")));
    o.switch(0, true);
    o.says(0, Some("Waiting"));
    until("it is saved", || o.kv(0).exists());
    o.a.rt
        .host()
        .set_option(PRIVATE_SLOTS[0], "sharing", true)
        .unwrap();
    let gone = PluginUninstallRequest {
        id: PRIVATE_SLOTS[0].into(),
        saved: PluginSavedAnswer::Delete,
    };
    o.a.plugin_uninstall(gone).unwrap();
    let review = o.install(&o.bundle("org.example.two", "1.0.0", "", WAITING));
    assert_eq!(
        (review.id.as_str(), review.previous),
        (PRIVATE_SLOTS[0], None)
    );
    let row = o.row(0).unwrap();
    assert!(!row.enabled && !row.options[0].on);
    assert!(!o.kv(0).exists());
    let installed = row.package.unwrap().installed.unwrap();
    assert_eq!((installed.grants.len(), installed.saved_bytes), (0, 0));
    o.a.rt.shutdown();
}

/// The id inside a private package, the user's name for the key and the host it sends to are for
/// the review and the plugin's page alone. Its name is for the windows' lists too, and in nothing
/// that is logged, counted, reported or kept. What serves other programs has no way to them:
/// `nothing_that_sends_names_the_plugin_values` in `contract/tests_plugins.rs`.
#[test]
fn private_id_is_in_no_output() {
    let o = own();
    o.a.answer(&[true]);
    o.add_key().unwrap();
    let bundle = o.bundle(
        OWN_ID,
        "1.0.0",
        LOUD,
        r#"[{"t":"ws_open"},{"t":"status","state":"waiting"}]"#,
    );
    let review = o.install(&bundle);
    o.switch(0, true);
    // It has `log`, and nothing reads the log here.
    o.says(0, Some(super::super::super::plugin::LOG_IS_OFF));
    until("it was refused something", || {
        !o.a.rt.host().audit().is_empty()
    });
    let host = o.a.rt.host();
    let list = o.a.plugins_list().unwrap();
    let served = list.plugins.iter().map(|p| {
        // The hosts it was given are on the plugin's own page.
        let mut p = p.clone();
        if let Some(i) = p.package.as_mut().and_then(|k| k.installed.as_mut()) {
            i.grants.retain(|g| !g.starts_with("net:"));
        }
        p
    });
    let served: Vec<_> = served.collect();
    let older = o
        .review(&o.bundle(OWN_ID, "0.9.0", LOUD, WAITING))
        .unwrap_err();
    let too_much = o.bundle(OWN_ID, "2.0.0", "log = \"raw\"", WAITING);
    let too_much = o.review(&too_much).unwrap_err();
    let keys = o.a.private_keys().unwrap();
    let store = &o.a.store;
    let mut outputs = vec![
        ("the list", json!(served).to_string()),
        ("the list's Debug", format!("{served:?}")),
        ("the host's list", format!("{:?}", host.list())),
        (
            "the audit list",
            format!("{:?}{:?}", host.audit(), o.a.plugins_audit()),
        ),
        ("Activity", format!("{:?}", host.log_lines())),
        ("the report", crate::plugins::diagnostics_section(host)),
        (
            "the report's packages",
            crate::plugins::packages_section(host, o.a.plugins_packages()),
        ),
        ("a refusal", format!("{older:?}{too_much:?}")),
        ("the review's Debug", format!("{:?}", review.private)),
        ("the keys' Debug", format!("{keys:?}")),
        (
            "the cockpit",
            format!("{:?}", store.documents(PackKind::Panel)),
        ),
        (
            "the values",
            format!("{:?}{:?}", store.value_sources(), store.values()),
        ),
        ("the kept data", format!("{:?}", o.a.plugins_kept_data())),
    ];
    let plugins = o.dir.path().join("plugins");
    for name in ["installed.toml", "index-state.json"] {
        outputs.push((
            name,
            std::fs::read_to_string(plugins.join(name)).unwrap_or_default(),
        ));
    }
    for (who, text) in outputs {
        for marker in [OWN_ID, "markerplugin", LABEL, "Marker text"] {
            assert!(!text.contains(marker), "{who}: {marker}");
        }
        let for_the_windows = ["the list", "the list's Debug", "the cockpit", "the values"];
        assert!(
            for_the_windows.contains(&who) || !text.contains("Marker name"),
            "{who}: its name"
        );
        assert!(
            who == "installed.toml" || !text.contains(HOST),
            "{who}: the host"
        );
    }
    // Nor in a name of a file.
    let mut at = vec![plugins];
    while let Some(dir) = at.pop() {
        for e in std::fs::read_dir(dir).unwrap() {
            let path = e.unwrap().path();
            assert!(!path.to_string_lossy().contains("markerplugin"));
            if path.is_dir() {
                at.push(path);
            }
        }
    }
    o.a.rt.shutdown();
}

// --- Sign-in ---------------------------------------------------------------------------------

/// A package that signs in at its host.
const SIGNS_IN: &str = "net = [\"api.marker.example.org\"]\nstorage = \"64KiB\"\nsign_in = true\n\
                        secrets = [\"token\"]\n[sign_in]\nhost = \"api.marker.example.org\"\n\
                        login = \"/auth/login\"\ntoken = \"/auth/token\"\ntoken_body = \"form\"";
const TOKEN: &str = "bWFya2Vy.dG9rZW4.c2ln";

impl Own {
    /// A sign-in the plugin `n` kept before.
    fn signed_in(&self, n: usize) {
        let data = Some(self.dir.path().to_path_buf());
        Vault::new(PRIVATE_SLOTS[n], data, self.keyring.clone()).put(HOST, TOKEN);
        assert!(self.package(n).signed_in);
    }

    fn id(n: usize) -> PluginIdRequest {
        let id = PRIVATE_SLOTS[n].into();
        PluginIdRequest { id }
    }
}

/// Over the real engine: the plugin asks for the browser from the start on, and gets it at the
/// press of Connect alone.
#[test]
fn connect_opens_the_browser_and_nothing_else_does() {
    let o = own();
    o.a.answer(&[true]);
    o.add_key().unwrap();
    let open = r#"{"t":"sign_in_open","challenge":"E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"}"#;
    let start =
        format!(r#"[{open},{{"t":"status","state":"needs_sign_in","reason":"token_missing"}}]"#);
    let wasm = guest("", &start, &format!("[{open}]"), "(call $answer)");
    let review = o.install(&o.with_code(OWN_ID, "1.0.0", SIGNS_IN, &wasm));
    let line = review.lines.iter().find(|l| l.kind == "sign_in").unwrap();
    assert_eq!(
        line.text,
        "Sign-in: this plugin can open your browser at `api.marker.example.org` when you press \
         Connect, and keep the sign-in it gets on this PC."
    );
    // Not while it is off.
    assert_eq!(code(o.a.plugin_sign_in(Own::id(0))), ErrorCode::Invalid);
    o.switch(0, true);
    o.says(0, Some("Needs a sign-in"));
    until("its own try is refused", || {
        let audit = format!("{:?}", o.a.rt.host().audit());
        audit.contains("sign_in:no_click")
    });
    assert!(o.opened.lock().unwrap().is_empty());
    assert!(!o.package(0).signed_in);
    o.a.plugin_sign_in(Own::id(0)).unwrap();
    until("the browser opens", || o.opened.lock().unwrap().len() == 1);
    let url = o.opened.lock().unwrap()[0].clone();
    assert!(
        url.starts_with("https://api.marker.example.org/auth/login?port="),
        "{url}"
    );
    assert!(code(o.a.plugin_sign_in(Own::id(1))) == ErrorCode::Invalid);
    let none = PluginIdRequest { id: "x".into() };
    assert!(o.a.plugin_sign_in(none).is_err());
    o.a.rt.shutdown();
}

/// Disconnect is the app's: with the plugin running, off, held back by Developer tools, or
/// failed.
#[test]
fn disconnect_deletes_the_sign_in_whatever_the_plugin_does() {
    let o = own();
    o.a.answer(&[true]);
    o.add_key().unwrap();
    o.install(&o.bundle(OWN_ID, "1.0.0", SIGNS_IN, WAITING));
    let out = || {
        assert_eq!(o.keyring.secrets(), 1);
        o.a.plugin_sign_out(Own::id(0)).unwrap();
        assert_eq!(o.keyring.secrets(), 0);
        assert!(!o.package(0).signed_in);
    };
    o.signed_in(0);
    out();
    o.signed_in(0);
    o.switch(0, true);
    o.says(0, Some("Waiting"));
    out();
    o.says(0, Some("Waiting"));
    assert_eq!(o.row(0).unwrap().state, PluginStateInfo::Running);
    o.signed_in(0);
    out();
    let trap = guest("", WAITING, "", "(unreachable)");
    o.switch(0, false);
    o.install(&o.with_code(OWN_ID, "1.1.0", SIGNS_IN, &trap));
    o.signed_in(0);
    o.switch(0, true);
    o.says(0, Some("Waiting"));
    // Any event ends this one.
    let _ = o.a.plugin_sign_in(Own::id(0));
    until("it failed", || {
        matches!(o.row(0).unwrap().state, PluginStateInfo::Failed { .. })
    });
    out();
    // A keyring that does not answer: said, not hidden.
    o.signed_in(0);
    o.keyring.broken.store(true, Ordering::SeqCst);
    let e = o.a.plugin_sign_out(Own::id(0)).unwrap_err();
    assert!(e.message.contains("password store") && !e.message.contains(TOKEN));
    o.keyring.broken.store(false, Ordering::SeqCst);
    out();
    o.a.rt.shutdown();
}

/// Also when the user keeps the saved data: a sign-in is none.
#[test]
fn uninstall_and_key_removal_delete_secrets() {
    let o = own();
    o.a.answer(&[true]);
    o.add_key().unwrap();
    for saved in [PluginSavedAnswer::Keep, PluginSavedAnswer::Delete] {
        o.install(&o.bundle(OWN_ID, "1.0.0", SIGNS_IN, WAITING));
        o.signed_in(0);
        let id = PRIVATE_SLOTS[0].into();
        o.a.plugin_uninstall(PluginUninstallRequest { id, saved })
            .unwrap();
        assert_eq!(o.keyring.secrets(), 0, "{saved:?}");
        assert!(!o.package(0).signed_in);
    }
    o.install(&o.bundle(OWN_ID, "1.0.0", SIGNS_IN, WAITING));
    o.install(&o.bundle("org.example.two", "1.0.0", SIGNS_IN, WAITING));
    o.signed_in(0);
    o.signed_in(1);
    assert_eq!(o.keyring.secrets(), 2);
    let key_id = o.a.private_keys().unwrap().keys[0].key_id.clone();
    let saved = PluginSavedAnswer::Keep;
    o.a.answer(&[true]);
    o.a.private_key_remove(PrivateKeyRemoveRequest { key_id, saved })
        .unwrap();
    assert_eq!(o.package(0).state, "not_installed");
    assert_eq!(o.keyring.secrets(), 0);
    let left = std::fs::read_dir(o.dir.path().join("plugins/secrets"));
    assert_eq!(left.map_or(0, Iterator::count), 0);
    o.a.rt.shutdown();
}

/// A package that signs in at the server the user enters.
const USERS: &str = "storage = \"64KiB\"\nsign_in = true\nuser_server = true\n\
                     secrets = [\"token\"]\n[sign_in]\nlogin = \"/auth/login\"\n\
                     token = \"/auth/token\"\ntoken_body = \"form\"";
const MINE: &str = "mine.users.example.org";

impl Own {
    fn address(&self, address: Option<&str>) -> crate::contract::types::CmdResult<PluginList> {
        self.a.plugin_set_address(PluginAddressRequest {
            id: PRIVATE_SLOTS[0].into(),
            address: address.map(Into::into),
        })
    }

    fn address_file(&self) -> PathBuf {
        let name = format!("plugins/servers/{}.txt", PRIVATE_SLOTS[0]);
        self.dir.path().join(name)
    }

    /// A sign-in at [`MINE`] that was kept before.
    fn signed_in_at_mine(&self) {
        let data = Some(self.dir.path().to_path_buf());
        Vault::new(PRIVATE_SLOTS[0], data, self.keyring.clone()).put(MINE, TOKEN);
        assert!(self.package(0).signed_in);
    }
}

/// Spec 22.15.13, from the install to another address: nothing signs in before there is one, and
/// a change starts the plugin afresh without the old sign-in.
#[test]
fn the_user_enters_the_address_of_the_server() {
    let o = own();
    o.a.answer(&[true]);
    o.add_key().unwrap();
    let open = r#"{"t":"sign_in_open","challenge":"E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"}"#;
    let wasm = guest("", WAITING, &format!("[{open}]"), "(call $answer)");
    o.install(&o.with_code(OWN_ID, "1.0.0", USERS, &wasm));
    o.switch(0, true);
    o.says(0, Some("Waiting"));
    assert!(o.package(0).needs_address);
    let e = o.a.plugin_sign_in(Own::id(0)).unwrap_err();
    assert!(
        e.message.contains("address of your server"),
        "{}",
        e.message
    );

    for bad in [
        "",
        "http://mine.users.example.org",
        "https://mine.users.example.org:8443/",
        "https://me:pw@mine.users.example.org/",
        "https://192.0.2.7/",
        "localhost",
        "mine",
        "user-server.invalid",
    ] {
        let e = o.address(Some(bad)).unwrap_err();
        assert_eq!(e.code, ErrorCode::Invalid, "{bad}");
        assert!(
            !e.message.contains("mine") && !e.message.contains("pw"),
            "{bad}"
        );
        assert!(o.package(0).needs_address && !o.address_file().exists());
    }
    o.address(Some(" https://Mine.users.example.org/welcome?code=1#a "))
        .unwrap();
    assert_eq!(std::fs::read_to_string(o.address_file()).unwrap(), MINE);
    assert!(!o.package(0).needs_address);
    // It was started afresh: this press reaches an instance that has the address.
    o.says(0, Some("Waiting"));
    o.a.plugin_sign_in(Own::id(0)).unwrap();
    until("the browser opens", || o.opened.lock().unwrap().len() == 1);
    let url = o.opened.lock().unwrap()[0].clone();
    assert!(url.starts_with(&format!("https://{MINE}/auth/login?port=")));

    // Another address: the sign-in that was for the first is gone.
    o.signed_in_at_mine();
    o.address(Some(MINE)).unwrap();
    assert!(o.package(0).signed_in, "the same address changes nothing");
    o.address(Some("other.users.example.org")).unwrap();
    assert!(!o.package(0).signed_in);
    assert_eq!(o.keyring.secrets(), 0);
    o.says(0, Some("Waiting"));
    assert_eq!(o.row(0).unwrap().state, PluginStateInfo::Running);
    o.address(None).unwrap();
    assert!(o.package(0).needs_address && !o.address_file().exists());
    o.says(0, Some("Waiting"));
    o.a.rt.shutdown();
}

/// The address goes with the plugin, whatever else the user keeps, and with a version that does
/// not ask for it any more. Nobody else can be given one.
#[test]
fn the_address_goes_with_the_plugin_that_asked_for_it() {
    let o = own();
    o.a.answer(&[true]);
    o.add_key().unwrap();
    for saved in [PluginSavedAnswer::Keep, PluginSavedAnswer::Delete] {
        o.install(&o.bundle(OWN_ID, "1.0.0", USERS, WAITING));
        assert!(
            o.package(0).needs_address,
            "nothing is left of the last one"
        );
        o.address(Some(MINE)).unwrap();
        let id = PRIVATE_SLOTS[0].into();
        o.a.plugin_uninstall(PluginUninstallRequest { id, saved })
            .unwrap();
        assert!(!o.address_file().exists(), "{saved:?}");
    }
    o.install(&o.bundle(OWN_ID, "1.0.0", USERS, WAITING));
    o.address(Some(MINE)).unwrap();
    o.signed_in_at_mine();
    o.install(&o.bundle(OWN_ID, "1.1.0", USERS, WAITING));
    assert!(o.address_file().exists() && o.package(0).signed_in);
    o.install(&o.bundle(OWN_ID, "1.2.0", SIGNS_IN, WAITING));
    assert!(!o.address_file().exists() && !o.package(0).signed_in);
    assert!(!o.package(0).needs_address);
    assert_eq!(code(o.address(Some(MINE))), ErrorCode::Invalid);
    assert!(!o.address_file().exists());
    // An update that leaves `user_server` out does not touch the sign-in of any other plugin.
    o.signed_in(0);
    o.install(&o.bundle(OWN_ID, "1.3.0", SIGNS_IN, WAITING));
    assert!(o.package(0).signed_in);
    o.a.rt.shutdown();
}

/// The address is in its file and in the one answer the main window asks for, and nowhere else.
#[test]
fn the_address_is_in_no_output() {
    let o = own();
    o.a.answer(&[true]);
    o.add_key().unwrap();
    let ask = r#"[{"t":"net_request","id":1,"host":"guess.example.org","method":"GET","path":"/"},{"t":"status","state":"waiting"}]"#;
    let review = o.install(&o.bundle(OWN_ID, "1.0.0", USERS, ask));
    o.address(Some(MINE)).unwrap();
    o.switch(0, true);
    o.says(0, Some("Waiting"));
    until("it was refused something", || {
        !o.a.rt.host().audit().is_empty()
    });
    let host = o.a.rt.host();
    let keys = o.a.private_keys().unwrap();
    assert_eq!(keys.plugins[0].address.as_deref(), Some(MINE));
    let list = o.a.plugins_list().unwrap();
    let request = PluginAddressRequest {
        id: PRIVATE_SLOTS[0].into(),
        address: Some(MINE.into()),
    };
    let outputs = [
        ("the list", json!(list).to_string()),
        ("the list's Debug", format!("{list:?}{:?}", host.list())),
        (
            "the audit list",
            format!("{:?}{:?}", host.audit(), o.a.plugins_audit()),
        ),
        ("Activity", format!("{:?}", host.log_lines())),
        ("the report", crate::plugins::diagnostics_section(host)),
        (
            "the report's packages",
            crate::plugins::packages_section(host, o.a.plugins_packages()),
        ),
        ("the review", json!(review).to_string()),
        ("the keys' Debug", format!("{keys:?}")),
        ("the request's Debug", format!("{request:?}")),
        (
            "the address's Debug",
            format!("{:?}", o.plugins.last().unwrap().server()),
        ),
    ];
    for (who, text) in outputs {
        assert!(!text.contains("users.example"), "{who}");
    }
    let mut at = vec![o.dir.path().to_path_buf()];
    while let Some(dir) = at.pop() {
        for e in std::fs::read_dir(dir).unwrap() {
            let path = e.unwrap().path();
            assert!(!path.to_string_lossy().contains("users.example"));
            if path.is_dir() {
                at.push(path);
            } else if path != o.address_file() {
                let text = std::fs::read(&path).unwrap();
                let text = String::from_utf8_lossy(&text);
                assert!(!text.contains("users.example"), "{}", path.display());
            }
        }
    }
    o.a.rt.shutdown();
}

/// It would have nowhere to sign in at.
#[test]
fn a_sign_in_without_a_host_is_not_installed() {
    let o = own();
    o.a.answer(&[true]);
    o.add_key().unwrap();
    for caps in ["sign_in = true", "secrets = [\"token\"]"] {
        let e = o.review(&o.bundle(OWN_ID, "1.0.0", caps, WAITING));
        assert_eq!(code(e), ErrorCode::Invalid, "{caps}");
    }
    o.a.rt.shutdown();
}

// --- The sample ------------------------------------------------------------------------------

/// `examples/private-plugin` as its packer packs it, signed with this run's key. `newer`: a
/// higher version, whose widget has another title.
fn sample(key: &TestKey, newer: bool) -> Vec<u8> {
    let at = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/private-plugin");
    let read = |name: &str| std::fs::read_to_string(at.join(name)).unwrap();
    let mut files: Vec<(String, Vec<u8>)> = vec![(
        "plugin.wasm".into(),
        wat::parse_str(read("plugin.wat")).unwrap(),
    )];
    for name in ["plugin.toml", "LICENSE", "THIRD_PARTY_NOTICES.md"] {
        files.push((name.into(), read(name).into()));
    }
    for name in [
        "content/looks/ember-desk.json",
        "content/panels/event-counter.json",
        "content/mfds/counter-desk.json",
        "content/overlays/ember-strip.json",
    ] {
        files.push((name.into(), read(name).into()));
    }
    let version = if newer { "1.2.0" } else { "1.1.0" };
    if newer {
        for (name, body) in &mut files {
            let change = |old: &str, new: &str| {
                let text = String::from_utf8(body.clone()).unwrap();
                assert!(text.contains(old));
                text.replace(old, new).into_bytes()
            };
            match name.as_str() {
                "plugin.toml" => *body = change("\"1.1.0\"", "\"1.2.0\""),
                "content/panels/event-counter.json" => {
                    *body = change("\"title\": \"Events\"", "\"title\": \"Events so far\"");
                }
                _ => {}
            }
        }
    }
    let files: Vec<_> = files.iter().map(|(n, b)| (n.as_str(), &b[..])).collect();
    key.bundle(version, &files)
}

const KINDS: [PackKind; 4] = [
    PackKind::Look,
    PackKind::Panel,
    PackKind::Mfd,
    PackKind::Overlay,
];

impl Own {
    fn docs(&self) -> Vec<crate::contract::packs::PackDocument> {
        let store = &self.a.store;
        KINDS.iter().flat_map(|k| store.documents(*k)).collect()
    }

    fn sources(&self) -> Vec<PluginValueSource> {
        self.a.plugins_packages().unwrap().value_sources()
    }

    /// The one live value there is.
    fn value(&self) -> Option<serde_json::Value> {
        let all = self.a.plugins_packages().unwrap().values().1;
        assert!(all.len() < 2);
        all.into_values().next()
    }

    fn option(&self, key: &str, on: bool) -> crate::contract::types::CmdResult<PluginList> {
        self.a.plugin_set_option(PluginOptionRequest {
            id: PRIVATE_SLOTS[0].into(),
            key: key.into(),
            on,
            value: None,
        })
    }

    fn options(&self) -> Vec<(String, bool)> {
        let row = self.row(0).unwrap();
        row.options.into_iter().map(|o| (o.key, o.on)).collect()
    }

    fn uninstall(&self, n: usize) {
        self.a
            .plugin_uninstall(PluginUninstallRequest {
                id: PRIVATE_SLOTS[n].into(),
                saved: PluginSavedAnswer::Delete,
            })
            .unwrap();
    }
}

/// The click path of the sample, from the key to a number that is there again after a restart,
/// and its cockpit content over an update, a removal and a reinstall.
fn the_sample_runs(o: &Own, key: &str, bundle: &[u8], newer: &[u8]) {
    o.a.answer(&[true]);
    o.a.private_key_add(PrivateKeyAddRequest {
        key: key.into(),
        label: LABEL.into(),
    })
    .unwrap();
    let review = o.review(bundle).unwrap();
    assert_eq!(
        review.private.as_ref().unwrap().own_id,
        "com.example.logcounter"
    );
    let kinds: Vec<_> = review.lines.iter().map(|l| l.kind.as_str()).collect();
    let all = [
        "log", "storage", "values", "content", "options", "links", "links", "opens",
    ];
    assert_eq!(kinds, all);
    let content = &review.lines[3].text;
    assert!(
        content.contains("1 theme, 1 widget, 1 layout and 1 overlay template"),
        "{content}"
    );
    let named: Vec<_> = review.content.iter().map(|c| c.name.as_str()).collect();
    let all = ["ember-desk", "event-counter", "counter-desk", "ember-strip"];
    assert_eq!(named, all);
    assert_eq!(review.louder, None, "it has no way out");
    // The one dialog every private install has.
    o.a.answer(&[true]);
    let ticket = review.ticket;
    let pick = Some(PluginLogPick::Events);
    o.a.plugin_install(PluginInstallRequest { ticket, log: pick })
        .unwrap();

    let hub = o.plugins.last().unwrap().logs().clone();
    let mut log = GameLog::new(false);
    log.set_tap(Some(hub.tap()));
    o.switch(0, true);
    o.says(0, Some("Off"));
    let host = o.a.rt.host();
    host.set_option(PRIVATE_SLOTS[0], "sharing", true).unwrap();
    o.says(0, Some("Waiting"));
    let at = time_text(now() + 1);
    let at = at.trim_end_matches('Z');
    for shard in ["101", "102", "103"] {
        let line = format!(
            "<{at}.000Z> [Notice] <Join PU> address[192.0.2.7] port[64123] \
             shard[pub_use1b_{shard}_010] [Team_X]\n"
        );
        log.feed_bytes(line.as_bytes());
    }
    log.end_poll(i64::try_from(now()).unwrap() * 1000);
    o.says(0, Some("Connected"));
    until("the number is saved", || {
        std::fs::read_to_string(o.kv(0)).is_ok_and(|t| t.contains('3'))
    });
    // A fresh start without a new event: it finds its number.
    o.switch(0, false);
    o.switch(0, true);
    o.says(0, Some("Connected"));
    assert!(o.package(0).installed.unwrap().saved_bytes > 0);

    // Its widget's value under an id that is its own, in the document as in the answer.
    let [source] = o.sources().try_into().unwrap();
    assert_eq!(source.name, "Log counter");
    let id = format!("plugin.{}.events", source.slug);
    let read = || o.a.plugins_packages().unwrap().values().1;
    until("its number shows", || read().get(&id) == Some(&json!(3)));
    let docs = o.docs();
    let kinds: Vec<_> = docs.iter().map(|d| d.kind).collect();
    assert_eq!(kinds, KINDS);
    assert!(docs[1].text.contains(&format!("\"{id}\"")) && docs[2].text.contains(&id));
    assert!(docs.iter().all(|d| !d.text.contains("plugin.self")));
    for (line, doc) in review.content.iter().zip(&docs) {
        let same = line.document.as_ref() == Some(&doc.text);
        assert!(same || line.kind == "looks", "{}", line.name);
    }
    assert!(docs.iter().all(|d| d.pack_name == "Log counter"));

    // Its link (docs/private-plugins.md), after the yes.
    let desk = LinkDesk::default();
    let (at, links) = (Instant::now(), Some(o.a.store.links()));
    let link = "starorg-codex://plugin/com.example.logcounter/add?count=50";
    desk.receive(&parse(link).unwrap(), links, at);
    let ticket = desk.pending(at).unwrap().ticket().unwrap();
    desk.answer(ticket, PluginLinkAnswer::Open, links, at)
        .unwrap();
    until("the count grew", || {
        std::fs::read_to_string(o.kv(0)).is_ok_and(|t| t.contains("53"))
    });
    until("the widget has it too", || {
        read().get(&id) == Some(&json!(53))
    });

    // Its own switch, which gives it a fresh start.
    let both = |one, two| vec![("sharing".to_string(), one), ("from_zero".to_string(), two)];
    assert_eq!(o.options(), both(true, false));
    o.option("from_zero", true).unwrap();
    until("it began at 0", || o.value() == Some(json!(0)));
    assert_eq!(o.options(), both(true, true));
    assert!(o.option("not_there", true).is_err());

    // Off: nothing is in the lists and no old number is left, and whose value it was is known.
    o.switch(0, false);
    assert!(o.docs().is_empty() && o.value().is_none());
    assert_eq!(o.sources()[0].slug, source.slug);
    o.switch(0, true);
    assert_eq!(o.docs().len(), 4);

    // An update: the same ids, other words.
    let ids = |docs: &[crate::contract::packs::PackDocument]| {
        docs.iter().map(|d| d.id.clone()).collect::<Vec<_>>()
    };
    let install = |bundle: &[u8]| {
        let review = o.review(bundle).unwrap();
        o.a.answer(&[true]);
        let ticket = review.ticket;
        // An update that asks for the same level does not ask again.
        let log = pick.filter(|_| !review.levels.is_empty());
        o.a.plugin_install(PluginInstallRequest { ticket, log })
            .unwrap();
        review
    };
    let review = install(newer);
    assert_eq!(review.previous.as_deref(), Some("1.1.0"));
    let changed = review.content.iter().filter(|c| c.document.is_some());
    assert_eq!(changed.count(), 1);
    let new = o.docs();
    assert_eq!(ids(&new), ids(&docs));
    assert!(new[1].text.contains("Events so far"));
    assert_eq!(
        o.options(),
        both(true, true),
        "an update keeps the switches"
    );

    // Gone, and back.
    o.uninstall(0);
    assert!(o.docs().is_empty() && o.sources().is_empty() && o.value().is_none());
    assert_eq!(o.options(), [("sharing".to_string(), false)]);
    install(newer);
    assert_eq!(o.options(), both(false, false));
    assert!(o.docs().is_empty(), "it is off after an install");
    o.switch(0, true);
    o.says(0, Some("Off"));
    assert_eq!(ids(&o.docs()), ids(&docs));
    assert_eq!(o.sources()[0].slug, source.slug);
    o.a.rt.shutdown();
}

#[test]
fn the_sample_plugin_installs_and_counts() {
    let o = own();
    // The key as `tauri signer generate` writes it.
    let (one, two) = (sample(&o.key, false), sample(&o.key, true));
    the_sample_runs(&o, &o.key.wrapped_pub(), &one, &two);
}

/// The sample as `scripts/private-plugin.mjs` signed it with the signing command of the app's
/// own releases. Needs that zip, a newer one (1.2.0 with another title of its widget) and the
/// `.pub`: `STARORG_SAMPLE_ZIP`, `STARORG_SAMPLE_NEWER`, `STARORG_SAMPLE_PUB`.
#[test]
#[ignore = "needs a zip signed by the packer"]
fn the_packed_sample_installs_and_counts() {
    let read = |name| std::fs::read(std::env::var_os(name).unwrap()).unwrap();
    let key = String::from_utf8(read("STARORG_SAMPLE_PUB")).unwrap();
    let (one, two) = (read("STARORG_SAMPLE_ZIP"), read("STARORG_SAMPLE_NEWER"));
    the_sample_runs(&own(), &key, &one, &two);
}

// --- Content, values and options -------------------------------------------------------------

const COUNTER: &str = "content = [\"panels\"]\nvalues = 1\n[values.count]\nkind = \"count\"";
const SAME: &str = "content/panels/same.json";

impl Own {
    fn with_panel(&self, own: &str, version: &str, more: &str, say: &str) -> Vec<u8> {
        let manifest = format!(
            "[plugin]\nid = \"{own}\"\nname = \"Marker name\"\ndescription = \"Marker text\"\n\
             version = \"{version}\"\napi = \"1\"\nkind = [\"sink\"]\n[capabilities]\n{COUNTER}\n{more}\n"
        );
        let wasm = guest("", say, "", "(i64.const 0)");
        let members: [(&str, &[u8]); 5] = [
            ("plugin.toml", manifest.as_bytes()),
            ("plugin.wasm", &wasm),
            ("LICENSE", b"Made up\n"),
            ("THIRD_PARTY_NOTICES.md", b"None.\n"),
            (SAME, br#"{"signal":"plugin.self.count"}"#),
        ];
        self.key.bundle(version, &members)
    }
}

fn counts(n: u64) -> String {
    format!(r#"[{{"t":"value_set","values":[{{"name":"count","v":{n}}}]}}]"#)
}

/// Two plugins with a document and a value of the same name: each has its own ids, and finds
/// them again in the other place.
#[test]
fn ids_of_private_content_and_values_are_the_plugins_own() {
    let o = own();
    o.a.answer(&[true]);
    o.add_key().unwrap();
    let one = o.with_panel("org.example.one", "1.0.0", "", &counts(1));
    let two = o.with_panel("org.example.two", "1.0.0", "", &counts(2));
    let reviews = [o.install(&one), o.install(&two)];
    for n in [0, 1] {
        o.switch(n, true);
    }
    // What the review read is what the designer reads, letter for letter.
    for (review, slot) in reviews.iter().zip(PRIVATE_SLOTS) {
        let docs = o.docs();
        let doc = docs.iter().find(|d| d.pack == slot).unwrap();
        assert_eq!(review.content[0].document.as_ref(), Some(&doc.text));
    }
    let of = |n: usize| {
        let slot = PRIVATE_SLOTS[n];
        let slug = o.sources().into_iter().find(|s| s.id == slot).unwrap().slug;
        let doc = o.docs().into_iter().find(|d| d.pack == slot).unwrap();
        assert_eq!(doc.text, format!(r#"{{"signal":"plugin.{slug}.count"}}"#));
        (slug, doc.id)
    };
    let values = || o.a.plugins_packages().unwrap().values().1;
    let (first, second) = (of(0), of(1));
    assert!(first.0 != second.0 && first.1 != second.1);
    until("both count", || {
        values().get(&format!("plugin.{}.count", first.0)) == Some(&json!(1))
            && values().get(&format!("plugin.{}.count", second.0)) == Some(&json!(2))
    });
    o.uninstall(0);
    o.uninstall(1);
    assert!(o.docs().is_empty() && values().is_empty());
    o.install(&two);
    o.install(&one);
    for n in [0, 1] {
        o.switch(n, true);
    }
    assert_eq!((of(0), of(1)), (second, first));
    o.a.rt.shutdown();
}

/// Nobody but its page has the words of an option, and one that went away is off when a later
/// version has it again.
#[test]
fn options_of_a_private_plugin() {
    let o = own();
    o.a.answer(&[true]);
    o.add_key().unwrap();
    let option = |key: &str| {
        format!(
            "[settings.{key}]\ntype = \"bool\"\ndefault = false\nlabel = \"Option words\"\n\
             help = \"Help words\""
        )
    };
    let with = |version: &str, key: &str| o.with_panel(OWN_ID, version, &option(key), WAITING);
    let review = o.install(&with("1.0.0", "first"));
    let line = review.lines.iter().find(|l| l.kind == "options").unwrap();
    assert!(line.text.contains("1 switch") && !line.text.contains("Option words"));
    // While it is off too.
    o.option("first", true).unwrap();
    let on = |key: &str| {
        let all = o.options();
        all.iter().find(|(k, _)| k == key).map(|(_, on)| *on)
    };
    assert_eq!(on("first"), Some(true));
    let words = o.row(0).unwrap().options.pop().unwrap();
    assert_eq!(
        (words.label.as_str(), words.help.as_deref()),
        ("Option words", Some("Help words"))
    );
    let own: Vec<bool> = o.row(0).unwrap().options.iter().map(|o| o.own).collect();
    assert_eq!(own, [false, true]);
    o.switch(0, true);
    o.says(0, Some("Waiting"));
    let host = o.a.rt.host();
    let told = [
        format!("{:?}{:?}{:?}", host.list(), host.audit(), host.log_lines()),
        crate::plugins::diagnostics_section(host),
        crate::plugins::packages_section(host, o.a.plugins_packages()),
    ];
    for text in told {
        assert!(!text.contains("words") && !text.contains("first"), "{text}");
    }
    o.install(&with("1.1.0", "second"));
    assert_eq!((on("first"), on("second")), (None, Some(false)));
    o.install(&with("1.2.0", "first"));
    assert_eq!(on("first"), Some(false));
    // The same words: it stays on. Other words: the review says so, and it is off when the new
    // code starts.
    let said = |review: &PluginReview| {
        let line = review.lines.iter().find(|l| l.kind == "options").unwrap();
        let options = &review.private.as_ref().unwrap().options;
        let words = options.iter().map(|o| format!("{} {}", o.change, o.label));
        (
            line.more,
            line.text.contains("switched off"),
            words.collect::<Vec<_>>(),
        )
    };
    o.option("first", true).unwrap();
    let review = o.install(&with("1.3.0", "first"));
    assert_eq!(
        said(&review),
        (false, false, vec!["same Option words".into()])
    );
    assert_eq!(on("first"), Some(true));
    for (version, from, to) in [
        ("1.4.0", "Option words", "Send it"),
        ("1.5.0", "Help words", "To everybody"),
    ] {
        o.option("first", true).unwrap();
        let more = option("first").replace(from, to);
        let more = if version == "1.5.0" {
            more.replace("Option words", "Send it")
        } else {
            more
        };
        let review = o.install(&o.with_panel(OWN_ID, version, &more, WAITING));
        assert_eq!(said(&review), (true, true, vec!["changed Send it".into()]));
        assert_eq!(on("first"), Some(false), "{version}");
    }
    let review = o.review(&with("1.6.0", "third")).unwrap();
    let all = ["new Option words", "gone Send it"].map(String::from);
    assert_eq!(said(&review), (true, false, all.to_vec()));
    // What cannot be written down stops the install, and nothing is new.
    o.option("first", true).unwrap();
    o.options.stuck.store(true, Ordering::SeqCst);
    let ticket = o.review(&with("1.6.0", "third")).unwrap().ticket;
    let install = PluginInstallRequest { ticket, log: None };
    assert!(o.a.plugin_install(install).is_err());
    assert_eq!((on("first"), on("third")), (Some(true), None));
    o.options.stuck.store(false, Ordering::SeqCst);
    // A row without a package has none.
    o.uninstall(0);
    assert_eq!(o.options().len(), 1);
    assert!(o.option("first", true).is_err());
    o.a.rt.shutdown();
}

/// Themes alone: installed and shown without any code.
#[test]
fn a_private_package_of_content_alone() {
    let o = own();
    o.a.answer(&[true]);
    o.add_key().unwrap();
    let manifest = format!(
        "[plugin]\nid = \"{OWN_ID}\"\nname = \"Made up\"\ndescription = \"Made up\"\n\
         version = \"1.0.0\"\napi = \"1\"\nkind = [\"sink\"]\n[capabilities]\n\
         content = [\"looks\", \"overlays\"]\nopens = true\n\
         [opens.mine]\nlabel = \"Mining\"\nscreen = \"mining\"\n"
    );
    let members: [(&str, &[u8]); 5] = [
        ("plugin.toml", manifest.as_bytes()),
        ("LICENSE", b"Made up\n"),
        ("THIRD_PARTY_NOTICES.md", b"None.\n"),
        ("content/looks/a.json", b"{}"),
        ("content/overlays/a.json", b"{}"),
    ];
    let review = o.install(&o.key.bundle("1.0.0", &members));
    assert!(review.levels.is_empty() && review.louder.is_none());
    o.switch(0, true);
    assert_eq!(o.docs().len(), 2);
    assert!(o.sources().is_empty());
    // A button needs no code.
    let shown = o.a.store.links().declared(PRIVATE_SLOTS[0]).unwrap();
    assert_eq!((shown.links.len(), shown.opens.len()), (0, 1));
    o.a.rt.shutdown();
}

// --- Links and buttons (spec 22.16) ----------------------------------------------------------

const LINKS: &str = "links = true\nopens = true\n\
    [links.show]\nlabel = \"Show it\"\nopens_page = true\n\
    [links.add]\nlabel = \"Add a note\"\n\
    [links.add.params.note]\ntype = \"text\"\nrequired = true\n\
    [opens.manual]\nlabel = \"Manual\"\nurl = \"https://docs.example.org/a\"\n\
    [opens.mine]\nlabel = \"Mining\"\nscreen = \"mining\"";

/// Says "Connected" once an event has the text "Zulu" in it.
fn hears_zulu() -> Vec<u8> {
    let scan = "(local $i i32)
        (loop $next
            (if (i32.eq (i32.load (i32.add (i32.const 65536) (local.get $i))) (i32.const 0x756c755a))
                (then (return (call $answer))))
            (local.set $i (i32.add (local.get $i) (i32.const 1)))
            (br_if $next (i32.lt_u (local.get $i) (i32.const 1024))))
        (i64.const 0)";
    guest("", WAITING, r#"[{"t":"status","state":"connected"}]"#, scan)
}

fn found(o: &Own, id: &str) -> Found {
    o.a.store.links().find(&PluginId::parse(id).unwrap())
}

fn installed(caps: &str) -> Own {
    let o = own();
    o.a.answer(&[true]);
    o.add_key().unwrap();
    o.install(&o.with_code(OWN_ID, "1.0.0", caps, &hears_zulu()));
    o
}

/// One link, asked about and answered.
fn send(
    o: &Own,
    desk: &LinkDesk,
    rest: &str,
    answer: PluginLinkAnswer,
) -> CmdResult<Option<String>> {
    let now = Instant::now();
    let host = Some(o.a.store.links());
    let raw = format!("starorg-codex://plugin/{OWN_ID}/{rest}");
    desk.receive(&parse(&raw).unwrap(), host, now);
    let ticket = desk.pending(now).unwrap().ticket().unwrap();
    desk.answer(ticket, answer, host, now).map(|(d, _)| d.page)
}

#[test]
fn a_link_reaches_the_running_plugin_after_the_yes() {
    let o = installed(LINKS);
    let desk = LinkDesk::default();
    let now = Instant::now();
    // Off: said so, and the plugin stays off.
    let raw = format!("starorg-codex://plugin/{OWN_ID}/add?note=Zulu");
    desk.receive(&parse(&raw).unwrap(), Some(o.a.store.links()), now);
    let off = desk.pending(now).unwrap();
    let PluginLinkPending::Off {
        id,
        plugin,
        maker,
        own_id,
        ..
    } = &off
    else {
        panic!()
    };
    assert_eq!((&**id, own_id.as_deref()), (PRIVATE_SLOTS[0], Some(OWN_ID)));
    assert_eq!((&**plugin, maker.as_deref()), ("Marker name", Some(LABEL)));
    let ticket = off.ticket().unwrap();
    desk.answer(ticket, PluginLinkAnswer::Cancel, None, now)
        .unwrap();
    assert!(!o.row(0).unwrap().enabled);

    o.switch(0, true);
    o.says(0, Some("Waiting"));
    send(&o, &desk, "add?note=Zulu", PluginLinkAnswer::Cancel).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    o.says(0, Some("Waiting"));
    // Switched off while the question is open.
    desk.receive(&parse(&raw).unwrap(), Some(o.a.store.links()), now);
    o.switch(0, false);
    let ticket = desk.pending(now).unwrap().ticket().unwrap();
    let host = Some(o.a.store.links());
    assert!(
        desk.answer(ticket, PluginLinkAnswer::Open, host, now)
            .is_err()
    );
    desk.answer(ticket, PluginLinkAnswer::Cancel, host, now)
        .unwrap();

    o.switch(0, true);
    o.says(0, Some("Waiting"));
    let page = send(&o, &desk, "add?note=Zulu", PluginLinkAnswer::Open).unwrap();
    assert_eq!(page, None);
    o.says(0, Some("Connected"));
    o.a.rt.shutdown();
}

/// The id inside the package is the only name a link has for it.
#[test]
fn no_link_finds_a_plugin_by_another_id() {
    let o = installed(LINKS);
    o.switch(0, true);
    let Found::On(on) = found(&o, OWN_ID) else {
        panic!()
    };
    assert_eq!(on.who.own_id.as_deref(), Some(OWN_ID));
    let unknown = |o: &Own, id: &str| assert!(matches!(found(o, id), Found::Unknown), "{id}");
    let built_ins = o.a.plugins_list().unwrap().plugins;
    for id in built_ins.iter().map(|p| p.id.as_str()) {
        unknown(&o, id);
    }
    for id in [PRIVATE_SLOTS[0], PRIVATE_SLOTS[1], "org.example.other"] {
        unknown(&o, id);
    }
    let id = PRIVATE_SLOTS[0].into();
    let saved = PluginSavedAnswer::Keep;
    o.a.plugin_uninstall(PluginUninstallRequest { id, saved })
        .unwrap();
    unknown(&o, OWN_ID);
    o.a.rt.shutdown();

    let o = installed("log = \"redacted\"");
    o.switch(0, true);
    unknown(&o, OWN_ID);
    let none = o.a.store.links().declared(PRIVATE_SLOTS[0]).unwrap();
    assert!(none.links.is_empty() && none.opens.is_empty());
    o.a.rt.shutdown();
}

#[test]
fn always_allow_ends_with_the_copy_it_was_said_for() {
    let o = installed(LINKS);
    let desk = LinkDesk::default();
    o.switch(0, true);
    o.says(0, Some("Waiting"));
    let always = || {
        let d = o.a.store.links().declared(PRIVATE_SLOTS[0]).unwrap();
        let on = d.links.iter().filter(|l| l.always);
        on.map(|l| l.name.clone()).collect::<Vec<_>>()
    };
    let allow = || {
        let page = send(&o, &desk, "show", PluginLinkAnswer::Always).unwrap();
        assert_eq!(page.as_deref(), Some(PRIVATE_SLOTS[0]));
        assert_eq!(always(), ["show"]);
    };
    allow();
    let raw = format!("starorg-codex://plugin/{OWN_ID}/show");
    let now = Instant::now();
    desk.receive(&parse(&raw).unwrap(), Some(o.a.store.links()), now);
    let page = desk.pending(now).unwrap();
    assert!(matches!(page, PluginLinkPending::Page { .. }));
    // Taken back on the page.
    let links = o.a.store.links();
    links.ask_again(PRIVATE_SLOTS[0], "show").unwrap();
    assert!(always().is_empty());
    allow();
    let file = || match found(&o, OWN_ID) {
        Found::On(p) => p.file,
        _ => panic!(),
    };
    let old = file();
    o.install(&o.with_code(OWN_ID, "1.1.0", LINKS, &hears_zulu()));
    assert!(always().is_empty(), "an update asks again");
    o.switch(0, true);
    // A yes to the question about the old copy.
    assert_ne!(old, file());
    assert!(links.allow_always(PRIVATE_SLOTS[0], old, "show").is_err());
    assert!(always().is_empty());
    o.says(0, Some("Waiting"));
    allow();
    let id = PRIVATE_SLOTS[0].into();
    let saved = PluginSavedAnswer::Keep;
    o.a.plugin_uninstall(PluginUninstallRequest { id, saved })
        .unwrap();
    let file = std::fs::read_to_string(o.dir.path().join("plugins/links.json")).unwrap();
    assert!(!file.contains("show"), "{file}");
    // A file that does not read allows nothing.
    std::fs::write(o.dir.path().join("plugins/links.json"), "{").unwrap();
    o.install(&o.with_code(OWN_ID, "1.1.0", LINKS, &hears_zulu()));
    assert!(always().is_empty());
    o.a.rt.shutdown();
}

/// Spec 22.15.14: the package's own name on the list, on and off, and the slot's where it could
/// mislead or there is none.
#[test]
fn the_list_has_the_plugins_own_name() {
    let o = own();
    o.a.answer(&[true]);
    o.add_key().unwrap();
    let name = |n: usize| o.row(n).unwrap().name;
    assert_eq!([name(0), name(1)], ["Private plugin 1", "Private plugin 2"]);

    let review = o.install(&o.called("Flight notes", OWN_ID, "1.0.0"));
    assert_eq!(review.name, "Flight notes");
    assert!(review.private.unwrap().previous_name.is_none());
    assert!(!o.row(0).unwrap().enabled);
    assert_eq!([name(0), name(1)], ["Flight notes", "Private plugin 2"]);
    // The maker's label is in every dialog that names it.
    let asked = o.a.desk.0.lock().unwrap().asked.clone();
    let (_, text) = asked.last().unwrap();
    assert!(
        text.contains("Flight notes") && text.contains(LABEL),
        "{text}"
    );

    // Two of one name, as the review says already.
    let other = o.install(&o.called("flight-notes", "org.example.other", "1.0.0"));
    assert_eq!(other.name, "flight-notes (2)");
    assert_eq!([name(0), name(1)], ["Flight notes (1)", "flight-notes (2)"]);

    // An update with another name says so, and ends the numbers.
    let review = o.install(&o.called("Trip notes", OWN_ID, "1.1.0"));
    let previous = review.private.unwrap().previous_name;
    assert_eq!(previous.as_deref(), Some("Flight notes (1)"));
    assert_eq!([name(0), name(1)], ["Trip notes", "flight-notes"]);

    // Taken, and shown with the slot's name: the app's parts, StarOrg and hidden characters.
    for (n, bad) in [
        "Live Telemetry",
        "Missions and stats",
        "Missions & stats",
        "StarOrg helper",
        "Private plugin 2",
        "Trip\u{202E}notes",
        "\u{3164}",
    ]
    .into_iter()
    .enumerate()
    {
        o.install(&o.called(bad, OWN_ID, &format!("1.2.{n}")));
        assert_eq!(name(0), "Private plugin 1", "{bad:?}");
    }

    // The host's own list, which logs and the report are made from, never has any of it.
    let host = o.a.rt.host().list();
    let fixed = host.plugins.iter().find(|p| p.id == PRIVATE_SLOTS[1]);
    assert_eq!(fixed.unwrap().name, "Private plugin 2");

    // Nothing there any more, whatever was saved.
    let saved = PluginSavedAnswer::Keep;
    let id = PRIVATE_SLOTS[1].to_string();
    o.a.plugin_uninstall(PluginUninstallRequest { id, saved })
        .unwrap();
    assert_eq!(name(1), "Private plugin 2");
    o.a.rt.shutdown();
}

/// A package that does not read, or is not the one the user said yes to, is called by its slot.
#[test]
fn a_changed_package_keeps_the_slots_name() {
    let o = own();
    o.a.answer(&[true]);
    o.add_key().unwrap();
    o.install(&o.called("Flight notes", OWN_ID, "1.0.0"));
    let packages = o.dir.path().join("plugins/packages");
    let file = packages.join(format!("{}/1.0.0/package.scplugin", PRIVATE_SLOTS[0]));
    assert!(file.is_file());
    std::fs::write(file, b"something else").unwrap();
    let o = o.restart();
    assert_eq!(o.row(0).unwrap().name, "Private plugin 1");
    o.a.rt.shutdown();
}

#[test]
fn a_button_opens_its_fixed_address_or_screen() {
    let o = installed(LINKS);
    let links = o.a.store.links();
    let slot = PRIVATE_SLOTS[0];
    let PluginLinks {
        file, opens: shown, ..
    } = links.declared(slot).unwrap();
    assert_eq!(shown[0].address.as_deref(), Some("docs.example.org/a"));
    assert_eq!(shown[1].screen, Some(OpenScreen::Mining));
    let (done, name) = links.open(slot, "mine", &file).unwrap();
    assert_eq!(
        (done.screen, &*name),
        (Some(OpenScreen::Mining), "Private plugin 1")
    );
    assert!(o.opened.lock().unwrap().is_empty());
    assert_eq!(links.open(slot, "manual", &file).unwrap().0.screen, None);
    assert_eq!(*o.opened.lock().unwrap(), ["https://docs.example.org/a"]);
    for (id, name) in [
        (slot, "show"),
        (slot, "x"),
        (PRIVATE_SLOTS[1], "manual"),
        ("x", "x"),
    ] {
        assert!(links.open(id, name, &file).is_err(), "{id} {name}");
    }
    // The page still shows the old address when an update brings another one.
    let moved = LINKS.replace("docs.example.org", "example.net");
    o.install(&o.with_code(OWN_ID, "1.1.0", &moved, &hears_zulu()));
    let e = links.open(slot, "manual", &file).unwrap_err();
    assert!(e.message.contains("was changed"), "{}", e.message);
    assert!(links.open(slot, "manual", "").is_err());
    assert_eq!(o.opened.lock().unwrap().len(), 1);
    let file = links.declared(slot).unwrap().file;
    links.open(slot, "manual", &file).unwrap();
    assert_eq!(o.opened.lock().unwrap()[1], "https://example.net/a");
    // Nothing of a plugin that may not run.
    std::fs::remove_file(o.dir.path().join("plugins/private.toml")).unwrap();
    o.a.rt.host().refresh();
    assert_ne!(o.package(0).state, "ready");
    assert!(links.open(slot, "manual", &file).is_err());
    assert_eq!(links.declared(slot).unwrap(), PluginLinks::default());
    assert_eq!(o.opened.lock().unwrap().len(), 2);
    o.a.rt.shutdown();
}
