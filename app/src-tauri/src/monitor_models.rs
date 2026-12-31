//! What a monitor is called, for the player to read: its model ("XENEON EDGE").
//!
//! Tauri's own name for a monitor is what saved places are matched by, and stays that. On Windows
//! it is a device path (`\\.\DISPLAY4`), which tells a player nothing, so Windows is asked for the
//! model as well ([`found`], the display configuration API) and the two are joined by that path,
//! never by their order. On Linux Tauri's name already is what GTK knows the monitor by: the model
//! under Wayland; under X11 it can be the connector (`DP-2`).
//!
//! The text comes out of the hardware, so it is read as untrusted ([`clean`]). No name is `None`:
//! the window then says "Monitor 4" (TS `monitorName`), never the path.

/// The longest name shown (characters). The 13 an EDID holds and Windows' 63 fit.
const MAX: usize = 64;

/// One monitor as the display configuration names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// The device path, as Tauri's name (`\\.\DISPLAY4`).
    pub device: String,
    /// The model, as the monitor gives it; may be empty.
    pub model: String,
}

fn is_device(name: &str) -> bool {
    name.starts_with(r"\\")
}

/// A name from the hardware as one line of plain text: no control, direction or invisible
/// characters, at most [`MAX`]. `None` when nothing is left, or it is a device path.
pub fn clean(raw: &str) -> Option<String> {
    let hidden = |c: char| {
        c.is_control()
            || matches!(c, '\u{ad}' | '\u{61c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
                | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{fff9}'..='\u{fffd}' | '\u{e0000}'..='\u{e007f}')
    };
    let plain: String = raw
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .filter(|&c| !hidden(c))
        .collect();
    let line = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    let line: String = line.chars().take(MAX).collect();
    let line = line.trim_end();
    (!line.is_empty() && !is_device(line)).then(|| line.to_owned())
}

/// The model of the monitor Tauri calls `name`: for a device path the one `found` has under that
/// path, else the name itself.
pub fn model(name: Option<&str>, found: &[Found]) -> Option<String> {
    let name = name?;
    if !is_device(name) {
        return clean(name);
    }
    // A duplicated desktop has two monitors under one path: the first that has a name.
    found
        .iter()
        .filter(|f| f.device.eq_ignore_ascii_case(name))
        .find_map(|f| clean(&f.model))
}

/// The monitors in use now, from Windows' display configuration. Asked again each time (nothing is
/// kept, so plugging and unplugging is followed); empty when Windows does not say.
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn found() -> Vec<Found> {
    use windows::Win32::Devices::Display::{
        DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO, GetDisplayConfigBufferSizes,
        QDC_ONLY_ACTIVE_PATHS, QueryDisplayConfig,
    };
    use windows::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS};
    // A monitor plugged in between the two calls makes the lists too short: asked again.
    for _ in 0..3 {
        let (mut n_paths, mut n_modes) = (0, 0);
        // SAFETY: both counts live until the call returns.
        let sized = unsafe {
            GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut n_paths, &mut n_modes)
        };
        if sized != ERROR_SUCCESS {
            break;
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); n_paths as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); n_modes as usize];
        // SAFETY: each list holds as many entries as its count says; Windows writes no more than
        // that and sets the counts to what it wrote.
        let read = unsafe {
            QueryDisplayConfig(
                QDC_ONLY_ACTIVE_PATHS,
                &mut n_paths,
                paths.as_mut_ptr(),
                &mut n_modes,
                modes.as_mut_ptr(),
                None,
            )
        };
        if read == ERROR_INSUFFICIENT_BUFFER {
            continue;
        }
        if read != ERROR_SUCCESS {
            break;
        }
        paths.truncate(n_paths as usize);
        return paths.iter().filter_map(names).collect();
    }
    Vec::new()
}

