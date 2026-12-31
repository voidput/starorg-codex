//! Missions from Game.log (experimental, `[experimental] telemetry_missions`): a Rust port of
//! the line parser and the in-memory fold of sc-telemetry's `missions.py` (same owner, MIT;
//! docs/plans/specs/sc-telemetry-port.md, steps M2 and M3).
//!
//! - **Lines** ([`Line`], private): the contract toasts (`Contract Accepted:`,
//!   `Contract Shared:`, `New Objective:`), `CreateMarker` (the contract's debug name without
//!   its trailing `_N`), `CommsNotifications` (giver and mission type), `EndMission`,
//!   `MissionEnded`, `ObjectiveUpserted`, the inventory request result and `Join Match`.
//!   Substring parsing only. The player's name in the comms, end and inventory lines is never
//!   read; neither is the telemetry service's address line nor the shard's node id.
//! - **The mission uuid never leaves this module**: [`MissionsState`] keys its open contracts
//!   by it, every row it hands out carries [`key_of`] (12 hex digits of a SHA-256 of the uuid)
//!   instead. The fold's `Debug` prints counts only.
//! - **Titles** are the game's toast text and can name a player (a bounty target): memory
//!   only, never written to the run history file ([`store`] drops them).
//! - **Bounds**: at most [`ACTIVE_CAP`] open contracts (the oldest accept goes) and
//!   [`OBJECTIVES_CAP`] objectives each; the host prunes at each poll. A game closed without a
//!   leave line ([`game_closed`]: the log quiet, no live frame) is a leave
//!   ([`MissionsState::game_closed`]).
//! - **Fold** ([`MissionsState`], a [`LineHook`]): open contracts, contracts shared by someone
//!   else (a `Contract Shared` toast of the same title up to 120 s before the accept), finished
//!   runs with five results (`withdrawn` refined to `expired` by the second end line), leaving
//!   the Persistent Universe (main menu, disconnect, an Arena Commander match) drops the open
//!   contracts while a shard move keeps them, a new server connection starts new session
//!   counters, a new Game.log clears the open contracts but not the runs. The fold itself
//!   writes nothing: the host drains the runs that ended ([`MissionsState::drain_finished`])
//!   into the run history file ([`store`]), whose Clear watermark the fold honours too
//!   ([`MissionsState::set_cleared`]).
//! - **Time limits**: game data has no contract time limit yet (step M1), so an open contract
//!   has no expiry ([`MissionLimitBasis::None`]) and is dropped only by its end line, a leave, or the
//!   12-hour backstop. [`MissionsState::set_time_limits`] takes limits once they exist.
//! - **Wallet** (step M7, [`wallet`], memory only): wallet changes of live frames
//!   ([`MissionsState::on_balance`]) summed per session, and a rise just after a completed run
//!   credited as its payout. The balance itself is never kept past the next sample, served,
//!   logged or written.
//! - **Server health** (step M8, [`health`]): inventory request results, unexpected
//!   disconnects and the backend hub link, scored as the source does; the `game.debug` terms
//!   are left out until a real frame has carried them.
//! - **Farm** (package B, [`farm`], pure): the contracts you run again and again, the farm
//!   session's earnings and the "contract is back" tracker; `visit_touched` of the session
//!   drives its quiet mode.
//! - **Session summary** (package C, [`summary`], memory only): the session card's counts
//!   (shards, deaths, blueprints, ships lost and disabled, the last place) and a timeline of
//!   the session, from the same lines, the session and signal events ([`LineHook::signal`])
//!   and the wallet changes. The live frame's `game.debug` values ([`health::ServerNet`],
//!   UNVERIFIED) are kept [`NET_FRESH_MS`] and served with the view and the health.
//! - **Read time additions** (step M6, applied by the host to a [`MissionsView`]): the
//!   tracked contract of the latest live frame ([`tracked`]) and details and blueprint
//!   rewards from game data ([`details`]), then the place a contract's words name
//!   ([`places`]).
//!
//! Tests use synthetic lines with fake ids and handles only.

use super::marks::{Mark, Marks};
use super::{EventData, EventKind, LineHook, LogEvent, OwnShipTest, between};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

/// Finished runs kept in memory (oldest dropped first).
pub const RUNS_CAP: usize = 500;
/// Finished runs in [`MissionsView::recent`].
pub const RECENT_CAP: usize = 20;
/// A `Contract Shared` toast this long before the accept of the same title: someone else's
/// contract.
pub const SHARED_WINDOW_MS: i64 = 120_000;
/// An accept with no end line this old is dropped (crash, lost end line).
pub const ACTIVE_MAX_MS: i64 = 12 * 3600 * 1000;
/// Past its time limit by this much with no end line: dropped.
pub const EXPIRED_GRACE_MS: i64 = 300_000;
/// Game.log not written for this long and no live frame: the game is taken as closed (the
/// source's `RUNNING_LOG_AGE_S`, used where the game's process cannot be seen).
pub const CLOSED_LOG_AGE_MS: i64 = 300_000;

/// Is the game gone? `log_written_ms`: Game.log's modification time (`None`: not known, as for
/// the synthetic lines: never closed); `live_frame`: a fresh frame of the game's own stream
/// came (it says the game runs, whatever the log does). Pure.
pub fn game_closed(log_written_ms: Option<i64>, live_frame: bool, now_ms: i64) -> bool {
    !live_frame && log_written_ms.is_some_and(|w| now_ms - w > CLOSED_LOG_AGE_MS)
}

/// The live frame's `game.debug` values are served this long after the last frame that
/// carried them (the game sends that block in a few frames only).
pub const NET_FRESH_MS: i64 = 30_000;

/// Hex digits of a row key.
const KEY_HEX: usize = 12;
/// Longest title, objective, contract, giver or type kept (characters).
const TEXT_MAX: usize = 120;
/// Open contracts held at most: past it the oldest accept goes (a long or crafted log never
/// grows memory without bound).
pub const ACTIVE_CAP: usize = 200;
/// Objectives held per open contract at most (later new ids are not counted).
pub const OBJECTIVES_CAP: usize = 64;

/// How a contract ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MissionResult {
    Complete,
    Fail,
    Abandon,
    /// Taken back by the game (`Deactivate`, `MISSION_STATE_WITHDRAWN`, or an unknown end).
    Withdrawn,
    /// Ran out of time (the second end line says so).
    Expired,
}

/// Opaque row key of a mission: stable for one mission, not reversible to the game's uuid.
pub fn key_of(mission_id: &str) -> String {
    let h = Sha256::digest(mission_id.to_ascii_lowercase().as_bytes());
    h.iter()
        .flat_map(|b| [b >> 4, b & 0xf])
        .take(KEY_HEX)
        .map(|n| char::from_digit(u32::from(n), 16).unwrap_or('0'))
        .collect()
}

