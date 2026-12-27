//! "Add to OBS" (docs/telemetry-overlay.md): creates the overlay's Browser Source in OBS over
//! OBS's own WebSocket server (obs-websocket 5, built into OBS 28 and newer), so the streamer
//! does not paste the address by hand.
//!
//! One short connection per press, only to this PC: [`add_source`] refuses any address that is
//! not loopback before it opens a socket. Hello, Identify (the challenge and salt SHA-256
//! scheme when OBS asks for a password), `GetCurrentProgramScene`, then:
//!
//! - **Its own source first.** Each overlay has its own Browser Source. The app looks among
//!   OBS's browser sources for the one showing this overlay's address (`/o/<id>` on 127.0.0.1
//!   or localhost, any port or options): first those whose name starts with [`SOURCE_PREFIX`],
//!   then, only when none of them does, the others (one made by hand, or renamed in OBS).
//!   Found, its settings are replaced (`SetInputSettings`), whatever it is called: it is never
//!   orphaned or duplicated. Another source's address can be private (an alert box's link):
//!   it is only compared here, never kept, logged, shown or put in an error.
//! - **Else a new one**, `CreateInput` of kind `browser_source` named by [`source_name`]
//!   ("StarOrg Codex: <overlay name>") in that scene. If that name is taken by anything else
//!   (another overlay's source, another kind), it tries once with the overlay's id added, and
//!   never changes the source that holds the name.
//!
//! The password ([`ObsPassword`]) is never logged, formatted, put in an error or written
//! anywhere by this module: its `Debug` is redacted and only its hash goes on the wire. The
//! errors ([`ObsError`]) are fixed words that say what to do in OBS.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::{Duration, Instant};
use tungstenite::protocol::CloseFrame;
use tungstenite::{Message, WebSocket};

/// OBS's default WebSocket port.
pub const OBS_PORT: u16 = 4455;
/// What every Browser Source the app makes in OBS is named with ("StarOrg Codex: <overlay>").
/// Sources whose name starts with it are looked at first (the first build's single source,
/// "StarOrg Codex overlay", included).
pub const SOURCE_PREFIX: &str = "StarOrg Codex";
/// At most this many of OBS's browser sources are read when looking for an overlay's own (one
/// request each), those with the prefix first.
const LOOKUP_CAP: usize = 128;
/// The overlay's name in the source name: at most this many characters.
const NAME_CHARS: usize = 64;
/// The obs-websocket RPC version this speaks.
const RPC_VERSION: u64 = 1;
/// Waiting for OBS to take the connection.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
/// Waiting for any one answer (Hello included). Shorter in tests (the silent-server cases).
const ANSWER_TIMEOUT: Duration = if cfg!(test) {
    Duration::from_millis(800)
} else {
    Duration::from_secs(5)
};
/// The whole call, WebSocket handshake included: a listener that keeps sending something
/// (pings, unknown messages, one header line at a time) cannot hold the button past it.
const SESSION_DEADLINE: Duration = if cfg!(test) {
    Duration::from_millis(2500)
} else {
    Duration::from_secs(15)
};

/// The password the user typed for OBS's WebSocket server. Never printed.
#[derive(Clone, PartialEq, Eq)]
pub struct ObsPassword(String);

impl ObsPassword {
    /// `None` for an empty value (OBS without a password).
    pub fn new(s: &str) -> Option<Self> {
        (!s.is_empty()).then(|| Self(s.to_owned()))
    }

    /// The value, for the app's secret store only.
    pub fn reveal_for_secret_store(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for ObsPassword {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ObsPassword(..)")
    }
}

/// The source to create or update.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceSpec {
    /// The overlay's stable id (`/o/<id>`): how its own source is found again.
    pub id: String,
    /// The name a new source gets ([`source_name`]).
    pub name: String,
    /// The overlay's address (`http://127.0.0.1:<port>/o/<id>`).
    pub url: String,
    pub width: u32,
    pub height: u32,
    /// "Control audio via OBS" (`reroute_audio`): on while the overlay plays alert sounds.
    pub audio: bool,
}

/// What OBS did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Added {
    /// A new source named `name` in this scene.
    Created { scene: String, name: String },
    /// This overlay's own source (named `name` in OBS) existed; its settings were replaced.
    /// `added_to`: the current scene it was not in yet and now is.
    Updated {
        name: String,
        added_to: Option<String>,
    },
}

