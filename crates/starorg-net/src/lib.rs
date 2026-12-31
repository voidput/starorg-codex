//! HTTPS transport for [`starorg_core::source::dump`] (addendum §1).
//!
//! This is the only crate with an HTTP client outside the updater plugin. The CLI links it
//! only with its `online` feature (`mcp --online`); the app links it for its network switches. For the dumps (Developer mode's Diff
//! while "Download published LIVE builds for Diff" is on; prebuilt datasets of the installed
//! build while Settings -> Game -> "Download prebuilt game data" is on, the default,
//! `starorg_mcp::prebuilt`) and the update check it talks to two hosts, both read only:
//!
//! - `api.github.com`: the dumps repo's release list and the release for a tag, the commit a
//!   tag points at, the commit's tree (git blob ids, which the core verifies every file
//!   against), and the app's own release list ([`releases`], used only when "Check for
//!   updates" is on);
//! - `raw.githubusercontent.com`: the dataset files at that commit, and (with the prebuilt
//!   game data switch, at most daily) `first-seen.json` from the dumps repository's `main`
//!   branch ([`starorg_core::first_seen`], the "Added in" versions).
//!
//! The dumps repo is reached by name but trusted by id: before the first release, tag, tree
//! or file request, `api.github.com/repos/{owner}/{name}` must answer with
//! [`DUMPS_REPO_ID`]. No redirect is followed (GitHub answers a renamed repository with one,
//! and the old name can be taken by someone else).
//!
//! [`patch_repos`] reads patch repos (spec patch-repos) while Settings -> Online and privacy ->
//! "Download text fixes from patch repositories" is on (the default; it covers the official
//! repository only until the person adds another): from `api.github.com` the repository's
//! public record, its newest commit and two folder listings, and from
//! `raw.githubusercontent.com` its `patch-repo.toml` and `patches/*.patch.toml` at that commit.
//! The request names only the repository. No redirect is followed.
//!
//! Requests carry a generic `User-Agent` and nothing about the user or the install: no
//! token, no cookie, no install id.
//!
//! [`starorg`] is the StarOrg Tools client (sign-in and blueprint/hangar sync), used by the
//! app only while Settings -> Online and privacy -> "Connect StarOrg Tools" is on. It talks to
//! `starorg.tools` or `dev.starorg.tools` and sends the user's token there and nowhere else.
//!
//! [`uex`] downloads UEX Corp market data (`api.uexcorp.space`, two public endpoints) into
//! the folder WHERE TO GET reads, only while Settings -> Online and privacy -> "Download UEX market
//! data" is on. It sends the user's UEX token, when one is set, there and nowhere else.

pub mod dumpers;
pub mod patch_repos;
pub mod plugin_index;
pub mod releases;
pub mod starorg;
pub mod uex;
pub mod web;

#[cfg(test)]
mod test_server;

use serde::Deserialize;
use starorg_core::source::SourceError;
use starorg_core::source::dump::{
    DUMPS_REPO, DUMPS_REPO_ID, DumpTransport, ReleaseInfo, TreeEntry,
};
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

/// The TLS setup of every client in this crate: the OS trust store, never a bundled
/// certificate list. Windows uses SChannel (native-tls); elsewhere rustls on ring with
/// rustls-platform-verifier, so the static musl CLI needs no OpenSSL.
pub(crate) fn tls_config() -> TlsConfig {
    let builder = TlsConfig::builder().root_certs(RootCerts::PlatformVerifier);
    #[cfg(windows)]
    let builder = builder.provider(TlsProvider::NativeTls);
    // rustls 0.23.48 deprecated the ring provider ("no support for post-quantum
    // algorithms"; the hybrid ML-KEM key exchange is in the aws-lc-rs provider only) and
    // has no undeprecated way to build it. Moving to aws-lc-rs means a C/CMake build in
    // the static musl CLI, so that is a separate decision; until then ring stays, with
    // classical (X25519/ECDHE) key exchange as before.
    #[cfg(not(windows))]
    #[allow(deprecated)]
    let builder = builder
        .provider(TlsProvider::Rustls)
        .unversioned_rustls_crypto_provider(std::sync::Arc::new(
            rustls::crypto::ring::default_provider(),
        ));
    builder.build()
}

const API: &str = "https://api.github.com";
const RAW: &str = "https://raw.githubusercontent.com";
/// Largest API response read (the tree listing of a build is about 10 KB).
const MAX_API_BYTES: u64 = 4 * 1024 * 1024;

