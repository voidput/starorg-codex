//! Review finding 9: frame taps, action ports and device drivers are minted from a plugin's
//! own context (bound to that plugin and that start), the provider gets a handle that can only
//! register itself, and a stopped plugin's drivers are removed by the host. Synthetic ids only.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use starorg_devices::Registry as Devices;
use starorg_devices::mock::{MockTransport, REPORT_FRAME, REPORT_IDENTITY, REPORT_RELEASE};
use starorg_plugin_api::{CtxBackend, Denied, LogLevel, PluginCtx, PluginId, PluginState, Report};
use starorg_signals::frames::FrameClass;
use starorg_signals::{Bus, Publisher, Subscription};

use crate::testing::{Log, Scripted, manifest};
use crate::{ActionProvider, Host, Press, PressOutcome, Registry};

const FEED: &str = "com.example.feed";
const BRIDGE: &str = "com.example.bridge";
const PANEL: &str = "com.example.panel";

struct Word;
impl PressOutcome for Word {
    fn audit_word(&self) -> String {
        "ok".into()
    }
}
struct Provider;
impl ActionProvider for Provider {
    type Actions = ();
    type Outcome = Word;
    fn list(&self, _: bool) {}
    fn press(&self, _: &Press) -> Word {
        Word
    }
}

/// A context backend made outside the host, claiming to be the bridge.
struct Forged;
impl CtxBackend for Forged {
    fn subscribe(&self, p: &str) -> Result<Subscription, Denied> {
        Err(Denied::new(p, "no"))
    }
    fn publisher(&self, f: &str) -> Result<Publisher, Denied> {
        Err(Denied::new(f, "no"))
    }
    fn dependency(&self, id: &str) -> Result<PluginState, Denied> {
        Err(Denied::new(id, "no"))
    }
    fn report(&self, _: Report) {}
    fn log(&self, _: LogLevel, _: &str) {}
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
}

struct Fx {
    bridge: Arc<Scripted>,
    panel: Arc<Scripted>,
    host: Host,
}

fn fx() -> Fx {
    let log = Log::default();
    let feed = Scripted::new(
        manifest(
            FEED,
            "provider",
            &[],
            false,
            "[capabilities]\npublish = [\"control.*\"]\n",
        ),
        &log,
    );
    let bridge = Scripted::new(
        manifest(
            BRIDGE,
            "server",
            &[FEED],
            false,
            "[capabilities]\nframes = [\"bridge-v1\"]\ntrusted = [\"press\"]\n",
        ),
        &log,
    );
    let hid = format!(
        "[[capabilities.hid]]\nvendor = 0xffff\nusage_page = 0xff00\nfeature_reports = [{REPORT_IDENTITY}, {REPORT_FRAME}, {REPORT_RELEASE}]\n"
    );
    let panel = Scripted::new(manifest(PANEL, "device", &[], false, &hid), &log);
    let mut r = Registry::new();
    for p in [&feed, &bridge, &panel] {
        p.set_switch(true);
        r.register_builtin(p.clone());
    }
    let host = Host::new(r.seal().unwrap(), Bus::new());
    Fx {
        bridge,
        panel,
        host,
    }
}

#[test]
fn a_tap_from_a_context_reads_only_during_that_start() {
    let f = fx();
    let ctx = f.bridge.ctx().unwrap();
    let reader = f.host.frame_tap_for(&ctx, FrameClass::BridgeV1).unwrap();
    assert_eq!(reader.class(), FrameClass::BridgeV1);
    // Not listed in frames: refused.
    assert!(f.host.frame_tap_for(&ctx, FrameClass::Raw).is_err());
    // A context this host did not make: refused, whatever id it claims.
    let forged = PluginCtx::new(PluginId::parse(BRIDGE).unwrap(), Arc::new(Forged));
    assert!(f.host.frame_tap_for(&forged, FrameClass::BridgeV1).is_err());
    // After a stop and a new start, the old reader stays closed and the old context mints
    // nothing.
    f.host.set_enabled(BRIDGE, false, true);
    f.host.set_enabled(BRIDGE, true, true);
    assert!(f.host.frame_tap_for(&ctx, FrameClass::BridgeV1).is_err());
    assert!(reader.latest().is_none());
    let again = f.bridge.ctx().unwrap();
    assert!(f.host.frame_tap_for(&again, FrameClass::BridgeV1).is_ok());
}

#[test]
fn a_port_from_a_context_presses_as_that_plugin_during_that_start() {
    let f = fx();
    let triggers = Arc::new(AtomicBool::new(true));
    let t = triggers.clone();
    let service = f
        .host
        .action_service::<Provider>(FEED, Arc::new(move || t.load(Ordering::SeqCst)))
        .unwrap();
    // The provider gets a slot that only registers it.
    let slot = service.provider_slot();
    slot.set(Some(Arc::new(Provider)));
    let ctx = f.bridge.ctx().unwrap();
    let port = service.port_for(&ctx).unwrap();
    assert_eq!(port.plugin().as_str(), BRIDGE);
    assert!(port.press("v_example", None, false).is_ok());
    let forged = PluginCtx::new(PluginId::parse(BRIDGE).unwrap(), Arc::new(Forged));
    assert!(service.port_for(&forged).is_err());
    // A device plugin without press: refused.
    assert!(service.port_for(&f.panel.ctx().unwrap()).is_err());
    f.host.set_enabled(BRIDGE, false, true);
    f.host.set_enabled(BRIDGE, true, true);
    assert!(
        port.press("v_example", None, false).is_err(),
        "bound to its start"
    );
    slot.set(None);
}

#[test]
fn a_stopped_device_plugin_loses_its_drivers() {
    let f = fx();
    let t = MockTransport::new();
    let devices = Devices::new(Arc::new(t.clone()));
    f.host.set_devices(devices.clone());
    let spec = t.driver("ignored: the host sets the owner");
    let ctx = f.panel.ctx().unwrap();
    f.host
        .add_driver_for(&ctx, spec.matches.clone(), spec.make.clone())
        .unwrap();
    let _panel = t.plug_panel();
    devices.scan().unwrap();
    let open = |d: &Devices| d.devices().iter().filter(|s| s.connected > 0).count();
    assert_eq!(open(&devices), 1);
    assert_eq!(devices.devices()[0].owner, PANEL, "owner set by the host");
    f.host.set_enabled(PANEL, false, true);
    devices.scan().unwrap();
    assert_eq!(open(&devices), 0, "the host removed its driver");
    // The old context adds nothing any more.
    assert!(
        f.host
            .add_driver_for(&ctx, spec.matches.clone(), spec.make.clone())
            .is_err()
    );
    let forged = PluginCtx::new(PluginId::parse(PANEL).unwrap(), Arc::new(Forged));
    assert!(
        f.host
            .add_driver_for(&forged, spec.matches, spec.make)
            .is_err()
    );
}
