//! Joystick slots on the mock backend: the real comparison over made-up files, one per state of
//! the page ([`SCENES`]; also the samples the browser mock shows with `?joysticks=`). Made-up
//! stick names, product ids and binds only.

use std::sync::{Mutex, MutexGuard, PoisonError};

use super::joysticks::{JoystickBackend, JoystickRead};
use super::mock::MockBackend;
use super::types::*;
use crate::joysticks::actionmaps::{Table, TableError};
use crate::joysticks::flight::{Input, Move, Row, Way};
use crate::joysticks::gamelog::Session;
use crate::joysticks::order::{self, Facts, Saved};
use crate::joysticks::{Stick, mark};

/// 2026-11-14T20:10:00Z, the mock's own evening.
const START_S: i64 = 1_794_687_000;

const LEFT: usize = 0;
const RIGHT: usize = 1;
const PEDALS: usize = 2;
const BOX: usize = 3;
const THROTTLE: usize = 4;
/// Name, product id, binds.
const STICKS: [(&str, &str, u32); 5] = [
    ("Example Grip Left", "00011D50", 128),
    ("Example Grip Right", "00021D50", 94),
    ("Example Rudder Pedals", "00031D50", 3),
    ("Example Button Box", "00041D50", 27),
    ("Example Throttle", "00051D50", 41),
];

/// Every state of the page, by the name `?joysticks=` takes.
pub const SCENES: &[&str] = &[
    "none",
    "same",
    "moved",
    "ring",
    "followed",
    "bindsmoved",
    "strays",
    "justmoved",
    "closed",
    "twins",
    "fewbinds",
    "unclear",
    "missing",
    "unplugged",
    "duplicate",
    "new",
    "nofile",
    "badfile",
    "profiles",
    "nolog",
    "nosticks",
    "oldlog",
];

fn stick(n: usize) -> Stick {
    Stick {
        name: STICKS[n].0.into(),
        guid: format!("{}-0000-0000-0000-504944564944", STICKS[n].1),
    }
}

fn slots(sticks: &[usize]) -> impl Iterator<Item = (u32, usize)> + '_ {
    sticks.iter().enumerate().map(|(i, n)| (i as u32 + 1, *n))
}

/// Slot i+1 names `sticks[i]` and holds the binds of `held[i]`.
fn table(sticks: &[usize], held: &[usize]) -> Table {
    Table {
        sticks: slots(sticks).map(|(s, n)| (s, stick(n))).collect(),
        counts: slots(held).map(|(s, n)| (s, STICKS[n].2)).collect(),
        marks: slots(held)
            .map(|(s, n)| {
                let binds = 0..STICKS[n].2;
                (
                    s,
                    binds
                        .map(|i| mark(&[STICKS[n].1, &i.to_string()]))
                        .collect(),
                )
            })
            .collect(),
        flight: flight(),
    }
}

/// Pitch and yaw as the game has them, roll and up/down made on js2, left/right on the game's
/// own hat, and nothing on a stick for the throttle.
fn flight() -> Vec<Row> {
    let on = |slot: u32, input: &str, way: Option<Way>, game_default: bool| Input {
        slot,
        input: input.into(),
        way,
        inverted: false,
        saturation: None,
        game_default,
    };
    let row = |mv: Move, inputs: Vec<Input>| Row { mv, inputs };
    vec![
        row(Move::Pitch, vec![on(1, "y", None, true)]),
        row(
            Move::Yaw,
            vec![Input {
                saturation: Some(85),
                ..on(1, "x", None, true)
            }],
        ),
        row(Move::Roll, vec![on(2, "x", None, false)]),
        row(
            Move::StrafeLateral,
            vec![
                on(1, "hat1_left", Some(Way::Low), true),
                on(1, "hat1_right", Some(Way::High), true),
            ],
        ),
        row(
            Move::StrafeVertical,
            vec![Input {
                inverted: true,
                ..on(2, "rotz", None, false)
            }],
        ),
        row(Move::Throttle, vec![]),
    ]
}

fn session(sticks: &[usize]) -> Session {
    Session {
        start_ms: START_S * 1000,
        end_ms: (START_S + 1800) * 1000,
        sticks: slots(sticks).map(|(s, n)| (s, stick(n))).collect(),
    }
}

/// The game runs with `now` in its slots and saved its controls in this session, with the binds
/// of `held`.
fn playing(now: &[usize], held: &[usize]) -> Facts {
    Facts {
        table: Some(Ok(table(now, held))),
        table_ms: Some((START_S + 600) * 1000),
        session: Some(session(now)),
        running: true,
        saved: None,
    }
}

