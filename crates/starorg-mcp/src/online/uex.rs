//! UEX economy tools for the standalone server (`mcp --online`): commodities, their prices
//! at each terminal, their 15-day averages, terminals, trade routes and UEX's ranking.
//! Data: UEX Corp (<https://uexcorp.space>), player-reported.
//!
//! Network only through [`UexApi`], which the caller builds with `--online` (the CLI wraps
//! `starorg_net::uex`). Answers are kept on disk for a while ([`ttl`]) so an assistant asking
//! the same thing again does not ask UEX again.

use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// `GET <UEX>/2.0/<path and query>`, the `data` rows of the answer.
pub trait UexApi: Send + Sync {
    fn rows(&self, endpoint: &str) -> Result<Vec<Value>, String>;
    /// A token is configured (some endpoints need one).
    fn has_token(&self) -> bool;
}

/// What the answers credit.
pub const SOURCE: &str = "UEX Corp (uexcorp.space), player-reported";

/// How long an answer of `endpoint` is reused: the lists that change with patches for 12
/// hours, prices and routes for 10 minutes.
pub fn ttl(endpoint: &str) -> Duration {
    let path = endpoint.split('?').next().unwrap_or(endpoint);
    match path {
        "commodities" | "terminals" | "star_systems" | "items" => Duration::from_secs(12 * 3600),
        _ => Duration::from_secs(600),
    }
}

/// [`UexApi`] with answers kept on disk under `dir` (one file per endpoint and query).
pub struct CachedUex<A: UexApi> {
    api: A,
    dir: PathBuf,
}

impl<A: UexApi> CachedUex<A> {
    pub fn new(api: A, dir: PathBuf) -> Self {
        Self { api, dir }
    }

    fn file(&self, endpoint: &str) -> PathBuf {
        let h: String = Sha256::digest(endpoint.as_bytes())[..8]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        self.dir.join(format!("{h}.json"))
    }
}

fn fresh(path: &Path, ttl: Duration) -> bool {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok())
        .is_some_and(|age| age < ttl)
}

impl<A: UexApi> UexApi for CachedUex<A> {
    fn rows(&self, endpoint: &str) -> Result<Vec<Value>, String> {
        let file = self.file(endpoint);
        if fresh(&file, ttl(endpoint))
            && let Some(rows) = std::fs::read(&file)
                .ok()
                .and_then(|b| serde_json::from_slice::<Vec<Value>>(&b).ok())
        {
            return Ok(rows);
        }
        let mut rows = self.api.rows(endpoint)?;
        if endpoint == super::marketplace::NEWEST {
            return Ok(rows);
        }
        if endpoint.starts_with("marketplace_listings?") {
            rows = super::marketplace::trimmed(self, &rows);
        }
        let _ = std::fs::create_dir_all(&self.dir);
        let _ = starorg_core::fsutil::write_json(&file, &rows);
        Ok(rows)
    }
    fn has_token(&self) -> bool {
        self.api.has_token()
    }
}

/// `%`-encode a query value.
fn q(v: &str) -> String {
    v.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn s<'a>(r: &'a Value, k: &str) -> Option<&'a str> {
    r.get(k).and_then(Value::as_str).filter(|s| !s.is_empty())
}

/// A row with only `keys`, nulls, blanks and zero prices left out.
fn pick(r: &Value, keys: &[&str]) -> Value {
    let mut m = Map::new();
    for k in keys {
        if let Some(v) = r.get(*k)
            && !v.is_null()
            && v.as_str() != Some("")
            && !(k.starts_with("price") && v.as_f64() == Some(0.0))
        {
            m.insert((*k).to_string(), v.clone());
        }
    }
    Value::Object(m)
}

/// Every word of `query` in the row's name fields (case-insensitive).
fn matches(r: &Value, fields: &[&str], query: &str) -> bool {
    let hay: String = fields
        .iter()
        .filter_map(|f| s(r, f))
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    query
        .to_lowercase()
        .split_whitespace()
        .all(|w| hay.contains(w))
}

