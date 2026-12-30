//! wasmi behind [`Guest`]. Nothing outside this file names the engine.

use wasmi::{
    CompilationMode, Config, EnforcedLimits, Engine, ExternType, FuncType, Instance, Linker,
    Memory, Store, StoreLimits, StoreLimitsBuilder, TrapCode, TypedFunc, TypedResumableCall,
    ValType, WasmParams, WasmResults,
};

use crate::guest::{Block, Guest, Halt, Limit};
use crate::{FUEL_PER_STEP, FUEL_SLICE, LoadError, MAX_MEMORY, MAX_MODULE, MAX_TABLE, Trap};

const MEMORY: &str = "memory";
const ALLOC: &str = "so_alloc";
const FREE: &str = "so_free";
const EVENT: &str = "so_event";

/// A WebAssembly page, in bytes; custom page sizes are off.
const PAGE: u64 = 64 * 1024;
/// Deepest chain of guest calls, and the largest value stack in bytes: wasmi's own defaults,
/// written out so that an engine update cannot raise them unseen.
const MAX_RECURSION: usize = 1_000;
const MAX_STACK: usize = 1_000_000;

/// A validated module without imports and with the four exports. Holds no plugin state: every
/// start makes a fresh instance with its own memory.
#[derive(Clone)]
pub struct Module {
    inner: wasmi::Module,
    /// Largest linear memory of its instances, in bytes; at most [`MAX_MEMORY`].
    memory: usize,
}

impl std::fmt::Debug for Module {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Module(..)")
    }
}

/// The proposals a stable Rust `wasm32-unknown-unknown` build uses (`rustc --print cfg
/// --target wasm32-unknown-unknown`, 1.99: bulk-memory, multivalue, mutable-globals,
/// nontrapping-fptoint, reference-types, sign-ext) and nothing else.
fn config() -> Config {
    let mut config = Config::default();
    config
        .wasm_bulk_memory(true)
        .wasm_multi_value(true)
        .wasm_mutable_global(true)
        .wasm_saturating_float_to_int(true)
        .wasm_reference_types(true)
        .wasm_sign_extension(true)
        .floats(true)
        .wasm_multi_memory(false)
        .wasm_tail_call(false)
        .wasm_extended_const(false)
        .wasm_custom_page_sizes(false)
        .wasm_wide_arithmetic(false)
        .consume_fuel(true)
        .ignore_custom_sections(true)
        .enforced_limits(EnforcedLimits::strict())
        // Every function is validated at load; translation waits for the first call and is
        // paid for in fuel.
        .compilation_mode(CompilationMode::LazyTranslation)
        .set_max_recursion_depth(MAX_RECURSION)
        .set_max_stack_height(MAX_STACK);
    config
}

impl Module {
    /// Validate and check a `plugin.wasm`. Only WebAssembly bytes: no text, no component, no
    /// precompiled code.
    pub fn load(wasm: &[u8]) -> Result<Module, LoadError> {
        Module::load_capped(wasm, MAX_MEMORY)
    }

    /// [`Module::load`] with a lower memory cap for this plugin: a module that declares more
    /// does not load, and growth stops there. A cap above [`MAX_MEMORY`] counts as that.
    pub fn load_capped(wasm: &[u8], memory: usize) -> Result<Module, LoadError> {
        let memory = memory.min(MAX_MEMORY);
        if wasm.len() > MAX_MODULE {
            return Err(LoadError::TooLarge);
        }
        // An engine for each module: two plugins share no code cache and no stack.
        let engine = Engine::new(&config());
        let inner = wasmi::Module::new(&engine, wasm).map_err(|_| LoadError::Invalid)?;
        if inner.imports().next().is_some() {
            return Err(LoadError::Import);
        }
        match inner.get_export(MEMORY) {
            None => return Err(LoadError::MissingExport(MEMORY)),
            Some(ExternType::Memory(ty)) => {
                let bytes = ty.minimum().saturating_mul(PAGE);
                if bytes > memory as u64 {
                    return Err(LoadError::MemoryTooLarge);
                }
            }
            Some(_) => return Err(LoadError::WrongExport(MEMORY)),
        }
        const I32: ValType = ValType::I32;
        for (name, ty) in [
            (ALLOC, FuncType::new([I32], [I32])),
            (FREE, FuncType::new([I32, I32], [])),
            (EVENT, FuncType::new([I32; 4], [ValType::I64])),
        ] {
            match inner.get_export(name) {
                None => return Err(LoadError::MissingExport(name)),
                Some(ExternType::Func(found)) if found == ty => {}
                Some(_) => return Err(LoadError::WrongExport(name)),
            }
        }
        Ok(Module { inner, memory })
    }

    /// A fresh instance. A start function runs here with one step's fuel and no more: wasmi
    /// cannot resume it, and a Rust build has none.
    pub(crate) fn instantiate(&self, limit: Limit) -> Result<Box<dyn Guest>, Halt> {
        Ok(Box::new(self.guest(limit)?))
    }

