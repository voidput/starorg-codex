//! What an overlay page gets: new JSON built from named fields only ("built by allowlist, not
//! by removal"; docs/plans/specs/obs-overlay.md, "Projections"). A field added to a source
//! type later is not served until it is named here. Switch-gated keys are absent (not `null`)
//! while their switch is off.
//!
//! Never read here: the raw frame as such, the player's name from the frame, the wallet
//! balance, the tracked contract's giver, the seat's entity name, entity ids, `game.debug`,
//! settings, paths, Activity, recordings or the passphrase. An alert's free text is never
//! served: its words come from [`super::alert_text`].

use super::alert_text::{self, Category};
use super::views::{AlertFilter, MinSeverity, Privacy};
use crate::telemetry_hub::HubAlert;
use serde_json::{Map, Value, json};
use starorg_telemetry::alerts::Severity;
use starorg_telemetry::frames::{LampLevel, QuantumState, Snapshot};
use starorg_telemetry::gamelog::GameLogView;
use starorg_telemetry::gamelog::missions::MissionsView;

/// Keys every `bar` has, in any state.
pub const BAR_KEYS: [&str; 17] = [
    "mode",
    "class",
    "speed",
    "g",
    "hull",
    "shield",
    "hydrogen",
    "quantum_fuel",
    "qt_state",
    "qt_eta_s",
    "seat_pilot",
    "health",
    "oxygen",
    "shield_faces",
    "shield_off",
    "qt_spool",
    "systems",
];

/// At most this many shield faces are served (ships report 1, 2, 4 or 6).
pub const MAX_FACES: usize = 8;

/// The cockpit lamps the graphic look draws as system chips: power, weapons, thrusters,
/// shields, coolers, quantum drive. Radar, proximity, hit and missile lamps are not served.
pub const SYSTEM_KEYS: [&str; 6] = ["pwr", "wpn", "thr", "shld", "cool", "qdrv"];

/// Ship class prefix (the game's manufacturer code) -> the ship maker theme's maker id, the
/// same table as `app/src/lib/makerTheme.ts` (`app/tests/fixtures/maker-classes.json` keeps
/// them in step; maker values pulled from the game by AdobeWan AVS).
const MAKER_PREFIX: &[(&str, &str)] = &[
    ("AEGS", "aegis"),
    ("ANVL", "anvil"),
    ("DRAK", "drake"),
    ("ESPR", "esperia"),
    ("GAMA", "gatac"),
    ("KRIG", "kruger"),
    ("MRAI", "mirai"),
    ("ORIG", "origin"),
    ("RSI", "rsi"),
    ("MISC", "misc"),
];

/// The maker id of a ship class; `other` for a ship whose maker has no style; `None`: no ship.
pub fn maker_of_class(class: &str) -> Option<&'static str> {
    let c = class.trim();
    if c.is_empty() {
        return None;
    }
    let code = c.split('_').next().unwrap_or_default();
    Some(
        MAKER_PREFIX
            .iter()
            .find(|(p, _)| p.eq_ignore_ascii_case(code))
            .map_or("other", |(_, m)| m),
    )
}

fn lamp_word(l: LampLevel) -> &'static str {
    match l {
        LampLevel::Off => "off",
        LampLevel::Nominal => "nominal",
        LampLevel::Minor => "minor",
        LampLevel::Major => "major",
        LampLevel::Unknown => "unknown",
    }
}

fn round(v: Option<f64>, places: i32) -> Value {
    let p = 10f64.powi(places);
    v.filter(|x| x.is_finite())
        .map_or(Value::Null, |x| json!((x * p).round() / p))
}

/// A 0..1 progress value cut (not rounded) to whole percent, so it reaches `1.0` only when the
/// game says it is done (`0.996` is `0.99`). The epsilon keeps `0.29` at `0.29` (it is
/// 28.999... percent in floating point). The page's `pctDownValue` does the same.
pub fn progress(v: Option<f64>) -> Value {
    v.filter(|x| x.is_finite()).map_or(Value::Null, |x| {
        json!(((x.clamp(0.0, 1.0) * 100.0 + 1e-9).floor() / 100.0).min(1.0))
    })
}

