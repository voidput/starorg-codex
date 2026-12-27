//! The team in the player's relay room, as far as the app shows it (docs/plans/specs/
//! relay-party-fleet.md, section 5): a typed model built by allowlist from what the relay
//! sends, held in RAM only.
//!
//! Everything received is untrusted, whoever wrote it. The parser reads the few fields the
//! [`Team`] has and skips the rest while parsing: contacts, other topics, people, the lobby,
//! notes, unknown kinds and unknown fields are never stored. A value with the wrong type or out
//! of range is "not known" (`None`), never 0; text is cut and cleaned.
//!
//! The room's squads (docs/plans/specs/relay-squads.md) are read from the shared topic
//! [`SQUADS_TOPIC`] the same way: a few fields of `s:` and `m:` entries, capped and cleaned; broken
//! data puts a member in no squad and never fails the team.
//!
//! This is other people's data: [`Team`], [`Member`] and [`Book`] print counts only in `Debug`
//! and have no `Display`. No account id is kept for a member; the one id held is the room
//! owner's, to mark the host.

use crate::filter::strip_entity_suffix;
use crate::{is_hidden_format, normalize_label};
use serde::de::{DeserializeSeed, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::value::RawValue;
use std::borrow::Cow;
use std::collections::{BTreeMap, VecDeque};
use std::fmt;
use std::time::Duration;
/// The shared topic the relay's web UI keeps its squads in.
pub const SQUADS_TOPIC: &str = "squads";
/// Entries of that topic read at most (the relay's own limit for a topic).
pub const SQUAD_ENTRIES_READ: usize = 1024;
/// An entry's `data` larger than this is skipped unread.
pub const SQUAD_ENTRY_MAX: usize = 1024;
/// Squads held, first come; more are ignored until one goes.
pub const SQUADS_HELD: usize = 32;
/// Squads shown, the first in order.
pub const SQUADS_SHOWN: usize = 16;
/// Seats (`m:` entries) held, first come: twice a full room.
pub const SEATS_HELD: usize = 128;
/// A squad's name at most, in characters (the web UI's own limit).
pub const SQUAD_NAME_MAX: usize = 40;
/// The clock a [`Book`] is told of (a test's can be paused).
pub use tokio::time::Instant;

/// Most members held (the relay's own limit for a room).
pub const HELD_MAX: usize = 64;
/// Most members shown.
pub const SHOWN_MAX: usize = 12;
/// One kind's `data` larger than this is dropped (the app's own is a few hundred bytes).
pub const KIND_MAX: usize = 16 * 1024;
/// A member without a new `frame` for this long is stale (three missed heartbeats).
pub const STALE_MS: i64 = 15_000;
/// How long someone who left is still listed.
pub const LEFT_MS: i64 = 60_000;
/// How far ahead of the estimate the time stamps after a `snap` may move the relay clock.
const CLOCK_AHEAD_MS: i64 = 5_000;
/// Seconds a call for help may ask to be shown.
const HELP_TTL_S: std::ops::RangeInclusive<u64> = 30..=300;
/// How long health must read 0 before it counts, for an app that does not send the life field
/// (one frame at 0 is nothing, as in the sender's own tracker).
const ZERO_HOLD_MS: i64 = 500;
/// The least time between two pulses of one kind from one member name: a member who goes up and
/// down, or calls and cancels, cannot keep the alert sounding. The row always shows what holds.
const PULSE_EVERY: Duration = Duration::from_secs(30);
/// Longest age of a life state believed (a day).
const LIFE_AGE_MAX_S: f64 = 86_400.0;

/// The connection the team is read over.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TeamLink {
    #[default]
    Off,
    Connecting,
    Live,
    /// The connection ended; the last picture is kept and its rows go stale.
    Lost,
    /// The relay cannot send to a publishing socket.
    Unsupported,
}

/// What a member's row is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Row {
    Ship,
    Foot,
    NotShared,
    /// In the room, nothing received yet.
    Waiting,
    Stale,
    Left,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Life {
    /// Incapacitated, by the game's own event.
    Downed,
    /// Health 0: incapacitated or dead, not known which.
    Down,
    /// By the game's own event only, never from health.
    Dead,
}

/// Which of the groups the team view reads a member shares.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Shared {
    pub ship: bool,
    pub pilot: bool,
    pub flight: bool,
    pub location: bool,
}

/// A member's call for help.
#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct Help {
    pub age_s: u32,
    pub left_s: u32,
    pub place: Option<String>,
    pub system: Option<String>,
}

/// One row. A value is `None` when it is not known or not shared; a real 0 is `Some(0.0)`.
#[derive(Clone, PartialEq, Serialize)]
pub struct Member {
    pub name: String,
    pub me: bool,
    pub host: bool,
    pub row: Row,
    pub life: Option<Life>,
    pub life_age_s: Option<u32>,
    pub stale_s: Option<u32>,
    pub shared: Shared,
    pub ship_class: Option<String>,
    pub ship: Option<String>,
    pub hull: Option<f32>,
    pub shield: Option<f32>,
    pub fuel_h: Option<f32>,
    pub fuel_q: Option<f32>,
    pub health: Option<f32>,
    pub oxygen: Option<f32>,
    pub place: Option<String>,
    pub system: Option<String>,
    pub armistice: Option<bool>,
    pub help: Option<Help>,
    /// The id of the member's squad, one of [`Team::squads`].
    pub squad: Option<String>,
    /// The squad's lead (at most one a squad).
    pub lead: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TargetStatus {
    Hostile,
    Friendly,
    Priority,
    Neutral,
}

/// What a squad is for. An unknown type reads as [`SquadType::Flight`], as on the relay's page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SquadType {
    Command,
    Flight,
    Ground,
    Support,
    Logistics,
}

impl SquadType {
    fn of(s: Option<&str>) -> Self {
        match s {
            Some("command") => Self::Command,
            Some("ground") => Self::Ground,
            Some("support") => Self::Support,
            Some("logistics") => Self::Logistics,
            _ => Self::Flight,
        }
    }
}

/// One squad of the room, in the order of the relay's Fleet view.
#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct Squad {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: SquadType,
    /// The squad it reports to; `None`: top level.
    pub parent: Option<String>,
    /// 0 at the top.
    pub depth: u8,
}

/// The room's priority target.
#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct Target {
    pub id: String,
    pub status: Option<TargetStatus>,
    pub by: Option<String>,
    pub age_s: u32,
}

