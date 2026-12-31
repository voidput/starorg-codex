//! HTTPS transport for [`starorg_core::source::patch_repo`] (spec patch-repos, Download and
//! integrity).
//!
//! Four kinds of request, all read only, for one GitHub repository at a time, unauthenticated
//! for a public one:
//!
//! - `api.github.com/repos/{owner}/{name}`: the repository's numeric id and full name;
//! - `api.github.com/repos/{owner}/{name}/commits/HEAD`: the newest commit of the default
//!   branch and its date (no name the remote gave is ever put into a URL);
//! - `api.github.com/repos/{owner}/{name}/git/trees/{sha}`, never recursive: the root of
//!   that commit, then its `patches` folder;
//! - `raw.githubusercontent.com/{owner}/{name}/{commit}/{path}`: `patch-repo.toml` and
//!   `patches/<stem>.patch.toml` or `patches/<stem>.patch2.toml`, nothing else.
//!
//! A **private** repository ([`GitHubPatchRepos::with_token`]) is read with the access token the
//! player gave: one transport for that one address, the token in the `Authorization` header of
//! requests to `api.github.com` only. Its files come from
//! `api.github.com/repos/{owner}/{name}/contents/{path}?ref={commit}` instead of the raw host.
//!
//! Rules this module enforces (the core checks content, limits and hashes on top):
//!
//! - **Every URL part is checked before it is formatted.** Owner and name must be what
//!   [`RepoAddr::parse`] gives, commits and tree ids 40 lower-case hex digits, and a path
//!   exactly one of the two shapes above with a stem [`valid_stem`] accepts.
//! - **No redirect is followed** (`max_redirects(0)`): a 301, 302, 307 or 308 is
//!   [`RepoError::Moved`]. GitHub answers a renamed repository with one, and the old name can
//!   be taken by someone else.
//! - **Bounded answers.** API answers are read up to [`MAX_API_BYTES`] (1 MiB for the
//!   repository record); a file up to the size its tree listing gave. More is refused.
//! - **A rate limit is its own error.** A 403 or 429 with `x-ratelimit-remaining: 0` is
//!   [`RepoError::RateLimited`] with `x-ratelimit-reset`, so the core stops asking until then.
//! - Each request gives up after 20 s (connect: 10 s). HTTPS only, the system's trust store,
//!   a generic `User-Agent`; no cookie or install id, and no token but the one above.

use serde::Deserialize;
use starorg_core::patch::patch_stem;
use starorg_core::source::patch_repo::{
    CommitInfo, PatchRepoTransport, REPO_TOML, RepoAddr, RepoError, RepoInfo, RepoToken, TreeItem,
    TreeListing, valid_stem,
};
use std::io::Read;
use std::time::Duration;

const API: &str = "https://api.github.com";
const RAW: &str = "https://raw.githubusercontent.com";
/// Largest tree listing or commit answer read.
pub const MAX_API_BYTES: u64 = 4 * 1024 * 1024;
/// Largest repository record read (a few KB in practice).
pub const MAX_REPO_BYTES: u64 = 1024 * 1024;
/// The longest commit date kept; GitHub's RFC 3339 dates are 20 to 25 characters.
const MAX_DATE: usize = 40;

/// GitHub transport for patch repos.
pub struct GitHubPatchRepos {
    agent: ureq::Agent,
    api: String,
    raw: String,
    /// A private repo and its token: every other address is refused.
    auth: Option<(RepoAddr, RepoToken)>,
}

/// What an API request asks for.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Ask {
    Json,
    /// A file's bytes (the contents address).
    RawFile,
}

impl GitHubPatchRepos {
    pub fn new() -> Self {
        Self::build(API, RAW, true)
    }

    /// For the private repository `addr` only, read with `token`.
    pub fn with_token(addr: RepoAddr, token: RepoToken) -> Self {
        let mut t = Self::new();
        t.auth = Some((addr, token));
        t
    }

    /// A loopback test server in place of both hosts (plain HTTP).
    #[cfg(test)]
    pub(crate) fn with_hosts(api: &str, raw: &str) -> Self {
        Self::build(api, raw, false)
    }

    /// The raw file host (`raw.githubusercontent.com`, or a test server).
    pub(crate) fn raw_host(&self) -> &str {
        &self.raw
    }

