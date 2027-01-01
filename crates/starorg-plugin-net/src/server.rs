//! The address of the one server a private plugin talks to when the user enters it (plugin
//! sandbox spec 22.15.13). The app keeps the host name and nothing else of what was typed.
//!
//! What only says more than the host is left out: `https://`, port 443, a path, a query. What
//! would send the data to another place than the one that is kept is refused: another scheme or
//! port, a name or password before an `@`. The name has the grammar of a manifest's `net` host,
//! at least two parts, and no ending that exists only inside a home or an office. Where it leads
//! is checked at every request ([`crate::check_target`]).

use std::fmt;

/// The longest text that is looked at, in bytes.
pub const MAX_TYPED: usize = 2048;

/// Endings that no public name server knows.
const LOCAL: &[&str] = &[
    "arpa",
    "corp",
    "example",
    "home",
    "internal",
    "intranet",
    "invalid",
    "lan",
    "local",
    "localdomain",
    "localhost",
    "onion",
    "private",
    "test",
];

/// A public host name the user entered. No `Display` and no `Serialize`; `Debug` shows nothing
/// of it.
#[derive(Clone, PartialEq, Eq)]
pub struct ServerAddress(String);

impl fmt::Debug for ServerAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ServerAddress(<redacted>)")
    }
}

/// Why a typed address is not taken. The text is for the user and repeats nothing of what was
/// typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum AddressError {
    #[error("Enter the address of the server, such as https://api.example.org.")]
    Empty,
    #[error("The address must start with https://.")]
    NotHttps,
    #[error("Leave out the name or password in front of the @.")]
    UserInfo,
    #[error("Only the usual port for HTTPS (443) works. Leave the port out.")]
    Port,
    #[error("Enter a name such as api.example.org, not an IP address.")]
    IpAddress,
    #[error("This name only works inside a local network. Enter one that works on the internet.")]
    Local,
    #[error("This is not a server address. Enter one such as https://api.example.org.")]
    NotAName,
}

impl ServerAddress {
    /// From what the user typed or pasted.
    pub fn parse(typed: &str) -> Result<Self, AddressError> {
        let text = typed.trim();
        if text.is_empty() {
            return Err(AddressError::Empty);
        }
        // A browser takes '\' for '/', others do not.
        let plain = |b: u8| b.is_ascii_graphic() && b != b'\\';
        if text.len() > MAX_TYPED || !text.bytes().all(plain) {
            return Err(AddressError::NotAName);
        }
        let ends = |t: &str| t.find(['/', '?', '#']).unwrap_or(t.len());
        let rest = match text[..ends(text)].strip_suffix(':') {
            Some(scheme) if text[scheme.len()..].starts_with("://") => {
                if !scheme.eq_ignore_ascii_case("https") {
                    return Err(AddressError::NotHttps);
                }
                &text[scheme.len() + "://".len()..]
            }
            _ => text,
        };
        let place = &rest[..ends(rest)];
        if place.contains('@') {
            return Err(AddressError::UserInfo);
        }
        if place.starts_with('[') || place.matches(':').count() > 1 {
            return Err(AddressError::IpAddress);
        }
        let host = match place.split_once(':') {
            None => place,
            Some((host, "443")) => host,
            Some(_) => return Err(AddressError::Port),
        };
        Self::from_host(&host.to_ascii_lowercase())
    }

    /// From a host name that was kept: only one [`Self::parse`] gives.
    pub fn from_host(host: &str) -> Result<Self, AddressError> {
        if host.parse::<std::net::IpAddr>().is_ok() {
            return Err(AddressError::IpAddress);
        }
        let label_ok = |l: &str| {
            (1..=63).contains(&l.len())
                && !l.starts_with('-')
                && !l.ends_with('-')
                && l.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        };
        if host.len() > 253 || !host.split('.').all(label_ok) {
            return Err(AddressError::NotAName);
        }
        let last = host.rsplit('.').next().unwrap_or_default();
        // `127.1` and `0x7f.1` are addresses to some.
        if last.starts_with(|c: char| c.is_ascii_digit()) {
            return Err(AddressError::IpAddress);
        }
        if last == host || LOCAL.contains(&last) {
            return Err(AddressError::Local);
        }
        Ok(Self(host.into()))
    }

    /// The host name. For the request itself, the user's own page and the file it is kept in.
    pub fn expose_host(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_host_is_kept() {
        for typed in [
            "api.example.org",
            "  https://api.example.org\n",
            "HTTPS://API.Example.ORG/",
            "https://api.example.org:443/a/b?c=d#e",
            "api.example.org/a?next=http://other.example.net:81/",
            "api.example.org?a@b:c",
            "https://api.example.org#x",
        ] {
            let a = ServerAddress::parse(typed).unwrap();
            assert_eq!(a.expose_host(), "api.example.org", "{typed}");
            assert_eq!(ServerAddress::from_host(a.expose_host()), Ok(a));
        }
    }

    #[test]
    fn anything_else_is_refused() {
        use AddressError::*;
        let long = format!("{}.org", "a".repeat(64));
        let longer = format!("{}example.org", "a.".repeat(125));
        let too_much = format!("https://api.example.org/{}", "a".repeat(MAX_TYPED));
        for (typed, why) in [
            ("", Empty),
            (" \t", Empty),
            ("http://api.example.org", NotHttps),
            ("ws://api.example.org", NotHttps),
            ("://api.example.org", NotHttps),
            ("https://me@api.example.org", UserInfo),
            ("https://api.example.org:pw@other.example.net/", UserInfo),
            ("https://api.example.org:8443", Port),
            ("api.example.org:80/a", Port),
            ("https://api.example.org:", Port),
            ("https://api.example.org:0443", Port),
            ("mailto:api.example.org", Port),
            ("192.0.2.7", IpAddress),
            ("https://127.0.0.1/", IpAddress),
            ("https://[2001:db8::1]/", IpAddress),
            ("2001:db8::1", IpAddress),
            ("127.1", IpAddress),
            ("0x7f.1", IpAddress),
            ("2130706433", IpAddress),
            ("localhost", Local),
            ("https://api.localhost", Local),
            ("server", Local),
            ("nas.local", Local),
            ("router.home.arpa", Local),
            ("user-server.invalid", Local),
            ("https://", NotAName),
            ("https:///a", NotAName),
            ("https:api.example.org/", Port),
            ("api.example.org.", NotAName),
            ("api..example.org", NotAName),
            ("-a.example.org", NotAName),
            ("*.example.org", NotAName),
            ("a_b.example.org", NotAName),
            ("api.example.org\\@other.example.net", NotAName),
            ("api.exa mple.org", NotAName),
            ("api.exa\nmple.org", NotAName),
            ("b\u{fc}cher.example.org", NotAName),
            ("%61pi.example.org", NotAName),
            (&long, NotAName),
            (&longer, NotAName),
            (&too_much, NotAName),
        ] {
            assert_eq!(ServerAddress::parse(typed), Err(why), "{typed:?}");
        }
        // A kept one is not read as a link.
        for kept in ["API.example.org", "https://api.example.org", "a.org/b", ""] {
            assert!(ServerAddress::from_host(kept).is_err(), "{kept:?}");
        }
    }

    #[test]
    fn debug_shows_nothing_of_it() {
        let a = ServerAddress::parse("api.example.org").unwrap();
        assert_eq!(format!("{:?}", Some(a)), "Some(ServerAddress(<redacted>))");
    }
}
