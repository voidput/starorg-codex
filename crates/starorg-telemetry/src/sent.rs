//! What this app itself last sent for the switches the game does not report: the doors, their
//! locks and VTOL (`control.sent.*`, spec: `docs/plans/specs/v2-panel-designer.md`, "Two-way
//! button").
//!
//! It is what was sent, never what is so: a door opened by hand or with the keyboard is not seen
//! here. So it is kept for as short as it can hold: one seat of one vehicle on one stream. Leaving
//! the seat, another vehicle, a gap in the stream, its end and the app's start all forget it.
//!
//! Pure: no clock, no lock. One [`LastSent`] per stream, in the app's signal feed.

use crate::context::Mode;
use crate::frames::Frame;
use crate::trigger::TriggerStatus;

/// What one action does to a switch kept here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Does {
    Set(bool),
    /// A blind toggle: where it leads is not known.
    Flip,
}

/// The switches in the order of [`Sent`]'s values: the signal, its key for on and for off, and the
/// actions. The ids and keys equal the action-state map's (a test holds them together).
pub(crate) struct Switch {
    pub signal: &'static str,
    pub on: &'static str,
    pub off: &'static str,
    pub set_on: &'static str,
    pub set_off: &'static str,
    pub toggle: &'static str,
}

/// The signal's key while nothing was sent from this seat.
pub(crate) const NONE: &str = "NONE";

pub(crate) const SWITCHES: [Switch; 3] = [
    Switch {
        signal: "control.sent.doors",
        on: "OPEN",
        off: "CLOSED",
        set_on: "v_open_all_doors",
        set_off: "v_close_all_doors",
        toggle: "v_toggle_all_doors",
    },
    Switch {
        signal: "control.sent.door_locks",
        on: "LOCKED",
        off: "UNLOCKED",
        set_on: "v_lock_all_doors",
        set_off: "v_unlock_all_doors",
        toggle: "v_toggle_all_doorlocks",
    },
    Switch {
        signal: "control.sent.vtol",
        on: "ON",
        off: "OFF",
        set_on: "v_vtol_on",
        set_off: "v_vtol_off",
        toggle: "v_vtol_toggle",
    },
];

fn find(action: &str) -> Option<(usize, Does)> {
    SWITCHES.iter().enumerate().find_map(|(i, s)| {
        let does = match action {
            a if a == s.set_on => Does::Set(true),
            a if a == s.set_off => Does::Set(false),
            a if a == s.toggle => Does::Flip,
            _ => return None,
        };
        Some((i, does))
    })
}

/// What was last sent, by switch (the order of `SWITCHES`); `None`: nothing from this seat.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Sent(pub(crate) [Option<bool>; SWITCHES.len()]);

/// The seat the player is in: the vehicle's entity name (memory only, never shown), the role and
/// the seat's name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seat {
    pub vehicle: String,
    pub role: &'static str,
    pub seat: Option<String>,
}

impl Seat {
    /// The seat of a frame: none as soon as the frame has no vehicle, although `mode` (the
    /// committed context) waits a moment.
    pub fn of(frame: &Frame, mode: Mode) -> Option<Seat> {
        if !matches!(mode, Mode::Pilot | Mode::Gunner | Mode::Crew) {
            return None;
        }
        let state = frame.raw.get("vehicle")?.get("state")?;
        let name = |k: &str| {
            state
                .get(k)
                .and_then(serde_json::Value::as_str)
                .filter(|s| !s.is_empty())
        };
        Some(Seat {
            vehicle: name("name").or_else(|| name("class_name"))?.to_owned(),
            role: mode.as_str(),
            seat: frame.snapshot.actor.seat.clone(),
        })
    }
}

/// A press that is on its way, as [`LastSent::begin`] gave it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ticket(u64);

#[derive(Debug, Clone, Default)]
pub struct LastSent {
    seat: Option<Seat>,
    /// Goes up whenever everything is forgotten: a press begun before is not recorded after.
    turn: u64,
    sent: Sent,
}

impl LastSent {
    /// The seat of this frame (`None`: in none). Another one forgets what was sent.
    pub fn step(&mut self, seat: Option<Seat>) -> Sent {
        if seat != self.seat {
            self.forget();
            self.seat = seat;
        }
        self.sent
    }

    /// The stream has a gap, ends or begins: forgotten, the seat too.
    pub fn forget(&mut self) {
        self.seat = None;
        self.sent = Sent::default();
        self.turn += 1;
    }

    /// Before a press is sent; `None` for an action of no switch kept here, or in no seat.
    pub fn begin(&self, action: &str) -> Option<Ticket> {
        (self.seat.is_some() && find(action).is_some()).then_some(Ticket(self.turn))
    }

