//! A JSON GET for a fixed list of hosts (the wikis of `mcp --online`): HTTPS only, OS TLS, a
//! timeout, a size cap and a user agent that names the app and its repository. Any other
//! host is refused before a request is made.

use std::io::Read;
use std::time::Duration;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

/// Largest answer read.
const MAX_BYTES: u64 = 8 * 1024 * 1024;

pub struct JsonGet {
    agent: ureq::Agent,
    hosts: Vec<String>,
}

impl JsonGet {
    /// Only URLs starting with one of `hosts` (`https://starcitizen.tools/`) are asked.
    pub fn new(hosts: &[&str]) -> Self {
        let tls = TlsConfig::builder()
            .provider(TlsProvider::NativeTls)
            .root_certs(RootCerts::PlatformVerifier)
            .build();
        let agent = ureq::Agent::config_builder()
            .tls_config(tls)
            .https_only(true)
            .timeout_global(Some(Duration::from_secs(30)))
            .timeout_connect(Some(Duration::from_secs(10)))
            .user_agent(concat!(
                "StarOrg-Codex/",
                env!("CARGO_PKG_VERSION"),
                " (+https://github.com/voidput/starorg-codex)"
            ))
            .http_status_as_error(false)
            // A redirect could lead to a host not listed: none is followed.
            .max_redirects(0)
            .build()
            .into();
        Self {
            agent,
            hosts: hosts.iter().map(|h| h.to_string()).collect(),
        }
    }

    /// `GET url` as JSON. An HTTP error, a non-JSON answer or a host not listed is an error
    /// that names the URL, never anything else.
    pub fn get(&self, url: &str) -> Result<serde_json::Value, String> {
        if !self.hosts.iter().any(|h| url.starts_with(h.as_str())) {
            return Err(format!("{url}: not a host this program asks"));
        }
        let resp = self
            .agent
            .get(url)
            .header("Accept", "application/json")
            .call()
            .map_err(|e| format!("{url}: {e}"))?;
        let status = resp.status().as_u16();
        let mut body = Vec::new();
        resp.into_body()
            .into_reader()
            .take(MAX_BYTES + 1)
            .read_to_end(&mut body)
            .map_err(|e| format!("{url}: {e}"))?;
        if body.len() as u64 > MAX_BYTES {
            return Err(format!("{url}: more than {} MB", MAX_BYTES / 1024 / 1024));
        }
        if status == 404 {
            return Err(format!("{url}: not found"));
        }
        if status != 200 {
            return Err(format!("{url}: HTTP {status}"));
        }
        serde_json::from_slice(&body).map_err(|e| format!("{url}: not JSON ({e})"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn other_hosts_are_refused_before_any_request() {
        let g = JsonGet::new(&["https://starcitizen.tools/"]);
        let e = g.get("https://example.com/x").unwrap_err();
        assert!(e.contains("not a host"), "{e}");
        // A look-alike host is not a prefix match of the listed one.
        assert!(g.get("https://starcitizen.tools.evil.example/x").is_err());
    }
}
