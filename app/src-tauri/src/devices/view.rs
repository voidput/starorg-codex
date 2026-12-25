//! The engine's, the registry's and the store's types in contract form, and back. Pure: no
//! I/O, no lock. Both backends use it, so the mock serves exactly what the real one would.

use std::collections::{BTreeMap, HashMap};

use starorg_devices::{
    ColourDepth, Descriptor, DeviceId, DeviceState, DeviceStatus, OutputId, OutputKind,
    OutputState, Rgb8,
};
use starorg_plugin_host::bindings::engine::{self, AMBER, GREEN, RED, WHITE};
use starorg_plugin_host::bindings::{
    self as b, Binding, Blink, DeviceEntry, DevicesTable, Idle, Rule, Show, When, colour,
};
use starorg_signals::{CATALOGUE_VERSION, Class, Kind, Severity, SignalId, Source, Sources};

use crate::contract::devices::*;

pub fn state_name(s: DeviceState) -> DeviceStateName {
    match s {
        DeviceState::Connected => DeviceStateName::Connected,
        DeviceState::Disconnected => DeviceStateName::Disconnected,
        DeviceState::NoAccess => DeviceStateName::NoAccess,
        DeviceState::Busy => DeviceStateName::Busy,
        DeviceState::Error => DeviceStateName::Error,
        DeviceState::Refused => DeviceStateName::Refused,
    }
}

pub fn mode_name(m: b::DeviceMode) -> DeviceMode {
    match m {
        b::DeviceMode::Live => DeviceMode::Live,
        b::DeviceMode::Idle(_) => DeviceMode::Idle,
        b::DeviceMode::Released => DeviceMode::Released,
        b::DeviceMode::Unbound => DeviceMode::Unbound,
    }
}

pub fn shown(s: &OutputState) -> OutputShown {
    match s {
        OutputState::Release => OutputShown::Release,
        OutputState::Off => OutputShown::Off,
        OutputState::Colour(c) => OutputShown::Colour {
            colour: c.to_string(),
        },
        OutputState::Level(l) => OutputShown::Level { level: *l },
        OutputState::Text(t) => OutputShown::Text { text: t.clone() },
    }
}

/// Every colour an indicator of this depth can show, darkest first (the swatch grid). Black
/// is "off", which the editor offers as its own choice.
pub fn palette(depth: &ColourDepth) -> Vec<String> {
    let levels: Vec<u8> = match depth {
        ColourDepth::OnOff => return vec![WHITE.to_string()],
        ColourDepth::Brightness { levels } => {
            let n = (*levels).clamp(2, 16);
            return (1..n)
                .map(|i| {
                    let v = ((u32::from(i) * 255) / u32::from(n - 1)) as u8;
                    Rgb8::new(v, v, v).to_string()
                })
                .collect();
        }
        ColourDepth::Rgb { levels, .. } => {
            let mut l = levels.clone();
            l.sort_unstable();
            l.dedup();
            if l.len() < 2 { vec![0, 255] } else { l }
        }
    };
    let mut out = Vec::new();
    for r in &levels {
        for g in &levels {
            for bl in &levels {
                let c = Rgb8::new(*r, *g, *bl);
                if !c.is_black() {
                    out.push(c.to_string());
                }
            }
        }
    }
    out
}

/// The colour a light of this kind really shows for `show` (nearest it can), if a colour.
pub fn shown_colour(kind: Option<&OutputKind>, show: &str) -> Option<String> {
    let c: Rgb8 = show.parse().ok()?;
    match kind {
        Some(OutputKind::Indicator { colour: depth }) => match colour::map(depth, c) {
            OutputState::Colour(x) => Some(x.to_string()),
            OutputState::Off => Some("#000000".into()),
            _ => None,
        },
        _ => Some(c.to_string()),
    }
}

pub fn idle_name(i: Idle) -> DeviceIdle {
    match i {
        Idle::Release => DeviceIdle::Release,
        Idle::Off => DeviceIdle::Off,
    }
}

pub fn idle_of(i: DeviceIdle) -> Idle {
    match i {
        DeviceIdle::Release => Idle::Release,
        DeviceIdle::Off => Idle::Off,
    }
}