/// Changes of teammates seen live (never what a `snap` already holds, never the own row).
/// They only go up.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Pulses {
    pub downs: u32,
    pub deads: u32,
    pub helps: u32,
}

/// The team now, with ages in seconds at the moment it was asked for.
#[derive(Clone, Default, PartialEq, Serialize)]
pub struct Team {
    pub link: TeamLink,
    pub me: Option<String>,
    /// Members in the room (at most [`HELD_MAX`]).
    pub count: u32,
    /// At most [`SHOWN_MAX`], in party order.
    pub members: Vec<Member>,
    /// Indexes into `members`, in fleet order.
    pub fleet: Vec<u8>,
    pub target: Option<Target>,
    /// At most [`SQUADS_SHOWN`], in the order of the relay's Fleet view; empty: the room has none.
    pub squads: Vec<Squad>,
    /// The own member's squad.
    pub my_squad: Option<String>,
}

impl fmt::Debug for Team {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Team({:?}, {} members, {} shown, target: {}, {} squads)",
            self.link,
            self.count,
            self.members.len(),
            self.target.is_some(),
            self.squads.len()
        )
    }
}

macro_rules! no_content_in_debug {
    ($($t:ident),*) => {$(
        impl fmt::Debug for $t {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(concat!(stringify!($t), "(..)"))
            }
        }
    )*};
}
no_content_in_debug!(Member, Help, Target, Book, Squad);

// ---------------------------------------------------------------------------------------
// The wire, by allowlist
// ---------------------------------------------------------------------------------------

/// A value of the wrong type reads as absent instead of failing what is around it.
fn lax<'de, D, T>(d: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    let raw = <&'de RawValue>::deserialize(d)?;
    Ok(serde_json::from_str(raw.get()).ok())
}

#[derive(Deserialize)]
struct OpName<'a> {
    #[serde(borrow)]
    op: Cow<'a, str>,
}

#[derive(Deserialize)]
struct SnapMsg<'a> {
    #[serde(default, deserialize_with = "lax")]
    now: Option<i64>,
    #[serde(borrow, default, deserialize_with = "lax")]
    room: Option<RoomMsg<'a>>,
    #[serde(borrow, default, deserialize_with = "lax")]
    members: Option<SnapMembers<'a>>,
    /// Looked at once the priority is known, for that one entry.
    #[serde(borrow, default)]
    topics: Option<&'a RawValue>,
}

#[derive(Deserialize)]
struct RoomMsg<'a> {
    #[serde(borrow, default, deserialize_with = "lax")]
    owner: Option<Cow<'a, str>>,
    #[serde(borrow, default, deserialize_with = "lax")]
    priority: Option<PriorityMsg<'a>>,
}

#[derive(Deserialize)]
struct PriorityMsg<'a> {
    #[serde(borrow)]
    topic: Cow<'a, str>,
    #[serde(borrow)]
    id: Cow<'a, str>,
    #[serde(borrow, default, deserialize_with = "lax")]
    name: Option<Cow<'a, str>>,
    #[serde(default, deserialize_with = "lax")]
    ts: Option<i64>,
}

#[derive(Deserialize)]
struct StateMsg<'a> {
    #[serde(borrow)]
    member: Cow<'a, str>,
    #[serde(borrow, default, deserialize_with = "lax")]
    by: Option<Cow<'a, str>>,
    #[serde(borrow)]
    kind: Cow<'a, str>,
    #[serde(default, deserialize_with = "lax")]
    ts: Option<i64>,
    #[serde(borrow)]
    data: &'a RawValue,
}

#[derive(Deserialize)]
struct ByeMsg<'a> {
    #[serde(borrow)]
    member: Cow<'a, str>,
}

/// `put` and `del`: the topic first; the entry is looked for only in the priority's topic.
#[derive(Deserialize)]
struct EntryMsg<'a> {
    #[serde(borrow)]
    topic: Cow<'a, str>,
    #[serde(default, deserialize_with = "lax")]
    own: Option<bool>,
    #[serde(borrow, default, deserialize_with = "lax")]
    id: Option<Cow<'a, str>>,
    #[serde(borrow, default)]
    items: Option<&'a RawValue>,
}

#[derive(Deserialize)]
struct EntryData {
    #[serde(default, deserialize_with = "lax")]
    status: Option<TargetStatus>,
}

#[derive(Deserialize)]
struct Entry<'a> {
    #[serde(borrow)]
    id: Cow<'a, str>,
    #[serde(default, deserialize_with = "lax")]
    own: Option<bool>,
    #[serde(default, deserialize_with = "lax")]
    exp: Option<i64>,
    #[serde(borrow, default)]
    data: Option<&'a RawValue>,
}

/// The fields of a squads entry read: `name`, `type`, `parent` of a squad; `name`, `squad`,
/// `lead` of a seat. Anything else is skipped.
#[derive(Deserialize)]
struct SquadData {
    #[serde(default, deserialize_with = "lax")]
    name: Option<String>,
    #[serde(rename = "type", default, deserialize_with = "lax")]
    kind: Option<String>,
    #[serde(default, deserialize_with = "lax")]
    parent: Option<String>,
    #[serde(default, deserialize_with = "lax")]
    squad: Option<String>,
    #[serde(default, deserialize_with = "lax")]
    lead: Option<bool>,
}

/// In a list of entries, the first [`SQUAD_ENTRIES_READ`] shared ones; the rest is skipped unread.
struct EntriesOf;

impl<'de> DeserializeSeed<'de> for EntriesOf {
    type Value = Vec<Entry<'de>>;
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<Self::Value, D::Error> {
        d.deserialize_seq(self)
    }
}

impl<'de> Visitor<'de> for EntriesOf {
    type Value = Vec<Entry<'de>>;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the entries")
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut s: A) -> Result<Self::Value, A::Error> {
        let mut out = Vec::new();
        let mut seen = 0;
        while let Some(raw) = s.next_element::<&'de RawValue>()? {
            seen += 1;
            if seen > SQUAD_ENTRIES_READ {
                continue;
            }
            if let Ok(e) = serde_json::from_str::<Entry<'de>>(raw.get())
                && e.own != Some(true)
            {
                out.push(e);
            }
        }
        Ok(out)
    }
}

