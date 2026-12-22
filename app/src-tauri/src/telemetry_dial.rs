//! Where the live stream dials and with which passphrase (`docs/plans/specs/telemetry-port-discovery.md`).
//!
//! [`GameDialer`] answers the live loop ([`starorg_telemetry::live::run_dial`]) on every
//! attempt, so a game restarted on another port, a passphrase changed in the game's options or
//! saved to the profile only later, or one typed on the page all count from the next attempt
//! (one backoff later, never a tight loop):
//!
//! - **Addresses**: the current Game.log's own address line, else the launcher port variable
//!   the running game received, the port that worked last for this channel, a port from
//!   Settings, the game's ports 2942 to 2945, the variable set for a next launch, and 50051
//!   ([`discover::dial_order`]). Reading the head of Game.log for this is allowed whenever Live
//!   telemetry itself is on (`docs/privacy.md`): only the service address, the launcher
//!   variable echoes and the telemetry USER.cfg echo are parsed, nothing is kept.
//! - **Passphrases**: a typed one first (memory only, this app session, cleared on Stop and on
//!   a channel change), then one remembered on this PC (opt-in, [`remember`]: the OS keyring
//!   or the app's owner-only token file, loaded into memory when a stream starts), then
//!   USER.cfg's readings and the game profile's, the source that worked last first. Never
//!   logged, never in a status, event, file (but the opted-in store) or the relay: the page
//!   only ever sees the source names.
//! - **Port choice** ([`PortPrefs`], `docs/plans/specs/telemetry-port-discovery.md`): when the
//!   log names a port other than a port chosen in Settings, the page asks ([`DialView::port_notice`],
//!   written once to Activity, ports only); until answered the log's port wins. "Keep" pins
//!   the Settings port for that log port; the commands change the prefs and signal a redial.
//! - **What the page shows** ([`DialView`]): the address dialled and where it came from, the
//!   launcher variable line, a warning when `GRPC_CLIENT_SERVER_EXTERNAL` is on, the Game.log
//!   notes (only while the game process is seen and has run a while, cleared on a
//!   connection), the sources a refusal tried, and the source whose passphrase worked.

use starorg_core::telemetry::discover::{
    self, AddrOrigin, Detected, DialTarget, LaunchVars, VarWhere,
};
use starorg_core::telemetry::{PassProblem, PassSource, passphrase_candidates};
use starorg_telemetry::client::{LoopbackAddr, Passphrase};
use starorg_telemetry::live::Notify;
use starorg_telemetry::live::{Dialer, PassTry};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What worked last for one channel (memory only, this app session).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Worked {
    pub port: Option<u16>,
    pub source: Option<PassSource>,
}

/// The connection the live loop found, for the action list and presses.
pub type Conn = Arc<Mutex<Option<(LoopbackAddr, Option<Passphrase>)>>>;

/// What the page shows about the dialling (no value of any passphrase, ever).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DialView {
    /// `127.0.0.1:2942` and where it came from.
    pub dialling: Option<(String, AddrOrigin)>,
    pub launcher_var: String,
    pub external_warning: Option<String>,
    pub notes: Vec<String>,
    /// The sources the last refusal tried, by name.
    pub refused_tried: Option<Vec<String>>,
    /// A source holds a value that cannot be sent, by name, with the reason.
    pub unusable: Vec<String>,
    /// The source whose passphrase the game took on the last connection, by name ("game
    /// profile"; "none needed" when the game asked for none). Answers which source the game
    /// honours.
    pub worked_with: Option<String>,
    /// `(log port, Settings port)`: the game's log names a port other than the one chosen in
    /// Settings and the user has not answered ([`discover::port_notice`]).
    pub port_notice: Option<(u16, u16)>,
}

/// What Settings says about the port, as the dialer follows it on every attempt (the commands
/// change it while a stream runs).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PortPrefs {
    /// `telemetry_port`.
    pub settings_port: u16,
    /// "Keep <Settings port>" was answered for this log port ([`starorg_core::telemetry::port_pin`]).
    pub kept_over: Option<u16>,
}

impl Default for PortPrefs {
    fn default() -> Self {
        Self {
            settings_port: starorg_core::telemetry::DEFAULT_PORT,
            kept_over: None,
        }
    }
}

