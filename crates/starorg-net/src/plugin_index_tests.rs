//! Plugin index and package download tests against loopback servers (task S5, section 16 of
//! `docs/plans/specs/plugin-sandbox.md`). No real network; made-up values only.

use super::*;
use crate::test_server::{Answer, Server};
use starorg_core::source::plugin_index::{
    INDEX_PATH, IndexId, IndexState, MAX_INDEX_BYTES, PluginState, RELAY_SOURCE, ReasonCode,
    read_index,
};
use std::collections::BTreeMap;

const C: &str = "0123456789abcdef0123456789abcdef01234567";
const SHA: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const REPO_ID: u64 = 4242;
const NOW: u64 = 1_800_000_000;

fn ok(body: impl Into<Vec<u8>>) -> Answer {
    (200, Vec::new(), body.into())
}

fn relay() -> IndexId {
    IndexId::parse("tools.starorg.relay").unwrap()
}

fn addr() -> RepoAddr {
    starorg_core::source::plugin_index::index_addr()
}

fn index_body(block: u64) -> Vec<u8> {
    serde_json::json!({
        "format": 1,
        "plugins": [{ "id": "tools.starorg.relay", "versions": [
            { "version": "1.0.0", "sha256": SHA, "size": 1000, "key_id": "0123456789ABCDEF",
              "min_app": "2.3.0", "yanked": false }
        ]}],
        "blocked": [{ "block": block, "plugin": "tools.starorg.relay", "versions": "all",
                      "reason": "security", "date": "2026-12-28" }],
    })
    .to_string()
    .into_bytes()
}

/// The index repository with `index` as its `index.json`, answering with `id`.
fn index_routes(id: u64, index: Vec<u8>) -> BTreeMap<String, Answer> {
    let r = "/api/repos/voidput/starorg-codex-plugins";
    BTreeMap::from([
        (
            r.to_string(),
            ok(format!(
                r#"{{"id": {id}, "full_name": "voidput/starorg-codex-plugins"}}"#
            )),
        ),
        (
            format!("{r}/commits/HEAD"),
            ok(format!(
                r#"{{"sha": "{C}", "commit": {{"committer": {{"date": "2026-12-28T09:00:00Z"}}}}}}"#
            )),
        ),
        (
            format!("/raw/voidput/starorg-codex-plugins/{C}/{INDEX_PATH}"),
            ok(index),
        ),
    ])
}

fn transport(srv: &Server) -> GitHubPluginIndex {
    GitHubPluginIndex::with_hosts(&format!("{}/api", srv.base), &format!("{}/raw", srv.base))
}

/// A state that has seen block 1 an hour ago, saved below `dir`.
fn seen_state(dir: &std::path::Path) -> IndexState {
    let srv = Server::start(index_routes(REPO_ID, index_body(1)));
    let read = read_index(
        &transport(&srv),
        &addr(),
        Some(REPO_ID),
        &[relay()],
        &|| Ok(()),
    )
    .unwrap();
    let mut st = IndexState::default();
    st.take_index(&read.index, NOW - 3600).unwrap();
    st.save(dir).unwrap();
    st
}

/// One read that fails: the caller records the failure and nothing else; the stored blocks,
/// statements and the last good read stay.
fn failing_read_keeps_state(routes: BTreeMap<String, Answer>, want: impl Fn(&RepoError) -> bool) {
    let tmp = tempfile::tempdir().unwrap();
    let before = seen_state(tmp.path());
    let srv = Server::start(routes);
    let e = read_index(
        &transport(&srv),
        &addr(),
        Some(REPO_ID),
        &[relay()],
        &|| Ok(()),
    )
    .unwrap_err();
    assert!(want(&e), "{e:?}");
    let mut st = IndexState::load(tmp.path()).unwrap();
    st.record_failure(NOW);
    st.save(tmp.path()).unwrap();
    let st = IndexState::load(tmp.path()).unwrap();
    assert_eq!(st.blocks(), before.blocks());
    assert_eq!(st.last_good_read, before.last_good_read);
    assert_eq!(st.last_failed_read, Some(NOW));
    assert_eq!(
        st.state(
            &relay(),
            starorg_core::source::plugin_index::IndexVersion::new(1, 0, 0),
            NOW,
            st.last_good_read
        ),
        PluginState::Blocked {
            reason: ReasonCode::Security
        }
    );
}

