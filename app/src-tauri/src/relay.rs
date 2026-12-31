//! The telemetry relay host (docs/plans/specs/telemetry-relay.md; contract in
//! [`crate::contract::relay`]): owns the [`starorg_relay::Publisher`] and decides when it runs.
//!
//! It runs only while **all** of these hold, and is dropped (the socket closed) as soon as
//! one does not:
//!
//! 1. Settings -> Advanced -> Experimental -> Live telemetry is on;
//! 2. a live stream of the game is connected ([`RelayFeed::Link`]; a link lost for longer
//!    than [`LINK_GRACE`] counts as gone, a stopped stream at once). The mock generator and a
//!    replay never feed the host (`crate::telemetry` taps live game streams only);
//! 3. the relay switch is on (`config.toml` `[relay] enabled`, off by default);
//! 4. the address is a valid relay origin ([`RelayAddress::parse_setting`]; empty by default,
//!    no suggested host);
//! 5. a room is set, with its password or an invite kept for that relay and room;
//! 6. a client token for that relay is kept (the Discord sign-in or a pasted token), and the
//!    relay was not signed out of since ([`SignedOutStore`]: a token a keyring kept through
//!    Sign out is never used);
//! 7. at least one data group that sends something is on (every group is off by default).
//!
//! **See my team** (`[relay] team`, off by default) is a switch of its own
//! (docs/plans/specs/relay-party-fleet.md). With it on, a sharing connection also receives the
//! room ([`Mode::PublishReceive`]), and without sharing (3 or 7 missing) a connection that only
//! receives runs ([`Mode::View`]: it sends its hello and nothing else). 1, 2, 4, 5 and 6 hold
//! for it as well. What teammates send lives in the publisher's memory: read with
//! [`RelayHost::team`], never copied here, never logged, gone with the connection. The player's
//! own life state ([`LifeTracker`]) is written into each frame before the allowlist, and a call
//! for help goes out only through [`RelayHost::need_help`].
//!
//! The keyring is read only once 1 to 5 and 7 hold (or when Settings asks for the status
//! with an address set, and no other caller reads it now: the status never waits for a
//! keyring unlock prompt). The token and the room password or invite live in the OS keyring
//! ([`crate::tokens`]), each with the relay (and room) it belongs to, so a changed address
//! never receives them. They never reach the webview, the Activity log, an error or a
//! `Debug` dump. Activity lines name the relay's host and the groups, nothing else.
//!
//! While the publisher runs, a watcher thread forwards its status ([`Publisher::watch_status`])
//! to the window as a [`RELAY_EVENT`], writes Activity lines for connects and refusals, and
//! renews the token: ahead of its expiry, and once after the relay asks for a new sign-in.
//!
//! **Availability** ([`RELAY_AVAILABLE`], the `relay` cargo feature; no shipped build since 2.3):
//! a host built without it is closed for good. It never spawns a publisher or its watcher,
//! never calls the sign-in or renewal (no network request), never reads, writes or deletes
//! the relay keyring entries, never reads or writes `[relay]` in `config.toml` (saved settings
//! and a kept sign-in from another build stay as they are, unused), drops every stream input
//! and refuses join links. Its status says `available: false`, so the window shows no relay
//! control at all.

use crate::contract::relay::*;
use crate::contract::types::{AppError, CmdResult, ErrorCode, LogLevel, TokenStoreKind};
use crate::telemetry::{RelayFeed, RelayTap};
use crate::tokens::{Slot, TokenStore};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use starorg_core::config::RelayPrefs;
use starorg_relay::team::{Pulses, Team};
use starorg_relay::{
    ClientToken, Door, Group, HelpCall, InviteCode, Mode, PublisherConfig, RelayAddress, Secret,
    Selection, Status, TokenGrant,
};
use starorg_telemetry::life::LifeTracker;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// A reconcile reads everything again at most this often when its inputs keep changing,
/// then stops sharing instead of acting on a view that may be old.
const RECONCILE_TRIES: u32 = 64;

/// Sharing with a relay is part of this build (the `relay` cargo feature). Off: every relay
/// host of the app is built unavailable ([`RelayHost::new`]) and the relay has no row in the
/// Plugins list. Not in `default` since 2.3 (this crate's Cargo.toml says why).
pub const RELAY_AVAILABLE: bool = cfg!(feature = "relay");

/// What a relay command answers in a build without the relay.
pub const NOT_AVAILABLE: &str = "Sharing with a relay is not available in this version.";

/// What a relay command answers while the plugin is off.
pub const PLUGIN_OFF: &str =
    "The Telemetry relay is off. Turn it on in Settings > Add-ons > Plugins.";

fn not_available() -> AppError {
    err(ErrorCode::NotImplemented, NOT_AVAILABLE)
}

/// Why sharing stopped at [`RelayHost::shutdown`].
const CLOSING: &str = "the app is closing";

/// A live link lost for longer than this stops sharing (a short reconnect does not).
pub const LINK_GRACE: Duration = Duration::from_secs(15);
/// The token is renewed this long before it expires.
pub const REFRESH_AHEAD_S: u64 = 300;
/// How often the watcher looks at the publisher.
const WATCH_EVERY: Duration = Duration::from_millis(200);
/// At most one call for help in this long.
pub const HELP_EVERY: Duration = Duration::from_secs(10);
/// A frames-sent count goes to the window at most this often.
const COUNT_EVERY: Duration = Duration::from_secs(1);

/// What is never sent, whatever is switched on (spec, "Never sent").
pub const NEVER_SENT: &[&str] = &[
    "Other players' handles (People, and the names nearby)",
    "Your wallet balance",
    "Entity ids",
    "The server address, shard and session ids",
    "The raw frame: only the listed fields are copied",
    "Game actions",
];

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn now_s() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn err(code: ErrorCode, msg: impl Into<String>) -> AppError {
    AppError::new(code, msg)
}

/// The few Game.log values the relay's filter reads (`own_ship.display`, `zone.text`,
/// `armistice`; `system`), built from the reader's view. Nothing else leaves this function.
pub fn gamelog_feed(view: &starorg_telemetry::gamelog::GameLogView) -> (Value, Value) {
    let s = &view.signals;
    let mut signals = serde_json::Map::new();
    if let Some(o) = &s.own_ship {
        signals.insert("own_ship".into(), json!({ "display": o.display }));
    }
    if let Some(z) = &s.zone {
        signals.insert("zone".into(), json!({ "text": z.text }));
    }
    signals.insert("armistice".into(), Value::Bool(s.armistice));
    let mut session = serde_json::Map::new();
    if let Some(sys) = &view.session.system {
        session.insert("system".into(), Value::String(sys.clone()));
    }
    (Value::Object(signals), Value::Object(session))
}

// ---------------------------------------------------------------------------------------
// What the host needs from outside (tests and the mock swap all of it)
// ---------------------------------------------------------------------------------------

/// The running publisher, as the host drives it.
pub trait PublisherPort: Send {
    /// What the last `welcome` said about the room's id (stand-ins: nothing).
    fn welcome_room(&self) -> Option<starorg_relay::WelcomeRoom> {
        None
    }
    fn set_frame(&self, frame: Value);
    fn set_signals(&self, signals: Value);
    fn set_session(&self, session: Value);
    fn set_selection(&self, selection: Selection);
    fn set_token(&self, token: ClientToken);
    fn retry(&self);
    fn status(&self) -> Status;
    /// The new status, when it changed since the last call.
    fn status_changed(&mut self) -> Option<Status>;
    fn frames_sent(&self) -> u64;
    /// The relay's close code behind the last `Refused` or `Unreachable`: with one, the status'
    /// reason is the relay's own text ([`starorg_relay::Publisher::close_code`]).
    fn close_code(&self) -> Option<u16>;
    /// The teammates now (empty on a send-only connection).
    fn team(&self) -> Team;
    /// Whether [`Self::team`] changed since the last call.
    fn team_changed(&mut self) -> bool;
    fn team_pulses(&self) -> Pulses;
    fn set_help(&self, call: Option<HelpCall>);
    /// A call for help would go out now.
    fn help_ready(&self) -> bool;
}

/// Starts a publisher.
pub type Spawn =
    Arc<dyn Fn(PublisherConfig, ClientToken, Selection) -> Box<dyn PublisherPort> + Send + Sync>;

/// [`starorg_relay::Publisher`] on Tauri's Tokio runtime. Dropping it closes the socket.
struct LivePort {
    publisher: starorg_relay::Publisher,
    changed: Box<dyn FnMut() -> Option<Status> + Send>,
    team_changed: Box<dyn FnMut() -> bool + Send>,
}

impl PublisherPort for LivePort {
    fn welcome_room(&self) -> Option<starorg_relay::WelcomeRoom> {
        self.publisher.welcome_room()
    }
    fn set_frame(&self, frame: Value) {
        self.publisher.set_frame(frame);
    }
    fn set_signals(&self, signals: Value) {
        self.publisher.set_signals(signals);
    }
    fn set_session(&self, session: Value) {
        self.publisher.set_session(session);
    }
    fn set_selection(&self, selection: Selection) {
        self.publisher.set_selection(selection);
    }
    fn set_token(&self, token: ClientToken) {
        self.publisher.set_token(token);
    }
    fn retry(&self) {
        self.publisher.retry();
    }
    fn status(&self) -> Status {
        self.publisher.status()
    }
    fn status_changed(&mut self) -> Option<Status> {
        (self.changed)()
    }
    fn frames_sent(&self) -> u64 {
        self.publisher.frames_sent()
    }
    fn close_code(&self) -> Option<u16> {
        self.publisher.close_code()
    }
    fn team(&self) -> Team {
        self.publisher.team()
    }
    fn team_changed(&mut self) -> bool {
        (self.team_changed)()
    }
    fn team_pulses(&self) -> Pulses {
        self.publisher.team_pulses()
    }
    fn set_help(&self, call: Option<HelpCall>) {
        self.publisher.set_help(call);
    }
    fn help_ready(&self) -> bool {
        self.publisher.help_ready()
    }
}

/// The real publisher, on the app's runtime.
pub fn tauri_spawn() -> Spawn {
    Arc::new(
        |config: PublisherConfig, token: ClientToken, selection: Selection| {
            let rt = tauri::async_runtime::handle();
            let publisher =
                starorg_relay::Publisher::spawn_on(rt.inner(), config, token, selection);
            let mut rx = publisher.watch_status();
            let mut team = publisher.watch_team();
            Box::new(LivePort {
                publisher,
                changed: Box::new(move || {
                    if rx.has_changed().unwrap_or(false) {
                        Some(rx.borrow_and_update().clone())
                    } else {
                        None
                    }
                }),
                team_changed: Box::new(move || {
                    let changed = team.has_changed().unwrap_or(false);
                    if changed {
                        team.borrow_and_update();
                    }
                    changed
                }),
            }) as Box<dyn PublisherPort>
        },
    )
}

/// Why a browser sign-in ended without a token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignInFail {
    Cancelled,
    /// A token-free message.
    Failed(String),
}

/// The relay's sign-in: the browser flow and the renewal.
pub trait RelayAuth: Send + Sync {
    /// Listen on loopback, `open` the login URL, wait (until `cancel()`), exchange the code.
    fn sign_in(
        &self,
        relay: &RelayAddress,
        open: &dyn Fn(&str) -> Result<(), String>,
        cancel: &dyn Fn() -> bool,
    ) -> Result<TokenGrant, SignInFail>;
    /// A fresh token for `token` (bound to `relay`); a token-free message on failure.
    fn refresh(&self, relay: &RelayAddress, token: &ClientToken) -> Result<TokenGrant, String>;
    /// Whether the app itself renews a token that runs out ([`Self::refresh`]). With the
    /// sandboxed plugin the plugin does, and hands the new one over.
    fn renews(&self) -> bool {
        true
    }
    /// Whether the relay server answers at all ([`starorg_relay::signin::answers`]): no
    /// token, no room, nothing about the player. A message on failure. A stand-in that does not
    /// say asks nothing and fails.
    fn answers(&self, _relay: &RelayAddress) -> Result<(), String> {
        Err("this build cannot ask the relay".into())
    }
    /// `GET /rooms` with the token (only to its own relay): the account's open rooms. A
    /// stand-in that does not say is an older relay without it.
    fn my_rooms(&self, _relay: &RelayAddress, _token: &ClientToken) -> starorg_relay::MyRooms {
        starorg_relay::MyRooms::NotSupported
    }
}

/// [`starorg_relay::signin`] over the network.
pub struct NetAuth;

impl RelayAuth for NetAuth {
    fn sign_in(
        &self,
        relay: &RelayAddress,
        open: &dyn Fn(&str) -> Result<(), String>,
        cancel: &dyn Fn() -> bool,
    ) -> Result<TokenGrant, SignInFail> {
        use starorg_relay::signin::{self, CALLBACK_TIMEOUT, LoginStart};
        use starorg_relay::{AuthError, CallbackListener};
        let fail = |e: AuthError| match e {
            AuthError::Cancelled => SignInFail::Cancelled,
            e => SignInFail::Failed(e.to_string()),
        };
        let listener = CallbackListener::bind().map_err(fail)?;
        let start = LoginStart::new(relay, listener.port()).map_err(fail)?;
        open(start.url())
            .map_err(|e| SignInFail::Failed(format!("cannot open the browser: {e}")))?;
        let code = listener
            .wait(start.state(), CALLBACK_TIMEOUT, cancel)
            .map_err(fail)?;
        if cancel() {
            return Err(SignInFail::Cancelled);
        }
        signin::exchange(relay, &code, &start).map_err(fail)
    }

    fn refresh(&self, relay: &RelayAddress, token: &ClientToken) -> Result<TokenGrant, String> {
        starorg_relay::signin::refresh(relay, token).map_err(|e| e.to_string())
    }

    fn answers(&self, relay: &RelayAddress) -> Result<(), String> {
        starorg_relay::signin::answers(relay).map_err(|e| e.to_string())
    }

    fn my_rooms(&self, relay: &RelayAddress, token: &ClientToken) -> starorg_relay::MyRooms {
        starorg_relay::rooms::my_rooms(relay, token)
    }
}

/// Where `[relay]` is read and saved.
pub trait RelayConfigStore: Send + Sync {
    fn load(&self) -> Result<RelayPrefs, String>;
    fn save(&self, prefs: &RelayPrefs) -> Result<(), String>;
    /// The secrets are kept per address and room, so a save of another one brings others.
    fn secrets_by_address(&self) -> bool {
        false
    }
}

/// `config.toml` (the real backend).
pub struct TomlConfig(pub starorg_core::appdirs::AppDirs);

impl RelayConfigStore for TomlConfig {
    fn load(&self) -> Result<RelayPrefs, String> {
        starorg_core::config::Config::load(&self.0)
            .map(|c| starorg_core::config::relay_prefs(&c))
            .map_err(|e| e.to_string())
    }

    /// Only `[relay]` is written, read and changed under the config lock: a whole-file save of
    /// a copy loaded earlier (the telemetry settings) and this never undo each other.
    fn save(&self, prefs: &RelayPrefs) -> Result<(), String> {
        starorg_core::config::update_relay_prefs(&self.0, |p| *p = prefs.clone())
    }
}

/// In memory (the mock backend, tests).
/// Starts with the plugin on, as a user who turned it on.
pub struct MemoryConfig(pub Mutex<RelayPrefs>);

impl Default for MemoryConfig {
    fn default() -> Self {
        Self(Mutex::new(RelayPrefs {
            plugin: true,
            ..RelayPrefs::default()
        }))
    }
}

impl RelayConfigStore for MemoryConfig {
    fn load(&self) -> Result<RelayPrefs, String> {
        Ok(lock(&self.0).clone())
    }

    fn save(&self, prefs: &RelayPrefs) -> Result<(), String> {
        *lock(&self.0) = prefs.clone();
        Ok(())
    }
}

/// Opens a URL in the system browser.
pub type Browser = Arc<dyn Fn(&str) -> Result<(), String> + Send + Sync>;

/// In the signed-out marks: every relay (Sign out could not tell which relay the token was for,
/// or the marks could not be read), but those let out of it ([`LET_IN`]).
const ANY_RELAY: &str = "*";

/// In the signed-out marks, before an origin: that relay was signed in to again since the mark
/// for every relay ([`ANY_RELAY`]).
const LET_IN: char = '!';

/// Whether the marks say the relay of `origin` (`None`: a token whose relay is not known) is
/// signed out of.
fn marked_out(marks: &[String], origin: Option<&str>) -> bool {
    let let_in = |o: &str| marks.iter().any(|m| m.strip_prefix(LET_IN) == Some(o));
    match origin {
        Some(o) => {
            marks.iter().any(|m| m == o) || (marks.iter().any(|m| m == ANY_RELAY) && !let_in(o))
        }
        None => marks.iter().any(|m| m == ANY_RELAY),
    }
}

/// Mark `origin` (or [`ANY_RELAY`]: every relay, none let out) as signed out of.
fn mark_out(marks: &mut Vec<String>, origin: &str) {
    if origin == ANY_RELAY {
        marks.retain(|m| !m.starts_with(LET_IN));
    } else {
        marks.retain(|m| m.strip_prefix(LET_IN) != Some(origin));
    }
    if !marks.iter().any(|m| m == origin) {
        marks.push(origin.to_string());
    }
}