/// `Test_Bounty_Easy_12` -> `Test_Bounty_Easy`: the contract's debug name without its
/// trailing instance number. `None` for an empty name.
pub fn contract_name(raw: &str) -> Option<String> {
    if raw.is_empty() {
        return None;
    }
    let cut = raw
        .rsplit_once('_')
        .filter(|(_, n)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        .map_or(raw, |(head, _)| head);
    Some(cut.to_owned())
}

/// The toast text after its kind prefix -> (display title, has a blueprint tag): markup
/// (`<EM4>`) and hidden characters out, a trailing `:` off, `[BP]` / `[BP Word]` tags out.
pub fn clean_title(text: &str) -> (String, bool) {
    let t = strip_markup(&crate::text::visible(text));
    let t = t.trim().trim_end_matches(':').trim();
    let (t, bp) = strip_bp(t);
    (t.trim().to_owned(), bp)
}

/// Removes `<...>` with 1 to 12 characters inside (no `>`). Linear: after each `<` only the
/// next 13 characters are looked at, so a hostile line of `<` costs no more than its length.
fn strip_markup(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        let close = after
            .char_indices()
            .take(13)
            .enumerate()
            .find(|(_, (_, c))| *c == '>')
            .map(|(n, (j, _))| (n, j));
        match close {
            Some((n, j)) if (1..=12).contains(&n) => {
                rest = &after[j + 1..];
            }
            _ => {
                out.push('<');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Removes every `[BP]` / `[BP Word]` tag and the white space after it.
fn strip_bp(s: &str) -> (String, bool) {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    let mut found = false;
    while let Some(i) = rest.find("[BP") {
        let after = &rest[i + 3..];
        let tag_end = if let Some(r) = after.strip_prefix(']') {
            Some(after.len() - r.len())
        } else if let Some(word) = after.strip_prefix(' ') {
            let n = word.bytes().take_while(u8::is_ascii_alphabetic).count();
            (n > 0 && word[n..].starts_with(']')).then_some(1 + n + 1)
        } else {
            None
        };
        out.push_str(&rest[..i]);
        match tag_end {
            Some(e) => {
                found = true;
                rest = after[e..].trim_start();
            }
            None => {
                out.push_str("[BP");
                rest = after;
            }
        }
    }
    out.push_str(rest);
    (out, found)
}

/// `[0-9a-fA-F]{8}-[0-9a-fA-F-]{27}`, the whole string.
fn is_uuid(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 36
        && b[..8].iter().all(u8::is_ascii_hexdigit)
        && b[8] == b'-'
        && b[9..].iter().all(|c| c.is_ascii_hexdigit() || *c == b'-')
}

/// The leading `\w+` of `s`.
fn word(s: &str) -> &str {
    let n = s
        .bytes()
        .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
        .count();
    &s[..n]
}

/// At most [`TEXT_MAX`] characters, hidden ones out.
fn cap(s: &str) -> String {
    let mut s = crate::text::visible(s);
    if let Some((i, _)) = s.char_indices().nth(TEXT_MAX) {
        s.truncate(i);
    }
    s
}

/// One mission line, as parsed. Private: the mission uuid (`mid`, lower case) stays in this
/// module.
#[derive(Debug, Clone, PartialEq)]
enum Line {
    Accept {
        mid: String,
        title: String,
        blueprint: bool,
    },
    Shared {
        title: String,
    },
    /// `New Objective:` with the objective's id (empty when the line names none).
    Objective {
        mid: String,
        objective: String,
        title: String,
    },
    /// `Objective Withdrawn:`: the game took that step back.
    ObjectiveGone {
        mid: String,
        objective: String,
    },
    Marker {
        mid: String,
        contract: Option<String>,
    },
    Comms {
        mid: String,
        org: Option<String>,
        giver: Option<String>,
        kind: Option<String>,
    },
    /// `EndMission` (`ended: false`) or `MissionEnded` (`ended: true`).
    End {
        mid: String,
        result: MissionResult,
        ended: bool,
    },
    Upsert {
        mid: String,
        objective: String,
        state: String,
    },
    Inventory {
        ok: bool,
    },
    JoinMatch,
    /// `Received Blueprint: <name>` (the name, at most [`summary::NAME_MAX`]).
    Blueprint {
        name: String,
    },
    /// `<RequestLocationInventory> ... Location[<place>]` (1 to 60 characters).
    Place {
        place: String,
    },
}

const TOAST: &str = "<SHUDEvent_OnNotification> Added notification \"";
const MARKER: &str =
    "<CLocalMissionPhaseMarker::CreateMarker> Creating objective marker: missionId [";
const COMMS: &str = "<CommsNotifications> SendCommsNotification ";
const END: &str = "<EndMission> Ending mission for player. MissionId[";
const ENDED: &str = "<MissionEnded> ";
const UPSERT: &str = "<ObjectiveUpserted> ";
const INVENTORY: &str = "<Player Inventory Request Complete> ";
const MATCH: &str = "<Join Match> ";
const PLACE: &str = "<RequestLocationInventory> ";

/// A `<Join Match> ... type[<n>]` line (an Arena Commander match; sc-telemetry `missions.py`
/// `match`), read by the long-term totals ([`super::usage`]) whatever the Missions switch. Pure.
pub(crate) fn is_join_match(body: &str) -> bool {
    body.contains(MATCH) && matches!(parse(body), Some(Line::JoinMatch))
}

/// One Game.log line body (time stamp cut off) -> the mission line it is, if any. Pure.
fn parse(body: &str) -> Option<Line> {
    if let Some(i) = body.find(TOAST) {
        let rest = &body[i + TOAST.len()..];
        return toast(rest).or_else(|| toast_open(rest));
    }
    if let Some(i) = body.find(MARKER) {
        let rest = &body[i + MARKER.len()..];
        let (mid, rest) = rest.split_once(']')?;
        let rest = rest.strip_prefix(", generator name [")?;
        let (_, rest) = rest.split_once(']')?;
        let contract = rest.strip_prefix(", contract [")?.split_once(']')?.0;
        return is_uuid(mid).then(|| Line::Marker {
            mid: mid.to_ascii_lowercase(),
            contract: contract_name(contract).map(|c| cap(&c)),
        });
    }
    if let Some(i) = body.find(COMMS) {
        let rest = &body[i + COMMS.len()..];
        let rest = rest.strip_prefix('+').unwrap_or(rest);
        let (tags, after) = rest.split_once(' ')?;
        let tags = tags.trim_start_matches('+');
        if tags.is_empty() {
            return None;
        }
        let mid = between(after, "Mission: [", "]").filter(|m| is_uuid(m))?;
        let (mut org, mut giver, mut kind) = (None, None, None);
        for tag in tags.split(',') {
            let p: Vec<&str> = tag.split('.').collect();
            if tag.starts_with("Missions.Organization.") && p.len() >= 3 {
                org = org.or_else(|| Some(cap(p[2])));
                if p.len() >= 4 {
                    giver = Some(cap(p[3]));
                }
            } else if tag.starts_with("Missions.MissionType.") && p.len() >= 3 {
                kind = Some(cap(&p[2..].join(" ")));
            }
        }
        return Some(Line::Comms {
            mid: mid.to_ascii_lowercase(),
            org,
            giver,
            kind,
        });
    }
    if let Some(i) = body.find(END) {
        let (mid, rest) = body[i + END.len()..].split_once(']')?;
        let ct = word(between(rest, "CompletionType[", "]")?);
        if !is_uuid(mid) || ct.is_empty() {
            return None;
        }
        let result = match ct.to_ascii_lowercase().as_str() {
            "complete" => MissionResult::Complete,
            "fail" => MissionResult::Fail,
            "abandon" => MissionResult::Abandon,
            _ => MissionResult::Withdrawn,
        };
        return Some(Line::End {
            mid: mid.to_ascii_lowercase(),
            result,
            ended: false,
        });
    }
    if let Some(i) = body.find(ENDED) {
        let rest = &body[i + ENDED.len()..];
        return occurrences(rest, "mission_id ").find_map(|r| {
            let mid = r.get(..36).filter(|m| is_uuid(m))?;
            let st = word(r[36..].strip_prefix(" - mission_state MISSION_STATE_")?);
            if st.is_empty() {
                return None;
            }
            let result = match st {
                "COMPLETED" => MissionResult::Complete,
                "FAILED" => MissionResult::Fail,
                "EXPIRED" => MissionResult::Expired,
                _ => MissionResult::Withdrawn,
            };
            Some(Line::End {
                mid: mid.to_ascii_lowercase(),
                result,
                ended: true,
            })
        });
    }
    if let Some(i) = body.find(UPSERT) {
        let rest = &body[i + UPSERT.len()..];
        return occurrences(rest, "mission_id ").find_map(|r| {
            let mid = r.get(..36).filter(|m| is_uuid(m))?;
            let r = r[36..].strip_prefix(" - objective_id ")?;
            let n = r.find(char::is_whitespace)?;
            let (objective, r) = (&r[..n], &r[n..]);
            let st = word(r.strip_prefix(" - state MISSION_OBJECTIVE_STATE_")?);
            (!objective.is_empty() && !st.is_empty()).then(|| Line::Upsert {
                mid: mid.to_ascii_lowercase(),
                objective: cap(objective),
                state: st.to_owned(),
            })
        });
    }
    if let Some(i) = body.find(INVENTORY) {
        let rest = &body[i + INVENTORY.len()..];
        return occurrences(rest, "Type[").find_map(|r| {
            let ty = word(r);
            let res = word(r[ty.len()..].strip_prefix("] Result[")?);
            let ok = !ty.is_empty()
                && !res.is_empty()
                && r[ty.len() + "] Result[".len() + res.len()..].starts_with(']');
            ok.then(|| Line::Inventory {
                ok: res == "Succeed",
            })
        });
    }
    if let Some(i) = body.find(MATCH) {
        let rest = &body[i + MATCH.len()..];
        return occurrences(rest, "type[").find_map(|r| {
            let r = r.strip_prefix('-').unwrap_or(r);
            let n = r.bytes().take_while(u8::is_ascii_digit).count();
            (n > 0 && r[n..].starts_with(']')).then_some(Line::JoinMatch)
        });
    }
    // sc-telemetry `place`: `Location[` then 1 to 60 characters up to `]`.
    if let Some(i) = body.find(PLACE) {
        let rest = &body[i + PLACE.len()..];
        return occurrences(rest, "Location[").find_map(|r| {
            let end = r.find(']')?;
            let place = &r[..end];
            (!place.is_empty() && place.chars().count() <= summary::NAME_MAX).then(|| Line::Place {
                place: place.to_owned(),
            })
        });
    }
    None
}

/// The text after each occurrence of `pat` in `s`, in order.
fn occurrences<'a>(s: &'a str, pat: &'a str) -> impl Iterator<Item = &'a str> + 'a {
    s.match_indices(pat).map(move |(i, _)| &s[i + pat.len()..])
}

/// A blueprint name of at most [`summary::NAME_MAX`] characters, folded as a title.
fn blueprint_name(text: &str) -> Option<Line> {
    let (name, _) = clean_title(text);
    let name: String = name.chars().take(summary::NAME_MAX).collect();
    (!name.is_empty()).then_some(Line::Blueprint { name })
}

/// A blueprint toast broken over several log lines (after the toast tag): a text patch that
/// puts notes under an item's name makes the first line end at the name, with no quote after
/// it. Only blueprint toasts are read this way (sc-telemetry `missions.py` `toast_open`); the
/// lines after it carry no toast tag.
fn toast_open(rest: &str) -> Option<Line> {
    let name = rest.strip_prefix("Received Blueprint:")?;
    (!name.contains('"'))
        .then(|| blueprint_name(name))
        .flatten()
}

/// `TEXT" [N] to queue. New queue size: N, MissionId: [MID], ObjectiveId: [OID]` (after the
/// toast tag) -> the contract line it is, if any.
fn toast(rest: &str) -> Option<Line> {
    const QUEUE: &str = "] to queue. New queue size: ";
    let (text, mid, oid) = rest.match_indices("\" [").find_map(|(i, _)| {
        let after = &rest[i + 3..];
        let n = after.bytes().take_while(u8::is_ascii_digit).count();
        let tail = after[n..].strip_prefix(QUEUE).filter(|_| n > 0)?;
        let m = tail.bytes().take_while(u8::is_ascii_digit).count();
        let tail = tail[m..].strip_prefix(", MissionId: [").filter(|_| m > 0)?;
        let (mid, tail) = tail.split_once(']')?;
        let (oid, _) = tail.strip_prefix(", ObjectiveId: [")?.split_once(']')?;
        Some((&rest[..i], mid, oid))
    })?;
    let mid = (is_uuid(mid) && mid.bytes().any(|b| b != b'0' && b != b'-'))
        .then(|| mid.to_ascii_lowercase());
    // A blueprint reward (no mission id in the line): its name, folded as a title.
    if let Some(t) = text.strip_prefix("Received Blueprint:") {
        return blueprint_name(t);
    }
    if text.starts_with("Objective Withdrawn:") {
        return mid
            .filter(|_| !oid.is_empty())
            .map(|mid| Line::ObjectiveGone {
                mid,
                objective: cap(oid),
            });
    }
    for (prefix, which) in [
        ("Contract Accepted:", 0),
        ("Contract Shared:", 1),
        ("New Objective:", 2),
    ] {
        let Some(t) = text.strip_prefix(prefix) else {
            continue;
        };
        let (title, blueprint) = clean_title(t);
        if title.is_empty() {
            return None;
        }
        let title = cap(&title);
        return match which {
            0 => mid.map(|mid| Line::Accept {
                mid,
                title,
                blueprint,
            }),
            1 => Some(Line::Shared { title }),
            _ => mid.map(|mid| Line::Objective {
                mid,
                objective: cap(oid),
                title,
            }),
        };
    }
    None
}

// ---- the fold -------------------------------------------------------------------------------

/// Where the player is, as far as missions care.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MissionPlace {
    /// Main menu, loading, or not known yet.
    #[default]
    Menu,
    /// On a Persistent Universe shard.
    Pu,
    /// In an Arena Commander or Star Marine match (not a PU shard: no contracts there).
    Arena,
}

/// Where an open contract's expiry comes from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MissionLimitBasis {
    /// The contract's time limit in game data.
    Gamedata,
    /// The game's own end time for the tracked contract (a live frame, [`tracked`]).
    Game,
    /// No time limit known (game data has none yet): no expiry is shown.
    #[default]
    None,
}

/// Counters of the current session (one server connection, or the menu before it).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct MissionCounts {
    pub accepted: u32,
    pub complete: u32,
    pub fail: u32,
    pub abandon: u32,
    pub withdrawn: u32,
    pub expired: u32,
    /// Connections lost (not your own quit or exit to menu).
    pub dropped: u32,
    /// Inventory requests the server answered, and the ones that failed.
    pub inventory_ok: u32,
    pub inventory_failed: u32,
}

