//! The overlays a player can add to OBS: six presets and four custom slots, each with its
//! widgets, cosmetics, privacy switches and alert filter (docs/plans/specs/obs-overlay.md,
//! "Presets", "Privacy model", "URL option grammar").
//!
//! Saved in `config.toml` `[overlay.views.<id>]` with only the keys that differ from the
//! overlay's preset ([`to_table`], [`from_table`]); a custom slot exists once it has a `from`
//! key (the preset it was copied from). Privacy switches live only here: no switch can ever
//! come from a URL ([`url`] writes cosmetic keys only).

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// The preset ids, in list order.
pub const PRESET_IDS: [&str; 9] = [
    "ship-bar",
    "ship-card",
    "shields",
    "hull-fuel",
    "speed",
    "alerts",
    "mission",
    "session",
    "full",
];
/// The custom slots ("Duplicate as custom").
pub const CUSTOM_IDS: [&str; 4] = ["custom-1", "custom-2", "custom-3", "custom-4"];

/// Every id an OBS URL can name.
pub fn all_ids() -> impl Iterator<Item = &'static str> {
    PRESET_IDS.iter().chain(CUSTOM_IDS.iter()).copied()
}

pub fn is_preset(id: &str) -> bool {
    PRESET_IDS.contains(&id)
}

pub fn is_custom(id: &str) -> bool {
    CUSTOM_IDS.contains(&id)
}

/// Where a widget sits in its box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Corner {
    Tl,
    Tr,
    Bl,
    Br,
    Top,
    Bottom,
    Left,
    Right,
    Center,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    Hud,
    Dark,
    Light,
}

/// Hide, or show something in its place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HideShow {
    Hide,
    Show,
}

/// While disconnected: hide every widget, or dim it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stale {
    Hide,
    Dim,
}

/// How the widgets are drawn: gauges, bars and a shield diagram (`graphic`, the default), or
/// label and value text with thin bars (`text`, the first look).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Style {
    Graphic,
    Text,
}

/// The frames' colour and shape: the overlay's own, or the ship maker's HUD style. With
/// `maker` saved for an overlay, its `bar` carries the maker id of the ship
/// ([`super::project::overlay_frame`]); with `default` it never does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Accent {
    Default,
    Maker,
}

/// Short motion (a LOW pulse, a shield hit flash, alerts sliding in): on, or off. The page
/// also drops it under the system's reduced-motion setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Anim {
    On,
    Off,
}

/// How an overlay looks. Every field is also a URL option ([`url`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cosmetics {
    /// Layout box in CSS px (should match the OBS source size): 120-3840.
    pub w: u16,
    /// 40-2160.
    pub h: u16,
    pub corner: Corner,
    pub theme: Theme,
    /// Plate opacity in %, 0 = no plate (outlined text).
    pub bg: u8,
    /// Text and spacing scale in %: 50-300.
    pub scale: u16,
    pub stale: Stale,
    /// On foot or away: hide the bar, or show health and oxygen.
    pub foot: HideShow,
    /// No tracked contract: hide the tracker, or say so.
    pub empty: HideShow,
    pub style: Style,
    /// From a URL, `accent=maker` takes effect only where the saved accent is `maker` (the
    /// app serves the maker id only then).
    pub accent: Accent,
    pub anim: Anim,
}

impl Cosmetics {
    /// Every value inside its range.
    pub fn valid(&self) -> bool {
        (120..=3840).contains(&self.w)
            && (40..=2160).contains(&self.h)
            && self.bg <= 100
            && (50..=300).contains(&self.scale)
    }
}

/// Which widgets an overlay draws. `shields`, `hull_fuel` and `speed` are parts of the ship
/// bar a streamer can place alone; all four read the same `bar` event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Widgets {
    pub bar: bool,
    pub shields: bool,
    pub hull_fuel: bool,
    pub speed: bool,
    pub alerts: bool,
    pub mission: bool,
    pub session: bool,
}

impl Widgets {
    /// Any widget that reads the ship's values (`bar` events go only to these).
    pub fn ship(&self) -> bool {
        self.bar || self.shields || self.hull_fuel || self.speed
    }

