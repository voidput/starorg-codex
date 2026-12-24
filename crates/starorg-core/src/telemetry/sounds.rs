//! Alert sounds (live telemetry, experimental; docs/plans/specs/alert-sounds.md): what each
//! alert rule and each Game.log event plays, and the playback preferences of this PC.
//!
//! - **Choices** ([`SoundChoice`]): silent, a built-in tone ([`TONE_IDS`], generated in the
//!   webview, no audio file), spoken callout (this computer's voice, or a bundled voice pack's
//!   recorded line: [`super::voice`]), tone + spoken, or one of the user's own sound
//!   files (by library id). One per severity (`info`, `warn`, `critical`), and optionally one
//!   per rule and per event kind; a rule's own choice wins over its severity's. Event kinds
//!   are silent unless chosen. A rule's own choice may also name a voice pack outright
//!   ("Recorded voice": that pack's line for the rule, alone or after a tone), whatever the
//!   callout voice is; a pack that is gone or has no line for the rule reads as no own choice
//!   (the rule's default), never as an error.
//! - **Resolution** ([`SoundSettings::plan_rule`], [`SoundSettings::plan_event`]): a choice and
//!   the alert's words become a [`SoundPlan`] (tone id, words to speak, file id, the tone to
//!   play when the file cannot). It travels with the alert, so every screen that plays it (the
//!   main window, the display window, a paired device later) follows the PC's choices without
//!   reading its settings. Volume, mute and "critical only" are not part of it: they are each
//!   device's own.
//! - **Migration**: before this, one choice ("In app + sound") played each rule's own tone,
//!   and "Spoken callouts" added its speech. With no severity key saved, the severity default
//!   is that rule's tone, plus speech when the old `telemetry_speech` was on
//!   ([`SoundSettings::migrated`]), so nothing changes for existing users. A rule whose rules
//!   file names no tone stays silent until the user picks something for it.
//!
//! `config.toml` (`[experimental]`), every default stored as no key: `telemetry_sound_info`,
//! `telemetry_sound_warn`, `telemetry_sound_critical` (choice strings), `telemetry_sound_volume`,
//! `telemetry_sound_tone_volume`, `telemetry_sound_speech_volume` (0-100, default 100),
//! `telemetry_sound_muted`, `telemetry_sound_critical_only`, `telemetry_sound_display` (false),
//! `telemetry_sound_voice` (`system` or a voice pack id; none: [`super::voice::DEFAULT_VOICE`]),
//! and the tables `[experimental.telemetry_rule_sounds]` and
//! `[experimental.telemetry_event_sounds]` (id = choice string; `voice:<pack>` and
//! `tone_voice:<tone>:<pack>` only in the rules table).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The built-in tones, generated in the webview (`app/src/lib/alertTones.ts` holds their
/// patterns; a test keeps both lists equal). The first three are the tones alerts played
/// before per-alert sounds, under the same ids.
pub const TONE_IDS: [&str; 10] = [
    "info", "warn", "critical", "chime", "ping", "rise", "fall", "pulse", "knock", "siren",
];

/// Severity names as the rules file writes them.
pub const SEVERITIES: [&str; 3] = ["info", "warn", "critical"];

/// Longest library id (hex).
pub const FILE_ID_LEN: usize = 16;

/// Whether `id` looks like a sound library id (16 lower-case hex digits).
pub fn valid_file_id(id: &str) -> bool {
    id.len() == FILE_ID_LEN
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// What one alert or event plays.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SoundChoice {
    Silent,
    /// A built-in tone ([`TONE_IDS`]).
    Tone {
        tone: String,
    },
    /// The spoken callout only (this computer's own voices).
    Speech,
    /// A built-in tone, then the spoken callout.
    ToneSpeech {
        tone: String,
    },
    /// One of the user's own sound files, by library id.
    File {
        file: String,
    },
    /// A bundled voice pack's recorded line for the rule ([`super::voice`]), whatever the
    /// callout voice is. A rule's own choice only.
    Voice {
        pack: String,
    },
    /// A built-in tone, then a bundled voice pack's recorded line. A rule's own choice only.
    ToneVoice {
        tone: String,
        pack: String,
    },
}

