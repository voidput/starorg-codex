//! A manual LAN view host for driving pairing from a real browser (never part of `cargo test`'s
//! default run: `#[ignore]`). It listens on a private address of this PC, or on 127.0.0.1 only, on the mock backend,
//! serves the built paired page from `app/dist`, and takes the PC's side from files in a
//! control folder, so a headless browser (or a phone) can pair against it:
//!
//! ```sh
//! LAN_HARNESS_IP=127.0.0.1 LAN_HARNESS_PORT=8790 LAN_HARNESS_DIR=$PWD/target/lan-harness \
//!   cargo test -p starorg-codex-app --features lan lan::harness -- --ignored --nocapture
//! ```
//!
//! Commands (write one word to `<dir>/cmd`; it is taken and removed): `open` (a pairing window;
//! its URL goes to `<dir>/pair.url` and its code to `<dir>/pair.code`, files only), `accept`,
//! `decline`, `cancel`, `screens` and `actions` (turn that switch on for every device, `noscreens`
//! and `noactions` off; `actions`
//! also allows game actions), `screen <id>` (the PC sets that cockpit screen for every
//! device; `screen` alone: the device chooses), `layouts` (saves `<dir>/layouts.json` as the cockpit
//! layouts file), `restart` (a new host over the same device file, like an app restart),
//! `quit`. `<dir>/state.json` says whether a window is open and what request waits; every
//! Activity line the host writes goes to `<dir>/activity.log`.

use super::*;
use crate::contract::mock::MockBackend;
use assets::MemoryAssets;
use std::fs;
use std::path::Path;

fn mime(p: &str) -> &'static str {
    match p.rsplit('.').next().unwrap_or_default() {
        "html" => "text/html",
        "js" => "text/javascript",
        "css" => "text/css",
        "json" => "application/json",
        "woff2" => "font/woff2",
        "png" => "image/png",
        "svg" => "image/svg+xml",
        _ => "application/octet-stream",
    }
}

fn dist_files(root: &Path) -> Vec<(String, Vec<u8>, String)> {
    let mut out = Vec::new();
    let mut todo = vec![root.to_path_buf()];
    while let Some(d) = todo.pop() {
        for e in fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                todo.push(p);
            } else if let Ok(b) = fs::read(&p) {
                let rel = p
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                let t = mime(&rel).to_owned();
                out.push((rel, b, t));
            }
        }
    }
    out
}

struct Run {
    b: Arc<MockBackend>,
}

impl Run {
    fn new(ip: IpAddr, port: u16, dir: &Path, dist: &Path, tokens: Arc<dyn TokenStore>) -> Self {
        let mut b = MockBackend::default();
        // 127.0.0.1: a loopback socket of this PC only (a headless browser on it).
        b.telemetry.set_lan(if ip.is_loopback() {
            LanHost::loopback_for_tests()
        } else {
            LanHost::with_availability(true)
        });
        let b = Arc::new(b);
        let weak: BackendRef = Arc::downgrade(&b) as _;
        let lan = b.telemetry.lan().clone();
        lan.attach_backend(weak);
        lan.set_store(Some(dir.join("lan-devices.json")), tokens);
        lan.set_assets(Arc::new(MemoryAssets(dist_files(dist))));
        let log = dir.join("activity.log");
        lan.set_activity(Arc::new(move |line: &str, warn: bool| {
            use std::io::Write as _;
            if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(&log) {
                let _ = writeln!(f, "{} {line}", if warn { "WARN" } else { "INFO" });
            }
        }));
        let hold = Arc::downgrade(&b);
        lan.set_on_hold(Arc::new(move || {
            if let Some(b) = hold.upgrade() {
                let _ = b.telemetry_bridge_sync();
            }
        }));
        let asked = if ip.is_loopback() {
            IpAddr::V4(Ipv4Addr::new(192, 168, 1, 2))
        } else {
            ip
        };
        let changes = lan.sync(Some((asked, port)));
        eprintln!("harness: {changes:?}");
        // LAN view's own settings, and Live telemetry on (the mock's PTU channel streams):
        // a device's open event stream then holds the stream, as in the app.
        b.tele().lan = starorg_core::config::LanPrefs {
            enabled: true,
            bind: Some(asked.to_string()),
            port,
        };
        if std::env::var("LAN_HARNESS_TELEMETRY").as_deref() != Ok("off") {
            use crate::contract::telemetry::{
                TelemetryBackend, TelemetryConfigureRequest, TelemetrySettings,
            };
            let _ = b.telemetry_configure(TelemetryConfigureRequest {
                target: Some(crate::contract::types::ChannelRef {
                    install: "inst-7f3a".into(),
                    channel: "PTU".into(),
                }),
                settings: TelemetrySettings {
                    enabled: true,
                    port: 2942,
                    triggers: false,
                    record: false,
                    gamelog: false,
                    people: false,
                    sessions: false,
                    missions: false,
                },
                replace_other: false,
            });
        }
        Self { b }
    }

