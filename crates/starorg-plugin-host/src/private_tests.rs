//! The list of the user's keys (spec 22.15). Keys are made while the tests run; the keyring is a
//! value in memory. Every id is made up.

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};

use super::*;
use crate::testkeys::TestKey;

const NOW: u64 = 1_800_000_000;
const SHARE: &str = "org.example.share";

/// A keyring in memory.
#[derive(Default)]
pub(crate) struct TestSafe {
    pub(crate) entry: Mutex<Option<String>>,
    /// It does not answer.
    pub(crate) gone: AtomicBool,
    /// It reads, and takes nothing.
    pub(crate) full: AtomicBool,
    made: AtomicU8,
    /// How often it was asked.
    pub(crate) asked: AtomicUsize,
    /// It shows a prompt nobody answers, until this is false.
    pub(crate) prompt: Mutex<bool>,
    pub(crate) closed: Condvar,
}

impl TestSafe {
    pub(crate) fn set_prompt(&self, on: bool) {
        *lock(&self.prompt) = on;
        self.closed.notify_all();
    }
}

impl KeySafe for TestSafe {
    fn get(&self) -> Result<Option<String>, SafeError> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        drop((self.closed).wait_while(lock(&self.prompt), |open| *open));
        if self.gone.load(Ordering::SeqCst) {
            return Err(SafeError);
        }
        Ok(lock(&self.entry).clone())
    }
    fn set(&self, text: &str) -> Result<(), SafeError> {
        if self.gone.load(Ordering::SeqCst) || self.full.load(Ordering::SeqCst) {
            return Err(SafeError);
        }
        *lock(&self.entry) = Some(text.into());
        Ok(())
    }
    fn random(&self) -> Option<[u8; 32]> {
        Some([self.made.fetch_add(1, Ordering::SeqCst) + 1; 32])
    }
}

struct Rig {
    dir: tempfile::TempDir,
    safe: Arc<TestSafe>,
    store: KeyStore,
}

/// Another start of the app on the same files and keyring.
fn store(dir: &Path, safe: &Arc<TestSafe>, reserved: Reserved) -> KeyStore {
    KeyStore::new(dir.to_path_buf(), safe.clone(), reserved)
}

fn rig_with(reserved: Reserved) -> Rig {
    let dir = tempfile::tempdir().unwrap();
    let safe = Arc::new(TestSafe::default());
    let store = store(dir.path(), &safe, reserved);
    Rig { dir, safe, store }
}

fn rig() -> Rig {
    rig_with(Reserved::default())
}

impl Rig {
    fn again(&self) -> KeyStore {
        store(self.dir.path(), &self.safe, Reserved::default())
    }

    fn path(&self) -> PathBuf {
        private_path(self.dir.path())
    }

    fn add(&self, key: &TestKey, label: &str) -> KeyId {
        let key = self.store.check_key(&key.line(), label, NOW).unwrap();
        let id = key.id;
        self.store.add_key(key).unwrap();
        id
    }

    fn record(&self, n: usize, own: &str, key: KeyId, version: &str) -> Result<(), PrivateError> {
        self.store.record(
            &slot(n),
            &id(own),
            key,
            v(version),
            [n as u8; 32],
            false,
            None,
        )
    }
}

fn id(text: &str) -> PluginId {
    PluginId::parse(text).unwrap()
}

fn slot(n: usize) -> PluginId {
    id(PRIVATE_SLOTS[n])
}

fn v(text: &str) -> Version {
    Version::parse(text).unwrap()
}

/// RFC 4231, test cases 1, 2, 3 and 6.
#[test]
fn hmac_is_the_standard_one() {
    for (key, data, want) in [
        (
            vec![0x0b; 20],
            b"Hi There".to_vec(),
            "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7",
        ),
        (
            b"Jefe".to_vec(),
            b"what do ya want for nothing?".to_vec(),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843",
        ),
        (
            vec![0xaa; 20],
            vec![0xdd; 50],
            "773ea91e36800e46854db8ebd09181a72959098b3ef8c122d9635514ced565fe",
        ),
        (
            vec![0xaa; 131],
            b"Test Using Larger Than Block-Size Key - Hash Key First".to_vec(),
            "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54",
        ),
    ] {
        assert_eq!(hex(&hmac_sha256(&key, &data)), want);
    }
    assert!(same(&[7; 32], &[7; 32]));
    let mut other = [7; 32];
    other[31] = 6;
    assert!(!same(&[7; 32], &other));
}

