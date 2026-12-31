//! Session context from Game.log's header and connection lines (sc-telemetry `gamelog.py`
//! `SessionState`): build, channel, shard and region, star system, login queue (also the 5.0
//! `LegacyLoginQueue` line), backend hub (`<Hub>` and the 5.0 `<CHubClient>` line),
//! disconnects with their cause code, the last loading-screen and login times. The handle in
//! the login line is never read here. The server address and port, `@session` and `@env_session` ids are never
//! read into this state at all (sc-telemetry kept them behind a guarded API; we do not need
//! them).

use super::{Ev, EventData, EventKind, between, ev};
use serde::Serialize;

/// Longest arena mode or map token kept (characters).
const TEXT_MAX: usize = 120;

/// Regions in shard names (`ptu_use1b_...`).
const REGIONS: &[(&str, &str)] = &[
    ("apse2", "Asia-Pacific SE (Sydney)"),
    ("apne1", "Asia-Pacific NE (Tokyo)"),
    ("use1", "US East"),
    ("usw2", "US West"),
    ("euw1", "EU West"),
    ("euc1", "EU Central"),
    ("ape1", "Asia-Pacific East"),
];

/// Disconnect reasons that are the player's own doing (quit, exit to menu); anything else
/// is a drop.
const EXPECTED_DISCONNECT: &[&str] = &[
    "player requested disconnect",
    "disconnect light",
    "disconnectlight",
    "nub destroyed",
    "before game shutdown",
];

/// One disconnect can log a line per channel (Replicant + GameClient); the first wins.
const DISCONNECT_DEDUP_MS: i64 = 2000;

/// The session as the panel shows it.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct SessionView {
    /// `LIVE`, `PTU`... from the `Executable:` header line.
    pub channel: Option<String>,
    pub build: Option<String>,
    pub shard: Option<String>,
    pub region_code: Option<String>,
    pub region_name: Option<String>,
    /// `USE1B · 020`.
    pub shard_short: Option<String>,
    /// Star system, or `Main menu`.
    pub system: Option<String>,
    pub joined_ms: Option<i64>,
    pub log_started: Option<String>,
    /// The login queue's name (`legacy` for the 5.0 `LegacyLoginQueue` line); cleared on join.
    pub queue_name: Option<String>,
    pub queue_position: Option<u32>,
    pub queue_eta_s: Option<i64>,
    /// Log time of the last queue line, Unix ms.
    pub queue_at_ms: Option<i64>,
    /// `up` or `down` (backend hub link), `None` before the first line.
    pub hub: Option<String>,
    /// The hub line's `status[N]` / `initiate[N]` code.
    pub hub_status: Option<i64>,
    /// Log time of the last hub line, Unix ms.
    pub hub_at_ms: Option<i64>,
    pub disconnects: u32,
    pub last_disconnect_reason: Option<String>,
    /// The disconnect line's `cause=` code.
    pub last_disconnect_cause: Option<i64>,
    /// Log time of the last disconnect counted, Unix ms.
    pub last_disconnect_at_ms: Option<i64>,
    /// How long that connection was up (`uptime_secs`).
    pub last_disconnect_uptime_s: Option<f64>,
    pub last_disconnect_expected: Option<bool>,
    /// Seconds the last loading screen stayed up.
    pub last_load_s: Option<f64>,
    /// Seconds the last login handshake took (`CompleteAuthentication`).
    pub login_s: Option<f64>,
}

#[derive(Debug, Default)]
pub struct SessionState {
    v: SessionView,
    /// When the player came to the shard they are on: the join, or the last change of shard.
    shard_ms: Option<i64>,
    last_dc: Option<i64>,
    /// The last loading screen's `<rules>` token (an arena's mode is announced when it moves).
    rules: Option<String>,
    /// `uptime_secs` of the last disconnect counted (for the join history; the raw line is
    /// never kept).
    pub(crate) last_dc_uptime_s: Option<f64>,
}

