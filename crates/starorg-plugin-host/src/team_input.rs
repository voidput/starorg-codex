//! A sandboxed plugin's `team` action rebuilt into the team the window reads
//! (docs/plans/specs/plugin-sandbox.md section 10, task S6).
//!
//! What a plugin sends is untrusted in the same way as what a teammate sends. The action was
//! parsed strictly into [`TeamInput`] (`starorg_plugin_api::wasm`: field names, types, closed
//! enums, no `depth`, the [`MAX_TEAM`] size); here every value is checked again and copied into
//! a fresh [`Team`] of `starorg_share::team`. Nothing is deserialized into the type the window
//! reads. A rule that is broken refuses the whole message, but for the few the spec clears or
//! caps instead: a squad's parent that is not listed or that closes a loop, a member's squad
//! that is not listed, a second lead in a squad, `my_squad` not listed, ages and the time a
//! call has left. Free text is cleaned and cut.
//!
//! Nothing calls this yet: the slot runner (S9) feeds it, ages the result
//! ([`starorg_share::team::aged`]) and raises alerts from [`Rebuilt::pulses`]
//! ([`starorg_share::team::AlertBaseline`]). [`Refused`] names a rule, never a value.

use starorg_plugin_api::wasm::{self, MAX_TEAM, TeamInput};
use starorg_share::normalize_label;
use starorg_share::team::{
    AGE_MAX_S, HELD_MAX, HELP_LEFT_MAX_S, Help, Life, Member, Pulses, Row, SHOWN_MAX, SQUADS_SHOWN,
    Shared, Squad, SquadType, Target, TargetStatus, Team, TeamLink, is_class, is_entry_id,
    is_squad_id, shown_name, shown_text, squad_name,
};
use std::collections::BTreeMap;
use std::fmt;

/// A ship's name at most, in characters.
pub const SHIP_MAX: usize = 48;
/// A place or system name at most, in characters.
pub const PLACE_MAX: usize = 64;

/// A rebuilt team and the three counters it carried.
#[derive(Clone, PartialEq)]
pub struct Rebuilt {
    pub team: Team,
    pub pulses: Pulses,
}

impl fmt::Debug for Rebuilt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Rebuilt({:?}, {:?})", self.team, self.pulses)
    }
}

/// Why a `team` message was refused whole. Names a rule, never a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Refused {
    #[error("the team is larger than its cap")]
    TooLarge,
    #[error(
        "the room's count is above what a room holds or below the members sent who are still there"
    )]
    Count,
    #[error("more members than are shown")]
    Members,
    #[error("a fleet index is repeated or past the members")]
    Fleet,
    #[error("a name breaks the member-name rule")]
    Name,
    #[error("a ship class is not 1 to 64 printable ASCII characters")]
    Class,
    #[error("a share is not a number from 0 to 1")]
    Share,
    #[error("the target's id breaks the relay's id rule")]
    TargetId,
    #[error("more squads than are shown")]
    Squads,
    #[error("a squad id breaks its grammar or is repeated")]
    SquadId,
    #[error("a squad's name is empty once cleaned")]
    SquadName,
}

