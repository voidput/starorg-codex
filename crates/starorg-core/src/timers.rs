//! Hangar and contested-zone timers (docs/plans/specs/v21-timers-sounds-links.md 1 and 2): the
//! executive hangars' cycle with its five lights, countdowns started by hand, and the vault door.
//!
//! A port of the owner's Stream Deck plugin `cztimer-opendeck` (MIT). Its cycle data, light steps
//! and countdown presets come from exec.xyxyll.com (MIT, notice in `THIRD_PARTY_NOTICES.md`) and
//! cztimer.com. Everything here is a pure function of a clock value in Unix ms: no clock is read, no
//! file and no network. `tests/fixtures/timers-plugin.json` holds the plugin's own answers over two
//! full cycles (`scripts/timers-fixture.cjs`).
//!
//! - [`Cycle`]: when one opening began and how long open and closed last. Only [`Cycle::new`] makes
//!   one, and it refuses durations 5 % or more away from 65 / 120 minutes.
//! - [`BUILT_IN`]: the values this version ships, with the patch they were read on. A new patch may
//!   need new ones; there is no online source.
//! - [`Timers`]: what the player set (the app's `timers.json`). A correction names the built-in
//!   values it was made against: with other values it no longer means anything and is dropped.
//! - [`due`] and [`next_due`]: which alerts fall between two moments. The alert words and ids are in
//!   `data/timer-alerts.json`. No voice pack has clips of them (`scripts/voice_packs.py` does not
//!   read that file): the computer's voice speaks them.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::OnceLock;

const MIN: i64 = 60_000;
/// How long open and closed last by design; real ones are a few tenths of a second longer.
pub const NOMINAL_OPEN_MS: i64 = 65 * MIN;
pub const NOMINAL_CLOSED_MS: i64 = 120 * MIN;
/// Half a cycle either way, in seconds: the most a correction can need.
pub const MAX_OFFSET_S: i64 = (NOMINAL_OPEN_MS + NOMINAL_CLOSED_MS) / 2000;

pub const LIGHTS: usize = 5;
// The light steps, in fixed ms into the cycle: open, one goes dark every 12 min (the last 5 min all
// are); closed, one turns green every 24 min.
const OPEN_STEP: i64 = 12 * MIN;
const OPEN_LIT_END: i64 = 60 * MIN;
const CLOSED_START: i64 = NOMINAL_OPEN_MS;
const CLOSED_STEP: i64 = 24 * MIN;
const CLOSED_END: i64 = CLOSED_START + CLOSED_STEP * LIGHTS as i64;

/// The vault door: open a minute, closed twenty, over and over.
pub const VAULT_OPEN_MS: i64 = MIN;
pub const VAULT_CYCLE_MS: i64 = 21 * MIN;

/// A countdown's early alert; one no longer than this has none.
pub const ZONE_SOON_MS: i64 = 3 * MIN;
pub const MAX_MINUTES: u32 = 600;
pub const MAX_CUSTOM: usize = 20;
pub const NAME_MAX: usize = 40;
pub const OPENING_LEAD_MAX: u32 = 60;
pub const CLOSING_LEAD_MAX: u32 = 30;
/// An alert this late is not given any more (the PC slept, the app was closed).
pub const LATE_MAX_MS: i64 = MIN;

/// The hangars' cycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cycle {
    /// One moment the doors opened.
    opened_ms: i64,
    open_ms: i64,
    closed_ms: i64,
}

impl Cycle {
    /// `None` for durations 5 % or more away from 65 / 120 minutes, or an opening before 2020.
    pub const fn new(opened_ms: i64, open_ms: i64, closed_ms: i64) -> Option<Self> {
        const fn near(v: i64, nominal: i64) -> bool {
            v > nominal - nominal / 20 && v < nominal + nominal / 20
        }
        if opened_ms > 1_577_836_800_000
            && near(open_ms, NOMINAL_OPEN_MS)
            && near(closed_ms, NOMINAL_CLOSED_MS)
        {
            Some(Self {
                opened_ms,
                open_ms,
                closed_ms,
            })
        } else {
            None
        }
    }

    pub const fn length_ms(&self) -> i64 {
        self.open_ms + self.closed_ms
    }
    pub const fn opened_ms(&self) -> i64 {
        self.opened_ms
    }
    pub const fn open_ms(&self) -> i64 {
        self.open_ms
    }
    pub const fn closed_ms(&self) -> i64 {
        self.closed_ms
    }
}