pub fn sources_of(list: &[DeviceSource]) -> Option<Sources> {
    let mut s: Option<Sources> = None;
    for x in list {
        let src = match x {
            DeviceSource::Game => Source::Game,
            DeviceSource::Replay => Source::Replay,
            DeviceSource::Mock => Source::Mock,
        };
        s = Some(match s {
            None => Sources::only(src),
            Some(s) => s.with(src),
        });
    }
    s
}

pub fn source_names(s: Sources) -> Vec<DeviceSource> {
    [
        (Source::Game, DeviceSource::Game),
        (Source::Replay, DeviceSource::Replay),
        (Source::Mock, DeviceSource::Mock),
    ]
    .into_iter()
    .filter(|(x, _)| s.has(*x))
    .map(|(_, n)| n)
    .collect()
}

pub fn options(entry: Option<&DeviceEntry>) -> DeviceOptions {
    match entry {
        Some(e) => DeviceOptions {
            label: e.label.clone(),
            idle: idle_name(e.idle),
            accept: source_names(e.accept),
        },
        None => DeviceOptions {
            label: None,
            idle: DeviceIdle::Release,
            accept: vec![DeviceSource::Game],
        },
    }
}

/// Why a stored binding does nothing on this device (`desc`: its descriptor, when known).
pub fn skip_of(bd: &Binding, desc: Option<&Descriptor>) -> Option<BindingSkip> {
    let Some(sig) = SignalId::of(&bd.signal) else {
        return Some(BindingSkip::UnknownSignal);
    };
    if sig.def().class == Class::Identity {
        return Some(BindingSkip::IdentitySignal);
    }
    let d = desc?;
    match d.output(&bd.output) {
        None => Some(BindingSkip::NoSuchOutput),
        Some(o) if !engine_bindable(&o.kind) => Some(BindingSkip::NotBindable),
        Some(_) => None,
    }
}

fn engine_bindable(k: &OutputKind) -> bool {
    matches!(
        k,
        OutputKind::Indicator { .. } | OutputKind::Level { .. } | OutputKind::Text { .. }
    )
}

/// Lights the screen offers in the picker: lights (indicators) only in this version; level and
/// text outputs work in the engine but wait for a real device that has one (spec Open 7).
pub fn screen_bindable(k: &OutputKind) -> bool {
    matches!(k, OutputKind::Indicator { .. })
}

/// Lights with an enabled binding this build can use.
pub fn bound_count(entry: Option<&DeviceEntry>, desc: Option<&Descriptor>) -> u32 {
    let Some(e) = entry else { return 0 };
    let mut outs: Vec<&OutputId> = e
        .bindings
        .iter()
        .filter(|bd| bd.enabled && skip_of(bd, desc).is_none())
        .map(|bd| &bd.output)
        .collect();
    outs.sort();
    outs.dedup();
    outs.len() as u32
}

/// What the screen lists: the registry's devices (connected first by state), then the ones the
/// channel's profile remembers that this session has not seen.
pub fn summaries(
    seen: &[DeviceStatus],
    table: &DevicesTable,
    modes: &HashMap<DeviceId, b::DeviceMode>,
    support: &dyn Fn(&DeviceId) -> Option<DeviceSupport>,
) -> Vec<DeviceSummary> {
    let mut out: Vec<DeviceSummary> = seen
        .iter()
        .map(|s| {
            summary(
                &s.id,
                Some(s),
                table.device(&s.id),
                modes.get(&s.id),
                support,
            )
        })
        .collect();
    for e in &table.devices {
        if !seen.iter().any(|s| s.id == e.id) {
            out.push(summary(&e.id, None, Some(e), None, support));
        }
    }
    let rank = |s: DeviceStateName| match s {
        DeviceStateName::Connected => 0,
        DeviceStateName::NoAccess | DeviceStateName::Busy => 1,
        DeviceStateName::Error | DeviceStateName::Refused => 2,
        DeviceStateName::Disconnected => 3,
    };
    out.sort_by_key(|d| rank(d.state));
    out
}

pub fn summary(
    id: &DeviceId,
    status: Option<&DeviceStatus>,
    entry: Option<&DeviceEntry>,
    mode: Option<&b::DeviceMode>,
    support: &dyn Fn(&DeviceId) -> Option<DeviceSupport>,
) -> DeviceSummary {
    let desc = status.and_then(|s| s.descriptor.as_ref());
    let state = status.map_or(DeviceStateName::Disconnected, |s| state_name(s.state));
    let connected = status.map_or(0, |s| s.connected as u32);
    DeviceSummary {
        id: id.to_string(),
        model_id: id.model().to_string(),
        label: entry.and_then(|e| e.label.clone()),
        model: desc.map(|d| d.model.clone()),
        state,
        remembered: entry.is_some(),
        connected,
        bound: bound_count(entry, desc),
        mode: (connected > 0)
            .then(|| mode.copied().map(mode_name))
            .flatten(),
        support: support(id),
    }
}