    pub fn names(&self) -> Vec<&'static str> {
        [
            (self.bar, "bar"),
            (self.shields, "shields"),
            (self.hull_fuel, "hull_fuel"),
            (self.speed, "speed"),
            (self.alerts, "alerts"),
            (self.mission, "mission"),
            (self.session, "session"),
        ]
        .into_iter()
        .filter_map(|(on, n)| on.then_some(n))
        .collect()
    }
}

/// The per-overlay privacy switches. Safe by default: earnings and mission rewards on (deltas
/// and contract rewards, never the balance), everything else off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Privacy {
    /// Session earned and net (deltas).
    pub earnings: bool,
    /// Reward aUEC and the blueprint reward count.
    pub mission_rewards: bool,
    /// Place name, quantum destination, place names inside mission text.
    pub location: bool,
    /// The ship's own (possibly player-chosen) name.
    pub ship_name: bool,
    pub crime_stat: bool,
    /// Your handle (session header).
    pub own_handle: bool,
    /// Titles of player-made contracts.
    pub other_names: bool,
    /// Shard name and count.
    pub shard: bool,
}

impl Default for Privacy {
    fn default() -> Self {
        Self {
            earnings: true,
            mission_rewards: true,
            location: false,
            ship_name: false,
            crime_stat: false,
            own_handle: false,
            other_names: false,
            shard: false,
        }
    }
}

/// The switch names, in table order (the canary walk turns each on alone).
pub const PRIVACY_KEYS: [&str; 8] = [
    "earnings",
    "mission_rewards",
    "location",
    "ship_name",
    "crime_stat",
    "own_handle",
    "other_names",
    "shard",
];

impl Privacy {
    /// Every switch off (the strictest state).
    pub fn none() -> Self {
        Self::from_bits(0)
    }

    /// From a bit set in [`PRIVACY_KEYS`] order (tests walk all 256).
    pub fn from_bits(b: u8) -> Self {
        let on = |i: u8| b & (1 << i) != 0;
        Self {
            earnings: on(0),
            mission_rewards: on(1),
            location: on(2),
            ship_name: on(3),
            crime_stat: on(4),
            own_handle: on(5),
            other_names: on(6),
            shard: on(7),
        }
    }

    /// The sensitive switches that are on (not earnings or rewards), for the warning line. Your
    /// handle only once something serves it ([`super::project::HANDLE_SERVED`]).
    pub fn sensitive_on(&self) -> Vec<&'static str> {
        [
            (self.location, "location"),
            (self.ship_name, "ship name"),
            (self.crime_stat, "CrimeStat"),
            (
                self.own_handle && super::project::HANDLE_SERVED,
                "your handle",
            ),
            (self.other_names, "other players' names"),
            (self.shard, "shard"),
        ]
        .into_iter()
        .filter_map(|(on, n)| on.then_some(n))
        .collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MinSeverity {
    Info,
    Warn,
    Critical,
}

/// Which alerts an overlay shows: a minimum severity and four categories.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AlertFilter {
    pub min_severity: MinSeverity,
    pub ship: bool,
    pub combat: bool,
    pub mission: bool,
    /// Off by default (dull on stream; some name places).
    pub session: bool,
}

impl Default for AlertFilter {
    fn default() -> Self {
        Self {
            min_severity: MinSeverity::Warn,
            ship: true,
            combat: true,
            mission: true,
            session: false,
        }
    }
}

/// The overlay's own alert sounds ("Play alert sounds in the overlay"): off on every preset.
/// Only an overlay that shows alerts plays (and only the alerts it shows); OBS mixes them when
/// the Browser Source has "Control audio via OBS" ticked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sound {
    pub play: bool,
}

/// One overlay as saved and served.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ViewConfig {
    pub widgets: Widgets,
    pub cosmetics: Cosmetics,
    pub privacy: Privacy,
    pub alerts: AlertFilter,
    pub sound: Sound,
}

impl ViewConfig {
    /// The page plays alert sounds: its switch is on and it shows alerts.
    pub fn plays_sound(&self) -> bool {
        self.sound.play && self.widgets.alerts
    }
}