/// The cycle this version ships, the patch it was read on and when (2026-09-23).
pub const BUILT_IN: Cycle = match Cycle::new(1_789_585_505_639, 3_900_123, 7_200_227) {
    Some(c) => c,
    None => panic!("the built-in hangar cycle is out of range"),
};
pub const BUILT_IN_PATCH: &str = "4.10.1";
pub const BUILT_IN_READ_MS: i64 = 1_790_121_600_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Light {
    Green,
    Red,
    Off,
}

fn lights_at(into: i64) -> [Light; LIGHTS] {
    let first =
        |n: i64, a: Light, b: Light| std::array::from_fn(|i| if (i as i64) < n { a } else { b });
    if into < OPEN_LIT_END {
        first(LIGHTS as i64 - into / OPEN_STEP, Light::Green, Light::Off)
    } else if (CLOSED_START..CLOSED_END).contains(&into) {
        first(
            (into - CLOSED_START) / CLOSED_STEP,
            Light::Green,
            Light::Red,
        )
    } else {
        [Light::Off; LIGHTS]
    }
}

/// The hangars at one moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hangar {
    pub open: bool,
    /// How far into the cycle; 0 is the opening.
    pub into_ms: i64,
    /// When the doors open or close next.
    pub changes_at_ms: i64,
    pub lights: [Light; LIGHTS],
    /// When each light shows something else.
    pub light_changes_at_ms: [i64; LIGHTS],
    /// Which cycle this is, 1 for the one that began at the cycle's own opening.
    pub number: i64,
}

/// The hangars at `now`; a positive offset means they are further along than the cycle says.
pub fn hangar_at(c: &Cycle, offset_s: i64, now: i64) -> Hangar {
    let len = c.length_ms();
    // Saturating: a correction out of range ([`Timers::check`] refuses one) never overflows.
    let shifted = now
        .saturating_add(offset_s.saturating_mul(1000))
        .saturating_sub(c.opened_ms);
    let into = shifted.rem_euclid(len);
    let open = into < c.open_ms;
    let lights = lights_at(into);
    let left = if open { c.open_ms } else { len } - into;
    let marks = || {
        (1..=5)
            .map(|k| OPEN_STEP * k)
            .chain([CLOSED_START])
            .chain((1..=5).map(|k| CLOSED_START + CLOSED_STEP * k))
            .chain([len])
    };
    let light_changes_at_ms = std::array::from_fn(|i| {
        marks()
            .chain(marks().map(|m| m + len))
            .find(|&m| m > into && lights_at(m % len)[i] != lights[i])
            .map_or(now + left, |m| now + m - into)
    });
    Hangar {
        open,
        into_ms: into,
        changes_at_ms: now + left,
        lights,
        light_changes_at_ms,
        number: shifted.div_euclid(len) + 1,
    }
}

/// The offset, in seconds, that makes the doors open (or close, `opened` false) right at `now`: the
/// nearest such moment, so at most half a cycle.
pub fn offset_for(c: &Cycle, opened: bool, now: i64) -> i64 {
    let len = c.length_ms();
    let into = (now - c.opened_ms).rem_euclid(len);
    let mut x = if opened { 0 } else { c.open_ms } - into;
    if 2 * x < -len {
        x += len;
    } else if 2 * x > len {
        x -= len;
    }
    // Rounded half up.
    (x + 500).div_euclid(1000)
}

/// The vault door at one moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Vault {
    pub open: bool,
    pub changes_at_ms: i64,
}

/// The vault door at `now`, seen opening at `opened_ms`.
pub fn vault_at(opened_ms: i64, now: i64) -> Vault {
    let into = (now - opened_ms).rem_euclid(VAULT_CYCLE_MS);
    let open = into < VAULT_OPEN_MS;
    let end = if open { VAULT_OPEN_MS } else { VAULT_CYCLE_MS };
    Vault {
        open,
        changes_at_ms: now + end - into,
    }
}

/// A countdown the app offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Preset {
    pub id: &'static str,
    pub name: &'static str,
    pub minutes: u32,
    /// Its end is something falling in, not something ready.
    pub implodes: bool,
}

const fn printer(id: &'static str, name: &'static str) -> Preset {
    Preset {
        id,
        name,
        minutes: 30,
        implodes: false,
    }
}