#[derive(Default, Deserialize)]
struct SnapKinds<'a> {
    #[serde(borrow, default, deserialize_with = "lax")]
    frame: Option<SnapKind<'a>>,
    #[serde(borrow, default, deserialize_with = "lax")]
    signals: Option<SnapKind<'a>>,
    #[serde(borrow, default, deserialize_with = "lax")]
    session: Option<SnapKind<'a>>,
    #[serde(borrow, default, deserialize_with = "lax")]
    help: Option<SnapKind<'a>>,
}

#[derive(Deserialize)]
struct SnapKind<'a> {
    #[serde(default, deserialize_with = "lax")]
    ts: Option<i64>,
    #[serde(borrow)]
    data: &'a RawValue,
}

/// The first [`HELD_MAX`] members with a usable name; the rest is skipped unread.
struct SnapMembers<'a>(Vec<(String, SnapKinds<'a>)>);

impl<'de: 'a, 'a> Deserialize<'de> for SnapMembers<'a> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = SnapMembers<'de>;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("the members")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut m: A) -> Result<Self::Value, A::Error> {
                let mut out: Vec<(String, SnapKinds<'de>)> = Vec::new();
                while let Some(name) = m.next_key::<Cow<'de, str>>()? {
                    let name = (out.len() < HELD_MAX)
                        .then(|| normalize_label(&name))
                        .flatten()
                        .filter(|n| out.iter().all(|(o, _)| o != n));
                    let Some(name) = name else {
                        m.next_value::<IgnoredAny>()?;
                        continue;
                    };
                    let raw: &'de RawValue = m.next_value()?;
                    out.push((name, serde_json::from_str(raw.get()).unwrap_or_default()));
                }
                Ok(SnapMembers(out))
            }
        }
        d.deserialize_map(V)
    }
}

/// In a map of topics, the entries of one.
struct TopicOf<'t>(&'t str);

impl<'de> DeserializeSeed<'de> for TopicOf<'_> {
    type Value = Option<&'de RawValue>;
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<Self::Value, D::Error> {
        d.deserialize_map(self)
    }
}

impl<'de> Visitor<'de> for TopicOf<'_> {
    type Value = Option<&'de RawValue>;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the topics")
    }
    fn visit_map<A: MapAccess<'de>>(self, mut m: A) -> Result<Self::Value, A::Error> {
        let mut found = None;
        while let Some(k) = m.next_key::<Cow<'de, str>>()? {
            if k == self.0 {
                found = Some(m.next_value()?);
            } else {
                m.next_value::<IgnoredAny>()?;
            }
        }
        Ok(found)
    }
}

/// In a list of entries, the shared one with an id: `Some(status)` when it is there.
struct EntryOf<'t>(&'t str);

impl<'de> DeserializeSeed<'de> for EntryOf<'_> {
    type Value = Option<Option<TargetStatus>>;
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<Self::Value, D::Error> {
        d.deserialize_seq(self)
    }
}

impl<'de> Visitor<'de> for EntryOf<'_> {
    type Value = Option<Option<TargetStatus>>;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the entries")
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut s: A) -> Result<Self::Value, A::Error> {
        let mut found = None;
        while let Some(raw) = s.next_element::<&'de RawValue>()? {
            let Ok(e) = serde_json::from_str::<Entry<'_>>(raw.get()) else {
                continue;
            };
            if e.id == self.0 && e.own != Some(true) {
                found = Some(
                    e.data
                        .and_then(|d| serde_json::from_str::<EntryData>(d.get()).ok())
                        .and_then(|d| d.status),
                );
            }
        }
        Ok(found)
    }
}

fn seeded<'de, S: DeserializeSeed<'de>>(raw: &'de RawValue, seed: S) -> Option<S::Value> {
    seed.deserialize(&mut serde_json::Deserializer::from_str(raw.get()))
        .ok()
}

/// The `frame` fields the view reads.
#[derive(Default, Deserialize)]
struct FrameMsg {
    #[serde(default, deserialize_with = "lax")]
    shared: Option<Vec<String>>,
    #[serde(default, deserialize_with = "lax")]
    vehicle: Option<VehicleMsg>,
    #[serde(default, deserialize_with = "lax")]
    actor: Option<ActorMsg>,
}

#[derive(Deserialize)]
struct VehicleMsg {
    #[serde(default, deserialize_with = "lax")]
    state: Option<VehicleState>,
}

#[derive(Deserialize)]
struct VehicleState {
    #[serde(default, deserialize_with = "lax")]
    class_name: Option<String>,
    #[serde(default, deserialize_with = "lax")]
    health: Option<f64>,
    #[serde(default, deserialize_with = "lax")]
    shields: Option<ShieldsMsg>,
    #[serde(default, deserialize_with = "lax")]
    flight: Option<FlightMsg>,
}

#[derive(Deserialize)]
struct ShieldsMsg {
    #[serde(default, deserialize_with = "lax")]
    level: Option<f64>,
}

#[derive(Deserialize)]
struct FlightMsg {
    #[serde(default, deserialize_with = "lax")]
    instruments: Option<FuelMsg>,
}

#[derive(Deserialize)]
struct FuelMsg {
    #[serde(default, deserialize_with = "lax")]
    hydrogen_fuel: Option<f64>,
    #[serde(default, deserialize_with = "lax")]
    quantum_fuel: Option<f64>,
}

#[derive(Deserialize)]
struct ActorMsg {
    #[serde(default, deserialize_with = "lax")]
    vitals: Option<VitalsMsg>,
    #[serde(default, deserialize_with = "lax")]
    life: Option<LifeMsg>,
}

#[derive(Deserialize)]
struct VitalsMsg {
    #[serde(default, deserialize_with = "lax")]
    health: Option<LevelMsg>,
    #[serde(default, deserialize_with = "lax")]
    oxygen: Option<LevelMsg>,
}

#[derive(Deserialize)]
struct LevelMsg {
    #[serde(default, deserialize_with = "lax")]
    current: Option<f64>,
    #[serde(default, deserialize_with = "lax")]
    max: Option<f64>,
}

#[derive(Deserialize)]
struct LifeMsg {
    state: Life,
    #[serde(default, deserialize_with = "lax")]
    age_s: Option<f64>,
}

