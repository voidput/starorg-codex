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

/// Under the channel's profile lock: `f` is the only one that reads or writes its
/// `profile.toml`. Not reentrant.
fn locked<B: DeviceBackend + ?Sized, R>(b: &B, ch: &ChannelRef, f: impl FnOnce(&str) -> R) -> R {
    let key = b.devices_channel_key(ch);
    let lock = b.devices_runtime().profile_lock(&key);
    let _held = lock
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    f(&key)
}

pub fn load<B: DeviceBackend + ?Sized>(b: &B, ch: &ChannelRef) -> CmdResult<Loaded> {
    locked(b, ch, |_| load_held(b, ch))
}

/// [`load`] by a caller that holds the profile lock.
fn load_held<B: DeviceBackend + ?Sized>(b: &B, ch: &ChannelRef) -> CmdResult<Loaded> {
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
/// refused. The caller holds the profile lock.
pub fn engine_table<B: DeviceBackend + ?Sized>(b: &B, ch: &ChannelRef) -> DevicesTable {
    match load_held(b, ch) {
        Ok(l) if l.error.is_none() => l.table,
        _ => DevicesTable::new(),
    }
}

/// Load, change, write `[devices]`, save, and hand the table to the engine: all under the
/// channel's profile lock. Refused for a table a newer version wrote, or one that was refused
/// on load.
pub fn edit<B: DeviceBackend + ?Sized, R>(
    b: &B,
    ch: &ChannelRef,
    f: impl FnOnce(&mut DevicesTable) -> CmdResult<R>,
) -> CmdResult<R> {
    locked(b, ch, |key| {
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
        b.devices_runtime().table_changed(key, &table);
        Ok(r)
    })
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
        if rt.tick(b) {
            rt.sync();
        }
        // The tick thread goes on from here (it sleeps while devices are off).
        rt.wake();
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
    let modes = if rt.drives(&b.devices_channel_key(ch)) {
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
        lights_work: b.devices_lights_work(),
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
    let modes = if rt.drives(&b.devices_channel_key(ch)) {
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

const GONE: &str = "That binding changed in the meantime; the list was read again.";

/// The binding at `index`, only while it is the one the screen showed there: another window,
/// or an editor left open over another device, must not change a different one.
fn at_index<'a>(
    e: &'a mut DeviceEntry,
    index: u32,
    expect: Option<&BindingExpect>,
) -> CmdResult<&'a mut Binding> {
    let gone = || AppError::new(ErrorCode::Stale, GONE);
    let x = expect.ok_or_else(|| invalid("a change of a binding names the one it changes"))?;
    e.bindings
        .get_mut(index as usize)
        .filter(|b| b.output.as_str() == x.output && b.signal == x.signal)
        .ok_or_else(gone)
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
            Some(i) => *at_index(e, i, req.expect.as_ref())? = binding,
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
            .ok_or_else(|| AppError::new(ErrorCode::Stale, GONE))?;
        at_index(e, req.index, req.expect.as_ref())?;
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

/// `device_layout_export`: the device's bindings to a file the user picks (no serial).
pub fn layout_export<B: DeviceBackend + ?Sized>(
    b: &B,
    ch: &ChannelRef,
    device: &str,
) -> CmdResult<DeviceLayoutExport> {
    let id = parse_id(device)?;
    fresh(b);
    let l = load(b, ch)?;
    if l.error.is_some() {
        return Err(invalid(
            "The lights saved for this channel were not loaded.",
        ));
    }
    let list = l
        .table
        .device(&id)
        .map(|e| e.bindings.clone())
        .unwrap_or_default();
    let model = b
        .devices_runtime()
        .registry()
        .devices()
        .into_iter()
        .find(|d| d.id == id)
        .and_then(|d| d.descriptor.map(|x| x.model));
    let text = super::layout::export(&id, model.as_deref(), &list);
    let file_name = format!("lights-{}.toml", id.model().to_string().replace(':', "-"));
    let path = match b.devices_pick_save(&file_name) {
        Some(p) => {
            b.devices_write_file(&p, &text)?;
            Some(p.display().to_string())
        }
        None => None,
    };
    Ok(DeviceLayoutExport {
        path,
        file_name,
        lights: list.len() as u32,
    })
}

/// `device_layout_import`: pick a file and preview it, or with the preview's token replace
/// the device's bindings.
pub fn layout_import<B: DeviceBackend + ?Sized>(
    b: &B,
    req: &DeviceLayoutImportRequest,
) -> CmdResult<DeviceLayoutImport> {
    let id = parse_id(&req.device)?;
    let rt = b.devices_runtime();
    if let Some(token) = &req.token {
        let p = rt
            .take_import(token)
            .filter(|p| p.channel == req.channel && p.device == id)
            .ok_or_else(|| invalid("That preview is gone: import the file again."))?;
        for x in &p.bindings {
            // Plugged in only after the preview: its lights are known now.
            check_output(b, &id, &x.output)?;
        }
        edit(b, &req.channel, |t| {
            let e = entry_mut(t, &id)?;
            // The user agreed to replace what the preview counted, not what came since.
            if e.bindings != p.replaces {
                return Err(AppError::new(
                    ErrorCode::Stale,
                    "The lights of this device changed since the preview: import the file again.",
                ));
            }
            e.bindings = p.bindings;
            Ok(())
        })?;
        return Ok(DeviceLayoutImport {
            preview: None,
            bindings: Some(bindings(b, &req.channel, &req.device)?),
        });
    }
    let Some(path) = b.devices_pick_open() else {
        return Ok(DeviceLayoutImport {
            preview: None,
            bindings: None,
        });
    };
    let text = b.devices_read_file(&path, super::layout::MAX_LAYOUT)?;
    fresh(b);
    let desc = rt
        .registry()
        .devices()
        .into_iter()
        .find(|d| d.id == id)
        .and_then(|d| d.descriptor);
    let parsed = super::layout::parse(&text, &id, desc.as_ref()).map_err(invalid)?;
    let l = load(b, &req.channel)?;
    if l.table.read_only {
        return Err(invalid(READ_ONLY));
    }
    let replaces = l
        .table
        .device(&id)
        .map(|e| e.bindings.clone())
        .unwrap_or_default();
    let replaced = replaces.len() as u32;
    let lights = parsed.bindings.len() as u32;
    let token = rt.keep_import(super::Pending {
        channel: req.channel.clone(),
        device: id,
        bindings: parsed.bindings,
        replaces,
    });
    Ok(DeviceLayoutImport {
        preview: Some(LayoutPreview {
            token,
            model: parsed.model,
            lights,
            replaces: replaced,
            skipped: parsed.skipped,
            warnings: parsed.warnings,
        }),
        bindings: None,
    })
}

/// `device_bindings_copy` ("Copy lights from another channel"): the `[devices]` table of
/// `from` replaces the one of `to`. Profiles keep everything else.
pub fn copy<B: DeviceBackend + ?Sized>(
    b: &B,
    from: &ChannelRef,
    to: &ChannelRef,
) -> CmdResult<DevicesStatus> {
    if from == to {
        return Err(invalid("Pick another channel to copy the lights from."));
    }
    let src = load(b, from)?;
    if src.error.is_some() || src.table.read_only {
        return Err(invalid(format!(
            "The lights of {} cannot be copied: they were not loaded, or a newer version wrote them.",
            from.channel
        )));
    }
    let devices = src.table.devices;
    edit(b, to, |t| {
        t.devices = devices;
        Ok(())
    })?;
    list(b, to)
}