/// GitHub transport for the dumps repo.
pub struct GitHubTransport {
    agent: ureq::Agent,
    api: String,
    raw: String,
    repo: String,
    repo_id: u64,
    /// The repository answered with `repo_id` (checked once per transport).
    verified: AtomicBool,
}

impl GitHubTransport {
    pub fn new() -> Self {
        Self::with_timeouts(Duration::from_secs(60), Duration::from_secs(10))
    }

    /// For the background check whether a cached dump was published again: a few small
    /// requests, given up after 5 s (the cached copy is served meanwhile).
    pub fn quick() -> Self {
        Self::with_timeouts(Duration::from_secs(5), Duration::from_secs(5))
    }

    fn with_timeouts(global: Duration, connect: Duration) -> Self {
        Self::build(API, RAW, DUMPS_REPO, DUMPS_REPO_ID, global, connect, true)
    }

    /// A loopback test server in place of both hosts (plain HTTP).
    #[cfg(test)]
    fn with_hosts(api: &str, raw: &str, repo: &str, repo_id: u64) -> Self {
        let t = Duration::from_secs(10);
        Self::build(api, raw, repo, repo_id, t, t, false)
    }

    fn build(
        api: &str,
        raw: &str,
        repo: &str,
        repo_id: u64,
        global: Duration,
        connect: Duration,
        https_only: bool,
    ) -> Self {
        let agent = ureq::Agent::config_builder()
            .tls_config(tls_config())
            .https_only(https_only)
            .timeout_global(Some(global))
            // An unreachable GitHub fails fast: callers fall back to local data.
            .timeout_connect(Some(connect))
            .user_agent(concat!("starorg-codex/", env!("CARGO_PKG_VERSION")))
            .http_status_as_error(false)
            // A renamed repository answers with a redirect; the old name may be someone
            // else's by now, so it is an error, never followed.
            .max_redirects(0)
            .build()
            .into();
        Self {
            agent,
            api: api.to_string(),
            raw: raw.to_string(),
            repo: repo.to_string(),
            repo_id,
            verified: AtomicBool::new(false),
        }
    }

    /// The repository behind the name is still the one pinned by id. A failure is not
    /// remembered, so the next request asks again.
    fn verify(&self) -> Result<(), SourceError> {
        if self.verified.load(Ordering::Relaxed) {
            return Ok(());
        }
        let url = format!("{}/repos/{}", self.api, self.repo);
        let r: ApiRepo = self
            .get_json(&url)?
            .ok_or_else(|| SourceError::Unavailable(format!("{} not found", self.repo)))?;
        if r.id != self.repo_id {
            return Err(SourceError::Check(format!(
                "{} is repository {}, not the dumps repository {}",
                self.repo, r.id, self.repo_id
            )));
        }
        self.verified.store(true, Ordering::Relaxed);
        Ok(())
    }

    fn get(&self, url: &str, max: u64) -> Result<Option<Vec<u8>>, SourceError> {
        let net = |e: ureq::Error| SourceError::Unavailable(format!("{url}: {e}"));
        let resp = self
            .agent
            .get(url)
            .header("Accept", "application/vnd.github+json")
            .call()
            .map_err(net)?;
        let status = resp.status().as_u16();
        if (300..400).contains(&status) {
            return Err(SourceError::Check(format!(
                "{url}: GitHub answered with a redirect (HTTP {status}), which is not followed; the repository may have moved"
            )));
        }
        if status == 404 {
            return Ok(None);
        }
        if status != 200 {
            return Err(SourceError::Unavailable(format!("{url}: HTTP {status}")));
        }
        let mut body = Vec::new();
        resp.into_body()
            .into_reader()
            .take(max + 1)
            .read_to_end(&mut body)
            .map_err(SourceError::Io)?;
        if body.len() as u64 > max {
            return Err(SourceError::Check(format!("{url}: more than {max} bytes")));
        }
        Ok(Some(body))
    }

    fn get_json<T: for<'de> Deserialize<'de>>(&self, url: &str) -> Result<Option<T>, SourceError> {
        match self.get(url, MAX_API_BYTES)? {
            None => Ok(None),
            Some(b) => serde_json::from_slice(&b)
                .map(Some)
                .map_err(|e| SourceError::Check(format!("{url}: {e}"))),
        }
    }
}

impl Default for GitHubTransport {
    fn default() -> Self {
        Self::new()
    }
}