#[derive(Default, Deserialize)]
struct SignalsMsg {
    #[serde(default, deserialize_with = "lax")]
    own_ship: Option<OwnShipMsg>,
    #[serde(default, deserialize_with = "lax")]
    zone: Option<ZoneMsg>,
    #[serde(default, deserialize_with = "lax")]
    armistice: Option<bool>,
}

#[derive(Deserialize)]
struct OwnShipMsg {
    #[serde(default, deserialize_with = "lax")]
    display: Option<String>,
}

#[derive(Deserialize)]
struct ZoneMsg {
    #[serde(default, deserialize_with = "lax")]
    text: Option<String>,
}

#[derive(Default, Deserialize)]
struct SessionMsg {
    #[serde(default, deserialize_with = "lax")]
    system: Option<String>,
}

#[derive(Deserialize)]
struct HelpMsg {
    v: u64,
    ttl_s: u64,
    #[serde(default, deserialize_with = "lax")]
    place: Option<String>,
    #[serde(default, deserialize_with = "lax")]
    system: Option<String>,
}

/// A kind's data, when it is within [`KIND_MAX`] and an object of the shape read.
fn kind<'a, T: Deserialize<'a>>(data: &'a RawValue) -> Option<T> {
    let text = data.get();
    (text.len() <= KIND_MAX)
        .then(|| serde_json::from_str(text).ok())
        .flatten()
}

/// Display text: no control or invisible format characters, no entity id at the end, at most
/// `max` characters.
fn text(s: &str, max: usize) -> Option<String> {
    let s: String = strip_entity_suffix(s.trim())
        .chars()
        .filter(|c| !c.is_control() && !is_hidden_format(*c))
        .take(max)
        .collect();
    let s = s.trim();
    (!s.is_empty()).then(|| s.to_string())
}

/// A name as shown. An invisible character is made visible rather than dropped: without it the
/// name could read as another member's.
fn shown_name(label: &str) -> String {
    label
        .chars()
        .map(|c| if is_hidden_format(c) { '\u{FFFD}' } else { c })
        .collect()
}

/// A squad's name as shown: other people's free text, cleaned as a member name is (an invisible
/// character made visible), runs of white space as one space, [`SQUAD_NAME_MAX`] characters.
fn squad_name(s: &str) -> Option<String> {
    let mut out = String::new();
    for c in s.trim().chars().filter(|c| !c.is_control()) {
        if out.chars().count() >= SQUAD_NAME_MAX {
            break;
        }
        if c.is_whitespace() {
            if !out.ends_with(' ') {
                out.push(' ');
            }
        } else {
            out.push(if is_hidden_format(c) { '\u{FFFD}' } else { c });
        }
    }
    let out = out.trim();
    (!out.is_empty()).then(|| out.to_string())
}

/// The relay web UI's `slug`: lower case, runs outside `[a-z0-9_.-]` as `-`, trimmed, 62 bytes.
fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() || "_.-".contains(c) {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').chars().take(62).collect()
}

fn class_name(s: &str) -> Option<String> {
    let s = strip_entity_suffix(s);
    (!s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b.is_ascii_graphic()))
        .then(|| s.to_string())
}

/// A share of 1. A little over or under is rounding; anything else is not a share.
fn share(x: Option<f64>) -> Option<f32> {
    let x = x?;
    (-0.001..=1.001)
        .contains(&x)
        .then(|| x.clamp(0.0, 1.0) as f32)
}

fn level(l: Option<LevelMsg>) -> Option<f32> {
    let l = l?;
    let (current, max) = (l.current?, l.max?);
    (max > 0.0 && max <= 10_000.0 && (0.0..=max).contains(&current)).then(|| (current / max) as f32)
}

/// The relay's id rule.
fn entry_id(s: &str) -> Option<String> {
    let ok = !s.is_empty()
        && s.len() <= 64
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.:-".contains(&b));
    ok.then(|| s.to_string())
}

// ---------------------------------------------------------------------------------------
// The book: what is held between messages
// ---------------------------------------------------------------------------------------

struct Ship {
    class: Option<String>,
    hull: Option<f32>,
    shield: Option<f32>,
    fuel_h: Option<f32>,
    fuel_q: Option<f32>,
}

/// One `frame`, replaced whole by the next.
struct Frame {
    ts: i64,
    shared: Shared,
    ship: Option<Ship>,
    health: Option<f32>,
    oxygen: Option<f32>,
    /// The state and since when (relay clock).
    life: Option<(Life, i64)>,
    /// Since when health reads 0 (relay clock).
    zero_since: Option<i64>,
}

struct Call {
    since: i64,
    until: i64,
    place: Option<String>,
    system: Option<String>,
}

struct Held {
    /// The relay's label, the key.
    label: String,
    host: bool,
    first: i64,
    frame: Option<Frame>,
    own_ship: Option<String>,
    place: Option<String>,
    armistice: Option<bool>,
    system: Option<String>,
    help: Option<Call>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pulse {
    Down,
    Dead,
    Help,
}

/// An `s:` entry.
struct HeldSquad {
    id: String,
    name: String,
    kind: SquadType,
    parent: Option<String>,
    exp: Option<i64>,
}

/// An `m:` entry: who (a member name) sits in which squad.
struct Seat {
    entry: String,
    name: String,
    squad: String,
    lead: bool,
    exp: Option<i64>,
}

struct Priority {
    topic: String,
    id: String,
    by: Option<String>,
    ts: i64,
    status: Option<TargetStatus>,
}

/// The relay's clock: its time at the `snap` and the local monotonic time since.
#[derive(Clone, Copy)]
struct Clock {
    base: i64,
    at: Instant,
    moved: i64,
}

impl Clock {
    fn now(&self, at: Instant) -> i64 {
        let since = at.saturating_duration_since(self.at).as_millis();
        self.base
            .saturating_add(i64::try_from(since).unwrap_or(i64::MAX))
    }

