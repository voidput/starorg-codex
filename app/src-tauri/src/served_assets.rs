//! A second page's files served by exact route from Vite's manifest: one Vite entry (an HTML
//! file) and the files it loads statically, never another entry's own chunks, never a lazy
//! import. Shared by any loopback or LAN page the app serves from its own built files; the
//! stream overlay (crate::overlay) uses it for `overlay.html`. (LAN view's `lan/assets.rs`
//! does the same for `remote.html` and can move onto this module once both have landed.)
//!
//! No prefix route, no path joining: nothing from a request ever reaches a file lookup.

use crate::lan::assets::RemoteAssets;
use serde_json::Value;
use std::collections::BTreeSet;
use std::sync::Arc;

/// The build output's manifest (vite.config.ts `build.manifest`; one file for every entry).
pub const MANIFEST: &str = "remote-manifest.json";

/// The files of `entry`'s closure in `manifest`: the entry's `file`, `css` and `assets`, and
/// the same of every chunk it imports statically (`imports`), transitively; never a lazy
/// import (`dynamicImports`). Only plain relative paths are kept.
pub fn closure_of(manifest: &Value, entry: &str) -> Vec<String> {
    let mut out = BTreeSet::new();
    let mut seen = BTreeSet::new();
    let mut todo = vec![entry.to_owned()];
    while let Some(key) = todo.pop() {
        if !seen.insert(key.clone()) {
            continue;
        }
        let Some(chunk) = manifest.get(&key) else {
            continue;
        };
        if let Some(f) = chunk.get("file").and_then(Value::as_str) {
            out.insert(f.to_owned());
        }
        for field in ["css", "assets"] {
            for f in chunk[field].as_array().into_iter().flatten() {
                if let Some(f) = f.as_str() {
                    out.insert(f.to_owned());
                }
            }
        }
        for k in chunk["imports"].as_array().into_iter().flatten() {
            if let Some(k) = k.as_str() {
                todo.push(k.to_owned());
            }
        }
    }
    out.into_iter().filter(|p| plain(p)).collect()
}

fn plain(p: &str) -> bool {
    !p.is_empty()
        && !p.starts_with('/')
        && !p.contains("..")
        && !p.contains("//")
        && !p.contains('\\')
        && !p.contains('?')
        && !p.contains('#')
        && !p.contains('%')
        && p.bytes().all(|b| b.is_ascii_graphic())
}

/// One file to serve: its route, bytes and media type, and whether it is content-hashed.
#[derive(Clone)]
pub struct Served {
    pub route: String,
    pub bytes: Arc<Vec<u8>>,
    pub content_type: String,
    pub immutable: bool,
}

/// The entry's HTML (`None` without a manifest or that entry: a build of the window alone)
/// and one [`Served`] per closure file, with a short hash of the manifest (the build id).
pub struct Page {
    pub html: Arc<Vec<u8>>,
    pub files: Vec<Served>,
    /// Closure files read only when first asked for ([`LAZY_EXT`]: the voice lines, about
    /// 10 MB in all, most never played).
    pub lazy: Vec<Lazy>,
    pub manifest_hash: String,
}

/// File extensions served from [`Page::lazy`]: not read when the server starts.
pub const LAZY_EXT: &[&str] = &["ogg"];

/// A closure file read on its first request: its route, the build path to read and its type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lazy {
    pub route: String,
    pub path: String,
    pub content_type: String,
    pub immutable: bool,
}

pub fn page(assets: &dyn RemoteAssets, entry: &str) -> Option<Page> {
    let (m, _) = assets.get(MANIFEST)?;
    let manifest = serde_json::from_slice::<Value>(&m).ok()?;
    manifest.get(entry)?;
    let (html, _) = assets.get(entry)?;
    let mut files = Vec::new();
    let mut lazy = Vec::new();
    for f in closure_of(&manifest, entry) {
        if f == entry {
            continue;
        }
        if LAZY_EXT.contains(&f.rsplit('.').next().unwrap_or_default()) {
            lazy.push(Lazy {
                route: format!("/{f}"),
                content_type: media_type(&f, "application/octet-stream"),
                immutable: f.starts_with("assets/"),
                path: f,
            });
            continue;
        }
        if let Some((bytes, t)) = assets.get(&f) {
            files.push(Served {
                route: format!("/{f}"),
                bytes: Arc::new(bytes),
                content_type: media_type(&f, &t),
                immutable: f.starts_with("assets/"),
            });
        }
    }
    Some(Page {
        html: Arc::new(html),
        files,
        lazy,
        manifest_hash: short_hash(&m),
    })
}

