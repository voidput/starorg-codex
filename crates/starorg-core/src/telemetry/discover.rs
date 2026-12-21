//! Where the game's telemetry service listens, and whether the launcher port variable
//! (`GRPC_CLIENT_SERVER_PORT`) is set. Read only; nothing here is stored.
//!
//! - **The game's own word first.** At start the game writes the address it serves on into
//!   the channel's `Game.log` (a `[sc.game.telemetry.v1.GameTelemetryService]: <host>:<port>`
//!   line under `<GRPC Server> Services configured`), and echoes the launcher variables and
//!   USER.cfg lines it received (`[Env Var  ] NAME=value`, `[User CFG ] name=value`). Only the
//!   head of the *current* `Game.log` is read ([`HEAD_MAX`]), never `logbackups/`, and only
//!   those lines are kept, parsed ([`Startup`]).
//! - **Then the launcher variable** the running game got: the log echo, else (Linux only) the
//!   game process's own environment (`/proc/<pid>/environ`, our own user's process). What a
//!   *next* launch would get is a weaker hint: an `export GRPC_CLIENT_SERVER_PORT=` line in the
//!   LUG Helper launch scripts, the Windows user environment, or this app's own environment.
//! - **Loopback only.** An address that is not this PC's (`0.0.0.0`, a LAN address) is refused
//!   and reported; the dial order never contains it.
//!
//! [`dial_order`] turns that into the ports to try, best first.

use super::{DEFAULT_PORT, GAME_PORTS, LEGACY_PORT, MIN_PORT};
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