impl MissionCounts {
    fn result(&mut self, r: MissionResult) -> &mut u32 {
        match r {
            MissionResult::Complete => &mut self.complete,
            MissionResult::Fail => &mut self.fail,
            MissionResult::Abandon => &mut self.abandon,
            MissionResult::Withdrawn => &mut self.withdrawn,
            MissionResult::Expired => &mut self.expired,
        }
    }
}

/// How far a step of an open contract is, as far as Game.log says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StepState {
    /// Named, and no state logged for it: it can be to do, or done without a word.
    Named,
    /// In progress.
    Now,
    Done,
    Failed,
    /// The game took it back.
    Withdrawn,
}

/// The kind of a step, only where the game's own objective id says it (`pickup_`, `dropoff_`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StepKind {
    Pickup,
    Dropoff,
}

/// One step of an open contract, in the order Game.log brought them. The game says neither how
/// many are still to come nor their order; its objective id stays in this module.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MissionStep {
    /// The text of its `New Objective` toast; many steps never get one.
    pub text: Option<String>,
    pub kind: Option<StepKind>,
    pub state: StepState,
}

/// An open contract as the view shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ActiveMission {
    /// [`key_of`] the mission (never the game's id).
    pub key: String,
    /// The toast's title, else the contract's debug name, else `Contract`.
    pub title: String,
    /// The contract's debug name (`CreateMarker`), without its instance number.
    pub contract: Option<String>,
    /// `Bounty`, `Delivery`... from the comms line.
    pub mission_type: Option<String>,
    /// Who gave it (the comms line's organisation tag).
    pub giver: Option<String>,
    /// Log time of the accept (or of the first line seen for it), Unix ms.
    pub accepted_ms: Option<i64>,
    /// Someone else's contract you joined (`Contract Shared` just before).
    pub shared: bool,
    /// The title carried a `[BP]` tag (a blueprint reward is possible).
    pub blueprint: bool,
    /// The latest `New Objective` toast.
    pub objective: Option<String>,
    pub objectives_done: Option<u32>,
    pub objectives_total: Option<u32>,
    /// The steps Game.log named, at most [`OBJECTIVES_CAP`]; left out when there is none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<MissionStep>,
    /// Accept time + the contract's time limit, Unix ms; `None` without a known limit.
    pub expires_ms: Option<i64>,
    pub expires_basis: MissionLimitBasis,
    /// The contract the game tracks ([`tracked`]): `false` with no frame or another one
    /// tracked, `None` (`null`) when the game tracks one but says too little to match.
    pub tracked: Option<bool>,
    /// From game data ([`details`]); `None` without game data or none for this contract.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<details::ContractDetails>,
    /// The blueprints it can award and which you own ([`details`]); `None` when it awards
    /// none or game data is not read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rewards: Option<details::ContractRewards>,
    /// The star map place its words name, else its one system ([`places`]); `None` when
    /// neither is sure. Read time only: never kept, written, or sent to a paired device.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub map: Option<places::ContractMap>,
}