/// FNV-1a over the bytes, 8 hex characters.
pub fn short_hash(b: &[u8]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for x in b {
        h ^= u64::from(*x);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{:08x}", (h >> 32) as u32 ^ h as u32)
}

/// The media type by extension (the resolver's guess when unknown).
pub fn media_type(path: &str, guess: &str) -> String {
    let ext = path.rsplit('.').next().unwrap_or_default();
    match ext {
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "json" => "application/json",
        // Voice pack lines (LAN view and the stream overlay play them).
        "ogg" => "audio/ogg",
        _ => guess,
    }
    .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lan::assets::MemoryAssets;
    use serde_json::json;

    #[test]
    fn closure_follows_static_imports_of_one_entry_only() {
        let m = json!({
            "overlay.html": {"file": "assets/overlay-a1.js", "css": ["assets/overlay-b2.css"],
                "imports": ["_shared-c3.js"], "dynamicImports": ["src/lib/contract/mock.ts"]},
            "_shared-c3.js": {"file": "assets/shared-c3.js", "assets": ["assets/inter-d4.woff2"]},
            "remote.html": {"file": "assets/remote-e5.js", "imports": ["_shared-c3.js"]},
            "src/lib/contract/mock.ts": {"file": "assets/mock-g7.js"},
            "index.html": {"file": "assets/index-f6.js"},
        });
        assert_eq!(
            closure_of(&m, "overlay.html"),
            vec![
                "assets/inter-d4.woff2",
                "assets/overlay-a1.js",
                "assets/overlay-b2.css",
                "assets/shared-c3.js",
            ]
        );
        let bad = json!({"overlay.html": {"file": "../x", "css": ["a//b.css", "%2e%2e/c.css", "/d.css"]}});
        assert!(closure_of(&bad, "overlay.html").is_empty());
    }

    #[test]
    fn voice_lines_are_not_read_when_the_page_is_built() {
        use std::sync::Mutex;
        struct Counting(MemoryAssets, Mutex<Vec<String>>);
        impl RemoteAssets for Counting {
            fn get(&self, path: &str) -> Option<(Vec<u8>, String)> {
                self.1.lock().unwrap().push(path.to_owned());
                self.0.get(path)
            }
        }
        let a = Counting(
            MemoryAssets(vec![
                (
                    MANIFEST.into(),
                    br#"{"overlay.html":{"file":"assets/o.js","assets":["assets/v-1.ogg"]}}"#
                        .to_vec(),
                    "application/json".into(),
                ),
                (
                    "overlay.html".into(),
                    b"<html>".to_vec(),
                    "text/html".into(),
                ),
                (
                    "assets/o.js".into(),
                    b"1".to_vec(),
                    "text/javascript".into(),
                ),
                ("assets/v-1.ogg".into(), vec![0; 64], "audio/ogg".into()),
            ]),
            Mutex::default(),
        );
        let p = page(&a, "overlay.html").unwrap();
        assert!(!a.1.lock().unwrap().iter().any(|f| f.ends_with(".ogg")));
        assert_eq!(p.files.len(), 1);
        assert_eq!(
            p.lazy,
            vec![Lazy {
                route: "/assets/v-1.ogg".into(),
                path: "assets/v-1.ogg".into(),
                content_type: "audio/ogg".into(),
                immutable: true,
            }]
        );
    }

    #[test]
    fn page_needs_the_manifest_and_the_entry() {
        assert!(page(&MemoryAssets::default(), "overlay.html").is_none());
        let a = MemoryAssets(vec![
            (
                MANIFEST.into(),
                br#"{"overlay.html":{"file":"assets/o.js"}}"#.to_vec(),
                "application/json".into(),
            ),
            (
                "overlay.html".into(),
                b"<html>".to_vec(),
                "text/html".into(),
            ),
            ("assets/o.js".into(), b"js".to_vec(), "x".into()),
            ("assets/index.js".into(), b"main".to_vec(), "x".into()),
        ]);
        let p = page(&a, "overlay.html").unwrap();
        let routes: Vec<&str> = p.files.iter().map(|f| f.route.as_str()).collect();
        assert_eq!(routes, ["/assets/o.js"]);
        assert!(p.files[0].immutable);
        assert_eq!(p.manifest_hash.len(), 8);
        assert!(page(&a, "remote.html").is_none());
    }
}
