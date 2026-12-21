//! The pairing QR code on the PC's LAN card (docs/plans/specs/telemetry-lan-view.md, stage 4):
//! the open window's `http://<ip>:<port>/#q=<secret>` URL as an SVG, drawn here from our own
//! data (no markup from anyone else) and shown by the window as an `<img>` data URL.
//!
//! Error correction M, a quiet zone of 4 modules, black on white whatever the theme (scanners
//! need the contrast), one SVG unit per module (the window scales it). The encoder (`qrcode`,
//! SVG only) is linked only with the `lan` feature and in tests: a build without LAN view has
//! no pairing window, and so no code to draw.

/// Modules of white around the code (the QR standard's minimum for a normal code).
pub const QUIET_ZONE: u32 = 4;

/// The QR code of `url` as a standalone SVG document; `None` if it cannot be encoded (too long:
/// never for a pairing URL) or this build has no encoder.
#[cfg(any(feature = "lan", test))]
pub fn svg(url: &str) -> Option<String> {
    use qrcode::render::{Renderer, svg};
    let code =
        qrcode::QrCode::with_error_correction_level(url.as_bytes(), qrcode::EcLevel::M).ok()?;
    let colors = code.to_colors();
    Some(
        Renderer::<svg::Color<'_>>::new(&colors, code.width(), QUIET_ZONE)
            .quiet_zone(true)
            .module_dimensions(1, 1)
            .dark_color(svg::Color("#000000"))
            .light_color(svg::Color("#ffffff"))
            .build(),
    )
}

