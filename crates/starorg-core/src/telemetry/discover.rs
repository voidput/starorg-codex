//! Where the game's telemetry service listens, and whether the launcher port variable
//! (`GRPC_CLIENT_SERVER_PORT`) is set. Read only; nothing here is stored.
//!
//! - **The game's own word first.** At start the game writes the address it serves on into
//!   the channel's `Game.log` (a `[sc.game.telemetry.v1.GameTelemetryService]: <host>:<port>`
//!   line under `<GRPC Server> Services configured`), and echoes the launcher variables and
//!   USER.cfg lines it received (`[Env Var  ] NAME=value`, `[User CFG ] name=value`). Only the
//!   head of the *current* `Game.log` is read ([`HEAD_MAX`]), never `logbackups/`, and only
//!   those lines are kept, parsed ([`Startup`]). The lines are matched anchored (the tag right
//!   after the `<timestamp>`), and only the first address line after the `Services
//!   configured` header counts; parsing stops there, so a later line that merely quotes the
//!   shape cannot move the dial.
//! - **Then the launcher variable** the running game got: the log echo, else (Linux only) the
//!   game process's own environment (`/proc/<pid>/environ`, our own user's process). What a
//!   *next* launch would get is a weaker hint: an `export GRPC_CLIENT_SERVER_PORT=` line in the
//!   Linux launch scripts, the Windows user environment, or this app's own environment.
//! - **Loopback only.** An address that is not this PC's (`0.0.0.0`, a LAN address) is refused
//!   and reported; the dial order never contains it.
//!
//! [`dial_order`] turns that into the ports to try, best first.

use super::{DEFAULT_PORT, GAME_PORTS, LEGACY_PORT, MIN_PORT, port_is_choice};
use serde::Serialize;
use std::net::IpAddr;
use std::path::{Path, PathBuf};

/// Bytes read from the head of `Game.log` at most: the startup block is near the top.
pub const HEAD_MAX: u64 = 1 << 20;
/// Bytes read from a launch script at most.
const SCRIPT_MAX: u64 = 256 << 10;

pub const VAR_PORT: &str = "GRPC_CLIENT_SERVER_PORT";
pub const VAR_ENABLED: &str = "GRPC_CLIENT_SERVER_ENABLED";
pub const VAR_EXTERNAL: &str = "GRPC_CLIENT_SERVER_EXTERNAL";
const SERVICE_TAG: &str = "[sc.game.telemetry.v1.GameTelemetryService]:";

/// Where a port to dial came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AddrOrigin {
    /// The address line of the current Game.log: the game itself says it listens there.
    GameLog,
    /// The launcher port variable the running game received.
    LauncherVar,
    /// The port that worked last for this channel (memory only).
    LastWorked,
    /// `telemetry_port` in Settings, when it is not one of the game's or legacy ports.
    Settings,
    /// The game's own default port or one of the next three.
    Default,
    /// A launcher port variable set for the next launch (launch script, user environment).
    LaunchSetup,
    /// The port of this app's earlier setup help.
    Legacy,
}

impl AddrOrigin {
    /// Plain words for the page: "127.0.0.1:2942 (<label>)".
    pub fn label(self) -> &'static str {
        match self {
            Self::GameLog => "from the game's log",
            Self::LauncherVar => "from the launcher port variable",
            Self::LastWorked => "the port that worked last",
            Self::Settings => "from Settings",
            Self::Default => "the game's default",
            Self::LaunchSetup => "from your launch setup",
            Self::Legacy => "this app's earlier default",
        }
    }
}

/// A port variable's value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "port", rename_all = "snake_case")]
pub enum PortValue {
    Port(u16),
    /// Not a number, or outside 1024 to 65535: ignored.
    Invalid,
}

impl PortValue {
    pub fn of(v: &str) -> Self {
        let v = v.trim().trim_matches(|c| c == '"' || c == '\'');
        match v.parse::<u16>() {
            Ok(p) if p >= MIN_PORT => Self::Port(p),
            _ => Self::Invalid,
        }
    }

    pub fn port(self) -> Option<u16> {
        match self {
            Self::Port(p) => Some(p),
            Self::Invalid => None,
        }
    }
}

fn truthy(v: &str) -> bool {
    let v = v.trim().trim_matches(|c| c == '"' || c == '\'');
    ["1", "true", "yes", "on"]
        .iter()
        .any(|t| v.eq_ignore_ascii_case(t))
}

/// The three launcher variables, from wherever they were seen.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct LaunchVars {
    pub port: Option<PortValue>,
    pub enabled: Option<bool>,
    pub external: Option<bool>,
}

impl LaunchVars {
    /// From `NAME=value` pairs; a later pair wins (as a shell or the OS would).
    pub fn from_pairs<'a>(pairs: impl IntoIterator<Item = (&'a str, &'a str)>) -> Self {
        let mut out = Self::default();
        for (k, v) in pairs {
            match k.trim() {
                VAR_PORT => out.port = Some(PortValue::of(v)),
                VAR_ENABLED => out.enabled = Some(truthy(v)),
                VAR_EXTERNAL => out.external = Some(truthy(v)),
                _ => {}
            }
        }
        out
    }

    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// The game's telemetry address line, as the log gives it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ServiceAddr {
    /// A loopback host (`127.0.0.1`, `::1`, `localhost`) and a port of 1024 to 65535.
    Loopback { host: String, port: u16 },
    /// Any other host (`0.0.0.0`, a LAN address): refused, never dialled.
    NotLoopback { host: String },
    /// A port that is not one: refused.
    BadPort,
}

