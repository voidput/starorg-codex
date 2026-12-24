//! The two frame classes. **Built-in code only.**
//!
//! They ride the bus beside the typed signals, are not in the catalogue and have no signal
//! id. No [`Access`](crate::Access) can grant them, [`prelude`](crate::prelude) does not name
//! them, and no host function for an outside plugin may wrap [`FrameTap`]. For compiled-in
//! Rust this is a rule kept by review and by the test at the end of this file, not a sandbox
//! (spec section 6; `docs/plans/specs/v2-threat-model.md`).

use std::sync::{Arc, PoisonError};
use std::time::{Duration, Instant};

use serde_json::Value as Json;

use crate::bus::{Bus, Epoch, Publisher, Shared};
use crate::value::Source;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameClass {
    /// The frame as the game sent it. Holds the player's handle and balance.
    Raw,
    /// The frame as the 1.x bridge serves it: the bridge's mask applied, nothing else. It is
    /// **not** identity-free (ship name, seat, shard and game time stay).
    BridgeV1,
}

/// Both forms of one frame, made once by the publisher.
#[derive(Clone, Debug)]
pub struct FramePair {
    pub raw: Arc<Json>,
    pub bridge_v1: Arc<Json>,
}

#[derive(Clone, Debug)]
pub struct Frame {
    pub value: Arc<Json>,
    pub source: Source,
    /// Goes up by one per frame, across streams.
    pub seq: u64,
}

pub(crate) struct FrameSlot {
    pair: FramePair,
    source: Source,
    seq: u64,
}

impl FrameSlot {
    fn get(&self, class: FrameClass) -> Frame {
        Frame {
            value: match class {
                FrameClass::Raw => self.pair.raw.clone(),
                FrameClass::BridgeV1 => self.pair.bridge_v1.clone(),
            },
            source: self.source,
            seq: self.seq,
        }
    }
}

impl Publisher {
    /// The latest frame. Dropped if `epoch` is not current; cleared by begin, stale and end.
    pub fn frame(&self, epoch: Epoch, source: Source, pair: FramePair) {
        {
            let mut inner = self.shared.lock();
            if !inner.current(self.slot, self.token, epoch) {
                return;
            }
            inner.frame_seq += 1;
            let seq = inner.frame_seq;
            inner.frame = Some(FrameSlot { pair, source, seq });
        }
        self.shared.wake.notify_all();
    }
}

impl Bus {
    /// Not part of the plugin API.
    pub fn frames(&self) -> FrameTap {
        FrameTap {
            shared: self.shared().clone(),
        }
    }
}

/// Reads the latest frame. Every frame, latest wins: a slow reader skips frames.
pub struct FrameTap {
    shared: Arc<Shared>,
}

impl FrameTap {
    /// `None`: no stream, or it went stale.
    pub fn latest(&self, class: FrameClass) -> Option<Frame> {
        self.shared.lock().frame.as_ref().map(|f| f.get(class))
    }

    /// Blocks the caller's own thread until a frame newer than `after` is there.
    pub fn next(&self, class: FrameClass, after: u64, timeout: Duration) -> Option<Frame> {
        let deadline = Instant::now() + timeout;
        let mut inner = self.shared.lock();
        loop {
            if let Some(f) = inner.frame.as_ref().filter(|f| f.seq > after) {
                return Some(f.get(class));
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return None;
            }
            inner = self
                .shared
                .wake
                .wait_timeout(inner, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Family;
    use serde_json::json;

    fn pair(n: u32) -> FramePair {
        FramePair {
            raw: Arc::new(json!({ "n": n, "handle": "synthetic" })),
            bridge_v1: Arc::new(json!({ "n": n })),
        }
    }

    #[test]
    fn the_latest_frame_wins_and_an_old_epoch_is_dropped() {
        let bus = Bus::new();
        let p = bus.publisher("test", &Family::ALL).unwrap();
        let tap = bus.frames();
        assert!(tap.latest(FrameClass::Raw).is_none());
        let old = p.begin(Source::Game, 1);
        p.frame(old, Source::Game, pair(1));
        p.frame(old, Source::Game, pair(2));
        let f = tap.latest(FrameClass::BridgeV1).unwrap();
        assert_eq!((f.value["n"].as_u64(), f.seq), (Some(2), 2));
        assert!(f.value.get("handle").is_none());
        assert!(
            tap.latest(FrameClass::Raw)
                .unwrap()
                .value
                .get("handle")
                .is_some()
        );
        let new = p.begin(Source::Game, 2);
        assert!(tap.latest(FrameClass::Raw).is_none());
        p.frame(old, Source::Game, pair(3));
        assert!(tap.latest(FrameClass::Raw).is_none());
        p.frame(new, Source::Game, pair(4));
        assert_eq!(tap.latest(FrameClass::Raw).unwrap().seq, 3);
        p.stale(new, &[Family::Ship], 3);
        assert!(tap.latest(FrameClass::Raw).is_none());
    }

    #[test]
    fn next_waits_for_a_newer_frame() {
        let bus = Bus::new();
        let p = bus.publisher("test", &Family::ALL).unwrap();
        let tap = bus.frames();
        let e = p.begin(Source::Game, 1);
        p.frame(e, Source::Game, pair(1));
        assert!(
            tap.next(FrameClass::Raw, 1, Duration::from_millis(10))
                .is_none()
        );
        let reader =
            std::thread::spawn(move || tap.next(FrameClass::Raw, 1, Duration::from_secs(10)));
        std::thread::sleep(Duration::from_millis(20));
        p.frame(e, Source::Game, pair(2));
        assert_eq!(reader.join().unwrap().unwrap().seq, 2);
    }

    /// The plugin-facing prelude names no frame type.
    #[test]
    fn the_prelude_has_no_frame_type() {
        let lib = include_str!("lib.rs");
        let start = lib.find("pub mod prelude").expect("prelude");
        let prelude = &lib[start..];
        for name in [
            "frames",
            "Frame",
            "FrameTap",
            "FramePair",
            "Bus",
            "Publisher",
            "Batch",
        ] {
            assert!(!prelude.contains(name), "the prelude must not name {name}");
        }
    }
}
