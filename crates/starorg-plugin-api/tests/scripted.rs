//! H3: the trait and the context compile and behave with a scripted plugin. The host's own
//! tests drive scripted plugins through the real reconciler; this only checks the API shape.

use std::sync::{Arc, Mutex};

use starorg_plugin_api::*;
use starorg_signals::{Publisher, Subscription};

#[derive(Default)]
struct Script {
    on: Mutex<bool>,
    readiness: Mutex<Option<Reason>>,
    calls: Mutex<Vec<String>>,
}

impl Script {
    fn log(&self, call: impl Into<String>) {
        self.calls.lock().unwrap().push(call.into());
    }
}

impl Plugin for Script {
    fn manifest(&self) -> &'static str {
        "[plugin]\nid = \"com.example.script\"\nname = \"Script\"\ndescription = \"Scripted.\"\n\
         version = \"1.0.0\"\napi = \"1\"\nkind = [\"sink\"]\n\
         [depends]\nrequires = [\"com.example.feed\"]\n"
    }
    fn availability(&self) -> Availability {
        Availability::Unavailable(Unavailable::StoreBuild)
    }
    fn enabled(&self) -> bool {
        *self.on.lock().unwrap()
    }
    fn set_enabled(&self, on: bool) -> Result<SwitchOutcome, PluginError> {
        self.log(format!("set_enabled({on})"));
        if on && self.readiness.lock().unwrap().is_some() {
            return Ok(SwitchOutcome::NeedsSetup(SetupTarget::new(
                "settings-script",
            )));
        }
        *self.on.lock().unwrap() = on;
        Ok(SwitchOutcome::Done)
    }
    fn readiness(&self) -> Readiness {
        match self.readiness.lock().unwrap().clone() {
            Some(r) => Readiness::Blocked(r),
            None => Readiness::Ready,
        }
    }
    fn start(&self, ctx: PluginCtx) -> Result<(), PluginError> {
        self.log(format!("start({})", ctx.id()));
        ctx.report(Report::ActivityChanged);
        match ctx.dependency("com.example.feed") {
            Ok(PluginState::Running) => Ok(()),
            other => Err(PluginError::new(format!("feed: {other:?}"))),
        }
    }
    fn stop(&self, why: StopReason) {
        self.log(format!("stop({why:?})"));
    }
}

#[derive(Default)]
struct Recorder {
    reports: Mutex<Vec<Report>>,
}

impl CtxBackend for Recorder {
    fn subscribe(&self, pattern: &str) -> Result<Subscription, Denied> {
        Err(Denied::new(pattern, "not in the manifest"))
    }
    fn publisher(&self, family: &str) -> Result<Publisher, Denied> {
        Err(Denied::new(family, "not in publish"))
    }
    fn dependency(&self, id: &str) -> Result<PluginState, Denied> {
        if id == "com.example.feed" {
            Ok(PluginState::Running)
        } else {
            Err(Denied::new(id, "not a dependency"))
        }
    }
    fn report(&self, r: Report) {
        self.reports.lock().unwrap().push(r);
    }
    fn log(&self, _: LogLevel, _: &str) {}
}

#[test]
fn a_scripted_plugin_runs_through_the_trait() {
    let plugin: Arc<dyn Plugin> = Arc::new(Script::default());
    let m = Manifest::parse(plugin.manifest()).unwrap();
    assert_eq!(
        plugin.availability(),
        Availability::Unavailable(Unavailable::StoreBuild)
    );
    assert!(!plugin.enabled());
    assert_eq!(plugin.set_enabled(true), Ok(SwitchOutcome::Done));
    assert!(plugin.enabled());
    assert_eq!(plugin.readiness(), Readiness::Ready);
    assert_eq!(plugin.activity(), None);
    plugin.demand(true);

    let backend = Arc::new(Recorder::default());
    let ctx = PluginCtx::new(m.id.clone(), backend.clone());
    assert_eq!(
        format!("{ctx:?}"),
        "PluginCtx { id: PluginId(\"com.example.script\") }"
    );
    plugin.start(ctx.clone()).unwrap();
    assert_eq!(*backend.reports.lock().unwrap(), [Report::ActivityChanged]);
    let Err(denied) = ctx.subscribe("identity.shard") else {
        panic!("denied")
    };
    assert_eq!(
        denied.to_string(),
        "denied identity.shard: not in the manifest"
    );
    assert!(ctx.publisher("control").is_err());
    assert!(ctx.dependency("com.example.other").is_err());
    plugin.stop(StopReason::SwitchedOff);
}

#[test]
fn a_blocked_plugin_needs_setup_and_reports_its_reason() {
    let script = Script::default();
    *script.readiness.lock().unwrap() =
        Some(Reason::new("pick_channel", "pick a channel").with_fix(SetupTarget::new("x")));
    assert_eq!(
        script.set_enabled(true),
        Ok(SwitchOutcome::NeedsSetup(SetupTarget::new(
            "settings-script"
        )))
    );
    assert!(!script.enabled());
    let Readiness::Blocked(r) = script.readiness() else {
        panic!("blocked")
    };
    assert_eq!(r.code, "pick_channel");
    assert_eq!(r.fix.as_ref().map(SetupTarget::as_str), Some("x"));
    let state = PluginState::Waiting(WaitCause::Own(r));
    assert_eq!(state.name(), "waiting");
    assert!(!state.is_running());
}
