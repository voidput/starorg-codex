//! LAN view's game actions (stage 5 of docs/plans/specs/telemetry-lan-view.md): one tap on a
//! paired device presses one action in the game, through the same gate as the Live telemetry
//! screen's Actions tab. The only place in LAN view that can press anything.
//!
//! A press is let through only when all of these hold, checked at every press:
//! - the device's own "Allow actions" switch is on (`lan-devices.json` `allow_actions`; off
//!   when paired, turned on only on the PC after a confirmation; no route changes it);
//! - "Allow game actions" is on in the app (`TelemetryBackend::telemetry_triggers_active`);
//! - a live stream runs and is connected to a game (`TelemetryHost::game_running`).
//!
//! Then the device's own limits: at most [`PRESSES_PER_SECOND`] presses a second (refusals as
//! in flight count too) and one press at a time per device ([`Limiter`]). The device's switch
//! is read again just before the press, with its session still open, so a revoke on the PC
//! refuses the very next press. A dangerous action (`starorg_telemetry::trigger::is_dangerous`:
//! self destruct, eject...) is never pressed from a device: it is not in the list a device gets
//! and its press is refused (`403 pc_only`); a device's own confirmation never counts. Then the
//! shared gate itself (`TelemetryBackend::telemetry_lan_press`: the game's list, one press of
//! an action in flight from any client, the 1 s debounce). One tap is one press: the body names
//! an action only, never a hold, a repeat or a list of actions, and anything else in it is
//! refused.
//!
//! Every press that reaches the game is one Activity line ([`activity_line`]: the device's
//! name, the action and the answer; never a key, a session, a counter or an address). Refused
//! presses go through the bridge's [`RefusedLines`] rule per device: the first of a 10 s window
//! is written, the rest counted into one summary line ([`refused_summary`]), so a device cannot
//! push the press record out of Activity. Signing (`Authorization`, a counter that only goes
//! up) is the same as every other request's: a captured press cannot be sent again.

use super::{Core, body_json, lock};
use crate::bridge::{REFUSED_WINDOW, RefusedLines};
use crate::contract::telemetry::{TelemetryActions, TelemetryBackend, TelemetryTriggerResult};
use serde_json::{Value, json};
use starorg_lan::{Reply, Request};
use starorg_telemetry::trigger::{is_dangerous, valid_action_name};
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Presses one device may send in [`RATE_WINDOW`].
pub const PRESSES_PER_SECOND: usize = 4;
/// The rate's window.
pub const RATE_WINDOW: Duration = Duration::from_secs(1);
/// A non-empty action list is kept this long (as the bridge does), an empty or failed one
/// [`ACTIONS_EMPTY_TTL`]: a device asking again does not call the game each time.
const ACTIONS_TTL: Duration = Duration::from_secs(30);
const ACTIONS_EMPTY_TTL: Duration = Duration::from_secs(5);

/// The command names this module serves (`POST /api/c/<name>`), only to a device whose actions
/// are [`Ready::Ready`]. Not in `project::REMOTE_SERVED` (the read-only views) and not in
/// `project::REMOTE_NEVER`.
pub const REMOTE_ACTIONS: &[&str] = &["telemetry_actions", "telemetry_trigger"];

/// Whether a device's press can go through now, and if not, why (the remote page shows it).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ready {
    Ready,
    /// "Allow actions" is off for this device on the PC.
    DeviceOff,
    /// "Allow game actions" is off in the app.
    GameActionsOff,
    /// No live stream connected to a game (stopped, a replay, the game not running).
    NotRunning,
}

impl Ready {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::DeviceOff => "device_off",
            Self::GameActionsOff => "game_actions_off",
            Self::NotRunning => "not_running",
        }
    }

    /// The Activity wording of a refusal.
    fn words(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::DeviceOff => "actions are off for this device",
            Self::GameActionsOff => "game actions are off on the PC",
            Self::NotRunning => "the game is not running",
        }
    }
}