/// A finished Add to OBS.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Done {
    pub added: Added,
    /// OBS asked for a password and took the one given: only then is it worth remembering.
    pub password_checked: bool,
}

/// The name of an overlay's Browser Source: "StarOrg Codex: <display name>", with control
/// characters dropped, white space folded to single spaces and the display name cut to 64
/// characters; the id when nothing is left.
pub fn source_name(id: &str, display: &str) -> String {
    let clean = |s: &str| -> String {
        s.split(|c: char| c.is_whitespace() || c.is_control())
            .filter(|w| !w.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(NAME_CHARS)
            .collect::<String>()
            .trim_end()
            .to_owned()
    };
    let n = clean(display);
    let n = if n.is_empty() { clean(id) } else { n };
    format!("{SOURCE_PREFIX}: {n}")
}

/// The name tried when [`source_name`] is taken: the overlay's id added.
fn fallback_name(spec: &SourceSpec) -> String {
    let id: String = spec
        .id
        .chars()
        .filter(|c| !c.is_control())
        .take(32)
        .collect();
    format!("{} ({id})", spec.name)
}

/// Whether a browser source's URL is overlay `id`'s page on this PC: `http://127.0.0.1:<port>`
/// or `http://localhost:<port>`, path exactly `/o/<id>` (a panel overlay
/// slot: `/p/<slot>`; an overlay design: `/d/<slot>`), any query (the URL with options).
pub fn shows_overlay(url: &str, id: &str) -> bool {
    let url = url.split(['?', '#']).next().unwrap_or_default();
    let Some(rest) = url
        .strip_prefix("http://127.0.0.1:")
        .or_else(|| url.strip_prefix("http://localhost:"))
    else {
        return false;
    };
    let Some((port, path)) = rest.split_once('/') else {
        return false;
    };
    !port.is_empty()
        && port.len() <= 5
        && port.bytes().all(|b| b.is_ascii_digit())
        && path.strip_prefix(if crate::designer::panel_overlay::is_panel_slot(id) {
            "p/"
        } else if crate::designer::overlay_design::is_design_slot(id) {
            "d/"
        } else {
            "o/"
        }) == Some(id)
}

/// Why OBS could not take the source. `Display` is the sentence the card shows.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ObsError {
    #[error("Add to OBS only connects to OBS on this PC (127.0.0.1).")]
    NotLoopback,
    #[error(
        "Could not reach OBS on port {0}. Start OBS and turn on its WebSocket server: in OBS, Tools > WebSocket Server Settings > Enable WebSocket server. The port there must be {0}."
    )]
    NotRunning(u16),
    #[error(
        "OBS asks for a password. Copy it from OBS: Tools > WebSocket Server Settings > Show Connect Info."
    )]
    PasswordNeeded,
    #[error(
        "OBS did not accept the password. Copy it again from OBS: Tools > WebSocket Server Settings > Show Connect Info."
    )]
    WrongPassword,
    #[error(
        "This OBS is too old for Add to OBS: it needs OBS 28 or newer, with its built-in WebSocket server. Add the source by hand with the steps below."
    )]
    TooOld,
    #[error(
        "Something on port {0} took the connection but did not answer as OBS 28 or newer does. Check the port in OBS: Tools > WebSocket Server Settings. OBS 27 and older: add the source by hand with the steps below."
    )]
    NoHello(u16),
    #[error(
        "OBS already has a source named \"{0}\" that is not this overlay's. Rename that source in OBS, then try again."
    )]
    NameTaken(String),
    #[error("OBS did not answer in time. Check that OBS is not busy, then try again.")]
    Timeout,
    #[error("OBS closed the connection. Try again; if it keeps happening, restart OBS.")]
    Dropped,
    #[error("OBS refused the change ({0}).")]
    Refused(String),
    #[error(
        "Something on port {0} answered, but not as OBS's WebSocket server does. Check the port in OBS: Tools > WebSocket Server Settings."
    )]
    NotObs(u16),
}

/// The Identify `authentication` string: base64(sha256(base64(sha256(password + salt)) + challenge)).
pub fn auth_string(password: &ObsPassword, salt: &str, challenge: &str) -> String {
    let secret = STANDARD.encode(Sha256::digest(format!("{}{salt}", password.0).as_bytes()));
    STANDARD.encode(Sha256::digest(format!("{secret}{challenge}").as_bytes()))
}