    fn guest(&self, limit: Limit) -> Result<WasmiGuest, Halt> {
        limit.check()?;
        let failed = |_| Halt::Trap(Trap::Instantiate);
        let limits = StoreLimitsBuilder::new()
            .memory_size(self.memory)
            .table_elements(MAX_TABLE)
            .instances(1)
            .tables(1)
            .memories(1)
            .build();
        let engine = self.inner.engine();
        let mut store = Store::new(engine, limits);
        store.limiter(|limits| limits);
        store.set_fuel(FUEL_PER_STEP).map_err(failed)?;
        let instance = Linker::new(engine)
            .instantiate_and_start(&mut store, &self.inner)
            .map_err(failed)?;
        WasmiGuest::new(store, instance, limit).map_err(failed)
    }
}

struct WasmiGuest {
    store: Store<StoreLimits>,
    memory: Memory,
    alloc: TypedFunc<i32, i32>,
    free: TypedFunc<(i32, i32), ()>,
    event: TypedFunc<(i32, i32, i32, i32), i64>,
    limit: Limit,
}

impl WasmiGuest {
    fn new(
        store: Store<StoreLimits>,
        instance: Instance,
        limit: Limit,
    ) -> Result<WasmiGuest, wasmi::Error> {
        let memory = instance
            .get_memory(&store, MEMORY)
            .ok_or_else(|| wasmi::Error::new(MEMORY))?;
        Ok(WasmiGuest {
            memory,
            alloc: instance.get_typed_func(&store, ALLOC)?,
            free: instance.get_typed_func(&store, FREE)?,
            event: instance.get_typed_func(&store, EVENT)?,
            store,
            limit,
        })
    }

    /// One guest call in fuel slices. What is left of a slice carries over to the next call of
    /// the same delivery, so many short calls get no more fuel between two looks at the clock
    /// than one long one.
    fn call<P: WasmParams + Copy, R: WasmResults>(
        &mut self,
        func: TypedFunc<P, R>,
        params: P,
    ) -> Result<R, Halt> {
        let mut call = self.first_step(func, params)?;
        loop {
            match call {
                TypedResumableCall::Finished(result) => return Ok(result),
                TypedResumableCall::OutOfFuel(paused) => {
                    self.limit.check()?;
                    let needed = paused.required_fuel();
                    if needed > FUEL_PER_STEP {
                        return Err(Halt::Trap(Trap::StepTooLarge));
                    }
                    self.refuel(needed.max(FUEL_SLICE))?;
                    call = paused.resume(&mut self.store).map_err(|e| halt(&e))?;
                }
                // There is no host function that could raise one.
                TypedResumableCall::HostTrap(_) => return Err(Halt::Trap(Trap::Other)),
            }
        }
    }

    /// Begin a guest call. An exported function is translated by its first call, before its
    /// first instruction, and wasmi 2.0.6 cannot pause there: short of fuel it returns an error,
    /// after which the guest has run nothing, no fuel is spent and the call may be made again.
    /// (Out of fuel later on is always a pause, never this error.) The error does not say how
    /// much is needed, so a whole slice comes first and one step's cap last. That way no more
    /// than a slice is left to run on once the translation is paid.
    fn first_step<P: WasmParams + Copy, R: WasmResults>(
        &mut self,
        func: TypedFunc<P, R>,
        params: P,
    ) -> Result<TypedResumableCall<R>, Halt> {
        for fuel in [FUEL_SLICE, FUEL_PER_STEP] {
            match func.call_resumable(&mut self.store, params) {
                Err(e) if e.as_trap_code() == Some(TrapCode::OutOfFuel) => {
                    self.limit.check()?;
                    self.refuel(fuel)?;
                }
                other => return other.map_err(|e| halt(&e)),
            }
        }
        func.call_resumable(&mut self.store, params)
            .map_err(|e| halt(&e))
    }

    fn refuel(&mut self, fuel: u64) -> Result<(), Halt> {
        self.store.set_fuel(fuel).map_err(|e| halt(&e))
    }
}

/// The engine's error by its kind only; its text is dropped.
fn halt(error: &wasmi::Error) -> Halt {
    Halt::Trap(match error.as_trap_code() {
        Some(TrapCode::UnreachableCodeReached) => Trap::Unreachable,
        Some(TrapCode::StackOverflow) => Trap::StackOverflow,
        Some(TrapCode::OutOfFuel) => Trap::StepTooLarge,
        _ => Trap::Other,
    })
}

impl Guest for WasmiGuest {
    fn begin(&mut self, limit: Limit) {
        self.limit = limit;
        // Fails only with metering off, which `config` rules out; a guest without fuel would
        // stop at once and be given a slice.
        let _ = self.store.set_fuel(FUEL_SLICE);
    }

    fn alloc(&mut self, len: u32) -> Result<u32, Halt> {
        self.call(self.alloc, len as i32).map(|ptr| ptr as u32)
    }

    fn free(&mut self, ptr: u32, len: u32) -> Result<(), Halt> {
        self.call(self.free, (ptr as i32, len as i32))
    }

