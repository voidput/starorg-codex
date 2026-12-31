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
    for g in &c.shared {
        add(Capability::Shared, g.as_str().to_string());
    }
    for g in &c.user_origin {
        add(Capability::UserOrigin, g.as_str().to_string());
    }
    if c.sign_in {
        add(Capability::SignIn, String::new());
    }
    for g in &c.secrets {
        add(Capability::Secrets, g.as_str().to_string());
    }
    if c.team {
        add(Capability::Team, String::new());
    }
    if let Some(level) = c.log {
        add(Capability::Log, level.as_str().to_string());
    }
    if let Some(bytes) = c.data {
        add(Capability::Data, format!("{bytes} bytes"));
    }
    if let Some(n) = c.values {
        add(Capability::Values, n.to_string());
    }
    for g in &c.content {
        add(Capability::Content, g.as_str().to_string());
    }
    if let Some(bytes) = c.memory {
        add(Capability::Memory, format!("{bytes} bytes"));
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Task S8: a first-party built-in with the sandbox keys shows each as a grant, so none is
    /// silent.
    #[test]
    fn sandbox_keys_are_listed_as_grants() {
        let m = Manifest::parse(
            "[plugin]\nid = \"com.example.s\"\nname = \"S\"\ndescription = \"S.\"\n\
             version = \"1.0.0\"\napi = \"1\"\nkind = [\"sink\"]\n[capabilities]\n\
             shared = [\"frame\", \"help\"]\nuser_origin = [\"ws\"]\nsign_in = true\n\
             secrets = [\"token\"]\nteam = true\nlog = \"redacted\"\n\
             data = \"1MiB\"\nvalues = 2\ncontent = [\"looks\"]\nmemory = \"1MiB\"\n\
             net = [\"api.example.org\", \"hooks.example.com/in/abc/\"]\n",
        )
        .unwrap();
        let got: Vec<String> = implicit(&m, true).iter().map(what).collect();
        assert_eq!(
            got,
            [
                "net:api.example.org",
                "net:hooks.example.com/in/abc/",
                "shared:frame",
                "shared:help",
                "user_origin:ws",
                "sign_in",
                "secrets:token",
                "team",
                "log:redacted",
                "data:1048576 bytes",
                "values:2",
                "content:looks",
                "memory:1048576 bytes"
            ]
        );
    }
}
