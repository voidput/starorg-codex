//! Signal catalogue and in-process bus (spec: `docs/plans/specs/v2-signals.md`).
//!
//! A signal is one named fact with a latest value: `control.gear`, `ship.hull`,
//! `alert.missile_incoming`. The list of signals ([`catalogue`]) is fixed at compile time, so a
//! binding or a grant can name one while the game is closed. The [`Bus`] keeps the latest
//! [`Sample`] of each and tells subscribers which ones changed.
//!
//! What this crate never does:
//!
//! - It reads nothing: no file, no socket, no game. A publisher hands it values.
//! - It runs no code it was handed. A subscriber reads on its own thread
//!   ([`Subscription::changes`]), so a slow or panicking subscriber cannot hold up a publisher.
//! - It has no type that names a game action. A value cannot press anything.
//!
//! [`prelude`] is the part a plugin may see. [`frames`] is for built-in code only and is not
//! in it.

mod bus;
pub mod catalogue;
pub mod frames;
mod select;
mod table;
mod value;

pub use bus::{
    Batch, Bus, ClaimError, Epoch, Publisher, Revoker, SubOptions, SubscribeError, Subscription,
};
pub use catalogue::{CATALOGUE_VERSION, Class, Family, Kind, Severity, SignalDef, SignalId, Unit};
pub use select::{Access, AllowAll, PlainOnly, Selector, SelectorError};
pub use value::{Sample, Source, Sources, State, Value};

/// The plugin-facing names. The frame classes ([`frames`]) are left out on purpose: they
/// carry the frame as the game sent it and only built-in code may read them.
pub mod prelude {
    pub use crate::bus::{SubOptions, SubscribeError, Subscription};
    pub use crate::catalogue::{
        CATALOGUE_VERSION, Class, Family, Kind, Severity, SignalDef, SignalId, Unit,
    };
    pub use crate::select::{Selector, SelectorError};
    pub use crate::value::{Sample, Source, Sources, State, Value};
}
