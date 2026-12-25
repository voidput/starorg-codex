//! Names, sizes and checksums of chosen archive entries, straight from the central directory.
//!
//! StarBreaker's index of the whole archive takes about 900 MB while it is built and leaves
//! out CIG's own hash of an entry, so telling whether a patch touched the files we read would
//! cost a long-lived process more than the answer is worth. This streams the directory that
//! [`crate::eocd`] locates and keeps only the entries asked for. The fields are read as
//! StarBreaker reads them (`read_entry`); a test compares the two.
//!
//! `crc32` is CRC-32C of the content (see [`crate::extract`]). [`Entry::stored_sha256`] is
//! CIG's extra field `0x5003`: SHA-256 of the entry's bytes as stored (compressed), so it can
//! change when the content does not.

use crate::eocd::{self, EocdError};
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;

const ENTRY_SIG: u32 = 0x0201_4B50;
const ENTRY_LEN: usize = 46;

#[derive(Debug, thiserror::Error)]
pub enum DirectoryError {
    #[error("cannot read the archive's directory: {0}")]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Eocd(#[from] EocdError),
    #[error("p4k v2 container: its directory is not read here")]
    V2,
    #[error("archive directory entry {0} is damaged")]
    Entry(u64),
    #[error("the archive's directory is {declared} bytes, its entries take {read}")]
    Size { declared: u64, read: u64 },
}

/// One entry of the central directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// `/` separated, case as stored.
    pub name: String,
    pub crc32: u32,
    pub uncompressed_size: u64,
    pub stored_sha256: Option<[u8; 32]>,
}

fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}
fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// The entries `select` picks by name (`/` separated), in directory order. Fails unless the
/// directory is whole: as many entries as declared, in exactly the bytes declared.
pub fn entries(
    p4k: &Path,
    mut select: impl FnMut(&str) -> bool,
) -> Result<Vec<Entry>, DirectoryError> {
    let mut file = std::fs::File::open(p4k)?;
    let at = eocd::read_located(&mut file)?.ok_or(DirectoryError::V2)?;
    file.seek(SeekFrom::Start(at.offset))?;
    let mut r = BufReader::with_capacity(1 << 20, file.take(at.size));
    let mut out = Vec::new();
    let mut head = [0u8; ENTRY_LEN];
    let mut rest = Vec::new();
    let mut read = 0u64;
    for i in 0..at.entries {
        r.read_exact(&mut head)?;
        if u32_at(&head, 0) != ENTRY_SIG {
            return Err(DirectoryError::Entry(i));
        }
        let name_len = usize::from(u16_at(&head, 28));
        let extra_len = usize::from(u16_at(&head, 30));
        let comment_len = usize::from(u16_at(&head, 32));
        rest.resize(name_len + extra_len + comment_len, 0);
        r.read_exact(&mut rest)?;
        read += (ENTRY_LEN + rest.len()) as u64;
        for b in &mut rest[..name_len] {
            if *b == b'\\' {
                *b = b'/';
            }
        }
        let name = std::str::from_utf8(&rest[..name_len]).map_err(|_| DirectoryError::Entry(i))?;
        if !select(name) {
            continue;
        }
        let (uncompressed_size, stored_sha256) =
            extra(&head, &rest[name_len..name_len + extra_len]).ok_or(DirectoryError::Entry(i))?;
        out.push(Entry {
            name: name.to_string(),
            crc32: u32_at(&head, 16),
            uncompressed_size,
            stored_sha256,
        });
    }
    if read != at.size {
        return Err(DirectoryError::Size {
            declared: at.size,
            read,
        });
    }
    Ok(out)
}

