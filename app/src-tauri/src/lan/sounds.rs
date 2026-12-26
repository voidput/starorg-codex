//! The user's own alert sounds on a paired device (docs/plans/specs/alert-sounds.md, "Paired
//! devices"): one route that answers a sound file's bytes, so a device with its own "Sound on
//! this device" on plays what the PC chose for the alert.
//!
//! `POST /api/c/alert_sound` with `{"id"}`: a sound library id (16 hex digits), as an alert's
//! plan carries it. The id travels in the signed body, so it is in no URL. Answered only:
//! - to a paired device, by its signature like every other route (`401`; a removed device's
//!   sessions end at once, and it is asked for again after the file was read);
//! - for a sound that one of the PC's alert or event choices names now, with Notifications not
//!   Off ([`chosen`]). Any other id, a file that is gone or was changed on disk, and one that
//!   does not pass the size and type check are one and the same `404 no_sound`: a device cannot
//!   ask what else is in the library;
//! - at most [`SOUNDS_PER_SECOND`] a second per device (`429`).
//!
//! The answer is the bytes with their media type and nothing else: no name, no path. It is
//! `no-store` (as every answer here): the page keeps a sound in memory only, so nothing stays in
//! the browser of a device that is removed. Nothing is written to Activity or the log. A content
//! pack's sound (`pack:<pack>:<sound>`) is no library id: packs send no bytes to a device.

use super::{Core, body_json, field, lock, unauthorized};
use starorg_core::telemetry::sound_library::{self, SoundFormat};
use starorg_core::telemetry::{AlertSettings, Notifications, sounds::valid_file_id};
use starorg_lan::{Reply, Request};
use std::time::Instant;

pub const SOUND_ROUTE: &str = "/api/c/alert_sound";
/// Sounds one device may fetch in a second (a file is read and checked for each).
pub const SOUNDS_PER_SECOND: usize = 4;

/// Whether a device may have library sound `id`: alerts are on and a choice of the PC plays it.
pub fn chosen(a: &AlertSettings, id: &str) -> bool {
    a.notifications != Notifications::Off && valid_file_id(id) && a.sounds.plays_file(id)
}

/// The media type of a sound that may leave the PC: within the library's size cap, and its
/// bytes are of the format the library says.
fn checked(format: SoundFormat, bytes: &[u8]) -> Option<&'static str> {
    (bytes.len() as u64 <= sound_library::MAX_BYTES && sound_library::sniff(bytes) == Some(format))
        .then(|| format.mime())
}

/// `POST /api/c/alert_sound`.
pub(super) fn sound(core: &Core, req: &Request) -> Reply {
    let (device, sid) = match core.authed(req) {
        Ok(x) => x,
        Err(r) => return r,
    };
    core.page_seen(&sid);
    if !lock(&core.reads).admit(&device, SOUND_ROUTE, SOUNDS_PER_SECOND, Instant::now()) {
        return Reply::error(429, "rate_limited");
    }
    let Some(args) = body_json(req) else {
        return Reply::error(400, "bad_body");
    };
    let id = field(&args, "id");
    if !valid_file_id(id) {
        return Reply::error(400, "bad_body");
    }
    let Some(b) = core.backend() else {
        return Reply::error(503, "unavailable");
    };
    let found = b.telemetry_device_sound(id);
    // Removed on the PC while the file was read.
    if lock(&core.devices).get(&device).is_none() {
        return unauthorized();
    }
    match found.and_then(|(f, bytes)| Some((checked(f, &bytes)?, bytes))) {
        Some((mime, bytes)) => Reply::bytes(200, mime, bytes),
        None => Reply::error(404, "no_sound"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use starorg_core::telemetry::sounds::SoundChoice;

    const ID: &str = "0123456789abcdef";

    #[test]
    fn only_a_sound_a_choice_of_the_pc_plays_is_chosen() {
        let file = || SoundChoice::File { file: ID.into() };
        let mut a = AlertSettings {
            notifications: Notifications::InApp,
            ..AlertSettings::default()
        };
        assert!(!chosen(&a, ID), "in the library at most, not chosen");
        // The stream's own choice is not the device's.
        a.sounds.stream.critical = Some(file());
        assert!(!chosen(&a, ID));
        for set in [
            |a: &mut AlertSettings, c| a.sounds.critical = c,
            |a: &mut AlertSettings, c| {
                a.sounds.rules.insert("hull_half".into(), c);
            },
            |a: &mut AlertSettings, c| {
                a.sounds.events.insert("qt_route".into(), c);
            },
        ] {
            let mut b = a.clone();
            set(&mut b, file());
            assert!(chosen(&b, ID));
            assert!(!chosen(&b, "fedcba9876543210"));
            b.notifications = Notifications::Off;
            assert!(!chosen(&b, ID), "no alerts, no sounds");
        }
        // A path or a pack's sound is never one, even written into the settings by hand.
        a.sounds.critical = SoundChoice::File {
            file: "../library.json".into(),
        };
        assert!(!chosen(&a, "../library.json"));
    }

    #[test]
    fn size_and_type_are_checked_on_the_bytes() {
        let wav = sound_library::synth_wav(100, 8000);
        assert_eq!(checked(SoundFormat::Wav, &wav), Some("audio/wav"));
        assert_eq!(checked(SoundFormat::Ogg, &wav), None, "not what it says");
        assert_eq!(checked(SoundFormat::Wav, b"<html>"), None);
        let mut big = wav;
        big.resize(sound_library::MAX_BYTES as usize + 1, 0);
        assert_eq!(checked(SoundFormat::Wav, &big), None);
    }
}