impl SoundChoice {
    pub fn tone(id: &str) -> Self {
        Self::Tone { tone: id.into() }
    }

    /// The `config.toml` form: `silent`, `speech`, `tone:<id>`, `tone_speech:<id>`, `file:<id>`,
    /// `voice:<pack>`, `tone_voice:<tone>:<pack>`.
    pub fn to_config(&self) -> String {
        match self {
            Self::Silent => "silent".into(),
            Self::Speech => "speech".into(),
            Self::Tone { tone } => format!("tone:{tone}"),
            Self::ToneSpeech { tone } => format!("tone_speech:{tone}"),
            Self::File { file } => format!("file:{file}"),
            Self::Voice { pack } => format!("voice:{pack}"),
            Self::ToneVoice { tone, pack } => format!("tone_voice:{tone}:{pack}"),
        }
    }

    /// Parse the `config.toml` form; `None` for anything else (an unknown tone, a bad id).
    /// A pack id only has to be well formed: one that is not bundled (any more) is kept and
    /// plays the rule's default ([`SoundSettings::plan_rule`]).
    pub fn parse(s: &str) -> Option<Self> {
        let c = match s.split_once(':') {
            None if s == "silent" => Self::Silent,
            None if s == "speech" => Self::Speech,
            Some(("tone", t)) => Self::Tone { tone: t.into() },
            Some(("tone_speech", t)) => Self::ToneSpeech { tone: t.into() },
            Some(("file", f)) => Self::File { file: f.into() },
            Some(("voice", p)) => Self::Voice { pack: p.into() },
            Some(("tone_voice", rest)) => {
                let (t, p) = rest.split_once(':')?;
                Self::ToneVoice {
                    tone: t.into(),
                    pack: p.into(),
                }
            }
            _ => return None,
        };
        c.is_valid().then_some(c)
    }

    /// A known tone id, a well-formed file id, a well-formed pack id (not this computer's
    /// voice: that is `speech`).
    pub fn is_valid(&self) -> bool {
        let pack_ok = |p: &str| p != super::voice::SYSTEM_VOICE && super::valid_rule_id(p);
        match self {
            Self::Silent | Self::Speech => true,
            Self::Tone { tone } | Self::ToneSpeech { tone } => TONE_IDS.contains(&tone.as_str()),
            Self::File { file } => valid_file_id(file),
            Self::Voice { pack } => pack_ok(pack),
            Self::ToneVoice { tone, pack } => TONE_IDS.contains(&tone.as_str()) && pack_ok(pack),
        }
    }

    /// The voice pack it names, if any (then it is a rule's own choice only).
    pub fn pack(&self) -> Option<&str> {
        match self {
            Self::Voice { pack } | Self::ToneVoice { pack, .. } => Some(pack),
            _ => None,
        }
    }

    /// The library file it plays, if any.
    pub fn file(&self) -> Option<&str> {
        match self {
            Self::File { file } => Some(file),
            _ => None,
        }
    }
}

/// What to play for one alert, resolved on the PC from its choices (see the module doc).
/// Empty parts play nothing; `fallback_tone` plays instead of `file` when the file cannot be
/// read or decoded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SoundPlan {
    /// A built-in tone id.
    pub tone: Option<String>,
    /// Words to speak (after the tone, if any).
    pub speech: Option<String>,
    /// A sound library id.
    pub file: Option<String>,
    /// The severity's built-in tone.
    pub fallback_tone: String,
    /// A bundled voice pack's recorded line for this alert, played instead of speaking
    /// `speech` (which stays filled: the words play when the line cannot).
    #[serde(default)]
    pub voice: Option<VoiceLine>,
}

/// One recorded callout of a bundled voice pack ([`super::voice`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceLine {
    pub pack: String,
    /// The alert rule id (the line's file name).
    pub rule: String,
}

