//! Scripted plugins for the host's tests. Synthetic ids and texts only.

use std::sync::{Arc, Mutex};

use starorg_plugin_api::{
    Availability, Plugin, PluginCtx, PluginError, Readiness, Reason, StopReason, SwitchOutcome,
};

/// Calls of every scripted plugin of one test, in order: `"a:start"`, `"b:stop(Failed)"`.
#[derive(Clone, Default)]
pub struct Log(Arc<Mutex<Vec<String>>>);

impl Log {
    pub fn push(&self, line: String) {
        self.0.lock().unwrap().push(line);
    }

    /// Everything logged so far, then cleared.
    pub fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum OnStart {
    Ok,
    Err(&'static str),
    Panic,
}

#[derive(Clone, Debug, PartialEq)]
pub enum OnSwitch {
    Done,
    NeedsSetup(&'static str),
    Err(&'static str),
}

struct Script {
    availability: Availability,
    enabled: bool,
    on_switch: OnSwitch,
    readiness: Readiness,
    on_start: OnStart,
    panic_in_readiness: bool,
    activity: Option<String>,
    ctx: Option<PluginCtx>,
    setup: Option<String>,
    note: Option<String>,
    /// Asked with `ctx.dependency` inside `start`; the answer is kept in `asked`.
    ask_in_start: Option<String>,
    asked: Option<Result<starorg_plugin_api::PluginState, starorg_plugin_api::Denied>>,
}

pub struct Scripted {
    name: &'static str,
    text: &'static str,
    log: Log,
    script: Mutex<Script>,
}

/// A manifest for a scripted plugin. `extra` is appended as is (more tables).
pub fn manifest(id: &str, kind: &str, requires: &[&str], holds: bool, extra: &str) -> String {
    let reqs: Vec<String> = requires.iter().map(|r| format!("\"{r}\"")).collect();
    format!(
        "[plugin]\nid = \"{id}\"\nname = \"{}\"\ndescription = \"Scripted.\"\n\
         version = \"1.0.0\"\napi = \"1\"\nkind = [\"{kind}\"]\n\
         [depends]\nrequires = [{}]\nholds = {holds}\n{extra}",
        id.rsplit('.').next().unwrap_or(id),
        reqs.join(", ")
    )
}

impl Scripted {
    pub fn new(text: String, log: &Log) -> Arc<Scripted> {
        let text: &'static str = Box::leak(text.into_boxed_str());
        let id = text
            .split("id = \"")
            .nth(1)
            .and_then(|r| r.split('"').next())
            .unwrap_or("?");
        let name: &'static str = Box::leak(id.rsplit('.').next().unwrap_or(id).into());
        Arc::new(Scripted {
            name,
            text,
            log: log.clone(),
            script: Mutex::new(Script {
                availability: Availability::Available,
                enabled: false,
                on_switch: OnSwitch::Done,
                readiness: Readiness::Ready,
                on_start: OnStart::Ok,
                panic_in_readiness: false,
                activity: None,
                ctx: None,
                setup: None,
                note: None,
                ask_in_start: None,
                asked: None,
            }),
        })
    }

    /// A plain plugin: `com.example.<short>`, kind sink unless it has no requires.
    pub fn plain(short: &str, requires: &[&str], holds: bool, log: &Log) -> Arc<Scripted> {
        let reqs: Vec<String> = requires
            .iter()
            .map(|r| format!("com.example.{r}"))
            .collect();
        let reqs: Vec<&str> = reqs.iter().map(String::as_str).collect();
        let kind = if requires.is_empty() {
            "provider"
        } else {
            "sink"
        };
        Scripted::new(
            manifest(&format!("com.example.{short}"), kind, &reqs, holds, ""),
            log,
        )
    }

    fn with<R>(&self, f: impl FnOnce(&mut Script) -> R) -> R {
        f(&mut self.script.lock().unwrap())
    }

    pub fn set_switch(&self, on: bool) {
        self.with(|s| s.enabled = on);
    }

    pub fn set_availability(&self, a: Availability) {
        self.with(|s| s.availability = a);
    }

    pub fn set_on_switch(&self, o: OnSwitch) {
        self.with(|s| s.on_switch = o);
    }

    pub fn set_ready(&self) {
        self.with(|s| s.readiness = Readiness::Ready);
    }

    pub fn set_blocked(&self, code: &str, text: &str) {
        let r = Reason::new(code, text);
        self.with(|s| s.readiness = Readiness::Blocked(r));
    }

    pub fn set_on_start(&self, o: OnStart) {
        self.with(|s| s.on_start = o);
    }

    pub fn set_panic_in_readiness(&self, on: bool) {
        self.with(|s| s.panic_in_readiness = on);
    }

    pub fn set_activity(&self, a: Option<&str>) {
        self.with(|s| s.activity = a.map(str::to_string));
    }

    /// Read once at host start: set before the host is built.
    pub fn set_setup(&self, setup: Option<&str>, note: Option<&str>) {
        self.with(|s| {
            s.setup = setup.map(str::to_string);
            s.note = note.map(str::to_string);
        });
    }

    /// `start` asks `ctx.dependency(id)` and keeps the answer ([`Self::asked`]).
    pub fn ask_in_start(&self, id: &str) {
        self.with(|s| s.ask_in_start = Some(id.to_string()));
    }

    pub fn asked(
        &self,
    ) -> Option<Result<starorg_plugin_api::PluginState, starorg_plugin_api::Denied>> {
        self.with(|s| s.asked.clone())
    }

    /// The context of the current start.
    pub fn ctx(&self) -> Option<PluginCtx> {
        self.with(|s| s.ctx.clone())
    }
}

impl Plugin for Scripted {
    fn manifest(&self) -> &'static str {
        self.text
    }

    fn availability(&self) -> Availability {
        self.with(|s| s.availability.clone())
    }

    fn enabled(&self) -> bool {
        self.with(|s| s.enabled)
    }

    fn set_enabled(&self, on: bool) -> Result<SwitchOutcome, PluginError> {
        self.log.push(format!("{}:set_enabled({on})", self.name));
        let outcome = self.with(|s| s.on_switch.clone());
        match outcome {
            OnSwitch::Done => {
                self.with(|s| s.enabled = on);
                Ok(SwitchOutcome::Done)
            }
            OnSwitch::NeedsSetup(t) if on => Ok(SwitchOutcome::NeedsSetup(
                starorg_plugin_api::SetupTarget::new(t),
            )),
            OnSwitch::NeedsSetup(_) => {
                self.with(|s| s.enabled = on);
                Ok(SwitchOutcome::Done)
            }
            OnSwitch::Err(e) => Err(PluginError::new(e)),
        }
    }

    fn readiness(&self) -> Readiness {
        if self.with(|s| s.panic_in_readiness) {
            panic!("scripted readiness panic");
        }
        self.with(|s| s.readiness.clone())
    }

    fn start(&self, ctx: PluginCtx) -> Result<(), PluginError> {
        self.log.push(format!("{}:start", self.name));
        if let Some(id) = self.with(|s| s.ask_in_start.clone()) {
            let a = ctx.dependency(&id);
            self.with(|s| s.asked = Some(a));
        }
        self.with(|s| s.ctx = Some(ctx));
        match self.with(|s| s.on_start.clone()) {
            OnStart::Ok => Ok(()),
            OnStart::Err(e) => Err(PluginError::new(e)),
            OnStart::Panic => panic!("scripted start panic"),
        }
    }

    fn stop(&self, why: StopReason) {
        self.log.push(format!("{}:stop({why:?})", self.name));
        self.with(|s| s.ctx = None);
    }

    fn demand(&self, held: bool) {
        self.log.push(format!("{}:demand({held})", self.name));
    }

    fn activity(&self) -> Option<String> {
        self.with(|s| s.activity.clone())
    }

    fn setup(&self) -> Option<starorg_plugin_api::SetupTarget> {
        self.with(|s| s.setup.clone().map(starorg_plugin_api::SetupTarget::new))
    }

    fn pause_note(&self) -> Option<String> {
        self.with(|s| s.note.clone())
    }
}
