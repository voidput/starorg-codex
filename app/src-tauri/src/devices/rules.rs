//! The Linux access rule a user saves by hand (v2-virpil-leds.md, "Linux"; devices spec
//! section 12, the `no_access` state). Data per vendor: the app shows it with Copy buttons
//! and never installs it, never runs the commands and never changes a system file.

use crate::contract::devices::LinuxRule;

/// Virpil's USB vendor id.
pub const VIRPIL_VENDOR: u16 = 0x3344;

/// The rule for a device of `vendor`, on Linux only. `None`: no rule is known for it.
pub fn linux_rule(vendor: u16) -> Option<LinuxRule> {
    if !cfg!(target_os = "linux") && !cfg!(test) {
        return None;
    }
    rule_for(vendor)
}

/// The rule whatever the system (tests and the mock show the card on every system).
pub fn rule_for(vendor: u16) -> Option<LinuxRule> {
    match vendor {
        // The file name sorts before 73-seat-late.rules, or `uaccess` does nothing.
        VIRPIL_VENDOR => Some(LinuxRule {
            file: "/etc/udev/rules.d/70-starorg-codex-virpil.rules".into(),
            rule: "KERNEL==\"hidraw*\", ATTRS{idVendor}==\"3344\", TAG+=\"uaccess\"".into(),
            commands: vec![
                "sudo udevadm control --reload".into(),
                "sudo udevadm trigger".into(),
            ],
            note: "The rule lets the logged-in user open every hidraw node of Virpil devices, \
                   for every program that user runs, not only this app."
                .into(),
        }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_virpil_rule_names_hidraw_and_uaccess_and_sorts_before_seat_late() {
        let r = rule_for(VIRPIL_VENDOR).unwrap();
        assert!(r.rule.contains("hidraw") && r.rule.contains("uaccess"));
        let name = r.file.rsplit('/').next().unwrap();
        assert!(name < "73-seat-late.rules", "{name}");
        assert_eq!(r.commands.len(), 2);
        assert!(rule_for(0xffff).is_none());
    }
}
