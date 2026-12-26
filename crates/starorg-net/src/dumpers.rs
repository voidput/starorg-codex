//! Upload of owned blueprints to Dumper's Repo (spec dumpers-repo-upload), over its
//! `log-watcher-webhook` (the wire protocol of `scripts/bp-dumper-shared/PROTOCOL.md` in
//! `Sinedrone-Sentinel/dumpers_repo`). Only the app links this, while Settings -> Online and
//! privacy -> "Upload blueprints to Dumper's Repo" is on.
//!
//! - Sent: the user's `dr_` API key (to that one host, no redirect followed), this app's name
//!   and version, and one blueprint record key or display name per request. Never a character
//!   id, account id or handle.
//! - The app says who it is (`X-Dumper-Client`). It does not claim to be the official dumper:
//!   until the server accepts this client it answers 426 ([`DumpersError::ClientRefused`]).
//! - A [`Ledger`] keeps what each name already came to, so nothing is sent twice.

use crate::starorg::canonical_key;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::time::Duration;

/// The webhook of the official site.
pub const URL: &str = "https://dcyugmcvlmhlfmillzma.supabase.co/functions/v1/log-watcher-webhook";
/// The host of [`URL`], as the privacy texts name it.
pub const HOST: &str = "dcyugmcvlmhlfmillzma.supabase.co";
/// `X-Dumper-Client`.
pub const CLIENT_ID: &str = "starorg-codex";
/// Largest answer read (the list of acquired blueprints).
pub const MAX_BYTES: u64 = 8 * 1024 * 1024;

/// A key as typed: trimmed; `None` when empty. The site issues `dr_` and 48 hex digits; a
/// wrong shape is refused here, because the server counts failed sign-ins against the address.
pub fn clean_key(raw: &str) -> Result<Option<String>, String> {
    let k = raw.trim();
    if k.is_empty() {
        return Ok(None);
    }
    let ok = k
        .strip_prefix("dr_")
        .is_some_and(|h| h.len() == 48 && h.bytes().all(|b| b.is_ascii_hexdigit()));
    ok.then(|| Some(k.to_string()))
        .ok_or_else(|| "A Dumper's Repo API key is dr_ followed by 48 characters.".into())
}

/// Error text never holds the key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DumpersError {
    /// No answer (DNS, TLS, timeout, connection).
    Network(String),
    /// The key is wrong (401).
    Unauthorized,
    /// The account is banned or not approved yet (403).
    Forbidden(String),
    /// The server does not take this client or version (426).
    ClientRefused,
    /// 429.
    RateLimited,
    /// Any other answer.
    Refused(u16),
    /// The answer is not what the protocol says.
    Bad(String),
}

impl std::fmt::Display for DumpersError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Network(m) => write!(f, "Dumper's Repo could not be reached: {m}"),
            Self::Unauthorized => write!(f, "Dumper's Repo refused the API key."),
            Self::Forbidden(m) => write!(f, "Dumper's Repo refused the account: {m}"),
            Self::ClientRefused => write!(
                f,
                "Dumper's Repo does not accept StarOrg Codex yet. Nothing was uploaded."
            ),
            Self::RateLimited => write!(f, "Dumper's Repo asks to slow down; try again later."),
            Self::Refused(s) => write!(f, "Dumper's Repo answered with HTTP {s}."),
            Self::Bad(m) => write!(f, "Dumper's Repo sent something unexpected: {m}"),
        }
    }
}

impl std::error::Error for DumpersError {}

/// One raw answer: HTTP status and body.
pub struct Answer {
    pub status: u16,
    pub body: Vec<u8>,
}

/// One request: `GET` without a body, `POST` with one. The real one is [`HttpTransport`].
pub trait DumpersTransport: Send + Sync {
    fn send(&self, key: &str, body: Option<&str>) -> Result<Answer, DumpersError>;
}

/// HTTPS to [`URL`]: OS TLS, https only, no redirect (the key goes nowhere else).
pub struct HttpTransport {
    agent: ureq::Agent,
    url: String,
}

impl HttpTransport {
    pub fn new() -> Self {
        Self::build(URL, true)
    }

