//! `dev`: the Developer mode explorer from the command line (addendum 7.9). Runs in this
//! process under `catch_unwind` (about 1 s and 0.9 GB peak on LIVE), takes
//! `locks/extract.lock` while Data.p4k is read, writes no cache. Read only: `export-type`
//! writes only the `--out` file, never inside the install or a Wine prefix.

use crate::commands::{JSON_SCHEMA, canonical_lenient, fail, refuse_protected, run_discovery};
use crate::{DevCmd, GlobalOpts, exit};
use serde_json::json;
use starorg_data::deckmap::{self, Geometry, Settings, Up};
use starorg_data::devworker::{self, DevInput, LoadedDcb, TypeExport};
use starorg_data::extract::{ExtractError, guarded};
use starorg_data::starbreaker::DevDatabase;
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

/// The DataCore of the channel (or the test hook's file), read as the app's worker does.
fn load(
    g: &GlobalOpts,
    channel: &str,
    test_dcb: Option<PathBuf>,
) -> Result<(LoadedDcb, Option<PathBuf>), ExitCode> {
    if let Some(dcb) = test_dcb {
        return devworker::load(&DevInput::Dcb { dcb, ini: None })
            .map(|l| (l, None))
            .map_err(|e| fail(g, exit::ERROR, "error", &e.to_string()));
    }
    let d = run_discovery(g);
    let Some(install) = d.default_install() else {
        return Err(fail(
            g,
            exit::NOT_FOUND,
            "not-found",
            "no Star Citizen install found (try --game-dir or --prefix)",
        ));
    };
    let Some(ch) = install.channel(channel) else {
        return Err(fail(
            g,
            exit::NOT_FOUND,
            "not-found",
            &format!("channel {channel} not found in {}", install.root.display()),
        ));
    };
    let Some(dirs) = starorg_core::appdirs::AppDirs::from_env() else {
        return Err(fail(g, exit::ERROR, "error", "cannot find the app folders"));
    };
    // The archive index is the peak (about 0.9 GB): never at the same time as an extraction.
    let _x = match starorg_core::lock::try_lock(&dirs.extract_lock()) {
        Ok(l) => l,
        Err(starorg_core::lock::LockError::Held(_)) => {
            return Err(fail(
                g,
                exit::SKIPPED,
                "busy",
                "another StarOrg Codex run is reading game data; try again",
            ));
        }
        Err(e) => return Err(fail(g, exit::ERROR, "error", &e.to_string())),
    };
    let root = install.root.clone();
    devworker::load(&DevInput::P4k(ch.p4k.clone()))
        .map(|l| (l, Some(root)))
        .map_err(|e| fail(g, exit::ERROR, "error", &e.to_string()))
}

fn parse<'a>(g: &GlobalOpts, bytes: &'a [u8]) -> Result<DevDatabase<'a>, ExitCode> {
    guarded("DataCore parse", || {
        DevDatabase::parse(bytes).map_err(ExtractError::DataCore)
    })
    .map_err(|e| fail(g, exit::ERROR, "error", &e.to_string()))
}

pub fn run(g: &GlobalOpts, cmd: DevCmd) -> ExitCode {
    match cmd {
        DevCmd::Types { channel, test_dcb } => types(g, &channel, TestDcb::from(test_dcb).0),
        DevCmd::Record {
            what,
            channel,
            compact,
            test_dcb,
        } => record(g, &channel, &what, compact, TestDcb::from(test_dcb).0),
        DevCmd::ExportType {
            name,
            out,
            channel,
            ndjson,
            main_only,
            test_dcb,
        } => export_type(
            g,
            &channel,
            &name,
            &out,
            ndjson,
            main_only,
            TestDcb::from(test_dcb).0,
        ),
        DevCmd::Deckmap {
            what,
            out,
            glb,
            keep_glb,
            svg,
            lod,
            up,
            geometry,
            min_deck_area,
            channel,
            test_p4k,
        } => {
            let (Some(up), Some(geometry)) = (Up::parse(&up), Geometry::parse(&geometry)) else {
                return fail(
                    g,
                    exit::USAGE,
                    "usage",
                    "--up x|y|z, --geometry auto|interior|all",
                );
            };
            if !(min_deck_area.is_finite() && min_deck_area >= 0.0) {
                return fail(g, exit::USAGE, "usage", "--min-deck-area must be 0 or more");
            }
            let s = Settings {
                up,
                geometry,
                min_deck_area,
                ..Settings::default()
            };
            let d = DeckmapRun {
                what,
                out,
                glb,
                keep_glb,
                svg,
                lod,
                channel,
                test_p4k: test_p4k.get(),
            };
            deckmap(g, &d, &s)
        }
        cmd @ (DevCmd::Extract { .. }
        | DevCmd::ExportModel { .. }
        | DevCmd::ModelPaints { .. }
        | DevCmd::PrintGlb { .. }
        | DevCmd::ExportSounds { .. }) => crate::asset_cmds::run(g, cmd),
    }
}