/// Only characters that can appear in a tag, commit or dataset path; refuses anything that
/// could change the URL's meaning.
fn url_safe(s: &str) -> Result<&str, SourceError> {
    if !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '/'))
        && !s.contains("..")
    {
        Ok(s)
    } else {
        Err(SourceError::Check(format!("refusing URL part {s:?}")))
    }
}

#[derive(Deserialize)]
struct ApiRepo {
    id: u64,
}

#[derive(Deserialize)]
struct ApiRelease {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    draft: bool,
}

impl ApiRelease {
    fn info(self) -> ReleaseInfo {
        ReleaseInfo {
            tag: self.tag_name,
            title: self.name.unwrap_or_default(),
            body: self.body.unwrap_or_default(),
            published: self.published_at,
        }
    }
}

#[derive(Deserialize)]
struct ApiCommit {
    sha: String,
}

#[derive(Deserialize)]
struct ApiRef {
    object: ApiCommit,
}

#[derive(Deserialize)]
struct ApiTree {
    #[serde(default)]
    tree: Vec<ApiTreeEntry>,
    #[serde(default)]
    truncated: bool,
}

#[derive(Deserialize)]
struct ApiTreeEntry {
    path: String,
    #[serde(rename = "type")]
    kind: String,
    sha: String,
    #[serde(default)]
    size: Option<u64>,
}

/// Releases per page of the dumps repo's list (GitHub's maximum).
const RELEASES_PER_PAGE: usize = 100;
/// Pages followed: one release per build, so 300 covers years of LIVE, PTU and HOTFIX builds
/// and older LIVE builds stay listed once newer PTU releases push them down.
const RELEASE_PAGES: usize = 3;

/// Where the releases feed is served: `github.com`, not the API, so it is not counted
/// against the API's unsigned limit (about 60 calls an hour per address).
const WEB: &str = "https://github.com";

impl GitHubTransport {
    /// The newest releases from the repository's Atom feed (`/releases.atom`, about the
    /// ten newest): tag and title only. A second source for [`DumpTransport::releases`] when
    /// the API refuses. The feed names the repository but cannot prove its id, so it only
    /// says which builds exist: every file is still fetched through the verified API and
    /// checked against its tree.
    pub fn feed_releases(&self) -> Result<Vec<ReleaseInfo>, SourceError> {
        let url = format!("{WEB}/{}/releases.atom", self.repo);
        let body = self
            .get(&url, MAX_API_BYTES)?
            .ok_or_else(|| SourceError::Unavailable(format!("{url}: not found")))?;
        Ok(parse_release_feed(&String::from_utf8_lossy(&body)))
    }
}

/// `<entry>`s of a GitHub releases feed: the tag from the entry's `/releases/tag/<tag>` link
/// and its `<title>`. Entries without both are skipped.
pub fn parse_release_feed(xml: &str) -> Vec<ReleaseInfo> {
    let between = |s: &str, a: &str, b: &str| -> Option<String> {
        let i = s.find(a)? + a.len();
        let j = s[i..].find(b)? + i;
        Some(s[i..j].to_string())
    };
    let unescape = |t: String| {
        t.replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&#39;", "'")
            .replace("&amp;", "&")
    };
    xml.split("<entry>")
        .skip(1)
        .filter_map(|e| {
            let tag = between(e, "/releases/tag/", "\"")?;
            let title = unescape(between(e, "<title>", "</title>")?);
            (!tag.is_empty()).then(|| ReleaseInfo {
                tag: unescape(tag),
                title,
                body: String::new(),
                published: between(e, "<updated>", "</updated>"),
            })
        })
        .collect()
}

impl DumpTransport for GitHubTransport {
    fn releases(&self) -> Result<Vec<ReleaseInfo>, SourceError> {
        self.verify()?;
        let mut out = Vec::new();
        for page in 1..=RELEASE_PAGES {
            let url = format!(
                "{}/repos/{}/releases?per_page={RELEASES_PER_PAGE}&page={page}",
                self.api, self.repo
            );
            let got = self.get_json::<Vec<ApiRelease>>(&url)?.unwrap_or_default();
            let last = got.len() < RELEASES_PER_PAGE;
            out.extend(got.into_iter().filter(|r| !r.draft).map(ApiRelease::info));
            if last {
                break;
            }
        }
        Ok(out)
    }

