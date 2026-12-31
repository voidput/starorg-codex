//! The app link the relay's web page offers ("Open in Star Org Codex"):
//!
//! ```text
//! starorg-codex://relay/join?v=1&relay=<https origin>&room=<room>&invite=<32 hex>
//! ```
//!
//! A parsed link is data for a confirmation dialog and nothing else: it never turns
//! telemetry or sharing on and never selects a data group (spec, "Join link").

use crate::addr::{AddressError, RelayAddress};
use crate::display_label;
use crate::secret::InviteCode;
use url::Url;

pub const SCHEME: &str = "starorg-codex";
/// The only link version this app knows.
pub const LINK_VERSION: &str = "1";
/// Longest link accepted.
const MAX_LINK: usize = 2048;

/// Why a link was refused. Messages are for the user; none carries a part of the link.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LinkError {
    #[error("this is not a Star Org Codex relay join link")]
    NotAJoinLink,
    #[error("this link needs a newer version of Star Org Codex")]
    UnsupportedVersion,
    #[error("the link has no {0}")]
    Missing(&'static str),
    #[error("the link has {0} more than once")]
    Duplicate(&'static str),
    #[error("the link's relay address is not usable: {0}")]
    BadRelay(AddressError),
    #[error("the link's room name is not valid")]
    BadRoom,
    #[error("the link's invite code is not valid")]
    BadInvite,
}

/// What a join link asks for, to be shown in a confirmation dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinRequest {
    pub relay: RelayAddress,
    pub room: String,
    pub invite: InviteCode,
}