/// Connect to OBS at `addr` (loopback only), authenticate and create or update the overlay's
/// Browser Source. Blocking; at most a few seconds.
pub fn add_source(
    addr: SocketAddr,
    password: Option<&ObsPassword>,
    spec: &SourceSpec,
) -> Result<Done, ObsError> {
    if !addr.ip().is_loopback() {
        return Err(ObsError::NotLoopback);
    }
    let port = addr.port();
    let until = Instant::now() + SESSION_DEADLINE;
    let tcp = TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT)
        .map_err(|_| ObsError::NotRunning(port))?;
    let _ = tcp.set_nodelay(true);
    tcp.set_write_timeout(Some(ANSWER_TIMEOUT))
        .map_err(|_| ObsError::NotRunning(port))?;
    let stream = Timed { tcp, until };
    let (ws, _) = tungstenite::client(format!("ws://{addr}/"), stream).map_err(|e| match e {
        tungstenite::HandshakeError::Failure(tungstenite::Error::Io(io)) if timed_out(&io) => {
            ObsError::Timeout
        }
        // `Timed` never says WouldBlock, so this is not reached by a slow server.
        tungstenite::HandshakeError::Interrupted(_) => ObsError::Timeout,
        _ => ObsError::NotObs(port),
    })?;
    let mut s = Session {
        ws,
        next_id: 0,
        authed: false,
        port,
    };
    let r = s.run(password, spec, port);
    s.close();
    r.map(|added| Done {
        added,
        password_checked: s.authed,
    })
}

fn timed_out(e: &std::io::Error) -> bool {
    matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut)
}

/// The connection with the call's one deadline: each read waits at most until the deadline (and
/// at most [`ANSWER_TIMEOUT`]), and past it every read fails as `TimedOut`, on every OS (a read
/// timeout is `WouldBlock` on Linux and `TimedOut` on Windows; it is always `TimedOut` here).
struct Timed {
    tcp: TcpStream,
    until: Instant,
}

impl Read for Timed {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let left = self.until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(ErrorKind::TimedOut.into());
        }
        self.tcp.set_read_timeout(Some(left.min(ANSWER_TIMEOUT)))?;
        self.tcp.read(buf).map_err(|e| {
            if timed_out(&e) {
                ErrorKind::TimedOut.into()
            } else {
                e
            }
        })
    }
}

impl Write for Timed {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if Instant::now() >= self.until {
            return Err(ErrorKind::TimedOut.into());
        }
        self.tcp.write(buf)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.tcp.flush()
    }
}

/// What one read gave.
enum Got {
    Json(Value),
    /// OBS closed the connection, with its close code.
    Closed(Option<u16>),
}

struct Session {
    ws: WebSocket<Timed>,
    next_id: u64,
    /// OBS asked for a password and identified us with it.
    authed: bool,
    port: u16,
}

