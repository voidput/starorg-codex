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

pub mod addr;
pub mod filter;
pub mod groups;
pub mod link;
pub mod protocol;
pub mod publisher;
pub mod rooms;
pub mod secret;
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

/// The relay's label rule (room and member names): 1 to 32 bytes after trimming, no control
/// characters. Returns the trimmed label.
pub fn normalize_label(input: &str) -> Option<String> {
    let s = input.trim();
    (!s.is_empty() && s.len() <= 32 && !s.chars().any(char::is_control)).then(|| s.to_string())
}

/// Characters that are not control characters but reorder, hide or break the text around
/// them: Unicode format characters (bidi embeddings, overrides and isolates, zero-width
/// characters, the BOM, tags...) and the line / paragraph separators.
pub(crate) fn is_hidden_format(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}'
            | '\u{0600}'..='\u{0605}'
            | '\u{061C}'
            | '\u{06DD}'
            | '\u{070F}'
            | '\u{180E}'
            | '\u{200B}'..='\u{200F}'
            | '\u{2028}'..='\u{202E}'
            | '\u{2060}'..='\u{206F}'
            | '\u{FEFF}'
            | '\u{FFF9}'..='\u{FFFB}'
            | '\u{110BD}'
            | '\u{1BCA0}'..='\u{1BCA3}'
            | '\u{1D173}'..='\u{1D17A}'
            | '\u{E0000}'..='\u{E007F}'
    )
}

/// [`normalize_label`] for a label shown next to something the user has to judge (a join
/// link's room in the confirm dialog, the member name a relay reports): also refuses
/// invisible format characters, so the text cannot reorder or hide what sits beside it.
pub fn display_label(input: &str) -> Option<String> {
    normalize_label(input).filter(|s| !s.chars().any(is_hidden_format))
}

#[cfg(test)]
mod tests {
    use super::{display_label, normalize_label};

    #[test]
    fn display_label_refuses_format_characters() {
        assert_eq!(
            display_label(" Night Ops é ").as_deref(),
            Some("Night Ops é")
        );
        for bad in [
            "a\u{202e}b",
            "a\u{200b}b",
            "a\u{200d}b",
            "\u{2066}a\u{2069}",
            "\u{feff}a",
            "a\u{2028}b",
            "a\u{e0041}",
            "a\u{7}b",
        ] {
            assert_eq!(display_label(bad), None, "{bad:?}");
        }
        // The relay's own rule stays as it is.
        assert!(normalize_label("a\u{202e}b").is_some());
    }

    #[test]
    fn label_rule() {
        assert_eq!(normalize_label("  alpha ").as_deref(), Some("alpha"));
        assert_eq!(
            normalize_label(&"a".repeat(32)).as_deref(),
            Some(&*"a".repeat(32))
        );
        assert_eq!(normalize_label(&"a".repeat(33)), None);
        assert_eq!(normalize_label("   "), None);
        assert_eq!(normalize_label(""), None);
        assert_eq!(normalize_label("al\u{7}pha"), None);
        assert_eq!(normalize_label("al\npha"), None);
        // 32 bytes, not 32 characters: 11 three-byte characters are 33 bytes.
        assert_eq!(normalize_label(&"€".repeat(11)), None);
        assert!(normalize_label(&"€".repeat(10)).is_some());
    }
}
