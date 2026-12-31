//! The WebAssembly engine as the runner's [`Guest`].

use std::sync::Arc;

use starorg_plugin_api::Manifest;
use starorg_plugin_api::wasm::Event;
use starorg_plugin_host::sandbox::{Answered, Failure, Fault, Granted, Guest, Interrupt};
use starorg_plugin_wasm::{
    Answer, CallError, FailReason, LoadError, Module, Sandbox, StopFlag, Trap,
};

/// A package that was read and checked: its code, and the manifest every list of grants is held
/// to.
pub struct Loaded {
    pub module: Module,
    pub manifest: Manifest,
}

/// Reads and checks the plugin's package; run once, on the plugin's own thread.
pub type LoadPackage = Box<dyn FnOnce() -> Result<Loaded, Failure> + Send>;

/// One plugin's engine. The code is loaded at the first start and dropped with this value; the
/// engine's budgets last as long.
pub struct EngineGuest {
    load: Option<LoadPackage>,
    sandbox: Option<Sandbox>,
    manifest: Option<Manifest>,
    stop: StopFlag,
}

impl EngineGuest {
    pub fn new(load: LoadPackage) -> EngineGuest {
        EngineGuest {
            load: Some(load),
            sandbox: None,
            manifest: None,
            stop: StopFlag::new(),
        }
    }
}

struct Raise(StopFlag);

impl Interrupt for Raise {
    fn raise(&self) {
        self.0.raise();
    }
}

impl Guest for EngineGuest {
    fn arm(&mut self, granted: &Granted) -> Result<Arc<dyn Interrupt>, Failure> {
        if let Some(load) = self.load.take() {
            let loaded = load()?;
            self.sandbox = Some(Sandbox::new(loaded.module));
            self.manifest = Some(loaded.manifest);
        }
        let manifest = self.manifest.as_ref().ok_or(Failure::Start)?;
        granted
            .asked_by(manifest)
            .map_err(|_| Failure::Load("it has a grant its package does not ask for"))?;
        self.stop = StopFlag::new();
        Ok(Arc::new(Raise(self.stop.clone())))
    }

    fn start(&mut self, event: &Event) -> Result<Answered, Fault> {
        let stop = self.stop.clone();
        let sandbox = self.sandbox.as_mut().ok_or(Fault::BadEvent)?;
        answered(sandbox.start(event, stop))
    }

    fn send(&mut self, event: &Event) -> Result<Answered, Fault> {
        answered(self.sandbox.as_mut().ok_or(Fault::BadEvent)?.send(event))
    }

    fn end(&mut self) {
        if let Some(sandbox) = &mut self.sandbox {
            sandbox.end();
        }
    }
}

fn answered(answer: Result<Answer, CallError>) -> Result<Answered, Fault> {
    answer.map(|a| a.actions).map_err(|e| match e {
        CallError::Failed(reason) => Fault::Failed(match reason {
            FailReason::Trap(trap) => Failure::Trap(trap_text(trap)),
            FailReason::Overruns => Failure::Overruns,
            FailReason::Work => Failure::Work,
        }),
        CallError::Overrun => Fault::Overrun,
        CallError::Stopped => Fault::Interrupted,
        CallError::NoRoom => Fault::NoRoom,
        CallError::NotRunning | CallError::WrongEvent | CallError::Event(_) => Fault::BadEvent,
    })
}

fn trap_text(trap: Trap) -> &'static str {
    match trap {
        Trap::Instantiate => "could not be started",
        Trap::Unreachable => "panicked",
        Trap::StackOverflow => "recursion too deep",
        Trap::StepTooLarge => "one step too large",
        Trap::BadPointer => "pointer outside its memory",
        Trap::Other => "trapped",
    }
}

/// Why a module does not load, as a fixed text.
pub fn load_failure(e: LoadError) -> Failure {
    Failure::Load(match e {
        LoadError::TooLarge => "its code is too large",
        LoadError::Invalid => "its code is not one this app accepts",
        LoadError::Import => "its code asks for host functions",
        LoadError::MissingExport(_) | LoadError::WrongExport(_) => {
            "its code does not have the plugin interface"
        }
        LoadError::MemoryTooLarge => "it asks for more memory than it may have",
    })
}
