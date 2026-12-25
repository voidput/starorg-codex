//! The binding engine (spec section 7, tasks D9 and D10): signal in, output state out. One
//! direction only: no binding names an action, and nothing here can press one.
//!
//! The engine is plain data and functions; it does no I/O and reads no clock. Time comes in
//! with every call, so tests drive it with a scripted clock. [`super::Bindings`] runs it
//! against the bus and the device registry.

use std::collections::HashMap;

use starorg_devices::{
    Descriptor, DeviceId, DeviceStatus, OutputId, OutputKind, OutputState, Rgb8,
};
use starorg_signals::{Class, Kind, Sample, Severity, SignalId, Source, Sources, State, Value};

use super::colour;
use super::store::{Binding, Blink, DeviceEntry, DevicesTable, Idle, Rule, Show, When};

pub const GREEN: Rgb8 = Rgb8::new(0, 255, 0);
pub const AMBER: Rgb8 = Rgb8::new(255, 191, 0);
pub const RED: Rgb8 = Rgb8::new(255, 0, 0);
pub const WHITE: Rgb8 = Rgb8::new(255, 255, 255);

/// Blink periods in ms (1 Hz and 2 Hz, 50 % on). One clock for every device, so LEDs blink
/// together.
pub const SLOW_MS: u64 = 1_000;
pub const FAST_MS: u64 = 500;

/// The signal whose `streaming` key means the stream is up.
pub const LINK: &str = "game.link";

/// Why a stored binding does nothing on this device. It stays in the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkipWhy {
    /// "Made by a newer version".
    UnknownSignal,
    /// "This device has no such light".
    NoSuchOutput,
    /// `Identity` signals cannot be bound in 2.0 (no grant path).
    IdentitySignal,
    /// Image and haptic outputs are declared, not bindable, in P3.
    NotBindable,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Skipped {
    pub device: DeviceId,
    /// Position in the device's list, from 0.
    pub index: usize,
    pub why: SkipWhy,
}

/// The telemetry provider as the engine sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Provider {
    /// Off, waiting or failed: every bound output is released.
    #[default]
    NotRunning,
    Running,
}

/// What a device as a whole is doing now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceMode {
    /// The provider is not running: released, the screen shows the provider's reason.
    Released,
    /// The game is not running or the stream is not up: the device's `idle` setting.
    Idle(Idle),
    /// Following the game.
    Live,
    /// No binding this build can use: released.
    Unbound,
}

/// The wanted frame of one open device with stored bindings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceFrame {
    pub device: DeviceId,
    pub mode: DeviceMode,
    /// Every output, in descriptor order.
    pub states: Vec<(OutputId, OutputState)>,
}

/// One rule's answer, before the output's kind and the blink clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shown {
    pub show: Show,
    pub blink: Blink,
}

const fn shown(show: Show, blink: Blink) -> Shown {
    Shown { show, blink }
}

/// What a signal reads with no stream, or from a source the device does not accept (the bus's
/// own rule: `game.link` is `off`, `game.running` is false, everything else has no data).
pub fn initial(id: SignalId) -> Value {
    match id.as_str() {
        LINK => Value::State(State::key("off")),
        "game.running" => Value::Bool(false),
        _ => Value::NoData,
    }
}

fn no_value(v: &Value) -> bool {
    matches!(v, Value::NoData | Value::NoShip | Value::NotAvailable)
}

/// The default priority of a signal: alerts by severity, everything else 0.
pub fn default_priority(id: SignalId) -> i16 {
    match id.def().kind {
        Kind::AlertLevel { severity } | Kind::AlertPulse { severity } => match severity {
            Severity::Info => 100,
            Severity::Warn => 110,
            Severity::Critical => 120,
        },
        _ => 0,
    }
}

