//! Values that must never show up in a log, a `Debug` dump, an error string or a URL.
//!
//! None of these types implements `Display` or `Serialize`; `Debug` prints a fixed
//! placeholder. Reading the value takes an explicit `expose_secret()` call, which the app
//! uses only to store it in the OS keyring and this crate only to build `hello` and the
//! `Authorization` header.

use crate::addr::RelayAddress;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::Deserialize;
use std::fmt;

const REDACTED: &str = "<redacted>";

/// A secret string: a room password, the PKCE verifier.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn expose_secret(&self) -> &str {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Secret({REDACTED})")
    }
}

/// A room invite code: exactly 32 hex characters, stored lower case. It lets an account into
/// the room without the password, so it is kept like one.
#[derive(Clone, PartialEq, Eq)]
pub struct InviteCode(String);

impl InviteCode {
    /// `None` unless the input is exactly 32 hex characters.
    pub fn parse(input: &str) -> Option<Self> {
        (input.len() == 32 && input.bytes().all(|b| b.is_ascii_hexdigit()))
            .then(|| Self(input.to_ascii_lowercase()))
    }

    pub fn expose_secret(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for InviteCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "InviteCode({REDACTED})")
    }
}

/// Why a pasted client token was refused. Carries no part of the input.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TokenError {
    #[error("the token is empty")]
    Empty,
    #[error("this is not a relay client token")]
    Malformed,
    #[error(
        "this is a browser session token, not a client token; use \"Copy token for an app\" in the relay's page"
    )]
    NotClient,
}

/// The relay's client token (a JWT, HS256), a bearer credential, with the origin of the relay
/// it belongs to.
///
/// A token goes only to the relay that issued it: `starorg_relay::Publisher` and
/// `starorg_relay::signin::refresh` refuse a token whose origin is not the configured relay's, and
/// an unbound token (just pasted, see [`ClientToken::for_relay`]) goes nowhere. So a join link
/// that points the app at another relay never receives the stored token.
#[derive(Clone, PartialEq, Eq)]
pub struct ClientToken {
    value: String,
    /// [`RelayAddress::origin`] of the issuing relay; `None` until bound.
    origin: Option<String>,
}

/// The token's claims as the relay writes them. Read without checking the signature (only
/// the relay can): for display and for refreshing ahead of `exp`, never for a decision about
/// access.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct TokenClaims {
    /// Discord user id.
    #[serde(default)]
    pub sub: String,
    #[serde(default)]
    pub name: String,
    /// Expiry, Unix seconds.
    #[serde(default)]
    pub exp: u64,
    /// Login time, Unix seconds (refresh works until `auth` + the relay's login max age).
    #[serde(default)]
    pub auth: u64,
    /// `client` or `session`.
    #[serde(default)]
    pub typ: String,
}

/// Longest token accepted (the relay's are a few hundred bytes).
const MAX_TOKEN: usize = 4096;

impl ClientToken {
    /// A token as pasted by the user (the fallback to the browser sign-in): surrounding
    /// whitespace is dropped; it must have the JWT shape and, if its claims say what it is,
    /// be a client token.
    pub fn parse(input: &str) -> Result<Self, TokenError> {
        let s = input.trim();
        let s = s.strip_prefix("Bearer ").map_or(s, str::trim);
        if s.is_empty() {
            return Err(TokenError::Empty);
        }
        let parts: Vec<&str> = s.split('.').collect();
        let shape = s.len() <= MAX_TOKEN
            && parts.len() == 3
            && parts.iter().all(|p| {
                !p.is_empty()
                    && p.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            });
        if !shape {
            return Err(TokenError::Malformed);
        }
        let token = Self {
            value: s.to_string(),
            origin: None,
        };
        match token.claims() {
            None => Err(TokenError::Malformed),
            Some(c) if c.typ == "session" => Err(TokenError::NotClient),
            Some(_) => Ok(token),
        }
    }

    /// A token `relay` just issued (`/auth/exchange`, `/auth/refresh`); not re-checked.
    #[doc(hidden)]
    pub fn issued(value: String, relay: &RelayAddress) -> Self {
        Self {
            value,
            origin: Some(relay.origin().to_string()),
        }
    }

    /// Bind a pasted (or reloaded) token to the relay it was pasted for or stored with. The
    /// app keeps the origin next to the token and binds again on load.
    pub fn for_relay(mut self, relay: &RelayAddress) -> Self {
        self.origin = Some(relay.origin().to_string());
        self
    }

    /// The origin of the relay this token belongs to; `None` while unbound.
    pub fn origin(&self) -> Option<&str> {
        self.origin.as_deref()
    }

    /// Whether this token may be sent to `relay`: bound, and to the same origin.
    pub fn is_for(&self, relay: &RelayAddress) -> bool {
        self.origin.as_deref() == Some(relay.origin())
    }

    pub fn expose_secret(&self) -> &str {
        &self.value
    }

