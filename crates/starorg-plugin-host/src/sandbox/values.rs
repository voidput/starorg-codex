//! A plugin's own live values (`docs/plans/specs/plugin-sandbox.md` 22.11): the checks of what it
//! sets against what it declared, and the one map that holds the latest of each.
//!
//! They are **not** signals. Nothing here can reach the signal bus, so nothing that reads the bus
//! (alert rules, lights, bindings, the bridge, the MCP server, the relay) can see one: whoever
//! shows them asks this map.

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use serde_json::Value as Json;
use starorg_plugin_api::PluginId;
use starorg_plugin_api::manifest::{ValueDecl, ValueKind, valid_value_name};
use starorg_plugin_api::wasm::{MAX_VALUE_SET, ValueEntry};

use crate::host::lock;
use crate::package::{hex, sha256};
use crate::text::clean;

/// The first part of every id here. No family of the signal catalogue is called this.
pub const NAMESPACE: &str = "plugin";
/// `value_set` actions of one plugin in any second.
pub const SETS_PER_SECOND: usize = 20;
/// Highest `count`: what every JSON reader keeps exactly.
const MAX_COUNT: u64 = 1 << 53;

/// The part of a plugin's value ids that says whose they are: the last part of its id, if that
/// is 2 to 24 of `a-z 0-9 _` and not [`SELF`]. The slot table refuses a row with `values` that
/// has none, and two rows with the same.
pub fn slug(id: &PluginId) -> Option<&str> {
    let last = id.as_str().rsplit('.').next()?;
    (last.len() >= 2 && last != SELF && valid_value_name(last)).then_some(last)
}

/// How a plugin's own documents name its values: `plugin.self.<name>`. [`own_ids`] puts the real
/// slug there.
pub const SELF: &str = "self";

/// The slug of a private plugin, from the id inside its package: the same in either place, after
/// an update and after a reinstall, never another plugin's, and the id is not read from it.
pub fn private_slug(own: &PluginId) -> String {
    format!("p{}", &hex(&sha256(own.as_str().as_bytes()))[..16])
}

/// [`private_slug`] of a private package, whose own id is `own`; else [`slug`].
pub fn slug_of(own: Option<&PluginId>, id: &PluginId) -> Option<String> {
    own.map(private_slug)
        .or_else(|| slug(id).map(str::to_string))
}

/// A plugin's document with its own values under their real ids. The package reader lets no
/// other spelling in. For `ContentItem::text` alone, which the review and the designer share.
pub(crate) fn own_ids(document: &str, slug: &str) -> String {
    let from = format!("\"{NAMESPACE}.{SELF}.");
    document.replace(&from, &format!("\"{NAMESPACE}.{slug}."))
}

/// `plugin.<slug>.<name>`
pub fn value_id(slug: &str, name: &str) -> String {
    format!("{NAMESPACE}.{slug}.{name}")
}

/// A value that passed its declaration.
#[derive(Clone, Debug, PartialEq)]
pub enum PluginValue {
    Bool(bool),
    Number(f64),
    Count(u64),
    /// One of the declared keys.
    State(String),
    /// Cleaned and cut.
    Text(String),
}

/// `v` as `kind` says, or `None`: another kind, not finite, out of range, or no declared key.
pub fn check(kind: &ValueKind, v: &Json) -> Option<PluginValue> {
    match kind {
        ValueKind::Bool => v.as_bool().map(PluginValue::Bool),
        ValueKind::Number { min, max, .. } => v
            .as_f64()
            .filter(|n| n.is_finite() && (*min..=*max).contains(n))
            .map(PluginValue::Number),
        ValueKind::Count => v
            .as_u64()
            .filter(|n| *n <= MAX_COUNT)
            .map(PluginValue::Count),
        ValueKind::State { keys } => {
            let key = v.as_str()?;
            keys.iter()
                .find(|k| *k == key)
                .cloned()
                .map(PluginValue::State)
        }
        ValueKind::Text { max_chars } => v
            .as_str()
            .map(|s| PluginValue::Text(clean(s, usize::from(*max_chars)))),
    }
}

/// What a declared name reads.
#[derive(Clone, Debug, PartialEq)]
pub enum Reading {
    /// The plugin has not set it since it started.
    NotSet,
    /// What it set last does not fit the declaration.
    NotAvailable,
    /// What it set last is older than the declaration says a value counts.
    TooOld,
    Value(PluginValue),
}

/// What became of one `value_set`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Set {
    /// Names that are not declared: dropped.
    pub undeclared: usize,
    /// Values that do not fit: they read N/A.
    pub refused: usize,
    /// Beyond [`MAX_VALUE_SET`]: not looked at.
    pub over: usize,
}

