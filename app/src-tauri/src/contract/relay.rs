//! The telemetry relay in contract form (docs/plans/specs/telemetry-relay.md): the app
//! publishes chosen live telemetry to a relay a team hosts itself (sc-tel-relay's protocol,
//! send only). Self-contained like [`super::telemetry`]: types, the [`RelayBackend`] half of
//! the backend and the commands live here; both backends implement it over
//! [`crate::relay::RelayHost`]. Mirrored in `app/src/lib/contract/relay.ts`.
//!
//! - Off by default: `config.toml` `[relay]` holds the switch, the address (empty, no
//!   suggested host), the room, the member name and the data groups (every one off). No
//!   secret is ever in that file.
//! - Nothing is sent unless Live telemetry streams the game, the relay switch is on, the
//!   address is valid, a room and its password or invite are set, the user is signed in to
//!   that relay and at least one group that sends something is on ([`RelayBlock`] says what
//!   is missing).
//! - The client token and the room password or invite live in the OS keyring
//!   (`crate::tokens`); the webview never receives them: only `{signed_in, name, expires}`
//!   from the token's claims.
//! - `relay_parse_link` reads a `starorg-codex://relay/join?...` link for a confirm dialog;
//!   `relay_accept_join` (called only after the user confirmed) parses the link again, saves
//!   the address and room and keeps the invite in the keyring. It never turns on telemetry,
//!   the relay or a data group, and never carries or sets a token.
//! - Not in every build: without the app's `relay` feature (`crate::relay::RELAY_AVAILABLE`,
//!   no shipped build since 2.3) `relay_status` says `available: false` and nothing else, every
//!   command that would change something fails with `not-implemented`, and a join link is
//!   refused (`not_available`). The window then shows no relay control.

pub use super::relay_slot::*;
use super::types::*;
use super::{BackendState, run};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use starorg_relay::team::{Team, TeamLink};
pub use starorg_relay::{Group as RelayGroup, Selection as RelayGroups, Status as RelayPublisher};

/// Event name of [`RelayEvent`].
pub const RELAY_EVENT: &str = "relay";

/// Event name of "a join link is waiting" (no payload): a `starorg-codex://relay/join` link
/// reached the app (`crate::deeplink`); the UI fetches it with `relay_pending_link` and opens
/// its confirm dialog.
pub const RELAY_LINK_EVENT: &str = "relay-link";

/// Event name of "the question or the leave clock changed" (no payload): a reconnect question
/// opened or was answered, the relay check came back, or the app left the room by itself. The
/// window reads `relay_status`.
pub const RELAY_ASK_EVENT: &str = "relay-ask";

/// Event name of "the team changed" (no payload, at most five times a second): a window that
/// draws it asks with `relay_team`.
pub const RELAY_TEAM_EVENT: &str = "relay-team";

/// `config.toml` `[relay]`, as Settings shows and saves it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelaySettings {
    /// The user's own switch for sharing (off by default).
    pub enabled: bool,
    /// The relay's address as saved (`https://host[:port]`); empty: none.
    pub address: String,
    /// The room; empty: none.
    pub room: String,
    /// The name shown in the room; `null`: the name of the sign-in.
    pub member_name: Option<String>,
    /// The data groups, every one off by default.
    pub groups: RelayGroups,
    /// See my team: receive the room's teammates (off by default, apart from sharing).
    #[serde(default)]
    pub team: bool,
    /// What the app does at launch with the room that was on when it closed: ask (the
    /// default) or reconnect by itself.
    #[serde(default)]
    pub on_start: RelayOnStart,
    /// Leave the room once the game has been closed this many minutes (5 to 15); `null`:
    /// never. Missing in a request: 10.
    #[serde(default = "default_leave_after")]
    pub leave_after_min: Option<u32>,
}

fn default_leave_after() -> Option<u32> {
    starorg_core::config::RelayLeaveAfter::default().get()
}

