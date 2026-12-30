//! The ceiling check of a sandboxed plugin package (plugin-sandbox spec section 5, "The slot",
//! and section 13, "capabilities within the ceiling").
//!
//! In 2.3 a package is never registered: it runs inside a compiled-in slot whose manifest stub
//! is the **ceiling**. [`within_ceiling`] compares the package's manifest with that stub and
//! refuses a package that has another id, that asks for any capability or value the stub does
//! not have, or that has a key no package ever has (`publish`, `frames`, `trusted`, `screen`, a
//! signal source other than the game). A package's `party` is ignored: it gives no trust, and
//! the row shows the stub's.
//!
//! Pure: no state, no input panics it, and the error names a key, never a value of either
//! manifest.

use std::fmt;

use starorg_signals::Source;

use crate::manifest::{Manifest, net_within};

/// Why a package's manifest is above its slot's ceiling. A closed list; `&'static str` is the
/// dotted key it is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CeilingError {
    /// The package's id is not the slot's.
    OtherId,
    /// A key no package may have, whatever the stub says: `capabilities.publish`, `frames`,
    /// `trusted`, `screen`, or `signal_sources` naming more than the game.
    NeverInAPackage(&'static str),
    /// The package asks for more under this key than the stub allows.
    AboveCeiling(&'static str),
}

impl fmt::Display for CeilingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CeilingError::OtherId => f.write_str("the package's id is not the slot's"),
            CeilingError::NeverInAPackage(key) => {
                write!(f, "{key} is never given to a plugin package")
            }
            CeilingError::AboveCeiling(key) => {
                write!(f, "{key} asks for more than this slot allows")
            }
        }
    }
}

impl std::error::Error for CeilingError {}

fn subset<T: PartialEq>(package: &[T], stub: &[T]) -> bool {
    package.iter().all(|x| stub.contains(x))
}

/// Checks a package's manifest against the slot stub's (the ceiling). Stops at the first
/// problem, in this order: the id, the keys no package has, then each capability.
pub fn within_ceiling(package: &Manifest, stub: &Manifest) -> Result<(), CeilingError> {
    if package.id != stub.id {
        return Err(CeilingError::OtherId);
    }
    let p = &package.capabilities;
    let s = &stub.capabilities;

    // Rule 2 of section 5: never for anything not compiled in, whatever the stub says.
    for (key, used) in [
        ("capabilities.publish", !p.publish.is_empty()),
        ("capabilities.frames", !p.frames.is_empty()),
        ("capabilities.trusted", !p.trusted.is_empty()),
        ("capabilities.screen", p.screen),
        (
            "capabilities.signal_sources",
            p.signal_sources.has(Source::Replay) || p.signal_sources.has(Source::Mock),
        ),
    ] {
        if used {
            return Err(CeilingError::NeverInAPackage(key));
        }
    }

    let d = &package.depends;
    let sd = &stub.depends;
    let storage_ok = match (p.storage, s.storage) {
        (None, _) => true,
        (Some(_), None) => false,
        (Some(want), Some(cap)) => want <= cap,
    };
    let hid_ok = p.hid.iter().all(|e| {
        s.hid.iter().any(|c| {
            c.vendor == e.vendor
                && c.usage_page == e.usage_page
                && subset(&e.feature_reports, &c.feature_reports)
        })
    });
    for (key, ok) in [
        ("plugin.kind", subset(&package.kinds, &stub.kinds)),
        ("depends.requires", subset(&d.requires, &sd.requires)),
        ("depends.optional", subset(&d.optional, &sd.optional)),
        ("depends.holds", !d.holds || sd.holds),
        (
            "capabilities.signals",
            subset(p.selector().ids(), s.selector().ids()),
        ),
        // Only the game is left here (checked above); kept so a stub without it refuses.
        (
            "capabilities.signal_sources",
            !p.signal_sources.has(Source::Game) || s.signal_sources.has(Source::Game),
        ),
        (
            "capabilities.net",
            p.net.iter().all(|e| s.net.iter().any(|c| net_within(e, c))),
        ),
        ("capabilities.storage", storage_ok),
        ("capabilities.actions", !p.actions || s.actions),
        ("capabilities.hid", hid_ok),
        ("capabilities.shared", subset(&p.shared, &s.shared)),
        (
            "capabilities.user_origin",
            subset(&p.user_origin, &s.user_origin),
        ),
        ("capabilities.sign_in", !p.sign_in || s.sign_in),
        ("capabilities.secrets", subset(&p.secrets, &s.secrets)),
        ("capabilities.team", !p.team || s.team),
        ("capabilities.log", p.log <= s.log),
        ("capabilities.data", p.data <= s.data),
        ("capabilities.values", p.values <= s.values),
        ("capabilities.content", subset(&p.content, &s.content)),
        // Without the key a plugin gets the default, or the row's cap when that is lower: a stub
        // that names no memory allows no package to name one.
        ("capabilities.memory", p.memory <= s.memory),
    ] {
        if !ok {
            return Err(CeilingError::AboveCeiling(key));
        }
    }
    Ok(())
}