    /// The claims, read without checking the signature. `None` when the payload is not
    /// base64url JSON.
    pub fn claims(&self) -> Option<TokenClaims> {
        let payload = self.value.split('.').nth(1)?;
        let raw = URL_SAFE_NO_PAD.decode(payload).ok()?;
        serde_json::from_slice(&raw).ok()
    }
}

impl fmt::Debug for ClientToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ClientToken({REDACTED})")
    }
}

/// Test helpers, also for starorg-relay's tests (feature `test-support`).
#[cfg(any(test, feature = "test-support"))]
#[doc(hidden)]
pub mod tests {
    use super::*;

    /// A synthetic token with the relay's claim names (signature is junk).
    pub fn fake_token(typ: &str, exp: u64) -> String {
        let claims = format!(
            r#"{{"sub":"100000000000000001","name":"Test Pilot","iat":1,"exp":{exp},"auth":1,"typ":"{typ}","w":true}}"#
        );
        format!(
            "{}.{}.c2lnbmF0dXJlLW5vdC1jaGVja2Vk",
            URL_SAFE_NO_PAD.encode(br#"{"alg":"HS256","typ":"JWT"}"#),
            URL_SAFE_NO_PAD.encode(claims.as_bytes())
        )
    }

    #[test]
    fn pasted_token_is_checked_and_claims_read() {
        let raw = fake_token("client", 2_000_000_000);
        let t = ClientToken::parse(&format!("  {raw}\n")).unwrap();
        assert_eq!(t.expose_secret(), raw);
        let c = t.claims().unwrap();
        assert_eq!(c.exp, 2_000_000_000);
        assert_eq!(c.name, "Test Pilot");
        assert_eq!(c.typ, "client");
        assert!(ClientToken::parse(&format!("Bearer {raw}")).is_ok());

        assert_eq!(ClientToken::parse("  "), Err(TokenError::Empty));
        assert_eq!(ClientToken::parse("abc"), Err(TokenError::Malformed));
        assert_eq!(ClientToken::parse("a.b"), Err(TokenError::Malformed));
        assert_eq!(ClientToken::parse("a..c"), Err(TokenError::Malformed));
        assert_eq!(ClientToken::parse("a.b c.d"), Err(TokenError::Malformed));
        assert_eq!(
            ClientToken::parse("aaaa.bbbb.cccc"),
            Err(TokenError::Malformed)
        );
        assert_eq!(
            ClientToken::parse(&fake_token("session", 1)),
            Err(TokenError::NotClient)
        );
    }

    #[test]
    fn secrets_never_print() {
        let raw = fake_token("client", 2_000_000_000);
        let t = ClientToken::parse(&raw).unwrap();
        let s = Secret::new("hunter2-room-password");
        let i = InviteCode::parse("0123456789ABCDEF0123456789abcdef").unwrap();
        assert_eq!(i.expose_secret(), "0123456789abcdef0123456789abcdef");
        for text in [
            format!("{t:?}"),
            format!("{s:?}"),
            format!("{i:?}"),
            format!("{t:#?}"),
        ] {
            assert!(text.contains(REDACTED), "{text}");
            assert!(!text.contains(&raw[..20]), "{text}");
            assert!(!text.contains("hunter2"), "{text}");
            assert!(!text.contains("0123456789"), "{text}");
        }
        for e in [
            TokenError::Empty,
            TokenError::Malformed,
            TokenError::NotClient,
        ] {
            assert!(!e.to_string().contains(&raw[..20]));
        }
    }

    #[test]
    fn token_is_bound_to_one_relay() {
        let a = RelayAddress::parse_setting("wss://a.example.org").unwrap();
        let b = RelayAddress::parse_setting("wss://b.example.org").unwrap();
        let t = ClientToken::parse(&fake_token("client", 2_000_000_000)).unwrap();
        assert_eq!(t.origin(), None);
        assert!(!t.is_for(&a) && !t.is_for(&b));
        let t = t.for_relay(&a);
        assert_eq!(t.origin(), Some("https://a.example.org"));
        assert!(t.is_for(&a) && !t.is_for(&b));
        // Same origin through another spelling of the address.
        assert!(t.is_for(&RelayAddress::parse_setting("https://A.example.org:443/").unwrap()));
        assert!(!t.is_for(&RelayAddress::parse_setting("wss://a.example.org:8443").unwrap()));
        let i = ClientToken::issued(t.expose_secret().to_string(), &b);
        assert!(i.is_for(&b) && !i.is_for(&a));
        assert!(!format!("{i:?}").contains(&t.expose_secret()[..20]));
    }

    #[test]
    fn invite_code_shape() {
        assert!(InviteCode::parse("0123456789abcdef0123456789abcdef").is_some());
        assert!(InviteCode::parse("0123456789abcdef0123456789abcde").is_none());
        assert!(InviteCode::parse("0123456789abcdef0123456789abcdef0").is_none());
        assert!(InviteCode::parse("0123456789abcdef0123456789abcdeg").is_none());
        assert!(InviteCode::parse("").is_none());
    }
}