/// The typed passphrase and the per-channel memory, shared by the host.
#[derive(Clone, Default)]
pub struct DialState {
    /// `(channel key, passphrase)`: typed on the page, for that channel only.
    typed: Arc<Mutex<Option<(String, Passphrase)>>>,
    /// The game took the typed passphrase (cleared with it): only then may "Remember" keep it.
    typed_taken: Arc<Mutex<bool>>,
    /// The typed passphrase was just taken: the backend saves it when "Remember" is on
    /// ([`DialState::take_typed_taken`]).
    taken_due: Arc<Mutex<bool>>,
    /// Remembered on this PC (opt-in), per channel key: the memory copy of [`remember`]'s
    /// store, loaded when a stream starts or a passphrase is saved.
    remembered: Arc<Mutex<HashMap<String, Passphrase>>>,
    worked: Arc<Mutex<HashMap<String, Worked>>>,
    prefs: Arc<Mutex<PortPrefs>>,
    /// Activity lines waiting for the backend (ports only, never a passphrase).
    log: Arc<Mutex<Vec<String>>>,
    /// `(channel, log port, Settings port)` mismatches already written to Activity.
    logged: Arc<Mutex<HashSet<(String, u16, u16)>>>,
}

impl std::fmt::Debug for DialState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("DialState(..)")
    }
}

impl DialState {
    /// Hold `pass` for `channel` (replacing any), or forget it (`None`).
    pub fn set_typed(&self, channel: &str, pass: Option<Passphrase>) {
        let mut t = lock(&self.typed);
        *t = pass.map(|p| (channel.to_owned(), p));
        self.untaken();
    }

    /// Forget the typed passphrase (Stop, another channel).
    pub fn clear_typed(&self) {
        let mut t = lock(&self.typed);
        *t = None;
        self.untaken();
    }

    fn untaken(&self) {
        *lock(&self.typed_taken) = false;
        *lock(&self.taken_due) = false;
    }

    /// The game took `pass`, typed for `channel` (the live loop's [`Dialer::worked`]; the mock,
    /// whose pretend game takes any, at once with `None`: the one held). Counts only while it is
    /// still the one held (a value typed over it since is not proven). Due for "Remember" the
    /// first time only.
    pub fn typed_taken(&self, channel: &str, pass: Option<&Passphrase>) {
        let t = lock(&self.typed);
        if t.as_ref()
            .is_some_and(|(c, p)| c == channel && pass.is_none_or(|q| q == p))
        {
            let mut taken = lock(&self.typed_taken);
            if !*taken {
                *taken = true;
                *lock(&self.taken_due) = true;
            }
        }
    }

    /// A typed passphrase was taken since the last call (once).
    pub fn take_typed_taken(&self) -> bool {
        std::mem::take(&mut *lock(&self.taken_due))
    }

    /// A typed passphrase is held for `channel`.
    pub fn has_typed(&self, channel: &str) -> bool {
        lock(&self.typed)
            .as_ref()
            .is_some_and(|(c, _)| c == channel)
    }

    /// Keep the typed passphrase only for `channel`.
    pub fn keep_typed_for(&self, channel: &str) {
        let mut t = lock(&self.typed);
        if t.as_ref().is_some_and(|(c, _)| c != channel) {
            *t = None;
            self.untaken();
        }
    }

    pub fn worked(&self, channel: &str) -> Worked {
        lock(&self.worked).get(channel).copied().unwrap_or_default()
    }

    /// Replace the memory copy of the remembered passphrases (after a load from the store).
    pub fn set_remembered(&self, all: HashMap<String, Passphrase>) {
        *lock(&self.remembered) = all;
    }

    /// Remember `pass` for `channel` in memory (the caller saved it to the store).
    pub fn put_remembered(&self, channel: &str, pass: Passphrase) {
        lock(&self.remembered).insert(channel.to_owned(), pass);
    }

    /// Forget the remembered passphrase of `channel` (`None`: all) in memory.
    pub fn forget_remembered(&self, channel: Option<&str>) {
        let mut r = lock(&self.remembered);
        match channel {
            Some(c) => {
                r.remove(c);
            }
            None => r.clear(),
        }
    }

    /// A remembered passphrase is held in memory for `channel`.
    pub fn has_remembered(&self, channel: &str) -> bool {
        lock(&self.remembered).contains_key(channel)
    }