impl Default for RelaySettings {
    fn default() -> Self {
        Self {
            enabled: false,
            address: String::new(),
            room: String::new(),
            member_name: None,
            groups: RelayGroups::default(),
            team: false,
            on_start: RelayOnStart::Ask,
            leave_after_min: default_leave_after(),
        }
    }
}

/// `[relay] on_start`, "When the app starts".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelayOnStart {
    /// "Ask before reconnecting to the last room".
    #[default]
    Ask,
    /// "Reconnect by myself".
    Reconnect,
}

impl From<starorg_core::config::RelayOnStart> for RelayOnStart {
    fn from(v: starorg_core::config::RelayOnStart) -> Self {
        match v {
            starorg_core::config::RelayOnStart::Ask => Self::Ask,
            starorg_core::config::RelayOnStart::Reconnect => Self::Reconnect,
        }
    }
}

impl From<RelayOnStart> for starorg_core::config::RelayOnStart {
    fn from(v: RelayOnStart) -> Self {
        match v {
            RelayOnStart::Ask => Self::Ask,
            RelayOnStart::Reconnect => Self::Reconnect,
        }
    }
}

impl RelaySettings {
    pub fn of(p: &starorg_core::config::RelayPrefs) -> Self {
        let g = p.groups;
        Self {
            enabled: p.enabled,
            address: p.address.clone(),
            room: p.room.clone(),
            member_name: p.member_name.clone(),
            team: p.team,
            on_start: p.on_start.into(),
            leave_after_min: p.leave_after.get(),
            groups: RelayGroups {
                ship: g.ship,
                pilot: g.pilot,
                flight: g.flight,
                location: g.location,
                crime: g.crime,
                contract: g.contract,
            },
        }
    }

    pub fn prefs(&self) -> starorg_core::config::RelayPrefs {
        let g = self.groups;
        starorg_core::config::RelayPrefs {
            address: self.address.clone(),
            room: self.room.clone(),
            member_name: self.member_name.clone(),
            team: self.team,
            groups: starorg_core::config::RelayGroupPrefs {
                ship: g.ship,
                pilot: g.pilot,
                flight: g.flight,
                location: g.location,
                crime: g.crime,
                contract: g.contract,
            },
            plugin: true,
            on_start: self.on_start.into(),
            leave_after: self
                .leave_after_min
                .map_or(starorg_core::config::RelayLeaveAfter::NEVER, |m| {
                    starorg_core::config::RelayLeaveAfter::minutes(m)
                }),
            ..Default::default()
        }
        .switched(self.enabled)
    }
}

/// `set_relay_settings`. No `Debug`: it may carry the room password.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelaySettingsRequest {
    pub settings: RelaySettings,
    /// The room password: `null` keeps the saved one (or the invite), `""` removes it, any
    /// other text replaces it (kept in the OS keyring for this relay and room only).
    pub password: Option<String>,
}

/// How the app gets into the room (never the value).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelayDoorKind {
    Password,
    /// An invite code from a join link.
    Invite,
}

/// The sign-in, from the token's claims (read without checking the signature; for display
/// only). Never the token.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct RelaySignIn {
    /// A token for the relay in Settings is kept.
    pub signed_in: bool,
    /// The name in the token.
    pub name: Option<String>,
    /// When the token expires, Unix seconds (the app renews it ahead of that).
    pub expires: Option<u64>,
    /// The relay a kept token belongs to (it goes only there), also when it is not the one in
    /// Settings.
    pub token_relay: Option<String>,
    /// A browser sign-in is waiting (`relay_cancel_sign_in` stops it).
    pub in_progress: bool,
    /// The keyring is being read for another step now (it may show an unlock prompt): the
    /// sign-in and the room door are not known yet. Ask again shortly.
    #[serde(default)]
    pub checking: bool,
    /// Why the last sign-in or renewal failed.
    pub error: Option<String>,
}

