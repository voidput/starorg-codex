//! The pure rules of the telemetry relay (docs/plans/specs/telemetry-relay.md), shared by the
//! app and `starorg-relay` (which re-exports all of it under its old paths): no socket, no HTTP,
//! no async runtime, no clock.
//!
//! - [`link`]: the `starorg-codex://relay/join?...` link, parsed into data for a confirm
//!   dialog ([`JoinRequest`]);
//! - [`addr`]: a relay address typed in Settings ([`RelayAddress`]);
//! - [`groups`]: the data groups, every one off by default ([`Selection`]);
//! - [`filter`]: the allowlist that builds what leaves the PC from a telemetry frame;
//! - [`rooms`]: room ids, the "my rooms" answer and its limits;
//! - [`secret`]: tokens and passwords that never show in `Debug`, logs or error text;
//! - [`team`]: the team the window reads, its text rules, aging and the alert counters;
//! - the label rules ([`normalize_label`], [`display_label`]) and the relay's close text
//!   ([`clean_reason`]).
//!
//! Only the desktop app, `starorg-relay`, `starorg-plugin-host` (which rebuilds a sandboxed
//! plugin's team into [`team::Team`]) and `starorg-plugin-net` (the host's network services for
//! sandboxed plugins) may depend on this crate for now.

pub mod addr;
pub mod filter;
pub mod groups;
pub mod link;
pub mod rooms;
pub mod secret;
pub mod team;

pub use addr::{AddressError, RelayAddress};
pub use filter::{frame_data, help_data, session_data, signals_data};
pub use groups::{Group, Selection};
pub use link::{JoinRequest, LinkError, parse_join_link};
pub use rooms::{MyRoom, MyRooms, RoomId, WelcomeRoom};
pub use secret::{ClientToken, InviteCode, Secret, TokenClaims, TokenError};

/// The relay's label rule (room and member names): 1 to 32 bytes after trimming, no control
/// characters. Returns the trimmed label.
pub fn normalize_label(input: &str) -> Option<String> {
    let s = input.trim();
    (!s.is_empty() && s.len() <= 32 && !s.chars().any(char::is_control)).then(|| s.to_string())
}

/// Characters that are not control characters but reorder, hide or break the text around
/// them: Unicode format characters (bidi embeddings, overrides and isolates, zero-width
/// characters, the BOM, tags...) and the line / paragraph separators.
#[doc(hidden)]
pub fn is_hidden_format(c: char) -> bool {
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

/// The relay's close text, shortened and without control or invisible format characters
/// (bidi overrides, zero-width characters...).
#[doc(hidden)]
pub fn clean_reason(reason: &str, fallback: &str) -> String {
    let r: String = reason
        .chars()
        .filter(|c| !c.is_control() && !is_hidden_format(*c))
        .take(120)
        .collect();
    if r.trim().is_empty() {
        fallback.to_string()
    } else {
        r
    }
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