/// A finished contract (also a row of the run history file, [`store`]): no mission id,
/// handle, giver, place or amount.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MissionRun {
    pub key: String,
    #[serde(default)]
    pub contract: Option<String>,
    /// In memory: the toast's title as the game wrote it (it can name a player, such as the
    /// target of a bounty). Never written to the run history file ([`store`] drops it); a
    /// history row's title is filled from game data when it is read
    /// ([`details::MissionsIndex::title_for`]).
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub mission_type: Option<String>,
    #[serde(default)]
    pub accepted_ms: Option<i64>,
    #[serde(default)]
    pub ended_ms: Option<i64>,
    /// Seconds from accept to end, when both are known.
    #[serde(default)]
    pub dur_s: Option<f64>,
    pub result: MissionResult,
    /// Someone else's contract: no cooldown of yours comes from it.
    #[serde(default)]
    pub shared: bool,
}

/// The current session.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct MissionSession {
    /// When it started (server connection, or the game's start for the menu), Unix ms.
    pub start_ms: Option<i64>,
    /// When the game was started (`Log started`), Unix ms.
    pub game_start_ms: Option<i64>,
    pub counts: MissionCounts,
    /// Contracts accepted or ended on this visit (package B's quiet mode, OXE
    /// `missions_this_visit`): reset with the session when a server is joined from outside the
    /// Persistent Universe; a shard move keeps it.
    pub visit_touched: u32,
}

/// What the missions fold holds now. No mission id, handle, address or wallet balance; the
/// only amounts are the session's wallet changes and payouts ([`wallet`]).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MissionsView {
    /// Bumped by every change.
    pub version: u64,
    pub place: MissionPlace,
    pub session: MissionSession,
    /// Open contracts, newest accept first.
    pub active: Vec<ActiveMission>,
    /// Finished runs, newest first, at most [`RECENT_CAP`].
    pub recent: Vec<MissionRun>,
    /// Finished runs held in memory (at most [`RUNS_CAP`]).
    pub runs_held: u32,
    /// The tracked contract of the latest live frame ([`tracked::overlay`]).
    pub tracked_contract: tracked::TrackedContract,
    /// The rows were joined with the streamed channel's game data ([`details`]).
    pub game_data: bool,
    /// Wallet changes of this session and payouts (step M7, memory only; never the balance).
    pub wallet: wallet::MissionWallet,
    /// How the server looks from what Game.log says (step M8, [`health`]), with the live
    /// frame's debug terms when there are any.
    pub health: health::ServerHealth,
    /// The session card (package C, [`summary`]).
    pub summary: summary::SessionSummary,
    /// The live frame's `game.debug` values (UNVERIFIED); `None` when none came in the last
    /// [`NET_FRESH_MS`] or none of the three is there.
    pub net: Option<health::ServerNet>,
    /// The run history file's revision (set by the host; the panels read the file again when
    /// it moves).
    pub history_rev: u64,
    /// `logbackups/` files still to read into the run history ([`backfill`], set by the host).
    pub backfill_pending: u32,
}

#[derive(Clone, Default)]
struct Open {
    key: String,
    title: Option<String>,
    kind: Option<String>,
    giver: Option<String>,
    contract: Option<String>,
    accepted: Option<i64>,
    shared: bool,
    blueprint: bool,
    objective: Option<String>,
    /// Objective id -> state (the ids stay here).
    objectives: BTreeMap<String, String>,
    /// The same objectives and those only a toast named, by id in log order.
    steps: Vec<(String, MissionStep)>,
}

