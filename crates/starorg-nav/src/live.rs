//! Live guidance: one destination, the last `/showlocation` fix, and the way between them, kept up
//! to date from telemetry.
//!
//! No clock, no clipboard, no game here: the caller hands in the time, the read positions and the
//! telemetry readings. The position stays in this value; dropping it forgets it.

use std::collections::BTreeMap;

use crate::body::{CorrectError, host_of};
use crate::guide::guide;
use crate::places::{Atlas, Destination, atlas};
use crate::track::{Motion, Quality, Track};
use crate::{Body, Clock, Vec3};
use serde::{Deserialize, Serialize};

/// Places nearby in a [`View`].
pub const NEAR: usize = 6;

/// Nearer than this in a straight line (height included) is [`Step::Arrived`] ("You are there"),
/// whatever the stop distance: up to here the way is shown. In a straight line, not along the
/// ground, so flying high over the place is not "there". The turn clock alone can be off by more,
/// so this is no landing aid.
pub const ARRIVED_M: f64 = 500.0;

/// Guidance ends by itself this near, in a straight line, unless the player chose another distance
/// or Off ([`Live::set_stop`]).
pub const STOP_M: f64 = 2_000.0;

/// Without a telemetry reading for this long nobody knows whether the pilot still is at the fix.
pub const UNSEEN_MS: i64 = 60_000;

/// A telemetry reading older than this says nothing about now.
const WATCHED_MS: i64 = 5_000;

/// News of a jump or a respawn comes a moment late: a fix this young was made after it.
const LATE_MS: i64 = 3_000;

/// One telemetry reading.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Reading {
    /// On foot, or in a ship without instruments: no heading. Walking is not counted.
    OnFoot,
    Ship(Motion),
}

/// Why there is no fix any more.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Lost {
    /// Quantum travel.
    Jump,
    /// Respawned, or joined or left a server.
    Respawn,
}

/// Why a read position is no fix.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FixError {
    /// In no planet's or moon's turning zone: open space, or a station high up.
    NoBody,
    /// Nobody knows how far the body has turned.
    NoTurn,
}

/// Why "I am here" changed nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HereError {
    /// There is no fix, or the pilot moved since.
    NoFix,
    /// The fix is on another body than the place.
    OtherBody,
    Correct(CorrectError),
}

/// What the pilot does next.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    /// Pick a destination.
    Pick,
    /// Type `/showlocation`.
    Locate,
    /// The destination is on another body: go there first.
    Travel,
    /// Follow the turn and the distance.
    Fly,
    /// The estimate is poor: type `/showlocation` again.
    Again,
    Arrived,
}

impl Step {
    pub const ALL: [Step; 6] = [
        Step::Pick,
        Step::Locate,
        Step::Travel,
        Step::Fly,
        Step::Again,
        Step::Arrived,
    ];

    pub const fn key(self) -> &'static str {
        match self {
            Step::Pick => "pick",
            Step::Locate => "locate",
            Step::Travel => "travel",
            Step::Fly => "fly",
            Step::Again => "again",
            Step::Arrived => "arrived",
        }
    }
}

/// Where the pilot is, as well as it is known.
#[derive(Debug, Clone, PartialEq)]
pub struct You {
    pub body: &'static Body,
    /// In the body's own frame.
    pub loc: Vec3,
    pub fix_ms: i64,
    pub quality: Quality,
}

/// The way to the destination, when both are on one body.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Way {
    /// Along the ground, metres.
    pub distance: f64,
    /// `None` at the place and over a pole.
    pub bearing: Option<f64>,
    /// Degrees to turn, right is positive. Needs a heading.
    pub turn: Option<f64>,
    /// Seconds at this speed and heading. `None` when not getting nearer.
    pub eta: Option<f64>,
    /// The destination's height less yours, metres.
    pub climb: f64,
}

impl Way {
    /// In a straight line, height included, metres.
    pub fn straight(&self) -> f64 {
        self.distance.hypot(self.climb)
    }
}

/// A place around the pilot.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Near {
    pub name: &'static str,
    pub kind: &'static str,
    pub distance: f64,
    pub bearing: f64,
}

