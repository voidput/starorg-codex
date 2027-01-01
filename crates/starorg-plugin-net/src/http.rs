//! What every request of a sandboxed plugin is sent with: the agent, the answer, the failure
//! classes and the JSON body of a sign-in's exchange.
//!
//! The agent ([`agent`]) is built per request on the addresses [`crate::check_target`] gave
//! back; it never looks the name up again, never follows a redirect and never uses a proxy from
//! the environment (a proxy would connect to an address nobody checked).

use crate::secret::Secret;
use crate::target::{CheckError, Checked};
use std::fmt;
use std::net::SocketAddr;
use std::time::Duration;
use ureq::unversioned::resolver::{ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::{DefaultConnector, NextTimeout};

/// The largest answer to the exchange of a sign-in, in bytes.
pub const MAX_HTTP_ANSWER: usize = 64 * 1024;

/// The checked addresses, and nothing else, for ureq.
#[derive(Debug)]
struct Fixed(Vec<SocketAddr>);

impl Resolver for Fixed {
    fn resolve(
        &self,
        _uri: &ureq::http::Uri,
        _config: &ureq::config::Config,
        _timeout: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let mut out = self.empty();
        for a in self.0.iter().take(crate::target::MAX_ADDRS) {
            out.push(*a);
        }
        if out.is_empty() {
            return Err(ureq::Error::HostNotFound);
        }
        Ok(out)
    }
}

/// A blocking agent that connects only to `checked`, with the URL's host name for TLS and the
/// `Host` header. Never follows a redirect, uses no proxy; an HTTP error status is an answer, not
/// an error. `https_only`: a plain URL is refused.
pub(crate) fn agent(https_only: bool, checked: &Checked, limit: Duration) -> ureq::Agent {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    let tls = TlsConfig::builder()
        .provider(TlsProvider::NativeTls)
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    let config = ureq::Agent::config_builder()
        .tls_config(tls)
        .https_only(https_only)
        .timeout_global(Some(limit))
        .max_redirects(0)
        .proxy(None)
        .user_agent(concat!("starorg-codex/", env!("CARGO_PKG_VERSION")))
        .http_status_as_error(false)
        .build();
    ureq::Agent::with_parts(
        config,
        DefaultConnector::new(),
        Fixed(checked.addrs().to_vec()),
    )
}

/// The JSON body of an exchange.
pub(crate) fn exchange_json(code: &Secret, verifier: &str) -> String {
    serde_json::json!({ "code": code.expose_secret(), "verifier": verifier }).to_string()
}

/// An answer: any status but a redirect. The body is the plugin's to read (it holds
/// the token after a sign-in), so `Debug` never shows it.
#[derive(Clone, PartialEq, Eq)]
pub struct HttpAnswer {
    pub status: u16,
    /// Bytes that are not UTF-8 are replaced.
    pub body: String,
}

impl fmt::Debug for HttpAnswer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "HttpAnswer {{ status: {}, body: {} bytes }}",
            self.status,
            self.body.len()
        )
    }
}

/// Why no answer came: the `http_failed` classes of section 4.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PostFailure {
    /// Not sent: the host, the path or the method is not granted, no sign-in waits, or the
    /// verifier is not this sign-in's.
    #[error("not sent")]
    Refused,
    #[error("the host could not be reached")]
    Network,
    #[error("the host did not answer in time")]
    Timeout,
    #[error("the secure connection failed")]
    Tls,
    #[error("the answer is too big")]
    TooBig,
    #[error("the host answered with a redirect, not followed")]
    Redirect,
    #[error("too many requests a minute")]
    RateLimited,
    #[error(transparent)]
    Address(CheckError),
}

impl PostFailure {
    /// The `http_failed` class of section 4.
    pub fn code(self) -> &'static str {
        match self {
            Self::Refused => "refused",
            Self::Network => "network",
            Self::Timeout => "timeout",
            Self::Tls => "tls",
            Self::TooBig => "too_big",
            Self::Redirect => "redirect",
            Self::RateLimited => "rate_limited",
            Self::Address(e) => e.code(),
        }
    }
}

/// A ureq error as a class; nothing of the URL or a token.
pub(crate) fn failure(e: &ureq::Error) -> PostFailure {
    use ureq::Error as E;
    match e {
        E::Timeout(_) => PostFailure::Timeout,
        E::Tls(_) | E::NativeTls(_) | E::TlsRequired => PostFailure::Tls,
        E::BodyExceedsLimit(_) => PostFailure::TooBig,
        E::TooManyRedirects | E::RedirectFailed => PostFailure::Redirect,
        _ => PostFailure::Network,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, mpsc};

    pub(crate) const VERIFIER: &str = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
    pub(crate) const CHALLENGE: &str = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";

    /// One HTTP exchange with a canned answer (`head`: status line plus any headers); hands
    /// back the raw request.
    pub(crate) fn mock_once(head: &str, body: &str) -> (u16, mpsc::Receiver<String>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let (tx, rx) = mpsc::channel();
        let answer = format!(
            "HTTP/1.1 {head}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        std::thread::spawn(move || {
            let Ok((mut s, _)) = l.accept() else { return };
            s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut buf = Vec::new();
            let mut chunk = [0u8; 4096];
            loop {
                let n = s.read(&mut chunk).unwrap_or(0);
                buf.extend_from_slice(&chunk[..n]);
                let text = String::from_utf8_lossy(&buf).to_string();
                if let Some((head, rest)) = text.split_once("\r\n\r\n") {
                    let len = head
                        .lines()
                        .find_map(|l| {
                            l.to_ascii_lowercase()
                                .strip_prefix("content-length:")
                                .map(|v| v.trim().parse::<usize>().unwrap_or(0))
                        })
                        .unwrap_or(0);
                    if rest.len() >= len {
                        break;
                    }
                }
                if n == 0 {
                    break;
                }
            }
            let _ = s.write_all(answer.as_bytes());
            let _ = tx.send(String::from_utf8_lossy(&buf).to_string());
        });
        (port, rx)
    }

    /// A listener that records whether anything connected (it must not).
    pub(crate) fn tripwire() -> (u16, Arc<AtomicBool>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let hit = Arc::new(AtomicBool::new(false));
        let h = hit.clone();
        std::thread::spawn(move || {
            if l.accept().is_ok() {
                h.store(true, Ordering::SeqCst);
            }
        });
        (port, hit)
    }

    pub(crate) fn untouched(hit: &AtomicBool) -> bool {
        std::thread::sleep(Duration::from_millis(100));
        !hit.load(Ordering::SeqCst)
    }
}