/// What the head of the current `Game.log` says about the telemetry service. Only these
/// parsed facts are kept, never a line.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Startup {
    /// The last address line of the service.
    pub service: Option<ServiceAddr>,
    /// The launcher variables the game echoed (`[Env Var  ] NAME=value`).
    pub env: LaunchVars,
    /// `[User CFG ] server.game.telemetry.enabled=...` echoed (its truth value).
    pub cfg_enabled: Option<bool>,
}

pub fn is_loopback_host(host: &str) -> bool {
    let h = host.trim();
    let h = h
        .strip_prefix('[')
        .and_then(|h| h.strip_suffix(']'))
        .unwrap_or(h);
    h.eq_ignore_ascii_case("localhost")
        || h.parse::<IpAddr>()
            .is_ok_and(|ip| ip.to_canonical().is_loopback())
}

/// A line without its leading `<timestamp>` and the whitespace around it.
fn body(line: &str) -> &str {
    let l = line.trim_start();
    match l.strip_prefix('<').and_then(|r| r.split_once('>')) {
        Some((_, rest)) => rest.trim_start(),
        None => l,
    }
}

/// `[<tag>] rest` right after the timestamp: `rest`, trimmed.
fn bracketed<'a>(line: &'a str, tag: &str) -> Option<&'a str> {
    let rest = body(line).strip_prefix(&format!("[{tag}"))?;
    // `[Env Var  ]`: padding spaces up to the bracket, nothing else.
    let close = rest.find(']')?;
    rest[..close]
        .trim()
        .is_empty()
        .then(|| rest[close + 1..].trim())
}

/// Parse the startup block of a Game.log (its head).
pub fn parse_startup(text: &str) -> Startup {
    let mut out = Startup::default();
    let mut env: Vec<(String, String)> = Vec::new();
    let mut configured = false;
    for line in text.lines() {
        let b = body(line);
        if b.strip_prefix("[Notice]")
            .unwrap_or(b)
            .trim_start()
            .starts_with("<GRPC Server> Services configured")
        {
            configured = true;
        } else if let Some(rest) = b.strip_prefix(SERVICE_TAG) {
            if !configured {
                continue;
            }
            let addr = rest.split_whitespace().next().unwrap_or("");
            out.service = Some(match addr.rsplit_once(':') {
                Some((host, port)) => {
                    if !is_loopback_host(host) {
                        ServiceAddr::NotLoopback {
                            host: host.to_owned(),
                        }
                    } else {
                        match PortValue::of(port) {
                            PortValue::Port(port) => ServiceAddr::Loopback {
                                host: host.to_owned(),
                                port,
                            },
                            PortValue::Invalid => ServiceAddr::BadPort,
                        }
                    }
                }
                None => ServiceAddr::BadPort,
            });
            // The first address after the header ends the startup block.
            break;
        } else if let Some(kv) = bracketed(line, "Env Var") {
            if let Some((k, v)) = kv.split_once('=')
                && k.trim().starts_with("GRPC_CLIENT_SERVER_")
            {
                env.push((k.trim().to_owned(), v.trim().to_owned()));
            }
        } else if let Some(kv) = bracketed(line, "User CFG")
            && let Some((k, v)) = kv.split_once('=')
            && k.trim()
                .eq_ignore_ascii_case(crate::usercfg::TELEMETRY.name)
        {
            out.cfg_enabled = Some(truthy(v));
        }
    }
    out.env = LaunchVars::from_pairs(env.iter().map(|(k, v)| (k.as_str(), v.as_str())));
    out
}

/// The startup block of the channel's current `Game.log` (`None`: no Game.log). Reads at most
/// [`HEAD_MAX`] bytes from its start; `logbackups/` is never looked at.
pub fn read_startup(channel_dir: &Path) -> Option<Startup> {
    use std::io::Read;
    let p = crate::paths::find_existing_ci(channel_dir, &["Game.log"])
        .ok()
        .flatten()?;
    if !p.is_file() {
        return None;
    }
    let mut buf = Vec::new();
    std::fs::File::open(&p)
        .ok()?
        .take(HEAD_MAX)
        .read_to_end(&mut buf)
        .ok()?;
    Some(parse_startup(&String::from_utf8_lossy(&buf)))
}

/// The launcher variables in a NUL-separated environment block (`/proc/<pid>/environ`).
pub fn environ_vars(blob: &[u8]) -> LaunchVars {
    let pairs: Vec<(String, String)> = blob
        .split(|&b| b == 0)
        .filter_map(|kv| {
            let s = std::str::from_utf8(kv).ok()?;
            let (k, v) = s.split_once('=')?;
            Some((k.to_owned(), v.to_owned()))
        })
        .collect();
    LaunchVars::from_pairs(pairs.iter().map(|(k, v)| (k.as_str(), v.as_str())))
}

