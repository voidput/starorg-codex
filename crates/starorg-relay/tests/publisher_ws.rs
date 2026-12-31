//! The publisher against an in-process WebSocket server on 127.0.0.1 (no real relay, no
//! network beyond loopback). Synthetic values only.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use starorg_relay::{
    ClientToken, Door, Group, InviteCode, Mode, Publisher, PublisherConfig, RelayAddress, RoomId,
    Selection, Status, WelcomeRoom,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::CloseFrame;

const INVITE: &str = "0123456789abcdef0123456789abcdef";

/// A synthetic client token, bound to the relay on 127.0.0.1:`port`.
fn token_for(port: u16, exp: u64) -> ClientToken {
    token(exp).for_relay(&config(port).relay)
}

/// A synthetic client token, not bound to any relay.
fn token(exp: u64) -> ClientToken {
    let claims = format!(
        r#"{{"sub":"100000000000000001","name":"Test Pilot","iat":1,"exp":{exp},"auth":1,"typ":"client","w":true}}"#
    );
    let raw = format!(
        "{}.{}.c2lnbmF0dXJlLW5vdC1jaGVja2Vk",
        URL_SAFE_NO_PAD.encode(br#"{"alg":"HS256","typ":"JWT"}"#),
        URL_SAFE_NO_PAD.encode(claims.as_bytes())
    );
    ClientToken::parse(&raw).unwrap()
}

#[derive(Clone, Copy)]
enum Behaviour {
    /// Welcome, then read until the client goes.
    Welcome,
    /// Welcome, then close with this code and reason.
    WelcomeThenClose(u16, &'static str),
    /// Welcome, then a `snap` with one member and this many bytes of other people's data.
    Room(usize),
    /// Close with this code and reason right after the hello.
    CloseAfterHello(u16, &'static str),
    /// A relay with room ids: welcome with the cap and this room's id.
    WelcomeWithId,
}

struct Server {
    port: u16,
    conns: Arc<AtomicUsize>,
    /// Every text message received, in order, from all connections.
    msgs: mpsc::UnboundedReceiver<String>,
}

async fn server(b: Behaviour) -> Server {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = l.local_addr().unwrap().port();
    let conns = Arc::new(AtomicUsize::new(0));
    let (tx, msgs) = mpsc::unbounded_channel();
    let c2 = conns.clone();
    tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = l.accept().await else {
                return;
            };
            c2.fetch_add(1, Ordering::SeqCst);
            let tx = tx.clone();
            tokio::spawn(async move {
                let mut ws = tokio_tungstenite::accept_async(stream).await.unwrap();
                let Some(Ok(Message::Text(hello))) = ws.next().await else {
                    return;
                };
                let _ = tx.send(hello.as_str().to_string());
                let close = |code: u16, reason: &'static str| {
                    Message::Close(Some(CloseFrame {
                        code: code.into(),
                        reason: reason.into(),
                    }))
                };
                let welcome = json!({"op":"welcome","v":2,"room":"alpha","role":"pub","id":"1",
                    "name":"Zed","exp":2000000000u64,"limits":{"msg":65536,"rate":60,"kinds":16}});
                match b {
                    Behaviour::CloseAfterHello(code, reason) => {
                        let _ = ws.send(close(code, reason)).await;
                    }
                    Behaviour::WelcomeThenClose(code, reason) => {
                        let _ = ws.send(Message::text(welcome.to_string())).await;
                        tokio::time::sleep(Duration::from_millis(100)).await;
                        let _ = ws.send(close(code, reason)).await;
                    }
                    Behaviour::Room(pad) => {
                        let _ = ws.send(Message::text(welcome.to_string())).await;
                        let snap = json!({"op":"snap","now":1,"room":{"owner":"9","people":["x".repeat(pad)]},
                            "members":{"Mara":{"frame":{"ts":1,"data":{"shared":["ship"]}}}}});
                        let _ = ws.send(Message::text(snap.to_string())).await;
                    }
                    Behaviour::Welcome => {
                        let _ = ws.send(Message::text(welcome.to_string())).await;
                    }
                    Behaviour::WelcomeWithId => {
                        let mut w = welcome.clone();
                        w["caps"] = json!(["state", "room_id"]);
                        w["room_id"] = ROOM_ID.into();
                        let _ = ws.send(Message::text(w.to_string())).await;
                    }
                }
                while let Some(Ok(m)) = ws.next().await {
                    if let Message::Text(t) = m {
                        let _ = tx.send(t.as_str().to_string());
                    }
                }
            });
        }
    });
    Server { port, conns, msgs }
}