/// The ship bar: speed, G, hull, shields, fuel, quantum travel and the class; health and
/// oxygen for on foot. Values are rounded to what the page draws, so an unchanged picture is
/// an unchanged JSON value (the host sends a `bar` only when it changes).
///
/// `mode`: the debounced seat context (`pilot`, `gunner`, ...; `None` unknown). `class`: the
/// ship class's display name from game data (`None` without game data: the slot is empty;
/// never the ship's own name).
///
/// The graphic look's values: `shield_faces` (0..1 per face, at most [`MAX_FACES`]; face order
/// is not confirmed for every ship), `shield_off` (the emitters are switched off), `qt_spool`
/// (0..1) and `systems` (the [`SYSTEM_KEYS`] lamps the frame has, each `off`, `nominal`,
/// `minor`, `major` or `unknown`).
///
/// `maker`: the overlay's saved accent is the ship maker's. Only then the bar carries `maker`
/// (the maker id from the ship class prefix, `other`, or `null` with no ship); the key is
/// absent otherwise. It says who built the ship, so it is served only when the streamer chose
/// those colours.
pub fn overlay_frame(
    snap: &Snapshot,
    mode: Option<&str>,
    class: Option<&str>,
    p: &Privacy,
    maker: bool,
) -> Value {
    let mut m = Map::new();
    let ship = snap.ship.as_ref();
    let shown = match (ship, mode) {
        (Some(_), _) => "ship",
        (None, Some("onfoot" | "eva")) => "foot",
        (None, _) if snap.vitals.health.is_some() => "foot",
        _ => "away",
    };
    m.insert("mode".into(), json!(shown));
    m.insert(
        "class".into(),
        class
            .filter(|_| ship.is_some())
            .map_or(Value::Null, |c| json!(c)),
    );
    // Off the pilot seat the game sends no fuel (the glance bar's "unknown").
    let h2 = ship.and_then(|s| s.hydrogen_fuel);
    let qf = ship.and_then(|s| s.quantum_fuel);
    let blind = ship.is_some()
        && mode.is_some_and(|m| m != "pilot")
        && h2.is_none_or(|v| v == 0.0)
        && qf.is_none_or(|v| v == 0.0);
    m.insert("seat_pilot".into(), json!(!blind));
    m.insert("speed".into(), round(ship.and_then(|s| s.speed), 0));
    m.insert("g".into(), round(ship.and_then(|s| s.g), 1));
    m.insert("hull".into(), round(ship.and_then(|s| s.hull), 2));
    m.insert("shield".into(), round(ship.and_then(|s| s.shield), 2));
    m.insert("hydrogen".into(), round(h2.filter(|_| !blind), 2));
    m.insert("quantum_fuel".into(), round(qf.filter(|_| !blind), 2));
    let q = ship.and_then(|s| s.quantum.as_ref());
    let qt_state = q.map(|q| match q.state {
        QuantumState::Off => "off",
        QuantumState::Idle => "idle",
        QuantumState::Aligning => "aligning",
        QuantumState::Traveling => "traveling",
        QuantumState::Cooldown => "cooldown",
    });
    m.insert(
        "qt_state".into(),
        qt_state.map_or(Value::Null, |s| json!(s)),
    );
    let eta = q
        .filter(|q| q.state == QuantumState::Traveling)
        .and_then(|q| q.eta_s);
    m.insert("qt_eta_s".into(), eta.map_or(Value::Null, |e| json!(e)));
    m.insert(
        "health".into(),
        round(snap.vitals.health.map(|h| h / 100.0), 2),
    );
    m.insert("oxygen".into(), round(snap.vitals.oxygen, 2));
    let faces: Vec<Value> = ship
        .map(|s| {
            s.shield_faces
                .iter()
                .take(MAX_FACES)
                .map(|f| round(Some(f.clamp(0.0, 1.0)), 2))
                .collect()
        })
        .unwrap_or_default();
    m.insert("shield_faces".into(), Value::Array(faces));
    m.insert(
        "shield_off".into(),
        json!(ship.is_some_and(|s| s.power_off.iter().any(|k| k == "shield_emitters"))),
    );
    // Progress, cut not rounded: a full quantum ring only once the spool is done.
    m.insert("qt_spool".into(), progress(q.map(|q| q.spool)));
    let mut sys = Map::new();
    for l in ship.map(|s| s.lamps.as_slice()).unwrap_or_default() {
        if SYSTEM_KEYS.contains(&l.key.as_str()) {
            sys.insert(l.key.clone(), json!(lamp_word(l.level)));
        }
    }
    m.insert("systems".into(), Value::Object(sys));
    if maker {
        let id = ship
            .and_then(|s| s.class_name.as_deref())
            .and_then(maker_of_class);
        m.insert("maker".into(), id.map_or(Value::Null, |i| json!(i)));
    }
    if p.ship_name
        && let Some(n) = ship.and_then(|s| s.name.as_deref()).map(clean_ship_name)
        && !n.is_empty()
    {
        m.insert("ship_name".into(), json!(n));
    }
    if p.location {
        if let Some(n) = snap.place.as_ref().and_then(|pl| pl.name.clone()) {
            m.insert("place".into(), json!(n));
        }
        if let Some(d) = q
            .filter(|q| q.state == QuantumState::Traveling)
            .and_then(|q| q.destination.clone())
        {
            m.insert("qt_destination".into(), json!(d));
        }
    }
    if p.crime_stat
        && let Some(cs) = snap.actor.crime_stat
    {
        m.insert("crime_stat".into(), json!(cs));
    }
    Value::Object(m)
}