/// A preset's name and settings (`None`: not a preset id).
pub fn preset(id: &str) -> Option<(&'static str, ViewConfig)> {
    let c = |w, h, corner| Cosmetics {
        w,
        h,
        corner,
        theme: Theme::Hud,
        bg: 0,
        scale: 100,
        stale: Stale::Hide,
        foot: HideShow::Hide,
        empty: HideShow::Hide,
        style: Style::Graphic,
        accent: Accent::Default,
        anim: Anim::On,
    };
    let only = |bar, alerts, mission, session| Widgets {
        bar,
        alerts,
        mission,
        session,
        ..Widgets::default()
    };
    let v = |widgets, cosmetics| ViewConfig {
        widgets,
        cosmetics,
        privacy: Privacy::default(),
        alerts: AlertFilter::default(),
        sound: Sound::default(),
    };
    Some(match id {
        "ship-bar" => (
            "Ship status bar",
            v(only(true, false, false, false), c(1280, 64, Corner::Bottom)),
        ),
        "ship-card" => (
            "Ship card",
            v(only(true, false, false, false), c(320, 200, Corner::Bl)),
        ),
        "shields" => (
            "Shields",
            v(
                Widgets {
                    shields: true,
                    ..Widgets::default()
                },
                c(220, 220, Corner::Bl),
            ),
        ),
        "hull-fuel" => (
            "Hull and fuel",
            v(
                Widgets {
                    hull_fuel: true,
                    ..Widgets::default()
                },
                c(360, 140, Corner::Bl),
            ),
        ),
        "speed" => (
            "Speed",
            v(
                Widgets {
                    speed: true,
                    ..Widgets::default()
                },
                c(280, 210, Corner::Br),
            ),
        ),
        "alerts" => (
            "Alert pop-ups",
            v(only(false, true, false, false), c(480, 240, Corner::Tr)),
        ),
        "mission" => (
            "Mission tracker",
            v(only(false, false, true, false), c(440, 160, Corner::Tl)),
        ),
        "session" => (
            "Session stats",
            v(only(false, false, false, true), c(360, 180, Corner::Br)),
        ),
        "full" => (
            "Everything",
            v(only(true, true, true, true), c(1920, 1080, Corner::Center)),
        ),
        _ => return None,
    })
}

/// An overlay as the app lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct View {
    pub id: String,
    pub name: String,
    /// The preset a custom slot was copied from (`None` for a preset).
    pub from: Option<String>,
    pub config: ViewConfig,
    /// Differs from its preset (a preset row's "Reset").
    pub changed: bool,
}

fn to_json(c: &ViewConfig) -> Value {
    serde_json::to_value(c).unwrap_or(Value::Null)
}

/// The keys of `c` that differ from `base`, two levels deep (`{"cosmetics": {"bg": 40}}`).
fn diff(c: &ViewConfig, base: &ViewConfig) -> Map<String, Value> {
    let (a, b) = (to_json(c), to_json(base));
    let mut out = Map::new();
    for (group, fields) in a.as_object().into_iter().flatten() {
        let mut g = Map::new();
        for (k, v) in fields.as_object().into_iter().flatten() {
            if b[group][k] != *v {
                g.insert(k.clone(), v.clone());
            }
        }
        if !g.is_empty() {
            out.insert(group.clone(), Value::Object(g));
        }
    }
    out
}

/// `base` with the groups and keys of `over` on top; `None` when a key is unknown or a value
/// does not fit.
fn merge(base: &ViewConfig, over: &Value) -> Option<ViewConfig> {
    let mut b = to_json(base);
    for (group, fields) in over.as_object()? {
        let slot = b.get_mut(group)?.as_object_mut()?;
        for (k, v) in fields.as_object()? {
            if !slot.contains_key(k) {
                return None;
            }
            slot.insert(k.clone(), v.clone());
        }
    }
    let c: ViewConfig = serde_json::from_value(b).ok()?;
    c.cosmetics.valid().then_some(c)
}