/// Why nothing is sent now, in the order the user would fix them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelayBlock {
    /// Settings -> Advanced -> Experimental -> Live telemetry is off.
    TelemetryOff,
    /// No live stream of the game is connected (the screen is closed, the game is not
    /// running, or a replay plays).
    NotLive,
    /// The relay switch is off.
    RelayOff,
    /// No valid relay address.
    NoAddress,
    /// No valid room name.
    NoRoom,
    /// No data group that sends something is on.
    NoGroups,
    /// No password or invite for this relay and room.
    NoDoor,
    /// Not signed in to this relay.
    SignedOut,
}

impl RelayBlock {
    pub const ALL: [RelayBlock; 8] = [
        RelayBlock::TelemetryOff,
        RelayBlock::NotLive,
        RelayBlock::RelayOff,
        RelayBlock::NoAddress,
        RelayBlock::NoRoom,
        RelayBlock::NoGroups,
        RelayBlock::NoDoor,
        RelayBlock::SignedOut,
    ];

    /// Missing for sharing only: See my team does without.
    pub fn only_sharing(self) -> bool {
        matches!(self, RelayBlock::RelayOff | RelayBlock::NoGroups)
    }

    /// A short reason for the Activity log.
    pub fn describe(self) -> &'static str {
        match self {
            RelayBlock::TelemetryOff => "Live telemetry is off",
            RelayBlock::NotLive => "no live game stream",
            RelayBlock::RelayOff => "sharing is off",
            RelayBlock::NoAddress => "no relay address",
            RelayBlock::NoRoom => "no room",
            RelayBlock::NoGroups => "no data group is on",
            RelayBlock::NoDoor => "no room password or invite",
            RelayBlock::SignedOut => "not signed in to this relay",
        }
    }
}

/// One data group for the "What is sent" list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelayGroupInfo {
    pub group: RelayGroup,
    /// Its switch.
    pub on: bool,
    /// It really sends now: on, able to send in this version, and what it needs is on too.
    pub sends: bool,
    /// False for a group the relay's page reads nothing of yet (crime, contract): it sends
    /// nothing even when on.
    pub sends_data: bool,
    /// Another group it sends only together with (flight needs ship).
    pub requires: Option<RelayGroup>,
    /// Every field it sends, as `<kind>:<dotted path>`.
    pub fields: Vec<String>,
}

/// What the next messages would carry, built by the same filter from the latest live data.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RelayPreview {
    /// The `data` of the next `frame` message (`null`: nothing would be sent).
    pub frame: Option<Value>,
    /// The `data` of the `signals` message (from Game.log).
    pub signals: Option<Value>,
    /// The `data` of the `session` message (from Game.log).
    pub session: Option<Value>,
}

/// Settings -> Add-ons -> Live telemetry -> "Share with a relay".
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RelayStatus {
    /// Sharing with a relay is part of this build. `false`: every other field is empty and
    /// the window shows no relay control (`crate::relay::RELAY_AVAILABLE`).
    pub available: bool,
    /// The Telemetry relay plugin is on (its switch in the Plugins list). Off: only `settings`,
    /// `host` and `was_on` are filled, no relay command but an accepted join link does
    /// anything, and the window shows a link to the switch in place of every relay part.
    pub plugin: bool,
    pub settings: RelaySettings,
    /// Sharing was on before an update and was switched off for it: ask once whether to start
    /// it again. Gone with the next change of the settings.
    pub was_on: bool,
    /// Why the saved address cannot be used (`null` when it can, or when it is empty).
    pub address_error: Option<String>,
    /// The relay's origin and host, from a valid address.
    pub origin: Option<String>,
    pub host: Option<String>,
    /// A password or invite for this relay and room is kept (never the value).
    pub door: Option<RelayDoorKind>,
    pub sign_in: RelaySignIn,
    /// Live telemetry is on (its own switch).
    pub telemetry_on: bool,
    /// A live stream of the game is connected.
    pub live: bool,
    /// The connection to the relay: `{"state": "off" | "connecting" | "waiting" |
    /// "connected" | "needs_sign_in" | "replaced" | "refused" | "unreachable", ...}`.
    pub publisher: RelayPublisher,
    /// `frame` messages sent since sharing started.
    pub frames_sent: u64,
    /// Why nothing is sent now (empty while sharing).
    pub blocked_by: Vec<RelayBlock>,
    /// Every group with its fields, for the "What is sent" list.
    pub groups: Vec<RelayGroupInfo>,
    /// The next messages as they would leave the PC (`null` before any live data).
    pub preview: Option<RelayPreview>,
    /// What is never sent, whatever is switched on.
    pub never_sent: Vec<String>,
    /// See my team: its switch, what the connection is for and how it stands. Never a count or
    /// a name: this status is what a diagnostics report may show.
    pub team: RelayTeamStatus,
    /// The question after a launch, or after the game came back to a room the app left by
    /// itself: reconnect or not. `null`: nothing to ask.
    pub ask: Option<RelayAsk>,
    /// The game has been closed and the app leaves the room soon, or it has left it.
    pub leave: Option<RelayLeave>,
}

