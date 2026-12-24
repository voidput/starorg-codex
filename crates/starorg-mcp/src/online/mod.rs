//! Standalone mode (`starorg-codex mcp --online`): game data from the published dumps
//! (`voidput/sc-gamedata-dumps`) on a machine without a game install. Spec:
//! `docs/plans/specs/mcp-standalone.md`.
//!
//! Network only through [`DumpTransport`] (and the other transports of this module), built by
//! the caller only when `--online` is given: without it nothing here is ever asked.

pub mod marketplace;
pub mod uex;
pub mod wiki;

use crate::store::ChannelSource;
use starorg_core::source::dump::{self, DumpTransport, ReleaseInfo, is_build_tag};
use std::path::PathBuf;

/// One published dump build.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct PublishedBuild {
    /// The tag: the game build (`4.10.201.48085`).
    pub build: String,
    /// `LIVE`, `PTU`, ... from the release, when it says.
    pub channel: Option<String>,
    pub title: String,
    pub published: Option<String>,
}

/// The dump builds, newest first (GitHub's order), revision tags (`<build>-r<n>`) left out:
/// they belong to their build.
pub fn published_builds(releases: &[ReleaseInfo]) -> Vec<PublishedBuild> {
    releases
        .iter()
        .filter(|r| is_build_tag(&r.tag))
        .map(|r| PublishedBuild {
            build: r.tag.clone(),
            channel: dump::release_channel(r).map(|c| c.to_ascii_uppercase()),
            title: r.title.clone(),
            published: r.published.clone(),
        })
        .collect()
}

/// The newest build of each channel, in the order the channels first appear (newest
/// release first). A release with no channel word is not a channel's.
pub fn newest_per_channel(builds: &[PublishedBuild]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for b in builds {
        if let Some(c) = &b.channel
            && !out.iter().any(|(have, _)| have == c)
        {
            out.push((c.clone(), b.build.clone()));
        }
    }
    out
}

/// A dump-only channel for a published build: no install, no `Data.p4k`.
pub fn dump_channel(name: &str, build: &str) -> ChannelSource {
    ChannelSource {
        name: name.to_string(),
        p4k: PathBuf::new(),
        build: Some(build.to_string()),
        dir: PathBuf::new(),
        data_dir: None,
        dump_only: true,
    }
}

/// The dump-only channels of the newest published builds, LIVE first when there is one.
pub fn dump_channels(transport: &dyn DumpTransport) -> Result<Vec<ChannelSource>, String> {
    Ok(channel_builds(transport)?
        .into_iter()
        .map(|(c, b)| dump_channel(&c, &b))
        .collect())
}

/// `(channel, build)` of the newest published builds, LIVE first.
fn channel_builds(transport: &dyn DumpTransport) -> Result<Vec<(String, String)>, String> {
    let releases = transport
        .releases()
        .map_err(|e| format!("listing the published dumps: {e}"))?;
    let mut newest = newest_per_channel(&published_builds(&releases));
    newest.sort_by_key(|(c, _)| c != "LIVE");
    if newest.is_empty() {
        return Err("no published dump names a channel".into());
    }
    Ok(newest)
}

/// How long a listing one process saved is used by the next without asking GitHub. A
/// gateway starts a server per session, and GitHub allows an address about 60 unsigned API
/// calls an hour.
pub const LISTING_TTL: std::time::Duration = std::time::Duration::from_secs(600);

