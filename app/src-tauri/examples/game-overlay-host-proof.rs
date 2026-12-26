//! Runs the game overlay whole (`starorg_codex_app::game_overlay::Host`, the app's command guard,
//! its capabilities, the mock backend with its synthetic stream) for
//! `scripts/game-overlay-proof.py host`, which runs it in an off-screen KWin. The game is a switch
//! here, and the page a small stand-in that paints what it was sent. Reads one command per line and
//! answers each with one line on stdout. Not part of the app.
//!
//! `game on|off` | `set JSON` | `status` | `preview` | `retry` | `rule on|off` | `monitors` |
//! `pixel X Y` (what the page drew there, in the window) | `quit`; started as `--overlay toggle` it
//! is a second launch, as from a key. `arrange` | `arrange-stop` | `saved JSON` are the main
//! window's part of Arrange on screen, and what it would be told is printed as `main JSON`;
//! `stall SECONDS` makes the host's thread stand still.
//!
//! With `PROOF_DIST` (app/dist) the pages are the app's own, built ones, and with `PROOF_DESIGN`
//! (a file) the design is that one. Then also: `main QUERY` (the app's window at
//! `index.html?QUERY`) | `eval LABEL SCRIPT` (its answer) | `shot LABEL SCALE FILE` (what that
//! window draws, as raw pixels; answers their size and stride) | `page LABEL FILE` (the same of its
//! page alone, asked of WebKit: it needs no frame from the compositor).

use serde_json::{Value, json};
use starorg_codex_app::contract::cockpit::{CockpitBackend, CockpitLayoutsSave};
use starorg_codex_app::contract::game_overlay::{
    GAME_OVERLAY_ARRANGE_EVENT, GameOverlayArrangeRequest, GameOverlayArrangeSavedRequest,
    GameOverlayRuleRequest,
};
use starorg_codex_app::contract::telemetry::{TelemetryBackend, TelemetryConfigureRequest};
use starorg_codex_app::contract::types::ChannelRef;
use starorg_codex_app::contract::{BackendState, mock::MockBackend};
use starorg_codex_app::display::monitors_now;
use std::borrow::Cow;
use std::io::BufRead;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use tauri::utils::assets::{AssetKey, AssetsIter, CspHash};

static GAME: AtomicBool = AtomicBool::new(false);
static STALL: AtomicU64 = AtomicU64::new(0);

const PAGE: &str = "<!doctype html><meta charset=utf-8><style>html,body{margin:0;height:100%;\
    background:transparent}div{position:absolute;width:60px;height:60px}</style>\
    <script src=/page.js></script>";

/// Red: the teammates may be read and the settings may not. Green: the link. Blue: values came.
const SCRIPT: &str = r#"
const I = window.__TAURI_INTERNALS__;
const s = { team: 0, refused: 0, link: '', values: 0, place: null, view: null };
function paint() {
  const g = { sample: 100, streaming: 200 }[s.link] ?? 30;
  document.body.replaceChildren(...(s.place && s.view ? s.view.parts : []).filter((id) => s.place.parts[id]).map((id) => {
    const d = document.createElement('div');
    d.style.left = s.place.parts[id][0] + 'px';
    d.style.top = s.place.parts[id][1] + 'px';
    d.style.background = `rgb(${s.team && s.refused ? 250 : 10}, ${g}, ${s.values ? 150 : 50})`;
    return d;
  }));
}
// Arranging: a beat each second, Esc leaves, and what came in is kept for the script to read.
const P = window.P = { on: null, clicks: [], keys: [], said: {}, active: true, draft: null };
P.call = (cmd, req) => I.invoke(cmd, { req }).then(() => { P.said[cmd] = 'ok'; }, (e) => { P.said[cmd] = e.message ?? String(e); });
const beat = () => {
  P.call('game_overlay_arrange_beat', { session: P.on.session, active: P.active, draft: P.draft });
  P.active = false; P.draft = null;
};
addEventListener('pointerdown', (e) => { P.clicks.push([Math.round(e.clientX), Math.round(e.clientY)]); P.active = true; P.draft = { n: P.clicks.length }; });
addEventListener('keydown', (e) => {
  P.keys.push(e.key); P.active = true;
  if (e.key === 'Escape' && P.on) P.call('game_overlay_arrange_end', { session: P.on.session, why: 'esc' });
});
let timer = 0;
function on({ kind, data }) {
  if (kind === 'arrange') { P.on = data; P.clicks = []; P.keys = []; P.active = true; beat(); timer = setInterval(beat, 1000); }
  if (kind === 'arrange-end') { P.on = null; clearInterval(timer); }
  if (kind === 'place') s.place = data;
  if (kind === 'view') { s.view = data; s.link = data.link; if (data.values) s.values++; }
  if (kind === 'values') s.values++;
  if (kind === 'gone') s.view = null;
  if (kind !== 'beat') paint();
}
const handler = I.transformCallback((e) => on(e.payload));
I.invoke('plugin:event|listen', { event: 'game-overlay-page', target: { kind: 'Any' }, handler }).then(async () => {
  await I.invoke('relay_team').then(() => { s.team = 1; }, () => {});
  await I.invoke('get_settings').then(() => {}, () => { s.refused = 1; });
  await I.invoke('game_overlay_ready');
});
"#;

