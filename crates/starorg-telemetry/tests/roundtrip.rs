//! End to end against an in-process gRPC server that speaks the synthetic schema
//! (`starorg_telemetry::mock`) on 127.0.0.1: the stream, the throttled live loop, the action
//! list and a trigger that changes what the stream shows.

use prost_reflect::{DynamicMessage, ReflectMessage, Value};
use starorg_telemetry::client::{LoopbackAddr, TelemetryClient};
use starorg_telemetry::codec::DynamicCodec;
use starorg_telemetry::live::{self, LinkStatus, LiveEvent, LiveOptions};
use starorg_telemetry::mock::{self, MockGame};
use starorg_telemetry::schema::Schema;
use starorg_telemetry::trigger::{TriggerGate, TriggerStatus};
use starorg_telemetry::{SERVICE, json};
use std::convert::Infallible;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio_stream::wrappers::{ReceiverStream, TcpListenerStream};
use tonic::body::Body;
use tonic::codegen::{BoxFuture, Context, Poll, Service, http};
use tonic::server::Grpc;
use tonic::{Request, Response, Status};

/// Frames the server streams per connection, 20 ms apart (the game sends ~50 ms apart).
const FRAMES: usize = 30;
const FRAME_GAP: Duration = Duration::from_millis(20);

#[derive(Clone)]
struct MockServer {
    schema: Arc<Schema>,
    game: Arc<Mutex<MockGame>>,
    /// How long the stream's response headers are held back (a game that sends its initial
    /// metadata with the first frame, after spawning).
    hold_headers: Duration,
    /// The `authorization` value every call must carry (a 5.0.203+ game), if any; the game
    /// can change it while it runs.
    need_auth: Arc<Mutex<Option<String>>>,
    /// Not the game's service: every call is UNIMPLEMENTED (another program on a probed port).
    decoy: bool,
    /// Every `authorization` header this server saw.
    seen_auth: Arc<Mutex<Vec<String>>>,
    /// After a wrong passphrase, every call within this time is refused as rate-limited (the
    /// game: "Retry after one second").
    rate_limit: Arc<Mutex<Option<Duration>>>,
    last_wrong: Arc<Mutex<Option<Instant>>>,
    /// The game has made no passphrase yet: every call says so (with UNAVAILABLE, the code
    /// that would look like "game gone" if the message were not read).
    no_pass_yet: Arc<Mutex<bool>>,
}

#[derive(Clone)]
struct StreamCall(MockServer);

impl Service<Request<DynamicMessage>> for StreamCall {
    type Response = Response<ReceiverStream<Result<DynamicMessage, Status>>>;
    type Error = Status;
    type Future = BoxFuture<Self::Response, Status>;

    fn poll_ready(&mut self, _: &mut Context<'_>) -> Poll<Result<(), Status>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, _req: Request<DynamicMessage>) -> Self::Future {
        let srv = self.0.clone();
        Box::pin(async move {
            tokio::time::sleep(srv.hold_headers).await;
            let (tx, rx) = tokio::sync::mpsc::channel(4);
            tokio::spawn(async move {
                for i in 0..FRAMES {
                    let state = srv.game.lock().unwrap().state;
                    let f = mock::frame(&srv.schema, i as f64 * 0.05, &state);
                    if tx.send(Ok(f)).await.is_err() {
                        return;
                    }
                    tokio::time::sleep(FRAME_GAP).await;
                }
                // The game ends the stream with UNAVAILABLE when it exits.
                let _ = tx.send(Err(Status::unavailable("game exited"))).await;
            });
            Ok(Response::new(ReceiverStream::new(rx)))
        })
    }
}