#[derive(Default)]
struct Map {
    /// Grows with every change.
    revision: u64,
    /// Tells instances apart.
    instances: u64,
    /// By slug.
    live: BTreeMap<String, Live>,
    age: Age,
}

/// Time that goes on while the PC sleeps, which [`Instant`] does not everywhere, and never goes
/// back when somebody sets the clock: of the two clocks the one that went further since the last
/// look. A clock set forward makes a value too old early, never too late.
#[derive(Default)]
struct Age {
    last: Option<(Instant, SystemTime)>,
    total: Duration,
}

impl Age {
    fn at(&mut self, now: Instant, clock: SystemTime) -> Duration {
        if let Some((then, was)) = self.last {
            let awake = now.saturating_duration_since(then);
            self.total += awake.max(clock.duration_since(was).unwrap_or_default());
        }
        self.last = Some((now, clock));
        self.total
    }
}

struct Live {
    instance: u64,
    /// Every declared name.
    names: BTreeMap<String, Entry>,
}

struct Entry {
    kind: ValueKind,
    reading: Reading,
    stale_after: Option<Duration>,
    /// When it was last set, for one that can be too old: by [`Age`].
    set: Option<Duration>,
}

impl Map {
    /// Takes away what is too old at `now`.
    fn expire(&mut self, now: Instant, clock: SystemTime) {
        let now = self.age.at(now, clock);
        let entries = self.live.values_mut().flat_map(|l| l.names.values_mut());
        let mut changed = false;
        for e in entries {
            let (Some(after), Some(set)) = (e.stale_after, e.set) else {
                continue;
            };
            if now.saturating_sub(set) >= after {
                e.set = None;
                e.reading = Reading::TooOld;
                changed = true;
            }
        }
        self.revision += u64::from(changed);
    }
}

/// The latest values of every plugin that runs. A plugin that does not run has none here.
#[derive(Clone, Default)]
pub struct PluginValues(Arc<Mutex<Map>>);

impl PluginValues {
    /// An instance of the plugin `slug` starts: every value it declares is "not set". They are
    /// here until the answer is dropped.
    pub fn start(&self, slug: &str, declared: &[ValueDecl]) -> LiveValues {
        let mut map = lock(&self.0);
        map.instances += 1;
        map.revision += 1;
        let instance = map.instances;
        let names = declared
            .iter()
            .map(|d| {
                let entry = Entry {
                    kind: d.kind.clone(),
                    reading: Reading::NotSet,
                    stale_after: d.stale_after.map(|s| Duration::from_secs(s.into())),
                    set: None,
                };
                (d.name.clone(), entry)
            })
            .collect();
        map.live.insert(slug.to_string(), Live { instance, names });
        LiveValues {
            map: self.clone(),
            slug: slug.to_string(),
            instance,
            times: VecDeque::new(),
        }
    }

    /// Unchanged: no value changed. It only grows.
    pub fn revision(&self) -> u64 {
        self.latest().0
    }

    /// Every value of every plugin that runs, by its full id, and the revision they are of.
    pub fn latest(&self) -> (u64, BTreeMap<String, Reading>) {
        self.latest_at(Instant::now(), SystemTime::now())
    }

    fn latest_at(&self, now: Instant, clock: SystemTime) -> (u64, BTreeMap<String, Reading>) {
        let mut map = lock(&self.0);
        map.expire(now, clock);
        let values = map.live.iter().flat_map(|(slug, l)| {
            l.names
                .iter()
                .map(|(name, e)| (value_id(slug, name), e.reading.clone()))
        });
        (map.revision, values.collect())
    }
}

/// The values of one instance. Dropping it clears them, whatever ended the instance; an older
/// one never clears a newer one's.
pub struct LiveValues {
    map: PluginValues,
    slug: String,
    instance: u64,
    times: VecDeque<Instant>,
}

impl LiveValues {
    /// Is there room for one more action in this second?
    pub fn may_set(&mut self, now: Instant) -> bool {
        let second = Duration::from_secs(1);
        while (self.times.front()).is_some_and(|t| now.saturating_duration_since(*t) >= second) {
            self.times.pop_front();
        }
        let free = self.times.len() < SETS_PER_SECOND;
        if free {
            self.times.push_back(now);
        }
        free
    }

    /// Each value against its declaration; the latest wins. Nothing fails the plugin.
    pub fn set(&self, values: &[ValueEntry]) -> Set {
        let mut done = Set {
            over: values.len().saturating_sub(MAX_VALUE_SET),
            ..Set::default()
        };
        let mut map = lock(&self.map.0);
        let now = map.age.at(Instant::now(), SystemTime::now());
        let mut changed = false;
        if let Some(live) = map
            .live
            .get_mut(&self.slug)
            .filter(|l| l.instance == self.instance)
        {
            for entry in values.iter().take(MAX_VALUE_SET) {
                let Some(e) = live.names.get_mut(&entry.name.0) else {
                    done.undeclared += 1;
                    continue;
                };
                e.set = e.stale_after.map(|_| now);
                let next = match check(&e.kind, &entry.v.0) {
                    Some(v) => Reading::Value(v),
                    None => {
                        done.refused += 1;
                        Reading::NotAvailable
                    }
                };
                if e.reading != next {
                    e.reading = next;
                    changed = true;
                }
            }
        }
        if changed {
            map.revision += 1;
        }
        done
    }
}