/// Everything a card shows, at one moment.
#[derive(Debug, Clone, PartialEq)]
pub struct View {
    pub dest: Option<Destination>,
    /// The place guidance ended at by itself, until the next destination or "End guidance".
    pub arrived: Option<String>,
    pub you: Option<You>,
    pub lost: Option<Lost>,
    pub way: Option<Way>,
    /// Compass heading, from telemetry.
    pub heading: Option<f64>,
    /// Over the ground, m/s, from telemetry.
    pub speed: Option<f64>,
    pub step: Step,
    /// Nearest first; the destination itself is not in it.
    pub near: Vec<Near>,
}

#[derive(Debug, Clone)]
struct Fix {
    /// As read, system frame.
    pos: Vec3,
    body: &'static Body,
    track: Track,
    /// Telemetry was away long enough for the pilot to be anywhere.
    unseen: bool,
}

/// See the module's text.
#[derive(Debug, Clone)]
pub struct Live {
    clock: Clock,
    dest: Option<Destination>,
    fix: Option<Fix>,
    lost: Option<Lost>,
    /// The newest telemetry reading and its time.
    seen: Option<(i64, Reading)>,
    /// Guidance ends by itself within this many metres ([`Self::set_stop`]); `None`: never.
    stop: Option<f64>,
    /// The way was seen longer than the stop distance on a real position since the destination was
    /// picked: only then does coming within it end guidance.
    armed: bool,
    /// Where guidance last ended by itself; gone with the next destination or "End guidance".
    arrived: Option<String>,
}

impl Default for Live {
    fn default() -> Self {
        Self {
            clock: Clock::default(),
            dest: None,
            fix: None,
            lost: None,
            seen: None,
            stop: Some(STOP_M),
            armed: false,
            arrived: None,
        }
    }
}

impl Live {
    /// With the pilot's saved corrections.
    pub fn new(clock: Clock) -> Self {
        Self {
            clock,
            ..Self::default()
        }
    }

    pub fn clock(&self) -> &Clock {
        &self.clock
    }

    pub fn dest(&self) -> Option<&Destination> {
        self.dest.as_ref()
    }

    /// Whether the destination was taken: its body has to be in the data and its spot a real one.
    pub fn set_dest(&mut self, dest: Option<Destination>) -> bool {
        let ok = dest.as_ref().is_none_or(|d| {
            atlas()
                .body(&d.body)
                .is_some_and(|b| d.loc.is_finite() && d.loc.len() > 0.0 && d.loc.len() < b.grid)
        });
        if ok {
            self.dest = dest;
            self.armed = false;
            self.arrived = None;
        }
        ok
    }

    /// How near ends guidance by itself, metres; `None`: never. It only ends guidance: "You are
    /// there" ([`Step::Arrived`]) is [`ARRIVED_M`] either way, and the way is shown until then.
    /// Takes effect at the next [`Self::view`].
    pub fn set_stop(&mut self, metres: Option<f64>) {
        self.stop = metres.filter(|m| m.is_finite() && *m > 0.0);
    }

    pub fn stop(&self) -> Option<f64> {
        self.stop
    }

