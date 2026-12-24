//! The device commands' logic, shared by both backends (they differ only in where the profile
//! lives, which plugin rows they read and the native dialogs). Every change loads the
//! channel's profile, replaces `[devices]` and saves it under the channel's profile lock.

use std::str::FromStr;

use starorg_devices::{DeviceId, OutputId, Rgb8};
use starorg_plugin_host::bindings::store::{self, MAX_BINDINGS, MAX_DEVICES, MAX_LABEL, MAX_RULES};
use starorg_plugin_host::bindings::{Binding, DeviceEntry, DevicesTable, Rule, Show, When};
use starorg_signals::{Class, SignalId};

use super::{rules, view};
use crate::contract::devices::*;
use crate::contract::types::{AppError, ChannelRef, CmdResult, ErrorCode};

/// What a change to a table a newer version wrote says.
pub const READ_ONLY: &str =
    "These lights were set up in a newer version. They are shown here but cannot be changed.";

pub fn invalid(msg: impl Into<String>) -> AppError {
    AppError::new(ErrorCode::Invalid, msg)
}

pub fn parse_id(s: &str) -> CmdResult<DeviceId> {
    s.parse()
        .map_err(|_| invalid(format!("not a device id: {s}")))
}

fn parse_output(s: &str) -> CmdResult<OutputId> {
    OutputId::new(s).ok_or_else(|| invalid(format!("not a light id: {s}")))
}

/// The channel's `[devices]` as loaded, with what the load said.
pub struct Loaded {
    pub table: DevicesTable,
    pub warnings: Vec<String>,
    /// The whole table was refused (an entry that is not signal to light, R29).
    pub error: Option<String>,
}

pub fn load<B: DeviceBackend + ?Sized>(b: &B, ch: &ChannelRef) -> CmdResult<Loaded> {
    let profile = b.devices_profile(ch)?;
    Ok(match store::load(&profile) {
        Ok((table, warnings)) => Loaded {
            table,
            warnings,
            error: None,
        },
        Err(e) => {
            let mut table = DevicesTable::new();
            table.read_only = true;
            Loaded {
                table,
                warnings: Vec::new(),
                error: Some(e.to_string()),
            }
        }
    })
}

/// The table the engine drives the devices with: empty when the channel has none or it was
/// refused.
pub fn engine_table<B: DeviceBackend + ?Sized>(b: &B, ch: &ChannelRef) -> DevicesTable {
    match load(b, ch) {
        Ok(l) if l.error.is_none() => l.table,
        _ => DevicesTable::new(),
    }
}

/// Load, change, write `[devices]`, save: under the channel's profile lock. Refused for a
/// table a newer version wrote, or one that was refused on load.
pub fn edit<B: DeviceBackend + ?Sized, R>(
    b: &B,
    ch: &ChannelRef,
    f: impl FnOnce(&mut DevicesTable) -> CmdResult<R>,
) -> CmdResult<R> {
    let lock = b.devices_runtime().profile_lock(ch);
    let guard = lock
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut profile = b.devices_profile(ch)?;
    let (mut table, _) = store::load(&profile).map_err(|e| invalid(e.to_string()))?;
    if table.read_only {
        return Err(invalid(READ_ONLY));
    }
    let r = f(&mut table)?;
    table
        .write_into(&mut profile)
        .map_err(|_| invalid(READ_ONLY))?;
    b.devices_profile_save(ch, &profile)?;
    drop(guard);
    b.devices_runtime().table_changed(ch, &table);
    Ok(r)
}

/// The device's entry, made when there is none.
fn entry_mut<'a>(t: &'a mut DevicesTable, id: &DeviceId) -> CmdResult<&'a mut DeviceEntry> {
    if let Some(i) = t.devices.iter().position(|d| &d.id == id) {
        return Ok(&mut t.devices[i]);
    }
    if t.devices.len() >= MAX_DEVICES {
        return Err(invalid(format!(
            "A channel keeps lights for {MAX_DEVICES} devices at most."
        )));
    }
    t.devices.push(DeviceEntry::new(id.clone()));
    Ok(t.devices.last_mut().expect("pushed"))
}

fn support<B: DeviceBackend + ?Sized>(b: &B) -> impl Fn(&DeviceId) -> Option<DeviceSupport> + '_ {
    move |id| b.devices_support(id)
}

/// The screen asks: the first command after a while runs a round at once (scan included), so
/// it never opens on an empty list; later ones leave it to the tick.
fn fresh<B: DeviceBackend + ?Sized>(b: &B) {
    let rt = b.devices_runtime();
    if rt.screen_seen() || !rt.attached() {
        rt.tick(b);
        rt.sync();
    }
}