    fn event(&mut self, head: Block, body: Block) -> Result<u64, Halt> {
        let params = (
            head.ptr as i32,
            head.len as i32,
            body.ptr as i32,
            body.len as i32,
        );
        self.call(self.event, params).map(|packed| packed as u64)
    }

    fn write(&mut self, ptr: u32, bytes: &[u8]) -> Result<(), Halt> {
        self.memory
            .write(&mut self.store, ptr as usize, bytes)
            .map_err(|_| Halt::Trap(Trap::BadPointer))
    }

    fn read(&self, block: Block) -> Result<&[u8], Halt> {
        let start = block.ptr as usize;
        start
            .checked_add(block.len as usize)
            .and_then(|end| self.memory.data(&self.store).get(start..end))
            .ok_or(Halt::Trap(Trap::BadPointer))
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;
    use crate::sandbox::StopFlag;

    // Written out: a raised constant must fail these tests.
    const SLICE: u64 = 1_000_000;

    /// A guest whose deadline lies `ahead`. With none left, a call ends at the first look at the
    /// clock, so what it did until then does not depend on the machine's speed.
    fn guest(alloc: &str, free: &str, event: &str, ahead: Duration) -> WasmiGuest {
        let module = Module::load(
            &wat::parse_str(format!(
                r#"(module (memory (export "memory") 2)
                    (func $count (i32.store (i32.const 0)
                        (i32.add (i32.load (i32.const 0)) (i32.const 1))))
                    (func (export "so_alloc") (param i32) (result i32) {alloc} (i32.const 16))
                    (func (export "so_free") (param i32 i32) {free})
                    (func (export "so_event") (param i32 i32 i32 i32) (result i64)
                        {event} (i64.const 0)))"#
            ))
            .unwrap(),
        )
        .unwrap();
        let limit = |ahead| Limit {
            deadline: Instant::now() + ahead,
            stop: StopFlag::new(),
        };
        let mut guest = module.guest(limit(Duration::from_secs(60))).unwrap();
        guest.begin(limit(ahead));
        guest
    }

    fn counted(guest: &WasmiGuest) -> u64 {
        let bytes = guest.read(Block { ptr: 0, len: 4 }).unwrap();
        u64::from(u32::from_le_bytes(bytes.try_into().unwrap()))
    }

    fn event(guest: &mut WasmiGuest) -> Result<u64, Halt> {
        guest.event(Block::default(), Block::default())
    }

    #[test]
    fn a_call_runs_one_slice_past_its_deadline_and_no_more() {
        let mut plain = guest(
            "",
            "",
            "(loop $l (call $count) (br $l)) (unreachable)",
            Duration::ZERO,
        );
        assert_eq!(event(&mut plain), Err(Halt::Deadline));
        let turns = counted(&plain);
        // At least one fuel for each of the five instructions of a turn that do something.
        assert!(turns > 0 && turns <= SLICE / 5, "{turns}");

        // A bulk operation is paid by its length: 64 KiB less the counter's page start, 1,023 fuel.
        let mut bulk = guest(
            "",
            "",
            "(loop $l (call $count)
                (memory.fill (i32.const 64) (i32.const 1) (i32.const 65472)) (br $l))
            (unreachable)",
            Duration::ZERO,
        );
        assert_eq!(event(&mut bulk), Err(Halt::Deadline));
        let turns = counted(&bulk);
        assert!(turns > 900 && turns <= SLICE / 1_023, "{turns}");
    }

    #[test]
    fn many_short_calls_share_one_slice() {
        // Each call pays 1,023 fuel.
        let fill = "(call $count) (memory.fill (i32.const 64) (i32.const 1) (i32.const 65472))";
        let mut guest = guest(fill, "", "", Duration::ZERO);
        let end = (0..5_000).find_map(|_| guest.alloc(1).err());
        assert_eq!(end, Some(Halt::Deadline));
        let calls = counted(&guest);
        assert!(calls > 900 && calls <= SLICE / 1_023, "{calls}");
    }

    #[test]
    fn a_first_call_short_of_fuel_looks_at_the_clock_and_gets_one_slice() {
        // 6,300 fuel to translate, and 100 left.
        let body = "(drop (i32.const 1))".repeat(300);
        let mut late = guest("", &body, "", Duration::ZERO);
        late.store.set_fuel(100).unwrap();
        assert_eq!(late.free(16, 1), Err(Halt::Deadline));

        let mut stopped = guest("", &body, "", Duration::from_secs(60));
        stopped.store.set_fuel(100).unwrap();
        stopped.limit.stop.raise();
        assert_eq!(stopped.free(16, 1), Err(Halt::Stopped));

        let mut guest = guest("", &body, "", Duration::from_secs(60));
        guest.store.set_fuel(100).unwrap();
        assert_eq!(guest.free(16, 1), Ok(()));
        let left = guest.store.get_fuel().unwrap();
        assert!(left > 0 && left <= SLICE - 6_300, "{left}");
    }
}