/// Sound choices and playback preferences (see the module doc for the keys).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SoundSettings {
    pub info: SoundChoice,
    pub warn: SoundChoice,
    pub critical: SoundChoice,
    /// A rule's own choice, by rule id.
    pub rules: BTreeMap<String, SoundChoice>,
    /// A Game.log event kind's choice (silent when absent).
    pub events: BTreeMap<String, SoundChoice>,
    /// 0-100.
    pub volume: u8,
    /// Tones and sound files, 0-100 of `volume`.
    pub tone_volume: u8,
    /// Spoken callouts, 0-100 of `volume`.
    pub speech_volume: u8,
    /// Nothing plays; toasts and the Alerts panel stay.
    pub muted: bool,
    /// Only critical alerts play.
    pub critical_only: bool,
    /// The display window plays the sounds while it is open, instead of the main window.
    pub display: bool,
    /// Who speaks the callouts: [`super::voice::SYSTEM_VOICE`] or a voice pack id; `None`:
    /// [`super::voice::DEFAULT_VOICE`] (a pick, even of the default, is kept as it is).
    #[serde(default)]
    pub voice: Option<String>,
}

impl Default for SoundSettings {
    fn default() -> Self {
        Self::migrated(false)
    }
}

/// A severity's built-in tone (the tone its alerts played before per-alert sounds).
pub fn severity_tone(severity: &str) -> &'static str {
    match severity {
        "critical" => "critical",
        "warn" => "warn",
        _ => "info",
    }
}

impl SoundSettings {
    /// The defaults for a user whose old "Spoken callouts" switch was `speech`: each severity
    /// plays its tone, and speaks too when that switch was on.
    pub fn migrated(speech: bool) -> Self {
        let d = |s: &str| {
            let tone = severity_tone(s).to_string();
            if speech {
                SoundChoice::ToneSpeech { tone }
            } else {
                SoundChoice::Tone { tone }
            }
        };
        Self {
            info: d("info"),
            warn: d("warn"),
            critical: d("critical"),
            rules: BTreeMap::new(),
            events: BTreeMap::new(),
            volume: 100,
            tone_volume: 100,
            speech_volume: 100,
            muted: false,
            critical_only: false,
            display: false,
            voice: None,
        }
    }

    /// The voice that speaks: the saved pick while it is bundled, else the default.
    pub fn effective_voice(&self) -> &str {
        match self.voice.as_deref() {
            Some(v) if super::voice::valid_voice(v) => v,
            _ => super::voice::DEFAULT_VOICE,
        }
    }

    /// The severity default (`info`, `warn`, `critical`; anything else reads as `info`).
    pub fn severity(&self, severity: &str) -> &SoundChoice {
        match severity {
            "critical" => &self.critical,
            "warn" => &self.warn,
            _ => &self.info,
        }
    }

    pub fn severity_mut(&mut self, severity: &str) -> &mut SoundChoice {
        match severity {
            "critical" => &mut self.critical,
            "warn" => &mut self.warn,
            _ => &mut self.info,
        }
    }

    /// Every library id a choice names.
    pub fn files(&self) -> impl Iterator<Item = &str> {
        [&self.info, &self.warn, &self.critical]
            .into_iter()
            .chain(self.rules.values())
            .chain(self.events.values())
            .filter_map(SoundChoice::file)
    }

    /// Every choice naming `file` becomes its fallback: a severity default its tone, a rule's
    /// or an event's own choice goes (back to the default). Returns whether anything changed.
    pub fn forget_file(&mut self, file: &str) -> bool {
        let before = self.clone();
        for s in SEVERITIES {
            if self.severity(s).file() == Some(file) {
                *self.severity_mut(s) = SoundChoice::tone(severity_tone(s));
            }
        }
        self.rules.retain(|_, c| c.file() != Some(file));
        self.events.retain(|_, c| c.file() != Some(file));
        *self != before
    }

