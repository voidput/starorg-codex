//! The user's own alert sound files (live telemetry, experimental; docs/plans/specs/alert-sounds.md).
//!
//! A picked file is **copied** into `<data>/telemetry/sounds/`
//! ([`crate::storage::telemetry_sounds_dir`]) and only that copy is read later: a moved or
//! deleted original never breaks an alert, and nothing outside the folder is opened after the
//! import. `library.json` lists them: id (the first 16 hex digits of the SHA-256, so the same
//! sound is kept once), name, format, size, length and the full checksum, checked again on
//! every read.
//!
//! - **Formats** by their first bytes, never the extension: WAV (RIFF/WAVE, PCM or float),
//!   Ogg (Vorbis or Opus) and MP3 (MPEG audio layer III, with or without an ID3v2 tag).
//! - **Caps**: [`MAX_BYTES`] (2 MiB) and [`MAX_DURATION_MS`] (10 s) per file, [`MAX_FILES`]
//!   (32) files, names of [`NAME_MAX`] characters. The length is read from the file's own
//!   headers the way a decoder reads them (WAV: data size over sample rate and block size,
//!   the byte rate must agree; Ogg: the last page's position, positions never going back;
//!   MP3: every frame counted, back to back to the end of the file); a file whose length
//!   cannot be read, or is 0, is refused.
//! - That is a first check, not the binding one: the app also refuses a decoded sound
//!   longer than the cap and stops every own sound at the cap (`app/src/lib/alertSound.ts`),
//!   so a made-up header (an Ogg stream's positions can say anything) never plays longer.
//! - Whether the webview can decode it is only known when it plays: a decode failure plays
//!   the severity's tone instead and says so (the app's side).
//! - Imports, renames and deletes take one lock, so two at once never lose an entry of
//!   `library.json`.

use crate::fsutil;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

use super::sounds::valid_file_id;

/// Largest sound file, bytes.
pub const MAX_BYTES: u64 = 2 * 1024 * 1024;
/// Longest sound, ms.
pub const MAX_DURATION_MS: u64 = 10_000;
/// Most files in the library.
pub const MAX_FILES: usize = 32;
/// Longest name, characters.
pub const NAME_MAX: usize = 60;
/// The index file in the library folder.
pub const INDEX: &str = "library.json";
/// Largest index file read, bytes.
const INDEX_MAX: u64 = 256 * 1024;

/// Held while `library.json` is read and written again (Tauri runs commands at once).
static WRITE: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn write_lock() -> std::sync::MutexGuard<'static, ()> {
    WRITE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// A sound file's format, from its first bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SoundFormat {
    Wav,
    Ogg,
    Mp3,
}

impl SoundFormat {
    pub fn ext(self) -> &'static str {
        match self {
            Self::Wav => "wav",
            Self::Ogg => "ogg",
            Self::Mp3 => "mp3",
        }
    }

    pub fn mime(self) -> &'static str {
        match self {
            Self::Wav => "audio/wav",
            Self::Ogg => "audio/ogg",
            Self::Mp3 => "audio/mpeg",
        }
    }
}

/// One file of the library.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SoundFile {
    pub id: String,
    pub name: String,
    pub format: SoundFormat,
    pub bytes: u64,
    pub duration_ms: u64,
    /// SHA-256 of the file, hex.
    pub sha256: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Index {
    #[serde(default)]
    files: Vec<SoundFile>,
}

