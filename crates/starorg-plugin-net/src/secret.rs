//! A value that must never show up in a log, a `Debug` dump, an error string or a URL.

use std::fmt;

/// The code of a sign-in, or what its exchange answered. No `Display` and no `Serialize`;
/// `Debug` prints a fixed placeholder. Reading it takes an explicit `expose_secret()` call.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn expose_secret(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(<redacted>)")
    }
}

#[cfg(test)]
mod tests {
    use super::Secret;

    #[test]
    fn debug_shows_nothing_of_it() {
        let s = Secret::new("made-up");
        assert_eq!(format!("{s:?}"), "Secret(<redacted>)");
        assert_eq!(s.expose_secret(), "made-up");
    }
}
