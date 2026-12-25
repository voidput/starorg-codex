//! Layout files (devices spec section 8, task D16; threat model R31): one device's bindings in
//! a file the user picks, to share or to keep.
//!
//! - Export writes `[layout]` (`format`, `device` without its serial, `model`) and the
//!   `[[binding]]` entries, nothing else: no serial, no label, no path, no command, no action.
//! - Import reads at most 64 KiB, refuses any key it does not list and any action key at any
//!   depth (through the `[devices]` parser, so the limits and R29 are the profile's own), a
//!   newer `format`, and a file made for another vendor, product or usage page. Bindings whose
//!   signal this build does not know, or whose light the device does not have, are listed and
//!   skipped. Nothing changes until the user confirms the preview.

use starorg_devices::{Descriptor, DeviceId};
use starorg_plugin_host::bindings::store;
use starorg_plugin_host::bindings::{Binding, DeviceEntry, DevicesTable};
use starorg_signals::{Class, SignalId};

use crate::contract::devices::{BindingSkip, LayoutSkipped};

/// The largest layout file read.
pub const MAX_LAYOUT: u64 = 64 * 1024;
/// The `format` of `[layout]` this build reads and writes.
pub const LAYOUT_FORMAT: i64 = 1;

const TOP_KEYS: &[&str] = &["layout", "binding"];
const LAYOUT_KEYS: &[&str] = &["format", "device", "model"];

/// The file's text for one device's bindings. `id` loses its serial here.
pub fn export(id: &DeviceId, model: Option<&str>, bindings: &[Binding]) -> String {
    let mut entry = DeviceEntry::new(id.model());
    entry.bindings = bindings.to_vec();
    let mut table = DevicesTable::new();
    table.devices.push(entry);
    let mut profile = toml::Table::new();
    // A new table is never read-only.
    let _ = table.write_into(&mut profile);
    let list = profile
        .get("devices")
        .and_then(|d| d.get("device"))
        .and_then(|d| d.get(0))
        .and_then(|d| d.get("binding"))
        .cloned()
        .unwrap_or_else(|| toml::Value::Array(Vec::new()));
    let mut head = toml::Table::new();
    head.insert("format".into(), LAYOUT_FORMAT.into());
    head.insert("device".into(), id.model().to_string().into());
    if let Some(m) = model {
        head.insert("model".into(), m.into());
    }
    // `[layout]` first, then the bindings, as the spec shows the file.
    let mut top = toml::Table::new();
    top.insert("layout".into(), toml::Value::Table(head));
    let mut rest = toml::Table::new();
    rest.insert("binding".into(), list);
    let mut text = toml::to_string(&top).unwrap_or_default();
    text.push('\n');
    text.push_str(&toml::to_string(&rest).unwrap_or_default());
    text
}

/// What an import would do, before it is confirmed.
#[derive(Debug, Clone, PartialEq)]
pub struct Parsed {
    pub model: Option<String>,
    /// The bindings that will replace the device's.
    pub bindings: Vec<Binding>,
    pub skipped: Vec<LayoutSkipped>,
    pub warnings: Vec<String>,
}