/// A build without LAN view draws nothing (no window is ever open there).
#[cfg(not(any(feature = "lan", test)))]
pub fn svg(_url: &str) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use qrcode::{Color, EcLevel, QrCode, Version};

    /// The dark modules of one of our SVGs, read back from its path (`M{x} {y}h1v1h-1z` per
    /// module), as a `size` x `size` grid including the quiet zone.
    fn modules(svg: &str) -> (usize, Vec<bool>) {
        let size: usize = svg
            .split("viewBox=\"0 0 ")
            .nth(1)
            .and_then(|r| r.split(' ').next())
            .and_then(|w| w.parse().ok())
            .expect("a viewBox");
        let d = svg
            .rsplit("d=\"")
            .next()
            .and_then(|r| r.split('"').next())
            .expect("the modules' path");
        let mut grid = vec![false; size * size];
        for m in d.split('M').filter(|m| !m.is_empty()) {
            assert!(m.ends_with("h1v1h-1z"), "one module per rectangle: {m}");
            let xy = m.trim_end_matches("h1v1h-1z");
            let (x, y) = xy.split_once(' ').unwrap();
            let (x, y): (usize, usize) = (x.parse().unwrap(), y.parse().unwrap());
            grid[y * size + x] = true;
        }
        (size, grid)
    }

    /// A fresh pairing secret from the OS random source (22 base64url characters): the tests
    /// only need "some secret", never a fixed one.
    fn random_secret() -> String {
        starorg_lan::crypto::b64url(
            &starorg_lan::crypto::random_bytes::<16>().expect("the OS random source"),
        )
    }

    const URL: &str = "http://192.168.1.20:8766/#q=AAAAAAAAAAAAAAAAAAAAAA";

    /// The SVG holds exactly the code of the URL at ECC M, inside a white quiet zone of 4.
    #[test]
    fn the_svg_is_the_url_at_ecc_m_with_a_quiet_zone() {
        let svg = svg(URL).unwrap();
        let code = QrCode::with_error_correction_level(URL, EcLevel::M).unwrap();
        assert_eq!(code.error_correction_level(), EcLevel::M);
        // 51 bytes at M: version 4 (33 x 33 modules).
        assert_eq!(code.version(), Version::Normal(4));
        let w = code.width();
        let (size, grid) = modules(&svg);
        assert_eq!(size, w + 2 * QUIET_ZONE as usize);
        let q = QUIET_ZONE as usize;
        let colors = code.to_colors();
        for y in 0..size {
            for x in 0..size {
                let inner = (q..q + w).contains(&x) && (q..q + w).contains(&y);
                let want = inner && colors[(y - q) * w + (x - q)] == Color::Dark;
                assert_eq!(grid[y * size + x], want, "module {x},{y}");
            }
        }
        // Black on white, sharp module edges, and nothing but the drawing.
        assert!(svg.contains("fill=\"#ffffff\"") && svg.contains("fill=\"#000000\""));
        assert!(svg.contains("shape-rendering=\"crispEdges\""));
        assert!(!svg.contains("<script") && !svg.contains("href"));
    }

    /// A tiny reader for what the window shows: the symbol inside the quiet zone, read the way
    /// a scanner does (ISO/IEC 18004): format bits, unmask, the zigzag data order, the two
    /// interleaved blocks of version 4-M, then the segments. No Reed-Solomon correction: the
    /// symbol is read as drawn.
    fn read(grid: &[bool], size: usize, code: &QrCode) -> (EcLevel, String) {
        let q = QUIET_ZONE as usize;
        let w = size - 2 * q;
        let at = |x: usize, y: usize| grid[(y + q) * size + x + q];
        // Format: 15 bits next to the top-left finder, most significant first.
        const FORMAT: [(usize, usize); 15] = [
            (0, 8),
            (1, 8),
            (2, 8),
            (3, 8),
            (4, 8),
            (5, 8),
            (7, 8),
            (8, 8),
            (8, 7),
            (8, 5),
            (8, 4),
            (8, 3),
            (8, 2),
            (8, 1),
            (8, 0),
        ];
        let f = FORMAT
            .iter()
            .fold(0u16, |a, &(x, y)| a << 1 | u16::from(at(x, y)))
            ^ 0b101_0100_0001_0010;
        let ec = match f >> 13 {
            0b01 => EcLevel::L,
            0b00 => EcLevel::M,
            0b11 => EcLevel::Q,
            _ => EcLevel::H,
        };
        let mask = (f >> 10) & 7;
        let masked = |x: usize, y: usize| {
            let (i, j) = (y, x);
            match mask {
                0 => (i + j) % 2 == 0,
                1 => i % 2 == 0,
                2 => j % 3 == 0,
                3 => (i + j) % 3 == 0,
                4 => (i / 2 + j / 3) % 2 == 0,
                5 => (i * j) % 2 + (i * j) % 3 == 0,
                6 => ((i * j) % 2 + (i * j) % 3) % 2 == 0,
                _ => ((i + j) % 2 + (i * j) % 3) % 2 == 0,
            }
        };
        // Data modules: column pairs from the right, up then down, skipping the timing column.
        let mut bits = Vec::new();
        let mut right = w - 1;
        let mut up = true;
        loop {
            for k in 0..w {
                let y = if up { w - 1 - k } else { k };
                for x in [right, right - 1] {
                    if !code.is_functional(x, y) {
                        bits.push(at(x, y) ^ masked(x, y));
                    }
                }
            }
            up = !up;
            if right < 3 {
                break;
            }
            right -= 2;
            if right == 6 {
                right = 5;
            }
        }
        let bytes: Vec<u8> = bits
            .chunks(8)
            .filter(|c| c.len() == 8)
            .map(|c| c.iter().fold(0u8, |a, &b| a << 1 | u8::from(b)))
            .collect();
        // Version 4-M: two blocks of 32 data codewords, interleaved.
        assert_eq!(code.version(), Version::Normal(4));
        let data: Vec<u8> = (0..2)
            .flat_map(|b| (0..32).map(move |i| (b, i)))
            .map(|(b, i)| bytes[i * 2 + b])
            .collect();
        let bit = |n: usize| data[n / 8] >> (7 - n % 8) & 1 == 1;
        let mut pos = 0;
        let mut take = |n: usize| {
            let v = (pos..pos + n).fold(0usize, |a, i| a << 1 | usize::from(bit(i)));
            pos += n;
            v
        };
        const ALNUM: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:";
        let mut out = Vec::new();
        loop {
            match take(4) {
                0 => break,
                0b0100 => {
                    let n = take(8);
                    out.extend((0..n).map(|_| take(8) as u8));
                }
                0b0001 => {
                    let mut n = take(10);
                    while n > 0 {
                        let (digits, width) = match n {
                            1 => (1, 4),
                            2 => (2, 7),
                            _ => (3, 10),
                        };
                        out.extend(format!("{:0digits$}", take(width)).bytes());
                        n -= digits;
                    }
                }
                0b0010 => {
                    let mut n = take(9);
                    while n > 0 {
                        if n == 1 {
                            out.push(ALNUM[take(6)]);
                            n = 0;
                        } else {
                            let v = take(11);
                            out.extend([ALNUM[v / 45], ALNUM[v % 45]]);
                            n -= 2;
                        }
                    }
                }
                m => panic!("unexpected mode {m:04b}"),
            }
        }
        (ec, String::from_utf8(out).unwrap())
    }

    /// What the window shows reads back as the URL, at ECC M.
    #[test]
    fn the_svg_reads_back_as_the_url() {
        let random = format!("http://10.2.43.225:8766/#q={}", random_secret());
        for url in [
            URL,
            random.as_str(),
            "http://192.168.100.200:65535/#q=_-_-_-_-_-_-_-_-_-_-_-",
        ] {
            let code = QrCode::with_error_correction_level(url, EcLevel::M).unwrap();
            let (size, grid) = modules(&svg(url).unwrap());
            assert_eq!(read(&grid, size, &code), (EcLevel::M, url.to_owned()));
        }
    }

    /// The longest pairing URL (a 15-character address and a 5-digit port) still fits version
    /// 4, so the module size on the card never shrinks below 200 / 41 px.
    #[test]
    fn every_pairing_url_fits_version_4() {
        let longest = "http://255.255.255.255:65535/#q=AAAAAAAAAAAAAAAAAAAAAA";
        let code = QrCode::with_error_correction_level(longest, EcLevel::M).unwrap();
        assert_eq!(code.version(), Version::Normal(4));
    }

    /// The secret is in the drawing only: the SVG never carries the URL or its fragment as
    /// text.
    #[test]
    fn no_secret_as_text_in_the_svg() {
        let secret = random_secret();
        let url = format!("http://10.0.0.7:8766/#q={secret}");
        let svg = svg(&url).unwrap();
        assert!(!svg.contains(&secret) && !svg.contains("#q=") && !svg.contains("10.0.0.7"));
        assert_ne!(svg, super::svg(URL).unwrap(), "another URL, another code");
    }
}