/// The saved table of one overlay: only what differs from `base`, plus `from` for a custom slot.
pub fn to_table(c: &ViewConfig, base: &ViewConfig, from: Option<&str>) -> toml::Table {
    let mut m = diff(c, base);
    if let Some(f) = from {
        m.insert("from".into(), Value::from(f));
    }
    toml::Value::try_from(Value::Object(m))
        .ok()
        .and_then(|v| v.as_table().cloned())
        .unwrap_or_default()
}

/// One saved overlay over its preset. A custom slot needs a known `from`; anything that does
/// not fit falls back to the preset (a hand-edited file never breaks the overlay).
pub fn from_table(id: &str, t: Option<&toml::Table>) -> Option<View> {
    let json = t.and_then(|t| serde_json::to_value(t).ok());
    let from = if is_custom(id) {
        let f = json.as_ref()?.get("from")?.as_str()?.to_owned();
        if !is_preset(&f) {
            return None;
        }
        Some(f)
    } else if is_preset(id) {
        None
    } else {
        return None;
    };
    let base_id = from.as_deref().unwrap_or(id);
    let (preset_name, base) = preset(base_id)?;
    let mut over = json.unwrap_or_else(|| Value::Object(Map::new()));
    if let Some(o) = over.as_object_mut() {
        o.remove("from");
    }
    let config = merge(&base, &over).unwrap_or(base);
    let name = match &from {
        Some(_) => format!("Custom {} ({preset_name})", &id["custom-".len()..]),
        None => preset_name.to_owned(),
    };
    Some(View {
        id: id.to_owned(),
        name,
        changed: config != base,
        from,
        config,
    })
}

/// Every overlay the saved views give: the six presets, then the custom slots in use.
pub fn list(saved: &toml::Table) -> Vec<View> {
    all_ids()
        .filter_map(|id| from_table(id, saved.get(id).and_then(toml::Value::as_table)))
        .collect()
}

/// One overlay by id (`None`: unknown, or a custom slot not in use).
pub fn find(saved: &toml::Table, id: &str) -> Option<View> {
    from_table(id, saved.get(id).and_then(toml::Value::as_table))
}

/// The base a view's diff is taken against.
pub fn base_of(v: &View) -> ViewConfig {
    preset(v.from.as_deref().unwrap_or(&v.id))
        .map(|(_, c)| c)
        .unwrap_or(v.config)
}

/// A changed view checked and stored: refused when the result does not fit (an unknown key,
/// a value out of range).
pub fn apply(v: &View, patch: &Value) -> Result<ViewConfig, String> {
    merge(&v.config, patch).ok_or_else(|| {
        "That overlay setting is not one the app knows, or a value is out of range.".to_owned()
    })
}

fn corner_word(c: Corner) -> &'static str {
    match c {
        Corner::Tl => "tl",
        Corner::Tr => "tr",
        Corner::Bl => "bl",
        Corner::Br => "br",
        Corner::Top => "top",
        Corner::Bottom => "bottom",
        Corner::Left => "left",
        Corner::Right => "right",
        Corner::Center => "center",
    }
}