impl Session {
    fn run(
        &mut self,
        password: Option<&ObsPassword>,
        spec: &SourceSpec,
        port: u16,
    ) -> Result<Added, ObsError> {
        self.identify(password, port)?;
        let scene = self
            .request("GetCurrentProgramScene", json!({}))
            .map_err(|f| f.into_error(port))?;
        let scene = scene["sceneName"]
            .as_str()
            .or_else(|| scene["currentProgramSceneName"].as_str())
            .filter(|s| !s.is_empty())
            .ok_or(ObsError::NotObs(port))?
            .to_owned();
        let settings = json!({
            "url": spec.url,
            "width": spec.width,
            "height": spec.height,
            "reroute_audio": spec.audio,
        });
        if let Some(name) = self.own_source(&spec.id).map_err(|f| f.into_error(port))? {
            match self.request(
                "SetInputSettings",
                json!({"inputName": name, "inputSettings": settings, "overlay": true}),
            ) {
                Ok(_) => {}
                Err(Failed::Status(602, _)) => return Err(ObsError::NameTaken(name)),
                Err(f) => return Err(f.into_error(port)),
            }
            // Not in the scene shown now (made in another scene, or removed from this one):
            // put it there too, as a new source would be.
            let added_to = match self.request(
                "GetSceneItemId",
                json!({"sceneName": scene, "sourceName": name}),
            ) {
                Ok(_) => None,
                Err(Failed::Status(600, _)) => {
                    self.request(
                        "CreateSceneItem",
                        json!({"sceneName": scene, "sourceName": name, "sceneItemEnabled": true}),
                    )
                    .map_err(|f| f.into_error(port))?;
                    Some(scene)
                }
                Err(f) => return Err(f.into_error(port)),
            };
            return Ok(Added::Updated { name, added_to });
        }
        // A name held by anything else (another overlay's source, another kind) is never
        // touched: one more try with the overlay's id in the name.
        let names = [spec.name.clone(), fallback_name(spec)];
        for name in &names {
            match self.request(
                "CreateInput",
                json!({
                    "sceneName": scene,
                    "inputName": name,
                    "inputKind": "browser_source",
                    "inputSettings": settings,
                    "sceneItemEnabled": true,
                }),
            ) {
                Ok(_) => {
                    return Ok(Added::Created {
                        scene,
                        name: name.clone(),
                    });
                }
                // 601: an input or a scene has that name; 602: it is not an input.
                Err(Failed::Status(601 | 602, _)) => continue,
                Err(f) => return Err(f.into_error(port)),
            }
        }
        Err(ObsError::NameTaken(spec.name.clone()))
    }