/// Sign `origin` in again: its own mark goes, and it is let out of a mark for every relay.
fn mark_in(marks: &mut Vec<String>, origin: &str) {
    marks.retain(|m| m != origin);
    if marks.iter().any(|m| m == ANY_RELAY) {
        let entry = format!("{LET_IN}{origin}");
        if !marks.contains(&entry) {
            marks.push(entry);
        }
    }
}

/// The relays signed out of ([`RelayHost::sign_out`]): their origins, kept in the app's own
/// data, never in the keyring (a keyring that did not answer the delete must not be the one
/// that says it is gone). No secret is in it. While a relay is in it a token for it found in
/// the keyring is ignored and removed again; only a new sign-in or pasted token for it takes it
/// out.
pub trait SignedOutStore: Send + Sync {
    /// The origins; an error when they cannot be read.
    fn load(&self) -> Result<Vec<String>, String>;
    fn save(&self, origins: &[String]) -> Result<(), String>;
    /// Sign out's save: like [`Self::save`], but a store with a second place keeps the
    /// sign-outs there when the first cannot be written ([`SignedOutFile`]).
    fn save_sign_out(&self, origins: &[String]) -> Result<(), String> {
        self.save(origins)
    }
}

/// `relay-signed-out.json` in the app's data folder (the real backend), and a second copy
/// (`backup`, in the config folder beside the token files) that Sign out writes when the
/// first cannot be written: a keyring that refuses the delete and a data folder that refuses
/// the mark leave the sign-out kept all the same. The second copy holds sign-outs only, never
/// a relay signed in to again; it is read with the first (what it names stays signed out, a
/// mark for every relay drops every let-in) and removed by the next save of the first. One
/// that cannot be read counts as every relay signed out.
pub struct SignedOutFile {
    pub path: PathBuf,
    pub backup: PathBuf,
}

#[derive(Serialize, Deserialize)]
struct SignedOutRecord {
    signed_out: Vec<String>,
}

fn read_marks(path: &std::path::Path) -> Result<Vec<String>, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str::<SignedOutRecord>(&text)
            .map(|r| r.signed_out)
            .map_err(|e| format!("{}: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

fn write_marks(path: &std::path::Path, origins: &[String]) -> Result<(), String> {
    let text = serde_json::to_string_pretty(&SignedOutRecord {
        signed_out: origins.to_vec(),
    })
    .map_err(|e| e.to_string())?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    starorg_core::fsutil::write_atomic(path, text.as_bytes())
        .map_err(|e| format!("{}: {e}", path.display()))
}

impl SignedOutStore for SignedOutFile {
    fn load(&self) -> Result<Vec<String>, String> {
        let mut marks = read_marks(&self.path)?;
        for m in read_marks(&self.backup)? {
            if !m.starts_with(LET_IN) {
                mark_out(&mut marks, &m);
            }
        }
        Ok(marks)
    }

    /// The first copy; the second goes once the first holds everything (what was loaded,
    /// the second copy included, and changed since).
    fn save(&self, origins: &[String]) -> Result<(), String> {
        write_marks(&self.path, origins)?;
        match std::fs::remove_file(&self.backup) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(format!("{}: {e}", self.backup.display())),
        }
    }

    fn save_sign_out(&self, origins: &[String]) -> Result<(), String> {
        let first = match self.save(origins) {
            Ok(()) => return Ok(()),
            Err(e) => e,
        };
        // The sign-outs only: the first copy's let-ins are not this copy's to keep.
        let mut out = read_marks(&self.backup).unwrap_or_default();
        out.retain(|m| !m.starts_with(LET_IN));
        for m in origins.iter().filter(|m| !m.starts_with(LET_IN)) {
            mark_out(&mut out, m);
        }
        write_marks(&self.backup, &out).map_err(|second| format!("{first}; {second}"))
    }
}

/// In memory (the mock backend, tests).
#[derive(Default)]
pub struct MemorySignedOut(pub Mutex<Vec<String>>);

impl SignedOutStore for MemorySignedOut {
    fn load(&self) -> Result<Vec<String>, String> {
        Ok(lock(&self.0).clone())
    }

    fn save(&self, origins: &[String]) -> Result<(), String> {
        *lock(&self.0) = origins.to_vec();
        Ok(())
    }
}

/// Everything the host needs from outside.
pub struct RelayDeps {
    pub config: Arc<dyn RelayConfigStore>,
    pub tokens: Arc<dyn TokenStore>,
    pub signed_out: Arc<dyn SignedOutStore>,
    pub spawn: Spawn,
    pub auth: Arc<dyn RelayAuth>,
    pub browser: Browser,
}

impl RelayDeps {
    /// The app: `config.toml`, the keyring (or the owner-only files in `token_dir`), the
    /// signed-out marks in the data folder (Sign out's second copy in `token_dir`), the real
    /// publisher and sign-in, the system browser.
    pub fn system(dirs: starorg_core::appdirs::AppDirs, token_dir: PathBuf) -> Self {
        let signed_out = SignedOutFile {
            path: dirs.data.join("relay-signed-out.json"),
            backup: token_dir.join("relay-signed-out.json"),
        };
        Self {
            config: Arc::new(TomlConfig(dirs)),
            tokens: Arc::new(crate::tokens::KeyringOrFile::new(token_dir)),
            signed_out: Arc::new(signed_out),
            spawn: tauri_spawn(),
            auth: Arc::new(NetAuth),
            browser: Arc::new(|url| open::that_detached(url).map_err(|e| e.to_string())),
        }
    }
}

// ---------------------------------------------------------------------------------------
// The secrets as kept in the keyring (never Debug, never Serialize outside it)
// ---------------------------------------------------------------------------------------

#[derive(Serialize, Deserialize)]
struct TokenRecord {
    /// The origin of the relay the token belongs to.
    origin: String,
    token: String,
}

#[derive(Serialize, Deserialize)]
struct DoorRecord {
    origin: String,
    room: String,
    /// `password` or `invite`.
    kind: String,
    value: String,
}

/// What Sign out's removal of the token did ([`RelayHost::forget_token`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Forgot {
    /// Gone from every place, and the relays signed out of are marked.
    Gone,
    /// Gone from every place this session can tell of; the marks could not be saved. Not
    /// reported as done: a keyring the session cannot reach (another session's, or one counted
    /// absent without a session bus) may still hold it, and nothing marks it signed out.
    GoneUnmarked,
    /// Still in the place named; marked as signed out of, so never used.
    Kept(crate::tokens::KeptIn),
    /// Still in the place named, and the marks could not be saved in either place
    /// ([`SignedOutStore::save_sign_out`]): ignored until the app closes, then the keyring may
    /// give it back as a sign-in.
    KeptUnmarked(crate::tokens::KeptIn),
}

/// A kept token, bound to its relay.
struct KeptToken {
    token: ClientToken,
    origin: String,
}

/// The two relay keyring entries as last read or written by this host (`None`: not read
/// yet). Every write and delete of [`Slot::RelayToken`] and [`Slot::RelayDoor`] goes through
/// [`RelayHost`], so the copy stays right; [`RelayHost::retry`] drops it. Without it the
/// Settings card's once-a-second `relay_status` opened several Secret Service sessions a
/// second (and could raise a locked keyring's unlock prompt every second).
#[derive(Default)]
struct SecretCache {
    token: Option<Option<Secret>>,
    /// The token in [`Self::token`] came from the app folder's file, not the keyring (a
    /// keyring with nothing in it, or one that did not answer: it may still hold a token for
    /// another relay). Its relay is then not positively known to Sign out.
    token_in_file: bool,
    door: Option<Option<Secret>>,
    /// Counts the writes and deletes of [`Slot::RelayToken`] (kept by [`RelayHost::retry`]):
    /// a sign-in whose exchange was in flight meanwhile (a Sign out, a pasted token) keeps
    /// nothing.
    token_writes: u64,
    /// The signed-out marks ([`SignedOutStore`]) as last read or written (`None`: not read
    /// yet, or the read failed).
    signed_out: Option<Vec<String>>,
}

impl SecretCache {
    fn slot(&mut self, slot: Slot) -> &mut Option<Option<Secret>> {
        match slot {
            Slot::RelayDoor => &mut self.door,
            _ => &mut self.token,
        }
    }
}

// ---------------------------------------------------------------------------------------
// The host
// ---------------------------------------------------------------------------------------

/// Where [`RelayEvent`]s go (the app emits them to the window).
pub type RelayEmit = Arc<dyn Fn(RelayEvent) + Send + Sync>;

/// Told what happened to a teammate: the kind of alert, never whom.
pub type OnTeammate = Arc<dyn Fn(&'static str) + Send + Sync>;

#[derive(Clone, PartialEq)]
struct RunKey {
    origin: String,
    room: String,
    door: Door,
    member: Option<String>,
    mode: Mode,
    /// Dropping the stored id (the user chose the room of that name) starts a new connection.
    room_id: Option<starorg_relay::RoomId>,
}

struct Run {
    epoch: u64,
    key: RunKey,
    /// The changes of teammates already told ([`RelayHost::set_on_teammate`]).
    told: Pulses,
    relay: RelayAddress,
    port: Box<dyn PublisherPort>,
    token: ClientToken,
}

struct State {
    telemetry_on: bool,
    /// A live game stream is connected.
    live: bool,
    /// When the live link was lost (for [`LINK_GRACE`]).
    lost_at: Option<Instant>,
    /// The latest live values (for the preview and a new publisher).
    frame: Option<Arc<Value>>,
    signals: Option<Value>,
    session: Option<Value>,
    /// The player's own life state, whatever is shared.
    life: LifeTracker,
    /// The last call for help, and when the one that runs ends.
    called_at: Option<Instant>,
    help_until: Option<Instant>,
    /// A connection that shows the team started or stopped: the window is told with the next
    /// [`RelayHost::emit`], outside the state lock.
    team_moved: bool,
    run: Option<Run>,
    epoch: u64,
    status: Status,
    frames_sent: u64,
    signin_active: bool,
    cancel: Arc<AtomicBool>,
    signin_error: Option<String>,
    /// A renewal was tried for the current token (one try, then the user is asked).
    refresh_tried: bool,
    /// A renewal thread is on its way ([`RelayHost::renew`]): never two at once, also across
    /// a publisher restart.
    renewing: bool,
    /// The running publisher asked for a new sign-in while a renewal was on its way: its own
    /// renewal starts once that one is done (the ask is an edge, it does not come again).
    renew_asked: bool,
    log: Vec<(LogLevel, String)>,
    /// Connected, lost and renewed lines of a relay that comes and goes.
    lines: LinkLines,
    /// Counts the changes of what [`RelayHost::reconcile`] reads: the stream (`live`), the
    /// Live telemetry switch, a renewed token kept, and every reconcile asked for (a caller
    /// asks after it changed `config.toml` or the keyring). A reconcile whose view is older than this when it would
    /// act reads again, so a stop that lands meanwhile is never undone.
    inputs: u64,
    /// The highest stream session known to have ended ([`RelayFeed::Ended`]): a link state,
    /// frame or Game.log value of it or an older one is dropped ([`RelayTap`]).
    ended: u64,
    /// The app is closing ([`RelayHost::shutdown`]): nothing starts any more.
    closed: bool,
    /// Commands that stopped sharing before they wait for their write
    /// ([`RelayHost::change_stopping`]): nothing starts until each has reconciled.
    holds: u32,
    /// The reconnect question and the game-closed clock ([`session`]).
    asking: session::Session,
}

/// The window in which a relay's connected, lost and renewed lines are written once each and
/// then only counted. Longer than the publisher's longest backoff, or nothing would add up.
pub const LINK_WINDOW: Duration = Duration::from_secs(600);

/// One kind of [`LinkLines`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LinkLine {
    Connected,
    Lost,
    Renewed,
}

/// Activity lines of a connection that comes and goes, as `crate::bridge::RefusedLines`: the
/// first of each kind is written, more within [`LINK_WINDOW`] are counted into one summary line
/// per window, so a relay that keeps closing never pushes the user's history out of Activity.
#[derive(Debug, Default)]
struct LinkLines {
    host: String,
    since: Option<Instant>,
    written: [bool; 3],
    held: [u32; 3],
}

impl LinkLines {
    /// A `kind` for `host` at `now`: `true` when its own line is written.
    fn note(&mut self, kind: LinkLine, host: &str, now: Instant) -> bool {
        if self.since.is_none() || self.host != host {
            *self = Self {
                host: host.to_string(),
                since: Some(now),
                ..Self::default()
            };
        }
        let k = kind as usize;
        if std::mem::replace(&mut self.written[k], true) {
            self.held[k] = self.held[k].saturating_add(1);
            return false;
        }
        true
    }

    /// The summary due at `now`, or at once with `force` (sharing stops).
    fn flush(&mut self, now: Instant, force: bool) -> Option<String> {
        let since = self.since?;
        if !force && now.saturating_duration_since(since) < LINK_WINDOW {
            return None;
        }
        let [connected, lost, renewed] = std::mem::take(&mut self.held);
        if force || connected + lost + renewed == 0 {
            self.since = None;
            self.written = [false; 3];
        } else {
            self.since = Some(now);
        }
        if connected + lost + renewed == 0 {
            return None;
        }
        let renewed = match renewed {
            0 => String::new(),
            n => format!(", sign-in renewed {n} more times"),
        };
        Some(format!(
            "Telemetry relay: the connection to {} comes and goes: connected {connected} and lost \
             {lost} more times{renewed} (counted, not listed one by one, within {} minutes)",
            self.host,
            LINK_WINDOW.as_secs() / 60
        ))
    }
}

impl State {
    fn live_ok(&self) -> bool {
        self.live || self.lost_at.is_some_and(|t| t.elapsed() < LINK_GRACE)
    }

    fn note(&mut self, level: LogLevel, msg: String) {
        self.log.push((level, msg));
    }
}

struct Inner {
    /// [`RELAY_AVAILABLE`] for the app; fixed for the host's life.
    available: bool,
    /// `[relay] plugin`, read at the start and changed by [`RelayHost::set_plugin`] only.
    plugin: AtomicBool,
    deps: RelayDeps,
    state: Mutex<State>,
    /// Told that something [`RelayFacts`] shows may have changed ([`RelayHost::set_on_change`]).
    on_change: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
    /// The connection last given to `on_change` (a frame count alone is no change).
    told: Mutex<Status>,
    emit: Mutex<Option<RelayEmit>>,
    /// Told that the team changed, without it ([`RelayHost::set_team_emitter`]).
    on_team: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
    /// Told what happened to a teammate, never to whom ([`RelayHost::set_on_teammate`]).
    on_teammate: Mutex<Option<OnTeammate>>,
    /// The clock of [`State::life`].
    epoch: Instant,
    /// One reconcile at a time.
    reconciling: Mutex<()>,
    /// One read-and-note of the Live telemetry switch at a time ([`RelayHost::sync_telemetry_on`]).
    telemetry_switch: Mutex<()>,
    /// A `starorg-codex://relay/join` link waiting for the user's confirm dialog
    /// ([`crate::deeplink`]). Held only; nothing here acts on it.
    links: crate::deeplink::PendingLinks,
    /// The sandboxed plugin that does the connection's work ([`slot`]).
    #[cfg(feature = "relay-plugin")]
    slot: Option<slot::Side>,
    /// The relay keyring entries, read once ([`SecretCache`]).
    secrets: Mutex<SecretCache>,
    /// Told that the reconnect question or the leave clock changed
    /// ([`RelayHost::set_ask_emitter`]).
    on_ask: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
    /// `config.toml` could not be switched off at launch ([`RelayHost::settle_launch`]): sharing
    /// and See my team read as off until a save of the user's own.
    masked: AtomicBool,
    /// Whether sharing is switched on, as last read from `config.toml`, and when: the team is
    /// asked for several times a second while a team part is over the game
    /// ([`RelayHost::wanted_lately`]).
    wanted: Mutex<Option<(Instant, bool)>>,
    /// Tests: how far [`RelayHost::now`] is ahead of the real clock, in ms.
    #[cfg(test)]
    skew: std::sync::atomic::AtomicU64,
    /// Tests: the leave clock gets its own thread (off: the test calls `leave_tick`).
    #[cfg(test)]
    leave_driver: AtomicBool,
    /// Tests: the `starorg-relay-start` threads, joined by [`RelayHost::join_starts`].
    #[cfg(test)]
    starts: Mutex<Vec<std::thread::JoinHandle<()>>>,
    /// Tests: called by a reconcile between its reads and its act.
    #[cfg(test)]
    after_eval: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
    /// Tests: the commands waiting for the reconciling lock in [`RelayHost::change`].
    #[cfg(test)]
    waiting: std::sync::atomic::AtomicU32,
    /// Tests: the `starorg-relay-renew` threads started by [`RelayHost::watch_once`].
    #[cfg(test)]
    renews: std::sync::atomic::AtomicU32,
    /// Tests: the watcher thread cannot be started ([`RelayHost::watch`]).
    #[cfg(test)]
    no_watcher: AtomicBool,
}