    fn release(&self, tag: &str) -> Result<Option<ReleaseInfo>, SourceError> {
        self.verify()?;
        let url = format!(
            "{}/repos/{}/releases/tags/{}",
            self.api,
            self.repo,
            url_safe(tag)?
        );
        Ok(self.get_json::<ApiRelease>(&url)?.map(ApiRelease::info))
    }

    fn tag_commit(&self, tag: &str) -> Result<String, SourceError> {
        self.verify()?;
        let url = format!(
            "{}/repos/{}/commits/{}",
            self.api,
            self.repo,
            url_safe(tag)?
        );
        self.get_json::<ApiCommit>(&url)?
            .map(|c| c.sha)
            .ok_or_else(|| SourceError::Unavailable(format!("tag {tag} not found")))
    }

    /// `commits/<ref>` answers 422 for a missing ref, so the ref is looked up first (404 when
    /// there is none), then resolved to its commit (an annotated tag dereferenced).
    fn find_tag_commit(&self, tag: &str) -> Result<Option<String>, SourceError> {
        self.verify()?;
        if self.tag_ref(tag)?.is_none() {
            return Ok(None);
        }
        let url = format!(
            "{}/repos/{}/commits/refs/tags/{}",
            self.api,
            self.repo,
            url_safe(tag)?
        );
        self.get_json::<ApiCommit>(&url)?
            .map(|c| Some(c.sha))
            .ok_or_else(|| SourceError::Unavailable(format!("tag {tag} vanished")))
    }

    /// `git/ref/tags/<tag>`: the object the ref names (404: no such tag).
    fn tag_ref(&self, tag: &str) -> Result<Option<String>, SourceError> {
        self.verify()?;
        let url = format!(
            "{}/repos/{}/git/ref/tags/{}",
            self.api,
            self.repo,
            url_safe(tag)?
        );
        Ok(self.get_json::<ApiRef>(&url)?.map(|r| r.object.sha))
    }

    fn tree(&self, commit: &str) -> Result<Vec<TreeEntry>, SourceError> {
        self.verify()?;
        let url = format!(
            "{}/repos/{}/git/trees/{}?recursive=1",
            self.api,
            self.repo,
            url_safe(commit)?
        );
        let t: ApiTree = self
            .get_json(&url)?
            .ok_or_else(|| SourceError::Unavailable(format!("tree {commit} not found")))?;
        if t.truncated {
            return Err(SourceError::Check(format!(
                "tree {commit} listing truncated"
            )));
        }
        Ok(t.tree
            .into_iter()
            .filter(|e| e.kind == "blob")
            .map(|e| TreeEntry {
                path: e.path,
                sha: e.sha,
                size: e.size.unwrap_or(0),
            })
            .collect())
    }

    fn file(&self, commit: &str, path: &str, max: u64) -> Result<Vec<u8>, SourceError> {
        self.verify()?;
        let url = format!(
            "{}/{}/{}/{}",
            self.raw,
            self.repo,
            url_safe(commit)?,
            url_safe(path)?
        );
        self.get(&url, max)?
            .ok_or_else(|| SourceError::Unavailable(format!("{path} not found at {commit}")))
    }
}

/// The branch the first-seen index is read from: it lives at the repository root on `main`,
/// never in a build's tag.
const INDEX_BRANCH: &str = "main";

