//! Arrange on screen (docs/plans/specs/game-overlay.md, "Arrange on screen"): the one mode in
//! which the overlay's window takes the pointer. Pure: phases, clocks and what is kept of an
//! arrangement that was not saved. [`super::host`] does the work and owns the window.

use super::Area;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;

/// A page that listens has this long for its first beat.
pub const FIRST_BEAT_MS: i64 = 30_000;
/// The page beats every second; this long without one, it counts as hung.
pub const QUIET_MS: i64 = 4_000;
/// Without pointer or key.
pub const IDLE_MS: i64 = 120_000;
/// The bar counts down from here.
const COUNT_FROM_S: u32 = 30;
/// The main window's time to save.
pub const ANSWER_MS: i64 = 15_000;
/// Between two rounds of the host; longer, it was the host that stood still and not the page,
/// whose beats wait in line.
const STALL_MS: i64 = 1_000;
/// What the main window may hand over to draw from.
pub const KIT_MAX: usize = 2 << 20;
/// An arrangement, to save or to keep.
pub const DESIGN_MAX: usize = 256 << 10;

/// Why arranging ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ArrangeEnd {
    Saved,
    Cancel,
    Esc,
    /// Open in editor on the bar (Build on screen), without a save.
    Editor,
    /// The app's own button.
    Stopped,
    /// `--overlay hide` or `toggle`.
    Flag,
    SwitchOff,
    /// Another design or monitor was chosen.
    Settings,
    MonitorGone,
    DesignGone,
    Idle,
    PageQuiet,
    PageEnded,
    WindowGone,
    /// The window could not be placed, shown or given the pointer.
    Error,
}