    fn build(api: &str, raw: &str, https_only: bool) -> Self {
        let agent = ureq::Agent::config_builder()
            .tls_config(crate::tls_config())
            .https_only(https_only)
            .timeout_global(Some(Duration::from_secs(20)))
            .timeout_connect(Some(Duration::from_secs(10)))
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
            auth: None,
        }
    }

    /// Refuses, before any request, an address this transport's token is not for.
    fn allowed(&self, a: &RepoAddr) -> Result<(), RepoError> {
        match &self.auth {
            Some((mine, _)) if mine != a => Err(RepoError::Refused(
                "the access token is for another repository".into(),
            )),
            _ => Ok(()),
        }
    }

    /// GET `url` and read at most `max` bytes. `api`: send GitHub's API headers and the token
    /// (only to the API host).
    pub(crate) fn get(&self, url: &str, max: u64, api: Option<Ask>) -> Result<Vec<u8>, RepoError> {
        // A transport that holds a token asks its API host and nothing else, with the API's
        // headers: a file address on the raw host, or any other, is refused unsent.
        if self.auth.is_some() && (api.is_none() || !url.starts_with(&format!("{}/", self.api))) {
            return Err(RepoError::Refused(
                "a private repository is read from GitHub's API only".into(),
            ));
        }
        let mut req = self.agent.get(url);
        if let Some(ask) = api {
            req = req
                .header(
                    "Accept",
                    match ask {
                        Ask::Json => "application/vnd.github+json",
                        Ask::RawFile => "application/vnd.github.raw+json",
                    },
                )
                .header("X-GitHub-Api-Version", "2022-11-28");
            if let Some((_, token)) = &self.auth {
                let mut v =
                    ureq::http::HeaderValue::from_str(&format!("Bearer {}", token.reveal()))
                        .map_err(|_| RepoError::Refused("the access token is not usable".into()))?;
                v.set_sensitive(true);
                req = req.header("Authorization", v);
            }
        }
        let resp = req
            .call()
            .map_err(|e| RepoError::Network(format!("{url}: {e}")))?;
        let header = |name: &str| {
            resp.headers()
                .get(name)
                .and_then(|v| v.to_str().ok())
                .map(|v| v.trim().to_string())
        };
        let remaining = header("x-ratelimit-remaining").and_then(|v| v.parse().ok());
        let reset = header("x-ratelimit-reset").and_then(|v| v.parse().ok());
        classify(
            resp.status().as_u16(),
            remaining,
            reset,
            self.auth.is_some(),
        )?;
        let mut body = Vec::new();
        resp.into_body()
            .into_reader()
            .take(max.saturating_add(1))
            .read_to_end(&mut body)
            .map_err(|e| RepoError::Network(format!("{url}: {e}")))?;
        if body.len() as u64 > max {
            return Err(RepoError::Refused(format!(
                "{url}: answer larger than {max} bytes"
            )));
        }
        Ok(body)
    }

    fn get_json<T: for<'de> Deserialize<'de>>(&self, url: &str, max: u64) -> Result<T, RepoError> {
        let b = self.get(url, max, Some(Ask::Json))?;
        serde_json::from_slice(&b).map_err(|e| RepoError::Network(format!("{url}: {e}")))
    }
}

impl Default for GitHubPatchRepos {
    fn default() -> Self {
        Self::new()
    }
}

/// What a status means. `remaining` and `reset` are `x-ratelimit-remaining` and
/// `x-ratelimit-reset` when sent; `token`: the request carried a private repo's token.
pub fn classify(
    status: u16,
    remaining: Option<u32>,
    reset: Option<u64>,
    token: bool,
) -> Result<(), RepoError> {
    match status {
        200 => Ok(()),
        301 | 302 | 307 | 308 => Err(RepoError::Moved("repository moved".into())),
        401 if token => Err(RepoError::Refused(
            "GitHub refused the access token (expired or deleted?); paste a new one".into(),
        )),
        404 if token => Err(RepoError::NotFound(
            "not found on GitHub with this access token (it may not cover this repository, or \
             the repository is gone)"
                .into(),
        )),
        404 => Err(RepoError::NotFound(
            "not found on GitHub (a private or deleted repository looks the same)".into(),
        )),
        403 | 429 if remaining == Some(0) => Err(RepoError::RateLimited { reset }),
        403 if token => Err(RepoError::Refused(
            "the access token may not read this repository (it needs Contents: Read-only)".into(),
        )),
        n => Err(RepoError::Network(format!("GitHub answered HTTP {n}"))),
    }
}

/// `owner/name` of an address, when it is exactly what [`RepoAddr::parse`] makes of it.
pub(crate) fn repo_part(a: &RepoAddr) -> Result<String, RepoError> {
    match RepoAddr::parse(&a.url()) {
        Ok(b) if b == *a => Ok(format!("{}/{}", a.owner, a.name)),
        _ => Err(RepoError::Refused(format!(
            "refusing repository {:?}/{:?}",
            a.owner, a.name
        ))),
    }
}

