//! Plugin ids and versions. Both are parsed by hand: no third-party dependency.

use std::fmt;

/// A plugin id: reverse-DNS, three or more labels of `a-z`, `0-9` and `-`, at most 64
/// characters (`com.example.lights`). A label is never empty and never starts or ends with `-`.
///
/// An id is never reused for another plugin; grants and bindings refer to it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PluginId(String);

/// The longest id, in characters.
pub const MAX_ID_LEN: usize = 64;

impl PluginId {
    pub fn parse(text: &str) -> Result<PluginId, String> {
        if text.is_empty() {
            return Err("a plugin id cannot be empty".into());
        }
        if text.len() > MAX_ID_LEN {
            return Err(format!("{text:?} is longer than {MAX_ID_LEN} characters"));
        }
        let labels: Vec<&str> = text.split('.').collect();
        if labels.len() < 3 {
            return Err(format!(
                "{text:?} is not reverse-DNS with three or more labels (com.example.name)"
            ));
        }
        for label in labels {
            let chars_ok = !label.is_empty()
                && label
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
            if !chars_ok || label.starts_with('-') || label.ends_with('-') {
                return Err(format!(
                    "{text:?} has the label {label:?}: labels are a-z, 0-9 and '-', not empty, \
                     and do not start or end with '-'"
                ));
            }
            // The id names files (plugin storage): a Windows device name as a label would
            // name a device there, not a file.
            if is_windows_device(label) {
                return Err(format!(
                    "{text:?} has the label {label:?}, a Windows device name"
                ));
            }
        }
        Ok(PluginId(text.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for PluginId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl AsRef<str> for PluginId {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// `con`, `prn`, `aux`, `nul`, `com0` to `com9`, `lpt0` to `lpt9`.
fn is_windows_device(label: &str) -> bool {
    matches!(label, "con" | "prn" | "aux" | "nul")
        || ((label.starts_with("com") || label.starts_with("lpt"))
            && label.len() == 4
            && label.as_bytes()[3].is_ascii_digit())
}

/// `MAJOR.MINOR.PATCH`: three decimal numbers, no leading zeros, no suffix.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

impl Version {
    pub const fn new(major: u64, minor: u64, patch: u64) -> Version {
        Version {
            major,
            minor,
            patch,
        }
    }

    pub fn parse(text: &str) -> Result<Version, String> {
        let bad = || format!("{text:?} is not MAJOR.MINOR.PATCH (three numbers, as in 1.4.0)");
        let parts: Vec<&str> = text.split('.').collect();
        if parts.len() != 3 {
            return Err(bad());
        }
        let mut nums = [0u64; 3];
        for (slot, part) in nums.iter_mut().zip(parts) {
            let digits_ok = !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
            if !digits_ok || (part.len() > 1 && part.starts_with('0')) {
                return Err(bad());
            }
            *slot = part.parse().map_err(|_| bad())?;
        }
        Ok(Version::new(nums[0], nums[1], nums[2]))
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids() {
        for good in [
            "com.example.lights",
            "tools.starorg.telemetry",
            "org.example-1.a-b.c0",
        ] {
            assert_eq!(PluginId::parse(good).unwrap().as_str(), good);
        }
        let long = format!("com.example.{}", "a".repeat(60));
        for bad in [
            "",
            "lights",
            "com.lights",
            "com..lights",
            "Com.example.lights",
            "com.example.lights_2",
            "com.-example.lights",
            "com.example-.lights",
            "com.example.lights.",
            "com.example.l ghts",
            long.as_str(),
        ] {
            assert!(PluginId::parse(bad).is_err(), "{bad:?}");
        }
        let max = format!("com.example.{}", "a".repeat(MAX_ID_LEN - 12));
        assert_eq!(max.len(), MAX_ID_LEN);
        assert!(PluginId::parse(&max).is_ok());
    }

    /// Review finding: a Windows device name as a label named a device, not a storage file.
    #[test]
    fn windows_device_names_are_not_labels() {
        for bad in [
            "con.example.x",
            "com.nul.x",
            "com.example.aux",
            "com.example.com1",
            "com.lpt9.x",
            "com.example.prn",
            "com.example.com0",
        ] {
            assert!(PluginId::parse(bad).is_err(), "{bad}");
        }
        for ok in [
            "com.example.console",
            "com.example.com10",
            "com.example.nulls",
        ] {
            assert!(PluginId::parse(ok).is_ok(), "{ok}");
        }
    }

    #[test]
    fn versions() {
        assert_eq!(Version::parse("2.0.0").unwrap(), Version::new(2, 0, 0));
        assert_eq!(Version::parse("10.20.30").unwrap().to_string(), "10.20.30");
        assert!(Version::parse("1.2.10").unwrap() > Version::parse("1.2.9").unwrap());
        for bad in [
            "",
            "1",
            "1.2",
            "1.2.3.4",
            "01.2.3",
            "1.2.3-beta",
            "v1.2.3",
            "1..3",
            "1.2.x",
            " 1.2.3",
        ] {
            assert!(Version::parse(bad).is_err(), "{bad:?}");
        }
    }
}
