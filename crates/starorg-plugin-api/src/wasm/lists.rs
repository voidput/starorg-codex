//! The closed value lists of the sandbox interface (spec `plugin-sandbox.md` section 4, "Closed
//! lists", and section 11). Fixed in task S3 from today's relay code: `Status` and its reason
//! strings in `crates/starorg-relay/src/publisher.rs`, `AuthError` in `signin.rs`, the stop
//! causes of section 4 ("Restart instead of trust") and the output types of `team.rs`.
//!
//! Every list is a closed enum: an unknown value refuses the message that carries it. The
//! words shown for a code are the host's; no list carries free text.

use serde::{Deserialize, Serialize};

/// The mode the host works out and gives in `start`. Never changes for a running instance.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// Sharing on, at least one group on, a live game stream.
    Publish,
    /// The same, and See my team on.
    PublishReceive,
    /// See my team on, not sharing, a live game stream: one hello a connection.
    View,
    /// Anything else: only sign-in and renewal; `ws_open` is refused.
    Idle,
}

/// Why the host ends an instance (`stop` event). The instance is dropped after its answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StopReason {
    /// Start or Stop sharing, See my team on or off, the last group off, the game stream
    /// starting or ending (Live telemetry off among them).
    ModeChange,
    /// A group turned off while others stay on.
    GroupOff,
    /// A stop or start the host made itself: the leave clock, the launch settle, the rejoin when
    /// the game comes back, the answer to "Reconnect to the last room?".
    HostSession,
    /// The relay closed with 1008, 4401, 4403 or 4409.
    FinalClose,
    /// A changed address, room, name in the room or room password.
    SettingsChange,
    /// A pasted token, a new browser sign-in while connected, Sign out, Remove saved sign-in.
    SignInChange,
    /// The user pressed Try again.
    TryAgain,
    /// The plugin's switch turned off.
    SwitchedOff,
    /// The package was blocked (stop list).
    Blocked,
    /// An approved update replaces the package.
    Update,
    /// The package is removed.
    Uninstall,
    /// The app is closing.
    AppExit,
}

impl StopReason {
    pub const ALL: [StopReason; 12] = [
        StopReason::ModeChange,
        StopReason::GroupOff,
        StopReason::HostSession,
        StopReason::FinalClose,
        StopReason::SettingsChange,
        StopReason::SignInChange,
        StopReason::TryAgain,
        StopReason::SwitchedOff,
        StopReason::Blocked,
        StopReason::Update,
        StopReason::Uninstall,
        StopReason::AppExit,
    ];
}

/// Why an `http_post` brought no answer (`http_failed` event). An answer with any status is an
/// `http` event instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HttpFailClass {
    /// The host did not send it: no sign-in waits for its exchange, the exchange was already
    /// asked for, the verifier does not match the challenge, or no token is stored.
    Refused,
    /// Name lookup, connect or read failed.
    Network,
    /// No answer within 20 s.
    Timeout,
    /// The secure connection failed (certificate not accepted).
    Tls,
    /// The answer is larger than 64 KiB.
    TooBig,
    /// The relay answered with a redirect, which is never followed.
    Redirect,
    /// The address resolved into a class the user has not confirmed for it (section 9).
    AddressNotConfirmed,
    /// Unspecified or multicast answer, or one of the app's own ports.
    AddressRefused,
    /// More than the host's posts a minute.
    RateLimited,
}

impl HttpFailClass {
    pub const ALL: [HttpFailClass; 9] = [
        HttpFailClass::Refused,
        HttpFailClass::Network,
        HttpFailClass::Timeout,
        HttpFailClass::Tls,
        HttpFailClass::TooBig,
        HttpFailClass::Redirect,
        HttpFailClass::AddressNotConfirmed,
        HttpFailClass::AddressRefused,
        HttpFailClass::RateLimited,
    ];
}

/// A sign-in error code (from `AuthError` in `crates/starorg-relay/src/signin.rs`). The
/// browser half is the host's: those codes come in `sign_in_result` and are refused in a
/// `status`. The exchange and renewal half is the plugin's: those it may report in `status`,
/// and the host never sends them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SignInError {
    /// Host: cannot listen on 127.0.0.1 (`AuthError::Listen`).
    Listen,
    /// Host: the browser did not come back within 120 s.
    Timeout,
    /// Host: the user cancelled, or a restart interrupted the sign-in.
    Cancelled,
    /// Host: the browser came back with an error (`AuthError::Denied`).
    Denied,
    /// Host: a callback with another `state`.
    StateMismatch,
    /// Host: a callback without a code, or a code outside its grammar.
    BadCallback,
    /// Host: no secure random numbers.
    Random,
    /// Host: the sign-in parameters (port, state, challenge) are not valid.
    InvalidParams,
    /// Host: the stored token or the sign-in belongs to another relay address.
    WrongRelay,
    /// Plugin: the relay refused the exchange or renewal with an error code (400, 401, 403).
    Rejected,
    /// Plugin: the relay's login has expired: sign in again.
    LoginRequired,
    /// Plugin: the relay answered with another HTTP status.
    Http,
    /// Plugin: the relay's answer was not understood.
    BadResponse,
    /// Plugin: the post failed (`http_failed`).
    Network,
}

impl SignInError {
    pub const ALL: [SignInError; 14] = [
        SignInError::Listen,
        SignInError::Timeout,
        SignInError::Cancelled,
        SignInError::Denied,
        SignInError::StateMismatch,
        SignInError::BadCallback,
        SignInError::Random,
        SignInError::InvalidParams,
        SignInError::WrongRelay,
        SignInError::Rejected,
        SignInError::LoginRequired,
        SignInError::Http,
        SignInError::BadResponse,
        SignInError::Network,
    ];