/// Why the app asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelayAskWhy {
    /// The app was started again while sharing or See my team was on.
    Launch,
    /// The game came back after the app left the room because it was closed.
    GameBack,
}

/// What the app found out without joining. An older relay can only be asked whether it answers
/// (`GET /healthz`); one with room ids lists the account's own open rooms (`GET /rooms`, with
/// the sign-in, joins nothing; unreleased relay side, starorg_relay::rooms).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelayAskCheck {
    /// The relay server is being asked whether it answers.
    Checking,
    /// The relay server answers (`GET /healthz`). Whether the room is open is not known.
    Answers,
    /// The relay server cannot be reached (`reason`).
    Unreachable,
    /// After Reconnect: the relay refused the room ("wrong room or password"): it has closed,
    /// or its password changed.
    Closed,
    /// `GET /rooms` lists the room, with the id from last time (or none was kept): it is open,
    /// `online` accounts in it.
    Open,
    /// The room of this name is another one than last time: listed with another id, or refused
    /// with close 4409 (`refused`). Joining puts the user in that other room.
    OtherRoom,
    /// `GET /rooms` does not list it: it closed, or put the user out (the relay cannot tell
    /// which). Nothing is tried.
    NotListed,
    /// `GET /rooms` did not take the sign-in (401): sign in again to check.
    SignIn,
}

/// `RelayStatus::ask`. Never a secret: the room and host are what Settings shows anyway.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RelayAsk {
    pub why: RelayAskWhy,
    pub check: RelayAskCheck,
    pub room: String,
    pub host: String,
    /// What Reconnect turns on again.
    pub share: bool,
    pub team: bool,
    /// Why the relay could not be reached (`check: unreachable`).
    pub reason: Option<String>,
    /// A sign-in for this relay is kept on this PC (read from the keyring, nothing sent).
    pub signed_in: bool,
    /// Accounts in the room (`check: open`).
    pub online: Option<u32>,
    /// The relay asked to wait this long before it is asked again (`Retry-After`).
    pub retry_in_s: Option<u64>,
    /// `check: other_room` came from the relay refusing the hello (4409): sharing or See my
    /// team is on and waits; Dismiss switches it off.
    pub refused: bool,
}

/// `RelayStatus::leave`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum RelayLeave {
    /// The game is closed; the room is left in `left_s` seconds unless it comes back.
    Counting { left_s: u64, after_min: u32 },
    /// "Stay connected" for this time the game is closed.
    Stayed,
    /// The app left the room after the game was closed for `after_min` minutes.
    Left { after_min: u32 },
}

/// `relay_answer`: the user's answer to [`RelayAsk`], or Stay connected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelayAnswer {
    /// Turn on again what was on before (sharing and/or See my team, the same data groups).
    Reconnect,
    /// Keep everything off for this run; ask again at the next launch.
    NotNow,
    /// The room has closed: forget it (sharing and See my team off, the room name kept).
    Dismiss,
    /// The relay could not be reached: ask it again.
    TryAgain,
    /// Do not leave the room for this time the game is closed.
    StayConnected,
}

/// `relay_answer`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelayAnswerRequest {
    pub answer: RelayAnswer,
}