    fn host(&self) -> LanHost {
        self.b.telemetry.lan().clone()
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        self.host().sync(None);
    }
}

#[test]
#[ignore = "manual: drives a real browser against a LAN address of this PC"]
fn harness() {
    let (Ok(ip), Ok(port), Ok(dir)) = (
        std::env::var("LAN_HARNESS_IP"),
        std::env::var("LAN_HARNESS_PORT"),
        std::env::var("LAN_HARNESS_DIR"),
    ) else {
        eprintln!("harness: set LAN_HARNESS_IP, LAN_HARNESS_PORT and LAN_HARNESS_DIR");
        return;
    };
    let ip: IpAddr = ip.parse().expect("an IPv4 address");
    let port: u16 = port.parse().expect("a port");
    let dir = PathBuf::from(dir);
    fs::create_dir_all(&dir).unwrap();
    let dist = std::env::var("LAN_HARNESS_DIST")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../dist"));
    let tokens: Arc<dyn TokenStore> = Arc::new(crate::tokens::MemoryStore::default());
    let mut run = Some(Run::new(ip, port, &dir, &dist, tokens.clone()));
    let cmd = dir.join("cmd");
    let deadline = Instant::now()
        + Duration::from_secs(
            std::env::var("LAN_HARNESS_SECS")
                .ok()
                .and_then(|s| s.parse().ok())
                .unwrap_or(1800),
        );
    while Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(100));
        let host = run.as_ref().map(Run::host);
        if let Some(h) = &host {
            let st = h.status(
                LanSettings {
                    enabled: true,
                    bind: Some(ip.to_string()),
                    port,
                },
                true,
            );
            let v = json!({
                "streaming": run.as_ref().and_then(|r| r.b.telemetry.target()).is_some(),
                "listening": st.url.is_some(),
                "window": st.pairing.is_some(),
                "request": st.request.as_ref().map(|r| json!({"request": r.request, "name": r.name, "check": r.check, "from": r.from})),
                "devices": st.devices.len(),
            });
            let _ = fs::write(dir.join("state.json"), v.to_string());
        }
        let Ok(c) = fs::read_to_string(&cmd) else {
            continue;
        };
        let _ = fs::remove_file(&cmd);
        let c = c.trim();
        eprintln!("harness: {c}");
        let Some(h) = host else { break };
        match c {
            "open" => {
                h.pair_begin().unwrap();
                let st = h.status(
                    LanSettings {
                        enabled: true,
                        bind: Some(ip.to_string()),
                        port,
                    },
                    true,
                );
                let p = st.pairing.unwrap();
                fs::write(dir.join("pair.url"), &p.url).unwrap();
                fs::write(dir.join("pair.code"), &p.code).unwrap();
            }
            "accept" | "decline" => {
                if let Some(r) = h.core.pending() {
                    let out = h.pair_decide(&r.request, c == "accept");
                    eprintln!("harness: {c} -> {:?}", out.map_err(|e| e.message));
                }
            }
            "cancel" => h.pair_cancel(),
            "layouts" => {
                use crate::contract::cockpit::{CockpitBackend as _, CockpitLayoutsSave};
                let Some(r) = &run else { break };
                let text = fs::read_to_string(dir.join("layouts.json")).unwrap_or_default();
                let base_rev = r.b.cockpit_layouts_get().map_or(0, |v| v.doc.rev);
                let out = serde_json::from_str(&text)
                    .map_err(|e| e.to_string())
                    .and_then(|doc| {
                        r.b.cockpit_layouts_save(CockpitLayoutsSave { doc, base_rev })
                            .map_err(|e| e.message)
                    });
                eprintln!("harness: layouts -> {:?}", out.map(|v| v.doc.rev));
            }
            "screens" | "noscreens" | "actions" | "noactions" => {
                let Some(r) = &run else { break };
                let devices = lock(&h.core.devices).list();
                for d in devices {
                    if c.ends_with("screens") {
                        let _ = h.device_screens(&d.id, c == "screens");
                    } else {
                        let _ = h.device_update(&d.id, None, Some(c == "actions"));
                    }
                }
                if c == "actions" {
                    r.b.tele().settings.triggers = true;
                }
            }
            _ if c == "screen" || c.starts_with("screen ") => {
                let id = c.strip_prefix("screen ").map(str::to_owned);
                let devices = lock(&h.core.devices).list();
                for d in devices {
                    let out = h.device_screen(&d.id, id.clone());
                    eprintln!("harness: {c} -> {:?}", out.map_err(|e| e.message));
                }
            }
            "restart" => {
                drop(run.take());
                run = Some(Run::new(ip, port, &dir, &dist, tokens.clone()));
            }
            "quit" => break,
            other => eprintln!("harness: unknown command {other}"),
        }
    }
}
