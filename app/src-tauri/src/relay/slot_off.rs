//! The commands of `contract::relay_slot` where the relay is not a plugin the user installs.

use super::*;
use crate::contract::relay_slot::{RelayAddressNeed, RelaySlot, RelaySlotAnswer};

impl RelayHost {
    pub fn slot_facts(&self) -> RelaySlot {
        RelaySlot::default()
    }

    /// No plugin to install here.
    pub(super) fn no_package(&self) -> bool {
        false
    }

    /// Stop sharing with the plugin off: it is off with it.
    pub(super) fn stop_closed(&self) -> CmdResult<()> {
        self.need_on()
    }

    pub fn slot_answer(&self, _: RelaySlotAnswer) -> CmdResult<RelaySlot> {
        Err(not_available())
    }

    pub fn forget_saved(&self) -> CmdResult<RelaySlot> {
        Err(not_available())
    }

    /// The built-in relay asks for no address.
    pub fn check_address(&self) -> CmdResult<RelayAddressNeed> {
        Ok(RelayAddressNeed::default())
    }

    pub fn allow_address(&self, _: &RelayAddressNeed) -> CmdResult<RelayStatus> {
        Err(not_available())
    }
}
