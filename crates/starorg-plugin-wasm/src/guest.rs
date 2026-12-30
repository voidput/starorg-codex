//! The engine-neutral half: the one trait an engine implements and the order of guest calls for
//! one event.

use std::time::Instant;

use starorg_plugin_api::wasm::MAX_ANSWER;

use crate::Trap;
use crate::sandbox::StopFlag;

/// What ended a guest call before it returned. The instance is not called again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Halt {
    Trap(Trap),
    Deadline,
    Stopped,
}

/// When a delivery has to end.
#[derive(Clone, Debug)]
pub(crate) struct Limit {
    pub deadline: Instant,
    pub stop: StopFlag,
}

impl Limit {
    pub fn check(&self) -> Result<(), Halt> {
        if self.stop.is_raised() {
            Err(Halt::Stopped)
        } else if Instant::now() >= self.deadline {
            Err(Halt::Deadline)
        } else {
            Ok(())
        }
    }
}

/// One instance of a module: its exports and its memory. The engine meters every call against
/// the limit of the last `begin`.
pub(crate) trait Guest: Send {
    /// A new delivery: the calls that follow share this limit and one fuel slice.
    fn begin(&mut self, limit: Limit);
    fn alloc(&mut self, len: u32) -> Result<u32, Halt>;
    fn free(&mut self, ptr: u32, len: u32) -> Result<(), Halt>;
    /// `so_event`; the raw result.
    fn event(&mut self, head: Block, body: Block) -> Result<u64, Halt>;
    fn write(&mut self, ptr: u32, bytes: &[u8]) -> Result<(), Halt>;
    /// The bytes of a block, or `BadPointer` if any of it is outside the memory.
    fn read(&self, block: Block) -> Result<&[u8], Halt>;
}

/// A pointer and a length in guest memory.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Block {
    pub ptr: u32,
    pub len: u32,
}

/// What a guest handed back for one event.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Raw {
    /// Result 0: no action.
    Nothing,
    Bytes(Vec<u8>),
    /// Above the answer cap: given back unread.
    TooLarge,
    /// `so_alloc` had no room; `so_event` was not called.
    NoRoom,
}

/// Hand one event to a guest. `head` is never empty.
pub(crate) fn deliver(
    guest: &mut dyn Guest,
    limit: Limit,
    head: &[u8],
    body: &[u8],
) -> Result<Raw, Halt> {
    limit.check()?;
    guest.begin(limit);
    let Some(head) = put(guest, head)? else {
        return Ok(Raw::NoRoom);
    };
    let Some(body) = put(guest, body)? else {
        guest.free(head.ptr, head.len)?;
        return Ok(Raw::NoRoom);
    };
    let packed = guest.event(head, body)?;
    let raw = if packed == 0 {
        Raw::Nothing
    } else {
        let answer = Block {
            ptr: (packed >> 32) as u32,
            len: packed as u32,
        };
        // Bounds first: a length that reaches outside the memory is a trap whatever its size.
        let bytes = guest.read(answer)?;
        let raw = if bytes.len() > MAX_ANSWER {
            Raw::TooLarge
        } else {
            Raw::Bytes(bytes.to_vec())
        };
        give_back(guest, answer)?;
        raw
    };
    give_back(guest, body)?;
    give_back(guest, head)?;
    Ok(raw)
}

/// Room for `bytes` in the guest, filled; `None` when it has none.
fn put(guest: &mut dyn Guest, bytes: &[u8]) -> Result<Option<Block>, Halt> {
    if bytes.is_empty() {
        return Ok(Some(Block::default()));
    }
    let len = u32::try_from(bytes.len()).map_err(|_| Halt::Trap(Trap::BadPointer))?;
    let ptr = guest.alloc(len)?;
    if ptr == 0 {
        return Ok(None);
    }
    guest.write(ptr, bytes)?;
    Ok(Some(Block { ptr, len }))
}

fn give_back(guest: &mut dyn Guest, block: Block) -> Result<(), Halt> {
    if block.len == 0 {
        return Ok(());
    }
    guest.free(block.ptr, block.len)
}
