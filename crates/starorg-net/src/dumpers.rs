//! Upload of owned blueprints to Dumper's Repo (spec dumpers-repo-upload), over its
//! `third-party-blueprints` function (`docs/THIRD_PARTY_BLUEPRINT_API.md` in
//! `Sinedrone-Sentinel/dumpers_repo`), not the BP Dumper webhook. Only the app links this,
//! while Settings -> Online and privacy -> "Upload blueprints to Dumper's Repo" is on.
//!
//! - Sent on every request: the app's id ([`CLIENT_ID`], on the site's list of approved apps)
//!   and the user's `tp_` sync key, to that one host only (no redirect followed), with this
//!   app's name and version and blueprint record keys or display names. Never a character
//!   id, account id or handle. There is no app secret: a desktop program cannot keep one.
//! - A [`Ledger`] keeps what each name already came to, so nothing is sent twice.

use crate::starorg::canonical_key;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::time::Duration;

/// The site's function for approved apps.
pub const URL: &str =
    "https://dcyugmcvlmhlfmillzma.supabase.co/functions/v1/third-party-blueprints";
/// The host of [`URL`], as the privacy texts name it.
pub const HOST: &str = "dcyugmcvlmhlfmillzma.supabase.co";
/// `X-Client-Id`: the id the site approved.
pub const CLIENT_ID: &str = "starorg-codex";
/// More blueprints than this to send go first as one `blueprint_sync` batch (one notice on the
/// site instead of one per blueprint, and the site takes 40 single uploads a minute).
pub const BATCH_OVER: usize = 3;
/// Between two single uploads: under the site's 40 a minute.
pub const PAUSE: Duration = Duration::from_millis(1600);
/// Largest answer read (the list of acquired blueprints).
pub const MAX_BYTES: u64 = 8 * 1024 * 1024;

/// A sync key as typed: trimmed; `None` when empty. The site issues `tp_` and 48 hex digits
/// (Dumper Apps -> StarOrg Codex -> Create sync key); a wrong shape is refused here, because
/// the server counts failed sign-ins against the address.
pub fn clean_key(raw: &str) -> Result<Option<String>, String> {
    let k = raw.trim();
    if k.is_empty() {
        return Ok(None);
    }
    if k.starts_with("dr_") {
        return Err("That is a BP Dumper key (dr_). Create a sync key on dumpers-repo.com under Dumper Apps > StarOrg Codex; it starts with tp_.".into());
    }
    let ok = k
        .strip_prefix("tp_")
        .is_some_and(|h| h.len() == 48 && h.bytes().all(|b| b.is_ascii_hexdigit()));
    ok.then(|| Some(k.to_string()))
        .ok_or_else(|| "A Dumper's Repo sync key is tp_ followed by 48 characters.".into())
}

/// Error text never holds the key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DumpersError {
    /// No answer (DNS, TLS, timeout, connection).
    Network(String),
    /// The sync key is wrong, revoked or of another app (401).
    Unauthorized,
    /// The account is banned or not approved yet (403).
    Forbidden(String),
    /// The server does not take this app's id (401).
    ClientRefused,
    /// 429.
    RateLimited,
    /// Any other answer.
    Refused(u16),
    /// The answer is not what the protocol says.
    Bad(String),
    /// The run's "still on" check said no (the plugin was turned off mid-run): no further
    /// request was made.
    Stopped,
}

impl std::fmt::Display for DumpersError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Network(m) => write!(f, "Dumper's Repo could not be reached: {m}"),
            Self::Unauthorized => write!(
                f,
                "Dumper's Repo refused the sync key. Create a new one under Dumper Apps > StarOrg Codex."
            ),
            Self::Forbidden(m) => write!(f, "Dumper's Repo refused the account: {m}"),
            Self::ClientRefused => write!(
                f,
                "Dumper's Repo did not accept this build of StarOrg Codex. Nothing was uploaded; use the latest official release."
            ),
            Self::RateLimited => write!(f, "Dumper's Repo asks to slow down; try again later."),
            Self::Refused(s) => write!(f, "Dumper's Repo answered with HTTP {s}."),
            Self::Bad(m) => write!(f, "Dumper's Repo sent something unexpected: {m}"),
            Self::Stopped => write!(f, "Stopped: the plugin was turned off."),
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
        let resp = match body {
            None => self
                .agent
                .get(&self.url)
                .header("Authorization", &auth)
                .header("X-Client-Id", CLIENT_ID)
                .call(),
            Some(b) => self
                .agent
                .post(&self.url)
                .header("Authorization", &auth)
                .header("X-Client-Id", CLIENT_ID)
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
        // The site answers 401 to both: its text says which credential it was.
        401 => match parsed(a)["error"].as_str() {
            Some(m) if m.contains("not approved") || m.contains("app credentials") => {
                DumpersError::ClientRefused
            }
            _ => DumpersError::Unauthorized,
        },
        403 => DumpersError::Forbidden(
            parsed(a)["error"]
                .as_str()
                .unwrap_or("not allowed")
                .chars()
                .take(80)
                .collect(),
        ),
        429 => DumpersError::RateLimited,
        s => DumpersError::Refused(s),
    })
}