#[test]
fn the_index_is_read_from_the_pinned_repository_only() {
    let srv = Server::start(index_routes(REPO_ID, index_body(3)));
    let read = read_index(
        &transport(&srv),
        &addr(),
        Some(REPO_ID),
        &[relay()],
        &|| Ok(()),
    )
    .unwrap();
    assert_eq!(read.repo_id, REPO_ID);
    assert_eq!(read.index.blocked.len(), 1);
    assert!(read.statements.is_empty());
    let r = "/api/repos/voidput/starorg-codex-plugins";
    let raw = format!("/raw/voidput/starorg-codex-plugins/{C}");
    assert_eq!(
        srv.seen(),
        [
            (r.to_string(), false),
            (format!("{r}/commits/HEAD"), false),
            (format!("{raw}/index.json"), false),
            (format!("{raw}/statement/tools.starorg.relay.json"), false),
        ]
    );
    // Any other path is refused before a request.
    let before = srv.seen().len();
    let t = transport(&srv);
    for p in [
        "patch-repo.toml",
        "statement/x.json",
        "../index.json",
        "index.json?x=1",
    ] {
        assert!(
            matches!(t.file(&addr(), C, p, 10), Err(RepoError::Refused(_))),
            "{p}"
        );
    }
    assert!(t.file(&addr(), "HEAD", INDEX_PATH, 10).is_err());
    assert_eq!(srv.seen().len(), before);
}

/// Section 16: an index above the cap is refused and the old state kept.
#[test]
fn index_too_big() {
    let mut big = index_body(2);
    big.pop();
    big.extend(std::iter::repeat_n(b' ', MAX_INDEX_BYTES as usize));
    big.push(b'}');
    assert!(big.len() as u64 > MAX_INDEX_BYTES);
    failing_read_keeps_state(index_routes(REPO_ID, big), |e| {
        matches!(e, RepoError::Refused(_))
    });
}

/// Section 16: an index that is not JSON of the format is refused and the old state kept.
#[test]
fn index_bad_json() {
    for body in [
        b"{".to_vec(),
        b"<html>moved</html>".to_vec(),
        br#"{"format": 1, "plugins": [], "blocked": [{"block": 2}]}"#.to_vec(),
        br#"{"format": 2, "plugins": [], "blocked": []}"#.to_vec(),
    ] {
        failing_read_keeps_state(
            index_routes(REPO_ID, body),
            |e| matches!(e, RepoError::Refused(t) if t.starts_with("the plugin index")),
        );
    }
}

/// Section 16: a repository that answers with another id (a renamed or replaced one) is not
/// the index: refused after its record, and the old state kept.
#[test]
fn index_from_another_repo_id() {
    let routes = index_routes(999, index_body(2));
    let srv = Server::start(routes.clone());
    let e = read_index(
        &transport(&srv),
        &addr(),
        Some(REPO_ID),
        &[relay()],
        &|| Ok(()),
    )
    .unwrap_err();
    assert!(matches!(&e, RepoError::Refused(t) if t == "this is not the plugin index"));
    assert_eq!(srv.seen().len(), 1, "nothing after the repository record");
    failing_read_keeps_state(routes, |e| matches!(e, RepoError::Refused(_)));
    // A redirect from a renamed repository is "moved", not followed.
    let mut moved = index_routes(REPO_ID, index_body(2));
    moved.insert(
        "/api/repos/voidput/starorg-codex-plugins".into(),
        (
            301,
            vec![(
                "Location".into(),
                "https://api.github.com/repositories/1".into(),
            )],
            Vec::new(),
        ),
    );
    failing_read_keeps_state(moved, |e| matches!(e, RepoError::Moved(_)));
}

// ---------------------------------------------------------------------------------------
// The download with one allowed redirect
// ---------------------------------------------------------------------------------------

const RELEASE: &str =
    "/voidput/starorg-codex-relay/releases/download/v1.0.0/tools.starorg.relay-1.0.0.scplugin";

fn loopback(asset: &Server, scheme: &'static str) -> AssetHost {
    let port = asset
        .base
        .rsplit(':')
        .next()
        .and_then(|p| p.parse().ok())
        .unwrap();
    AssetHost {
        scheme,
        host: "127.0.0.1".into(),
        port: Some(port),
    }
}