    fn build(url: &str, https_only: bool) -> Self {
        let agent = ureq::Agent::config_builder()
            .tls_config(crate::tls_config())
            .https_only(https_only)
            .timeout_global(Some(Duration::from_secs(30)))
            .user_agent(concat!("starorg-codex/", env!("CARGO_PKG_VERSION")))
            .http_status_as_error(false)
            .max_redirects(0)
            .build()
            .into();
        Self {
            agent,
            url: url.to_string(),
        }
    }
}

impl Default for HttpTransport {
    fn default() -> Self {
        Self::new()
    }
}

impl DumpersTransport for HttpTransport {
    fn send(&self, key: &str, body: Option<&str>) -> Result<Answer, DumpersError> {
        let auth = format!("Bearer {key}");
        let version = env!("CARGO_PKG_VERSION");
        let resp = match body {
            None => self
                .agent
                .get(&self.url)
                .header("Authorization", &auth)
                .header("X-Dumper-Client", CLIENT_ID)
                .header("X-Dumper-Version", version)
                .call(),
            Some(b) => self
                .agent
                .post(&self.url)
                .header("Authorization", &auth)
                .header("X-Dumper-Client", CLIENT_ID)
                .header("X-Dumper-Version", version)
                .header("Content-Type", "application/json")
                .send(b),
        }
        .map_err(|e| DumpersError::Network(e.to_string()))?;
        let status = resp.status().as_u16();
        let mut body = Vec::new();
        resp.into_body()
            .into_reader()
            .take(MAX_BYTES + 1)
            .read_to_end(&mut body)
            .map_err(|e| DumpersError::Network(e.to_string()))?;
        if body.len() as u64 > MAX_BYTES {
            return Err(DumpersError::Bad("the answer is too large".into()));
        }
        Ok(Answer { status, body })
    }
}

fn parsed(a: &Answer) -> Value {
    serde_json::from_slice(&a.body).unwrap_or(Value::Null)
}

/// The errors every request can answer with.
fn refusal(a: &Answer) -> Option<DumpersError> {
    Some(match a.status {
        200 | 202 => return None,
        401 => DumpersError::Unauthorized,
        403 => DumpersError::Forbidden(
            parsed(a)["error"]
                .as_str()
                .unwrap_or("not allowed")
                .chars()
                .take(80)
                .collect(),
        ),
        426 => DumpersError::ClientRefused,
        429 => DumpersError::RateLimited,
        s => DumpersError::Refused(s),
    })
}

/// The account's acquired blueprints, as canonical record keys.
pub fn acquired(t: &dyn DumpersTransport, key: &str) -> Result<BTreeSet<String>, DumpersError> {
    let a = t.send(key, None)?;
    if let Some(e) = refusal(&a) {
        return Err(e);
    }
    let v = parsed(&a);
    let list = v["blueprints"]
        .as_array()
        .ok_or_else(|| DumpersError::Bad("no blueprint list".into()))?;
    Ok(list
        .iter()
        .filter_map(Value::as_str)
        .map(canonical_key)
        .collect())
}

/// What one upload came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Posted {
    Added(String),
    Had(String),
    /// Several blueprints have this name; the site asks the user to mark it.
    Ambiguous,
    Unknown,
}

pub fn post(t: &dyn DumpersTransport, key: &str, blueprint: &str) -> Result<Posted, DumpersError> {
    let body = json!({ "type": "blueprint_received", "blueprint": blueprint }).to_string();
    let a = t.send(key, Some(&body))?;
    let v = parsed(&a);
    if a.status == 400 && v["error"] == "Unknown blueprint" {
        return Ok(Posted::Unknown);
    }
    if let Some(e) = refusal(&a) {
        return Err(e);
    }
    if a.status == 202 {
        return Ok(Posted::Ambiguous);
    }
    let id = canonical_key(v["blueprint"].as_str().unwrap_or(blueprint));
    match (v["success"].as_bool(), v["duplicate"].as_bool()) {
        (Some(true), Some(true)) => Ok(Posted::Had(id)),
        (Some(true), _) => Ok(Posted::Added(id)),
        _ => Err(DumpersError::Bad("the upload was not confirmed".into())),
    }
}

/// What a name already came to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Done {
    Sent(String),
    Ambiguous,
    Unknown,
}

/// Per owned-blueprint key, the outcome. Kept by the app; cleared when the API key changes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ledger {
    pub entries: BTreeMap<String, Done>,
}