#[derive(Clone)]
struct UnaryCall(MockServer, &'static str);

impl Service<Request<DynamicMessage>> for UnaryCall {
    type Response = Response<DynamicMessage>;
    type Error = Status;
    type Future = BoxFuture<Self::Response, Status>;

    fn poll_ready(&mut self, _: &mut Context<'_>) -> Poll<Result<(), Status>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, req: Request<DynamicMessage>) -> Self::Future {
        let UnaryCall(srv, name) = self.clone();
        Box::pin(async move {
            let m = srv.schema.method(name).unwrap();
            let mut resp = DynamicMessage::new(m.output());
            let req = req.into_inner();
            assert_eq!(req.descriptor().full_name(), m.input().full_name());
            if name == "ListTriggerableActions" {
                let actions = srv
                    .game
                    .lock()
                    .unwrap()
                    .actions()
                    .iter()
                    .map(|a| {
                        let mut e = DynamicMessage::new(
                            srv.schema
                                .pool()
                                .get_message_by_name("sc.game.telemetry.v1.TriggerableAction")
                                .unwrap(),
                        );
                        e.set_field_by_name("action_name", Value::String(a.action_name.clone()));
                        e.set_field_by_name("category", Value::String(a.category.clone()));
                        e.set_field_by_name("holdable", Value::Bool(a.holdable));
                        Value::Message(e)
                    })
                    .collect();
                resp.set_field_by_name("actions", Value::List(actions));
            } else {
                let action = req
                    .get_field_by_name("action_name")
                    .and_then(|v| v.as_str().map(str::to_owned))
                    .unwrap_or_default();
                let hold_fd = req.descriptor().get_field_by_name("hold_ms").unwrap();
                let hold = req
                    .has_field(&hold_fd)
                    .then(|| req.get_field(&hold_fd).as_u32())
                    .flatten();
                let out = srv
                    .game
                    .lock()
                    .unwrap()
                    .trigger(&action, hold, Instant::now());
                mock::set_path(
                    &mut resp,
                    "status",
                    Value::String(format!(
                        "TRIGGER_GAME_ACTION_STATUS_{}",
                        out.status.as_str()
                    )),
                );
                resp.set_field_by_name("message", Value::String(out.message));
            }
            Ok(Response::new(resp))
        })
    }
}

impl Service<http::Request<Body>> for MockServer {
    type Response = http::Response<Body>;
    type Error = Infallible;
    type Future = BoxFuture<Self::Response, Infallible>;

    fn poll_ready(&mut self, _: &mut Context<'_>) -> Poll<Result<(), Infallible>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, req: http::Request<Body>) -> Self::Future {
        let srv = self.clone();
        Box::pin(async move {
            let path = req.uri().path().to_owned();
            if let Some(a) = req.headers().get("authorization") {
                srv.seen_auth
                    .lock()
                    .unwrap()
                    .push(String::from_utf8_lossy(a.as_bytes()).into_owned());
            }
            if srv.decoy {
                return Ok(Status::unimplemented(path).into_http());
            }
            let Some(name) = path
                .strip_prefix(&format!("/{SERVICE}/"))
                .and_then(|n| srv.schema.method(n).map(|m| (n.to_owned(), m)))
            else {
                return Ok(Status::unimplemented(path).into_http());
            };
            let (name, m) = name;
            if *srv.no_pass_yet.lock().unwrap() {
                return Ok(Status::unavailable(
                    "Game telemetry has no passphrase yet. Retry later.",
                )
                .into_http());
            }
            let limit = *srv.rate_limit.lock().unwrap();
            if let Some(limit) = limit
                && srv
                    .last_wrong
                    .lock()
                    .unwrap()
                    .is_some_and(|at| at.elapsed() < limit)
            {
                return Ok(Status::unauthenticated(
                    "Too many wrong telemetry passphrases. Retry after one second.",
                )
                .into_http());
            }
            let want = srv.need_auth.lock().unwrap().clone();
            if let Some(want) = want
                && req.headers().get("authorization").map(|v| v.as_bytes()) != Some(want.as_bytes())
            {
                *srv.last_wrong.lock().unwrap() = Some(Instant::now());
                return Ok(Status::unauthenticated(
                    "Missing or wrong telemetry passphrase. Send 'authorization: Bearer <passphrase>'.",
                )
                .into_http());
            }
            let mut grpc = Grpc::new(DynamicCodec::new(m.input()));
            Ok(match name.as_str() {
                "TelemetryStream" => grpc.server_streaming(StreamCall(srv), req).await,
                "ListTriggerableActions" => {
                    grpc.unary(UnaryCall(srv, "ListTriggerableActions"), req)
                        .await
                }
                _ => grpc.unary(UnaryCall(srv, "TriggerGameAction"), req).await,
            })
        })
    }
}

async fn serve() -> (LoopbackAddr, Arc<Schema>, Arc<Mutex<MockGame>>) {
    serve_holding_headers(Duration::ZERO).await
}

async fn serve_holding_headers(
    hold_headers: Duration,
) -> (LoopbackAddr, Arc<Schema>, Arc<Mutex<MockGame>>) {
    serve_with(hold_headers, None).await
}

async fn serve_with(
    hold_headers: Duration,
    need_auth: Option<&'static str>,
) -> (LoopbackAddr, Arc<Schema>, Arc<Mutex<MockGame>>) {
    let (addr, schema, game, _) = serve_full(hold_headers, need_auth, false).await;
    (addr, schema, game)
}

/// The auth the server asks for (changeable) and the headers it saw.
#[derive(Clone)]
struct Auth {
    need: Arc<Mutex<Option<String>>>,
    seen: Arc<Mutex<Vec<String>>>,
    rate_limit: Arc<Mutex<Option<Duration>>>,
    no_pass_yet: Arc<Mutex<bool>>,
}

async fn serve_full(
    hold_headers: Duration,
    need_auth: Option<&str>,
    decoy: bool,
) -> (LoopbackAddr, Arc<Schema>, Arc<Mutex<MockGame>>, Auth) {
    let schema = Arc::new(mock::schema());
    let game = Arc::new(Mutex::new(MockGame::default()));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = LoopbackAddr::from_socket_addr(listener.local_addr().unwrap()).unwrap();
    let auth = Auth {
        need: Arc::new(Mutex::new(need_auth.map(str::to_owned))),
        seen: Arc::new(Mutex::new(Vec::new())),
        rate_limit: Arc::default(),
        no_pass_yet: Arc::default(),
    };
    let svc = MockServer {
        schema: schema.clone(),
        game: game.clone(),
        hold_headers,
        need_auth: auth.need.clone(),
        decoy,
        seen_auth: auth.seen.clone(),
        rate_limit: auth.rate_limit.clone(),
        last_wrong: Arc::default(),
        no_pass_yet: auth.no_pass_yet.clone(),
    };
    tokio::spawn(async move {
        tonic::transport::Server::builder()
            .serve_with_incoming(svc, TcpListenerStream::new(listener))
            .await
            .unwrap();
    });
    (addr, schema, game, auth)
}

fn lights(frame: &DynamicMessage) -> Option<bool> {
    json::to_json(frame)["vehicle"]["state"]["lights_enabled"].as_bool()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stream_and_trigger_round_trip() {
    let (addr, schema, game) = serve().await;
    let mut client = TelemetryClient::connect(schema, addr).await.unwrap();

    let mut stream = client.stream().await.unwrap();
    let first = stream.message().await.unwrap().unwrap();
    assert_eq!(lights(&first), Some(true));

    let actions = client.list_actions().await.unwrap();
    assert!(
        actions
            .iter()
            .any(|a| a.action_name == "v_invoke_ping" && a.holdable)
    );

    let mut gate = TriggerGate::new();
    gate.set_enabled(true);
    gate.set_actions(&actions);
    gate.check("v_lights", None, false, Instant::now()).unwrap();
    let out = client.trigger("v_lights", None).await.unwrap();
    assert_eq!(out.status, TriggerStatus::Ok, "{out:?}");
    assert!(!game.lock().unwrap().state.lights_enabled);

    // The stream now shows the lights off.
    let mut off = false;
    while let Some(f) = stream.message().await.unwrap() {
        if lights(&f) == Some(false) {
            off = true;
            break;
        }
    }
    assert!(off, "the trigger shows in the stream");

    // The game's own answers come back typed.
    let out = client.trigger("v_lights", Some(500)).await.unwrap();
    assert_eq!(out.status, TriggerStatus::HoldNotAllowed);
    let out = client.trigger("v_invoke_ping", Some(1500)).await.unwrap();
    assert_eq!(out.status, TriggerStatus::Ok);
    let out = client.trigger("not_listed", None).await.unwrap();
    assert_eq!(out.status, TriggerStatus::UnknownAction);
    // Invalid names never leave the client.
    assert!(client.trigger("Bad Name", None).await.is_err());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn live_loop_throttles_and_reconnects() {
    let (addr, schema, _game) = serve().await;
    let opts = LiveOptions {
        ui_interval: Duration::from_millis(100),
        backoff_min: Duration::from_millis(50),
        backoff_max: Duration::from_millis(50),
        passphrase: None,
        refusal_gap: Duration::ZERO,
    };
    let (handle, mut rx) = live::spawn(schema, addr, opts, 256);
    let mut statuses = Vec::new();
    let mut frames = Vec::new();
    let started = Instant::now();
    // Two connections: the first stream ends with UNAVAILABLE, then the loop reconnects.
    while statuses
        .iter()
        .filter(|s| **s == LinkStatus::Connected)
        .count()
        < 2
    {
        let ev = tokio::time::timeout(Duration::from_secs(10), rx.recv())
            .await
            .expect("an event within 10 s")
            .expect("the loop is running");
        match ev {
            LiveEvent::Status(s) => statuses.push(s),
            LiveEvent::Frame(f) => frames.push((Instant::now(), f)),
        }
    }
    handle.stop();
    assert_eq!(
        &statuses[..4],
        [
            LinkStatus::Connecting,
            LinkStatus::Connected,
            LinkStatus::GameNotRunning,
            LinkStatus::Connecting,
        ]
    );
    // 30 frames over ~600 ms in, at most 10 Hz out (plus the held-back last one).
    let elapsed = started.elapsed().as_secs_f64();
    assert!(!frames.is_empty());
    assert!(
        frames.len() <= (elapsed * 10.0).ceil() as usize + 1,
        "{} frames in {elapsed:.2} s",
        frames.len()
    );
    assert!(frames.len() < FRAMES, "frames were throttled");
    for w in frames.windows(2) {
        assert!(w[1].1.seq > w[0].1.seq);
    }
    let (_, last) = frames.last().unwrap();
    let ship = last.snapshot.ship.as_ref().expect("a ship in the mock");
    assert_eq!(ship.name.as_deref(), Some("Mock Gladius"));
    assert!(last.raw["actor"]["vitals"].is_object());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn connected_shows_before_the_stream_headers_arrive() {
    // The headers come 3 s late; "Connected" must not wait for them.
    let (addr, schema, _game) = serve_holding_headers(Duration::from_secs(3)).await;
    let (handle, mut rx) = live::spawn(schema, addr, LiveOptions::default(), 16);
    let mut statuses = Vec::new();
    let started = Instant::now();
    while !statuses.contains(&LinkStatus::Connected) {
        let ev = tokio::time::timeout(Duration::from_secs(2), rx.recv())
            .await
            .expect("Connected within 2 s, before the headers")
            .expect("the loop is running");
        if let LiveEvent::Status(s) = ev {
            statuses.push(s);
        }
    }
    assert!(started.elapsed() < Duration::from_secs(3));
    assert_eq!(statuses, [LinkStatus::Connecting, LinkStatus::Connected]);
    handle.stop();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn passphrase_goes_in_the_authorization_header() {
    use starorg_telemetry::client::{ClientError, Passphrase};
    let (addr, schema, _game) = serve_with(Duration::ZERO, Some("Bearer open sesame")).await;

    let mut none = TelemetryClient::connect(schema.clone(), addr)
        .await
        .unwrap();
    assert!(matches!(
        none.list_actions().await,
        Err(ClientError::Unauthenticated)
    ));
    assert!(matches!(
        none.stream().await,
        Err(ClientError::Unauthenticated)
    ));

    let pass = Passphrase::new(" open sesame ").unwrap();
    assert_eq!(format!("{pass:?}"), "Passphrase(..)");
    let mut ok = TelemetryClient::connect(schema, addr)
        .await
        .unwrap()
        .with_passphrase(Some(&pass));
    assert!(!ok.list_actions().await.unwrap().is_empty());
    let mut stream = ok.stream().await.unwrap();
    assert!(stream.message().await.unwrap().is_some());
    assert!(!format!("{ok:?}").contains("sesame"));
}

// ---- Dialing: passphrase candidates, address discovery -------------------------------------

use starorg_core::telemetry::PassSource;
use starorg_core::telemetry::discover::{self, AddrOrigin, DialTarget};
use starorg_telemetry::client::Passphrase;
use starorg_telemetry::live::{Dialer, PassTry};

/// A dialer whose answers the test changes as it goes ("files" in memory).
#[derive(Default)]
struct TestDialer {
    targets: Mutex<Vec<DialTarget>>,
    passes: Mutex<Vec<(PassSource, String)>>,
    /// Ports in the order they were dialled.
    dialled: Mutex<Vec<u16>>,
    worked: Mutex<Vec<(u16, Option<PassSource>)>>,
    /// How often the passphrase sources were read.
    reads: Mutex<usize>,
    /// The redial signal the loop listens to (`None`: none).
    redial: Option<Arc<tokio::sync::Notify>>,
}

impl Dialer for TestDialer {
    fn targets(&self) -> Vec<DialTarget> {
        self.targets.lock().unwrap().clone()
    }

    fn passphrases(&self) -> Vec<PassTry> {
        *self.reads.lock().unwrap() += 1;
        self.passes
            .lock()
            .unwrap()
            .iter()
            .map(|(s, v)| PassTry {
                source: *s,
                pass: Passphrase::new(v).unwrap(),
            })
            .collect()
    }

    fn dialling(&self, t: &DialTarget) {
        self.dialled.lock().unwrap().push(t.port);
    }

    fn redial(&self) -> Option<Arc<tokio::sync::Notify>> {
        self.redial.clone()
    }

    fn worked(&self, _: &DialTarget, addr: LoopbackAddr, pass: Option<&PassTry>) {
        self.worked
            .lock()
            .unwrap()
            .push((addr.port(), pass.map(|p| p.source)));
    }
}

fn target(port: u16, proven: bool) -> DialTarget {
    DialTarget {
        host: "127.0.0.1".into(),
        port,
        origin: if proven {
            AddrOrigin::GameLog
        } else {
            AddrOrigin::Default
        },
        proven,
    }
}

fn fast() -> LiveOptions {
    LiveOptions {
        ui_interval: Duration::from_millis(20),
        backoff_min: Duration::from_millis(30),
        backoff_max: Duration::from_millis(60),
        passphrase: None,
        refusal_gap: Duration::from_millis(150),
    }
}

/// Run the loop over `d` until `until` says so about the statuses seen (10 s at most).
async fn dial_until(
    schema: Arc<Schema>,
    d: Arc<TestDialer>,
    mut until: impl FnMut(&[LinkStatus], &TestDialer) -> bool + Send,
) -> Vec<LinkStatus> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let s2 = seen.clone();
    let d2 = d.clone();
    let fut = live::run_dial(schema, d.clone(), fast(), move |ev| {
        if let LiveEvent::Status(s) = ev {
            s2.lock().unwrap().push(s);
        }
        let s = s2.lock().unwrap().clone();
        !until(&s, &d2)
    });
    tokio::time::timeout(Duration::from_secs(10), fut)
        .await
        .expect("done within 10 s");
    seen.lock().unwrap().clone()
}

fn connects(s: &[LinkStatus]) -> usize {
    s.iter().filter(|s| **s == LinkStatus::Connected).count()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_wrong_first_passphrase_then_the_right_second_connects() {
    let (addr, schema, _game, auth) =
        serve_full(Duration::ZERO, Some("Bearer profile-pass"), false).await;
    let d = Arc::new(TestDialer::default());
    *d.targets.lock().unwrap() = vec![target(addr.port(), true)];
    *d.passes.lock().unwrap() = vec![
        (PassSource::UserCfg, "old-cfg-pass".into()),
        (PassSource::Profile, "profile-pass".into()),
    ];
    let s = dial_until(schema, d.clone(), |s, _| connects(s) >= 1).await;
    assert_eq!(s, [LinkStatus::Connecting, LinkStatus::Connected]);
    assert_eq!(
        *d.worked.lock().unwrap(),
        [(addr.port(), Some(PassSource::Profile))]
    );
    // Never a value anywhere but the header of the loopback calls.
    assert!(
        auth.seen
            .lock()
            .unwrap()
            .iter()
            .all(|h| h.starts_with("Bearer "))
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn none_right_is_refused_then_a_typed_one_connects() {
    let (addr, schema, _game, _auth) =
        serve_full(Duration::ZERO, Some("Bearer in-game-pass"), false).await;
    let d = Arc::new(TestDialer::default());
    *d.targets.lock().unwrap() = vec![target(addr.port(), true)];
    *d.passes.lock().unwrap() = vec![
        (PassSource::UserCfg, "a".into()),
        (PassSource::Profile, "b".into()),
    ];
    let s = dial_until(schema, d.clone(), |s, d| {
        // Once refused, the player types the one the game shows under Options > Comms.
        if s.last()
            .is_some_and(|l| matches!(l, LinkStatus::PassphraseRefused { .. }))
        {
            d.passes
                .lock()
                .unwrap()
                .insert(0, (PassSource::Typed, "in-game-pass".into()));
        }
        connects(s) >= 1
    })
    .await;
    assert_eq!(
        s[..2],
        [
            LinkStatus::Connecting,
            LinkStatus::PassphraseRefused {
                tried: vec!["USER.cfg".into(), "game profile".into()]
            },
        ]
    );
    // While refused, the retries report no "connecting" in between (the page and its
    // passphrase field stay put): straight from the refusal to connected.
    assert_eq!(s[2..], [LinkStatus::Connected]);
    assert_eq!(
        d.worked.lock().unwrap().last(),
        Some(&(addr.port(), Some(PassSource::Typed)))
    );
    // No passphrase at all: refused with an empty list (the game still runs).
    let d0 = Arc::new(TestDialer::default());
    *d0.targets.lock().unwrap() = vec![target(addr.port(), true)];
    let s = dial_until(Arc::new(mock::schema()), d0, |s, _| {
        s.iter()
            .any(|l| matches!(l, LinkStatus::PassphraseRefused { .. }))
    })
    .await;
    assert_eq!(s[1], LinkStatus::PassphraseRefused { tried: vec![] });
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_redial_drops_the_running_stream_and_dials_the_new_choice_at_once() {
    // Two loopback stand-ins on ports the system picks (never a real game's port).
    let (a, schema, _ga, _aa) = serve_full(Duration::ZERO, None, false).await;
    let (b, _sb, _gb, _ab) = serve_full(Duration::ZERO, None, false).await;
    let notify = Arc::new(tokio::sync::Notify::new());
    let d = Arc::new(TestDialer {
        redial: Some(notify.clone()),
        ..TestDialer::default()
    });
    *d.targets.lock().unwrap() = vec![target(a.port(), true)];
    let opts = LiveOptions {
        // A long backoff: only the redial can make the second connection come quickly.
        backoff_min: Duration::from_secs(30),
        backoff_max: Duration::from_secs(30),
        ..fast()
    };
    let started = std::time::Instant::now();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let (s2, d2, n2) = (seen.clone(), d.clone(), notify.clone());
    let fut = live::run_dial(schema, d.clone(), opts, move |ev| {
        if let LiveEvent::Status(s) = ev {
            s2.lock().unwrap().push(s);
        }
        let s = s2.lock().unwrap().clone();
        if connects(&s) == 1
            && s.last() == Some(&LinkStatus::Connected)
            && d2.worked.lock().unwrap().len() == 1
        {
            // The user picked the other port: the plan changes, then the signal.
            *d2.targets.lock().unwrap() = vec![target(b.port(), true)];
            n2.notify_one();
        }
        d2.worked.lock().unwrap().len() < 2
    });
    tokio::time::timeout(Duration::from_secs(10), fut)
        .await
        .expect("redialled within 10 s, not after the 30 s backoff");
    assert!(started.elapsed() < Duration::from_secs(10));
    let worked: Vec<u16> = d.worked.lock().unwrap().iter().map(|w| w.0).collect();
    assert_eq!(worked, [a.port(), b.port()]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_passphrase_changed_mid_run_is_read_again_and_reconnects() {
    let (addr, schema, _game, auth) = serve_full(Duration::ZERO, Some("Bearer one"), false).await;
    let d = Arc::new(TestDialer::default());
    *d.targets.lock().unwrap() = vec![target(addr.port(), true)];
    *d.passes.lock().unwrap() = vec![(PassSource::Profile, "one".into())];
    let need = auth.need.clone();
    let s = dial_until(schema, d.clone(), move |s, d| {
        if connects(s) == 1 && s.last() == Some(&LinkStatus::Connected) {
            // The player changes it in the game's options: the game asks for the new one.
            *need.lock().unwrap() = Some("Bearer two".into());
        }
        if s.last()
            .is_some_and(|l| matches!(l, LinkStatus::PassphraseRefused { .. }))
        {
            // ... and the game saves it to the profile, which the next attempt reads.
            *d.passes.lock().unwrap() = vec![(PassSource::Profile, "two".into())];
        }
        connects(s) >= 2
    })
    .await;
    assert!(
        s.contains(&LinkStatus::PassphraseRefused {
            tried: vec!["game profile".into()]
        }),
        "{s:?}"
    );
    assert_eq!(s.last(), Some(&LinkStatus::Connected));
    // Read again on every attempt, bounded by the backoff (not a tight loop).
    let reads = *d.reads.lock().unwrap();
    assert!((2..50).contains(&reads), "{reads} reads");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_probed_port_gets_no_passphrase_until_it_answers_as_the_service() {
    // 1. A program on a probed port that is not the game's service.
    let (decoy, _, _, decoy_auth) = serve_full(Duration::ZERO, None, true).await;
    // 2. The game, on the next probed port.
    let (game, schema, _, game_auth) = serve_full(Duration::ZERO, Some("Bearer p"), false).await;
    // 3. Nothing at all on the first.
    let free = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let d = Arc::new(TestDialer::default());
    *d.targets.lock().unwrap() = vec![
        target(free, false),
        target(decoy.port(), false),
        target(game.port(), false),
    ];
    *d.passes.lock().unwrap() = vec![(PassSource::UserCfg, "p".into())];
    let s = dial_until(schema, d.clone(), |s, _| connects(s) >= 1).await;
    assert_eq!(s.last(), Some(&LinkStatus::Connected));
    assert_eq!(
        *d.dialled.lock().unwrap(),
        [free, decoy.port(), game.port()]
    );
    assert!(
        decoy_auth.seen.lock().unwrap().is_empty(),
        "the decoy never sees it"
    );
    // The game's first call came without the passphrase (the proof), then with it.
    let seen = game_auth.seen.lock().unwrap().clone();
    assert!(!seen.is_empty() && seen.iter().all(|h| h == "Bearer p"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn end_to_end_the_port_from_a_synthetic_game_log_wins_over_50051() {
    // The mock game on a non-default port, named by a synthetic Game.log in a temp channel.
    // The system picks the port, and now and then it picks 50051: then another one.
    let (game, schema) = loop {
        let (game, schema, _, _) = serve_full(Duration::ZERO, Some("Bearer e2e"), false).await;
        if game.port() != 50051 {
            break (game, schema);
        }
    };
    let ch = tempfile::tempdir().unwrap();
    std::fs::write(
        ch.path().join("Game.log"),
        format!(
            "<2026-01-01T00:00:00.000Z> Log started\r\n\
             <2026-01-01T00:00:00.100Z> [User CFG ] server.game.telemetry.enabled=true\r\n\
             <2026-01-01T00:00:03.000Z> [Notice] <GRPC Server> Services configured: 1 [Team_X][gRPC]\r\n\
             <2026-01-01T00:00:03.000Z>    [sc.game.telemetry.v1.GameTelemetryService]: 127.0.0.1:{} [Insecure]\r\n",
            game.port()
        ),
    )
    .unwrap();
    std::fs::write(
        ch.path().join("USER.cfg"),
        "server.game.telemetry.enabled = 1\nserver.game.telemetry.passphrase = e2e\n",
    )
    .unwrap();
    let startup = discover::read_startup(ch.path());
    // The game's process is seen (the test stands for a running game): the line is proven.
    let order = discover::dial_order(&discover::inputs(
        startup.as_ref(),
        &discover::Detected::default(),
        None,
        50051,
        true,
        None,
    ));
    assert!(order[0].proven);
    // Without a game process the same line is left over from a closed game: probed first.
    assert!(
        !discover::dial_order(&discover::inputs(
            startup.as_ref(),
            &discover::Detected::default(),
            None,
            50051,
            false,
            None,
        ))[0]
            .proven
    );
    let d = Arc::new(TestDialer::default());
    *d.targets.lock().unwrap() = order;
    *d.passes.lock().unwrap() = starorg_core::telemetry::passphrase_candidates(ch.path(), None)
        .candidates
        .into_iter()
        .map(|c| (c.source, c.value))
        .collect();
    let s = dial_until(schema, d.clone(), |s, _| connects(s) >= 1).await;
    assert_eq!(s.last(), Some(&LinkStatus::Connected));
    assert_eq!(*d.dialled.lock().unwrap(), [game.port()], "never 50051");
    assert_eq!(
        *d.worked.lock().unwrap(),
        [(game.port(), Some(PassSource::UserCfg))]
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_game_that_rate_limits_wrong_passphrases_still_takes_the_right_second_one() {
    // The game refuses everything for a while after a wrong passphrase (mock: 120 ms, the
    // loop's gap in these tests: 150 ms). A probed port: the passphrase-less proof counts as
    // a wrong one too.
    let (game, schema, _, auth) = serve_full(Duration::ZERO, Some("Bearer right"), false).await;
    *auth.rate_limit.lock().unwrap() = Some(Duration::from_millis(120));
    let d = Arc::new(TestDialer::default());
    *d.targets.lock().unwrap() = vec![target(game.port(), false)];
    *d.passes.lock().unwrap() = vec![
        (PassSource::UserCfg, "wrong".into()),
        (PassSource::Profile, "right".into()),
    ];
    let s = dial_until(schema.clone(), d.clone(), |s, _| connects(s) >= 1).await;
    assert_eq!(s, [LinkStatus::Connecting, LinkStatus::Connected]);
    assert_eq!(
        *d.worked.lock().unwrap(),
        [(game.port(), Some(PassSource::Profile))]
    );

    // Without the pause the game would refuse the right one as rate-limited: that refusal is
    // never reported as a wrong passphrase from a source.
    let mut no_gap = fast();
    no_gap.refusal_gap = Duration::ZERO;
    let seen = Arc::new(Mutex::new(Vec::new()));
    let s2 = seen.clone();
    let d = Arc::new(TestDialer::default());
    *d.targets.lock().unwrap() = vec![target(game.port(), true)];
    *d.passes.lock().unwrap() = vec![
        (PassSource::UserCfg, "wrong".into()),
        (PassSource::Profile, "right".into()),
    ];
    let fut = live::run_dial(schema, d.clone(), no_gap, move |ev| {
        if let LiveEvent::Status(s) = ev {
            s2.lock().unwrap().push(s);
        }
        s2.lock().unwrap().len() < 2
    });
    tokio::time::timeout(Duration::from_secs(10), fut)
        .await
        .unwrap();
    let s = seen.lock().unwrap().clone();
    assert!(
        matches!(&s[1], LinkStatus::Unreachable { reason } if reason.contains("limiting")),
        "{s:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_game_without_a_passphrase_yet_is_running_not_gone() {
    let (game, schema, _, auth) = serve_full(Duration::ZERO, Some("Bearer made"), false).await;
    *auth.no_pass_yet.lock().unwrap() = true;
    let d = Arc::new(TestDialer::default());
    *d.targets.lock().unwrap() = vec![target(game.port(), false)];
    *d.passes.lock().unwrap() = vec![(PassSource::Profile, "made".into())];
    let flag = auth.no_pass_yet.clone();
    let s = dial_until(schema, d.clone(), move |s, _| {
        if s.last() == Some(&LinkStatus::NoPassphraseYet) {
            // The game makes one (first start, or Options > Comms) and saves it.
            *flag.lock().unwrap() = false;
        }
        connects(s) >= 1
    })
    .await;
    assert_eq!(
        s,
        [
            LinkStatus::Connecting,
            LinkStatus::NoPassphraseYet,
            LinkStatus::Connected
        ]
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_refusal_on_a_probed_port_does_not_stop_the_next_port_from_being_tried() {
    // 2942 is held by something else that also asks for a passphrase (another channel's game);
    // this channel's game moved up to the next port.
    let (other, _, _, other_auth) =
        serve_full(Duration::ZERO, Some("Bearer not-yours"), false).await;
    let (game, schema, _, _) = serve_full(Duration::ZERO, Some("Bearer mine"), false).await;
    let d = Arc::new(TestDialer::default());
    *d.targets.lock().unwrap() = vec![target(other.port(), false), target(game.port(), false)];
    *d.passes.lock().unwrap() = vec![(PassSource::UserCfg, "mine".into())];
    let s = dial_until(schema, d.clone(), |s, _| connects(s) >= 1).await;
    assert_eq!(s, [LinkStatus::Connecting, LinkStatus::Connected]);
    assert_eq!(
        *d.worked.lock().unwrap(),
        [(game.port(), Some(PassSource::UserCfg))]
    );
    assert!(!other_auth.seen.lock().unwrap().is_empty());
}
