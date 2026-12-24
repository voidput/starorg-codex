//! Wiki tools for the standalone server (`mcp --online`): search and articles of
//! starcitizen.tools (`sct`, CC BY-SA 4.0), and search, vehicles and items of the Star
//! Citizen Wiki (`scw`, star-citizen.wiki, CC BY-NC-SA 4.0: non-commercial). Every answer
//! carries the page link and the licence; the text keeps its licence.
//!
//! Network only through [`WikiApi`], built by the caller with `--online`; it may ask only
//! [`HOSTS`]. Answers are kept on disk for [`TTL`].

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

/// The only hosts a [`WikiApi`] is asked for.
pub const HOSTS: [&str; 3] = [
    "https://starcitizen.tools/",
    "https://star-citizen.wiki/",
    "https://api.star-citizen.wiki/",
];

const SCT_API: &str = "https://starcitizen.tools/api.php";
const SCW_MW_API: &str = "https://star-citizen.wiki/api.php";
const SCW_API: &str = "https://api.star-citizen.wiki/api/v2";

/// How long a wiki answer is reused.
pub const TTL: Duration = Duration::from_secs(3600);

/// `GET <url>` as JSON. `url` always starts with one of [`HOSTS`].
pub trait WikiApi: Send + Sync {
    fn get(&self, url: &str) -> Result<Value, String>;
}

/// [`WikiApi`] with answers kept on disk under `dir`, refusing any other host.
pub struct CachedWiki<W: WikiApi> {
    api: W,
    dir: PathBuf,
}

impl<W: WikiApi> CachedWiki<W> {
    pub fn new(api: W, dir: PathBuf) -> Self {
        Self { api, dir }
    }
}

impl<W: WikiApi> WikiApi for CachedWiki<W> {
    fn get(&self, url: &str) -> Result<Value, String> {
        if !HOSTS.iter().any(|h| url.starts_with(h)) {
            return Err(format!("not a wiki this server reads: {url}"));
        }
        let h: String = Sha256::digest(url.as_bytes())[..8]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let file = self.dir.join(format!("{h}.json"));
        let fresh = std::fs::metadata(&file)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| SystemTime::now().duration_since(t).ok())
            .is_some_and(|age| age < TTL);
        if fresh
            && let Some(v) = std::fs::read(&file)
                .ok()
                .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        {
            return Ok(v);
        }
        let v = self.api.get(url)?;
        let _ = std::fs::create_dir_all(&self.dir);
        let _ = starorg_core::fsutil::write_json(&file, &v);
        Ok(v)
    }
}

/// `%`-encode a query value or a path segment. A value of only dots is encoded whole, so it
/// never makes a `.` or `..` path segment.
fn enc(v: &str) -> String {
    if !v.is_empty() && v.bytes().all(|b| b == b'.') {
        return "%2E".repeat(v.len());
    }
    v.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Search markup (`<span class="searchmatch">`) and entities out of a snippet.
fn plain(s: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    for c in s.chars() {
        match c {
            '<' => tag = true,
            '>' => tag = false,
            c if !tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&quot;", "\"")
        .replace("&#039;", "'")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

/// Which wiki: `sct` (starcitizen.tools, the default) or `scw` (star-citizen.wiki).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wiki {
    Sct,
    Scw,
}

impl Wiki {
    pub fn parse(s: Option<&str>) -> Result<Self, String> {
        match s.map(str::to_ascii_lowercase).as_deref() {
            None | Some("sct") | Some("starcitizen.tools") => Ok(Self::Sct),
            Some("scw") | Some("star-citizen.wiki") => Ok(Self::Scw),
            Some(other) => Err(format!("unknown wiki {other:?}: sct or scw")),
        }
    }
    fn site(self) -> &'static str {
        match self {
            Self::Sct => "https://starcitizen.tools",
            Self::Scw => "https://star-citizen.wiki",
        }
    }
    fn api(self) -> &'static str {
        match self {
            Self::Sct => SCT_API,
            Self::Scw => SCW_MW_API,
        }
    }
    pub fn licence(self) -> &'static str {
        match self {
            Self::Sct => "CC BY-SA 4.0 (starcitizen.tools): attribute and share alike",
            Self::Scw => {
                "CC BY-NC-SA 4.0 (star-citizen.wiki): attribute, non-commercial, share alike"
            }
        }
    }
    fn page_url(self, title: &str) -> String {
        format!(
            "{}/{}",
            self.site(),
            enc(&title.replace(' ', "_")).replace("%2F", "/")
        )
    }
}