    /// A `/showlocation` position read at `at_ms`. The line does not name its star system, so every
    /// body's zone is tried; when zones of two systems hold it, `system` (the destination's first)
    /// decides.
    pub fn fix(
        &mut self,
        pos: Vec3,
        at_ms: i64,
        system: Option<&str>,
    ) -> Result<&'static Body, FixError> {
        let a = atlas();
        let mut systems: Vec<&str> = a.bodies.iter().map(|b| b.system.as_str()).collect();
        let first = self
            .dest
            .as_ref()
            .and_then(|d| a.body(&d.body))
            .map(|b| b.system.as_str());
        systems.sort_unstable();
        systems.dedup();
        systems.sort_by_key(|s| (Some(*s) != first, Some(*s) != system));
        let body = systems
            .iter()
            .find_map(|s| host_of(pos, s, &a.bodies))
            .ok_or(FixError::NoBody)?;
        let local = self
            .clock
            .to_local(body, pos, at_ms)
            .ok_or(FixError::NoTurn)?;
        self.fix = Some(Fix {
            pos,
            body,
            track: Track::new(local, body.radius, at_ms),
            unseen: false,
        });
        self.lost = None;
        Ok(body)
    }

    /// A telemetry reading at `at_ms`.
    pub fn reading(&mut self, at_ms: i64, r: Reading) {
        self.notice(at_ms);
        self.seen = Some((at_ms, r));
        let Some(fix) = &mut self.fix else {
            return;
        };
        fix.track.motion(
            at_ms,
            match r {
                Reading::Ship(m) => m,
                Reading::OnFoot => Motion {
                    heading: 0.0,
                    speed: 0.0,
                    vertical: 0.0,
                },
            },
        );
    }

    /// Marks the fix as unseen when telemetry was away too long.
    fn notice(&mut self, now_ms: i64) {
        let seen = self.seen.map_or(i64::MIN, |(t, _)| t);
        if let Some(f) = &mut self.fix {
            f.unseen |= now_ms - f.track.fix_ms().max(seen) > UNSEEN_MS;
        }
    }

    /// The pilot is somewhere else now: the fix goes. A fix made just before the news stays.
    pub fn lose(&mut self, why: Lost, at_ms: i64) {
        if self
            .fix
            .take_if(|f| at_ms - f.track.fix_ms() >= LATE_MS)
            .is_some()
        {
            self.lost = Some(why);
        }
    }

    /// Forgets where the pilot is.
    pub fn forget_fix(&mut self) {
        self.fix = None;
        self.lost = None;
    }

    /// "I am here": the pilot made the last fix standing at `place` and has not moved. Corrects the
    /// body's turn and returns how many degrees it moved.
    pub fn here(&mut self, place: &Destination, now_ms: i64) -> Result<f64, HereError> {
        self.notice(now_ms);
        let quality = self.quality();
        let fix = self
            .fix
            .as_mut()
            .filter(|_| quality == Some(Quality::Fix))
            .ok_or(HereError::NoFix)?;
        if fix.body.id != place.body {
            return Err(HereError::OtherBody);
        }
        let at_ms = fix.track.fix_ms();
        let moved = self
            .clock
            .correct(fix.body, place.loc, fix.pos, at_ms)
            .map_err(HereError::Correct)?;
        if let Some(local) = self.clock.to_local(fix.body, fix.pos, at_ms) {
            fix.track = Track::new(local, fix.body.radius, at_ms);
            // The readings since are lost with the old track: count from now.
            if let Some((t, Reading::Ship(m))) = self.seen {
                fix.track.motion(t, m);
            }
        }
        Ok(moved)
    }

    /// Back to the plain clock for one body; whether it had a correction. The fix goes with it.
    pub fn forget_correction(&mut self, body: &str) -> bool {
        let had = self.clock.forget(body);
        if had && self.fix.as_ref().is_some_and(|f| f.body.id == body) {
            self.forget_fix();
        }
        had
    }

    pub fn corrections(&self) -> &BTreeMap<String, f64> {
        self.clock.corrections()
    }

    fn quality(&self) -> Option<Quality> {
        self.fix.as_ref().map(|f| {
            if f.unseen {
                Quality::Poor
            } else {
                f.track.quality()
            }
        })
    }

    /// Everything a card shows at `now_ms`. Coming within the stop distance ends guidance, as "End
    /// guidance" does, and says where ([`View::arrived`]): only on a real position (a fix, or an
    /// estimate from it that is still good; never a poor one), and only after the way was seen
    /// longer than that distance since the destination was picked. A destination picked from
    /// within it is guided as any other (the way, then "You are there" within [`ARRIVED_M`]) until
    /// the player has been outside the stop distance once; coming back within it then ends it.
    pub fn view(&mut self, now_ms: i64) -> View {
        let v = self.look(now_ms);
        let real = v.you.as_ref().is_some_and(|y| y.quality != Quality::Poor);
        let (Some(w), Some(stop), true) = (v.way, self.stop, real) else {
            return v;
        };
        if w.straight() > stop {
            self.armed = true;
            return v;
        }
        if !self.armed {
            return v;
        }
        self.arrived = self.dest.take().map(|d| d.name);
        self.armed = false;
        self.look(now_ms)
    }

    fn look(&mut self, now_ms: i64) -> View {
        self.notice(now_ms);
        let you = self
            .fix
            .as_ref()
            .zip(self.quality())
            .map(|(f, quality)| You {
                body: f.body,
                loc: f.track.at(),
                fix_ms: f.track.fix_ms(),
                quality,
            });
        let motion = self.seen.and_then(|(t, r)| match r {
            Reading::Ship(m) if (0..=WATCHED_MS).contains(&(now_ms - t)) => Some(m),
            _ => None,
        });
        let heading = motion.map(|m| m.heading).filter(|h| h.is_finite());
        let speed = motion.map(|m| m.ground_speed()).filter(|v| v.is_finite());
        let way = you
            .as_ref()
            .zip(self.dest.as_ref())
            .filter(|(y, d)| y.body.id == d.body)
            .and_then(|(y, d)| guide(y.loc, d.loc, y.body.radius))
            .map(|g| Way {
                distance: g.distance,
                bearing: g.bearing,
                turn: heading.and_then(|h| g.turn(h)),
                eta: heading.zip(speed).and_then(|(h, v)| g.eta(h, v)),
                climb: g.climb,
            });
        let step = match (&self.dest, &you, &way) {
            (None, ..) => Step::Pick,
            (_, None, _) => Step::Locate,
            (_, Some(_), None) => Step::Travel,
            (_, Some(y), _) if y.quality == Quality::Poor => Step::Again,
            (.., Some(w)) if w.straight() <= ARRIVED_M => Step::Arrived,
            _ => Step::Fly,
        };
        let near = you
            .as_ref()
            .map(|y| near(atlas(), y, self.dest.as_ref()))
            .unwrap_or_default();
        View {
            dest: self.dest.clone(),
            arrived: self.arrived.clone(),
            you,
            lost: self.lost,
            way,
            heading,
            speed,
            step,
            near,
        }
    }
}