/// The state of a device's actions, in the order the page explains it.
pub fn readiness(allow: bool, b: Option<&(dyn TelemetryBackend + Send + Sync)>) -> Ready {
    if !allow {
        return Ready::DeviceOff;
    }
    let Some(b) = b else {
        return Ready::NotRunning;
    };
    if !b.telemetry_triggers_active() {
        return Ready::GameActionsOff;
    }
    if !b.telemetry_host().game_running() {
        return Ready::NotRunning;
    }
    Ready::Ready
}

/// Why the device's limiter refused a press.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Limit {
    /// Over [`PRESSES_PER_SECOND`].
    Rate,
    /// This device's previous press still waits for the game.
    InFlight,
}

#[derive(Default)]
struct Slot {
    /// Presses let through and presses refused as in flight, in the last [`RATE_WINDOW`].
    recent: VecDeque<Instant>,
    in_flight: bool,
    /// The device's refused presses held back from Activity (the first of a window written).
    refused: RefusedLines,
    /// The device's name when it was last refused (for the summary line).
    name: String,
}

/// Per device: presses in the last second, the one in flight and its refusals held back from
/// Activity. Memory only.
#[derive(Default)]
pub struct Limiter {
    per: HashMap<String, Slot>,
}

impl Limiter {
    /// A press may start now (counted, and in flight until [`Limiter::end`]). A refusal as in
    /// flight counts toward the rate too, so a device sending while its press waits is soon
    /// refused as over the rate.
    pub fn begin(&mut self, device: &str, now: Instant) -> Result<(), Limit> {
        let s = self.per.entry(device.to_owned()).or_default();
        while s
            .recent
            .front()
            .is_some_and(|t| now.saturating_duration_since(*t) >= RATE_WINDOW)
        {
            s.recent.pop_front();
        }
        if s.recent.len() >= PRESSES_PER_SECOND {
            return Err(Limit::Rate);
        }
        s.recent.push_back(now);
        if s.in_flight {
            return Err(Limit::InFlight);
        }
        s.in_flight = true;
        Ok(())
    }

    /// The press [`Limiter::begin`] let through was answered (or failed).
    pub fn end(&mut self, device: &str) {
        if let Some(s) = self.per.get_mut(device) {
            s.in_flight = false;
        }
    }

    /// A refused press of `device` (named `name`) at `now`: `true` when its own Activity line
    /// is written, `false` when it is only counted (the bridge's [`RefusedLines`] rule, per
    /// device). A device sending refused presses as fast as it can writes one line and then
    /// one summary per window, so it cannot push its own press lines out of Activity.
    pub fn note_refusal(&mut self, device: &str, name: &str, now: Instant) -> bool {
        let s = self.per.entry(device.to_owned()).or_default();
        name.clone_into(&mut s.name);
        s.refused.note(now)
    }

    /// The summaries due at `now` (`force`: all of them now): (device name, refusals counted).
    pub fn due(&mut self, now: Instant, force: bool) -> Vec<(String, u32)> {
        self.per
            .values_mut()
            .filter_map(|s| Some((s.name.clone(), s.refused.flush_count(now, force)?)))
            .collect()
    }

    /// The device was removed or its actions turned off: its rate and held refusals go (the
    /// held count is returned for its summary line). A press still in flight keeps its slot
    /// until [`Limiter::end`], so the device cannot start a second one meanwhile.
    pub fn forget(&mut self, device: &str) -> Option<(String, u32)> {
        let s = self.per.get_mut(device)?;
        let held = s
            .refused
            .flush_count(Instant::now(), true)
            .map(|n| (s.name.clone(), n));
        if s.in_flight {
            s.recent.clear();
            s.refused = RefusedLines::default();
        } else {
            self.per.remove(device);
        }
        held
    }

    /// Every device forgotten (the server stops, every device removed); the held counts.
    pub fn clear(&mut self) -> Vec<(String, u32)> {
        let held = self.due(Instant::now(), true);
        self.per.retain(|_, s| s.in_flight);
        for s in self.per.values_mut() {
            s.recent.clear();
            s.refused = RefusedLines::default();
        }
        held
    }
}