/// The bar keys only the whole ship bar draws (its title line and extras): the ship class and
/// the switch-gated ship name, place, QT destination and CrimeStat. An overlay with the ship
/// elements (shields, hull-fuel, speed) but not the whole bar never draws them, so they are not
/// served to it.
pub const TITLE_KEYS: [&str; 5] = [
    "class",
    "ship_name",
    "place",
    "qt_destination",
    "crime_stat",
];

/// The bar for an overlay without the whole ship bar (only its elements): [`TITLE_KEYS`] removed.
pub fn elements_only(mut bar: Value) -> Value {
    if let Some(m) = bar.as_object_mut() {
        for k in TITLE_KEYS {
            m.remove(k);
        }
    }
    bar
}

/// A ship name without the trailing entity id the game appends (`_` and 6+ digits).
fn clean_ship_name(n: &str) -> String {
    let t = n.trim();
    match t.rsplit_once('_') {
        Some((head, id)) if id.len() >= 6 && id.bytes().all(|b| b.is_ascii_digit()) => {
            head.to_owned()
        }
        _ => t.to_owned(),
    }
    .chars()
    .take(48)
    .collect()
}

fn sev_rank(s: Severity) -> MinSeverity {
    match s {
        Severity::Info => MinSeverity::Info,
        Severity::Warn => MinSeverity::Warn,
        Severity::Critical => MinSeverity::Critical,
    }
}

/// How long a card stays (critical longer).
pub fn ttl_ms(s: Severity) -> u32 {
    if s == Severity::Critical {
        10_000
    } else {
        6_000
    }
}

/// What an overlay page plays for one alert it shows ("Play alert sounds in the overlay"):
/// the PC's plan ([`HubAlert::plan`]) without its words. `{tone, voice, fallback_tone,
/// spoken}`: a built-in tone id, a bundled voice pack's line (pack and rule ids), the
/// severity's tone, and whether the plan speaks. The words to speak are never served (they can
/// be the alert's free text: a place, a handle, a shard): the page plays the line, else the
/// stand-in tone (`soundPlan.ts` `playbackSteps`), and never speaks with the computer's voice.
/// An own sound file stays on the PC: its tone (the severity's) plays instead, as on a paired
/// device. Ids that are not the app's own are left out; `None` when nothing is left to play.
pub fn overlay_sound(plan: &starorg_telemetry::alerts::SoundPlan) -> Option<Value> {
    use starorg_core::telemetry::{sounds::TONE_IDS, voice};
    let tone_ok = |t: &str| TONE_IDS.contains(&t);
    if !tone_ok(&plan.fallback_tone) {
        return None;
    }
    let tone = plan
        .tone
        .as_deref()
        .filter(|t| tone_ok(t))
        .or(plan.file.as_ref().map(|_| plan.fallback_tone.as_str()));
    let spoken = plan.speech.is_some();
    let line = plan
        .voice
        .as_ref()
        .filter(|v| spoken && voice::has_line(&v.pack, &v.rule))
        .map(|v| json!({"pack": v.pack, "rule": v.rule}));
    if tone.is_none() && !spoken {
        return None;
    }
    Some(json!({
        "tone": tone,
        "voice": line,
        "fallback_tone": plan.fallback_tone,
        "spoken": spoken,
    }))
}