/// A commit or tree id: 40 lower-case hex digits.
pub(crate) fn object_id(s: &str) -> Result<&str, RepoError> {
    if s.len() == 40 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        Ok(s)
    } else {
        Err(RepoError::Refused(format!("refusing object id {s:?}")))
    }
}

/// `patch-repo.toml` or `patches/<stem>` with one of the core's patch suffixes
/// ([`patch_stem`]: `.patch.toml` or `.patch2.toml`); nothing else is ever requested.
fn file_path(p: &str) -> Result<&str, RepoError> {
    let ok = p == REPO_TOML
        || p.strip_prefix("patches/")
            .and_then(patch_stem)
            .is_some_and(valid_stem);
    if ok {
        Ok(p)
    } else {
        Err(RepoError::Refused(format!("refusing file path {p:?}")))
    }
}

/// The commit date when it looks like one, else empty (it is shown, never parsed).
fn plain_date(d: &str) -> String {
    let ok = d.len() <= MAX_DATE
        && d.bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'T' | b':' | b'Z' | b'+' | b'.' | b'-'));
    if ok { d.to_string() } else { String::new() }
}

fn repo_url(api: &str, a: &RepoAddr) -> Result<String, RepoError> {
    Ok(format!("{api}/repos/{}", repo_part(a)?))
}

fn head_url(api: &str, a: &RepoAddr) -> Result<String, RepoError> {
    Ok(format!("{api}/repos/{}/commits/HEAD", repo_part(a)?))
}

fn tree_url(api: &str, a: &RepoAddr, sha: &str) -> Result<String, RepoError> {
    Ok(format!(
        "{api}/repos/{}/git/trees/{}",
        repo_part(a)?,
        object_id(sha)?
    ))
}

fn raw_url(raw: &str, a: &RepoAddr, commit: &str, path: &str) -> Result<String, RepoError> {
    Ok(format!(
        "{raw}/{}/{}/{}",
        repo_part(a)?,
        object_id(commit)?,
        file_path(path)?
    ))
}

/// A private repo's file, on the API host: `path` and `commit` checked as for [`raw_url`].
fn contents_url(api: &str, a: &RepoAddr, commit: &str, path: &str) -> Result<String, RepoError> {
    Ok(format!(
        "{api}/repos/{}/contents/{}?ref={}",
        repo_part(a)?,
        file_path(path)?,
        object_id(commit)?
    ))
}

#[derive(Deserialize)]
struct ApiRepo {
    id: u64,
    full_name: String,
}

#[derive(Deserialize)]
struct ApiCommitter {
    #[serde(default)]
    date: String,
}

#[derive(Deserialize)]
struct ApiCommitInner {
    committer: Option<ApiCommitter>,
}

#[derive(Deserialize)]
struct ApiCommit {
    sha: String,
    commit: Option<ApiCommitInner>,
}

#[derive(Deserialize)]
struct ApiTree {
    #[serde(default)]
    tree: Vec<ApiTreeItem>,
    #[serde(default)]
    truncated: bool,
}

#[derive(Deserialize)]
struct ApiTreeItem {
    path: String,
    mode: String,
    #[serde(rename = "type")]
    kind: String,
    sha: String,
    #[serde(default)]
    size: Option<u64>,
}

impl PatchRepoTransport for GitHubPatchRepos {
    fn repo(&self, a: &RepoAddr) -> Result<RepoInfo, RepoError> {
        self.allowed(a)?;
        let r: ApiRepo = self.get_json(&repo_url(&self.api, a)?, MAX_REPO_BYTES)?;
        Ok(RepoInfo {
            id: r.id,
            full_name: r.full_name,
        })
    }

    fn head_commit(&self, a: &RepoAddr) -> Result<CommitInfo, RepoError> {
        self.allowed(a)?;
        let c: ApiCommit = self.get_json(&head_url(&self.api, a)?, MAX_API_BYTES)?;
        let date = c
            .commit
            .and_then(|c| c.committer)
            .map(|c| plain_date(&c.date))
            .unwrap_or_default();
        Ok(CommitInfo { sha: c.sha, date })
    }

    fn tree(&self, a: &RepoAddr, sha: &str) -> Result<TreeListing, RepoError> {
        self.allowed(a)?;
        let t: ApiTree = self.get_json(&tree_url(&self.api, a, sha)?, MAX_API_BYTES)?;
        let items = t
            .tree
            .into_iter()
            .map(|i| {
                // Not recursive: every name is one level. A `/` would be a server bug.
                if i.path.is_empty() || i.path.contains('/') {
                    return Err(RepoError::Refused(format!(
                        "unexpected tree entry {:?}",
                        i.path
                    )));
                }
                Ok(TreeItem {
                    name: i.path,
                    mode: i.mode,
                    kind: i.kind,
                    sha: i.sha.to_ascii_lowercase(),
                    size: i.size.unwrap_or(0),
                })
            })
            .collect::<Result<_, _>>()?;
        Ok(TreeListing {
            items,
            truncated: t.truncated,
        })
    }

