//! The WebSocket service, the address check on every connection and the TLS name against
//! in-process servers on 127.0.0.1 only (no real relay, no network beyond loopback; names are
//! answered by a stub resolver). Synthetic values only.

use futures_util::{SinkExt, StreamExt};
use starorg_plugin_net::rooms::RoomCheck;
use starorg_plugin_net::ws::{AUTH_CLOSE, FINAL_CLOSES};
use starorg_plugin_net::{
    CheckError, Confirmed, FinalCloseLocks, OpenRefused, Policy, Post, PostFailure, PostService,
    Refusal, Resolve, SendRefused, SystemResolver, WsEvent, WsFailure, WsMode, WsOpen, WsService,
    check_target,
};
use starorg_share::rooms::{OTHER_ROOM, OTHER_ROOM_REASON, RoomId};
use starorg_share::secret::tests::fake_token;
use starorg_share::{ClientToken, RelayAddress};
use std::net::IpAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::AsyncReadExt;
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use tokio::time::{Instant, timeout};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::CloseFrame;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;

const ID: &str = "0123456789abcdef0123456789abcdef";
const WAIT: Duration = Duration::from_secs(5);

/// What the server does on each connection.
#[derive(Clone, Default)]
struct Script {
    /// Hold the TCP connection this long before the upgrade.
    hold: Option<Duration>,
    /// Text sent right after the upgrade.
    send: Vec<String>,
    /// Then close with this code and reason (otherwise read until the client goes).
    close: Option<(u16, String)>,
}

struct Server {
    port: u16,
    conns: Arc<AtomicUsize>,
    /// Every text message received ("ping" for a ping), from all connections.
    got: mpsc::UnboundedReceiver<String>,
    /// When each connection ended, seen from the server.
    ended: mpsc::UnboundedReceiver<Instant>,
}

async fn server(script: Script) -> Server {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = l.local_addr().unwrap().port();
    let conns = Arc::new(AtomicUsize::new(0));
    let (tx, got) = mpsc::unbounded_channel();
    let (end_tx, ended) = mpsc::unbounded_channel();
    let c2 = conns.clone();
    tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = l.accept().await else {
                return;
            };
            c2.fetch_add(1, Ordering::SeqCst);
            let (tx, end_tx, script) = (tx.clone(), end_tx.clone(), script.clone());
            tokio::spawn(async move {
                if let Some(h) = script.hold {
                    tokio::time::sleep(h).await;
                }
                let Ok(mut ws) = tokio_tungstenite::accept_async(stream).await else {
                    let _ = end_tx.send(Instant::now());
                    return;
                };
                for t in &script.send {
                    let _ = ws.send(Message::text(t.clone())).await;
                }
                if let Some((code, reason)) = &script.close {
                    let _ = ws
                        .send(Message::Close(Some(CloseFrame {
                            code: CloseCode::from(*code),
                            reason: reason.clone().into(),
                        })))
                        .await;
                    // Wait for the client's answer to the close.
                    let _ = timeout(WAIT, ws.next()).await;
                } else {
                    while let Some(Ok(m)) = ws.next().await {
                        match m {
                            Message::Text(t) => {
                                let _ = tx.send(t.as_str().to_string());
                            }
                            Message::Ping(_) => {
                                let _ = tx.send("ping".into());
                            }
                            Message::Close(_) => break,
                            _ => {}
                        }
                    }
                }
                let _ = end_tx.send(Instant::now());
            });
        }
    });
    Server {
        port,
        conns,
        got,
        ended,
    }
}

fn loopback() -> Policy {
    Policy {
        confirmed: Confirmed {
            private: false,
            loopback: true,
        },
        own_ports: Vec::new(),
        ..Policy::default()
    }
}

fn open_req(port: u16, mode: WsMode) -> WsOpen {
    WsOpen {
        relay: RelayAddress::parse_setting(&format!("ws://127.0.0.1:{port}")).unwrap(),
        room: "night-ops".into(),
        mode,
        policy: loopback(),
    }
}

