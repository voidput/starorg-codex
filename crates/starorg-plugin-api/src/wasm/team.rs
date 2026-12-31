//! The `team` action's input type (spec section 10): field names and closed enums only.
//!
//! These are the names of today's output types in `crates/starorg-relay/src/team.rs` (`Team`,
//! `Member`, `Squad`, `Target`, `Help`, `Shared`, `Pulses`), with two changes for input: the
//! three rising counters ride along as `pulses`, and a squad has no `depth` (the host works it
//! out). Parsing here is strict about names, types and enum values; it does not rebuild or cap
//! the values (member count, text lengths, ranges, unique ids). That is the host's rebuilding
//! parser of task S6, which never deserializes into the type the window reads.
//!
//! Other people's data: `Debug` prints counts only.

use std::fmt;

use serde::{Deserialize, Serialize};

/// The connection the team is read over.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TeamLink {
    Off,
    Connecting,
    Live,
    /// The connection ended; the last picture is kept and its rows go stale.
    Lost,
    /// The relay cannot send to a publishing socket.
    Unsupported,
}

/// What a member's row is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Life {
    /// Incapacitated, by the game's own event.
    Downed,
    /// Health 0: incapacitated or dead, not known which.
    Down,
    /// By the game's own event only.
    Dead,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TargetStatus {
    Hostile,
    Friendly,
    Priority,
    Neutral,
}

/// What a squad is for. On input an unknown type is refused like every unknown enum value; the
/// plugin maps the relay's unknown types to `flight` itself, as today's parser does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SquadType {
    Command,
    Flight,
    Ground,
    Support,
    Logistics,
}

/// Which of the groups the team view reads a member shares.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shared {
    pub ship: bool,
    pub pilot: bool,
    pub flight: bool,
    pub location: bool,
}

/// A member's call for help.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Help {
    pub age_s: u32,
    pub left_s: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system: Option<String>,
}

/// One row. An absent value is "not known or not shared"; a real 0 is `0.0`.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Member {
    pub name: String,
    pub me: bool,
    pub host: bool,
    pub row: Row,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub life: Option<Life>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub life_age_s: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stale_s: Option<u32>,
    pub shared: Shared,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ship_class: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ship: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hull: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shield: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fuel_h: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fuel_q: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub health: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oxygen: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub armistice: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub help: Option<Help>,
    /// The id of the member's squad, one of [`TeamInput::squads`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub squad: Option<String>,
    /// The squad's lead.
    pub lead: bool,
}

/// One squad of the room. No `depth`: the host works it out and never reads one.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Squad {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: SquadType,
    /// The squad it reports to; absent: top level.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    /// Its members in the room, also those with no row; absent: not counted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub members: Option<u32>,
    /// The name of its lead, when in the room.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lead: Option<String>,
}

/// The room's priority target.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<TargetStatus>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    pub age_s: u32,
}

/// Three rising counters of changes seen live. An instance's first team sets the baseline.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pulses {
    pub downs: u32,
    pub deads: u32,
    pub helps: u32,
}

/// What a `team` action carries.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TeamInput {
    pub link: TeamLink,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub me: Option<String>,
    /// Members in the room.
    pub count: u32,
    /// In party order.
    pub members: Vec<Member>,
    /// Indexes into `members`, in fleet order.
    pub fleet: Vec<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<Target>,
    /// In the order of the relay's Fleet view; empty: the room has none.
    pub squads: Vec<Squad>,
    /// The own member's squad.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub my_squad: Option<String>,
    pub pulses: Pulses,
}

impl fmt::Debug for TeamInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "TeamInput({:?}, {} members, {} rows, target: {}, {} squads)",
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