    /// The name of the browser source that shows overlay `id`, if any: one with
    /// [`SOURCE_PREFIX`] before any other.
    fn own_source(&mut self, id: &str) -> Result<Option<String>, Failed> {
        let list = self.request("GetInputList", json!({"inputKind": "browser_source"}))?;
        let mut names: Vec<String> = list["inputs"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default()
            .iter()
            .filter(|i| {
                i["inputKind"]
                    .as_str()
                    .is_none_or(|k| k == "browser_source")
            })
            .filter_map(|i| i["inputName"].as_str())
            .map(str::to_owned)
            .collect();
        // Stable: OBS's own order within each group.
        names.sort_by_key(|n| !n.starts_with(SOURCE_PREFIX));
        names.truncate(LOOKUP_CAP);
        for name in names {
            let have = match self.request("GetInputSettings", json!({"inputName": name})) {
                Ok(v) => v,
                // Gone or renamed since the list was read: not the one looked for.
                Err(Failed::Status(600, _)) => continue,
                Err(f) => return Err(f),
            };
            if have["inputKind"].as_str() == Some("browser_source")
                && have["inputSettings"]["url"]
                    .as_str()
                    .is_some_and(|u| shows_overlay(u, id))
            {
                return Ok(Some(name));
            }
        }
        Ok(None)
    }

    /// Hello, then Identify (with the password's hash when OBS asks), then Identified.
    fn identify(&mut self, password: Option<&ObsPassword>, port: u16) -> Result<(), ObsError> {
        // obs-websocket 4 (OBS before 28) says nothing first: no Hello in time is an old OBS.
        // A busy or silent server, or text that is not JSON, is not called old: it may not be
        // OBS at all.
        let hello = match self.read() {
            Ok(Got::Json(v)) => v,
            Ok(Got::Closed(_)) | Err(ObsError::NotObs(_)) => return Err(ObsError::NotObs(port)),
            Err(ObsError::Timeout) => return Err(ObsError::NoHello(port)),
            Err(e) => return Err(e),
        };
        if hello["op"].as_u64() != Some(0) {
            return Err(ObsError::NoHello(port));
        }
        let d = &hello["d"];
        if d["rpcVersion"].as_u64().is_none_or(|v| v < RPC_VERSION) {
            return Err(ObsError::TooOld);
        }
        let mut identify = json!({"rpcVersion": RPC_VERSION, "eventSubscriptions": 0});
        if let Some(auth) = d.get("authentication").filter(|a| a.is_object()) {
            let (Some(challenge), Some(salt)) = (auth["challenge"].as_str(), auth["salt"].as_str())
            else {
                return Err(ObsError::NotObs(port));
            };
            let Some(p) = password else {
                return Err(ObsError::PasswordNeeded);
            };
            identify["authentication"] = Value::from(auth_string(p, salt, challenge));
        }
        let asked = identify.get("authentication").is_some();
        self.send(&json!({"op": 1, "d": identify}))?;
        loop {
            match self.read()? {
                Got::Json(v) if v["op"].as_u64() == Some(2) => {
                    self.authed = asked;
                    return Ok(());
                }
                Got::Json(_) => continue,
                Got::Closed(Some(4009)) => return Err(ObsError::WrongPassword),
                Got::Closed(Some(4010)) => return Err(ObsError::TooOld),
                Got::Closed(_) => return Err(ObsError::NotObs(port)),
            }
        }
    }

    /// One request; its `responseData` (`{}` when none), or why it failed.
    fn request(&mut self, kind: &str, data: Value) -> Result<Value, Failed> {
        self.next_id += 1;
        let id = format!("codex-{}", self.next_id);
        self.send(
            &json!({"op": 6, "d": {"requestType": kind, "requestId": id, "requestData": data}}),
        )
        .map_err(Failed::Error)?;
        let deadline = Instant::now() + ANSWER_TIMEOUT;
        loop {
            if Instant::now() > deadline {
                return Err(Failed::Error(ObsError::Timeout));
            }
            let v = match self.read().map_err(Failed::Error)? {
                Got::Json(v) => v,
                Got::Closed(Some(4010 | 4012)) => return Err(Failed::Error(ObsError::TooOld)),
                Got::Closed(_) => return Err(Failed::Closed),
            };
            if v["op"].as_u64() != Some(7) || v["d"]["requestId"].as_str() != Some(&id) {
                continue;
            }
            let st = &v["d"]["requestStatus"];
            if st["result"].as_bool() == Some(true) {
                return Ok(v["d"]["responseData"].clone());
            }
            let code = st["code"].as_u64().unwrap_or(0);
            let comment = st["comment"].as_str().unwrap_or("").trim();
            return Err(Failed::Status(code, short(kind, code, comment)));
        }
    }

    fn send(&mut self, v: &Value) -> Result<(), ObsError> {
        self.ws
            .send(Message::text(v.to_string()))
            .map_err(|e| io_error(&e))
    }

    fn read(&mut self) -> Result<Got, ObsError> {
        loop {
            // Checked here too: frames already buffered never reach `Timed`.
            if Instant::now() >= self.ws.get_ref().until {
                return Err(ObsError::Timeout);
            }
            match self.ws.read() {
                Ok(Message::Text(t)) => {
                    return serde_json::from_str(t.as_str())
                        .map(Got::Json)
                        .map_err(|_| ObsError::NotObs(self.port));
                }
                Ok(Message::Close(f)) => {
                    return Ok(Got::Closed(f.map(|f: CloseFrame| u16::from(f.code))));
                }
                // Binary (the MessagePack protocol, never asked for), pings: not ours.
                Ok(_) => continue,
                Err(tungstenite::Error::ConnectionClosed | tungstenite::Error::AlreadyClosed) => {
                    return Ok(Got::Closed(None));
                }
                Err(e) => return Err(io_error(&e)),
            }
        }
    }

    fn close(&mut self) {
        let _ = self.ws.close(None);
        let _ = self.ws.flush();
    }
}

/// A request that did not succeed.
enum Failed {
    /// OBS answered with a failure status: its code and a short reason.
    Status(u64, String),
    /// OBS closed the connection.
    Closed,
    Error(ObsError),
}

impl Failed {
    fn into_error(self, port: u16) -> ObsError {
        match self {
            // UnknownRequestType: an obs-websocket without this request.
            Failed::Status(204, _) => ObsError::TooOld,
            Failed::Status(_, why) => ObsError::Refused(why),
            Failed::Closed => ObsError::NotObs(port),
            Failed::Error(e) => e,
        }
    }
}

/// "CreateInput: <OBS's comment>" (at most 160 characters), or the code alone.
fn short(kind: &str, code: u64, comment: &str) -> String {
    let c: String = comment
        .chars()
        .filter(|c| !c.is_control())
        .take(160)
        .collect();
    if c.is_empty() {
        format!("{kind}: code {code}")
    } else {
        format!("{kind}: {c}")
    }
}

fn io_error(e: &tungstenite::Error) -> ObsError {
    match e {
        tungstenite::Error::Io(io) if timed_out(io) => ObsError::Timeout,
        _ => ObsError::Dropped,
    }
}

#[cfg(test)]
#[path = "obs_tests.rs"]
pub(crate) mod tests;
