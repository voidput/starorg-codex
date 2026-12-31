//! Against a made-up portal on a private bus (`dbus-daemon`; without one the test says so and
//! passes): never the desktop's own.

use super::*;
use std::process::{Child, Command, Stdio};

fn props(of: &[(&str, &str)]) -> PropMap {
    options(of)
}

fn signal(path: &str, iface: &str, member: &str) -> Message {
    let mut m = Message::new_signal(path, iface, member).unwrap();
    m.set_serial(7);
    m
}

const S: &str = "/org/freedesktop/portal/desktop/session/1_2/starorg_keys";

#[test]
fn only_our_session_and_our_actions_count() {
    let ours = Path::from(S);
    let key = |member, session: &str, id: &str| {
        let m = signal(OBJECT, SHORTCUTS, member)
            .append3(Path::from(session.to_owned()), id, 5u64)
            .append1(PropMap::new());
        event(&m, &ours)
    };
    assert_eq!(
        key("Activated", S, "overlay-toggle"),
        Some(Event::Key(Action::OverlayToggle, true))
    );
    assert_eq!(
        key("Deactivated", S, "overlay-build"),
        Some(Event::Key(Action::OverlayBuild, false))
    );
    assert_eq!(key("Activated", "/other", "overlay-toggle"), None);
    assert_eq!(key("Activated", S, "self-destruct"), None);
    assert_eq!(
        event(&signal(S, SESSION, "Closed"), &ours),
        Some(Event::Closed)
    );
    assert_eq!(event(&signal("/other", SESSION, "Closed"), &ours), None);
    let list = vec![
        (
            "overlay-toggle".to_owned(),
            props(&[("description", "x"), ("trigger_description", "Meta+O")]),
        ),
        (
            "overlay-build".to_owned(),
            props(&[("trigger_description", "")]),
        ),
        (
            "unknown".to_owned(),
            props(&[("trigger_description", "F1")]),
        ),
    ];
    let m = signal(OBJECT, SHORTCUTS, "ShortcutsChanged").append2(Path::from(S), list);
    let Some(Event::Changed(k)) = event(&m, &ours) else {
        panic!("not read");
    };
    assert_eq!(k.len(), 2);
    assert_eq!(k[&Action::OverlayToggle].shown.as_deref(), Some("Meta+O"));
    assert_eq!(k[&Action::OverlayBuild].shown, None);
}

#[test]
fn an_answer_belongs_to_its_request() {
    let r = Path::from("/req/1");
    let m = |path, code: u32| signal(path, REQUEST, "Response").append2(code, props(&[("a", "b")]));
    assert!(response(&m("/req/2", 0), &r).is_none());
    assert!(matches!(response(&m("/req/1", 0), &r), Some(Ok(p)) if p.len() == 1));
    assert!(matches!(
        response(&m("/req/1", 1), &r),
        Some(Err(End::Refused))
    ));
    assert!(matches!(
        response(&m("/req/1", 2), &r),
        Some(Err(End::Failed(_)))
    ));
}

