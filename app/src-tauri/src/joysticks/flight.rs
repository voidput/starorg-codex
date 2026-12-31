//! What moves the ship, per joystick slot, out of the game's saved controls (read by
//! [`super::actionmaps`], the one parser of that file). Six moves, of the action map
//! `spaceship_movement` only.
//!
//! The method and the table of defaults ([`JOBS`]) are from Stay On Target
//! (`link/src/bindings.rs`, MIT, Copyright (c) 2026 Stay On Target contributors,
//! <https://github.com/Adobe-Wan/stay-on-target>; notice in THIRD_PARTY_NOTICES.md).
//!
//! The game writes down only what the player changed, a cleared control too (`js1_ `). So a move
//! the file does not name has the game's own default, and that one is on slot 1, also when the
//! player put another move on the same control: then it does both (Stay On Target drops the
//! default there). What does not make sense here is left out:
//! it never takes the rest of the page with it.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::Stick;

/// The game's action map of flying a ship.
pub(super) const MAP: &str = "spaceship_movement";
/// Longest control kept, in characters (`rctrl+button12` has 14).
const INPUT_MAX: usize = 40;
/// Most controls kept for one move; a real file has one to four.
const INPUTS_MAX: usize = 12;
/// The game's names of a stick's axes.
const AXES: [&str; 8] = ["x", "y", "z", "rotx", "roty", "rotz", "slider1", "slider2"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Move {
    Pitch,
    Yaw,
    Roll,
    StrafeLateral,
    StrafeVertical,
    /// Forward and back: the game calls it a strafe, too.
    Throttle,
}

/// The way a button or a hat moves the ship.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Way {
    /// Nose down, left, down or back.
    Low,
    /// Nose up, right, up or forward.
    High,
}

/// One control of a stick that does a move.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Input {
    pub slot: u32,
    /// The game's name of it, lower case: `rotz`, `button9`, `hat1_left`, `rctrl+x`.
    pub input: String,
    /// `null`: both ways, as an axis does.
    pub way: Option<Way>,
    /// The game turns this axis around for this move.
    pub inverted: bool,
    /// The part of the axis's travel, in percent, that already gives full input; `null`: the
    /// file sets none, or all of it.
    pub saturation: Option<u32>,
    /// The game's own default, not in the file.
    pub game_default: bool,
}

/// One move and what does it; no input: nothing on a stick.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Row {
    #[serde(rename = "move")]
    pub mv: Move,
    pub inputs: Vec<Input>,
}

struct End {
    action: &'static str,
    default: Option<&'static str>,
}

/// A move, the game's action for its axis, the names its Invert is kept under, and the two
/// actions a button or a hat does instead ([`Way::Low`] first). `default`: what the game puts
/// on slot 1.
struct Job {
    mv: Move,
    action: &'static str,
    options: &'static [&'static str],
    default: Option<&'static str>,
    ends: [End; 2],
}

const fn end(action: &'static str, default: Option<&'static str>) -> End {
    End { action, default }
}

/// Defaults: `Data/Libs/Config/defaultProfile.xml`, checked in Alpha 5.0.0 (change 13486822).
/// No joystick axis is inverted by default there. Check them again when a patch changes that
/// file.
const JOBS: [Job; 6] = [
    Job {
        mv: Move::Pitch,
        action: "v_pitch",
        options: &["flight_move_pitch"],
        default: Some("y"),
        ends: [end("v_pitch_down", None), end("v_pitch_up", None)],
    },
    Job {
        mv: Move::Yaw,
        action: "v_yaw",
        options: &["flight_move_yaw"],
        default: Some("x"),
        ends: [end("v_yaw_left", None), end("v_yaw_right", None)],
    },
    Job {
        mv: Move::Roll,
        action: "v_roll",
        options: &["flight_move_roll"],
        default: Some("rotz"),
        ends: [end("v_roll_left", None), end("v_roll_right", None)],
    },
    Job {
        mv: Move::StrafeLateral,
        action: "v_strafe_lateral",
        options: &["flight_move_strafe_lateral"],
        default: None,
        ends: [
            end("v_strafe_left", Some("hat1_left")),
            end("v_strafe_right", Some("hat1_right")),
        ],
    },
    Job {
        mv: Move::StrafeVertical,
        action: "v_strafe_vertical",
        options: &["flight_move_strafe_vertical"],
        default: None,
        ends: [
            end("v_strafe_down", Some("button10")),
            end("v_strafe_up", Some("button9")),
        ],
    },
    Job {
        mv: Move::Throttle,
        action: "v_strafe_longitudinal",
        options: &[
            "flight_strafe_longitudinal",
            "flight_move_strafe_longitudinal",
        ],
        default: None,
        ends: [end("v_strafe_back", None), end("v_strafe_forward", None)],
    },
];