/// Why a file was not imported or read.
#[derive(Debug, thiserror::Error)]
pub enum LibraryError {
    #[error("{0}")]
    Refused(String),
    #[error("no sound {0} in the library")]
    NotFound(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

fn refuse<T>(m: impl Into<String>) -> Result<T, LibraryError> {
    Err(LibraryError::Refused(m.into()))
}

/// The library in `dir` (created on the first import).
#[derive(Debug, Clone)]
pub struct Library {
    dir: PathBuf,
}

impl Library {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The files, in import order. A missing or unreadable index is an empty library; an
    /// entry with a bad id is left out.
    pub fn list(&self) -> Vec<SoundFile> {
        self.index().files
    }

    fn index(&self) -> Index {
        fsutil::read_limited(&self.dir.join(INDEX), INDEX_MAX)
            .ok()
            .flatten()
            .and_then(|b| serde_json::from_slice::<Index>(&b).ok())
            .map(|mut i| {
                i.files.retain(|f| valid_file_id(&f.id));
                i
            })
            .unwrap_or_default()
    }

    fn save(&self, i: &Index) -> Result<(), LibraryError> {
        std::fs::create_dir_all(&self.dir)?;
        let text = serde_json::to_vec_pretty(i).map_err(std::io::Error::other)?;
        fsutil::write_atomic(&self.dir.join(INDEX), &text)?;
        Ok(())
    }

    fn path_of(&self, f: &SoundFile) -> PathBuf {
        self.dir.join(format!("{}.{}", f.id, f.format.ext()))
    }

    /// Copy the file at `src` (the user's pick) into the library under `name` (its file
    /// name's stem when empty). Refused: too big, too long, not a known format, a full
    /// library, or the same sound already there.
    pub fn import(&self, src: &Path, name: &str) -> Result<SoundFile, LibraryError> {
        // A regular file only: opening a pipe or a device would wait or read forever.
        match std::fs::metadata(src) {
            Ok(m) if m.is_file() => {}
            Ok(_) => return refuse("Not a sound file (a folder, pipe or device)."),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(LibraryError::NotFound(src.display().to_string()));
            }
            Err(e) => return Err(e.into()),
        }
        let bytes = match fsutil::read_limited(src, MAX_BYTES) {
            Ok(Some(b)) => b,
            Ok(None) => return Err(LibraryError::NotFound(src.display().to_string())),
            Err(e) if e.kind() == std::io::ErrorKind::Other => {
                return refuse(format!(
                    "The file is larger than {} MB.",
                    MAX_BYTES / 1024 / 1024
                ));
            }
            Err(e) => return Err(e.into()),
        };
        let fallback = src
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.add(
            &bytes,
            if name.trim().is_empty() {
                &fallback
            } else {
                name
            },
        )
    }

    /// [`Library::import`] of bytes already read.
    pub fn add(&self, bytes: &[u8], name: &str) -> Result<SoundFile, LibraryError> {
        let f = check(bytes, name)?;
        let _w = write_lock();
        let mut i = self.index();
        room_for(&i.files, &f)?;
        std::fs::create_dir_all(&self.dir)?;
        fsutil::write_atomic(&self.path_of(&f), bytes)?;
        i.files.push(f.clone());
        self.save(&i)?;
        Ok(f)
    }

    /// The bytes of library file `id`, checked against its checksum. Only ids are taken: no
    /// path from the caller is ever opened.
    pub fn read(&self, id: &str) -> Result<(SoundFile, Vec<u8>), LibraryError> {
        if !valid_file_id(id) {
            return Err(LibraryError::NotFound(id.into()));
        }
        let f = self
            .list()
            .into_iter()
            .find(|f| f.id == id)
            .ok_or_else(|| LibraryError::NotFound(id.into()))?;
        let bytes = fsutil::read_limited(&self.path_of(&f), MAX_BYTES)?
            .ok_or_else(|| LibraryError::NotFound(id.into()))?;
        if hex(&Sha256::digest(&bytes)) != f.sha256 {
            return refuse(format!("The sound file of \"{}\" changed on disk.", f.name));
        }
        Ok((f, bytes))
    }

    pub fn rename(&self, id: &str, name: &str) -> Result<SoundFile, LibraryError> {
        let _w = write_lock();
        let mut i = self.index();
        let f = i
            .files
            .iter_mut()
            .find(|f| f.id == id)
            .ok_or_else(|| LibraryError::NotFound(id.into()))?;
        let n = clean_name(name);
        if n.is_empty() {
            return refuse("A name is needed.");
        }
        f.name = n;
        let out = f.clone();
        self.save(&i)?;
        Ok(out)
    }

    /// Remove `id` and its file; `false` when there was no such sound.
    pub fn delete(&self, id: &str) -> Result<bool, LibraryError> {
        let _w = write_lock();
        let mut i = self.index();
        let Some(pos) = i.files.iter().position(|f| f.id == id) else {
            return Ok(false);
        };
        let f = i.files.remove(pos);
        self.save(&i)?;
        match std::fs::remove_file(self.path_of(&f)) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        Ok(true)
    }
}

/// A sound as the library would keep it: refused when too big, too long, of no known format
/// or of no readable length. Writes nothing.
pub fn check(bytes: &[u8], name: &str) -> Result<SoundFile, LibraryError> {
    if bytes.len() as u64 > MAX_BYTES {
        return refuse(format!(
            "The file is larger than {} MB.",
            MAX_BYTES / 1024 / 1024
        ));
    }
    let Some(format) = sniff(bytes) else {
        return refuse("Not a WAV, Ogg or MP3 sound (checked by its content, not its name).");
    };
    let Some(duration_ms) = duration_ms(format, bytes).filter(|&ms| ms > 0) else {
        return refuse("The sound's length could not be read from the file.");
    };
    if duration_ms > MAX_DURATION_MS {
        return refuse(format!(
            "The sound is {:.1} s long; at most {} s.",
            duration_ms as f64 / 1000.0,
            MAX_DURATION_MS / 1000
        ));
    }
    let sha256 = hex(&Sha256::digest(bytes));
    Ok(SoundFile {
        id: sha256[..16].to_string(),
        name: Some(clean_name(name))
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| "Sound".into()),
        format,
        bytes: bytes.len() as u64,
        duration_ms,
        sha256,
    })
}