    /// The plan of an alert of rule `id`: its own choice, else its severity's (only when the
    /// rules file gives the rule a tone, `has_tone`; a rule without one is silent by default,
    /// as before). `speech` is the rule's callout; a choice with speech and no callout speaks
    /// `text` (the toast) only when it was picked for this rule or as "Spoken" alone, so the
    /// migrated "tone + spoken" defaults speak exactly the rules they spoke before. With speech
    /// and a voice pack that has a line for the rule, `voice` names that line; without one,
    /// this computer's voice speaks the words (docs/plans/specs/alert-sounds.md "Voice packs").
    /// The pack is the rule's own "Recorded voice" choice, else the callout voice; an own
    /// choice naming a pack that is gone or has no line for the rule is passed over (the
    /// rule's default plays).
    pub fn plan_rule(
        &self,
        id: &str,
        severity: &str,
        has_tone: bool,
        speech: Option<&str>,
        text: &str,
    ) -> Option<SoundPlan> {
        let own = self
            .rules
            .get(id)
            .filter(|c| c.pack().is_none_or(|p| super::voice::has_line(p, id)));
        let choice = match own {
            Some(c) => c,
            None if has_tone => self.severity(severity),
            None => return None,
        };
        // A recorded line always has its words: the last resort when the alert has none.
        let line_words = choice
            .pack()
            .and_then(super::voice::pack)
            .and_then(|p| p.lines.get(id))
            .cloned();
        let blank = |s: &String| !s.trim().is_empty();
        // A blank callout counts as none (as in soundPlan.ts): the toast text, then the line.
        let words = |alone: bool| {
            speech
                .map(str::to_string)
                .filter(blank)
                .or_else(|| {
                    (own.is_some() || alone)
                        .then(|| text.to_string())
                        .filter(blank)
                })
                .or_else(|| line_words.clone().filter(blank))
        };
        let mut plan = plan_of(choice, severity, words)?;
        let v = choice.pack().unwrap_or(self.effective_voice());
        if plan.speech.is_some() && super::voice::has_line(v, id) {
            plan.voice = Some(VoiceLine {
                pack: v.to_string(),
                rule: id.to_string(),
            });
        }
        Some(plan)
    }

    /// The plan of a Game.log event of `kind` (silent unless chosen); speech says `text`.
    pub fn plan_event(&self, kind: &str, text: &str) -> Option<SoundPlan> {
        let choice = self.events.get(kind)?;
        plan_of(choice, "info", |_| {
            Some(text.to_string()).filter(|s| !s.trim().is_empty())
        })
    }
}

fn plan_of(
    choice: &SoundChoice,
    severity: &str,
    words: impl Fn(bool) -> Option<String>,
) -> Option<SoundPlan> {
    let fallback_tone = severity_tone(severity).to_string();
    let (tone, speech, file) = match choice {
        SoundChoice::Silent => return None,
        SoundChoice::Tone { tone } => (Some(tone.clone()), None, None),
        SoundChoice::Speech | SoundChoice::Voice { .. } => (None, words(true), None),
        SoundChoice::ToneSpeech { tone } | SoundChoice::ToneVoice { tone, .. } => {
            (Some(tone.clone()), words(false), None)
        }
        SoundChoice::File { file } => (None, None, Some(file.clone())),
    };
    if tone.is_none() && speech.is_none() && file.is_none() {
        return None;
    }
    Some(SoundPlan {
        tone,
        speech,
        file,
        fallback_tone,
        voice: None,
    })
}

const KEY_LEGACY_SPEECH: &str = "telemetry_speech";
const KEY_VOLUME: &str = "telemetry_sound_volume";
const KEY_TONE_VOLUME: &str = "telemetry_sound_tone_volume";
const KEY_SPEECH_VOLUME: &str = "telemetry_sound_speech_volume";
const KEY_MUTED: &str = "telemetry_sound_muted";
const KEY_CRITICAL_ONLY: &str = "telemetry_sound_critical_only";
const KEY_DISPLAY: &str = "telemetry_sound_display";
const KEY_VOICE: &str = "telemetry_sound_voice";
const KEY_RULES: &str = "telemetry_rule_sounds";
const KEY_EVENTS: &str = "telemetry_event_sounds";

fn severity_key(s: &str) -> String {
    format!("telemetry_sound_{s}")
}

