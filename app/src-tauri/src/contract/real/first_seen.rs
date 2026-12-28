//! "Added in" for the Blueprints page (spec first-seen-version): the published first-seen
//! index and this install's own record, merged by `starorg_core::first_seen`.
//!
//! - The index is downloaded only while Settings -> Game -> "Download prebuilt game data" is
//!   on (`[data] prebuilt_dumps`, the same switch as the prebuilt datasets): about once a
//!   day (an hour after a failure), in the background, never while a screen waits. While it
//!   runs the finder answer says so (`added_refreshing`) and the page asks again shortly, so
//!   a new copy shows without leaving the page. Off: it is neither fetched nor used, and the
//!   cached copy stays where it is.
//! - The local record is written whenever this app reads a build's game data, once per build
//!   and channel per run. It stays on this computer.

use super::RealBackend;
use starorg_core::build::BuildInfo;
use starorg_core::config;
use starorg_core::discovery::Channel;
use starorg_core::first_seen::{self, FirstSeen, Kind, Local, LocalBuild};
use starorg_core::fsutil;
use starorg_core::model::GameData;
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// The refresh in flight and the builds already noted this run.
#[derive(Default)]
pub(super) struct FirstSeenHost {
    refreshing: Arc<AtomicBool>,
    /// (channel, build) recorded in the local file this run; held while it is written.
    noted: Mutex<HashSet<(String, String)>>,
}

/// The local build of some game data (else of the channel's build manifest): `Data.Version`,
/// the branch's short version, the channel.
pub(super) fn local_build(
    channel: &str,
    gd: &GameData,
    manifest: Option<&BuildInfo>,
) -> Option<LocalBuild> {
    let b = gd.build.as_ref().or(manifest)?;
    Some(LocalBuild {
        build: b.version.clone(),
        version: b
            .game_version
            .as_ref()
            .map(|v| format!("{}.{}", v.major, v.minor))
            .or_else(|| first_seen::short_version(&b.version)),
        channel: channel.to_ascii_uppercase(),
    })
}

impl RealBackend {
    /// What is known now: the cached index while the switch is on, and the local record.
    /// Starts a background refresh of the index when one is due; never waits for it.
    pub(super) fn first_seen(&self) -> FirstSeen {
        let on = config::prebuilt_dumps(&self.config());
        if on {
            self.first_seen_refresh();
        }
        FirstSeen {
            index: if on {
                first_seen::cached_index(self.dirs())
            } else {
                None
            },
            local: Local::load(&first_seen::local_path(self.dirs())),
        }
    }

    /// A download of the index is in flight (the page asks again shortly: the answer it has
    /// was built without it).
    pub(super) fn first_seen_refreshing(&self) -> bool {
        self.first_seen.refreshing.load(Ordering::Acquire)
    }

    fn first_seen_refresh(&self) {
        let dirs = self.dirs().clone();
        if !first_seen::due(&dirs, fsutil::unix_now()) {
            return;
        }
        let Some(t) = self.cfg.source.first_seen_transport() else {
            return;
        };
        let flag = self.first_seen.refreshing.clone();
        if flag.swap(true, Ordering::AcqRel) {
            return;
        }
        let spawned = std::thread::Builder::new()
            .name("first-seen".into())
            .spawn(move || {
                let _ = first_seen::refresh(&dirs, t.as_ref(), fsutil::unix_now());
                flag.store(false, Ordering::Release);
            });
        if spawned.is_err() {
            self.first_seen.refreshing.store(false, Ordering::Release);
        }
    }

    /// Note the blueprint and contract ids of a build this app just read (local tracking).
    pub(super) fn note_seen(&self, ch: &Channel, gd: &GameData) {
        let Some(build) = local_build(&ch.name, gd, ch.build.as_ref()) else {
            return;
        };
        let mut noted = self
            .first_seen
            .noted
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let key = (build.channel.clone(), build.build.clone());
        if noted.contains(&key) {
            return;
        }
        let path = first_seen::local_path(self.dirs());
        let mut local = Local::load(&path);
        let mut changed = false;
        if !gd.blueprints.is_empty() {
            changed |= local.record(
                Kind::Blueprints,
                &build,
                // The finder's key: the record id, else its short name.
                gd.blueprints.iter().map(|b| {
                    if b.id.is_empty() {
                        b.short_name()
                    } else {
                        b.id.as_str()
                    }
                }),
            );
        }
        if !gd.contracts.is_empty() {
            changed |= local.record(
                Kind::Contracts,
                &build,
                gd.contracts.iter().map(|c| c.id.as_str()),
            );
        }
        if !changed || local.save(&path).is_ok() {
            noted.insert(key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use starorg_core::build::GameVersion;

    #[test]
    fn local_build_takes_the_branch_version() {
        let mut gd = GameData::default();
        assert!(local_build("LIVE", &gd, None).is_none());
        let b = BuildInfo {
            branch: "sc-alpha-5.0.0".into(),
            game_version: Some(GameVersion {
                major: 5,
                minor: 0,
                patch: 0,
            }),
            change: Some(1),
            version: "1.0.191.5".into(),
        };
        let from_manifest = local_build("LIVE", &gd, Some(&b)).unwrap();
        assert_eq!(from_manifest.build, "1.0.191.5");
        gd.build = Some(b);
        let b = local_build("ptu", &gd, None).unwrap();
        assert_eq!(
            (b.build.as_str(), b.version.as_deref(), b.channel.as_str()),
            ("1.0.191.5", Some("5.0"), "PTU")
        );
    }
}