pub const PRESETS: [Preset; 12] = [
    printer("checkmate-blue-1", "Checkmate Blue Keycard Printer 1"),
    printer("checkmate-blue-2", "Checkmate Blue Keycard Printer 2"),
    printer("checkmate-blue-3", "Checkmate Blue Keycard Printer 3"),
    printer("checkmate-blue-4", "Checkmate Blue Keycard Printer 4"),
    printer("orbituary-blue-1", "Orbituary Blue Keycard Printer 1"),
    printer("orbituary-blue-2", "Orbituary Blue Keycard Printer 2"),
    printer("ruin-crypt", "Ruin Green Keycard Printer (Crypt)"),
    printer("ruin-wasteland", "Ruin Yellow Keycard Printer (Wasteland)"),
    printer("ruin-lastresort", "Ruin Keycard Printer (Last Resort)"),
    printer("supervisor-l4", "Red Keycard Printer (Pyro 3 L4)"),
    printer("supervisor-l5", "Red Keycard Printer (Pyro 3 L5)"),
    Preset {
        id: "align-mine-carinite-hole",
        name: "Carinite Mine Hole",
        minutes: 120,
        implodes: true,
    },
];

/// How the player corrected the cycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CorrectedBy {
    JustOpened,
    JustClosed,
    Offset,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Correction {
    pub by: CorrectedBy,
    pub offset_s: i64,
    pub set_at_ms: i64,
    /// [`Cycle::opened_ms`] of the values it was made against.
    pub against_ms: i64,
}

/// A countdown the player named.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Custom {
    pub id: String,
    pub name: String,
    pub minutes: u32,
}

/// Each timer's alerts, off until the player turns them on, and how early the hangar's two warnings
/// come.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlertSwitches {
    pub hangar: bool,
    pub zone: bool,
    pub vault: bool,
    pub opening_lead_min: u32,
    pub closing_lead_min: u32,
}

impl Default for AlertSwitches {
    fn default() -> Self {
        Self {
            hangar: false,
            zone: false,
            vault: false,
            opening_lead_min: 5,
            closing_lead_min: 5,
        }
    }
}

impl AlertSwitches {
    pub fn any(&self) -> bool {
        self.hangar || self.zone || self.vault
    }
}

/// What the player set.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Timers {
    pub correction: Option<Correction>,
    /// Countdowns started: the end by preset or [`Custom`] id. One that is over stays until it is
    /// cleared or started again.
    pub running: BTreeMap<String, i64>,
    pub custom: Vec<Custom>,
    /// When the vault door was seen opening.
    pub vault_opened_ms: Option<i64>,
    pub alerts: AlertSwitches,
}

/// One change the player makes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Change {
    /// The hangar doors opened just now.
    JustOpened,
    JustClosed,
    /// Seconds the hangars are further along than the built-in values say.
    Offset {
        seconds: i64,
    },
    /// Back to the built-in values.
    BuiltIn,
    /// Start a countdown, or start it again.
    Start {
        id: String,
    },
    Stop {
        id: String,
    },
    /// A countdown of the player's own, started at once.
    Add {
        name: String,
        minutes: u32,
    },
    Remove {
        id: String,
    },
    /// The vault door opened just now.
    VaultOpened,
    VaultClear,
    Alerts {
        alerts: AlertSwitches,
    },
}

impl Timers {
    /// The correction, when it was made against the values in use.
    pub fn correction_for(&self, c: &Cycle) -> Option<&Correction> {
        self.correction
            .as_ref()
            .filter(|x| x.against_ms == c.opened_ms)
    }

    pub fn offset_s(&self, c: &Cycle) -> i64 {
        self.correction_for(c).map_or(0, |x| x.offset_s)
    }

    /// Name, minutes and whether it implodes, of a preset or a countdown of the player's own.
    pub fn countdown(&self, id: &str) -> Option<(&str, u32, bool)> {
        PRESETS
            .iter()
            .find(|p| p.id == id)
            .map(|p| (p.name, p.minutes, p.implodes))
            .or_else(|| {
                let c = self.custom.iter().find(|c| c.id == id)?;
                Some((c.name.as_str(), c.minutes, false))
            })
    }

