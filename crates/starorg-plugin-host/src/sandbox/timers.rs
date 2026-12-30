//! The plugin's timers: 8 slots, each set for once. The caps of a slot and a time are the
//! wire's (`Action::validate`).

use std::time::{Duration, Instant};

use starorg_plugin_api::wasm::TIMER_SLOTS;

#[derive(Default)]
pub(crate) struct Timers([Option<Instant>; TIMER_SLOTS as usize]);

impl Timers {
    /// `None` clears the slot. Setting one again starts it anew.
    pub fn set(&mut self, slot: u8, at: Option<Instant>) {
        if let Some(s) = self.0.get_mut(usize::from(slot)) {
            *s = at;
        }
    }

    pub fn next(&self) -> Option<Instant> {
        self.0.iter().flatten().min().copied()
    }

    /// Hands every slot that ran out to `fire`, and clears it. One that cannot be delivered now
    /// (`false`) is tried again after `later`.
    pub fn due(&mut self, now: Instant, later: Duration, mut fire: impl FnMut(u8) -> bool) {
        for (slot, at) in (0u8..).zip(self.0.iter_mut()) {
            if at.is_some_and(|t| t <= now) {
                *at = if fire(slot) { None } else { Some(now + later) };
            }
        }
    }
}