/// How long [`RelayHost::facts`] waits for another reader of the kept secrets.
const FACTS_WAIT: Duration = Duration::from_millis(100);

/// What [`RelayHost::facts`] says.
#[derive(Debug, Clone)]
pub struct RelayFacts {
    /// The plugin's own switch; off: everything else is empty.
    pub plugin: bool,
    /// As saved (`[relay]`), the switch included.
    pub settings: RelaySettings,
    /// The address's host, when the address is valid.
    pub host: Option<String>,
    /// The kinds of data that would be sent, by name.
    pub sends: String,
    /// Why nothing is sent; the password, invite and sign-in only once they were read.
    pub blocked_by: Vec<RelayBlock>,
    /// The game streams.
    pub live: bool,
    pub publisher: Status,
    /// What the connection is for (none: no connection).
    pub mode: Option<Mode>,
}

impl Default for RelayFacts {
    fn default() -> Self {
        Self {
            plugin: false,
            settings: RelaySettings::default(),
            host: None,
            sends: String::new(),
            blocked_by: Vec::new(),
            live: false,
            publisher: Status::Off,
            mode: None,
        }
    }
}

/// The telemetry relay of one backend. Cheap to clone (shared state).
#[derive(Clone)]
pub struct RelayHost {
    inner: Arc<Inner>,
}

/// Reads a relay keyring entry ([`RelayHost::read_slot`], or with the cache's lock held).
type Read<'a> = dyn FnMut(Slot) -> Option<Secret> + 'a;

/// What a reconcile found: the plan to publish, or why not.
struct Plan {
    relay: RelayAddress,
    room: String,
    door: Door,
    member: Option<String>,
    token: ClientToken,
    selection: Selection,
    mode: Mode,
    /// The room from last time (`[relay] room_id`), sent in `hello`.
    room_id: Option<starorg_relay::RoomId>,
}

struct Eval {
    blocks: Vec<RelayBlock>,
    plan: Option<Plan>,
}

pub fn selection_of(p: &RelayPrefs) -> Selection {
    let g = p.groups;
    Selection {
        ship: g.ship,
        pilot: g.pilot,
        flight: g.flight,
        location: g.location,
        crime: g.crime,
        contract: g.contract,
    }
}

/// Sharing is started and some group sends.
fn shares(p: &RelayPrefs) -> bool {
    p.enabled && selection_of(p).sends_anything()
}

/// Accepting `j` turns the sharing switch off: it is on, and the link names another relay or
/// another room than the saved ones. Sharing never moves to a new room by itself.
fn turns_sharing_off(prefs: &RelayPrefs, j: &starorg_relay::JoinRequest) -> bool {
    prefs.enabled && leaves_room(prefs, j)
}

/// `j` names another relay or another room than the saved ones.
fn leaves_room(prefs: &RelayPrefs, j: &starorg_relay::JoinRequest) -> bool {
    let same_relay =
        RelayAddress::parse_setting(&prefs.address).is_ok_and(|r| r.origin() == j.relay.origin());
    let same_room = starorg_relay::normalize_label(&prefs.room)
        .is_some_and(|r| Some(r) == starorg_relay::normalize_label(&j.room));
    !(same_relay && same_room)
}

/// Why a publisher stopped for new settings.
const SETTINGS_CHANGED: &str = "the relay settings changed";

/// Why a publisher stopped for a sign-in of another account.
const ACCOUNT_CHANGED: &str = "the relay sign-in changed to another account";

/// What a connection is about to change for: the words the sandboxed plugin's `stop` gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// Start sharing or See my team.
    Switch,
    /// The address, the room, the name in it or its password.
    Settings,
    /// A group turned off while others stay on.
    Groups,
    SignIn,
    TryAgain,
    /// The app's own doing between runs and while the game is closed, and the answer to its
    /// question.
    Session,
}

/// Saving `after` over `before` changes the address, the room, the name in it or its password.
fn moves_room(before: &RelayPrefs, after: &RelayPrefs, password: Option<&str>) -> bool {
    before.address != after.address
        || before.room != after.room
        || before.member_name != after.member_name
        || password.is_some()
}

/// Whether `a` and `b` are the same relay account (the `sub` claim of both, read; never a
/// decision about access, only whether a running publisher may keep sending meanwhile).
fn same_account(a: &ClientToken, b: &ClientToken) -> bool {
    match (a.claims(), b.claims()) {
        (Some(x), Some(y)) => !x.sub.is_empty() && x.sub == y.sub,
        _ => false,
    }
}

/// Saving `after` (and `password`, when one is given) over `before` changes where or what is
/// shared beyond adding to it: another relay, room or name in the room, a new room password,
/// a group or See my team turned off. Such a save stops the publisher before it waits.
fn moves_or_narrows(before: &RelayPrefs, after: &RelayPrefs, password: Option<&str>) -> bool {
    let origin = |p: &RelayPrefs| {
        RelayAddress::parse_setting(&p.address)
            .ok()
            .map(|r| r.origin().to_string())
    };
    let room = |p: &RelayPrefs| starorg_relay::normalize_label(&p.room);
    let member = |p: &RelayPrefs| {
        p.member_name
            .as_deref()
            .and_then(starorg_relay::normalize_label)
    };
    let (was, now) = (selection_of(before), selection_of(after));
    let narrowed = Group::ALL
        .into_iter()
        .any(|g| was.is_on(g) && !now.is_on(g));
    origin(before) != origin(after)
        || room(before) != room(after)
        || member(before) != member(after)
        || password.is_some_and(|p| !p.is_empty())
        || narrowed
        || (before.team && !after.team)
}

/// `frame` with the player's life state as `actor.life` (`state`, `age_s`), and never with one
/// that came with it. The allowlist sends the two with the pilot group. `team`: See my team is
/// on; without it sharing sends what it sent before there was one, so no life state.
fn with_life(frame: Arc<Value>, life: &LifeTracker, now: f64, team: bool) -> Arc<Value> {
    let name = life.life().name().filter(|_| team);
    if name.is_none() && frame.pointer("/actor/life").is_none() {
        return frame;
    }
    let mut f = (*frame).clone();
    if let Some(root) = f.as_object_mut() {
        let actor = root.entry("actor").or_insert_with(|| json!({}));
        if !actor.is_object() {
            *actor = json!({});
        }
        let actor = actor.as_object_mut().expect("just made one");
        match name {
            Some(n) => {
                let age = life.age_s(now).unwrap_or(0);
                actor.insert("life".into(), json!({ "state": n, "age_s": age }));
            }
            None => {
                actor.remove("life");
            }
        }
    }
    Arc::new(f)
}

/// How long [`RelayHost::wanted_lately`] keeps what it read.
const WANTED_FOR: Duration = Duration::from_secs(2);

/// Why Need help cannot call now; `None`: it can. `wanted`: sharing is switched on (read only
/// when nothing shares). `renewal`: the app renews the sign-in by itself now, or is about to.
fn help_off(run: Option<&Run>, renewal: bool, wanted: impl FnOnce() -> bool) -> Option<HelpOff> {
    let Some(r) = run.filter(|r| r.key.mode.sends()) else {
        return Some(if wanted() {
            HelpOff::Blocked
        } else {
            HelpOff::NotSharing
        });
    };
    if r.port.help_ready() {
        return None;
    }
    Some(match r.port.status() {
        Status::Connected { .. } => HelpOff::Unsupported,
        // The player is asked only once that has failed.
        Status::NeedsSignIn if !renewal => HelpOff::SignIn,
        Status::Replaced => HelpOff::Replaced,
        Status::Refused { .. } => HelpOff::Refused,
        _ => HelpOff::NotConnected,
    })
}

/// See my team in the status: no count, no name.
fn team_status(run: Option<&Run>, on: bool) -> RelayTeamStatus {
    let run = run.filter(|r| r.key.mode.receives());
    RelayTeamStatus {
        on,
        mode: match run.map(|r| r.key.mode) {
            Some(Mode::View) => RelayTeamMode::View,
            Some(Mode::PublishReceive) => RelayTeamMode::PubRecv,
            _ => RelayTeamMode::Off,
        },
        link: run.map(|r| r.port.team().link).unwrap_or_default(),
    }
}

fn names(groups: &[Group]) -> String {
    groups
        .iter()
        .map(|g| g.name())
        .collect::<Vec<_>>()
        .join(", ")
}

impl RelayHost {
    /// A host as this build ships it: available only with the `relay` feature
    /// ([`RELAY_AVAILABLE`]).
    pub fn new(deps: RelayDeps) -> Self {
        Self::with_availability(deps, RELAY_AVAILABLE)
    }

    /// A host with the relay available or not, whatever the build (tests: both kinds in any
    /// build). Unavailable: see the module's "Availability".
    pub fn with_availability(deps: RelayDeps, available: bool) -> Self {
        // Without the relay config.toml is not read for it at all.
        let plugin = available && deps.config.load().is_ok_and(|p| p.plugin);
        Self::made(
            deps,
            available,
            plugin,
            #[cfg(feature = "relay-plugin")]
            None,
        )
    }