/// The uncompressed size and [`Entry::stored_sha256`] of an entry; `None` when a 64-bit size
/// is announced but not there.
fn extra(head: &[u8; ENTRY_LEN], mut x: &[u8]) -> Option<(u64, Option<[u8; 32]>)> {
    let size32 = u32_at(head, 24);
    let mut size = (size32 != u32::MAX).then_some(u64::from(size32));
    let mut sha = None;
    while x.len() >= 4 {
        let tag = u16_at(x, 0);
        // CIG's lengths count the 4 bytes of tag and length, those of plain ZIP do not; for
        // 0x0001 the fields present say how long it is.
        let len = if tag == 0x0001 {
            let wide = [size32, u32_at(head, 20), u32_at(head, 42)]
                .iter()
                .filter(|v| **v == u32::MAX)
                .count();
            4 + 8 * wide + 4 * usize::from(u16_at(head, 34) == u16::MAX)
        } else {
            usize::from(u16_at(x, 2)).max(4)
        };
        let field = x.get(4..len)?;
        match tag {
            0x0001 if size.is_none() => {
                size = Some(u64::from_le_bytes(field.get(..8)?.try_into().ok()?));
            }
            0x5003 => sha = field.try_into().ok(),
            _ => {}
        }
        x = &x[len..];
    }
    Some((size?, sha))
}

/// Archives in CIG's layout for tests (feature `synthetic-dcb`).
#[cfg(any(test, feature = "synthetic-dcb"))]
pub mod synthetic {
    /// `files` (name, content) stored in that order after `lead` bytes, each entry with CIG's
    /// ZIP64, `0x5000`, `0x5002` and `0x5003` extra fields, then the ZIP64 records, the end
    /// record and some trailing bytes. `crc` gives an entry's checksum field.
    pub fn archive_with(
        files: &[(&str, &[u8])],
        lead: usize,
        crc: impl Fn(&str, &[u8]) -> u32,
    ) -> Vec<u8> {
        let mut out = vec![0xAA; lead];
        let mut dir = Vec::new();
        for (name, data) in files {
            let sum = crc(name, data);
            let len = data.len() as u64;
            let at = out.len() as u64;
            let mut common = Vec::new();
            for v in [45u16, 0, 0, 0, 0x5821] {
                common.extend(v.to_le_bytes());
            }
            common.extend(sum.to_le_bytes());

            out.extend(0x0403_4B50u32.to_le_bytes());
            out.extend(&common);
            out.extend((len as u32).to_le_bytes());
            out.extend((len as u32).to_le_bytes());
            out.extend((name.len() as u16).to_le_bytes());
            out.extend(0u16.to_le_bytes());
            out.extend(name.as_bytes());
            out.extend(*data);

            let mut x = Vec::new();
            x.extend([1u8, 0, 32, 0]);
            for v in [len, len, at] {
                x.extend(v.to_le_bytes());
            }
            x.extend(0u32.to_le_bytes());
            x.extend([0x00, 0x50, 132, 0]);
            x.extend([0x11; 128]);
            x.extend([0x02, 0x50, 6, 0, 0, 0]);
            x.extend([0x03, 0x50, 36, 0]);
            // Any 32 bytes that follow the stored content will do.
            for k in 0..8u32 {
                x.extend(crc32c::crc32c_append(k, data).to_le_bytes());
            }
            dir.extend(super::ENTRY_SIG.to_le_bytes());
            dir.extend(45u16.to_le_bytes());
            dir.extend(&common);
            dir.extend([0xFF; 8]);
            dir.extend((name.len() as u16).to_le_bytes());
            dir.extend((x.len() as u16).to_le_bytes());
            dir.extend(0u16.to_le_bytes());
            dir.extend([0xFF; 2]);
            dir.extend([0u8; 6]);
            dir.extend([0xFF; 4]);
            dir.extend(name.as_bytes());
            dir.extend(x);
        }
        let dir_at = out.len() as u64;
        out.extend(&dir);
        let record = out.len() as u64;
        out.extend(0x0606_4B50u32.to_le_bytes());
        out.extend(44u64.to_le_bytes());
        out.extend([45, 0, 45, 0]);
        out.extend([0u8; 8]);
        for v in [
            files.len() as u64,
            files.len() as u64,
            dir.len() as u64,
            dir_at,
        ] {
            out.extend(v.to_le_bytes());
        }
        out.extend(0x0706_4B50u32.to_le_bytes());
        out.extend(0u32.to_le_bytes());
        out.extend(record.to_le_bytes());
        out.extend(1u32.to_le_bytes());
        out.extend(0x0605_4B50u32.to_le_bytes());
        out.extend([0xFF; 16]);
        out.extend(16u16.to_le_bytes());
        out.extend([0xAB; 16]);
        out.extend([0x5A; 3000]);
        out
    }

