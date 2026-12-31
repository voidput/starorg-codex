//! The Telemetry relay as a plugin the user installs, beside what [`super::relay`] says of it
//! (docs/plans/specs/relay-plugin.md, section 6): what 2.0 to 2.2 left on this PC, and the
//! relay addresses on the user's own network. Mirrored in `app/src/lib/contract/relay.ts`.
//!
//! In a build where the relay is built in, or not there at all, [`RelaySlot`] is all `false` and
//! the commands that change something are refused.

use serde::{Deserialize, Serialize};

/// `relay_slot`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelaySlot {
    /// The relay is a plugin the user installs in this build.
    pub slot: bool,
    /// Show the note that it is a plugin now. Once.
    pub note: bool,
    /// Ask "Use your saved relay settings?". Once.
    pub import: Option<RelayImport>,
    /// Offer "Remove saved relay sign-in". Nobody looked into the keyring.
    pub saved_sign_in: bool,
    /// The sign-in of 2.0 to 2.2 could not be removed from the keyring.
    pub left_in_keyring: bool,
}

/// The saved settings of 2.0 to 2.2.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelayImport {
    /// The relay's host, or the text as saved when it is no address.
    pub relay: String,
    pub room: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelaySlotAnswer {
    /// The note was answered, either way.
    NoteSeen,
    /// Take the saved settings and the sign-in over. Sharing and See my team stay off.
    UseSaved,
    /// Take nothing over, and do not ask again.
    StartFresh,
    /// After an uninstall: the relay address and room go too.
    ForgetAddress,
}

/// `relay_slot_answer`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelaySlotAnswerRequest {
    pub answer: RelaySlotAnswer,
}

/// `relay_check_address` and `relay_confirm_address`: the saved relay is on the user's own
/// network (`private`) or on this PC (`loopback`), and they have not allowed that yet.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelayAddressNeed {
    /// The address asked about; a confirmation for another one is refused.
    pub origin: String,
    pub private: bool,
    pub loopback: bool,
}