/// What a connection does for See my team.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelayTeamMode {
    #[default]
    Off,
    /// Only receives: nothing is shared.
    View,
    /// Shares and receives.
    PubRecv,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub struct RelayTeamStatus {
    pub on: bool,
    pub mode: RelayTeamMode,
    /// `unsupported`: this relay cannot send to a connection that shares.
    pub link: TeamLink,
}

/// `relay_team` (the main window, the display windows and the game overlay's window): the teammates
/// ([`starorg_relay::team`]; empty without a connection that receives) and the Need help key.
/// Ages are seconds at the moment of the answer.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct RelayTeam {
    #[serde(flatten)]
    pub team: Team,
    pub help: RelayHelpKey,
}

/// What a press of Need help would do.
#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct RelayHelpKey {
    /// A connection that shares is up, on a relay that takes the call.
    pub ready: bool,
    /// Your own call runs for this many seconds more.
    pub left_s: Option<u64>,
    /// The names the call would carry (none known: it carries none).
    pub place: Option<String>,
    pub system: Option<String>,
    /// Why a press would not call now; `None` while it would.
    pub why_off: Option<HelpOff>,
}

/// Nothing shares: a press would not call.
impl Default for RelayHelpKey {
    fn default() -> Self {
        Self {
            ready: false,
            left_s: None,
            place: None,
            system: None,
            why_off: Some(HelpOff::NotSharing),
        }
    }
}

/// Why Need help cannot call now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HelpOff {
    /// Sharing is not switched on (or the plugin is off).
    NotSharing,
    /// Sharing is on but sends nothing now (the game is not streaming, Live telemetry is off,
    /// signed out...): the relay settings say why.
    Blocked,
    /// Sharing, but not in the room now: connecting, in its lobby, or trying again.
    NotConnected,
    /// The relay needs a new sign-in.
    SignIn,
    /// Another connection with the account and name took over.
    Replaced,
    /// The relay refused the connection.
    Refused,
    /// In the room, on a relay that does not carry calls for help.
    Unsupported,
    /// The relay is a plugin the user installs, and it is not on this PC. The team parts of
    /// every window say it: this answer is all they may ask for.
    NoPlugin,
}

impl HelpOff {
    /// The refusal of a press, in words (team.ts `HELP_OFF` without the full stop).
    pub fn words(self) -> &'static str {
        match self {
            HelpOff::NotSharing => "Start sharing to call for help.",
            HelpOff::Blocked => "Sharing is on but sends nothing now. The relay settings say why.",
            HelpOff::NotConnected => "Not connected to your room: try again once it is.",
            HelpOff::SignIn => "Sign in to the relay again to call for help.",
            HelpOff::Replaced => {
                "Another connection with your account took over. Retry sharing to call for help."
            }
            HelpOff::Refused => "The relay refused the connection. The relay settings say why.",
            HelpOff::Unsupported => "This relay does not carry calls for help.",
            HelpOff::NoPlugin => "Needs the Telemetry relay plugin.",
        }
    }
}

/// Never the place.
impl std::fmt::Debug for RelayHelpKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RelayHelpKey")
            .field("ready", &self.ready)
            .field("left_s", &self.left_s)
            .finish_non_exhaustive()
    }
}

/// `relay_need_help`: call for help, or take the call back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelayNeedHelp {
    pub on: bool,
}

impl RelayStatus {
    /// The status of a build without the relay: nothing read, everything off and empty.
    pub fn unavailable() -> Self {
        Self {
            available: false,
            plugin: false,
            settings: RelaySettings::default(),
            was_on: false,
            address_error: None,
            origin: None,
            host: None,
            door: None,
            sign_in: RelaySignIn::default(),
            telemetry_on: false,
            live: false,
            publisher: RelayPublisher::Off,
            frames_sent: 0,
            blocked_by: Vec::new(),
            groups: Vec::new(),
            preview: None,
            never_sent: Vec::new(),
            team: RelayTeamStatus::default(),
            ask: None,
            leave: None,
        }
    }
}

