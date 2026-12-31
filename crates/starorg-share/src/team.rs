//! The team the window reads (docs/plans/specs/relay-party-fleet.md section 5,
//! relay-squads.md section 2): the output types, their text rules, and three pure rules of the
//! sandboxed relay's team slot (docs/plans/specs/plugin-sandbox.md section 10): aging, the
//! 20 s drop and the alert counters.
//!
//! `starorg-relay` builds a [`Team`] from what the relay sends (its `Book`, the wire parsing
//! and the clock stay there) and re-exports everything here under `starorg_relay::team`. The
//! plugin host rebuilds one from a plugin's `team` action (`starorg-plugin-host`,
//! `team_input.rs`). No clock here: every time is handed in.
//!
//! This is other people's data, held in RAM only. [`Team`] prints counts only in `Debug`;
//! [`Member`], [`Help`], [`Target`] and [`Squad`] print their type name only; the enums,
//! [`Shared`] and [`Pulses`] hold closed values and counts. None has `Display`.
//!
//! **Squad data never reaches a stream** (relay-squads.md section 3): what a stream gets is the
//! app's projection (`overlay/panels.rs` `stream_team`), an allowlist without [`Team::squads`],
//! [`Team::my_squad`], [`Member::squad`] and [`Member::lead`]. This crate has no stream
//! projection; the slot runner (task S9) keeps feeding streams through that allowlist only.

use crate::is_hidden_format;
use serde::{Deserialize, Serialize};
use std::fmt;