/// Parse a `starorg-codex://relay/join?...` link. Unknown parameters are ignored; a known
/// parameter given twice is refused.
pub fn parse_join_link(link: &str) -> Result<JoinRequest, LinkError> {
    let link = link.trim();
    if link.len() > MAX_LINK {
        return Err(LinkError::NotAJoinLink);
    }
    let url = Url::parse(link).map_err(|_| LinkError::NotAJoinLink)?;
    let is_join = url.scheme() == SCHEME
        && url
            .host_str()
            .is_some_and(|h| h.eq_ignore_ascii_case("relay"))
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.path() == "/join"
        && url.fragment().is_none();
    if !is_join {
        return Err(LinkError::NotAJoinLink);
    }

    let (mut v, mut relay, mut room, mut invite) = (None, None, None, None);
    for (key, value) in url.query_pairs() {
        let (slot, name) = match key.as_ref() {
            "v" => (&mut v, "version"),
            "relay" => (&mut relay, "relay address"),
            "room" => (&mut room, "room"),
            "invite" => (&mut invite, "invite code"),
            _ => continue,
        };
        if slot.is_some() {
            return Err(LinkError::Duplicate(name));
        }
        *slot = Some(value.into_owned());
    }

    match v.as_deref() {
        None => return Err(LinkError::Missing("version")),
        Some(LINK_VERSION) => {}
        Some(_) => return Err(LinkError::UnsupportedVersion),
    }
    let relay = relay.ok_or(LinkError::Missing("relay address"))?;
    let relay = RelayAddress::parse_link_origin(&relay).map_err(LinkError::BadRelay)?;
    let room = room.ok_or(LinkError::Missing("room"))?;
    // The room is shown in the confirm dialog next to the relay's host: no bidi overrides or
    // zero-width characters that could reorder or hide text there.
    let room = display_label(&room).ok_or(LinkError::BadRoom)?;
    let invite = invite.ok_or(LinkError::Missing("invite code"))?;
    let invite = InviteCode::parse(&invite).ok_or(LinkError::BadInvite)?;
    Ok(JoinRequest {
        relay,
        room,
        invite,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const CODE: &str = "0123456789abcdef0123456789abcdef";

    fn link(query: &str) -> String {
        format!("starorg-codex://relay/join?{query}")
    }

    #[test]
    fn accepts_the_relay_example() {
        let j = parse_join_link(&link(&format!(
            "v=1&relay=https%3A%2F%2Frelay.example.org&room=alpha&invite={CODE}"
        )))
        .unwrap();
        assert_eq!(j.relay.origin(), "https://relay.example.org");
        assert_eq!(j.relay.ws_url(), "wss://relay.example.org/ws");
        assert_eq!(j.relay.auth_base(), "https://relay.example.org");
        assert_eq!(j.room, "alpha");
        assert_eq!(j.invite.expose_secret(), CODE);
        // The invite never shows in Debug.
        assert!(!format!("{j:?}").contains(CODE));
    }

    #[test]
    fn accept_table() {
        for (query, room, ws) in [
            // Unencoded origin, unknown params ignored, any order.
            (
                format!("invite={CODE}&x=1&room=alpha&relay=https://relay.example.org&v=1&x=2"),
                "alpha",
                "wss://relay.example.org/ws",
            ),
            // Port, trailing slash, room with a space and non-ASCII, trimmed.
            (
                format!(
                    "v=1&relay=https%3A%2F%2Frelay.example.org%3A8443%2F&room=%20Night%20Ops%20%C3%A9%20&invite={CODE}"
                ),
                "Night Ops é",
                "wss://relay.example.org:8443/ws",
            ),
            // Loopback over http.
            (
                format!("v=1&relay=http%3A%2F%2F127.0.0.1%3A8080&room=test&invite={CODE}"),
                "test",
                "ws://127.0.0.1:8080/ws",
            ),
            (
                format!("v=1&relay=http%3A%2F%2Flocalhost%3A8080&room=test&invite={CODE}"),
                "test",
                "ws://localhost:8080/ws",
            ),
            (
                format!("v=1&relay=http%3A%2F%2F%5B%3A%3A1%5D%3A8080&room=test&invite={CODE}"),
                "test",
                "ws://[::1]:8080/ws",
            ),
            // Upper-case hex is accepted and stored lower case.
            (
                format!(
                    "v=1&relay=https%3A%2F%2Fr.example.org&room=a&invite={}",
                    CODE.to_uppercase()
                ),
                "a",
                "wss://r.example.org/ws",
            ),
        ] {
            let j = parse_join_link(&link(&query)).unwrap_or_else(|e| panic!("{query}: {e}"));
            assert_eq!(j.room, room, "{query}");
            assert_eq!(j.relay.ws_url(), ws, "{query}");
            assert_eq!(j.invite.expose_secret(), CODE);
        }
    }

    #[test]
    fn refuse_table() {
        use LinkError::*;
        let ok_rest = format!("relay=https%3A%2F%2Frelay.example.org&room=alpha&invite={CODE}");
        let cases: Vec<(String, LinkError)> = vec![
            // Not the join link.
            (format!("https://relay/join?v=1&{ok_rest}"), NotAJoinLink),
            (format!("starorg://relay/join?v=1&{ok_rest}"), NotAJoinLink),
            (
                format!("starorg-codex://other/join?v=1&{ok_rest}"),
                NotAJoinLink,
            ),
            (
                format!("starorg-codex://relay/leave?v=1&{ok_rest}"),
                NotAJoinLink,
            ),
            (
                format!("starorg-codex://relay/join/?v=1&{ok_rest}"),
                NotAJoinLink,
            ),
            (
                format!("starorg-codex://relay:99/join?v=1&{ok_rest}"),
                NotAJoinLink,
            ),
            (
                format!("starorg-codex://u@relay/join?v=1&{ok_rest}"),
                NotAJoinLink,
            ),
            (
                format!("starorg-codex://relay/join?v=1&{ok_rest}#x"),
                NotAJoinLink,
            ),
            ("not a link".into(), NotAJoinLink),
            (
                link(&format!("v=1&{ok_rest}&pad={}", "x".repeat(MAX_LINK))),
                NotAJoinLink,
            ),
            // Version.
            (link(&ok_rest), Missing("version")),
            (link(&format!("v=2&{ok_rest}")), UnsupportedVersion),
            (link(&format!("v=&{ok_rest}")), UnsupportedVersion),
            (link(&format!("v=1&v=1&{ok_rest}")), Duplicate("version")),
            // Relay.
            (
                link(&format!("v=1&room=alpha&invite={CODE}")),
                Missing("relay address"),
            ),
            (
                link(&format!(
                    "v=1&relay=http%3A%2F%2Frelay.example.org&room=alpha&invite={CODE}"
                )),
                BadRelay(AddressError::Insecure),
            ),
            (
                link(&format!(
                    "v=1&relay=wss%3A%2F%2Frelay.example.org&room=alpha&invite={CODE}"
                )),
                BadRelay(AddressError::Scheme),
            ),
            (
                link(&format!(
                    "v=1&relay=https%3A%2F%2Fu%3Ap%40relay.example.org&room=alpha&invite={CODE}"
                )),
                BadRelay(AddressError::Userinfo),
            ),
            (
                link(&format!(
                    "v=1&relay=https%3A%2F%2Frelay.example.org%2Fws&room=alpha&invite={CODE}"
                )),
                BadRelay(AddressError::Path),
            ),
            (
                link(&format!(
                    "v=1&relay=https%3A%2F%2Frelay.example.org%3Fa%3D1&room=alpha&invite={CODE}"
                )),
                BadRelay(AddressError::Query),
            ),
            (
                link(&format!(
                    "v=1&relay=https%3A%2F%2Frelay.example.org%23x&room=alpha&invite={CODE}"
                )),
                BadRelay(AddressError::Fragment),
            ),
            (
                link(&format!(
                    "v=1&relay=https%3A%2F%2Fa.example.org&relay=https%3A%2F%2Fb.example.org&room=alpha&invite={CODE}"
                )),
                Duplicate("relay address"),
            ),
            // Room.
            (
                link(&format!(
                    "v=1&relay=https%3A%2F%2Fr.example.org&invite={CODE}"
                )),
                Missing("room"),
            ),
            (
                link(&format!(
                    "v=1&relay=https%3A%2F%2Fr.example.org&room=%20%20&invite={CODE}"
                )),
                BadRoom,
            ),
            (
                link(&format!(
                    "v=1&relay=https%3A%2F%2Fr.example.org&room={}&invite={CODE}",
                    "a".repeat(33)
                )),
                BadRoom,
            ),
            (
                link(&format!(
                    "v=1&relay=https%3A%2F%2Fr.example.org&room=a%0Ab&invite={CODE}"
                )),
                BadRoom,
            ),
            // Bidi override, zero-width space, isolate: they could reorder or hide text next
            // to the host name in the confirm dialog.
            (
                link(&format!(
                    "v=1&relay=https%3A%2F%2Fr.example.org&room=a%E2%80%AEb&invite={CODE}"
                )),
                BadRoom,
            ),
            (
                link(&format!(
                    "v=1&relay=https%3A%2F%2Fr.example.org&room=a%E2%80%8Bb&invite={CODE}"
                )),
                BadRoom,
            ),
            (
                link(&format!(
                    "v=1&relay=https%3A%2F%2Fr.example.org&room=%E2%81%A6a%E2%81%A9&invite={CODE}"
                )),
                BadRoom,
            ),
            (
                link(&format!(
                    "v=1&relay=https%3A%2F%2Fr.example.org&room=a&room=b&invite={CODE}"
                )),
                Duplicate("room"),
            ),
            // Invite.
            (
                link("v=1&relay=https%3A%2F%2Fr.example.org&room=a"),
                Missing("invite code"),
            ),
            (
                link("v=1&relay=https%3A%2F%2Fr.example.org&room=a&invite=0123"),
                BadInvite,
            ),
            (
                link(&format!(
                    "v=1&relay=https%3A%2F%2Fr.example.org&room=a&invite={}z",
                    &CODE[..31]
                )),
                BadInvite,
            ),
            (
                link(&format!(
                    "v=1&relay=https%3A%2F%2Fr.example.org&room=a&invite={CODE}&invite={CODE}"
                )),
                Duplicate("invite code"),
            ),
        ];
        for (input, want) in cases {
            assert_eq!(parse_join_link(&input), Err(want), "{input}");
        }
    }
}