struct Bus(Child, String);
impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn bus() -> Option<Bus> {
    use std::io::BufRead;
    let mut c = Command::new("dbus-daemon")
        .args(["--session", "--nofork", "--print-address=1"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut line = String::new();
    std::io::BufReader::new(c.stdout.take()?)
        .read_line(&mut line)
        .ok()?;
    Some(Bus(c, line.trim().to_owned()))
}

fn connect(at: &str) -> Channel {
    let mut c = Channel::open_private(at).unwrap();
    c.register().unwrap();
    c
}

/// Answers as the portal does, until its session is closed: every call it got, by name.
fn portal(c: Channel, answer: u32) -> std::thread::JoinHandle<Vec<String>> {
    let name = Message::new_method_call(
        "org.freedesktop.DBus",
        "/",
        "org.freedesktop.DBus",
        "RequestName",
    )
    .unwrap()
    .append2(DEST, 0u32);
    c.send_with_reply_and_block(name, DEADLINE).unwrap();
    std::thread::spawn(move || {
        let mut seen = Vec::new();
        let end = Instant::now() + Duration::from_secs(20);
        while Instant::now() < end {
            let Ok(Some(m)) = c.blocking_pop_message(LOOK) else {
                continue;
            };
            let (Some(member), Some(to)) = (
                m.member().map(|x| x.to_string()),
                m.sender().map(|x| x.to_string()),
            ) else {
                continue;
            };
            let send = |s: Message| {
                let mut s = s;
                s.set_destination(Some(to.as_str().into()));
                c.send(s).unwrap();
            };
            match member.as_str() {
                "Register" => {
                    let id: String = m.read1().unwrap();
                    seen.push(format!("Register {id}"));
                    let known = id == "starorg-codex-app-handler";
                    let e = "org.freedesktop.portal.Error.Failed";
                    c.send(if known {
                        m.method_return()
                    } else {
                        m.error(&e.into(), c"no file")
                    })
                    .unwrap();
                }
                "CreateSession" => {
                    seen.push(member);
                    c.send(m.method_return().append1(Path::from("/req/1")))
                        .unwrap();
                    send(
                        signal("/req/1", REQUEST, "Response")
                            .append2(0u32, props(&[("session_handle", S)])),
                    );
                }
                "Get" => {
                    c.send(m.method_return().append1(Variant(2u32))).unwrap();
                }
                "BindShortcuts" => {
                    let (_, list): (Path, Vec<(String, PropMap)>) = m.read2().unwrap();
                    for (id, p) in &list {
                        seen.push(format!(
                            "{id} {}",
                            p.get("preferred_trigger")
                                .and_then(|t| t.as_str())
                                .unwrap_or("-")
                        ));
                    }
                    c.send(m.method_return().append1(Path::from("/req/2")))
                        .unwrap();
                    let mut r = PropMap::new();
                    let shown = vec![(
                        "overlay-toggle".to_owned(),
                        props(&[("trigger_description", "Meta+O")]),
                    )];
                    r.insert("shortcuts".into(), Variant(Box::new(shown)));
                    send(signal("/req/2", REQUEST, "Response").append2(answer, r));
                    if answer == 0 {
                        send(
                            signal(OBJECT, SHORTCUTS, "Activated")
                                .append3(Path::from(S), "overlay-toggle", 5u64)
                                .append1(PropMap::new()),
                        );
                    }
                }
                "ConfigureShortcuts" => {
                    seen.push(member);
                    c.send(m.method_return()).unwrap();
                }
                "Close" => {
                    seen.push(member);
                    c.send(m.method_return()).unwrap();
                    c.flush();
                    return seen;
                }
                _ => {}
            }
        }
        seen
    })
}

/// How it ended, the calls the portal got, the actions run.
type Held = (Result<(), End>, Vec<String>, Vec<Action>);

/// [`hold`] over a bus of our own.
fn held(answer: u32, then: impl FnOnce(&crate::hotkeys::Host, &Sender<()>)) -> Option<Held> {
    use crate::hotkeys::{Hooks, Host, keys};
    let Some(bus) = bus() else {
        eprintln!("skipped: no dbus-daemon here");
        return None;
    };
    let portal = portal(connect(&bus.1), answer);
    let host = Host::default();
    let ran = std::sync::Arc::new(Mutex::new(Vec::new()));
    let to = ran.clone();
    host.attach(
        None,
        Hooks {
            act: Box::new(move |a| super::super::lock(&to).push(a)),
            changed: Box::new(|| {}),
            refused: Box::new(|| {}),
        },
    );
    let back = Back {
        shared: std::sync::Arc::downgrade(&host.0),
        n: 0,
    };
    let (tx, rx) = channel();
    let at = bus.1.clone();
    let t = std::thread::spawn(move || {
        hold_on(|| Ok(connect(&at)), &keys(&Default::default()), &back, &rx)
    });
    then(&host, &tx);
    drop(tx);
    let end = t.join().unwrap();
    let ran = super::super::lock(&ran).clone();
    Some((end, portal.join().unwrap(), ran))
}

fn until(what: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(10);
    while !what() {
        assert!(Instant::now() < end, "never came");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn a_session_names_the_app_binds_the_keys_and_closes() {
    let got = held(0, |host, tx| {
        until(|| host.live().state == State::On);
        let live = host.live();
        assert!(live.can_configure);
        assert_eq!(
            live.keys[&Action::OverlayToggle].shown.as_deref(),
            Some("Meta+O")
        );
        tx.send(()).unwrap();
        std::thread::sleep(LOOK * 3);
    });
    let Some((end, seen, ran)) = got else { return };
    assert!(end.is_ok());
    assert_eq!(ran, [Action::OverlayToggle]);
    assert_eq!(
        seen,
        [
            "Register starorg-codex-app",
            "Register tools.starorg.codex",
            "Register starorg-codex-app-handler",
            "CreateSession",
            "overlay-toggle CTRL+ALT+o",
            "overlay-build CTRL+ALT+b",
            "overlay-editor CTRL+ALT+e",
            "ConfigureShortcuts",
            "Close",
        ]
    );
}

#[test]
fn a_no_in_the_desktops_window_is_told_apart_from_a_failure() {
    let Some((end, seen, ran)) = held(1, |_, _| std::thread::sleep(LOOK * 4)) else {
        return;
    };
    assert!(matches!(end, Err(End::Refused)));
    assert!(ran.is_empty() && seen.last().is_some_and(|s| s == "Close"));
}
