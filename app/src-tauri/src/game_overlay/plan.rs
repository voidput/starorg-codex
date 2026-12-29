//! Whether the game overlay shows now, and why not (docs/plans/specs/game-overlay.md, "Window
//! life"). Pure.

use super::{Reason, Support};
use serde::{Deserialize, Serialize};

/// Why nothing shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NotShown {
    Off,
    TelemetryOff,
    NoDesign,
    LibraryMissing,
    LibraryTooOld,
    DesktopCannot,
    PageFailed,
    /// The window could not be opened or placed; the status carries the text.
    Error,
    GameNotRunning,
    /// By the flag or the page's button.
    Hidden,
    GameNotInFront,
    /// The window is there and its page is loading, or waits to be loaded again.
    Opening,
    NothingToShow,
    /// The overlay's own thread stopped by a fault: only a restart of the app brings it back.
    Stopped,
}

impl NotShown {
    /// The window stays, hidden: it is wanted again soon.
    pub fn keeps_window(self) -> bool {
        matches!(
            self,
            Self::Hidden | Self::GameNotInFront | Self::Opening | Self::NothingToShow
        )
    }
}

/// What [`plan`] looks at.
#[derive(Debug, Clone, Copy)]
pub struct Inputs {
    pub enabled: bool,
    pub telemetry: bool,
    /// The chosen design is there.
    pub design: bool,
    /// `None`: this desktop was not asked yet.
    pub support: Option<Support>,
    pub failed: bool,
    pub error: bool,
    pub preview: bool,
    pub game: bool,
    pub hidden: bool,
    /// The player wants it, the system can tell, and the game is not in front.
    pub behind: bool,
    /// The page said it listens.
    pub ready: bool,
    /// A part shows by rule, or an alert card is live.
    pub showing: bool,
}

/// `Ok`: the window shows. A preview is its own consent: it needs neither the switch, nor Live
/// telemetry, nor the game.
pub fn plan(i: &Inputs) -> Result<(), NotShown> {
    use NotShown as N;
    let game = [
        (!i.game, N::GameNotRunning),
        (i.hidden, N::Hidden),
        (i.behind, N::GameNotInFront),
    ];
    let switches = [(!i.enabled, N::Off), (!i.telemetry, N::TelemetryOff)];
    let only = |list: &[(bool, N)]| {
        list.iter()
            .find(|(no, _)| *no && !i.preview)
            .map_or(Ok(()), |(_, why)| Err(*why))
    };
    only(&switches)?;
    if !i.design {
        return Err(N::NoDesign);
    }
    if let Some(s) = i.support.filter(|s| !s.ready()) {
        return Err(match s.reason {
            Some(Reason::LibraryMissing) => N::LibraryMissing,
            Some(Reason::LibraryTooOld) => N::LibraryTooOld,
            _ => N::DesktopCannot,
        });
    }
    if i.failed {
        return Err(N::PageFailed);
    }
    if i.error {
        return Err(N::Error);
    }
    only(&game)?;
    if !i.ready {
        return Err(N::Opening);
    }
    if !i.showing {
        return Err(N::NothingToShow);
    }
    Ok(())
}

/// Live telemetry's stream is wanted: nothing but the game is missing.
pub fn wants_stream(i: &Inputs) -> bool {
    match plan(&Inputs {
        preview: false,
        ..*i
    }) {
        Ok(()) | Err(NotShown::GameNotRunning) => true,
        Err(why) => why.keeps_window(),
    }
}

/// Ends of the page's process older than this do not count.
const FORGET_MS: i64 = 10 * 60 * 1000;

/// How long to wait before the page is opened again after it ended at the times `ends` (the last
/// one just now), or `None`: it ended three times in ten minutes, and stays closed until the
/// player asks. A crash of the graphics driver must not run in a loop.
pub fn retry(ends: &mut Vec<i64>, now: i64) -> Option<i64> {
    ends.retain(|t| now - t < FORGET_MS);
    match ends.len() {
        0 | 1 => Some(2_000),
        2 => Some(10_000),
        _ => None,
    }
}

/// Losses of the window older than this do not count.
const CALM_MS: i64 = 60 * 1000;

/// How long to wait before the window is opened again after the desktop took it away at the times
/// `lost` (the last one just now): a second, and twice as long each time while it goes on, so a
/// desktop that refuses it is not asked in a loop. It never gives up: monitors come back.
pub fn settle(lost: &mut Vec<i64>, now: i64) -> i64 {
    lost.retain(|t| now - t < CALM_MS);
    1_000 << (lost.len().clamp(1, 6) - 1)
}

#[cfg(test)]
mod tests {
    use super::super::Route;
    use super::*;

