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
//!   a channel change), then USER.cfg's readings and the game profile's, the source that
//!   worked last first. Never logged, never in a status, event, file or the relay: the page
//!   only ever sees the source names.
//! - **What the page shows** ([`DialView`]): the address dialled and where it came from, the
//!   launcher variable line, a warning when `GRPC_CLIENT_SERVER_EXTERNAL` is on, the Game.log
//!   notes (only while the game process is seen and has run a while, cleared on a
//!   connection), the sources a refusal tried, and the source whose passphrase worked.

use starorg_core::telemetry::discover::{
    self, AddrOrigin, Detected, DialTarget, LaunchVars, VarWhere,
};
use starorg_core::telemetry::{PassProblem, PassSource, passphrase_candidates};
use starorg_telemetry::client::{LoopbackAddr, Passphrase};
use starorg_telemetry::live::{Dialer, PassTry};
use std::collections::HashMap;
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
}

/// The typed passphrase and the per-channel memory, shared by the host.
#[derive(Clone, Default)]
pub struct DialState {
    /// `(channel key, passphrase)`: typed on the page, for that channel only.
    typed: Arc<Mutex<Option<(String, Passphrase)>>>,
    worked: Arc<Mutex<HashMap<String, Worked>>>,
}

impl DialState {
    /// Hold `pass` for `channel` (replacing any), or forget it (`None`).
    pub fn set_typed(&self, channel: &str, pass: Option<Passphrase>) {
        *lock(&self.typed) = pass.map(|p| (channel.to_owned(), p));
    }

    /// Forget the typed passphrase (Stop, another channel).
    pub fn clear_typed(&self) {
        *lock(&self.typed) = None;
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
        }
    }

    pub fn worked(&self, channel: &str) -> Worked {
        lock(&self.worked).get(channel).copied().unwrap_or_default()
    }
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
    pub settings_port: u16,
    pub state: DialState,
    pub view: Arc<Mutex<DialView>>,
    pub conn: Conn,
    /// Since when this channel's game process has been seen without a break.
    pub game_since: Mutex<Option<Instant>>,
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
        let order = discover::dial_order(&discover::inputs(
            startup.as_ref(),
            &detected,
            worked.port,
            self.settings_port,
            game.is_some(),
        ));
        let mut v = lock(&self.view);
        v.launcher_var = discover::launcher_line(&detected, order.first().map(|t| t.port));
        v.external_warning = discover::external_warning(&detected);
        v.notes = discover::startup_notes(startup.as_ref(), game_up_s);
        order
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
            prefer.filter(|s| *s != PassSource::Typed),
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
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dialer(dir: &std::path::Path) -> GameDialer {
        GameDialer {
            channel_key: "live inst/PTU".into(),
            channel_name: "PTU".into(),
            channel_dir: dir.to_path_buf(),
            settings_port: 50051,
            state: DialState::default(),
            view: Arc::default(),
            conn: Arc::default(),
            game_since: Mutex::default(),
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