/// The Activity line of a device's refused presses that were counted, not listed.
pub fn refused_summary(device: &str, n: u32) -> String {
    let what = if n == 1 { "press" } else { "presses" };
    format!(
        "LAN view: {device}: {n} more {what} refused (counted, not listed one by one, within {} s)",
        REFUSED_WINDOW.as_secs()
    )
}

/// Write the summary lines in `held` to Activity.
pub(super) fn write_summaries(core: &Core, held: Vec<(String, u32)>) {
    for (name, n) in held {
        note(core, &refused_summary(&name, n), true);
    }
}

/// The press body: `{"action": "<a-z 0-9 _, 1-64>"}`. Any other key (a hold, a repeat, a
/// confirmation), a list or a bad name refuses the whole request.
pub fn parse_press(v: &Value) -> Option<String> {
    let o = v.as_object()?;
    if o.keys().any(|k| k != "action") {
        return None;
    }
    let action = o.get("action")?.as_str()?;
    valid_action_name(action).then(|| action.to_owned())
}

/// The action list as a device gets it: names and categories (the Actions tab's groups) of the
/// actions it may press, and the names of the game's dangerous ones it may not (`pc_only`:
/// pressed on the PC only, never from a device). No error text (it can name an address on the
/// PC).
pub fn actions_view(a: &TelemetryActions) -> Value {
    let (pc_only, list): (Vec<_>, Vec<_>) = a
        .actions
        .iter()
        .partition(|x| is_dangerous(&x.action_name) || a.dangerous.contains(&x.action_name));
    let list: Vec<Value> = list
        .iter()
        .map(|x| json!({"action_name": x.action_name, "category": x.category}))
        .collect();
    let pc_only: Vec<&str> = pc_only.iter().map(|x| x.action_name.as_str()).collect();
    json!({"actions": list, "pc_only": pc_only})
}

/// Whether `action` is pressed on the PC only: the same predicate as [`actions_view`]'s
/// `pc_only` (the static dangerous table, plus the names the last list a device got marked
/// `pc_only`, kept even past its time: a stale entry only refuses more).
pub fn is_pc_only(action: &str, listed: Option<&Value>) -> bool {
    is_dangerous(action)
        || listed
            .and_then(|v| v["pc_only"].as_array())
            .is_some_and(|l| l.iter().any(|x| x.as_str() == Some(action)))
}

/// A press's answer as a device gets it: the game's status and message, the gate's refusal,
/// or a fixed text for a failed call (its own text can name an address on the PC).
pub fn press_view(r: &TelemetryTriggerResult) -> Value {
    json!({
        "action": r.action,
        "outcome": r.outcome.as_ref().map(|o| json!({"status": o.status.as_str(), "message": o.message})),
        "refused": r.refused.as_ref().map(|x| json!({"reason": x.reason, "message": x.message})),
        "error": r.error.as_ref().map(|_| "The game did not answer the press."),
    })
}

/// The press's answer in one word or two for Activity, and whether it reached the game (an
/// answer or a failed call: always written) or the gate refused it (held back like every
/// refusal).
fn verdict(r: &TelemetryTriggerResult) -> (String, bool) {
    if let Some(o) = &r.outcome {
        return (o.status.as_str().to_owned(), true);
    }
    if let Some(x) = &r.refused {
        return (format!("refused ({})", x.reason), false);
    }
    ("failed (the game did not answer)".to_owned(), true)
}

/// One Activity line of a device's press: the device's name (cleaned when paired or renamed),
/// the action (a valid name only, else "?") and the answer.
pub fn activity_line(device: &str, action: &str, answer: &str) -> String {
    let action = if valid_action_name(action) {
        action
    } else {
        "?"
    };
    format!("LAN view: {device} pressed {action}: {answer}")
}