/// Payload of [`RELAY_EVENT`]: the connection changed, or frames went out (at most once a
/// second).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RelayEvent {
    pub publisher: RelayPublisher,
    pub frames_sent: u64,
}

/// `relay_paste_token`. No `Debug`: it carries the token.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelayTokenRequest {
    pub token: String,
}

/// `relay_parse_link` and `relay_accept_join`. No `Debug`: the link carries an invite code.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelayLinkRequest {
    pub link: String,
}

/// A join link as the confirm dialog shows it (never the invite code).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelayJoinView {
    /// The relay's origin (`https://host[:port]`).
    pub relay: String,
    pub host: String,
    pub room: String,
    pub has_invite: bool,
    /// The groups that would send once sharing is on (the current switches; the link changes
    /// none of them).
    pub sends: Vec<RelayGroup>,
    /// The relay address in Settings now, when the link would replace a different one.
    pub replaces: Option<String>,
    /// Sharing is on now and the link names another relay or room: accepting turns sharing
    /// off, so nothing goes to the new room until the user turns it on again.
    pub turns_sharing_off: bool,
    /// The Telemetry relay plugin is off: accepting turns it on (never sharing).
    pub turns_plugin_on: bool,
    /// A sign-in for the link's relay is kept already.
    pub signed_in: bool,
}

/// Why a join link was refused.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelayLinkRefusal {
    /// `not_a_join_link`, `unsupported_version`, `missing`, `duplicate`, `bad_relay`,
    /// `bad_room`, `bad_invite` or `not_available` (a build without the relay).
    pub reason: String,
    pub message: String,
}

impl RelayLinkRefusal {
    /// Every link, in a build without the relay.
    pub fn not_available() -> Self {
        Self {
            reason: "not_available".into(),
            message: crate::relay::NOT_AVAILABLE.into(),
        }
    }

    /// The sandboxed plugin is not installed: which one the link needs.
    #[cfg(feature = "relay-plugin")]
    pub fn needs_plugin() -> Self {
        Self {
            reason: "needs_plugin".into(),
            message: "This link needs the Telemetry relay plugin. Install it in Settings > \
                      Add-ons > Plugins, then open the link again."
                .into(),
        }
    }

    /// It is installed and may not run now: `why`, in the app's words.
    #[cfg(feature = "relay-plugin")]
    pub fn plugin_not_ready(why: &str) -> Self {
        Self {
            reason: "plugin_not_ready".into(),
            message: format!("The Telemetry relay plugin cannot run now: {why}"),
        }
    }

    pub fn of(e: &starorg_relay::LinkError) -> Self {
        use starorg_relay::LinkError as E;
        let reason = match e {
            E::NotAJoinLink => "not_a_join_link",
            E::UnsupportedVersion => "unsupported_version",
            E::Missing(_) => "missing",
            E::Duplicate(_) => "duplicate",
            E::BadRelay(_) => "bad_relay",
            E::BadRoom => "bad_room",
            E::BadInvite => "bad_invite",
        };
        Self {
            reason: reason.into(),
            message: e.to_string(),
        }
    }
}

/// `relay_parse_link`: the link for the dialog, or why it was refused (one of the two).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelayLinkCheck {
    pub join: Option<RelayJoinView>,
    pub refused: Option<RelayLinkRefusal>,
}

/// `relay_pending_link`: the join link that opened the app, for the confirm dialog. No
/// `Debug`: the link carries an invite code (it goes back to `relay_accept_join` once the user
/// clicked Join; the dialog shows `check`, which never has the code).
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelayPendingLink {
    pub link: String,
    pub check: RelayLinkCheck,
}

/// The telemetry relay half of the backend. Everything runs in the backend's
/// [`crate::relay::RelayHost`]; a backend says only where it is and whether Live telemetry is
/// on.
pub trait RelayBackend {
    /// The relay host of this backend.
    fn relay_host(&self) -> &crate::relay::RelayHost;
    /// Settings -> Advanced -> Experimental -> Live telemetry is on (read once at start; the
    /// host learns every later change from the telemetry settings command).
    fn relay_telemetry_on(&self) -> bool;