impl Open {
    /// The step of an objective id, made when new; `None` for a phase, no id, or past the cap.
    fn step(&mut self, id: &str) -> Option<&mut MissionStep> {
        if id.is_empty() || id.starts_with("phase_") {
            return None;
        }
        let at = match self.steps.iter().position(|(o, _)| o == id) {
            Some(i) => i,
            None if self.steps.len() >= OBJECTIVES_CAP => return None,
            None => {
                let kind = if id.starts_with("pickup_") {
                    Some(StepKind::Pickup)
                } else if id.starts_with("dropoff_") {
                    Some(StepKind::Dropoff)
                } else {
                    None
                };
                let step = MissionStep {
                    text: None,
                    kind,
                    state: StepState::Named,
                };
                self.steps.push((id.to_owned(), step));
                self.steps.len() - 1
            }
        };
        self.steps.get_mut(at).map(|(_, s)| s)
    }
}

/// The missions fold over one app run's Game.log reader. Memory only. Its `Debug` prints
/// counts only: never a mission uuid (the open contracts' map keys) or a title.
#[derive(Default)]
pub struct MissionsState {
    /// Open contracts by mission uuid (the uuid stays in this module).
    active: HashMap<String, Open>,
    /// Finished runs, in end order.
    runs: Vec<MissionRun>,
    /// Runs that ended or changed since the last [`Self::drain_finished`] (for the history
    /// file), oldest first, at most [`RUNS_CAP`].
    finished: Vec<MissionRun>,
    /// The run history's Clear watermark (wall time, Unix ms): a run that ended at or before
    /// it is not kept.
    cleared_ms: Option<i64>,
    /// The last `Contract Shared` toast: (log time, title).
    shared: Option<(Option<i64>, String)>,
    place: MissionPlace,
    session: MissionSession,
    /// Time limit per contract debug name, minutes (game data; empty until step M1).
    limits: HashMap<String, f64>,
    /// Wallet changes of this session (step M7; the balance stays in it).
    wallet: wallet::Wallet,
    /// Payouts credited to runs (memory only).
    payouts: wallet::Payouts,
    /// Server health inputs (step M8).
    health: health::Health,
    /// The session card's state (package C).
    summary: summary::Summary,
    /// Kept across a Clear; reset with the log.
    marks: Marks,
    /// The newest log time read (the play time's end when the game is closed).
    last_t: Option<i64>,
    /// [`Self::game_closed`] ran and no line came since.
    closed: bool,
    /// The log time this session left the PU or a match (menu, disconnect): the play time's
    /// end while at the menu. Cleared by a new session.
    left_ms: Option<i64>,
    /// The last live frame's `game.debug` values and when they came (wall ms).
    net: Option<(health::ServerNet, i64)>,
    version: u64,
}

impl std::fmt::Debug for MissionsState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MissionsState")
            .field("active", &self.active.len())
            .field("runs", &self.runs.len())
            .field("finished", &self.finished.len())
            .field("cleared_ms", &self.cleared_ms)
            .field("place", &self.place)
            .field("limits", &self.limits.len())
            .field("version", &self.version)
            .finish_non_exhaustive()
    }
}

impl MissionsState {
    pub fn version(&self) -> u64 {
        self.version
    }

    /// Time limits per contract debug name, in minutes (game data's `timeToComplete`). Empty
    /// until the game data model has them: no open contract shows an expiry then.
    pub fn set_time_limits(&mut self, limits: HashMap<String, f64>) {
        self.limits = limits
            .into_iter()
            .filter(|(_, m)| m.is_finite() && *m > 0.0)
            .collect();
        self.version += 1;
    }

    /// Runs that ended (or were refined, `withdrawn` -> `expired`) since the last call,
    /// oldest first: the host adds them to the run history file.
    pub fn drain_finished(&mut self) -> Vec<MissionRun> {
        std::mem::take(&mut self.finished)
    }

    /// The run history was cleared at `cleared_ms` (wall time, Unix ms), or was cleared then
    /// before this fold started: runs that ended at or before it go and do not come back
    /// (the log read again from its start). A later watermark only moves it forward.
    pub fn set_cleared(&mut self, cleared_ms: i64) {
        let c = self.cleared_ms.map_or(cleared_ms, |o| o.max(cleared_ms));
        self.cleared_ms = Some(c);
        let keep = |r: &MissionRun| r.ended_ms.is_some_and(|e| e > c);
        self.runs.retain(keep);
        self.finished.retain(keep);
        self.payouts.retain_runs(&self.runs);
        self.version += 1;
    }

    /// Every payout measured this app run, by run key (memory only; the farm's typical
    /// payout and earnings, [`farm`]).
    pub fn payouts(&self) -> BTreeMap<String, i64> {
        self.payouts.all()
    }

    /// The run history's Clear watermark, if any.
    pub fn cleared_ms(&self) -> Option<i64> {
        self.cleared_ms
    }

    /// One Game.log line body (time stamp cut off) and its log time. True when it changed
    /// something.
    pub fn line(&mut self, body: &str, t: Option<i64>) -> bool {
        self.saw(t);
        let Some(l) = parse(body) else {
            return false;
        };
        let changed = self.apply(l, t);
        if changed {
            self.version += 1;
        }
        changed
    }

    /// A wallet sample of a live frame ([`wallet::balance_of`]) at `now_ms` (wall clock): the
    /// change goes into the session's sums, a rise just after a completed run of yours is its
    /// payout. Returns the payout credited, if any. The balance is kept only as the baseline
    /// of the next sample.
    pub fn on_balance(&mut self, balance: i64, now_ms: i64) -> Option<i64> {
        self.payouts.expire(now_ms);
        let delta = self.wallet.sample(balance, now_ms)?;
        self.version += 1;
        if delta < 0 {
            self.summary.wallet(now_ms, delta, None);
            return None;
        }
        let unpaid: Vec<usize> = (0..self.runs.len())
            .filter(|i| self.payouts.of(&self.runs[*i].key).is_none())
            .collect();
        let paid = self.payouts.rise(&self.runs, now_ms, delta);
        // The run it was credited to (the one that has a payout now).
        let title = paid.and_then(|_| {
            unpaid
                .into_iter()
                .map(|i| &self.runs[i])
                .find(|r| self.payouts.of(&r.key).is_some())
                .map(|r| r.title.clone().unwrap_or_else(|| "contract".into()))
        });
        self.summary.wallet(now_ms, delta, title.as_deref());
        paid
    }

    /// The `game.debug` block of a live frame at `now_ms` (wall clock); a frame without one
    /// changes nothing (the game sends it in a few frames only).
    pub fn on_net(&mut self, net: health::ServerNet, now_ms: i64) {
        let had = self.net.map(|(n, _)| n);
        self.net = Some((net, now_ms));
        if had != Some(net) {
            self.version += 1;
        }
    }

    /// The debug values served at `now_ms`: fresh and at least one there.
    fn net_at(&self, now_ms: Option<i64>) -> Option<health::ServerNet> {
        let (n, at) = self.net?;
        let now = now_ms?;
        (now - at <= NET_FRESH_MS && n.any()).then_some(n)
    }

    fn saw(&mut self, t: Option<i64>) {
        self.closed = false;
        if t.is_some() && t > self.last_t {
            self.last_t = t;
        }
    }