/// The launcher variables a shell script sets (`export NAME=value` or `NAME=value` lines;
/// commented lines skipped; the last one wins).
pub fn script_vars(text: &str) -> LaunchVars {
    let pairs: Vec<(&str, &str)> = text
        .lines()
        .filter_map(|l| {
            let l = l.trim();
            if l.starts_with('#') {
                return None;
            }
            let l = l.strip_prefix("export ").map_or(l, str::trim_start);
            let (k, v) = l.split_once('=')?;
            if k.contains(char::is_whitespace) {
                return None;
            }
            // `VAR=1 # note` / `VAR="1"`.
            let v = v.split(" #").next().unwrap_or(v).trim();
            Some((k, v))
        })
        .collect();
    LaunchVars::from_pairs(pairs)
}

/// The launch scripts the app knows of for a channel (Linux): `sc-launch.sh`
/// and the pre-launch hook in the channel's Wine prefix. Only those that exist.
pub fn launch_scripts(channel_dir: &Path) -> Vec<PathBuf> {
    let Some(prefix) = crate::running::enclosing_prefix(channel_dir) else {
        return Vec::new();
    };
    ["sc-launch.sh", crate::hooks::Kind::Prelaunch.script_name()]
        .iter()
        .map(|n| prefix.join(n))
        .filter(|p| p.is_file())
        .collect()
}

/// Read one launch script (read only, bounded).
pub fn read_script_vars(path: &Path) -> Option<LaunchVars> {
    let b = crate::fsutil::read_limited(path, SCRIPT_MAX)
        .ok()
        .flatten()?;
    Some(script_vars(&String::from_utf8_lossy(&b)))
}

/// This channel's running game process, if the OS lets us see it
/// ([`crate::running::game_running`]).
pub fn game_process(channel: &str, channel_dir: &Path) -> Option<crate::running::Seen> {
    let prefix = crate::running::enclosing_prefix(channel_dir);
    crate::running::game_running(prefix.as_deref(), channel, channel_dir)
}

/// Linux: the launcher variables of the running game process (from [`game_process`]), from
/// its own environment (`/proc/<pid>/environ`, readable for our own user's processes). `None`
/// elsewhere, or when no game runs or the block cannot be read.
pub fn game_process_vars(seen: Option<&crate::running::Seen>) -> Option<LaunchVars> {
    #[cfg(target_os = "linux")]
    {
        let blob = std::fs::read(format!("/proc/{}/environ", seen?.pid)).ok()?;
        Some(environ_vars(&blob))
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = seen;
        None
    }
}

/// Where a launcher variable was seen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum VarWhere {
    /// The running game's own startup echo in Game.log.
    GameLog,
    /// The running game process's environment (Linux).
    GameProcess,
    /// A launch script, by file name.
    Script { name: String },
    /// The Windows user environment (`HKCU\Environment`).
    WindowsUser,
    /// The environment this app was started from.
    AppEnv,
}

impl VarWhere {
    /// Whether the running game got it (else it counts from the next start).
    pub fn running(&self) -> bool {
        matches!(self, Self::GameLog | Self::GameProcess)
    }
}

/// The launcher variables found, the running game's first.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Detected {
    /// What the running game received (Game.log echo, else its process environment).
    pub running: Option<(VarWhere, LaunchVars)>,
    /// What a next launch would get (first found: launch scripts, user environment, app env).
    pub next: Option<(VarWhere, LaunchVars)>,
}

impl Detected {
    /// Build from the sources, most trustworthy first; empty sources are skipped.
    pub fn of(
        log: Option<LaunchVars>,
        process: Option<LaunchVars>,
        next: impl IntoIterator<Item = (VarWhere, LaunchVars)>,
    ) -> Self {
        let running = log
            .filter(|v| !v.is_empty())
            .map(|v| (VarWhere::GameLog, v))
            .or_else(|| {
                process
                    .filter(|v| !v.is_empty())
                    .map(|v| (VarWhere::GameProcess, v))
            });
        let next = next.into_iter().find(|(_, v)| !v.is_empty());
        Self { running, next }
    }

    /// The running game's port variable, when valid.
    pub fn running_port(&self) -> Option<u16> {
        self.running.as_ref()?.1.port?.port()
    }

    /// The next launch's port variable, when valid.
    pub fn next_port(&self) -> Option<u16> {
        self.next.as_ref()?.1.port?.port()
    }

    /// Where `GRPC_CLIENT_SERVER_EXTERNAL` is on, if anywhere.
    pub fn external_on(&self) -> Option<&VarWhere> {
        [&self.running, &self.next]
            .into_iter()
            .flatten()
            .find(|(_, v)| v.external == Some(true))
            .map(|(w, _)| w)
    }
}

fn where_words(w: &VarWhere) -> String {
    match w {
        VarWhere::GameLog => "seen in the game's log".into(),
        VarWhere::GameProcess => "seen in the running game's environment".into(),
        VarWhere::Script { name } => format!("in {name}, takes effect at next game start"),
        VarWhere::WindowsUser => {
            "in your Windows user environment, takes effect once the RSI Launcher is restarted"
                .into()
        }
        VarWhere::AppEnv => {
            "in the environment this app was started from, which is not necessarily the launcher's"
                .into()
        }
    }
}