/// The defaults table (spec section 7), for a binding with no map.
pub fn default_shown(id: SignalId, value: &Value, output: &OutputKind) -> Shown {
    if no_value(value) {
        return shown(Show::Release, Blink::None);
    }
    match output {
        OutputKind::Level { .. } => {
            return match value {
                Value::Number(_) | Value::Count(_) => shown(Show::Level, Blink::None),
                _ => shown(Show::Release, Blink::None),
            };
        }
        OutputKind::Text { .. } => {
            return match value {
                Value::Number(_)
                | Value::Count(_)
                | Value::State(_)
                | Value::Bool(_)
                | Value::Text(_) => shown(Show::Text, Blink::None),
                _ => shown(Show::Release, Blink::None),
            };
        }
        _ => {}
    }
    match value {
        Value::State(s) if s.caution => shown(Show::Colour(AMBER), Blink::Slow),
        Value::State(s) if s.on == Some(true) => shown(Show::Colour(GREEN), Blink::None),
        // Off, and a state with no on/off reading (a mode, a lamp key): dark.
        Value::State(_) => shown(Show::Off, Blink::None),
        Value::Bool(true) => shown(Show::Colour(GREEN), Blink::None),
        Value::Bool(false) => shown(Show::Off, Blink::None),
        Value::Alert { active: true, .. } => match id.def().kind {
            Kind::AlertLevel { severity } | Kind::AlertPulse { severity } => match severity {
                Severity::Info => shown(Show::Colour(WHITE), Blink::None),
                Severity::Warn => shown(Show::Colour(AMBER), Blink::Slow),
                Severity::Critical => shown(Show::Colour(RED), Blink::Fast),
            },
            _ => shown(Show::Colour(WHITE), Blink::None),
        },
        Value::Alert { active: false, .. } => shown(Show::Pass, Blink::None),
        // A pulse has no "now": nothing to say.
        Value::Pulse { .. } => shown(Show::Pass, Blink::None),
        _ => shown(Show::Release, Blink::None),
    }
}

fn number(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => Some(*n),
        Value::Count(c) => Some(f64::from(*c)),
        _ => None,
    }
}

fn matches(when: &When, v: &Value) -> bool {
    match when {
        When::Any => true,
        When::NoValue => no_value(v),
        // A yes/no signal answers to `ON` and `OFF`, the words a text output shows for it.
        When::State(k) => match v {
            Value::State(s) => s.key == k,
            Value::Bool(b) => k == if *b { "ON" } else { "OFF" },
            _ => false,
        },
        When::Caution => matches!(v, Value::State(s) if s.caution),
        When::Active => matches!(v, Value::Alert { active: true, .. }),
        When::Below(x) => number(v).is_some_and(|n| n < *x),
        When::AtLeast(x) => number(v).is_some_and(|n| n >= *x),
    }
}

/// A user's map: the first rule that matches. None matches: nothing to say.
pub fn map_shown(rules: &[Rule], v: &Value) -> Shown {
    rules
        .iter()
        .find(|r| matches(&r.when, v))
        .map(|r| shown(r.show, r.blink))
        .unwrap_or(shown(Show::Pass, Blink::None))
}

fn level(id: SignalId, v: &Value, steps: u16) -> Option<u16> {
    let raw = match (v, &id.def().kind) {
        (
            Value::Number(n),
            Kind::Number {
                min: Some(lo),
                max: Some(hi),
                ..
            },
        ) if hi > lo => ((n - lo) / (hi - lo) * f64::from(steps)).round(),
        (Value::Count(c), _) => f64::from(*c),
        _ => return None,
    };
    Some(raw.clamp(0.0, f64::from(steps)) as u16)
}

fn label(v: &Value) -> Option<String> {
    Some(match v {
        Value::State(s) => s.key.to_string(),
        Value::Text(t) => t.to_string(),
        Value::Number(n) => format!("{n}"),
        Value::Count(c) => c.to_string(),
        Value::Bool(b) => if *b { "ON" } else { "OFF" }.to_string(),
        _ => return None,
    })
}

/// `true` in the "on" half of a blink at `now_ms`.
pub fn blink_on(blink: Blink, now_ms: u64) -> bool {
    match blink {
        Blink::None => true,
        Blink::Slow => now_ms % SLOW_MS < SLOW_MS / 2,
        Blink::Fast => now_ms % FAST_MS < FAST_MS / 2,
    }
}

/// The output state for one answer, or `None` for "pass".
fn render(
    shown: Shown,
    id: SignalId,
    v: &Value,
    kind: &OutputKind,
    now_ms: u64,
) -> Option<OutputState> {
    let lit = blink_on(shown.blink, now_ms);
    match (shown.show, kind) {
        (Show::Pass, _) => None,
        (Show::Release, _) => Some(OutputState::Release),
        (Show::Off, _) => Some(OutputState::Off),
        (Show::Colour(c), OutputKind::Indicator { colour: depth }) => Some(if lit {
            colour::map(depth, c)
        } else {
            OutputState::Off
        }),
        (Show::Level, OutputKind::Level { steps }) => Some(match level(id, v, *steps) {
            Some(l) if lit => OutputState::Level(l),
            Some(_) => OutputState::Off,
            None => OutputState::Release,
        }),
        (Show::Text, OutputKind::Text { chars }) => Some(match label(v) {
            Some(t) if lit => OutputState::Text(t.chars().take(usize::from(*chars)).collect()),
            Some(_) => OutputState::Off,
            None => OutputState::Release,
        }),
        // A colour on a gauge, a level on an LED: this binding has nothing to say here.
        _ => None,
    }
}

