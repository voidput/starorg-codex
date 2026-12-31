//! The WebAssembly engine for sandboxed plugins ([plugin sandbox spec] sections 3, 4 and 7,
//! task S2).
//!
//! A sandboxed plugin calls nothing: a module that declares any import does not load. It is
//! handed one event at a time and answers with a JSON array of actions
//! ([`starorg_plugin_api::wasm`]). This crate runs it and nothing more: it knows no particular
//! plugin and no capability, and it opens no socket, file or thread. Which events a plugin may
//! get and what becomes of its actions is the caller's.
//!
//! - [`Module`]: validated bytes, checked for imports and the four exports. Load once, start
//!   as often as needed.
//! - [`Sandbox`]: one plugin's running instance and its limits. One per plugin; two sandboxes
//!   share nothing.
//! - [`StopFlag`]: ends a running call from another thread, at the next fuel slice or at its
//!   return, whichever comes first.
//!
//! # The guest's side
//!
//! For one event the host calls `so_alloc` for the head and, if there is one, for the body
//! (an empty body is pointer 0, length 0), writes them, calls `so_event`, copies the answer
//! and then gives every block back with `so_free`: head, body and answer. A guest does not free
//! them itself. An answer of length 0 is given back by nobody.
//!
//! # Limits
//!
//! Fuel is handed out in slices of [`FUEL_SLICE`]. Between slices the host looks at the clock
//! and the stop flag, so a call can outlast its deadline by one slice (some milliseconds) and
//! no more. All guest calls of one event share one deadline and one slice. The rest is in the
//! constants below.
//!
//! # What one plugin can hold
//!
//! [`MAX_MEMORY`] caps the guest's own memory. The host holds more for it:
//!
//! - the module, up to [`MAX_MODULE`];
//! - its translated code, up to about 12 bytes for each byte of code, so close to 50 MiB for the
//!   largest module. It belongs to the [`Module`] and outlives every instance: only dropping
//!   the module (and the [`Sandbox`] around it) frees it, and the allocator may still keep the
//!   pages for the next one;
//! - spare room behind the memory: wasmi grows it like a `Vec`, which may reserve twice the
//!   size. Linux does not back the spare half with memory until it is used.
//!
//! `tests/measure.rs` measures the last two. Drop the sandbox of a plugin that is failed,
//! blocked or switched off; [`Sandbox::end`] alone keeps the code.
//!
//! The engine is behind one private trait (`guest.rs`); replacing it changes `engine.rs` only.
//!
//! [plugin sandbox spec]: ../../../docs/plans/specs/plugin-sandbox.md

mod engine;
mod guest;
mod meter;
mod sandbox;

use std::time::Duration;

pub use engine::Module;
pub use sandbox::{Answer, CallError, Counters, FailReason, Sandbox, StopFlag};

/// Largest `plugin.wasm`, in bytes.
pub const MAX_MODULE: usize = 4 << 20;
/// Largest linear memory, in bytes; [`Module::load_capped`] sets a lower one for a plugin.
pub const MAX_MEMORY: usize = 64 << 20;
/// Most elements of the one table.
pub const MAX_TABLE: usize = 20_000;
/// Fuel handed out between two looks at the clock.
pub const FUEL_SLICE: u64 = 1_000_000;
/// Most fuel one step may ask for. The engine charges the translation of a whole function (7
/// for each byte of its body) and a whole bulk memory operation at once.
pub const FUEL_PER_STEP: u64 = 2_000_000;
/// Deadline of an event.
pub const DEADLINE: Duration = Duration::from_millis(250);
/// Deadline of an event whose body is above [`LARGE_BODY`].
pub const DEADLINE_LARGE: Duration = Duration::from_secs(1);
/// A body above this many bytes gets [`DEADLINE_LARGE`].
pub const LARGE_BODY: usize = 256 * 1024;
/// Deadline of instantiation and the `start` event together.
pub const DEADLINE_START: Duration = Duration::from_secs(2);
/// This many deadline overruns inside [`OVERRUN_WINDOW`] fail the plugin.
pub const MAX_OVERRUNS: usize = 3;
pub const OVERRUN_WINDOW: Duration = Duration::from_secs(60);
/// More run time than this inside any [`WORK_WINDOW`] fails the plugin.
pub const MAX_WORK: Duration = Duration::from_secs(2);
pub const WORK_WINDOW: Duration = Duration::from_secs(10);

/// Why a module does not load. Names a rule, never text from the module.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum LoadError {
    #[error("the module is larger than 4 MiB")]
    TooLarge,
    /// Not WebAssembly, precompiled, a component, a feature that is off, or over a limit of
    /// the engine.
    #[error("not a WebAssembly module this app accepts")]
    Invalid,
    #[error("the module declares an import")]
    Import,
    #[error("missing export: {0}")]
    MissingExport(&'static str),
    #[error("export of the wrong type: {0}")]
    WrongExport(&'static str),
    #[error("the module declares more memory than it may have")]
    MemoryTooLarge,
}

/// Why an instance was ended by the engine or by what it handed back.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Trap {
    /// It could not be created: over the memory or table limit, a segment that does not fit, or
    /// a start function that trapped or used up its fuel.
    #[error("could not be started")]
    Instantiate,
    /// `unreachable`: how a Rust panic ends.
    #[error("panicked")]
    Unreachable,
    #[error("recursion too deep")]
    StackOverflow,
    /// One step asked for more than [`FUEL_PER_STEP`].
    #[error("one step too large")]
    StepTooLarge,
    /// A block or an answer outside the plugin's memory.
    #[error("pointer outside its memory")]
    BadPointer,
    /// Any other trap: memory or table out of bounds, division by zero, a wrong indirect call.
    #[error("trapped")]
    Other,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The spec's table (section 7). A limit changes there first.
    #[test]
    fn the_limits_are_the_specs() {
        assert_eq!(MAX_MODULE, 4 * 1024 * 1024);
        assert_eq!(MAX_MEMORY, 64 * 1024 * 1024);
        assert_eq!(MAX_TABLE, 20_000);
        assert_eq!((FUEL_SLICE, FUEL_PER_STEP), (1_000_000, 2_000_000));
        assert_eq!(LARGE_BODY, 256 * 1024);
        let ms = Duration::from_millis;
        assert_eq!(
            (DEADLINE, DEADLINE_LARGE, DEADLINE_START),
            (ms(250), ms(1_000), ms(2_000))
        );
        assert_eq!((MAX_OVERRUNS, OVERRUN_WINDOW), (3, ms(60_000)));
        assert_eq!((MAX_WORK, WORK_WINDOW), (ms(2_000), ms(10_000)));
    }
}