    /// The typed passphrase of `channel` once the game took it, for "Remember": a value the
    /// game has not taken (a typo) is never kept on this PC.
    pub fn typed_taken_for(&self, channel: &str) -> Option<Passphrase> {
        let t = lock(&self.typed);
        t.as_ref()
            .filter(|(c, _)| c == channel && *lock(&self.typed_taken))
            .map(|(_, p)| p.clone())
    }

    pub fn prefs(&self) -> PortPrefs {
        *lock(&self.prefs)
    }

    /// What Settings says now (from the next attempt on).
    pub fn set_prefs(&self, p: PortPrefs) {
        *lock(&self.prefs) = p;
    }

    /// The Activity lines waiting (each mismatch once per channel and pair of ports).
    pub fn take_log(&self) -> Vec<String> {
        std::mem::take(&mut *lock(&self.log))
    }

    /// Note a mismatch for Activity, once per `(channel, log port, Settings port)`.
    fn note_mismatch(&self, channel: &str, log_port: u16, settings_port: u16) {
        if lock(&self.logged).insert((channel.to_owned(), log_port, settings_port)) {
            lock(&self.log).push(mismatch_line(log_port, settings_port));
        }
    }
}

/// The Activity line of a port mismatch: ports only.
pub fn mismatch_line(log_port: u16, settings_port: u16) -> String {
    format!(
        "Live telemetry: the game's log says it listens on port {log_port}, Settings says \
         {settings_port}. Using {log_port} until you choose on the Live telemetry page."
    )
}

/// The launcher variables a next launch would get, most specific first.
fn next_launch_vars(channel_dir: &std::path::Path) -> Vec<(VarWhere, LaunchVars)> {
    let mut out = Vec::new();
    for p in discover::launch_scripts(channel_dir) {
        if let Some(v) = discover::read_script_vars(&p) {
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            out.push((VarWhere::Script { name }, v));
        }
    }
    if let Some(v) = windows_user_vars() {
        out.push((VarWhere::WindowsUser, v));
    }
    let env: Vec<(&str, String)> = [
        discover::VAR_PORT,
        discover::VAR_ENABLED,
        discover::VAR_EXTERNAL,
    ]
    .into_iter()
    .filter_map(|n| std::env::var(n).ok().map(|v| (n, v)))
    .collect();
    out.push((
        VarWhere::AppEnv,
        LaunchVars::from_pairs(env.iter().map(|(k, v)| (*k, v.as_str()))),
    ));
    out
}

/// Windows: the launcher variables in the user environment (`HKCU\Environment`, read only;
/// never written). The values go through [`LaunchVars::from_pairs`], tested without a registry.
#[cfg(windows)]
fn windows_user_vars() -> Option<LaunchVars> {
    let key = windows_registry::CURRENT_USER.open("Environment").ok()?;
    let pairs: Vec<(&str, String)> = [
        discover::VAR_PORT,
        discover::VAR_ENABLED,
        discover::VAR_EXTERNAL,
    ]
    .into_iter()
    .filter_map(|n| key.get_string(n).ok().map(|v| (n, v)))
    .collect();
    Some(LaunchVars::from_pairs(
        pairs.iter().map(|(k, v)| (*k, v.as_str())),
    ))
}

#[cfg(not(windows))]
fn windows_user_vars() -> Option<LaunchVars> {
    None
}

/// The live loop's dialer for one channel.
pub struct GameDialer {
    pub channel_key: String,
    pub channel_name: String,
    pub channel_dir: PathBuf,
    pub state: DialState,
    pub view: Arc<Mutex<DialView>>,
    pub conn: Conn,
    /// Since when this channel's game process has been seen without a break.
    pub game_since: Mutex<Option<Instant>>,
    /// Signalled when the user changed where to dial ([`Dialer::redial`]).
    pub redial: Arc<Notify>,
}