impl ArrangeEnd {
    /// The arrangement was not saved and is worth offering again.
    pub fn keeps(self) -> bool {
        !matches!(
            self,
            Self::Saved | Self::Cancel | Self::Editor | Self::DesignGone
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ArrangePhase {
    /// Hidden, until the page's first beat.
    Starting,
    On,
    /// The main window saves; the idle clock stands.
    Saving,
}

/// What a round has to do about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Due {
    End(ArrangeEnd),
    /// The main window did not answer: back to [`ArrangePhase::On`], and the page is told.
    NoAnswer,
}

/// One arrangement that was not saved, in memory only.
#[derive(Debug, Clone, PartialEq)]
pub struct Kept {
    pub slot: String,
    /// The monitor's size in logical px: the places are for that shape.
    pub size: (i32, i32),
    pub design: Json,
}

/// The mode while it is on.
#[derive(Debug)]
pub struct Arrange {
    pub session: u32,
    pub slot: String,
    pub monitor: Area,
    pub monitor_name: Option<String>,
    /// The page of the design shown at the start.
    pub page: String,
    /// Handed on to the page once, then dropped.
    pub kit: Json,
    /// The arrangement as the page last told it.
    pub draft: Option<Json>,
    phase: ArrangePhase,
    /// When the page was told to begin.
    told_at: Option<i64>,
    beat_at: i64,
    input_at: i64,
    asked_at: i64,
    looked_at: i64,
    /// The countdown as the page knows it.
    said: Option<u32>,
    /// The save under way asked for the editor after it (Build on screen's Save and open).
    pub open: bool,
}

/// The size of `v` as text; what cannot be written is too large for everything.
pub fn bytes(v: &Json) -> usize {
    serde_json::to_vec(v).map_or(usize::MAX, |b| b.len())
}

impl Arrange {
    pub fn new(session: u32, slot: String, kit: Json, now: i64) -> Self {
        Self {
            session,
            slot,
            monitor: Area {
                x: 0,
                y: 0,
                width: 0,
                height: 0,
            },
            monitor_name: None,
            page: String::new(),
            kit,
            draft: None,
            phase: ArrangePhase::Starting,
            told_at: None,
            beat_at: now,
            input_at: now,
            asked_at: now,
            looked_at: now,
            said: None,
            open: false,
        }
    }

    pub fn phase(&self) -> ArrangePhase {
        self.phase
    }

    /// The page was told to begin.
    pub fn told(&self) -> bool {
        self.told_at.is_some()
    }

    pub fn tell(&mut self, now: i64) {
        self.told_at = Some(now);
    }

    /// The window has the pointer now.
    pub fn turn_on(&mut self, now: i64) {
        self.phase = ArrangePhase::On;
        (self.beat_at, self.input_at) = (now, now);
    }

    pub fn beat(&mut self, active: bool, draft: Option<Json>, now: i64) {
        self.beat_at = now;
        if active {
            self.input_at = now;
        }
        if let Some(d) = draft {
            // One that is too large is not kept, and neither is the older one it replaces.
            self.draft = (bytes(&d) <= DESIGN_MAX).then_some(d);
        }
    }

    pub fn ask_to_save(&mut self, design: &Json, open: bool, now: i64) {
        self.phase = ArrangePhase::Saving;
        self.asked_at = now;
        self.draft = Some(design.clone());
        self.open = open;
    }

    /// Ending like this, the main window is brought to the front: the player asked for the editor.
    pub fn to_editor(&self, why: ArrangeEnd) -> bool {
        why == ArrangeEnd::Editor || (why == ArrangeEnd::Saved && self.open)
    }

    /// Not saved: on again, and the time it took does not count as idle.
    pub fn back_on(&mut self, now: i64) {
        self.phase = ArrangePhase::On;
        self.input_at = (self.input_at + now - self.asked_at).min(now);
    }

    pub fn due(&mut self, now: i64) -> Option<Due> {
        let gap = now - std::mem::replace(&mut self.looked_at, now);
        if gap > STALL_MS {
            self.beat_at += gap;
            self.asked_at += gap;
            self.told_at = self.told_at.map(|t| t + gap);
        }
        let end = |why| Some(Due::End(why));
        match self.phase {
            ArrangePhase::Starting => self
                .told_at
                .filter(|t| now - t >= FIRST_BEAT_MS)
                .and_then(|_| end(ArrangeEnd::PageQuiet)),
            _ if now - self.beat_at >= QUIET_MS => end(ArrangeEnd::PageQuiet),
            ArrangePhase::On if now - self.input_at >= IDLE_MS => end(ArrangeEnd::Idle),
            ArrangePhase::Saving if now - self.asked_at >= ANSWER_MS => Some(Due::NoAnswer),
            _ => None,
        }
    }

    /// Seconds until it ends for want of input, near the end.
    pub fn idle_left(&self, now: i64) -> Option<u32> {
        if self.phase != ArrangePhase::On {
            return None;
        }
        let left = ((IDLE_MS - (now - self.input_at)).max(0) as u32).div_ceil(1000);
        (left <= COUNT_FROM_S).then_some(left)
    }

    /// The countdown, when the page has not been told this yet.
    pub fn idle_news(&mut self, now: i64) -> Option<Option<u32>> {
        let left = self.idle_left(now);
        (std::mem::replace(&mut self.said, left) != left).then_some(left)
    }

    /// What is kept when it ends like this.
    pub fn keep(self, why: ArrangeEnd) -> Option<Kept> {
        let (slot, size) = (self.slot, (self.monitor.width, self.monitor.height));
        self.draft
            .filter(|_| why.keeps())
            .map(|design| Kept { slot, size, design })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// On since 0, with the host's rounds every 250 ms.
    struct Rig(Arrange, i64);

    impl Rig {
        fn on() -> Self {
            let mut a = Arrange::new(1, "overlay-1".into(), json!({}), 0);
            a.tell(0);
            a.turn_on(0);
            Self(a, 0)
        }

        /// Rounds and beats for `ms`; what came due, and when.
        fn go(&mut self, ms: i64, beats: bool) -> Option<(Due, i64)> {
            let end = self.1 + ms;
            while self.1 < end {
                self.1 += 250;
                if beats && self.1 % 1_000 == 0 {
                    self.0.beat(false, None, self.1);
                }
                if let Some(d) = self.0.due(self.1) {
                    return Some((d, self.1));
                }
            }
            None
        }
    }

    #[test]
    fn a_page_that_never_beats_and_one_that_stops_are_quiet() {
        let mut a = Arrange::new(1, "overlay-1".into(), json!({}), 0);
        for t in 0..200 {
            assert_eq!(a.due(t * 250), None, "the page is not told yet");
        }
        a.tell(50_000);
        let mut r = Rig(a, 50_000);
        let quiet = Due::End(ArrangeEnd::PageQuiet);
        assert_eq!(r.go(60_000, false), Some((quiet, 80_000)));
        let mut r = Rig::on();
        assert_eq!(r.go(10_000, true), None);
        assert_eq!(r.go(10_000, false), Some((quiet, 14_000)));
    }

    /// The beats wait in line while the host stands still.
    #[test]
    fn a_host_that_stood_still_does_not_blame_the_page() {
        let mut r = Rig::on();
        assert_eq!(r.0.due(9_000), None);
        r.1 = 9_000;
        assert!(r.go(10_000, false).is_some(), "but then it counts");
    }

    #[test]
    fn without_input_it_counts_down_from_thirty_and_ends() {
        let mut r = Rig::on();
        assert_eq!(r.go(89_750, true), None);
        assert_eq!((r.0.idle_left(r.1), r.0.idle_news(r.1)), (None, None));
        r.go(250, true);
        assert_eq!(r.0.idle_news(r.1), Some(Some(30)));
        assert_eq!(r.0.idle_news(r.1), None, "told once");
        r.go(1_000, true);
        assert_eq!(r.0.idle_news(r.1), Some(Some(29)));
        r.0.beat(true, None, r.1);
        assert_eq!(r.0.idle_news(r.1), Some(None), "input came again");
        let (due, at) = r.go(200_000, true).unwrap();
        assert_eq!((due, at), (Due::End(ArrangeEnd::Idle), 91_000 + IDLE_MS));
    }

    #[test]
    fn the_idle_clock_stands_while_the_app_saves_and_no_answer_is_said() {
        let mut r = Rig::on();
        r.go(100_000, true);
        assert_eq!(r.0.idle_left(r.1), Some(20));
        r.0.ask_to_save(&json!({"w": 1}), false, r.1);
        assert_eq!(r.0.idle_left(r.1), None);
        assert_eq!(r.go(60_000, true), Some((Due::NoAnswer, 115_000)));
        r.0.back_on(r.1);
        assert_eq!(
            (r.0.phase(), r.0.idle_left(r.1)),
            (ArrangePhase::On, Some(20))
        );
        // A page that hangs meanwhile is noticed.
        r.0.ask_to_save(&json!({}), false, r.1);
        let (due, _) = r.go(60_000, false).unwrap();
        assert_eq!(due, Due::End(ArrangeEnd::PageQuiet));
    }

    #[test]
    fn what_is_kept_and_how_much() {
        let with = |draft: Json| {
            let mut a = Rig::on().0;
            a.beat(true, Some(json!({"old": 1})), 0);
            a.beat(true, Some(draft), 1);
            a
        };
        let kept = with(json!({"w": 2})).keep(ArrangeEnd::Esc).unwrap();
        assert_eq!(
            (kept.slot.as_str(), kept.design),
            ("overlay-1", json!({"w": 2}))
        );
        for why in [
            ArrangeEnd::Saved,
            ArrangeEnd::Cancel,
            ArrangeEnd::Editor,
            ArrangeEnd::DesignGone,
        ] {
            assert_eq!(with(json!({})).keep(why), None);
        }
        let huge = json!("x".repeat(DESIGN_MAX));
        assert_eq!(with(huge).keep(ArrangeEnd::Esc), None, "nor the older one");
    }

    /// Open in editor brings the app forward; so does a save that asked for it, and no other end.
    #[test]
    fn the_editor_is_asked_for_by_its_end_or_by_a_save_and_open() {
        let mut a = Rig::on().0;
        assert!(a.to_editor(ArrangeEnd::Editor));
        assert!(!a.to_editor(ArrangeEnd::Saved), "a plain save");
        a.ask_to_save(&json!({}), true, 0);
        assert!(a.to_editor(ArrangeEnd::Saved));
        assert!(!a.to_editor(ArrangeEnd::Esc));
        a.back_on(1);
        a.ask_to_save(&json!({}), false, 2);
        assert!(!a.to_editor(ArrangeEnd::Saved), "asked anew without it");
    }
}
