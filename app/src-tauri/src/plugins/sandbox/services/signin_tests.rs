//! Sign-in and what is kept of it, against a server on this PC, a browser that is a thread and a
//! made-up keyring. Hosts, codes and tokens are made up; nothing leaves this PC.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicUsize, Ordering};

use starorg_plugin_api::manifest::USER_SERVER_HOST;
use starorg_plugin_api::wasm::{HttpRoute, SecretName};

use super::super::secrets::Vault;
use super::super::tests::{ID, Rig, next, slot};
use super::super::{Services, SlotDef};
use super::*;
use crate::plugins::BackendLink;
use crate::tokens::{self, Slot};

const HOST: &str = "api.example.org";
const VERIFIER: &str = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
const CHALLENGE: &str = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";
const CODE: &str = "one-time-zq7";
const TOKEN: &str = "enE3.bWFkZQ.dXA";
const GRANTS: &[&str] = &["net:api.example.org", "sign_in", "secrets:token"];
const OTHER_SLOT: &str = "tools.starorg.othertest";

/// A keyring in memory. `stuck`: it holds what it has and deletes nothing.
#[derive(Default)]
struct FakeKeyring {
    entries: Mutex<BTreeMap<u128, String>>,
    stuck: AtomicBool,
}

impl Keyring for FakeKeyring {
    fn get(&self, slot: Slot) -> Result<String, keyring::Error> {
        let Slot::PluginSecret(id) = slot else {
            panic!("another kind of entry")
        };
        let entry = lock(&self.entries).get(&id).cloned();
        entry.ok_or(keyring::Error::NoEntry)
    }
    fn set(&self, slot: Slot, secret: &str) -> Result<(), keyring::Error> {
        let Slot::PluginSecret(id) = slot else {
            panic!("another kind of entry")
        };
        lock(&self.entries).insert(id, secret.into());
        Ok(())
    }
    fn delete(&self, slot: Slot) -> Result<(), keyring::Error> {
        if self.stuck.load(Ordering::SeqCst) {
            return Err(keyring::Error::NoStorageAccess("made up".into()));
        }
        let Slot::PluginSecret(id) = slot else {
            panic!("another kind of entry")
        };
        lock(&self.entries)
            .remove(&id)
            .map(drop)
            .ok_or(keyring::Error::NoEntry)
    }
    fn absent(&self, _: &keyring::Error) -> bool {
        false
    }
}

/// How the made-up site answers.
#[derive(Clone, Copy, PartialEq)]
enum Page {
    Back,
    /// The user closes it.
    Closed,
}

struct World {
    services: Services,
    keyring: Arc<FakeKeyring>,
    page: Arc<Mutex<Page>>,
    /// Every address the browser was given.
    opened: Arc<Mutex<Vec<String>>>,
    /// Every request the server got, and what it answers.
    asked: Arc<Mutex<Vec<String>>>,
    answer: Arc<Mutex<(u16, String)>>,
    port: Arc<AtomicU16>,
    told: Arc<AtomicUsize>,
    dir: tempfile::TempDir,
}

/// Reads one request and answers it.
fn serve(mut s: TcpStream, asked: &Mutex<Vec<String>>, answer: &Mutex<(u16, String)>) {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        let n = s.read(&mut chunk).unwrap_or(0);
        buf.extend_from_slice(&chunk[..n]);
        let text = String::from_utf8_lossy(&buf).to_string();
        let done = text.split_once("\r\n\r\n").is_some_and(|(head, body)| {
            let len = head
                .lines()
                .find_map(|l| l.strip_prefix("content-length: "));
            body.len() >= len.map_or(0, |n| n.parse().unwrap())
        });
        if done || n == 0 {
            break;
        }
    }
    lock(asked).push(String::from_utf8_lossy(&buf).to_string());
    let (status, body) = lock(answer).clone();
    let _ = write!(
        s,
        "HTTP/1.1 {status} X\r\ncontent-length: {}\r\n\r\n{body}",
        body.len()
    );
}