impl Drop for LiveValues {
    fn drop(&mut self) {
        let mut map = lock(&self.map.0);
        if (map.live.get(&self.slug)).is_some_and(|l| l.instance == self.instance) {
            map.live.remove(&self.slug);
            map.revision += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use starorg_plugin_api::wasm::Opaque;
    use starorg_signals::Unit;

    fn decl(name: &str, kind: ValueKind) -> ValueDecl {
        ValueDecl {
            name: name.into(),
            kind,
            stale_after: None,
        }
    }

    fn declared() -> Vec<ValueDecl> {
        let number = ValueKind::Number {
            unit: Unit::Seconds,
            min: 0.0,
            max: 10.5,
        };
        let keys = vec!["IDLE".into(), "BUSY".into()];
        vec![
            decl("ready", ValueKind::Bool),
            decl("queue", number),
            decl("done", ValueKind::Count),
            decl("mode", ValueKind::State { keys }),
            decl("note", ValueKind::Text { max_chars: 5 }),
        ]
    }

    fn entry(name: &str, v: Json) -> ValueEntry {
        ValueEntry {
            name: Opaque(name.into()),
            v: Opaque(v),
        }
    }

    fn read(map: &PluginValues, id: &str) -> Option<Reading> {
        map.latest().1.get(id).cloned()
    }

    #[test]
    fn value_ids() {
        let of = |id: &str| slug(&PluginId::parse(id).unwrap()).map(str::to_string);
        assert_eq!(of("com.example.lights").as_deref(), Some("lights"));
        assert_eq!(of("com.example.2nd").as_deref(), Some("2nd"));
        for bad in [
            "com.example.my-lights",
            "com.example.l",
            "com.example.abcdefghijklmnopqrstuvwxy",
        ] {
            assert_eq!(of(bad), None, "{bad}");
        }
        assert_eq!(value_id("lights", "queue"), "plugin.lights.queue");
        // No signal has such an id, and no family may take the name (tests/catalogue.rs there).
        assert!(starorg_signals::SignalId::of("plugin.lights.queue").is_none());
    }

    #[test]
    fn value_checks() {
        use PluginValue as V;
        let map = PluginValues::default();
        let live = map.start("lights", &declared());
        let all = map.latest().1;
        assert_eq!(all.len(), 5);
        assert!(all.values().all(|r| *r == Reading::NotSet));

        for (name, v, want) in [
            ("ready", json!(true), Some(V::Bool(true))),
            ("ready", json!(1), None),
            ("ready", json!("true"), None),
            ("queue", json!(10.5), Some(V::Number(10.5))),
            ("queue", json!(3), Some(V::Number(3.0))),
            ("queue", json!(10.6), None),
            ("queue", json!(-1), None),
            ("queue", json!(null), None),
            ("queue", json!("3"), None),
            ("done", json!(7), Some(V::Count(7))),
            ("done", json!(-7), None),
            ("done", json!(1.5), None),
            ("done", json!(MAX_COUNT + 1), None),
            ("mode", json!("BUSY"), Some(V::State("BUSY".into()))),
            ("mode", json!("busy"), None),
            ("mode", json!({"key": "BUSY"}), None),
            (
                "note",
                json!(" two\u{202E}\njobs "),
                Some(V::Text("two j".into())),
            ),
            ("note", json!(["a"]), None),
        ] {
            let done = live.set(&[entry(name, v.clone())]);
            assert_eq!(done.refused, usize::from(want.is_none()), "{name} {v}");
            let want = want.map_or(Reading::NotAvailable, Reading::Value);
            assert_eq!(
                read(&map, &value_id("lights", name)),
                Some(want),
                "{name} {v}"
            );
        }
        // An undeclared name is dropped, the latest wins, and only a change counts as one.
        let before = map.revision();
        let done = live.set(&[
            entry("other", json!(1)),
            entry("Queue", json!(1)),
            entry("done", json!(8)),
            entry("done", json!(9)),
        ]);
        assert_eq!((done.undeclared, done.refused, done.over), (2, 0, 0));
        assert_eq!(
            read(&map, "plugin.lights.done"),
            Some(Reading::Value(V::Count(9)))
        );
        assert_eq!(map.latest().1.len(), 5);
        assert!(map.revision() > before);
        let still = map.revision();
        live.set(&[entry("done", json!(9))]);
        assert_eq!(map.revision(), still);
    }

    #[test]
    fn age_goes_on_asleep_and_never_back() {
        let (t, c) = (Instant::now(), SystemTime::now());
        let s = Duration::from_secs;
        let mut age = Age::default();
        assert_eq!(age.at(t, c), s(0));
        // Awake: both clocks.
        assert_eq!(age.at(t + s(10), c + s(10)), s(10));
        // Asleep for an hour: only the clock on the wall went on.
        assert_eq!(age.at(t + s(11), c + s(3611)), s(3611));
        // Set back by an hour: nothing is younger, and time goes on.
        assert_eq!(age.at(t + s(21), c + s(20)), s(3621));
        // Asleep after that too.
        assert_eq!(age.at(t + s(21), c + s(80)), s(3681));
    }

    #[test]
    fn a_value_that_is_not_set_again_is_too_old_after_its_time() {
        let map = PluginValues::default();
        let mut declared = vec![
            decl("done", ValueKind::Count),
            decl("kept", ValueKind::Count),
        ];
        declared[0].stale_after = Some(30);
        let live = map.start("lights", &declared);
        let (t, c) = (Instant::now(), SystemTime::now());
        let later = Duration::from_secs;
        let look = |s| map.latest_at(t + later(s), c + later(s));
        // Never set is "not set", however long.
        assert_eq!(look(99).1["plugin.lights.done"], Reading::NotSet);
        live.set(&[entry("done", json!(4)), entry("kept", json!(5))]);
        let (before, soon) = look(29);
        assert_eq!(
            soon["plugin.lights.done"],
            Reading::Value(PluginValue::Count(4))
        );
        let (after, late) = look(31);
        assert_eq!(late["plugin.lights.done"], Reading::TooOld);
        assert_eq!(
            late["plugin.lights.kept"],
            Reading::Value(PluginValue::Count(5))
        );
        // A window that asks "did anything change?" is told once.
        assert_eq!((after, look(60).0), (before + 1, after));
        live.set(&[entry("done", json!(4))]);
        assert_eq!(
            read(&map, "plugin.lights.done"),
            Some(Reading::Value(PluginValue::Count(4)))
        );
    }

    #[test]
    fn a_private_plugins_ids_are_its_own_and_do_not_tell_its_id() {
        let of = |id: &str| private_slug(&PluginId::parse(id).unwrap());
        let one = of("com.example.lights");
        assert_eq!(one, of("com.example.lights"));
        assert_ne!(one, of("com.example.light"));
        assert!(one.len() == 17 && valid_value_name(&one) && !one.contains("lights"));
        assert_eq!(slug(&PluginId::parse("com.example.self").unwrap()), None);

        let doc =
            r#"{"signal":"plugin.self.done","label":"my plugin.self.done","n":"plugin.selfish.x"}"#;
        assert_eq!(
            own_ids(doc, "lights"),
            r#"{"signal":"plugin.lights.done","label":"my plugin.self.done","n":"plugin.selfish.x"}"#
        );
    }

    #[test]
    fn value_rate() {
        let map = PluginValues::default();
        let mut live = map.start("lights", &declared());
        let many: Vec<ValueEntry> = (0..20).map(|n| entry("done", json!(n))).collect();
        assert_eq!(live.set(&many).over, 4);
        assert_eq!(
            read(&map, "plugin.lights.done"),
            Some(Reading::Value(PluginValue::Count(15)))
        );

        let t = Instant::now();
        let at = |ms: u64| t + Duration::from_millis(ms);
        assert!((0..SETS_PER_SECOND as u64).all(|n| live.may_set(at(n * 10))));
        assert!(!live.may_set(at(500)));
        assert!(!live.may_set(at(999)));
        // The oldest is a second old: one more, and one only.
        assert!(live.may_set(at(1000)));
        assert!(!live.may_set(at(1001)));
    }

    #[test]
    fn an_older_instance_clears_nothing_of_a_newer_one() {
        let map = PluginValues::default();
        let old = map.start("lights", &declared());
        old.set(&[entry("done", json!(1))]);
        let new = map.start("lights", &declared());
        assert_eq!(read(&map, "plugin.lights.done"), Some(Reading::NotSet));
        // What the old one still says goes nowhere.
        old.set(&[entry("done", json!(2))]);
        drop(old);
        assert_eq!(read(&map, "plugin.lights.done"), Some(Reading::NotSet));
        let other = map.start("other", &declared());
        drop(new);
        assert_eq!(read(&map, "plugin.lights.done"), None);
        assert_eq!(map.latest().1.len(), 5);
        drop(other);
        assert!(map.latest().1.is_empty());
    }
}
