//! A sound file without its tags, for a pack that is shared (docs/plans/specs/
//! v2-content-packs.md section 5): an artist, a file's owner, a program's notes or a cover
//! picture must not travel with it. Built up from what playback needs, not cut down from what
//! is known to be a tag, and the audio itself is never decoded or changed.
//!
//! - **WAV**: `fmt ` (rebuilt from its known fields), `fact` where the format is not plain PCM
//!   (rebuilt), `data`. No other chunk (`LIST`/`INFO`, `bext`, `iXML`, `id3 `, ...), nothing
//!   after them. Samples that claim more than the file (or its RIFF) holds, or that take in the
//!   chunks after them, are refused: where they really end is not known.
//! - **MP3**: the audio frames. No ID3v2 or anything before the first frame, no ID3v1 or APE
//!   tag after the last, no Xing/Info/VBRI frame (it holds no audio, but the encoder's notes).
//!   The tags at the end go first, so none can stand in for the rest of a cut last frame.
//! - **Ogg** (Vorbis, Opus): one stream; its comment header is written anew, empty (names,
//!   notes, cover art), the pages are numbered again under a fixed serial with new checksums.
//!   Nothing may follow the end-of-stream page, and no header packet may turn up in the audio.
//!   The codec's own headers and the audio pages' bodies are as they were.
//!
//! A file this cannot take apart with certainty (a second stream, a damaged page, bytes that
//! are neither audio nor a known tag) is refused, never passed on as it is.

use super::sound_library::{SoundFormat, le16, le32, mp3_frame, mp3_start, sniff};

/// `b` without tags, or why it cannot be cleaned.
pub fn without_tags(b: &[u8]) -> Result<Vec<u8>, String> {
    match sniff(b) {
        Some(SoundFormat::Wav) => wav(b).ok_or(
            "its tags cannot be removed safely (a WAV with an unusual layout); save it again as a plain WAV",
        ),
        Some(SoundFormat::Mp3) => mp3(b).ok_or(
            "its tags cannot be removed safely (an MP3 with something unknown in it); save it again as MP3 or WAV",
        ),
        Some(SoundFormat::Ogg) => ogg(b).ok_or(
            "its tags cannot be removed safely (an Ogg file that is damaged or holds more than one sound); save it again as Ogg or WAV",
        ),
        None => Err("not a WAV, Ogg or MP3 sound"),
    }
    .map_err(str::to_string)
}

// ---- WAV -------------------------------------------------------------------------------------

/// The end of the extensible format's id for PCM and float (after its 2-byte tag).
const SUBFORMAT: [u8; 14] = [0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0xAA, 0, 0x38, 0x9B, 0x71];

fn wav(b: &[u8]) -> Option<Vec<u8>> {
    let mut at = 12;
    let mut fmt: Option<&[u8]> = None;
    let data = loop {
        let id = b.get(at..at + 4)?;
        let size = le32(b, at + 4)? as usize;
        let body = at + 8;
        if id == b"data" {
            // A streamed WAV may write 0xFFFFFFFF, and a wrong size may reach into what follows:
            // either way the samples' end is not known, and a tag would be taken for sound.
            let data = b.get(body..body.checked_add(size)?)?;
            let riff = le32(b, 4)? as usize;
            let known = !matches!(riff, 0 | 0xFFFF_FFFF);
            if (known && (body + size > 8 + riff || 8 + riff > b.len() + 1))
                || chunk_in(b, body, size, known.then_some(8 + riff))
            {
                return None;
            }
            break data;
        }
        if id == b"fmt " && fmt.replace(b.get(body..body.checked_add(size)?)?).is_some() {
            return None;
        }
        at = body.checked_add(size)?.checked_add(size & 1)?;
    };
    let fmt = fmt?;
    let align = le16(fmt, 12)? as usize;
    if align == 0 {
        return None;
    }
    let data = &data[..data.len() - data.len() % align];
    let base = fmt.get(..16)?;
    let (head, fact) = match le16(fmt, 0)? {
        1 => (base.to_vec(), false),
        3 => ([base, &[0, 0]].concat(), true),
        0xFFFE => {
            let ext = fmt.get(16..40)?;
            let sub = le16(ext, 8)?;
            if le16(ext, 0)? != 22 || !matches!(sub, 1 | 3) || !ends_as_subformat(&ext[10..]) {
                return None;
            }
            ([base, ext].concat(), sub == 3)
        }
        _ => return None,
    };
    let mut out = b"RIFF\0\0\0\0WAVE".to_vec();
    let mut chunk = |id: &[u8; 4], body: &[u8]| -> Option<()> {
        out.extend_from_slice(id);
        out.extend_from_slice(&u32::try_from(body.len()).ok()?.to_le_bytes());
        out.extend_from_slice(body);
        if body.len() % 2 == 1 {
            out.push(0);
        }
        Some(())
    };
    chunk(b"fmt ", &head)?;
    if fact {
        chunk(
            b"fact",
            &u32::try_from(data.len() / align).ok()?.to_le_bytes(),
        )?;
    }
    chunk(b"data", data)?;
    let n = u32::try_from(out.len() - 8).ok()?;
    out[4..8].copy_from_slice(&n.to_le_bytes());
    Some(out)
}