    /// `ts` as a time that is not ahead of the clock, which it may move forward a little.
    fn seen(&mut self, ts: Option<i64>, at: Instant) -> i64 {
        let now = self.now(at);
        let ts = ts.unwrap_or(now).max(0);
        let ahead = ts.saturating_sub(now).clamp(0, CLOCK_AHEAD_MS - self.moved);
        self.moved += ahead;
        self.base = self.base.saturating_add(ahead);
        ts.min(now.saturating_add(ahead))
    }
}

/// The team as received, kept by the publisher task and read by the app.
#[derive(Default)]
pub struct Book {
    link: TeamLink,
    me: Option<String>,
    /// The own account id (from the token): its own changes are no pulse.
    my_id: Option<String>,
    owner: Option<String>,
    clock: Option<Clock>,
    members: Vec<Held>,
    left: VecDeque<(String, i64)>,
    priority: Option<Priority>,
    squads: Vec<HeldSquad>,
    seats: Vec<Seat>,
    pulses: Pulses,
    /// The pulses of the last [`PULSE_EVERY`], kept over a `bye` and a new `snap`.
    pulsed: Vec<(String, Pulse, Instant)>,
    /// This connection had its first `snap`.
    snapped: bool,
    /// Cleared for good: nothing is taken in any more.
    closed: bool,
}

impl Book {
    /// A connection is being made. A picture of the one before is kept until the next `snap`.
    pub fn connecting(&mut self) {
        if !self.closed && self.clock.is_none() {
            self.link = TeamLink::Connecting;
        }
        self.snapped = false;
    }

    /// Welcomed: `me` is the own member name (`None`: a viewer), `my_id` the own account.
    pub fn welcomed(&mut self, me: Option<&str>, my_id: Option<String>, can_receive: bool) {
        if self.closed {
            return;
        }
        self.me = me.and_then(normalize_label);
        self.my_id = my_id;
        if !can_receive {
            self.empty();
            self.link = TeamLink::Unsupported;
        }
    }

    /// The connection ended; it is tried again.
    pub fn lost(&mut self) {
        self.snapped = false;
        if !self.closed && self.clock.is_some() {
            self.link = TeamLink::Lost;
        }
    }

    /// The relay turned us away (or nothing connects any more): nothing is kept.
    pub fn turned_away(&mut self) {
        self.empty();
        self.link = TeamLink::Off;
    }

    /// Stopped: empty from now on, whatever still arrives.
    pub fn close(&mut self) {
        *self = Self {
            closed: true,
            ..Self::default()
        };
    }

    fn empty(&mut self) {
        self.clock = None;
        self.owner = None;
        self.members.clear();
        self.left.clear();
        self.priority = None;
        self.squads.clear();
        self.seats.clear();
        self.snapped = false;
    }

    pub fn link(&self) -> TeamLink {
        self.link
    }

    pub fn pulses(&self) -> Pulses {
        self.pulses
    }

