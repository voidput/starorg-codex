//! Hangar and contested-zone timers in contract form (docs/plans/specs/v21-timers-sounds-links.md 1
//! and 2). What the player set is `timers.json` beside `app.json` in the app's config folder; every
//! moment is worked out in `starorg_core::timers` from this PC's clock. No network request, and it
//! does not need Live telemetry. Mirrored in `app/src/lib/contract/timers.ts`.
//!
//! - `timers_get`: the timers as they are now, with the moments they change; a window counts down to
//!   those and asks again at `refresh_at_ms`.
//! - `timers_change`: one change ([`Change`]), saved; every window is told ([`TIMERS_EVENT`]).
//! - Alerts: [`crate::timers`] sends what came due as [`TIMER_ALERTS_EVENT`], each with its sound
//!   plan from the alert sound choices (`[experimental]`, by alert id). They follow the timers' own
//!   switches, not Live telemetry's Notifications.
//! - The file is kept as the refinery orders' is (contract/refinery.rs): one made by a newer version
//!   is never written over, a damaged one is kept aside by the next save.

use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};
use starorg_core::timers::{self as core, BUILT_IN, Change, CorrectedBy, Due, Light, Timers};
use starorg_telemetry::alerts::{Alert, Severity};
use tauri::Emitter;

use super::types::*;
use super::{BackendState, run};

pub const TIMERS_FILE: &str = "timers.json";
const TIMERS_DAMAGED: &str = "timers.damaged";
pub const TIMERS_VERSION: u32 = 1;
const MAX_BYTES: u64 = 256 * 1024;

/// A timer changed in some window: read them again. No payload.
pub const TIMERS_EVENT: &str = "timers";
/// The timers' alerts that just came due (`Vec<TelemetryAlert>`).
pub const TIMER_ALERTS_EVENT: &str = "timer-alerts";

pub type TimersChange = Change;