    fn file(&self, a: &RepoAddr, commit: &str, path: &str, max: u64) -> Result<Vec<u8>, RepoError> {
        self.allowed(a)?;
        if self.auth.is_some() {
            let url = contents_url(&self.api, a, commit, path)?;
            return self.get(&url, max, Some(Ask::RawFile));
        }
        self.get(&raw_url(&self.raw, a, commit, path)?, max, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::starorg::wire;
    use starorg_core::appdirs::AppDirs;
    use starorg_core::source::dump::git_blob_sha1;
    use starorg_core::source::patch_repo::{self as core_repo, Fetched, RepoStore};
    use std::collections::BTreeMap;
    use std::net::{Ipv4Addr, SocketAddr, TcpListener};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};

    const C: &str = "0123456789abcdef0123456789abcdef01234567";
    const P: &str = "89abcdef0123456789abcdef0123456789abcdef";

    fn addr() -> RepoAddr {
        RepoAddr::parse("https://github.com/someorg/their-patches").unwrap()
    }

    #[test]
    fn url_parts_are_checked() {
        let a = addr();
        assert_eq!(
            repo_url(API, &a).unwrap(),
            "https://api.github.com/repos/someorg/their-patches"
        );
        assert_eq!(
            head_url(API, &a).unwrap(),
            "https://api.github.com/repos/someorg/their-patches/commits/HEAD"
        );
        assert_eq!(
            tree_url(API, &a, C).unwrap(),
            format!("https://api.github.com/repos/someorg/their-patches/git/trees/{C}")
        );
        assert_eq!(
            raw_url(RAW, &a, C, "patches/name-fixes.patch.toml").unwrap(),
            format!(
                "https://raw.githubusercontent.com/someorg/their-patches/{C}/patches/name-fixes.patch.toml"
            )
        );
        assert!(raw_url(RAW, &a, C, REPO_TOML).is_ok());
        // A private repo's file: on the API host, at the commit, with the same checks.
        assert_eq!(
            contents_url(API, &a, C, "patches/name-fixes.patch.toml").unwrap(),
            format!(
                "https://api.github.com/repos/someorg/their-patches/contents/patches/name-fixes.patch.toml?ref={C}"
            )
        );
        assert!(contents_url(API, &a, C, "../x").is_err());
        assert!(contents_url(API, &a, "HEAD", REPO_TOML).is_err());
        // Both suffixes the core takes.
        for s in starorg_core::patch::PATCH_SUFFIXES {
            assert!(raw_url(RAW, &a, C, &format!("patches/x{s}")).is_ok(), "{s}");
        }
        // A hand-made address that parse would not give.
        for (o, n) in [
            ("a/b", "c"),
            ("a", "../x"),
            ("A", "b"),
            ("a", "b?x=1"),
            ("", "b"),
        ] {
            let bad = RepoAddr {
                owner: o.into(),
                name: n.into(),
            };
            assert!(repo_url(API, &bad).is_err(), "{o}/{n}");
        }
        for sha in [
            "",
            "HEAD",
            &C[..39],
            &C.to_ascii_uppercase(),
            "main",
            "../x",
        ] {
            assert!(tree_url(API, &a, sha).is_err(), "{sha}");
            assert!(raw_url(RAW, &a, sha, REPO_TOML).is_err(), "{sha}");
        }
        for p in [
            "README.md",
            "patches/x/y.patch.toml",
            "patches/../x.patch.toml",
            "patches/con.patch.toml",
            "patches/.patch.toml",
            "patches/a b.patch.toml",
            "patches/a.toml",
            "patches/a.patch3.toml",
            "patches/a.PATCH.toml",
            "patches/con.patch2.toml",
            "./patch-repo.toml",
            "/patch-repo.toml",
        ] {
            assert!(raw_url(RAW, &a, C, p).is_err(), "{p}");
        }
    }

    #[test]
    fn statuses_are_classified() {
        assert!(classify(200, None, None, false).is_ok());
        for s in [301, 302, 307, 308] {
            assert!(
                matches!(classify(s, None, None, false), Err(RepoError::Moved(m)) if m == "repository moved")
            );
        }
        assert!(matches!(
            classify(404, None, None, false),
            Err(RepoError::NotFound(_))
        ));
        for s in [403, 429] {
            assert!(matches!(
                classify(s, Some(0), Some(1_800_000_000), false),
                Err(RepoError::RateLimited {
                    reset: Some(1_800_000_000)
                })
            ));
            assert!(matches!(
                classify(s, Some(0), None, false),
                Err(RepoError::RateLimited { reset: None })
            ));
            // Requests left: another kind of refusal.
            assert!(matches!(
                classify(s, Some(12), None, false),
                Err(RepoError::Network(_))
            ));
            assert!(matches!(
                classify(s, None, None, false),
                Err(RepoError::Network(_))
            ));
        }
        // With a token the words name it.
        assert!(
            matches!(classify(401, None, None, true), Err(RepoError::Refused(m)) if m.contains("access token"))
        );
        assert!(
            matches!(classify(403, None, None, true), Err(RepoError::Refused(m)) if m.contains("Read-only"))
        );
        assert!(
            matches!(classify(404, None, None, true), Err(RepoError::NotFound(m)) if m.contains("access token"))
        );
        assert!(matches!(
            classify(403, Some(0), None, true),
            Err(RepoError::RateLimited { reset: None })
        ));
        assert!(matches!(
            classify(500, None, None, false),
            Err(RepoError::Network(m)) if m.contains("500")
        ));
    }

    #[test]
    fn dates_are_kept_only_when_plain() {
        assert_eq!(plain_date("2026-11-20T10:00:00Z"), "2026-11-20T10:00:00Z");
        assert_eq!(
            plain_date("2026-11-20T10:00:00+01:00"),
            "2026-11-20T10:00:00+01:00"
        );
        assert_eq!(plain_date("<script>"), "");
        assert_eq!(plain_date(&"1".repeat(41)), "");
    }

    /// One canned answer: status, extra headers, body.
    type Answer = (u16, Vec<(String, String)>, Vec<u8>);

    /// A loopback server with fixed answers by path; every requested path is recorded with
    /// whether GitHub's API headers came with it.
    struct Server {
        base: String,
        seen: Arc<Mutex<Vec<(String, bool)>>>,
        /// Each request's `Authorization` header, empty without one.
        auth: Arc<Mutex<Vec<String>>>,
        stop: Arc<AtomicBool>,
    }

    impl Server {
        fn start(routes: BTreeMap<String, Answer>) -> Self {
            let listener = TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0))).unwrap();
            let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
            listener.set_nonblocking(true).unwrap();
            let seen = Arc::new(Mutex::new(Vec::new()));
            let stop = Arc::new(AtomicBool::new(false));
            let auth = Arc::new(Mutex::new(Vec::new()));
            let (sn, sp, au) = (seen.clone(), stop.clone(), auth.clone());
            std::thread::spawn(move || {
                while !sp.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((mut s, _)) => {
                            let _ = s.set_nonblocking(false);
                            let deadline = std::time::Instant::now() + Duration::from_secs(5);
                            let Some(req) = wire::read_request(&mut s, deadline) else {
                                continue;
                            };
                            let api = req.header("x-github-api-version") == Some("2022-11-28");
                            au.lock()
                                .unwrap()
                                .push(req.header("authorization").unwrap_or_default().to_string());
                            sn.lock().unwrap().push((req.path.clone(), api));
                            let (status, extra, body) = routes.get(&req.path).cloned().unwrap_or((
                                404,
                                Vec::new(),
                                b"{}".to_vec(),
                            ));
                            let extra: Vec<(&str, &str)> = extra
                                .iter()
                                .map(|(k, v)| (k.as_str(), v.as_str()))
                                .collect();
                            wire::respond(&mut s, status, "application/json", &extra, &body);
                        }
                        Err(_) => std::thread::sleep(Duration::from_millis(5)),
                    }
                }
            });
            Self {
                base,
                seen,
                auth,
                stop,
            }
        }

        fn transport(&self) -> GitHubPatchRepos {
            GitHubPatchRepos::with_hosts(
                &format!("{}/api", self.base),
                &format!("{}/raw", self.base),
            )
        }

        fn seen(&self) -> Vec<(String, bool)> {
            self.seen.lock().unwrap().clone()
        }
    }

    impl Drop for Server {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
        }
    }

    fn ok(body: impl Into<Vec<u8>>) -> Answer {
        (200, Vec::new(), body.into())
    }

    const MANIFEST: &[u8] = b"schema = 1\nname = \"Test patches\"\n";
    const PATCH: &[u8] = b"schema = 1\nid = \"fix\"\ntitle = \"Fix\"\n\n[[loc]]\nkey = \"k\"\nop = \"set\"\nvalue = \"v\"\n";

    /// A repository whose `patches/` holds `patch` (the [`PATCH`] bytes) and a non-patch file.
    fn repo_routes(patch: &str) -> BTreeMap<String, Answer> {
        let r = "/api/repos/someorg/their-patches";
        let root = serde_json::json!({ "tree": [
            { "path": "patch-repo.toml", "mode": "100644", "type": "blob",
              "sha": git_blob_sha1(MANIFEST), "size": MANIFEST.len() },
            { "path": "patches", "mode": "040000", "type": "tree", "sha": P },
            { "path": "README.md", "mode": "100644", "type": "blob",
              "sha": git_blob_sha1(b"x"), "size": 1 },
        ], "truncated": false });
        let sub = serde_json::json!({ "tree": [
            { "path": patch, "mode": "100644", "type": "blob",
              "sha": git_blob_sha1(PATCH), "size": PATCH.len() },
            { "path": "notes.txt", "mode": "100644", "type": "blob",
              "sha": git_blob_sha1(b"y"), "size": 1 },
        ], "truncated": false });
        BTreeMap::from([
            (
                r.to_string(),
                ok(r#"{"id": 4242, "full_name": "SomeOrg/their-patches", "private": false}"#),
            ),
            (
                format!("{r}/commits/HEAD"),
                ok(format!(
                    r#"{{"sha": "{C}", "commit": {{"committer": {{"date": "2026-11-28T09:00:00Z"}}}}}}"#
                )),
            ),
            (format!("{r}/git/trees/{C}"), ok(root.to_string())),
            (format!("{r}/git/trees/{P}"), ok(sub.to_string())),
            (
                format!("/raw/someorg/their-patches/{C}/patch-repo.toml"),
                ok(MANIFEST),
            ),
            (
                format!("/raw/someorg/their-patches/{C}/patches/{patch}"),
                ok(PATCH),
            ),
        ])
    }

    /// The whole download over real HTTP: only the two shapes are requested, API headers go
    /// to the API host only, and the stored set reads back.
    #[test]
    fn download_over_http_takes_only_patch_files() {
        let srv = Server::start(repo_routes("fix.patch.toml"));
        let t = srv.transport();
        let tmp = tempfile::tempdir().unwrap();
        let dirs = AppDirs::under(tmp.path());
        let store = RepoStore::new(&dirs);
        let a = addr();
        let got = core_repo::fetch(&t, &store, &a, &a.key(), None, &[], None, &|| Ok(())).unwrap();
        let Fetched::Stored { repo_id, pin } = got else {
            panic!("{got:?}")
        };
        assert_eq!(repo_id, 4242);
        assert_eq!(pin.commit, C);
        assert_eq!(pin.date, "2026-11-28T09:00:00Z");
        let files = store.open(&a.key(), &pin).unwrap();
        let set = core_repo::load_set(&files).unwrap();
        assert_eq!(set.manifest.name, "Test patches");
        assert_eq!(set.patches.len(), 1);
        let r = "/api/repos/someorg/their-patches";
        let raw = "/raw/someorg/their-patches";
        assert_eq!(
            srv.seen(),
            [
                (r.to_string(), true),
                (format!("{r}/commits/HEAD"), true),
                (format!("{r}/git/trees/{C}"), true),
                (format!("{r}/git/trees/{P}"), true),
                (format!("{raw}/{C}/patch-repo.toml"), false),
                (format!("{raw}/{C}/patches/fix.patch.toml"), false),
            ]
        );
        // Nothing new: the check ends after two requests.
        let again =
            core_repo::fetch(&t, &store, &a, &a.key(), Some(4242), &[C], None, &|| Ok(())).unwrap();
        assert_eq!(again, Fetched::Unchanged { repo_id: 4242 });
        assert_eq!(srv.seen().len(), 8);
    }

    /// A private repository: every request goes to the API host with the token, the files too;
    /// another address is refused before any request; without a token none is sent.
    #[test]
    fn a_private_repo_is_read_with_its_token_from_the_api_host_only() {
        let mut routes = repo_routes("fix.patch.toml");
        let r = "/api/repos/someorg/their-patches";
        for f in ["patch-repo.toml", "patches/fix.patch.toml"] {
            let a = routes
                .remove(&format!("/raw/someorg/their-patches/{C}/{f}"))
                .unwrap();
            // The stand-in routes by path; the `?ref=<commit>` query is checked by
            // `contents_url` in `url_parts_are_checked`.
            routes.insert(format!("{r}/contents/{f}"), a);
        }
        let srv = Server::start(routes);
        let secret = format!("github_pat_{}", "x1Y_".repeat(20));
        let mut t = srv.transport();
        t.auth = Some((addr(), RepoToken::parse(&secret).unwrap()));
        let tmp = tempfile::tempdir().unwrap();
        let store = RepoStore::new(&AppDirs::under(tmp.path()));
        let a = addr();
        core_repo::fetch(&t, &store, &a, &a.key(), None, &[], None, &|| Ok(())).unwrap();
        let seen = srv.seen();
        assert_eq!(seen.len(), 6, "{seen:?}");
        assert!(
            seen.iter().all(|(p, api)| *api && p.starts_with(r)),
            "{seen:?}"
        );
        let sent = srv.auth.lock().unwrap().clone();
        assert!(sent.iter().all(|h| *h == format!("Bearer {secret}")));

        // Another repository, and an error answer: no request, and no token in the text.
        let other = RepoAddr::parse("https://github.com/someorg/other").unwrap();
        for e in [
            t.repo(&other).map(|_| ()).unwrap_err(),
            t.head_commit(&other).map(|_| ()).unwrap_err(),
            t.tree(&other, C).map(|_| ()).unwrap_err(),
            t.file(&other, C, REPO_TOML, 10).map(|_| ()).unwrap_err(),
        ] {
            assert!(matches!(e, RepoError::Refused(_)), "{e:?}");
        }
        assert_eq!(srv.seen().len(), 6);
        let e = t.tree(&a, &"f".repeat(40)).unwrap_err();
        assert!(!format!("{e} {e:?}").contains("x1Y_"), "{e:?}");

        // Public repositories never carry one.
        let srv = Server::start(repo_routes("fix.patch.toml"));
        srv.transport().repo(&a).unwrap();
        assert_eq!(*srv.auth.lock().unwrap(), [String::new()]);
    }

    /// A repository holding a `.patch2.toml` file downloads too: the core takes both
    /// suffixes, and this transport used to refuse the second one's path.
    #[test]
    fn download_over_http_takes_a_patch2_file() {
        let srv = Server::start(repo_routes("fix.patch2.toml"));
        let t = srv.transport();
        let tmp = tempfile::tempdir().unwrap();
        let dirs = AppDirs::under(tmp.path());
        let store = RepoStore::new(&dirs);
        let a = addr();
        let got = core_repo::fetch(&t, &store, &a, &a.key(), None, &[], None, &|| Ok(())).unwrap();
        let Fetched::Stored { pin, .. } = got else {
            panic!("{got:?}")
        };
        let set = core_repo::load_set(&store.open(&a.key(), &pin).unwrap()).unwrap();
        assert_eq!(set.patches.len(), 1);
        assert!(srv.seen().iter().any(|(p, api)| {
            !api && *p == format!("/raw/someorg/their-patches/{C}/patches/fix.patch2.toml")
        }));
    }

    /// A private repo's token never follows a redirect: a 302 (or 301, 307, 308) to another
    /// host is "repository moved", and that host is never asked; GitHub's refusals name the
    /// token without repeating it.
    #[test]
    fn a_token_is_never_sent_across_a_redirect_and_never_echoed() {
        let secret = format!("github_pat_{}", "Rd9_".repeat(20));
        let elsewhere = Server::start(BTreeMap::new());
        let r = "/api/repos/someorg/their-patches";
        for status in [301, 302, 307, 308] {
            let srv = Server::start(BTreeMap::from([(
                r.to_string(),
                (
                    status,
                    vec![(
                        "Location".to_string(),
                        format!("{}/api/repos/someorg/their-patches", elsewhere.base),
                    )],
                    Vec::new(),
                ),
            )]));
            let mut t = srv.transport();
            t.auth = Some((addr(), RepoToken::parse(&secret).unwrap()));
            let e = t.repo(&addr()).unwrap_err();
            assert!(matches!(&e, RepoError::Moved(_)), "{status}: {e:?}");
            assert_eq!(srv.seen().len(), 1, "{status}");
            assert_eq!(*srv.auth.lock().unwrap(), [format!("Bearer {secret}")]);
        }
        assert!(
            elsewhere.seen().is_empty(),
            "the other host was never asked"
        );
        assert!(elsewhere.auth.lock().unwrap().is_empty());

        for (status, words) in [(401, "refused"), (403, "Read-only"), (404, "not found")] {
            let srv = Server::start(BTreeMap::from([(
                r.to_string(),
                (status, Vec::new(), b"{}".to_vec()),
            )]));
            let mut t = srv.transport();
            t.auth = Some((addr(), RepoToken::parse(&secret).unwrap()));
            let e = t.repo(&addr()).unwrap_err();
            let text = format!("{e} {e:?}");
            assert!(text.contains(words), "{status}: {text}");
            assert!(!text.contains("Rd9_"), "{status}: {text}");
        }
    }

    /// Review fix (7): a transport that holds a token asks nothing but its API host, whatever
    /// address a caller builds.
    #[test]
    fn a_transport_with_a_token_asks_only_its_api_host() {
        let srv = Server::start(repo_routes("fix.patch.toml"));
        let mut t = srv.transport();
        t.auth = Some((
            addr(),
            RepoToken::parse(&format!("github_pat_{}", "Ah4_".repeat(20))).unwrap(),
        ));
        for url in [
            format!("{}/raw/someorg/their-patches/{C}/patch-repo.toml", srv.base),
            format!("{}/api.evil/x", srv.base),
            "http://127.0.0.1:9/api/repos/someorg/their-patches".to_string(),
        ] {
            for ask in [None, Some(Ask::Json), Some(Ask::RawFile)] {
                let e = t.get(&url, 100, ask).unwrap_err();
                assert!(matches!(&e, RepoError::Refused(_)), "{url}: {e:?}");
                assert!(!format!("{e:?}").contains("Ah4_"));
            }
        }
        assert!(srv.seen().is_empty(), "nothing was asked");
    }

    #[test]
    fn redirects_and_rate_limits_are_errors() {
        let r = "/api/repos/someorg/their-patches";
        let srv = Server::start(BTreeMap::from([(
            r.to_string(),
            (
                301,
                vec![(
                    "Location".to_string(),
                    "https://api.github.com/repositories/1".to_string(),
                )],
                Vec::new(),
            ),
        )]));
        let e = srv.transport().repo(&addr()).unwrap_err();
        assert!(
            matches!(&e, RepoError::Moved(m) if m == "repository moved"),
            "{e:?}"
        );
        assert_eq!(srv.seen().len(), 1, "the redirect was not followed");

        let srv = Server::start(BTreeMap::from([(
            r.to_string(),
            (
                403,
                vec![
                    ("x-ratelimit-remaining".to_string(), "0".to_string()),
                    ("x-ratelimit-reset".to_string(), "1800000000".to_string()),
                ],
                b"{}".to_vec(),
            ),
        )]));
        let e = srv.transport().repo(&addr()).unwrap_err();
        assert!(
            matches!(
                e,
                RepoError::RateLimited {
                    reset: Some(1_800_000_000)
                }
            ),
            "{e:?}"
        );
        let e = srv.transport().head_commit(&addr()).unwrap_err();
        assert!(matches!(e, RepoError::NotFound(_)), "{e:?}");
    }

    #[test]
    fn oversized_answers_and_nested_names_are_refused() {
        let r = "/api/repos/someorg/their-patches";
        let raw = format!("/raw/someorg/their-patches/{C}/patch-repo.toml");
        let nested = serde_json::json!({ "tree": [
            { "path": "patches/x.patch.toml", "mode": "100644", "type": "blob", "sha": P, "size": 1 },
        ]});
        let srv = Server::start(BTreeMap::from([
            (raw.clone(), ok(vec![b'a'; 11])),
            (format!("{r}/git/trees/{C}"), ok(nested.to_string())),
        ]));
        let t = srv.transport();
        let e = t.file(&addr(), C, REPO_TOML, 10).unwrap_err();
        assert!(matches!(e, RepoError::Refused(_)), "{e:?}");
        assert_eq!(t.file(&addr(), C, REPO_TOML, 11).unwrap().len(), 11);
        let e = t.tree(&addr(), C).unwrap_err();
        assert!(matches!(e, RepoError::Refused(_)), "{e:?}");
        // A bad part is refused before any request.
        let before = srv.seen().len();
        assert!(t.file(&addr(), C, "README.md", 10).is_err());
        assert!(t.tree(&addr(), "HEAD").is_err());
        assert_eq!(srv.seen().len(), before);
    }

    /// Real network: `commits/HEAD` names the default branch's newest commit (checked on
    /// the public dumps repo), and the official patch repo answers with its compiled-in id.
    #[test]
    #[ignore = "network"]
    fn github_answers() {
        let t = GitHubPatchRepos::new();
        let dumps = RepoAddr::parse("https://github.com/voidput/sc-gamedata-dumps").unwrap();
        let info = t.repo(&dumps).unwrap();
        assert!(info.id > 0);
        let head = t.head_commit(&dumps).unwrap();
        assert_eq!(head.sha.len(), 40);
        assert!(!head.date.is_empty());
        let root = t.tree(&dumps, &head.sha).unwrap();
        assert!(!root.items.is_empty());
        // The official repo is public and has the id compiled into the app.
        let i = t.repo(&RepoAddr::official()).unwrap();
        assert_eq!(
            i.full_name.to_ascii_lowercase(),
            "voidput/starorg-codex-patches"
        );
        assert_eq!(
            Some(i.id),
            starorg_core::source::patch_repo::OFFICIAL_REPO_ID
        );
    }
}