/// `wiki_search`: titles and a short snippet, with page links.
pub fn search(api: &dyn WikiApi, wiki: Wiki, query: &str, limit: usize) -> Result<Value, String> {
    let n = limit.clamp(1, 20);
    let rows: Vec<Value> = match wiki {
        Wiki::Sct => {
            let v = api.get(&format!(
                "{}?action=query&list=search&srsearch={}&srnamespace=0&srlimit={n}&format=json",
                wiki.api(),
                enc(query)
            ))?;
            v.pointer("/query/search")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|r| {
                            let t = r.get("title")?.as_str()?;
                            Some(json!({
                                "title": t,
                                "snippet": plain(r.get("snippet").and_then(Value::as_str).unwrap_or("")),
                                "url": wiki.page_url(t),
                            }))
                        })
                        .collect()
                })
                .unwrap_or_default()
        }
        Wiki::Scw => {
            // OpenSearch: [query, [titles], [descriptions], [urls]].
            let v = api.get(&format!(
                "{}?action=opensearch&search={}&limit={n}&namespace=0&format=json",
                wiki.api(),
                enc(query)
            ))?;
            let titles = v
                .get(1)
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let urls = v
                .get(3)
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            titles
                .iter()
                .enumerate()
                .filter_map(|(i, t)| {
                    let t = t.as_str()?;
                    // Only a link on the wiki itself is passed on; anything else is rebuilt.
                    let own = format!("{}/", wiki.site());
                    let url = urls
                        .get(i)
                        .and_then(Value::as_str)
                        .filter(|u| u.starts_with(&own) && !u.contains(char::is_whitespace))
                        .map_or_else(|| wiki.page_url(t), str::to_string);
                    Some(json!({"title": t, "url": url}))
                })
                .collect()
        }
    };
    Ok(json!({"wiki": wiki.site(), "licence": wiki.licence(), "results": rows}))
}

/// Longest article text answered (characters).
const MAX_TEXT: usize = 12_000;

/// `wiki_page`: an article's plain text (the lead section, or `full`), with its link.
pub fn page(api: &dyn WikiApi, wiki: Wiki, title: &str, full: bool) -> Result<Value, String> {
    let v = api.get(&format!(
        "{}?action=query&prop=extracts&explaintext=1{}&redirects=1&titles={}&format=json",
        wiki.api(),
        if full { "" } else { "&exintro=1" },
        enc(title)
    ))?;
    let pages = v
        .pointer("/query/pages")
        .and_then(Value::as_object)
        .ok_or("the wiki sent no page")?;
    let p = pages.values().next().ok_or("the wiki sent no page")?;
    if p.get("missing").is_some() {
        return Err(format!(
            "{} has no page {title:?}; wiki_search finds titles",
            wiki.site()
        ));
    }
    let t = p.get("title").and_then(Value::as_str).unwrap_or(title);
    let text = p
        .get("extract")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let cut = text.chars().count() > MAX_TEXT;
    let text: String = text.chars().take(MAX_TEXT).collect();
    Ok(json!({
        "title": t,
        "url": wiki.page_url(t),
        "licence": wiki.licence(),
        "text": text,
        "cut": cut,
        "section": if full { "whole article" } else { "lead section (ask with full for the rest)" },
    }))
}

/// `wiki_vehicle` / `wiki_item`: the Star Citizen Wiki API's record of a vehicle or an item
/// by name (`data` of `/vehicles/<name>` or `/items/<name>`).
pub fn scw_record(api: &dyn WikiApi, kind: &str, name: &str) -> Result<Value, String> {
    let path = match kind {
        "vehicle" => "vehicles",
        "item" => "items",
        _ => return Err(format!("unknown kind {kind}")),
    };
    // A server may decode `%2E` again, so a name of only dots is not sent at all.
    if name.trim_matches('.').is_empty() {
        return Err(format!("no {kind} is named {name:?}"));
    }
    let v = api.get(&format!("{SCW_API}/{path}/{}", enc(name)))?;
    let mut data = english(v.get("data").cloned().unwrap_or(v));
    let mut left_out = Vec::new();
    if let Some(o) = data.as_object_mut() {
        for k in PART_LISTS {
            if o.remove(*k).is_some() {
                left_out.push(*k);
            }
        }
    }
    let mut out = json!({
        "wiki": "https://star-citizen.wiki",
        "licence": Wiki::Scw.licence(),
        "record": crate::tools::compact(&data, 0),
    });
    if !left_out.is_empty() {
        out["leftOut"] = json!(left_out);
    }
    Ok(out)
}

/// Fields of a record that list every part, port and wire of it: most of a ship's 260 KB,
/// and nothing the tools promise (maker, sizes, crew, speeds, prices). The `item` tool has
/// the loadout.
const PART_LISTS: &[&str] = &[
    "ports",
    "parts",
    "relay_network",
    "mounting_positions",
    "entity_tag_map",
];

