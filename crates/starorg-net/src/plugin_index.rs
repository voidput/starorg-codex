//! HTTPS transport for [`starorg_core::source::plugin_index`] (task S5 of
//! `docs/plans/specs/plugin-sandbox.md`, sections 13 and 14). Nothing in the app calls it yet,
//! and the index repository's id is unset until S15, so no shipped build asks for anything.
//!
//! - **The index** ([`GitHubPluginIndex`]) is read like a patch repo, with the patch-repo
//!   client ([`GitHubPatchRepos`]): `api.github.com/repos/{owner}/{name}` (the pinned numeric
//!   id is checked by the core), `.../commits/HEAD`, then
//!   `raw.githubusercontent.com/{owner}/{name}/{commit}/{path}` for `index.json` and
//!   `statement/<id>.json` with its `.sig`, nothing else. No token, no redirect followed, each
//!   answer read up to the cap the core gives.
//! - **The package download** ([`PackageDownload`]): from the plugin's public repository's
//!   release on `github.com`, whose answer is a redirect to `release-assets.githubusercontent.com`.
//!   So for this one request **exactly one redirect** is allowed, and only that one: from the
//!   `github.com` address the core built, to an `https` address on
//!   `release-assets.githubusercontent.com` (default port, no user or password in it). A second
//!   redirect, another host, another port or `http` is refused before the next request. No
//!   credentials, cookies or tokens are ever sent, so none can be forwarded. The body is read
//!   up to the size the index gave, and more is refused; the hash and signature checks are the
//!   package reader's (`starorg-plugin-host`).
//!
//! Errors carry fixed texts: never a byte of an answer, and never the redirect address (it
//! holds a signed query).

use crate::patch_repos::{GitHubPatchRepos, object_id, repo_part};
use starorg_core::source::patch_repo::{
    CommitInfo, PatchRepoTransport, RepoAddr, RepoError, RepoInfo,
};
use starorg_core::source::plugin_index::{PluginIndexTransport, valid_index_path};
use std::fmt;
use std::io::Read;
use std::time::Duration;

/// Where a release asset address starts.
pub const GITHUB: &str = "https://github.com";
/// The one host a release asset may be redirected to.
pub const ASSET_HOST: &str = "release-assets.githubusercontent.com";

/// The plugin index over HTTPS, through the patch-repo client.
pub struct GitHubPluginIndex {
    inner: GitHubPatchRepos,
}

impl GitHubPluginIndex {
    pub fn new() -> Self {
        Self {
            inner: GitHubPatchRepos::new(),
        }
    }

    /// A loopback test server in place of both hosts (plain HTTP).
    #[cfg(test)]
    fn with_hosts(api: &str, raw: &str) -> Self {
        Self {
            inner: GitHubPatchRepos::with_hosts(api, raw),
        }
    }
}

impl Default for GitHubPluginIndex {
    fn default() -> Self {
        Self::new()
    }
}

/// `{raw}/{owner}/{name}/{commit}/{path}`, every part checked before it is formatted.
fn index_file_url(raw: &str, a: &RepoAddr, commit: &str, path: &str) -> Result<String, RepoError> {
    if !valid_index_path(path) {
        return Err(RepoError::Refused(format!("refusing file path {path:?}")));
    }
    Ok(format!(
        "{raw}/{}/{}/{path}",
        repo_part(a)?,
        object_id(commit)?
    ))
}

impl PluginIndexTransport for GitHubPluginIndex {
    fn repo(&self, a: &RepoAddr) -> Result<RepoInfo, RepoError> {
        self.inner.repo(a)
    }

    fn head_commit(&self, a: &RepoAddr) -> Result<CommitInfo, RepoError> {
        self.inner.head_commit(a)
    }

    fn file(&self, a: &RepoAddr, commit: &str, path: &str, max: u64) -> Result<Vec<u8>, RepoError> {
        let url = index_file_url(self.inner.raw_host(), a, commit, path)?;
        self.inner.get(&url, max, None)
    }
}

/// Why a download was refused. Fixed texts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DownloadError {
    /// The address the caller gave is not a `github.com` address.
    NotGitHub,
    /// A redirect without a usable `Location`, or one that is relative.
    BadRedirect,
    /// A redirect to `http`.
    RedirectNotHttps,
    /// A redirect to a host or port other than the asset host's.
    RedirectToAnotherHost,
    /// A redirect address with a user or password in it.
    RedirectWithCredentials,
    /// A second redirect.
    TwoRedirects,
    /// GitHub answered with another status.
    Status(u16),
    /// The body is larger than the size allowed.
    TooBig,
    /// GitHub could not be reached, or the answer broke off.
    Network,
}

impl fmt::Display for DownloadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DownloadError::NotGitHub => f.write_str("the download address is not on github.com"),
            DownloadError::BadRedirect => f.write_str("the download answered with a bad redirect"),
            DownloadError::RedirectNotHttps => {
                f.write_str("the download was redirected to an address without https")
            }
            DownloadError::RedirectToAnotherHost => {
                f.write_str("the download was redirected to another host")
            }
            DownloadError::RedirectWithCredentials => {
                f.write_str("the download was redirected to an address with a user name")
            }
            DownloadError::TwoRedirects => f.write_str("the download was redirected twice"),
            DownloadError::Status(n) => write!(f, "the download answered HTTP {n}"),
            DownloadError::TooBig => f.write_str("the download is larger than the index says"),
            DownloadError::Network => f.write_str("the download could not be completed"),
        }
    }
}

