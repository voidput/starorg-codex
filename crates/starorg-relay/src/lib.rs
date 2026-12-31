//! Telemetry relay publisher (docs/plans/specs/telemetry-relay.md): the app's side of
//! sc-tel-relay's protocol version 2 (`GET /ws`, JSON text frames). It sends, and receives the
//! room only when asked to ([`Mode`], docs/plans/specs/relay-party-fleet.md).
//!
//! Everything here is opt-in data handling for the app; nothing in this crate turns anything
//! on by itself:
//!
//! - [`link`]: the `starorg-codex://relay/join?...` link, parsed into data for a confirm
//!   dialog ([`JoinRequest`]);
//! - [`addr`]: a relay address typed in Settings ([`RelayAddress`]);
//! - [`groups`]: the data groups, every one off by default ([`Selection`]);
//! - [`filter`]: the allowlist that builds what leaves the PC from a telemetry frame;
//! - [`protocol`]: hello / welcome / state messages and limits;
//! - [`publisher`]: the WebSocket task (rate limit, heartbeat, reconnect, typed status);
//! - [`team`]: the teammates in the room, by allowlist from what the relay sends, in RAM only;
//! - [`signin`]: the relay's native sign-in (loopback redirect + PKCE) and token refresh;
//! - [`secret`]: tokens and passwords that never show in `Debug`, logs or error text.
//!
//! Only the desktop app may depend on this crate: the CLI and the MCP server must never link
//! an HTTP or WebSocket client.
//!
//! The pure rules (link, address, groups, filter, the room shapes, secrets, the label rules)
//! live in `starorg-share` and are re-exported here under their old paths.

pub use starorg_share::{addr, filter, groups, link, secret};
pub mod protocol;
pub mod publisher;
pub mod rooms;
pub mod signin;
pub mod team;

pub use addr::{AddressError, RelayAddress};
pub use filter::{frame_data, help_data, session_data, signals_data};
pub use groups::{Group, Selection};
pub use link::{JoinRequest, LinkError, parse_join_link};
pub use protocol::{Door, Kind, Limits, Mode};
pub use publisher::{HelpCall, Publisher, PublisherConfig, Status};
pub use rooms::{MyRoom, MyRooms, RoomId, WelcomeRoom};
pub use secret::{ClientToken, InviteCode, Secret, TokenClaims, TokenError};
pub use signin::{AuthError, CallbackListener, LoginStart, TokenGrant};
pub use team::{Team, TeamLink};

pub(crate) use starorg_share::is_hidden_format;
pub use starorg_share::{display_label, normalize_label};