fn kind_name(k: &OutputKind) -> OutputKindName {
    match k {
        OutputKind::Indicator { .. } => OutputKindName::Indicator,
        OutputKind::Level { .. } => OutputKindName::Level,
        OutputKind::Text { .. } => OutputKindName::Text,
        OutputKind::Image { .. } => OutputKindName::Image,
        OutputKind::Haptic => OutputKindName::Haptic,
    }
}

/// The outputs and groups of a described device, with what each shows now.
pub fn outputs(
    desc: &Descriptor,
    entry: Option<&DeviceEntry>,
    wanted: &BTreeMap<OutputId, OutputState>,
    testing: &[OutputId],
) -> (Vec<DeviceOutput>, Vec<DeviceGroup>) {
    let outs = desc
        .outputs
        .iter()
        .map(|o| DeviceOutput {
            id: o.id.to_string(),
            label: o.label.clone(),
            kind: kind_name(&o.kind),
            colours: match &o.kind {
                OutputKind::Indicator { colour } => palette(colour),
                _ => Vec::new(),
            },
            steps: match o.kind {
                OutputKind::Level { steps } => Some(steps),
                _ => None,
            },
            chars: match o.kind {
                OutputKind::Text { chars } => Some(chars),
                _ => None,
            },
            bindable: screen_bindable(&o.kind),
            shown: shown(wanted.get(&o.id).unwrap_or(&OutputState::Release)),
            testing: testing.contains(&o.id),
            bindings: entry.map_or(0, |e| {
                e.bindings.iter().filter(|bd| bd.output == o.id).count() as u32
            }),
        })
        .collect();
    let groups = desc
        .layout
        .iter()
        .map(|g| DeviceGroup {
            name: g.name.clone(),
            outputs: g.outputs.iter().map(ToString::to_string).collect(),
        })
        .collect();
    (outs, groups)
}

fn blink_name(b: Blink) -> RuleBlink {
    match b {
        Blink::None => RuleBlink::None,
        Blink::Slow => RuleBlink::Slow,
        Blink::Fast => RuleBlink::Fast,
    }
}

pub fn blink_of(b: RuleBlink) -> Blink {
    match b {
        RuleBlink::None => Blink::None,
        RuleBlink::Slow => Blink::Slow,
        RuleBlink::Fast => Blink::Fast,
    }
}

pub fn show_text(s: Show) -> String {
    match s {
        Show::Colour(c) => c.to_string(),
        Show::Off => "off".into(),
        Show::Release => "release".into(),
        Show::Pass => "pass".into(),
        Show::Level => "level".into(),
        Show::Text => "text".into(),
    }
}

fn when_view(w: &When) -> RuleWhen {
    match w {
        When::State(k) => RuleWhen::State { key: k.clone() },
        When::Caution => RuleWhen::Caution,
        When::NoValue => RuleWhen::NoValue,
        When::Active => RuleWhen::Active,
        When::Below(v) => RuleWhen::Below { value: *v },
        When::AtLeast(v) => RuleWhen::AtLeast { value: *v },
        When::Any => RuleWhen::Any,
    }
}

pub fn rule_view(r: &Rule, kind: Option<&OutputKind>) -> BindingRule {
    let show = show_text(r.show);
    BindingRule {
        when: when_view(&r.when),
        shown: shown_colour(kind, &show),
        show,
        blink: blink_name(r.blink),
    }
}

fn rule(when: When, show: Show, blink: Blink) -> Rule {
    Rule { when, show, blink }
}

/// The keys a rule can name for a signal (`ON` and `OFF` for a yes/no signal).
pub fn state_keys(sig: SignalId) -> Vec<String> {
    match sig.def().kind {
        Kind::State { keys } => keys.iter().map(|k| (*k).to_string()).collect(),
        Kind::Bool => vec!["ON".into(), "OFF".into()],
        _ => Vec::new(),
    }
}