struct Page;

impl<R: tauri::Runtime> tauri::Assets<R> for Page {
    fn get(&self, key: &AssetKey) -> Option<Cow<'_, [u8]>> {
        if let Ok(dist) = std::env::var("PROOF_DIST") {
            return std::fs::read(format!("{dist}{}", key.as_ref()))
                .ok()
                .map(Cow::Owned);
        }
        match key.as_ref() {
            "/game-overlay.html" => Some(PAGE.as_bytes().into()),
            "/page.js" => Some(SCRIPT.as_bytes().into()),
            _ => None,
        }
    }
    fn iter(&self) -> Box<AssetsIter<'_>> {
        Box::new(std::iter::empty())
    }
    fn csp_hashes(&self, _: &AssetKey) -> Box<dyn Iterator<Item = CspHash<'_>> + '_> {
        Box::new(std::iter::empty())
    }
}

/// A design with two parts, saved as the designer saves it, and Live telemetry on.
fn backend() -> BackendState {
    let b = MockBackend::new(std::time::Duration::from_millis(5));
    let mut view = b.cockpit_layouts_get().expect("the designs");
    let part = |id: &str, x: f64| json!({"id": id, "panel": "builtin-speed", "x": x, "y": 0.1, "w": 0.3, "h": 0.3});
    let design = json!({"kind": "overlay", "name": "Proof", "w": 1920, "h": 1080,
        "pages": [{"id": "fly", "parts": [part("a", 0.0), part("b", 0.7)]}]});
    let design = match std::env::var("PROOF_DESIGN") {
        Ok(file) => serde_json::from_slice(&std::fs::read(file).expect("the design's file"))
            .expect("a design"),
        Err(_) => design,
    };
    view.doc.overlay_designs.insert("overlay-1".into(), design);
    let base_rev = view.doc.rev;
    b.cockpit_layouts_save(CockpitLayoutsSave {
        doc: view.doc,
        base_rev,
    })
    .expect("saved");
    let st = b.telemetry_status().expect("telemetry");
    let mut settings = st.settings;
    settings.enabled = true;
    b.telemetry_configure(TelemetryConfigureRequest {
        settings,
        target: st.channels.iter().find(|c| c.offered).map(|c| ChannelRef {
            install: c.install.clone(),
            channel: c.channel.clone(),
        }),
        replace_other: false,
    })
    .expect("telemetry on");
    BackendState::new(b)
}

fn answer(b: &BackendState, line: &str) -> Result<Value, String> {
    let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
    let b = b.0.as_ref();
    let st = match word {
        "game" => {
            GAME.store(rest == "on", Ordering::SeqCst);
            b.game_overlay_status()
        }
        "status" => b.game_overlay_status(),
        "set" => b.game_overlay_set(serde_json::from_str(rest).map_err(|e| e.to_string())?),
        "preview" => b.game_overlay_preview(),
        "retry" => b.game_overlay_retry(),
        "rule" => b.game_overlay_rule(GameOverlayRuleRequest {
            install: rest == "on",
        }),
        "arrange" => b.game_overlay_arrange(GameOverlayArrangeRequest {
            slot: "overlay-1".into(),
            kit: json!({"v": 1}),
            resume: rest == "resume",
        }),
        "arrange-stop" => b.game_overlay_arrange_stop(),
        "saved" => {
            let r: GameOverlayArrangeSavedRequest =
                serde_json::from_str(rest).map_err(|e| e.to_string())?;
            b.game_overlay_arrange_saved(r)
        }
        _ => return Err("no such command".into()),
    };
    st.map(|s| json!(s)).map_err(|e| e.message)
}