    /// [`archive_with`] CRC-32C checksums, as CIG's are.
    pub fn archive(files: &[(&str, &[u8])], lead: usize) -> Vec<u8> {
        archive_with(files, lead, |_, d| crc32c::crc32c(d))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extract::{open_checked, read_checked};

    const FILES: &[(&str, &[u8])] = &[
        ("Data\\Game2.dcb", b"datacore"),
        ("Data\\Libs\\a.xml", b"<a/>"),
        ("Data\\empty.txt", b""),
    ];

    fn write(bytes: &[u8]) -> (tempfile::TempDir, std::path::PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("Data.p4k");
        std::fs::write(&p, bytes).unwrap();
        (d, p)
    }

    #[test]
    fn reads_what_starbreaker_reads() {
        for bytes in [
            synthetic::archive(FILES, 77),
            crate::assets::synthetic::zip(
                &FILES
                    .iter()
                    .map(|(n, d)| (*n, d.to_vec()))
                    .collect::<Vec<_>>(),
            ),
        ] {
            let (_d, p) = write(&bytes);
            let got = entries(&p, |_| true).unwrap();
            let (archive, _) = open_checked(&p).unwrap();
            assert_eq!(got.len(), archive.parsed_entries());
            for (e, (name, data)) in got.iter().zip(FILES) {
                let sb = archive.entry(name).unwrap();
                assert_eq!(e.name, sb.name.replace('\\', "/"));
                assert_eq!(
                    (e.crc32, e.uncompressed_size),
                    (sb.crc32, data.len() as u64)
                );
                assert_eq!(sb.uncompressed_size, e.uncompressed_size);
                assert_eq!(read_checked(&archive, &sb, 1 << 20).unwrap(), *data);
            }
        }
    }

    #[test]
    fn keeps_only_the_selected_entries_with_their_hash() {
        let (_d, p) = write(&synthetic::archive(FILES, 0));
        let got = entries(&p, |n| n == "Data/Libs/a.xml").unwrap();
        assert_eq!(got.len(), 1);
        assert!(got[0].stored_sha256.is_some());
    }

    #[test]
    fn a_damaged_directory_is_an_error_not_a_shorter_list() {
        let good = synthetic::archive(FILES, 0);
        let at = good
            .windows(4)
            .rposition(|w| w == ENTRY_SIG.to_le_bytes())
            .unwrap();
        let mut bad = good.clone();
        bad[at] = 0;
        let (_d, p) = write(&bad);
        assert!(matches!(
            entries(&p, |_| true),
            Err(DirectoryError::Entry(2))
        ));
        // One entry fewer declared than the directory holds.
        let rec = good
            .windows(4)
            .rposition(|w| w == 0x0606_4B50u32.to_le_bytes())
            .unwrap();
        let mut bad = good.clone();
        bad[rec + 32] = 2;
        let (_d, p) = write(&bad);
        assert!(matches!(
            entries(&p, |_| true),
            Err(DirectoryError::Size { .. })
        ));
        // Cut in the middle, and not an archive.
        for bytes in [&good[..at], b"p4k"] {
            let (_d, p) = write(bytes);
            assert!(entries(&p, |_| true).is_err());
        }
    }
}