/// One plain line about the launcher port variable, for the page and Settings:
/// "Launcher port variable: not set (game default 2942)" / "set to 2942 (seen in the game's
/// log)" / "set to 2942 (in sc-launch.sh, takes effect at next game start)", plus a sentence
/// when it differs from the port being dialled.
pub fn launcher_line(d: &Detected, dialling: Option<u16>) -> String {
    let found = d
        .running
        .as_ref()
        .filter(|(_, v)| v.port.is_some())
        .or_else(|| d.next.as_ref().filter(|(_, v)| v.port.is_some()));
    let Some((w, v)) = found else {
        return format!("Launcher port variable: not set (game default {DEFAULT_PORT}).");
    };
    match v.port {
        Some(PortValue::Port(p)) => {
            let mut s = format!("Launcher port variable: set to {p} ({}).", where_words(w));
            if let Some(dp) = dialling.filter(|dp| *dp != p) {
                s.push_str(&format!(
                    " This page is dialling {dp}, not {p}{}.",
                    if w.running() {
                        ""
                    } else {
                        ": the running game did not get the variable"
                    }
                ));
            }
            s
        }
        _ => format!(
            "Launcher port variable: set ({}), but not to a port of 1024 to 65535: ignored.",
            where_words(w)
        ),
    }
}

/// The warning when `GRPC_CLIENT_SERVER_EXTERNAL` is on anywhere.
pub fn external_warning(d: &Detected) -> Option<String> {
    d.external_on().map(|w| {
        format!(
            "Warning: GRPC_CLIENT_SERVER_EXTERNAL is on ({}). The game's telemetry service is \
             then open to your network, guarded only by the passphrase. Remove it from the \
             launcher's environment.",
            where_words(w)
        )
    })
}

/// How long the game process must have been seen before a missing address line is worth a
/// note: while the game loads, the USER.cfg echo is in the log but the address line is not
/// yet.
pub const NO_SERVICE_NOTE_AFTER_S: u64 = 60;

/// What the Game.log head says about the service when the page has not connected: the cases
/// a user needs to act on (none when the address line is there and usable). `game_up_s`: how
/// long this channel's game process has been seen running (`None`: not seen, so a missing
/// line says nothing about a running game and gets no note).
pub fn startup_notes(s: Option<&Startup>, game_up_s: Option<u64>) -> Vec<String> {
    let Some(s) = s else {
        return Vec::new();
    };
    let settled = game_up_s.is_some_and(|t| t >= NO_SERVICE_NOTE_AFTER_S);
    match &s.service {
        Some(ServiceAddr::Loopback { .. }) => Vec::new(),
        Some(ServiceAddr::NotLoopback { host }) => vec![format!(
            "The game's log says its telemetry service listens on {host}, which is not this PC \
             only: not used. Remove GRPC_CLIENT_SERVER_EXTERNAL from the launcher's environment."
        )],
        Some(ServiceAddr::BadPort) => vec![
            "The game's log names its telemetry service with a port outside 1024 to 65535: \
             not used."
                .into(),
        ],
        None if !settled => Vec::new(),
        None if s.cfg_enabled == Some(true) => vec![
            "The game read the USER.cfg line but has not started its telemetry service (yet): \
             its log shows no service address. If this stays after the main menu, another \
             program may hold ports 2942 to 2945 (set the launcher port variable to a free \
             port), or try the optional GRPC_CLIENT_SERVER_ENABLED=1; then restart the game."
                .into(),
        ],
        None => vec![
            "The current Game.log does not show the USER.cfg telemetry line: the running game \
             has not read it. Check the line in Settings, then restart the game."
                .into(),
        ],
    }
}

/// Tests only (`test-hooks`, never in a release build): the fixed candidates (the game's
/// ports and the legacy one) replaced, so a test never dials a real game listening on this PC.
#[cfg(feature = "test-hooks")]
static TEST_PORTS: std::sync::Mutex<Option<Vec<u16>>> = std::sync::Mutex::new(None);

/// Tests only: dial `ports` instead of 2942 to 2945 and 50051 (`None`: the real ones).
#[cfg(feature = "test-hooks")]
pub fn test_set_fixed_ports(ports: Option<Vec<u16>>) {
    *TEST_PORTS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = ports;
}

/// The game's ports then the legacy one.
fn fixed_ports() -> (Vec<u16>, u16) {
    #[cfg(feature = "test-hooks")]
    if let Some(p) = TEST_PORTS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
        && let Some((last, game)) = p.split_last()
    {
        return (game.to_vec(), *last);
    }
    (GAME_PORTS.to_vec(), LEGACY_PORT)
}

/// What decides the ports to dial.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DialInputs {
    /// The current Game.log's address line (loopback, valid).
    pub log_service: Option<(String, u16)>,
    /// This channel's game process is seen running: only then does the log's address line
    /// count as the game's own word (a closed game leaves its line behind).
    pub game_seen: bool,
    /// The launcher port variable the running game received.
    pub running_var: Option<u16>,
    /// The port that worked last for this channel.
    pub last_worked: Option<u16>,
    /// `telemetry_port` from Settings.
    pub settings_port: u16,
    /// The launcher port variable of the next launch.
    pub next_var: Option<u16>,
    /// "Keep <Settings port>": the log port the user chose the Settings port over
    /// ([`super::port_pin`]). Counts only while the log still names that port and the Settings
    /// port is a choice ([`port_is_choice`]).
    pub kept_over: Option<u16>,
}