fn bindable(kind: &OutputKind) -> bool {
    matches!(
        kind,
        OutputKind::Indicator { .. } | OutputKind::Level { .. } | OutputKind::Text { .. }
    )
}

/// A binding the engine can use on one device: resolved signal, output kind, priority.
#[derive(Clone, Debug)]
struct Live {
    signal: SignalId,
    output: OutputId,
    kind: OutputKind,
    priority: i16,
    map: Option<Vec<Rule>>,
}

#[derive(Clone, Debug)]
struct Device {
    entry: DeviceEntry,
    descriptor: Descriptor,
    live: Vec<Live>,
}

/// The engine's whole state.
#[derive(Default)]
pub struct Engine {
    table: DevicesTable,
    /// Connected devices with a descriptor.
    open: Vec<(DeviceId, Descriptor)>,
    devices: Vec<Device>,
    skipped: Vec<Skipped>,
    values: HashMap<SignalId, Sample>,
    provider: Provider,
}

fn resolve(entry: &DeviceEntry, desc: &Descriptor, skipped: &mut Vec<Skipped>) -> Vec<Live> {
    let mut live = Vec::new();
    for (i, b) in entry.bindings.iter().enumerate() {
        let skip = |why| Skipped {
            device: entry.id.clone(),
            index: i,
            why,
        };
        let Some(signal) = SignalId::of(&b.signal) else {
            skipped.push(skip(SkipWhy::UnknownSignal));
            continue;
        };
        if signal.def().class == Class::Identity {
            skipped.push(skip(SkipWhy::IdentitySignal));
            continue;
        }
        let Some(out) = desc.output(&b.output) else {
            skipped.push(skip(SkipWhy::NoSuchOutput));
            continue;
        };
        if !bindable(&out.kind) {
            skipped.push(skip(SkipWhy::NotBindable));
            continue;
        }
        if !b.enabled {
            continue;
        }
        live.push(live_of(b, signal, out.kind.clone()));
    }
    // By priority, highest first; ties keep the file's order.
    live.sort_by_key(|l| std::cmp::Reverse(l.priority));
    live
}

fn live_of(b: &Binding, signal: SignalId, kind: OutputKind) -> Live {
    Live {
        signal,
        output: b.output.clone(),
        kind,
        priority: b.priority.unwrap_or_else(|| default_priority(signal)),
        map: b.map.clone(),
    }
}

impl Engine {
    pub fn new() -> Engine {
        Engine::default()
    }

    fn rebuild(&mut self) {
        self.skipped.clear();
        // Keyed by device id: a second entry for one device is never used (two entries would
        // take turns releasing and lighting it).
        let mut seen: Vec<&DeviceId> = Vec::new();
        self.devices = self
            .table
            .devices
            .iter()
            .filter(|e| {
                let first = !seen.contains(&&e.id);
                seen.push(&e.id);
                first
            })
            .filter_map(|e| {
                let (_, desc) = self.open.iter().find(|(id, _)| id == &e.id)?;
                let live = resolve(e, desc, &mut self.skipped);
                Some(Device {
                    entry: e.clone(),
                    descriptor: desc.clone(),
                    live,
                })
            })
            .collect();
    }

    /// The stored bindings of the channel being streamed.
    pub fn set_table(&mut self, table: DevicesTable) {
        self.table = table;
        self.rebuild();
    }

    pub fn table(&self) -> &DevicesTable {
        &self.table
    }

    /// The registry's devices: only connected ones with a descriptor count.
    pub fn set_devices(&mut self, devices: &[DeviceStatus]) {
        self.open = devices
            .iter()
            .filter(|d| d.connected > 0)
            .filter_map(|d| Some((d.id.clone(), d.descriptor.clone()?)))
            .collect();
        self.rebuild();
    }

    pub fn set_provider(&mut self, p: Provider) {
        self.provider = p;
    }

    /// The latest samples, as the bus gave them (every source; the engine filters per
    /// device).
    pub fn on_samples(&mut self, samples: &[(SignalId, Sample)]) {
        for (id, s) in samples {
            self.values.insert(*id, s.clone());
        }
    }