/// What the account has.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Remote {
    /// Canonical record keys.
    pub ids: BTreeSet<String>,
    /// Lower-case display name to its record key; `None` when several blueprints of the
    /// account share the name. Empty when the site lists keys only.
    pub names: BTreeMap<String, Option<String>>,
}

impl Remote {
    /// The record key the account has for this item: by its record key, else by a display
    /// name only one of the account's blueprints has.
    fn has(&self, record: Option<&str>, name: &str) -> Option<String> {
        match record {
            Some(id) => self.ids.contains(id).then(|| id.to_string()),
            None => self
                .names
                .get(&name.trim().to_lowercase())
                .cloned()
                .flatten(),
        }
    }
}

/// The account's acquired blueprints. A row is `{ internalName, blueprintName }`; a bare
/// record key (the first form of this API) is read too.
pub fn acquired(t: &dyn DumpersTransport, key: &str) -> Result<Remote, DumpersError> {
    let a = t.send(key, None)?;
    if let Some(e) = refusal(&a) {
        return Err(e);
    }
    let v = parsed(&a);
    let list = v["blueprints"]
        .as_array()
        .ok_or_else(|| DumpersError::Bad("no blueprint list".into()))?;
    let mut remote = Remote::default();
    for row in list {
        let Some(id) = row.as_str().or_else(|| row["internalName"].as_str()) else {
            continue;
        };
        let id = canonical_key(id);
        if let Some(name) = row["blueprintName"].as_str() {
            remote
                .names
                .entry(name.trim().to_lowercase())
                .and_modify(|had| {
                    if had.as_deref() != Some(id.as_str()) {
                        *had = None;
                    }
                })
                .or_insert_with(|| Some(id.clone()));
        }
        remote.ids.insert(id);
    }
    Ok(remote)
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
    if a.status == 400 && v["error"] == "unknown_blueprint" {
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

/// What one `blueprint_sync` batch came to; the site gives counts only.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Batch {
    pub added: u32,
    pub duplicate: u32,
}

/// Every name in one request, for a first sync.
pub fn post_batch(
    t: &dyn DumpersTransport,
    key: &str,
    blueprints: &[&str],
) -> Result<Batch, DumpersError> {
    let body = json!({ "type": "blueprint_sync", "blueprints": blueprints }).to_string();
    let a = t.send(key, Some(&body))?;
    if let Some(e) = refusal(&a) {
        return Err(e);
    }
    let v = parsed(&a);
    let n = |k: &str| v[k].as_u64().and_then(|n| u32::try_from(n).ok());
    match (v["success"].as_bool(), n("added"), n("duplicate")) {
        (Some(true), Some(added), Some(duplicate)) => Ok(Batch { added, duplicate }),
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
    remote: Option<&Remote>,
    again: bool,
) -> Vec<&'a Item> {
    items
        .iter()
        .filter(|i| match ledger.entries.get(&i.key) {
            Some(Done::Sent(id)) => again && remote.is_some_and(|r| !r.ids.contains(id)),
            Some(Done::Ambiguous | Done::Unknown) => again,
            None => true,
        })
        .collect()
}

/// Send what the account is missing. No request at all when the ledger leaves nothing to do
/// and `again` is off. Stops at the first error; the ledger keeps what went through, so the
/// next run carries on. `pause` is waited between single uploads.
///
/// `on` is asked before every request (and after every pause): once it says no, the run ends
/// with [`DumpersError::Stopped`] and no further request. The ledger then holds only the
/// answers that came back; the item that was next is left for a later run.
///
/// More than [`BATCH_OVER`] to send go as one batch first. The site answers a batch with
/// counts only, so the account is read again and whatever it does not show (by record key,
/// or by a display name only one of its blueprints has) is then asked one by one, which
/// tells the ones to mark by hand from the unknown ones.
pub fn sync(
    t: &dyn DumpersTransport,
    key: &str,
    items: &[Item],
    ledger: &mut Ledger,
    again: bool,
    pause: Duration,
    on: &dyn Fn() -> bool,
) -> (Report, Option<DumpersError>) {
    let mut report = Report::default();
    if !again && pending(items, ledger, None, false).is_empty() {
        return (report, None);
    }
    let still_on = || {
        if on() {
            Ok(())
        } else {
            Err(DumpersError::Stopped)
        }
    };
    if let Err(e) = still_on() {
        return (report, Some(e));
    }
    let mut remote = match acquired(t, key) {
        Ok(r) => r,
        Err(e) => return (report, Some(e)),
    };
    let record_of = |i: &Item| i.record.as_deref().map(canonical_key);
    let todo = pending(items, ledger, Some(&remote), again);
    let missing: Vec<&Item> = todo
        .iter()
        .copied()
        .filter(|i| remote.has(record_of(i).as_deref(), &i.name).is_none())
        .collect();
    // Keys of the items the batch carried: their counts are the batch's.
    let mut batched = BTreeSet::new();
    if missing.len() > BATCH_OVER {
        let names: Vec<String> = missing
            .iter()
            .map(|i| record_of(i).unwrap_or_else(|| i.name.clone()))
            .collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        if let Err(e) = still_on() {
            return (report, Some(e));
        }
        match post_batch(t, key, &names) {
            Ok(b) => {
                report.added += b.added;
                report.already += b.duplicate;
                batched = missing.iter().map(|i| i.key.as_str()).collect();
                if let Err(e) = still_on() {
                    return (report, Some(e));
                }
                remote = match acquired(t, key) {
                    Ok(r) => r,
                    Err(e) => return (report, Some(e)),
                };
            }
            // A list the site finds too long or cannot read: one by one instead.
            Err(DumpersError::Refused(400)) => {}
            Err(e) => return (report, Some(e)),
        }
    }
    let mut first = true;
    for item in todo {
        let record = record_of(item);
        let in_batch = batched.contains(item.key.as_str());
        if let Some(id) = remote.has(record.as_deref(), &item.name) {
            ledger.entries.insert(item.key.clone(), Done::Sent(id));
            report.already += u32::from(!in_batch);
            continue;
        }
        if !std::mem::take(&mut first) {
            std::thread::sleep(pause);
        }
        if let Err(e) = still_on() {
            return (report, Some(e));
        }
        let mut posted = post(t, key, record.as_deref().unwrap_or(&item.name));
        // The site's table may lag behind the game data: fall back to the name.
        if posted == Ok(Posted::Unknown) && record.is_some() {
            if let Err(e) = still_on() {
                return (report, Some(e));
            }
            posted = post(t, key, &item.name);
        }
        let done = match posted {
            Ok(Posted::Added(id)) => {
                report.added += 1;
                Done::Sent(id)
            }
            Ok(Posted::Had(id)) => {
                report.already += u32::from(!in_batch);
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
        /// How many names each batch carried.
        batches: Mutex<Vec<usize>>,
        gets: Mutex<u32>,
        status: Option<u16>,
        error: &'static str,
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
                return answer(s, json!({ "error": self.error }));
            }
            let Some(body) = body else {
                *self.gets.lock().unwrap() += 1;
                // As the site names them: `by_name` shows as "By Name".
                let list: Vec<_> = self
                    .has
                    .lock()
                    .unwrap()
                    .iter()
                    .map(|id| json!({ "internalName": id, "blueprintName": id.replace('_', " ") }))
                    .collect();
                return answer(200, json!({ "success": true, "blueprints": list }));
            };
            let v: Value = serde_json::from_str(body).unwrap();
            // `Some(new)` when the site knows exactly one blueprint of that name.
            let place = |s: &str| match s {
                "Twin" | "Nothing" | "new_key" => None,
                s => {
                    let id = canonical_key(&s.replace(' ', "_"));
                    Some((self.has.lock().unwrap().insert(id.clone()), id))
                }
            };
            if v["type"] == "blueprint_sync" {
                let list: Vec<&str> = v["blueprints"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter_map(Value::as_str)
                    .collect();
                self.batches.lock().unwrap().push(list.len());
                let placed: Vec<bool> = list.iter().filter_map(|s| place(s)).map(|p| p.0).collect();
                let added = placed.iter().filter(|new| **new).count();
                return answer(
                    200,
                    json!({ "success": true, "added": added, "duplicate": placed.len() - added,
                            "skipped": list.len() - placed.len() }),
                );
            }
            let sent = v["blueprint"].as_str().unwrap().to_string();
            self.posts.lock().unwrap().push(sent.clone());
            match (sent.as_str(), place(&sent)) {
                ("Twin", _) => answer(
                    202,
                    json!({ "success": false, "error": "ambiguous_blueprint" }),
                ),
                (_, None) => answer(
                    400,
                    json!({ "success": false, "error": "unknown_blueprint" }),
                ),
                (_, Some((new, id))) => answer(
                    200,
                    json!({ "success": true, "blueprint": id, "duplicate": !new }),
                ),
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
        sync(f, "k", items, l, again, Duration::ZERO, &|| true)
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
        for (status, error, want) in [
            (401, "Invalid sync key", DumpersError::Unauthorized),
            (
                401,
                "Sync key does not belong to this app",
                DumpersError::Unauthorized,
            ),
            (
                401,
                "This app is not approved for blueprint sync",
                DumpersError::ClientRefused,
            ),
            (
                401,
                "Missing approved app credentials",
                DumpersError::ClientRefused,
            ),
            (429, "Too many sync requests", DumpersError::RateLimited),
            (503, "Rate limit unavailable", DumpersError::Refused(503)),
        ] {
            let f = Fake {
                status: Some(status),
                error,
                ..Fake::default()
            };
            let mut l = Ledger::default();
            let (_, e) = run(&f, &[item("A", None)], &mut l, false);
            assert_eq!(e, Some(want));
            assert!(l.entries.is_empty());
        }
    }

    /// A first sync: one batch, the account read again, then one request for each name the
    /// account does not show by record key.
    #[test]
    fn many_go_as_one_batch_and_the_rest_one_by_one() {
        let f = Fake::default();
        f.has.lock().unwrap().insert("old".into());
        let items = [
            item("Old One", Some("BP_CRAFT_old")),
            item("A", Some("BP_CRAFT_a")),
            item("B", Some("BP_CRAFT_b")),
            item("By Name", None),
            item("Twin", None),
            item("Nothing", None),
        ];
        let mut l = Ledger::default();
        let (r, e) = run(&f, &items, &mut l, false);
        assert_eq!(e, None);
        assert_eq!(*f.batches.lock().unwrap(), [5]);
        assert_eq!(*f.gets.lock().unwrap(), 2);
        // What the account now shows, by record key or by name, is read off it; the others
        // are asked.
        assert_eq!(*f.posts.lock().unwrap(), ["Twin", "Nothing"]);
        assert_eq!((r.added, r.already), (3, 1));
        assert_eq!(r.ambiguous, ["Twin"]);
        assert_eq!(r.unknown, ["Nothing"]);
        assert_eq!(l.entries["by name"], Done::Sent("by_name".into()));
        assert_eq!(l.entries["a"], Done::Sent("a".into()));
        // Nothing new: no request at all.
        run(&f, &items, &mut l, false);
        assert_eq!(
            (*f.gets.lock().unwrap(), f.batches.lock().unwrap().len()),
            (2, 1)
        );
    }

    /// The plugin turned off mid-run: no request after that, the ledger holds only the answers
    /// that came back, and the run says it was stopped.
    #[test]
    fn turned_off_mid_run_stops_before_the_next_request() {
        let f = Fake::default();
        let items = [
            item("A", Some("BP_CRAFT_a")),
            item("B", Some("BP_CRAFT_b")),
            item("C", Some("BP_CRAFT_c")),
        ];
        let mut l = Ledger::default();
        let on = || f.posts.lock().unwrap().is_empty();
        let (r, e) = sync(&f, "k", &items, &mut l, false, Duration::ZERO, &on);
        assert_eq!(e, Some(DumpersError::Stopped));
        assert_eq!(
            e.unwrap().to_string(),
            "Stopped: the plugin was turned off."
        );
        assert_eq!(*f.posts.lock().unwrap(), ["a"]);
        assert_eq!(r.added, 1);
        assert_eq!(l.entries.len(), 1);
        assert_eq!(l.entries["a"], Done::Sent("a".into()));

        // Off before the run: not even the account is read.
        let f = Fake::default();
        let (_, e) = sync(
            &f,
            "k",
            &items,
            &mut Ledger::default(),
            true,
            Duration::ZERO,
            &|| false,
        );
        assert_eq!(e, Some(DumpersError::Stopped));
        assert_eq!(*f.gets.lock().unwrap(), 0);

        // Off once the batch went: the account is not read again, nothing asked one by one.
        let f = Fake::default();
        let many: Vec<Item> = ["A", "B", "C", "D", "E"]
            .iter()
            .map(|n| item(n, Some(&format!("BP_CRAFT_{}", n.to_lowercase()))))
            .collect();
        let on = || f.batches.lock().unwrap().is_empty();
        let mut l = Ledger::default();
        let (_, e) = sync(&f, "k", &many, &mut l, false, Duration::ZERO, &on);
        assert_eq!(e, Some(DumpersError::Stopped));
        assert_eq!(*f.gets.lock().unwrap(), 1);
        assert!(f.posts.lock().unwrap().is_empty());
        assert!(l.entries.is_empty());
    }

    #[test]
    fn key_shape() {
        let good = format!("tp_{}", "a1".repeat(24));
        assert_eq!(clean_key(&format!(" {good}\n")), Ok(Some(good)));
        assert_eq!(clean_key("  "), Ok(None));
        for bad in ["tp_123", "abc", &format!("tp_{}", "z".repeat(48))] {
            assert!(clean_key(bad).is_err(), "{bad}");
        }
        // The BP Dumper's own key is told apart.
        let dumper = clean_key(&format!("dr_{}", "a1".repeat(24))).unwrap_err();
        assert!(dumper.contains("BP Dumper"), "{dumper}");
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
            s.write_all(
                b"HTTP/1.1 403 Forbidden\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}",
            )
            .unwrap();
            String::from_utf8_lossy(&buf[..n]).to_lowercase()
        });
        let t = HttpTransport::build(&url, false);
        let e = acquired(&t, "tp_k").unwrap_err();
        assert_eq!(e, DumpersError::Forbidden("not allowed".into()));
        let req = server.join().unwrap();
        assert!(req.contains("authorization: bearer tp_k"));
        assert!(req.contains("x-client-id: starorg-codex"));
        assert!(!req.contains("x-client-secret"));
        assert!(!req.contains("x-dumper"));
    }

    /// Both forms of the account's list; a name two of its blueprints share is no match.
    #[test]
    fn the_list_is_read_as_rows_or_bare_keys() {
        struct One(Value);
        impl DumpersTransport for One {
            fn send(&self, _: &str, _: Option<&str>) -> Result<Answer, DumpersError> {
                Ok(Answer {
                    status: 200,
                    body: self.0.to_string().into_bytes(),
                })
            }
        }
        let rows = One(json!({ "success": true, "blueprints": [
            { "internalName": "BP_CRAFT_gun_01", "blueprintName": "P4-AR Rifle" },
            { "internalName": "hat_a", "blueprintName": "Hat" },
            { "internalName": "hat_b", "blueprintName": "Hat" },
            "bare_key",
            { "blueprintName": "No Key" },
        ]}));
        let r = acquired(&rows, "k").unwrap();
        assert_eq!(
            r.ids.iter().collect::<Vec<_>>(),
            ["bare_key", "gun_01", "hat_a", "hat_b"]
        );
        assert_eq!(r.has(None, " p4-ar rifle "), Some("gun_01".into()));
        assert_eq!(r.has(None, "Hat"), None);
        assert_eq!(r.has(Some("hat_b"), "anything"), Some("hat_b".into()));
        // A record key decides: the name is not asked when it is known and missing.
        assert_eq!(r.has(Some("other"), "P4-AR Rifle"), None);
    }
}
