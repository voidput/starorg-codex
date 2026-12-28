//! The timers as signals (`timers.*`, catalogue version 7): what a Designer part, a rule, a paired
//! device or the game overlay reads of them. One thread publishes them on the signal bus from this
//! PC's clock alone, so they read with Live telemetry off, with no game and no network. It wakes
//! when a timer was changed in some window and when the next one changes by itself.
//!
//! Plain class: the names are the built-in ones (the hangars, the vault door, the presets) or "Own
//! countdown" with its length. A name the player typed is never on the bus: an overlay, a stream
//! or a device may show these.

use std::sync::{PoisonError, Weak};
use std::time::Duration;

use starorg_core::timers::{self as core, BUILT_IN, Timers};
use starorg_signals::{Batch, Family, SignalId, Source, State, Value};

use super::{CHANGES, now_ms};
use crate::contract::Backend;

/// Timers with signals of their own after the hangars (`timers.next1` to `timers.next6`).
pub const NEXT_SLOTS: usize = 6;
/// The longest sleep: a PC that slept, or whose clock was set, is seen within it.
const LONGEST: Duration = Duration::from_secs(60);

pub const HANGAR_NAME: &str = "Executive hangars";
pub const VAULT_NAME: &str = "Vault door";

/// One of the next timers, as the slots carry it.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub name: String,
    /// One of `timers.nextN.state`'s keys.
    pub state: &'static str,
    /// When its state changes next (a countdown: when it ends), Unix ms.
    pub at_ms: i64,
}