fn severity_colour(s: Severity) -> (Rgb8, Blink) {
    match s {
        Severity::Info => (WHITE, Blink::None),
        Severity::Warn => (AMBER, Blink::Slow),
        Severity::Critical => (RED, Blink::Fast),
    }
}

/// What a binding with no map does, in words, for a light (spec section 7's defaults table).
pub fn default_lines(sig: SignalId, kind: Option<&OutputKind>) -> Vec<DefaultLine> {
    let line = |text: &str, show: Show, blink: Blink| {
        let show = show_text(show);
        DefaultLine {
            text: text.into(),
            shown: shown_colour(kind, &show),
            show,
            blink: blink_name(blink),
        }
    };
    let none = line(
        "No value: the device's own colour",
        Show::Release,
        Blink::None,
    );
    match kind {
        Some(OutputKind::Level { .. }) => {
            return vec![line("Shows the value as a level", Show::Level, Blink::None)];
        }
        Some(OutputKind::Text { .. }) => {
            return vec![line("Shows the value as text", Show::Text, Blink::None)];
        }
        _ => {}
    }
    match sig.def().kind {
        Kind::State { .. } => vec![
            line(
                "Caution: amber, slow blink",
                Show::Colour(AMBER),
                Blink::Slow,
            ),
            line("On: green", Show::Colour(GREEN), Blink::None),
            line(
                "Off, or a state with no on or off: off",
                Show::Off,
                Blink::None,
            ),
            none,
        ],
        Kind::Bool => vec![
            line("Yes: green", Show::Colour(GREEN), Blink::None),
            line("No: off", Show::Off, Blink::None),
            none,
        ],
        Kind::AlertLevel { severity } | Kind::AlertPulse { severity } => {
            let (c, bl) = severity_colour(severity);
            let what = match severity {
                Severity::Info => "Active: white",
                Severity::Warn => "Active: amber, slow blink",
                Severity::Critical => "Active: red, fast blink",
            };
            vec![
                line(what, Show::Colour(c), bl),
                line(
                    "Not active: the next binding on this light decides",
                    Show::Pass,
                    Blink::None,
                ),
            ]
        }
        Kind::Pulse => vec![line(
            "The next binding on this light decides",
            Show::Pass,
            Blink::None,
        )],
        _ => vec![line(
            "The device's own colour (a number needs your own rules on a light)",
            Show::Release,
            Blink::None,
        )],
    }
}

/// Where "Customise" starts for a binding with no map: the defaults written out as rules
/// where a rule can say them.
pub fn seed_rules(sig: SignalId) -> Vec<Rule> {
    match sig.def().kind {
        Kind::State { keys } => {
            let mut v = vec![rule(When::Caution, Show::Colour(AMBER), Blink::Slow)];
            v.extend(
                keys.iter()
                    .map(|k| rule(When::State((*k).into()), Show::Off, Blink::None)),
            );
            v.push(rule(When::NoValue, Show::Release, Blink::None));
            v
        }
        Kind::Bool => vec![
            rule(When::State("ON".into()), Show::Colour(GREEN), Blink::None),
            rule(When::State("OFF".into()), Show::Off, Blink::None),
            rule(When::NoValue, Show::Release, Blink::None),
        ],
        Kind::AlertLevel { severity } | Kind::AlertPulse { severity } => {
            let (c, bl) = severity_colour(severity);
            vec![
                rule(When::Active, Show::Colour(c), bl),
                rule(When::Any, Show::Pass, Blink::None),
            ]
        }
        Kind::Number { min, max, .. } => {
            let at = match (min, max) {
                (Some(lo), Some(hi)) if hi > lo => lo + (hi - lo) / 4.0,
                _ => 25.0,
            };
            vec![
                rule(When::NoValue, Show::Release, Blink::None),
                rule(When::Below(at), Show::Colour(RED), Blink::None),
                rule(When::Any, Show::Colour(GREEN), Blink::None),
            ]
        }
        Kind::Count => vec![
            rule(When::NoValue, Show::Release, Blink::None),
            rule(When::AtLeast(1.0), Show::Colour(GREEN), Blink::None),
            rule(When::Any, Show::Off, Blink::None),
        ],
        _ => vec![rule(When::Any, Show::Pass, Blink::None)],
    }
}

