//! Server health (experimental, "Missions"; docs/plans/specs/sc-telemetry-port.md, step M8): a
//! port of sc-telemetry `missions.py` `health()` (commit 9d74f91, same owner, MIT) over the
//! inputs Game.log is known to carry only.
//!
//! - **Inputs**: the inventory request results of the last 5 minutes, the unexpected
//!   disconnects of the last hour (the session fold's `SessionDropped`: never your own quit or
//!   a move to the menu) and the backend hub link (`SessionHubDown` / `SessionHubUp`).
//! - **Left out on purpose**: the `game.debug` terms (ping, packet loss, server frame time,
//!   server fps). No real frame has carried `game.debug` yet, so they would score guesses. No
//!   disconnect code or reason text is kept (decision 15), only the time.
//! - It describes now; it predicts nothing. `unknown` while you are not on a Persistent
//!   Universe server and no drop happened in the last hour.
//!
//! Times: the log's (Unix ms) against the wall clock, as the source does.

use serde::Serialize;
use std::collections::VecDeque;

/// Inventory requests are judged over this window.
pub const WINDOW_MS: i64 = 300_000;
/// Fewer requests than this in [`WINDOW_MS`] never lower the score.
pub const MIN_SAMPLES: usize = 8;
/// A failed share at or above this lowers the score (percent).
pub const FAIL_PCT: f64 = 5.0;
/// Unexpected disconnects are counted over this window.
pub const DROPS_WINDOW_MS: i64 = 3_600_000;
/// A drop this recent costs more.
pub const RECENT_DROP_MS: i64 = 600_000;
/// Inventory results kept (the source's deque size).
const INVENTORY_CAP: usize = 600;
/// Drop times kept.
const DROPS_CAP: usize = 20;
/// At most this many reasons, each at most [`REASON_MAX`] characters.
const REASONS: usize = 3;
const REASON_MAX: usize = 60;

/// How the server looks from what the client logged.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HealthLevel {
    /// Nothing bad logged (score 80 or more).
    Ok,
    /// Score 50 to 79.
    Degraded,
    /// Score under 50.
    Bad,
    /// Not on a server and no drop in the last hour: nothing to judge.
    #[default]
    Unknown,
}

/// `server.health` (the bridge's `/api/missions` serves only this). No shard, address,
/// disconnect code or reason text.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ServerHealth {
    pub level: HealthLevel,
    /// 0 to 100.
    pub score: u32,
    /// Why the score is lower, at most 3 short lines.
    pub reasons: Vec<String>,
    /// Failed inventory requests of the last 5 minutes, percent (one decimal).
    pub inventory_fail_pct: f64,
    /// Inventory requests of the last 5 minutes.
    pub inventory_requests: u32,
    /// Unexpected disconnects of the last hour.
    pub disconnects_1h: u32,
    /// The backend hub link is down (its last line said so).
    pub hub_down: bool,
}

/// The health inputs held by the missions fold.
#[derive(Debug, Clone, Default)]
pub struct Health {
    /// (log time, answered) per inventory request, oldest first.
    inventory: VecDeque<(i64, bool)>,
    /// Log times of the unexpected disconnects, oldest first.
    drops: VecDeque<i64>,
    hub_down: bool,
}

impl Health {
    /// An inventory request result (one without a log time cannot be placed in the window).
    pub fn inventory(&mut self, t: Option<i64>, ok: bool) {
        let Some(t) = t else { return };
        self.inventory.push_back((t, ok));
        while self.inventory.len() > INVENTORY_CAP {
            self.inventory.pop_front();
        }
    }

    /// An unexpected disconnect.
    pub fn dropped(&mut self, t: Option<i64>) {
        let Some(t) = t else { return };
        self.drops.push_back(t);
        while self.drops.len() > DROPS_CAP {
            self.drops.pop_front();
        }
    }

    /// The backend hub link went down (`true`) or came back.
    pub fn hub(&mut self, down: bool) {
        self.hub_down = down;
    }

    /// A new launch of the game: the hub link is not known again. The results and drops stay
    /// (their windows age them out; a crash and a relaunch still count the drop).
    pub fn new_launch(&mut self) {
        self.hub_down = false;
    }

    /// The newest log time held (the clock of a view without a wall clock).
    pub fn last_t(&self) -> Option<i64> {
        let i = self.inventory.back().map(|(t, _)| *t);
        let d = self.drops.back().copied();
        i.max(d)
    }

    /// The health at `now_ms`; `on_server`: on a Persistent Universe shard.
    pub fn view(&self, now_ms: i64, on_server: bool) -> ServerHealth {
        let inv: Vec<bool> = self
            .inventory
            .iter()
            .filter(|(t, _)| (0..=WINDOW_MS).contains(&(now_ms - t)))
            .map(|(_, ok)| *ok)
            .collect();
        let failed = inv.iter().filter(|ok| !**ok).count();
        let pct = if inv.is_empty() {
            0.0
        } else {
            (1000.0 * failed as f64 / inv.len() as f64).round() / 10.0
        };
        let drops: Vec<i64> = self
            .drops
            .iter()
            .copied()
            .filter(|t| (0..=DROPS_WINDOW_MS).contains(&(now_ms - t)))
            .collect();
        let mut score = 100.0f64;
        let mut reasons: Vec<String> = Vec::new();
        if inv.len() >= MIN_SAMPLES && pct >= FAIL_PCT {
            score -= (pct * 2.5).min(60.0);
            reasons.push(format!(
                "inventory {} failed (5 min, {} requests)",
                pct_text(pct),
                inv.len()
            ));
        }
        if self.hub_down {
            score -= 20.0;
            reasons.push("backend hub link down".into());
        }
        if !drops.is_empty() {
            let recent = drops.iter().any(|t| now_ms - t <= RECENT_DROP_MS);
            score -= if recent { 25.0 } else { 0.0 } + 10.0 * drops.len().min(3) as f64;
            let n = drops.len();
            reasons.push(format!(
                "{n} dropped connection{} in the last hour",
                if n == 1 { "" } else { "s" }
            ));
        }
        let score = score.max(0.0);
        let level = if !on_server && drops.is_empty() {
            HealthLevel::Unknown
        } else if score < 50.0 {
            HealthLevel::Bad
        } else if score < 80.0 {
            HealthLevel::Degraded
        } else {
            HealthLevel::Ok
        };
        ServerHealth {
            level,
            score: score.round() as u32,
            reasons: reasons
                .into_iter()
                .take(REASONS)
                .map(|r| r.chars().take(REASON_MAX).collect())
                .collect(),
            inventory_fail_pct: pct,
            inventory_requests: inv.len() as u32,
            disconnects_1h: drops.len() as u32,
            hub_down: self.hub_down,
        }
    }
}

/// `12.5` as `12.5%`, `20.0` as `20%` (Python's `:g`).
fn pct_text(p: f64) -> String {
    if p.fract() == 0.0 {
        format!("{}%", p as i64)
    } else {
        format!("{p}%")
    }
}

#[cfg(test)]
mod tests;