/// `devices_list`.
pub fn list<B: DeviceBackend + ?Sized>(b: &B, ch: &ChannelRef) -> CmdResult<DevicesStatus> {
    fresh(b);
    let rt = b.devices_runtime();
    let l = load(b, ch)?;
    let availability = b.devices_availability();
    let enabled = b.devices_switch();
    let driving = rt.driving();
    let modes = if driving.as_ref() == Some(ch) {
        rt.modes()
    } else {
        Default::default()
    };
    let on = enabled && availability == DevicesAvailability::Available;
    let seen = if on {
        rt.registry().devices()
    } else {
        Vec::new()
    };
    let sup = support(b);
    Ok(DevicesStatus {
        channel: ch.clone(),
        availability,
        enabled,
        provider: b.devices_provider(),
        driving,
        read_only: l.table.read_only,
        load_error: l.error,
        warnings: l.warnings,
        devices: view::summaries(&seen, &l.table, &modes, &sup),
    })
}

/// `device_outputs`.
pub fn detail<B: DeviceBackend + ?Sized>(
    b: &B,
    ch: &ChannelRef,
    device: &str,
) -> CmdResult<DeviceDetail> {
    let id = parse_id(device)?;
    fresh(b);
    let rt = b.devices_runtime();
    let l = load(b, ch)?;
    let status = rt.registry().devices().into_iter().find(|d| d.id == id);
    let entry = l.table.device(&id);
    if status.is_none() && entry.is_none() {
        return Err(AppError::new(ErrorCode::NotFound, "No such device."));
    }
    let modes = if rt.driving().as_ref() == Some(ch) {
        rt.modes()
    } else {
        Default::default()
    };
    let sup = support(b);
    let summary = view::summary(&id, status.as_ref(), entry, modes.get(&id), &sup);
    let desc = status.as_ref().and_then(|s| s.descriptor.as_ref());
    let (outputs, groups) = desc
        .map(|d| view::outputs(d, entry, &rt.registry().wanted(&id), &rt.testing(&id)))
        .unwrap_or_default();
    Ok(DeviceDetail {
        linux_rule: (summary.state == DeviceStateName::NoAccess)
            .then(|| rules::linux_rule(id.vendor))
            .flatten(),
        device: summary,
        mapped: desc.is_none_or(|d| d.mapped),
        outputs,
        groups,
        options: view::options(entry),
        read_only: l.table.read_only,
    })
}

/// `device_bindings`.
pub fn bindings<B: DeviceBackend + ?Sized>(
    b: &B,
    ch: &ChannelRef,
    device: &str,
) -> CmdResult<DeviceBindings> {
    let id = parse_id(device)?;
    fresh(b);
    let l = load(b, ch)?;
    let status = b
        .devices_runtime()
        .registry()
        .devices()
        .into_iter()
        .find(|d| d.id == id);
    Ok(view::bindings(
        &id,
        l.table.device(&id),
        status.as_ref().and_then(|s| s.descriptor.as_ref()),
        l.table.read_only,
    ))
}

fn when_of(w: &RuleWhen) -> CmdResult<When> {
    let num = |v: f64| {
        if v.is_finite() {
            Ok(v)
        } else {
            Err(invalid("a rule's number must be a number"))
        }
    };
    Ok(match w {
        RuleWhen::State { key } => {
            let k = key.trim();
            if k.is_empty() || k.chars().count() > 32 || k.chars().any(char::is_control) {
                return Err(invalid("a state is one word of at most 32 characters"));
            }
            When::State(k.to_string())
        }
        RuleWhen::Caution => When::Caution,
        RuleWhen::NoValue => When::NoValue,
        RuleWhen::Active => When::Active,
        RuleWhen::Below { value } => When::Below(num(*value)?),
        RuleWhen::AtLeast { value } => When::AtLeast(num(*value)?),
        RuleWhen::Any => When::Any,
    })
}

pub fn show_of(s: &str) -> CmdResult<Show> {
    Ok(match s {
        "off" => Show::Off,
        "release" => Show::Release,
        "pass" => Show::Pass,
        "level" => Show::Level,
        "text" => Show::Text,
        c => Show::Colour(Rgb8::from_str(c).map_err(|_| invalid(format!("not a colour: {c}")))?),
    })
}

/// A binding as the screen sent it, checked: a light id, a known signal that is not an
/// identity signal, at most 16 rules. It joins a signal to a light and nothing else.
pub fn binding_of(input: &BindingInput) -> CmdResult<Binding> {
    let output = parse_output(&input.output)?;
    let sig = SignalId::of(&input.signal)
        .ok_or_else(|| invalid(format!("unknown signal: {}", input.signal)))?;
    if sig.def().class == Class::Identity {
        return Err(invalid(
            "Signals that can name a person or a place cannot light a device in this version.",
        ));
    }
    let map = match &input.rules {
        None => None,
        Some(rs) => {
            if rs.len() > MAX_RULES {
                return Err(invalid(format!("A light keeps {MAX_RULES} rules at most.")));
            }
            Some(
                rs.iter()
                    .map(|r| {
                        Ok(Rule {
                            when: when_of(&r.when)?,
                            show: show_of(&r.show)?,
                            blink: view::blink_of(r.blink),
                        })
                    })
                    .collect::<CmdResult<Vec<_>>>()?,
            )
        }
    };
    Ok(Binding {
        output,
        signal: sig.as_str().to_string(),
        enabled: input.enabled,
        priority: input.priority,
        map,
    })
}