/// Where the hangar timing comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimingSource {
    BuiltIn,
    Offset,
    JustOpened,
    JustClosed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HangarTiming {
    pub source: TimingSource,
    /// The patch the built-in values were read on, and when.
    pub patch: String,
    pub values_ms: i64,
    pub offset_s: i64,
    /// When the player corrected it; none for the built-in values.
    pub set_at_ms: Option<i64>,
    pub open_ms: i64,
    pub closed_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HangarView {
    pub open: bool,
    /// When the doors open or close next.
    pub changes_at_ms: i64,
    /// Lights 1 to 5, and when each shows something else.
    pub lights: Vec<Light>,
    pub light_changes_at_ms: Vec<i64>,
    pub timing: HangarTiming,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CountdownView {
    pub id: String,
    pub name: String,
    pub minutes: u32,
    /// Its end is something falling in, not something ready.
    pub implodes: bool,
    /// The player's own: it can be removed.
    pub own: bool,
    /// None: not started. In the past: done.
    pub ends_at_ms: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VaultView {
    /// When the player saw it open; the rest is null until then.
    pub opened_ms: Option<i64>,
    pub open: Option<bool>,
    pub changes_at_ms: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TimersView {
    pub now_ms: i64,
    /// The first moment one of these answers is no longer true.
    pub refresh_at_ms: i64,
    pub hangar: HangarView,
    pub countdowns: Vec<CountdownView>,
    pub vault: VaultView,
    pub alerts: core::AlertSwitches,
    pub alert_kinds: Vec<core::AlertDef>,
    pub max_own: u32,
    /// False: a newer version of the app made the file; it is not read and never written over.
    pub readable: bool,
    /// The file could not be read (damaged, or a value out of range): these are the defaults,
    /// and the next change keeps the file aside.
    pub damaged: bool,
}

#[derive(Serialize, Deserialize)]
struct Doc {
    v: u32,
    #[serde(flatten)]
    timers: Timers,
}

/// Where the timers live: the file (real backend) or memory (the mock).
pub enum TimersStore<'a> {
    File(PathBuf),
    Memory(&'a Mutex<Option<Vec<u8>>>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FileState {
    Fine,
    Newer,
    Damaged,
}

/// The timers' half of the backend.
pub trait TimersBackend: super::packs::PacksBackend {
    fn timers_store(&self) -> TimersStore<'_>;

    /// What the player set; `None` when this version cannot read it.
    fn timers_saved(&self) -> Option<Timers> {
        let _g = FILE.lock().unwrap_or_else(PoisonError::into_inner);
        match read(&self.timers_store()) {
            Ok((t, s)) if s != FileState::Newer => Some(t),
            _ => None,
        }
    }

    fn timers_get(&self) -> CmdResult<TimersView> {
        let _g = FILE.lock().unwrap_or_else(PoisonError::into_inner);
        let (t, s) = read(&self.timers_store())?;
        let mut v = view(&t, s != FileState::Newer, crate::timers::now_ms());
        v.damaged = s == FileState::Damaged;
        Ok(v)
    }

    fn timers_change(&self, req: TimersChange) -> CmdResult<TimersView> {
        let _g = FILE.lock().unwrap_or_else(PoisonError::into_inner);
        let store = self.timers_store();
        let (t, s) = read(&store)?;
        let now = crate::timers::now_ms();
        let t = t
            .changed(&BUILT_IN, &req, now)
            .map_err(|m| AppError::new(ErrorCode::Invalid, m))?;
        save(&store, &t, s)?;
        crate::timers::changed();
        Ok(view(&t, true, now))
    }

    /// What came due as alerts, each with what to play.
    fn timers_alerts(&self, due: &[Due]) -> Vec<Alert> {
        let sounds = self.packs_sound_settings().unwrap_or_default();
        let packs = self.packs_store().sound_index();
        due.iter()
            .filter_map(|d| alert(d.id, d.text.clone(), d.at_ms, false, &sounds, &packs))
            .collect()
    }
}

/// One read or save at a time in this process.
static FILE: Mutex<()> = Mutex::new(());

fn io(e: impl std::fmt::Display) -> AppError {
    AppError::new(ErrorCode::Internal, e.to_string())
}

fn parse(bytes: &[u8]) -> (Timers, FileState) {
    let damaged = (Timers::default(), FileState::Damaged);
    let Ok(raw) = serde_json::from_slice::<Json>(bytes) else {
        return damaged;
    };
    match raw.get("v").and_then(Json::as_u64) {
        Some(v) if v > u64::from(TIMERS_VERSION) => {
            return (Timers::default(), FileState::Newer);
        }
        Some(v) if v == u64::from(TIMERS_VERSION) => {}
        _ => return damaged,
    }
    match serde_json::from_value::<Doc>(raw) {
        Ok(d) if d.timers.check().is_ok() => (d.timers, FileState::Fine),
        _ => damaged,
    }
}

fn read(store: &TimersStore<'_>) -> CmdResult<(Timers, FileState)> {
    let bytes = match store {
        TimersStore::File(path) => match starorg_core::fsutil::read_limited(path, MAX_BYTES) {
            Ok(b) => b,
            // Over the cap: as damaged.
            Err(e) if e.kind() == std::io::ErrorKind::Other && path.exists() => Some(Vec::new()),
            Err(e) => return Err(io(e)),
        },
        TimersStore::Memory(m) => m.lock().unwrap_or_else(PoisonError::into_inner).clone(),
    };
    Ok(bytes.map_or_else(|| (Timers::default(), FileState::Fine), |b| parse(&b)))
}

fn save(store: &TimersStore<'_>, t: &Timers, was: FileState) -> CmdResult<()> {
    if was == FileState::Newer {
        return Err(AppError::new(
            ErrorCode::NeedsDecision,
            "The timers file was made by a newer version of the app; this version does not write over it.",
        ));
    }
    let doc = Doc {
        v: TIMERS_VERSION,
        timers: t.clone(),
    };
    let bytes = serde_json::to_vec_pretty(&doc).map_err(io)?;
    match store {
        TimersStore::File(path) => {
            if was == FileState::Damaged {
                super::cockpit::keep_aside(path, TIMERS_DAMAGED)?;
            }
            starorg_core::fsutil::write_atomic(path, &bytes).map_err(io)?;
        }
        TimersStore::Memory(m) => {
            *m.lock().unwrap_or_else(PoisonError::into_inner) = Some(bytes);
        }
    }
    Ok(())
}

pub(crate) fn view(t: &Timers, readable: bool, now: i64) -> TimersView {
    let fix = t.correction_for(&BUILT_IN);
    let h = core::hangar_at(&BUILT_IN, t.offset_s(&BUILT_IN), now);
    let row = |id: &str, own: bool| {
        let (name, minutes, implodes) = t.countdown(id)?;
        Some(CountdownView {
            id: id.to_owned(),
            name: name.to_owned(),
            minutes,
            implodes,
            own,
            ends_at_ms: t.running.get(id).copied(),
        })
    };
    let countdowns: Vec<CountdownView> = core::PRESETS
        .iter()
        .filter_map(|p| row(p.id, false))
        .chain(t.custom.iter().filter_map(|c| row(&c.id, true)))
        .collect();
    let vault = t.vault_opened_ms.map(|at| core::vault_at(at, now));
    let refresh_at_ms = h
        .light_changes_at_ms
        .into_iter()
        .chain([h.changes_at_ms])
        .chain(vault.map(|v| v.changes_at_ms))
        .chain(countdowns.iter().filter_map(|c| c.ends_at_ms))
        .filter(|&at| at > now)
        .min()
        .unwrap_or(h.changes_at_ms);
    TimersView {
        now_ms: now,
        refresh_at_ms,
        hangar: HangarView {
            open: h.open,
            changes_at_ms: h.changes_at_ms,
            lights: h.lights.to_vec(),
            light_changes_at_ms: h.light_changes_at_ms.to_vec(),
            timing: HangarTiming {
                source: match fix.map(|x| x.by) {
                    None => TimingSource::BuiltIn,
                    Some(CorrectedBy::Offset) => TimingSource::Offset,
                    Some(CorrectedBy::JustOpened) => TimingSource::JustOpened,
                    Some(CorrectedBy::JustClosed) => TimingSource::JustClosed,
                },
                patch: core::BUILT_IN_PATCH.into(),
                values_ms: core::BUILT_IN_READ_MS,
                offset_s: t.offset_s(&BUILT_IN),
                set_at_ms: fix.map(|x| x.set_at_ms),
                open_ms: BUILT_IN.open_ms(),
                closed_ms: BUILT_IN.closed_ms(),
            },
        },
        countdowns,
        vault: VaultView {
            opened_ms: t.vault_opened_ms,
            open: vault.map(|v| v.open),
            changes_at_ms: vault.map(|v| v.changes_at_ms),
        },
        alerts: t.alerts.clone(),
        alert_kinds: core::alert_defs().to_vec(),
        max_own: core::MAX_CUSTOM as u32,
        readable,
        damaged: false,
    }
}

/// One timer alert with what it plays by the alert sound choices; `None` for an id that is none of
/// the timers'.
pub(crate) fn alert(
    id: &str,
    text: String,
    at_ms: i64,
    test: bool,
    sounds: &starorg_core::telemetry::sounds::SoundSettings,
    packs: &starorg_core::telemetry::sounds::InstalledPacks,
) -> Option<Alert> {
    let d = core::alert_def(id)?;
    let plan = sounds.plan_rule_in(packs, id, &d.severity, true, Some(&d.speech), &text);
    Some(Alert {
        rule: d.id.clone(),
        severity: match d.severity.as_str() {
            "critical" => Severity::Critical,
            "warn" => Severity::Warn,
            _ => Severity::Info,
        },
        text,
        speech: plan.as_ref().and_then(|p| p.speech.clone()),
        sound: plan.as_ref().and_then(|p| p.tone.clone()),
        value: None,
        at_ms: at_ms.max(0) as u64,
        test,
        plan,
        // The timers have their own switches: this PC plays them whatever Notifications says.
        pc_sound: true,
        stream_plan: None,
        sound_only: false,
        local_only: true,
    })
}

/// `/api/timers`'s body. Times are Unix seconds, as on the other routes; `left_s` whole seconds,
/// rounded up. Only countdowns that were started are listed.
pub fn bridge_view(t: Option<Timers>, now: i64) -> Json {
    let Some(t) = t else {
        return json!({"available": false});
    };
    let v = view(&t, true, now);
    let secs = |ms: i64| ms as f64 / 1000.0;
    let left = |ms: i64| ms.saturating_sub(now).max(0).saturating_add(999) / 1000;
    let mut rows: Vec<&CountdownView> = v
        .countdowns
        .iter()
        .filter(|c| c.ends_at_ms.is_some())
        .collect();
    rows.sort_by_key(|c| c.ends_at_ms);
    let countdowns: Vec<Json> = rows
        .into_iter()
        .filter_map(|c| {
            let at = c.ends_at_ms?;
            Some(json!({
                "id": c.id,
                "name": c.name,
                "status": if at <= now { "done" } else { "running" },
                "ends_at": secs(at),
                "left_s": left(at),
                "implodes": c.implodes,
            }))
        })
        .collect();
    let h = &v.hangar;
    json!({
        "available": true,
        "hangar": {
            "open": h.open,
            "changes_at": secs(h.changes_at_ms),
            "left_s": left(h.changes_at_ms),
            "lights": h.lights,
            "timing": {
                "source": h.timing.source,
                "patch": h.timing.patch,
                "offset_s": h.timing.offset_s,
                "set_at": h.timing.set_at_ms.map(secs),
            },
        },
        "countdowns": countdowns,
        "vault": v.vault.changes_at_ms.map(|at| json!({
            "open": v.vault.open,
            "changes_at": secs(at),
            "left_s": left(at),
        })),
    })
}

#[tauri::command(rename_all = "snake_case")]
pub async fn timers_get(state: tauri::State<'_, BackendState>) -> CmdResult<TimersView> {
    run(&state, move |b| b.timers_get()).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn timers_change<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    state: tauri::State<'_, BackendState>,
    req: TimersChange,
) -> CmdResult<TimersView> {
    let r = run(&state, move |b| b.timers_change(req)).await;
    if r.is_ok() {
        let _ = app.emit(TIMERS_EVENT, ());
    }
    r
}

/// Command names, in handler order (the TS side's `TIMERS_COMMANDS` matches).
pub const TIMERS_COMMAND_NAMES: &[&str] = &["timers_get", "timers_change"];

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::contract::mock::MockBackend;
    use crate::contract::telemetry::{TelemetryAlertTestRequest, TelemetryBackend as _};
    use starorg_core::telemetry::sounds::SoundChoice;

    const MIN: i64 = 60_000;
    const T0: i64 = BUILT_IN.opened_ms();

    fn start(id: &str) -> Change {
        Change::Start { id: id.into() }
    }

    #[test]
    fn a_change_is_saved_and_read_back() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config").join(TIMERS_FILE);
        let s = TimersStore::File(path.clone());
        assert_eq!(read(&s).unwrap(), (Timers::default(), FileState::Fine));
        let t = Timers::default()
            .changed(&BUILT_IN, &Change::VaultOpened, T0)
            .unwrap()
            .changed(&BUILT_IN, &Change::JustClosed, T0)
            .unwrap()
            .changed(&BUILT_IN, &start("ruin-crypt"), T0)
            .unwrap();
        save(&s, &t, FileState::Fine).unwrap();
        assert_eq!(read(&s).unwrap(), (t.clone(), FileState::Fine));

        // A newer file is not read and not written over.
        let newer = br#"{"v": 2, "running": "other"}"#;
        std::fs::write(&path, newer).unwrap();
        let (_, st) = read(&s).unwrap();
        assert_eq!(st, FileState::Newer);
        assert_eq!(save(&s, &t, st).unwrap_err().code, ErrorCode::NeedsDecision);
        assert_eq!(std::fs::read(&path).unwrap(), newer);

        // A damaged one reads as nothing set and is kept aside by the next save.
        for bad in [
            "",
            "nope",
            r#"{"v": 1, "running": {"gone": 5}}"#,
            // An offset at i64::MIN: no panic, and the defaults with the damaged notice.
            r#"{"v": 1, "correction": {"by": "offset", "offset_s": -9223372036854775808, "set_at_ms": 1, "against_ms": 1}}"#,
        ] {
            std::fs::write(&path, bad).unwrap();
            let (got, st) = read(&s).unwrap();
            assert_eq!((got, st), (Timers::default(), FileState::Damaged), "{bad}");
        }
        save(&s, &t, FileState::Damaged).unwrap();
        let kept = std::fs::read_dir(path.parent().unwrap())
            .unwrap()
            .filter(|e| {
                let n = e.as_ref().unwrap().file_name();
                n.to_string_lossy().starts_with(TIMERS_DAMAGED)
            })
            .count();
        assert_eq!(kept, 1);
    }

    #[test]
    fn the_view_says_when_to_ask_again_and_where_the_timing_is_from() {
        let v = view(&Timers::default(), true, T0 + 1000);
        assert!(v.hangar.open);
        assert_eq!(v.refresh_at_ms, T0 + 12 * MIN);
        assert_eq!(v.hangar.timing.source, TimingSource::BuiltIn);
        assert_eq!(v.hangar.timing.set_at_ms, None);
        assert_eq!(v.countdowns.len(), core::PRESETS.len());
        assert_eq!(v.vault.open, None);
        let now = T0 + 20 * MIN;
        let t = Timers::default()
            .changed(&BUILT_IN, &Change::JustClosed, now)
            .unwrap()
            .changed(&BUILT_IN, &Change::VaultOpened, now)
            .unwrap();
        let v = view(&t, true, now + 500);
        assert!(!v.hangar.open);
        assert_eq!(v.hangar.timing.source, TimingSource::JustClosed);
        assert_eq!(v.hangar.timing.set_at_ms, Some(now));
        assert_eq!(v.refresh_at_ms, now + MIN, "the vault door closes first");
    }

    #[test]
    fn alerts_need_no_telemetry_and_follow_the_sound_choices() {
        let b = MockBackend::default();
        // Notifications are off, as on a new install.
        let mut a = b.telemetry_alerts().unwrap().settings;
        assert_eq!(a.notifications.as_str(), "off");
        let due = [Due {
            id: "hangar_open",
            at_ms: T0,
            text: "Executive hangars are open".into(),
        }];
        let got = b.timers_alerts(&due);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].plan.as_ref().unwrap().tone.as_deref(), Some("info"));
        assert_eq!(got[0].speech, None);

        // Each id takes a choice of its own, like an alert rule.
        a.sounds
            .rules
            .insert("hangar_open".into(), SoundChoice::Speech);
        a.sounds
            .rules
            .insert("vault_open".into(), SoundChoice::Silent);
        b.telemetry_alerts_configure(a.clone()).unwrap();
        let got = b.timers_alerts(&due);
        let plan = got[0].plan.as_ref().unwrap();
        assert_eq!(plan.tone, None);
        assert_eq!(plan.speech.as_deref(), Some("Executive hangars are open."));
        let test =
            |rule: &str| b.telemetry_alert_test(TelemetryAlertTestRequest { rule: rule.into() });
        let t = test("hangar_open").unwrap();
        assert!(t.test && t.text.starts_with("TEST: "));
        assert_eq!(t.plan, got[0].plan);
        assert_eq!(test("vault_open").unwrap().plan, None);
        assert!(test("no_such_alert").is_err());
        a.sounds.rules.insert("no_such".into(), SoundChoice::Silent);
        assert!(b.telemetry_alerts_configure(a).is_err());
    }

    #[test]
    fn the_bridge_lists_what_was_started_with_whole_seconds() {
        let t = Timers::default()
            .changed(&BUILT_IN, &start("ruin-crypt"), T0)
            .unwrap()
            .changed(
                &BUILT_IN,
                &Change::Add {
                    name: "Ship claim".into(),
                    minutes: 5,
                },
                T0,
            )
            .unwrap();
        let v = bridge_view(Some(t), T0 + 5 * MIN + 1);
        let rows = v["countdowns"].as_array().unwrap();
        let row = |i: usize| (&rows[i]["name"], &rows[i]["status"], &rows[i]["left_s"]);
        assert_eq!(rows.len(), 2);
        assert_eq!(row(0), (&json!("Ship claim"), &json!("done"), &json!(0)));
        assert_eq!((row(1).1, row(1).2), (&json!("running"), &json!(1500)));
        assert_eq!(v["hangar"]["open"], json!(true));
        assert_eq!(v["hangar"]["left_s"], json!(3601));
        assert_eq!(v["hangar"]["lights"][0], json!("green"));
        assert_eq!(v["hangar"]["timing"]["source"], json!("built_in"));
        assert_eq!(v["vault"], Json::Null);
        assert_eq!(bridge_view(None, T0), json!({"available": false}));
    }

    /// `samples.gen.json`: fixed moments, not this PC's clock.
    pub(crate) fn timers_samples() -> Vec<(&'static str, Json)> {
        let t = Timers::default()
            .changed(&BUILT_IN, &Change::JustOpened, T0)
            .and_then(|t| t.changed(&BUILT_IN, &start("ruin-crypt"), T0))
            .and_then(|t| t.changed(&BUILT_IN, &Change::VaultOpened, T0))
            .unwrap();
        vec![
            (
                "timers_get",
                json!(view(&Timers::default(), true, T0 + MIN)),
            ),
            ("timers_change", json!(view(&t, true, T0 + MIN / 2))),
        ]
    }

    #[test]
    fn ts_mirror_lists_every_variant_and_command() {
        use super::super::tests::{app_src, names, ts_union};
        let ts = std::fs::read_to_string(app_src().join("timers.ts")).unwrap();
        assert_eq!(
            ts_union(&ts, "TimingSource"),
            names(&[
                TimingSource::BuiltIn,
                TimingSource::Offset,
                TimingSource::JustOpened,
                TimingSource::JustClosed,
            ])
        );
        assert_eq!(
            ts_union(&ts, "TimerLight"),
            names(&[Light::Green, Light::Red, Light::Off])
        );
        for n in TIMERS_COMMAND_NAMES {
            assert!(ts.contains(&format!("'{n}'")), "{n}");
            assert!(super::super::COMMAND_NAMES.contains(n), "{n}");
        }
        let client = std::fs::read_to_string(app_src().join("client.ts")).unwrap();
        for e in [TIMERS_EVENT, TIMER_ALERTS_EVENT] {
            assert!(client.contains(&format!("'{e}'")), "{e}");
        }
    }

    /// A display draws the timers; only the main window changes them, and no paired device asks.
    #[test]
    fn a_display_reads_and_never_changes() {
        use crate::display::{DISPLAY_LABEL, display_may_call};
        assert!(display_may_call(DISPLAY_LABEL, "timers_get"));
        assert!(!display_may_call(DISPLAY_LABEL, "timers_change"));
        assert!(display_may_call("main", "timers_change"));
        for n in TIMERS_COMMAND_NAMES {
            assert!(!crate::lan::project::REMOTE_SERVED.contains(n), "{n}");
        }
    }
}
