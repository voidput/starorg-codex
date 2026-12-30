//! When each shield face of the player's own ship starts to recharge.
//!
//! The game sends levels only (`vehicle.state.shields.level` and `.faces[]`): not which shield is
//! fitted, nor that a face waits. A shield generator waits a fixed time after a face's last hit
//! (`DamagedRegenDelay`), and longer when the face went down to nothing (`DownedRegenDelay`), and
//! the faces wait on their own. [`RechargeTracker`] runs one timer per face from that.
//!
//! - **Time** is the frame's own (`Frame::received_ms`; a recording's recorded time), never the
//!   time of drawing. A step back, a gap over [`GAP_MS`], another ship, seat or number of faces
//!   and no ship at all clear every timer; what follows settles for [`SETTLE_MS`] first.
//! - **Only damage starts one.** Shields without power clear and hold everything (either power
//!   switch, or the shield lamp, which goes dark up to half a second before the switches say so;
//!   so a new timer is shown only [`PROOF_MS`] after its drop). All faces, or all but one, falling
//!   by the same step is a drain or a change of tuning, and falls that other faces gain in the same
//!   frame are power moved between them. On a ship with several faces a drop also needs a sign of a
//!   hit: the hit lamp, or the hull losing health. Anything less shows nothing.
//! - **From nothing the time is a lower bound**: a hit on a face already at 0 starts the wait over
//!   and cannot be seen.
//! - **How long** comes from the stock shield in the build's game data ([`ShieldTable`]) and, after
//!   the first clean recharge of a ship, from what was measured. That lives in memory only. A
//!   measured wait far from the ones before (another shield fitted, or something unseen) takes the
//!   number away until the next one says which holds.
//!
//! Pure: no clock, no file. The app keeps one tracker per stream (`signal_feed.rs`), so every
//! window, the overlay and a paired device read the same count.

use std::collections::HashMap;

use starorg_core::model::{Component, Ship};

use crate::frames::{Frame, LampLevel, num};

/// Faces with signals of their own (ships report 1, 2, 4 or 6).
pub const FACE_SLOTS: usize = 6;

/// A gap between two frames longer than this clears the timers: a hit in it would be missed.
pub const GAP_MS: u64 = 1_000;
/// After the first frame of a ship or a gap, and after the shields got their power back, levels
/// move by themselves for this long.
pub const SETTLE_MS: u64 = 1_500;
/// How long after its first drop a timer is shown, and a drop's sign of a hit may come.
pub const PROOF_MS: u64 = 500;
/// The hit lamp still stands for a drop this long after it went out.
const LAMP_MS: u64 = 2_000;
/// Still waiting this long after the time was up: something else is going on, say nothing.
const WAIT_MAX_MS: u64 = 60_000;
/// Two frames further apart than this are too coarse to measure a wait with.
const FINE_MS: u64 = 300;
/// A face that rose this recently recharges: the game raises it in steps, with still frames and
/// steps of up to twice the size in between.
const RISE_MS: u64 = 500;
/// Smallest change of a level that counts (levels are rounded to 4 decimals).
const STEP: f64 = 0.000_15;
/// Faces that move together move by the same step, give or take this.
const SAME: f64 = 0.001_5;
/// A measured wait outside this many seconds is no recharge.
const LEARN: std::ops::RangeInclusive<f64> = 4.0..=15.0;
/// Measured waits kept for a ship (their median counts), and ships kept.
const KEEP_WAITS: usize = 5;
const KEEP_SHIPS: usize = 32;
/// A measured wait further than this from the ship's others, in seconds, is not one of them.
const ODD_S: f64 = 1.0;
/// A measured wait is a shield's when it is this close to its value, in seconds.
const MATCH_S: f64 = 0.2;
/// Same for the ship's own stock shield, which is by far the likeliest.
const MATCH_STOCK_S: f64 = 0.35;

// ---- tuning -------------------------------------------------------------------------------

/// Each face's share at full charge. Power moved between the faces leaves some of them below 1
/// (for example 0.6) for good, while the overall level still reads full.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FaceShares(Option<Vec<f64>>);

impl FaceShares {
    /// Look at a frame: at full charge each face shows its share.
    pub fn note(&mut self, level: f64, faces: &[f64]) {
        if level >= 0.99 {
            self.0 = Some(faces.to_vec());
        }
    }