#[test]
fn private_keys_round_trip() {
    let r = rig();
    // Nothing is asked or written before there is a key.
    assert_eq!(r.store.read(), Ok(PrivateList::default()));
    assert!(!r.store.has_file() && lock(&r.safe.entry).is_none());

    let (one, two) = (TestKey::new(), TestKey::new());
    let label = "my \"key\" \\ one = [x] \u{202e}";
    let first = r.add(&one, label);
    let second = r.add(&two, "two");
    r.record(0, SHARE, first, "1.2.0").unwrap();
    r.record(1, "org.example.other", second, "0.1.0").unwrap();
    r.store.free(&slot(1)).unwrap();

    let list = r.again().read().unwrap();
    assert_eq!(list, r.store.read().unwrap());
    let labels: Vec<&str> = list.keys().iter().map(|k| k.label.as_str()).collect();
    assert_eq!(labels, ["my \"key\" \\ one = [x]", "two"]);
    assert_eq!(list.keys()[0].added, NOW);
    let mine = list.in_slot(&slot(0)).unwrap();
    assert_eq!((mine.own_id.as_str(), mine.key), (SHARE, first));
    assert_eq!((mine.floor, mine.floor_sha256), (v("1.2.0"), [0; 32]));
    assert!(list.in_slot(&slot(1)).is_none());
    assert_eq!(list.plugins().len(), 2);
    // A whole `.pub` file is the same key.
    let text = format!("untrusted comment: made up\n{}\n", one.line());
    let known = r.store.check_key(&text, "again", NOW);
    assert_eq!(known.unwrap_err(), PrivateError::KnownKey);
    // So is the file the signing command writes, which is that text in base64.
    let known = r
        .store
        .check_key(&format!("{}\n", one.wrapped_pub()), "again", NOW);
    assert_eq!(known.unwrap_err(), PrivateError::KnownKey);
    // No text of the user or the package in what a log could show.
    let shown = format!("{list:?} {:?} {:?}", r.store, list.keys());
    assert!(
        !shown.contains("example") && !shown.contains("my "),
        "{shown}"
    );

    let wrapped_other = crate::testkeys::base64(b"untrusted comment: made up\nno key\n");
    for bad in [
        "",
        "RWQ",
        "not a key",
        "RWQAAAAAAAAAAA==",
        wrapped_other.as_str(),
    ] {
        let e = r.store.check_key(bad, "x", NOW).unwrap_err();
        assert_eq!(e, PrivateError::BadKey, "{bad}");
    }
    let no_label = r.store.check_key(&TestKey::new().line(), " \u{200b} ", NOW);
    assert_eq!(no_label.unwrap_err(), PrivateError::NoLabel);
    r.add(&TestKey::new(), "three");
    r.add(&TestKey::new(), "four");
    let fifth = r.store.check_key(&TestKey::new().line(), "five", NOW);
    assert_eq!(fifth.unwrap_err(), PrivateError::TooManyKeys);

    r.store.remove_key(first).unwrap();
    assert!(r.again().read().unwrap().key(first).is_none());
    assert_eq!(r.store.remove_key(first), Err(PrivateError::NoSuchKey));
}

#[test]
fn a_changed_key_file_counts_as_no_keys() {
    let r = rig();
    let key = r.add(&TestKey::new(), "mine");
    r.record(0, SHARE, key, "1.0.0").unwrap();
    let good = std::fs::read_to_string(r.path()).unwrap();
    let (mac, body) = good.split_once('\n').unwrap();
    let entry = lock(&r.safe.entry).clone();
    let foreign = TestKey::new();
    let added = PrivateKey {
        id: KeyId::of_public_key(&foreign.line()).unwrap(),
        line: foreign.line(),
        label: "theirs".into(),
        added: NOW,
    };
    let mut theirs = r.store.read().unwrap();
    theirs.keys.push(added);
    for text in [
        // Another key put in, with the old tag and with one made without the keyring.
        format!("{mac}\n{}", theirs.body()),
        seal(&theirs.body(), &[0; 32]),
        good.replace("mine", "Mine"),
        good.replace("1.0.0", "0.9.0"),
        format!("{good}\n"),
        body.to_string(),
        String::new(),
        "mac = \"\"\n".into(),
        "\u{0}".repeat(20),
    ] {
        std::fs::write(r.path(), &text).unwrap();
        for store in [&r.store, &r.again()] {
            assert_eq!(store.read(), Err(Unread::Damaged), "{text}");
            // Nothing is written over by itself.
            let add = store.check_key(&TestKey::new().line(), "x", NOW);
            assert_eq!(add.unwrap_err(), Unread::Damaged.into());
            assert_eq!(store.remove_key(key), Err(Unread::Damaged.into()));
            assert_eq!(store.free(&slot(0)), Err(Unread::Damaged.into()));
        }
        assert_eq!(std::fs::read_to_string(r.path()).unwrap(), text);
        assert_eq!(*lock(&r.safe.entry), entry);
    }
    // Gone is changed too: its floors and pins are gone with it.
    std::fs::remove_file(r.path()).unwrap();
    assert_eq!(r.store.read(), Err(Unread::Damaged));
    // A file this keyring knows nothing of.
    std::fs::write(r.path(), &good).unwrap();
    assert!(r.store.read().is_ok());
    *lock(&r.safe.entry) = None;
    assert_eq!(r.again().read(), Err(Unread::Damaged));
    *lock(&r.safe.entry) = Some("not an entry".into());
    assert_eq!(r.again().read(), Err(Unread::Damaged));
}