impl DialInputs {
    /// The user kept the Settings port over the port the log names now.
    pub fn settings_kept(&self) -> bool {
        port_is_choice(self.settings_port)
            && self
                .log_service
                .as_ref()
                .is_some_and(|(_, p)| Some(*p) == self.kept_over && *p != self.settings_port)
    }
}

/// The game's log names a port that differs from the one in Settings, and the user has not
/// chosen between them: `(log port, Settings port)` for the page's notice. Only while the
/// game's process is seen (`game_seen`): a Game.log left behind by a closed game names a port
/// nobody listens on, and "Use" must never save that. Never for a Settings port that is not a
/// choice ([`port_is_choice`]: the game's own ports, tried anyway, and this app's earlier
/// default), and never again for the log port the user answered "Keep" to (`kept_over`); a
/// game that moves to another port asks again.
pub fn port_notice(
    log_port: Option<u16>,
    settings_port: u16,
    kept_over: Option<u16>,
    game_seen: bool,
) -> Option<(u16, u16)> {
    let l = log_port?;
    (game_seen && port_is_choice(settings_port) && l != settings_port && kept_over != Some(l))
        .then_some((l, settings_port))
}

/// One address to try.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DialTarget {
    pub host: String,
    pub port: u16,
    pub origin: AddrOrigin,
    /// The game itself named it, so the passphrase may go there at once; any other port must
    /// first answer as the game's service without it.
    pub proven: bool,
}

/// The ports to dial, best first.
///
/// - The user kept the Settings port over the log's port ([`DialInputs::settings_kept`]): the
///   Settings port only, probed without a passphrase first (never proven: the game did not name
///   it).
/// - With the game's own address line: that address only. The game is the truth about where it
///   listens, and a new game start writes a new Game.log. It counts as proven (the passphrase
///   may go there at once) only while this channel's game process is seen running: a closed
///   game leaves its line behind, and another program (or another channel's game, which uses
///   the same default port) may hold that port now, so then it is probed first like any other.
/// - Without: the launcher variable the running game got, the port that worked last, a port
///   chosen in Settings, the game's ports 2942 to 2945, the variable set for a next launch,
///   and 50051 (this app's earlier default) last. A stored 2942 to 2945 or 50051 counts as
///   that slot, not as "chosen": the app wrote the port on every save.
pub fn dial_order(i: &DialInputs) -> Vec<DialTarget> {
    let local = |port, origin| DialTarget {
        host: "127.0.0.1".into(),
        port,
        origin,
        proven: false,
    };
    if i.settings_kept() {
        return vec![local(i.settings_port, AddrOrigin::Settings)];
    }
    if let Some((host, port)) = &i.log_service {
        return vec![DialTarget {
            host: host.clone(),
            port: *port,
            origin: AddrOrigin::GameLog,
            proven: i.game_seen,
        }];
    }
    let mut out: Vec<DialTarget> = Vec::new();
    let mut add = |port: Option<u16>, origin| {
        if let Some(p) = port.filter(|p| *p >= MIN_PORT)
            && !out.iter().any(|t| t.port == p)
        {
            out.push(local(p, origin));
        }
    };
    let (game_ports, legacy) = fixed_ports();
    add(i.running_var, AddrOrigin::LauncherVar);
    add(i.last_worked, AddrOrigin::LastWorked);
    let sp = i.settings_port;
    if !GAME_PORTS.contains(&sp) && sp != LEGACY_PORT {
        add(Some(sp), AddrOrigin::Settings);
    }
    for p in game_ports {
        add(Some(p), AddrOrigin::Default);
    }
    add(i.next_var, AddrOrigin::LaunchSetup);
    add(Some(legacy), AddrOrigin::Legacy);
    out
}

/// The dial inputs from what the head of Game.log and the detected variables say.
pub fn inputs(
    startup: Option<&Startup>,
    detected: &Detected,
    last_worked: Option<u16>,
    settings_port: u16,
    game_seen: bool,
    kept_over: Option<u16>,
) -> DialInputs {
    let log_service = match startup.and_then(|s| s.service.as_ref()) {
        Some(ServiceAddr::Loopback { host, port }) => Some((host.clone(), *port)),
        _ => None,
    };
    DialInputs {
        log_service,
        game_seen,
        running_var: detected.running_port(),
        last_worked,
        settings_port,
        next_var: detected.next_port(),
        kept_over,
    }
}