impl GameDialer {
    /// Read the Game.log head and the launcher variables; update the view; the dial order.
    fn plan(&self) -> Vec<DialTarget> {
        let startup = discover::read_startup(&self.channel_dir);
        let log_vars = startup.as_ref().map(|s| s.env);
        let game = discover::game_process(&self.channel_name, &self.channel_dir);
        let game_up_s = {
            let mut since = lock(&self.game_since);
            if game.is_some() {
                Some(since.get_or_insert_with(Instant::now).elapsed().as_secs())
            } else {
                *since = None;
                None
            }
        };
        // The running game's own environment only when its log said nothing (Linux).
        let process = if log_vars.is_none_or(|v| v.is_empty()) {
            discover::game_process_vars(game.as_ref())
        } else {
            None
        };
        let detected = Detected::of(log_vars, process, next_launch_vars(&self.channel_dir));
        let worked = self.state.worked(&self.channel_key);
        let prefs = self.state.prefs();
        let order = discover::dial_order(&discover::inputs(
            startup.as_ref(),
            &detected,
            worked.port,
            prefs.settings_port,
            game.is_some(),
            prefs.kept_over,
        ));
        self.port_notice(discover::log_port(startup.as_ref()), game.is_some());
        let mut v = lock(&self.view);
        v.launcher_var = discover::launcher_line(&detected, order.first().map(|t| t.port));
        v.external_warning = discover::external_warning(&detected);
        v.notes = discover::startup_notes(startup.as_ref(), game_up_s);
        order
    }
}

impl GameDialer {
    /// The page's port notice and its Activity line (once), from the log's port and whether the
    /// game's process is seen ([`discover::port_notice`]).
    fn port_notice(&self, log_port: Option<u16>, game_seen: bool) {
        let prefs = self.state.prefs();
        let notice =
            discover::port_notice(log_port, prefs.settings_port, prefs.kept_over, game_seen);
        if let Some((l, s)) = notice {
            self.state.note_mismatch(&self.channel_key, l, s);
        }
        lock(&self.view).port_notice = notice;
    }
}

impl Dialer for GameDialer {
    fn targets(&self) -> Vec<DialTarget> {
        self.plan()
    }

    fn passphrases(&self) -> Vec<PassTry> {
        let prefer = self.state.worked(&self.channel_key).source;
        let read = passphrase_candidates(
            &self.channel_dir,
            prefer.filter(|s| !matches!(s, PassSource::Typed | PassSource::Remembered)),
        );
        let mut out: Vec<PassTry> = Vec::new();
        if let Some((c, p)) = lock(&self.state.typed).as_ref()
            && *c == self.channel_key
        {
            out.push(PassTry {
                source: PassSource::Typed,
                pass: p.clone(),
            });
        }
        // Right after a typed one: the one remembered on this PC (opt-in).
        if let Some(p) = lock(&self.state.remembered).get(&self.channel_key)
            && !out.iter().any(|t| t.pass == *p)
        {
            out.push(PassTry {
                source: PassSource::Remembered,
                pass: p.clone(),
            });
        }
        for c in read.candidates {
            // Checked by the reader already; parse cannot refuse it.
            if let Ok(pass) = Passphrase::parse(&c.value)
                && !out.iter().any(|t| t.pass == pass)
            {
                out.push(PassTry {
                    source: c.source,
                    pass,
                });
            }
        }
        lock(&self.view).unusable = read
            .unusable
            .iter()
            .map(|(s, p): &(PassSource, PassProblem)| format!("{}: {p}", s.label()))
            .collect();
        out
    }

    fn dialling(&self, t: &DialTarget) {
        lock(&self.view).dialling = Some((
            LoopbackAddr::new(&t.host, t.port)
                .map(|a| a.to_string())
                .unwrap_or_else(|_| format!("127.0.0.1:{}", t.port)),
            t.origin,
        ));
    }

    fn worked(&self, t: &DialTarget, addr: LoopbackAddr, pass: Option<&PassTry>) {
        if pass.is_some_and(|p| p.source == PassSource::Typed) {
            self.state
                .typed_taken(&self.channel_key, pass.map(|p| &p.pass));
        }
        lock(&self.state.worked).insert(
            self.channel_key.clone(),
            Worked {
                port: Some(t.port),
                source: pass.map(|p| p.source),
            },
        );
        *lock(&self.conn) = Some((addr, pass.map(|p| p.pass.clone())));
        let mut v = lock(&self.view);
        v.refused_tried = None;
        // It answers: whatever the log head said about a missing service no longer applies.
        v.notes.clear();
        v.worked_with = Some(pass.map_or("none needed", |p| p.source.label()).to_owned());
        v.dialling = Some((addr.to_string(), t.origin));
    }

    fn refused(&self, _t: &DialTarget, tried: &[PassSource]) {
        *lock(&self.conn) = None;
        let mut v = lock(&self.view);
        v.refused_tried = Some(tried.iter().map(|s| s.label().to_owned()).collect());
        v.worked_with = None;
    }

    fn redial(&self) -> Option<Arc<Notify>> {
        Some(self.redial.clone())
    }
}