fn note(core: &Core, line: &str, warn: bool) {
    if let Some(b) = core.backend() {
        b.telemetry_lan_activity(line, warn);
    }
}

/// The device's state now; a state other than ready also drops the kept action list (the
/// stream stopped, the game or the ship may change before the next one).
fn ready_now(core: &Core, allow: bool) -> (Ready, Option<Arc<dyn TelemetryBackend + Send + Sync>>) {
    let b = core.backend();
    let ready = readiness(allow, b.as_deref());
    if ready != Ready::Ready {
        *lock(&core.actions) = None;
    }
    (ready, b)
}

/// `POST /api/me`: the device's name on the PC and the state of its actions.
pub(super) fn me(core: &Core, req: &Request) -> Reply {
    let (device, sid) = match core.authed(req) {
        Ok(x) => x,
        Err(r) => return r,
    };
    core.page_seen(&sid);
    let Some(d) = lock(&core.devices).get(&device) else {
        return super::unauthorized();
    };
    let (ready, _) = ready_now(core, d.allow_actions);
    // `now_ms`: this PC's clock, so the page can tell how old an alert is (`sent_ms`).
    let mut v = json!({"name": d.name, "actions": ready.as_str(), "now_ms": super::now_ms()});
    // Only when on: the page shows its Screens tab for it.
    if d.screens {
        v["screens"] = true.into();
        // The cockpit screen the PC set for this device, and which setting of it this is.
        if let Some(id) = d.screen {
            v["screen"] = json!({"id": id, "rev": d.screen_rev});
        }
    }
    Reply::json(200, &v)
}

fn actions_off(ready: Ready) -> Reply {
    Reply::json(
        403,
        &json!({"error": "actions_off", "reason": ready.as_str()}),
    )
}

/// `POST /api/c/telemetry_actions`: the game's actions a device may press, only while the
/// device's actions are ready (else `403 {"error": "actions_off", "reason"}`); `503
/// list_failed` when the game's list could not be read (nothing kept, asked again next time).
pub(super) fn list(core: &Core, req: &Request) -> Reply {
    let (device, sid) = match core.authed(req) {
        Ok(x) => x,
        Err(r) => return r,
    };
    core.page_seen(&sid);
    let Some(d) = lock(&core.devices).get(&device) else {
        return super::unauthorized();
    };
    let (ready, b) = ready_now(core, d.allow_actions);
    let (Ready::Ready, Some(b)) = (ready, b) else {
        return actions_off(ready);
    };
    if let Some((at, ttl, v)) = &*lock(&core.actions)
        && at.elapsed() < *ttl
    {
        return Reply::json(200, v);
    }
    let Ok(a) = b.telemetry_actions() else {
        return Reply::error(503, "list_failed");
    };
    let v = actions_view(&a);
    let full = v["actions"].as_array().is_some_and(|a| !a.is_empty());
    let ttl = if full { ACTIONS_TTL } else { ACTIONS_EMPTY_TTL };
    *lock(&core.actions) = Some((Instant::now(), ttl, v.clone()));
    Reply::json(200, &v)
}

