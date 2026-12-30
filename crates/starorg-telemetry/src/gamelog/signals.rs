//! Signals from Game.log's debug lines (sc-telemetry `gamelog.py` `SignalsState`, plus the
//! quantum route and spawn parsers of its `gamelog-parser-plan.md`):
//!
//! - **Nearby ships**: `<Local Route Guard - ...> ... | NOT AUTH | <CLASS>_<id>|CSCItemNavigation::PostInitialize`.
//!   The class of a ship whose navigation starts in your client (your streaming bubble): no
//!   owner, position or hostility, and parked ships count too. De-duplicated per entity id
//!   here; only class names leave. One `nearby_ship` event a second at most.
//! - **Own ship**, two sources, the newer change wins (ties: telemetry): the telemetry frame's
//!   vehicle ([`SignalsState::set_telemetry_vehicle`]) and Game.log's last seat release
//!   (`ClearDriver ... releasing control token for '<CLASS>_<id>'`). Every entity you flew
//!   is never "nearby". A quantum target line (`Player Selected` / `Player Requested Fuel to
//!   Quantum Target - Local`) is only a hint: when telemetry names your ship's class without an
//!   entity id (newer builds) and the line's class is that class, its entity is yours.
//! - **Quantum**: `Player Selected Quantum Target - Local` (route), `Calculate Route` (fuel
//!   estimate, the projected start location: the best "where am I" the log has), `Quantum
//!   Drive Arrived` (your arrival ends the route; another ship's counts as a sighting).
//! - **Zone**: single-line HUD notices (armistice, monitored space, jurisdictions).
//! - **Vehicle destroyed** nearby (class, reason, soft or hard; the killer's name goes only to
//!   the People panel, never into an event).
//! - **Corpse items**: one item list near you (5 s window), owner unknown. Followed within
//!   60 s by your own `Spawned!`, it is counted as your death.
//! - **Spawns**: `[CSessionManager::OnClientSpawned] Spawned!`: the first after a join is the
//!   login, later ones are respawns.
//! - **Refinery done**: the HUD notice `A Refinery Work Order has been Completed at <station>`
//!   ([`classify_refinery`]): one `refinery_done` event naming the station. The game names the
//!   station, never the order. The counted plural is UNVERIFIED (read, never seen in a log).
//! - **Injuries**: the HUD notice `<Severity> Injury Detected - <part> - Tier <n> Treatment
//!   Required : ` ([`super::injuries`]): one `injury` event when it is news, and the injuries
//!   per body part in the view. Cleared by a `<MED BED HEAL>` line (its parts), your own death
//!   notice, any spawn, back at the menu or a new log; a part is no longer shown
//!   [`super::injuries::INJURY_MAX_MS`] after its last notice.
//! - **ATC hint**: `<Connection Flow> CSCCommsComponent::DoEstablishCommunicationCommon: ...
//!   communication partner AImodule_ATC_<Name>_<id>`: the ATC you hailed, a hint at the landing
//!   zone or station near you ([`atc_name`]). Only a hint: the UI shows it only when the
//!   telemetry frame gives no place. It ends with a new hint, a quantum route or arrival of
//!   yours, leaving an armistice zone, a new shard, or [`ATC_HINT_MAX_MS`] after the call.
//!
//! Entity ids are used inside this state only (de-duplication, own-ship exclusion).

use super::injuries::{self, Injuries, InjuryView};
use super::{Ev, EventData, EventKind, between, display_class, ev, split_entity};
use serde::Serialize;
use std::collections::{HashMap, HashSet, VecDeque};