/// Read the sound settings from the `[experimental]` table (`None`: no table). A value of the
/// wrong type, an unknown tone or a bad id reads as the default.
pub fn read(t: Option<&toml::Table>) -> SoundSettings {
    let legacy = t
        .and_then(|t| t.get(KEY_LEGACY_SPEECH))
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let mut s = SoundSettings::migrated(legacy);
    let Some(t) = t else {
        return s;
    };
    for sev in SEVERITIES {
        // A voice pack is a rule's own choice only.
        if let Some(c) = t
            .get(&severity_key(sev))
            .and_then(|v| v.as_str())
            .and_then(SoundChoice::parse)
            .filter(|c| c.pack().is_none())
        {
            *s.severity_mut(sev) = c;
        }
    }
    let pct = |k: &str| {
        t.get(k)
            .and_then(|v| v.as_integer())
            .filter(|n| (0..=100).contains(n))
            .map(|n| n as u8)
            .unwrap_or(100)
    };
    s.volume = pct(KEY_VOLUME);
    s.tone_volume = pct(KEY_TONE_VOLUME);
    s.speech_volume = pct(KEY_SPEECH_VOLUME);
    let flag = |k: &str| t.get(k).and_then(|v| v.as_bool()).unwrap_or(false);
    s.muted = flag(KEY_MUTED);
    s.critical_only = flag(KEY_CRITICAL_ONLY);
    s.display = flag(KEY_DISPLAY);
    // A pack that is no longer bundled reads as no pick (the default).
    s.voice = t
        .get(KEY_VOICE)
        .and_then(|v| v.as_str())
        .filter(|v| super::voice::valid_voice(v))
        .map(str::to_string);
    let map = |k: &str, packs: bool| -> BTreeMap<String, SoundChoice> {
        t.get(k)
            .and_then(|v| v.as_table())
            .map(|m| {
                m.iter()
                    .filter(|(id, _)| super::valid_rule_id(id))
                    .filter_map(|(id, v)| Some((id.clone(), SoundChoice::parse(v.as_str()?)?)))
                    .filter(|(_, c)| packs || c.pack().is_none())
                    .collect()
            })
            .unwrap_or_default()
    };
    s.rules = map(KEY_RULES, true);
    super::migrate_rule_ids(&mut s.rules);
    s.events = map(KEY_EVENTS, false);
    s
}