/// Whether `f` may join `files`: not the same sound twice, at most [`MAX_FILES`].
pub fn room_for(files: &[SoundFile], f: &SoundFile) -> Result<(), LibraryError> {
    if let Some(o) = files.iter().find(|o| o.id == f.id) {
        return refuse(format!(
            "This sound is in the library already, as \"{}\".",
            o.name
        ));
    }
    if files.len() >= MAX_FILES {
        return refuse(format!(
            "The library holds {MAX_FILES} sounds at most. Delete one first."
        ));
    }
    Ok(())
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// A name without control characters, trimmed, at most [`NAME_MAX`] characters.
pub fn clean_name(s: &str) -> String {
    let s: String = s.chars().filter(|c| !c.is_control()).collect();
    s.trim()
        .chars()
        .take(NAME_MAX)
        .collect::<String>()
        .trim()
        .to_string()
}

/// The format by the first bytes.
pub fn sniff(b: &[u8]) -> Option<SoundFormat> {
    if b.len() >= 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"WAVE" {
        return Some(SoundFormat::Wav);
    }
    if b.starts_with(b"OggS") {
        return Some(SoundFormat::Ogg);
    }
    if b.starts_with(b"ID3") || mp3_start(b).is_some() {
        return Some(SoundFormat::Mp3);
    }
    None
}

/// The length in ms from the file's own headers, `None` when it cannot be read.
pub fn duration_ms(f: SoundFormat, b: &[u8]) -> Option<u64> {
    match f {
        SoundFormat::Wav => wav_ms(b),
        SoundFormat::Ogg => ogg_ms(b),
        SoundFormat::Mp3 => mp3_ms(b),
    }
}

pub(super) fn le16(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from(u16::from_le_bytes(
        b.get(at..at + 2)?.try_into().ok()?,
    )))
}

pub(super) fn le32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