/// `first-seen.json` from the dumps repository's `main` branch (spec first-seen-version), after
/// the same pinned-id check as every other request. One request, no redirect followed.
impl starorg_core::first_seen::IndexTransport for GitHubTransport {
    fn index(&self, max: u64) -> Result<Vec<u8>, SourceError> {
        self.file(INDEX_BRANCH, starorg_core::first_seen::FILE, max)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_release_feed_gives_tags_and_titles() {
        let xml = r#"<feed><title>Release notes</title>
<entry><id>tag:github.com,2008:Repository/1/5.0.205.51942</id><updated>2026-12-20T01:02:03Z</updated>
<link rel="alternate" type="text/html" href="https://github.com/voidput/sc-gamedata-dumps/releases/tag/5.0.205.51942"/>
<title>5.0.0 LIVE (5.0.205.51942) &amp; more</title></entry>
<entry><link href="https://github.com/x/y/releases/tag/5.0.205.26720"/><title>5.0.0 PTU (5.0.205.26720)</title></entry>
<entry><title>no link</title></entry></feed>"#;
        let r = parse_release_feed(xml);
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].tag, "5.0.205.51942");
        assert_eq!(r[0].title, "5.0.0 LIVE (5.0.205.51942) & more");
        assert_eq!(r[0].published.as_deref(), Some("2026-12-20T01:02:03Z"));
        assert_eq!(r[1].title, "5.0.0 PTU (5.0.205.26720)");
    }

    use super::*;
    use crate::test_server::{Answer, Server, moved, ok};
    use starorg_core::first_seen::IndexTransport;
    use std::collections::BTreeMap;

    #[test]
    fn url_parts_are_checked() {
        assert!(url_safe("4.10.200.58746").is_ok());
        assert!(url_safe("data/game-ships.json").is_ok());
        assert!(url_safe("../x").is_err());
        assert!(url_safe("a?b").is_err());
        assert!(url_safe("a b").is_err());
        assert!(url_safe("").is_err());
    }

    const C: &str = "0123456789abcdef0123456789abcdef01234567";
    const R: &str = "/api/repos/someorg/dumps";

    fn transport(srv: &Server, id: u64) -> GitHubTransport {
        GitHubTransport::with_hosts(
            &format!("{}/api", srv.base),
            &format!("{}/raw", srv.base),
            "someorg/dumps",
            id,
        )
    }

    fn routes(id: u64) -> BTreeMap<String, Answer> {
        BTreeMap::from([
            (
                R.to_string(),
                ok(format!(r#"{{"id": {id}, "full_name": "someorg/dumps"}}"#)),
            ),
            (
                format!("{R}/releases/tags/1.0"),
                ok(r#"{"tag_name": "1.0", "name": "One", "body": "- Channel: LIVE"}"#),
            ),
            (
                format!("{R}/git/trees/{C}"),
                ok(r#"{"tree": [{"path": "a.json", "type": "blob", "sha": "x", "size": 2}]}"#),
            ),
            (format!("/raw/someorg/dumps/{C}/a.json"), ok("{}")),
        ])
    }

    /// The repository's id is asked for once, before anything else, and then trusted.
    #[test]
    fn the_pinned_repository_is_checked_once_first() {
        let srv = Server::start(routes(42));
        let t = transport(&srv, 42);
        assert_eq!(t.release("1.0").unwrap().unwrap().title, "One");
        assert!(t.release("1.0").unwrap().is_some());
        assert_eq!(t.tree(C).unwrap()[0].path, "a.json");
        assert_eq!(t.file(C, "a.json", 10).unwrap(), b"{}");
        let paths: Vec<String> = srv.seen().into_iter().map(|(p, _)| p).collect();
        assert_eq!(
            paths,
            [
                R.to_string(),
                format!("{R}/releases/tags/1.0"),
                format!("{R}/releases/tags/1.0"),
                format!("{R}/git/trees/{C}"),
                format!("/raw/someorg/dumps/{C}/a.json"),
            ]
        );
    }

    /// Another repository under the name (the old one renamed, the name taken): nothing
    /// from it is read, and the next call asks again.
    #[test]
    fn another_repository_under_the_name_is_refused() {
        let srv = Server::start(routes(7));
        let t = transport(&srv, 42);
        for _ in 0..2 {
            let e = t.release("1.0").unwrap_err();
            assert!(
                matches!(&e, SourceError::Check(m) if m.contains("not the dumps")),
                "{e:?}"
            );
            assert!(matches!(t.tree(C), Err(SourceError::Check(_))));
            assert!(matches!(
                t.file(C, "a.json", 10),
                Err(SourceError::Check(_))
            ));
            assert!(matches!(t.releases(), Err(SourceError::Check(_))));
        }
        assert!(srv.seen().iter().all(|(p, _)| p == R), "{:?}", srv.seen());
    }

    /// GitHub redirects a renamed repository; the redirect is an error, never followed.
    #[test]
    fn redirects_are_refused_not_followed() {
        for status in [301, 302, 307, 308] {
            let mut r = routes(42);
            r.insert(R.to_string(), moved(status, "/api/repositories/42"));
            r.insert("/api/repositories/42".to_string(), ok(r#"{"id": 42}"#));
            let srv = Server::start(r);
            let e = transport(&srv, 42).release("1.0").unwrap_err();
            assert!(
                matches!(&e, SourceError::Check(m) if m.contains("redirect")),
                "{e:?}"
            );
            assert_eq!(srv.seen().len(), 1, "{status}: not followed");

            let mut r = routes(42);
            r.insert(
                format!("/raw/someorg/dumps/{C}/a.json"),
                moved(status, "/elsewhere"),
            );
            let srv = Server::start(r);
            let e = transport(&srv, 42).file(C, "a.json", 10).unwrap_err();
            assert!(
                matches!(&e, SourceError::Check(m) if m.contains("redirect")),
                "{e:?}"
            );
            assert!(srv.seen().iter().all(|(p, _)| p != "/elsewhere"));
        }
    }

    /// The index comes from `main` at the root, after the id check, with the size cap.
    #[test]
    fn first_seen_index_is_read_from_main() {
        let mut r = routes(42);
        r.insert(
            "/raw/someorg/dumps/main/first-seen.json".to_string(),
            ok(r#"{"_schema": "first-seen@1"}"#),
        );
        let srv = Server::start(r);
        let t = transport(&srv, 42);
        assert_eq!(t.index(1024).unwrap(), br#"{"_schema": "first-seen@1"}"#);
        assert!(matches!(t.index(4), Err(SourceError::Check(_))));
        let paths: Vec<String> = srv.seen().into_iter().map(|(p, _)| p).collect();
        assert_eq!(paths[0], R);
        assert!(
            paths[1..]
                .iter()
                .all(|p| p == "/raw/someorg/dumps/main/first-seen.json")
        );
        // Another repository under the name: nothing read.
        let srv = Server::start(routes(7));
        assert!(transport(&srv, 42).index(1024).is_err());
        assert!(srv.seen().iter().all(|(p, _)| p == R));
    }

    /// Real network, read only: the published index through this transport, parsed and merged.
    /// Prints counts only.
    #[test]
    #[ignore = "network"]
    fn first_seen_index_live() {
        use starorg_core::first_seen::{FirstSeen, Index, Kind, Local, MAX_BYTES};
        let b = GitHubTransport::new().index(MAX_BYTES).unwrap();
        let ix = Index::parse(&b).unwrap().expect("schema first-seen@1");
        let counts = (
            ix.builds.len(),
            ix.len(Kind::Blueprints),
            ix.len(Kind::Contracts),
        );
        let fs = FirstSeen {
            index: Some(ix),
            local: Local::default(),
        };
        let v: serde_json::Value = serde_json::from_slice(&b).unwrap();
        let mut found = [0usize; 2];
        let mut baseline = [0usize; 2];
        for (n, kind) in Kind::ALL.into_iter().enumerate() {
            let key = if n == 0 { "blueprints" } else { "contracts" };
            for id in v["kinds"][key]["entries"].as_object().unwrap().keys() {
                let a = fs.added(kind, id).expect("every id answers");
                found[n] += 1;
                baseline[n] += usize::from(a.at_or_before);
                assert!(!a.version.starts_with("1."), "never added in 1.x");
            }
        }
        println!(
            "builds {} blueprints {} ({} or earlier) contracts {} ({} or earlier)",
            counts.0, found[0], baseline[0], found[1], baseline[1]
        );
        assert_eq!((found[0], found[1]), (counts.1, counts.2));
    }

    /// Real network: the dumps repository still has the id compiled in.
    #[test]
    #[ignore = "network"]
    fn dumps_repo_id_matches() {
        GitHubTransport::new().verify().unwrap();
    }

    /// Real network: the published LIVE 4.10.200.58746 dump fetches and verifies.
    #[test]
    #[ignore = "network"]
    fn live_release_resolves() {
        let t = GitHubTransport::new();
        let r = t.release("4.10.200.58746").unwrap().unwrap();
        assert!(r.body.contains("sc-alpha-4.10.0"));
        let c = t.tag_commit("4.10.200.58746").unwrap();
        assert_eq!(c.len(), 40);
        assert_eq!(
            t.find_tag_commit("4.10.200.58746").unwrap().as_deref(),
            Some(c.as_str())
        );
        assert!(t.find_tag_commit("4.10.200.58746-r999").unwrap().is_none());
        assert!(t.tag_ref("4.10.200.58746").unwrap().is_some());
        assert!(t.tag_ref("4.10.200.58746-r999").unwrap().is_none());
        let tree = t.tree(&c).unwrap();
        assert!(tree.iter().any(|e| e.path == "data/game-ships.json"));
        assert!(t.release("0.0.0.0").unwrap().is_none());
        let live = starorg_core::source::dump::live_releases(&t).unwrap();
        assert!(live.iter().any(|r| r.tag == "4.10.200.58746"));
    }
}