fn redirect(to: String) -> Answer {
    (302, vec![("Location".into(), to)], Vec::new())
}

#[test]
fn download_follows_the_one_allowed_redirect() {
    let asset = Server::start(BTreeMap::from([("/assets/1".to_string(), ok(&b"PKG"[..]))]));
    let gh = Server::start(BTreeMap::from([(
        RELEASE.to_string(),
        redirect(format!("{}/assets/1?sig=abc&exp=1", asset.base)),
    )]));
    let d = PackageDownload::with_hosts(&gh.base, loopback(&asset, "http"));
    let url = format!("{}{RELEASE}", gh.base);
    assert_eq!(d.download(&url, 3).unwrap(), b"PKG");
    // No credentials anywhere.
    assert_eq!(gh.seen(), [(RELEASE.to_string(), false)]);
    assert_eq!(asset.seen(), [("/assets/1".to_string(), false)]);
    // The size cap: one byte less is refused.
    assert_eq!(d.download(&url, 2), Err(DownloadError::TooBig));
    // A direct answer from github.com is taken too (no redirect is not two).
    let direct = Server::start(BTreeMap::from([(RELEASE.to_string(), ok(&b"PKG"[..]))]));
    let d = PackageDownload::with_hosts(&direct.base, loopback(&asset, "http"));
    assert_eq!(
        d.download(&format!("{}{RELEASE}", direct.base), 10)
            .unwrap(),
        b"PKG"
    );
    // An address that is not the github host is refused unsent.
    let before = gh.seen().len();
    let d = PackageDownload::with_hosts(&gh.base, loopback(&asset, "http"));
    for bad in [
        asset.base.clone() + "/assets/1",
        format!("{}evil{RELEASE}", gh.base),
        format!("{}{RELEASE} x", gh.base),
    ] {
        assert_eq!(d.download(&bad, 10), Err(DownloadError::NotGitHub), "{bad}");
    }
    assert_eq!(gh.seen().len(), before);
    // The real address the core builds is on github.com.
    let real = RELAY_SOURCE.package_url(starorg_core::source::plugin_index::IndexVersion::new(
        1, 0, 0,
    ));
    assert_eq!(format!("{GITHUB}{RELEASE}"), real);
}

/// Section 16: a redirect to any host but the asset host is refused, and that host never asked.
#[test]
fn redirect_to_another_host() {
    let asset = Server::start(BTreeMap::from([("/assets/1".to_string(), ok(&b"PKG"[..]))]));
    let other = Server::start(BTreeMap::from([("/assets/1".to_string(), ok(&b"BAD"[..]))]));
    let gh = Server::start(BTreeMap::from([(
        RELEASE.to_string(),
        redirect(format!("{}/assets/1", other.base)),
    )]));
    let d = PackageDownload::with_hosts(&gh.base, loopback(&asset, "http"));
    assert_eq!(
        d.download(&format!("{}{RELEASE}", gh.base), 10),
        Err(DownloadError::RedirectToAnotherHost)
    );
    assert!(other.seen().is_empty());
    assert!(asset.seen().is_empty());
    // The rule on the real host names.
    let real = AssetHost::github();
    assert!(
        check_redirect(
            "https://release-assets.githubusercontent.com/x?sig=1",
            &real
        )
        .is_ok()
    );
    assert!(check_redirect("HTTPS://Release-Assets.GitHubUserContent.com:443/x", &real).is_ok());
    for (bad, want) in [
        (
            "https://evil.invalid/x",
            DownloadError::RedirectToAnotherHost,
        ),
        (
            "https://release-assets.githubusercontent.com.evil.invalid/x",
            DownloadError::RedirectToAnotherHost,
        ),
        (
            "https://objects.githubusercontent.com/x",
            DownloadError::RedirectToAnotherHost,
        ),
        ("https://github.com/x", DownloadError::RedirectToAnotherHost),
        (
            "https://release-assets.githubusercontent.com:8443/x",
            DownloadError::RedirectToAnotherHost,
        ),
        (
            "https://user:pw@release-assets.githubusercontent.com/x",
            DownloadError::RedirectWithCredentials,
        ),
        (
            "https://evil.invalid@release-assets.githubusercontent.com/x",
            DownloadError::RedirectWithCredentials,
        ),
        ("/x", DownloadError::BadRedirect),
        (
            "//release-assets.githubusercontent.com/x",
            DownloadError::BadRedirect,
        ),
        (
            "https://release-assets.githubusercontent.com",
            DownloadError::BadRedirect,
        ),
        (
            "https://release-assets.githubusercontent.com?x=1",
            DownloadError::BadRedirect,
        ),
        (
            "ftp://release-assets.githubusercontent.com/x",
            DownloadError::BadRedirect,
        ),
        (
            "https://release-assets.githubusercontent.com/a b",
            DownloadError::BadRedirect,
        ),
        ("", DownloadError::BadRedirect),
    ] {
        assert_eq!(check_redirect(bad, &real), Err(want), "{bad}");
    }
}