/// Classes in the public nearby list (most recently seen first).
pub const NEARBY_CAP: usize = 50;
/// Entities remembered per shard (oldest seen dropped first).
pub const ENTITY_CAP: usize = 1000;
/// At most one `nearby_ship` event per second of wall time; a burst becomes "N new ships".
pub const BURST_MS: i64 = 1000;
/// Corpse item lines within this many ms (log time) are one corpse.
pub const CORPSE_WINDOW_MS: i64 = 5000;
/// A corpse list this long before your respawn is counted as your death.
pub const DEATH_WINDOW_MS: i64 = 60_000;
/// A quantum route with no arrival is dropped after this long (there is no abort line).
pub const ROUTE_TIMEOUT_MS: i64 = 10 * 60_000;
const TEXT_MAX: usize = 120;
/// An ATC hint this old (log time) is no longer shown: you have likely moved on.
pub const ATC_HINT_MAX_MS: i64 = 30 * 60_000;
/// Lines to the same ATC this close together are one call.
const ATC_AGAIN_MS: i64 = 10_000;
/// Longest station name read from a refinery notice (characters).
pub const STATION_MAX: usize = 80;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ZoneView {
    /// `armistice`, `monitored`, `ungoverned`, `jurisdiction` or `other`.
    pub kind: String,
    pub text: String,
    pub since_ms: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NearbyClass {
    pub class: String,
    pub display: String,
    /// Distinct ship instances seen this shard (not people; parked and AI ships included).
    pub count: u32,
    pub first_ms: Option<i64>,
    pub last_ms: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OwnShip {
    pub class: String,
    pub display: String,
    /// `telemetry` (the frame's vehicle) or `game_log` (the last seat release).
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct QtView {
    /// `idle` or `routed` (a destination picked, no arrival yet).
    pub state: String,
    /// The game's destination code (`Stanton1_Lorville`...).
    pub destination: Option<String>,
    pub fuel_estimate: Option<f64>,
    pub since_ms: Option<i64>,
    /// Where the last quantum trip ended.
    pub last_arrival: Option<String>,
}

/// The ATC you last hailed: a hint at the place near you, from Game.log (not the frame).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AtcHint {
    /// Read from the ATC module's name (`MockHaven` -> `Mock Haven`); no table of names.
    pub name: String,
    /// Log time of the call, Unix ms.
    pub since_ms: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SignalsView {
    pub zone: Option<ZoneView>,
    pub armistice: bool,
    pub jurisdiction: Option<String>,
    /// The projected start of the last route: system, gateway, planet, moon or station.
    pub location: Option<String>,
    pub qt: QtView,
    pub own_ship: Option<OwnShip>,
    pub nearby: Vec<NearbyClass>,
    pub nearby_count: u32,
    pub nearby_classes: u32,
    /// Respawns that followed a corpse list near you (Game.log has no owner in that line).
    pub deaths: u32,
    pub respawns: u32,
    pub vehicles_destroyed: u32,
    /// The ATC you last hailed ([`AtcHint`]); `None` when there is none or it ended.
    pub atc: Option<AtcHint>,
    /// Injuries the game reported, one per body part, worst first ([`super::injuries`]); empty
    /// when there are none (or none recent).
    pub injuries: Vec<InjuryView>,
}

#[derive(Debug, Clone)]
struct Ship {
    cls: String,
    first: Option<i64>,
    last: Option<i64>,
}

#[derive(Debug, Clone)]
struct Corpse {
    start: Option<i64>,
    last: Option<i64>,
    count: u32,
    touched: bool,
}

#[derive(Debug, Clone)]
struct Route {
    dest: String,
    fuel: Option<f64>,
    since: Option<i64>,
}

/// The telemetry vehicle: kept across shard and log resets (the frame says what it is).
#[derive(Debug, Default, Clone)]
struct Tele {
    /// (name, class name) as last given, for the no-op test.
    raw: Option<(String, String)>,
    /// (class, entity id): the id only when the name carries one (or a route line gave it).
    own: Option<(Option<String>, Option<String>)>,
    /// Change counter value of the last change.
    stamp: u64,
}

#[derive(Debug, Default)]
pub struct SignalsState {
    tele: Tele,
    /// Change counter of the two own-ship sources.
    stamp: u64,
    /// (class, entity id) of the last seat release, and its counter value.
    own_log: Option<(String, String)>,
    log_stamp: u64,
    /// (class, entity id) of the last quantum target line (an own-ship hint).
    route_hint: Option<(String, String)>,
    ships: HashMap<String, Ship>,
    /// Entity ids in first-seen order (for the cap).
    order: VecDeque<String>,
    zone: Option<ZoneView>,
    armistice: bool,
    jurisdiction: Option<String>,
    location: Option<String>,
    route: Option<Route>,
    last_arrival: Option<String>,
    own_seen: HashSet<String>,
    /// New sightings not announced yet: (log time, class, entity id).
    pending: Vec<(Option<i64>, String, String)>,
    corpse: Option<Corpse>,
    /// The last corpse list that closed: (log time, items).
    last_corpse: Option<(Option<i64>, u32)>,
    last_emit: Option<i64>,
    spawns: u32,
    deaths: u32,
    respawns: u32,
    destroyed: u32,
    atc: Option<AtcHint>,
    /// ATC calls read since the reader started (kept across resets).
    atc_calls: u32,
    /// Kept across a shard change: the body goes with you.
    injuries: Injuries,
}

/// HUD notice text -> (kind, text, armistice on/off, jurisdiction) or `None` when it is not
/// about a zone (hangar, injuries, calibration...). Injuries are read before this
/// ([`super::injuries::parse_notice`]).
pub fn classify_zone(text: &str) -> Option<(&'static str, String, Option<bool>, Option<String>)> {
    let t = text
        .trim_end_matches(|c: char| c.is_whitespace() || c == ':')
        .trim();
    let low = t.to_ascii_lowercase();
    let entering = low.starts_with("entered ") || low.starts_with("entering ");
    let leaving = ["left ", "leaving ", "exited ", "exiting "]
        .iter()
        .any(|p| low.starts_with(p));
    if !(entering || leaving) {
        return None;
    }
    let text = t.chars().take(TEXT_MAX).collect::<String>();
    if low.contains("armistice") {
        let kind = if entering { "armistice" } else { "other" };
        return Some((kind, text, Some(entering), None));
    }
    if low.contains("monitored space") {
        return Some((
            if entering { "monitored" } else { "other" },
            text,
            None,
            None,
        ));
    }
    if low.contains("jurisdiction") && entering {
        let name = t.split_once(' ').map_or("", |(_, r)| r);
        let name = match name.to_ascii_lowercase().find(" jurisdiction") {
            Some(i) => &name[..i],
            None => name,
        }
        .trim();
        let kind = if name.eq_ignore_ascii_case("ungoverned") {
            "ungoverned"
        } else {
            "jurisdiction"
        };
        let j = (!name.is_empty()).then(|| name.chars().take(TEXT_MAX).collect());
        return Some((kind, text, None, j));
    }
    if low.contains("zone") || low.contains("space") || low.contains("jurisdiction") {
        return Some(("other", text, None, None));
    }
    None
}

/// HUD notice text -> (orders, station) when it says refinery work is done, else `None`.
///
/// Seen in a real log (LIVE 4.x): `A Refinery Work Order has been Completed at <station>`.
/// UNVERIFIED: the counted plural (`3 Refinery Work Orders have been Completed at <station>`)
/// is a guess from the wording, never seen in a log. Case is ignored; trailing colons and
/// spaces are cut; the station is 2 to [`STATION_MAX`] characters, the count 1 to 3 digits.
pub fn classify_refinery(text: &str) -> Option<(u32, String)> {
    let t = text
        .trim_end_matches(|c: char| c.is_whitespace() || c == ':')
        .trim();
    let low = t.to_ascii_lowercase();
    let (count, rest) = if let Some(r) = low.strip_prefix("a refinery work order has been ") {
        (1, r)
    } else {
        let (n, r) = low.split_once(' ')?;
        if n.is_empty() || n.len() > 3 || !n.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let r = r
            .strip_prefix("refinery work orders have been ")
            .or_else(|| r.strip_prefix("refinery work order has been "))?;
        (n.parse::<u32>().ok().filter(|n| *n >= 1)?, r)
    };
    let rest = rest.strip_prefix("completed at ")?;
    // Same byte length in lower case (ASCII only changes): cut the original text there.
    let station = t.get(t.len() - rest.len()..)?.trim();
    let n = station.chars().count();
    ((2..=STATION_MAX).contains(&n)).then(|| (count, station.to_owned()))
}

/// `AImodule_ATC_MockHavenATC01_000000000001` -> `Mock Haven`: the module name without its prefix, its
/// entity id and a trailing `ATC` (with digits), camel case split into words; a name that
/// ends in digits without the `ATC` keeps them. `None` for a
/// module without a name (`AImodule_ATC_<id>`) or the system-wide one (`SystemATC01`): those
/// say nothing about a place.
pub fn atc_name(module: &str) -> Option<String> {
    let rest = module.strip_prefix("AImodule_ATC_")?;
    let rest = match rest.rsplit_once('_') {
        Some((h, id)) if id.len() >= 6 && id.bytes().all(|c| c.is_ascii_digit()) => h,
        _ if rest.len() >= 6 && rest.bytes().all(|c| c.is_ascii_digit()) => "",
        _ => rest,
    };
    // Digits are cut only as part of a trailing `ATC<nn>` (`_ATC_<nn>` too): a name that
    // merely ends in digits keeps them.
    let base = rest
        .trim_end_matches(|c: char| c.is_ascii_digit())
        .trim_end_matches('_')
        .strip_suffix("ATC")
        .map_or(rest, |b| b.trim_end_matches('_'));
    if base.is_empty()
        || base.eq_ignore_ascii_case("system")
        || !base.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return None;
    }
    super::missions::summary::pretty_ea(base).filter(|n| n.chars().count() >= 2)
}

/// The entity of an ItemNavigation line: `... | NOT AUTH | <CLASS>_<id>[<n>]|<Fn>|...`.
fn nav_entity(body: &str) -> Option<(&str, &str)> {
    let at = body.find(" | NOT ")? + " | NOT ".len();
    let rest = &body[at..];
    let rest = &rest[rest.find(" | ")? + 3..];
    let ent = &rest[..rest.find('|')?];
    let ent = ent.split('[').next().unwrap_or(ent).trim();
    split_entity(ent)
}

fn word(s: &str) -> Option<&str> {
    s.split_whitespace()
        .next()
        .map(|w| w.trim_end_matches([',', '.']))
        .filter(|w| !w.is_empty() && w.len() <= TEXT_MAX)
}

impl SignalsState {
    /// A new shard (join, change, leave): ships, zone and route of the old one are history.
    /// Deaths and respawns are counted for the whole Game.log.
    /// Injuries go with you (see [`Self::clear_injuries`] for the menu).
    pub fn reset_shard(&mut self) {
        let (deaths, respawns, destroyed) = (self.deaths, self.respawns, self.destroyed);
        let injuries = std::mem::take(&mut self.injuries);
        self.reset_log();
        self.deaths = deaths;
        self.respawns = respawns;
        self.destroyed = destroyed;
        self.injuries = injuries;
    }

    /// Back at the menu: what the game reported about your body is no longer shown.
    pub fn clear_injuries(&mut self) -> bool {
        self.injuries.clear()
    }

    /// The `game.log.injuries*` summary at log time `last_t`.
    pub(super) fn injuries_summary(&self, last_t: Option<i64>) -> injuries::Summary {
        self.injuries.summary(last_t)
    }

    /// A new launch or a new Game.log: everything but the telemetry vehicle starts over.
    pub fn reset_log(&mut self) {
        let (tele, stamp) = (std::mem::take(&mut self.tele), self.stamp);
        let calls = self.atc_calls;
        *self = Self::default();
        self.atc_calls = calls;
        self.tele = tele;
        self.stamp = stamp;
    }

    pub(super) fn atc_calls(&self) -> u32 {
        self.atc_calls
    }

    pub(super) fn jurisdiction(&self) -> Option<&str> {
        self.jurisdiction.as_deref()
    }

    pub(super) fn nearby_count(&self) -> u32 {
        self.ships.len() as u32
    }

    /// An entity id you flew (seat release, telemetry vehicle, adopted route line).
    pub(crate) fn is_own_id(&self, eid: &str) -> bool {
        self.own_ids(eid)
    }

    fn own_ids(&self, eid: &str) -> bool {
        self.own_seen.contains(eid)
            || self.own_log.as_ref().is_some_and(|o| o.1 == eid)
            || self
                .tele
                .own
                .as_ref()
                .and_then(|o| o.1.as_deref())
                .is_some_and(|e| e == eid)
    }

    /// Your ship now: the newer of the seat release and the telemetry vehicle (ties:
    /// telemetry) -> (class, source).
    fn own(&self) -> Option<(Option<&str>, &'static str)> {
        match (&self.own_log, &self.tele.own) {
            (Some(l), t) if t.is_none() || self.log_stamp > self.tele.stamp => {
                Some((Some(l.0.as_str()), "game_log"))
            }
            (_, Some(t)) => Some((t.0.as_deref(), "telemetry")),
            _ => None,
        }
    }

    /// The telemetry frame's vehicle (`vehicle.state.name`, `class_name`): a no-op unless it
    /// changed, both empty (on foot) keeps the last ship. A name with an entity id
    /// (`RSI_Perseus_000000000001`) names the entity; a display name gives the class only, and a
    /// route line of that class can name the entity. True when it changed.
    pub fn set_telemetry_vehicle(&mut self, name: Option<&str>, class_name: Option<&str>) -> bool {
        let raw = (
            name.unwrap_or("").trim().to_owned(),
            class_name.unwrap_or("").trim().to_owned(),
        );
        if (raw.0.is_empty() && raw.1.is_empty()) || self.tele.raw.as_ref() == Some(&raw) {
            return false;
        }
        let sp = split_entity(&raw.0).map(|(c, e)| (c.to_owned(), e.to_owned()));
        self.stamp += 1;
        self.tele.stamp = self.stamp;
        match sp {
            Some((cls, eid)) => {
                // Stays yours after telemetry moves on to another ship.
                self.own_seen.insert(eid.clone());
                self.forget(&eid);
                self.tele.own = Some((Some(cls), Some(eid)));
            }
            None => {
                self.tele.own = Some(((!raw.1.is_empty()).then(|| raw.1.clone()), None));
                self.adopt_route_hint();
            }
        }
        self.tele.raw = Some(raw);
        true
    }

    /// Telemetry knows the class but not the entity: the last route line's entity is yours when
    /// its class is the telemetry class (another ship of that class is not routed by you).
    fn adopt_route_hint(&mut self) {
        let Some((hcls, heid)) = self.route_hint.clone() else {
            return;
        };
        if let Some((Some(cls), eid)) = &mut self.tele.own
            && eid.is_none()
            && *cls == hcls
        {
            *eid = Some(heid.clone());
            self.own_seen.insert(heid.clone());
            self.forget(&heid);
        }
    }

    fn forget(&mut self, eid: &str) {
        if self.ships.remove(eid).is_some() {
            self.order.retain(|e| e != eid);
        }
        self.pending.retain(|p| p.2 != eid);
    }

    /// A seat release: this entity is yours (Game.log's own-ship source).
    fn seat_release(&mut self, cls: &str, eid: &str) {
        self.own_log = Some((cls.to_owned(), eid.to_owned()));
        self.stamp += 1;
        self.log_stamp = self.stamp;
        self.own_seen.insert(eid.to_owned());
        self.forget(eid);
    }

    /// A quantum target line of yours: only a hint at your ship's entity.
    fn route_line(&mut self, cls: &str, eid: &str) {
        self.route_hint = Some((cls.to_owned(), eid.to_owned()));
        self.adopt_route_hint();
    }

    fn sight(&mut self, cls: &str, eid: &str, t: Option<i64>) {
        if self.own_ids(eid) {
            return;
        }
        if let Some(s) = self.ships.get_mut(eid) {
            if t.is_some() {
                s.last = t;
            }
            return;
        }
        self.ships.insert(
            eid.to_owned(),
            Ship {
                cls: cls.to_owned(),
                first: t,
                last: t,
            },
        );
        self.order.push_back(eid.to_owned());
        self.pending.push((t, cls.to_owned(), eid.to_owned()));
        while self.order.len() > ENTITY_CAP {
            if let Some(old) = self.order.pop_front() {
                self.ships.remove(&old);
            }
        }
    }

    fn flush_corpse(&mut self) -> Option<Ev> {
        let c = self.corpse.take()?;
        self.last_corpse = Some((c.last, c.count));
        let n = c.count;
        Some(
            ev(
                EventKind::CorpseItems,
                c.last,
                format!(
                    "Corpse nearby: {n} item{} (owner unknown)",
                    if n == 1 { "" } else { "s" }
                ),
            )
            .with(EventData::CorpseItems { count: n }),
        )
    }

    /// A signal line -> its immediate events (`Some`, maybe empty), else `None`.
    pub fn apply(&mut self, body: &str, t: Option<i64>) -> Option<Vec<Ev>> {
        let mut out = Vec::new();
        if body.contains("<Local Route Guard - ") {
            if body.contains("|CSCItemNavigation::PostInitialize")
                && let Some((cls, eid)) = nav_entity(body)
            {
                self.sight(cls, eid, t);
                return Some(out);
            }
            return None;
        }
        if body.contains("<Quantum Drive Arrived - ") {
            let (cls, eid) = nav_entity(body)?;
            let own = self.own_ids(eid);
            let disp = display_class(cls);
            let data = EventData::QtArrived {
                class: cls.to_owned(),
                own,
            };
            if own {
                self.atc = None;
                let dest = self.route.take().map(|r| r.dest);
                self.last_arrival = dest.clone().or(self.last_arrival.take());
                let d = match dest {
                    Some(d) => format!("You ({disp}) arrived at {d}"),
                    None => format!("You ({disp}) arrived from quantum"),
                };
                out.push(ev(EventKind::QtArrived, t, d).with(data));
            } else {
                self.sight(cls, eid, t);
                out.push(
                    ev(
                        EventKind::QtArrived,
                        t,
                        format!("{disp} arrived from quantum"),
                    )
                    .with(data),
                );
            }
            return Some(out);
        }
        if body.contains("<Player Requested Fuel to Quantum Target - Local>") {
            let (cls, eid) = nav_entity(body)?;
            self.route_line(cls, eid);
            return Some(out);
        }
        if body.contains("<Player Selected Quantum Target - Local>") {
            let (cls, eid) = nav_entity(body)?;
            self.route_line(cls, eid);
            let dest = between(body, "Player has selected point ", " ").and_then(word)?;
            if self.route.as_ref().map(|r| r.dest.as_str()) != Some(dest) {
                self.atc = None;
                self.route = Some(Route {
                    dest: dest.to_owned(),
                    fuel: None,
                    since: t,
                });
                out.push(ev(
                    EventKind::QtRoute,
                    t,
                    format!("Quantum route to {dest} ({})", display_class(cls)),
                ));
            }
            return Some(out);
        }
        if body.contains("<Calculate Route") {
            if let Some(rest) = body
                .split_once("Successfully calculated route to ")
                .map(|x| x.1)
            {
                let dest = word(rest)?;
                let fuel = between(rest, " fuel estimate ", " ")
                    .or_else(|| rest.split_once(" fuel estimate ").map(|x| x.1))
                    .and_then(|f| {
                        f.trim_end_matches(|c: char| !c.is_ascii_digit())
                            .parse::<f64>()
                            .ok()
                    })
                    .filter(|f| f.is_finite());
                if let Some(r) = &mut self.route
                    && r.dest == dest
                {
                    r.fuel = fuel;
                }
                return Some(out);
            }
            if let Some(start) = between(body, "Projected Start Location is ", " for route to ") {
                let start = start.trim();
                if !start.is_empty() {
                    self.location = Some(start.chars().take(TEXT_MAX).collect());
                }
                return Some(out);
            }
            return None;
        }
        if body.contains("<Connection Flow> CSCCommsComponent::DoEstablishCommunicationCommon:") {
            let module = body
                .split_once("communication partner ")?
                .1
                .split_whitespace()
                .next()?;
            let name = atc_name(module)?;
            // One call logs a line for each side of it.
            let again = self.atc.as_ref().is_some_and(|a| {
                a.name == name
                    && match (a.since_ms, t) {
                        (Some(s), Some(now)) => (0..ATC_AGAIN_MS).contains(&(now - s)),
                        _ => false,
                    }
            });
            if !again {
                self.atc_calls += 1;
            }
            self.atc = Some(AtcHint { name, since_ms: t });
            return Some(out);
        }
        if let Some(i) = body.find("<SHUDEvent_OnNotification> Added notification \"") {
            let rest = &body[i + "<SHUDEvent_OnNotification> Added notification \"".len()..];
            // Up to the quote before the toast id: a station or zone name may hold quotes.
            let text = starorg_core::blueprints::logscan::toast_text(rest)?;
            if let Some(n) = injuries::parse_notice(text) {
                let (detail, data) = (n.line(), injury_data(&n));
                if self.injuries.notice(n, t) {
                    out.push(ev(EventKind::Injury, t, detail).with(data));
                }
                return Some(out);
            }
            if is_own_death_notice(text) {
                // Dead: the injuries end with the body (the respawn clears them too).
                self.injuries.clear();
                return Some(out);
            }
            if let Some((count, station)) = classify_refinery(text) {
                let d = if count == 1 {
                    format!("Refinery work order ready at {station}")
                } else {
                    format!("{count} refinery work orders ready at {station}")
                };
                out.push(
                    ev(EventKind::RefineryDone, t, d)
                        .with(EventData::RefineryDone { count, station }),
                );
                return Some(out);
            }
            let (kind, text, armistice, jurisdiction) = classify_zone(text)?;
            if armistice == Some(false) {
                // Leaving the station's zone: its ATC is behind you.
                self.atc = None;
            }
            if let Some(a) = armistice {
                self.armistice = a;
            }
            if jurisdiction.is_some() {
                self.jurisdiction = jurisdiction;
            }
            let same = self.zone.as_ref().is_some_and(|z| z.text == text);
            if !same {
                self.zone = Some(ZoneView {
                    kind: kind.into(),
                    text: text.clone(),
                    since_ms: t,
                });
                out.push(ev(EventKind::Zone, t, text).with(EventData::Zone { kind: kind.into() }));
            }
            return Some(out);
        }
        if body.contains("<Vehicle Control Flow> CVehicleMovementBase::ClearDriver:") {
            let ent = between(body, "releasing control token for '", "'")?;
            let (cls, eid) = split_entity(ent)?;
            self.seat_release(cls, eid);
            out.push(ev(
                EventKind::VehicleReleased,
                t,
                format!("Left the pilot seat of {}", display_class(cls)),
            ));
            return Some(out);
        }
        if body.contains("<Vehicle Destroyed> Vehicle '") {
            let ent = between(body, "<Vehicle Destroyed> Vehicle '", "'")?;
            let cls = between(body, " class '", "'").filter(|c| !c.is_empty())?;
            let reason = between(body, "destroyed: reason [", "]").unwrap_or("unknown");
            let to = between(body, "] -> [", "]");
            let soft = to == Some("1");
            let own = split_entity(ent).is_some_and(|(_, eid)| self.own_ids(eid));
            self.destroyed += 1;
            let what = if soft { "disabled" } else { "destroyed" };
            let who = if own {
                format!("Your {}", display_class(cls))
            } else {
                format!("{} nearby", display_class(cls))
            };
            let e = ev(
                EventKind::VehicleDestroyed,
                t,
                format!("{who} was {what} ({reason})"),
            );
            // Typed only with a level we can read (`b >= 1`): `soft` is `b == 1`.
            let level = to.and_then(|b| b.parse::<u32>().ok()).filter(|b| *b >= 1);
            out.push(match level {
                Some(b) => e.with(EventData::VehicleDestroyed {
                    class: cls.chars().take(TEXT_MAX).collect(),
                    own,
                    soft: b == 1,
                }),
                None => e,
            });
            return Some(out);
        }
        if body.contains(
            "<Adding non kept item [CSCActorCorpseUtils::PopulateItemPortForItemRecoveryEntitlement]>",
        ) {
            if let Some(c) = &self.corpse
                && let (Some(start), Some(now)) = (c.start, t)
                && now - start > CORPSE_WINDOW_MS
            {
                out.extend(self.flush_corpse());
            }
            let c = self.corpse.get_or_insert(Corpse {
                start: t,
                last: t,
                count: 0,
                touched: true,
            });
            if c.start.is_none() {
                c.start = t;
            }
            if t.is_some() {
                c.last = t;
            }
            c.count += 1;
            c.touched = true;
            return Some(out);
        }
        if let Some(parts) = injuries::healed_parts(body) {
            self.injuries.heal(&parts);
            return Some(out);
        }
        if body.contains("[CSessionManager::OnClientSpawned] Spawned!") {
            out.extend(self.flush_corpse());
            // A fresh body: no injury of the old one is shown.
            self.injuries.clear();
            self.spawns += 1;
            if self.spawns == 1 {
                self.last_corpse = None;
                out.push(ev(EventKind::Spawned, t, "Spawned"));
                return Some(out);
            }
            self.respawns += 1;
            // You regenerated somewhere else: the ATC you last talked to says nothing now.
            self.atc = None;
            let died = self.last_corpse.take().filter(|(end, _)| match (end, t) {
                (Some(e), Some(now)) => now >= *e && now - e <= DEATH_WINDOW_MS,
                _ => true,
            });
            let d = match died {
                Some((_, n)) => {
                    self.deaths += 1;
                    format!(
                        "Respawned after a death ({n} item{} left on the body)",
                        if n == 1 { "" } else { "s" }
                    )
                }
                None => "Respawned".into(),
            };
            out.push(ev(EventKind::Respawned, t, d).with(EventData::Respawned {
                died: died.is_some(),
            }));
            return Some(out);
        }
        None
    }

    /// End of a poll: the queued sightings as one `nearby_ship` (rate limited by `now_ms`,
    /// wall time) and a corpse list that got no new line this poll.
    pub fn drain(&mut self, now_ms: i64) -> Vec<Ev> {
        let mut out = Vec::new();
        if let Some(c) = &mut self.corpse {
            if c.touched {
                c.touched = false;
            } else {
                out.extend(self.flush_corpse());
            }
        }
        let due = self.last_emit.is_none_or(|l| now_ms - l >= BURST_MS);
        if !self.pending.is_empty() && due {
            let pend = std::mem::take(&mut self.pending);
            self.last_emit = Some(now_ms);
            let mut classes: Vec<&str> = Vec::new();
            for (_, c, _) in &pend {
                if !classes.contains(&c.as_str()) {
                    classes.push(c);
                }
            }
            let t = pend.iter().filter_map(|p| p.0).max();
            let n = pend.len();
            let d = if n == 1 {
                display_class(classes[0])
            } else {
                let names: Vec<String> = classes.iter().take(3).map(|c| display_class(c)).collect();
                format!(
                    "{n} new ships: {}{}",
                    names.join(", "),
                    if classes.len() > 3 { "…" } else { "" }
                )
            };
            out.push(ev(EventKind::NearbyShip, t, d).with(EventData::NearbyShip {
                count: n as u32,
                class: (n == 1).then(|| classes[0].to_owned()),
                classes: classes.iter().take(10).map(|c| (*c).to_owned()).collect(),
            }));
        }
        out
    }

    /// [`super::GameLog::where_line`]'s words, after the star `system`.
    pub(super) fn where_line(&self, system: Option<&str>) -> Option<String> {
        let mut parts: Vec<String> = Vec::new();
        let text = |s: Option<&str>| s.filter(|s| !s.is_empty()).map(str::to_owned);
        parts.extend(text(system));
        parts.extend(text(self.location.as_deref()).filter(|l| Some(l.as_str()) != system));
        if let Some(a) = self.atc.as_ref().filter(|a| !a.name.is_empty()) {
            parts.push(format!("near {} (ATC, from Game.log)", a.name));
        }
        match &self.zone {
            Some(z) => parts.push(z.text.clone()),
            None if self.armistice => parts.push("Armistice zone".into()),
            None => {}
        }
        (!parts.is_empty()).then(|| parts.join(" \u{b7} "))
    }

    /// `last_t`: the newest log time, for the route timeout.
    pub fn view(&self, last_t: Option<i64>) -> SignalsView {
        let mut groups: HashMap<&str, NearbyClass> = HashMap::new();
        for s in self.ships.values() {
            let g = groups.entry(&s.cls).or_insert_with(|| NearbyClass {
                class: s.cls.clone(),
                display: display_class(&s.cls),
                count: 0,
                first_ms: s.first,
                last_ms: s.last,
            });
            g.count += 1;
            g.first_ms = match (g.first_ms, s.first) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            };
            g.last_ms = g.last_ms.max(s.last);
        }
        let classes = groups.len() as u32;
        let mut nearby: Vec<NearbyClass> = groups.into_values().collect();
        nearby.sort_by(|a, b| {
            b.last_ms
                .cmp(&a.last_ms)
                .then_with(|| a.class.cmp(&b.class))
        });
        nearby.truncate(NEARBY_CAP);
        let route = self.route.as_ref().filter(|r| match (r.since, last_t) {
            (Some(s), Some(now)) => now - s <= ROUTE_TIMEOUT_MS,
            _ => true,
        });
        SignalsView {
            zone: self.zone.clone(),
            armistice: self.armistice,
            jurisdiction: self.jurisdiction.clone(),
            location: self.location.clone(),
            qt: QtView {
                state: if route.is_some() { "routed" } else { "idle" }.into(),
                destination: route.map(|r| r.dest.clone()),
                fuel_estimate: route.and_then(|r| r.fuel),
                since_ms: route.and_then(|r| r.since),
                last_arrival: self.last_arrival.clone(),
            },
            own_ship: self.own().and_then(|(c, source)| {
                c.map(|c| OwnShip {
                    class: c.to_owned(),
                    display: display_class(c),
                    source: source.into(),
                })
            }),
            nearby,
            nearby_count: self.ships.len() as u32,
            nearby_classes: classes,
            deaths: self.deaths,
            respawns: self.respawns,
            vehicles_destroyed: self.destroyed,
            atc: self
                .atc
                .as_ref()
                .filter(|a| match (a.since_ms, last_t) {
                    (Some(s), Some(now)) => now - s <= ATC_HINT_MAX_MS,
                    _ => true,
                })
                .cloned(),
            injuries: self.injuries.view(last_t),
        }
    }
}

/// `Standby, Local Emergency Services Are En Route`: you died and a respawn is pending (your
/// own death only; seen to 4.10.201 and on LIVE 5.0.205).
pub fn is_own_death_notice(text: &str) -> bool {
    text.trim()
        .to_ascii_lowercase()
        .starts_with("standby, local emergency services are en route")
}

fn injury_data(n: &injuries::Notice) -> EventData {
    EventData::Injury {
        severity: n.severity.key().into(),
        part: n.part.key().into(),
        part_text: n.part_words(),
        tier: n.tier.map(u32::from),
    }
}