    /// The answer to that press; `None`: none came, so the game may or may not have done it (an
    /// answer without a clear word counts the same).
    /// True when what is kept changed.
    pub fn answer(&mut self, ticket: Ticket, action: &str, status: Option<&TriggerStatus>) -> bool {
        let Some((i, does)) = find(action).filter(|_| ticket.0 == self.turn) else {
            return false;
        };
        let now = match (status, does) {
            (Some(TriggerStatus::Ok), Does::Set(on)) => Some(on),
            // Not known any more: a blind toggle, or a press with no answer.
            (Some(TriggerStatus::Ok), Does::Flip)
            | (Some(TriggerStatus::Unspecified | TriggerStatus::Other(_)) | None, _) => None,
            // The game did not do it: as before.
            (Some(_), _) => return false,
        };
        std::mem::replace(&mut self.sent.0[i], now) != now
    }

    pub fn sent(&self) -> Sent {
        self.sent
    }

    /// The last frame had the player in a seat.
    pub fn seated(&self) -> bool {
        self.seat.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::embedded;

    fn seat(vehicle: &str, role: &'static str) -> Option<Seat> {
        Some(Seat {
            vehicle: vehicle.into(),
            role,
            seat: Some("Pilot".into()),
        })
    }

    fn press(l: &mut LastSent, action: &str, status: Option<TriggerStatus>) -> bool {
        let t = l.begin(action).expect("a switch kept here");
        l.answer(t, action, status.as_ref())
    }

    fn seated() -> LastSent {
        let mut l = LastSent::default();
        l.step(seat("TEST_Ship_100000000001", "pilot"));
        l
    }

    #[test]
    fn the_switches_are_the_maps_and_none_is_one_the_game_confirms() {
        let map = &embedded().map;
        for s in &SWITCHES {
            let g = map
                .groups
                .iter()
                .find(|g| g.actions.iter().any(|(id, _)| id == s.set_on))
                .unwrap();
            assert!(
                !g.verified,
                "{}: read the game's own state instead",
                s.signal
            );
            for a in [s.set_on, s.set_off, s.toggle] {
                assert!(g.actions.iter().any(|(id, _)| id == a), "{a}");
            }
        }
    }

    #[test]
    fn a_press_counts_once_the_game_took_it() {
        let mut l = seated();
        assert_eq!(l.sent(), Sent::default());
        assert!(press(&mut l, "v_open_all_doors", Some(TriggerStatus::Ok)));
        assert_eq!(l.sent().0, [Some(true), None, None]);
        // The same seat in the next frame keeps it.
        assert_eq!(
            l.step(seat("TEST_Ship_100000000001", "pilot")).0,
            [Some(true), None, None]
        );
        // Refused or failed in the game: as before.
        for s in [TriggerStatus::Failed, TriggerStatus::MapInactive] {
            assert!(!press(&mut l, "v_close_all_doors", Some(s)));
        }
        assert_eq!(l.sent().0[0], Some(true));
        assert!(press(&mut l, "v_close_all_doors", Some(TriggerStatus::Ok)));
        assert!(press(&mut l, "v_lock_all_doors", Some(TriggerStatus::Ok)));
        assert!(press(&mut l, "v_vtol_off", Some(TriggerStatus::Ok)));
        assert_eq!(l.sent().0, [Some(false), Some(true), Some(false)]);
    }

    #[test]
    fn a_blind_toggle_and_a_lost_answer_make_it_unknown() {
        let mut l = seated();
        press(&mut l, "v_open_all_doors", Some(TriggerStatus::Ok));
        press(&mut l, "v_lock_all_doors", Some(TriggerStatus::Ok));
        assert!(press(&mut l, "v_toggle_all_doors", Some(TriggerStatus::Ok)));
        assert_eq!(l.sent().0, [None, Some(true), None]);
        assert!(press(&mut l, "v_unlock_all_doors", None));
        assert_eq!(l.sent(), Sent::default());
    }

    #[test]
    fn another_ship_another_seat_no_seat_and_a_gap_forget_it() {
        let away: [fn(&mut LastSent); 5] = [
            |l| {
                l.step(seat("TEST_Ship_100000000002", "pilot"));
            },
            |l| {
                l.step(seat("TEST_Ship_100000000001", "gunner"));
            },
            |l| {
                l.step(None);
            },
            LastSent::forget,
            |l| {
                // Back in the same seat after standing up.
                l.step(None);
                l.step(seat("TEST_Ship_100000000001", "pilot"));
            },
        ];
        for go in away {
            let mut l = seated();
            press(&mut l, "v_open_all_doors", Some(TriggerStatus::Ok));
            let late = l.begin("v_close_all_doors").unwrap();
            go(&mut l);
            assert_eq!(l.sent(), Sent::default());
            // The answer to a press begun before is not of this seat.
            assert!(!l.answer(late, "v_close_all_doors", Some(&TriggerStatus::Ok)));
            assert_eq!(l.sent(), Sent::default());
        }
    }

    #[test]
    fn nothing_is_kept_in_no_seat_or_for_another_action() {
        assert_eq!(LastSent::default().begin("v_open_all_doors"), None);
        assert_eq!(seated().begin("v_lights_on"), None);
    }
}