    /// The user confirmed a join link, and its room is saved: the plugin's switch goes on if it is
    /// off, never sharing.
    #[cfg(feature = "relay-plugin")]
    fn relay_turn_plugin_on(&self) -> CmdResult<()> {
        Ok(())
    }
    /// The host. A relay command never writes the Live telemetry switch into it: a value read
    /// here could be older than a switch-off the telemetry settings command just gave the
    /// host (`RelayHost::sync_telemetry_on`, the only writer besides the start).
    fn relay(&self) -> &crate::relay::RelayHost {
        self.relay_host()
    }
    /// Settings, sign-in, connection, what is sent and why not (reads the keyring only once
    /// an address is set).
    fn relay_status(&self) -> CmdResult<RelayStatus> {
        Ok(self.relay().status())
    }
    /// Save the switch, address, room, member name, groups and (optionally) the room
    /// password. Switching off keeps the sign-in (`relay_sign_out` removes it).
    fn set_relay_settings(&self, req: RelaySettingsRequest) -> CmdResult<RelayStatus> {
        self.relay().set_settings(req)
    }
    /// Sharing off and nothing else changed, whatever the other settings hold.
    fn relay_stop_sharing(&self) -> CmdResult<()> {
        self.relay().stop_sharing()
    }
    /// The relay's Discord sign-in in the system browser; waits for it (or
    /// `relay_cancel_sign_in`).
    fn relay_sign_in(&self) -> CmdResult<RelayStatus> {
        self.relay().sign_in()
    }
    fn relay_cancel_sign_in(&self) -> CmdResult<RelayStatus> {
        Ok(self.relay().cancel_sign_in())
    }
    /// The fallback: a client token copied from the relay's page, kept for the relay in
    /// Settings.
    fn relay_paste_token(&self, req: RelayTokenRequest) -> CmdResult<RelayStatus> {
        self.relay().paste_token(req)
    }
    fn relay_sign_out(&self) -> CmdResult<RelayStatus> {
        self.relay().sign_out()
    }
    /// Connect again now (after a refusal, a replaced connection or during a wait).
    fn relay_retry(&self) -> CmdResult<RelayStatus> {
        Ok(self.relay().retry())
    }
    /// A join link for the confirm dialog; changes nothing.
    fn relay_parse_link(&self, req: RelayLinkRequest) -> CmdResult<RelayLinkCheck> {
        Ok(self.relay().parse_link(&req.link))
    }
    /// After the user confirmed: the link again, its address and room saved and its invite
    /// kept. Turns nothing on.
    fn relay_accept_join(&self, req: RelayLinkRequest) -> CmdResult<RelayStatus> {
        #[cfg(feature = "relay-plugin")]
        if !self.relay().on() {
            self.relay().join_before_on(&req.link)?;
            self.relay_turn_plugin_on()?;
        }
        self.relay().accept_join(&req.link)
    }
    /// The join link that opened the app (`crate::deeplink`), cleared; `null` when none is
    /// waiting or it is older than 10 minutes. Changes nothing else.
    fn relay_pending_link(&self) -> CmdResult<Option<RelayPendingLink>> {
        Ok(crate::deeplink::take_pending(self.relay()))
    }
    /// The user closed the dialog without fetching the link: forget it.
    fn relay_dismiss_link(&self) -> CmdResult<()> {
        self.relay_host().links().dismiss();
        Ok(())
    }
    /// The teammates in the room now, from memory. Only the app's own windows may ask: the main
    /// one, the displays (`display-commands.json`) and the game overlay
    /// (`game-overlay-commands.json`), the one that draws them over the game, where a capture of
    /// the monitor sees them. No LAN, OBS, bridge or MCP route knows it.
    /// A build without the relay refuses, so a design's team parts can say why they are empty.
    fn relay_team(&self) -> CmdResult<RelayTeam> {
        self.relay().team_for_window()
    }
    /// The user's press of Need help (`on: false`: take it back).
    fn relay_need_help(&self, req: RelayNeedHelp) -> CmdResult<RelayTeam> {
        self.relay().need_help(req.on)
    }
    /// The answer to the reconnect question (Reconnect, Not now, Dismiss, Try again), or Stay
    /// connected while the game is closed.
    fn relay_answer(&self, req: RelayAnswerRequest) -> CmdResult<RelayStatus> {
        self.relay().answer(req.answer)
    }