/// `--test-dcb` exists only in builds with the `test-hooks` feature.
pub struct TestDcb(pub Option<PathBuf>);

fn types(g: &GlobalOpts, channel: &str, test_dcb: Option<PathBuf>) -> ExitCode {
    let (l, _) = match load(g, channel, test_dcb) {
        Ok(x) => x,
        Err(c) => return c,
    };
    let db = match parse(g, &l.dcb) {
        Ok(d) => d,
        Err(c) => return c,
    };
    let types = db.index().types();
    if g.json {
        println!(
            "{}",
            json!({ "schema": JSON_SCHEMA, "records": db.index().len(), "types": types })
        );
    } else {
        let mut out = std::io::stdout().lock();
        let _ = writeln!(out, "{:<56} {:>8} {:>8}", "type", "records", "main");
        for t in &types {
            let _ = writeln!(out, "{:<56} {:>8} {:>8}", t.name, t.records, t.main);
        }
    }
    ExitCode::from(exit::OK)
}

fn record(
    g: &GlobalOpts,
    channel: &str,
    what: &str,
    compact: bool,
    test_dcb: Option<PathBuf>,
) -> ExitCode {
    let (l, _) = match load(g, channel, test_dcb) {
        Ok(x) => x,
        Err(c) => return c,
    };
    let db = match parse(g, &l.dcb) {
        Ok(d) => d,
        Err(c) => return c,
    };
    let Some(i) = db.index().find(what) else {
        return fail(
            g,
            exit::NOT_FOUND,
            "not-found",
            &format!("no record {what:?} (a GUID, record path or record name)"),
        );
    };
    let mut buf = Vec::new();
    let r = guarded("record export", || {
        db.write_export(i, &mut buf, !compact)
            .map_err(ExtractError::DataCore)
    });
    if let Err(e) = r {
        return fail(g, exit::ERROR, "error", &e.to_string());
    }
    if compact {
        buf.retain(|&b| b != b'\n' && b != b'\r');
    }
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(&buf);
    let _ = writeln!(out);
    ExitCode::from(exit::OK)
}

fn export_type(
    g: &GlobalOpts,
    channel: &str,
    name: &str,
    out: &std::path::Path,
    ndjson: bool,
    main_only: bool,
    test_dcb: Option<PathBuf>,
) -> ExitCode {
    let testing = test_dcb.is_some();
    let (l, root) = match load(g, channel, test_dcb) {
        Ok(x) => x,
        Err(c) => return c,
    };
    let out_abs = canonical_lenient(out);
    if !testing {
        let d = run_discovery(g);
        if let Some(install) = d.default_install()
            && Some(&install.root) == root.as_ref()
            && let Some(code) = refuse_protected(g, &out_abs, install)
        {
            return code;
        }
    }
    if starorg_core::discovery::enclosing_wine_prefix(&out_abs).is_some() {
        return fail(
            g,
            exit::USAGE,
            "usage",
            &format!("--out {} is inside a Wine prefix", out_abs.display()),
        );
    }
    let db = match parse(g, &l.dcb) {
        Ok(d) => d,
        Err(c) => return c,
    };
    let records = db.index().of_type(name, main_only);
    if records.is_empty() {
        return fail(
            g,
            exit::NOT_FOUND,
            "not-found",
            &format!("no records of type {name}"),
        );
    }
    let r = guarded("type export", || {
        let mut x = TypeExport::start(records, &out_abs, ndjson).map_err(ExtractError::Output)?;
        while !x.step(&db, 256).map_err(ExtractError::Output)? {}
        x.finish().map_err(ExtractError::Output)
    });
    match r {
        Ok(done) => {
            if g.json {
                println!(
                    "{}",
                    json!({ "schema": JSON_SCHEMA, "type": name, "records": done.records, "bytes": done.bytes, "out": done.path })
                );
            } else if !g.quiet {
                eprintln!(
                    "starorg-codex: {} {name} records ({} bytes) written to {}",
                    done.records, done.bytes, done.path
                );
            }
            ExitCode::from(exit::OK)
        }
        Err(e) => fail(g, exit::ERROR, "error", &e.to_string()),
    }
}