/// The nearest places of the body, without the destination and those the pilot stands on.
fn near(a: &'static Atlas, you: &You, dest: Option<&Destination>) -> Vec<Near> {
    let mut out: Vec<Near> = a
        .places
        .iter()
        .filter(|p| a.bodies.get(p.body).is_some_and(|b| b.id == you.body.id))
        .filter(|p| !dest.is_some_and(|d| d.name == p.name && d.loc.distance(p.loc) < 1.0))
        .filter_map(|p| {
            let g = guide(you.loc, p.loc, you.body.radius)?;
            Some(Near {
                name: &p.name,
                kind: &p.kind,
                distance: g.distance,
                bearing: g.bearing?,
            })
        })
        .collect();
    if out.len() > NEAR {
        out.select_nth_unstable_by(NEAR, |a, b| a.distance.total_cmp(&b.distance));
        out.truncate(NEAR);
    }
    out.sort_by(|a, b| a.distance.total_cmp(&b.distance));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guide::step;

    const T: i64 = 1_794_687_000_000;

    fn nyx() -> &'static Body {
        atlas().body("Nyx1").unwrap()
    }

    fn dest() -> Destination {
        let a = atlas();
        let p = a
            .places
            .iter()
            .find(|p| a.bodies[p.body].id == "Nyx1" && p.kind == "guildhall")
            .unwrap();
        Destination {
            body: "Nyx1".into(),
            name: p.name.clone(),
            loc: p.loc,
        }
    }

    /// What `/showlocation` says `metres` south of the destination, 1 km up.
    fn south(metres: f64, at_ms: i64) -> Vec3 {
        south_up(metres, 1_000.0, at_ms)
    }

    /// What `/showlocation` says `metres` south of the destination, `up` metres higher.
    fn south_up(metres: f64, up: f64, at_ms: i64) -> Vec3 {
        let b = nyx();
        let local = step(dest().loc, b.radius, 180.0, metres, up);
        Clock::default().to_system(b, local, at_ms).unwrap()
    }

    fn ship(heading: f64, speed: f64) -> Reading {
        Reading::Ship(Motion {
            heading,
            speed,
            vertical: 0.0,
        })
    }

    fn started() -> Live {
        let mut l = Live::default();
        assert!(l.set_dest(Some(dest())));
        assert_eq!(l.fix(south(100_000.0, T), T, None).unwrap().id, "Nyx1");
        l
    }

    #[test]
    fn the_steps_follow_what_is_known() {
        let mut l = Live::default();
        assert_eq!(l.view(T).step, Step::Pick);
        l.set_dest(Some(dest()));
        assert_eq!(l.view(T).step, Step::Locate);
        l.fix(south(100_000.0, T), T, None).unwrap();
        assert_eq!(l.view(T).step, Step::Fly);
        l.fix(south(200.0, T), T, None).unwrap();
        // Seen 100 km off, now within 2 km: guidance ends by itself.
        let v = l.view(T);
        assert_eq!(
            (v.step, v.dest, v.arrived),
            (Step::Pick, None, Some(dest().name))
        );
        l.set_dest(Some(dest()));
        assert_eq!(l.view(T).arrived, None, "a new destination forgets it");
        // Picked from within 2 km (1.02 km in a line): guided as any other, and it stays.
        let v = l.view(T);
        assert_eq!(v.step, Step::Fly);
        assert!(v.way.is_some_and(|w| w.bearing.is_some()), "{v:?}");
        assert_eq!(l.view(T + 1_000).dest, Some(dest()));
        let arial = atlas().body("Stanton1a").unwrap();
        l.set_dest(Some(Destination {
            body: arial.id.clone(),
            name: "Somewhere".into(),
            loc: Vec3::new(arial.radius, 0.0, 0.0),
        }));
        let v = l.view(T);
        assert_eq!((v.step, v.way), (Step::Travel, None));
    }

    /// The fix's height is 1 km over the place: `south(m)` is `hypot(m, 1000)` away in a line.
    fn arrives(l: &mut Live, metres: f64, at: i64) -> bool {
        l.fix(south(metres, at), at, None).unwrap();
        l.view(at).arrived.is_some()
    }

    #[test]
    fn guidance_stops_by_itself_within_the_stop_distance_in_a_straight_line() {
        assert_eq!(Live::default().stop(), Some(STOP_M));
        assert_eq!((STOP_M, ARRIVED_M), (2_000.0, 500.0));
        let mut l = started();
        l.view(T);
        // 1.8 km along the ground and 1 km down: 2.06 km in a line, not yet.
        assert!(!arrives(&mut l, 1_800.0, T));
        assert!(arrives(&mut l, 1_600.0, T), "1.89 km in a line");
        assert_eq!(l.dest(), None);
        // Another distance, live.
        for (stop, metres, ends) in [
            (Some(5_000.0), 4_000.0, true),
            (Some(500.0), 1_000.0, false),
            (None, 100.0, false),
        ] {
            let mut l = started();
            l.set_stop(stop);
            l.view(T);
            assert_eq!(arrives(&mut l, metres, T), ends, "{stop:?} at {metres}");
        }
        let mut l = started();
        l.set_stop(Some(f64::NAN));
        assert_eq!(l.stop(), None, "nonsense is Off");
    }

    /// Off: the way all the way in, "You are there" only within 500 m in a straight line (still
    /// with the way), and guidance never ends by itself.
    #[test]
    fn off_guides_all_the_way_in_and_says_there_within_500_m() {
        let mut l = started();
        l.set_stop(None);
        l.view(T);
        // 1.5 km out on the ground, and 100 m over the place 1 km up: still guided.
        for (metres, up) in [(1_500.0, 0.0), (100.0, 1_000.0)] {
            l.fix(south_up(metres, up, T), T, None).unwrap();
            let v = l.view(T);
            assert_eq!(v.step, Step::Fly, "{metres} m, {up} m up");
            let w = v.way.unwrap();
            assert!(w.bearing.is_some() && w.distance > 50.0, "{w:?}");
        }
        // 400 m out on the ground: there, the way still given; it never ends by itself.
        for at in [T, T + 10_000] {
            l.fix(south_up(400.0, 0.0, at), at, None).unwrap();
            let v = l.view(at);
            assert_eq!((v.step, v.arrived.as_ref()), (Step::Arrived, None));
            assert!(v.way.is_some() && v.dest.is_some());
        }
        // The same with a stop distance under it: ends there first.
        let mut l = started();
        l.set_stop(Some(2_000.0));
        l.view(T);
        l.fix(south_up(1_900.0, 0.0, T), T, None).unwrap();
        let v = l.view(T);
        assert_eq!((v.step, v.arrived), (Step::Pick, Some(dest().name)));
    }

    #[test]
    fn a_poor_position_never_arrives() {
        let mut l = started();
        l.view(T);
        l.fix(south(500.0, T), T, None).unwrap();
        // Telemetry away for over a minute: the fix is poor, whatever it says.
        let late = T + UNSEEN_MS + 1_000;
        let v = l.view(late);
        assert_eq!((v.step, v.arrived.is_some()), (Step::Again, false));
        assert!(l.dest().is_some());
        // A new fix there: real again, and it arrives.
        assert!(arrives(&mut l, 500.0, late));
    }

    /// Picked from within the stop distance (2 km, and 5 km): full guidance (bearing, distance)
    /// and "You are there" within 500 m, never ended, until the player has been outside it once;
    /// coming back within it then ends guidance.
    #[test]
    fn a_destination_picked_close_by_is_guided_until_seen_farther_once() {
        for stop in [STOP_M, 5_000.0] {
            let mut l = Live::default();
            l.set_stop(Some(stop));
            l.set_dest(Some(dest()));
            l.fix(south_up(1_500.0, 0.0, T), T, None).unwrap();
            let v = l.view(T);
            assert_eq!((v.step, v.arrived.as_ref()), (Step::Fly, None), "{stop}");
            let w = v.way.unwrap();
            assert!(
                (w.distance - 1_500.0).abs() < 5.0 && w.bearing.is_some(),
                "{w:?}"
            );
            l.fix(south_up(300.0, 0.0, T + 10_000), T + 10_000, None)
                .unwrap();
            let v = l.view(T + 10_000);
            assert_eq!((v.step, v.dest.is_some()), (Step::Arrived, true), "{stop}");
            assert!(v.way.is_some());
            assert!(
                !arrives(&mut l, stop + 1_000.0, T + 20_000),
                "farther: armed"
            );
            assert!(arrives(&mut l, 300.0, T + 30_000), "{stop}");
        }
    }

    #[test]
    fn a_fix_gives_distance_and_bearing_and_no_turn_without_telemetry() {
        let v = started().view(T);
        let w = v.way.unwrap();
        assert!((w.distance - 100_000.0).abs() < 5.0, "{w:?}");
        let b = w.bearing.unwrap();
        assert!(b.min(360.0 - b) < 1.0, "{w:?}");
        assert!((w.climb + 1_000.0).abs() < 5.0, "{w:?}");
        assert_eq!(
            (w.turn, w.eta, v.heading, v.speed),
            (None, None, None, None)
        );
        assert_eq!(v.you.unwrap().quality, Quality::Fix);
        assert_eq!(v.near.len(), NEAR);
        assert!(v.near.is_sorted_by(|a, b| a.distance <= b.distance));
    }

    #[test]
    fn telemetry_moves_the_point_and_gives_turn_and_time() {
        let mut l = started();
        for s in 0..=100 {
            l.reading(T + s * 1_000, ship(0.0, 500.0));
        }
        let v = l.view(T + 100_000);
        let w = v.way.unwrap();
        assert!((w.distance - 50_000.0).abs() < 50.0, "{w:?}");
        assert!(w.turn.unwrap().abs() < 1.0, "{w:?}");
        assert!((w.eta.unwrap() - 100.0).abs() < 1.0, "{w:?}");
        assert_eq!(v.you.unwrap().quality, Quality::Estimate);
        // Turned right by 30 degrees: 30 to the left now.
        l.reading(T + 101_000, ship(30.0, 500.0));
        let turn = l.view(T + 101_000).way.unwrap().turn.unwrap();
        assert!((turn + 30.0).abs() < 1.0, "{turn}");
    }

    #[test]
    fn telemetry_that_goes_away_takes_the_turn_with_it() {
        let mut l = started();
        l.reading(T + 1_000, ship(0.0, 200.0));
        assert!(l.view(T + 1_000).way.unwrap().turn.is_some());
        let v = l.view(T + 1_000 + WATCHED_MS + 1);
        let w = v.way.unwrap();
        assert_eq!((w.turn, w.eta, v.heading), (None, None, None));
        // And after a while nobody knows where the pilot is, whatever telemetry says later.
        let late = T + 1_000 + UNSEEN_MS + 1;
        assert_eq!(l.view(late).step, Step::Again);
        l.reading(late, ship(0.0, 0.0));
        assert_eq!(l.view(late).you.unwrap().quality, Quality::Poor);
    }

    #[test]
    fn a_jump_and_a_respawn_drop_the_fix_and_say_why() {
        let mut l = started();
        // The news of the arrival comes after the fix made there.
        l.lose(Lost::Jump, T + 500);
        assert!(l.view(T + 500).you.is_some());
        l.lose(Lost::Respawn, T + 10_000);
        let v = l.view(T + 10_000);
        assert_eq!(
            (v.you, v.lost, v.step),
            (None, Some(Lost::Respawn), Step::Locate)
        );
        assert!(v.near.is_empty() && v.dest.is_some());
        l.fix(south(1_000.0, T + 11_000), T + 11_000, None).unwrap();
        assert_eq!(l.view(T + 11_000).lost, None);
    }

    #[test]
    fn i_am_here_corrects_the_body_and_moves_the_fix_there() {
        let mut l = Live::default();
        let d = dest();
        l.set_dest(Some(d.clone()));
        // Kept on to see the way after the correction (with a stop distance it would end there).
        l.set_stop(None);
        assert_eq!(l.here(&d, T), Err(HereError::NoFix));
        // The planet has turned 0.2 degrees farther than the clock says.
        let real = d.loc.rotate_z(0.2);
        let pos = Clock::default().to_system(nyx(), real, T).unwrap();
        l.fix(pos, T, None).unwrap();
        let off = l.view(T).way.unwrap().distance;
        assert!(off > 1_000.0, "{off}");
        let moved = l.here(&d, T + 5_000).unwrap();
        assert!((moved - 0.2).abs() < 1e-6, "{moved}");
        let v = l.view(T + 5_000);
        assert!(v.way.unwrap().distance < 1.0);
        assert_eq!(v.step, Step::Arrived);
        assert_eq!(l.corrections().len(), 1);
        assert!(l.forget_correction("Nyx1") && !l.forget_correction("Nyx1"));
        assert_eq!(l.view(T + 5_000).you, None);
    }

    #[test]
    fn i_am_here_needs_a_fix_made_at_the_place() {
        let d = dest();
        let mut l = started();
        assert_eq!(
            l.here(&d, T),
            Err(HereError::Correct(CorrectError::NotThere))
        );
        // Flown since: the fix is no longer where the pilot is.
        for s in 0..=2 {
            l.reading(T + s * 1_000, ship(0.0, 500.0));
        }
        assert_eq!(l.here(&d, T + 2_000), Err(HereError::NoFix));
        let mut other = dest();
        other.body = "Stanton1".into();
        let mut l = started();
        assert_eq!(l.here(&other, T), Err(HereError::OtherBody));
        assert!(l.corrections().is_empty());
    }

    #[test]
    fn what_is_nowhere_is_refused() {
        let mut l = Live::default();
        assert_eq!(
            l.fix(Vec3::new(1.0, 2.0, 3.0), T, None),
            Err(FixError::NoBody)
        );
        for (body, loc) in [
            ("Nowhere", Vec3::new(1e6, 0.0, 0.0)),
            ("Nyx1", Vec3::new(f64::NAN, 0.0, 0.0)),
            ("Nyx1", Vec3::new(1e12, 0.0, 0.0)),
        ] {
            assert!(!l.set_dest(Some(Destination {
                body: body.into(),
                name: String::new(),
                loc,
            })));
        }
        assert_eq!(l.dest(), None);
    }

    /// No two systems' zones share a spot today, so the order of systems decides nothing yet.
    #[test]
    fn a_line_finds_its_system_by_itself() {
        let a = atlas();
        for b in &a.bodies {
            let mut l = Live::default();
            let pos = Clock::default()
                .to_system(b, Vec3::new(0.0, b.radius, 1_000.0), T)
                .unwrap();
            assert_eq!(l.fix(pos, T, None).unwrap().id, b.id);
        }
    }
}