    /// Another pass of the plugin host, after the relay host closed its gate by itself.
    fn relay_slot_changed(&self) {}
    /// What the window asks or offers about the relay settings of 2.0 to 2.2; all `false` where
    /// the relay is not a plugin the user installs.
    fn relay_slot(&self) -> CmdResult<RelaySlot> {
        Ok(self.relay().slot_facts())
    }
    fn relay_slot_answer(&self, req: RelaySlotAnswerRequest) -> CmdResult<RelaySlot> {
        self.relay().slot_answer(req.answer)
    }
    /// "Remove saved relay sign-in". Needs no plugin.
    fn relay_forget_saved(&self) -> CmdResult<RelaySlot> {
        let done = self.relay().forget_saved();
        self.relay_slot_changed();
        done
    }
    /// Is the saved relay at an address on the user's own network that they have not allowed yet?
    /// Looks its name up; connects to nothing.
    fn relay_check_address(&self) -> CmdResult<RelayAddressNeed> {
        self.relay().check_address()
    }
    /// The user allowed what [`Self::relay_check_address`] named, for that address alone.
    fn relay_confirm_address(&self, req: RelayAddressNeed) -> CmdResult<RelayStatus> {
        self.relay().allow_address(&req)
    }
}

macro_rules! relay_commands {
    ($( $name:ident ( $($arg:ident : $ty:ty),* ) -> $ret:ty ;)*) => {
        $(
            #[tauri::command(rename_all = "snake_case")]
            pub async fn $name(
                state: tauri::State<'_, BackendState>,
                $($arg: $ty),*
            ) -> CmdResult<$ret> {
                run(&state, move |b| b.$name($($arg),*)).await
            }
        )*
    };
}

relay_commands! {
    relay_status() -> RelayStatus;
    set_relay_settings(req: RelaySettingsRequest) -> RelayStatus;
    relay_sign_in() -> RelayStatus;
    relay_cancel_sign_in() -> RelayStatus;
    relay_paste_token(req: RelayTokenRequest) -> RelayStatus;
    relay_sign_out() -> RelayStatus;
    relay_retry() -> RelayStatus;
    relay_parse_link(req: RelayLinkRequest) -> RelayLinkCheck;
    relay_accept_join(req: RelayLinkRequest) -> RelayStatus;
    relay_pending_link() -> Option<RelayPendingLink>;
    relay_dismiss_link() -> ();
    relay_team() -> RelayTeam;
    relay_need_help(req: RelayNeedHelp) -> RelayTeam;
    relay_answer(req: RelayAnswerRequest) -> RelayStatus;
    relay_slot() -> RelaySlot;
    relay_slot_answer(req: RelaySlotAnswerRequest) -> RelaySlot;
    relay_forget_saved() -> RelaySlot;
    relay_check_address() -> RelayAddressNeed;
    relay_confirm_address(req: RelayAddressNeed) -> RelayStatus;
}

/// Command names, in handler order (the TS client's `RELAY_COMMANDS` matches).
pub const RELAY_COMMAND_NAMES: &[&str] = &[
    "relay_status",
    "set_relay_settings",
    "relay_sign_in",
    "relay_cancel_sign_in",
    "relay_paste_token",
    "relay_sign_out",
    "relay_retry",
    "relay_parse_link",
    "relay_accept_join",
    "relay_pending_link",
    "relay_dismiss_link",
    "relay_team",
    "relay_need_help",
    "relay_answer",
    "relay_slot",
    "relay_slot_answer",
    "relay_forget_saved",
    "relay_check_address",
    "relay_confirm_address",
];