fn config(port: u16) -> PublisherConfig {
    PublisherConfig {
        relay: RelayAddress::parse_setting(&format!("ws://127.0.0.1:{port}")).unwrap(),
        room: "alpha".into(),
        door: Door::Invite(InviteCode::parse(INVITE).unwrap()),
        member_name: Some("Zed".into()),
        mode: Mode::Publish,
        room_id: None,
    }
}

const ROOM_ID: &str = "0123456789abcdef0123456789abcdef";

async fn wait_for(p: &Publisher, want: impl Fn(&Status) -> bool) -> Status {
    let mut rx = p.watch_status();
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let s = rx.borrow_and_update().clone();
            if want(&s) {
                return s;
            }
            rx.changed().await.unwrap();
        }
    })
    .await
    .unwrap_or_else(|_| panic!("status stuck at {:?}", p.status()))
}

fn stuffed_frame() -> Value {
    json!({
        "player": {"handle": "Secret_Handle_X"},
        "server": {"address": "10.9.8.7:64090", "session_id": "sess-SECRET"},
        "actor": {
            "name": "Secret_Handle_X",
            "vitals": {"health": {"current": 90.0, "max": 100.0}, "heart_rate": 70.0},
            "state": {"uec_balance": "15001986", "crew_role": "ACTOR_CREW_ROLE_PILOT"}
        },
        "vehicle": {"id": 111222333444u64, "state": {"name": "RSI_Perseus_877605340580", "class_name": "RSI_Perseus_877605340580", "health": 0.9}},
        "unknown": {"x": "LEAK"}
    })
}

#[tokio::test]
async fn publishes_the_allowlist_only() {
    let mut srv = server(Behaviour::Welcome).await;
    let tok = token_for(srv.port, 2_000_000_000);
    let p = Publisher::spawn(
        config(srv.port),
        tok.clone(),
        Selection::none().with(Group::Pilot).with(Group::Ship),
    );
    p.set_frame(stuffed_frame());
    let s = wait_for(&p, |s| matches!(s, Status::Connected { .. })).await;
    assert_eq!(
        s,
        Status::Connected {
            room: "alpha".into(),
            member: Some("Zed".into()),
            members: None
        }
    );

    let hello: Value = serde_json::from_str(&srv.msgs.recv().await.unwrap()).unwrap();
    assert_eq!(hello["op"], "hello");
    assert_eq!(hello["v"], 2);
    assert_eq!(hello["role"], "pub");
    assert_eq!(hello["room"], "alpha");
    assert_eq!(hello["invite"], INVITE);
    assert_eq!(hello["name"], "Zed");
    assert_eq!(hello["token"], tok.expose_secret());
    assert!(hello.get("recv").is_none() && hello.get("create").is_none());

    let frame = tokio::time::timeout(Duration::from_secs(5), srv.msgs.recv())
        .await
        .unwrap()
        .unwrap();
    for bad in [
        "Secret_Handle_X",
        "15001986",
        "uec_balance",
        "877605340580",
        "111222333444",
        "10.9.8.7",
        "SECRET",
        "LEAK",
    ] {
        assert!(!frame.contains(bad), "{bad} in {frame}");
    }
    let frame: Value = serde_json::from_str(&frame).unwrap();
    assert_eq!(frame["op"], "state");
    assert_eq!(frame["kind"], "frame");
    assert_eq!(frame["data"]["shared"], json!(["ship", "pilot"]));
    assert_eq!(
        frame["data"]["vehicle"]["state"]["class_name"],
        "RSI_Perseus"
    );
    assert_eq!(p.frames_sent(), 1);

    // Every status text and Debug form is token-free.
    let dump = format!("{:?} {:?}", p.status(), config(srv.port));
    assert!(
        !dump.contains(tok.expose_secret()) && !dump.contains(INVITE),
        "{dump}"
    );

    p.stop().await;
    assert_eq!(srv.conns.load(Ordering::SeqCst), 1);
}