/// `POST /api/c/telemetry_trigger`: one press. In order: the signature (`401`), the body
/// (`400`), the device's rate and in-flight guard (`429 rate_limited` / `in_flight`), the
/// device's switch (read again now, with its session still open: `401` once removed or its
/// sessions ended), "Allow game actions" and a running game (`403 actions_off`), a dangerous
/// action (`403 pc_only`: pressed on the PC only), then the shared gate and the game (`200`
/// with the answer, a refusal or a failure).
pub(super) fn press(core: &Core, req: &Request) -> Reply {
    let (device, sid) = match core.authed(req) {
        Ok(x) => x,
        Err(r) => return r,
    };
    core.page_seen(&sid);
    let Some(action) = body_json(req).as_ref().and_then(parse_press) else {
        return Reply::error(400, "bad_body");
    };
    let Some(d) = lock(&core.devices).get(&device) else {
        return super::unauthorized();
    };
    // A refusal's line: the first of a window, the rest counted ([`Limiter::note_refusal`]).
    let refused = |answer: &str| {
        if lock(&core.limits).note_refusal(&device, &d.name, Instant::now()) {
            note(core, &activity_line(&d.name, &action, answer), true);
        }
    };
    // (The limiter's lock is let go before a refusal takes it again.)
    let begun = lock(&core.limits).begin(&device, Instant::now());
    match begun {
        Ok(()) => {}
        Err(Limit::Rate) => {
            refused("refused (too many presses a second)");
            return Reply::error(429, "rate_limited");
        }
        Err(Limit::InFlight) => {
            refused("refused (the last press still waits)");
            return Reply::error(429, "in_flight");
        }
    }
    // Released on every path out.
    struct End<'a>(&'a Core, &'a str);
    impl Drop for End<'_> {
        fn drop(&mut self) {
            lock(&self.0.limits).end(self.1);
        }
    }
    let _end = End(core, &device);
    // Read again just before the press: the PC may have turned the switch off or removed the
    // device (its sessions ended) since this request came in.
    let Some(d) = lock(&core.devices).get(&device) else {
        return super::unauthorized();
    };
    if !lock(&core.sessions).alive(Instant::now(), &sid) {
        return super::unauthorized();
    }
    let (ready, b) = ready_now(core, d.allow_actions);
    let (Ready::Ready, Some(b)) = (ready, b) else {
        refused(&format!("refused ({})", ready.words()));
        return actions_off(ready);
    };
    let listed = lock(&core.actions).as_ref().map(|(_, _, v)| v.clone());
    if is_pc_only(&action, listed.as_ref()) {
        refused("refused (dangerous actions are pressed on the PC only)");
        return Reply::error(403, "pc_only");
    }
    let r = b.telemetry_lan_press(&action);
    let (word, reached) = verdict(&r);
    if reached {
        b.telemetry_lan_activity(&activity_line(&d.name, &action, &word), r.outcome.is_none());
    } else {
        refused(&word);
    }
    Reply::json(200, &press_view(&r))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_press_body_is_one_action_only() {
        assert_eq!(
            parse_press(&json!({"action": "v_lights"})),
            Some("v_lights".into())
        );
        for bad in [
            json!({"action": "v_lights", "hold_ms": 500}),
            json!({"action": "v_lights", "repeat": 3}),
            // A device's confirmation is not part of a press: it never counts.
            json!({"action": "v_self_destruct", "confirmed": true}),
            json!({"action": ["v_lights", "v_lights"]}),
            json!({"action": "V-LIGHTS"}),
            json!({"action": ""}),
            json!({"req": {"action": "v_lights"}}),
            json!([]),
        ] {
            assert_eq!(parse_press(&bad), None, "{bad}");
        }
    }

    #[test]
    fn four_presses_a_second_and_one_at_a_time_per_device() {
        let mut l = Limiter::default();
        let t0 = Instant::now();
        l.begin("a", t0).unwrap();
        // The same device again before its press was answered.
        assert_eq!(l.begin("a", t0), Err(Limit::InFlight));
        // Another device is not held up.
        l.begin("b", t0).unwrap();
        l.end("a");
        for i in 2..PRESSES_PER_SECOND {
            l.begin("a", t0 + Duration::from_millis(i as u64)).unwrap();
            l.end("a");
        }
        let t1 = t0 + Duration::from_millis(500);
        assert_eq!(l.begin("a", t1), Err(Limit::Rate));
        assert_eq!(l.begin("a", t1), Err(Limit::Rate));
        // A second later the window is empty again.
        l.begin("a", t0 + Duration::from_millis(1100)).unwrap();
        l.end("a");
        assert_eq!(l.forget("a"), None);
        assert!(!l.per.contains_key("a"));
    }

    #[test]
    fn in_flight_refusals_count_toward_the_rate() {
        let mut l = Limiter::default();
        let t0 = Instant::now();
        l.begin("a", t0).unwrap();
        // While the press waits, a flood: in flight until the window is full, then over the
        // rate, even once the press is answered.
        for _ in 1..PRESSES_PER_SECOND {
            assert_eq!(l.begin("a", t0), Err(Limit::InFlight));
        }
        assert_eq!(l.begin("a", t0), Err(Limit::Rate));
        l.end("a");
        assert_eq!(
            l.begin("a", t0 + Duration::from_millis(10)),
            Err(Limit::Rate)
        );
        l.begin("a", t0 + RATE_WINDOW).unwrap();
    }

    #[test]
    fn refusals_write_one_line_per_window_per_device_and_a_summary() {
        let mut l = Limiter::default();
        let t0 = Instant::now();
        assert!(l.note_refusal("a", "Phone", t0));
        for i in 1..=600 {
            assert!(!l.note_refusal("a", "Phone", t0 + Duration::from_millis(i)));
        }
        // Another device's first refusal is its own line.
        assert!(l.note_refusal("b", "Tablet", t0));
        assert!(l.due(t0 + Duration::from_secs(1), false).is_empty());
        assert_eq!(
            l.due(t0 + REFUSED_WINDOW, false),
            [("Phone".to_owned(), 600)]
        );
        assert_eq!(
            refused_summary("Phone", 600),
            "LAN view: Phone: 600 more presses refused (counted, not listed one by one, within 10 s)"
        );
        // Removed with refusals held: the count comes out at once.
        assert!(!l.note_refusal("a", "Phone", t0 + REFUSED_WINDOW));
        assert_eq!(l.forget("a"), Some(("Phone".to_owned(), 1)));
    }

    #[test]
    fn forgetting_a_device_keeps_the_press_in_flight() {
        let mut l = Limiter::default();
        let t0 = Instant::now();
        l.begin("a", t0).unwrap();
        l.forget("a");
        // Its press is still waiting: no second one alongside it.
        assert_eq!(l.begin("a", t0), Err(Limit::InFlight));
        l.end("a");
        l.clear();
        l.begin("a", t0 + Duration::from_millis(1)).unwrap();
        l.clear();
        assert_eq!(
            l.begin("a", t0 + Duration::from_millis(2)),
            Err(Limit::InFlight)
        );
    }

    #[test]
    fn dangerous_actions_are_not_in_a_device_s_list() {
        use starorg_telemetry::trigger::TriggerableAction;
        let a = TelemetryActions {
            actions: ["v_lights", "v_self_destruct", "v_eject"]
                .iter()
                .map(|n| TriggerableAction {
                    action_name: (*n).into(),
                    category: "vehicle_general".into(),
                    holdable: false,
                })
                .collect(),
            triggers_active: true,
            dangerous: vec!["v_self_destruct".into(), "v_eject".into()],
            source: "game".into(),
            error: None,
        };
        let v = actions_view(&a);
        assert_eq!(
            v["actions"],
            json!([{"action_name": "v_lights", "category": "vehicle_general"}])
        );
        assert_eq!(v["pc_only"], json!(["v_self_destruct", "v_eject"]));
    }

    #[test]
    fn a_press_refuses_what_the_list_marked_pc_only() {
        // The static table, with or without a list.
        assert!(is_pc_only("v_self_destruct", None));
        assert!(!is_pc_only("v_lights", None));
        // A name the game's own dangerous list adds (beyond the static table).
        let listed = json!({"actions": [], "pc_only": ["v_custom_danger"]});
        assert!(is_pc_only("v_custom_danger", Some(&listed)));
        assert!(!is_pc_only("v_lights", Some(&listed)));
    }

    #[test]
    fn activity_lines_carry_the_device_and_a_valid_action_only() {
        assert_eq!(
            activity_line("Test tablet", "v_lights", "OK"),
            "LAN view: Test tablet pressed v_lights: OK"
        );
        assert_eq!(
            activity_line("Test tablet", "x\ny", "OK"),
            "LAN view: Test tablet pressed ?: OK"
        );
    }
}