    /// Set by the host only: sent in `sign_in_result`, refused in a `status` action.
    pub fn is_host_only(self) -> bool {
        matches!(
            self,
            SignInError::Listen
                | SignInError::Timeout
                | SignInError::Cancelled
                | SignInError::Denied
                | SignInError::StateMismatch
                | SignInError::BadCallback
                | SignInError::Random
                | SignInError::InvalidParams
                | SignInError::WrongRelay
        )
    }
}

/// The state of a `status` action (today's `Status` in `publisher.rs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StatusState {
    Off,
    Connecting,
    /// In the room's lobby until someone lets the user in.
    Waiting,
    Connected,
    NeedsSignIn,
    /// Another connection of this account under the same name took over (close 1008).
    Replaced,
    Refused,
    Unreachable,
}

impl StatusState {
    pub const ALL: [StatusState; 8] = [
        StatusState::Off,
        StatusState::Connecting,
        StatusState::Waiting,
        StatusState::Connected,
        StatusState::NeedsSignIn,
        StatusState::Replaced,
        StatusState::Refused,
        StatusState::Unreachable,
    ];

    /// `needs_sign_in`, `refused` and `unreachable` carry a reason; the others carry none.
    pub fn takes_reason(self) -> bool {
        matches!(
            self,
            StatusState::NeedsSignIn | StatusState::Refused | StatusState::Unreachable
        )
    }
}

/// The reason code of a status, each of one state. The words are the host's. Today's texts
/// are named per value (`publisher.rs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StatusReason {
    /// needs_sign_in: no token is stored for this address.
    TokenMissing,
    /// needs_sign_in: the relay closed with 4401, or the token's `exp` has passed.
    TokenExpired,
    /// needs_sign_in: the exchange or renewal failed; the status carries a `sign_in_error`.
    SignInFailed,
    /// needs_sign_in, host only: the stored token belongs to another relay (it reads the claims).
    TokenOtherRelay,
    /// refused: the relay refused the connection (1008 other than "replaced"); the page shows
    /// the host's cleaned close reason, marked "The relay says:".
    RelaySays,
    /// refused: "the relay's limits are too small to publish".
    LimitsTooSmall,
    /// refused, host only: close 4403, "origin not allowed".
    OriginNotAllowed,
    /// refused, host only: close 4409, `OTHER_ROOM_REASON`.
    OtherRoom,
    /// unreachable: the connection could not be made (network, TLS, HTTP answer to the upgrade).
    ConnectFailed,
    /// unreachable: "the relay did not answer the hello".
    NoHelloAnswer,
    /// unreachable: "connection lost".
    ConnectionLost,
    /// unreachable: "the relay takes no data" (a send not taken within 10 s).
    SendTimeout,
    /// unreachable: close 1013, "the relay or the room is full".
    RelayBusy,
    /// unreachable: another close code; the page shows the host's cleaned close reason.
    Closed,
    /// unreachable: "the relay ended the sign-in again" (a renewed token refused again).
    SignInEndedAgain,
}

impl StatusReason {
    pub const ALL: [StatusReason; 15] = [
        StatusReason::TokenMissing,
        StatusReason::TokenExpired,
        StatusReason::SignInFailed,
        StatusReason::TokenOtherRelay,
        StatusReason::RelaySays,
        StatusReason::LimitsTooSmall,
        StatusReason::OriginNotAllowed,
        StatusReason::OtherRoom,
        StatusReason::ConnectFailed,
        StatusReason::NoHelloAnswer,
        StatusReason::ConnectionLost,
        StatusReason::SendTimeout,
        StatusReason::RelayBusy,
        StatusReason::Closed,
        StatusReason::SignInEndedAgain,
    ];

    /// The one state this reason belongs to.
    pub fn state(self) -> StatusState {
        use StatusReason as R;
        match self {
            R::TokenMissing | R::TokenExpired | R::SignInFailed | R::TokenOtherRelay => {
                StatusState::NeedsSignIn
            }
            R::RelaySays | R::LimitsTooSmall | R::OriginNotAllowed | R::OtherRoom => {
                StatusState::Refused
            }
            R::ConnectFailed
            | R::NoHelloAnswer
            | R::ConnectionLost
            | R::SendTimeout
            | R::RelayBusy
            | R::Closed
            | R::SignInEndedAgain => StatusState::Unreachable,
        }
    }

    /// Set by the host from what it knows itself (a close code, the token's claims); a
    /// `status` action that carries it is refused.
    pub fn is_host_only(self) -> bool {
        matches!(
            self,
            StatusReason::TokenOtherRelay
                | StatusReason::OriginNotAllowed
                | StatusReason::OtherRoom
        )
    }
}

/// Result of the browser half of a sign-in (`sign_in_result` event).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SignInOutcome {
    /// The host holds the code: send the `exchange` post.
    Done,
    /// The error is in the event's `error` (a host-only [`SignInError`]).
    Failed,
}

/// Where an `http_post` goes. The host adds the path and everything else.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HttpRoute {
    /// `/auth/exchange`, with the verifier; the host adds the code.
    Exchange,
    /// `/auth/refresh`, with the stored token in the header; no body.
    Refresh,
}

/// The one secret a plugin may write or delete. The door (room password or invite) is the
/// host's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SecretName {
    Token,
}