    /// Whether these are values the app itself writes; the reason otherwise.
    pub fn check(&self) -> Result<(), String> {
        if self
            .correction
            .as_ref()
            .is_some_and(|c| c.offset_s.unsigned_abs() > MAX_OFFSET_S.unsigned_abs())
        {
            return Err(format!("The offset is {MAX_OFFSET_S} seconds at most."));
        }
        if self.custom.len() > MAX_CUSTOM {
            return Err(format!("At most {MAX_CUSTOM} countdowns of your own."));
        }
        for (i, c) in self.custom.iter().enumerate() {
            check_name(&c.name)?;
            check_minutes(c.minutes)?;
            let taken = PRESETS.iter().any(|p| p.id == c.id)
                || self.custom[..i].iter().any(|x| x.id == c.id);
            if c.id.is_empty() || c.id.len() > 40 || taken {
                return Err("Each countdown needs an id of its own.".into());
            }
        }
        if let Some(id) = self.running.keys().find(|id| self.countdown(id).is_none()) {
            return Err(format!("There is no countdown {id}."));
        }
        // Moments a clock can hold, so sums with a cycle never overflow.
        let sane = |ms: i64| (0..=8_640_000_000_000_000).contains(&ms);
        if !self.running.values().copied().all(sane)
            || !self.vault_opened_ms.is_none_or(sane)
            || !self.correction.as_ref().is_none_or(|c| sane(c.set_at_ms))
        {
            return Err("A timer has a time out of range.".into());
        }
        let a = &self.alerts;
        if !(1..=OPENING_LEAD_MAX).contains(&a.opening_lead_min)
            || !(1..=CLOSING_LEAD_MAX).contains(&a.closing_lead_min)
        {
            return Err(format!(
                "Warn 1 to {OPENING_LEAD_MAX} minutes before the doors open and 1 to {CLOSING_LEAD_MAX} before they close."
            ));
        }
        Ok(())
    }

    /// These with one change made at `now`; the reason when it cannot be.
    pub fn changed(&self, c: &Cycle, change: &Change, now: i64) -> Result<Timers, String> {
        let mut t = self.clone();
        let set = |by, offset_s| {
            Some(Correction {
                by,
                offset_s,
                set_at_ms: now,
                against_ms: c.opened_ms,
            })
        };
        match change {
            Change::JustOpened => {
                t.correction = set(CorrectedBy::JustOpened, offset_for(c, true, now));
            }
            Change::JustClosed => {
                t.correction = set(CorrectedBy::JustClosed, offset_for(c, false, now));
            }
            Change::Offset { seconds } => t.correction = set(CorrectedBy::Offset, *seconds),
            Change::BuiltIn => t.correction = None,
            Change::Start { id } => {
                let (_, minutes, _) = t
                    .countdown(id)
                    .ok_or_else(|| format!("There is no countdown {id}."))?;
                t.running.insert(id.clone(), now + i64::from(minutes) * MIN);
            }
            Change::Stop { id } => {
                t.running.remove(id);
            }
            Change::Add { name, minutes } => {
                let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
                check_name(&name)?;
                check_minutes(*minutes)?;
                let id = (1..)
                    .map(|n| format!("own-{n}"))
                    .find(|id| t.countdown(id).is_none())
                    .expect("ids do not run out");
                t.running
                    .insert(id.clone(), now + i64::from(*minutes) * MIN);
                t.custom.push(Custom {
                    id,
                    name,
                    minutes: *minutes,
                });
            }
            Change::Remove { id } => {
                t.custom.retain(|x| &x.id != id);
                if t.countdown(id).is_none() {
                    t.running.remove(id);
                }
            }
            Change::VaultOpened => t.vault_opened_ms = Some(now),
            Change::VaultClear => t.vault_opened_ms = None,
            Change::Alerts { alerts } => t.alerts = alerts.clone(),
        }
        t.check()?;
        Ok(t)
    }
}

fn check_name(name: &str) -> Result<(), String> {
    if name.trim().is_empty() || name.chars().any(char::is_control) {
        Err("Give the countdown a name.".into())
    } else if name.chars().count() > NAME_MAX {
        Err(format!("A name is {NAME_MAX} characters at most."))
    } else {
        Ok(())
    }
}

fn check_minutes(m: u32) -> Result<(), String> {
    if (1..=MAX_MINUTES).contains(&m) {
        Ok(())
    } else {
        Err(format!("A countdown is 1 to {MAX_MINUTES} minutes long."))
    }
}

// ---- Alerts -----------------------------------------------------------------------------------

/// One alert the timers can give (`data/timer-alerts.json`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlertDef {
    /// The key of its sound choice, as an alert rule's id.
    pub id: String,
    /// `hangar`, `zone` or `vault`: the switch it is behind.
    pub timer: String,
    /// `info`, `warn` or `critical`.
    pub severity: String,
    pub label: String,
    /// What this computer's voice says, unless a voice pack has a recorded line.
    pub speech: String,
}