fn wav_ms(b: &[u8]) -> Option<u64> {
    let mut at = 12;
    // (sample rate, bytes per sample frame): what a decoder plays the data by.
    let mut fmt = None;
    while at + 8 <= b.len() {
        let id = &b[at..at + 4];
        let size = le32(b, at + 4)? as usize;
        let body = at + 8;
        if id == b"fmt " {
            let tag = le16(b, body)?;
            let channels = le16(b, body + 2)?;
            let rate = le32(b, body + 4)?;
            let byte_rate = le32(b, body + 8)?;
            let align = le16(b, body + 12)?;
            let bits = le16(b, body + 14)?;
            // PCM, float or extensible only: their length follows from rate and block size.
            if !matches!(tag, 1 | 3 | 0xFFFE) || channels == 0 || rate == 0 || bits == 0 {
                return None;
            }
            // The header's byte rate must agree with what the samples make (a decoder reads
            // rate and block size, not the byte rate).
            if align != channels * bits.div_ceil(8)
                || u64::from(byte_rate) != u64::from(rate) * u64::from(align)
            {
                return None;
            }
            fmt = Some((u64::from(rate), u64::from(align)));
        } else if id == b"data" {
            let (rate, align) = fmt?;
            // A streamed WAV may write 0 or 0xFFFFFFFF: take what is there.
            let len = size.min(b.len().saturating_sub(body)) as u64;
            return Some(len / align * 1000 / rate);
        }
        at = body.checked_add(size)?.checked_add(size & 1)?;
    }
    None
}