/// One device's bindings with their effective rules, colours as the device will show them.
pub fn bindings(
    id: &DeviceId,
    entry: Option<&DeviceEntry>,
    desc: Option<&Descriptor>,
    read_only: bool,
) -> DeviceBindings {
    let list = entry.map_or(&[][..], |e| &e.bindings[..]);
    DeviceBindings {
        device: id.to_string(),
        read_only,
        bindings: list
            .iter()
            .enumerate()
            .map(|(i, bd)| binding(i, bd, desc))
            .collect(),
    }
}

fn binding(i: usize, bd: &Binding, desc: Option<&Descriptor>) -> DeviceBinding {
    let sig = SignalId::of(&bd.signal);
    let kind = desc.and_then(|d| d.output(&bd.output)).map(|o| &o.kind);
    DeviceBinding {
        index: i as u32,
        output: bd.output.to_string(),
        signal: bd.signal.clone(),
        enabled: bd.enabled,
        priority: bd.priority,
        effective_priority: bd
            .priority
            .unwrap_or_else(|| sig.map_or(0, engine::default_priority)),
        rules: bd
            .map
            .as_ref()
            .map(|m| m.iter().map(|r| rule_view(r, kind)).collect()),
        defaults: match (&bd.map, sig) {
            (None, Some(s)) => default_lines(s, kind),
            _ => Vec::new(),
        },
        seed: match sig {
            Some(s) if bd.map.is_none() => {
                seed_rules(s).iter().map(|r| rule_view(r, kind)).collect()
            }
            _ => Vec::new(),
        },
        skipped: skip_of(bd, desc),
        verified: sig.is_none_or(|s| s.def().verified),
    }
}

fn kind_text(k: &Kind) -> &'static str {
    match k {
        Kind::Bool => "bool",
        Kind::State { .. } => "state",
        Kind::Number { .. } => "number",
        Kind::Count => "count",
        Kind::Ratios { .. } => "ratios",
        Kind::AlertLevel { .. } => "alert_level",
        Kind::AlertPulse { .. } => "alert_pulse",
        Kind::Pulse => "pulse",
        Kind::TimeMs => "time",
        Kind::Text { .. } => "text",
    }
}

/// `signals_catalogue`: every signal of `starorg-signals`, in catalogue order.
pub fn catalogue() -> SignalsCatalogue {
    SignalsCatalogue {
        version: CATALOGUE_VERSION,
        signals: SignalId::all()
            .map(|s| {
                let d = s.def();
                SignalInfo {
                    id: d.id.to_string(),
                    family: d.family.prefix().to_string(),
                    kind: kind_text(&d.kind).to_string(),
                    class: match d.class {
                        Class::Plain => "plain",
                        Class::Identity => "identity",
                    }
                    .to_string(),
                    verified: d.verified,
                    states: state_keys(s),
                    unit: match d.kind {
                        Kind::Number { unit, .. } if !unit.as_str().is_empty() => {
                            Some(unit.as_str().to_string())
                        }
                        _ => None,
                    },
                    severity: match d.kind {
                        Kind::AlertLevel { severity } | Kind::AlertPulse { severity } => {
                            Some(severity.as_str().to_string())
                        }
                        _ => None,
                    },
                    needs_ship: d.needs_ship,
                    bindable: d.class == Class::Plain && d.retired.is_none(),
                }
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_two_bit_light_offers_sixty_three_colours_and_on_off_one() {
        let rgb = ColourDepth::Rgb {
            bits: 2,
            levels: vec![0, 85, 170, 255],
        };
        let p = palette(&rgb);
        assert_eq!(p.len(), 63);
        assert!(p.contains(&"#ff0000".to_string()));
        assert!(!p.contains(&"#000000".to_string()));
        assert_eq!(palette(&ColourDepth::OnOff), ["#ffffff"]);
        // Amber is shown as the nearest colour the light can show.
        let k = OutputKind::Indicator { colour: rgb };
        assert_eq!(
            shown_colour(Some(&k), "#ffbf00").as_deref(),
            Some("#ffaa00")
        );
    }

    #[test]
    fn the_catalogue_lists_every_signal_and_identity_ones_cannot_be_bound() {
        let c = catalogue();
        assert_eq!(c.signals.len(), SignalId::all().count());
        for s in &c.signals {
            if s.class == "identity" {
                assert!(!s.bindable, "{}", s.id);
            }
        }
        let gear = c.signals.iter().find(|s| s.id == "control.gear").unwrap();
        assert_eq!(gear.kind, "state");
        assert!(!gear.states.is_empty());
    }
}