/// `.../StarCitizen/PTU/Bin64/StarCitizen.exe` -> `PTU` (either slash).
pub fn channel_from_exe(path: &str) -> Option<String> {
    let parts: Vec<&str> = path.split(['\\', '/']).filter(|p| !p.is_empty()).collect();
    let i = parts.iter().position(|p| p.eq_ignore_ascii_case("bin64"))?;
    (i > 0).then(|| parts[i - 1].to_ascii_uppercase())
}

/// `ptu_use1b_13248297_020` -> (region code, region name, `USE1B · 020`).
pub fn parse_shard(shard: &str) -> (Option<String>, Option<String>, Option<String>) {
    let parts: Vec<&str> = shard.split('_').collect();
    if parts.len() < 2 {
        return (None, None, Some(shard.to_ascii_uppercase()));
    }
    let code = parts[1].to_ascii_lowercase();
    let name = REGIONS
        .iter()
        .find(|(pre, _)| code.starts_with(pre))
        .map(|(_, n)| (*n).to_owned())
        .unwrap_or_else(|| code.to_ascii_uppercase());
    let short = if parts.len() >= 3 {
        format!("{} · {}", code.to_ascii_uppercase(), parts[parts.len() - 1])
    } else {
        code.to_ascii_uppercase()
    };
    (Some(code), Some(name), Some(short))
}

/// What a panel may show of a shard id, piece by piece ([`shown_shard`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShownShard {
    /// `USE1B · 020`; the region code alone where the id ends in no instance number.
    pub short: String,
    /// `US East`.
    pub region: String,
    /// `USE1B`.
    pub code: String,
    /// `020`, as the game writes it, zeros and all.
    pub number: Option<String>,
}

/// The pieces of a shard id. An id of another shape gives none, and a last part longer than an
/// instance number is left out: what is not understood is not passed off as a name.
pub fn shown_shard(shard: &str) -> Option<ShownShard> {
    let word = |s: &str, max: usize| {
        (1..=max).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric())
    };
    let (code, region, short) = parse_shard(shard);
    let code = code.filter(|c| word(c, 8))?.to_ascii_uppercase();
    let number = shard
        .rsplit('_')
        .next()
        .filter(|n| shard.split('_').count() >= 3 && word(n, 5));
    Some(ShownShard {
        short: short
            .filter(|_| number.is_some())
            .unwrap_or_else(|| code.clone()),
        region: region?,
        number: number.map(str::to_owned),
        code,
    })
}

/// Longest shard id a panel shows.
const SHARD_ID_MAX: usize = 64;

/// The shard id as the game writes it, when it looks like one.
pub fn shown_id(shard: &str) -> Option<&str> {
    let fine = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b == b'-';
    ((1..=SHARD_ID_MAX).contains(&shard.len()) && shard.bytes().all(fine)).then_some(shard)
}

/// Loading-screen tokens that are not a star system name.
const SYSTEM_NAMES: &[(&str, &str)] = &[("pu", "Persistent Universe")];

/// A loading screen's place: `Frontend_*` is the main menu, `pu` the Persistent Universe.
pub fn system_name(raw: &str) -> String {
    let low = raw.to_ascii_lowercase();
    if low.starts_with("frontend") {
        return "Main menu".into();
    }
    SYSTEM_NAMES
        .iter()
        .find(|(k, _)| *k == low)
        .map_or_else(|| raw.into(), |(_, n)| (*n).into())
}

/// A non-negative finite decimal at the start of `s` (`12.5 seconds` -> 12.5).
fn lead_secs(s: &str) -> Option<f64> {
    let n: String = s
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    n.parse::<f64>().ok().filter(|x| x.is_finite() && *x >= 0.0)
}