/// One alert card, or `None` when the overlay's filter or switches leave it out. Title and line
/// come from the fixed table ([`alert_text`]); `text` only when the rule has a line and the
/// alert a number. A test alert passes the category filter (it is asked for on purpose).
pub fn overlay_alert(a: &HubAlert, filter: &AlertFilter, p: &Privacy) -> Option<Value> {
    let e = alert_text::entry(&a.rule)?;
    if sev_rank(a.severity) < filter.min_severity {
        return None;
    }
    if (e.crime && !p.crime_stat) || (e.location && !p.location) {
        return None;
    }
    let cat_on = match e.category {
        Category::Ship => filter.ship,
        Category::Combat => filter.combat,
        Category::Mission => filter.mission,
        Category::Session => filter.session,
    };
    if !cat_on && !a.test {
        return None;
    }
    let mut m = Map::new();
    m.insert("seq".into(), json!(a.id));
    m.insert("rule".into(), json!(a.rule));
    m.insert("severity".into(), serde_json::to_value(a.severity).ok()?);
    m.insert("title".into(), json!(e.title));
    if let Some(t) = alert_text::line(e, a.value) {
        m.insert("text".into(), json!(t));
    }
    m.insert("ttl_ms".into(), json!(ttl_ms(a.severity)));
    Some(Value::Object(m))
}

/// The tracked contract as the overlay reads it (from the missions view, [`mission_in`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MissionIn {
    pub title: Option<String>,
    pub objective: Option<String>,
    pub done: Option<u32>,
    pub total: Option<u32>,
    pub ends_at_ms: Option<i64>,
    /// The contract is one game data knows (a game-made contract, not a player's).
    pub known: bool,
    pub blueprint_count: Option<u32>,
    pub reward_auec: Option<i64>,
}

/// The tracked contract of `view`, joined with its open row; `None` when the game tracks
/// none. `known`: whether game data knows a contract by its debug name (no game data: none
/// is known, so every contract counts as a player's).
pub fn mission_in(view: &MissionsView, known: &dyn Fn(&str) -> bool) -> Option<MissionIn> {
    let t = &view.tracked_contract;
    let row = view.active.iter().find(|a| a.tracked == Some(true));
    if !t.present && row.is_none() {
        return None;
    }
    Some(MissionIn {
        title: t.title.clone().or_else(|| row.map(|r| r.title.clone())),
        objective: t
            .objective
            .clone()
            .or_else(|| row.and_then(|r| r.objective.clone())),
        done: t
            .objectives_completed
            .or_else(|| row.and_then(|r| r.objectives_done)),
        total: t
            .objectives_total
            .or_else(|| row.and_then(|r| r.objectives_total)),
        ends_at_ms: t.ends_at_ms.or_else(|| row.and_then(|r| r.expires_ms)),
        known: row
            .and_then(|r| r.contract.as_deref())
            .is_some_and(|c| !r_shared(row) && known(c)),
        blueprint_count: row
            .and_then(|r| r.rewards.as_ref())
            .map(|r| r.total)
            .filter(|n| *n > 0),
        reward_auec: None,
    })
}

/// Someone else's contract you joined counts as a player's.
fn r_shared(row: Option<&starorg_telemetry::gamelog::missions::ActiveMission>) -> bool {
    row.is_some_and(|r| r.shared)
}

/// Replace each place name (longest first, letter case ignored) with "a location".
fn redact_places(text: &str, places: &[String]) -> String {
    let mut names: Vec<&String> = places.iter().filter(|p| p.chars().count() >= 3).collect();
    names.sort_by_key(|n| std::cmp::Reverse(n.len()));
    let mut out = text.to_owned();
    for n in names {
        let low = out.to_lowercase();
        let needle = n.to_lowercase();
        if low.len() != out.len() {
            // A case fold changed byte lengths: replace exact matches only.
            out = out.replace(n.as_str(), "a location");
            continue;
        }
        let mut res = String::with_capacity(out.len());
        let mut i = 0;
        while let Some(at) = low[i..].find(&needle) {
            res.push_str(&out[i..i + at]);
            res.push_str("a location");
            i += at + needle.len();
        }
        res.push_str(&out[i..]);
        out = res;
    }
    out
}