/// "Remember passphrase on this PC" (opt-in, off by default): typed passphrases kept per
/// channel in the app's token store ([`crate::tokens::Slot::TelemetryPassphrase`]: the OS
/// keyring, or the owner-only file in the app's config folder when the keyring cannot be
/// used). One entry holds every remembered channel. Nothing here logs, formats or returns a
/// value: errors are fixed words or the store's own (which names no secret), and `Debug` of
/// [`Stored`] is redacted.
pub mod remember {
    use crate::contract::types::TokenStoreKind;
    use crate::tokens::{DeleteError, Slot, TokenStore};
    use serde::{Deserialize, Serialize};
    use starorg_telemetry::client::Passphrase;
    use std::collections::{BTreeMap, HashMap};

    pub const SLOT: Slot = Slot::TelemetryPassphrase;

    /// What the store holds: `{"channels": {"<channel key>": "<passphrase>"}}`.
    #[derive(Default, Serialize, Deserialize)]
    struct Stored {
        channels: BTreeMap<String, String>,
    }

    impl std::fmt::Debug for Stored {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "Stored({} channels, ..)", self.channels.len())
        }
    }

    const UNREADABLE: &str = "the remembered passphrase could not be read";

    fn read(store: &dyn TokenStore) -> Result<(Stored, Option<TokenStoreKind>), String> {
        match store.get(SLOT)? {
            None => Ok((Stored::default(), None)),
            Some((text, kind)) => serde_json::from_str::<Stored>(&text)
                .map(|s| (s, Some(kind)))
                .map_err(|_| UNREADABLE.to_owned()),
        }
    }

    fn write(store: &dyn TokenStore, s: &Stored) -> Result<TokenStoreKind, String> {
        let text = serde_json::to_string(s).map_err(|_| UNREADABLE.to_owned())?;
        store.set(SLOT, &text)
    }

    /// Every remembered passphrase (a value the game could not take is skipped) and where they
    /// are kept (`None`: nothing stored).
    pub fn load(
        store: &dyn TokenStore,
    ) -> Result<(HashMap<String, Passphrase>, Option<TokenStoreKind>), String> {
        let (s, kind) = read(store)?;
        let all = s
            .channels
            .iter()
            .filter_map(|(c, v)| Some((c.clone(), Passphrase::new(v)?)))
            .collect();
        Ok((all, kind))
    }

    /// Keep `pass` for `channel` (replacing that channel's); returns where it went.
    pub fn save(
        store: &dyn TokenStore,
        channel: &str,
        pass: &Passphrase,
    ) -> Result<TokenStoreKind, String> {
        // An unreadable entry is replaced rather than refusing to remember anything again.
        let mut s = read(store).map(|(s, _)| s).unwrap_or_default();
        s.channels.insert(
            channel.to_owned(),
            pass.reveal_for_secret_store().to_owned(),
        );
        write(store, &s)
    }

    /// Forget `channel`'s (`None`: every one). The entry goes from every place it could be
    /// once none is left.
    pub fn forget(store: &dyn TokenStore, channel: Option<&str>) -> Result<(), DeleteError> {
        if let Some(c) = channel
            && let Ok((mut s, _)) = read(store)
        {
            s.channels.remove(c);
            if !s.channels.is_empty() {
                return write(store, &s).map(|_| ()).map_err(DeleteError::from);
            }
        }
        store.delete(SLOT)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dialer(dir: &std::path::Path) -> GameDialer {
        GameDialer {
            channel_key: "live inst/PTU".into(),
            channel_name: "PTU".into(),
            channel_dir: dir.to_path_buf(),
            state: {
                let s = DialState::default();
                s.set_prefs(PortPrefs {
                    settings_port: 50051,
                    kept_over: None,
                });
                s
            },
            view: Arc::default(),
            conn: Arc::default(),
            game_since: Mutex::default(),
            redial: Arc::default(),
        }
    }

    #[test]
    fn typed_first_then_files_and_never_a_value_in_the_view() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join("USER.cfg"),
            "server.game.telemetry.passphrase = file-secret\n",
        )
        .unwrap();
        let d = dialer(tmp.path());
        let names = |d: &GameDialer| -> Vec<PassSource> {
            d.passphrases().iter().map(|p| p.source).collect()
        };
        assert_eq!(names(&d), [PassSource::UserCfg]);
        d.state
            .set_typed("live inst/PTU", Passphrase::new("typed-secret"));
        assert_eq!(names(&d), [PassSource::Typed, PassSource::UserCfg]);
        assert!(d.state.has_typed("live inst/PTU"));
        // Another channel's typed one is not used, and a channel change forgets it.
        d.state.keep_typed_for("live inst/LIVE");
        assert!(!d.state.has_typed("live inst/PTU"));
        assert_eq!(names(&d), [PassSource::UserCfg]);
        // The view never holds a value.
        let v = format!("{:?}", lock(&d.view));
        assert!(!v.contains("secret"), "{v}");
    }

    #[test]
    fn a_remembered_one_comes_right_after_a_typed_one() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join("USER.cfg"),
            "server.game.telemetry.passphrase = file-secret\n",
        )
        .unwrap();
        let d = dialer(tmp.path());
        let names = |d: &GameDialer| -> Vec<PassSource> {
            d.passphrases().iter().map(|p| p.source).collect()
        };
        d.state
            .put_remembered("live inst/PTU", Passphrase::new("kept-secret").unwrap());
        assert_eq!(names(&d), [PassSource::Remembered, PassSource::UserCfg]);
        d.state
            .set_typed("live inst/PTU", Passphrase::new("typed-secret"));
        assert_eq!(
            names(&d),
            [
                PassSource::Typed,
                PassSource::Remembered,
                PassSource::UserCfg
            ]
        );
        // The same value typed again is tried once.
        d.state
            .set_typed("live inst/PTU", Passphrase::new("kept-secret"));
        assert_eq!(names(&d), [PassSource::Typed, PassSource::UserCfg]);
        // Another channel's is never used.
        d.state.clear_typed();
        d.state.forget_remembered(None);
        d.state
            .put_remembered("live inst/LIVE", Passphrase::new("kept-secret").unwrap());
        assert_eq!(names(&d), [PassSource::UserCfg]);
        assert!(!format!("{:?}", d.state).contains("secret"));
    }

    #[test]
    fn the_store_keeps_one_entry_per_channel_and_forgets_it_everywhere() {
        use crate::tokens::{KeyringOrFile, StandIn, TokenStore};
        let t = tempfile::tempdir().unwrap();
        // No keyring service on this system: the owner-only file, and the caller is told so.
        let s = KeyringOrFile::with_keyring(t.path().join("tok"), StandIn::new(false, false));
        let a = Passphrase::new("alpha-secret").unwrap();
        let b = Passphrase::new("beta-secret").unwrap();
        assert_eq!(
            remember::save(&s, "live i/LIVE", &a).unwrap(),
            crate::contract::types::TokenStoreKind::File
        );
        remember::save(&s, "live i/PTU", &b).unwrap();
        let (all, kind) = remember::load(&s).unwrap();
        assert_eq!(kind, Some(crate::contract::types::TokenStoreKind::File));
        assert_eq!(all.get("live i/LIVE"), Some(&a));
        assert_eq!(all.get("live i/PTU"), Some(&b));
        assert!(!format!("{all:?}").contains("secret"));
        // One channel forgotten: the other stays.
        remember::forget(&s, Some("live i/LIVE")).unwrap();
        let (all, _) = remember::load(&s).unwrap();
        assert!(!all.contains_key("live i/LIVE") && all.contains_key("live i/PTU"));
        // The last one forgotten: the entry is gone, file included.
        remember::forget(&s, Some("live i/PTU")).unwrap();
        assert!(!s.file_path(remember::SLOT).exists());
        assert_eq!(remember::load(&s).unwrap().1, None);
        // With a keyring: kept there, no file copy; "forget all" empties it.
        let k = KeyringOrFile::with_keyring(t.path().join("tok2"), StandIn::new(true, false));
        assert_eq!(
            remember::save(&k, "live i/LIVE", &a).unwrap(),
            crate::contract::types::TokenStoreKind::Keyring
        );
        assert!(!k.file_path(remember::SLOT).exists());
        remember::forget(&k, None).unwrap();
        assert_eq!(k.get(remember::SLOT).unwrap(), None);
        // A keyring that refuses the delete: an error naming the place, never a value.
        let locked = StandIn::new(true, true);
        let l = KeyringOrFile::with_keyring(t.path().join("tok3"), locked);
        remember::save(&l, "live i/LIVE", &a).unwrap();
        let e = remember::forget(&l, None).unwrap_err();
        assert_eq!(e.kept_in, crate::tokens::KeptIn::Keyring);
        assert!(!e.to_string().contains("secret"), "{e}");
        // A keyring that will not take the rewritten entry: forgetting one channel never leaves
        // the older entry (with that channel) in the keyring to be read again, and a new
        // passphrase is never hidden behind it.
        use crate::tokens::Writes;
        for (refuse_delete, w) in [
            (false, Writes::Refuse),
            (false, Writes::Drop),
            (true, Writes::Refuse),
            (true, Writes::Drop),
        ] {
            let k = StandIn::new(true, refuse_delete);
            let s = KeyringOrFile::with_keyring(
                t.path().join(format!("tok-{refuse_delete}-{w:?}")),
                k.clone(),
            );
            remember::save(&s, "live i/LIVE", &a).unwrap();
            remember::save(&s, "live i/PTU", &b).unwrap();
            k.writes(w);
            let gone = remember::forget(&s, Some("live i/LIVE"));
            let (all, _) = remember::load(&s).unwrap();
            if refuse_delete {
                // Nothing could change: said so, and the store is as it was.
                let e = gone.unwrap_err();
                assert!(!e.to_string().contains("secret"), "{e}");
                assert!(all.contains_key("live i/LIVE"));
            } else {
                gone.unwrap();
                assert!(
                    !all.contains_key("live i/LIVE"),
                    "{w:?}: forgotten one read again"
                );
                assert_eq!(all.get("live i/PTU"), Some(&b));
                let c = Passphrase::new("gamma-secret").unwrap();
                assert_eq!(
                    remember::save(&s, "live i/PTU", &c).unwrap(),
                    crate::contract::types::TokenStoreKind::File
                );
                assert_eq!(remember::load(&s).unwrap().0.get("live i/PTU"), Some(&c));
            }
        }
        // An unreadable entry: a fixed message, never its content.
        let m = crate::tokens::MemoryStore::default();
        m.set(remember::SLOT, "not json alpha-secret").unwrap();
        let e = remember::load(&m).unwrap_err();
        assert!(!e.contains("secret"), "{e}");
        // ... and saving replaces it.
        remember::save(&m, "live i/LIVE", &a).unwrap();
        assert_eq!(remember::load(&m).unwrap().0.len(), 1);
    }

    #[test]
    fn a_typed_passphrase_counts_for_remember_only_once_the_game_took_it() {
        let tmp = tempfile::tempdir().unwrap();
        let d = dialer(tmp.path());
        let key = "live inst/PTU";
        let typo = Passphrase::new("typo-secret").unwrap();
        d.state.set_typed(key, Some(typo.clone()));
        assert_eq!(
            d.state.typed_taken_for(key),
            None,
            "kept before the game took it"
        );
        assert!(!d.state.take_typed_taken());
        let t = d.targets();
        let addr = LoopbackAddr::localhost(t[0].port).unwrap();
        // Another source worked: the typed one is still not proven.
        let other = PassTry {
            source: PassSource::UserCfg,
            pass: Passphrase::new("file-secret").unwrap(),
        };
        d.worked(&t[0], addr, Some(&other));
        assert_eq!(d.state.typed_taken_for(key), None);
        // The game took the typed one: due once, held until it changes.
        let typed = PassTry {
            source: PassSource::Typed,
            pass: typo.clone(),
        };
        d.worked(&t[0], addr, Some(&typed));
        assert_eq!(d.state.typed_taken_for(key), Some(typo.clone()));
        assert!(d.state.take_typed_taken());
        d.worked(&t[0], addr, Some(&typed));
        assert!(!d.state.take_typed_taken(), "due again on a reconnect");
        assert_eq!(d.state.typed_taken_for("live inst/LIVE"), None);
        // A new value, or Stop: not taken again until the game says so.
        d.state.set_typed(key, Passphrase::new("other-secret"));
        assert_eq!(d.state.typed_taken_for(key), None);
        d.worked(&t[0], addr, Some(&typed));
        assert_eq!(
            d.state.typed_taken_for(key),
            None,
            "an older value proves nothing"
        );
        d.state.clear_typed();
        assert_eq!(d.state.typed_taken_for(key), None);
        assert!(!d.state.take_typed_taken());
    }

    #[test]
    fn a_settings_port_the_log_disagrees_with_is_asked_about_once() {
        let tmp = tempfile::tempdir().unwrap();
        let d = dialer(tmp.path());
        std::fs::write(
            tmp.path().join("Game.log"),
            "<t> [Notice] <GRPC Server> Services configured: 1 [Team_X][gRPC]\n<t>    [sc.game.telemetry.v1.GameTelemetryService]: 127.0.0.1:40100 [Insecure]\n",
        )
        .unwrap();
        // The legacy 50051 stored by the app: no notice, nothing in Activity.
        d.targets();
        assert_eq!(lock(&d.view).port_notice, None);
        assert!(d.state.take_log().is_empty());
        // A chosen port, but no game process seen (this Game.log was left behind): the log
        // still wins as an unproven address, and no notice ("Use" would save a dead port).
        d.state.set_prefs(PortPrefs {
            settings_port: 2950,
            kept_over: None,
        });
        let t = d.targets();
        assert_eq!((t[0].port, t[0].proven), (40100, false));
        assert_eq!(lock(&d.view).port_notice, None);
        assert!(d.state.take_log().is_empty());
        // The game seen: the notice, one Activity line (ports only).
        d.port_notice(Some(40100), true);
        assert_eq!(lock(&d.view).port_notice, Some((40100, 2950)));
        d.port_notice(Some(40100), true);
        let log = d.state.take_log();
        assert_eq!(log, [mismatch_line(40100, 2950)]);
        assert!(log[0].contains("40100") && log[0].contains("2950"));
        // "Keep 2950": dials 2950 only; no notice.
        d.state.set_prefs(PortPrefs {
            settings_port: 2950,
            kept_over: Some(40100),
        });
        let t = d.targets();
        assert_eq!((t.len(), t[0].port, t[0].proven), (1, 2950, false));
        d.port_notice(Some(40100), true);
        assert_eq!(lock(&d.view).port_notice, None);
        assert!(d.state.take_log().is_empty());
        assert!(d.redial().is_some());
    }

    #[test]
    fn the_view_follows_the_game_log_and_what_worked() {
        let tmp = tempfile::tempdir().unwrap();
        let d = dialer(tmp.path());
        // No Game.log: the game's ports, 50051 last; the launcher line says "not set" (unless
        // the shell running the tests exports the variable itself).
        let t = d.targets();
        let env_set = std::env::var_os(discover::VAR_PORT).is_some();
        if !env_set {
            assert_eq!(t[0].port, 2942);
            assert!(
                lock(&d.view)
                    .launcher_var
                    .contains("not set (game default 2942)")
            );
        }
        assert_eq!(t.last().unwrap().port, 50051);
        // A port that worked goes first next time.
        let addr = LoopbackAddr::localhost(2944).unwrap();
        d.worked(&t[2], addr, None);
        assert_eq!(d.targets()[0].port, 2944);
        // The game's own line: that address only.
        std::fs::write(
            tmp.path().join("Game.log"),
            "<t> [Env Var  ] GRPC_CLIENT_SERVER_PORT=40100\n<t> [Notice] <GRPC Server> Services configured: 1 [Team_X][gRPC]\n<t>    [sc.game.telemetry.v1.GameTelemetryService]: 127.0.0.1:40100 [Insecure]\n",
        )
        .unwrap();
        let t = d.targets();
        assert_eq!(
            (t.len(), t[0].port, t[0].origin),
            (1, 40100, AddrOrigin::GameLog)
        );
        assert_eq!(
            lock(&d.view).launcher_var,
            "Launcher port variable: set to 40100 (seen in the game's log)."
        );
        d.refused(&t[0], &[PassSource::UserCfg, PassSource::Profile]);
        assert_eq!(
            lock(&d.view).refused_tried,
            Some(vec!["USER.cfg".to_owned(), "game profile".to_owned()])
        );
        assert!(lock(&d.conn).is_none());
        // A connection names the source that worked (by name) and drops the log notes.
        lock(&d.view).notes = vec!["no service yet".into()];
        let pass = PassTry {
            source: PassSource::Profile,
            pass: Passphrase::new("profile-secret").unwrap(),
        };
        d.worked(&t[0], LoopbackAddr::localhost(40100).unwrap(), Some(&pass));
        let v = lock(&d.view).clone();
        assert_eq!(v.worked_with.as_deref(), Some("game profile"));
        assert!(v.notes.is_empty() && v.refused_tried.is_none());
        assert!(!format!("{v:?}").contains("secret"));
    }
}