/// See my team without sharing: the hello and nothing else goes out, whatever is fed in.
#[tokio::test]
async fn a_view_reads_the_room_and_sends_only_its_hello() {
    // A room of 2 MB, more than a send-only socket takes.
    let mut srv = server(Behaviour::Room(2 << 20)).await;
    let cfg = PublisherConfig {
        mode: Mode::View,
        ..config(srv.port)
    };
    let p = Publisher::spawn(cfg, token_for(srv.port, 2_000_000_000), Selection::none());
    p.set_frame(stuffed_frame());
    let mut told = p.watch_team();
    tokio::time::timeout(Duration::from_secs(5), async {
        while p.team().count == 0 {
            told.changed().await.unwrap();
        }
    })
    .await
    .unwrap();
    assert_eq!(p.team().members[0].name, "Mara");
    let hello: Value = serde_json::from_str(&srv.msgs.recv().await.unwrap()).unwrap();
    assert_eq!(hello["role"], "view");
    assert!(hello.get("name").is_none() && hello.get("recv").is_none());
    p.set_selection(Selection::none().with(Group::Pilot));
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert!(srv.msgs.try_recv().is_err(), "a view sent something");
    p.stop().await;
}

/// Over the size cap the connection ends as lost and is tried again.
#[tokio::test]
async fn a_message_over_the_cap_ends_the_connection() {
    for (mode, pad) in [
        (Mode::View, 5 << 20),
        (Mode::PublishReceive, 5 << 20),
        (Mode::Publish, 2 << 20),
    ] {
        let srv = server(Behaviour::Room(pad)).await;
        let cfg = PublisherConfig {
            mode,
            ..config(srv.port)
        };
        let p = Publisher::spawn(
            cfg,
            token_for(srv.port, 2_000_000_000),
            Selection::none().with(Group::Pilot),
        );
        wait_for(&p, |s| matches!(s, Status::Unreachable { .. })).await;
        assert_eq!(p.team().count, 0, "{mode:?}");
        p.stop().await;
    }
}

#[tokio::test]
async fn nothing_selected_connects_to_nothing() {
    let srv = server(Behaviour::Welcome).await;
    let p = Publisher::spawn(
        config(srv.port),
        token_for(srv.port, 2_000_000_000),
        Selection::none().with(Group::Crime).with(Group::Flight),
    );
    p.set_frame(stuffed_frame());
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(srv.conns.load(Ordering::SeqCst), 0);
    assert_eq!(p.status(), Status::Off);

    // Switching a sending group on connects.
    p.set_selection(Selection::none().with(Group::Pilot));
    wait_for(&p, |s| matches!(s, Status::Connected { .. })).await;
    assert_eq!(srv.conns.load(Ordering::SeqCst), 1);
    // And all off disconnects again.
    p.set_selection(Selection::none());
    wait_for(&p, |s| *s == Status::Off).await;
    p.stop().await;
}

#[tokio::test]
async fn no_reconnect_after_replaced() {
    let srv = server(Behaviour::WelcomeThenClose(
        1008,
        "replaced by a newer connection",
    ))
    .await;
    let p = Publisher::spawn(
        config(srv.port),
        token_for(srv.port, 2_000_000_000),
        Selection::none().with(Group::Pilot),
    );
    p.set_frame(stuffed_frame());
    wait_for(&p, |s| *s == Status::Replaced).await;
    tokio::time::sleep(Duration::from_millis(2500)).await;
    assert_eq!(
        srv.conns.load(Ordering::SeqCst),
        1,
        "reconnected after 1008"
    );
    assert_eq!(p.status(), Status::Replaced);

    // Only the user's retry connects again.
    p.retry();
    wait_for(&p, |s| matches!(s, Status::Connected { .. })).await;
    assert_eq!(srv.conns.load(Ordering::SeqCst), 2);
    p.stop().await;
}