/// The one commodity a name or code names: an exact name or code first, else the only one
/// holding every word.
pub fn find_commodity(api: &dyn UexApi, name: &str) -> Result<Value, String> {
    let all = api.rows("commodities")?;
    let n = name.trim().to_lowercase();
    if let Some(r) = all.iter().find(|r| {
        [s(r, "name"), s(r, "code"), s(r, "slug")]
            .iter()
            .flatten()
            .any(|x| x.to_lowercase() == n)
    }) {
        return Ok(r.clone());
    }
    let hits: Vec<&Value> = all
        .iter()
        .filter(|r| matches(r, &["name", "code", "slug"], name))
        .collect();
    match hits.as_slice() {
        [one] => Ok((*one).clone()),
        [] => Err(format!(
            "UEX has no commodity {name:?}; uex_commodities lists them"
        )),
        many => Err(format!(
            "{name:?} fits {} commodities: {}; give one",
            many.len(),
            many.iter()
                .take(8)
                .filter_map(|r| s(r, "name"))
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}

/// The one terminal a name or code names (same rule as [`find_commodity`]).
pub fn find_terminal(api: &dyn UexApi, name: &str) -> Result<Value, String> {
    let all = api.rows("terminals")?;
    let n = name.trim().to_lowercase();
    if let Some(r) = all.iter().find(|r| {
        [
            s(r, "name"),
            s(r, "code"),
            s(r, "displayname"),
            s(r, "nickname"),
        ]
        .iter()
        .flatten()
        .any(|x| x.to_lowercase() == n)
    }) {
        return Ok(r.clone());
    }
    let hits: Vec<&Value> = all
        .iter()
        .filter(|r| {
            matches(
                r,
                &["name", "fullname", "displayname", "nickname", "code"],
                name,
            )
        })
        .collect();
    match hits.as_slice() {
        [one] => Ok((*one).clone()),
        [] => Err(format!(
            "UEX has no terminal {name:?}; uex_terminals lists them"
        )),
        many => Err(format!(
            "{name:?} fits {} terminals: {}; give one",
            many.len(),
            many.iter()
                .take(8)
                .filter_map(|r| s(r, "name"))
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}

fn id(r: &Value) -> Result<i64, String> {
    r.get("id")
        .and_then(Value::as_i64)
        .ok_or_else(|| "UEX row without an id".to_string())
}

/// `uex_commodities`: every commodity, or those matching `query`.
pub fn commodities(api: &dyn UexApi, query: Option<&str>) -> Result<Vec<Value>, String> {
    Ok(api
        .rows("commodities")?
        .iter()
        .filter(|r| query.is_none_or(|qy| matches(r, &["name", "code", "kind"], qy)))
        .map(|r| {
            pick(
                r,
                &[
                    "id",
                    "name",
                    "code",
                    "kind",
                    "is_raw",
                    "is_refined",
                    "is_mineral",
                    "is_illegal",
                    "price_buy",
                    "price_sell",
                ],
            )
        })
        .collect())
}

const PRICE_KEYS: &[&str] = &[
    "commodity_name",
    "terminal_name",
    "star_system_name",
    "planet_name",
    "price_buy",
    "price_sell",
    "scu_buy",
    "scu_sell_stock",
    "scu_sell",
    "status_buy",
    "status_sell",
    "date_modified",
];

/// `uex_commodity_prices`: one commodity at every terminal, or every commodity of one
/// terminal. Best sell price first.
pub fn prices(
    api: &dyn UexApi,
    commodity: Option<&str>,
    terminal: Option<&str>,
) -> Result<(String, Vec<Value>), String> {
    let (label, endpoint) = match (commodity, terminal) {
        (Some(c), _) => {
            let r = find_commodity(api, c)?;
            (
                s(&r, "name").unwrap_or(c).to_string(),
                format!("commodities_prices?id_commodity={}", id(&r)?),
            )
        }
        (None, Some(t)) => {
            let r = find_terminal(api, t)?;
            (
                s(&r, "name").unwrap_or(t).to_string(),
                format!("commodities_prices?id_terminal={}", id(&r)?),
            )
        }
        (None, None) => return Err("give a commodity or a terminal".into()),
    };
    let mut rows: Vec<Value> = api
        .rows(&endpoint)?
        .iter()
        .map(|r| pick(r, PRICE_KEYS))
        .collect();
    let sell = |r: &Value| r.get("price_sell").and_then(Value::as_f64).unwrap_or(0.0);
    rows.sort_by(|a, b| {
        sell(b)
            .partial_cmp(&sell(a))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    Ok((label, rows))
}

/// `uex_commodity_averages`: one commodity's averages of the last 15 days (UEX needs a token).
pub fn averages(api: &dyn UexApi, commodity: &str) -> Result<Value, String> {
    if !api.has_token() {
        return Err(
            "UEX gives averages only with a token: start the server with UEX_TOKEN set (uexcorp.space, your account's API token)".into(),
        );
    }
    let r = find_commodity(api, commodity)?;
    let rows = api.rows(&format!("commodities_averages?id_commodity={}", id(&r)?))?;
    Ok(json!({
        "commodity": s(&r, "name"),
        "days": 15,
        "averages": rows.first().cloned().unwrap_or(Value::Null),
    }))
}

/// `uex_terminals`: terminals filtered by words (name, place, system) and type.
pub fn terminals(
    api: &dyn UexApi,
    query: Option<&str>,
    kind: Option<&str>,
) -> Result<Vec<Value>, String> {
    Ok(api
        .rows("terminals")?
        .iter()
        .filter(|r| kind.is_none_or(|k| s(r, "type").is_some_and(|t| t.eq_ignore_ascii_case(k))))
        .filter(|r| {
            query.is_none_or(|qy| {
                matches(
                    r,
                    &[
                        "name",
                        "fullname",
                        "displayname",
                        "nickname",
                        "code",
                        "star_system_name",
                        "planet_name",
                        "moon_name",
                        "city_name",
                        "space_station_name",
                        "outpost_name",
                    ],
                    qy,
                )
            })
        })
        .map(|r| {
            pick(
                r,
                &[
                    "id",
                    "name",
                    "type",
                    "star_system_name",
                    "planet_name",
                    "moon_name",
                    "city_name",
                    "space_station_name",
                    "outpost_name",
                    "max_container_size",
                    "is_refinery",
                ],
            )
        })
        .collect())
}

/// `uex_trade_routes`: routes for a commodity, or from a terminal, best profit first.
pub fn routes(
    api: &dyn UexApi,
    commodity: Option<&str>,
    from: Option<&str>,
    to: Option<&str>,
    investment: Option<u64>,
) -> Result<Vec<Value>, String> {
    let mut parts: Vec<String> = Vec::new();
    if let Some(c) = commodity {
        parts.push(format!("id_commodity={}", id(&find_commodity(api, c)?)?));
    }
    if let Some(t) = from {
        parts.push(format!(
            "id_terminal_origin={}",
            id(&find_terminal(api, t)?)?
        ));
    }
    if parts.is_empty() {
        return Err("give a commodity or a starting terminal (from)".into());
    }
    if let Some(t) = to {
        parts.push(format!(
            "id_terminal_destination={}",
            id(&find_terminal(api, t)?)?
        ));
    }
    if let Some(i) = investment {
        parts.push(format!("investment={i}"));
    }
    let endpoint = format!("commodities_routes?{}", parts.join("&"));
    let mut rows: Vec<Value> = api
        .rows(&endpoint)?
        .iter()
        .map(|r| {
            pick(
                r,
                &[
                    "commodity_name",
                    "origin_terminal_name",
                    "destination_terminal_name",
                    "price_origin",
                    "price_destination",
                    "price_margin",
                    "price_roi",
                    "scu_origin",
                    "scu_destination",
                    "investment",
                    "profit",
                    "distance",
                    "score",
                ],
            )
        })
        .collect();
    let profit = |r: &Value| r.get("profit").and_then(Value::as_f64).unwrap_or(0.0);
    rows.sort_by(|a, b| {
        profit(b)
            .partial_cmp(&profit(a))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    Ok(rows)
}

/// `uex_commodity_ranking`: UEX's ranking of commodities by profitability (an endpoint UEX
/// marks deprecated; it may stop answering).
pub fn ranking(api: &dyn UexApi) -> Result<Vec<Value>, String> {
    Ok(api
        .rows("commodities_ranking")?
        .iter()
        .map(|r| {
            pick(
                r,
                &[
                    "name",
                    "cax_score",
                    "profitability",
                    "profitability_per_scu",
                    "investment_per_scu",
                    "price_buy_minimum",
                    "price_sell_maximum",
                    "terminal_slug_price_buy_minimum",
                    "terminal_slug_price_sell_maximum",
                ],
            )
        })
        .collect())
}

/// For a query value built from user words (not used for ids).
pub fn encode(v: &str) -> String {
    q(v)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    struct Fake {
        asked: Mutex<Vec<String>>,
        token: bool,
    }
    impl UexApi for Fake {
        fn rows(&self, endpoint: &str) -> Result<Vec<Value>, String> {
            self.asked.lock().unwrap().push(endpoint.to_string());
            Ok(match endpoint.split('?').next().unwrap() {
                "commodities" => vec![
                    json!({"id": 1, "name": "Laranite", "code": "LARA", "kind": "Metal"}),
                    json!({"id": 2, "name": "Laranite (Raw)", "code": "LARR", "kind": "Metal"}),
                    json!({"id": 3, "name": "Quantanium", "code": "QUAN"}),
                ],
                "terminals" => vec![
                    json!({"id": 10, "name": "TDD Area 18", "type": "commodity", "star_system_name": "Stanton", "planet_name": "ArcCorp"}),
                    json!({"id": 11, "name": "Admin Grim HEX", "type": "commodity", "star_system_name": "Stanton"}),
                ],
                "commodities_prices" => vec![
                    json!({"commodity_name": "Laranite", "terminal_name": "TDD Area 18", "price_sell": 9000, "price_buy": 0}),
                    json!({"commodity_name": "Laranite", "terminal_name": "Admin Grim HEX", "price_sell": 9600}),
                ],
                "commodities_routes" => vec![
                    json!({"commodity_name": "Laranite", "profit": 100, "origin_terminal_name": "A"}),
                    json!({"commodity_name": "Laranite", "profit": 900, "origin_terminal_name": "B"}),
                ],
                "commodities_averages" => vec![json!({"price_sell_avg": 9300})],
                _ => vec![],
            })
        }
        fn has_token(&self) -> bool {
            self.token
        }
    }

    fn fake(token: bool) -> Fake {
        Fake {
            asked: Mutex::new(Vec::new()),
            token,
        }
    }

    #[test]
    fn names_resolve_to_one_commodity_or_say_why() {
        let f = fake(false);
        assert_eq!(
            find_commodity(&f, "laranite").unwrap()["id"],
            1,
            "exact name wins"
        );
        assert_eq!(find_commodity(&f, "LARR").unwrap()["id"], 2, "code");
        assert_eq!(
            find_commodity(&f, "quanta").unwrap()["id"],
            3,
            "the only one with the word"
        );
        assert!(find_commodity(&f, "lar").unwrap_err().contains("fits 2"));
        assert!(
            find_commodity(&f, "gold")
                .unwrap_err()
                .contains("no commodity")
        );
    }

    #[test]
    fn prices_best_sell_first_and_routes_best_profit_first() {
        let f = fake(false);
        let (label, rows) = prices(&f, Some("Laranite"), None).unwrap();
        assert_eq!(label, "Laranite");
        assert_eq!(rows[0]["terminal_name"], "Admin Grim HEX");
        assert!(
            rows[1].get("price_buy").is_none(),
            "a zero price is left out"
        );
        assert!(
            f.asked
                .lock()
                .unwrap()
                .contains(&"commodities_prices?id_commodity=1".to_string())
        );
        let r = routes(&f, Some("Laranite"), Some("TDD Area 18"), None, Some(50000)).unwrap();
        assert_eq!(r[0]["origin_terminal_name"], "B");
        assert!(f.asked.lock().unwrap().contains(
            &"commodities_routes?id_commodity=1&id_terminal_origin=10&investment=50000".to_string()
        ));
        assert!(routes(&f, None, None, None, None).is_err());
        let t = terminals(&f, Some("arccorp"), Some("commodity")).unwrap();
        assert_eq!(t.len(), 1);
    }

    #[test]
    fn averages_need_a_token() {
        assert!(
            averages(&fake(false), "Laranite")
                .unwrap_err()
                .contains("UEX_TOKEN")
        );
        let a = averages(&fake(true), "Laranite").unwrap();
        assert_eq!(a["averages"]["price_sell_avg"], 9300);
    }

    #[test]
    fn answers_are_kept_on_disk_for_a_while() {
        let dir = tempfile::tempdir().unwrap();
        let c = CachedUex::new(fake(false), dir.path().to_path_buf());
        c.rows("commodities").unwrap();
        c.rows("commodities").unwrap();
        assert_eq!(c.api.asked.lock().unwrap().len(), 1);
        assert_eq!(
            ttl("commodities_prices?id_commodity=1"),
            Duration::from_secs(600)
        );
        assert_eq!(encode("a b&c"), "a%20b%26c");
    }
}