/// The mission tracker: `{"tracked": false}` with no tracked contract; else title, objective,
/// progress, end time and (with Mission rewards) the rewards. Never the giver, never blueprint
/// names.
///
/// - A contract game data does not know is a player's: its title is "Player contract" and no
///   objective is served unless Other players' names is on.
/// - With Location off, every name of `places` in the title and objective becomes "a
///   location"; with no place list (`None`), the title becomes "Contract" and no objective is
///   served (fail closed).
pub fn overlay_mission(m: Option<&MissionIn>, p: &Privacy, places: Option<&[String]>) -> Value {
    let Some(m) = m else {
        return json!({"tracked": false});
    };
    let mut o = Map::new();
    o.insert("tracked".into(), json!(true));
    let mut title = m.title.clone().unwrap_or_else(|| "Contract".into());
    let mut objective = m.objective.clone();
    let player = !m.known;
    if player && !p.other_names {
        // A player wrote both: either may hold a handle or other free text (fail closed).
        title = "Player contract".into();
        objective = None;
    }
    if !p.location {
        match places {
            Some(list) => {
                if !(player && !p.other_names) {
                    title = redact_places(&title, list);
                }
                objective = objective.map(|o| redact_places(&o, list));
            }
            None => {
                if !(player && !p.other_names) {
                    title = "Contract".into();
                }
                objective = None;
            }
        }
    }
    o.insert(
        "title".into(),
        json!(title.chars().take(96).collect::<String>()),
    );
    if let Some(ob) = objective {
        o.insert(
            "objective".into(),
            json!(ob.chars().take(160).collect::<String>()),
        );
    }
    if let (Some(d), Some(t)) = (m.done, m.total)
        && t > 0
    {
        o.insert("done".into(), json!(d.min(t)));
        o.insert("total".into(), json!(t));
    }
    if let Some(e) = m.ends_at_ms {
        o.insert("ends_at_ms".into(), json!(e));
    }
    if p.mission_rewards {
        if let Some(r) = m.reward_auec {
            o.insert("reward_auec".into(), json!(r));
        }
        if let Some(b) = m.blueprint_count {
            o.insert("blueprint_count".into(), json!(b));
        }
    }
    Value::Object(o)
}

/// Whether any source gives the overlay the player's handle. None does in this version (the hub
/// drops People; [`session_in`] always leaves [`SessionIn::handle`] `None`), so the "Your
/// handle" switch is not offered in the app and is not listed in what an overlay shows
/// ([`super::views::shows`], [`Privacy::sensitive_on`]). Its saved value is kept as it is.
pub const HANDLE_SERVED: bool = false;

/// The session as the overlay reads it ([`session_in`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SessionIn {
    pub played_s: Option<f64>,
    pub deaths: Option<u32>,
    pub ships_lost: Option<u32>,
    pub missions_done: Option<u32>,
    pub missions_accepted: Option<u32>,
    /// Not built in this version (open question 1): always `None`, no Kills row.
    pub kills: Option<u32>,
    pub earned: Option<i64>,
    pub net: Option<i64>,
    pub partial: bool,
    pub shard: Option<String>,
    pub shard_count: Option<u32>,
    /// No source in this version (the hub drops People): always `None`.
    pub handle: Option<String>,
}

/// The session from the missions view and the Game.log view (either may be missing).
pub fn session_in(view: Option<&MissionsView>, log: Option<&GameLogView>) -> SessionIn {
    let Some(v) = view else {
        return SessionIn {
            shard: log.and_then(|l| l.session.shard_short.clone()),
            ..SessionIn::default()
        };
    };
    SessionIn {
        played_s: v.summary.play_s,
        deaths: Some(v.summary.deaths),
        ships_lost: Some(v.summary.ships_lost),
        missions_done: Some(v.session.counts.complete),
        missions_accepted: Some(v.session.counts.accepted),
        kills: None,
        earned: v.wallet.income,
        net: v.wallet.net,
        partial: v.wallet.partial,
        shard: log.and_then(|l| l.session.shard_short.clone()),
        shard_count: Some(v.summary.shards),
        handle: None,
    }
}

/// Play time cut to what the page draws: seconds under an hour ("12m 05s"), whole minutes
/// from an hour on ("1h 23m"), so an unchanged picture is an unchanged value.
fn played_shown(x: f64) -> u64 {
    let s = x.max(0.0).floor() as u64;
    if s >= 3600 { s - s % 60 } else { s }
}