fn service(locks: &Arc<FinalCloseLocks>) -> WsService {
    WsService::new(Arc::new(SystemResolver), Arc::clone(locks))
}

async fn next(rx: &mut mpsc::Receiver<WsEvent>) -> Option<WsEvent> {
    timeout(WAIT, rx.recv()).await.expect("no event in time")
}

/// Every event until the receiver ends.
async fn drain(rx: &mut mpsc::Receiver<WsEvent>) -> Vec<WsEvent> {
    let mut all = Vec::new();
    while let Some(e) = next(rx).await {
        all.push(e);
    }
    all
}

/// A resolver that answers from a queue, then repeats its last answer; counts lookups.
struct Stub {
    answers: Mutex<(Vec<Vec<IpAddr>>, Vec<IpAddr>)>,
    asked: AtomicUsize,
}

impl Stub {
    fn new(answers: &[&[&str]]) -> Arc<Self> {
        let parse = |a: &[&str]| a.iter().map(|s| s.parse().unwrap()).collect::<Vec<_>>();
        Arc::new(Self {
            answers: Mutex::new((answers.iter().rev().map(|a| parse(a)).collect(), Vec::new())),
            asked: AtomicUsize::new(0),
        })
    }
}

impl Resolve for Stub {
    fn lookup(&self, _host: &str, _port: u16) -> std::io::Result<Vec<IpAddr>> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        let mut g = self.answers.lock().unwrap();
        if let Some(next) = g.0.pop() {
            g.1 = next;
        }
        Ok(g.1.clone())
    }
}

#[tokio::test]
async fn ws_open_in_idle() {
    let s = server(Script::default()).await;
    let locks = Arc::new(FinalCloseLocks::new());
    let svc = service(&locks);
    assert_eq!(
        svc.open(open_req(s.port, WsMode::Idle)).unwrap_err(),
        OpenRefused::Idle
    );
    let mut rx = svc.open(open_req(s.port, WsMode::Publish)).unwrap();
    assert_eq!(
        svc.open(open_req(s.port, WsMode::Publish)).unwrap_err(),
        OpenRefused::AlreadyOpen
    );
    assert_eq!(next(&mut rx).await, Some(WsEvent::Open));
    assert_eq!(s.conns.load(Ordering::SeqCst), 1);
    // The path is always /ws (the server would refuse nothing, so look at the URL used).
    assert_eq!(
        open_req(s.port, WsMode::Publish).relay.ws_url(),
        format!("ws://127.0.0.1:{}/ws", s.port)
    );
    svc.stop();
}

