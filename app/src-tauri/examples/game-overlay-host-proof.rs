//! Runs the game overlay whole (`starorg_codex_app::game_overlay::Host`, the app's command guard,
//! its capabilities, the mock backend with its synthetic stream) for
//! `scripts/game-overlay-proof.py host`, which runs it in an off-screen KWin. The game is a switch
//! here, and the page a small stand-in that paints what it was sent. Reads one command per line and
//! answers each with one line on stdout. Not part of the app.
//!
//! `game on|off` | `set JSON` | `status` | `preview` | `retry` | `rule on|off` | `monitors` |
//! `pixel X Y` (what the page drew there, in the window) | `quit`; started as `--overlay toggle` it is a second launch, as from a key.

use serde_json::{Value, json};
use starorg_codex_app::contract::cockpit::{CockpitBackend, CockpitLayoutsSave};
use starorg_codex_app::contract::game_overlay::GameOverlayRuleRequest;
use starorg_codex_app::contract::telemetry::{TelemetryBackend, TelemetryConfigureRequest};
use starorg_codex_app::contract::types::ChannelRef;
use starorg_codex_app::contract::{BackendState, mock::MockBackend};
use starorg_codex_app::display::monitors_now;
use std::borrow::Cow;
use std::io::BufRead;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::utils::assets::{AssetKey, AssetsIter, CspHash};

static GAME: AtomicBool = AtomicBool::new(false);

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
function on({ kind, data }) {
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
        _ => return Err("no such command".into()),
    };
    st.map(|s| json!(s)).map_err(|e| e.message)
}

/// The colour the window itself draws at `x y`: a KWin without a graphics card takes no picture.
#[cfg(target_os = "linux")]
fn pixel(app: &tauri::AppHandle, at: &str) -> Result<Value, String> {
    use gtk::{cairo, prelude::*};
    use tauri::Manager;
    let (x, y) = at
        .split_once(' ')
        .and_then(|(x, y)| Some((x.parse::<f64>().ok()?, y.parse::<f64>().ok()?)))
        .ok_or("pixel X Y")?;
    let window = app.get_webview_window("game-overlay").ok_or("no window")?;
    let (tx, rx) = std::sync::mpsc::channel();
    let draw = move || -> Result<Value, String> {
        let w = window.gtk_window().map_err(|e| e.to_string())?;
        let mut to =
            cairo::ImageSurface::create(cairo::Format::ARgb32, 1, 1).map_err(|e| e.to_string())?;
        {
            let cr = cairo::Context::new(&to).map_err(|e| e.to_string())?;
            cr.translate(-x, -y);
            w.draw(&cr);
        }
        let px = to.data().map_err(|e| e.to_string())?;
        Ok(json!([px[2], px[1], px[0]]))
    };
    app.run_on_main_thread(move || {
        let _ = tx.send(draw());
    })
    .map_err(|e| e.to_string())?;
    rx.recv().map_err(|e| e.to_string())?
}

#[cfg(not(target_os = "linux"))]
fn pixel(_: &tauri::AppHandle, _: &str) -> Result<Value, String> {
    Err("Linux only".into())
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
        GAME.load(Ordering::SeqCst)
            .then_some(1)
            .into_iter()
            .collect()
    };
    let host = backend.0.telemetry_host().game_overlay().clone();
    host.run(app.handle(), &backend.0, find);
    let handle = app.handle().clone();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            if line == "quit" {
                break;
            }
            if line == "monitors" {
                println!("ok {}", json!(monitors_now(&handle).monitors));
                continue;
            }
            let got = match line.strip_prefix("pixel ") {
                Some(at) => pixel(&handle, at),
                None => answer(&backend, &line),
            };
            match got {
                Ok(v) => println!("ok {v}"),
                Err(e) => println!("err {e}"),
            }
        }
        handle.exit(0);
    });
    app.run(move |_, event| match event {
        // No main window here: the overlay's own coming and going does not end the app.
        tauri::RunEvent::ExitRequested {
            code: None, api, ..
        } => api.prevent_exit(),
        tauri::RunEvent::Exit => host.shutdown(std::time::Duration::from_secs(1)),
        _ => {}
    });
}