#[tokio::test]
async fn refused_on_other_1008_reasons() {
    let srv = server(Behaviour::CloseAfterHello(1008, "wrong room or password")).await;
    let p = Publisher::spawn(
        config(srv.port),
        token_for(srv.port, 2_000_000_000),
        Selection::none().with(Group::Location),
    );
    let s = wait_for(&p, |s| matches!(s, Status::Refused { .. })).await;
    assert_eq!(
        s,
        Status::Refused {
            reason: "wrong room or password".into()
        }
    );
    tokio::time::sleep(Duration::from_millis(2000)).await;
    assert_eq!(srv.conns.load(Ordering::SeqCst), 1);
    p.stop().await;
}

#[tokio::test]
async fn no_reconnect_after_4401_until_new_token() {
    let srv = server(Behaviour::CloseAfterHello(4401, "token expired")).await;
    let p = Publisher::spawn(
        config(srv.port),
        token_for(srv.port, 2_000_000_000),
        Selection::none().with(Group::Pilot),
    );
    wait_for(&p, |s| *s == Status::NeedsSignIn).await;
    tokio::time::sleep(Duration::from_millis(2500)).await;
    assert_eq!(
        srv.conns.load(Ordering::SeqCst),
        1,
        "reconnected after 4401"
    );
    assert_eq!(p.status(), Status::NeedsSignIn);

    p.set_token(token_for(srv.port, 2_100_000_000));
    tokio::time::timeout(Duration::from_secs(5), async {
        while srv.conns.load(Ordering::SeqCst) < 2 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    p.stop().await;
}

#[tokio::test]
async fn reconnects_with_backoff_after_other_closes() {
    let srv = server(Behaviour::WelcomeThenClose(1011, "")).await;
    let p = Publisher::spawn(
        config(srv.port),
        token_for(srv.port, 2_000_000_000),
        Selection::none().with(Group::Pilot),
    );
    let s = wait_for(&p, |s| matches!(s, Status::Unreachable { .. })).await;
    assert_eq!(
        s,
        Status::Unreachable {
            reason: "connection closed (1011)".into(),
            retry_in_s: 1
        }
    );
    tokio::time::timeout(Duration::from_secs(5), async {
        while srv.conns.load(Ordering::SeqCst) < 2 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    p.stop().await;
}

#[tokio::test]
async fn unreachable_relay_is_reported() {
    let free = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let tok = token_for(free, 2_000_000_000);
    let p = Publisher::spawn(
        config(free),
        tok.clone(),
        Selection::none().with(Group::Ship),
    );
    let s = wait_for(&p, |s| matches!(s, Status::Unreachable { .. })).await;
    let text = serde_json::to_string(&s).unwrap();
    assert!(text.contains("network error"), "{text}");
    assert!(!text.contains(tok.expose_secret()));
    p.stop().await;
}

#[tokio::test]
async fn a_token_of_another_relay_is_never_sent() {
    // The stored token belongs to relay A; a join link pointed the settings at B.
    let a = server(Behaviour::Welcome).await;
    let mut b = server(Behaviour::Welcome).await;
    for tok in [token_for(a.port, 2_000_000_000), token(2_000_000_000)] {
        let p = Publisher::spawn(
            config(b.port),
            tok.clone(),
            Selection::none().with(Group::Pilot),
        );
        p.set_frame(stuffed_frame());
        wait_for(&p, |s| *s == Status::NeedsSignIn).await;
        // A retry does not send it either.
        p.retry();
        tokio::time::sleep(Duration::from_millis(1500)).await;
        assert_eq!(p.status(), Status::NeedsSignIn);
        assert_eq!(b.conns.load(Ordering::SeqCst), 0, "B was contacted");
        p.stop().await;
    }
    assert!(b.msgs.try_recv().is_err());

    // A token for B connects to B.
    let p = Publisher::spawn(
        config(b.port),
        token(2_000_000_000),
        Selection::none().with(Group::Pilot),
    );
    wait_for(&p, |s| *s == Status::NeedsSignIn).await;
    let tok_b = token_for(b.port, 2_000_000_000);
    p.set_token(tok_b.clone());
    wait_for(&p, |s| matches!(s, Status::Connected { .. })).await;
    let hello: Value = serde_json::from_str(&b.msgs.recv().await.unwrap()).unwrap();
    assert_eq!(hello["token"], tok_b.expose_secret());
    p.stop().await;
    assert_eq!(a.conns.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn an_old_relay_gives_no_room_id_and_the_hello_field_changes_nothing() {
    let mut srv = server(Behaviour::Welcome).await;
    let cfg = PublisherConfig {
        room_id: RoomId::parse(ROOM_ID),
        ..config(srv.port)
    };
    let p = Publisher::spawn(
        cfg,
        token_for(srv.port, 2_000_000_000),
        Selection::none().with(Group::Pilot),
    );
    wait_for(&p, |s| matches!(s, Status::Connected { .. })).await;
    let hello = srv.msgs.recv().await.unwrap();
    assert!(hello.contains(ROOM_ID), "{hello}");
    assert_eq!(
        p.welcome_room(),
        Some(WelcomeRoom {
            cap: false,
            id: None
        })
    );
    p.stop().await;
}

#[tokio::test]
async fn a_new_relay_gives_the_room_id() {
    let mut srv = server(Behaviour::WelcomeWithId).await;
    let p = Publisher::spawn(
        config(srv.port),
        token_for(srv.port, 2_000_000_000),
        Selection::none().with(Group::Pilot),
    );
    wait_for(&p, |s| matches!(s, Status::Connected { .. })).await;
    let hello = srv.msgs.recv().await.unwrap();
    assert!(!hello.contains("room_id"), "{hello}");
    assert_eq!(
        p.welcome_room(),
        Some(WelcomeRoom {
            cap: true,
            id: RoomId::parse(ROOM_ID)
        })
    );
    p.stop().await;
}

/// A managed room that ended, and one that needs a new grant: the app's words, no other try.
#[tokio::test]
async fn no_reconnect_after_4410_and_4402() {
    for (code, want) in [
        (4410, "The room has ended."),
        (
            4402,
            "The relay needs a new permission for this room. Ask who runs it.",
        ),
    ] {
        let srv = server(Behaviour::CloseAfterHello(code, "words of the relay")).await;
        let p = Publisher::spawn(
            config(srv.port),
            token_for(srv.port, 2_000_000_000),
            Selection::none().with(Group::Pilot),
        );
        let st = wait_for(&p, |s| matches!(s, Status::Refused { .. })).await;
        assert_eq!(
            st,
            Status::Refused {
                reason: want.into()
            }
        );
        assert_eq!(p.close_code(), Some(code));
        tokio::time::sleep(Duration::from_millis(2500)).await;
        assert_eq!(srv.conns.load(Ordering::SeqCst), 1, "after {code}");
        p.stop().await;
    }
}

#[tokio::test]
async fn no_reconnect_after_4409() {
    let srv = server(Behaviour::CloseAfterHello(
        4409,
        "another room has this name now",
    ))
    .await;
    let cfg = PublisherConfig {
        room_id: RoomId::parse(ROOM_ID),
        ..config(srv.port)
    };
    let p = Publisher::spawn(
        cfg,
        token_for(srv.port, 2_000_000_000),
        Selection::none().with(Group::Pilot),
    );
    let st = wait_for(&p, |s| matches!(s, Status::Refused { .. })).await;
    assert_eq!(
        st,
        Status::Refused {
            reason: starorg_relay::rooms::OTHER_ROOM_REASON.into()
        }
    );
    assert_eq!(p.close_code(), Some(4409));
    tokio::time::sleep(Duration::from_millis(2500)).await;
    assert_eq!(
        srv.conns.load(Ordering::SeqCst),
        1,
        "reconnected after 4409"
    );
    p.stop().await;
}
