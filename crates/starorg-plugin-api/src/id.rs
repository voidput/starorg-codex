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
            "com.voidput.telemetry",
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