/// The port the log's address line names, when it is a usable loopback one.
pub fn log_port(startup: Option<&Startup>) -> Option<u16> {
    match startup?.service.as_ref()? {
        ServiceAddr::Loopback { port, .. } => Some(*port),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Synthetic lines in the shape the game writes (fake values only).
    const ADDR: &str = "<2026-01-01T00:00:03.000Z>    [sc.game.telemetry.v1.GameTelemetryService]: 127.0.0.1:43123 [Insecure]";

    const HEADER: &str =
        "<2026-01-01T00:00:03.000Z> [Notice] <GRPC Server> Services configured: 1 [Team_X][gRPC]";

    fn log(lines: &[&str]) -> String {
        lines.join("\r\n") + "\r\n"
    }

    /// The address line under its header, as the game writes it.
    fn served(addr: &str) -> String {
        log(&[HEADER, addr])
    }

    #[test]
    fn the_address_line_and_the_echoes() {
        let t = log(&[
            "<2026-01-01T00:00:00.000Z> Log started on Thu Jan  1 00:00:00 2026",
            "<2026-01-01T00:00:00.100Z> [Env Var  ] GRPC_CLIENT_SERVER_PORT=43123",
            "<2026-01-01T00:00:00.100Z> [Env Var  ] GRPC_CLIENT_SERVER_ENABLED=true",
            "<2026-01-01T00:00:00.200Z> [User CFG ] server.game.telemetry.enabled=true",
            HEADER,
            ADDR,
        ]);
        let s = parse_startup(&t);
        assert_eq!(
            s.service,
            Some(ServiceAddr::Loopback {
                host: "127.0.0.1".into(),
                port: 43123
            })
        );
        assert_eq!(s.env.port, Some(PortValue::Port(43123)));
        assert_eq!(s.env.enabled, Some(true));
        assert_eq!(s.env.external, None);
        assert_eq!(s.cfg_enabled, Some(true));
        let d = Detected::of(Some(s.env), None, []);
        assert_eq!(
            launcher_line(&d, Some(43123)),
            "Launcher port variable: set to 43123 (seen in the game's log)."
        );
        assert_eq!(external_warning(&d), None);
        assert!(startup_notes(Some(&s), Some(600)).is_empty());
        // The game's line wins over everything, alone.
        let o = dial_order(&inputs(Some(&s), &d, Some(2943), 50051, true, None));
        assert_eq!(o.len(), 1);
        assert_eq!(
            (o[0].port, o[0].origin, o[0].proven),
            (43123, AddrOrigin::GameLog, true)
        );
        // A line left behind by a game that is not running is not proven: probed first.
        let o = dial_order(&inputs(Some(&s), &d, Some(2943), 50051, false, None));
        assert_eq!((o.len(), o[0].port, o[0].proven), (1, 43123, false));
    }

    #[test]
    fn unset_invalid_and_external() {
        // Unset: no echo at all.
        let s = parse_startup("<t> [User CFG ] server.game.telemetry.enabled=1\n");
        assert_eq!(s.env, LaunchVars::default());
        let d = Detected::of(Some(s.env), None, []);
        assert_eq!(
            launcher_line(&d, Some(2942)),
            "Launcher port variable: not set (game default 2942)."
        );
        // The USER.cfg echo without an address, a game up for a while: no service (yet).
        let n = startup_notes(Some(&s), Some(NO_SERVICE_NOTE_AFTER_S));
        assert!(
            n[0].contains("has not started its telemetry service"),
            "{n:?}"
        );
        assert!(n[0].contains("2942 to 2945"), "{n:?}");
        // While the game loads, or when no game process is seen: no note.
        assert!(startup_notes(Some(&s), Some(5)).is_empty());
        assert!(startup_notes(Some(&s), None).is_empty());
        // No USER.cfg echo either: the game has not read the line.
        let n = startup_notes(Some(&parse_startup("<t> Log started\n")), Some(600));
        assert!(n[0].contains("restart the game"), "{n:?}");
        assert!(startup_notes(None, Some(600)).is_empty());

        for bad in ["abc", "80", "70000", "", "-1"] {
            let s = parse_startup(&format!("<t> [Env Var  ] GRPC_CLIENT_SERVER_PORT={bad}\n"));
            assert_eq!(s.env.port, Some(PortValue::Invalid), "{bad}");
            let d = Detected::of(Some(s.env), None, []);
            assert_eq!(d.running_port(), None);
            assert!(launcher_line(&d, None).contains("ignored"), "{bad}");
            // An invalid value never becomes a dial candidate.
            let o = dial_order(&inputs(Some(&s), &d, None, 2942, true, None));
            assert_eq!(o[0].port, 2942);
        }

        let s = parse_startup("<t> [Env Var  ] GRPC_CLIENT_SERVER_EXTERNAL=1\n");
        let d = Detected::of(Some(s.env), None, []);
        assert!(
            external_warning(&d)
                .unwrap()
                .contains("open to your network")
        );
    }

    #[test]
    fn a_non_loopback_or_broken_address_is_refused() {
        for (line, want) in [
            (
                ADDR.replace("127.0.0.1", "0.0.0.0"),
                ServiceAddr::NotLoopback {
                    host: "0.0.0.0".into(),
                },
            ),
            (
                ADDR.replace("127.0.0.1", "192.168.1.20"),
                ServiceAddr::NotLoopback {
                    host: "192.168.1.20".into(),
                },
            ),
            (ADDR.replace("43123", "80"), ServiceAddr::BadPort),
            (ADDR.replace("43123", "99999"), ServiceAddr::BadPort),
        ] {
            let s = parse_startup(&served(&line));
            assert_eq!(s.service.as_ref(), Some(&want), "{line}");
            assert_eq!(startup_notes(Some(&s), None).len(), 1);
            let o = dial_order(&inputs(
                Some(&s),
                &Detected::default(),
                None,
                2942,
                true,
                None,
            ));
            assert!(o.iter().all(|t| t.host == "127.0.0.1" && !t.proven));
            assert_eq!(o[0].port, 2942);
        }
        // ::1 and localhost are loopback.
        let s = parse_startup(&served(&ADDR.replace("127.0.0.1", "[::1]")));
        assert_eq!(
            s.service,
            Some(ServiceAddr::Loopback {
                host: "[::1]".into(),
                port: 43123
            })
        );
        assert!(is_loopback_host("localhost") && !is_loopback_host("localhost.example"));
    }

    #[test]
    fn dial_order_without_the_line() {
        // Nothing known: the game's four ports, then the legacy one.
        let o = dial_order(&DialInputs {
            settings_port: 2942,
            ..Default::default()
        });
        let ports: Vec<u16> = o.iter().map(|t| t.port).collect();
        assert_eq!(ports, [2942, 2943, 2944, 2945, 50051]);
        assert!(o.iter().all(|t| !t.proven));
        // A stored 50051 (written by the app itself) is the legacy slot, last.
        let o = dial_order(&DialInputs {
            settings_port: 50051,
            ..Default::default()
        });
        assert_eq!(o.last().unwrap().origin, AddrOrigin::Legacy);
        assert_eq!(o[0].port, 2942);
        // Everything: running variable, last worked, Settings, defaults, next launch, legacy.
        let o = dial_order(&DialInputs {
            log_service: None,
            game_seen: false,
            running_var: Some(40001),
            last_worked: Some(2944),
            settings_port: 40002,
            next_var: Some(40003),
            kept_over: None,
        });
        let got: Vec<(u16, AddrOrigin)> = o.iter().map(|t| (t.port, t.origin)).collect();
        assert_eq!(
            got,
            [
                (40001, AddrOrigin::LauncherVar),
                (2944, AddrOrigin::LastWorked),
                (40002, AddrOrigin::Settings),
                (2942, AddrOrigin::Default),
                (2943, AddrOrigin::Default),
                (2945, AddrOrigin::Default),
                (40003, AddrOrigin::LaunchSetup),
                (50051, AddrOrigin::Legacy),
            ]
        );
    }

    #[test]
    fn a_settings_port_that_differs_from_the_log_asks_once_and_keep_pins_it() {
        let s = parse_startup(&served(ADDR));
        assert_eq!(log_port(Some(&s)), Some(43123));
        let d = Detected::default();
        // A chosen Settings port that differs: the notice; until answered the log wins.
        assert_eq!(
            port_notice(Some(43123), 2950, None, true),
            Some((43123, 2950))
        );
        let o = dial_order(&inputs(Some(&s), &d, None, 2950, true, None));
        assert_eq!(
            (o.len(), o[0].port, o[0].origin),
            (1, 43123, AddrOrigin::GameLog)
        );
        // Same port, the game's own ports and the legacy one: never a notice.
        for sp in [43123, 2942, 2943, 2945, 50051] {
            assert_eq!(port_notice(Some(43123), sp, None, true), None, "{sp}");
        }
        assert_eq!(port_notice(None, 2950, None, true), None);
        // The game not running (a Game.log left behind): no notice, nothing to save.
        assert_eq!(port_notice(Some(43123), 2950, None, false), None);
        // "Keep 2950": the Settings port only, probed first (never proven), and no notice.
        let i = inputs(Some(&s), &d, Some(2944), 2950, true, Some(43123));
        assert!(i.settings_kept());
        let o = dial_order(&i);
        assert_eq!(o.len(), 1);
        assert_eq!(
            (o[0].port, o[0].origin, o[0].proven, o[0].host.as_str()),
            (2950, AddrOrigin::Settings, false, "127.0.0.1")
        );
        assert_eq!(port_notice(Some(43123), 2950, Some(43123), true), None);
        // The game moved to another port: the notice again, and the log wins until answered.
        let moved = parse_startup(&served(&ADDR.replace("43123", "43124")));
        let i = inputs(Some(&moved), &d, None, 2950, true, Some(43123));
        assert!(!i.settings_kept());
        assert_eq!(dial_order(&i)[0].port, 43124);
        assert_eq!(
            port_notice(Some(43124), 2950, Some(43123), true),
            Some((43124, 2950))
        );
        // A pin left over for a port that is not a choice any more counts for nothing.
        let i = inputs(Some(&s), &d, None, 2942, true, Some(43123));
        assert!(!i.settings_kept());
        assert_eq!(dial_order(&i)[0].port, 43123);
        // No log line: a pin changes nothing (Settings keeps its usual slot).
        let i = inputs(None, &d, None, 2950, false, Some(43123));
        assert!(!i.settings_kept());
        assert_eq!(dial_order(&i)[0].port, 2950);
    }

    #[test]
    fn a_new_game_start_with_a_new_port_is_followed() {
        let tmp = tempfile::tempdir().unwrap();
        assert_eq!(read_startup(tmp.path()), None);
        // A stale line in logbackups/ is never read.
        std::fs::create_dir_all(tmp.path().join("logbackups")).unwrap();
        std::fs::write(tmp.path().join("logbackups/Game Build(1).log"), ADDR).unwrap();
        std::fs::write(tmp.path().join("Game.log"), "<t> Log started\n").unwrap();
        assert_eq!(read_startup(tmp.path()).unwrap().service, None);
        std::fs::write(tmp.path().join("Game.log"), served(ADDR)).unwrap();
        let port = |s: Startup| match s.service {
            Some(ServiceAddr::Loopback { port, .. }) => port,
            _ => 0,
        };
        assert_eq!(port(read_startup(tmp.path()).unwrap()), 43123);
        // The game started again on another port: a new Game.log.
        std::fs::write(
            tmp.path().join("Game.log"),
            served(&ADDR.replace("43123", "43124")),
        )
        .unwrap();
        assert_eq!(port(read_startup(tmp.path()).unwrap()), 43124);
    }

    #[test]
    fn launch_scripts_and_process_environments() {
        let script = "#!/bin/bash\n# export GRPC_CLIENT_SERVER_PORT=1111\nexport WINEPREFIX=/x\n\
                      export GRPC_CLIENT_SERVER_PORT=40010\nexport GRPC_CLIENT_SERVER_ENABLED=1 # on\n";
        let v = script_vars(script);
        assert_eq!(v.port, Some(PortValue::Port(40010)));
        assert_eq!(v.enabled, Some(true));
        assert_eq!(
            script_vars("echo GRPC_CLIENT_SERVER_PORT is unset\n"),
            LaunchVars::default()
        );
        let d = Detected::of(
            None,
            None,
            [(
                VarWhere::Script {
                    name: "sc-launch.sh".into(),
                },
                v,
            )],
        );
        assert_eq!(d.running_port(), None);
        assert_eq!(d.next_port(), Some(40010));
        let line = launcher_line(&d, Some(2942));
        assert!(
            line.starts_with(
                "Launcher port variable: set to 40010 (in sc-launch.sh, takes effect at next game start)."
            ),
            "{line}"
        );
        assert!(line.contains("dialling 2942, not 40010"), "{line}");

        let blob =
            b"HOME=/home/x\0GRPC_CLIENT_SERVER_PORT=40020\0GRPC_CLIENT_SERVER_EXTERNAL=true\0";
        let v = environ_vars(blob);
        assert_eq!(v.port, Some(PortValue::Port(40020)));
        assert_eq!(v.external, Some(true));
        let d = Detected::of(None, Some(v), []);
        assert_eq!(d.running, Some((VarWhere::GameProcess, v)));
        assert!(
            external_warning(&d)
                .unwrap()
                .contains("running game's environment")
        );
        // The log echo wins over the process environment.
        let log_vars = LaunchVars::from_pairs([(VAR_PORT, "40030")]);
        assert_eq!(
            Detected::of(Some(log_vars), Some(v), []).running_port(),
            Some(40030)
        );
    }

    #[test]
    fn launch_scripts_are_found_in_the_prefix() {
        let tmp = tempfile::tempdir().unwrap();
        let prefix = tmp.path().join("pfx");
        let ch = prefix.join("drive_c/Program Files/Roberts Space Industries/StarCitizen/LIVE");
        std::fs::create_dir_all(&ch).unwrap();
        assert!(launch_scripts(&ch).is_empty());
        std::fs::write(
            prefix.join("sc-launch.sh"),
            "export GRPC_CLIENT_SERVER_PORT=40040\n",
        )
        .unwrap();
        let found = launch_scripts(&ch);
        assert_eq!(found, [prefix.join("sc-launch.sh")]);
        assert_eq!(
            read_script_vars(&found[0]).unwrap().port,
            Some(PortValue::Port(40040))
        );
    }

    #[test]
    fn only_the_anchored_first_address_after_the_header_counts() {
        let port = |s: &Startup| match &s.service {
            Some(ServiceAddr::Loopback { port, .. }) => Some(*port),
            _ => None,
        };
        // Without the header the shape alone is not the game's word.
        assert_eq!(port(&parse_startup(&log(&[ADDR]))), None);
        // Quoted inside another line (not right after the timestamp): not a match.
        let quoted = format!(
            "<2026-01-01T00:00:09.000Z> [Notice] <Chat> someone said {}",
            ADDR.split_once('>').unwrap().1.trim()
        );
        assert_eq!(port(&parse_startup(&log(&[HEADER, &quoted]))), None);
        // The first one after the header wins; later lines that look the same are not read,
        // and neither are later echo-shaped lines.
        let later = ADDR.replace("43123", "43999");
        let s = parse_startup(&log(&[
            HEADER,
            ADDR,
            &later,
            "<t> [Env Var  ] GRPC_CLIENT_SERVER_PORT=43999",
        ]));
        assert_eq!(port(&s), Some(43123));
        assert_eq!(s.env.port, None);
        // An echo quoted inside another line is not an echo.
        let s = parse_startup("<t> [Notice] <Chat> [Env Var  ] GRPC_CLIENT_SERVER_PORT=43999\n");
        assert_eq!(s.env.port, None);
    }
}
