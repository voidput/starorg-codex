//! The CLI links no HTTP client unless it is built with its `online` feature (`mcp
//! --online`, spec mcp-standalone; ci.yml's `cli-deps` job checks both trees with `cargo
//! tree`). This catches it earlier, from the manifests alone: no workspace crate the CLI
//! depends on (normal dependencies, followed through the workspace) names an HTTP crate or
//! `starorg-net`, except one optional dependency of the CLI that only the `online` feature
//! turns on.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

const FORBIDDEN: &[&str] = &[
    "starorg-net",
    "starorg-relay",
    "starorg-share",
    "starorg-plugin-net",
    "starorg-plugin-wasm",
    "wasmi",
    "rusqlite",
    "libsqlite3-sys",
    "starorg-bridge",
    "starorg-lan",
    "starorg-signals",
    "starorg-plugin-api",
    "starorg-plugin-host",
    "starorg-devices",
    "starorg-plugin-virpil",
    "starorg-nav",
    "hidapi",
    "tungstenite",
    "tokio-tungstenite",
    "ureq",
    "reqwest",
    "hyper",
    "curl",
    "isahc",
    "attohttpc",
];

fn crates_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// Normal dependencies of a workspace crate (`[dependencies]` and every
/// `[target.*.dependencies]`), by package name: a renamed one (`x = { package = "ureq" }`)
/// counts under both names.
fn manifest(krate: &str) -> toml::Table {
    let text = std::fs::read_to_string(crates_dir().join(krate).join("Cargo.toml")).unwrap();
    text.parse().unwrap()
}

/// The CLI's optional dependencies that only its `online` feature turns on (`dep:<name>`
/// in `online` and in no other feature).
fn online_only() -> Vec<String> {
    let doc = manifest("starorg-cli");
    let features = doc
        .get("features")
        .and_then(|f| f.as_table())
        .cloned()
        .unwrap_or_default();
    let names = |f: &str| -> Vec<String> {
        features
            .get(f)
            .and_then(|v| v.as_array())
            .into_iter()
            .flatten()
            .filter_map(|x| x.as_str()?.strip_prefix("dep:").map(str::to_string))
            .collect()
    };
    let optional = |d: &str| {
        doc.get("dependencies")
            .and_then(|t| t.get(d))
            .and_then(|v| v.get("optional"))
            .and_then(|v| v.as_bool())
            == Some(true)
    };
    names("online")
        .into_iter()
        .filter(|d| optional(d))
        .filter(|d| {
            features
                .keys()
                .filter(|f| f.as_str() != "online")
                .all(|f| !names(f).contains(d))
        })
        .collect()
}

fn deps(krate: &str) -> Vec<String> {
    let doc = manifest(krate);
    let mut tables: Vec<&toml::Table> = doc
        .get("dependencies")
        .and_then(|d| d.as_table())
        .into_iter()
        .collect();
    for t in doc
        .get("target")
        .and_then(|t| t.as_table())
        .into_iter()
        .flat_map(|t| t.values())
    {
        tables.extend(t.get("dependencies").and_then(|d| d.as_table()));
    }
    let mut out = Vec::new();
    for t in tables {
        for (k, v) in t {
            out.push(k.clone());
            if let Some(p) = v.get("package").and_then(|p| p.as_str()) {
                out.push(p.to_string());
            }
        }
    }
    out
}

#[test]
fn the_cli_reaches_no_http_crate_through_the_workspace() {
    let allowed = online_only();
    assert_eq!(
        allowed,
        ["starorg-net"],
        "only starorg-net, only through online"
    );
    let mut seen = BTreeSet::new();
    let mut todo = vec!["starorg-cli".to_string()];
    while let Some(k) = todo.pop() {
        if !seen.insert(k.clone()) {
            continue;
        }
        for d in deps(&k) {
            if k == "starorg-cli" && allowed.contains(&d) {
                continue;
            }
            assert!(
                !FORBIDDEN.contains(&d.as_str()),
                "{k} depends on {d}: the CLI must not link an HTTP client"
            );
            if crates_dir().join(&d).join("Cargo.toml").is_file() {
                todo.push(d);
            }
        }
    }
    assert!(
        seen.contains("starorg-mcp"),
        "the MCP crate is in the CLI: {seen:?}"
    );
}