    /// Every signal some binding reads, plus `game.link`.
    pub fn signals(&self) -> Vec<SignalId> {
        let mut ids: Vec<SignalId> = self
            .table
            .devices
            .iter()
            .flat_map(|d| d.bindings.iter())
            .filter_map(|b| SignalId::of(&b.signal))
            .filter(|s| s.def().class == Class::Plain)
            .chain(SignalId::of(LINK))
            .collect();
        ids.sort();
        ids.dedup();
        ids
    }

    /// Bindings stored for a connected device that this build cannot use.
    pub fn skipped(&self) -> &[Skipped] {
        &self.skipped
    }

    /// At least one enabled, usable binding sits on an open device (the hold, D11).
    pub fn wants_hold(&self) -> bool {
        self.devices.iter().any(|d| !d.live.is_empty())
    }

    /// The value a device sees: a source it does not accept reads as no stream.
    fn value(&self, id: SignalId, accept: Sources) -> Value {
        match self.values.get(&id) {
            Some(s) if accept.has(s.source) => s.value.clone(),
            _ => initial(id),
        }
    }

    fn streaming(&self, accept: Sources) -> bool {
        SignalId::of(LINK).is_some_and(
            |id| matches!(self.value(id, accept), Value::State(s) if s.key == "streaming"),
        )
    }

    pub fn mode(&self, d: &DeviceId) -> Option<DeviceMode> {
        let dev = self.devices.iter().find(|x| &x.entry.id == d)?;
        Some(self.mode_of(dev))
    }

    fn mode_of(&self, dev: &Device) -> DeviceMode {
        if dev.live.is_empty() {
            DeviceMode::Unbound
        } else if self.provider != Provider::Running {
            DeviceMode::Released
        } else if !self.streaming(dev.entry.accept) {
            DeviceMode::Idle(dev.entry.idle)
        } else {
            DeviceMode::Live
        }
    }

    /// The whole wanted frame of every open device with stored bindings, in descriptor order,
    /// with its mode. Unbound outputs are always `Release`.
    pub fn frames(&self, now_ms: u64) -> Vec<DeviceFrame> {
        self.devices
            .iter()
            .map(|dev| {
                let mode = self.mode_of(dev);
                let states = dev
                    .descriptor
                    .outputs
                    .iter()
                    .map(|o| {
                        let bound: Vec<&Live> =
                            dev.live.iter().filter(|l| l.output == o.id).collect();
                        let st = if bound.is_empty() {
                            OutputState::Release
                        } else {
                            match mode {
                                DeviceMode::Released | DeviceMode::Unbound => OutputState::Release,
                                DeviceMode::Idle(Idle::Release) => OutputState::Release,
                                DeviceMode::Idle(Idle::Off) => OutputState::Off,
                                DeviceMode::Live => self.output(&bound, dev.entry.accept, now_ms),
                            }
                        };
                        (o.id.clone(), st)
                    })
                    .collect();
                DeviceFrame {
                    device: dev.entry.id.clone(),
                    mode,
                    states,
                }
            })
            .collect()
    }

    /// Bindings in priority order; the first that does not pass decides.
    fn output(&self, bound: &[&Live], accept: Sources, now_ms: u64) -> OutputState {
        for l in bound {
            let v = self.value(l.signal, accept);
            let s = match &l.map {
                Some(rules) => map_shown(rules, &v),
                None => default_shown(l.signal, &v, &l.kind),
            };
            if let Some(st) = render(s, l.signal, &v, &l.kind, now_ms) {
                return st;
            }
        }
        OutputState::Release
    }

    /// The next blink edge after `now_ms`, if any output is blinking now.
    pub fn next_edge(&self, now_ms: u64) -> Option<u64> {
        let mut fastest: Option<u64> = None;
        for dev in &self.devices {
            if self.mode_of(dev) != DeviceMode::Live {
                continue;
            }
            for l in &dev.live {
                let v = self.value(l.signal, dev.entry.accept);
                let s = match &l.map {
                    Some(rules) => map_shown(rules, &v),
                    None => default_shown(l.signal, &v, &l.kind),
                };
                let half = match s.blink {
                    Blink::None => continue,
                    Blink::Slow => SLOW_MS / 2,
                    Blink::Fast => FAST_MS / 2,
                };
                fastest = Some(fastest.map_or(half, |f| f.min(half)));
            }
        }
        fastest.map(|half| (now_ms / half + 1) * half)
    }
}

/// A sample from `source` at `at_ms` (tests and goldens).
pub fn sample(value: Value, source: Source, at_ms: u64) -> Sample {
    Sample {
        value,
        seq: 0,
        at_ms,
        source,
    }
}
