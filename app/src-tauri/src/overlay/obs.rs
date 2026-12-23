//! "Add to OBS" (docs/telemetry-overlay.md): creates the overlay's Browser Source in OBS over
//! OBS's own WebSocket server (obs-websocket 5, built into OBS 28 and newer), so the streamer
//! does not paste the address by hand.
//!
//! One short connection per press, only to this PC: [`add_source`] refuses any address that is
//! not loopback before it opens a socket. Hello, Identify (the challenge and salt SHA-256
//! scheme when OBS asks for a password), `GetCurrentProgramScene`, then `CreateInput` of kind
//! `browser_source` named [`SOURCE_NAME`] in that scene. When a source of that name exists
//! already (`CreateInput` answers 601), its settings are replaced with `SetInputSettings`
//! instead of making a second one; a source of that name of another kind is left alone.
//!
//! The password ([`ObsPassword`]) is never logged, formatted, put in an error or written
//! anywhere by this module: its `Debug` is redacted and only its hash goes on the wire. The
//! errors ([`ObsError`]) are fixed words that say what to do in OBS.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::io::ErrorKind;
use std::net::{SocketAddr, TcpStream};
use std::time::{Duration, Instant};
use tungstenite::protocol::CloseFrame;
use tungstenite::{Message, WebSocket};

/// OBS's default WebSocket port.
pub const OBS_PORT: u16 = 4455;
/// The Browser Source's name in OBS (one per PC: pressing again updates it).
pub const SOURCE_NAME: &str = "StarOrg Codex overlay";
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
    /// A new source in this scene.
    Created { scene: String },
    /// The source of that name already existed; its settings were replaced.
    Updated,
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
        "OBS already has a source named \"{SOURCE_NAME}\" that is not a Browser source. Rename that source in OBS, then try again."
    )]
    NameTaken,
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
) -> Result<Added, ObsError> {
    if !addr.ip().is_loopback() {
        return Err(ObsError::NotLoopback);
    }
    let port = addr.port();
    let tcp = TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT)
        .map_err(|_| ObsError::NotRunning(port))?;
    let _ = tcp.set_nodelay(true);
    tcp.set_read_timeout(Some(ANSWER_TIMEOUT))
        .and_then(|()| tcp.set_write_timeout(Some(ANSWER_TIMEOUT)))
        .map_err(|_| ObsError::NotRunning(port))?;
    let (ws, _) = tungstenite::client(format!("ws://{addr}/"), tcp).map_err(|e| match e {
        tungstenite::HandshakeError::Failure(tungstenite::Error::Io(io)) if timed_out(&io) => {
            ObsError::Timeout
        }
        _ => ObsError::NotObs(port),
    })?;
    let mut s = Session { ws, next_id: 0 };
    let r = s.run(password, spec, port);
    s.close();
    r
}

fn timed_out(e: &std::io::Error) -> bool {
    matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut)
}

/// What one read gave.
enum Got {
    Json(Value),
    /// OBS closed the connection, with its close code.
    Closed(Option<u16>),
}

struct Session {
    ws: WebSocket<TcpStream>,
    next_id: u64,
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
        match self.request(
            "CreateInput",
            json!({
                "sceneName": scene,
                "inputName": SOURCE_NAME,
                "inputKind": "browser_source",
                "inputSettings": settings,
                "sceneItemEnabled": true,
            }),
        ) {
            Ok(_) => Ok(Added::Created { scene }),
            Err(Failed::Status(601, _)) => {
                let have = self
                    .request("GetInputSettings", json!({"inputName": SOURCE_NAME}))
                    .map_err(|f| f.into_error(port))?;
                if have["inputKind"].as_str() != Some("browser_source") {
                    return Err(ObsError::NameTaken);
                }
                self.request(
                    "SetInputSettings",
                    json!({
                        "inputName": SOURCE_NAME,
                        "inputSettings": settings,
                        "overlay": true,
                    }),
                )
                .map_err(|f| f.into_error(port))?;
                Ok(Added::Updated)
            }
            Err(f) => Err(f.into_error(port)),
        }
    }

    /// Hello, then Identify (with the password's hash when OBS asks), then Identified.
    fn identify(&mut self, password: Option<&ObsPassword>, port: u16) -> Result<(), ObsError> {
        // obs-websocket 4 (OBS before 28) says nothing first: no Hello in time is an old OBS.
        let hello = match self.read() {
            Ok(Got::Json(v)) => v,
            Ok(Got::Closed(_)) => return Err(ObsError::NotObs(port)),
            Err(ObsError::Timeout) => return Err(ObsError::TooOld),
            Err(e) => return Err(e),
        };
        if hello["op"].as_u64() != Some(0) {
            return Err(ObsError::TooOld);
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
        self.send(&json!({"op": 1, "d": identify}))?;
        loop {
            match self.read()? {
                Got::Json(v) if v["op"].as_u64() == Some(2) => return Ok(()),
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
            match self.ws.read() {
                Ok(Message::Text(t)) => {
                    return serde_json::from_str(t.as_str())
                        .map(Got::Json)
                        .map_err(|_| ObsError::TooOld);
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