/// Chunks that hold tags. One of these with a size that fits in the file is refused in the samples
/// even when what follows it is damaged.
const TAG_CHUNKS: [&[u8; 4]; 9] = [
    b"LIST", b"bext", b"iXML", b"id3 ", b"ID3 ", b"_PMX", b"axml", b"aXML", b"cart",
];

/// Whether the `size` bytes at `body` hold the start of a tag chunk, or of a run of chunks that
/// leads exactly to the end of the file (or to `riff`, the RIFF's own end): what follows the
/// samples, taken in by a size that is too large. Read from the back, so each place is looked at
/// once.
fn chunk_in(b: &[u8], body: usize, size: usize, riff: Option<usize>) -> bool {
    let is_end = |at: usize| at == b.len() || Some(at) == riff;
    // `leads[i]`: a run of chunks from `body + i` leads to an end.
    let mut leads = vec![false; b.len() - body];
    for i in (0..leads.len()).rev() {
        let at = body + i;
        let Some(n) = le32(b, at + 4) else { continue };
        if i < size && n as usize <= b.len() && TAG_CHUNKS.iter().any(|id| b[at..].starts_with(*id))
        {
            return true;
        }
        if !b[at..at + 4].iter().all(|c| matches!(c, 0x20..=0x7E)) {
            continue;
        }
        let end = at + 8 + n as usize;
        let next = end + (n as usize & 1);
        leads[i] = is_end(end) || is_end(next) || leads.get(next - body).is_some_and(|l| *l);
        if leads[i] && i < size {
            return true;
        }
    }
    false
}

fn ends_as_subformat(b: &[u8]) -> bool {
    b == SUBFORMAT
}

// ---- MP3 -------------------------------------------------------------------------------------

fn mp3(b: &[u8]) -> Option<Vec<u8>> {
    let b = without_tail_tags(b);
    let mut at = mp3_start(b)?;
    let mut out = Vec::with_capacity(b.len());
    while at < b.len() {
        // Frames up to the end: anything else in between is not known, so not passed on.
        let (len, ..) = mp3_frame(&b[at..])?;
        // The last one cut short is no whole frame: left out, with whatever is in it.
        let Some(frame) = b.get(at..at + len) else {
            break;
        };
        if !(out.is_empty() && info_frame(frame)) {
            out.extend_from_slice(frame);
        }
        at += len;
    }
    (!out.is_empty() && !holds_tag(&out)).then_some(out)
}

/// Whether the audio still holds a mark of a tag this does not take apart (Lyrics3, an ID3v2 at the
/// end, an APE tag out of place), which a frame's claimed length took in.
fn holds_tag(b: &[u8]) -> bool {
    let id3 = |w: &[u8]| {
        w.starts_with(b"ID3") && matches!(w[3], 2..=4) && w[4] == 0
            || w.starts_with(b"3DI") && w[3] == 4 && w[4] == 0
    };
    b.windows(5).any(id3)
        || b.windows(8).any(|w| w == b"APETAGEX")
        || b.windows(9)
            .any(|w| w == b"LYRICSBEG" || w == b"LYRICS200" || w == b"LYRICSEND")
}

/// The first frame of many files: a table and the encoder's notes in place of audio.
fn info_frame(f: &[u8]) -> bool {
    let mpeg1 = (f[1] >> 3) & 3 == 3;
    let mono = f[3] >> 6 == 3;
    let side = match (mpeg1, mono) {
        (true, false) => 32,
        (true, true) | (false, false) => 17,
        (false, true) => 9,
    };
    // A checksum follows the header when the protection bit is clear.
    [4 + side, 6 + side]
        .iter()
        .any(|&i| matches!(f.get(i..i + 4), Some(b"Xing" | b"Info")))
        || f.get(36..40) == Some(b"VBRI")
}