    /// One text message from the relay. Unknown ops and anything that does not parse are
    /// ignored.
    pub fn take(&mut self, msg: &str, at: Instant) {
        if self.closed || self.link == TeamLink::Unsupported {
            return;
        }
        let Ok(OpName { op }) = serde_json::from_str(msg) else {
            return;
        };
        if op == "snap" {
            if let Ok(m) = serde_json::from_str::<SnapMsg<'_>>(msg) {
                self.snap(m, at);
            }
            return;
        }
        if !self.snapped {
            return;
        }
        match op.as_ref() {
            "state" => {
                if let Ok(m) = serde_json::from_str::<StateMsg<'_>>(msg) {
                    self.state(&m, at);
                }
            }
            "bye" => {
                if let Ok(m) = serde_json::from_str::<ByeMsg<'_>>(msg) {
                    self.bye(&m.member, at);
                }
            }
            "room" => {
                if let Ok(m) = serde_json::from_str::<RoomMsg<'_>>(msg) {
                    self.room(m, at);
                }
            }
            "put" | "del" => {
                if let Ok(m) = serde_json::from_str::<EntryMsg<'_>>(msg) {
                    self.entry(&m, op == "put");
                }
            }
            _ => {}
        }
    }

    fn seen(&mut self, ts: Option<i64>, at: Instant) -> i64 {
        self.clock.as_mut().map_or(0, |c| c.seen(ts, at))
    }

    fn snap(&mut self, m: SnapMsg<'_>, at: Instant) {
        self.empty();
        self.link = TeamLink::Live;
        self.snapped = true;
        self.clock = Some(Clock {
            // Kept far from the ends, so adding to it never overflows.
            base: m.now.unwrap_or(0).clamp(0, i64::MAX / 4),
            at,
            moved: 0,
        });
        for (label, kinds) in m.members.map(|m| m.0).unwrap_or_default() {
            let first = self.seen(None, at);
            let i = self.members.len();
            self.members.push(Held::new(label, first));
            for (name, k) in [
                ("frame", kinds.frame),
                ("signals", kinds.signals),
                ("session", kinds.session),
                ("help", kinds.help),
            ] {
                if let Some(k) = k {
                    let ts = self.seen(k.ts, at);
                    self.members[i].set(name, k.data, ts);
                }
            }
        }
        if let Some(room) = m.room {
            self.room(room, at);
        }
        if let Some(list) = m
            .topics
            .and_then(|t| seeded(t, TopicOf(SQUADS_TOPIC)))
            .flatten()
        {
            for e in seeded(list, EntriesOf).unwrap_or_default() {
                self.squad_entry(&e.id, e.data, e.exp);
            }
        }
        if let (Some(p), Some(topics)) = (&mut self.priority, m.topics) {
            p.status = seeded(topics, TopicOf(&p.topic))
                .flatten()
                .and_then(|list| seeded(list, EntryOf(&p.id)))
                .flatten()
                .flatten();
        }
    }

    fn state(&mut self, m: &StateMsg<'_>, at: Instant) {
        if !matches!(m.kind.as_ref(), "frame" | "signals" | "session" | "help") {
            return;
        }
        let Some(label) = normalize_label(&m.member) else {
            return;
        };
        let ts = self.seen(m.ts, at);
        let now = self.seen(None, at);
        let i = match self.members.iter().position(|h| h.label == label) {
            Some(i) => i,
            None if self.members.len() < HELD_MAX => {
                self.left.retain(|(l, _)| *l != label);
                self.members.push(Held::new(label.clone(), now));
                self.members.len() - 1
            }
            None => return,
        };
        let is_owner = m.by.is_some() && m.by.as_deref() == self.owner.as_deref();
        let mine = self.me.as_deref() == Some(&self.members[i].label)
            || (m.by.is_some() && m.by.as_deref() == self.my_id.as_deref());
        let h = &mut self.members[i];
        h.host = is_owner;
        let known = h.frame.is_some();
        let (life, called) = (h.life(), h.call(now).is_some());
        h.set(&m.kind, m.data, ts);
        if mine {
            return;
        }
        let (life_now, calls_now) = (h.life(), h.call(now).is_some());
        let down = |l: Option<Life>| matches!(l, Some(Life::Down | Life::Downed));
        if known && life.is_none() && down(life_now) {
            self.pulse(&label, Pulse::Down, at);
        }
        if known && life != Some(Life::Dead) && life_now == Some(Life::Dead) {
            self.pulse(&label, Pulse::Dead, at);
        }
        if !called && calls_now {
            self.pulse(&label, Pulse::Help, at);
        }
    }

    /// Counts a pulse, at most one of a kind per member name in [`PULSE_EVERY`].
    fn pulse(&mut self, label: &str, what: Pulse, at: Instant) {
        self.pulsed
            .retain(|(_, _, t)| at.saturating_duration_since(*t) < PULSE_EVERY);
        // More than a full room can cause: names are being made up.
        if self.pulsed.len() >= HELD_MAX * 3
            || self.pulsed.iter().any(|(l, w, _)| l == label && *w == what)
        {
            return;
        }
        self.pulsed.push((label.to_string(), what, at));
        let n = match what {
            Pulse::Down => &mut self.pulses.downs,
            Pulse::Dead => &mut self.pulses.deads,
            Pulse::Help => &mut self.pulses.helps,
        };
        *n = n.wrapping_add(1);
    }

    fn bye(&mut self, member: &str, at: Instant) {
        let Some(label) = normalize_label(member) else {
            return;
        };
        let now = self.seen(None, at);
        let Some(i) = self.members.iter().position(|h| h.label == label) else {
            return;
        };
        self.members.remove(i);
        if self.me.as_deref() != Some(&label) {
            self.left.push_back((label, now));
            if self.left.len() > SHOWN_MAX {
                self.left.pop_front();
            }
        }
    }

    fn room(&mut self, m: RoomMsg<'_>, at: Instant) {
        let owner = m.owner.filter(|o| !o.is_empty() && o.len() <= 64);
        if owner.as_deref() != self.owner.as_deref() {
            for h in &mut self.members {
                h.host = false;
            }
            self.owner = owner.map(Cow::into_owned);
        }
        let next = m.priority.and_then(|p| {
            Some(Priority {
                topic: entry_id(&p.topic)?,
                id: entry_id(&p.id)?,
                by: p
                    .name
                    .as_deref()
                    .and_then(normalize_label)
                    .map(|n| shown_name(&n)),
                ts: self.seen(p.ts, at),
                status: None,
            })
        });
        let same = |a: &Priority, b: &Priority| a.topic == b.topic && a.id == b.id;
        self.priority = match (self.priority.take(), next) {
            (Some(old), Some(new)) if same(&old, &new) => Some(Priority {
                status: old.status,
                ..new
            }),
            // Its status comes with the entry's next `put`, or the next `snap`.
            (_, next) => next,
        };
    }

    fn entry(&mut self, m: &EntryMsg<'_>, put: bool) {
        if m.topic == SQUADS_TOPIC && m.own != Some(true) {
            if put {
                for e in m
                    .items
                    .and_then(|l| seeded(l, EntriesOf))
                    .unwrap_or_default()
                {
                    self.squad_entry(&e.id, e.data, e.exp);
                }
            } else if let Some(id) = &m.id {
                self.squad_entry(id, None, None);
            }
            return;
        }
        let Some(p) = &mut self.priority else {
            return;
        };
        if m.topic != p.topic.as_str() || m.own == Some(true) {
            return;
        }
        if put {
            if let Some(status) = m
                .items
                .and_then(|list| seeded(list, EntryOf(&p.id)).flatten())
            {
                p.status = status;
            }
        } else if m.id.as_deref() == Some(p.id.as_str()) {
            p.status = None;
        }
    }

    /// One entry of the squads topic put (`data`) or deleted (`None`). A put that cannot be read
    /// takes the place of what was there, so it is gone too.
    fn squad_entry(&mut self, id: &str, data: Option<&RawValue>, exp: Option<i64>) {
        if entry_id(id).is_none() {
            return;
        }
        let read = data
            .filter(|d| d.get().len() <= SQUAD_ENTRY_MAX)
            .and_then(|d| serde_json::from_str::<SquadData>(d.get()).ok());
        if let Some(sid) = id.strip_prefix("s:") {
            let at = self.squads.iter().position(|q| q.id == sid);
            let next = read.filter(|_| !sid.is_empty()).and_then(|d| {
                Some(HeldSquad {
                    id: sid.to_string(),
                    name: d.name.as_deref().and_then(squad_name)?,
                    kind: SquadType::of(d.kind.as_deref()),
                    parent: d.parent.filter(|p| !p.is_empty() && p.len() <= 64),
                    exp,
                })
            });
            match (at, next) {
                (Some(i), Some(q)) => self.squads[i] = q,
                (Some(i), None) => {
                    self.squads.remove(i);
                }
                (None, Some(q)) if self.squads.len() < SQUADS_HELD => self.squads.push(q),
                _ => {}
            }
        } else if id.starts_with("m:") {
            let at = self.seats.iter().position(|x| x.entry == id);
            let next = read.and_then(|d| {
                Some(Seat {
                    entry: id.to_string(),
                    name: d.name.as_deref().and_then(normalize_label)?,
                    squad: d.squad.filter(|q| !q.is_empty() && q.len() <= 64)?,
                    lead: d.lead == Some(true),
                    exp,
                })
            });
            match (at, next) {
                (Some(i), Some(x)) => self.seats[i] = x,
                (Some(i), None) => {
                    self.seats.remove(i);
                }
                (None, Some(x)) if self.seats.len() < SEATS_HELD => self.seats.push(x),
                _ => {}
            }
        }
    }

    /// The squads in force at `now`, in the order of the relay's Fleet view (depth first, siblings by
    /// type then name), at most [`SQUADS_SHOWN`]; and each member name's squad and lead mark.
    fn squads_at(&self, now: i64) -> (Vec<Squad>, BTreeMap<String, (String, bool)>) {
        let live = |exp: Option<i64>| exp.is_none_or(|e| e > now);
        let held: BTreeMap<&str, &HeldSquad> = self
            .squads
            .iter()
            .filter(|q| live(q.exp))
            .map(|q| (q.id.as_str(), q))
            .collect();
        // A missing parent, or a loop anywhere up the chain, makes a squad top level.
        let parent_of = |q: &HeldSquad| -> Option<String> {
            let mut seen = vec![q.id.as_str()];
            let mut p = q.parent.as_deref();
            while let Some(id) = p {
                let up = held.get(id)?;
                if seen.contains(&id) {
                    return None;
                }
                seen.push(id);
                p = up.parent.as_deref();
            }
            q.parent.clone()
        };
        let parents: BTreeMap<&str, Option<String>> = held
            .values()
            .map(|q| (q.id.as_str(), parent_of(q)))
            .collect();
        let mut order: Vec<Squad> = Vec::new();
        // Depth first without recursion: a stack of the squads still to visit.
        let kids = |of: &Option<String>| {
            let mut k: Vec<&HeldSquad> = held
                .values()
                .copied()
                .filter(|q| parents[q.id.as_str()] == *of)
                .collect();
            k.sort_by_cached_key(|q| (q.kind, q.name.to_lowercase(), q.name.clone(), q.id.clone()));
            k
        };
        let mut stack: Vec<(&HeldSquad, u8)> =
            kids(&None).into_iter().rev().map(|q| (q, 0)).collect();
        while let Some((q, depth)) = stack.pop() {
            if order.len() >= SQUADS_SHOWN {
                break;
            }
            order.push(Squad {
                id: q.id.clone(),
                name: q.name.clone(),
                kind: q.kind,
                parent: parents[q.id.as_str()].clone(),
                depth,
            });
            let next = depth.saturating_add(1);
            stack.extend(
                kids(&Some(q.id.clone()))
                    .into_iter()
                    .rev()
                    .map(|c| (c, next)),
            );
        }
        // A member in two squads: the seat the web UI would write for the name, else the smallest id.
        let mut seats: BTreeMap<String, &Seat> = BTreeMap::new();
        for x in self.seats.iter().filter(|x| live(x.exp)) {
            let own = |x: &Seat| x.entry == format!("m:{}", slug(&x.name));
            let better = seats
                .get(&x.name)
                .is_none_or(|y| (!own(y), y.entry.as_str()) > (!own(x), x.entry.as_str()));
            if better {
                seats.insert(x.name.clone(), x);
            }
        }
        let shown = |id: &str| order.iter().any(|q| q.id == id);
        let mut out: BTreeMap<String, (String, bool)> = seats
            .into_iter()
            .filter(|(_, x)| shown(&x.squad))
            .map(|(n, x)| (n, (x.squad.clone(), x.lead)))
            .collect();
        // One lead a squad: the first by name.
        let mut led: Vec<String> = Vec::new();
        for (squad, lead) in out.values_mut() {
            if *lead {
                if led.contains(squad) {
                    *lead = false;
                } else {
                    led.push(squad.clone());
                }
            }
        }
        (order, out)
    }

    /// The team at `at`.
    pub fn team(&self, at: Instant) -> Team {
        let Some(clock) = &self.clock else {
            return Team {
                link: self.link,
                ..Team::default()
            };
        };
        let now = clock.now(at);
        let (squads, seats) = self.squads_at(now);
        let seat = |label: &str, m: &mut Member| {
            if let Some((squad, lead)) = seats.get(label) {
                m.squad = Some(squad.clone());
                m.lead = *lead;
            }
        };
        let mut rows: Vec<Member> = self
            .members
            .iter()
            .map(|h| {
                let mut m = h.member(now, self.me.as_deref() == Some(&h.label));
                seat(&h.label, &mut m);
                m
            })
            .collect();
        rows.extend(
            self.left
                .iter()
                .filter(|(_, t)| now.saturating_sub(*t) < LEFT_MS)
                .map(|(label, _)| {
                    let mut m = Member::blank(shown_name(label), Row::Left);
                    seat(label, &mut m);
                    m
                }),
        );
        let by_name = |m: &Member| (m.name.to_lowercase(), m.name.clone());
        rows.sort_by_cached_key(|m| {
            let rank = match (m.life, m.row) {
                (Some(Life::Down | Life::Downed), _) => 0,
                (Some(Life::Dead), _) => 1,
                _ if m.me => 2,
                (_, Row::Left) => 4,
                _ => 3,
            };
            (rank, by_name(m))
        });
        rows.truncate(SHOWN_MAX);
        let mut fleet: Vec<u8> = (0..rows.len() as u8).collect();
        fleet.sort_by_key(|i| {
            let m = &rows[usize::from(*i)];
            let rank = match (m.life, m.row) {
                (Some(Life::Down | Life::Downed), _) => 0,
                (Some(Life::Dead), _) => 1,
                (_, Row::Ship) => 2,
                (_, Row::Foot) => 3,
                (_, Row::NotShared) => 4,
                (_, Row::Waiting) => 5,
                (_, Row::Stale) => 6,
                (_, Row::Left) => 7,
            };
            // In thousandths; an unknown hull after every known one.
            let hull = m.hull.map_or(u32::MAX, |h| (h * 1000.0) as u32);
            (rank, if rank == 2 { hull } else { 0 }, *i)
        });
        let my_squad = self
            .me
            .as_deref()
            .and_then(|me| seats.get(me))
            .map(|(q, _)| q.clone());
        Team {
            link: self.link,
            me: self.me.as_deref().map(shown_name),
            count: self.members.len() as u32,
            members: rows,
            fleet,
            squads,
            my_squad,
            target: self.priority.as_ref().map(|p| Target {
                id: p.id.clone(),
                status: p.status,
                by: p.by.clone(),
                age_s: secs(now - p.ts),
            }),
        }
    }

    /// The team without its ages: what a change is told for.
    pub(crate) fn shape(&self, at: Instant) -> Team {
        let mut t = self.team(at);
        for m in &mut t.members {
            m.life_age_s = None;
            m.stale_s = None;
            if let Some(h) = &mut m.help {
                (h.age_s, h.left_s) = (0, 0);
            }
        }
        if let Some(x) = &mut t.target {
            x.age_s = 0;
        }
        t
    }
}