#[test]
fn an_older_key_file_is_refused() {
    let r = rig();
    let key = r.add(&TestKey::new(), "mine");
    let old = std::fs::read(r.path()).unwrap();
    r.store.remove_key(key).unwrap();
    let new = std::fs::read(r.path()).unwrap();
    std::fs::write(r.path(), &old).unwrap();
    assert_eq!(r.store.read(), Err(Unread::Damaged));
    assert_eq!(r.again().read(), Err(Unread::Damaged));
    std::fs::write(r.path(), &new).unwrap();
    assert!(r.again().read().unwrap().keys().is_empty());

    // The app was stopped between the file and the keyring: the file is newer, and reads.
    let before = lock(&r.safe.entry).clone();
    let key = r.add(&TestKey::new(), "next");
    *lock(&r.safe.entry) = before;
    let after = r.again();
    assert!(after.read().unwrap().key(key).is_some());
    after.remove_key(key).unwrap();
    assert!(r.again().read().unwrap().keys().is_empty());
}

#[test]
fn without_a_keyring_there_is_no_list() {
    let r = rig();
    r.safe.gone.store(true, Ordering::SeqCst);
    assert_eq!(r.store.read(), Err(Unread::NoKeyring));
    let line = TestKey::new().line();
    let refused = r.store.check_key(&line, "x", NOW).unwrap_err();
    assert_eq!(refused, Unread::NoKeyring.into());
    // It is asked again only when the user does something: every question can be a prompt.
    r.safe.gone.store(false, Ordering::SeqCst);
    assert_eq!(r.store.read(), Err(Unread::NoKeyring));
    assert_eq!(r.safe.asked.load(Ordering::SeqCst), 1);
    r.store.ask_again();
    assert_eq!(r.store.read(), Ok(PrivateList::default()));

    // One that takes nothing: no file is left that it knows nothing of.
    r.safe.full.store(true, Ordering::SeqCst);
    let key = r.store.check_key(&line, "x", NOW).unwrap();
    assert_eq!(r.store.add_key(key), Err(Unread::NoKeyring.into()));
    assert!(!r.store.has_file());
    r.safe.full.store(false, Ordering::SeqCst);
    let key = r.add(&TestKey::new(), "mine");
    r.safe.full.store(true, Ordering::SeqCst);
    assert_eq!(r.store.remove_key(key), Err(Unread::NoKeyring.into()));
    assert!(r.again().read().unwrap().key(key).is_some());
}

#[test]
fn an_id_is_pinned_to_its_first_key() {
    let r = rig();
    let (first, second) = (r.add(&TestKey::new(), "1"), r.add(&TestKey::new(), "2"));
    r.record(0, SHARE, first, "1.0.0").unwrap();
    let other = Err(PrivateError::OtherKey);
    assert_eq!(r.record(0, SHARE, second, "2.0.0"), other);
    assert_eq!(r.record(1, SHARE, second, "2.0.0"), other);
    // Also when nothing of it is on this PC any more, and when its key is gone.
    r.store.free(&slot(0)).unwrap();
    assert_eq!(r.record(0, SHARE, second, "2.0.0"), other);
    r.store.remove_key(first).unwrap();
    assert_eq!(r.record(0, SHARE, second, "2.0.0"), other);
    assert_eq!(
        r.record(0, SHARE, first, "2.0.0"),
        Err(PrivateError::NoSuchKey)
    );
    assert_eq!(r.store.read().unwrap().plugins()[0].key, first);
}