/// "45 min", "2 h", "1 h 30 min".
fn minutes_text(m: u32) -> String {
    match (m / 60, m % 60) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

/// The vault door once it was seen opening, then the started countdowns: the first to change
/// first, a countdown that is over (ready, fallen in) before them all.
pub fn rows(t: &Timers, now: i64) -> Vec<Row> {
    let mut out = Vec::new();
    if let Some(opened) = t.vault_opened_ms {
        let v = core::vault_at(opened, now);
        out.push(Row {
            name: VAULT_NAME.into(),
            state: if v.open { "open" } else { "closed" },
            at_ms: v.changes_at_ms,
        });
    }
    for (id, &ends) in &t.running {
        let Some((name, minutes, implodes)) = t.countdown(id) else {
            continue;
        };
        let own = t.custom.iter().any(|c| &c.id == id);
        out.push(Row {
            name: if own {
                format!("Own countdown, {}", minutes_text(minutes))
            } else {
                name.to_owned()
            },
            state: match (ends > now, implodes) {
                (true, _) => "running",
                (false, true) => "imploded",
                (false, false) => "ready",
            },
            at_ms: ends,
        });
    }
    out.sort_by(|a, b| a.at_ms.cmp(&b.at_ms).then_with(|| a.name.cmp(&b.name)));
    out
}

/// Every `timers.*` value at `now` (`None`: the timers cannot be read, so they read N/A), and the
/// next moment one of them changes by itself.
pub fn values(t: Option<&Timers>, now: i64) -> (Vec<(SignalId, Value)>, i64) {
    let mut out = Vec::new();
    let mut set = |id: &str, v: Value| {
        if let Some(id) = SignalId::of(id) {
            out.push((id, v));
        }
    };
    let door = |open: bool| Value::State(State::key(if open { "open" } else { "closed" }));
    let Some(t) = t else {
        for id in SignalId::all().filter(|id| id.def().family == Family::Timers) {
            set(id.as_str(), Value::NotAvailable);
        }
        return (out, now + LONGEST.as_millis() as i64);
    };
    let h = core::hangar_at(&BUILT_IN, t.offset_s(&BUILT_IN), now);
    set("timers.hangar", door(h.open));
    set("timers.hangar.at", Value::TimeMs(h.changes_at_ms));
    let vault = t.vault_opened_ms.map(|at| core::vault_at(at, now));
    set(
        "timers.vault",
        vault.map_or(Value::NotAvailable, |v| door(v.open)),
    );
    set(
        "timers.vault.at",
        vault.map_or(Value::NotAvailable, |v| Value::TimeMs(v.changes_at_ms)),
    );
    let rows = rows(t, now);
    set("timers.count", Value::Count(rows.len() as u32));
    for n in 0..NEXT_SLOTS {
        let r = rows.get(n);
        let id = |field: &str| format!("timers.next{}.{field}", n + 1);
        set(
            &id("name"),
            r.map_or(Value::NotAvailable, |r| Value::Text(r.name.as_str().into())),
        );
        set(
            &id("state"),
            r.map_or(Value::NotAvailable, |r| Value::State(State::key(r.state))),
        );
        set(
            &id("at"),
            r.map_or(Value::NotAvailable, |r| Value::TimeMs(r.at_ms)),
        );
    }
    let next = rows
        .iter()
        .map(|r| r.at_ms)
        .chain([h.changes_at_ms])
        .filter(|&at| at > now)
        .min()
        .unwrap_or(h.changes_at_ms);
    (out, next)
}

/// Start the thread; it ends with the backend. Nothing is published when another publisher holds
/// `timers.*` already (a plugin may claim a family first).
pub fn start(b: Weak<dyn Backend>) {
    let Some(publisher) = b.upgrade().and_then(|b| {
        b.telemetry_host()
            .signal_bus()
            .publisher("timers", &[Family::Timers])
            .ok()
    }) else {
        return;
    };
    let _ = std::thread::Builder::new()
        .name("starorg-timer-signals".into())
        .spawn(move || {
            let epoch = publisher.begin(Source::Game, now_ms().max(0) as u64);
            let mut sent: Vec<(SignalId, Value)> = Vec::new();
            loop {
                let seen = *CHANGES.0.lock().unwrap_or_else(PoisonError::into_inner);
                let Some(backend) = b.upgrade() else { return };
                let now = now_ms();
                let (values, next) = values(backend.timers_saved().as_ref(), now);
                drop(backend);
                if values != sent {
                    let mut batch = Batch::new();
                    for (id, v) in &values {
                        batch.set(*id, v.clone());
                    }
                    publisher.publish(epoch, Source::Game, now.max(0) as u64, batch);
                    sent = values;
                }
                // A moment late, so the change has happened when it is read again.
                let wait = u64::try_from(next - now + 50)
                    .map_or(LONGEST, Duration::from_millis)
                    .min(LONGEST);
                let g = CHANGES.0.lock().unwrap_or_else(PoisonError::into_inner);
                drop(CHANGES.1.wait_timeout_while(g, wait, |n| *n == seen));
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use starorg_core::timers::{Change, Custom};

    const T0: i64 = BUILT_IN.opened_ms();

    fn get<'a>(v: &'a [(SignalId, Value)], id: &str) -> &'a Value {
        &v.iter().find(|(i, _)| i.as_str() == id).unwrap().1
    }

    #[test]
    fn every_timers_signal_has_a_value_and_nothing_else_is_set() {
        let (v, _) = values(Some(&Timers::default()), T0 + 1000);
        let all: Vec<_> = SignalId::all()
            .filter(|id| id.def().family == Family::Timers)
            .collect();
        assert_eq!(v.len(), all.len());
        assert!(v.iter().all(|(id, _)| id.def().family == Family::Timers));
        let (none, _) = values(None, T0);
        assert!(none.iter().all(|(_, v)| *v == Value::NotAvailable));
    }

    #[test]
    fn the_hangars_and_nothing_started() {
        let (v, next) = values(Some(&Timers::default()), T0 + 1000);
        assert_eq!(get(&v, "timers.hangar"), &Value::State(State::key("open")));
        assert_eq!(
            get(&v, "timers.hangar.at"),
            &Value::TimeMs(T0 + BUILT_IN.open_ms())
        );
        assert_eq!(next, T0 + BUILT_IN.open_ms());
        assert_eq!(get(&v, "timers.count"), &Value::Count(0));
        assert_eq!(get(&v, "timers.vault"), &Value::NotAvailable);
        assert_eq!(get(&v, "timers.next1.name"), &Value::NotAvailable);
    }

    #[test]
    fn started_timers_come_first_to_change_first_and_an_own_name_never_shows() {
        let now = T0 + 5_000;
        let t = Timers {
            custom: vec![Custom {
                id: "own-1".into(),
                name: "Meet Bob at the hangar".into(),
                minutes: 90,
            }],
            ..Default::default()
        };
        let t = t
            .changed(
                &BUILT_IN,
                &Change::Start {
                    id: "ruin-crypt".into(),
                },
                now - 60_000,
            )
            .unwrap()
            .changed(&BUILT_IN, &Change::Start { id: "own-1".into() }, now - 1000)
            .unwrap()
            .changed(&BUILT_IN, &Change::VaultOpened, now - 30_000)
            .unwrap();
        let r = rows(&t, now);
        let names: Vec<_> = r.iter().map(|r| (r.name.as_str(), r.state)).collect();
        assert_eq!(
            names,
            [
                ("Vault door", "open"),
                ("Ruin Green Keycard Printer (Crypt)", "running"),
                ("Own countdown, 1 h 30 min", "running"),
            ]
        );
        let (v, next) = values(Some(&t), now);
        assert_eq!(get(&v, "timers.count"), &Value::Count(3));
        assert_eq!(next, now + 30_000, "the vault door closes first");
        assert!(
            !v.iter()
                .any(|(_, v)| matches!(v, Value::Text(s) if s.contains("Bob")))
        );
        // Once over: a printer is ready, sorted first.
        let later = now + 30 * 60_000;
        let r = rows(&t, later);
        assert_eq!(r[0].name, "Ruin Green Keycard Printer (Crypt)");
        assert_eq!(r[0].state, "ready");
    }

    #[test]
    fn minutes_read_as_the_page_writes_them() {
        assert_eq!(minutes_text(45), "45 min");
        assert_eq!(minutes_text(120), "2 h");
        assert_eq!(minutes_text(90), "1 h 30 min");
    }
}