fn word<T: Serialize>(v: T) -> String {
    serde_json::to_value(v)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// The OBS URL of an overlay: `http://127.0.0.1:<port>/o/<id>`, never `localhost` (OBS's
/// browser may try IPv6 first; the server is IPv4 only). With `with_options`, every cosmetic
/// key the overlay uses written out (grammar version 1; `foot` only with the bar, `empty` only
/// with the mission tracker, `accent` only with a ship widget); never a privacy switch, sound,
/// widget, host or token.
pub fn url(port: u16, id: &str, v: &ViewConfig, with_options: bool) -> String {
    let c = &v.cosmetics;
    let base = format!("http://127.0.0.1:{port}/o/{id}");
    if !with_options {
        return base;
    }
    let mut q = vec![
        "v=1".to_owned(),
        format!("w={}", c.w),
        format!("h={}", c.h),
        format!("corner={}", corner_word(c.corner)),
        format!("theme={}", word(c.theme)),
        format!("bg={}", c.bg),
        format!("scale={}", c.scale),
        format!("stale={}", word(c.stale)),
        format!("style={}", word(c.style)),
        format!("anim={}", word(c.anim)),
    ];
    if v.widgets.ship() {
        q.push(format!("accent={}", word(c.accent)));
    }
    if v.widgets.bar {
        q.push(format!("foot={}", word(c.foot)));
    }
    if v.widgets.mission {
        q.push(format!("empty={}", word(c.empty)));
    }
    format!("{base}?{}", q.join("&"))
}

/// The cosmetics a URL query sets over `saved` (the page's parser, mirrored for the shared
/// fixture): unknown keys ignored, a bad value keeps the saved one, an unknown grammar version
/// or a URL over 512 characters sets nothing.
pub fn parse_options(full_url: &str, saved: &Cosmetics) -> Cosmetics {
    let mut c = *saved;
    if full_url.len() > 512 {
        return c;
    }
    let Some((_, q)) = full_url.split_once('?') else {
        return c;
    };
    let pairs: Vec<(&str, &str)> = q.split('&').filter_map(|p| p.split_once('=')).collect();
    if pairs.iter().any(|(k, v)| *k == "v" && *v != "1") {
        return c;
    }
    let num = |v: &str, lo: u16, hi: u16| {
        (!v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()) && v.len() <= 5)
            .then(|| v.parse::<u16>().ok())
            .flatten()
            .filter(|n| (lo..=hi).contains(n))
    };
    fn pick<T: serde::de::DeserializeOwned>(v: &str) -> Option<T> {
        serde_json::from_value(Value::from(v)).ok()
    }
    for (k, v) in pairs {
        match k {
            "w" => c.w = num(v, 120, 3840).unwrap_or(c.w),
            "h" => c.h = num(v, 40, 2160).unwrap_or(c.h),
            "bg" => c.bg = num(v, 0, 100).map_or(c.bg, |n| n as u8),
            "scale" => c.scale = num(v, 50, 300).unwrap_or(c.scale),
            "corner" => c.corner = pick(v).unwrap_or(c.corner),
            "theme" => c.theme = pick(v).unwrap_or(c.theme),
            "stale" => c.stale = pick(v).unwrap_or(c.stale),
            "foot" => c.foot = pick(v).unwrap_or(c.foot),
            "empty" => c.empty = pick(v).unwrap_or(c.empty),
            "style" => c.style = pick(v).unwrap_or(c.style),
            "accent" => c.accent = pick(v).unwrap_or(c.accent),
            "anim" => c.anim = pick(v).unwrap_or(c.anim),
            _ => {}
        }
    }
    c
}

/// What an overlay puts on stream, in words ("Shows: speed, G, hull, ...").
pub fn shows(c: &ViewConfig) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut add = |s: &str| out.push(s.to_owned());
    if c.widgets.bar {
        add("ship class, speed, G, hull, shields, fuel, ship systems");
        if c.privacy.ship_name {
            add("ship name");
        }
        if c.privacy.location {
            add("location");
        }
        if c.privacy.crime_stat {
            add("CrimeStat");
        }
    }
    if c.widgets.shields {
        add("shields");
    }
    if c.widgets.hull_fuel {
        add("hull, fuel");
    }
    if c.widgets.speed {
        add("speed, G, quantum travel");
    }
    if c.widgets.ship() && c.cosmetics.accent == Accent::Maker {
        add("ship maker colours");
    }
    if c.widgets.alerts {
        add("alerts");
    }
    if c.plays_sound() {
        add("alert sounds");
    }
    if c.widgets.mission {
        add("tracked contract and progress");
        if c.privacy.mission_rewards {
            add("mission rewards");
        }
        if c.privacy.other_names {
            add("player contract titles");
        }
        if c.privacy.location && !c.widgets.bar {
            add("location");
        }
    }
    if c.widgets.session {
        add("play time, deaths, ships lost, missions done");
        if c.privacy.earnings {
            add("earnings");
        }
        if c.privacy.shard {
            add("shard");
        }
        if c.privacy.own_handle && super::project::HANDLE_SERVED {
            add("your handle");
        }
    }
    out
}