/// A signed integer at the start of `s` (`-3] ...` -> -3).
fn lead_int(s: &str) -> Option<i64> {
    let neg = s.starts_with('-');
    let digits: String = s[usize::from(neg)..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    if digits.is_empty() {
        return None;
    }
    let v = digits.parse::<i64>().ok()?;
    Some(if neg { -v } else { v })
}

/// `... {success} Fully authenticated : handle[...] hub[1] in 3.25s [...]` -> 3.25: the first
/// ` in N.NNs` after `Fully authenticated` (the handle between is skipped, never read).
fn login_secs(body: &str) -> Option<f64> {
    const OK: &str = "<CLoginSession> [CompleteAuthentication] {success} Fully authenticated";
    let rest = &body[body.find(OK)? + OK.len()..];
    // `\b` after `authenticated`.
    if rest
        .chars()
        .next()
        .is_some_and(|c| c.is_alphanumeric() || c == '_')
    {
        return None;
    }
    let mut from = 0;
    while let Some(i) = rest[from..].find(" in ") {
        let at = from + i + " in ".len();
        let num: String = rest[at..]
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .collect();
        if !num.is_empty() {
            let after = &rest[at + num.len()..];
            if let Some(tail) = after.strip_prefix('s')
                && !tail
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_alphanumeric() || c == '_')
                && let Ok(v) = num.parse::<f64>()
                && v.is_finite()
            {
                return Some(v);
            }
        }
        from = at;
    }
    None
}

/// `[LegacyLoginQueue] {STATE} LoginQueue[N]` -> (STATE, N).
fn legacy_queue(body: &str) -> Option<(&str, u32)> {
    let rest = &body[body.find("[LegacyLoginQueue] {")? + "[LegacyLoginQueue] {".len()..];
    let (state, rest) = rest.split_once('}')?;
    if state.is_empty() || !state.chars().all(|c| c.is_ascii_uppercase() || c == '_') {
        return None;
    }
    let pos = rest.strip_prefix(" LoginQueue[")?;
    let pos = &pos[..pos.find(']')?];
    if pos.is_empty() || !pos.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((state, pos.parse().ok()?))
}

/// 1234.5 -> `20m 34s`; 7300 -> `2h 01m`.
pub fn fmt_secs(s: f64) -> Option<String> {
    if !s.is_finite() || s < 0.0 {
        return None;
    }
    let s = s as u64;
    let (h, m, sec) = (s / 3600, s / 60 % 60, s % 60);
    Some(if h > 0 {
        format!("{h}h {m:02}m")
    } else if m > 0 {
        format!("{m}m {sec:02}s")
    } else {
        format!("{sec}s")
    })
}

impl SessionState {
    pub fn view(&self) -> SessionView {
        self.v.clone()
    }

    pub(super) fn shard_ms(&self) -> Option<i64> {
        self.shard_ms
    }

    pub(super) fn brief(&self) -> &SessionView {
        &self.v
    }

    fn set_shard(&mut self, shard: Option<&str>) {
        self.v.shard = shard.map(str::to_owned);
        let (code, name, short) = shard.map(parse_shard).unwrap_or_default();
        self.v.region_code = code;
        self.v.region_name = name;
        self.v.shard_short = short;
    }

    fn clear_queue(&mut self) {
        self.v.queue_name = None;
        self.v.queue_position = None;
        self.v.queue_eta_s = None;
        self.v.queue_at_ms = None;
    }

    fn shard_label(&self) -> String {
        let s = self.v.shard.as_deref().unwrap_or("?");
        match &self.v.region_name {
            Some(r) => format!("{s} ({r})"),
            None => s.to_owned(),
        }
    }