    fn of(&self, faces: usize) -> Option<&[f64]> {
        self.0.as_deref().filter(|s| s.len() == faces)
    }

    /// Faces at 0 that are not tuned away, while the shields as a whole are up.
    pub fn down(&self, level: f64, faces: &[f64]) -> usize {
        let shares = self.of(faces.len());
        faces
            .iter()
            .enumerate()
            .filter(|(i, x)| **x <= 0.01 && level > 0.05 && !shares.is_some_and(|s| s[*i] <= 0.05))
            .count()
    }

    /// The shields say they are full with faces lower than their shares explain: they were tuned.
    fn retuned(&self, level: f64, faces: &[f64]) -> bool {
        let full = self
            .of(faces.len())
            .map_or(faces.len() as f64, |s| s.iter().sum());
        level >= 0.99 && full > 0.0 && level - faces.iter().sum::<f64>() / full > 0.03
    }
}

// ---- game data ----------------------------------------------------------------------------

/// A shield generator's two waits, in seconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Delays {
    /// After a hit.
    pub damaged: f64,
    /// From nothing.
    pub downed: f64,
}

impl Delays {
    fn same(self, o: Self) -> bool {
        (self.damaged - o.damaged).abs() < 0.05 && (self.downed - o.downed).abs() < 0.05
    }
}

/// A ship class's stock shields: what they agree on.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Stock {
    size: Option<i64>,
    delays: Option<Delays>,
}

/// The build's shields and which of them each ship class has when bought.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ShieldTable {
    shields: Vec<(Option<i64>, Delays)>,
    ships: HashMap<String, Stock>,
}

/// `Some` when all are the same.
fn agreed<T: Copy>(mut all: impl Iterator<Item = Option<T>>, same: fn(T, T) -> bool) -> Option<T> {
    let first = all.next()??;
    all.all(|x| x.is_some_and(|x| same(first, x)))
        .then_some(first)
}

impl ShieldTable {
    /// From the build's ship items and ships; `None` when they hold no shield.
    pub fn build(components: &[Component], ships: &[Ship]) -> Option<Self> {
        let by_name: HashMap<String, (Option<i64>, Option<Delays>)> = components
            .iter()
            .filter(|c| c.category == "shields")
            .map(|c| {
                let stat = |k: &str| {
                    c.stats
                        .get(k)
                        .copied()
                        .filter(|v| v.is_finite() && *v > 0.0)
                };
                let delays = stat("DamagedRegenDelay")
                    .zip(stat("DownedRegenDelay"))
                    .map(|(damaged, downed)| Delays { damaged, downed });
                (key(&c.item.record_name), (c.item.size, delays))
            })
            .collect();
        if by_name.is_empty() {
            return None;
        }
        let mut table = Self {
            shields: by_name
                .values()
                .filter_map(|(size, d)| d.map(|d| (*size, d)))
                .collect(),
            ships: HashMap::new(),
        };
        for ship in ships {
            let fitted = ship.loadout.iter().flat_map(|l| &l.shields);
            let of = || fitted.clone().map(|i| by_name.get(&key(&i.item)).copied());
            let stock = Stock {
                size: agreed(of().map(|s| s?.0), |a, b| a == b),
                delays: agreed(of().map(|s| s?.1), Delays::same),
            };
            table
                .ships
                .entry(key(&ship.record_name))
                // Two records of one class that disagree say nothing.
                .and_modify(|s| {
                    s.size = s.size.filter(|_| s.size == stock.size);
                    s.delays = s.delays.filter(|a| stock.delays.is_some_and(|b| a.same(b)));
                })
                .or_insert(stock);
        }
        Some(table)
    }

    /// The waits of a ship class's stock shields; `None` for an unknown class, a ship without
    /// shields, or shields that differ.
    pub fn stock(&self, class_name: &str) -> Option<Delays> {
        self.ships.get(&key(class_name))?.delays
    }

    /// The wait from nothing of the one shield of the ship's size that waits `damaged` seconds
    /// after a hit; `None` when none or several fit.
    fn downed_of(&self, class_name: &str, damaged: f64) -> Option<f64> {
        let size = self.ships.get(&key(class_name))?.size?;
        agreed(
            self.shields
                .iter()
                .filter(|(s, d)| *s == Some(size) && (d.damaged - damaged).abs() <= MATCH_S)
                .map(|(_, d)| Some(d.downed)),
            |a, b| (a - b).abs() < 0.05,
        )
    }
}