/// The team the window may draw from `input`, or why the message is refused.
pub fn rebuild(input: &TeamInput) -> Result<Rebuilt, Refused> {
    // The counts first: nothing large is looked at further.
    if input.count as usize > HELD_MAX {
        return Err(Refused::Count);
    }
    if input.members.len() > SHOWN_MAX {
        return Err(Refused::Members);
    }
    // The members shown are some of the room: never more than its count. Who just left is still
    // a row for a while and no longer in the count.
    let here = input.members.iter().filter(|m| m.row != wasm::Row::Left);
    if (input.count as usize) < here.count() {
        return Err(Refused::Count);
    }
    if input.squads.len() > SQUADS_SHOWN {
        return Err(Refused::Squads);
    }
    // The same size rule as the action's own check, for a caller that built the input itself.
    if serde_json::to_vec(input).map_or(true, |v| v.len() > MAX_TEAM) {
        return Err(Refused::TooLarge);
    }
    let mut squads = squads(&input.squads)?;
    let listed = |id: &Option<String>| -> Option<String> {
        id.as_ref()
            .filter(|id| squads.iter().any(|q| &q.id == *id))
            .cloned()
    };
    let mut led: Vec<String> = Vec::new();
    let mut members = Vec::with_capacity(input.members.len());
    for m in &input.members {
        let mut out = member(m)?;
        out.squad = listed(&m.squad);
        out.lead = match &out.squad {
            Some(q) if m.lead && !led.contains(q) => {
                led.push(q.clone());
                true
            }
            _ => false,
        };
        members.push(out);
    }
    let mut fleet = Vec::with_capacity(input.fleet.len());
    for &i in &input.fleet {
        if usize::from(i) >= members.len() || fleet.contains(&i) {
            return Err(Refused::Fleet);
        }
        fleet.push(i);
    }
    let target = match &input.target {
        None => None,
        Some(t) => Some(Target {
            id: is_entry_id(&t.id)
                .then(|| t.id.clone())
                .ok_or(Refused::TargetId)?,
            status: t.status.map(target_status),
            by: t.by.as_deref().map(name).transpose()?,
            age_s: t.age_s.min(AGE_MAX_S),
        }),
    };
    let my_squad = listed(&input.my_squad);
    // A number below the rows shown, or above the room's count, is wrong: none is better.
    for q in &mut squads {
        let shown = members
            .iter()
            .filter(|m| m.row != Row::Left && m.squad.as_ref() == Some(&q.id))
            .count();
        q.members = q
            .members
            .filter(|n| (shown..=input.count as usize).contains(&(*n as usize)));
    }
    let team = Team {
        link: link(input.link),
        me: input.me.as_deref().map(name).transpose()?,
        count: input.count,
        members,
        fleet,
        target,
        my_squad,
        squads,
    };
    let p = input.pulses;
    Ok(Rebuilt {
        team,
        pulses: Pulses {
            downs: p.downs,
            deads: p.deads,
            helps: p.helps,
        },
    })
}

/// A member name by the relay's label rule (1 to 32 bytes once trimmed, no control
/// character), hidden characters made visible.
fn name(s: &str) -> Result<String, Refused> {
    normalize_label(s)
        .map(|l| shown_name(&l))
        .ok_or(Refused::Name)
}

/// A share of 1: finite and from 0 to 1.
fn ratio(x: Option<f32>) -> Result<Option<f32>, Refused> {
    match x {
        Some(x) if !(x.is_finite() && (0.0..=1.0).contains(&x)) => Err(Refused::Share),
        x => Ok(x),
    }
}

fn text(s: &Option<String>, max: usize) -> Option<String> {
    s.as_deref().and_then(|s| shown_text(s, max))
}

fn member(m: &wasm::Member) -> Result<Member, Refused> {
    let class = match &m.ship_class {
        Some(c) if !is_class(c) => return Err(Refused::Class),
        c => c.clone(),
    };
    Ok(Member {
        name: name(&m.name)?,
        me: m.me,
        host: m.host,
        row: row(m.row),
        life: m.life.map(life),
        life_age_s: m.life_age_s.map(|a| a.min(AGE_MAX_S)),
        stale_s: m.stale_s.map(|a| a.min(AGE_MAX_S)),
        shared: Shared {
            ship: m.shared.ship,
            pilot: m.shared.pilot,
            flight: m.shared.flight,
            location: m.shared.location,
        },
        ship_class: class,
        ship: text(&m.ship, SHIP_MAX),
        hull: ratio(m.hull)?,
        shield: ratio(m.shield)?,
        fuel_h: ratio(m.fuel_h)?,
        fuel_q: ratio(m.fuel_q)?,
        health: ratio(m.health)?,
        oxygen: ratio(m.oxygen)?,
        place: text(&m.place, PLACE_MAX),
        system: text(&m.system, PLACE_MAX),
        armistice: m.armistice,
        help: m.help.as_ref().map(|h| Help {
            age_s: h.age_s.min(AGE_MAX_S),
            left_s: h.left_s.min(HELP_LEFT_MAX_S),
            place: text(&h.place, PLACE_MAX),
            system: text(&h.system, PLACE_MAX),
        }),
        // Set by the caller, against the squads kept.
        squad: None,
        lead: false,
    })
}

