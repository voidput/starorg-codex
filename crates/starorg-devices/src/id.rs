//! Device identity (spec section 2): what a device says about itself, never where the OS put
//! it.

use std::fmt;
use std::str::FromStr;

/// Longest serial kept, in characters. A longer one, or one with a control character, is
/// treated as no serial.
pub const MAX_SERIAL: usize = 64;

/// A device, by vendor, product, the usage page of the interface the driver talks to (the
/// control interface, not the joystick), and the serial when the device reports one.
///
/// Text form, the key in the profile: `ffff:0001:ff00` or `ffff:0001:ff00/SN-0001`. A `hidraw`
/// number, a Windows device path or a port is never part of it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DeviceId {
    pub vendor: u16,
    pub product: u16,
    pub usage_page: u16,
    pub serial: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("not a device id: {0}")]
pub struct BadDeviceId(pub String);

impl DeviceId {
    /// A serial as the OS reported it: empty, too long, padded or with a control character
    /// reads as none.
    pub fn serial_from_os(raw: Option<&str>) -> Option<String> {
        let s = raw?;
        let ok = !s.is_empty()
            && s.chars().count() <= MAX_SERIAL
            && s.trim() == s
            && !s.chars().any(char::is_control);
        ok.then(|| s.to_string())
    }

    /// The same device without its serial: what layout files, the audit list and the
    /// diagnostics report show.
    pub fn model(&self) -> DeviceId {
        DeviceId {
            serial: None,
            ..self.clone()
        }
    }
}

impl fmt::Display for DeviceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:04x}:{:04x}:{:04x}",
            self.vendor, self.product, self.usage_page
        )?;
        if let Some(s) = &self.serial {
            write!(f, "/{s}")?;
        }
        Ok(())
    }
}

fn hex4(s: &str) -> Option<u16> {
    let ok = s.len() == 4
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    if ok {
        u16::from_str_radix(s, 16).ok()
    } else {
        None
    }
}

impl FromStr for DeviceId {
    type Err = BadDeviceId;

    /// Strict: four lower-case hex digits each, and a serial as [`Self::serial_from_os`]
    /// keeps it.
    fn from_str(text: &str) -> Result<DeviceId, BadDeviceId> {
        let bad = || BadDeviceId(text.chars().take(80).collect());
        let (head, serial) = match text.split_once('/') {
            Some((h, s)) => (h, Some(s)),
            None => (text, None),
        };
        let mut parts = head.split(':');
        let (Some(v), Some(p), Some(u), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(bad());
        };
        let (Some(vendor), Some(product), Some(usage_page)) = (hex4(v), hex4(p), hex4(u)) else {
            return Err(bad());
        };
        let serial = match serial {
            None => None,
            Some(s) => Some(DeviceId::serial_from_os(Some(s)).ok_or_else(bad)?),
        };
        Ok(DeviceId {
            vendor,
            product,
            usage_page,
            serial,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_round_trips() {
        for t in [
            "ffff:0001:ff00",
            "ffff:0001:ff00/SN-0001",
            "0000:0000:0000",
            "ffff:0002:ff00/a/b c",
        ] {
            let id: DeviceId = t.parse().unwrap();
            assert_eq!(id.to_string(), t);
        }
        let id: DeviceId = "ffff:0001:ff00/SN-0001".parse().unwrap();
        assert_eq!(id.vendor, 0xffff);
        assert_eq!(id.product, 1);
        assert_eq!(id.usage_page, 0xff00);
        assert_eq!(id.serial.as_deref(), Some("SN-0001"));
        assert_eq!(id.model().to_string(), "ffff:0001:ff00");
    }

    #[test]
    fn odd_text_is_refused() {
        for t in [
            "",
            "ffff:0001",
            "ffff:0001:ff00:0000",
            "FFFF:0001:ff00",
            "fff:0001:ff00",
            "ffff:0001:ff0g",
            "+fff:0001:ff00",
            "ffff:0001:ff00/",
            "ffff:0001:ff00/ SN",
            "ffff:0001:ff00/SN\n",
        ] {
            assert!(t.parse::<DeviceId>().is_err(), "{t:?}");
        }
        let long = format!("ffff:0001:ff00/{}", "x".repeat(MAX_SERIAL + 1));
        assert!(long.parse::<DeviceId>().is_err());
    }

    #[test]
    fn os_serials_that_cannot_be_keys_read_as_none() {
        assert_eq!(DeviceId::serial_from_os(None), None);
        assert_eq!(DeviceId::serial_from_os(Some("")), None);
        assert_eq!(DeviceId::serial_from_os(Some(" x")), None);
        assert_eq!(DeviceId::serial_from_os(Some("a\u{0}")), None);
        assert_eq!(
            DeviceId::serial_from_os(Some("SN-0001")).as_deref(),
            Some("SN-0001")
        );
    }
}