/// Most members held (the relay's own limit for a room): the highest `count`.
pub const HELD_MAX: usize = 64;
/// Most members shown.
pub const SHOWN_MAX: usize = 12;
/// Squads shown, the first in order.
pub const SQUADS_SHOWN: usize = 16;
/// A squad's name at most, in characters (the web UI's own limit).
pub const SQUAD_NAME_MAX: usize = 40;
/// A squad id at most, in bytes: the relay's 64-byte entry id less its `s:` prefix.
pub const SQUAD_ID_MAX: usize = 62;
/// A ship class at most, in bytes of printable ASCII.
pub const CLASS_MAX: usize = 64;
/// Longest age believed, in seconds (a day). Every age is capped at it.
pub const AGE_MAX_S: u32 = 86_400;
/// Longest time a call for help may have left, in seconds.
pub const HELP_LEFT_MAX_S: u32 = 300;
/// A team the host has not had refreshed for this long, by its own clock from arrival, is
/// dropped (spec section 10, a proposal to be confirmed in S9).
pub const DROP_AFTER_MS: u64 = 20_000;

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
    /// The relay's type text; anything else, or none, is [`SquadType::Flight`].
    pub fn of(s: Option<&str>) -> Self {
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
    /// Its members in the room, also those beyond the [`SHOWN_MAX`] rows; `None`: not known.
    pub members: Option<u32>,
    /// Its lead, when in the room.
    pub lead: Option<String>,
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
no_content_in_debug!(Member, Help, Target, Squad);

impl Member {
    /// A row with nothing known but its name.
    pub fn blank(name: String, row: Row) -> Self {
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

// ---------------------------------------------------------------------------------------
// Text rules
// ---------------------------------------------------------------------------------------

/// A name as shown. An invisible character is made visible rather than dropped: without it the
/// name could read as another member's.
pub fn shown_name(label: &str) -> String {
    label
        .chars()
        .map(|c| if is_hidden_format(c) { '\u{FFFD}' } else { c })
        .collect()
}

/// A squad's name as shown: other people's free text, cleaned as a member name is (an invisible
/// character made visible), runs of white space as one space, [`SQUAD_NAME_MAX`] characters.
pub fn squad_name(s: &str) -> Option<String> {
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

/// Free text of the team (ship, place, system) as shown: trimmed, control characters dropped,
/// an invisible character made visible as in a name, at most `max` characters; empty: `None`.
pub fn shown_text(s: &str, max: usize) -> Option<String> {
    let s: String = s
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .map(|c| if is_hidden_format(c) { '\u{FFFD}' } else { c })
        .take(max)
        .collect();
    let s = s.trim();
    (!s.is_empty()).then(|| s.to_string())
}

/// A ship class: 1 to [`CLASS_MAX`] bytes of printable ASCII.
pub fn is_class(s: &str) -> bool {
    !s.is_empty() && s.len() <= CLASS_MAX && s.bytes().all(|b| b.is_ascii_graphic())
}

/// The relay's id rule (a topic entry, the priority target): 1 to 64 bytes of
/// `A-Za-z0-9_.:-`.
pub fn is_entry_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.:-".contains(&b))
}

/// A squad id: 1 to [`SQUAD_ID_MAX`] bytes of `A-Za-z0-9_.:-`.
pub fn is_squad_id(s: &str) -> bool {
    s.len() <= SQUAD_ID_MAX && is_entry_id(s)
}

// ---------------------------------------------------------------------------------------
// Aging and the drop (spec section 10)
// ---------------------------------------------------------------------------------------

/// The team `now_ms` after it arrived at `arrived_ms` (both on one monotonic clock of the
/// host, in milliseconds): the whole seconds since arrival are added to every age (capped at
/// [`AGE_MAX_S`]) and taken from each call's time left (a call with none left is gone).
/// `None` once [`DROP_AFTER_MS`] have passed: the team was not refreshed and is dropped,
/// whatever it says. A `now_ms` before the arrival counts as the arrival.
pub fn aged(team: &Team, arrived_ms: u64, now_ms: u64) -> Option<Team> {
    let since = now_ms.saturating_sub(arrived_ms);
    if since >= DROP_AFTER_MS {
        return None;
    }
    let s = u32::try_from(since / 1000).unwrap_or(u32::MAX);
    let age = |a: u32| a.saturating_add(s).min(AGE_MAX_S);
    let mut t = team.clone();
    for m in &mut t.members {
        m.life_age_s = m.life_age_s.map(age);
        m.stale_s = m.stale_s.map(age);
        m.help = m.help.take().and_then(|mut h| {
            h.age_s = age(h.age_s);
            h.left_s = h.left_s.saturating_sub(s);
            (h.left_s > 0).then_some(h)
        });
    }
    if let Some(x) = &mut t.target {
        x.age_s = age(x.age_s);
    }
    Some(t)
}

// ---------------------------------------------------------------------------------------
// Alerts (spec section 10)
// ---------------------------------------------------------------------------------------

/// What happened to some teammate, told with fixed words only (no name, no squad).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TeamAlert {
    Down,
    Dead,
    Help,
}

impl TeamAlert {
    /// The alert's kind, as the app names it today.
    pub fn kind(self) -> &'static str {
        match self {
            Self::Down => "team_down",
            Self::Dead => "team_dead",
            Self::Help => "team_help",
        }
    }
}

/// The three counters an instance last handed over. One per instance: a new instance starts
/// from [`Default`], so its first team sets the baseline and never alerts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AlertBaseline(Option<Pulses>);

impl AlertBaseline {
    /// The alerts a team carrying `now` raises: one for each counter that went up since the
    /// last team. A counter that went down raises nothing (it is the new baseline). The 10 s
    /// cooldown between alerts is the caller's, as today.
    pub fn rise(&mut self, now: Pulses) -> Vec<TeamAlert> {
        let Some(was) = self.0.replace(now) else {
            return Vec::new();
        };
        [
            (was.downs, now.downs, TeamAlert::Down),
            (was.deads, now.deads, TeamAlert::Dead),
            (was.helps, now.helps, TeamAlert::Help),
        ]
        .into_iter()
        .filter(|(was, now, _)| now > was)
        .map(|(_, _, a)| a)
        .collect()
    }
}

#[cfg(test)]
mod tests;