/// The squads in the order given: ids checked and unique, names cleaned, a parent kept only
/// when it is another listed squad and does not close a loop (the squad whose parent would
/// close one is top level), the depth worked out here.
fn squads(input: &[wasm::Squad]) -> Result<Vec<Squad>, Refused> {
    let mut ids: Vec<&str> = Vec::with_capacity(input.len());
    for q in input {
        if !is_squad_id(&q.id) || ids.contains(&q.id.as_str()) {
            return Err(Refused::SquadId);
        }
        ids.push(&q.id);
    }
    // The parents accepted so far, always a forest: an edge is taken only when walking up from
    // its parent never reaches the squad itself.
    let mut parent: BTreeMap<&str, &str> = BTreeMap::new();
    for q in input {
        let Some(p) = q.parent.as_deref().filter(|p| ids.contains(p)) else {
            continue;
        };
        let mut up = Some(p);
        let mut closes = false;
        // At most one step a squad: the accepted edges hold no loop.
        for _ in 0..=input.len() {
            match up {
                Some(u) if u == q.id => {
                    closes = true;
                    break;
                }
                Some(u) => up = parent.get(u).copied(),
                None => break,
            }
        }
        if !closes {
            parent.insert(&q.id, p);
        }
    }
    let depth = |id: &str| -> u8 {
        let mut d: u8 = 0;
        let mut up = parent.get(id).copied();
        while let Some(u) = up {
            d = d.saturating_add(1);
            if usize::from(d) > input.len() {
                break;
            }
            up = parent.get(u).copied();
        }
        d
    };
    input
        .iter()
        .map(|q| {
            Ok(Squad {
                id: q.id.clone(),
                name: squad_name(&q.name).ok_or(Refused::SquadName)?,
                kind: squad_type(q.kind),
                parent: parent.get(q.id.as_str()).map(|p| (*p).to_string()),
                depth: depth(&q.id),
                // Checked by the caller, against the rows and the room's count.
                members: q.members,
                lead: q.lead.as_deref().map(name).transpose()?,
            })
        })
        .collect()
}

fn link(l: wasm::TeamLink) -> TeamLink {
    match l {
        wasm::TeamLink::Off => TeamLink::Off,
        wasm::TeamLink::Connecting => TeamLink::Connecting,
        wasm::TeamLink::Live => TeamLink::Live,
        wasm::TeamLink::Lost => TeamLink::Lost,
        wasm::TeamLink::Unsupported => TeamLink::Unsupported,
    }
}

fn row(r: wasm::Row) -> Row {
    match r {
        wasm::Row::Ship => Row::Ship,
        wasm::Row::Foot => Row::Foot,
        wasm::Row::NotShared => Row::NotShared,
        wasm::Row::Waiting => Row::Waiting,
        wasm::Row::Stale => Row::Stale,
        wasm::Row::Left => Row::Left,
    }
}

fn life(l: wasm::Life) -> Life {
    match l {
        wasm::Life::Downed => Life::Downed,
        wasm::Life::Down => Life::Down,
        wasm::Life::Dead => Life::Dead,
    }
}

fn target_status(s: wasm::TargetStatus) -> TargetStatus {
    match s {
        wasm::TargetStatus::Hostile => TargetStatus::Hostile,
        wasm::TargetStatus::Friendly => TargetStatus::Friendly,
        wasm::TargetStatus::Priority => TargetStatus::Priority,
        wasm::TargetStatus::Neutral => TargetStatus::Neutral,
    }
}

fn squad_type(t: wasm::SquadType) -> SquadType {
    match t {
        wasm::SquadType::Command => SquadType::Command,
        wasm::SquadType::Flight => SquadType::Flight,
        wasm::SquadType::Ground => SquadType::Ground,
        wasm::SquadType::Support => SquadType::Support,
        wasm::SquadType::Logistics => SquadType::Logistics,
    }
}