fn good(sticks: &[usize]) -> Option<Saved> {
    let two_days = 2 * 86_400;
    order::save(&playing(sticks, sticks), START_S as u64 - two_days)
}

/// The made-up files of a scene; an unknown name is the first one.
pub fn scene(name: &str) -> Facts {
    const HOME: [usize; 4] = [LEFT, RIGHT, PEDALS, BOX];
    let with = |now: &[usize], held: &[usize]| Facts {
        saved: good(&HOME),
        ..playing(now, held)
    };
    let trade = [RIGHT, LEFT, PEDALS, BOX];
    let moved = with(&trade, &HOME);
    match name {
        "same" => with(&HOME, &HOME),
        "moved" => moved,
        "ring" => with(&[BOX, LEFT, PEDALS, RIGHT], &HOME),
        "followed" => with(&trade, &trade),
        "bindsmoved" => with(&HOME, &trade),
        // The game has just started: its file is from before.
        "justmoved" => Facts {
            session: Some(session(&trade)),
            table_ms: Some((START_S - 86_400) * 1000),
            ..with(&HOME, &HOME)
        },
        "closed" => Facts {
            running: false,
            ..moved
        },
        "twins" => {
            let before = [LEFT, LEFT, PEDALS];
            Facts {
                saved: good(&before),
                ..playing(&[PEDALS, LEFT, LEFT], &before)
            }
        }
        "fewbinds" => {
            let mut f = with(&HOME, &HOME);
            let few = |s: &mut std::collections::BTreeSet<u32>| {
                *s = s.iter().copied().take(1).collect();
            };
            f.session = Some(session(&trade));
            if let Some(Ok(t)) = &mut f.table {
                t.sticks = session(&trade).sticks;
                t.marks.values_mut().for_each(few);
                t.counts.values_mut().for_each(|n| *n = 1);
            }
            if let Some(s) = &mut f.saved {
                s.slots.iter_mut().for_each(|s| few(&mut s.marks));
            }
            f
        }
        "unclear" => with(&trade, &[THROTTLE, THROTTLE, PEDALS, BOX]),
        "strays" => {
            let mut f = with(&HOME, &HOME);
            if let Some(Ok(t)) = &mut f.table {
                t.counts.insert(7, 12);
            }
            f
        }
        "unplugged" => with(&[LEFT, RIGHT, PEDALS], &HOME),
        "missing" => with(&[LEFT, PEDALS, BOX], &HOME),
        "duplicate" => with(&[LEFT, RIGHT, LEFT, RIGHT, PEDALS, PEDALS, BOX], &HOME),
        "new" => with(&[THROTTLE, LEFT, RIGHT, PEDALS, BOX], &HOME),
        "nofile" => Facts {
            table: None,
            table_ms: None,
            ..moved
        },
        "badfile" => Facts {
            table: Some(Err(TableError::Unreadable)),
            ..moved
        },
        "profiles" => Facts {
            table: Some(Err(TableError::Profiles)),
            ..moved
        },
        "nolog" => Facts {
            session: None,
            running: false,
            ..moved
        },
        "nosticks" => Facts {
            session: Some(session(&[])),
            running: false,
            ..moved
        },
        "oldlog" => Facts {
            table_ms: Some((START_S + 86_400) * 1000),
            running: false,
            ..moved
        },
        _ => playing(&HOME, &HOME),
    }
}

/// The plugin's switch (off, as in a new config) and the files it would read.
#[derive(Default)]
pub struct MockJoysticks {
    on: Mutex<bool>,
    facts: Mutex<Option<Facts>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl MockBackend {
    /// Shows the files of a scene from now on.
    pub fn set_joystick_scene(&self, name: &str) {
        *lock(&self.joysticks.facts) = Some(scene(name));
    }
}

impl JoystickBackend for MockBackend {
    fn joysticks_switch(&self) -> bool {
        *lock(&self.joysticks.on)
    }

    fn joysticks_set_switch(&self, on: bool) -> CmdResult<()> {
        *lock(&self.joysticks.on) = on;
        Ok(())
    }

    fn joysticks_read(&self, ch: &ChannelRef) -> CmdResult<JoystickRead> {
        if !self.has_channel(ch) {
            return Err(AppError::new(ErrorCode::NotFound, "No such channel."));
        }
        let facts = lock(&self.joysticks.facts)
            .get_or_insert_with(|| scene("none"))
            .clone();
        Ok(JoystickRead {
            facts,
            saved_unreadable: false,
        })
    }

    fn joysticks_write_saved(&self, _ch: &ChannelRef, saved: &Saved) -> CmdResult<()> {
        if let Some(f) = lock(&self.joysticks.facts).as_mut() {
            f.saved = Some(saved.clone());
        }
        Ok(())
    }
}