fn ogg_ms(b: &[u8]) -> Option<u64> {
    // The first page's packet names the codec and its rate.
    let segs = usize::from(*b.get(26)?);
    let first = 27 + segs;
    let head = b.get(first..)?;
    let (rate, skip) = if head.starts_with(b"\x01vorbis") {
        (u64::from(le32(head, 12)?), 0)
    } else if head.starts_with(b"OpusHead") {
        (48_000, le16(head, 10).map(u64::from)?)
    } else {
        return None;
    };
    if rate == 0 {
        return None;
    }
    // The last page's granule position is the stream's length in samples. Positions only grow
    // along a stream: one that goes back is a broken (or made-up) file, refused.
    let mut last: Option<u64> = None;
    let mut at = 0;
    while let Some(pos) = find(&b[at..], b"OggS") {
        let p = at + pos;
        if let Some(g) = b.get(p + 6..p + 14) {
            let g = u64::from_le_bytes(g.try_into().ok()?);
            if g != u64::MAX {
                if last.is_some_and(|l| g < l) {
                    return None;
                }
                last = Some(g);
            }
        }
        at = p + 4;
    }
    // u128: a made-up granule near u64::MAX neither overflows nor wraps to a short length.
    let ms = u128::from(last?.checked_sub(skip)?) * 1000 / u128::from(rate);
    u64::try_from(ms).ok()
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// An MPEG audio layer III frame header at `b[0..4]`: (length in bytes, samples, rate).
pub(super) fn mp3_frame(b: &[u8]) -> Option<(usize, u64, u64)> {
    let h = b.get(0..4)?;
    if h[0] != 0xFF || h[1] & 0xE0 != 0xE0 {
        return None;
    }
    let version = (h[1] >> 3) & 3; // 0: 2.5, 2: 2, 3: 1
    let layer = (h[1] >> 1) & 3; // 1: III
    if version == 1 || layer != 1 {
        return None;
    }
    let bi = usize::from(h[2] >> 4);
    let si = usize::from((h[2] >> 2) & 3);
    let pad = usize::from((h[2] >> 1) & 1);
    if bi == 0 || bi == 15 || si == 3 {
        return None;
    }
    const V1: [u64; 15] = [
        0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
    ];
    const V2: [u64; 15] = [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160];
    let (kbps, rate, samples) = match version {
        3 => (V1[bi], [44_100, 48_000, 32_000][si], 1152u64),
        2 => (V2[bi], [22_050, 24_000, 16_000][si], 576),
        _ => (V2[bi], [11_025, 12_000, 8_000][si], 576),
    };
    let len = (samples / 8 * kbps * 1000 / rate) as usize + pad;
    (len >= 4).then_some((len, samples, rate))
}

/// Where the first of two back-to-back frames starts (after an ID3v2 tag, if any).
pub(super) fn mp3_start(b: &[u8]) -> Option<usize> {
    let mut at = 0;
    if b.starts_with(b"ID3") && b.len() >= 10 {
        let size = b[6..10]
            .iter()
            .fold(0usize, |n, x| (n << 7) | usize::from(x & 0x7F));
        at = 10 + size + if b[5] & 0x10 != 0 { 10 } else { 0 };
    }
    // Some files pad the tag: look a little further for the first frame.
    let end = (at + 4096).min(b.len());
    (at..end).find(|&p| {
        mp3_frame(&b[p..]).is_some_and(|(len, ..)| {
            mp3_frame(b.get(p + len..).unwrap_or(&[])).is_some() || p + len == b.len()
        })
    })
}

/// Frames back to back from the first to the end of the file (an ID3v1 tag may close it). A
/// gap or anything else between frames is refused: a decoder skips it and finds more frames,
/// which would play past the length counted here.
fn mp3_ms(b: &[u8]) -> Option<u64> {
    let mut at = mp3_start(b)?;
    let (mut samples, mut rate) = (0u64, 0u64);
    while at < b.len() {
        let rest = &b[at..];
        match mp3_frame(rest) {
            Some((len, n, r)) => {
                if rate != 0 && r != rate {
                    return None;
                }
                samples += n;
                rate = r;
                at += len;
            }
            None if rest.len() == 128 && rest.starts_with(b"TAG") => break,
            None => return None,
        }
    }
    (rate > 0).then(|| samples * 1000 / rate)
}

/// A short mono 16-bit PCM WAV of `ms` of a 440 Hz tone (tests, and the mock's sample sound).
pub fn synth_wav(ms: u32, rate: u32) -> Vec<u8> {
    let n = (u64::from(rate) * u64::from(ms) / 1000) as u32;
    let data = n * 2;
    let mut v = Vec::with_capacity(44 + data as usize);
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + data).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes()); // PCM
    v.extend_from_slice(&1u16.to_le_bytes()); // mono
    v.extend_from_slice(&rate.to_le_bytes());
    v.extend_from_slice(&(rate * 2).to_le_bytes());
    v.extend_from_slice(&2u16.to_le_bytes());
    v.extend_from_slice(&16u16.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&data.to_le_bytes());
    for i in 0..n {
        let x = (i as f64 * 440.0 * std::f64::consts::TAU / f64::from(rate)).sin();
        v.extend_from_slice(&((x * 8000.0) as i16).to_le_bytes());
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `frames` MPEG-1 layer III frames, 128 kb/s, 44.1 kHz, silent (header + zeros).
    fn synth_mp3(frames: usize, id3: bool) -> Vec<u8> {
        let mut v = Vec::new();
        if id3 {
            v.extend_from_slice(b"ID3\x04\x00\x00\x00\x00\x00\x0a");
            v.extend_from_slice(&[0; 10]);
        }
        for _ in 0..frames {
            let mut f = vec![0u8; 417];
            f[..4].copy_from_slice(&[0xFF, 0xFB, 0x90, 0x00]);
            v.extend_from_slice(&f);
        }
        v
    }

    /// An Ogg stream of a Vorbis id header page and a last page at `samples` (44.1 kHz).
    fn synth_ogg(samples: u64, opus: bool) -> Vec<u8> {
        let page = |granule: u64, body: &[u8]| {
            let mut p = b"OggS\x00\x02".to_vec();
            p.extend_from_slice(&granule.to_le_bytes());
            p.extend_from_slice(&[0; 12]); // serial, sequence, crc
            p.push(1);
            p.push(body.len() as u8);
            p.extend_from_slice(body);
            p
        };
        let head = if opus {
            let mut h = b"OpusHead\x01\x01".to_vec();
            h.extend_from_slice(&312u16.to_le_bytes());
            h.extend_from_slice(&48_000u32.to_le_bytes());
            h
        } else {
            let mut h = b"\x01vorbis".to_vec();
            h.extend_from_slice(&0u32.to_le_bytes());
            h.push(1);
            h.extend_from_slice(&44_100u32.to_le_bytes());
            h
        };
        let mut v = page(0, &head);
        v.extend(page(samples, b"x"));
        v
    }

    #[test]
    fn formats_by_content_with_their_length() {
        let w = synth_wav(500, 8000);
        assert_eq!(sniff(&w), Some(SoundFormat::Wav));
        assert_eq!(duration_ms(SoundFormat::Wav, &w), Some(500));
        let m = synth_mp3(38, true);
        assert_eq!(sniff(&m), Some(SoundFormat::Mp3));
        assert_eq!(duration_ms(SoundFormat::Mp3, &m), Some(992));
        assert_eq!(sniff(&synth_mp3(3, false)), Some(SoundFormat::Mp3));
        let o = synth_ogg(88_200, false);
        assert_eq!(sniff(&o), Some(SoundFormat::Ogg));
        assert_eq!(duration_ms(SoundFormat::Ogg, &o), Some(2000));
        let o = synth_ogg(48_312, true);
        assert_eq!(duration_ms(SoundFormat::Ogg, &o), Some(1000));
        for junk in [
            &b"hello world, not audio"[..],
            b"",
            b"RIFF\0\0\0\0AVI ",
            b"\xFF\xFB",
        ] {
            assert_eq!(sniff(junk), None, "{junk:?}");
        }
        // An Ogg stream of another codec has no known length.
        assert_eq!(
            duration_ms(
                SoundFormat::Ogg,
                b"OggS\0\x02xxxxxxxxxxxxxxxxxxxx\x01\x05theora"
            ),
            None
        );
    }

    #[test]
    fn import_copies_checks_caps_and_reads_back_by_id_only() {
        let t = tempfile::tempdir().unwrap();
        let lib = Library::new(t.path().join("sounds"));
        let src = t.path().join("My beep.WAV");
        std::fs::write(&src, synth_wav(300, 8000)).unwrap();
        let f = lib.import(&src, "").unwrap();
        assert_eq!(
            (f.name.as_str(), f.format, f.duration_ms),
            ("My beep", SoundFormat::Wav, 300)
        );
        assert!(valid_file_id(&f.id));
        // The original can go: the copy plays.
        std::fs::remove_file(&src).unwrap();
        let (g, bytes) = lib.read(&f.id).unwrap();
        assert_eq!((g, bytes.len() as u64), (f.clone(), f.bytes));
        assert!(matches!(
            lib.read("../library"),
            Err(LibraryError::NotFound(_))
        ));
        assert!(matches!(
            lib.read("0000000000000000"),
            Err(LibraryError::NotFound(_))
        ));
        // The same sound twice, a long one, a big one, not a sound.
        let dup = lib
            .add(&synth_wav(300, 8000), "again")
            .unwrap_err()
            .to_string();
        assert!(dup.contains("My beep"), "{dup}");
        let long = lib
            .add(&synth_wav(10_500, 8000), "long")
            .unwrap_err()
            .to_string();
        assert!(long.contains("10.5 s"), "{long}");
        let big = vec![0u8; MAX_BYTES as usize + 1];
        let big_src = t.path().join("big.wav");
        std::fs::write(&big_src, &big).unwrap();
        assert!(
            lib.import(&big_src, "")
                .unwrap_err()
                .to_string()
                .contains("2 MB")
        );
        assert!(lib.add(b"ID3 but nothing else", "x").is_err());
        // Changed on disk: refused.
        std::fs::write(
            lib.dir().join(format!("{}.wav", f.id)),
            synth_wav(200, 8000),
        )
        .unwrap();
        assert!(lib.read(&f.id).unwrap_err().to_string().contains("changed"));
        // Rename, delete.
        assert_eq!(lib.rename(&f.id, "  Klaxon\u{7}  ").unwrap().name, "Klaxon");
        assert!(lib.rename(&f.id, "  ").is_err());
        assert!(lib.delete(&f.id).unwrap());
        assert!(!lib.delete(&f.id).unwrap());
        assert!(lib.list().is_empty());
        assert_eq!(
            std::fs::read_dir(lib.dir()).unwrap().count(),
            1,
            "only the index"
        );
    }

    /// A WAV of `data` bytes of 8-bit mono at `rate` whose header says `byte_rate`.
    fn wav8(rate: u32, byte_rate: u32, data: usize) -> Vec<u8> {
        let mut v = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
        v.extend_from_slice(&16u32.to_le_bytes());
        v.extend_from_slice(&1u16.to_le_bytes());
        v.extend_from_slice(&1u16.to_le_bytes());
        v.extend_from_slice(&rate.to_le_bytes());
        v.extend_from_slice(&byte_rate.to_le_bytes());
        v.extend_from_slice(&1u16.to_le_bytes());
        v.extend_from_slice(&8u16.to_le_bytes());
        v.extend_from_slice(b"data");
        v.extend_from_slice(&(data as u32).to_le_bytes());
        v.resize(v.len() + data, 0x80);
        v
    }

    #[test]
    fn a_made_up_header_never_passes_a_long_sound_as_short() {
        // WAV: the length is what the samples make (rate x block size), not the byte rate.
        assert_eq!(
            duration_ms(SoundFormat::Wav, &wav8(8000, 8000, 4000)),
            Some(500)
        );
        let long = wav8(8000, 0xFFFF_FFF0, 1_900_000);
        assert_eq!(duration_ms(SoundFormat::Wav, &long), None);
        assert!(check(&long, "x").is_err());
        assert!(
            check(&wav8(8000, 8000, 1_900_000), "x")
                .unwrap_err()
                .to_string()
                .contains("237.5 s")
        );
        // MP3: a byte between frames would let a decoder find thousands more: refused.
        let mut m = synth_mp3(3, false);
        m.push(0);
        m.extend(synth_mp3(4500, false));
        assert_eq!(duration_ms(SoundFormat::Mp3, &m), None);
        assert!(check(&m, "x").is_err());
        // An ID3v1 tag at the end is fine.
        let mut m = synth_mp3(38, false);
        m.extend_from_slice(b"TAG");
        m.resize(m.len() + 125, b' ');
        assert_eq!(duration_ms(SoundFormat::Mp3, &m), Some(992));
        // Ogg: a granule near u64::MAX neither panics nor wraps to a short length.
        let o = synth_ogg(u64::MAX - 1, false);
        assert!(duration_ms(SoundFormat::Ogg, &o).unwrap() > MAX_DURATION_MS);
        assert!(check(&o, "x").is_err());
        // Positions that go back, or a length of 0: refused.
        let mut o = synth_ogg(441_000, false);
        o.extend_from_slice(&synth_ogg(100, false)[..]);
        assert_eq!(duration_ms(SoundFormat::Ogg, &o), None);
        assert!(check(&synth_ogg(0, false), "x").is_err());
        assert!(check(&synth_wav(0, 8000), "x").is_err());
    }

    #[test]
    fn imports_only_a_regular_file() {
        let t = tempfile::tempdir().unwrap();
        let lib = Library::new(t.path().join("sounds"));
        let e = lib.import(t.path(), "").unwrap_err().to_string();
        assert!(e.contains("Not a sound file"), "{e}");
    }

    #[test]
    fn the_library_holds_at_most_its_cap() {
        let t = tempfile::tempdir().unwrap();
        let lib = Library::new(t.path().to_path_buf());
        for i in 0..MAX_FILES {
            lib.add(&synth_wav(10 + i as u32, 8000), &format!("s{i}"))
                .unwrap();
        }
        let e = lib.add(&synth_wav(999, 8000), "one more").unwrap_err();
        assert!(e.to_string().contains("32"), "{e}");
        assert_eq!(clean_name(&"x".repeat(100)).len(), NAME_MAX);
    }
}