/// A described device must have the light; a remembered one that is not plugged in takes
/// any light id (its descriptor comes with the next connect).
fn check_output<B: DeviceBackend + ?Sized>(b: &B, id: &DeviceId, out: &OutputId) -> CmdResult<()> {
    fresh(b);
    let desc = b
        .devices_runtime()
        .registry()
        .devices()
        .into_iter()
        .find(|d| &d.id == id)
        .and_then(|d| d.descriptor);
    if let Some(d) = desc {
        match d.output(out) {
            None => return Err(invalid("This device has no such light.")),
            Some(o) if !view::screen_bindable(&o.kind) => {
                return Err(invalid("This output cannot be bound from this screen yet."));
            }
            Some(_) => {}
        }
    }
    Ok(())
}

pub fn save_binding<B: DeviceBackend + ?Sized>(
    b: &B,
    req: &DeviceBindingSaveRequest,
) -> CmdResult<DeviceBindings> {
    let id = parse_id(&req.device)?;
    let binding = binding_of(&req.binding)?;
    check_output(b, &id, &binding.output)?;
    edit(b, &req.channel, |t| {
        let e = entry_mut(t, &id)?;
        match req.index {
            Some(i) => {
                let slot = e
                    .bindings
                    .get_mut(i as usize)
                    .ok_or_else(|| invalid("That binding is gone; the list was read again."))?;
                *slot = binding;
            }
            None => {
                if e.bindings.len() >= MAX_BINDINGS {
                    return Err(invalid(format!(
                        "A device keeps {MAX_BINDINGS} bindings at most."
                    )));
                }
                e.bindings.push(binding);
            }
        }
        Ok(())
    })?;
    bindings(b, &req.channel, &req.device)
}

pub fn delete_binding<B: DeviceBackend + ?Sized>(
    b: &B,
    req: &DeviceBindingDeleteRequest,
) -> CmdResult<DeviceBindings> {
    let id = parse_id(&req.device)?;
    edit(b, &req.channel, |t| {
        let e = t
            .devices
            .iter_mut()
            .find(|d| d.id == id)
            .ok_or_else(|| invalid("That binding is gone; the list was read again."))?;
        if (req.index as usize) >= e.bindings.len() {
            return Err(invalid("That binding is gone; the list was read again."));
        }
        e.bindings.remove(req.index as usize);
        Ok(())
    })?;
    bindings(b, &req.channel, &req.device)
}

/// A label as the user typed it: trimmed, one line of at most 64 characters, empty for none.
pub fn label_of(l: Option<&str>) -> CmdResult<Option<String>> {
    let Some(l) = l.map(str::trim).filter(|l| !l.is_empty()) else {
        return Ok(None);
    };
    if l.chars().count() > MAX_LABEL || l.chars().any(char::is_control) {
        return Err(invalid(format!(
            "A name is one line of at most {MAX_LABEL} characters."
        )));
    }
    Ok(Some(l.to_string()))
}

pub fn save_options<B: DeviceBackend + ?Sized>(
    b: &B,
    req: &DeviceOptionsRequest,
) -> CmdResult<DeviceDetail> {
    let id = parse_id(&req.device)?;
    let label = label_of(req.label.as_deref())?;
    let accept = view::sources_of(&req.accept)
        .ok_or_else(|| invalid("A device follows the game at least."))?;
    edit(b, &req.channel, |t| {
        let e = entry_mut(t, &id)?;
        e.label = label;
        e.idle = view::idle_of(req.idle);
        e.accept = accept;
        Ok(())
    })?;
    detail(b, &req.channel, &req.device)
}

pub fn forget<B: DeviceBackend + ?Sized>(
    b: &B,
    ch: &ChannelRef,
    device: &str,
) -> CmdResult<DevicesStatus> {
    let id = parse_id(device)?;
    edit(b, ch, |t| {
        t.devices.retain(|d| d.id != id);
        Ok(())
    })?;
    list(b, ch)
}

pub fn test<B: DeviceBackend + ?Sized>(b: &B, req: &DeviceTestRequest) -> CmdResult<()> {
    let id = parse_id(&req.device)?;
    let out = parse_output(&req.output)?;
    fresh(b);
    b.devices_runtime().test(&id, &out).map_err(invalid)
}

/// "Try again": the device's units are closed and the next scan (now) opens them again.
pub fn retry<B: DeviceBackend + ?Sized>(
    b: &B,
    ch: &ChannelRef,
    device: &str,
) -> CmdResult<DevicesStatus> {
    let id = parse_id(device)?;
    if b.devices_runtime().running() {
        let _ = b.devices_runtime().registry().retry(&id);
    }
    list(b, ch)
}
