//! Standalone mode (`starorg-codex mcp --online`): game data from the published dumps
//! (`voidput/sc-gamedata-dumps`) on a machine without a game install. Spec:
//! `docs/plans/specs/mcp-standalone.md`.
//!
//! Network only through [`DumpTransport`] (and the other transports of this module), built by
//! the caller only when `--online` is given: without it nothing here is ever asked.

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
    let releases = transport
        .releases()
        .map_err(|e| format!("listing the published dumps: {e}"))?;
    let mut newest = newest_per_channel(&published_builds(&releases));
    newest.sort_by_key(|(c, _)| c != "LIVE");
    if newest.is_empty() {
        return Err("no published dump names a channel".into());
    }
    Ok(newest
        .into_iter()
        .map(|(c, b)| dump_channel(&c, &b))
        .collect())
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