/// A record's short name, in lower case.
fn key(record: &str) -> String {
    record
        .rsplit('.')
        .next()
        .unwrap_or(record)
        .to_ascii_lowercase()
}

// ---- the tracker --------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Recharge {
    /// Nothing to say: full, recharging, without power, or not known.
    #[default]
    None,
    /// Seconds until the face starts to recharge.
    Counting(u32),
    /// From nothing: at least this many seconds.
    AtLeast(u32),
    /// The same, by the stock shield although another one seems to be fitted.
    Estimate(u32),
    /// The time is up and the face has not moved yet.
    Waiting,
}

impl Recharge {
    /// The `ship.faceN.recharge` key.
    pub fn key(self) -> &'static str {
        match self {
            Recharge::None => "none",
            Recharge::Counting(_) => "counting",
            Recharge::AtLeast(_) => "at_least",
            Recharge::Estimate(_) => "estimate",
            Recharge::Waiting => "waiting",
        }
    }

    pub fn seconds(self) -> Option<u32> {
        match self {
            Recharge::Counting(s) | Recharge::AtLeast(s) | Recharge::Estimate(s) => Some(s),
            Recharge::None | Recharge::Waiting => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Timer {
    /// The last drop.
    since: u64,
    /// That drop left nothing.
    downed: bool,
    /// The first drop with no sign of a hit yet (`false`) or with one (`true`), until
    /// [`PROOF_MS`] after it.
    asked: Option<(u64, bool)>,
    /// It was a hit, and it may be drawn.
    shown: bool,
    /// The frame before the last drop was close enough to measure from.
    fine: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Face {
    level: f64,
    timer: Option<Timer>,
    /// When it last rose without power being moved, and by how much: its recharge.
    rise: Option<(u64, f64)>,
}

/// What was measured of a ship's waits after a hit, in seconds.
#[derive(Debug, Clone, Default, PartialEq)]
struct Waits {
    /// The last few that agree, oldest first.
    all: Vec<f64>,
    /// The last one, when it is far from those: until another one agrees with either, no wait is
    /// known.
    odd: Option<f64>,
}

impl Waits {
    fn note(&mut self, wait: f64) {
        let far = |x: f64| (wait - x).abs() > ODD_S;
        if self.median().is_some_and(far) {
            match self.odd.take() {
                Some(odd) if !far(odd) => self.all = vec![odd, wait],
                _ => self.odd = Some(wait),
            }
            return;
        }
        self.odd = None;
        if self.all.len() >= KEEP_WAITS {
            self.all.remove(0);
        }
        self.all.push(wait);
    }

    fn median(&self) -> Option<f64> {
        let mut all = self.all.clone();
        all.sort_by(f64::total_cmp);
        let n = all.len();
        (n > 0).then(|| (all[(n - 1) / 2] + all[n / 2]) / 2.0)
    }
}

/// Which ship and seat: the ship's name tells two of a class apart (never leaves this struct).
type ShipKey = (Option<String>, Option<String>);

#[derive(Debug, Clone, Default)]
pub struct RechargeTracker {
    ship: Option<ShipKey>,
    seat: Option<String>,
    faces: Vec<Face>,
    last: Option<u64>,
    settled_at: u64,
    shares: FaceShares,
    hull: Option<f64>,
    /// When the hit lamp was last lit, and when the hull last lost health.
    lamp_at: Option<u64>,
    hull_at: Option<u64>,
    /// Measured waits after a hit per ship, this session.
    learned: HashMap<ShipKey, Waits>,
}

/// All of a ship's faces, or all but one, changed by the same step: tuning or a drain, no hit.
fn together(moved: &[f64], faces: usize) -> bool {
    let (lo, hi) = moved
        .iter()
        .fold((f64::MAX, f64::MIN), |(lo, hi), d| (lo.min(*d), hi.max(*d)));
    faces >= 2 && moved.len() >= 2.max(faces - 1) && hi - lo <= SAME
}

impl RechargeTracker {
    /// No stream: every timer goes, what was measured stays.
    pub fn stop(&mut self) {
        self.faces.clear();
        self.last = None;
    }

    /// One frame. A value per face; empty without a ship or faces.
    pub fn step(&mut self, frame: &Frame, table: Option<&ShieldTable>) -> Vec<Recharge> {
        let t = frame.received_ms;
        let Some(ship) = frame
            .snapshot
            .ship
            .as_ref()
            .filter(|s| !s.shield_faces.is_empty())
        else {
            self.stop();
            return Vec::new();
        };
        let levels = &ship.shield_faces;
        let quiet = || vec![Recharge::None; levels.len()];
        let ship_key = (ship.name.clone(), ship.class_name.clone());
        let other_ship = self.ship.as_ref() != Some(&ship_key);
        let gap = self.last.map(|l| t.checked_sub(l));
        self.last = Some(t);
        if other_ship
            || self.seat != frame.snapshot.actor.seat
            || self.faces.len() != levels.len()
            || !matches!(gap, Some(Some(ms)) if ms <= GAP_MS)
        {
            if other_ship {
                self.shares = FaceShares::default();
            }
            self.ship = Some(ship_key);
            self.seat.clone_from(&frame.snapshot.actor.seat);
            self.hull = ship.hull;
            (self.lamp_at, self.hull_at) = (None, None);
            self.hold(levels, t);
            return quiet();
        }
        let dt = gap.flatten().unwrap_or(0);
        let lamp = |k: &str| ship.lamps.iter().find(|l| l.key == k).map(|l| l.level);
        if lamp("hit") == Some(LampLevel::Major) {
            self.lamp_at = Some(t);
        }
        if let (Some(a), Some(b)) = (self.hull, ship.hull)
            && b < a
        {
            self.hull_at = Some(t);
        }
        self.hull = ship.hull;
        let power = &frame.raw["vehicle"]["state"]["power"];
        let powered = ["shield_generators", "shield_emitters"]
            .iter()
            .all(|k| power[*k].as_bool() == Some(true));
        // A frame that does not say so cannot tell a hit from a switch.
        if !powered || lamp("shld") == Some(LampLevel::Off) {
            self.hold(levels, t);
            return quiet();
        }
        let overall = num(&frame.raw, &["vehicle", "state", "shields", "level"]);
        let retuned = overall.is_some_and(|l| self.shares.retuned(l, levels));
        if let Some(l) = overall {
            self.shares.note(l, levels);
        }
        if t < self.settled_at || retuned {
            for (f, x) in self.faces.iter_mut().zip(levels) {
                *f = Face {
                    level: *x,
                    ..Face::default()
                };
            }
            return quiet();
        }
        self.levels(levels, t, dt);
        self.judge(t);
        let class = ship.class_name.as_deref().unwrap_or("");
        self.faces
            .iter()
            .map(|f| self.show(f, t, class, table))
            .collect()
    }

    /// Take the levels as they are, with no timer, and settle from now.
    fn hold(&mut self, levels: &[f64], t: u64) {
        self.faces = levels
            .iter()
            .map(|x| Face {
                level: *x,
                ..Face::default()
            })
            .collect();
        self.settled_at = t + SETTLE_MS;
    }

    fn levels(&mut self, levels: &[f64], t: u64, dt: u64) {
        let moves: Vec<f64> = self
            .faces
            .iter()
            .zip(levels)
            .map(|(f, x)| x - f.level)
            .collect();
        let of = |up: bool| -> Vec<f64> {
            moves
                .iter()
                .copied()
                .filter(|d| if up { *d > STEP } else { *d < -STEP })
                .collect()
        };
        let drained = together(&of(false), levels.len());
        let raised = together(&of(true), levels.len());
        // Power moved: what some faces lose, others gain in the same frame, over what they were
        // recharging by already (a hit while another face recharges is no move).
        let lost: f64 = -of(false).iter().sum::<f64>();
        let gained: f64 = self
            .faces
            .iter()
            .zip(&moves)
            .filter(|(_, d)| **d > STEP)
            .map(|(f, d)| match f.rise {
                Some((at, step)) if t - at <= RISE_MS => {
                    if *d <= 2.0 * step {
                        0.0
                    } else {
                        d - step
                    }
                }
                _ => *d,
            })
            .sum();
        let moved = lost > 0.0
            && gained > 0.0
            && (lost - gained).abs() <= (lost * 0.1).clamp(2.0 * STEP, SAME);
        let mut waits = Vec::new();
        for ((f, x), d) in self.faces.iter_mut().zip(levels).zip(&moves) {
            if !moved && *d > STEP {
                f.rise = Some((t, *d));
            }
            if d.abs() <= STEP {
                continue;
            }
            f.level = *x;
            if *d > 0.0 {
                // The recharge began; with a face falling at the same time it may be moved power.
                if let Some(w) = f.timer.take()
                    && w.shown
                    && w.asked.is_none()
                    && !w.downed
                    && w.fine
                    && dt <= FINE_MS
                    && !raised
                    && lost == 0.0
                {
                    waits.push((t - w.since) as f64 / 1000.0);
                }
            } else if drained || moved {
                f.timer = None;
            } else {
                let was = f.timer;
                f.timer = Some(Timer {
                    since: t,
                    downed: *x <= 0.0,
                    asked: was.and_then(|w| w.asked).or(Some((t, false))),
                    shown: was.is_some_and(|w| w.shown),
                    fine: dt <= FINE_MS,
                });
            }
        }
        for w in waits.into_iter().filter(|w| LEARN.contains(w)) {
            self.learn(w);
        }
    }

    fn learn(&mut self, wait: f64) {
        let Some(ship) = self.ship.clone() else {
            return;
        };
        if self.learned.len() >= KEEP_SHIPS && !self.learned.contains_key(&ship) {
            self.learned.clear();
        }
        self.learned.entry(ship).or_default().note(wait);
    }

    /// Whether the drops asked about were hits.
    fn judge(&mut self, t: u64) {
        // A shield of one face has no tuning; that it kept its power is sign enough.
        let bubble = self.faces.len() == 1;
        let (lamp, hull) = (self.lamp_at, self.hull_at);
        for f in &mut self.faces {
            let Some(w) = &mut f.timer else { continue };
            let Some((first, proven)) = w.asked else {
                continue;
            };
            let proven = proven
                || bubble
                || lamp.is_some_and(|l| l + LAMP_MS >= first)
                || hull.is_some_and(|h| h + PROOF_MS >= first);
            if t < first + PROOF_MS {
                w.asked = Some((first, proven));
            } else if proven {
                (w.asked, w.shown) = (None, true);
            } else {
                f.timer = None;
            }
        }
    }

    /// The wait that applies, in seconds, and whether it is a guess at the fitted shield.
    fn delay(&self, downed: bool, class: &str, table: Option<&ShieldTable>) -> Option<(f64, bool)> {
        let stock = table.and_then(|t| t.stock(class));
        let waits = self.ship.as_ref().and_then(|s| self.learned.get(s));
        if waits.is_some_and(|w| w.odd.is_some()) {
            return None;
        }
        let measured = waits.and_then(Waits::median);
        if !downed {
            return measured.or(stock.map(|s| s.damaged)).map(|d| (d, false));
        }
        let Some(m) = measured else {
            return stock.map(|s| (s.downed, false));
        };
        if let Some(s) = stock
            && (s.damaged - m).abs() <= MATCH_STOCK_S
        {
            return Some((s.downed, false));
        }
        table
            .and_then(|t| t.downed_of(class, m))
            .map(|d| (d, false))
            .or(stock.map(|s| (s.downed, true)))
    }

    /// When the wait of a face that is shown ends, unix ms.
    fn ends(
        &self,
        f: &Face,
        class: &str,
        table: Option<&ShieldTable>,
    ) -> Option<(f64, bool, bool)> {
        let w = f.timer.filter(|w| w.shown)?;
        let (d, guess) = self.delay(w.downed, class, table)?;
        Some((w.since as f64 + d * 1000.0, w.downed, guess))
    }

    fn show(&self, f: &Face, t: u64, class: &str, table: Option<&ShieldTable>) -> Recharge {
        let Some((end, downed, guess)) = self.ends(f, class, table) else {
            return Recharge::None;
        };
        let left = (end - t as f64) / 1000.0;
        if left <= 0.0 {
            return if -left * 1000.0 <= WAIT_MAX_MS as f64 {
                Recharge::Waiting
            } else {
                Recharge::None
            };
        }
        // A lower bound is rounded down, a countdown up.
        match (downed, guess) {
            (false, _) => Recharge::Counting(left.ceil() as u32),
            (true, false) => Recharge::AtLeast(left.floor().max(1.0) as u32),
            (true, true) => Recharge::Estimate(left.floor().max(1.0) as u32),
        }
    }
}

#[cfg(test)]
mod tests;
