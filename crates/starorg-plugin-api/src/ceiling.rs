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
//! A **private plugin** (section 22.15) has no stub of its own to be held to: its slot is one of
//! the two private rows, whose stub can name no host. [`within_private_maximum`] is its ceiling,
//! compiled in.
//!
//! Pure: no state, no input panics it, and the error names a key, never a value of either
//! manifest.

use std::fmt;

use starorg_signals::Source;

use crate::manifest::{
    LogGrant, Manifest, OpenTarget, PluginKind, SecretGrant, SettingField, SettingType,
    SettingValue, net_entry, net_within,
};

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
    /// A private package asks for `sign_in` or `secrets` and has no `[sign_in]` table: there is
    /// no place to sign in at, and nothing to keep a secret of.
    NoSignInHost,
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
            CeilingError::NoSignInHost => {
                f.write_str("the package asks for a sign-in and names no host for it ([sign_in])")
            }
        }
    }
}

impl std::error::Error for CeilingError {}

fn subset<T: PartialEq>(package: &[T], stub: &[T]) -> bool {
    package.iter().all(|x| stub.contains(x))
}

/// Rule 2 of section 5: never for anything not compiled in, whatever the stub says.
fn never_in_a_package(package: &Manifest) -> Result<(), CeilingError> {
    let p = &package.capabilities;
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
    Ok(())
}

/// Checks a package's manifest against the slot stub's (the ceiling). Stops at the first
/// problem, in this order: the id, the keys no package has, then each capability.
pub fn within_ceiling(package: &Manifest, stub: &Manifest) -> Result<(), CeilingError> {
    if package.id != stub.id {
        return Err(CeilingError::OtherId);
    }
    let p = &package.capabilities;
    let s = &stub.capabilities;

    never_in_a_package(package)?;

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
        ("capabilities.links", !p.links || s.links),
        ("capabilities.opens", !p.opens || s.opens),
        // The stub names the addresses; a screen of the app needs no naming.
        (
            "opens",
            package.opens.iter().all(|o| {
                matches!(o.target, OpenTarget::Screen(_))
                    || stub.opens.iter().any(|c| o.target.within(&c.target))
            }),
        ),
    ] {
        if !ok {
            return Err(CeilingError::AboveCeiling(key));
        }
    }
    Ok(())
}

/// A private package that asks for `sign_in` or `secrets` says where it signs in. Not for its
/// slot's stub, which can name no host.
pub fn names_its_sign_in(package: &Manifest) -> Result<(), CeilingError> {
    let c = &package.capabilities;
    if package.sign_in.is_none() && (c.sign_in || !c.secrets.is_empty()) {
        return Err(CeilingError::NoSignInHost);
    }
    Ok(())
}

/// The most a private plugin may have (section 22.15). A capability without a constant here is
/// never given to one, or is named in [`within_private_maximum`].
pub const PRIVATE_NET: usize = 2;
/// Its key-value storage, in bytes.
pub const PRIVATE_STORAGE: u64 = 1 << 20;
/// The memory every plugin gets, in bytes.
pub const PRIVATE_MEMORY: u64 = 16 << 20;
/// The game's log without what is recognised as an account, address or secret. Never raw.
pub const PRIVATE_LOG: LogGrant = LogGrant::Redacted;
/// Its own on/off options, shown on its page.
pub const PRIVATE_OPTIONS: usize = 8;
/// The keys of its place's own switches, which no option of it may be called.
pub const PRIVATE_SWITCHES: [&str; 2] = ["enabled", "sharing"];
/// The only plugin it may need.
pub const PRIVATE_REQUIRES: &str = "tools.starorg.telemetry";

/// A switch that is off until the user turns it on.
fn is_option(f: &SettingField) -> bool {
    f.ty == SettingType::Bool
        && f.default == SettingValue::Bool(false)
        && !PRIVATE_SWITCHES.contains(&f.key.as_str())
}

/// Checks the manifest of a private plugin against the compiled maximum. Its id is the caller's
/// to check. `shared_host`: is a host name one that anybody can have a place on? Such a host
/// needs a path of its own.
pub fn within_private_maximum(
    package: &Manifest,
    shared_host: impl Fn(&str) -> bool,
) -> Result<(), CeilingError> {
    never_in_a_package(package)?;
    let p = &package.capabilities;
    let d = &package.depends;
    // Every capability is named, so that a new one is thought about.
    let own_place = |e: &String| {
        net_entry(e).is_some_and(|(host, prefix)| prefix.is_some() || !shared_host(host))
    };
    for (key, ok) in [
        ("plugin.kind", subset(&package.kinds, &[PluginKind::Sink])),
        (
            "depends.requires",
            d.requires.iter().all(|r| r.as_str() == PRIVATE_REQUIRES),
        ),
        ("depends.optional", d.optional.is_empty()),
        ("depends.holds", !d.holds),
        ("capabilities.signals", p.signals.is_empty()),
        (
            "capabilities.net",
            p.net.len() <= PRIVATE_NET && p.net.iter().all(own_place),
        ),
        (
            "capabilities.storage",
            p.storage.is_none_or(|n| n <= PRIVATE_STORAGE),
        ),
        ("capabilities.actions", !p.actions),
        ("capabilities.hid", p.hid.is_empty()),
        ("capabilities.shared", p.shared.is_empty()),
        ("capabilities.user_origin", p.user_origin.is_empty()),
        (
            "capabilities.secrets",
            subset(&p.secrets, &[SecretGrant::Token]),
        ),
        ("capabilities.team", !p.team),
        ("capabilities.log", p.log <= Some(PRIVATE_LOG)),
        // `sign_in` and `data` may be asked for: the first opens the browser only at the user's
        // press, the second has the user's own limit.
        // `values` and `content` too: this PC's own windows alone read the first, the designer
        // reads the second as it reads a shared file, and both have the limits of every package.
        (
            "settings",
            package.settings.len() <= PRIVATE_OPTIONS && package.settings.iter().all(is_option),
        ),
        (
            "capabilities.memory",
            p.memory.is_none_or(|n| n <= PRIVATE_MEMORY),
        ),
        // `links` and `opens` may be asked for: a link asks the user first, and a button opens
        // something only at the user's press. An address is held to the rule of `net`.
        (
            "opens",
            package.opens.iter().all(|o| match &o.target {
                OpenTarget::Web { host, path } => path != "/" || !shared_host(host),
                OpenTarget::Screen(_) => true,
            }),
        ),
    ] {
        if !ok {
            return Err(CeilingError::AboveCeiling(key));
        }
    }
    Ok(())
}