pub fn alert_defs() -> &'static [AlertDef] {
    #[derive(Deserialize)]
    struct File {
        alerts: Vec<AlertDef>,
    }
    static DEFS: OnceLock<Vec<AlertDef>> = OnceLock::new();
    DEFS.get_or_init(|| {
        serde_json::from_str::<File>(include_str!("../data/timer-alerts.json"))
            .expect("data/timer-alerts.json parses (tested)")
            .alerts
    })
}

pub fn alert_def(id: &str) -> Option<&'static AlertDef> {
    alert_defs().iter().find(|d| d.id == id)
}

/// An alert that came due.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Due {
    pub id: &'static str,
    pub at_ms: i64,
    pub text: String,
}

/// An alert's moments: every `period` from `base` on, those after `after`; once when `period` is 0.
struct Moments {
    id: &'static str,
    base: i64,
    period: i64,
    after: i64,
    text: String,
}

impl Moments {
    /// The last one at or before `t`.
    fn last(&self, t: i64) -> Option<i64> {
        let at = if self.period > 0 {
            t - (t - self.base).rem_euclid(self.period)
        } else {
            self.base
        };
        (at <= t && at > self.after).then_some(at)
    }

    /// The first one after `t`.
    fn next(&self, t: i64) -> Option<i64> {
        let t = t.max(self.after);
        if self.period > 0 {
            Some(t - (t - self.base).rem_euclid(self.period) + self.period)
        } else {
            (self.base > t).then_some(self.base)
        }
    }
}

fn moments(t: &Timers, c: &Cycle) -> Vec<Moments> {
    let mut out = Vec::new();
    if t.alerts.hangar {
        let fix = t.correction_for(c);
        let opened = c
            .opened_ms
            .saturating_sub(t.offset_s(c).saturating_mul(1000));
        // The change the player just reported is no news; the offset is whole seconds.
        let after = fix.map_or(i64::MIN / 4, |x| x.set_at_ms + 1000);
        let (open_lead, close_lead) = (t.alerts.opening_lead_min, t.alerts.closing_lead_min);
        for (id, into, text) in [
            (
                "hangar_opening_soon",
                -i64::from(open_lead) * MIN,
                format!("Executive hangars open in {open_lead} min"),
            ),
            ("hangar_open", 0, "Executive hangars are open".into()),
            (
                "hangar_closing",
                c.open_ms - i64::from(close_lead) * MIN,
                format!("Leave now: the executive hangar doors close in {close_lead} min"),
            ),
            (
                "hangar_closed",
                c.open_ms,
                "Executive hangars are closed".into(),
            ),
        ] {
            out.push(Moments {
                id,
                base: opened.saturating_add(into),
                period: c.length_ms(),
                after,
                text,
            });
        }
    }
    if t.alerts.zone {
        for (id, &ends) in &t.running {
            let Some((name, minutes, implodes)) = t.countdown(id) else {
                continue;
            };
            let once = |id, base, text| Moments {
                id,
                base,
                period: 0,
                after: i64::MIN / 4,
                text,
            };
            if i64::from(minutes) * MIN > ZONE_SOON_MS {
                let what = if implodes { "implodes" } else { "ready" };
                out.push(once(
                    "zone_timer_soon",
                    ends - ZONE_SOON_MS,
                    format!("{name}: {what} in {} min", ZONE_SOON_MS / MIN),
                ));
            }
            let what = if implodes { "imploded" } else { "ready" };
            out.push(once("zone_timer_done", ends, format!("{name}: {what}")));
        }
    }
    if let Some(opened) = t.vault_opened_ms.filter(|_| t.alerts.vault) {
        out.push(Moments {
            id: "vault_open",
            base: opened,
            period: VAULT_CYCLE_MS,
            after: opened,
            text: "The vault door is open".into(),
        });
    }
    out
}

/// The alerts that came due after `from` and up to `to`, oldest first; none more than
/// [`LATE_MAX_MS`] late.
pub fn due(t: &Timers, c: &Cycle, from: i64, to: i64) -> Vec<Due> {
    let from = from.max(to - LATE_MAX_MS);
    let mut out: Vec<Due> = moments(t, c)
        .into_iter()
        .filter_map(|m| {
            let at_ms = m.last(to).filter(|&at| at > from)?;
            Some(Due {
                id: m.id,
                at_ms,
                text: m.text,
            })
        })
        .collect();
    out.sort_by_key(|d| d.at_ms);
    out
}