/// `b` without the ID3v1 and APE tags at its end, in any order.
fn without_tail_tags(mut b: &[u8]) -> &[u8] {
    loop {
        if b.len() >= 128 && b[b.len() - 128..].starts_with(b"TAG") {
            b = &b[..b.len() - 128];
            continue;
        }
        // An APE tag's footer: its size counts the items and the footer, not the header.
        let Some(foot) = b.len().checked_sub(32).map(|i| &b[i..]) else {
            return b;
        };
        if !foot.starts_with(b"APETAGEX") {
            return b;
        }
        let (Some(size), Some(flags)) = (le32(foot, 12), le32(foot, 20)) else {
            return b;
        };
        let whole = size as usize + if flags >> 31 == 1 { 32 } else { 0 };
        if size < 32 || whole > b.len() {
            return b;
        }
        b = &b[..b.len() - whole];
    }
}

// ---- Ogg -------------------------------------------------------------------------------------

/// The serial every cleaned stream gets.
const SERIAL: u32 = 1;
const CONTINUED: u8 = 1;
const FIRST: u8 = 2;
const LAST: u8 = 4;

struct Page<'a> {
    flags: u8,
    granule: [u8; 8],
    serial: u32,
    lacing: &'a [u8],
    body: &'a [u8],
}

/// The page at the start of `b` and its length; `None` when it is not one, whole, with the
/// right checksum.
fn page(b: &[u8]) -> Option<(Page<'_>, usize)> {
    if !b.starts_with(b"OggS\0") {
        return None;
    }
    let head = 27 + usize::from(*b.get(26)?);
    let lacing = b.get(27..head)?;
    let len = head + lacing.iter().map(|n| usize::from(*n)).sum::<usize>();
    let whole = b.get(..len)?;
    let zeroed = [&whole[..22], &[0; 4], &whole[26..]].concat();
    if crc(&zeroed) != le32(b, 22)? {
        return None;
    }
    let p = Page {
        flags: b[5],
        granule: b[6..14].try_into().ok()?,
        serial: le32(b, 14)?,
        lacing,
        body: &whole[head..],
    };
    Some((p, len))
}

fn ogg(b: &[u8]) -> Option<Vec<u8>> {
    let mut pages = Vec::new();
    let mut at = 0;
    while at < b.len() {
        let (p, len) = page(&b[at..])?;
        pages.push(p);
        at += len;
    }
    let first = pages.first()?;
    if pages
        .iter()
        .enumerate()
        .any(|(i, p)| p.serial != first.serial || (p.flags & FIRST != 0) != (i == 0))
    {
        return None;
    }
    // The stream ends where it says so: a page after that is another stream, or anything.
    if pages[..pages.len() - 1].iter().any(|p| p.flags & LAST != 0) {
        return None;
    }
    // The codec's header, alone on the first page, of exactly the size it says.
    let id = first.body;
    if first.lacing.len() != 1 {
        return None;
    }
    let (comment, headers) = if id.starts_with(b"\x01vorbis") && id.len() == 30 {
        // Vendor and list both empty, then the framing bit.
        (b"\x03vorbis\0\0\0\0\0\0\0\0\x01".to_vec(), 2)
    } else if id.starts_with(b"OpusHead")
        && id.len()
            == if *id.get(18)? == 0 {
                19
            } else {
                21 + usize::from(id[9])
            }
    {
        (b"OpusTags\0\0\0\0\0\0\0\0".to_vec(), 1)
    } else {
        return None;
    };
    // The other headers (comment, and for Vorbis the setup) fill the pages before the audio.
    let mut packets: Vec<Vec<u8>> = vec![Vec::new()];
    let mut audio = 1;
    while packets.len() <= headers {
        let p = pages.get(audio)?;
        if (p.flags & CONTINUED != 0) == packets.last()?.is_empty() {
            return None;
        }
        let mut at = 0;
        for n in p.lacing {
            let end = at + usize::from(*n);
            packets.last_mut()?.extend_from_slice(&p.body[at..end]);
            at = end;
            if *n < 255 {
                packets.push(Vec::new());
            }
        }
        audio += 1;
    }
    // Exactly the headers, and the audio starts on a page of its own (both formats require it).
    if packets.len() != headers + 1
        || !packets[headers].is_empty()
        || pages.get(audio).is_none_or(|p| p.flags & CONTINUED != 0)
    {
        return None;
    }
    let magic: &[u8] = if headers == 2 {
        b"\x03vorbis"
    } else {
        b"OpusTags"
    };
    if !packets[0].starts_with(magic) || (headers == 2 && !packets[1].starts_with(b"\x05vorbis")) {
        return None;
    }
    // Too short to be a comment header at all (an empty one is as long as what replaces it).
    if packets[0].len() < comment.len() {
        return None;
    }
    // A header among the audio is a second stream that only lost its beginning flag.
    if header_in_audio(&pages[audio..], headers == 2) {
        return None;
    }
    packets[0] = comment;
    packets.truncate(headers);

    let mut out = Out::default();
    out.page(first.flags, first.granule, first.lacing, first.body);
    out.packets(&packets);
    for p in &pages[audio..] {
        out.page(p.flags, p.granule, p.lacing, p.body);
    }
    Some(out.bytes)
}