#[tokio::test]
async fn ws_send_after_stop() {
    let mut s = server(Script::default()).await;
    let locks = Arc::new(FinalCloseLocks::new());
    let svc = service(&locks);
    let mut rx = svc.open(open_req(s.port, WsMode::Publish)).unwrap();
    // Not upgraded yet: nothing can be sent.
    assert_eq!(svc.send("early".into()), Err(SendRefused::NotOpen));
    assert_eq!(next(&mut rx).await, Some(WsEvent::Open));
    svc.send("hello".into()).unwrap();
    assert_eq!(timeout(WAIT, s.got.recv()).await.unwrap().unwrap(), "hello");

    // Queue some, then stop: the socket goes at once, nothing more is sent.
    for i in 0..5 {
        let _ = svc.send(format!("queued {i}"));
    }
    let t0 = Instant::now();
    svc.stop();
    assert!(!svc.is_open());
    assert_eq!(svc.send("after".into()), Err(SendRefused::NotOpen));
    let ended = timeout(WAIT, s.ended.recv()).await.unwrap().unwrap();
    assert!(ended - t0 < Duration::from_millis(500), "{:?}", ended - t0);
    // The event stream ends with the stop.
    assert_eq!(next(&mut rx).await, None);
    let mut late = Vec::new();
    while let Ok(m) = s.got.try_recv() {
        late.push(m);
    }
    assert!(late.iter().all(|m| m.starts_with("queued")), "{late:?}");
    assert!(!late.iter().any(|m| m == "after"));

    // A stop while the connection is being made: it is abandoned, nothing goes out.
    let mut s = server(Script {
        hold: Some(Duration::from_millis(600)),
        ..Script::default()
    })
    .await;
    let svc = service(&locks);
    let mut rx = svc.open(open_req(s.port, WsMode::Publish)).unwrap();
    let t0 = Instant::now();
    while s.conns.load(Ordering::SeqCst) == 0 {
        assert!(t0.elapsed() < WAIT);
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    svc.stop();
    assert_eq!(svc.send("hello".into()), Err(SendRefused::NotOpen));
    assert_eq!(next(&mut rx).await, None);
    let _ = timeout(WAIT, s.ended.recv()).await;
    assert!(
        s.got.try_recv().is_err(),
        "something was sent after the stop"
    );
}

#[tokio::test]
async fn a_view_socket_carries_one_message() {
    let mut s = server(Script::default()).await;
    let locks = Arc::new(FinalCloseLocks::new());
    let svc = service(&locks);
    let mut rx = svc.open(open_req(s.port, WsMode::View)).unwrap();
    assert_eq!(next(&mut rx).await, Some(WsEvent::Open));
    assert_eq!(svc.send("x".repeat(8 * 1024 + 1)), Err(SendRefused::TooBig));
    svc.send("x".repeat(8 * 1024)).unwrap();
    assert_eq!(svc.send("second".into()), Err(SendRefused::ViewSpent));
    assert_eq!(
        timeout(WAIT, s.got.recv()).await.unwrap().unwrap().len(),
        8 * 1024
    );
    svc.stop();

    // Publish: 64 KiB and 60 a second.
    let mut s = server(Script::default()).await;
    let svc = service(&locks);
    let mut rx = svc.open(open_req(s.port, WsMode::Publish)).unwrap();
    assert_eq!(next(&mut rx).await, Some(WsEvent::Open));
    assert_eq!(
        svc.send("x".repeat(64 * 1024 + 1)),
        Err(SendRefused::TooBig)
    );
    svc.send("x".repeat(64 * 1024)).unwrap();
    let mut sent = 1;
    let refused = loop {
        match svc.send("m".into()) {
            Ok(()) => sent += 1,
            Err(e) => break e,
        }
        assert!(sent <= 60);
    };
    assert_eq!((sent, refused), (60, SendRefused::RateLimited));
    for _ in 0..60 {
        timeout(WAIT, s.got.recv()).await.unwrap().unwrap();
    }
    svc.stop();
}

/// Spec section 16, `no_reopen_after_a_final_close` (the service's half).
#[tokio::test]
async fn no_reopen_after_a_final_close() {
    let locks = Arc::new(FinalCloseLocks::new());
    for code in FINAL_CLOSES {
        let s = server(Script {
            send: vec![r#"{"op":"welcome","caps":[]}"#.into()],
            close: Some((code, "planted reason from the relay".into())),
            ..Script::default()
        })
        .await;
        let svc = service(&locks);
        let req = open_req(s.port, WsMode::PublishReceive);
        let origin = req.relay.origin().to_string();
        let mut rx = svc.open(req.clone()).unwrap();
        let all = drain(&mut rx).await;
        let Some(WsEvent::Closed {
            code: got,
            reason,
            locked,
        }) = all.last().cloned()
        else {
            panic!("{all:?}")
        };
        assert_eq!((got, locked), (Some(code), true), "{code}");
        if code == OTHER_ROOM {
            assert_eq!(reason, OTHER_ROOM_REASON);
        } else {
            assert_eq!(reason, "planted reason from the relay");
        }
        assert_eq!(locks.held(&origin, &req.room), Some(code));

        // Every open is refused: again, in another mode (a host-made mode change), from a new
        // service sharing the host's locks (a new instance).
        for mode in [WsMode::Publish, WsMode::PublishReceive, WsMode::View] {
            let mut r = req.clone();
            r.mode = mode;
            assert_eq!(svc.open(r.clone()).unwrap_err(), OpenRefused::Locked(code));
            assert_eq!(
                service(&locks).open(r).unwrap_err(),
                OpenRefused::Locked(code)
            );
        }
        // Another room or address is not locked by it.
        assert_eq!(locks.held(&origin, "another room"), None);

        // A renewal lifts 4401 only, and never resets the floor.
        let floor = svc.held_until();
        assert!(floor.is_some());
        assert_eq!(svc.token_accepted(&origin, &req.room), code == AUTH_CLOSE);
        assert_eq!(svc.held_until(), floor);
        if code == AUTH_CLOSE {
            assert_eq!(locks.held(&origin, &req.room), None);
        } else {
            assert_eq!(
                svc.open(req.clone()).unwrap_err(),
                OpenRefused::Locked(code)
            );
            svc.user_action(&origin, &req.room);
            assert_eq!(locks.held(&origin, &req.room), None);
        }
        // Lifted: the open is accepted (and held by the floor, not refused).
        let mut rx = svc.open(req.clone()).unwrap();
        svc.stop();
        assert_eq!(next(&mut rx).await, None);
        assert_eq!(s.conns.load(Ordering::SeqCst), 1, "{code}");
    }

    // One case per way to lift it in section 9: each is a user's own action, which the host
    // turns into `user_action` (and only those may), for every code.
    for way in [
        "try_again",
        "save_changes_address_room_name_or_password",
        "new_browser_sign_in",
        "pasted_token",
        "start_sharing_click",
        "see_my_team_click",
        "reconnect_question_answer",
        "join_the_new_room",
    ] {
        for code in FINAL_CLOSES {
            let s = server(Script {
                close: Some((code, String::new())),
                ..Script::default()
            })
            .await;
            let req = open_req(s.port, WsMode::Publish);
            let origin = req.relay.origin().to_string();
            let svc = service(&locks);
            let mut rx = svc.open(req.clone()).unwrap();
            drain(&mut rx).await;
            assert_eq!(locks.held(&origin, &req.room), Some(code), "{way}");
            // Nothing but the user's action lifts it: not a stop, not a new instance.
            svc.stop();
            drop(svc);
            assert_eq!(
                service(&locks).open(req.clone()).unwrap_err(),
                OpenRefused::Locked(code),
                "{way}"
            );
            service(&locks).user_action(&origin, &req.room);
            assert_eq!(locks.held(&origin, &req.room), None, "{way} {code}");
        }
    }

    // A close that is not final sets no lock.
    let s = server(Script {
        close: Some((4000, "later".into())),
        ..Script::default()
    })
    .await;
    let svc = service(&locks);
    let req = open_req(s.port, WsMode::Publish);
    let mut rx = svc.open(req.clone()).unwrap();
    let all = drain(&mut rx).await;
    assert!(matches!(
        all.last(),
        Some(WsEvent::Closed {
            code: Some(4000),
            locked: false,
            ..
        })
    ));
    assert_eq!(locks.held(req.relay.origin(), &req.room), None);
}

#[tokio::test]
async fn the_floor_is_the_services() {
    let mut s = server(Script {
        close: Some((4000, String::new())),
        ..Script::default()
    })
    .await;
    let locks = Arc::new(FinalCloseLocks::new());
    let svc = service(&locks);
    let req = open_req(s.port, WsMode::Publish);
    let mut opened = Vec::new();
    for _ in 0..3 {
        let mut rx = svc.open(req.clone()).unwrap();
        // ws_open in a loop while one waits: refused, the floor holds.
        assert_eq!(svc.open(req.clone()).unwrap_err(), OpenRefused::AlreadyOpen);
        assert_eq!(next(&mut rx).await, Some(WsEvent::Open));
        opened.push(Instant::now());
        drain(&mut rx).await;
        let _ = s.ended.recv().await;
    }
    let gaps: Vec<Duration> = opened.windows(2).map(|w| w[1] - w[0]).collect();
    assert!(gaps[0] >= Duration::from_millis(950), "{gaps:?}");
    assert!(gaps[1] >= Duration::from_millis(1950), "{gaps:?}");
    // A user's action puts it back to 1 s after the last end.
    svc.user_action(req.relay.origin(), &req.room);
    let until = svc.held_until().expect("held");
    assert!(until - Instant::now() <= Duration::from_secs(1));
}

/// Spec section 16, `room_id_is_read_by_the_host` (the service's half): only the first text
/// message's `welcome` and only a well-formed id.
#[tokio::test]
async fn room_id_is_read_by_the_host() {
    let welcome =
        |id: &str| format!(r#"{{"op":"welcome","caps":["state","room_id"],"room_id":"{id}"}}"#);
    let good = RoomId::parse(ID).unwrap();
    let cases: Vec<(Vec<String>, bool)> = vec![
        (vec![welcome(ID)], true),
        (vec![welcome(&ID[..31])], false),
        (vec![welcome(&format!("{ID}0"))], false),
        (vec![welcome(&ID.to_uppercase())], false),
        (vec![welcome(&format!("{}\\n", &ID[..31]))], false),
        (
            vec![welcome(&format!("{}\\n{}", &ID[..16], &ID[16..]))],
            false,
        ),
        // A welcome without an id: no event, so nothing stored is cleared.
        (
            vec![r#"{"op":"welcome","caps":["state","room_id"]}"#.into()],
            false,
        ),
        // Without the cap.
        (
            vec![format!(
                r#"{{"op":"welcome","caps":["state"],"room_id":"{ID}"}}"#
            )],
            false,
        ),
        // Not the first message.
        (vec![r#"{"op":"snap"}"#.into(), welcome(ID)], false),
    ];
    let locks = Arc::new(FinalCloseLocks::new());
    for (send, want) in cases {
        let s = server(Script {
            send: send.clone(),
            ..Script::default()
        })
        .await;
        let svc = service(&locks);
        let mut rx = svc.open(open_req(s.port, WsMode::PublishReceive)).unwrap();
        let mut got = Vec::new();
        assert_eq!(next(&mut rx).await, Some(WsEvent::Open));
        // The room id event, if any, comes before its message.
        while got.iter().filter(|e| matches!(e, WsEvent::Text(_))).count() < send.len() {
            got.push(next(&mut rx).await.unwrap());
        }
        svc.stop();
        let ids: Vec<&WsEvent> = got
            .iter()
            .filter(|e| matches!(e, WsEvent::RoomId(_)))
            .collect();
        if want {
            assert_eq!(
                got.first(),
                Some(&WsEvent::RoomId(good.clone())),
                "{send:?}"
            );
            assert_eq!(ids.len(), 1);
        } else {
            assert!(ids.is_empty(), "{send:?}");
        }
        // Every message still reaches the plugin as it came.
        let texts: Vec<String> = got
            .into_iter()
            .filter_map(|e| match e {
                WsEvent::Text(t) => Some(t),
                _ => None,
            })
            .collect();
        assert_eq!(texts, send);
    }
}

/// Spec section 16, `address_checked_on_every_connection`.
#[tokio::test]
async fn address_checked_on_every_connection() {
    let s = server(Script::default()).await;
    let port = s.port;
    // "relay.test" is answered by the stub only: public at the save, loopback later.
    let stub = Stub::new(&[&["203.0.113.7"], &["127.0.0.1"]]);
    let resolver: Arc<dyn Resolve> = stub.clone();
    let relay = RelayAddress::parse_setting(&format!("wss://relay.test:{port}")).unwrap();
    let saved = Policy::default();
    // The save's check: public, accepted.
    assert!(check_target(&resolver, &relay, &saved, WAIT).is_ok());
    let locks = Arc::new(FinalCloseLocks::new());
    let svc = WsService::new(Arc::clone(&resolver), Arc::clone(&locks));
    let req = WsOpen {
        relay: relay.clone(),
        room: "night-ops".into(),
        mode: WsMode::Publish,
        policy: saved.clone(),
    };
    // The connection's own check: loopback now, not confirmed.
    let mut rx = svc.open(req.clone()).unwrap();
    assert_eq!(
        drain(&mut rx).await,
        [WsEvent::Failed(WsFailure::Address(
            CheckError::NotConfirmed(Confirmed {
                private: false,
                loopback: true
            })
        ))]
    );
    assert_eq!(stub.asked.load(Ordering::SeqCst), 2);

    // One public and one private record.
    let stub2 = Stub::new(&[&["203.0.113.7", "10.0.0.9"]]);
    let svc2 = WsService::new(stub2.clone(), Arc::clone(&locks));
    let mut rx = svc2.open(req.clone()).unwrap();
    assert_eq!(
        drain(&mut rx).await,
        [WsEvent::Failed(WsFailure::Address(
            CheckError::NotConfirmed(Confirmed {
                private: true,
                loopback: false
            })
        ))]
    );

    // An app port changed after the save: refused even with loopback confirmed.
    let lo = Policy {
        own_ports: vec![port],
        ..loopback()
    };
    let svc3 = WsService::new(Stub::new(&[&["127.0.0.1"]]), Arc::clone(&locks));
    let mut rx = svc3
        .open(WsOpen {
            relay: RelayAddress::parse_setting(&format!("ws://localhost:{port}")).unwrap(),
            policy: lo,
            ..req.clone()
        })
        .unwrap();
    assert_eq!(
        drain(&mut rx).await,
        [WsEvent::Failed(WsFailure::Address(CheckError::Refused(
            Refusal::OwnPort
        )))]
    );
    // A plain address whose name now resolves off this computer.
    let svc4 = WsService::new(Stub::new(&[&["192.168.1.20"]]), Arc::clone(&locks));
    let mut rx = svc4
        .open(WsOpen {
            relay: RelayAddress::parse_setting(&format!("ws://localhost:{port}")).unwrap(),
            policy: Policy {
                confirmed: Confirmed {
                    private: true,
                    loopback: true,
                },
                own_ports: Vec::new(),
                ..Policy::default()
            },
            ..req.clone()
        })
        .unwrap();
    assert_eq!(
        drain(&mut rx).await,
        [WsEvent::Failed(WsFailure::Address(CheckError::Refused(
            Refusal::Insecure
        )))]
    );
    assert_eq!(s.conns.load(Ordering::SeqCst), 0, "something connected");

    // Confirmed: it connects, to the checked address, by name.
    let svc5 = WsService::new(Stub::new(&[&["127.0.0.1"]]), Arc::clone(&locks));
    let mut rx = svc5
        .open(WsOpen {
            relay: RelayAddress::parse_setting(&format!("ws://localhost:{port}")).unwrap(),
            policy: loopback(),
            ..req.clone()
        })
        .unwrap();
    assert_eq!(next(&mut rx).await, Some(WsEvent::Open));
    assert_eq!(s.conns.load(Ordering::SeqCst), 1);
    svc5.stop();

    // The POST and both GETs ask again too: loopback later, not confirmed, nothing sent.
    let plain = RelayAddress::parse_setting(&format!("http://localhost:{port}")).unwrap();
    let token = ClientToken::parse(&fake_token("client", 4_102_444_800))
        .unwrap()
        .for_relay(&plain);
    let r: Arc<dyn Resolve> = Stub::new(&[&["127.0.0.1"]]);
    let post = PostService::new(Arc::clone(&r)).post(
        &plain,
        Post::Refresh {
            token: &token,
            stored_under: plain.origin(),
        },
        &Policy::default(),
    );
    assert_eq!(post.unwrap_err().code(), "address_not_confirmed");
    let check = RoomCheck::new(Arc::clone(&r));
    assert!(matches!(
        check.my_rooms(&plain, &token, plain.origin(), &Policy::default()),
        Err(CheckError::NotConfirmed(_))
    ));
    assert!(check.answers(&plain, &Policy::default()).is_err());
    assert_eq!(s.conns.load(Ordering::SeqCst), 1, "something connected");
}

/// Section 9 said the per-connection hooks were "not verified by a build". This checks them:
/// the WebSocket (`client_async_tls_with_config` on a TCP stream this crate opened) and the
/// POST (ureq with a resolver that gives back the checked addresses) both connect to the
/// address the check gave and send the **typed** host name in the TLS ClientHello (SNI), which
/// native-tls also checks the certificate against.
#[tokio::test]
async fn tls_goes_to_the_checked_address_with_the_typed_name() {
    async fn hello_server() -> (u16, mpsc::UnboundedReceiver<Vec<u8>>) {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = l.local_addr().unwrap().port();
        let (tx, rx) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            while let Ok((mut s, _)) = l.accept().await {
                let mut buf = vec![0u8; 2048];
                let n = timeout(WAIT, s.read(&mut buf))
                    .await
                    .ok()
                    .and_then(Result::ok)
                    .unwrap_or(0);
                buf.truncate(n);
                let _ = tx.send(buf);
            }
        });
        (port, rx)
    }
    fn contains(hay: &[u8], needle: &[u8]) -> bool {
        hay.windows(needle.len()).any(|w| w == needle)
    }

    // The WebSocket.
    let (port, mut hellos) = hello_server().await;
    let relay = RelayAddress::parse_setting(&format!("wss://relay.test:{port}")).unwrap();
    let svc = WsService::new(
        Stub::new(&[&["127.0.0.1"]]),
        Arc::new(FinalCloseLocks::new()),
    );
    let mut rx = svc
        .open(WsOpen {
            relay: relay.clone(),
            room: "night-ops".into(),
            mode: WsMode::Publish,
            policy: loopback(),
        })
        .unwrap();
    let hello = timeout(WAIT, hellos.recv()).await.unwrap().unwrap();
    assert_eq!(hello.first(), Some(&0x16), "not a TLS handshake");
    assert!(
        contains(&hello, b"relay.test"),
        "no SNI with the typed name"
    );
    let ev = drain(&mut rx).await;
    assert!(
        matches!(
            ev.as_slice(),
            [WsEvent::Failed(WsFailure::Tls | WsFailure::Network)]
        ),
        "{ev:?}"
    );

    // The POST, on a blocking thread.
    let (port, mut hellos) = hello_server().await;
    let relay = RelayAddress::parse_setting(&format!("https://relay.test:{port}")).unwrap();
    let token = ClientToken::parse(&fake_token("client", 4_102_444_800))
        .unwrap()
        .for_relay(&relay);
    let r = tokio::task::spawn_blocking(move || {
        PostService::new(Stub::new(&[&["127.0.0.1"]])).post(
            &relay,
            Post::Refresh {
                token: &token,
                stored_under: relay.origin(),
            },
            &loopback(),
        )
    })
    .await
    .unwrap();
    assert!(
        matches!(r, Err(PostFailure::Tls | PostFailure::Network)),
        "{r:?}"
    );
    let hello = timeout(WAIT, hellos.recv()).await.unwrap().unwrap();
    assert_eq!(hello.first(), Some(&0x16), "not a TLS handshake");
    assert!(
        contains(&hello, b"relay.test"),
        "no SNI with the typed name"
    );
}

/// A ping after 45 s with nothing sent (paused time once connected).
#[tokio::test]
async fn a_ping_after_45_s_idle() {
    let mut s = server(Script::default()).await;
    let svc = service(&Arc::new(FinalCloseLocks::new()));
    let mut rx = svc.open(open_req(s.port, WsMode::Publish)).unwrap();
    assert_eq!(next(&mut rx).await, Some(WsEvent::Open));
    tokio::time::pause();
    let t0 = Instant::now();
    let got = timeout(Duration::from_secs(60), s.got.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(got, "ping");
    assert!(
        t0.elapsed() >= Duration::from_secs(44),
        "{:?}",
        t0.elapsed()
    );
    svc.stop();
}