/// Write `s` into the `[experimental]` table: only what differs from the fresh defaults
/// ([`SoundSettings::migrated`]`(false)`); the old `telemetry_speech` key goes, as the severity
/// keys now say what it said.
pub fn write(t: &mut toml::Table, s: &SoundSettings) {
    let fresh = SoundSettings::migrated(false);
    t.remove(KEY_LEGACY_SPEECH);
    for sev in SEVERITIES {
        let k = severity_key(sev);
        let c = s.severity(sev);
        if c == fresh.severity(sev) || !c.is_valid() || c.pack().is_some() {
            t.remove(&k);
        } else {
            t.insert(k, toml::Value::String(s.severity(sev).to_config()));
        }
    }
    for (k, v) in [
        (KEY_VOLUME, s.volume),
        (KEY_TONE_VOLUME, s.tone_volume),
        (KEY_SPEECH_VOLUME, s.speech_volume),
    ] {
        let v = v.min(100);
        if v == 100 {
            t.remove(k);
        } else {
            t.insert(k.into(), toml::Value::Integer(i64::from(v)));
        }
    }
    for (k, v) in [
        (KEY_MUTED, s.muted),
        (KEY_CRITICAL_ONLY, s.critical_only),
        (KEY_DISPLAY, s.display),
    ] {
        if v {
            t.insert(k.into(), toml::Value::Boolean(true));
        } else {
            t.remove(k);
        }
    }
    match s.voice.as_deref().filter(|v| super::voice::valid_voice(v)) {
        Some(v) => {
            t.insert(KEY_VOICE.into(), toml::Value::String(v.into()));
        }
        None => {
            t.remove(KEY_VOICE);
        }
    }
    for (k, m, packs) in [(KEY_RULES, &s.rules, true), (KEY_EVENTS, &s.events, false)] {
        let table: toml::Table = m
            .iter()
            .filter(|(id, c)| super::valid_rule_id(id) && c.is_valid())
            .filter(|(_, c)| packs || c.pack().is_none())
            .map(|(id, c)| (id.clone(), toml::Value::String(c.to_config())))
            .collect();
        if table.is_empty() {
            t.remove(k);
        } else {
            t.insert(k.into(), toml::Value::Table(table));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_round_trip_and_refuse_unknowns() {
        for c in [
            SoundChoice::Silent,
            SoundChoice::Speech,
            SoundChoice::tone("siren"),
            SoundChoice::ToneSpeech {
                tone: "chime".into(),
            },
            SoundChoice::File {
                file: "0123456789abcdef".into(),
            },
            SoundChoice::Voice {
                pack: "santa".into(),
            },
            SoundChoice::ToneVoice {
                tone: "siren".into(),
                pack: "butler".into(),
            },
            // Not bundled: kept as it is (it plays the rule's default).
            SoundChoice::Voice {
                pack: "gone_pack".into(),
            },
        ] {
            assert_eq!(SoundChoice::parse(&c.to_config()), Some(c));
        }
        assert_eq!(
            SoundChoice::parse("tone_voice:chime:sedona"),
            Some(SoundChoice::ToneVoice {
                tone: "chime".into(),
                pack: "sedona".into()
            })
        );
        for bad in [
            "",
            "tone",
            "tone:",
            "tone:kazoo",
            "file:../x",
            "file:0123",
            "loud",
            "speech:x",
            "voice",
            "voice:",
            "voice:system",
            "voice:Santa",
            "voice:../santa",
            "tone_voice:siren",
            "tone_voice:siren:",
            "tone_voice::santa",
            "tone_voice:kazoo:santa",
            "tone_voice:siren:santa:x",
        ] {
            assert_eq!(SoundChoice::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_rule_choice_wins_over_its_severity_and_untoned_rules_stay_silent() {
        let mut s = SoundSettings::default();
        let p = s.plan_rule("hull_half", "warn", true, Some("Hull half"), "Hull 50%");
        assert_eq!(p.unwrap().tone.as_deref(), Some("warn"));
        assert_eq!(
            s.plan_rule("session_join", "info", false, None, "Joined"),
            None
        );
        s.rules.insert("session_join".into(), SoundChoice::Speech);
        let p = s
            .plan_rule("session_join", "info", false, None, "Joined")
            .unwrap();
        assert_eq!((p.tone, p.speech.as_deref()), (None, Some("Joined")));
        s.rules.insert("hull_half".into(), SoundChoice::Silent);
        assert_eq!(s.plan_rule("hull_half", "warn", true, Some("x"), "y"), None);
        s.critical = SoundChoice::File {
            file: "00000000000000aa".into(),
        };
        let p = s
            .plan_rule("hull_critical", "critical", true, None, "Hull")
            .unwrap();
        assert_eq!(p.file.as_deref(), Some("00000000000000aa"));
        assert_eq!(p.fallback_tone, "critical");
    }

    #[test]
    fn events_are_silent_unless_chosen() {
        let mut s = SoundSettings::default();
        assert_eq!(s.plan_event("qt_route", "Route set"), None);
        s.events.insert(
            "qt_route".into(),
            SoundChoice::ToneSpeech {
                tone: "rise".into(),
            },
        );
        let p = s.plan_event("qt_route", "Route set").unwrap();
        assert_eq!(p.tone.as_deref(), Some("rise"));
        assert_eq!(p.speech.as_deref(), Some("Route set"));
    }

    /// The same cases as app/tests/soundplan.test.ts: both sides resolve alike.
    #[test]
    fn shared_cases_match_the_webview() {
        let doc: serde_json::Value =
            serde_json::from_str(include_str!("../../../../fixtures/alert-sound-plans.json"))
                .unwrap();
        let cases = doc["cases"].as_array().unwrap();
        assert!(cases.len() >= 10);
        for c in cases {
            let name = c["name"].as_str().unwrap();
            let snd = &c["sounds"];
            let mut s = SoundSettings::migrated(snd["speech"].as_bool().unwrap_or(false));
            s.voice = snd["voice"].as_str().map(str::to_string);
            for sev in SEVERITIES {
                if let Some(v) = snd[sev].as_str() {
                    *s.severity_mut(sev) = SoundChoice::parse(v).unwrap();
                }
            }
            for (key, map) in [("rules", &mut s.rules), ("events", &mut s.events)] {
                for (k, v) in snd[key].as_object().into_iter().flatten() {
                    map.insert(k.clone(), SoundChoice::parse(v.as_str().unwrap()).unwrap());
                }
            }
            let got = if let Some(r) = c["rule"].as_array() {
                s.plan_rule(
                    r[0].as_str().unwrap(),
                    r[1].as_str().unwrap(),
                    r[2].as_bool().unwrap(),
                    r[3].as_str(),
                    r[4].as_str().unwrap(),
                )
            } else {
                let e = c["event"].as_array().unwrap();
                s.plan_event(e[0].as_str().unwrap(), e[1].as_str().unwrap())
            };
            let want: Option<SoundPlan> = serde_json::from_value(c["plan"].clone()).unwrap();
            assert_eq!(got, want, "{name}");
        }
    }

    /// No key: the default voice (it follows the constant); a pick, even of the default or
    /// of this computer's voice, is saved as it is; a pack no longer bundled reads as no pick.
    #[test]
    fn the_callout_voice_defaults_and_keeps_a_pick() {
        use super::super::voice::{DEFAULT_VOICE, SYSTEM_VOICE};
        let fresh = read(Some(&toml::Table::new()));
        assert_eq!(fresh.voice, None);
        assert_eq!(fresh.effective_voice(), DEFAULT_VOICE);
        for pick in [SYSTEM_VOICE, DEFAULT_VOICE, "butler"] {
            let mut t = toml::Table::new();
            let s = SoundSettings {
                voice: Some(pick.into()),
                ..SoundSettings::default()
            };
            write(&mut t, &s);
            assert_eq!(t["telemetry_sound_voice"].as_str(), Some(pick));
            let back = read(Some(&t));
            assert_eq!(back, s);
            assert_eq!(back.effective_voice(), pick);
        }
        let mut t = toml::Table::new();
        t.insert("telemetry_sound_voice".into(), "gone_pack".into());
        assert_eq!(read(Some(&t)).voice, None);
        write(&mut t, &SoundSettings::default());
        assert!(!t.contains_key("telemetry_sound_voice"));
        // An old JSON settings object without the field still reads.
        let mut v = serde_json::to_value(SoundSettings::default()).unwrap();
        v.as_object_mut().unwrap().remove("voice");
        assert_eq!(
            serde_json::from_value::<SoundSettings>(v).unwrap(),
            SoundSettings::default()
        );
    }

    #[test]
    fn this_computers_voice_never_names_a_line() {
        let s = SoundSettings {
            voice: Some(super::super::voice::SYSTEM_VOICE.into()),
            ..SoundSettings::migrated(true)
        };
        let p = s
            .plan_rule(
                "missile_incoming",
                "critical",
                true,
                Some("Missile inbound"),
                "x",
            )
            .unwrap();
        assert_eq!(
            (p.speech.as_deref(), p.voice),
            (Some("Missile inbound"), None)
        );
        // An event sound has no line, whatever the voice.
        let mut s = SoundSettings::migrated(true);
        s.events.insert("spawned".into(), SoundChoice::Speech);
        assert_eq!(s.plan_event("spawned", "Spawned").unwrap().voice, None);
    }

    /// A rule's own "Recorded voice" plays that pack's line whatever the callout voice is; a
    /// pack that is gone or has no line for the rule plays the rule's default, never an error.
    #[test]
    fn a_rules_own_voice_pack_wins_and_degrades_to_the_default() {
        let mut s = SoundSettings {
            voice: Some("butler".into()),
            ..SoundSettings::migrated(true)
        };
        let santa = |pack: &str| SoundChoice::Voice { pack: pack.into() };
        s.rules.insert("missile_incoming".into(), santa("santa"));
        let p = s
            .plan_rule(
                "missile_incoming",
                "critical",
                true,
                Some("Missile inbound"),
                "x",
            )
            .unwrap();
        assert_eq!(p.tone, None);
        assert_eq!(p.speech.as_deref(), Some("Missile inbound"));
        assert_eq!(
            p.voice,
            Some(VoiceLine {
                pack: "santa".into(),
                rule: "missile_incoming".into()
            })
        );
        // Tone, then the pack.
        s.rules.insert(
            "missile_incoming".into(),
            SoundChoice::ToneVoice {
                tone: "siren".into(),
                pack: "santa".into(),
            },
        );
        let p = s
            .plan_rule(
                "missile_incoming",
                "critical",
                true,
                Some("Missile inbound"),
                "x",
            )
            .unwrap();
        assert_eq!(p.tone.as_deref(), Some("siren"));
        assert_eq!(p.voice.unwrap().pack, "santa");
        // The callout voice is this computer's: the own pack still speaks.
        s.voice = Some(super::super::voice::SYSTEM_VOICE.into());
        let p = s
            .plan_rule(
                "missile_incoming",
                "critical",
                true,
                Some("Missile inbound"),
                "x",
            )
            .unwrap();
        assert_eq!(p.voice.unwrap().pack, "santa");
        // No line for the rule, or a pack no longer bundled: the default (tone + spoken).
        let default = s.plan_rule("session_dropped", "warn", true, None, "Dropped");
        for pack in ["santa", "gone_pack"] {
            s.rules.insert("session_dropped".into(), santa(pack));
            assert_eq!(
                s.plan_rule("session_dropped", "warn", true, None, "Dropped"),
                default,
                "{pack}"
            );
        }
        // An untoned rule's default is silence.
        s.rules.insert("session_join".into(), santa("santa"));
        assert_eq!(
            s.plan_rule("session_join", "info", false, None, "Joined"),
            None
        );
        // No callout and no toast text: the line's own words are the fallback.
        s.rules.insert("hull_half".into(), santa("santa"));
        let p = s.plan_rule("hull_half", "warn", true, None, " ").unwrap();
        assert_eq!(
            p.speech.as_deref(),
            super::super::voice::pack("santa")
                .unwrap()
                .lines
                .get("hull_half")
                .map(String::as_str)
        );
        assert!(p.voice.is_some());
    }

    /// Saved per rule, a pack choice round-trips (an unknown pack too, so it comes back when
    /// the pack does); on a severity or an event it reads as the default and is never written.
    #[test]
    fn voice_pack_choices_are_per_rule_in_config() {
        let mut t = toml::Table::new();
        let mut s = SoundSettings::default();
        s.rules.insert(
            "hull_half".into(),
            SoundChoice::ToneVoice {
                tone: "chime".into(),
                pack: "sedona".into(),
            },
        );
        s.rules.insert(
            "g_load".into(),
            SoundChoice::Voice {
                pack: "gone_pack".into(),
            },
        );
        write(&mut t, &s);
        let rules = t["telemetry_rule_sounds"].as_table().unwrap();
        assert_eq!(rules["hull_half"].as_str(), Some("tone_voice:chime:sedona"));
        assert_eq!(rules["g_load"].as_str(), Some("voice:gone_pack"));
        assert_eq!(read(Some(&t)), s);
        let mut t: toml::Table = toml::from_str(
            "telemetry_sound_warn = \"voice:santa\"\n\
             [telemetry_event_sounds]\nqt_route = \"tone_voice:rise:santa\"\nspawned = \"speech\"\n\
             [telemetry_rule_sounds]\nhull_half = \"voice:santa\"\ng_load = \"voice:Bad\"\n",
        )
        .unwrap();
        let r = read(Some(&t));
        assert_eq!(r.warn, SoundChoice::tone("warn"));
        assert_eq!(
            r.events.into_iter().collect::<Vec<_>>(),
            vec![("spawned".to_string(), SoundChoice::Speech)]
        );
        assert_eq!(
            r.rules.into_iter().collect::<Vec<_>>(),
            vec![(
                "hull_half".to_string(),
                SoundChoice::Voice {
                    pack: "santa".into()
                }
            )]
        );
        // Never written where it does not belong.
        let mut bad = SoundSettings {
            warn: SoundChoice::Voice {
                pack: "santa".into(),
            },
            ..SoundSettings::default()
        };
        bad.events.insert(
            "qt_route".into(),
            SoundChoice::Voice {
                pack: "santa".into(),
            },
        );
        write(&mut t, &bad);
        assert!(!t.contains_key("telemetry_sound_warn"));
        assert!(!t.contains_key("telemetry_event_sounds"));
    }

    #[test]
    fn forgetting_a_file_falls_back() {
        let f = "00000000000000ff".to_string();
        let mut s = SoundSettings {
            warn: SoundChoice::File { file: f.clone() },
            ..SoundSettings::default()
        };
        s.rules
            .insert("g_load".into(), SoundChoice::File { file: f.clone() });
        s.events
            .insert("spawned".into(), SoundChoice::File { file: f.clone() });
        assert_eq!(s.files().count(), 3);
        assert!(s.forget_file(&f));
        assert_eq!(s, SoundSettings::default());
        assert!(!s.forget_file(&f));
    }
}