/// The device path and the model of one active path of the display configuration.
#[cfg(windows)]
#[allow(unsafe_code)]
fn names(path: &windows::Win32::Devices::Display::DISPLAYCONFIG_PATH_INFO) -> Option<Found> {
    use windows::Win32::Devices::Display::{
        DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
        DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_SOURCE_DEVICE_NAME,
        DISPLAYCONFIG_TARGET_DEVICE_NAME, DisplayConfigGetDeviceInfo,
    };
    let text = |w: &[u16]| {
        let end = w.iter().position(|&c| c == 0).unwrap_or(w.len());
        String::from_utf16_lossy(&w[..end])
    };
    let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
        header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
            size: size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
            adapterId: path.sourceInfo.adapterId,
            id: path.sourceInfo.id,
        },
        ..Default::default()
    };
    // SAFETY: the pointer is to the whole structure (its header comes first), whose type and size
    // the header names; Windows writes inside it only, before the call returns.
    if unsafe { DisplayConfigGetDeviceInfo((&raw mut source).cast()) } != 0 {
        return None;
    }
    let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME {
        header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
            size: size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32,
            adapterId: path.targetInfo.adapterId,
            id: path.targetInfo.id,
        },
        ..Default::default()
    };
    // SAFETY: as above.
    if unsafe { DisplayConfigGetDeviceInfo((&raw mut target).cast()) } != 0 {
        return None;
    }
    Some(Found {
        device: text(&source.viewGdiDeviceName),
        model: text(&target.monitorFriendlyDeviceName),
    })
}

/// Tauri's name is all there is elsewhere.
#[cfg(not(windows))]
pub fn found() -> Vec<Found> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(device: &str, model: &str) -> Found {
        Found {
            device: device.into(),
            model: model.into(),
        }
    }

    #[test]
    fn a_model_is_found_by_the_device_path_and_never_by_the_order() {
        // Windows lists them in another order than Tauri, and 1 is not a start of 10's name.
        let found = [
            at(r"\\.\DISPLAY10", "MOCK TEN"),
            at(r"\\.\DISPLAY4", "MOCK EDGE"),
            at(r"\\.\DISPLAY1", "MOCK WIDE"),
        ];
        let of = |n: &str| model(Some(n), &found);
        assert_eq!(of(r"\\.\DISPLAY1").as_deref(), Some("MOCK WIDE"));
        assert_eq!(of(r"\\.\DISPLAY4").as_deref(), Some("MOCK EDGE"));
        assert_eq!(of(r"\\.\display10").as_deref(), Some("MOCK TEN"));
        assert_eq!(of(r"\\.\DISPLAY2"), None, "plugged in since");
        assert_eq!(model(None, &found), None);
    }

    #[test]
    fn no_model_is_none_and_never_the_device_path() {
        let path = r"\\.\DISPLAY4";
        for m in ["", "   ", "\0\0", "\u{202e}", path] {
            assert_eq!(model(Some(path), &[at(path, m)]), None, "{m:?}");
        }
        assert_eq!(model(Some(path), &[]), None);
        // A duplicated desktop: two monitors under one path, the first with a name counts.
        let two = [at(path, ""), at(path, "MOCK TV")];
        assert_eq!(model(Some(path), &two).as_deref(), Some("MOCK TV"));
    }

    #[test]
    fn where_tauri_names_the_model_it_is_used_as_it_is() {
        assert_eq!(model(Some("MOCK-EDGE"), &[]).as_deref(), Some("MOCK-EDGE"));
        assert_eq!(model(Some(""), &[]), None);
    }

    #[test]
    fn a_name_from_the_hardware_is_one_short_line_of_plain_text() {
        assert_eq!(clean("  MOCK\n EDGE\t ").as_deref(), Some("MOCK EDGE"));
        assert_eq!(
            clean("MO\u{7}CK\u{202e}\u{200b} EDGE\u{0}").as_deref(),
            Some("MOCK EDGE")
        );
        assert_eq!(clean(&"é".repeat(500)).unwrap().chars().count(), MAX);
        assert_eq!(clean("MOCK 日本").as_deref(), Some("MOCK 日本"));
    }
}