/// What window `label` itself draws from `x y` on, `scale` times as large, as BGRA with its stride:
/// a KWin without a graphics card takes no picture. No size: the whole window.
#[cfg(target_os = "linux")]
fn drawn(
    app: &tauri::AppHandle,
    label: &str,
    (x, y): (f64, f64),
    scale: f64,
    size: Option<(i32, i32)>,
) -> Result<(Vec<u8>, i32, i32, i32), String> {
    use gtk::{cairo, prelude::*};
    use tauri::Manager;
    let window = app.get_webview_window(label).ok_or("no window")?;
    let (tx, rx) = std::sync::mpsc::channel();
    let draw = move || -> Result<_, String> {
        let w = window.gtk_window().map_err(|e| e.to_string())?;
        let whole = |n: i32| (f64::from(n) * scale).round() as i32;
        let (width, height) =
            size.unwrap_or((whole(w.allocated_width()), whole(w.allocated_height())));
        let mut to = cairo::ImageSurface::create(cairo::Format::ARgb32, width, height)
            .map_err(|e| e.to_string())?;
        {
            let cr = cairo::Context::new(&to).map_err(|e| e.to_string())?;
            cr.scale(scale, scale);
            cr.translate(-x, -y);
            w.draw(&cr);
        }
        let stride = to.stride();
        let px = to.data().map_err(|e| e.to_string())?.to_vec();
        Ok((px, width, height, stride))
    };
    app.run_on_main_thread(move || {
        let _ = tx.send(draw());
    })
    .map_err(|e| e.to_string())?;
    rx.recv().map_err(|e| e.to_string())?
}

#[cfg(not(target_os = "linux"))]
fn drawn(
    _: &tauri::AppHandle,
    _: &str,
    _: (f64, f64),
    _: f64,
    _: Option<(i32, i32)>,
) -> Result<(Vec<u8>, i32, i32, i32), String> {
    Err("Linux only".into())
}

fn pixel(app: &tauri::AppHandle, at: &str) -> Result<Value, String> {
    let (x, y) = at
        .split_once(' ')
        .and_then(|(x, y)| Some((x.parse::<f64>().ok()?, y.parse::<f64>().ok()?)))
        .ok_or("pixel X Y")?;
    let (px, ..) = drawn(app, "game-overlay", (x, y), 1.0, Some((1, 1)))?;
    Ok(json!([px[2], px[1], px[0]]))
}

fn shot(app: &tauri::AppHandle, what: &str) -> Result<Value, String> {
    let mut words = what.splitn(3, ' ');
    let (Some(label), Some(Ok(scale)), Some(file)) =
        (words.next(), words.next().map(str::parse), words.next())
    else {
        return Err("shot LABEL SCALE FILE".into());
    };
    let (px, w, h, stride) = drawn(app, label, (0.0, 0.0), scale, None)?;
    std::fs::write(file, px).map_err(|e| e.to_string())?;
    Ok(json!({"w": w, "h": h, "stride": stride}))
}

/// What the page of window `label` looks like, by WebKit's own picture of it.
#[cfg(target_os = "linux")]
fn page(app: &tauri::AppHandle, what: &str) -> Result<Value, String> {
    use gtk::{cairo, gio};
    use tauri::Manager;
    use webkit2gtk::{SnapshotOptions, SnapshotRegion, WebViewExt};
    let (label, file) = what.split_once(' ').ok_or("page LABEL FILE")?;
    let window = app.get_webview_window(label).ok_or("no window")?;
    let (tx, rx) = std::sync::mpsc::channel();
    let read = |got: Result<cairo::Surface, gtk::glib::Error>| -> Result<_, String> {
        let surface = got.map_err(|e| e.to_string())?;
        let mut img = cairo::ImageSurface::try_from(surface).map_err(|_| "not a picture")?;
        let (w, h, stride) = (img.width(), img.height(), img.stride());
        let px = img.data().map_err(|e| e.to_string())?.to_vec();
        Ok((px, w, h, stride))
    };
    window
        .with_webview(move |webview| {
            webview.inner().snapshot(
                SnapshotRegion::Visible,
                SnapshotOptions::TRANSPARENT_BACKGROUND,
                None::<&gio::Cancellable>,
                move |got| {
                    let _ = tx.send(read(got));
                },
            );
        })
        .map_err(|e| e.to_string())?;
    let (px, w, h, stride) = rx
        .recv_timeout(std::time::Duration::from_secs(20))
        .map_err(|_| "no picture from the page")??;
    std::fs::write(file, px).map_err(|e| e.to_string())?;
    Ok(json!({"w": w, "h": h, "stride": stride}))
}

