//! The relay's address: an origin (scheme, host, optional port), nothing else.
//!
//! From it the app derives `wss://<host>[:port]/ws` for the socket and
//! `https://<host>[:port]/auth/...` for sign-in. Plain `ws://` / `http://` only for the
//! loopback names `localhost`, `127.0.0.1` and `[::1]`: the relay's tokens are bearer
//! credentials.

use serde::Serialize;
use std::net::{Ipv4Addr, Ipv6Addr};
use url::{Host, Url};

/// Why an address was refused. Messages are for the Settings field.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AddressError {
    #[error("enter the relay address")]
    Empty,
    #[error("this is not a web address")]
    Invalid,
    #[error("the address must start with wss:// or https://")]
    Scheme,
    #[error("an unencrypted address (ws:// or http://) is only allowed for this computer")]
    Insecure,
    #[error("the address must not contain a user name or password")]
    Userinfo,
    #[error("enter the relay's address only, without a path (for example wss://relay.example.org)")]
    Path,
    #[error("the address must not contain a query (?...)")]
    Query,
    #[error("the address must not contain a fragment (#...)")]
    Fragment,
    #[error("the address has no host")]
    NoHost,
}

/// A validated relay origin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RelayAddress {
    origin: String,
    host: String,
    ws_url: String,
    auth_base: String,
    secure: bool,
    loopback: bool,
}

/// Longest address accepted.
const MAX_ADDRESS: usize = 512;

impl RelayAddress {
    /// An address typed in Settings: `wss://` or `https://` origin; `ws://` or `http://` only
    /// for loopback.
    pub fn parse_setting(input: &str) -> Result<Self, AddressError> {
        Self::parse(input, &["wss", "https"], &["ws", "http"])
    }

    /// The `relay` parameter of a join link: an `https://` origin (`http://` for loopback).
    pub fn parse_link_origin(input: &str) -> Result<Self, AddressError> {
        Self::parse(input, &["https"], &["http"])
    }

    fn parse(input: &str, secure: &[&str], plain: &[&str]) -> Result<Self, AddressError> {
        let s = input.trim();
        if s.is_empty() {
            return Err(AddressError::Empty);
        }
        if s.len() > MAX_ADDRESS {
            return Err(AddressError::Invalid);
        }
        let url = Url::parse(s).map_err(|_| AddressError::Invalid)?;
        let scheme = url.scheme();
        let is_secure = secure.contains(&scheme);
        if !is_secure && !plain.contains(&scheme) {
            return Err(AddressError::Scheme);
        }
        if !url.username().is_empty() || url.password().is_some() {
            return Err(AddressError::Userinfo);
        }
        if !matches!(url.path(), "" | "/") {
            return Err(AddressError::Path);
        }
        if url.query().is_some() {
            return Err(AddressError::Query);
        }
        if url.fragment().is_some() {
            return Err(AddressError::Fragment);
        }
        let loopback = match url.host() {
            None => return Err(AddressError::NoHost),
            Some(Host::Domain("")) => return Err(AddressError::NoHost),
            Some(Host::Domain(d)) => d.eq_ignore_ascii_case("localhost"),
            Some(Host::Ipv4(ip)) => ip == Ipv4Addr::LOCALHOST,
            Some(Host::Ipv6(ip)) => ip == Ipv6Addr::LOCALHOST,
        };
        if !is_secure && !loopback {
            return Err(AddressError::Insecure);
        }
        // `host_str` keeps the brackets of an IPv6 literal; the URL drops a default port.
        let host = url
            .host_str()
            .ok_or(AddressError::NoHost)?
            .to_ascii_lowercase();
        let authority = match url.port() {
            Some(p) => format!("{host}:{p}"),
            None => host.clone(),
        };
        let (http, ws) = if is_secure {
            ("https", "wss")
        } else {
            ("http", "ws")
        };
        Ok(Self {
            origin: format!("{http}://{authority}"),
            ws_url: format!("{ws}://{authority}/ws"),
            auth_base: format!("{http}://{authority}"),
            host,
            secure: is_secure,
            loopback,
        })
    }

    /// `https://host[:port]` (`http://` for loopback): what Settings stores and shows.
    pub fn origin(&self) -> &str {
        &self.origin
    }

    /// The host name to show in the confirm dialog.
    pub fn host(&self) -> &str {
        &self.host
    }

    /// `wss://host[:port]/ws`.
    pub fn ws_url(&self) -> &str {
        &self.ws_url
    }

    /// `https://host[:port]`, the base of `/auth/...`.
    pub fn auth_base(&self) -> &str {
        &self.auth_base
    }

    pub fn is_secure(&self) -> bool {
        self.secure
    }

    pub fn is_loopback(&self) -> bool {
        self.loopback
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_accept_secure_origins() {
        let a = RelayAddress::parse_setting(" wss://Relay.Example.org ").unwrap();
        assert_eq!(a.origin(), "https://relay.example.org");
        assert_eq!(a.ws_url(), "wss://relay.example.org/ws");
        assert_eq!(a.auth_base(), "https://relay.example.org");
        assert_eq!(a.host(), "relay.example.org");
        assert!(a.is_secure() && !a.is_loopback());

        let a = RelayAddress::parse_setting("https://relay.example.org:8443/").unwrap();
        assert_eq!(a.ws_url(), "wss://relay.example.org:8443/ws");
        assert_eq!(a.auth_base(), "https://relay.example.org:8443");

        let a = RelayAddress::parse_setting("wss://relay.example.org:443").unwrap();
        assert_eq!(a.ws_url(), "wss://relay.example.org/ws");

        for (input, ws) in [
            ("ws://localhost:8080", "ws://localhost:8080/ws"),
            ("ws://127.0.0.1:8080", "ws://127.0.0.1:8080/ws"),
            ("http://[::1]:8080", "ws://[::1]:8080/ws"),
            ("wss://[::1]", "wss://[::1]/ws"),
        ] {
            let a = RelayAddress::parse_setting(input).unwrap();
            assert_eq!(a.ws_url(), ws, "{input}");
            assert!(a.is_loopback(), "{input}");
        }
    }

    #[test]
    fn settings_refuse() {
        use AddressError::*;
        for (input, err) in [
            ("", Empty),
            ("   ", Empty),
            ("relay.example.org", Invalid),
            ("ws://relay.example.org", Insecure),
            ("http://relay.example.org", Insecure),
            ("ws://127.0.0.2", Insecure),
            ("ws://localhost.example.org", Insecure),
            ("ftp://relay.example.org", Scheme),
            ("starorg-codex://relay", Scheme),
            ("wss://user@relay.example.org", Userinfo),
            ("wss://user:pw@relay.example.org", Userinfo),
            ("wss://relay.example.org/ws", Path),
            ("wss://relay.example.org//", Path),
            ("wss://relay.example.org/?", Query),
            ("wss://relay.example.org?room=a", Query),
            ("wss://relay.example.org#room=a", Fragment),
            ("wss://relay.example.org/#", Fragment),
        ] {
            assert_eq!(RelayAddress::parse_setting(input), Err(err), "{input}");
        }
    }

    #[test]
    fn link_origin_is_https_only() {
        assert!(RelayAddress::parse_link_origin("https://relay.example.org").is_ok());
        assert!(RelayAddress::parse_link_origin("http://localhost:8080").is_ok());
        assert_eq!(
            RelayAddress::parse_link_origin("wss://relay.example.org"),
            Err(AddressError::Scheme)
        );
        assert_eq!(
            RelayAddress::parse_link_origin("http://relay.example.org"),
            Err(AddressError::Insecure)
        );
    }
}