/// Session stats: play time, deaths, ships lost, missions; earnings with Earnings, shard with
/// Shard, the handle with Own handle once [`HANDLE_SERVED`]. Never the wallet balance (not even
/// an input).
pub fn overlay_session(s: &SessionIn, p: &Privacy) -> Value {
    let mut o = Map::new();
    let opt = |v: Option<u32>| v.map_or(Value::Null, |n| json!(n));
    o.insert(
        "played_s".into(),
        s.played_s.map_or(Value::Null, |x| json!(played_shown(x))),
    );
    o.insert("deaths".into(), opt(s.deaths));
    o.insert("ships_lost".into(), opt(s.ships_lost));
    o.insert("missions_done".into(), opt(s.missions_done));
    o.insert("missions_accepted".into(), opt(s.missions_accepted));
    if let Some(k) = s.kills {
        o.insert("kills".into(), json!(k));
    }
    if p.earnings {
        o.insert("earned".into(), s.earned.map_or(Value::Null, |v| json!(v)));
        o.insert("net".into(), s.net.map_or(Value::Null, |v| json!(v)));
        o.insert("partial".into(), json!(s.partial));
    }
    if p.shard {
        if let Some(sh) = &s.shard {
            o.insert("shard".into(), json!(sh));
        }
        if let Some(n) = s.shard_count {
            o.insert("shard_count".into(), json!(n));
        }
    }
    // Only once a source exists (and with it the switch, Shows and the warning line).
    if HANDLE_SERVED
        && p.own_handle
        && let Some(h) = &s.handle
    {
        o.insert("handle".into(), json!(h));
    }
    Value::Object(o)
}

/// A synthetic bar for "Sample data" (no game, no real value): values move slowly with `t`.
/// With `maker`, a sample maker (Aegis) so the accent can be previewed.
pub fn sample_frame(t: f64, p: &Privacy, maker: bool) -> Value {
    let wave = |period: f64, lo: f64, hi: f64| lo + (hi - lo) * (0.5 + 0.5 * (t / period).sin());
    let r2 = |v: f64| (v * 100.0).round() / 100.0;
    // The total is the faces' mean, so the diagram's middle never contradicts its arcs.
    let faces = [
        r2(wave(11.0, 0.05, 1.0)),
        r2(wave(13.0, 0.2, 1.0)),
        r2(wave(17.0, 0.1, 1.0)),
        r2(wave(19.0, 0.3, 1.0)),
    ];
    let shield = r2(faces.iter().sum::<f64>() / faces.len() as f64);
    let mut m = json!({
        "mode": "ship",
        "class": "Sample ship",
        "seat_pilot": true,
        "speed": wave(7.0, 80.0, 1180.0).round(),
        "g": (wave(5.0, 0.4, 6.2) * 10.0).round() / 10.0,
        "hull": r2(wave(23.0, 0.18, 1.0)),
        "shield": shield,
        "hydrogen": r2(wave(31.0, 0.12, 0.95)),
        "quantum_fuel": r2(wave(41.0, 0.1, 0.9)),
        "qt_state": "idle",
        "qt_eta_s": null,
        "health": 1.0,
        "oxygen": 1.0,
        "shield_faces": faces,
        "shield_off": false,
        "qt_spool": 0.0,
        "systems": {
            "pwr": "nominal",
            "wpn": "nominal",
            "thr": "nominal",
            "shld": if faces[0] < 0.1 { "minor" } else { "nominal" },
            "cool": "nominal",
            "qdrv": "nominal",
        },
    });
    if maker {
        m["maker"] = json!("aegis");
    }
    if p.ship_name {
        m["ship_name"] = json!("Sample name");
    }
    if p.location {
        m["place"] = json!("Sample place");
    }
    m
}

/// The sample mission and session (Sample data).
pub fn sample_mission(now_ms: i64) -> MissionIn {
    MissionIn {
        title: Some("Sample delivery".into()),
        objective: Some("Pick up the sample cargo".into()),
        done: Some(2),
        total: Some(5),
        ends_at_ms: Some(now_ms + 25 * 60_000),
        known: true,
        blueprint_count: Some(1),
        reward_auec: None,
    }
}

pub fn sample_session() -> SessionIn {
    SessionIn {
        played_s: Some(5_400.0),
        deaths: Some(1),
        ships_lost: Some(0),
        missions_done: Some(3),
        missions_accepted: Some(4),
        kills: None,
        earned: Some(48_250),
        net: Some(31_900),
        partial: false,
        shard: Some("SAMPLE · 001".into()),
        shard_count: Some(1),
        handle: None,
    }
}