/// Texts the wiki gives per language (`{"en_EN": ..., "de_DE": ...}`) as their English one.
fn english(v: Value) -> Value {
    match v {
        Value::Object(mut o) => {
            let per_language = o.contains_key("en_EN")
                && o.keys().all(|k| {
                    let b = k.as_bytes();
                    b.len() == 5 && b[2] == b'_' && b[0].is_ascii_lowercase()
                });
            if per_language {
                return o.remove("en_EN").unwrap_or(Value::Null);
            }
            Value::Object(o.into_iter().map(|(k, x)| (k, english(x))).collect())
        }
        Value::Array(a) => Value::Array(a.into_iter().map(english).collect()),
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    struct Fake(Mutex<Vec<String>>);
    impl WikiApi for Fake {
        fn get(&self, url: &str) -> Result<Value, String> {
            self.0.lock().unwrap().push(url.to_string());
            Ok(if url.contains("list=search") {
                json!({"query": {"search": [{"title": "Aegis Gladius", "snippet": "The <span class=\"searchmatch\">Gladius</span> &amp; more"}]}})
            } else if url.contains("opensearch") {
                json!([
                    "glad",
                    ["Gladius"],
                    [""],
                    ["https://star-citizen.wiki/Gladius"]
                ])
            } else if url.contains("prop=extracts") {
                if url.contains("Nope") {
                    json!({"query": {"pages": {"-1": {"title": "Nope", "missing": ""}}}})
                } else {
                    json!({"query": {"pages": {"12": {"title": "Aegis Gladius", "extract": "A light fighter."}}}})
                }
            } else {
                json!({"data": {"name": "Gladius", "size": "small",
                    "description": {"en_EN": "A light fighter.", "de_DE": "Ein Jaeger."},
                    "ports": [{"name": "hardpoint_a"}], "crew": {"min": 1}}})
            })
        }
    }

    #[test]
    fn search_pages_and_records_carry_link_and_licence() {
        let f = Fake(Mutex::new(Vec::new()));
        let s = search(&f, Wiki::Sct, "gladius", 5).unwrap();
        assert_eq!(s["results"][0]["snippet"], "The Gladius & more");
        assert_eq!(
            s["results"][0]["url"],
            "https://starcitizen.tools/Aegis_Gladius"
        );
        assert!(s["licence"].as_str().unwrap().contains("BY-SA"));
        let s = search(&f, Wiki::Scw, "glad", 5).unwrap();
        assert_eq!(s["results"][0]["url"], "https://star-citizen.wiki/Gladius");
        let p = page(&f, Wiki::Sct, "Aegis Gladius", false).unwrap();
        assert_eq!(p["text"], "A light fighter.");
        assert!(
            f.0.lock()
                .unwrap()
                .iter()
                .any(|u| u.contains("exintro=1") && u.contains("titles=Aegis%20Gladius"))
        );
        assert!(
            page(&f, Wiki::Sct, "Nope", true)
                .unwrap_err()
                .contains("no page")
        );
        let r = scw_record(&f, "vehicle", "Gladius").unwrap();
        assert_eq!(r["record"]["size"], "small");
        // One language, and no part lists (they were 200 KB of a ship's record).
        assert_eq!(r["record"]["description"], "A light fighter.");
        assert_eq!(r["record"]["crew"]["min"], 1);
        assert!(r["record"].get("ports").is_none());
        assert_eq!(r["leftOut"], json!(["ports"]));
        assert!(r["licence"].as_str().unwrap().contains("NC"));
        assert!(
            f.0.lock()
                .unwrap()
                .iter()
                .any(|u| u == "https://api.star-citizen.wiki/api/v2/vehicles/Gladius")
        );
        assert!(Wiki::parse(Some("x")).is_err());
    }

    /// A name of only dots never becomes a `.` or `..` path segment, and a search result link
    /// that leaves the wiki is replaced by the wiki's own page link.
    #[test]
    fn names_and_links_stay_on_the_wiki() {
        assert_eq!(enc(".."), "%2E%2E");
        assert_eq!(enc("."), "%2E");
        assert_eq!(enc("a.b"), "a.b");
        assert_eq!(Wiki::Scw.page_url(".."), "https://star-citizen.wiki/%2E%2E");
        let f = Fake(Mutex::new(Vec::new()));
        for name in ["..", ".", ""] {
            assert!(scw_record(&f, "item", name).is_err(), "{name:?}");
        }
        assert!(f.0.lock().unwrap().is_empty());

        struct Links;
        impl WikiApi for Links {
            fn get(&self, _: &str) -> Result<Value, String> {
                Ok(json!([
                    "x",
                    ["A", "B", "C", "D"],
                    [],
                    [
                        "https://evil.example/A",
                        "https://star-citizen.wiki.evil.example/B",
                        "https://star-citizen.wiki/C",
                        "javascript:alert(1)"
                    ]
                ]))
            }
        }
        let s = search(&Links, Wiki::Scw, "x", 5).unwrap();
        let urls: Vec<&str> = s["results"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["url"].as_str().unwrap())
            .collect();
        assert_eq!(
            urls,
            [
                "https://star-citizen.wiki/A",
                "https://star-citizen.wiki/B",
                "https://star-citizen.wiki/C",
                "https://star-citizen.wiki/D"
            ]
        );
    }

    #[test]
    fn only_the_wikis_are_asked_and_answers_are_kept_an_hour() {
        let dir = tempfile::tempdir().unwrap();
        let c = CachedWiki::new(Fake(Mutex::new(Vec::new())), dir.path().to_path_buf());
        assert!(c.get("https://evil.example/x").is_err());
        c.get("https://starcitizen.tools/api.php?a").unwrap();
        c.get("https://starcitizen.tools/api.php?a").unwrap();
        assert_eq!(c.api.0.lock().unwrap().len(), 1);
    }
}
