//! The binding engine and its storage (P3, `docs/plans/specs/v2-devices-and-bindings.md`).
//!
//! - [`store`]: the `[devices]` table of `profile.toml` (schema 4).
//! - [`engine`]: defaults, rule match, priority, nearest colour, blink, accepted sources, idle
//!   and provider states. Pure: no I/O, no clock.
//! - [`Bindings`]: runs the engine against the bus and the device registry, holds the
//!   telemetry stream while a binding sits on an open device, and releases devices when the
//!   game stops, the provider stops, the last binding goes, and at exit.

pub mod colour;
pub mod engine;
pub mod store;

#[cfg(test)]
mod runner_tests;
#[cfg(test)]
mod store_tests;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use starorg_devices::{DeviceId, MsClock, OutputId, OutputState, Registry};
use starorg_signals::{Bus, PlainOnly, Selector, SignalId, Sources, SubOptions, Subscription};

use crate::Host;
pub use engine::{DeviceFrame, DeviceMode, Engine, Provider, SkipWhy, Skipped};
pub use store::{
    Binding, Blink, DeviceEntry, DevicesTable, Idle, LoadError, ReadOnly, Rule, Show, When,
};

/// The holder name of the binding engine in the provider's hold set.
pub const HOLDER: &str = "host:bindings";

/// Takes and drops the engine's hold on the telemetry stream.
pub trait HoldPort: Send + Sync {
    /// `Err`: the hold did not change (no such provider, host down); the engine tries again
    /// at its next step.
    fn set_hold(&self, on: bool) -> Result<(), String>;
}

/// The hold through the plugin host (`set_hold(provider, "host:bindings", on)`).
pub struct HostHold {
    pub host: Arc<Host>,
    /// The provider id (`com.voidput.telemetry`).
    pub provider: String,
}

impl HoldPort for HostHold {
    fn set_hold(&self, on: bool) -> Result<(), String> {
        self.host.set_hold(&self.provider, HOLDER, on)
    }
}

/// The engine at work: the bus in, the registry out.
pub struct Bindings {
    engine: Engine,
    registry: Registry,
    hold: Arc<dyn HoldPort>,
    clock: MsClock,
    held: bool,
    /// The mode each device had at the last step, to release it once on the way out of
    /// `Live` or `Idle(Off)`.
    modes: HashMap<DeviceId, DeviceMode>,
    bus: Option<Bus>,
    sub: Option<(Vec<SignalId>, Subscription)>,
    /// After [`Self::shutdown`]: nothing is sent and no hold is taken again.
    stopped: bool,
}

fn released(m: DeviceMode) -> bool {
    matches!(
        m,
        DeviceMode::Released | DeviceMode::Unbound | DeviceMode::Idle(Idle::Release)
    )
}

impl Bindings {
    pub fn new(registry: Registry, hold: Arc<dyn HoldPort>, clock: MsClock) -> Bindings {
        Bindings {
            engine: Engine::new(),
            registry,
            hold,
            clock,
            held: false,
            modes: HashMap::new(),
            bus: None,
            sub: None,
            stopped: false,
        }
    }

    /// Reads values from this bus in [`Self::pump`].
    pub fn with_bus(mut self, bus: Bus) -> Bindings {
        self.bus = Some(bus);
        self
    }

    pub fn engine(&self) -> &Engine {
        &self.engine
    }

    pub fn set_table(&mut self, table: DevicesTable) {
        self.engine.set_table(table);
        self.step();
    }

    pub fn set_provider(&mut self, p: Provider) {
        self.engine.set_provider(p);
        self.step();
    }

    /// After a registry scan: devices came, went or changed.
    pub fn devices_changed(&mut self) {
        self.engine.set_devices(&self.registry.devices());
        self.step();
    }

    pub fn on_samples(&mut self, samples: &[(SignalId, starorg_signals::Sample)]) {
        self.engine.on_samples(samples);
        self.step();
    }

    /// Computes every frame now and hands it to the registry; takes or drops the hold. A
    /// device whose bindings stop driving it (provider stopped, game stopped with `idle =
    /// "release"`, last binding gone) gets one driver `release`.
    pub fn step(&mut self) {
        if self.stopped {
            return;
        }
        let now = (self.clock)();
        let frames = self.engine.frames(now);
        let mut seen = Vec::new();
        for f in frames {
            let (id, mode, states) = (f.device, f.mode, f.states);
            seen.push(id.clone());
            let before = self.modes.insert(id.clone(), mode);
            if released(mode) {
                if before.is_some_and(|b| !released(b)) {
                    self.registry.release_device(&id);
                }
                continue;
            }
            self.registry.set_outputs(&id, &states);
        }
        // A device whose entry or descriptor went away: released if it was driven.
        let gone: Vec<DeviceId> = self
            .modes
            .keys()
            .filter(|id| !seen.contains(id))
            .cloned()
            .collect();
        for id in gone {
            if let Some(m) = self.modes.remove(&id)
                && !released(m)
            {
                self.registry.release_device(&id);
            }
        }
        let want = self.engine.wants_hold();
        // `held` follows what the host took: a refused change is tried again next step.
        if want != self.held && self.hold.set_hold(want).is_ok() {
            self.held = want;
        }
    }

    /// Whether the engine holds the stream now.
    pub fn holding(&self) -> bool {
        self.held
    }

    /// When the next blink edge is due (ms on the engine's clock).
    pub fn next_edge(&self) -> Option<u64> {
        self.engine.next_edge((self.clock)())
    }

    /// Waits up to `max` (less when a blink edge is due) for bus changes, then steps. Keeps
    /// its subscription to the signals the bindings read. For the engine's own thread.
    pub fn pump(&mut self, max: Duration) {
        let Some(bus) = self.bus.clone() else {
            std::thread::sleep(max);
            return self.step();
        };
        let ids = self.engine.signals();
        if self.sub.as_ref().is_none_or(|(have, _)| *have != ids) {
            let names: Vec<&str> = ids.iter().map(|i| i.as_str()).collect();
            self.sub = Selector::parse(&names).ok().and_then(|sel| {
                let opts = SubOptions {
                    sources: Sources::ALL,
                    ..SubOptions::default()
                };
                bus.subscribe(&sel, opts, &PlainOnly)
                    .ok()
                    .map(|s| (ids.clone(), s))
            });
        }
        let now = (self.clock)();
        let wait = self
            .next_edge()
            .map(|e| Duration::from_millis(e.saturating_sub(now)))
            .map_or(max, |w| w.min(max));
        let changes = match &self.sub {
            Some((_, s)) => s.changes(wait),
            None => {
                std::thread::sleep(wait);
                Vec::new()
            }
        };
        self.on_samples(&changes);
    }

    /// App exit and devices switched off: every device is released (before the telemetry
    /// shutdown, so the order is the caller's: call this first), the hold is dropped. The
    /// engine sends nothing after it; switching devices on again makes a new [`Bindings`].
    pub fn shutdown(&mut self) {
        self.stopped = true;
        self.registry.release_all();
        self.modes.clear();
        if self.held {
            self.held = false;
            let _ = self.hold.set_hold(false);
        }
    }

    /// The wanted frame of a device as the registry has it (unbound outputs absent).
    pub fn wanted(&self, id: &DeviceId) -> Vec<(OutputId, OutputState)> {
        self.registry.wanted(id).into_iter().collect()
    }
}
