//! Drives the game overlay's window (`starorg_codex_app::game_overlay`) by hand, for
//! `scripts/game-overlay-proof.py`, which runs it in an off-screen KWin. Reads one command per
//! line and answers each with one line on stdout. Not part of the app.
//!
//! `support` | `rule-on X Y W H` | `rule-off` | `open` | `place X Y W H [M]` (on
//! monitor M, counted from 0) | `show` | `hide` | `text T` | `close` | `quit`

#[cfg(target_os = "linux")]
fn main() {
    linux::main();
}

#[cfg(not(target_os = "linux"))]
fn main() {}

#[cfg(target_os = "linux")]
mod linux {
    use std::io::BufRead;

    use starorg_codex_app::game_overlay::{Area, Place, Surface, kwin_rule, supported};
    use tauri::{Wry, test::mock_context, test::noop_assets};

    const PAGE: &str = "<body style='margin:0;background:transparent;color:#fff;\
        font:700 28px sans-serif'><div style='position:absolute;left:24px;top:24px;padding:16px 24px;\
        background:rgba(10,24,40,.75);border:2px solid #40c8ff'>GAME OVERLAY <span id=t>1</span>\
        </div><div style='position:absolute;right:0;bottom:0;width:40px;height:40px;\
        background:#ff3080'></div>";

    type Answer = Result<String, String>;

    fn text(e: impl std::fmt::Display) -> String {
        e.to_string()
    }

    fn area(args: &[&str]) -> Result<Area, String> {
        let n: Vec<i32> = args.iter().filter_map(|a| a.parse().ok()).collect();
        match n[..] {
            [x, y, width, height] => Ok(Area {
                x,
                y,
                width,
                height,
            }),
            _ => Err("four numbers".into()),
        }
    }

    fn run(
        app: &tauri::AppHandle<Wry>,
        surface: &mut Option<Surface<Wry>>,
        words: &[&str],
    ) -> Answer {
        let monitor = |i: usize| {
            let all = app.available_monitors().map_err(text)?;
            all.get(i).map(Area::of).ok_or("no monitor".to_owned())
        };
        let ok = |()| "ok".to_owned();
        let open = |s: &Option<Surface<Wry>>| s.is_some().then_some(()).ok_or("not open");
        match words {
            ["support"] => supported(app).map(|s| format!("{s:?}")).map_err(text),
            ["rule-on", at @ ..] => {
                let file = kwin_rule::rules_file().map_err(text)?;
                kwin_rule::install(&file, area(at)?).map(ok).map_err(text)
            }
            ["rule-off"] => {
                let file = kwin_rule::rules_file().map_err(text)?;
                kwin_rule::remove(&file).map(ok).map_err(text)
            }
            ["open"] => {
                let url =
                    tauri::WebviewUrl::CustomProtocol("proof://localhost/".parse().map_err(text)?);
                let builder = tauri::WebviewWindowBuilder::new(app, "game-overlay", url);
                let s = Surface::init(app, builder, &Place::whole(monitor(0)?)).map_err(text)?;
                s.on_page_gone(|| println!("page-gone")).map_err(text)?;
                let route = format!("{:?}", s.route());
                *surface = Some(s);
                Ok(route)
            }
            ["close"] => surface
                .take()
                .map_or(Err("not open".into()), |s| s.close().map(ok).map_err(text)),
            [command, args @ ..] => {
                open(surface)?;
                let s = surface.as_ref().ok_or("not open")?;
                match *command {
                    "place" => {
                        let place = Place {
                            monitor: monitor(
                                args.get(4).and_then(|m| m.parse().ok()).unwrap_or(0),
                            )?,
                            on: area(&args[..args.len().min(4)])?,
                        };
                        s.place(&place, false).map(ok).map_err(text)
                    }
                    "show" => s.show().map(ok).map_err(text),
                    "hide" => s.hide().map(ok).map_err(text),
                    "text" => s
                        .window()
                        .eval(format!(
                            "document.getElementById('t').textContent={:?}",
                            args.join(" ")
                        ))
                        .map(ok)
                        .map_err(text),
                    _ => Err("unknown command".into()),
                }
            }
            [] => Err("empty".into()),
        }
    }

    pub fn main() {
        let app = tauri::Builder::<Wry>::new()
            .register_uri_scheme_protocol("proof", |_, _| {
                tauri::http::Response::builder()
                    .header("Content-Type", "text/html")
                    .body(PAGE.as_bytes())
                    .expect("a fixed answer")
            })
            .build(mock_context(noop_assets()))
            .expect("the app builds");
        let handle = app.handle().clone();
        std::thread::spawn(move || {
            let mut surface = None;
            for line in std::io::stdin().lock().lines().map_while(Result::ok) {
                let words: Vec<&str> = line.split_whitespace().collect();
                if words == ["quit"] {
                    break;
                }
                match run(&handle, &mut surface, &words) {
                    Ok(a) => println!("ok {a}"),
                    Err(e) => println!("err {e}"),
                }
            }
            handle.exit(0);
        });
        app.run(|_, event| {
            // The last window closing is not the end of the test.
            if let tauri::RunEvent::ExitRequested {
                code: None, api, ..
            } = event
            {
                api.prevent_exit();
            }
        });
    }
}