/// Whether a packet that starts on one of the audio `pages` is a header: in Vorbis every header
/// packet's first bit is set and every audio packet's is clear; an Opus one says its name.
fn header_in_audio(pages: &[Page<'_>], vorbis: bool) -> bool {
    let mut starts = true;
    for p in pages {
        // A page that does not go on with the last packet starts one, whatever came before.
        starts |= p.flags & CONTINUED == 0;
        let mut at = 0;
        for n in p.lacing {
            let body = &p.body[at..];
            if starts
                && if vorbis {
                    *n > 0 && body[0] & 1 == 1
                } else {
                    body.starts_with(b"OpusHead") || body.starts_with(b"OpusTags")
                }
            {
                return true;
            }
            starts = *n < 255;
            at += usize::from(*n);
        }
    }
    false
}

#[derive(Default)]
struct Out {
    bytes: Vec<u8>,
    sequence: u32,
}

impl Out {
    fn page(&mut self, flags: u8, granule: [u8; 8], lacing: &[u8], body: &[u8]) {
        let mut p = b"OggS\0".to_vec();
        p.push(flags);
        p.extend_from_slice(&granule);
        p.extend_from_slice(&SERIAL.to_le_bytes());
        p.extend_from_slice(&self.sequence.to_le_bytes());
        p.extend_from_slice(&[0; 4]);
        p.push(lacing.len() as u8);
        p.extend_from_slice(lacing);
        p.extend_from_slice(body);
        let sum = crc(&p).to_le_bytes();
        p[22..26].copy_from_slice(&sum);
        self.bytes.extend_from_slice(&p);
        self.sequence += 1;
    }

    /// Header packets on pages of their own (position 0; -1 where no packet ends on the page).
    fn packets(&mut self, packets: &[Vec<u8>]) {
        let body = packets.concat();
        let mut lacing = Vec::new();
        for p in packets {
            lacing.extend(std::iter::repeat_n(255u8, p.len() / 255));
            lacing.push((p.len() % 255) as u8);
        }
        let mut at = 0;
        let mut continued = false;
        for segs in lacing.chunks(255) {
            let end = at + segs.iter().map(|n| usize::from(*n)).sum::<usize>();
            let granule = if segs.iter().all(|n| *n == 255) {
                [0xFF; 8]
            } else {
                [0; 8]
            };
            let flags = if continued { CONTINUED } else { 0 };
            self.page(flags, granule, segs, &body[at..end]);
            continued = segs.last() == Some(&255);
            at = end;
        }
    }
}

/// Ogg's page checksum: CRC-32 with polynomial 0x04C11DB7, not reflected, from 0.
fn crc(b: &[u8]) -> u32 {
    b.iter().fold(0u32, |c, x| {
        (0..8).fold(c ^ (u32::from(*x) << 24), |c, _| {
            (c << 1) ^ if c >> 31 == 1 { 0x04C1_1DB7 } else { 0 }
        })
    })
}

#[cfg(test)]
mod tests {
    use super::super::sound_library::{check, synth_wav};
    use super::*;

    const CANARY: &[u8] = b"CANARY artist";

    fn has(b: &[u8], needle: &[u8]) -> bool {
        b.windows(needle.len()).any(|w| w == needle)
    }

    /// Cleaned: no canary, accepted by the own-sound check, as long as before, and stable.
    fn cleaned(tagged: &[u8]) -> Vec<u8> {
        assert!(has(tagged, CANARY), "the test file has its tag");
        let out = without_tags(tagged).unwrap();
        assert!(!has(&out, b"CANARY"));
        assert!(check(&out, "x").is_ok(), "{:?}", check(&out, "x"));
        assert_eq!(without_tags(&out).unwrap(), out);
        out
    }

    fn chunk(id: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut v = id.to_vec();
        v.extend_from_slice(&(body.len() as u32).to_le_bytes());
        v.extend_from_slice(body);
        if body.len() % 2 == 1 {
            v.push(0);
        }
        v
    }

    fn riff(chunks: &[Vec<u8>]) -> Vec<u8> {
        let body = chunks.concat();
        let mut v = b"RIFF".to_vec();
        v.extend_from_slice(&(body.len() as u32 + 4).to_le_bytes());
        v.extend_from_slice(b"WAVE");
        v.extend_from_slice(&body);
        v
    }

    #[test]
    fn a_wav_keeps_its_format_and_samples_only() {
        let plain = synth_wav(200, 8000);
        let (fmt, data) = (plain[12..36].to_vec(), plain[36..].to_vec());
        let info = [&b"INFOIART"[..], &14u32.to_le_bytes(), CANARY, b"\0"].concat();
        let tags = [
            chunk(b"LIST", &info),
            chunk(b"bext", CANARY),
            chunk(b"iXML", CANARY),
            chunk(b"id3 ", CANARY),
        ];
        // Before the format, between it and the samples, after them, and loose at the end.
        let mut w = tags.to_vec();
        w.push(fmt);
        w.extend(tags.to_vec());
        w.push(data);
        w.extend(tags);
        w.push(CANARY.to_vec());
        assert_eq!(cleaned(&riff(&w)), plain);
        // Notes in a longer format chunk go too.
        let long = [&plain[20..36], &13u16.to_le_bytes(), CANARY].concat();
        assert_eq!(
            cleaned(&riff(&[chunk(b"fmt ", &long), plain[36..].to_vec()])),
            plain
        );
    }

    #[test]
    fn a_float_or_extensible_wav_keeps_what_its_format_needs() {
        let samples = [0u8; 8 * 800];
        let base = |tag: u16| {
            let mut f = tag.to_le_bytes().to_vec();
            f.extend_from_slice(&2u16.to_le_bytes());
            f.extend_from_slice(&8000u32.to_le_bytes());
            f.extend_from_slice(&64_000u32.to_le_bytes());
            f.extend_from_slice(&8u16.to_le_bytes());
            f.extend_from_slice(&32u16.to_le_bytes());
            f
        };
        let ext = |sub: u16, tail: &[u8]| {
            let mut f = base(0xFFFE);
            f.extend_from_slice(&22u16.to_le_bytes());
            f.extend_from_slice(&32u16.to_le_bytes());
            f.extend_from_slice(&3u32.to_le_bytes());
            f.extend_from_slice(&sub.to_le_bytes());
            f.extend_from_slice(tail);
            f
        };
        for (fmt, fact) in [
            (base(3), true),
            (ext(3, &SUBFORMAT), true),
            (ext(1, &SUBFORMAT), false),
        ] {
            let out = cleaned(&riff(&[
                chunk(b"fmt ", &fmt),
                chunk(b"fact", CANARY),
                chunk(b"data", &samples),
            ]));
            assert_eq!(has(&out, &chunk(b"fact", &800u32.to_le_bytes())), fact);
            assert!(has(&out, &fmt));
        }
        // An unknown sub-format (or text in its place), and two formats: refused.
        for chunks in [
            vec![chunk(b"fmt ", &ext(3, b"CANARY artist!"))],
            vec![chunk(b"fmt ", &base(3)), chunk(b"fmt ", &base(3))],
        ] {
            let w = riff(&[chunks, vec![chunk(b"data", &samples)]].concat());
            assert!(without_tags(&w).unwrap_err().contains("safely"));
        }
    }

    fn frame(note: &[u8]) -> Vec<u8> {
        let mut f = vec![0u8; 417];
        f[..4].copy_from_slice(&[0xFF, 0xFB, 0x90, 0x00]);
        f[36..36 + note.len()].copy_from_slice(note);
        f
    }

    fn id3v2() -> Vec<u8> {
        let mut v = b"ID3\x04\0\0\0\0\0\x17TPE1\0\0\0\x0d\0\0".to_vec();
        v.extend_from_slice(CANARY);
        v
    }

    fn id3v1() -> Vec<u8> {
        let mut v = b"TAG".to_vec();
        v.extend_from_slice(CANARY);
        v.resize(128, 0);
        v
    }

    fn ape(header: bool) -> Vec<u8> {
        let edge = |flags: u32| {
            let mut v = b"APETAGEX".to_vec();
            v.extend_from_slice(&2000u32.to_le_bytes());
            v.extend_from_slice(&(CANARY.len() as u32 + 32).to_le_bytes());
            v.extend_from_slice(&1u32.to_le_bytes());
            v.extend_from_slice(&flags.to_le_bytes());
            v.extend_from_slice(&[0; 8]);
            v
        };
        let mut v = Vec::new();
        if header {
            v.extend(edge(0xA000_0000));
        }
        v.extend_from_slice(CANARY);
        v.extend(edge(if header { 0x8000_0000 } else { 0 }));
        v
    }

    #[test]
    fn an_mp3_keeps_its_audio_frames_only() {
        let audio = frame(b"").repeat(20);
        let info = frame(b"Info\0CANARY artist");
        for tagged in [
            [id3v2(), audio.clone()].concat(),
            [audio.clone(), id3v1()].concat(),
            [audio.clone(), ape(true)].concat(),
            [audio.clone(), ape(false)].concat(),
            [info, audio.clone()].concat(),
            [id3v2(), frame(b"Xing"), audio.clone(), ape(true), id3v1()].concat(),
            // A last frame cut short, with a tag in what is left of it.
            [audio.clone(), frame(b"")[..40].to_vec(), id3v1()].concat(),
        ] {
            assert_eq!(cleaned(&tagged), audio);
        }
        // Bytes that are neither audio nor a known tag: refused, never kept or guessed at.
        for odd in [
            [audio.clone(), CANARY.to_vec()].concat(),
            [audio.clone(), CANARY.to_vec(), id3v1()].concat(),
            [audio.clone(), CANARY.to_vec(), audio].concat(),
        ] {
            assert!(without_tags(&odd).unwrap_err().contains("safely"));
        }
    }

    fn ogg_file(opus: bool, comment: &[u8], serial2: bool) -> Vec<u8> {
        let mut o = Out::default();
        let (id, mut headers) = if opus {
            let mut h = b"OpusHead\x01\x01".to_vec();
            h.extend_from_slice(&312u16.to_le_bytes());
            h.extend_from_slice(&48_000u32.to_le_bytes());
            h.extend_from_slice(&[0; 3]);
            (h, vec![[b"OpusTags", comment].concat()])
        } else {
            let mut h = b"\x01vorbis\0\0\0\0\x01".to_vec();
            h.extend_from_slice(&44_100u32.to_le_bytes());
            h.extend_from_slice(&[0; 14]);
            let setup = [&b"\x05vorbis"[..], &[7; 3000]].concat();
            (h, vec![[b"\x03vorbis", comment].concat(), setup])
        };
        o.page(FIRST, [0; 8], &[id.len() as u8], &id);
        if serial2 {
            headers.push(b"third".to_vec());
        }
        o.packets(&headers);
        o.page(0, 20_000u64.to_le_bytes(), &[4, 4], b"bbbbdddd");
        o.page(LAST, 44_412u64.to_le_bytes(), &[4], b"ffff");
        o.bytes
    }

    #[test]
    fn an_ogg_gets_an_empty_comment_header_and_right_checksums() {
        // A name, then one with a cover picture that takes several pages.
        let art = [CANARY, &[0x55; 150_000]].concat();
        for opus in [false, true] {
            for comment in [CANARY, art.as_slice()] {
                let out = cleaned(&ogg_file(opus, comment, false));
                let mut at = 0;
                let mut pages = Vec::new();
                while at < out.len() {
                    let (p, len) = page(&out[at..]).expect("a page with a right checksum");
                    assert_eq!(le32(&out, at + 18), Some(pages.len() as u32));
                    at += len;
                    pages.push(p);
                }
                let headers = pages[1].body;
                if opus {
                    assert_eq!(headers, b"OpusTags\0\0\0\0\0\0\0\0");
                } else {
                    assert!(headers.starts_with(b"\x03vorbis\0\0\0\0\0\0\0\0\x01\x05vorbis"));
                    assert_eq!(headers.len(), 16 + 7 + 3000);
                }
                let audio: Vec<_> = pages[2..]
                    .iter()
                    .map(|p| (p.flags, u64::from_le_bytes(p.granule), p.body))
                    .collect();
                assert_eq!(
                    audio,
                    [(0, 20_000, &b"bbbbdddd"[..]), (4, 44_412, &b"ffff"[..])]
                );
            }
        }
    }

    #[test]
    fn an_ogg_that_is_not_one_whole_known_stream_is_refused() {
        let good = ogg_file(false, CANARY, false);
        let mut damaged = good.clone();
        *damaged.last_mut().unwrap() ^= 1;
        let mut other = good.clone();
        let mut second = ogg_file(true, CANARY, false);
        second[14] = 9;
        other.extend(second);
        for bad in [
            damaged,
            other,
            [good.clone(), good.clone()].concat(),
            [good.clone(), CANARY.to_vec()].concat(),
            good[..good.len() - 3].to_vec(),
            ogg_file(false, CANARY, true),
        ] {
            assert!(without_tags(&bad).unwrap_err().contains("safely"));
        }
        assert!(without_tags(b"hello").is_err());
    }

    /// The checksum against one a real encoder wrote, and real files: the bundled voice lines.
    #[test]
    fn real_ogg_files_come_out_whole() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../app/src/assets/voice/sedona");
        let mut n = 0;
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.extension().is_some_and(|x| x == "ogg") {
                let b = std::fs::read(&p).unwrap();
                let out = without_tags(&b).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
                let (a, z) = (check(&b, "x").unwrap(), check(&out, "x").unwrap());
                assert_eq!(a.duration_ms, z.duration_ms);
                assert!(has(&out, b"\x03vorbis\0\0\0\0\0\0\0\0\x01"));
                n += 1;
            }
        }
        assert!(n >= 5);
    }

    /// Refused, or cleaned with nothing of the tag in it.
    fn never_leaks(what: &str, b: &[u8]) {
        assert!(has(b, CANARY), "{what}: the test file has its tag");
        if let Ok(out) = without_tags(b) {
            assert!(!has(&out, b"CANARY"), "{what}: the tag came through");
        }
    }

    #[test]
    fn a_wav_whose_samples_claim_too_much_never_carries_a_later_chunk() {
        let plain = synth_wav(20, 8000);
        let real = le32(&plain, 40).unwrap();
        let info = [&b"INFOIART"[..], &14u32.to_le_bytes(), CANARY, b"\0"].concat();
        for tail in [
            chunk(b"LIST", &info),
            chunk(b"id3 ", CANARY),
            [chunk(b"bext", b"x"), chunk(b"iXML", CANARY)].concat(),
        ] {
            let mut w = [plain.clone(), tail.clone()].concat();
            let riff = w.len() as u32 - 8;
            let past = tail.len() as u32;
            for claim in (1..=30).map(|n| real + past + n).chain([
                0xFFFF_FFFF,
                0x7FFF_FFFF,
                // Not past the end of the file, but over the chunks after the samples.
                real + past,
                real + 30,
                real + 2,
            ]) {
                for riff in [riff, 0, 0xFFFF_FFFF] {
                    w[4..8].copy_from_slice(&riff.to_le_bytes());
                    w[40..44].copy_from_slice(&claim.to_le_bytes());
                    never_leaks(&format!("{claim:#x} of {real}"), &w);
                    assert!(
                        without_tags(&w).is_err(),
                        "{claim:#x}: refused, not guessed at"
                    );
                }
            }
        }
        // Text after the RIFF's own end, taken in by the samples' claim.
        let mut w = [plain.clone(), CANARY.to_vec()].concat();
        w[40..44].copy_from_slice(&(real + CANARY.len() as u32).to_le_bytes());
        never_leaks("past the RIFF", &w);
        // Samples that only look like letters are samples.
        let letters = b"LISTENTODATA".repeat(50);
        let w = riff(&[plain[12..36].to_vec(), chunk(b"data", &letters)]);
        assert_eq!(without_tags(&w).unwrap(), w);
    }

    #[test]
    fn an_mp3_tag_is_never_the_rest_of_a_cut_last_frame() {
        let audio = frame(b"").repeat(20);
        for tail in [
            id3v1(),
            ape(true),
            ape(false),
            [ape(true), id3v1()].concat(),
        ] {
            // The frame's header claims 417 bytes: the tag makes up what is missing.
            let cut = &frame(b"")[..417 - tail.len()];
            let b = [audio.as_slice(), cut, &tail].concat();
            never_leaks("whole with the tag", &b);
            assert_eq!(without_tags(&b).unwrap(), audio);
        }
        // Tags this does not take apart, in the same place: refused.
        let lyrics = [&b"LYRICSBEGININD00002"[..], CANARY, b"000045LYRICS200"].concat();
        let id3 = [id3v2(), b"3DI\x04\0\0\0\0\0\x17".to_vec()].concat();
        for tail in [lyrics, id3] {
            let b = [audio.as_slice(), &frame(b"")[..417 - tail.len()], &tail].concat();
            never_leaks("an odd tag", &b);
        }
    }

    #[test]
    fn an_ogg_ends_at_its_end_of_stream_page() {
        let good = ogg_file(false, b"nobody at all", false);
        assert!(without_tags(&good).is_ok());
        let mut o = Out {
            bytes: good.clone(),
            sequence: 9,
        };
        o.page(0, [0; 8], &[CANARY.len() as u8], CANARY);
        never_leaks("after the end", &o.bytes);
        assert!(without_tags(&o.bytes).is_err());
        // A second stream under the same serial with its beginning flag cleared, after a first
        // one that ends, and after one that does not.
        for ends in [true, false] {
            for opus in [false, true] {
                let mut o = Out::default();
                for file in [
                    ogg_file(opus, b"nobody at all", false),
                    ogg_file(opus, CANARY, false),
                ] {
                    let (mut at, first) = (0, o.bytes.is_empty());
                    while at < file.len() {
                        let (p, len) = page(&file[at..]).unwrap();
                        let mut flags = p.flags;
                        if !first {
                            flags &= !FIRST;
                        } else if !ends {
                            flags &= !LAST;
                        }
                        o.page(flags, p.granule, p.lacing, p.body);
                        at += len;
                    }
                }
                never_leaks("a second stream", &o.bytes);
                assert!(without_tags(&o.bytes).is_err(), "ends {ends}, opus {opus}");
            }
        }
    }

    /// Seeded changes to tagged files (an Ogg's checksums put right again): never a panic, never
    /// more bytes than came in, and the tag never comes through.
    #[test]
    fn seeded_changes_never_let_a_tag_through() {
        /// xorshift64: the same files every run.
        struct Rng(u64);
        impl Rng {
            fn below(&mut self, n: usize) -> usize {
                self.0 ^= self.0 << 13;
                self.0 ^= self.0 >> 7;
                self.0 ^= self.0 << 17;
                (self.0 % n.max(1) as u64) as usize
            }
        }
        fn repair(b: &mut [u8]) {
            let mut at = 0;
            while b.len() >= at + 27 && b[at..].starts_with(b"OggS") {
                let head = 27 + usize::from(b[at + 26]);
                let Some(lacing) = b.get(at + 27..at + head) else {
                    return;
                };
                let len = head + lacing.iter().map(|n| usize::from(*n)).sum::<usize>();
                let Some(p) = b.get_mut(at..at + len) else {
                    return;
                };
                p[22..26].fill(0);
                let sum = crc(p).to_le_bytes();
                p[22..26].copy_from_slice(&sum);
                at += len;
            }
        }
        let plain = synth_wav(20, 8000);
        let info = [&b"INFOIART"[..], &14u32.to_le_bytes(), CANARY, b"\0"].concat();
        let wav = riff(&[
            chunk(b"bext", CANARY),
            plain[12..36].to_vec(),
            chunk(b"iXML", CANARY),
            plain[36..].to_vec(),
            chunk(b"LIST", &info),
            chunk(b"id3 ", CANARY),
        ]);
        let mp3 = [
            id3v2(),
            // No tag in this one: with its name changed it is a frame like the others.
            frame(b"Info"),
            frame(b"").repeat(6),
            ape(true),
            id3v1(),
        ]
        .concat();
        let mut rng = Rng(0x5EED_C0DE_2026_1223);
        let mut cleaned = [0u32; 4];
        for (i, base) in [
            wav,
            mp3,
            ogg_file(false, CANARY, false),
            ogg_file(true, CANARY, false),
        ]
        .iter()
        .enumerate()
        {
            let ogg = i >= 2;
            // Where the structure is: the sizes, flags and headers, not the middle of the audio.
            let spots: Vec<usize> = (0..base.len())
                .filter(|&at| at < 100 || at + 260 > base.len() || base[at] != 0 && !ogg)
                .collect();
            for _ in 0..4000 {
                let mut b = base.clone();
                for _ in 0..1 + rng.below(3) {
                    let at = spots[rng.below(spots.len())].min(b.len() - 1);
                    match rng.below(6) {
                        0 => b[at] = 0,
                        1 => b[at] = 0xFF,
                        2 => b[at] ^= 1 << rng.below(8),
                        3 => b[at] = b[at].wrapping_add(rng.below(40) as u8),
                        4 => b.truncate((at + 1).max(16)),
                        _ => {
                            let n = rng.below(32);
                            let end = (at + n).min(b.len());
                            b.drain(at.max(4).min(end)..end);
                        }
                    }
                }
                if ogg {
                    repair(&mut b);
                }
                let Ok(out) = without_tags(&b) else { continue };
                cleaned[i] += 1;
                assert!(out.len() <= b.len(), "{i}: grew");
                assert!(
                    !has(&out, b"CANARY"),
                    "{i}: a tag came through: {}",
                    b.escape_ascii()
                );
            }
        }
        assert!(
            cleaned.iter().all(|n| *n > 100),
            "most were refused: {cleaned:?}"
        );
    }

    /// Cut or changed anywhere, a file is cleaned or refused, never a panic.
    #[test]
    fn broken_files_never_panic() {
        let audio = [id3v2(), frame(b"Info").repeat(3), ape(true), id3v1()].concat();
        for f in [synth_wav(20, 8000), audio, ogg_file(false, CANARY, false)] {
            for i in 0..f.len() {
                let _ = without_tags(&f[..i]);
                let mut g = f.clone();
                g[i] = 0xFF;
                let _ = without_tags(&g);
            }
        }
    }
}