    /// The events of one signal line (respawns, vehicles destroyed, refinery notices): the
    /// summary's deaths, ships and refinery entries.
    pub fn signal_events(&mut self, events: &[LogEvent]) -> bool {
        let mut changed = false;
        for e in events {
            match &e.data {
                Some(EventData::Respawned { died: true }) => {
                    self.summary.death(e.t_ms);
                    changed = true;
                }
                Some(EventData::VehicleDestroyed {
                    class,
                    own: true,
                    soft,
                }) => {
                    self.summary.ship(e.t_ms, class, *soft);
                    changed = true;
                }
                Some(EventData::RefineryDone { count, station }) => {
                    self.summary.refinery(e.t_ms, *count, station);
                    changed = true;
                }
                _ => {}
            }
        }
        if changed {
            self.version += 1;
        }
        changed
    }

    /// The events of one session line.
    pub fn session_events(&mut self, events: &[LogEvent]) -> bool {
        let mut changed = false;
        for e in events {
            self.saw(e.t_ms);
            changed |= self.session_event(e.kind, e.t_ms, &e.detail, e.data.as_ref());
        }
        if changed {
            self.version += 1;
        }
        changed
    }

    /// A new Game.log (rotation, truncation, file gone): nothing is open, no place, the
    /// session counters start over. Finished runs stay.
    pub fn reset(&mut self) {
        self.active.clear();
        self.shared = None;
        self.place = MissionPlace::Menu;
        self.left_ms = None;
        self.session = MissionSession::default();
        self.summary.new_session();
        self.wallet.reset();
        self.health.new_launch();
        self.marks.reset();
        self.version += 1;
    }

    /// Drop open contracts past their time limit + [`EXPIRED_GRACE_MS`], or older than
    /// [`ACTIVE_MAX_MS`] (a lost end line). `now_ms`: wall clock. True when one went.
    pub fn prune(&mut self, now_ms: i64) -> bool {
        let before = self.active.len();
        let limits = &self.limits;
        self.active.retain(|_, m| {
            let Some(acc) = m.accepted else {
                return true;
            };
            let stale = now_ms - acc > ACTIVE_MAX_MS
                || expires(limits, m).is_some_and(|e| now_ms > e + EXPIRED_GRACE_MS);
            !stale
        });
        let gone = self.active.len() != before;
        if gone {
            self.version += 1;
        }
        gone
    }

    pub fn view(&self) -> MissionsView {
        self.view_at(None)
    }

    /// Only the server health at `now_ms` (wall clock): what the bridge's `/api/missions`
    /// serves (with the debug terms when fresh ones came; no new field).
    pub fn health(&self, now_ms: i64) -> health::ServerHealth {
        self.health.view(
            now_ms,
            self.place == MissionPlace::Pu,
            self.net_at(Some(now_ms)).as_ref(),
        )
    }

    /// [`Self::view`], with the wallet series drawn on to `now_ms` (wall clock) while samples
    /// come.
    pub fn view_at(&self, now_ms: Option<i64>) -> MissionsView {
        let mut open: Vec<&Open> = self.active.values().collect();
        open.sort_by(|a, b| {
            b.accepted
                .unwrap_or(0)
                .cmp(&a.accepted.unwrap_or(0))
                .then_with(|| a.key.cmp(&b.key))
        });
        let active = open
            .into_iter()
            .map(|m| {
                let exp = expires(&self.limits, m);
                let done = m.objectives.values().filter(|s| *s == "COMPLETED").count();
                let total = m.objectives.len();
                ActiveMission {
                    key: m.key.clone(),
                    title: m
                        .title
                        .clone()
                        .or_else(|| m.contract.clone())
                        .unwrap_or_else(|| "Contract".into()),
                    contract: m.contract.clone(),
                    mission_type: m.kind.clone(),
                    giver: m.giver.clone(),
                    accepted_ms: m.accepted,
                    shared: m.shared,
                    blueprint: m.blueprint,
                    objective: m.objective.clone(),
                    objectives_done: (total > 0).then_some(done as u32),
                    objectives_total: (total > 0).then_some(total as u32),
                    steps: m.steps.iter().map(|(_, s)| s.clone()).collect(),
                    expires_ms: exp,
                    expires_basis: if exp.is_some() {
                        MissionLimitBasis::Gamedata
                    } else {
                        MissionLimitBasis::None
                    },
                    tracked: Some(false),
                    details: None,
                    rewards: None,
                    map: None,
                }
            })
            .collect();
        let recent: Vec<MissionRun> = self
            .runs
            .iter()
            .rev()
            .filter(|r| r.ended_ms.is_some())
            .take(RECENT_CAP)
            .cloned()
            .collect();
        let net = self.net_at(now_ms);
        let health = self.health.view(
            now_ms.or_else(|| self.health.last_t()).unwrap_or(0),
            self.place == MissionPlace::Pu,
            net.as_ref(),
        );
        let mut wallet = self.wallet.view(self.session.start_ms, now_ms);
        wallet.mission_income = self.payouts.since(&self.runs, self.session.start_ms);
        wallet.payouts = recent
            .iter()
            .filter_map(|r| Some((r.key.clone(), self.payouts.of(&r.key)?)))
            .collect();
        // To now while the game runs; to the log's last line once it is closed (or without a
        // clock).
        // At the menu after a leave, to the leave.
        let end = if self.closed {
            self.last_t
        } else if self.place == MissionPlace::Menu && self.left_ms.is_some() {
            self.left_ms
        } else {
            now_ms.or(self.last_t)
        };
        let play_s = match (self.session.start_ms, end) {
            (Some(s), Some(e)) => Some(((e - s).max(0) as f64 / 100.0).round() / 10.0),
            _ => None,
        };
        let summary = self
            .summary
            .view(play_s, wallet.net, self.session.counts.dropped);
        MissionsView {
            version: self.version,
            place: self.place,
            session: self.session,
            active,
            recent,
            runs_held: self.runs.len() as u32,
            tracked_contract: tracked::TrackedContract::default(),
            game_data: false,
            wallet,
            health,
            summary,
            net,
            history_rev: 0,
            backfill_pending: 0,
        }
    }

    fn open(&mut self, mid: &str, t: Option<i64>) -> &mut Open {
        if !self.active.contains_key(mid) && self.active.len() >= ACTIVE_CAP {
            // Full: the oldest accept goes (one with no log time counts as the oldest).
            let oldest = self
                .active
                .iter()
                .min_by(|a, b| {
                    let at = |m: &Open| m.accepted.unwrap_or(i64::MIN);
                    at(a.1).cmp(&at(b.1)).then_with(|| a.1.key.cmp(&b.1.key))
                })
                .map(|(k, _)| k.clone());
            if let Some(k) = oldest {
                self.active.remove(&k);
            }
        }
        self.active.entry(mid.to_owned()).or_insert_with(|| Open {
            key: key_of(mid),
            accepted: t,
            ..Open::default()
        })
    }

    /// The game was closed (or crashed) without a leave line: the log went quiet and no live
    /// frame comes. As a leave: open contracts are dropped without a run, the place is the
    /// menu, so the server health reads `unknown` (unless a drop is in its window). True when
    /// something changed.
    pub fn game_closed(&mut self) -> bool {
        let changed = self.leave(None);
        self.closed = true;
        if changed {
            self.version += 1;
        }
        changed
    }