/// Reads a layout file for `target` (described by `desc` when it is connected). `Err`: the
/// whole file is refused, with why.
pub fn parse(text: &str, target: &DeviceId, desc: Option<&Descriptor>) -> Result<Parsed, String> {
    if text.len() as u64 > MAX_LAYOUT {
        return Err(format!(
            "A layout file is at most {} KiB.",
            MAX_LAYOUT / 1024
        ));
    }
    let t: toml::Table = text
        .parse()
        .map_err(|_| "This is not a light layout file.".to_string())?;
    if let Some(k) = t.keys().find(|k| !TOP_KEYS.contains(&k.as_str())) {
        return Err(format!(
            "A layout file holds lights only; `{k}` is not allowed."
        ));
    }
    let head = t
        .get("layout")
        .and_then(toml::Value::as_table)
        .ok_or("This is not a light layout file: it has no [layout].")?;
    if let Some(k) = head.keys().find(|k| !LAYOUT_KEYS.contains(&k.as_str())) {
        return Err(format!(
            "A layout file holds lights only; `layout.{k}` is not allowed."
        ));
    }
    match head.get("format") {
        None => {}
        Some(toml::Value::Integer(f)) if *f == LAYOUT_FORMAT => {}
        Some(toml::Value::Integer(f)) if *f > LAYOUT_FORMAT => {
            return Err("This layout was made by a newer version.".into());
        }
        Some(_) => return Err("This layout file's format is not one this version reads.".into()),
    }
    let device: DeviceId = head
        .get("device")
        .and_then(toml::Value::as_str)
        .ok_or("This layout file does not say which device it is for.")?
        .parse()
        .map_err(|_| "This layout file does not say which device it is for.".to_string())?;
    if device.serial.is_some() {
        return Err("A layout file names a model, never one device's serial number.".into());
    }
    if device != target.model() {
        return Err(format!(
            "This layout is for another device ({device}); this one is {}.",
            target.model()
        ));
    }
    let model = match head.get("model") {
        None => None,
        Some(toml::Value::String(s))
            if s.chars().count() <= 64 && !s.chars().any(char::is_control) =>
        {
            Some(s.clone())
        }
        Some(_) => return Err("The layout's model name is not one line of text.".into()),
    };
    // The bindings through the profile's own parser: R29 at any depth, the allowlist, the
    // limits. The id is the target's: a layout never carries one.
    let mut dev = toml::Table::new();
    dev.insert("id".into(), target.to_string().into());
    if let Some(b) = t.get("binding") {
        dev.insert("binding".into(), b.clone());
    }
    let mut devices = toml::Table::new();
    devices.insert("format".into(), 1.into());
    devices.insert(
        "device".into(),
        toml::Value::Array(vec![toml::Value::Table(dev)]),
    );
    let mut profile = toml::Table::new();
    profile.insert("devices".into(), toml::Value::Table(devices));
    let (table, warnings) = store::load(&profile).map_err(|e| e.to_string())?;
    let all = table
        .devices
        .into_iter()
        .next()
        .map(|e| e.bindings)
        .unwrap_or_default();
    let mut bindings = Vec::new();
    let mut skipped = Vec::new();
    for b in all {
        let why = match SignalId::of(&b.signal) {
            None => Some(BindingSkip::UnknownSignal),
            Some(s) if s.def().class == Class::Identity => Some(BindingSkip::IdentitySignal),
            Some(_) => match desc {
                // As the screen offers them: what it refuses to bind is not imported either.
                Some(d) => match d.output(&b.output) {
                    None => Some(BindingSkip::NoSuchOutput),
                    Some(o) if !super::view::screen_bindable(&o.kind) => {
                        Some(BindingSkip::NotBindable)
                    }
                    Some(_) => None,
                },
                None => None,
            },
        };
        match why {
            Some(why) => skipped.push(LayoutSkipped {
                output: b.output.to_string(),
                signal: b.signal.clone(),
                why,
            }),
            None => bindings.push(b),
        }
    }
    Ok(Parsed {
        model,
        bindings,
        skipped,
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use starorg_devices::OutputId;
    use starorg_devices::mock::panel_descriptor;

    fn panel() -> DeviceId {
        "ffff:0001:ff00/SN-0001".parse().unwrap()
    }

    fn b(output: &str, signal: &str) -> Binding {
        Binding::new(OutputId::new(output).unwrap(), signal)
    }

    #[test]
    fn an_export_never_carries_the_serial_and_reads_back() {
        let text = export(
            &panel(),
            Some("Test panel"),
            &[
                b("led.4", "control.gear"),
                b("led.1", "alert.missile_incoming"),
            ],
        );
        assert!(!text.contains("SN-0001"), "{text}");
        assert!(text.contains("device = \"ffff:0001:ff00\""), "{text}");
        assert!(!text.contains("label") && !text.contains("idle") && !text.contains("accept"));
        let p = parse(&text, &panel(), Some(&panel_descriptor())).unwrap();
        assert_eq!(p.bindings.len(), 2);
        assert_eq!(p.model.as_deref(), Some("Test panel"));
        assert!(p.skipped.is_empty());
    }

    #[test]
    fn another_device_a_newer_format_a_serial_and_extra_keys_are_refused() {
        let text = export(&panel(), None, &[b("led.0", "control.gear")]);
        let strip: DeviceId = "ffff:0002:ff00".parse().unwrap();
        assert!(
            parse(&text, &strip, None)
                .unwrap_err()
                .contains("another device")
        );
        let newer = text.replace("format = 1", "format = 2");
        assert!(parse(&newer, &panel(), None).unwrap_err().contains("newer"));
        let serial = text.replace("ffff:0001:ff00\"", "ffff:0001:ff00/SN-0001\"");
        assert!(
            parse(&serial, &panel(), None)
                .unwrap_err()
                .contains("serial")
        );
        let path = format!("{text}\n[run]\npath = \"/bin/sh\"\n");
        assert!(parse(&path, &panel(), None).unwrap_err().contains("`run`"));
        let action = text.replace(
            "signal = \"control.gear\"",
            "signal = \"control.gear\"\naction = \"eject\"",
        );
        assert!(
            parse(&action, &panel(), None)
                .unwrap_err()
                .contains("action")
        );
        let big = format!("{text}#{}", "x".repeat(70 * 1024));
        assert!(parse(&big, &panel(), None).unwrap_err().contains("KiB"));
        assert!(parse("not toml [[", &panel(), None).is_err());
    }

    /// What the screen refuses to bind is not imported behind its back.
    #[test]
    fn an_output_the_screen_does_not_offer_is_listed_and_skipped() {
        let strip: DeviceId = "ffff:0002:ff00".parse().unwrap();
        let text = export(
            &strip,
            None,
            &[b("bar", "ship.hull"), b("led.0", "control.gear")],
        );
        let d = starorg_devices::mock::strip_descriptor();
        let p = parse(&text, &strip, Some(&d)).unwrap();
        assert_eq!(p.bindings.len(), 1);
        assert_eq!(p.skipped[0].why, BindingSkip::NotBindable);
    }

    #[test]
    fn unknown_signals_and_missing_lights_are_listed_and_skipped() {
        let text = export(
            &panel(),
            None,
            &[
                b("led.0", "control.gear"),
                b("led.0", "control.from_a_newer_version"),
                b("led.42", "control.gear"),
            ],
        );
        let p = parse(&text, &panel(), Some(&panel_descriptor())).unwrap();
        assert_eq!(p.bindings.len(), 1);
        let why: Vec<BindingSkip> = p.skipped.iter().map(|s| s.why).collect();
        assert_eq!(why, [BindingSkip::UnknownSignal, BindingSkip::NoSuchOutput]);
        // Not plugged in: lights cannot be checked, only signals.
        let p = parse(&text, &panel(), None).unwrap();
        assert_eq!(p.bindings.len(), 2);
    }
}