/// A locked keyring can show its prompt for hours. Nobody waits for that, and nothing else asks
/// for another one meanwhile.
#[test]
fn a_keyring_that_waits_for_the_user_holds_nobody_up() {
    let r = rig();
    let key = r.add(&TestKey::new(), "mine");
    let store = Arc::new(r.again());
    r.safe.asked.store(0, Ordering::SeqCst);
    r.safe.set_prompt(true);
    let began = Instant::now();
    assert_eq!(store.read(), Err(Unread::NoKeyring));
    assert!(began.elapsed() < WAIT * 3);
    // Later ones do not wait at all.
    let began = Instant::now();
    for _ in 0..50 {
        assert_eq!(store.read(), Err(Unread::NoKeyring));
    }
    assert!(began.elapsed() < WAIT);
    assert_eq!(r.safe.asked.load(Ordering::SeqCst), 1);

    // The user unlocks it: who had asked is told, also one that says so only now.
    r.safe.set_prompt(false);
    while store.read().is_err() {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(store.read().unwrap().key(key).is_some());
    let (tx, told) = std::sync::mpsc::channel();
    store.on_late_answer(move || tx.send(()).unwrap());
    told.recv_timeout(Duration::from_secs(10)).unwrap();
    assert_eq!(r.safe.asked.load(Ordering::SeqCst), 1);

    // A prompt that is closed: no other one by itself.
    let store = r.again();
    let (tx, told) = std::sync::mpsc::channel();
    store.on_late_answer(move || tx.send(()).unwrap());
    r.safe.set_prompt(true);
    r.safe.gone.store(true, Ordering::SeqCst);
    assert_eq!(store.read(), Err(Unread::NoKeyring));
    r.safe.set_prompt(false);
    told.recv_timeout(Duration::from_secs(10)).unwrap();
    r.safe.gone.store(false, Ordering::SeqCst);
    for _ in 0..3 {
        assert_eq!(store.read(), Err(Unread::NoKeyring));
    }
    assert_eq!(r.safe.asked.load(Ordering::SeqCst), 2);
    store.ask_again();
    assert!(store.read().is_ok());
}

/// A key id is 64 bits that anybody can copy into a key of their own.
#[test]
fn an_id_is_pinned_to_the_whole_key() {
    let r = rig();
    let mine = TestKey::new();
    let twin = mine.twin();
    let key = r.add(&mine, "mine");
    let of = |k: &TestKey| r.store.check_key(&k.line(), "x", NOW);
    assert_eq!(of(&mine).unwrap_err(), PrivateError::KnownKey);
    assert_eq!(of(&twin).unwrap_err(), PrivateError::TwinKey);
    r.record(0, SHARE, key, "1.0.0").unwrap();
    // The real line is gone, and what it signed still knows it.
    r.store.remove_key(key).unwrap();
    assert_eq!(of(&twin).unwrap_err(), PrivateError::TwinKey);
    assert_eq!(r.add(&mine, "again"), key);
    r.record(0, SHARE, key, "1.1.0").unwrap();

    // However it came to the list: the id is not its own.
    let mut list = r.store.read().unwrap();
    list.keys[0].line = twin.line();
    let row = list.plugins()[0].clone();
    assert!(!list.has_key_of(&row));
    let place = list.place_over(&id(SHARE), key, v("2.0.0"), &[]);
    assert_eq!(place, Err(PrivateError::OtherKey));

    // What the dialog shows of the two differs.
    let other = rig();
    let line = |k: &TestKey| other.store.check_key(&k.line(), "x", NOW).unwrap();
    let (a, b) = (line(&mine), line(&twin));
    assert_eq!(a.id, b.id);
    assert_ne!(a.fingerprint(), b.fingerprint());
    assert_eq!((a.fingerprint().len(), b.fingerprint().len()), (79, 79));
}

/// What a list that did not read said is kept, and only the user can overrule it.
#[test]
fn a_row_nobody_vouches_for_can_be_overruled() {
    let r = rig();
    let (mine, theirs) = (TestKey::new(), TestKey::new());
    let key = r.add(&mine, "mine");
    r.record(0, SHARE, key, "1.0.0").unwrap();
    r.record(1, "org.example.two", key, "1.0.0").unwrap();
    // Another program writes a floor and a key that shut the user's own plugins out.
    let text = std::fs::read_to_string(r.path()).unwrap();
    let other_key = KeyId::of_public_key(&theirs.line()).unwrap();
    let (first, second) = text.rsplit_once("[[plugin]]").unwrap();
    let text = format!(
        "{}[[plugin]]{}",
        first.replace("floor = \"1.0.0\"", "floor = \"999.0.0\""),
        second.replace(&key.to_string(), &other_key.to_string()),
    );
    std::fs::write(r.path(), text).unwrap();
    assert_eq!(r.store.read(), Err(Unread::Damaged));
    assert!(r.store.keeps_owner(&slot(0)));
    r.store.start_anew().unwrap();
    assert!(
        r.again()
            .read()
            .unwrap()
            .plugins()
            .iter()
            .all(|p| p.unverified)
    );

    // By default it stands.
    r.add(&mine, "mine");
    let refused = r.record(0, SHARE, key, "1.1.0");
    assert_eq!(refused, Err(PrivateError::LowerVersion));
    let list = r.store.read().unwrap();
    let two = id("org.example.two");
    let other = list.place(&two, key, v("1.1.0"), &[]);
    assert_eq!(other, Err(PrivateError::OtherKey));
    // Overruled, and said so: the same slot, but never what another key's plugin saved.
    let place = list.place_over(&id(SHARE), key, v("1.1.0"), &[]).unwrap();
    assert_eq!((place.slot, place.over), (PRIVATE_SLOTS[0], true));
    let place = list.place_over(&two, key, v("1.1.0"), &[slot(1)]);
    assert_eq!(place, Err(PrivateError::NoFreeSlot));
    let over = |own: &str, version: &str| {
        (r.store).record(&slot(0), &id(own), key, v(version), [7; 32], true, None)
    };
    over(SHARE, "1.1.0").unwrap();
    // The user's answer makes it a row like any other: nothing overrules it again.
    let list = r.again().read().unwrap();
    assert!(!list.in_slot(&slot(0)).unwrap().unverified);
    assert_eq!(over(SHARE, "1.0.9"), Err(PrivateError::LowerVersion));
    let place = list.place_over(&id(SHARE), key, v("1.1.0"), &[]).unwrap();
    assert!(!place.over);
    // A key with the id a false row names can still be added.
    let twin = theirs.twin();
    assert!(r.store.check_key(&twin.line(), "x", NOW).is_ok());

    // Nothing reads: nobody owns what is saved.
    std::fs::write(r.path(), "damaged").unwrap();
    assert!(!r.store.keeps_owner(&slot(0)));
}

#[test]
fn a_reserved_or_compiled_in_id_is_refused() {
    let r = rig_with(Reserved::new([], vec![id("org.example.compiled")]));
    let key = r.add(&TestKey::new(), "mine");
    for own in [
        "tools.starorg.telemetry",
        "tools.starorg.private1",
        "tools.starorg.new",
        "com.voidput.old",
        "org.example.compiled",
    ] {
        assert_eq!(r.store.check_id(&id(own)), Err(PrivateError::ReservedId));
        assert_eq!(
            r.record(0, own, key, "1.0.0"),
            Err(PrivateError::ReservedId)
        );
    }
    assert_eq!(r.record(0, SHARE, key, "1.0.0"), Ok(()));
    for slot in PRIVATE_SLOTS {
        assert!(slot.starts_with(crate::registry::PRIVATE_SLOT_PREFIX));
        assert!(slot.starts_with(BUILT_IN_PREFIX) && is_private_slot(slot));
    }
}

#[test]
fn the_updater_key_and_slot_keys_cannot_be_added() {
    let (updater, row, mine) = (TestKey::new(), TestKey::new(), TestKey::new());
    let (updater_file, row_line) = (
        format!("untrusted comment: made up\n{}\n", updater.line()),
        row.line(),
    );
    let reserved = Reserved::new([updater_file.as_str(), row_line.as_str()], Vec::new());
    // Added before an app release that has the key itself: it counts no more.
    let r = rig();
    r.add(&row, "early");
    r.add(&mine, "mine");
    let store = store(r.dir.path(), &r.safe, reserved);
    let labels: Vec<String> = (store.read().unwrap().keys().iter())
        .map(|k| k.label.clone())
        .collect();
    assert_eq!(labels, ["mine"]);
    for key in [&updater, &row] {
        let e = store.check_key(&key.line(), "x", NOW).unwrap_err();
        assert_eq!(e, PrivateError::StarOrgKey);
    }
    // Another key that claims a compiled-in key's id.
    let raw = crate::package::unbase64(&row.line()).unwrap();
    let mut twin = crate::package::unbase64(&TestKey::new().line()).unwrap();
    twin[2..10].copy_from_slice(&raw[2..10]);
    let e = store.check_key(&crate::testkeys::base64(&twin), "x", NOW);
    assert_eq!(e.unwrap_err(), PrivateError::StarOrgKey);
}

#[test]
fn floor_survives_uninstall_and_key_removal() {
    let r = rig();
    let key = TestKey::new();
    let first = r.add(&key, "mine");
    r.record(0, SHARE, first, "1.5.0").unwrap();
    r.store.free(&slot(0)).unwrap();
    r.store.remove_key(first).unwrap();
    let list = r.again().read().unwrap();
    assert_eq!(list.plugins()[0].floor, v("1.5.0"));
    assert_eq!(list.plugins()[0].slot, None);
    // The same key added again: still not below it.
    r.add(&key, "again");
    assert_eq!(
        r.record(0, SHARE, first, "1.4.9"),
        Err(PrivateError::LowerVersion)
    );
    // And after a list that had to be made anew.
    assert_eq!(r.store.start_anew(), Err(PrivateError::NotDamaged));
    let text = std::fs::read_to_string(r.path()).unwrap();
    std::fs::write(r.path(), text.replace("again", "agaim")).unwrap();
    let secret = lock(&r.safe.entry).clone();
    r.store.start_anew().unwrap();
    assert_ne!(*lock(&r.safe.entry), secret);
    let list = r.again().read().unwrap();
    assert!(list.keys().is_empty());
    assert_eq!(list.plugins()[0].floor, v("1.5.0"));
    r.add(&key, "mine");
    assert_eq!(
        r.record(0, SHARE, first, "1.4.9"),
        Err(PrivateError::LowerVersion)
    );
    // Also when nothing of the old one reads, or it is a folder.
    std::fs::remove_file(r.path()).unwrap();
    std::fs::create_dir(r.path()).unwrap();
    assert_eq!(r.store.read(), Err(Unread::Damaged));
    r.store.start_anew().unwrap();
    assert!(r.again().read().unwrap().plugins().is_empty());
}

#[test]
fn lower_version_is_refused_same_version_is_reviewed() {
    let r = rig();
    let key = r.add(&TestKey::new(), "mine");
    r.record(0, SHARE, key, "1.5.0").unwrap();
    let place = |version| {
        r.store
            .read()
            .unwrap()
            .place(&id(SHARE), key, v(version), &[])
    };
    assert_eq!(place("1.4.9"), Err(PrivateError::LowerVersion));
    let same = Place {
        slot: PRIVATE_SLOTS[0],
        new_owner: false,
        over: false,
    };
    // The same version with other bytes, and a newer one: an update in its own slot.
    assert_eq!(place("1.5.0"), Ok(same));
    assert_eq!(place("2.0.0"), Ok(same));
    let mut hash = [0; 32];
    hash[0] = 9;
    r.store
        .record(&slot(0), &id(SHARE), key, v("1.5.0"), hash, false, None)
        .unwrap();
    assert_eq!(r.store.read().unwrap().plugins()[0].floor_sha256, hash);

    // Another id takes the other slot, a third one finds none.
    let of = |own| {
        r.store
            .read()
            .unwrap()
            .place(&id(own), key, v("1.0.0"), &[])
    };
    let next = of("org.example.two").unwrap();
    assert_eq!((next.slot, next.new_owner), (PRIVATE_SLOTS[1], true));
    r.record(1, "org.example.two", key, "1.0.0").unwrap();
    assert_eq!(of("org.example.three"), Err(PrivateError::NoFreeSlot));
    assert_eq!(
        r.record(0, "org.example.three", key, "1.0.0"),
        Err(PrivateError::NoFreeSlot)
    );
    r.store.free(&slot(0)).unwrap();
    assert_eq!(of("org.example.three").unwrap().slot, PRIVATE_SLOTS[0]);
    // What a lost list left there stays its own.
    let list = r.store.read().unwrap();
    let used = list.place(&id("org.example.three"), key, v("1.0.0"), &[slot(0)]);
    assert_eq!(used, Err(PrivateError::NoFreeSlot));
}
