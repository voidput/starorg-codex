//! The paired page's files: the second Vite entry (`app/remote.html` -> `src/remote.ts`) and
//! the files it loads, as built into the app.
//!
//! One exact route per file in the remote entry's closure in Vite's manifest
//! (`remote-manifest.json` in the build output: the entry's script, its CSS, the chunks it
//! imports statically, and their assets such as fonts). No prefix route, no path joining,
//! nothing from the request ever reaches a file lookup: the main app's own chunks are not
//! served. Lazy imports are not followed but for one, the Screens tab ([`LAZY_SCREENS`]): the
//! paired page loads none of the others (they are the
//! window's IPC bridge, the in-browser mock of `?backend=mock` and window-only notices).

use serde_json::Value;
use std::collections::BTreeSet;
use std::sync::Arc;

/// The build output's manifest file (vite.config.ts `build.manifest`).
pub const MANIFEST: &str = "remote-manifest.json";
/// The one lazy chunk the paired page loads: its Screens tab (the designer's drawing part),
/// fetched when the tab is opened. Its closure is served too.
pub const LAZY_SCREENS: &str = "src/components/remote/RemoteScreens.svelte";
/// The remote entry's key in it (and its HTML file).
pub const ENTRY: &str = "remote.html";

/// Where the built files are read from: the app's embedded assets ([`TauriAssets`]), or a
/// map in tests ([`MemoryAssets`]).
pub trait RemoteAssets: Send + Sync {
    /// The bytes of a build output file (a path relative to the output folder, no leading
    /// slash), and its media type.
    fn get(&self, path: &str) -> Option<(Vec<u8>, String)>;
}

/// The app's own frontend files (embedded in a release build; read from the build output
/// folder by Tauri in a dev build).
pub struct TauriAssets<R: tauri::Runtime>(pub tauri::AppHandle<R>);

impl<R: tauri::Runtime> RemoteAssets for TauriAssets<R> {
    fn get(&self, path: &str) -> Option<(Vec<u8>, String)> {
        let a = self.0.asset_resolver().get(path.to_owned())?;
        Some((a.bytes().to_vec(), a.mime_type().to_owned()))
    }
}

/// Files in memory (tests).
#[derive(Default)]
pub struct MemoryAssets(pub Vec<(String, Vec<u8>, String)>);

impl RemoteAssets for MemoryAssets {
    fn get(&self, path: &str) -> Option<(Vec<u8>, String)> {
        self.0
            .iter()
            .find(|(p, ..)| p == path)
            .map(|(_, b, t)| (b.clone(), t.clone()))
    }
}

/// The files of the remote entry's closure, from the manifest: the entry's `file`, `css`
/// and `assets`, and the same of every chunk it imports statically (`imports`), transitively;
/// never a lazy import (`dynamicImports`) but [`LAZY_SCREENS`]. Only plain relative paths are kept (no `..`, no
/// leading `/`, no `\`).
pub fn closure(manifest: &Value) -> Vec<String> {
    let mut out = BTreeSet::new();
    let mut seen = BTreeSet::new();
    let mut todo = vec![ENTRY.to_owned()];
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
        for k in chunk["dynamicImports"].as_array().into_iter().flatten() {
            if k.as_str() == Some(LAZY_SCREENS) {
                todo.push(LAZY_SCREENS.to_owned());
            }
        }
    }
    out.into_iter().filter(|p| plain(p)).collect()
}

fn plain(p: &str) -> bool {
    !p.is_empty()
        && !p.starts_with('/')
        && !p.contains("..")
        && !p.contains('\\')
        && !p.contains('?')
        && !p.contains('#')
        && p.bytes().all(|b| b.is_ascii_graphic())
}

/// One file to serve: its route, bytes and media type, and whether it is content-hashed.
pub struct Served {
    pub route: String,
    pub bytes: Arc<Vec<u8>>,
    pub content_type: String,
    pub immutable: bool,
}

/// Every route of the paired page: `/` (the entry HTML) and one per closure file. Empty when
/// the build has no remote entry (a build of the window alone): only the API is served then.
pub fn routes(assets: &dyn RemoteAssets) -> Vec<Served> {
    let Some((m, _)) = assets.get(MANIFEST) else {
        return Vec::new();
    };
    let Ok(manifest) = serde_json::from_slice::<Value>(&m) else {
        return Vec::new();
    };
    let Some((html, _)) = assets.get(ENTRY) else {
        return Vec::new();
    };
    let mut out = vec![Served {
        route: "/".into(),
        bytes: Arc::new(html),
        content_type: "text/html; charset=utf-8".into(),
        immutable: false,
    }];
    for f in closure(&manifest) {
        if f == ENTRY {
            continue;
        }
        if let Some((bytes, t)) = assets.get(&f) {
            out.push(Served {
                route: format!("/{f}"),
                bytes: Arc::new(bytes),
                content_type: media_type(&f, &t),
                immutable: f.starts_with("assets/"),
            });
        }
    }
    out
}

/// The media type by extension (the resolver's guess when unknown).
fn media_type(path: &str, guess: &str) -> String {
    let ext = path.rsplit('.').next().unwrap_or_default();
    match ext {
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "json" => "application/json",
        _ => guess,
    }
    .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn closure_follows_static_imports_only_and_keeps_plain_paths_only() {
        let m = json!({
            "remote.html": {
                "file": "assets/remote-a1.js",
                "css": ["assets/remote-b2.css"],
                "imports": ["_shared-c3.js", "src/RemoteApp.svelte"],
                "dynamicImports": ["src/lib/contract/mock.ts"],
            },
            "_shared-c3.js": {
                "file": "assets/shared-c3.js",
                "assets": ["assets/inter-d4.woff2"],
                "dynamicImports": ["node_modules/@tauri-apps/api/core.js"],
            },
            "src/RemoteApp.svelte": {"file": "assets/RemoteApp-e5.js", "imports": ["_shared-c3.js"]},
            "src/lib/contract/mock.ts": {"file": "assets/mock-g7.js"},
            "node_modules/@tauri-apps/api/core.js": {"file": "assets/core-h8.js"},
            "index.html": {"file": "assets/index-f6.js"},
            "evil": {"file": "../secret"},
        });
        assert_eq!(
            closure(&m),
            vec![
                "assets/RemoteApp-e5.js",
                "assets/inter-d4.woff2",
                "assets/remote-a1.js",
                "assets/remote-b2.css",
                "assets/shared-c3.js",
            ]
        );
        let bad =
            json!({"remote.html": {"file": "../../etc/passwd", "css": ["/abs.css", "a\\b.css"]}});
        assert!(closure(&bad).is_empty());
    }

    #[test]
    fn routes_need_the_manifest_and_the_entry() {
        let none = MemoryAssets::default();
        assert!(routes(&none).is_empty());
        let a = MemoryAssets(vec![
            (
                MANIFEST.into(),
                br#"{"remote.html":{"file":"assets/r.js"}}"#.to_vec(),
                "application/json".into(),
            ),
            (ENTRY.into(), b"<html>".to_vec(), "text/html".into()),
            ("assets/r.js".into(), b"js".to_vec(), "x".into()),
            ("assets/index.js".into(), b"main".to_vec(), "x".into()),
        ]);
        let r = routes(&a);
        let paths: Vec<&str> = r.iter().map(|s| s.route.as_str()).collect();
        assert_eq!(paths, ["/", "/assets/r.js"]);
        assert_eq!(r[1].content_type, "text/javascript; charset=utf-8");
        assert!(r[1].immutable && !r[0].immutable);
    }
}