    const READY: Support = Support {
        route: Some(Route::LayerShell),
        reason: None,
        needs_rule: false,
    };
    const ON: Inputs = Inputs {
        enabled: true,
        telemetry: true,
        design: true,
        support: Some(READY),
        failed: false,
        error: false,
        preview: false,
        game: true,
        hidden: false,
        behind: false,
        ready: true,
        showing: true,
    };

    #[test]
    fn every_reason() {
        use NotShown as N;
        let not = |reason, needs_rule: bool| Support {
            route: needs_rule.then_some(Route::KwinRule),
            reason: Some(reason),
            needs_rule,
        };
        let with = |s| Inputs {
            support: Some(s),
            ..ON
        };
        assert_eq!(plan(&ON), Ok(()));
        #[rustfmt::skip]
        let rows = [
            (Inputs { enabled: false, telemetry: false, game: false, ..ON }, N::Off),
            (Inputs { telemetry: false, design: false, ..ON }, N::TelemetryOff),
            (Inputs { design: false, game: false, ..ON }, N::NoDesign),
            (with(not(Reason::LibraryMissing, false)), N::LibraryMissing),
            (with(not(Reason::LibraryMissing, true)), N::LibraryMissing),
            (with(not(Reason::LibraryTooOld, true)), N::LibraryTooOld),
            (with(not(Reason::DesktopCannot, false)), N::DesktopCannot),
            (Inputs { failed: true, error: true, ..ON }, N::PageFailed),
            (Inputs { error: true, game: false, ..ON }, N::Error),
            (Inputs { game: false, hidden: true, ..ON }, N::GameNotRunning),
            (Inputs { hidden: true, behind: true, ..ON }, N::Hidden),
            (Inputs { behind: true, ready: false, ..ON }, N::GameNotInFront),
            (Inputs { ready: false, showing: false, ..ON }, N::Opening),
            (Inputs { showing: false, ..ON }, N::NothingToShow),
        ];
        for (i, why) in rows {
            assert_eq!(plan(&i), Err(why), "{i:?}");
        }
        // The rule installed: the reason stays as a hint, the window shows.
        let installed = Support {
            needs_rule: false,
            ..not(Reason::LibraryMissing, true)
        };
        assert_eq!(plan(&with(installed)), Ok(()));
    }

    #[test]
    fn a_preview_needs_no_game_and_no_switch_but_a_window() {
        let p = Inputs {
            preview: true,
            enabled: false,
            telemetry: false,
            game: false,
            hidden: true,
            behind: true,
            ..ON
        };
        assert_eq!(plan(&p), Ok(()));
        assert_eq!(
            plan(&Inputs { design: false, ..p }),
            Err(NotShown::NoDesign)
        );
        assert_eq!(
            plan(&Inputs { failed: true, ..p }),
            Err(NotShown::PageFailed)
        );
        assert!(!wants_stream(&p), "made-up values need no stream");
    }

    #[test]
    fn the_stream_is_wanted_while_only_the_game_is_missing() {
        assert!(wants_stream(&ON));
        assert!(wants_stream(&Inputs { game: false, ..ON }));
        assert!(wants_stream(&Inputs { hidden: true, ..ON }));
        for no in [
            Inputs {
                enabled: false,
                ..ON
            },
            Inputs {
                design: false,
                ..ON
            },
            Inputs { failed: true, ..ON },
            Inputs {
                telemetry: false,
                ..ON
            },
        ] {
            assert!(!wants_stream(&no), "{no:?}");
        }
    }

    #[test]
    fn a_window_taken_away_waits_longer_each_time_until_it_is_calm() {
        let (mut lost, mut now, mut waits) = (Vec::new(), 0, Vec::new());
        for _ in 0..5 {
            lost.push(now);
            waits.push(settle(&mut lost, now));
            now += waits.last().unwrap();
        }
        assert_eq!(waits, [1_000, 2_000, 4_000, 8_000, 16_000]);
        now += CALM_MS;
        lost.push(now);
        assert_eq!(settle(&mut lost, now), 1_000);
        // A thousand at once are still a wait, not an overflow.
        let mut many = vec![now; 1_000];
        assert_eq!(settle(&mut many, now), 32_000);
    }

    #[test]
    fn the_third_end_in_ten_minutes_is_the_last() {
        let mut ends = Vec::new();
        let mut at = |now: i64| {
            ends.push(now);
            retry(&mut ends, now)
        };
        assert_eq!(at(0), Some(2_000));
        assert_eq!(at(3_000), Some(10_000));
        assert_eq!(at(15_000), None);
        // Ten minutes later it counts from the start.
        assert_eq!(at(15_000 + FORGET_MS), Some(2_000));
    }
}