/// One owned blueprint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// The owned set's key (the normalised name).
    pub key: String,
    /// Display name.
    pub name: String,
    /// Record key, when game data names exactly one blueprint for it.
    pub record: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    pub added: u32,
    pub already: u32,
    pub ambiguous: Vec<String>,
    pub unknown: Vec<String>,
}

/// The items still to send. `again` (the user's "Sync now") retries names the server did not
/// place before and, with `remote`, sends again what the account no longer lists. Without it
/// only new names go, so one removed on the site is not put back by the automatic run.
fn pending<'a>(
    items: &'a [Item],
    ledger: &Ledger,
    remote: Option<&BTreeSet<String>>,
    again: bool,
) -> Vec<&'a Item> {
    items
        .iter()
        .filter(|i| match ledger.entries.get(&i.key) {
            Some(Done::Sent(id)) => again && remote.is_some_and(|r| !r.contains(id)),
            Some(Done::Ambiguous | Done::Unknown) => again,
            None => true,
        })
        .collect()
}

/// Send what the account is missing. No request at all when the ledger leaves nothing to do
/// and `again` is off. Stops at the first error; the ledger keeps what went through, so the
/// next run carries on. `pause` is waited between uploads.
pub fn sync(
    t: &dyn DumpersTransport,
    key: &str,
    items: &[Item],
    ledger: &mut Ledger,
    again: bool,
    pause: Duration,
) -> (Report, Option<DumpersError>) {
    let mut report = Report::default();
    if !again && pending(items, ledger, None, false).is_empty() {
        return (report, None);
    }
    let remote = match acquired(t, key) {
        Ok(r) => r,
        Err(e) => return (report, Some(e)),
    };
    let mut first = true;
    for item in pending(items, ledger, Some(&remote), again) {
        let record = item.record.as_deref().map(canonical_key);
        if let Some(id) = record.as_ref().filter(|id| remote.contains(*id)) {
            ledger
                .entries
                .insert(item.key.clone(), Done::Sent(id.clone()));
            report.already += 1;
            continue;
        }
        if !std::mem::take(&mut first) {
            std::thread::sleep(pause);
        }
        let mut posted = post(t, key, record.as_deref().unwrap_or(&item.name));
        // The site's table may lag behind the game data: fall back to the name.
        if posted == Ok(Posted::Unknown) && record.is_some() {
            posted = post(t, key, &item.name);
        }
        let done = match posted {
            Ok(Posted::Added(id)) => {
                report.added += 1;
                Done::Sent(id)
            }
            Ok(Posted::Had(id)) => {
                report.already += 1;
                Done::Sent(id)
            }
            Ok(Posted::Ambiguous) => {
                report.ambiguous.push(item.name.clone());
                Done::Ambiguous
            }
            Ok(Posted::Unknown) => {
                report.unknown.push(item.name.clone());
                Done::Unknown
            }
            Err(e) => return (report, Some(e)),
        };
        ledger.entries.insert(item.key.clone(), done);
    }
    (report, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// The server: `has` is the account's list; names map to record keys.
    #[derive(Default)]
    struct Fake {
        has: Mutex<BTreeSet<String>>,
        posts: Mutex<Vec<String>>,
        gets: Mutex<u32>,
        status: Option<u16>,
    }

    impl DumpersTransport for Fake {
        fn send(&self, _key: &str, body: Option<&str>) -> Result<Answer, DumpersError> {
            let answer = |status, v: Value| {
                Ok(Answer {
                    status,
                    body: v.to_string().into_bytes(),
                })
            };
            if let Some(s) = self.status {
                return answer(s, json!({ "error": "x" }));
            }
            let Some(body) = body else {
                *self.gets.lock().unwrap() += 1;
                let list: Vec<_> = self.has.lock().unwrap().iter().cloned().collect();
                return answer(200, json!({ "success": true, "blueprints": list }));
            };
            let v: Value = serde_json::from_str(body).unwrap();
            let sent = v["blueprint"].as_str().unwrap().to_string();
            self.posts.lock().unwrap().push(sent.clone());
            match sent.as_str() {
                "Twin" => answer(202, json!({ "error": "ambiguous_blueprint" })),
                "Nothing" | "new_key" => answer(400, json!({ "error": "Unknown blueprint" })),
                s => {
                    let id = canonical_key(&s.replace(' ', "_"));
                    let new = self.has.lock().unwrap().insert(id.clone());
                    answer(
                        200,
                        json!({ "success": true, "blueprint": id, "duplicate": !new }),
                    )
                }
            }
        }
    }

    fn item(name: &str, record: Option<&str>) -> Item {
        Item {
            key: name.to_lowercase(),
            name: name.into(),
            record: record.map(Into::into),
        }
    }

    fn run(
        f: &Fake,
        items: &[Item],
        l: &mut Ledger,
        again: bool,
    ) -> (Report, Option<DumpersError>) {
        sync(f, "k", items, l, again, Duration::ZERO)
    }

    #[test]
    fn sends_only_what_is_missing_then_stays_quiet() {
        let f = Fake::default();
        f.has.lock().unwrap().insert("old".into());
        let items = [
            item("Old One", Some("BP_CRAFT_old")),
            item("New One", Some("BP_CRAFT_fresh")),
            item("Twin", None),
            item("Nothing", None),
        ];
        let mut l = Ledger::default();
        let (r, e) = run(&f, &items, &mut l, false);
        assert_eq!(e, None);
        assert_eq!((r.added, r.already), (1, 1));
        assert_eq!(r.ambiguous, ["Twin"]);
        assert_eq!(r.unknown, ["Nothing"]);
        assert_eq!(*f.posts.lock().unwrap(), ["fresh", "Twin", "Nothing"]);
        // Nothing new: no request at all.
        let (r, e) = run(&f, &items, &mut l, false);
        assert_eq!((r, e), (Report::default(), None));
        assert_eq!(*f.gets.lock().unwrap(), 1);
        // Removed on the site: the automatic run leaves it removed.
        f.has.lock().unwrap().remove("fresh");
        let more = [items.to_vec(), vec![item("Later", None)]].concat();
        run(&f, &more, &mut l, false);
        assert_eq!(f.posts.lock().unwrap().len(), 4);
        // "Sync now" puts it back and asks again about the two the server could not place.
        run(&f, &more, &mut l, true);
        assert_eq!(f.posts.lock().unwrap()[4..], ["fresh", "Twin", "Nothing"]);
    }

    #[test]
    fn a_record_the_site_does_not_know_goes_by_name() {
        let f = Fake::default();
        let (r, _) = run(
            &f,
            &[item("Fresh Gun", Some("BP_CRAFT_new_key"))],
            &mut Ledger::default(),
            false,
        );
        assert_eq!(r.added, 1);
        assert_eq!(*f.posts.lock().unwrap(), ["new_key", "Fresh Gun"]);
    }

    #[test]
    fn a_refusal_stops_the_run() {
        for (status, want) in [
            (401, DumpersError::Unauthorized),
            (426, DumpersError::ClientRefused),
            (429, DumpersError::RateLimited),
        ] {
            let f = Fake {
                status: Some(status),
                ..Fake::default()
            };
            let mut l = Ledger::default();
            let (_, e) = run(&f, &[item("A", None)], &mut l, false);
            assert_eq!(e, Some(want));
            assert!(l.entries.is_empty());
        }
    }

    #[test]
    fn key_shape() {
        let good = format!("dr_{}", "a1".repeat(24));
        assert_eq!(clean_key(&format!(" {good}\n")), Ok(Some(good)));
        assert_eq!(clean_key("  "), Ok(None));
        for bad in ["dr_123", "abc", &format!("dr_{}", "z".repeat(48))] {
            assert!(clean_key(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn http_says_who_it_is() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/hook", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            use std::io::Write;
            let (mut s, _) = listener.accept().unwrap();
            let mut buf = [0u8; 4096];
            let n = s.read(&mut buf).unwrap();
            s.write_all(b"HTTP/1.1 426 Upgrade Required\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}")
                .unwrap();
            String::from_utf8_lossy(&buf[..n]).to_lowercase()
        });
        let t = HttpTransport::build(&url, false);
        assert_eq!(acquired(&t, "dr_k"), Err(DumpersError::ClientRefused));
        let req = server.join().unwrap();
        assert!(req.contains("authorization: bearer dr_k"));
        assert!(req.contains("x-dumper-client: starorg-codex"));
    }
}