    /// A session line -> its events (`Some`, maybe empty), or `None` when the line is not
    /// one of ours. Never carries an address, a port or a session id.
    pub fn apply(&mut self, body: &str, t: Option<i64>) -> Option<Vec<Ev>> {
        let mut out = Vec::new();
        if let Some(when) = body.strip_prefix("Log started on ") {
            *self = Self::default();
            self.v.log_started = Some(when.trim().to_owned());
            out.push(ev(EventKind::LogStarted, t, "Game started"));
            return Some(out);
        }
        if let Some(v) = body.strip_prefix("FileVersion:") {
            self.v.build = v.split_whitespace().next().map(str::to_owned);
            return Some(out);
        }
        if let Some(p) = body.strip_prefix("Executable:") {
            if let Some(ch) = channel_from_exe(p.trim()) {
                self.v.channel = Some(ch);
            }
            return Some(out);
        }
        if body.contains("<Join PU> ") {
            let shard = between(body, "shard[", "]").filter(|s| !s.is_empty());
            self.set_shard(shard);
            self.v.joined_ms = t;
            self.shard_ms = t;
            self.clear_queue();
            out.push(ev(EventKind::SessionJoin, t, self.shard_label()));
            return Some(out);
        }
        if let Some(rest) = body
            .find("<Update Shard Id> New Shard Id: ")
            .map(|i| &body[i + "<Update Shard Id> New Shard Id: ".len()..])
        {
            let id = rest.split_whitespace().next().unwrap_or("");
            let id = id.trim_end_matches('.');
            if id.is_empty()
                || !id
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
            {
                return None;
            }
            if self.v.shard.as_deref() != Some(id) {
                let had = self.v.shard.is_some();
                self.set_shard(Some(id));
                self.shard_ms = t;
                if had {
                    out.push(ev(EventKind::SessionShardChange, t, self.shard_label()));
                }
            }
            return Some(out);
        }
        if let Some(rest) = body.strip_prefix("Loading screen for ")
            && rest.contains(" closed after")
            && let Some((raw_sys, after)) = rest.split_once(" : ")
        {
            // `<rules>` (sc-telemetry `gamelog.py` `loading`): `SC_Frontend`, `SC_Default`, or
            // `EA_<mode>` for an Arena Commander match.
            let rules = after
                .split_once(" closed after")
                .map(|(r, _)| r.trim())
                .filter(|r| !r.is_empty() && !r.contains(char::is_whitespace));
            let arena = rules
                .filter(|r| r.starts_with("EA_"))
                .map(|mode| EventData::Arena {
                    mode: mode.chars().take(TEXT_MAX).collect(),
                    map: Some(raw_sys.trim())
                        .filter(|m| !m.is_empty())
                        .map(|m| m.chars().take(TEXT_MAX).collect()),
                });
            let sys = system_name(raw_sys.trim());
            let secs = rest
                .split_once(" closed after ")
                .and_then(|(_, s)| lead_secs(s));
            if secs.is_some() {
                // A repeat screen for the same place updates the timing only.
                self.v.last_load_s = secs;
            }
            let new_mode = arena.is_some() && self.rules.as_deref() != rules;
            self.rules = rules.map(str::to_owned);
            if self.v.system.as_deref() != Some(sys.as_str()) || new_mode {
                if sys == "Main menu" && (self.v.joined_ms.is_some() || self.v.shard.is_some()) {
                    // Back at the menu: the shard session is over.
                    let left = self.shard_label();
                    self.set_shard(None);
                    self.v.joined_ms = None;
                    out.push(ev(EventKind::SessionLeave, t, left));
                }
                self.v.system = Some(sys.clone());
                let e = ev(EventKind::SessionSystem, t, sys);
                out.push(match arena {
                    Some(a) => e.with(a),
                    None => e,
                });
            }
            return Some(out);
        }
        if body.contains("<AccountLoginQueueStatus> ") && body.contains("queue name ") {
            let pos = between(body, " - position ", " ").and_then(|p| p.parse::<u32>().ok());
            let eta = body
                .split_once(" - eta (seconds) ")
                .and_then(|(_, e)| e.split_whitespace().next())
                .and_then(|e| e.parse::<i64>().ok());
            let (Some(pos), Some(eta)) = (pos, eta) else {
                return None;
            };
            let moved = self.v.queue_position != Some(pos);
            self.v.queue_name = between(body, "queue name ", " ")
                .filter(|n| !n.is_empty())
                .map(str::to_owned);
            self.v.queue_position = Some(pos);
            self.v.queue_eta_s = Some(eta.max(0));
            self.v.queue_at_ms = t;
            if moved {
                let mut d = format!("position {pos}");
                if let Some(e) = fmt_secs(eta.max(0) as f64) {
                    d.push_str(&format!(", ETA {e}"));
                }
                out.push(ev(EventKind::SessionQueue, t, d));
            }
            return Some(out);
        }
        // 5.0 login queue. Only `{READY}` (with `LoginQueue[0]`, on every login) has been seen;
        // any other state is taken as "still waiting at position N": that wording is
        // unverified (as in sc-telemetry).
        if let Some((state, pos)) = legacy_queue(body) {
            if state == "READY" {
                self.clear_queue();
            } else {
                let moved = self.v.queue_position != Some(pos);
                self.v.queue_name = Some("legacy".into());
                self.v.queue_position = Some(pos);
                self.v.queue_eta_s = None;
                self.v.queue_at_ms = t;
                if moved {
                    out.push(ev(EventKind::SessionQueue, t, format!("position {pos}")));
                }
            }
            return Some(out);
        }
        // The login handshake's duration; the handle in the same line is never read here.
        if let Some(secs) = login_secs(body) {
            self.v.login_s = Some(secs);
            return Some(out);
        }
        // Older builds: `<Hub> connected|disconnected`; 5.0: `<CHubClient> connected -
        // status[0]` (its disconnect line is assumed to keep the same wording). Other
        // CHubClient lines (HubAuth, LegacyLoginQueue) are not the hub link.
        if let Some(rest) = ["<Hub> ", "<CHubClient> "]
            .iter()
            .find_map(|tag| body.find(tag).map(|i| &body[i + tag.len()..]))
            .filter(|r| r.starts_with("connected") || r.starts_with("disconnected"))
        {
            let up = rest.starts_with("connected");
            let after = rest
                .trim_start_matches("dis")
                .trim_start_matches("connected");
            let code = after
                .strip_prefix(" - status[")
                .or_else(|| after.strip_prefix(" - initiate["))
                .and_then(lead_int);
            let was = self.v.hub.clone();
            self.v.hub = Some(if up { "up" } else { "down" }.into());
            self.v.hub_status = code;
            self.v.hub_at_ms = t;
            if !up && was.as_deref() != Some("down") {
                let d = match code {
                    Some(c) => format!("lost (status {c})"),
                    None => "lost".into(),
                };
                out.push(ev(EventKind::SessionHubDown, t, d));
            } else if up && was.as_deref() == Some("down") {
                out.push(ev(EventKind::SessionHubUp, t, "reconnected"));
            }
            return Some(out);
        }
        if body.contains("<Channel Disconnected> cause=") {
            let reason = between(body, "reason=\"", "\"").unwrap_or("");
            let rules = between(body, "gamerules=\"", "\"").unwrap_or("");
            if rules.ends_with("_Frontend") {
                return Some(out);
            }
            let reason = if reason.is_empty() { "unknown" } else { reason };
            if let (Some(last), Some(now)) = (self.last_dc, t)
                && (now - last).abs() < DISCONNECT_DEDUP_MS
            {
                return Some(out);
            }
            self.last_dc = t;
            let low = reason.to_ascii_lowercase();
            let expected = EXPECTED_DISCONNECT.iter().any(|x| low.contains(x));
            self.v.disconnects += 1;
            self.v.last_disconnect_reason = Some(reason.to_owned());
            self.v.last_disconnect_expected = Some(expected);
            self.v.last_disconnect_cause = body
                .split_once("<Channel Disconnected> cause=")
                .and_then(|(_, c)| lead_int(c));
            self.v.last_disconnect_at_ms = t;
            let up_s = body
                .split_once("uptime_secs=")
                .and_then(|(_, u)| lead_secs(u));
            self.last_dc_uptime_s = up_s;
            self.v.last_disconnect_uptime_s = up_s;
            let up = up_s.and_then(fmt_secs);
            let d = match up {
                Some(u) => format!("{reason} (after {u})"),
                None => reason.to_owned(),
            };
            let kind = if expected {
                EventKind::SessionDisconnect
            } else {
                EventKind::SessionDropped
            };
            out.push(ev(kind, t, d));
            return Some(out);
        }
        None
    }
}