/// The saved listing: when it was asked and its `(channel, build)` pairs.
#[derive(serde::Serialize, serde::Deserialize)]
struct SavedListing {
    at: u64,
    channels: Vec<(String, String)>,
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// [`dump_channels`] through a listing saved in `file`: a listing younger than
/// [`LISTING_TTL`] is used as it is; else GitHub is asked (the API, then `second`, the
/// releases feed) and the answer saved. When neither answers (a rate limit, no network), a
/// saved listing of any age is used, with a line on stderr, so a server still starts. Only
/// with no saved listing is that an error.
pub fn dump_channels_saved(
    transport: &dyn DumpTransport,
    second: &dyn Fn() -> Result<Vec<ReleaseInfo>, String>,
    file: &std::path::Path,
) -> Result<Vec<ChannelSource>, String> {
    dump_channels_saved_at(transport, second, file, now_secs())
}

fn dump_channels_saved_at(
    transport: &dyn DumpTransport,
    second: &dyn Fn() -> Result<Vec<ReleaseInfo>, String>,
    file: &std::path::Path,
    now: u64,
) -> Result<Vec<ChannelSource>, String> {
    let saved: Option<SavedListing> = std::fs::read(file)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .filter(|l: &SavedListing| !l.channels.is_empty());
    let to_channels = |pairs: &[(String, String)]| {
        pairs
            .iter()
            .map(|(c, b)| dump_channel(c, b))
            .collect::<Vec<_>>()
    };
    if let Some(l) = &saved
        && now.saturating_sub(l.at) < LISTING_TTL.as_secs()
    {
        return Ok(to_channels(&l.channels));
    }
    // The API first; when it refuses, the second source (the releases feed) before a stale
    // saved listing.
    let listed = channel_builds(transport).or_else(|e| {
        let releases = second().map_err(|e2| format!("{e}; the releases feed: {e2}"))?;
        let mut newest = newest_per_channel(&published_builds(&releases));
        newest.sort_by_key(|(c, _)| c != "LIVE");
        if newest.is_empty() {
            return Err(format!("{e}; the releases feed names no channel"));
        }
        Ok(newest)
    });
    match listed {
        Ok(pairs) => {
            let listing = SavedListing {
                at: now,
                channels: pairs.clone(),
            };
            if let (Some(dir), Ok(bytes)) = (file.parent(), serde_json::to_vec(&listing)) {
                // Written beside and renamed: a server starting at the same time reads a
                // whole file or none.
                let tmp = dir.join(format!(".{}.{}", std::process::id(), now));
                let _ = std::fs::create_dir_all(dir)
                    .and_then(|_| std::fs::write(&tmp, bytes))
                    .and_then(|_| std::fs::rename(&tmp, file));
                let _ = std::fs::remove_file(&tmp);
            }
            Ok(to_channels(&pairs))
        }
        Err(e) => match saved {
            Some(l) => {
                eprintln!(
                    "starorg-codex mcp: {e}; using the listing saved {} min ago",
                    now.saturating_sub(l.at) / 60
                );
                Ok(to_channels(&l.channels))
            }
            None => Err(e),
        },
    }
}

/// The published dump builds, asked at most every [`BUILDS_TTL`] (the `builds` tool and a
/// `diff` to a build not cached here).
pub trait Published: Send + Sync {
    fn builds(&self) -> Result<Vec<PublishedBuild>, String>;
}

/// How long a list of published builds is reused before GitHub is asked again.
pub const BUILDS_TTL: std::time::Duration = std::time::Duration::from_secs(600);

/// [`Published`] over a [`DumpTransport`], with the list kept for [`BUILDS_TTL`].
pub struct ReleaseList<T: DumpTransport + Send + Sync> {
    transport: T,
    cached: std::sync::Mutex<Option<(std::time::Instant, Vec<PublishedBuild>)>>,
}

impl<T: DumpTransport + Send + Sync> ReleaseList<T> {
    pub fn new(transport: T) -> Self {
        Self {
            transport,
            cached: std::sync::Mutex::new(None),
        }
    }
}

impl<T: DumpTransport + Send + Sync> Published for ReleaseList<T> {
    fn builds(&self) -> Result<Vec<PublishedBuild>, String> {
        let mut g = self.cached.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, b)) = g.as_ref()
            && at.elapsed() < BUILDS_TTL
        {
            return Ok(b.clone());
        }
        let r = self
            .transport
            .releases()
            .map_err(|e| format!("listing the published dumps: {e}"))?;
        let b = published_builds(&r);
        *g = Some((std::time::Instant::now(), b.clone()));
        Ok(b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rel(tag: &str, title: &str) -> ReleaseInfo {
        ReleaseInfo {
            tag: tag.into(),
            title: title.into(),
            body: String::new(),
            published: None,
        }
    }

    /// Lists one LIVE release, or refuses like a rate limit; counts the listings asked.
    struct Lister {
        up: bool,
        asked: std::cell::Cell<usize>,
    }

    impl DumpTransport for Lister {
        fn releases(&self) -> Result<Vec<ReleaseInfo>, starorg_core::source::SourceError> {
            self.asked.set(self.asked.get() + 1);
            if self.up {
                Ok(vec![rel("5.0.205.51942", "5.0.0 LIVE (5.0.205.51942)")])
            } else {
                Err(starorg_core::source::SourceError::Check("HTTP 403".into()))
            }
        }
        fn release(
            &self,
            _: &str,
        ) -> Result<Option<ReleaseInfo>, starorg_core::source::SourceError> {
            unreachable!()
        }
        fn tag_commit(&self, _: &str) -> Result<String, starorg_core::source::SourceError> {
            unreachable!()
        }
        fn tree(&self, _: &str) -> Result<Vec<dump::TreeEntry>, starorg_core::source::SourceError> {
            unreachable!()
        }
        fn file(
            &self,
            _: &str,
            _: &str,
            _: u64,
        ) -> Result<Vec<u8>, starorg_core::source::SourceError> {
            unreachable!()
        }
    }

    #[test]
    fn a_saved_listing_spares_github_and_outlasts_a_refusal() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("online").join("dump-channels.json");
        let up = Lister {
            up: true,
            asked: 0.into(),
        };
        let down = Lister {
            up: false,
            asked: 0.into(),
        };
        let no_feed = || Err::<Vec<ReleaseInfo>, String>("HTTP 429".into());
        let feed = || Ok(vec![rel("5.0.205.26720", "5.0.0 PTU (5.0.205.26720)")]);
        // Nothing saved, the API and the feed refuse: an error, as before.
        assert!(dump_channels_saved_at(&down, &no_feed, &file, 1000).is_err());
        // The API refuses, the feed answers.
        let other = dir.path().join("other.json");
        let c = dump_channels_saved_at(&down, &feed, &other, 1000).unwrap();
        assert_eq!(c[0].name, "PTU");
        // Asked once and saved; a second server within the TTL does not ask.
        let c = dump_channels_saved_at(&up, &no_feed, &file, 1000).unwrap();
        assert_eq!(
            (c[0].name.as_str(), c[0].build.as_deref()),
            ("LIVE", Some("5.0.205.51942"))
        );
        dump_channels_saved_at(&up, &no_feed, &file, 1000 + 60).unwrap();
        assert_eq!(up.asked.get(), 1);
        // Past the TTL GitHub is asked; when both refuse, the saved listing still serves.
        let late = 1000 + LISTING_TTL.as_secs() + 1;
        let c = dump_channels_saved_at(&down, &no_feed, &file, late).unwrap();
        assert_eq!(c[0].build.as_deref(), Some("5.0.205.51942"));
        assert_eq!(down.asked.get(), 3);
    }

    #[test]
    fn the_newest_build_of_each_channel() {
        let r = [
            rel("5.0.202.46035-r4", "5.0.0 PTU (5.0.202.46035) r4"),
            rel("5.0.202.46035", "5.0.0 PTU (5.0.202.46035)"),
            rel("4.10.201.48085", "4.10.0 LIVE (4.10.201.48085)"),
            rel("5.0.202.35026", "5.0.0 PTU (5.0.202.35026)"),
            rel("4.10.200.58746", "4.10.0 LIVE (4.10.200.58746)"),
            rel("notes", "Read me"),
        ];
        let b = published_builds(&r);
        assert_eq!(b.len(), 4, "revision tags and other tags are not builds");
        assert_eq!(
            newest_per_channel(&b),
            [
                ("PTU".to_string(), "5.0.202.46035".to_string()),
                ("LIVE".to_string(), "4.10.201.48085".to_string())
            ]
        );
        let ch = dump_channel("LIVE", "4.10.201.48085");
        assert!(ch.dump_only && ch.p4k.as_os_str().is_empty());
    }
}