/// When the next alert after `now` comes due.
pub fn next_due(t: &Timers, c: &Cycle, now: i64) -> Option<i64> {
    moments(t, c).iter().filter_map(|m| m.next(now)).min()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    const T0: i64 = BUILT_IN.opened_ms;
    const LEN: i64 = BUILT_IN.length_ms();
    const OPEN: i64 = BUILT_IN.open_ms;

    fn plugin() -> Value {
        serde_json::from_str(include_str!("../tests/fixtures/timers-plugin.json")).unwrap()
    }
    fn rows(v: &Value, k: &str) -> Vec<Vec<Value>> {
        let r: Vec<Vec<Value>> = serde_json::from_value(v[k].clone()).unwrap();
        assert!(!r.is_empty(), "{k}");
        r
    }

    fn assert_hangar(offset: i64, r: &[Value]) {
        let t = r[0].as_i64().unwrap();
        let now = T0 + t;
        let h = hangar_at(&BUILT_IN, offset, now);
        let lights: String = h
            .lights
            .iter()
            .map(|l| match l {
                Light::Green => 'G',
                Light::Red => 'R',
                Light::Off => '-',
            })
            .collect();
        let got = serde_json::json!([
            t,
            i32::from(h.open),
            lights,
            h.changes_at_ms - now,
            h.number,
            h.light_changes_at_ms.map(|x| x - now)
        ]);
        assert_eq!(got, Value::from(r.to_vec()), "{t} ms in, offset {offset}");
    }

    #[test]
    fn two_cycles_match_the_plugin() {
        let v = plugin();
        let c = &v["config"];
        let n = |k: &str| c[k].as_i64().unwrap();
        assert_eq!(
            Cycle::new(n("initialOpenTime"), n("openDuration"), n("closeDuration")),
            Some(BUILT_IN)
        );
        assert_eq!(v["max_offset"], MAX_OFFSET_S);
        let hangar = rows(&v, "hangar");
        assert_eq!(hangar.last().unwrap()[0].as_i64(), Some(2 * LEN + 1));
        for r in &hangar {
            assert_hangar(0, r);
        }
        for r in rows(&v, "shifted") {
            assert_hangar(r[0].as_i64().unwrap(), &r[1..]);
        }
        for r in rows(&v, "sync") {
            let (t, want) = (r[0].as_i64().unwrap(), r[2].as_i64().unwrap());
            assert_eq!(offset_for(&BUILT_IN, r[1] == "open", T0 + t), want, "{r:?}");
        }
        for r in rows(&v, "vault") {
            let t = r[0].as_i64().unwrap();
            let x = vault_at(T0, T0 + t);
            let got = [i64::from(x.open), x.changes_at_ms - T0 - t];
            assert_eq!(got, [r[1].as_i64().unwrap(), r[2].as_i64().unwrap()], "{t}");
        }
        let ours: Vec<Value> = PRESETS
            .iter()
            .map(|p| serde_json::json!([p.id, p.name, p.minutes, i32::from(p.implodes)]))
            .collect();
        assert_eq!(v["presets"], Value::from(ours));
    }

    #[test]
    fn a_cycle_five_percent_off_is_refused() {
        let (o, c) = (NOMINAL_OPEN_MS, NOMINAL_CLOSED_MS);
        assert!(Cycle::new(T0, o, c).is_some());
        assert!(Cycle::new(T0, o + o / 20 - 1, c - c / 20 + 1).is_some());
        assert!(Cycle::new(T0, o + o / 20, c).is_none());
        assert!(Cycle::new(T0, o, c - c / 20).is_none());
        assert!(Cycle::new(0, o, c).is_none());
    }

    /// An offset at the ends of i64 (a crafted change or a hand-edited file) is refused, never
    /// a panic or a wrapped value that passes; the clock math saturates.
    #[test]
    fn an_offset_at_the_ends_of_i64_is_refused_without_a_panic() {
        let now = T0 + 5 * LEN;
        for seconds in [i64::MIN, i64::MIN + 1, i64::MAX, -MAX_OFFSET_S - 1] {
            let change = Change::Offset { seconds };
            assert!(
                Timers::default().changed(&BUILT_IN, &change, now).is_err(),
                "{seconds}"
            );
            let t = Timers {
                correction: Some(Correction {
                    by: CorrectedBy::Offset,
                    offset_s: seconds,
                    set_at_ms: now,
                    against_ms: BUILT_IN.opened_ms,
                }),
                ..Timers::default()
            };
            assert!(t.check().is_err(), "{seconds}");
            // Even unchecked, nothing panics.
            let _ = hangar_at(&BUILT_IN, seconds, now);
            let mut on = t.clone();
            on.alerts.hangar = true;
            let _ = moments(&on, &BUILT_IN);
        }
        for seconds in [-MAX_OFFSET_S, MAX_OFFSET_S] {
            let change = Change::Offset { seconds };
            assert!(Timers::default().changed(&BUILT_IN, &change, now).is_ok());
        }
    }

    #[test]
    fn a_correction_starts_that_phase_now_and_dies_with_its_values() {
        let now = T0 + 5 * LEN + 1_234_567;
        for (change, open) in [(Change::JustOpened, true), (Change::JustClosed, false)] {
            let t = Timers::default().changed(&BUILT_IN, &change, now).unwrap();
            let h = hangar_at(&BUILT_IN, t.offset_s(&BUILT_IN), now + 1000);
            assert_eq!(h.open, open);
            let into = h.into_ms - if open { 0 } else { OPEN };
            assert!((0..=1500).contains(&into), "{into}");
            assert_eq!(t.correction_for(&BUILT_IN).unwrap().set_at_ms, now);
            let newer = Cycle::new(T0 + 77_000, OPEN, NOMINAL_CLOSED_MS).unwrap();
            assert_eq!(t.offset_s(&newer), 0);
            assert_eq!(
                t.changed(&BUILT_IN, &Change::BuiltIn, now).unwrap(),
                Timers::default()
            );
        }
        let far = Change::Offset {
            seconds: MAX_OFFSET_S + 1,
        };
        assert!(Timers::default().changed(&BUILT_IN, &far, now).is_err());
    }

    #[test]
    fn countdowns_start_stop_and_have_names() {
        let t = Timers::default();
        let go = |t: &Timers, c: Change| t.changed(&BUILT_IN, &c, 1000);
        let t = go(
            &t,
            Change::Start {
                id: "ruin-crypt".into(),
            },
        )
        .unwrap();
        assert_eq!(t.running["ruin-crypt"], 1000 + 30 * MIN);
        assert!(go(&t, Change::Start { id: "nope".into() }).is_err());
        let add = |name: &str, minutes| Change::Add {
            name: name.into(),
            minutes,
        };
        for bad in [
            add("  ", 5),
            add("x", 0),
            add("x", 601),
            add(&"x".repeat(41), 5),
        ] {
            assert!(go(&t, bad).is_err());
        }
        let t = go(&t, add(" Ship   claim ", 7)).unwrap();
        assert_eq!(t.countdown("own-1"), Some(("Ship claim", 7, false)));
        assert_eq!(t.running["own-1"], 1000 + 7 * MIN);
        let t = go(&t, Change::Remove { id: "own-1".into() }).unwrap();
        assert!(t.custom.is_empty() && !t.running.contains_key("own-1"));
        // A preset cannot be removed, only stopped.
        let t = go(
            &t,
            Change::Remove {
                id: "ruin-crypt".into(),
            },
        )
        .unwrap();
        assert!(t.running.contains_key("ruin-crypt"));
        let t = go(
            &t,
            Change::Stop {
                id: "ruin-crypt".into(),
            },
        )
        .unwrap();
        assert!(t.running.is_empty());
        let mut full = t;
        for i in 0..MAX_CUSTOM {
            full = go(&full, add(&format!("Timer {i}"), 5)).unwrap();
        }
        assert!(go(&full, add("One more", 5)).is_err());
    }

    fn on() -> Timers {
        Timers {
            alerts: AlertSwitches {
                hangar: true,
                zone: true,
                vault: true,
                ..Default::default()
            },
            ..Default::default()
        }
    }
    /// Every alert between two moments, asked for in steps as the app does.
    fn run(t: &Timers, from: i64, to: i64, step: i64) -> Vec<(&'static str, i64)> {
        let mut out = Vec::new();
        let mut at = from;
        while at < to {
            let next = next_due(t, &BUILT_IN, at)
                .unwrap_or(i64::MAX)
                .min(at + step)
                .min(to);
            assert!(next > at);
            out.extend(
                due(t, &BUILT_IN, at, next)
                    .into_iter()
                    .map(|d| (d.id, d.at_ms)),
            );
            at = next;
        }
        out
    }

    #[test]
    fn a_cycle_gives_its_four_alerts_once_and_nothing_while_off() {
        let want = |c: i64| {
            vec![
                ("hangar_closing", c + OPEN - 5 * MIN),
                ("hangar_closed", c + OPEN),
                ("hangar_opening_soon", c + LEN - 5 * MIN),
                ("hangar_open", c + LEN),
            ]
        };
        let both = [want(T0), want(T0 + LEN)].concat();
        assert_eq!(run(&on(), T0, T0 + 2 * LEN, 15_000), both);
        // Asked late or in one go, one alert is given once at most.
        assert_eq!(run(&on(), T0, T0 + 2 * LEN, 50_000), both);
        let mut off = on();
        off.alerts = AlertSwitches::default();
        off.vault_opened_ms = Some(T0);
        off.running.insert("ruin-crypt".into(), T0 + MIN);
        assert!(run(&off, T0, T0 + LEN, 15_000).is_empty());
        assert_eq!(next_due(&off, &BUILT_IN, T0), None);
    }

    #[test]
    fn an_alert_over_a_minute_late_is_not_given() {
        assert_eq!(due(&on(), &BUILT_IN, T0 - LEN, T0 + 59_000).len(), 1);
        assert!(due(&on(), &BUILT_IN, T0 - LEN, T0 + 60_000).is_empty());
    }

    #[test]
    fn what_the_player_just_reported_is_not_an_alert() {
        for (change, dt) in [(Change::JustOpened, OPEN), (Change::JustClosed, LEN - OPEN)] {
            for ms in [0, 400, 501, 999] {
                let now = T0 + 3 * LEN + 2_000_000 + ms;
                let t = on().changed(&BUILT_IN, &change, now).unwrap();
                assert!(due(&t, &BUILT_IN, now - 15_000, now + 20_000).is_empty());
                let first = next_due(&t, &BUILT_IN, now).unwrap();
                assert!((first - now - (dt - 5 * MIN)).abs() <= 1000, "{first}");
            }
        }
        let t = on().changed(&BUILT_IN, &Change::VaultOpened, T0).unwrap();
        let vault = |from, to| {
            let all = due(&t, &BUILT_IN, from, to);
            all.into_iter().filter(|d| d.id == "vault_open").count()
        };
        assert_eq!(vault(T0 - 10, T0 + 10), 0);
        assert_eq!(vault(T0 + VAULT_CYCLE_MS - 10, T0 + VAULT_CYCLE_MS), 1);
    }

    #[test]
    fn a_countdown_warns_and_ends_with_its_name() {
        let mut t = on();
        t.alerts.hangar = false;
        t.running.insert("align-mine-carinite-hole".into(), T0);
        t.running.insert("own-1".into(), T0);
        t.custom.push(Custom {
            id: "own-1".into(),
            name: "Short one".into(),
            minutes: 3,
        });
        let text = |from, to| {
            let all = due(&t, &BUILT_IN, from, to);
            all.into_iter().map(|d| (d.id, d.text)).collect::<Vec<_>>()
        };
        // Three minutes or shorter: no early alert.
        assert_eq!(
            text(T0 - ZONE_SOON_MS - 1, T0 - ZONE_SOON_MS),
            [(
                "zone_timer_soon",
                "Carinite Mine Hole: implodes in 3 min".to_string()
            )]
        );
        assert_eq!(
            text(T0 - 1, T0),
            [
                (
                    "zone_timer_done",
                    "Carinite Mine Hole: imploded".to_string()
                ),
                ("zone_timer_done", "Short one: ready".to_string())
            ]
        );
        assert_eq!(next_due(&t, &BUILT_IN, T0), None);
    }

    #[test]
    fn every_alert_that_fires_is_defined() {
        let ids: Vec<&str> = alert_defs().iter().map(|d| d.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "hangar_opening_soon",
                "hangar_open",
                "hangar_closing",
                "hangar_closed",
                "zone_timer_soon",
                "zone_timer_done",
                "vault_open"
            ]
        );
        for d in alert_defs() {
            assert!(crate::telemetry::valid_rule_id(&d.id));
            assert!(["hangar", "zone", "vault"].contains(&d.timer.as_str()));
            assert!(["info", "warn", "critical"].contains(&d.severity.as_str()));
            assert!(!d.speech.is_empty() && !d.label.is_empty());
        }
        let mut t = on();
        t.running.insert("ruin-crypt".into(), T0);
        t.vault_opened_ms = Some(T0);
        assert!(
            moments(&t, &BUILT_IN)
                .iter()
                .all(|m| alert_def(m.id).is_some())
        );
    }
}