/// `dev deckmap`'s inputs (the settings apart).
struct DeckmapRun {
    what: String,
    out: PathBuf,
    glb: Option<PathBuf>,
    keep_glb: bool,
    svg: bool,
    lod: u32,
    channel: String,
    test_p4k: Option<PathBuf>,
}

/// A file name part from a ship name (`RSI Constellation` -> `RSI_Constellation`).
fn file_part(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if s.is_empty() { "ship".into() } else { s }
}

/// Refuse an output folder inside the install or a Wine prefix (as `dev print-glb`).
fn deckmap_out(g: &GlobalOpts, out: &std::path::Path) -> Result<PathBuf, ExitCode> {
    let out_abs = canonical_lenient(out);
    let d = run_discovery(g);
    if let Some(install) = d.default_install()
        && let Some(code) = refuse_protected(g, &out_abs, install)
    {
        return Err(code);
    }
    if starorg_core::discovery::enclosing_wine_prefix(&out_abs).is_some() {
        return Err(fail(
            g,
            exit::USAGE,
            "usage",
            &format!("--out {} is inside a Wine prefix", out_abs.display()),
        ));
    }
    Ok(out_abs)
}

/// `dev deckmap` (ship deck map trial, spec `ship-deck-map`): the GLB (exported here, or
/// `--glb`), cut into decks with markers, written as JSON (and SVGs) into `--out`.
fn deckmap(g: &GlobalOpts, d: &DeckmapRun, s: &Settings) -> ExitCode {
    use crate::asset_cmds::{Ticker, asset_fail, check_out, open, target};
    use starorg_core::memlimit;
    use starorg_data::assets::write_atomic;
    let started = std::time::Instant::now();
    let testing = d.test_p4k.is_some();
    let (glb, name, record, lod, source, out_dir) = if let Some(path) = &d.glb {
        let out_dir = match deckmap_out(g, &d.out) {
            Ok(p) => p,
            Err(c) => return c,
        };
        match std::fs::read(path) {
            Ok(b) => (b, d.what.clone(), None, None, "glb", out_dir),
            Err(e) => {
                return fail(
                    g,
                    exit::NOT_FOUND,
                    "not-found",
                    &format!("{}: {e}", path.display()),
                );
            }
        }
    } else {
        let t = match target(g, &d.channel, d.test_p4k.clone()) {
            Ok(t) => t,
            Err(c) => return c,
        };
        let out_dir = match check_out(g, &t, &d.out, testing) {
            Ok(p) => p,
            Err(c) => return c,
        };
        // Measured: the Carrack at LOD 1 peaked at 1.42 GB (2026-12-27), as its Print shell
        // export (1.41-1.43 GB): the interiors come without materials. One Print shell and
        // a quarter for the cutting and other ships (Carrack: 2.0 GB).
        let need = memlimit::model_estimate(false, d.lod, &d.what) * 5 / 4;
        match memlimit::check(
            need,
            crate::mem_opts::current(),
            memlimit::meminfo().available,
        ) {
            memlimit::Fit::OverLimit { need, limit } => {
                return fail(
                    g,
                    exit::ERROR,
                    "memory-limit",
                    &memlimit::over_limit_message("The deck map export", need, limit),
                );
            }
            memlimit::Fit::LowFree { need, free } if !g.quiet && !g.json => {
                eprintln!(
                    "starorg-codex: {}",
                    memlimit::low_free_message("This export", need, free)
                );
            }
            _ => {}
        }
        let (a, lock) = match open(g, &t, testing) {
            Ok(x) => x,
            Err(c) => return c,
        };
        let tick = Ticker::new(g);
        let r = deckmap::scene::export_glb(&a, &d.what, d.lod, &|f, _| {
            tick.tell("export", f);
            true
        });
        drop(lock);
        drop(a);
        match r {
            Ok(x) => (x.glb, x.name, Some(x.record), Some(x.lod), "p4k", out_dir),
            Err(mut e) => {
                // The owner's first Constellation run: its records were renamed.
                let what = d.what.trim();
                if e.code == "not-found" && !what.to_ascii_lowercase().ends_with("_gs") {
                    e.message.push_str(&format!(
                        "; ships renamed in 4.10.197 end in _GS (try {what}_GS); `dev record <name>` finds records"
                    ));
                }
                return asset_fail(g, &e);
            }
        }
    };
    let export_ms = started.elapsed().as_millis() as u64;
    let base = file_part(&name);
    if let Err(e) = std::fs::create_dir_all(&out_dir) {
        return fail(
            g,
            exit::ERROR,
            "error",
            &format!("{}: {e}", out_dir.display()),
        );
    }
    let mut files = Vec::new();
    if d.keep_glb && d.glb.is_none() {
        let p = out_dir.join(format!("{base}-deckmap.glb"));
        if let Err(e) = write_atomic(&p, &glb) {
            return asset_fail(g, &e);
        }
        files.push(p);
    }
    let scene = match deckmap::scene::from_glb(&glb) {
        Ok(x) => x,
        Err(e) => return asset_fail(g, &e),
    };
    let glb_bytes = glb.len() as u64;
    drop(glb);
    let map = deckmap::build(&scene, s);
    drop(scene);
    let ms = started.elapsed().as_millis() as u64;
    let peak_rss = starorg_data::assets::peak_rss_bytes();
    let doc = json!({
        "schema": JSON_SCHEMA,
        "trial": "ship-deck-map",
        "ship": name,
        "record": record,
        "source": source,
        "lod": lod,
        "glb_bytes": glb_bytes,
        "export_ms": export_ms,
        "ms": ms,
        "peak_rss": peak_rss,
        "settings": s,
        "map": map,
    });
    let json_path = out_dir.join(format!("{base}-deckmap.json"));
    let text = serde_json::to_vec_pretty(&doc).unwrap_or_default();
    if let Err(e) = write_atomic(&json_path, &text) {
        return asset_fail(g, &e);
    }
    files.push(json_path);
    if d.svg {
        for k in 0..map.decks.len() {
            let Some(svg) = deckmap::svg::deck_svg(&map, k, &name) else {
                continue;
            };
            let p = out_dir.join(format!("{base}-deck{}.svg", k + 1));
            if let Err(e) = write_atomic(&p, svg.as_bytes()) {
                return asset_fail(g, &e);
            }
            files.push(p);
        }
    }
    let mut kinds: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
    for m in &map.markers {
        *kinds.entry(m.kind).or_default() += 1;
    }
    if g.json {
        println!(
            "{}",
            json!({ "schema": JSON_SCHEMA, "ship": name, "decks": map.decks.len(),
                    "levels": map.decks.iter().map(|d| d.level).collect::<Vec<_>>(),
                    "markers": kinds, "ports": map.ports.len(), "files": files,
                    "export_ms": export_ms, "ms": ms, "peak_rss": peak_rss })
        );
    } else if !g.quiet {
        let mut out = std::io::stderr().lock();
        let st = &map.stats;
        let _ = writeln!(
            out,
            "starorg-codex: {name}: {} triangles ({} interior, floor from {}), {:.0} m² floor faces, {:.0} m² floor seen from above, {:.0} m² walkable, {:.0} m² ramps, {:.0} m² walkable in no deck",
            st.triangles,
            st.interior_triangles,
            st.used,
            st.floor_area,
            st.floor_surface_area,
            st.walkable_area,
            st.ramp_area,
            st.loose_floor_area
        );
        for deck in &map.decks {
            let n = map
                .markers
                .iter()
                .filter(|m| m.deck == Some(deck.index))
                .count();
            let subs = if deck.sublevels.is_empty() {
                String::new()
            } else {
                let s: Vec<String> = deck.sublevels.iter().map(|h| format!("{h:.2}")).collect();
                format!(" and {} m", s.join(", "))
            };
            let _ = writeln!(
                out,
                "starorg-codex:   {}: level {:.2} m{subs} ({:.2} to {:.2}), {:.0} m² floor, {} outline ring(s), {n} markers",
                deck.name,
                deck.level,
                deck.min,
                deck.max,
                deck.floor_area,
                deck.outline.len()
            );
        }
        let k: Vec<String> = kinds.iter().map(|(k, n)| format!("{k} {n}")).collect();
        let _ = writeln!(
            out,
            "starorg-codex: markers: {}; item ports: {}",
            if k.is_empty() {
                "none".into()
            } else {
                k.join(", ")
            },
            map.ports.len()
        );
        let _ = writeln!(
            out,
            "starorg-codex: {:.1} s ({:.1} s reading/export), peak memory {}",
            ms as f64 / 1000.0,
            export_ms as f64 / 1000.0,
            peak_rss
                .map(|b| format!("{:.2} GB", b as f64 / 1e9))
                .unwrap_or_else(|| "unknown".into())
        );
        for f in &files {
            let _ = writeln!(out, "starorg-codex: written {}", f.display());
        }
    }
    ExitCode::from(exit::OK)
}