/// What the controls file says about flying, as the parser meets it.
#[derive(Default)]
pub(super) struct Saved {
    /// Slot and option name of each axis the game inverts.
    inverted: BTreeSet<(u32, String)>,
    /// By product id and axis, in percent.
    saturation: BTreeMap<(String, String), u32>,
    /// The joystick controls of each action of [`MAP`], in the file's order. An empty control
    /// is a cleared one. No entry: the game's default stands.
    binds: BTreeMap<String, Vec<(u32, String)>>,
}

impl Saved {
    /// `<flight_move_pitch invert="1"/>` in the joystick options of `slot`.
    pub(super) fn option(&mut self, slot: u32, name: &str, invert: Option<&str>) {
        if invert == Some("1") {
            self.inverted.insert((slot, name.to_owned()));
        }
    }

    /// `<option input="x" saturation="0.85"/>` in the `deviceoptions` of a stick. The game keeps
    /// them by product id, so a stick without one has none.
    pub(super) fn device_option(&mut self, stick: &Stick, input: &str, saturation: &str) {
        let Ok(part) = saturation.trim().parse::<f64>() else {
            return;
        };
        let percent = (part * 100.0).round();
        if !stick.guid.is_empty() && (0.0..=1000.0).contains(&percent) {
            self.saturation.insert(
                (stick.guid.clone(), input.trim().to_ascii_lowercase()),
                percent as u32,
            );
        }
    }

    /// A joystick bind of an action of [`MAP`]; an empty `input` is a cleared one.
    pub(super) fn bind(&mut self, action: &str, slot: u32, input: &str) {
        let input = input.trim().to_ascii_lowercase();
        let input = input.chars().take(INPUT_MAX).collect();
        self.binds
            .entry(action.to_owned())
            .or_default()
            .push((slot, input));
    }

    /// The six moves, with `sticks` in their slots.
    pub(super) fn rows(&self, sticks: &BTreeMap<u32, Stick>) -> Vec<Row> {
        JOBS.iter()
            .map(|j| {
                let mut found = self.of(sticks, j.action, j.default, None);
                for (e, way) in j.ends.iter().zip([Way::Low, Way::High]) {
                    found.extend(self.of(sticks, e.action, e.default, Some(way)));
                }
                // The player's own first.
                found.sort_by_key(|i| i.game_default);
                let mut inputs: Vec<Input> = Vec::new();
                for mut i in found {
                    if let Some(axis) = axis_of(&i.input) {
                        i.inverted = j
                            .options
                            .iter()
                            .any(|o| self.inverted.contains(&(i.slot, (*o).to_owned())));
                        i.saturation = sticks
                            .get(&i.slot)
                            .and_then(|s| self.saturation.get(&(s.guid.clone(), axis.to_owned())))
                            .copied()
                            .filter(|p| (1..100).contains(p));
                    }
                    if inputs.len() < INPUTS_MAX && !inputs.contains(&i) {
                        inputs.push(i);
                    }
                }
                Row { mv: j.mv, inputs }
            })
            .collect()
    }

    /// The controls of one action: the player's, else the game's default on slot 1.
    fn of(
        &self,
        sticks: &BTreeMap<u32, Stick>,
        action: &str,
        default: Option<&str>,
        way: Option<Way>,
    ) -> Vec<Input> {
        let input = |slot: u32, input: &str, game_default: bool| Input {
            slot,
            input: input.to_owned(),
            way,
            inverted: false,
            saturation: None,
            game_default,
        };
        match self.binds.get(action) {
            Some(own) => own
                .iter()
                .filter(|(_, i)| !i.is_empty())
                .take(INPUTS_MAX)
                .map(|(slot, i)| input(*slot, i, false))
                .collect(),
            // It needs a stick in slot 1.
            None => default
                .filter(|_| sticks.contains_key(&1))
                .map(|d| input(1, d, true))
                .into_iter()
                .collect(),
        }
    }
}

/// The axis of a control, also of one with a button held (`button3+x`).
fn axis_of(input: &str) -> Option<&str> {
    let last = input.rsplit('+').next()?;
    AXES.contains(&last).then_some(last)
}