#[cfg(not(target_os = "linux"))]
fn page(_: &tauri::AppHandle, _: &str) -> Result<Value, String> {
    Err("Linux only".into())
}

/// Opens the app's own window, as the config makes it.
fn open_main(app: &tauri::AppHandle, query: &str) -> Result<Value, String> {
    let url = tauri::WebviewUrl::App(format!("index.html?{query}").into());
    tauri::WebviewWindowBuilder::new(app, "main", url)
        .title("StarOrg Codex")
        .inner_size(1200.0, 780.0)
        .build()
        .map(|_| json!(true))
        .map_err(|e| e.to_string())
}

/// What `script` gives in window `label`; an error when the page does not answer.
fn eval(app: &tauri::AppHandle, what: &str) -> Result<Value, String> {
    use tauri::Manager;
    let (label, script) = what.split_once(' ').ok_or("eval LABEL SCRIPT")?;
    let window = app.get_webview_window(label).ok_or("no window")?;
    let (tx, rx) = std::sync::mpsc::channel();
    window
        .eval_with_callback(script, move |got| {
            let _ = tx.send(got);
        })
        .map_err(|e| e.to_string())?;
    let got = rx
        .recv_timeout(std::time::Duration::from_secs(5))
        .map_err(|_| "no answer from the page")?;
    Ok(serde_json::from_str(&got).unwrap_or(json!(got)))
}

fn main() {
    let mut context = tauri::generate_context!();
    let config = context.config_mut();
    config.app.windows.clear();
    // The page below, not a dev server's.
    config.build.dev_url = None;
    context.set_assets(Box::new(Page));
    let backend = backend();
    let single = tauri_plugin_single_instance::Builder::new()
        .callback(|app, args, _| {
            starorg_codex_app::deeplink::on_second_instance(app, args);
            println!("second launch");
        })
        .dbus_id("tools.starorg.codex.proof");
    let app = starorg_codex_app::builder(
        tauri::Builder::default(),
        Default::default(),
        backend.clone(),
    )
    .plugin(single.build())
    .build(context)
    .expect("the app");
    let find = || {
        // On the host's own thread: it stands still.
        std::thread::sleep(std::time::Duration::from_secs(
            STALL.swap(0, Ordering::SeqCst),
        ));
        GAME.load(Ordering::SeqCst)
            .then_some(1)
            .into_iter()
            .collect()
    };
    let host = backend.0.telemetry_host().game_overlay().clone();
    host.run(app.handle(), &backend.0, find);
    use tauri::Listener;
    app.listen_any(GAME_OVERLAY_ARRANGE_EVENT, |e| {
        println!("main {}", e.payload());
    });
    let handle = app.handle().clone();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            if line == "quit" {
                break;
            }
            if let Some(s) = line.strip_prefix("stall ") {
                STALL.store(s.parse().unwrap_or(0), Ordering::SeqCst);
                println!("ok true");
                continue;
            }
            if line == "monitors" {
                println!("ok {}", json!(monitors_now(&handle).monitors));
                continue;
            }
            let got = match line.split_once(' ') {
                Some(("pixel", at)) => pixel(&handle, at),
                Some(("shot", what)) => shot(&handle, what),
                Some(("page", what)) => page(&handle, what),
                Some(("main", query)) => open_main(&handle, query),
                Some(("eval", what)) => eval(&handle, what),
                _ => answer(&backend, &line),
            };
            match got {
                Ok(v) => println!("ok {v}"),
                Err(e) => println!("err {e}"),
            }
        }
        handle.exit(0);
    });
    app.run(move |_, event| match event {
        // The overlay's own coming and going does not end the app.
        tauri::RunEvent::ExitRequested {
            code: None, api, ..
        } => api.prevent_exit(),
        tauri::RunEvent::Exit => host.shutdown(std::time::Duration::from_secs(1)),
        _ => {}
    });
}
