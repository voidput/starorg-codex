//! Implicit grants (spec section 7): while a built-in's switch is on, every capability in its
//! manifest is granted. Nothing is stored and nothing is asked.

use starorg_plugin_api::Manifest;

use crate::status::{Capability, Grant, GrantOrigin};

/// One grant per manifest entry, in manifest order.
pub(crate) fn implicit(m: &Manifest, in_use: bool) -> Vec<Grant> {
    let c = &m.capabilities;
    let mut out = Vec::new();
    let mut add = |capability: Capability, scope: String| {
        out.push(Grant {
            capability,
            scope,
            origin: GrantOrigin::Implicit,
            in_use,
        })
    };
    for p in &c.signals {
        add(Capability::Signals, p.clone());
    }
    if !c.signals.is_empty() {
        let names: Vec<&str> = [
            (starorg_signals::Source::Game, "game"),
            (starorg_signals::Source::Replay, "replay"),
            (starorg_signals::Source::Mock, "mock"),
        ]
        .into_iter()
        .filter(|(s, _)| c.signal_sources.has(*s))
        .map(|(_, n)| n)
        .collect();
        add(Capability::SignalSources, names.join(","));
    }
    for host in &c.net {
        add(Capability::Net, host.clone());
    }
    if let Some(bytes) = c.storage {
        add(Capability::Storage, format!("{bytes} bytes"));
    }
    if c.actions {
        add(Capability::Actions, String::new());
    }
    for h in &c.hid {
        let reports: Vec<String> = h
            .feature_reports
            .iter()
            .map(|r| format!("0x{r:02x}"))
            .collect();
        add(
            Capability::Hid,
            format!(
                "vendor 0x{:04x}, usage page 0x{:04x}, reports {}",
                h.vendor,
                h.usage_page,
                reports.join(" ")
            ),
        );
    }
    for f in &c.publish {
        add(Capability::Publish, format!("{}.*", f.prefix()));
    }
    for f in &c.frames {
        add(Capability::Frames, f.as_str().to_string());
    }
    for t in &c.trusted {
        add(Capability::Trusted, t.as_str().to_string());
    }
    // Unreachable while the registry refuses `screen`; kept so a grant is never silent.
    if c.screen {
        add(Capability::Screen, String::new());
    }
    out
}

/// The audit text of a grant: `signals:control.*`, `actions`.
pub(crate) fn what(g: &Grant) -> String {
    if g.scope.is_empty() {
        g.capability.as_str().to_string()
    } else {
        format!("{}:{}", g.capability.as_str(), g.scope)
    }
}