fn secs(ms: i64) -> u32 {
    u32::try_from(ms.max(0) / 1000).unwrap_or(u32::MAX)
}

impl Member {
    fn blank(name: String, row: Row) -> Self {
        Self {
            name,
            me: false,
            host: false,
            row,
            life: None,
            life_age_s: None,
            stale_s: None,
            shared: Shared::default(),
            ship_class: None,
            ship: None,
            hull: None,
            shield: None,
            fuel_h: None,
            fuel_q: None,
            health: None,
            oxygen: None,
            place: None,
            system: None,
            armistice: None,
            help: None,
            squad: None,
            lead: false,
        }
    }
}

impl Held {
    fn new(label: String, first: i64) -> Self {
        Self {
            label,
            host: false,
            first,
            frame: None,
            own_ship: None,
            place: None,
            armistice: None,
            system: None,
            help: None,
        }
    }

    /// One kind, replacing its last value whole. Data that is too large or not an object
    /// changes nothing.
    fn set(&mut self, name: &str, data: &RawValue, ts: i64) {
        match name {
            "frame" => {
                if let Some(m) = kind::<FrameMsg>(data) {
                    self.frame = Some(Frame::of(m, ts, self.frame.as_ref()));
                }
            }
            "signals" => {
                if let Some(m) = kind::<SignalsMsg>(data) {
                    self.own_ship = m
                        .own_ship
                        .and_then(|o| o.display)
                        .and_then(|s| text(&s, 48));
                    self.place = m.zone.and_then(|z| z.text).and_then(|s| text(&s, 64));
                    self.armistice = m.armistice;
                }
            }
            "session" => {
                if let Some(m) = kind::<SessionMsg>(data) {
                    self.system = m.system.and_then(|s| text(&s, 32));
                }
            }
            "help" if data.get().len() <= KIND_MAX => {
                self.help = kind::<HelpMsg>(data)
                    .filter(|h| h.v == 1 && HELP_TTL_S.contains(&h.ttl_s))
                    .map(|h| Call {
                        since: ts,
                        until: ts.saturating_add(h.ttl_s as i64 * 1000),
                        place: h.place.and_then(|s| text(&s, 64)),
                        system: h.system.and_then(|s| text(&s, 32)),
                    });
            }
            _ => {}
        }
    }