impl std::error::Error for DownloadError {}

/// The one host a redirect may go to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssetHost {
    /// `https` (tests: `http` for a loopback server).
    pub scheme: &'static str,
    pub host: String,
    /// `None`: the scheme's default port only.
    pub port: Option<u16>,
}

impl AssetHost {
    /// `https://release-assets.githubusercontent.com`, default port.
    pub fn github() -> Self {
        Self {
            scheme: "https",
            host: ASSET_HOST.into(),
            port: None,
        }
    }
}

/// Checks a redirect's `Location` against the asset host: an absolute address, the asset
/// host's scheme, host and port exactly, no user or password, a path. Returns it unchanged.
pub fn check_redirect(location: &str, allowed: &AssetHost) -> Result<String, DownloadError> {
    if location.is_empty() || !location.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(DownloadError::BadRedirect);
    }
    let Some((scheme, rest)) = location.split_once("://") else {
        return Err(DownloadError::BadRedirect);
    };
    if !scheme.eq_ignore_ascii_case(allowed.scheme) {
        return Err(if scheme.eq_ignore_ascii_case("http") {
            DownloadError::RedirectNotHttps
        } else {
            DownloadError::BadRedirect
        });
    }
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, path) = rest.split_at(end);
    if authority.contains('@') {
        return Err(DownloadError::RedirectWithCredentials);
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (
            h,
            Some(
                p.parse::<u16>()
                    .map_err(|_| DownloadError::RedirectToAnotherHost)?,
            ),
        ),
        None => (authority, None),
    };
    let default_port = match allowed.scheme {
        "https" => Some(443),
        _ => Some(80),
    };
    let port_ok = match (port, allowed.port) {
        (None, None) => true,
        (Some(p), None) => Some(p) == default_port,
        (Some(p), Some(want)) => p == want,
        (None, Some(want)) => Some(want) == default_port,
    };
    if !host.eq_ignore_ascii_case(&allowed.host) || !port_ok {
        return Err(DownloadError::RedirectToAnotherHost);
    }
    if !path.starts_with('/') {
        return Err(DownloadError::BadRedirect);
    }
    Ok(location.to_string())
}

/// Downloads a release asset with exactly one allowed redirect (module text).
pub struct PackageDownload {
    agent: ureq::Agent,
    github: String,
    asset: AssetHost,
}

impl PackageDownload {
    pub fn new() -> Self {
        Self::build(GITHUB, AssetHost::github(), true)
    }

    /// A loopback test server in place of `github.com` and the asset host.
    #[cfg(test)]
    fn with_hosts(github: &str, asset: AssetHost) -> Self {
        Self::build(github, asset, false)
    }

    fn build(github: &str, asset: AssetHost, https_only: bool) -> Self {
        let agent = ureq::Agent::config_builder()
            .tls_config(crate::tls_config())
            .https_only(https_only)
            .timeout_global(Some(Duration::from_secs(120)))
            .timeout_connect(Some(Duration::from_secs(10)))
            .user_agent(concat!("starorg-codex/", env!("CARGO_PKG_VERSION")))
            .http_status_as_error(false)
            // The one redirect is checked and taken by hand below; ureq follows none.
            .max_redirects(0)
            .build()
            .into();
        Self {
            agent,
            github: github.to_string(),
            asset,
        }
    }

    /// GET `url` (an address on `github.com`, built by the core from the slot's compiled-in
    /// repository), follow at most the one allowed redirect, and read at most `max` bytes.
    pub fn download(&self, url: &str, max: u64) -> Result<Vec<u8>, DownloadError> {
        let on_github = url
            .strip_prefix(self.github.as_str())
            .is_some_and(|rest| rest.starts_with('/'))
            && url.bytes().all(|b| b.is_ascii_graphic());
        if !on_github {
            return Err(DownloadError::NotGitHub);
        }
        let first = self.get(url)?;
        let status = first.status().as_u16();
        let resp = match status {
            200 => first,
            301 | 302 | 303 | 307 | 308 => {
                let location = first
                    .headers()
                    .get("location")
                    .and_then(|v| v.to_str().ok())
                    .ok_or(DownloadError::BadRedirect)?;
                let next = check_redirect(location.trim(), &self.asset)?;
                drop(first);
                let second = self.get(&next)?;
                match second.status().as_u16() {
                    200 => second,
                    301 | 302 | 303 | 307 | 308 => return Err(DownloadError::TwoRedirects),
                    n => return Err(DownloadError::Status(n)),
                }
            }
            n => return Err(DownloadError::Status(n)),
        };
        let mut body = Vec::new();
        resp.into_body()
            .into_reader()
            .take(max.saturating_add(1))
            .read_to_end(&mut body)
            .map_err(|_| DownloadError::Network)?;
        if body.len() as u64 > max {
            return Err(DownloadError::TooBig);
        }
        Ok(body)
    }

    fn get(&self, url: &str) -> Result<ureq::http::Response<ureq::Body>, DownloadError> {
        self.agent
            .get(url)
            .header("Accept", "application/octet-stream")
            .call()
            .map_err(|_| DownloadError::Network)
    }
}

impl Default for PackageDownload {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
#[path = "plugin_index_tests.rs"]
mod tests;