/// `[<tag>] rest` anywhere in the line (after the timestamp): `rest`, trimmed.
fn bracketed<'a>(line: &'a str, tag: &str) -> Option<&'a str> {
    let at = line.find(&format!("[{tag}"))?;
    let rest = &line[at + 1 + tag.len()..];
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
    for line in text.lines() {
        if let Some(at) = line.find(SERVICE_TAG) {
            let addr = line[at + SERVICE_TAG.len()..]
                .split_whitespace()
                .next()
                .unwrap_or("");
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

/// The launch scripts the app knows of for a channel (Linux, LUG Helper layout): `sc-launch.sh`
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

/// Linux: the launcher variables of the running game process of this channel, from its own
/// environment (`/proc/<pid>/environ`, readable for our own user's processes). `None`
/// elsewhere, or when no game runs or the block cannot be read.
pub fn game_process_vars(channel: &str, channel_dir: &Path) -> Option<LaunchVars> {
    #[cfg(target_os = "linux")]
    {
        let prefix = crate::running::enclosing_prefix(channel_dir);
        let seen = crate::running::scan().into_iter().find(|s| {
            s.exe == crate::running::Exe::Game
                && crate::running::blocks(s, prefix.as_deref(), channel, channel_dir)
        })?;
        let blob = std::fs::read(format!("/proc/{}/environ", seen.pid)).ok()?;
        Some(environ_vars(&blob))
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (channel, channel_dir);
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

/// What the Game.log head says about the service when the page has not connected: the cases
/// a user needs to act on (none when the address line is there and usable).
pub fn startup_notes(s: Option<&Startup>) -> Vec<String> {
    let Some(s) = s else {
        return Vec::new();
    };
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
        None if s.cfg_enabled == Some(true) => vec![
            "The game read the USER.cfg line but its log shows no telemetry service address: \
             the game did not start the service. Try the optional launcher variables \
             (GRPC_CLIENT_SERVER_ENABLED=1), then restart the game."
                .into(),
        ],
        None => vec![
            "The current Game.log does not show the USER.cfg telemetry line: if the game is \
             running, it has not read the line. Restart the game."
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
    /// The launcher port variable the running game received.
    pub running_var: Option<u16>,
    /// The port that worked last for this channel.
    pub last_worked: Option<u16>,
    /// `telemetry_port` from Settings.
    pub settings_port: u16,
    /// The launcher port variable of the next launch.
    pub next_var: Option<u16>,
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
/// - With the game's own address line: that address only. The game is the truth about where it
///   listens; a stale line (the game closed) just finds nothing, and a new game start writes a
///   new Game.log.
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
    if let Some((host, port)) = &i.log_service {
        return vec![DialTarget {
            host: host.clone(),
            port: *port,
            origin: AddrOrigin::GameLog,
            proven: true,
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
) -> DialInputs {
    let log_service = match startup.and_then(|s| s.service.as_ref()) {
        Some(ServiceAddr::Loopback { host, port }) => Some((host.clone(), *port)),
        _ => None,
    };
    DialInputs {
        log_service,
        running_var: detected.running_port(),
        last_worked,
        settings_port,
        next_var: detected.next_port(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Synthetic lines in the shape the game writes (fake values only).
    const ADDR: &str = "<2026-01-01T00:00:03.000Z>    [sc.game.telemetry.v1.GameTelemetryService]: 127.0.0.1:43123 [Insecure]";

    fn log(lines: &[&str]) -> String {
        lines.join("\r\n") + "\r\n"
    }

    #[test]
    fn the_address_line_and_the_echoes() {
        let t = log(&[
            "<2026-01-01T00:00:00.000Z> Log started on Thu Jan  1 00:00:00 2026",
            "<2026-01-01T00:00:00.100Z> [Env Var  ] GRPC_CLIENT_SERVER_PORT=43123",
            "<2026-01-01T00:00:00.100Z> [Env Var  ] GRPC_CLIENT_SERVER_ENABLED=true",
            "<2026-01-01T00:00:00.200Z> [User CFG ] server.game.telemetry.enabled=true",
            "<2026-01-01T00:00:03.000Z> [Notice] <GRPC Server> Services configured: 1 [Team_X][gRPC]",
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
        assert!(startup_notes(Some(&s)).is_empty());
        // The game's line wins over everything, alone.
        let o = dial_order(&inputs(Some(&s), &d, Some(2943), 50051));
        assert_eq!(o.len(), 1);
        assert_eq!(
            (o[0].port, o[0].origin, o[0].proven),
            (43123, AddrOrigin::GameLog, true)
        );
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
        // The USER.cfg echo without an address: the service did not start.
        let n = startup_notes(Some(&s));
        assert!(n[0].contains("did not start the service"), "{n:?}");
        // No USER.cfg echo either: the game has not read the line.
        let n = startup_notes(Some(&parse_startup("<t> Log started\n")));
        assert!(n[0].contains("Restart the game"), "{n:?}");
        assert!(startup_notes(None).is_empty());

        for bad in ["abc", "80", "70000", "", "-1"] {
            let s = parse_startup(&format!("<t> [Env Var  ] GRPC_CLIENT_SERVER_PORT={bad}\n"));
            assert_eq!(s.env.port, Some(PortValue::Invalid), "{bad}");
            let d = Detected::of(Some(s.env), None, []);
            assert_eq!(d.running_port(), None);
            assert!(launcher_line(&d, None).contains("ignored"), "{bad}");
            // An invalid value never becomes a dial candidate.
            let o = dial_order(&inputs(Some(&s), &d, None, 2942));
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
            let s = parse_startup(&line);
            assert_eq!(s.service.as_ref(), Some(&want), "{line}");
            assert_eq!(startup_notes(Some(&s)).len(), 1);
            let o = dial_order(&inputs(Some(&s), &Detected::default(), None, 2942));
            assert!(o.iter().all(|t| t.host == "127.0.0.1" && !t.proven));
            assert_eq!(o[0].port, 2942);
        }
        // ::1 and localhost are loopback.
        let s = parse_startup(&ADDR.replace("127.0.0.1", "[::1]"));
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
            running_var: Some(40001),
            last_worked: Some(2944),
            settings_port: 40002,
            next_var: Some(40003),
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
    fn a_new_game_start_with_a_new_port_is_followed() {
        let tmp = tempfile::tempdir().unwrap();
        assert_eq!(read_startup(tmp.path()), None);
        // A stale line in logbackups/ is never read.
        std::fs::create_dir_all(tmp.path().join("logbackups")).unwrap();
        std::fs::write(tmp.path().join("logbackups/Game Build(1).log"), ADDR).unwrap();
        std::fs::write(tmp.path().join("Game.log"), "<t> Log started\n").unwrap();
        assert_eq!(read_startup(tmp.path()).unwrap().service, None);
        std::fs::write(tmp.path().join("Game.log"), log(&[ADDR])).unwrap();
        let port = |s: Startup| match s.service {
            Some(ServiceAddr::Loopback { port, .. }) => port,
            _ => 0,
        };
        assert_eq!(port(read_startup(tmp.path()).unwrap()), 43123);
        // The game started again on another port: a new Game.log.
        std::fs::write(tmp.path().join("Game.log"), ADDR.replace("43123", "43124")).unwrap();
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
}