    fn life(&self) -> Option<Life> {
        self.frame.as_ref()?.life.map(|(l, _)| l)
    }

    fn call(&self, now: i64) -> Option<&Call> {
        self.help.as_ref().filter(|c| now < c.until)
    }

    fn member(&self, now: i64, me: bool) -> Member {
        let mut m = Member {
            me,
            host: self.host,
            ..Member::blank(shown_name(&self.label), Row::Waiting)
        };
        m.help = self.call(now).map(|c| Help {
            age_s: secs(now - c.since),
            left_s: secs(c.until - now),
            place: c.place.clone(),
            system: c.system.clone(),
        });
        let age = now.saturating_sub(self.frame.as_ref().map_or(self.first, |f| f.ts));
        if let Some(f) = &self.frame {
            m.shared = f.shared;
        }
        if age > STALE_MS {
            // Old values are not shown as if they still held.
            m.row = Row::Stale;
            m.stale_s = Some(secs(age));
            return m;
        }
        let Some(f) = &self.frame else {
            return m;
        };
        m.row = match (&f.ship, f.shared.ship, f.shared.pilot) {
            (Some(_), true, _) => Row::Ship,
            (None, true, _) | (_, false, true) => Row::Foot,
            _ => Row::NotShared,
        };
        if let Some(s) = &f.ship {
            m.ship_class = s.class.clone();
            m.ship = self.own_ship.clone();
            m.hull = s.hull;
            m.shield = s.shield;
            m.fuel_h = s.fuel_h;
            m.fuel_q = s.fuel_q;
        }
        m.health = f.health;
        m.oxygen = f.oxygen;
        if let Some((life, since)) = f.life {
            m.life = Some(life);
            m.life_age_s = Some(secs(now - since));
        }
        if f.shared.location {
            m.place = self.place.clone();
            m.system = self.system.clone();
            m.armistice = self.armistice;
        }
        m
    }
}

impl Frame {
    fn of(m: FrameMsg, ts: i64, before: Option<&Frame>) -> Self {
        // Without the marker (another sender) everything counts as shared, as on the relay's
        // own page.
        let shared = m.shared.map_or(
            Shared {
                ship: true,
                pilot: true,
                flight: true,
                location: true,
            },
            |list| {
                let on = |n: &str| list.iter().take(8).any(|s| s == n);
                Shared {
                    ship: on("ship"),
                    pilot: on("pilot"),
                    flight: on("flight"),
                    location: on("location"),
                }
            },
        );
        let ship = m
            .vehicle
            .and_then(|v| v.state)
            .filter(|_| shared.ship)
            .map(|s| {
                let fuel = s.flight.and_then(|f| f.instruments);
                Ship {
                    class: s.class_name.as_deref().and_then(class_name),
                    hull: share(s.health),
                    shield: share(s.shields.and_then(|s| s.level)),
                    fuel_h: share(fuel.as_ref().and_then(|f| f.hydrogen_fuel)),
                    fuel_q: share(fuel.as_ref().and_then(|f| f.quantum_fuel)),
                }
            });
        let actor = m.actor.filter(|_| shared.pilot);
        let (vitals, life) = actor.map_or((None, None), |a| (a.vitals, a.life));
        let (health, oxygen) = vitals.map_or((None, None), |v| (level(v.health), level(v.oxygen)));
        let zero_since =
            (health == Some(0.0)).then(|| before.and_then(|b| b.zero_since).unwrap_or(ts));
        let life = match life {
            Some(l) => {
                let age = l.age_s.filter(|a| (0.0..=LIFE_AGE_MAX_S).contains(a));
                Some((
                    l.state,
                    ts.saturating_sub((age.unwrap_or(0.0) * 1000.0) as i64),
                ))
            }
            // No life field: health 0 is down or dead, not known which, since it was first seen
            // here. After a frame above 0 it must hold; the first frame of all is taken as it is.
            None => zero_since
                .filter(|since| before.is_none() || ts.saturating_sub(*since) >= ZERO_HOLD_MS)
                .map(|since| (Life::Down, since)),
        };
        Self {
            ts,
            shared,
            ship,
            health,
            oxygen,
            life,
            zero_since,
        }
    }
}

/// The least time between two change notices of a team.
pub(crate) const TELL_EVERY: Duration = Duration::from_millis(250);
/// How often a team is looked at for what time alone changes (stale, gone, a call's end).
pub(crate) const LOOK_EVERY: Duration = Duration::from_secs(1);

#[cfg(test)]
mod tests;