/// What a checked request says, sent to the server on this PC instead.
fn to_this_pc(port: u16, t: &Ticket) -> Result<HttpAnswer, PostFailure> {
    let r = t.request();
    let body = r.body.clone().unwrap_or_default();
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(
        s,
        "POST {} HTTP/1.1\r\nhost: {}\r\ncontent-length: {}\r\n\r\n{body}",
        r.path,
        r.host,
        body.len()
    )
    .unwrap();
    let mut text = String::new();
    s.read_to_string(&mut text).unwrap();
    let (head, body) = text.split_once("\r\n\r\n").unwrap();
    Ok(HttpAnswer {
        status: head.split(' ').nth(1).unwrap().parse().unwrap(),
        body: body.into(),
    })
}

fn world() -> World {
    let dir = tempfile::tempdir().unwrap();
    let keyring = Arc::new(FakeKeyring::default());
    let page = Arc::new(Mutex::new(Page::Back));
    let opened: Arc<Mutex<Vec<String>>> = Arc::default();
    let browser: Browser = {
        let (page, opened) = (page.clone(), opened.clone());
        Arc::new(move |url| {
            lock(&opened).push(url.into());
            let url = tauri::Url::parse(url).unwrap();
            let q: BTreeMap<String, String> = url.query_pairs().into_owned().collect();
            assert_eq!(q["challenge"], CHALLENGE);
            let (port, state) = (q["port"].clone(), q["state"].clone());
            if *lock(&page) == Page::Back {
                std::thread::spawn(move || {
                    let mut s = TcpStream::connect(format!("127.0.0.1:{port}")).unwrap();
                    write!(
                        s,
                        "GET /api/demo/callback?code={CODE}&state={state} HTTP/1.1\r\n\r\n"
                    )
                    .unwrap();
                    let mut page = String::new();
                    let _ = s.read_to_string(&mut page);
                    assert!(page.starts_with("HTTP/1.1 200"));
                });
            }
            Ok(())
        })
    };
    let parts = SignInParts {
        keyring: keyring.clone(),
        browser,
    };
    let services = Services::new(Some(dir.path().to_path_buf()), BackendLink::default());
    let asked: Arc<Mutex<Vec<String>>> = Arc::default();
    let answer = Arc::new(Mutex::new((200, format!(r#"{{"token":"{TOKEN}"}}"#))));
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    {
        let (asked, answer) = (asked.clone(), answer.clone());
        // Ends with the test's process.
        std::thread::spawn(move || {
            for s in listener.incoming().flatten() {
                serve(s, &asked, &answer);
            }
        });
    }
    World {
        services: services.with_sign_in(Some(parts)),
        keyring,
        page,
        opened,
        asked,
        answer,
        port: Arc::new(AtomicU16::new(port)),
        told: Arc::default(),
        dir,
    }
}

fn at(host: &str) -> SignIn {
    SignIn {
        host: host.into(),
        login: "/auth/login".into(),
        token: "/auth/token".into(),
        callback: "/api/demo/callback".into(),
        token_body: TokenBody::Form,
    }
}

impl World {
    fn rig(&self, slot: &SlotDef, grants: &[&str], at: SignIn) -> Rig {
        let port = self.port.load(Ordering::SeqCst);
        Rig::signing_in(&self.services, slot, grants, Some(at.clone()), |mut all| {
            let i = all.iter().position(|s| s.name() == "sign_in").unwrap();
            let kept = self.services.kept(slot);
            let parts = self.services.sign_in.as_ref().unwrap();
            let own = SignInService::new(
                kept.desk,
                at,
                parts.browser.clone(),
                kept.net,
                kept.usage,
                slot.sent_per_day,
                self.changed(),
            );
            let own = own.with_server(self.services.server(slot));
            all[i] = Box::new(own.sending(Arc::new(move |t| to_this_pc(port, &t))));
            all
        })
    }

    /// Counts what the windows are told.
    fn changed(&self) -> Arc<dyn Fn() + std::marker::Send + Sync> {
        let told = self.told.clone();
        Arc::new(move || {
            told.fetch_add(1, Ordering::SeqCst);
        })
    }

    fn opened(&self) -> usize {
        lock(&self.opened).len()
    }

    fn asked(&self) -> usize {
        lock(&self.asked).len()
    }

    /// From the press to the browser's return.
    fn sign_in(&self, slot: &SlotDef, rig: &mut Rig) {
        self.services.sign_in(slot).unwrap();
        assert!(matches!(&rig.seen()[..], [EventKind::SignIn { .. }]));
        rig.act(vec![open()]);
        assert_eq!(next(rig, 1), [done()]);
    }

    /// All of it, until the token is in the keyring.
    fn connect(&self, slot: &SlotDef, rig: &mut Rig) {
        self.sign_in(slot, rig);
        rig.act(vec![exchange(1, VERIFIER)]);
        assert!(matches!(
            &next(rig, 1)[..],
            [EventKind::Http { status: 200, .. }]
        ));
        rig.act(vec![keep(TOKEN)]);
        until("it is kept", || self.services.is_signed_in(slot));
    }

    fn kept_for(&self, slot: &str, host: &str) -> Option<String> {
        let id = tokens::plugin_secret(&[slot, "token", host]);
        lock(&self.keyring.entries).get(&id).cloned()
    }
}

fn until(what: &str, mut ok: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(20);
    while !ok() {
        assert!(Instant::now() < end, "{what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn open() -> Action {
    Action::SignInOpen {
        challenge: CHALLENGE.into(),
    }
}

fn exchange(id: u32, verifier: &str) -> Action {
    Action::HttpPost {
        id,
        route: HttpRoute::Exchange,
        verifier: Some(Opaque(verifier.into())),
    }
}

fn keep(token: &str) -> Action {
    Action::SecretSet {
        name: SecretName::Token,
        value: Opaque(token.into()),
    }
}

fn refused(id: u32) -> EventKind {
    failed(id, PostFailure::Refused)
}

#[test]
fn sign_in_only_by_the_users_click() {
    let w = world();
    let s = slot(ID, 1 << 20);
    assert_eq!(w.services.sign_in(&s), Err(ClickError::NotRunning));
    *lock(&w.page) = Page::Closed;
    let mut rig = w.rig(&s, GRANTS, at(HOST));
    // The plugin cannot start one, however often it asks.
    assert!(rig.act(vec![open(), open()]).is_empty());
    assert_eq!(rig.control.counts().denied[&("sign_in", "no_click")], 2);
    assert_eq!(w.opened(), 0);

    w.services.sign_in(&s).unwrap();
    let [EventKind::SignIn { random }] = &rig.seen()[..] else {
        panic!("one event")
    };
    assert!(random.0.len() == 64 && random.0.bytes().all(|b| b.is_ascii_hexdigit()));
    // One press, one browser.
    assert!(rig.act(vec![open(), open()]).is_empty());
    until("the browser opens", || w.opened() == 1);
    assert_eq!(rig.control.counts().denied[&("sign_in", "no_click")], 3);
    // Pressed again: the first one is given up without a word, the second one counts.
    *lock(&w.page) = Page::Back;
    w.sign_in(&s, &mut rig);
    assert_eq!(w.opened(), 2);

    // Two minutes later the press is over.
    w.services.sign_in(&s).unwrap();
    rig.pass(OPEN_WITHIN + Duration::from_secs(5));
    assert_eq!(rig.seen().len(), 1);
    assert!(rig.act(vec![open()]).is_empty());
    assert_eq!(
        rig.control.counts().denied[&("sign_in", "click_too_old")],
        1
    );
    assert_eq!(w.opened(), 2);
    rig.stop();
    assert_eq!(w.services.sign_in(&s), Err(ClickError::NotRunning));
    // Nobody serves it a sign-in without the grant.
    let mut rig = w.rig(&s, &["net:api.example.org", "secrets:token"], at(HOST));
    assert_eq!(w.services.sign_in(&s), Err(ClickError::NotRunning));
    rig.stop();
}

/// A press while the plugin waits for the browser, and a stop, close the door on this PC.
#[test]
fn a_stop_ends_the_wait_for_the_browser() {
    let w = world();
    let s = slot(ID, 1 << 20);
    *lock(&w.page) = Page::Closed;
    let mut rig = w.rig(&s, GRANTS, at(HOST));
    w.services.sign_in(&s).unwrap();
    rig.act(vec![open()]);
    until("the browser opens", || w.opened() == 1);
    let url = tauri::Url::parse(&lock(&w.opened)[0]).unwrap();
    let port = url.query_pairs().find(|(k, _)| k == "port").unwrap().1;
    let port: u16 = port.parse().unwrap();
    assert!(TcpStream::connect(("127.0.0.1", port)).is_ok());
    rig.stop();
    until("it closes", || {
        TcpStream::connect(("127.0.0.1", port)).is_err()
    });
}

#[test]
fn sign_in_goes_only_to_a_granted_host() {
    let w = world();
    let s = slot(ID, 1 << 20);
    let not_allowed = not_done(&SignInError::InvalidParams);
    for net in ["net:other.example.org", "net:api.example.org/in/abc/"] {
        let mut rig = w.rig(&s, &[net, "sign_in", "secrets:token"], at(HOST));
        w.services.sign_in(&s).unwrap();
        rig.seen();
        assert_eq!(
            rig.act(vec![open()]),
            std::slice::from_ref(&not_allowed),
            "{net}"
        );
        rig.stop();
    }
    assert_eq!(w.opened(), 0);
    let mut rig = w.rig(&s, GRANTS, at(HOST));
    w.sign_in(&s, &mut rig);
    let url = lock(&w.opened)[0].clone();
    assert!(
        url.starts_with("https://api.example.org/auth/login?port="),
        "{url}"
    );
    rig.act(vec![exchange(7, VERIFIER)]);
    next(&mut rig, 1);
    let sent = lock(&w.asked)[0].clone();
    assert!(
        sent.starts_with("POST /auth/token HTTP/1.1\r\nhost: api.example.org\r\n"),
        "{sent}"
    );
    assert!(w.services.sent_today(&s).0 > 0, "it counts for the day");
    rig.stop();
    // A day that is used up lets no exchange out either.
    let little = slot(OTHER_SLOT, 10);
    let mut rig = w.rig(&little, GRANTS, at(HOST));
    w.sign_in(&little, &mut rig);
    rig.act(vec![exchange(8, VERIFIER)]);
    assert_eq!(w.asked(), 1);
    rig.stop();
}

#[test]
fn exchange_is_once_and_checks_the_verifier() {
    let w = world();
    let s = slot(ID, 1 << 20);
    let mut rig = w.rig(&s, GRANTS, at(HOST));
    // No sign-in waits for one.
    assert_eq!(rig.act(vec![exchange(1, VERIFIER)]), [refused(1)]);
    w.sign_in(&s, &mut rig);
    // A wrong verifier uses it up.
    let wrong = "a".repeat(43);
    assert_eq!(rig.act(vec![exchange(2, &wrong)]), [refused(2)]);
    assert_eq!(rig.act(vec![exchange(3, VERIFIER)]), [refused(3)]);
    assert_eq!(w.asked(), 0);

    w.sign_in(&s, &mut rig);
    lock(&w.asked).clear();
    let refresh = Action::HttpPost {
        id: 4,
        route: HttpRoute::Refresh,
        verifier: None,
    };
    let seen = rig.act(vec![refresh, exchange(5, VERIFIER), exchange(6, VERIFIER)]);
    assert!(seen.contains(&refused(4)) && seen.contains(&refused(6)));
    let answered = |e: &EventKind| matches!(e, EventKind::Http { id: 5, status: 200, body } if body.0.contains(TOKEN));
    if !seen.iter().any(answered) {
        assert!(answered(&next(&mut rig, 1)[0]));
    }
    // The host added the code; the plugin was never told it.
    assert_eq!(w.asked(), 1);
    let sent = lock(&w.asked)[0].clone();
    assert!(
        sent.ends_with(&format!("\r\n\r\ncode={CODE}&verifier={VERIFIER}")),
        "{sent}"
    );
    rig.stop();
}

#[test]
fn secret_set_only_from_the_exchange_answer() {
    let w = world();
    let s = slot(ID, 1 << 20);
    let mut rig = w.rig(&s, GRANTS, at(HOST));
    let not = |rig: &mut Rig, token: &str| {
        let before = rig.control.counts();
        let key = ("secrets", "not_from_the_exchange");
        let before = before.denied.get(&key).copied().unwrap_or(0);
        rig.act(vec![keep(token)]);
        assert_eq!(rig.control.counts().denied[&key], before + 1, "{token}");
    };
    not(&mut rig, TOKEN);
    // An answer that says no is nothing to keep.
    *lock(&w.answer) = (403, format!(r#"{{"token":"{TOKEN}"}}"#));
    w.sign_in(&s, &mut rig);
    rig.act(vec![exchange(1, VERIFIER)]);
    next(&mut rig, 1);
    not(&mut rig, TOKEN);
    rig.pass(Duration::from_secs(61));
    *lock(&w.answer) = (200, format!(r#"{{"user":{{"token":"{TOKEN}"}}}}"#));
    w.sign_in(&s, &mut rig);
    rig.act(vec![exchange(2, VERIFIER)]);
    next(&mut rig, 1);
    // Another one, and a part of the right one.
    not(&mut rig, "YQ.Yg.Yw");
    not(&mut rig, "nE3.bWFkZQ.dXA");
    assert!(!w.services.is_signed_in(&s));
    assert!(lock(&w.keyring.entries).is_empty());
    let changed = rig.changed.load(Ordering::SeqCst);
    rig.act(vec![keep(TOKEN)]);
    until("it is kept", || w.services.is_signed_in(&s));
    until("the row says so", || {
        rig.changed.load(Ordering::SeqCst) > changed
    });
    assert_eq!(w.kept_for(ID, HOST).as_deref(), Some(TOKEN));
    assert_eq!(rig.token(), None, "a start had none yet");
    rig.stop();
    let mut rig = w.rig(&s, GRANTS, at(HOST));
    assert_eq!(rig.token().as_deref(), Some(TOKEN));
    // The answer went with the instance.
    not(&mut rig, TOKEN);
    // The plugin can give it up.
    let delete = Action::SecretDelete {
        name: SecretName::Token,
    };
    rig.act(vec![delete]);
    until("it is gone", || !w.services.is_signed_in(&s));
    assert!(lock(&w.keyring.entries).is_empty());
    // Six a minute, refused or not.
    let many = vec![keep(TOKEN); 8];
    rig.act(many);
    assert!(rig.control.counts().denied[&("secrets", "rate_limited")] >= 2);
    rig.stop();
    // Without the grant, or with the host switched off, it is not handed out.
    w.services.kept(&s).vault.unwrap().put(HOST, TOKEN);
    for grants in [
        &["net:api.example.org", "sign_in"][..],
        &["net:other.example.org", "sign_in", "secrets:token"],
    ] {
        let mut rig = w.rig(&s, grants, at(HOST));
        assert_eq!(rig.token(), None, "{grants:?}");
        rig.stop();
    }
}

#[test]
fn sign_out_works_with_the_plugin_stopped() {
    let w = world();
    let s = slot(ID, 1 << 20);
    let mut rig = w.rig(&s, GRANTS, at(HOST));
    w.connect(&s, &mut rig);
    rig.stop();
    w.services.sign_out(&s).unwrap();
    assert!(!w.services.is_signed_in(&s));
    assert!(lock(&w.keyring.entries).is_empty());
    let mut rig = w.rig(&s, GRANTS, at(HOST));
    assert_eq!(rig.token(), None);
    // With nothing kept it is a yes too.
    w.services.sign_out(&s).unwrap();

    // Between the browser's return and the exchange: that sign-in is over.
    w.sign_in(&s, &mut rig);
    let before = w.asked();
    w.services.sign_out(&s).unwrap();
    assert_eq!(rig.act(vec![exchange(1, VERIFIER)]), [refused(1)]);
    assert_eq!(w.asked(), before);

    // A keyring that keeps it: said, and the plugin does not get it all the same.
    w.connect(&s, &mut rig);
    rig.stop();
    w.keyring.stuck.store(true, Ordering::SeqCst);
    let why = w.services.sign_out(&s).unwrap_err();
    assert!(!why.contains(TOKEN) && !why.contains(HOST), "{why}");
    let mut rig = w.rig(&s, GRANTS, at(HOST));
    assert_eq!(rig.token(), None);
    assert!(w.services.is_signed_in(&s), "it can be tried again");
    w.keyring.stuck.store(false, Ordering::SeqCst);
    w.services.sign_out(&s).unwrap();
    assert!(lock(&w.keyring.entries).is_empty());
    // And a new sign-in counts again.
    w.connect(&s, &mut rig);
    rig.stop();
    let mut rig = w.rig(&s, GRANTS, at(HOST));
    assert_eq!(rig.token().as_deref(), Some(TOKEN));
    rig.stop();
}

#[test]
fn secrets_are_per_slot_and_host() {
    let w = world();
    let (a, b) = (slot(ID, 1 << 20), slot(OTHER_SLOT, 1 << 20));
    let mut rig = w.rig(&a, GRANTS, at(HOST));
    w.connect(&a, &mut rig);
    rig.stop();
    // The other plugin signs in at the same host and has nothing of it.
    let mut rig = w.rig(&b, GRANTS, at(HOST));
    assert_eq!(rig.token(), None);
    assert!(!w.services.is_signed_in(&b));
    rig.stop();
    w.services.kept(&b).vault.unwrap().put(HOST, "YQ.Yg.Yw");
    w.services.sign_out(&b).unwrap();
    assert_eq!(w.kept_for(ID, HOST).as_deref(), Some(TOKEN));

    // A new version that signs in elsewhere gets nothing, and what was kept goes.
    let other = "other.example.org";
    let grants = ["net:other.example.org", "sign_in", "secrets:token"];
    let mut rig = w.rig(&a, &grants, at(other));
    assert_eq!(rig.token(), None);
    assert!(lock(&w.keyring.entries).is_empty());
    assert!(!w.services.is_signed_in(&a));
    rig.stop();

    let ids = [
        tokens::plugin_secret(&[ID, "token", HOST]),
        tokens::plugin_secret(&[OTHER_SLOT, "token", HOST]),
        tokens::plugin_secret(&[ID, "token", other]),
        tokens::plugin_secret(&[ID, "other", HOST]),
    ];
    let all: std::collections::BTreeSet<u128> = ids.into();
    assert_eq!(all.len(), ids.len());
}

/// Spec 22.15.13: the sign-in goes to the address the user entered, and no other address ever gets
/// what was kept for it.
#[test]
fn a_sign_in_at_the_users_server_is_for_that_address_alone() {
    const ONE: &str = "one.users.example.org";
    const TWO: &str = "two.users.example.org";
    const USERS: &[&str] = &["user_server", "sign_in", "secrets:token"];
    let w = world();
    let s = slot(ID, 1 << 20);
    let at = || at(USER_SERVER_HOST);
    let set = |host: &str| {
        let address = ServerAddress::parse(host).unwrap();
        w.services.set_server(&s, Some(&address))
    };
    // No address: nothing opens, nothing is sent, and the plugin runs on.
    let mut rig = w.rig(&s, USERS, at());
    w.services.sign_in(&s).unwrap();
    rig.seen();
    let opened = rig.act(vec![open()]);
    assert_eq!(opened, [not_done(&SignInError::InvalidParams)]);
    assert_eq!(rig.act(vec![exchange(1, VERIFIER)]), [refused(1)]);
    rig.act(vec![keep(TOKEN)]);
    rig.stop();
    assert_eq!((w.opened(), w.asked()), (0, 0));

    set(ONE).unwrap();
    let mut rig = w.rig(&s, USERS, at());
    w.connect(&s, &mut rig);
    let url = lock(&w.opened)[0].clone();
    let login = format!("https://{ONE}/auth/login?port=");
    assert!(url.starts_with(&login), "{url}");
    assert!(lock(&w.asked)[0].contains(&format!("\r\nhost: {ONE}\r\n")));
    until("it is kept for that address", || {
        w.kept_for(ID, ONE).as_deref() == Some(TOKEN)
    });
    rig.stop();
    let told = [rig.told(), lock(&rig.audit).join("\n")];
    assert!(
        told.iter().all(|t| !t.contains("users.example")),
        "{told:?}"
    );
    // The same address once more changes nothing.
    set(ONE).unwrap();
    let mut rig = w.rig(&s, USERS, at());
    assert_eq!(rig.token().as_deref(), Some(TOKEN));
    rig.stop();

    // Another one: what was kept is gone before it is there.
    set(TWO).unwrap();
    assert!(!w.services.is_signed_in(&s));
    assert!(lock(&w.keyring.entries).is_empty());
    let mut rig = w.rig(&s, USERS, at());
    assert_eq!(rig.token(), None);
    // A sign-in that is under way ends with the address.
    w.sign_in(&s, &mut rig);
    let asked = w.asked();
    set(ONE).unwrap();
    assert_eq!(rig.act(vec![exchange(2, VERIFIER)]), [refused(2)]);
    assert_eq!(w.asked(), asked);
    rig.stop();

    // A keyring that deletes nothing: it is said without the address, and still nobody gets it.
    let mut rig = w.rig(&s, USERS, at());
    w.connect(&s, &mut rig);
    rig.stop();
    w.keyring.stuck.store(true, Ordering::SeqCst);
    let why = set(TWO).unwrap_err();
    assert!(
        !why.contains("users.example") && !why.contains(TOKEN),
        "{why}"
    );
    assert!(w.services.server(&s).is_some());
    let mut rig = w.rig(&s, USERS, at());
    assert_eq!(rig.token(), None);
    rig.stop();
    w.keyring.stuck.store(false, Ordering::SeqCst);

    // Even when the address changed behind the app's back: the sign-in is its host's.
    set(ONE).unwrap();
    w.services.kept(&s).vault.unwrap().put(ONE, TOKEN);
    let file = w.dir.path().join(format!("plugins/servers/{ID}.txt"));
    std::fs::write(&file, TWO).unwrap();
    let mut rig = w.rig(&s, USERS, at());
    assert_eq!(rig.token(), None);
    assert!(lock(&w.keyring.entries).is_empty());
    rig.stop();

    // Taken away: the sign-in goes with it.
    w.services.kept(&s).vault.unwrap().put(TWO, TOKEN);
    w.services.set_server(&s, None).unwrap();
    assert!(!file.exists() && lock(&w.keyring.entries).is_empty());
}

/// The list of entries does not read: what the app knows of is deleted, and it is said once.
#[test]
fn a_damaged_list_of_entries_is_said_once() {
    let w = world();
    let s = slot(ID, 1 << 20);
    let vault = w.services.kept(&s).vault.unwrap();
    vault.put(HOST, TOKEN);
    let list = w.dir.path().join(format!("plugins/secrets/{ID}.json"));
    let text = std::fs::read_to_string(&list).unwrap();
    assert!(!text.contains("example") && !text.contains(TOKEN), "{text}");
    std::fs::write(&list, "not a list").unwrap();
    assert!(w.services.is_signed_in(&s));
    assert!(vault.forget().is_err());
    assert!(lock(&w.keyring.entries).is_empty());
    assert!(!list.exists());
    vault.forget().unwrap();
}

/// The keyring does not delete what the user signed out of. The next start of the app hands out
/// nothing either, and deletes it when the keyring lets it.
#[test]
fn a_sign_out_outlasts_a_restart() {
    let keyring = Arc::new(FakeKeyring::default());
    let dir = tempfile::tempdir().unwrap();
    let again = || Vault::new(ID, Some(dir.path().into()), keyring.clone());
    let entries = || lock(&keyring.entries).len();
    let v = again();
    v.put(HOST, TOKEN);
    assert_eq!(again().load(HOST).as_deref(), Some(TOKEN));
    keyring.stuck.store(true, Ordering::SeqCst);
    assert!(v.forget().is_err());
    for _ in 0..2 {
        let v = again();
        assert_eq!(v.load(HOST), None);
        assert!(v.has_any() && entries() == 1, "it can be tried again");
    }
    keyring.stuck.store(false, Ordering::SeqCst);
    let v = again();
    assert_eq!(v.load(HOST), None);
    assert!(!v.has_any() && entries() == 0);

    // A new sign-in, and only that, ends it.
    v.put(HOST, TOKEN);
    keyring.stuck.store(true, Ordering::SeqCst);
    assert!(v.forget().is_err());
    let v = again();
    v.put(HOST, "YQ.Yg.Yw");
    assert_eq!(v.load(HOST).as_deref(), Some("YQ.Yg.Yw"));
    assert_eq!(again().load(HOST).as_deref(), Some("YQ.Yg.Yw"));
}

/// The page shows how far a sign-in is, and is told of every step that ends it.
#[test]
fn the_page_is_told_how_a_sign_in_ends() {
    let w = world();
    let s = slot(ID, 1 << 20);
    let mut rig = w.rig(&s, GRANTS, at(HOST));
    let phase = || w.services.sign_in_phase(&s);
    let told = || w.told.load(Ordering::SeqCst);
    assert_eq!(phase(), SignInPhase::None);
    w.sign_in(&s, &mut rig);
    assert_eq!((phase(), told()), (SignInPhase::Waiting, 0));
    // The host says no.
    *lock(&w.answer) = (401, "{}".into());
    rig.act(vec![exchange(1, VERIFIER)]);
    next(&mut rig, 1);
    assert_eq!((phase(), told()), (SignInPhase::Refused, 1));
    // Pressed again, and kept.
    *lock(&w.answer) = (200, format!(r#"{{"token":"{TOKEN}"}}"#));
    w.connect(&s, &mut rig);
    until("it is over", || phase() == SignInPhase::None);
    // An exchange nobody can carry out.
    w.sign_in(&s, &mut rig);
    rig.act(vec![exchange(2, "short")]);
    until("it is told", || told() == 2);
    assert_eq!(phase(), SignInPhase::Failed);
    // Disconnect and a stop leave nothing of it.
    w.services.sign_out(&s).unwrap();
    assert_eq!(phase(), SignInPhase::None);
    w.services.sign_in(&s).unwrap();
    assert_eq!(phase(), SignInPhase::Waiting);
    rig.stop();
    assert_eq!(phase(), SignInPhase::None);
}

/// A change that a later one overtook is not made: no sign-in comes back after Disconnect.
#[test]
fn an_overtaken_change_is_not_made() {
    let keyring = Arc::new(FakeKeyring::default());
    let dir = tempfile::tempdir().unwrap();
    let v = Vault::new(ID, Some(dir.path().into()), keyring.clone());
    v.put_after(HOST, TOKEN, || v.forget().unwrap());
    assert!(lock(&keyring.entries).is_empty());
    assert!(!v.has_any());
    // Nor one whose check was over when the user pressed Disconnect.
    let seen = v.asked_so_far();
    v.forget().unwrap();
    assert_eq!(v.change_after(seen), None);
    assert!(v.change_after(v.asked_so_far()).is_some());
}

#[test]
fn no_secret_in_debug_or_audit() {
    let w = world();
    let s = slot(ID, 1 << 20);
    let mut rig = w.rig(&s, GRANTS, at(HOST));
    w.sign_in(&s, &mut rig);
    rig.act(vec![exchange(1, VERIFIER)]);
    let answer = next(&mut rig, 1);
    let actions = [exchange(1, VERIFIER), keep(TOKEN)];
    rig.act(vec![keep("YQ.Yg.Yw"), keep(TOKEN)]);
    until("it is kept", || w.services.is_signed_in(&s));
    w.keyring.stuck.store(true, Ordering::SeqCst);
    let why = w.services.sign_out(&s).unwrap_err();
    let state = lock(&w.opened)[0].clone();
    let state = state.split_once("state=").unwrap().1;
    let state = state.split('&').next().unwrap();
    let mut texts = vec![
        format!("{answer:?}"),
        format!("{actions:?}"),
        format!("{:?}", rig.control.counts()),
        lock(&rig.audit).join("\n"),
        why,
    ];
    assert!(texts[3].contains("not_from_the_exchange"));
    for e in std::fs::read_dir(w.dir.path().join("plugins/secrets")).unwrap() {
        let path = e.unwrap().path();
        texts.push(format!("{path:?}"));
        texts.push(std::fs::read_to_string(path).unwrap());
    }
    for text in texts {
        for secret in [TOKEN, CODE, VERIFIER, state, HOST] {
            assert!(!text.contains(secret), "{text}");
        }
    }
    rig.stop();
}