    fn made(
        deps: RelayDeps,
        available: bool,
        plugin: bool,
        #[cfg(feature = "relay-plugin")] slot: Option<slot::Side>,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                #[cfg(feature = "relay-plugin")]
                slot,
                available,
                plugin: AtomicBool::new(plugin),
                deps,
                state: Mutex::new(State {
                    telemetry_on: false,
                    live: false,
                    lost_at: None,
                    frame: None,
                    signals: None,
                    session: None,
                    life: LifeTracker::default(),
                    called_at: None,
                    help_until: None,
                    team_moved: false,
                    run: None,
                    epoch: 0,
                    status: Status::Off,
                    frames_sent: 0,
                    signin_active: false,
                    cancel: Arc::new(AtomicBool::new(false)),
                    signin_error: None,
                    refresh_tried: false,
                    renewing: false,
                    renew_asked: false,
                    log: Vec::new(),
                    lines: LinkLines::default(),
                    inputs: 0,
                    ended: 0,
                    closed: false,
                    holds: 0,
                    asking: session::Session::new(),
                }),
                emit: Mutex::new(None),
                on_team: Mutex::new(None),
                on_teammate: Mutex::new(None),
                epoch: Instant::now(),
                on_change: Mutex::new(None),
                told: Mutex::new(Status::Off),
                reconciling: Mutex::new(()),
                telemetry_switch: Mutex::new(()),
                links: crate::deeplink::PendingLinks::default(),
                secrets: Mutex::new(SecretCache::default()),
                on_ask: Mutex::new(None),
                masked: AtomicBool::new(false),
                wanted: Mutex::new(None),
                #[cfg(test)]
                skew: Default::default(),
                #[cfg(test)]
                leave_driver: AtomicBool::new(false),
                #[cfg(test)]
                starts: Mutex::default(),
                #[cfg(test)]
                after_eval: Mutex::default(),
                #[cfg(test)]
                waiting: Default::default(),
                #[cfg(test)]
                renews: Default::default(),
                #[cfg(test)]
                no_watcher: AtomicBool::new(false),
            }),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        lock(&self.inner.state)
    }

    /// Sharing with a relay is part of this host ([`Self::with_availability`]).
    pub fn available(&self) -> bool {
        self.inner.available
    }

    /// The Telemetry relay plugin is on (`[relay] plugin`), in a build that has it. Off: no
    /// connection, no request, no renewal, the keyring and the signed-out marks stay closed,
    /// and only [`Self::set_plugin`] and an accepted join link change anything.
    pub fn on(&self) -> bool {
        self.available() && self.inner.plugin.load(Ordering::SeqCst)
    }

    fn need_on(&self) -> CmdResult<()> {
        if !self.available() {
            return Err(not_available());
        }
        if !self.on() {
            return Err(err(ErrorCode::Invalid, PLUGIN_OFF));
        }
        Ok(())
    }

    /// The plugin's switch in the Plugins list. On shows the relay's parts and starts nothing;
    /// off stops sharing and a sign-in at once and keeps the address, the room, the password,
    /// the sign-in and the groups.
    pub fn set_plugin(&self, on: bool) -> CmdResult<()> {
        if !self.available() {
            return Err(not_available());
        }
        if self.on() == on {
            return Ok(());
        }
        let write = || {
            let p = self.deps().config.load().unwrap_or_default();
            let next = RelayPrefs {
                plugin: on,
                // Off before the update stays a question until it is answered.
                was_on: p.was_on,
                ..p.switched(false)
            };
            let saved = self
                .deps()
                .config
                .save(&next)
                .map_err(|e| err(ErrorCode::Internal, format!("config.toml not saved: {e}")));
            // Off holds in this run even when it could not be saved.
            if saved.is_ok() || !on {
                let mut c = lock(&self.inner.secrets);
                *c = SecretCache {
                    token_writes: c.token_writes,
                    ..SecretCache::default()
                };
                self.inner.plugin.store(on, Ordering::SeqCst);
            }
            saved
        };
        if on {
            self.change(write)?;
        } else {
            self.state().cancel.store(true, Ordering::Relaxed);
            self.change_stopping("the plugin was turned off", write)?;
        }
        Ok(())
    }

    fn deps(&self) -> &RelayDeps {
        &self.inner.deps
    }

    /// Said before a change that may start, stop or replace the connection. `by_user`: a click.
    /// Only the sandboxed plugin needs to know ([`slot`]).
    #[cfg(not(feature = "relay-plugin"))]
    fn about_to(&self, _why: Why, _by_user: bool) {}

    /// What `crate::telemetry` hands over (set with `TelemetryHost::set_relay_tap`).
    pub fn tap(&self) -> RelayTap {
        let me = self.clone();
        Arc::new(move |stream: u64, f: RelayFeed| me.feed_at(Some(stream), f))
    }

    /// Where [`RelayEvent`]s go (the app's window).
    pub fn set_emitter(&self, emit: RelayEmit) {
        *lock(&self.inner.emit) = Some(emit);
    }

    /// Told that the team ([`Self::team`]) changed or is gone. It gets nothing about it: the
    /// window asks.
    pub fn set_team_emitter(&self, f: Arc<dyn Fn() + Send + Sync>) {
        *lock(&self.inner.on_team) = Some(f);
    }

    /// Told what happened to some teammate (`team_down`, `team_dead`, `team_help`), seen live
    /// and never about the own member: the alerts of this PC.
    pub fn set_on_teammate(&self, f: OnTeammate) {
        *lock(&self.inner.on_teammate) = Some(f);
    }

    fn tell_team(&self) {
        let f = lock(&self.inner.on_team).clone();
        if let Some(f) = f {
            f();
        }
    }

    /// Who is told when something [`Self::facts`] shows may have changed (the Plugins list).
    /// Called under the relay's own locks: it must only queue, never wait or call back in.
    pub fn set_on_change(&self, f: Arc<dyn Fn() + Send + Sync>) {
        if self.available() {
            *lock(&self.inner.on_change) = Some(f);
        }
    }

    fn changed(&self) {
        let f = lock(&self.inner.on_change).clone();
        if let Some(f) = f {
            f();
        }
    }

    /// The relay's state for its row in the Plugins list: settings, connection and what is
    /// missing, never a secret, a name or the relay's own words. Cheap: it never waits for a
    /// keyring prompt ([`FACTS_WAIT`] at most) and the keyring is not opened for it: what only
    /// the keyring knows is not named as missing until a screen or a share has read it. With the
    /// plugin off, or without the relay, nothing is read at all.
    pub fn facts(&self) -> RelayFacts {
        if !self.on() {
            return RelayFacts::default();
        }
        let prefs = self.load_prefs();
        let (telemetry_on, live, publisher, mode) = {
            let s = self.state();
            (
                s.telemetry_on,
                s.live_ok(),
                s.status.clone(),
                s.run.as_ref().map(|r| r.key.mode),
            )
        };
        // A screen may read the status at this very moment. Giving up at once would leave the row
        // on a guess, and nothing asks again; a keyring read that takes longer tells the row when
        // it is done.
        let end = std::time::Instant::now() + FACTS_WAIT;
        let held = loop {
            match self.inner.secrets.try_lock() {
                Ok(c) => break Some(c),
                Err(std::sync::TryLockError::Poisoned(p)) => break Some(p.into_inner()),
                Err(std::sync::TryLockError::WouldBlock) if std::time::Instant::now() < end => {
                    std::thread::sleep(Duration::from_millis(1));
                }
                Err(std::sync::TryLockError::WouldBlock) => break None,
            }
        }
        .filter(|c| c.token.is_some() && c.door.is_some());
        let eval = match held {
            Some(mut c) => Self::evaluate(
                telemetry_on,
                live,
                &prefs,
                true,
                Some(&mut |slot| self.read_slot_locked(&mut c, slot)),
            ),
            None => Self::evaluate(telemetry_on, live, &prefs, false, None),
        };
        RelayFacts {
            plugin: true,
            host: RelayAddress::parse_setting(&prefs.address)
                .ok()
                .map(|r| r.host().to_string()),
            sends: names(&selection_of(&prefs).sending()),
            settings: RelaySettings::of(&prefs),
            blocked_by: eval.blocks,
            live,
            publisher,
            mode,
        }
    }

    fn emit(&self, publisher: Status, frames_sent: u64) {
        if std::mem::replace(&mut *lock(&self.inner.told), publisher.clone()) != publisher {
            self.changed();
        }
        let e = lock(&self.inner.emit).clone();
        if let Some(e) = e {
            e(RelayEvent {
                publisher,
                frames_sent,
            });
        }
        let moved = std::mem::take(&mut self.state().team_moved);
        if moved {
            self.tell_team();
        }
    }

    /// Lines for the Activity log, taken by the backend.
    pub fn take_log(&self) -> Vec<(LogLevel, String)> {
        std::mem::take(&mut self.state().log)
    }

    /// A line for the Activity log from the link handler ([`crate::deeplink`]).
    pub fn log_line(&self, level: LogLevel, msg: String) {
        self.state().note(level, msg);
    }

    /// The join link waiting for the user's confirmation ([`crate::deeplink`]).
    pub fn links(&self) -> &crate::deeplink::PendingLinks {
        &self.inner.links
    }

    /// Remember the Live telemetry switch without acting on it. Counted as an input only when
    /// it changed (a reconcile in flight reads again only for a real change).
    pub fn note_telemetry_on(&self, on: bool) {
        let mut s = self.state();
        if s.telemetry_on != on {
            s.telemetry_on = on;
            s.inputs += 1;
        }
    }

    /// The Live telemetry switch changed (or the app started): start or stop.
    ///
    /// Off stops at once, under the state lock: not after a reconcile in flight, which may wait
    /// in a keyring unlock prompt for as long as the user leaves it open.
    pub fn set_telemetry_on(&self, on: bool) {
        self.sync_telemetry_on(|| on);
    }

    /// [`Self::set_telemetry_on`] with the switch as `read` finds it saved now. Each caller
    /// reads it after its own save, and one at a time with what it changes here: of two
    /// configures racing (one on, one off), the last to get here reads the last save, so the
    /// host never stays on with the switch saved off.
    pub fn sync_telemetry_on(&self, read: impl FnOnce() -> bool) {
        let stopped = {
            let _one = lock(&self.inner.telemetry_switch);
            let on = read();
            let mut s = self.state();
            if s.telemetry_on != on {
                s.telemetry_on = on;
                s.inputs += 1;
            }
            !on && self.stop_locked(&mut s, RelayBlock::TelemetryOff.describe())
        };
        if stopped {
            self.emit(Status::Off, 0);
        }
        self.reconcile();
    }

    /// At start, before anything else: sharing left on in 1.x is switched off, once, with one
    /// Activity line, and the window asks whether to start it again (`RelayStatus::was_on`).
    /// The sign-in, the password and the choices stay. It never started here meanwhile:
    /// [`Self::load_prefs`] reads such a switch as off. Reads `config.toml` only.
    pub fn settle_update(&self) {
        if !self.available() {
            return;
        }
        let one = lock(&self.inner.reconciling);
        let Ok(p) = self.deps().config.load() else {
            return;
        };
        if !p.enabled || p.sharing() {
            return;
        }
        let host = RelayAddress::parse_setting(&p.address).map(|r| r.host().to_string());
        let off = RelayPrefs {
            was_on: true,
            ..p.switched(false)
        };
        if self.deps().config.save(&off).is_ok() {
            self.state().note(
                LogLevel::Info,
                format!(
                    "Telemetry relay: sharing with {} was on before the update; it is off until \
                     you turn the Telemetry relay on in Settings > Add-ons and start it again",
                    host.as_deref().unwrap_or("a relay")
                ),
            );
        }
        drop(one);
        self.changed();
    }

    /// At start: a switch left on in `config.toml` with nothing behind it goes off. Sharing is
    /// set up here only with a password or invite for the saved relay and room, or a sign-in to
    /// that relay, on this PC: with neither (a copied or hand-written file, a secret store that
    /// is gone) nobody can tell that the user started sharing, and filling them in later must
    /// not start it. Opens the keyring only when the switch is on; an unreadable keyring says
    /// nothing, so the switch stays. Not on the start-up path (it may wait in an unlock prompt).
    pub fn settle_left_on(&self) {
        if !self.on() || !self.load_prefs().enabled {
            return;
        }
        {
            // Before the locks of a change: a prompt must not hold up a Stop.
            let _ = (
                self.read_slot(Slot::RelayDoor),
                self.read_slot(Slot::RelayToken),
            );
        }
        self.change(|| {
            let prefs = self.load_prefs();
            if !prefs.enabled {
                return;
            }
            let backed = {
                let mut c = lock(&self.inner.secrets);
                if c.door.is_none() || c.token.is_none() {
                    return;
                }
                let mut read = |slot| self.read_slot_locked(&mut c, slot);
                RelayAddress::parse_setting(&prefs.address).is_ok_and(|r| {
                    Self::token_in(&mut read, &r).is_some()
                        || starorg_relay::normalize_label(&prefs.room)
                            .is_some_and(|room| Self::door_in(&mut read, &r, &room).is_some())
                })
            };
            let off = prefs.switched(false);
            if !backed && self.deps().config.save(&off).is_ok() {
                self.state().note(
                    LogLevel::Info,
                    "Telemetry relay: sharing was switched on in the settings with no password, \
                     invite or sign-in kept on this PC; switched off until you start it"
                        .into(),
                );
            }
        });
    }

    /// Whether a publisher runs now (tests and the status).
    pub fn is_running(&self) -> bool {
        self.state().run.is_some()
    }

    /// Tests: input of a stream without a session number (never dropped as ended).
    #[cfg(test)]
    pub fn feed(&self, f: RelayFeed) {
        self.feed_at(None, f);
    }

    /// Input from a live game stream: stream session `stream` (`None`: tests). Only
    /// `crate::telemetry` calls this, for the game's own stream: never the mock generator or
    /// a replay.
    ///
    /// Whether the stream has ended is decided under the state lock, together with what the
    /// input changes: an input of a session up to [`State::ended`] is dropped, so a stream
    /// thread that passed its own session check just before [`RelayFeed::Ended`] can never
    /// mark the stream live again, restart sharing or leave its values for the next stream.
    fn feed_at(&self, stream: Option<u64>, f: RelayFeed) {
        // Without the relay nothing is kept, and no start thread runs.
        if !self.available() {
            return;
        }
        let stale = |s: &State| stream.is_some_and(|n| n <= s.ended);
        match f {
            RelayFeed::Frame(frame) => {
                let mut s = self.state();
                if stale(&s) {
                    return;
                }
                let now = self.inner.epoch.elapsed().as_secs_f64();
                s.life.frame(&frame, now);
                if let Some(r) = &s.run {
                    let team = r.key.mode.receives();
                    let f = with_life(frame.clone(), &s.life, now, team);
                    r.port.set_frame((*f).clone());
                }
                s.frame = Some(frame);
            }
            RelayFeed::GameLog(signals, session) => {
                let mut s = self.state();
                if stale(&s) {
                    return;
                }
                let (new_sig, new_ses) = (
                    s.signals.as_ref() != Some(&signals),
                    s.session.as_ref() != Some(&session),
                );
                if let Some(r) = &s.run {
                    if new_sig {
                        r.port.set_signals(signals.clone());
                    }
                    if new_ses {
                        r.port.set_session(session.clone());
                    }
                }
                s.signals = Some(signals);
                s.session = Some(session);
            }
            RelayFeed::Spawned => {
                let mut s = self.state();
                if !stale(&s) {
                    s.life.spawned();
                }
            }
            RelayFeed::Link(true) => {
                let (start, back) = {
                    let mut s = self.state();
                    if stale(&s) {
                        return;
                    }
                    let was = s.live;
                    s.live = true;
                    s.lost_at = None;
                    if !was {
                        s.inputs += 1;
                    }
                    let back = !was && self.game_back(&mut s);
                    (!was && s.run.is_none() && !s.closed, back && !s.closed)
                };
                // Off the stream's own thread: a start reads config.toml and the keyring.
                if start || back {
                    let me = self.clone();
                    let started = std::thread::Builder::new()
                        .name("starorg-relay-start".into())
                        .spawn(move || {
                            // Left by the clock: ask (or reconnect by itself) before anything.
                            if back {
                                me.after_game_back();
                            }
                            me.reconcile();
                        });
                    #[cfg(test)]
                    if let Ok(t) = started {
                        lock(&self.inner.starts).push(t);
                    }
                    #[cfg(not(test))]
                    drop(started);
                }
            }
            RelayFeed::Link(false) => {
                let mut s = self.state();
                if stale(&s) {
                    return;
                }
                if s.live {
                    s.live = false;
                    s.lost_at = Some(Instant::now());
                    s.inputs += 1;
                    self.game_gone(&mut s);
                }
            }
            RelayFeed::Ended => {
                let stopped = {
                    let mut s = self.state();
                    if let Some(n) = stream {
                        s.ended = s.ended.max(n);
                    }
                    s.live = false;
                    s.lost_at = None;
                    s.frame = None;
                    s.signals = None;
                    s.session = None;
                    s.life.reset();
                    self.game_gone(&mut s);
                    // Under the same lock as the stop: a reconcile in flight sees it.
                    s.inputs += 1;
                    self.stop_locked(&mut s, RelayBlock::NotLive.describe())
                };
                if stopped {
                    self.emit(Status::Off, 0);
                }
                self.changed();
            }
        }
    }

    /// Drop the publisher (the socket closes). Returns whether one ran.
    fn stop_locked(&self, s: &mut State, why: &str) -> bool {
        let Some(run) = s.run.take() else {
            return false;
        };
        if let Some(l) = s.lines.flush(Instant::now(), true) {
            s.note(LogLevel::Warn, l);
        }
        let host = run.relay.host();
        if run.key.mode.sends() {
            s.note(
                LogLevel::Info,
                format!("Telemetry relay: stopped sharing with {host} ({why})"),
            );
        }
        if run.key.mode.receives() {
            s.note(
                LogLevel::Info,
                format!("Telemetry relay: stopped seeing the team of {host} ({why})"),
            );
            s.team_moved = true;
        }
        s.help_until = None;
        s.status = Status::Off;
        s.frames_sent = 0;
        true
    }

    /// Tests: wait for the start threads of [`RelayFeed::Link`] so far.
    #[cfg(test)]
    pub(crate) fn join_starts(&self) {
        let starts = std::mem::take(&mut *lock(&self.inner.starts));
        for t in starts {
            t.join().expect("the start thread");
        }
    }

    /// Tests: drop the publisher, every condition left as it is.
    #[cfg(test)]
    fn drop_publisher(&self) {
        let mut s = self.state();
        self.stop_locked(&mut s, "dropped by the test");
    }

    /// App exit: close the connection, for good. A reconcile in flight, a settings change, a
    /// sign-in or a live stream that comes after never starts sharing again.
    pub fn shutdown(&self) {
        let moved = {
            let mut s = self.state();
            s.closed = true;
            s.inputs += 1;
            self.stop_locked(&mut s, CLOSING);
            std::mem::take(&mut s.team_moved)
        };
        if moved {
            self.tell_team();
        }
    }

    // -- secrets ------------------------------------------------------------------------

    /// A relay keyring entry: from [`SecretCache`], read from the store only the first time
    /// (a failed read is not kept, so the next look tries again).
    fn read_slot(&self, slot: Slot) -> Option<Secret> {
        // Read under the cache's lock: two callers never open the keyring at once.
        let mut c = lock(&self.inner.secrets);
        self.read_slot_locked(&mut c, slot)
    }

    /// [`Self::read_slot`] with the cache's lock held. A token for a relay signed out of
    /// ([`SignedOutStore`]) is not there: a keyring that did not answer Sign out's delete and
    /// holds it again is never a sign-in. Its removal is tried again at each read of the store
    /// (the first look, a Retry, a restart; never at each status poll: a removal that fails
    /// keeps the token in the cache, filtered), and only when the marks were read: marks that
    /// cannot be read now ignore the token and leave it where it is.
    fn read_slot_locked(&self, c: &mut SecretCache, slot: Slot) -> Option<Secret> {
        // Without the relay the keyring is never opened for it (no unlock prompt).
        if !self.on() {
            return None;
        }
        if let Some(v) = c.slot(slot).clone() {
            return v.filter(|raw| slot != Slot::RelayToken || !self.signed_out_of(c, raw));
        }
        let got = self.deps().tokens.get(slot).ok()?;
        if slot == Slot::RelayToken {
            c.token_in_file = matches!(got, Some((_, TokenStoreKind::File)));
        }
        let v = got.map(|(raw, _)| Secret::new(raw));
        if slot == Slot::RelayToken
            && let Some(raw) = &v
            && self.signed_out_of(c, raw)
        {
            // Signed out: removal again, only on marks read (a read error is no sign-out);
            // whatever it answers, it stays signed out.
            if c.signed_out.is_some() && self.deps().tokens.delete(slot).is_ok() {
                *c.slot(slot) = Some(None);
            } else {
                *c.slot(slot) = Some(v);
            }
            return None;
        }
        *c.slot(slot) = Some(v.clone());
        // Known now: the row could not say it before.
        self.changed();
        v
    }

    /// The signed-out marks; when they cannot be read, every relay counts as signed out (a
    /// new sign-in writes them again). Whether they were read: `c.signed_out` is set.
    fn signed_out_marks(&self, c: &mut SecretCache) -> Vec<String> {
        // Without the relay the marks file is never opened: every relay counts as signed out.
        if !self.on() {
            return vec![ANY_RELAY.to_string()];
        }
        if let Some(v) = &c.signed_out {
            return v.clone();
        }
        match self.deps().signed_out.load() {
            Ok(v) => {
                c.signed_out = Some(v.clone());
                v
            }
            Err(_) => vec![ANY_RELAY.to_string()],
        }
    }

    /// Whether `raw`, a kept token record, is for a relay signed out of.
    fn signed_out_of(&self, c: &mut SecretCache, raw: &Secret) -> bool {
        let origin = Self::parse_kept(raw).map(|k| k.origin);
        marked_out(&self.signed_out_marks(c), origin.as_deref())
    }

    /// Sign out's write: the relays signed out of are marked first (the token kept now, as
    /// last read, and the relay in Settings; every relay, every let-in gone, whenever the
    /// token's relay is not positively known: never read, read as nothing, not a record, or
    /// read from or written to the app folder's file rather than the keyring), then
    /// the token is removed from every place it may be. Marked in memory even when the marks
    /// cannot be saved. Never names a secret.
    fn forget_token(&self, prefs: &RelayPrefs) -> Result<Forgot, String> {
        if !self.on() {
            return Err(NOT_AVAILABLE.into());
        }
        let mut c = lock(&self.inner.secrets);
        c.token_writes += 1;
        let mut marks = self.signed_out_marks(&mut c);
        // The relay of the token kept now, when it was read from the keyring and named one.
        let origin = match &c.token {
            Some(Some(raw)) if !c.token_in_file => Self::parse_kept(raw).map(|k| k.origin),
            _ => None,
        };
        match &origin {
            Some(o) => mark_out(&mut marks, o),
            // Which relay a kept token is for is not positively known: never read, read as
            // nothing, not a record, or read from (or written to) the app folder's file. A
            // keyring that did not answer reads as the file's answer, and a delete there counts
            // as done when the keyring counts as absent, while the keyring (another session's,
            // or this one's once it answers) may still hold a token for another relay. It may be
            // for any relay, one let in since an earlier mark for every relay included: every
            // relay, every let-in gone.
            None => mark_out(&mut marks, ANY_RELAY),
        }
        if let Ok(r) = RelayAddress::parse_setting(&prefs.address) {
            mark_out(&mut marks, r.origin());
        }
        let saved = self.deps().signed_out.save_sign_out(&marks);
        let deleted = self.deps().tokens.delete(Slot::RelayToken);
        c.signed_out = Some(marks);
        c.token = deleted.is_ok().then_some(None);
        c.token_in_file = false;
        Ok(match (deleted, saved) {
            (Ok(()), Ok(())) => Forgot::Gone,
            (Ok(()), Err(_)) => Forgot::GoneUnmarked,
            (Err(e), Ok(())) => Forgot::Kept(e.kept_in),
            (Err(e), Err(_)) => Forgot::KeptUnmarked(e.kept_in),
        })
    }

    /// A new sign-in or pasted token for `relay` was kept: `relay` is no longer signed out
    /// of. With the cache's lock held, right after the write. When the marks cannot be saved
    /// they stay as they are (the new token is ignored until a sign-in that can save them).
    /// Every other relay stays as it was: a mark for all of them ([`ANY_RELAY`], also what
    /// marks that cannot be read count as) stays, with `relay` let out of it.
    fn unmark_locked(&self, c: &mut SecretCache, relay: &RelayAddress) -> Result<(), String> {
        if !self.on() {
            return Err(NOT_AVAILABLE.into());
        }
        let marks = self.signed_out_marks(c);
        let mut left = marks.clone();
        mark_in(&mut left, relay.origin());
        if left == marks && c.signed_out.is_some() {
            return Ok(());
        }
        self.deps().signed_out.save(&left)?;
        c.signed_out = Some(left);
        Ok(())
    }

    fn write_slot(&self, slot: Slot, text: &str) -> Result<(), String> {
        let mut c = lock(&self.inner.secrets);
        self.write_slot_locked(&mut c, slot, text)
    }

    fn write_slot_locked(&self, c: &mut SecretCache, slot: Slot, text: &str) -> Result<(), String> {
        if !self.on() {
            return Err(NOT_AVAILABLE.into());
        }
        if slot == Slot::RelayToken {
            c.token_writes += 1;
        }
        let r = self.deps().tokens.set(slot, text);
        if slot == Slot::RelayToken {
            // Written to the file: the keyring did not take it, and may hold another token.
            c.token_in_file = matches!(r, Ok(TokenStoreKind::File));
        }
        *c.slot(slot) = r.is_ok().then(|| Some(Secret::new(text)));
        r.map(drop)
    }

    fn delete_slot(&self, slot: Slot) -> Result<(), String> {
        // A sign-in kept by a build with the relay stays as it is.
        if !self.on() {
            return Err(NOT_AVAILABLE.into());
        }
        let mut c = lock(&self.inner.secrets);
        if slot == Slot::RelayToken {
            c.token_writes += 1;
        }
        let r = self.deps().tokens.delete(slot);
        *c.slot(slot) = r.is_ok().then_some(None);
        if slot == Slot::RelayToken {
            c.token_in_file = false;
        }
        r.map_err(|e| e.why)
    }

    fn parse_kept(raw: &Secret) -> Option<KeptToken> {
        let rec: TokenRecord = serde_json::from_str(raw.expose_secret()).ok()?;
        let relay = RelayAddress::parse_setting(&rec.origin).ok()?;
        let token = ClientToken::parse(&rec.token).ok()?.for_relay(&relay);
        Some(KeptToken {
            token,
            origin: relay.origin().to_string(),
        })
    }

    /// The token kept now, read with `read`.
    fn kept_in(read: &mut Read<'_>) -> Option<KeptToken> {
        Self::parse_kept(&read(Slot::RelayToken)?)
    }

    /// The token kept for `relay`, read with `read`.
    fn token_in(read: &mut Read<'_>, relay: &RelayAddress) -> Option<ClientToken> {
        Self::kept_in(read)
            .filter(|k| k.token.is_for(relay))
            .map(|k| k.token)
    }

    fn token_for(&self, relay: &RelayAddress) -> Option<ClientToken> {
        Self::token_in(&mut |slot| self.read_slot(slot), relay)
    }

    fn store_token(&self, token: &ClientToken, relay: &RelayAddress) -> CmdResult<()> {
        self.store_token_if(token, relay, true, |_, _| true)
            .map(drop)
    }

    /// Keep `token` for `relay` only when `keep(cache, kept)` holds, checked under the
    /// cache's lock with the token kept now: nothing can write or delete the token between
    /// the check and the write. `Ok(false)`: not kept. A `fresh` token (a new sign-in or a
    /// pasted one, never a renewal) takes `relay` out of the signed-out marks once written.
    fn store_token_if(
        &self,
        token: &ClientToken,
        relay: &RelayAddress,
        fresh: bool,
        keep: impl FnOnce(&SecretCache, Option<KeptToken>) -> bool,
    ) -> CmdResult<bool> {
        let rec = TokenRecord {
            origin: relay.origin().to_string(),
            token: token.expose_secret().to_string(),
        };
        let text = serde_json::to_string(&rec)
            .map_err(|_| err(ErrorCode::Internal, "the sign-in could not be kept"))?;
        let mut c = lock(&self.inner.secrets);
        let kept = self
            .read_slot_locked(&mut c, Slot::RelayToken)
            .and_then(|raw| Self::parse_kept(&raw));
        if !keep(&c, kept) {
            return Ok(false);
        }
        self.write_slot_locked(&mut c, Slot::RelayToken, &text)
            .map_err(|_| {
                err(
                    ErrorCode::Internal,
                    "the sign-in could not be kept in the keyring or the app folder",
                )
            })?;
        if fresh {
            self.unmark_locked(&mut c, relay).map_err(|_| {
                err(
                    ErrorCode::Internal,
                    "the sign-in could not be kept: the app folder could not be written",
                )
            })?;
        }
        Ok(true)
    }

    /// The door kept for `relay` and `room`, read with `read`.
    fn door_in(read: &mut Read<'_>, relay: &RelayAddress, room: &str) -> Option<Door> {
        let raw = read(Slot::RelayDoor)?;
        let rec: DoorRecord = serde_json::from_str(raw.expose_secret()).ok()?;
        if rec.origin != relay.origin() || rec.room != room {
            return None;
        }
        match rec.kind.as_str() {
            "password" if !rec.value.is_empty() => Some(Door::Password(Secret::new(rec.value))),
            "invite" => InviteCode::parse(&rec.value).map(Door::Invite),
            _ => None,
        }
    }

    fn store_door(&self, relay: &RelayAddress, room: &str, door: &Door) -> CmdResult<()> {
        let (kind, value) = match door {
            Door::Password(p) => ("password", p.expose_secret()),
            Door::Invite(i) => ("invite", i.expose_secret()),
        };
        let rec = DoorRecord {
            origin: relay.origin().to_string(),
            room: room.to_string(),
            kind: kind.into(),
            value: value.to_string(),
        };
        let text = serde_json::to_string(&rec)
            .map_err(|_| err(ErrorCode::Internal, "the room password could not be kept"))?;
        self.write_slot(Slot::RelayDoor, &text).map_err(|_| {
            err(
                ErrorCode::Internal,
                "the room password could not be kept in the keyring or the app folder",
            )
        })
    }

    /// The settings as they count: a switch without this version's consent (left on in 1.x)
    /// reads as off everywhere, from the first look on.
    /// Sharing is switched on, read from `config.toml` at most every [`WANTED_FOR`]: for the
    /// words on the Need help key only. A press reads the file itself.
    fn wanted_lately(&self) -> bool {
        let mut w = self.inner.wanted.lock().unwrap_or_else(|p| p.into_inner());
        let now = Instant::now();
        if let Some((at, on)) = *w
            && now.saturating_duration_since(at) < WANTED_FOR
        {
            return on;
        }
        let on = self.load_prefs().enabled;
        *w = Some((now, on));
        on
    }

    fn load_prefs(&self) -> RelayPrefs {
        // A config.toml that cannot be read counts as everything off.
        let p = self.deps().config.load().unwrap_or_default();
        let masked = self.inner.masked.load(Ordering::SeqCst);
        RelayPrefs {
            enabled: self.on() && p.sharing() && !masked,
            team: p.team && !masked,
            plugin: self.on(),
            ..p
        }
    }

    // -- the decision ---------------------------------------------------------------------

    /// What is missing for sharing, and the plan when nothing is: to share, to share and see
    /// the team, or with See my team on and only the start of sharing or a data group missing,
    /// to see the team alone ([`Mode::View`]). The keyring is read (with
    /// `read`) only when everything else is there, or when `secrets` asks for it (the status).
    /// No `read`: the secrets cannot be looked at now (the status while another caller reads
    /// the keyring); neither their absence nor a plan is reported.
    fn evaluate(
        telemetry_on: bool,
        live: bool,
        prefs: &RelayPrefs,
        secrets: bool,
        read: Option<&mut Read<'_>>,
    ) -> Eval {
        let mut blocks = Vec::new();
        if !telemetry_on {
            blocks.push(RelayBlock::TelemetryOff);
        }
        if !live {
            blocks.push(RelayBlock::NotLive);
        }
        if !prefs.enabled {
            blocks.push(RelayBlock::RelayOff);
        }
        let relay = RelayAddress::parse_setting(&prefs.address).ok();
        if relay.is_none() {
            blocks.push(RelayBlock::NoAddress);
        }
        let room = starorg_relay::normalize_label(&prefs.room);
        if room.is_none() {
            blocks.push(RelayBlock::NoRoom);
        }
        let selection = selection_of(prefs);
        if !selection.sends_anything() {
            blocks.push(RelayBlock::NoGroups);
        }
        let mode = match (blocks.is_empty(), prefs.team) {
            (true, false) => Some(Mode::Publish),
            (true, true) => Some(Mode::PublishReceive),
            (false, true) if blocks.iter().all(|b| b.only_sharing()) => Some(Mode::View),
            _ => None,
        };
        if !(mode.is_some() || secrets) {
            return Eval { blocks, plan: None };
        }
        let Some(read) = read else {
            return Eval { blocks, plan: None };
        };
        let (door, token) = match (&relay, &room) {
            (Some(r), Some(room)) => (Self::door_in(read, r, room), Self::token_in(read, r)),
            (Some(r), None) => (None, Self::token_in(read, r)),
            _ => (None, None),
        };
        if room.is_some() && relay.is_some() && door.is_none() {
            blocks.push(RelayBlock::NoDoor);
        }
        if relay.is_some() && token.is_none() {
            blocks.push(RelayBlock::SignedOut);
        }
        let plan = match (mode, relay, room, door, token) {
            (Some(mode), Some(relay), Some(room), Some(door), Some(token)) => Some(Plan {
                relay,
                room,
                door,
                member: prefs
                    .member_name
                    .as_deref()
                    .filter(|_| mode.sends())
                    .and_then(starorg_relay::normalize_label),
                token,
                selection,
                mode,
                room_id: prefs
                    .room_id
                    .as_deref()
                    .and_then(starorg_relay::RoomId::parse),
            }),
            _ => None,
        };
        Eval { blocks, plan }
    }

    /// Start, adjust or stop the publisher to match the settings, secrets and stream.
    ///
    /// The settings and the keyring are read without the state lock, so what was read is
    /// acted on only when nothing it depends on changed meanwhile ([`State::inputs`]);
    /// otherwise everything is read again. Without that, a reconcile that saw the stream live
    /// could start a publisher just after [`RelayFeed::Ended`] stopped one.
    pub fn reconcile(&self) {
        // Asked for after a change: a reconcile in flight reads again.
        self.state().inputs += 1;
        let one = lock(&self.inner.reconciling);
        self.reconcile_locked(&one);
    }

    /// A change of `config.toml` or the relay keyring entries (`write`) and the reconcile
    /// after it, as one step against every other reconcile: none can read the settings or the
    /// keyring before the write and act after it (start a publisher on a token just deleted,
    /// with sharing just turned off), and two read-change-saves of the settings never undo
    /// each other. Always reconciles, whatever `write` returns (a write that failed half way
    /// may have changed the keyring). Lock order: reconciling, then secrets, then state.
    fn change<T>(&self, write: impl FnOnce() -> T) -> T {
        #[cfg(test)]
        self.inner.waiting.fetch_add(1, Ordering::SeqCst);
        let one = lock(&self.inner.reconciling);
        #[cfg(test)]
        self.inner.waiting.fetch_sub(1, Ordering::SeqCst);
        let out = write();
        self.reconcile_locked(&one);
        out
    }

    /// [`Self::change`] for a write that stops sharing (`why`): the publisher is dropped at
    /// once, before the wait for a reconcile in flight (which may be stuck in a keyring unlock
    /// prompt), and nothing starts from then until the write and its reconcile are done.
    fn change_stopping<T>(&self, why: &str, write: impl FnOnce() -> T) -> T {
        /// Ends the hold, also when the write panics.
        struct Hold<'a>(&'a RelayHost);
        impl Drop for Hold<'_> {
            fn drop(&mut self) {
                self.0.state().holds -= 1;
            }
        }
        let stopped = {
            let mut s = self.state();
            s.holds += 1;
            s.inputs += 1;
            self.stop_locked(&mut s, why)
        };
        let hold = Hold(self);
        if stopped {
            self.emit(Status::Off, 0);
        }
        self.change(|| {
            let out = write();
            // Under the reconciling lock: its own reconcile, next, is the first to act.
            drop(hold);
            out
        })
    }

    /// [`Self::change`] for a write that keeps `token`: unless a publisher runs as the same
    /// account, the write holds every start until it is done ([`Self::change_stopping`]). A
    /// publisher running as another account (or one that cannot be told) is stopped before the
    /// wait, so it never keeps sending as the old account while the write sits in a keyring
    /// prompt; with none running, a reconcile in flight (in its own keyring prompt, say) starts
    /// none as the old account before the new token is written.
    fn change_for<T>(&self, token: &ClientToken, write: impl FnOnce() -> T) -> T {
        let other = self
            .state()
            .run
            .as_ref()
            .is_none_or(|r| !same_account(&r.token, token));
        if other {
            self.change_stopping(ACCOUNT_CHANGED, write)
        } else {
            self.change(write)
        }
    }

    /// [`Self::reconcile`] with the reconciling lock held (`_one`).
    fn reconcile_locked(&self, _one: &MutexGuard<'_, ()>) {
        let mut tries = 0;
        let event = loop {
            tries += 1;
            let (inputs, telemetry_on, live) = {
                let mut s = self.state();
                // Without the relay: nothing is read (config.toml, keyring) and nothing starts.
                if !self.on() {
                    break self
                        .stop_locked(&mut s, NOT_AVAILABLE)
                        .then_some((Status::Off, 0));
                }
                if s.closed {
                    break self
                        .stop_locked(&mut s, CLOSING)
                        .then_some((Status::Off, 0));
                }
                (s.inputs, s.telemetry_on, s.live_ok())
            };
            let prefs = self.load_prefs();
            let eval = Self::evaluate(
                telemetry_on,
                live,
                &prefs,
                false,
                Some(&mut |slot| self.read_slot(slot)),
            );
            #[cfg(test)]
            {
                let hook = lock(&self.inner.after_eval).clone();
                if let Some(f) = hook {
                    f();
                }
            }
            let mut s = self.state();
            if s.closed {
                break self
                    .stop_locked(&mut s, CLOSING)
                    .then_some((Status::Off, 0));
            }
            // Changed meanwhile, or the link's grace time ran out since it was read.
            let old = s.inputs != inputs || (live && !s.live_ok());
            if old && tries < RECONCILE_TRIES {
                continue;
            }
            if !old {
                self.session_reconciled(&mut s, &prefs);
            }
            if old {
                s.note(
                    LogLevel::Warn,
                    "Telemetry relay: the settings kept changing; sharing stopped until the next change"
                        .into(),
                );
                break self
                    .stop_locked(&mut s, "the settings kept changing")
                    .then_some((Status::Off, 0));
            }
            break match eval.plan {
                None => {
                    // With See my team on, sharing being off is not what is in the way.
                    let why = eval
                        .blocks
                        .iter()
                        .find(|b| !(prefs.team && b.only_sharing()))
                        .or(eval.blocks.first())
                        .map_or("stopped", |b| b.describe());
                    self.stop_locked(&mut s, why).then_some((Status::Off, 0))
                }
                // A command that stops sharing waits for its write: never start meanwhile.
                Some(_) if s.holds > 0 => self
                    .stop_locked(&mut s, "a change is being saved")
                    .then_some((Status::Off, 0)),
                Some(p) => self.apply_locked(&mut s, p),
            };
        };
        if let Some((st, n)) = event {
            self.emit(st, n);
        }
        // After every change of the settings, the sign-in or the stream.
        self.changed();
    }

    fn apply_locked(&self, s: &mut State, p: Plan) -> Option<(Status, u64)> {
        if s.closed || !self.on() {
            return None;
        }
        let key = RunKey {
            origin: p.relay.origin().to_string(),
            room: p.room.clone(),
            door: p.door.clone(),
            member: p.member.clone(),
            mode: p.mode,
            room_id: p.room_id.clone(),
        };
        if let Some(run) = s.run.as_mut()
            && run.key == key
        {
            run.port.set_selection(p.selection);
            if run.token != p.token {
                run.port.set_token(p.token.clone());
                run.token = p.token;
                s.refresh_tried = false;
            }
            return None;
        }
        if s.run.is_some() {
            self.stop_locked(s, SETTINGS_CHANGED);
        }
        // The watcher first: without it nothing would end the publisher at the end of the
        // link's grace time, renew its token or report its status. When it cannot start, no
        // publisher is made (no connection is tried, nothing is logged as shared). The watcher
        // looks only after this lock is let go, and ends at once unless publisher `epoch` runs.
        let epoch = s.epoch + 1;
        if !self.watch(epoch) {
            s.status = Status::Off;
            s.frames_sent = 0;
            s.note(
                LogLevel::Warn,
                "Telemetry relay: not sharing: the app could not start the thread that \
                 watches the connection; sharing is tried again at the next change (Retry \
                 included)"
                    .into(),
            );
            return Some((Status::Off, 0));
        }
        // Consumed as soon as a watcher holds it: a spawn that panics never leaves it to the
        // next publisher, whose watcher would then share it.
        s.epoch = epoch;
        let config = PublisherConfig {
            relay: p.relay.clone(),
            room: p.room,
            door: p.door,
            member_name: p.member,
            mode: p.mode,
            room_id: p.room_id,
        };
        let port = (self.deps().spawn)(config, p.token.clone(), p.selection);
        if let Some(f) = &s.frame {
            let now = self.inner.epoch.elapsed().as_secs_f64();
            let f = with_life(f.clone(), &s.life, now, p.mode.receives());
            port.set_frame((*f).clone());
        }
        if let Some(v) = &s.signals {
            port.set_signals(v.clone());
        }
        if let Some(v) = &s.session {
            port.set_session(v.clone());
        }
        s.status = port.status();
        s.frames_sent = 0;
        s.refresh_tried = false;
        s.renew_asked = false;
        if p.mode.sends() {
            s.note(
                LogLevel::Info,
                format!(
                    "Telemetry relay: sharing with {} (groups: {})",
                    p.relay.host(),
                    names(&p.selection.sending())
                ),
            );
        }
        if p.mode.receives() {
            s.note(
                LogLevel::Info,
                format!("Telemetry relay: seeing the team of {}", p.relay.host()),
            );
            s.team_moved = true;
        }
        s.run = Some(Run {
            epoch,
            key,
            told: Pulses::default(),
            relay: p.relay,
            port,
            token: p.token,
        });
        Some((s.status.clone(), 0))
    }

    /// Start the watcher of publisher `epoch`: status events and Activity lines, the token
    /// renewal, the end of the link's grace time. Ends with the publisher. `false`: it could
    /// not be started.
    fn watch(&self, epoch: u64) -> bool {
        if !self.on() {
            return false;
        }
        #[cfg(test)]
        if self.inner.no_watcher.load(Ordering::SeqCst) {
            return false;
        }
        let me = self.clone();
        std::thread::Builder::new()
            .name("starorg-relay-watch".into())
            .spawn(move || {
                let mut last_count = Instant::now();
                loop {
                    std::thread::sleep(WATCH_EVERY);
                    if !me.watch_once(epoch, &mut last_count) {
                        return;
                    }
                }
            })
            .is_ok()
    }

    /// One look at publisher `epoch`; `false` once it is gone.
    fn watch_once(&self, epoch: u64, last_count: &mut Instant) -> bool {
        // Without the relay there is nothing to watch, renew or stop.
        if !self.on() {
            return false;
        }
        let mut events = Vec::new();
        let mut refresh = None;
        let grace_over;
        let team_changed;
        let mut asked = false;
        let mut store_id = None;
        let mut happened = Vec::new();
        {
            let mut s = self.state();
            let Some(run) = s.run.as_mut().filter(|r| r.epoch == epoch) else {
                return false;
            };
            let changed = run.port.status_changed();
            let sent = run.port.frames_sent();
            let code = run.port.close_code();
            team_changed = run.port.team_changed();
            let pulses = run.port.team_pulses();
            for (was, now, kind) in [
                (run.told.downs, pulses.downs, "team_down"),
                (run.told.deads, pulses.deads, "team_dead"),
                (run.told.helps, pulses.helps, "team_help"),
            ] {
                if was != now {
                    happened.push(kind);
                }
            }
            run.told = pulses;
            let host = run.relay.host().to_string();
            let room = run.key.room.clone();
            let expiring = run
                .token
                .claims()
                .is_some_and(|c| c.exp > 0 && now_s() + REFRESH_AHEAD_S >= c.exp);
            let asks = match &changed {
                Some(st) => *st == Status::NeedsSignIn,
                None => s.renew_asked,
            };
            s.renew_asked = false;
            if (asks || expiring) && !s.refresh_tried && self.deps().auth.renews() {
                if s.renewing {
                    // One is on its way (an earlier publisher's): this ask waits for it.
                    s.renew_asked = asks;
                } else {
                    s.refresh_tried = true;
                    s.renewing = true;
                    let run = s.run.as_ref().expect("checked above");
                    refresh = Some((run.relay.clone(), run.token.clone()));
                }
            }
            let now = Instant::now();
            if let Some(l) = s.lines.flush(now, false) {
                s.note(LogLevel::Warn, l);
            }
            if let Some(st) = changed {
                let line = match &st {
                    Status::Connected { .. }
                        if s.status != st && s.lines.note(LinkLine::Connected, &host, now) =>
                    {
                        Some((
                            LogLevel::Info,
                            format!("Telemetry relay: connected to {host}"),
                        ))
                    }
                    // The relay's own text is the user's to read on the Sharing page; Activity
                    // (and so a diagnostics report) gets its code.
                    Status::Refused { reason } => Some((
                        LogLevel::Warn,
                        match code {
                            Some(c) => format!(
                                "Telemetry relay: {host} refused the connection (code {c}); its \
                                 answer is on the Team relay page"
                            ),
                            None => {
                                format!("Telemetry relay: {host} refused the connection: {reason}")
                            }
                        },
                    )),
                    Status::Replaced => Some((
                        LogLevel::Warn,
                        format!(
                            "Telemetry relay: another connection of this account took over at {host}"
                        ),
                    )),
                    Status::NeedsSignIn if refresh.is_none() && !s.renew_asked => Some((
                        LogLevel::Warn,
                        format!("Telemetry relay: sign in to {host} again"),
                    )),
                    Status::Unreachable { reason, .. }
                        if !matches!(s.status, Status::Unreachable { .. })
                            && s.lines.note(LinkLine::Lost, &host, now) =>
                    {
                        Some((
                            LogLevel::Warn,
                            match code {
                                Some(c) => format!(
                                    "Telemetry relay: {host} closed the connection (code {c}); \
                                     trying again"
                                ),
                                None => format!("Telemetry relay: cannot reach {host}: {reason}"),
                            },
                        ))
                    }
                    _ => None,
                };
                if let Some((level, msg)) = line {
                    s.note(level, msg);
                }
                asked = self.session_saw(&mut s, &st, &room, &host, code);
                if matches!(st, Status::Connected { .. }) {
                    store_id = self.session_welcomed(&mut s);
                }
                s.status = st.clone();
                s.frames_sent = sent;
                *last_count = Instant::now();
                events.push((st, sent));
            } else if sent != s.frames_sent && last_count.elapsed() >= COUNT_EVERY {
                s.frames_sent = sent;
                *last_count = Instant::now();
                events.push((s.status.clone(), sent));
            }
            // The end of the grace time stops here, under the state lock: never behind a
            // reconcile in flight (which may sit in a keyring unlock prompt). A reconcile that
            // read the link as live reads again ([`Self::reconcile_locked`]).
            grace_over = !s.live && s.lost_at.is_some_and(|t| t.elapsed() >= LINK_GRACE);
            if grace_over {
                s.inputs += 1;
                self.stop_locked(&mut s, RelayBlock::NotLive.describe());
                events.push((Status::Off, 0));
            }
        }
        for (st, n) in events {
            self.emit(st, n);
        }
        if asked {
            self.tell_ask();
        }
        if let Some(w) = store_id {
            self.store_room_id(w);
        }
        if team_changed {
            self.tell_team();
        }
        if !happened.is_empty() {
            let f = lock(&self.inner.on_teammate).clone();
            if let Some(f) = f {
                happened.into_iter().for_each(|k| f(k));
            }
        }
        if grace_over {
            return false;
        }
        // On its own thread: a renewal blocks (up to the sign-in's HTTP timeout), and the
        // watcher must keep looking meanwhile (the end of the grace time never waits for it).
        // What it brings back is kept only through the checks of [`Self::renew`].
        if let Some((relay, token)) = refresh {
            let me = self.clone();
            #[cfg(test)]
            self.inner.renews.fetch_add(1, Ordering::SeqCst);
            let spawned = std::thread::Builder::new()
                .name("starorg-relay-renew".into())
                .spawn(move || me.renew(epoch, &relay, &token));
            if spawned.is_err() {
                self.state().renewing = false;
            }
        }
        true
    }

    /// One renewal of `token` for publisher `epoch`. Nothing is sent once that publisher is
    /// gone (stopped, signed out, closing; checked at the thread's start). The new token goes to
    /// the keyring only while the keyring still holds `token`: a Sign out (or another token)
    /// that landed while the renewal was on its way is never undone. It goes to the publisher
    /// running now when that one still uses `token` (publisher `epoch`, or the one a settings
    /// change started meanwhile on the token kept). Only then does it touch the sign-in state
    /// (the one try, the error), never on a card signed out meanwhile. A kept renewal counts as
    /// an input ([`State::inputs`]): a reconcile that read the old token before it was kept
    /// and acts after reads again.
    fn renew(&self, epoch: u64, relay: &RelayAddress, token: &ClientToken) {
        /// Ends [`State::renewing`], however the renewal ends.
        struct Done<'a>(&'a RelayHost);
        impl Drop for Done<'_> {
            fn drop(&mut self) {
                self.0.state().renewing = false;
            }
        }
        let _done = Done(self);
        if !self.on() {
            return;
        }
        {
            let s = self.state();
            if s.closed || !s.run.as_ref().is_some_and(|r| r.epoch == epoch) {
                return;
            }
        }
        let uses = |s: &State| {
            s.run
                .as_ref()
                .is_some_and(|r| r.epoch == epoch || r.token == *token)
        };
        match self.deps().auth.refresh(relay, token) {
            Ok(grant) => {
                let stored = self.store_token_if(&grant.token, relay, false, |_, kept| {
                    kept.is_some_and(|k| k.token == *token)
                });
                let mut s = self.state();
                if matches!(stored, Ok(true)) {
                    // The keyring changed: a reconcile in flight that read the old token reads
                    // again, so a publisher it starts gets the new one.
                    s.inputs += 1;
                }
                if matches!(stored, Ok(false)) {
                    s.note(
                        LogLevel::Info,
                        format!(
                            "Telemetry relay: renewed sign-in to {} dropped (signed out or replaced meanwhile)",
                            relay.host()
                        ),
                    );
                    return;
                }
                if !s.closed && uses(&s) {
                    let run = s.run.as_mut().expect("checked by uses");
                    run.port.set_token(grant.token.clone());
                    run.token = grant.token;
                    s.refresh_tried = false;
                    s.renew_asked = false;
                    s.signin_error = None;
                }
                match stored {
                    Ok(_) => {
                        if s.lines
                            .note(LinkLine::Renewed, relay.host(), Instant::now())
                        {
                            s.note(
                                LogLevel::Info,
                                format!("Telemetry relay: sign-in to {} renewed", relay.host()),
                            );
                        }
                    }
                    Err(e) => s.note(
                        LogLevel::Warn,
                        format!("Telemetry relay: renewed sign-in not kept: {}", e.message),
                    ),
                }
            }
            Err(e) => {
                let mut s = self.state();
                if !uses(&s) {
                    s.note(
                        LogLevel::Info,
                        format!(
                            "Telemetry relay: a renewal of the sign-in to {} failed after sharing stopped ({e})",
                            relay.host()
                        ),
                    );
                    return;
                }
                s.signin_error = Some(e.clone());
                s.note(
                    LogLevel::Warn,
                    format!(
                        "Telemetry relay: the sign-in to {} could not be renewed ({e}); sign in again",
                        relay.host()
                    ),
                );
            }
        }
    }

    // -- the commands ---------------------------------------------------------------------

    /// The status for Settings' poll: never waits for another caller that reads the keyring
    /// (`sign_in.checking` instead).
    pub fn status(&self) -> RelayStatus {
        self.status_of(false)
    }

    /// The status a command answers with: it waits for the secrets (a poll reading them at
    /// that moment), so the answer is never `checking` for a change just made.
    fn command_status(&self) -> RelayStatus {
        self.status_of(true)
    }

    /// For tests: the status once no other step reads the keyring. [`Self::status`] may say
    /// `checking` for a moment on a busy machine, with the sign-in and the door not known.
    #[cfg(test)]
    pub fn settled_status(&self) -> RelayStatus {
        self.status_of(true)
    }

    fn status_of(&self, wait: bool) -> RelayStatus {
        if !self.available() {
            return RelayStatus::unavailable();
        }
        let prefs = self.load_prefs();
        if !prefs.plugin {
            // Nothing but what config.toml says; the window shows no relay part.
            let relay = RelayAddress::parse_setting(&prefs.address).ok();
            return RelayStatus {
                available: true,
                was_on: prefs.was_on,
                origin: relay.as_ref().map(|r| r.origin().to_string()),
                host: relay.as_ref().map(|r| r.host().to_string()),
                settings: RelaySettings::of(&prefs),
                ..RelayStatus::unavailable()
            };
        }
        let (
            telemetry_on,
            live,
            publisher,
            frames_sent,
            in_progress,
            error,
            frame,
            signals,
            session,
            team,
            (ask, leave),
        ) = {
            let s = self.state();
            (
                s.telemetry_on,
                s.live_ok(),
                s.status.clone(),
                s.frames_sent,
                s.signin_active,
                s.signin_error.clone(),
                s.frame.clone().map(|f| {
                    let now = self.inner.epoch.elapsed().as_secs_f64();
                    with_life(f, &s.life, now, prefs.team)
                }),
                s.signals.clone(),
                s.session.clone(),
                team_status(s.run.as_ref(), prefs.team),
                self.session_status(&s),
            )
        };
        let parsed = RelayAddress::parse_setting(&prefs.address);
        let relay = parsed.as_ref().ok();
        // Secrets only once an address is set.
        let room = starorg_relay::normalize_label(&prefs.room);
        // Secrets only once an address is set, and never by waiting for another caller that
        // reads the keyring now (a reconcile in its unlock prompt): "checking" instead.
        let held = match self.inner.secrets.try_lock() {
            Ok(c) => Some(c),
            Err(std::sync::TryLockError::Poisoned(p)) => Some(p.into_inner()),
            Err(std::sync::TryLockError::WouldBlock) if wait => Some(lock(&self.inner.secrets)),
            Err(std::sync::TryLockError::WouldBlock) => None,
        };
        let (eval, kept, door, checking) = match held {
            Some(mut c) => {
                let mut read = |slot| self.read_slot_locked(&mut c, slot);
                let eval =
                    Self::evaluate(telemetry_on, live, &prefs, relay.is_some(), Some(&mut read));
                let kept = relay.and_then(|_| Self::kept_in(&mut read));
                let door = match (relay, &room) {
                    (Some(r), Some(room)) => Self::door_in(&mut read, r, room),
                    _ => None,
                };
                (eval, kept, door, false)
            }
            None => (
                Self::evaluate(telemetry_on, live, &prefs, relay.is_some(), None),
                None,
                None,
                relay.is_some(),
            ),
        };
        let door = door.map(|d| match d {
            Door::Password(_) => RelayDoorKind::Password,
            Door::Invite(_) => RelayDoorKind::Invite,
        });
        let this = kept
            .as_ref()
            .filter(|k| relay.is_some_and(|r| k.token.is_for(r)));
        let claims = this.and_then(|k| k.token.claims());
        let selection = selection_of(&prefs);
        let groups = Group::ALL
            .into_iter()
            .map(|g| RelayGroupInfo {
                group: g,
                on: selection.is_on(g),
                sends: selection.sends(g),
                sends_data: g.sends_data(),
                requires: g.requires(),
                fields: g.fields(),
            })
            .collect();
        let preview =
            (frame.is_some() || signals.is_some() || session.is_some()).then(|| RelayPreview {
                frame: frame
                    .as_deref()
                    .and_then(|f| starorg_relay::frame_data(f, &selection)),
                signals: signals
                    .as_ref()
                    .and_then(|v| starorg_relay::signals_data(v, &selection)),
                session: session
                    .as_ref()
                    .and_then(|v| starorg_relay::session_data(v, &selection)),
            });
        RelayStatus {
            available: true,
            plugin: true,
            settings: RelaySettings::of(&prefs),
            was_on: prefs.was_on,
            address_error: match &parsed {
                Err(starorg_relay::AddressError::Empty) | Ok(_) => None,
                Err(e) => Some(e.to_string()),
            },
            origin: relay.map(|r| r.origin().to_string()),
            host: relay.map(|r| r.host().to_string()),
            door,
            sign_in: RelaySignIn {
                signed_in: this.is_some(),
                name: claims
                    .as_ref()
                    .and_then(|c| starorg_relay::display_label(&c.name)),
                expires: claims.as_ref().map(|c| c.exp).filter(|e| *e > 0),
                token_relay: kept.as_ref().map(|k| k.origin.clone()),
                in_progress,
                checking,
                error,
            },
            telemetry_on,
            live,
            publisher,
            frames_sent,
            blocked_by: eval.blocks,
            groups,
            preview,
            never_sent: NEVER_SENT.iter().map(|s| s.to_string()).collect(),
            team,
            ask,
            leave,
        }
    }

    /// [`Self::team`] for a window that draws it: refused in a build without the relay.
    pub fn team_for_window(&self) -> CmdResult<RelayTeam> {
        if !self.available() {
            return Err(not_available());
        }
        Ok(self.team())
    }

    /// A renewal of the sign-in is on its way, or the one try for this token is still to come
    /// ([`Self::watch_once`]).
    fn renewal_due(&self, s: &State) -> bool {
        s.renewing || s.renew_asked || (!s.refresh_tried && self.deps().auth.renews())
    }

    /// `relay_team`: the teammates now and the state of the Need help key. Read from the
    /// connection at each call and kept nowhere; empty without one that receives.
    pub fn team(&self) -> RelayTeam {
        if !self.on() {
            let mut none = RelayTeam::default();
            if self.no_package() {
                none.help.why_off = Some(crate::contract::relay::HelpOff::NoPlugin);
            }
            return none;
        }
        let s = self.state();
        let run = s.run.as_ref();
        let renewal = self.renewal_due(&s);
        let left = s
            .help_until
            .map(|t| t.saturating_duration_since(Instant::now()).as_secs())
            .filter(|n| *n > 0);
        let call = HelpCall::from_log(s.signals.as_ref(), s.session.as_ref());
        RelayTeam {
            team: run
                .filter(|r| r.key.mode.receives())
                .map(|r| r.port.team())
                .unwrap_or_default(),
            help: RelayHelpKey {
                ready: run.is_some_and(|r| r.port.help_ready()),
                left_s: left,
                place: call.place().map(str::to_string),
                system: call.system().map(str::to_string),
                why_off: help_off(run, renewal, || self.wanted_lately()),
            },
        }
    }

    /// `relay_need_help`: the user's own press, the one way a call for help goes out. `false`
    /// takes it back. Refused without a connection that shares, and within [`HELP_EVERY`] of the
    /// last call.
    pub fn need_help(&self, on: bool) -> CmdResult<RelayTeam> {
        self.need_on()?;
        {
            let mut s = self.state();
            let now = Instant::now();
            if on {
                let renewal = self.renewal_due(&s);
                if let Some(off) = help_off(s.run.as_ref(), renewal, || self.load_prefs().enabled) {
                    return Err(err(ErrorCode::Invalid, off.words()));
                }
                if s.called_at.is_some_and(|t| now - t < HELP_EVERY) {
                    return Err(err(
                        ErrorCode::Busy,
                        "Wait a few seconds before you call for help again.",
                    ));
                }
                s.called_at = Some(now);
            }
            let call = on.then(|| HelpCall::from_log(s.signals.as_ref(), s.session.as_ref()));
            s.help_until = on.then(|| now + Duration::from_secs(starorg_relay::filter::HELP_TTL_S));
            if let Some(r) = &s.run {
                r.port.set_help(call);
            }
        }
        Ok(self.team())
    }

    /// Save Settings. The address, room and member name are checked first; nothing is saved
    /// when one is refused.
    pub fn set_settings(&self, req: RelaySettingsRequest) -> CmdResult<RelayStatus> {
        self.need_on()?;
        let s = req.settings;
        let address = s.address.trim();
        let relay = if address.is_empty() {
            None
        } else {
            Some(
                RelayAddress::parse_setting(address)
                    .map_err(|e| err(ErrorCode::Invalid, format!("Relay address: {e}.")))?,
            )
        };
        let room = s.room.trim();
        let room = if room.is_empty() {
            None
        } else {
            Some(starorg_relay::display_label(room).ok_or_else(|| {
                err(
                    ErrorCode::Invalid,
                    "Room: 1 to 32 characters, without control or invisible characters.",
                )
            })?)
        };
        let member = match s.member_name.as_deref().map(str::trim) {
            None | Some("") => None,
            Some(m) => Some(starorg_relay::display_label(m).ok_or_else(|| {
                err(
                    ErrorCode::Invalid,
                    "Name in the room: 1 to 32 characters, without control or invisible characters.",
                )
            })?),
        };
        let password = req.password;
        if let Some(p) = password.as_deref()
            && !p.is_empty()
            && (relay.is_none() || room.is_none())
        {
            return Err(err(
                ErrorCode::Invalid,
                "Enter the relay address and the room before the room password.",
            ));
        }
        // Another relay is another consent: a switch left on would share there as soon as its
        // password and sign-in are filled in. Start sharing turns it on again.
        let before = self.load_prefs();
        let other_relay = RelayAddress::parse_setting(&before.address)
            .ok()
            .map(|r| r.origin().to_string())
            != relay.as_ref().map(|r| r.origin().to_string());
        let moved = before.enabled && other_relay;
        let mut prefs = RelayPrefs {
            // The same for See my team: it shows the user's sign-in to whoever runs that relay.
            team: s.team && !(before.team && other_relay),
            address: relay
                .as_ref()
                .map(|r| r.origin().to_string())
                .unwrap_or_default(),
            room: room.clone().unwrap_or_default(),
            member_name: member,
            groups: RelaySettings {
                groups: s.groups,
                ..RelaySettings::default()
            }
            .prefs()
            .groups,
            plugin: true,
            on_start: s.on_start.into(),
            leave_after: s
                .leave_after_min
                .map_or(starorg_core::config::RelayLeaveAfter::NEVER, |m| {
                    starorg_core::config::RelayLeaveAfter::minutes(m)
                }),
            resume: before.resume,
            // Dropped below when the address or the room changes ([`Self::session_saved`]).
            room_id: before.room_id.clone(),
            ..RelayPrefs::default()
        }
        // The one place that gives the consent: the user's own Start sharing (the window never
        // sends `enabled` on a switch that did not count, [`Self::load_prefs`]).
        .switched(s.enabled && !moved);
        // A switch turned on, or another relay or room: the reconnect question is answered.
        self.session_saved(&before, &mut prefs);
        let write =
            || self.save_settings(&prefs, relay.as_ref(), room.as_deref(), password.as_deref());
        // Sharing off, no group, the password removed: stopped before the wait. So is a change
        // of where or what is shared (the address, the room, the name in it, the password, a
        // group turned off): the publisher never keeps sending under the old values while a
        // reconcile in flight sits in a keyring unlock prompt.
        // See my team on before and after with nothing shared: its connection has nothing to stop
        // for a group's switch.
        let sees = before.team && prefs.team && !shares(&before);
        let stops = if !shares(&prefs) && !sees {
            Some(if prefs.enabled {
                RelayBlock::NoGroups.describe()
            } else {
                RelayBlock::RelayOff.describe()
            })
        } else if password.as_deref() == Some("") {
            Some(RelayBlock::NoDoor.describe())
        } else if moves_or_narrows(&before, &prefs, password.as_deref()) {
            Some(SETTINGS_CHANGED)
        } else {
            None
        };
        let turned_on = (prefs.enabled && !before.enabled) || (prefs.team && !before.team);
        let moves = moves_room(&before, &prefs, password.as_deref());
        if moves || turned_on {
            self.about_to(if moves { Why::Settings } else { Why::Switch }, true);
        } else if shares(&prefs) && prefs.team == before.team && stops == Some(SETTINGS_CHANGED) {
            // What is left of `moves_or_narrows`.
            self.about_to(Why::Groups, false);
        }
        match stops {
            Some(why) => self.change_stopping(why, write)?,
            None => self.change(write)?,
        }
        Ok(self.command_status())
    }

    /// Sharing off, and nothing else: the address, the room, the groups and See my team stay as
    /// they are in the file, also an address that cannot be read. Not a write of settings that
    /// were read earlier: what another window saved meanwhile is kept. With a sandboxed plugin that
    /// may not run now it is switched off all the same, so that nothing is shared when it may again.
    pub fn stop_sharing(&self) -> CmdResult<()> {
        if !self.on() {
            return self.stop_closed();
        }
        if !self.load_prefs().enabled {
            return Ok(());
        }
        self.change_stopping(RelayBlock::RelayOff.describe(), || {
            let prefs = self.load_prefs().switched(false);
            self.save_settings(&prefs, None, None, None)
        })
    }

    /// The next look at a secret reads the store again.
    fn forget_cached(&self) {
        let mut c = lock(&self.inner.secrets);
        c.token = None;
        c.token_in_file = false;
        c.door = None;
    }

    /// The write of [`Self::set_settings`], under [`Self::change`]: what it replaces is read
    /// there too, so the Activity lines describe the change that was made.
    fn save_settings(
        &self,
        prefs: &RelayPrefs,
        relay: Option<&RelayAddress>,
        room: Option<&str>,
        password: Option<&str>,
    ) -> CmdResult<()> {
        let before = self.load_prefs();
        let mut prefs = prefs.clone();
        if before.address == prefs.address && before.room == prefs.room {
            // The watcher may have kept the room's id after the caller read the file: without it
            // the connection would start again for nothing.
            prefs.room_id = before.room_id.clone();
        }
        let prefs = &prefs;
        let saved = (|| {
            match password {
                Some("") => {
                    self.delete_slot(Slot::RelayDoor).map_err(|_| {
                        err(
                            ErrorCode::Internal,
                            "the room password could not be removed",
                        )
                    })?;
                }
                Some(p) => {
                    let (Some(r), Some(room)) = (relay, room) else {
                        unreachable!("refused above");
                    };
                    self.store_door(r, room, &Door::Password(Secret::new(p)))?;
                }
                None => {}
            }
            self.deps()
                .config
                .save(prefs)
                .map_err(|e| err(ErrorCode::Internal, format!("config.toml not saved: {e}")))
        })();
        // On a failure the keyring may have changed before it: the reconcile of
        // [`Self::change`] has the publisher follow it (a removed password stops it).
        saved?;
        if self.deps().config.secrets_by_address()
            && (before.address != prefs.address || before.room != prefs.room)
        {
            self.forget_cached();
            if password == Some("") {
                // The one above was of the address before.
                self.delete_slot(Slot::RelayDoor).map_err(|_| {
                    err(
                        ErrorCode::Internal,
                        "the room password could not be removed",
                    )
                })?;
            }
        }
        // The file says what the user saw now: a launch's mask is over.
        self.inner.masked.store(false, Ordering::SeqCst);
        let mut lines = Vec::new();
        if before.enabled && !prefs.enabled {
            // Stopping keeps the sign-in (sharing is started and stopped often; only Sign out
            // removes the token).
            lines.push("Telemetry relay: sharing off; the relay sign-in is kept".to_string());
        } else if !before.enabled && prefs.enabled {
            lines.push(format!(
                "Telemetry relay: sharing on (groups: {})",
                names(&selection_of(prefs).sending())
            ));
        } else if before.groups != prefs.groups {
            lines.push(format!(
                "Telemetry relay: groups now {}",
                match names(&selection_of(prefs).sending()) {
                    n if n.is_empty() => "none".to_string(),
                    n => n,
                }
            ));
        }
        if before.team != prefs.team {
            lines.push(format!(
                "Telemetry relay: See my team {}",
                if prefs.team { "on" } else { "off" }
            ));
        }
        if password.is_some_and(|p| !p.is_empty()) {
            lines.push("Telemetry relay: room password saved".to_string());
        }
        {
            let mut st = self.state();
            for l in lines {
                st.note(LogLevel::Info, l);
            }
        }
        Ok(())
    }

    /// The browser sign-in to the relay in Settings. Blocks until the browser comes back,
    /// the time runs out or [`Self::cancel_sign_in`].
    pub fn sign_in(&self) -> CmdResult<RelayStatus> {
        self.need_on()?;
        let prefs = self.load_prefs();
        let relay = RelayAddress::parse_setting(&prefs.address).map_err(|_| {
            err(
                ErrorCode::Invalid,
                "Enter the relay address before signing in.",
            )
        })?;
        // A Sign out or another token while the browser and the exchange run wins.
        let writes = lock(&self.inner.secrets).token_writes;
        let cancel = {
            let mut s = self.state();
            if s.signin_active {
                return Err(err(ErrorCode::Busy, "A relay sign-in is already waiting."));
            }
            s.signin_active = true;
            s.signin_error = None;
            s.cancel = Arc::new(AtomicBool::new(false));
            s.cancel.clone()
        };
        let prefix = format!("{}/auth/login?", relay.auth_base());
        let browser = self.deps().browser.clone();
        let open = move |url: &str| {
            // Our own login URL for this relay only.
            if !url.starts_with(&prefix) {
                return Err("refusing to open an unexpected URL".to_string());
            }
            browser(url)
        };
        let c = cancel.clone();
        let res = self
            .deps()
            .auth
            .sign_in(&relay, &open, &move || c.load(Ordering::Relaxed));
        let res = match res {
            Ok(grant) if !grant.token.is_for(&relay) => Err(SignInFail::Failed(
                "the sign-in belongs to another relay".into(),
            )),
            other => other,
        };
        let finish = |out: &CmdResult<TokenGrant>| {
            let mut s = self.state();
            s.signin_active = false;
            match &out {
                Ok(_) => {
                    s.signin_error = None;
                    s.refresh_tried = false;
                    // The relay's host only: never the Discord name (the diagnostics copy
                    // the last Activity lines and do not know that name).
                    s.note(
                        LogLevel::Info,
                        format!("Telemetry relay: signed in to {}", relay.host()),
                    );
                }
                Err(e) if e.code == ErrorCode::Cancelled => {}
                Err(e) => {
                    s.signin_error = Some(e.message.clone());
                    s.note(
                        LogLevel::Warn,
                        format!(
                            "Telemetry relay: sign-in to {} failed: {}",
                            relay.host(),
                            e.message
                        ),
                    );
                }
            }
        };
        let out = match res {
            // Kept and acted on in one step ([`Self::change`]).
            Ok(grant) => self.signed_in_for(&grant.token.clone(), || {
                let out = match self
                    .store_token_if(&grant.token, &relay, true, |c, _| c.token_writes == writes)
                {
                    Ok(true) => Ok(grant),
                    Ok(false) => Err(err(
                        ErrorCode::Cancelled,
                        "Sign-in cancelled: signed out or another token was kept meanwhile.",
                    )),
                    Err(e) => Err(e),
                };
                finish(&out);
                out
            }),
            Err(fail) => {
                let out = Err(match fail {
                    SignInFail::Cancelled => err(ErrorCode::Cancelled, "Sign-in cancelled."),
                    SignInFail::Failed(m) => err(ErrorCode::Internal, m),
                });
                finish(&out);
                out
            }
        };
        out?;
        self.try_after_sign_in();
        Ok(self.command_status())
    }

    /// Stop a waiting sign-in (it then fails with `cancelled`).
    pub fn cancel_sign_in(&self) -> RelayStatus {
        if !self.on() {
            return self.status();
        }
        self.state().cancel.store(true, Ordering::Relaxed);
        self.status()
    }

    /// A client token pasted from the relay's page, kept for the relay in Settings.
    pub fn paste_token(&self, req: RelayTokenRequest) -> CmdResult<RelayStatus> {
        self.need_on()?;
        let prefs = self.load_prefs();
        let relay = RelayAddress::parse_setting(&prefs.address).map_err(|_| {
            err(
                ErrorCode::Invalid,
                "Enter the relay address before the token.",
            )
        })?;
        let token = ClientToken::parse(&req.token)
            .map_err(|e| err(ErrorCode::Invalid, format!("Token: {e}.")))?;
        if token
            .claims()
            .is_some_and(|c| c.exp > 0 && c.exp <= now_s())
        {
            return Err(err(
                ErrorCode::Invalid,
                "Token: it has expired; copy a new one from the relay's page.",
            ));
        }
        let token = token.for_relay(&relay);
        self.signed_in_for(&token, || {
            self.store_token(&token, &relay)?;
            let mut s = self.state();
            s.signin_error = None;
            s.refresh_tried = false;
            s.note(
                LogLevel::Info,
                format!("Telemetry relay: token for {} saved", relay.host()),
            );
            Ok::<_, AppError>(())
        })?;
        self.try_after_sign_in();
        Ok(self.command_status())
    }

    /// [`Self::change_for`] after the user's own sign-in or pasted token.
    fn signed_in_for<T>(&self, token: &ClientToken, write: impl FnOnce() -> T) -> T {
        self.about_to(Why::SignIn, true);
        self.change_for(token, write)
    }

    /// The user signed in: a publisher that waits for a sign-in tries again. A new token wakes
    /// it already; the same one kept again (pasted twice, or a relay that hands out the token
    /// it still honours) would leave it waiting with nothing more the user could do.
    fn try_after_sign_in(&self) {
        let s = self.state();
        if let Some(r) = &s.run
            && r.port.status() == Status::NeedsSignIn
        {
            r.port.retry();
        }
    }

    /// Forget the token (sharing stops). Signed out for good, also when the keyring does not
    /// answer the delete ([`SignedOutStore`]): that is reported, and the token, if it is still
    /// there, is ignored and removed again later.
    pub fn sign_out(&self) -> CmdResult<RelayStatus> {
        self.need_on()?;
        self.state().cancel.store(true, Ordering::Relaxed);
        self.session_forget();
        self.about_to(Why::SignIn, false);
        self.change_stopping(RelayBlock::SignedOut.describe(), || {
            let prefs = self.load_prefs();
            // Off too: a sign-in later is a sign-in, not a start.
            let off = self
                .deps()
                .config
                .save(&RelayPrefs {
                    resume: Default::default(),
                    ..prefs.clone().switched(false)
                })
                .map_err(|e| {
                    err(
                        ErrorCode::Internal,
                        format!(
                            "Signed out, but config.toml could not be saved ({e}): sharing is \
                             still switched on there and would start with a new sign-in. Click \
                             Stop sharing."
                        ),
                    )
                });
            let forgotten = self.forget_token(&prefs);
            let mut s = self.state();
            s.signin_error = None;
            if let Err(e) = &off {
                s.note(LogLevel::Warn, format!("Telemetry relay: {}", e.message));
            }
            match forgotten {
                Ok(Forgot::Gone) => {
                    s.note(LogLevel::Info, "Telemetry relay: signed out".into());
                    off
                }
                // Gone as far as this session can tell (a keyring another session holds, or
                // one counted absent with no session bus, may still have it): without the mark
                // that is no promise.
                Ok(Forgot::GoneUnmarked) => {
                    let msg = "Signed out and sharing stopped, and the relay sign-in was removed \
                               from the keyring and the app folder as far as this session can \
                               tell, but the sign-out could not be saved in the app's data \
                               folder nor in its config folder. A keyring this session cannot \
                               reach may still hold the sign-in and hand it back after a \
                               restart: sign out again once the app folder can be written.";
                    s.note(LogLevel::Warn, format!("Telemetry relay: {msg}"));
                    Err(err(ErrorCode::Internal, msg))
                }
                Ok(Forgot::Kept(place)) => {
                    s.note(
                        LogLevel::Warn,
                        format!(
                            "Telemetry relay: signed out, but the sign-in could not be removed \
                             from {place}; it stays unused and its removal is tried again at \
                             Retry and at the next start"
                        ),
                    );
                    Err(err(
                        ErrorCode::Internal,
                        format!(
                            "Signed out and sharing stopped, but the relay sign-in could not be \
                             removed from {place}. It will not be used; the app tries to remove \
                             it again at Retry and at the next start."
                        ),
                    ))
                }
                Ok(Forgot::KeptUnmarked(place)) => {
                    let by_hand = if self.deps().config.secrets_by_address() {
                        "the plugin-secret entries of starorg-codex in the keyring, the \
                         plugin-secret files in the app's config folder"
                    } else {
                        "the relay-token entry of starorg-codex in the keyring, relay.token in \
                         the app's config folder"
                    };
                    let msg = format!(
                        "Signed out and sharing stopped, but the relay sign-in could not be \
                         removed from {place}, and the sign-out could not be saved in the app's \
                         data folder nor in its config folder. After the app restarts the \
                         sign-in may be used again: remove it by hand ({by_hand})."
                    );
                    s.note(LogLevel::Warn, format!("Telemetry relay: {msg}"));
                    Err(err(ErrorCode::Internal, msg))
                }
                Err(e) => Err(err(ErrorCode::Internal, e)),
            }
        })?;
        Ok(self.command_status())
    }

    /// Connect again now. Reads the keyring again too (a locked keyring unlocked since).
    pub fn retry(&self) -> RelayStatus {
        if !self.on() {
            return self.status();
        }
        self.about_to(Why::TryAgain, true);
        self.change(|| {
            self.forget_cached();
            let s = self.state();
            if let Some(r) = &s.run {
                r.port.retry();
            }
        });
        self.command_status()
    }

    /// A join link for the confirm dialog. Changes nothing.
    pub fn parse_link(&self, link: &str) -> RelayLinkCheck {
        if !self.available() {
            return RelayLinkCheck {
                join: None,
                refused: Some(RelayLinkRefusal::not_available()),
            };
        }
        #[cfg(feature = "relay-plugin")]
        if let Some(refused) = self.missing_plugin() {
            return RelayLinkCheck {
                join: None,
                refused: Some(refused),
            };
        }
        let j = match starorg_relay::parse_join_link(link) {
            Ok(j) => j,
            Err(e) => {
                return RelayLinkCheck {
                    join: None,
                    refused: Some(RelayLinkRefusal::of(&e)),
                };
            }
        };
        let prefs = self.load_prefs();
        let current = RelayAddress::parse_setting(&prefs.address).ok();
        let replaces = current
            .filter(|c| c.origin() != j.relay.origin())
            .map(|c| c.origin().to_string());
        RelayLinkCheck {
            join: Some(RelayJoinView {
                relay: j.relay.origin().to_string(),
                host: j.relay.host().to_string(),
                room: j.room.clone(),
                has_invite: true,
                sends: selection_of(&prefs).sending(),
                replaces,
                turns_sharing_off: turns_sharing_off(&prefs, &j),
                turns_plugin_on: !prefs.plugin,
                signed_in: self.token_for(&j.relay).is_some(),
            }),
            refused: None,
        }
    }

    /// After the user confirmed the dialog: the link is parsed again (nothing from the
    /// webview but the link is trusted), its address and room saved, its invite kept for
    /// that relay and room. The groups, Live telemetry and the sign-in stay as they are. The
    /// switch is never turned on; when it is on and the link names another relay or room,
    /// it is turned off ([`turns_sharing_off`]): data never goes to a room the user has not
    /// switched sharing on for.
    pub fn accept_join(&self, link: &str) -> CmdResult<RelayStatus> {
        if !self.available() {
            return Err(not_available());
        }
        // Its switch is the plugin host's, and the caller's to turn on.
        #[cfg(feature = "relay-plugin")]
        if self.inner.slot.is_some() {
            self.need_on()?;
        }
        let j = starorg_relay::parse_join_link(link)
            .map_err(|e| err(ErrorCode::Invalid, e.to_string()))?;
        // The settings are read, changed and saved in one step ([`Self::change`]): a Stop
        // sharing while the invite is written to the keyring is never undone by a stale copy.
        // On a failure the invite may be kept already: the publisher follows the keyring.
        // While sharing is on, the link changes the door (and maybe the relay or room) of the
        // running publisher: stopped before the wait, never sending under the old values.
        let prefs = self.load_prefs();
        let write = || {
            // The dialog said so: accepting turns the plugin on too (never sharing).
            let was = self.inner.plugin.swap(true, Ordering::SeqCst);
            let saved = self.save_join(&j);
            if saved.is_err() {
                self.inner.plugin.store(was, Ordering::SeqCst);
            }
            saved
        };
        self.about_to(Why::Settings, true);
        if prefs.enabled || prefs.team {
            let why = if turns_sharing_off(&prefs, &j) {
                RelayBlock::RelayOff.describe()
            } else {
                SETTINGS_CHANGED
            };
            self.change_stopping(why, write)?;
        } else {
            self.change(write)?;
        }
        Ok(self.command_status())
    }

    /// The write of [`Self::accept_join`], under [`Self::change`].
    fn save_join(&self, j: &starorg_relay::JoinRequest) -> CmdResult<()> {
        let mut prefs = self.load_prefs();
        let paused = turns_sharing_off(&prefs, j);
        // Another relay or room: the id of the one from last time means nothing there.
        if leaves_room(&prefs, j) {
            prefs.room_id = None;
        }
        // A link never moves See my team to another relay or room either.
        let blind = prefs.team && leaves_room(&prefs, j);
        prefs.address = j.relay.origin().to_string();
        prefs.room = j.room.clone();
        // "Start it again?" and "Reconnect?" were about the relay before.
        prefs.was_on = false;
        prefs.resume = Default::default();
        if paused {
            prefs = prefs.switched(false);
        }
        if blind {
            prefs.team = false;
        }
        self.store_door(&j.relay, &j.room, &Door::Invite(j.invite.clone()))?;
        self.deps()
            .config
            .save(&prefs)
            .map_err(|e| err(ErrorCode::Internal, format!("config.toml not saved: {e}")))?;
        if self.deps().config.secrets_by_address() {
            self.forget_cached();
        }
        self.session_forget();
        self.state().note(
            LogLevel::Info,
            if paused {
                format!(
                    "Telemetry relay: join link accepted for {}; sharing was turned off until \
                     you turn it on for the new room",
                    j.relay.host()
                )
            } else {
                format!(
                    "Telemetry relay: join link accepted for {} (nothing was turned on)",
                    j.relay.host()
                )
            },
        );
        if blind {
            self.state().note(
                LogLevel::Info,
                "Telemetry relay: See my team is off until you turn it on for the new room".into(),
            );
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------------------
// Stand-ins: no network (the mock backend and tests)
// ---------------------------------------------------------------------------------------

#[cfg(any(test, feature = "mock-backend"))]
pub mod fake {
    use super::*;

    /// A synthetic client token (claims of a test account, a junk signature) that expires in
    /// 2100.
    pub const TOKEN: &str = "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiIxMDAwMDAwMDAwMDAwMDAwMDEiLCJuYW1lIjoiVGVzdCBQaWxvdCIsImlhdCI6MSwiZXhwIjo0MTAyNDQ0ODAwLCJhdXRoIjoxLCJ0eXAiOiJjbGllbnQifQ.c3ludGhldGljLW5vdC1zaWduZWQ";
    /// The same account, long expired (1970).
    pub const EXPIRED: &str = "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiIxMDAwMDAwMDAwMDAwMDAwMDEiLCJuYW1lIjoiVGVzdCBQaWxvdCIsImlhdCI6MSwiZXhwIjoxMDAwLCJhdXRoIjoxLCJ0eXAiOiJjbGllbnQifQ.c3ludGhldGljLW5vdC1zaWduZWQ";

    /// What a fake publisher was given.
    #[derive(Default)]
    pub struct Seen {
        pub spawned: u32,
        pub frames: Vec<Value>,
        pub signals: Vec<Value>,
        pub sessions: Vec<Value>,
        pub selections: Vec<Selection>,
        pub tokens: u32,
        pub retries: u32,
        /// What the next status says the relay closed with.
        pub close_code: Option<u16>,
        /// What each publisher was started for.
        pub modes: Vec<Mode>,
        /// The team the next look finds, whether it changed, and what happened so far.
        pub team: Team,
        pub team_changed: bool,
        pub pulses: Pulses,
        pub helps: Vec<Option<HelpCall>>,
        /// The relay carries no calls for help.
        pub no_help: bool,
        /// The room id each publisher's hello would carry.
        pub room_ids: Vec<Option<String>>,
        /// What the welcome says about the room's id (`None`: no welcome read yet).
        pub welcome: Option<starorg_relay::WelcomeRoom>,
    }

    /// A publisher that connects to nothing: it reports `Connected` at once (or the status
    /// a test sets) and counts what it is given.
    pub struct FakePort {
        seen: Arc<Mutex<Seen>>,
        status: Arc<Mutex<(Status, bool)>>,
        mode: Mode,
    }

    impl PublisherPort for FakePort {
        fn welcome_room(&self) -> Option<starorg_relay::WelcomeRoom> {
            lock(&self.seen).welcome.clone()
        }
        fn set_frame(&self, frame: Value) {
            lock(&self.seen).frames.push(frame);
        }
        fn set_signals(&self, signals: Value) {
            lock(&self.seen).signals.push(signals);
        }
        fn set_session(&self, session: Value) {
            lock(&self.seen).sessions.push(session);
        }
        fn set_selection(&self, selection: Selection) {
            lock(&self.seen).selections.push(selection);
        }
        fn set_token(&self, _token: ClientToken) {
            lock(&self.seen).tokens += 1;
        }
        fn retry(&self) {
            lock(&self.seen).retries += 1;
        }
        fn status(&self) -> Status {
            lock(&self.status).0.clone()
        }
        fn status_changed(&mut self) -> Option<Status> {
            let mut s = lock(&self.status);
            std::mem::take(&mut s.1).then(|| s.0.clone())
        }
        fn frames_sent(&self) -> u64 {
            lock(&self.seen).frames.len() as u64
        }
        fn close_code(&self) -> Option<u16> {
            lock(&self.seen).close_code
        }
        fn team(&self) -> Team {
            if self.mode.receives() {
                lock(&self.seen).team.clone()
            } else {
                Team::default()
            }
        }
        fn team_changed(&mut self) -> bool {
            std::mem::take(&mut lock(&self.seen).team_changed)
        }
        fn team_pulses(&self) -> Pulses {
            lock(&self.seen).pulses
        }
        fn set_help(&self, call: Option<HelpCall>) {
            lock(&self.seen).helps.push(call);
        }
        fn help_ready(&self) -> bool {
            !lock(&self.seen).no_help
                && self.mode.sends()
                && matches!(self.status(), Status::Connected { .. })
        }
    }

    /// The fake publishers' shared view, and a way to set their status.
    #[derive(Clone)]
    pub struct FakeRelay {
        pub seen: Arc<Mutex<Seen>>,
        status: Arc<Mutex<(Status, bool)>>,
    }

    impl Default for FakeRelay {
        fn default() -> Self {
            Self {
                seen: Arc::default(),
                status: Arc::new(Mutex::new((Status::Off, false))),
            }
        }
    }

    impl FakeRelay {
        pub fn spawn(&self) -> Spawn {
            let me = self.clone();
            Arc::new(
                move |config: PublisherConfig, _token: ClientToken, _s: Selection| {
                    {
                        let mut s = lock(&me.seen);
                        s.spawned += 1;
                        s.modes.push(config.mode);
                        s.room_ids
                            .push(config.room_id.as_ref().map(|i| i.as_str().to_string()));
                    }
                    *lock(&me.status) = (
                        Status::Connected {
                            room: config.room.clone(),
                            member: config
                                .member_name
                                .clone()
                                .or(Some("Test Pilot".into()))
                                .filter(|_| config.mode.sends()),
                            members: None,
                        },
                        true,
                    );
                    Box::new(FakePort {
                        seen: me.seen.clone(),
                        status: me.status.clone(),
                        mode: config.mode,
                    }) as Box<dyn PublisherPort>
                },
            )
        }

        pub fn set_status(&self, s: Status) {
            *lock(&self.status) = (s, true);
        }

        pub fn status_now(&self) -> Status {
            lock(&self.status).0.clone()
        }

        pub fn seen(&self) -> MutexGuard<'_, Seen> {
            lock(&self.seen)
        }
    }

    /// A sign-in that opens the given URL and returns [`TOKEN`], and a renewal that does the
    /// same (or fails, for tests).
    pub struct FakeAuth {
        pub refresh_ok: bool,
        pub refreshed: Mutex<u32>,
        /// What [`RelayAuth::answers`] says: `None` answers, `Some(reason)` does not.
        pub unreachable: Mutex<Option<String>>,
        /// The relays asked whether they answer, by origin.
        pub asked: Mutex<Vec<String>>,
        /// What [`RelayAuth::my_rooms`] answers; `None`: an older relay (404).
        pub rooms: Mutex<Option<starorg_relay::MyRooms>>,
        /// Each `GET /rooms`: the relay asked and the relay of the token sent with it.
        pub rooms_asked: Mutex<Vec<(String, Option<String>)>>,
    }

    impl Default for FakeAuth {
        fn default() -> Self {
            Self {
                refresh_ok: true,
                refreshed: Mutex::new(0),
                unreachable: Mutex::new(None),
                asked: Mutex::new(Vec::new()),
                rooms: Mutex::new(None),
                rooms_asked: Mutex::new(Vec::new()),
            }
        }
    }

    fn grant(relay: &RelayAddress) -> TokenGrant {
        let token = ClientToken::parse(TOKEN)
            .expect("synthetic token")
            .for_relay(relay);
        TokenGrant {
            token,
            exp: 4_102_444_800,
            refresh_until: 4_102_444_800,
            id: "100000000000000001".into(),
            name: "Test Pilot".into(),
        }
    }

    impl RelayAuth for FakeAuth {
        fn sign_in(
            &self,
            relay: &RelayAddress,
            open: &dyn Fn(&str) -> Result<(), String>,
            cancel: &dyn Fn() -> bool,
        ) -> Result<TokenGrant, SignInFail> {
            let url = format!(
                "{}/auth/login?port=49152&state=synthetic-state-0123456789&challenge={}",
                relay.auth_base(),
                "a".repeat(43)
            );
            open(&url).map_err(SignInFail::Failed)?;
            if cancel() {
                return Err(SignInFail::Cancelled);
            }
            Ok(grant(relay))
        }

        fn refresh(
            &self,
            relay: &RelayAddress,
            _token: &ClientToken,
        ) -> Result<TokenGrant, String> {
            *lock(&self.refreshed) += 1;
            if self.refresh_ok {
                Ok(grant(relay))
            } else {
                Err("the relay sign-in has expired: sign in again".into())
            }
        }

        fn answers(&self, relay: &RelayAddress) -> Result<(), String> {
            lock(&self.asked).push(relay.origin().to_string());
            match lock(&self.unreachable).clone() {
                None => Ok(()),
                Some(reason) => Err(reason),
            }
        }

        fn my_rooms(&self, relay: &RelayAddress, token: &ClientToken) -> starorg_relay::MyRooms {
            // As the real one: a token of another relay is never sent.
            if !token.is_for(relay) {
                return starorg_relay::MyRooms::SignIn;
            }
            lock(&self.rooms_asked).push((
                relay.origin().to_string(),
                token.origin().map(str::to_string),
            ));
            lock(&self.rooms)
                .clone()
                .unwrap_or(starorg_relay::MyRooms::NotSupported)
        }
    }

    /// In-memory deps over `relay` and `auth`; the browser opens nothing.
    pub fn deps(relay: &FakeRelay, auth: Arc<FakeAuth>) -> RelayDeps {
        RelayDeps {
            config: Arc::new(MemoryConfig::default()),
            tokens: Arc::new(crate::tokens::MemoryStore::default()),
            signed_out: Arc::new(MemorySignedOut::default()),
            spawn: relay.spawn(),
            auth,
            browser: Arc::new(|_| Ok(())),
        }
    }
}

#[cfg(feature = "relay-plugin")]
pub mod old;
mod session;
#[cfg(feature = "relay-plugin")]
pub mod slot;
#[cfg(not(feature = "relay-plugin"))]
mod slot_off;
pub use session::LeaveClock;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_off;
#[cfg(test)]
mod tests_rooms;
#[cfg(test)]
mod tests_session;