/// Section 16: a second redirect is refused, even to the asset host, and not followed.
#[test]
fn two_redirects() {
    let asset = Server::start(BTreeMap::from([
        (
            "/assets/1".to_string(),
            redirect("http://127.0.0.1:9/assets/2".into()),
        ),
        ("/assets/2".to_string(), ok(&b"PKG"[..])),
    ]));
    // The second redirect points back at the asset server itself.
    let again = format!("{}/assets/2", asset.base);
    let asset2 = Server::start(BTreeMap::from([
        ("/assets/1".to_string(), redirect(again.clone())),
        ("/assets/2".to_string(), ok(&b"PKG"[..])),
    ]));
    for srv in [&asset, &asset2] {
        let gh = Server::start(BTreeMap::from([(
            RELEASE.to_string(),
            redirect(format!("{}/assets/1", srv.base)),
        )]));
        let d = PackageDownload::with_hosts(&gh.base, loopback(srv, "http"));
        assert_eq!(
            d.download(&format!("{}{RELEASE}", gh.base), 10),
            Err(DownloadError::TwoRedirects)
        );
        assert_eq!(srv.seen(), [("/assets/1".to_string(), false)]);
    }
    // ureq follows none by itself: a redirect from github.com to github.com is one redirect to
    // another host, refused.
    let gh = Server::start(BTreeMap::from([(
        RELEASE.to_string(),
        // (http here: the loopback asset host speaks http)
        redirect("http://github.com/elsewhere".into()),
    )]));
    let d = PackageDownload::with_hosts(&gh.base, loopback(&asset2, "http"));
    assert_eq!(
        d.download(&format!("{}{RELEASE}", gh.base), 10),
        Err(DownloadError::RedirectToAnotherHost)
    );
}

/// Section 16: a redirect to `http` is refused before the request.
#[test]
fn redirect_to_http() {
    let asset = Server::start(BTreeMap::from([("/assets/1".to_string(), ok(&b"PKG"[..]))]));
    let gh = Server::start(BTreeMap::from([(
        RELEASE.to_string(),
        redirect(format!("{}/assets/1", asset.base)),
    )]));
    // The asset host must be https; the loopback server speaks http.
    let d = PackageDownload::with_hosts(&gh.base, loopback(&asset, "https"));
    assert_eq!(
        d.download(&format!("{}{RELEASE}", gh.base), 10),
        Err(DownloadError::RedirectNotHttps)
    );
    assert!(asset.seen().is_empty());
    assert_eq!(
        check_redirect(
            "http://release-assets.githubusercontent.com/x",
            &AssetHost::github()
        ),
        Err(DownloadError::RedirectNotHttps)
    );
    // Error texts never hold the address.
    for e in [
        DownloadError::RedirectNotHttps,
        DownloadError::RedirectToAnotherHost,
        DownloadError::TwoRedirects,
    ] {
        assert!(!e.to_string().contains("127.0.0.1"));
    }
}

#[test]
fn other_statuses_are_errors() {
    let gh = Server::start(BTreeMap::new());
    let d = PackageDownload::with_hosts(&gh.base, AssetHost::github());
    assert_eq!(
        d.download(&format!("{}{RELEASE}", gh.base), 10),
        Err(DownloadError::Status(404))
    );
    let gh = Server::start(BTreeMap::from([(
        RELEASE.to_string(),
        (302, Vec::new(), Vec::new()),
    )]));
    let d = PackageDownload::with_hosts(&gh.base, AssetHost::github());
    assert_eq!(
        d.download(&format!("{}{RELEASE}", gh.base), 10),
        Err(DownloadError::BadRedirect)
    );
}