    /// Open contracts held now.
    pub fn active_len(&self) -> usize {
        self.active.len()
    }

    /// On a Persistent Universe server or in a match, or holding an open contract: what
    /// [`Self::game_closed`] would undo.
    pub fn in_game(&self) -> bool {
        self.place != MissionPlace::Menu || !self.active.is_empty()
    }

    /// A new session: one connection to a server, or the menu before the first one.
    fn new_session(&mut self, t: Option<i64>) {
        self.session = MissionSession {
            start_ms: t,
            game_start_ms: self.session.game_start_ms,
            counts: MissionCounts::default(),
            visit_touched: 0,
        };
        self.left_ms = None;
        self.summary.new_session();
        self.wallet.new_session();
    }

    /// Back at the menu, disconnected, or off to a match: open contracts are dropped without
    /// a run (no result, no cooldown). If the game still has one after a rejoin, it logs the
    /// markers again and the row comes back.
    /// `t`: the leave's log time (the play time ends there; none: the last line read).
    fn leave(&mut self, t: Option<i64>) -> bool {
        let changed = self.place != MissionPlace::Menu || !self.active.is_empty();
        if self.place != MissionPlace::Menu {
            self.left_ms = t.or(self.last_t);
        }
        self.place = MissionPlace::Menu;
        self.active.clear();
        self.summary.left();
        changed
    }

    fn enter_arena(&mut self, t: Option<i64>) {
        self.leave(t);
        self.new_session(t);
        self.place = MissionPlace::Arena;
        self.summary.arena(t);
    }

    fn session_event(
        &mut self,
        kind: EventKind,
        t: Option<i64>,
        detail: &str,
        data: Option<&EventData>,
    ) -> bool {
        // The shard id of a join or shard change (`<id> (<region>)`).
        let shard = || detail.split(" (").next().unwrap_or(detail);
        match kind {
            EventKind::LogStarted => {
                self.reset();
                self.session.game_start_ms = t;
                self.new_session(t);
                true
            }
            EventKind::SessionJoin => {
                let moved = self.place == MissionPlace::Pu;
                if !moved {
                    // Connecting to a server is a new session; a shard move inside the PU is not.
                    self.new_session(t);
                }
                self.place = MissionPlace::Pu;
                self.summary.joined(shard(), t, moved);
                true
            }
            EventKind::SessionShardChange => match self.place {
                // A match server's shard is not the PU.
                MissionPlace::Arena => false,
                // A shard move inside the PU keeps everything but the last place.
                MissionPlace::Pu => {
                    self.summary.joined(shard(), t, true);
                    true
                }
                MissionPlace::Menu => {
                    self.new_session(t);
                    self.place = MissionPlace::Pu;
                    self.summary.joined(shard(), t, false);
                    true
                }
            },
            EventKind::SessionSystem
                if detail.starts_with("EA_") || matches!(data, Some(EventData::Arena { .. })) =>
            {
                if self.place != MissionPlace::Arena {
                    self.enter_arena(t);
                }
                if let Some(EventData::Arena { mode, map }) = data {
                    self.summary.arena_mode(t, mode, map.as_deref());
                }
                true
            }
            EventKind::SessionSystem if detail == "Main menu" => self.leave(t),
            EventKind::SessionLeave | EventKind::SessionDisconnect => self.leave(t),
            EventKind::SessionDropped => {
                self.session.counts.dropped += 1;
                self.health.dropped(t);
                self.leave(t);
                self.summary.dropped(t, detail);
                true
            }
            EventKind::SessionHubDown => {
                self.health.hub(true);
                true
            }
            EventKind::SessionHubUp => {
                self.health.hub(false);
                true
            }
            _ => false,
        }
    }

    fn apply(&mut self, l: Line, t: Option<i64>) -> bool {
        match l {
            Line::Inventory { ok } => {
                self.health.inventory(t, ok);
                let c = &mut self.session.counts;
                if ok {
                    c.inventory_ok += 1;
                } else {
                    c.inventory_failed += 1;
                }
            }
            Line::JoinMatch => self.enter_arena(t),
            Line::Blueprint { name } => {
                let new = self.summary.blueprint(t, &name);
                if new {
                    self.marks.hit(Mark::BlueprintReceived, t);
                }
                return new;
            }
            Line::Place { place } => {
                // Only on a shard (sc-telemetry: a location inventory off a shard is not a place).
                if self.place != MissionPlace::Pu {
                    return false;
                }
                return self.summary.place(&place);
            }
            Line::Shared { title } => {
                self.shared = Some((t, title));
                self.marks.hit(Mark::ContractShared, t);
            }
            Line::Accept {
                mid,
                title,
                blueprint,
            } => {
                if self.active.get(&mid).is_none_or(|m| m.title.is_none()) {
                    self.session.counts.accepted += 1;
                    self.marks.hit(Mark::ContractAccepted, t);
                    self.session.visit_touched += 1;
                    if self.place == MissionPlace::Pu {
                        self.summary.accepted(t, &title);
                    }
                }
                let shared = self.shared.as_ref().is_some_and(|(st, stitle)| {
                    *stitle == title
                        && match (t, st) {
                            (Some(t), Some(st)) => (0..=SHARED_WINDOW_MS).contains(&(t - st)),
                            _ => true,
                        }
                });
                if shared {
                    self.shared = None;
                }
                let m = self.open(&mid, t);
                m.title = Some(title);
                m.blueprint |= blueprint;
                m.shared |= shared;
            }
            Line::Marker { mid, contract } => {
                let m = self.open(&mid, t);
                if m.contract.is_none() {
                    m.contract = contract;
                }
            }
            Line::Comms {
                mid,
                org,
                giver,
                kind,
            } => {
                let m = self.open(&mid, t);
                if m.kind.is_none() {
                    m.kind = kind;
                }
                if m.giver.is_none() {
                    m.giver = giver.or(org);
                }
            }
            Line::Objective {
                mid,
                objective,
                title,
            } => {
                let Some(m) = self.active.get_mut(&mid) else {
                    return false;
                };
                if let Some(s) = m.step(&objective) {
                    s.text = Some(title.clone());
                }
                m.objective = Some(title);
            }
            Line::ObjectiveGone { mid, objective } => {
                let Some(m) = self.active.get_mut(&mid) else {
                    return false;
                };
                let Some((_, s)) = m.steps.iter_mut().find(|(o, _)| *o == objective) else {
                    return false;
                };
                s.state = StepState::Withdrawn;
            }
            Line::Upsert {
                mid,
                objective,
                state,
            } => {
                let Some(m) = self.active.get_mut(&mid) else {
                    return false;
                };
                if objective.starts_with("phase_") {
                    return false;
                }
                if !m.objectives.contains_key(&objective) && m.objectives.len() >= OBJECTIVES_CAP {
                    return false;
                }
                if let Some(s) = m.step(&objective) {
                    s.state = match state.as_str() {
                        "COMPLETED" => StepState::Done,
                        "INPROGRESS" => StepState::Now,
                        "FAILED" => StepState::Failed,
                        "WITHDRAWN" => StepState::Withdrawn,
                        _ => StepState::Named,
                    };
                }
                m.objectives.insert(objective, state);
            }
            Line::End { mid, result, ended } => {
                let Some(m) = self.active.remove(&mid) else {
                    // The second end line of a pair refines "withdrawn" (Deactivate) to
                    // "expired".
                    let key = key_of(&mid);
                    let Some(run) = self.runs.iter_mut().rev().find(|r| r.key == key) else {
                        return false;
                    };
                    if !(ended
                        && run.result == MissionResult::Withdrawn
                        && result == MissionResult::Expired)
                    {
                        return false;
                    }
                    run.result = MissionResult::Expired;
                    let refined = run.clone();
                    self.finish(refined);
                    let c = &mut self.session.counts;
                    c.withdrawn = c.withdrawn.saturating_sub(1);
                    c.expired += 1;
                    return true;
                };
                let dur_s = match (t, m.accepted) {
                    (Some(e), Some(a)) => Some(((e - a) as f64 / 100.0).round() / 10.0),
                    _ => None,
                };
                let run = MissionRun {
                    title: m.title.clone().or_else(|| m.contract.clone()),
                    key: m.key,
                    contract: m.contract,
                    mission_type: m.kind,
                    accepted_ms: m.accepted,
                    ended_ms: t,
                    dur_s,
                    result,
                    shared: m.shared,
                };
                *self.session.counts.result(result) += 1;
                match result {
                    MissionResult::Complete => self.marks.hit(Mark::ContractCompleted, t),
                    MissionResult::Fail => self.marks.hit(Mark::ContractFailed, t),
                    // Given up, taken back or out of time: not a failure the game named.
                    _ => {}
                }
                self.session.visit_touched += 1;
                if self.place == MissionPlace::Pu {
                    self.summary
                        .ended(t, result, run.title.as_deref().unwrap_or("Contract"));
                }
                // Ended before the history's last Clear (the log read again): counted in the
                // session, never kept as a run.
                if self
                    .cleared_ms
                    .is_some_and(|c| run.ended_ms.is_none_or(|e| e <= c))
                {
                    return true;
                }
                // The same mission again (a row that came back after a rejoin): the later
                // end wins.
                self.runs.retain(|r| r.key != run.key);
                self.runs.push(run.clone());
                if self.runs.len() > RUNS_CAP {
                    let extra = self.runs.len() - RUNS_CAP;
                    self.runs.drain(..extra);
                    self.payouts.retain_runs(&self.runs);
                }
                // A rise that came before this end line was read.
                self.payouts.ended(&run);
                self.finish(run);
            }
        }
        true
    }
}

impl MissionsState {
    /// Queue a run for the history file (only runs with an end time can be kept there).
    fn finish(&mut self, run: MissionRun) {
        if run.ended_ms.is_none() {
            return;
        }
        self.finished.push(run);
        if self.finished.len() > RUNS_CAP {
            let extra = self.finished.len() - RUNS_CAP;
            self.finished.drain(..extra);
        }
    }
}

fn expires(limits: &HashMap<String, f64>, m: &Open) -> Option<i64> {
    let lim = limits.get(m.contract.as_deref()?)?;
    Some(m.accepted? + (lim * 60_000.0) as i64)
}

impl LineHook for MissionsState {
    fn line(&mut self, body: &str, t_ms: Option<i64>, _own: &OwnShipTest<'_>) -> bool {
        MissionsState::line(self, body, t_ms)
    }

    fn session(&mut self, events: &[LogEvent]) -> bool {
        self.session_events(events)
    }

    fn signal(&mut self, events: &[LogEvent]) -> bool {
        self.signal_events(events)
    }

    fn reset(&mut self) {
        MissionsState::reset(self);
    }
}

/// A [`MissionsState`] shared between the Game.log reader (as its [`LineHook`]) and whoever
/// reads the view.
#[derive(Debug, Clone, Default)]
pub struct SharedMissions(pub Arc<Mutex<MissionsState>>);

impl SharedMissions {
    fn with<T>(&self, f: impl FnOnce(&mut MissionsState) -> T) -> T {
        let mut g = self.0.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut g)
    }

    /// Prune stale open contracts at `now_ms` (wall clock), then the view.
    pub fn view(&self, now_ms: i64) -> MissionsView {
        self.with(|m| {
            m.prune(now_ms);
            m.view_at(Some(now_ms))
        })
    }

    /// See [`MissionsState::health`].
    pub fn health(&self, now_ms: i64) -> health::ServerHealth {
        self.with(|m| m.health(now_ms))
    }

    /// See [`MissionsState::prune`] (the reader calls it each poll, so stale rows go while no
    /// panel reads the view).
    pub fn prune(&self, now_ms: i64) -> bool {
        self.with(|m| m.prune(now_ms))
    }

    /// [`MissionsState::game_closed`] when `closed` says the game is gone (the host's test:
    /// the log quiet and no live frame) and the fold still thinks it is in game.
    pub fn game_closed_if(&self, closed: bool) -> bool {
        self.with(|m| closed && m.in_game() && m.game_closed())
    }

    /// See [`MissionsState::on_balance`].
    pub fn on_balance(&self, balance: i64, now_ms: i64) -> Option<i64> {
        self.with(|m| m.on_balance(balance, now_ms))
    }

    /// See [`MissionsState::on_net`].
    pub fn on_net(&self, net: health::ServerNet, now_ms: i64) {
        self.with(|m| m.on_net(net, now_ms));
    }

    /// Contracts and blueprints as counts and times ([`super::marks`]).
    pub fn marks(&self) -> Marks {
        self.with(|m| m.marks.clone())
    }

    pub fn version(&self) -> u64 {
        self.with(|m| m.version())
    }

    /// See [`MissionsState::payouts`].
    pub fn payouts(&self) -> BTreeMap<String, i64> {
        self.with(|m| m.payouts())
    }

    /// See [`MissionsState::drain_finished`].
    pub fn drain_finished(&self) -> Vec<MissionRun> {
        self.with(MissionsState::drain_finished)
    }

    /// See [`MissionsState::set_cleared`].
    pub fn set_cleared(&self, cleared_ms: i64) {
        self.with(|m| m.set_cleared(cleared_ms));
    }
}

impl LineHook for SharedMissions {
    fn line(&mut self, body: &str, t_ms: Option<i64>, _own: &OwnShipTest<'_>) -> bool {
        self.with(|m| m.line(body, t_ms))
    }

    fn session(&mut self, events: &[LogEvent]) -> bool {
        self.with(|m| m.session_events(events))
    }

    fn signal(&mut self, events: &[LogEvent]) -> bool {
        self.with(|m| m.signal_events(events))
    }

    fn reset(&mut self) {
        self.with(MissionsState::reset);
    }
}

pub mod backfill;
pub mod cooldowns;
pub mod details;
pub mod farm;
pub mod health;
pub mod places;
pub mod store;
pub mod summary;
pub mod tracked;
pub mod wallet;

#[cfg(test)]
mod tests;
