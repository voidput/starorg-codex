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
//!
//! **Content packs** (docs/plans/specs/v2-content-packs.md): a choice may name one sound of an
//! installed sound pack, `pack:<pack>:<sound>` ([`SoundChoice::PackSound`]), and a voice pack
//! installed as a pack may be the callout voice or a rule's recorded voice like a bundled one.
//! The core does not know what is installed: the app hands [`InstalledPacks`] to
//! [`SoundSettings::plan_rule_in`] / [`SoundSettings::plan_event_in`]. A choice whose pack is
//! removed or switched off is kept in `config.toml` and plays the default (a rule's own choice
//! is passed over; a severity or event choice plays the severity's tone), never silent and
//! never an error. A pack sound reaches the plan as `file: "pack:<pack>:<sound>"`, so every
//! player that already handles an own file (the PC's windows load it; LAN view and the
//! overlay play the fallback tone) handles it unchanged.
//!
//! **Stream** ([`StreamSounds`], [`SoundSettings::for_stream`]): the stream overlay plays the
//! same choices unless one was set apart for it: `telemetry_stream_sound_info` / `_warn` /
//! `_critical`, `telemetry_stream_voice` and `[experimental.telemetry_stream_rule_sounds]`
//! (id = choice string, or `default`: the stream's severity sound, whatever the PC's rule says).
//! Mute, "critical only" and the volumes never reach the stream.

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
    /// One sound of an installed content pack (`sound`: its alert id in the pack).
    PackSound {
        pack: String,
        sound: String,
    },
}

/// A content pack id (also a folder name): `a-z 0-9 . -`, 3 to 64, starting and ending with a
/// letter or digit, no `..`, no Windows device name (the app's pack manifest uses this rule).
pub fn valid_pack_id(id: &str) -> bool {
    let b = id.as_bytes();
    (3..=64).contains(&id.len())
        && b.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'.' || *c == b'-')
        && b[0].is_ascii_alphanumeric()
        && b[b.len() - 1].is_ascii_alphanumeric()
        && !id.contains("..")
        && !device_name(id)
}

/// A name Windows keeps for a device (`con`, `nul.txt`, `com1`): never a folder of ours.
pub fn device_name(id: &str) -> bool {
    let stem = id.split('.').next().unwrap_or("").to_ascii_lowercase();
    matches!(stem.as_str(), "con" | "prn" | "aux" | "nul")
        || ((stem.starts_with("com") || stem.starts_with("lpt"))
            && stem.len() == 4
            && stem.as_bytes()[3].is_ascii_digit())
}

/// A pack a choice or the callout voice may name: a bundled voice pack id (`a-z 0-9 _`) or a
/// content pack id; never this computer's voice.
pub fn valid_pack_ref(p: &str) -> bool {
    p != super::voice::SYSTEM_VOICE
        && !device_name(p)
        && (super::valid_rule_id(p) || valid_pack_id(p))
}

/// The installed content packs with their sounds switched on, as resolution needs them (the app
/// fills it from `<data>/packs`; empty for the CLI and the core's own callers).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstalledPacks {
    pub packs: BTreeMap<String, InstalledPack>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstalledPack {
    pub name: String,
    /// Recorded callouts (`sounds.kind: voice`): may be the callout voice or a recorded voice.
    pub voice: bool,
    /// Sound id (an alert id) -> nothing yet (empty). Never a pack's own words: spoken words
    /// reach other surfaces ([`InstalledPacks::line_words`]).
    pub sounds: BTreeMap<String, String>,
}

impl InstalledPacks {
    pub fn has_sound(&self, pack: &str, sound: &str) -> bool {
        self.packs
            .get(pack)
            .is_some_and(|p| p.sounds.contains_key(sound))
    }

    pub fn is_voice(&self, pack: &str) -> bool {
        self.packs.get(pack).is_some_and(|p| p.voice)
    }

    /// Whether `pack` (bundled, else an installed voice pack) has a recorded line for `rule`.
    pub fn has_line(&self, pack: &str, rule: &str) -> bool {
        super::voice::has_line(pack, rule)
            || (super::voice::pack(pack).is_none()
                && self.is_voice(pack)
                && self.has_sound(pack, rule))
    }

    /// The words that go with that line: a bundled pack's own, and for an installed pack the
    /// alert's id in words. An installed pack's text (its `LINES.md`) is a stranger's, and an
    /// alert's words are also served to the telemetry bridge and paired devices, so it is never
    /// used.
    pub fn line_words(&self, pack: &str, rule: &str) -> Option<String> {
        match super::voice::pack(pack) {
            Some(p) => p.lines.get(rule).cloned(),
            None => self
                .packs
                .get(pack)
                .filter(|p| p.voice && p.sounds.contains_key(rule))
                .map(|_| rule.replace('_', " ")),
        }
    }

    /// The `file` of a plan that plays `sound` of `pack`.
    pub fn file_id(pack: &str, sound: &str) -> String {
        format!("pack:{pack}:{sound}")
    }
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
            Self::PackSound { pack, sound } => format!("pack:{pack}:{sound}"),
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
            Some(("pack", rest)) => {
                let (p, snd) = rest.split_once(':')?;
                Self::PackSound {
                    pack: p.into(),
                    sound: snd.into(),
                }
            }
            _ => return None,
        };
        c.is_valid().then_some(c)
    }

    /// A known tone id, a well-formed file id, a well-formed pack id (not this computer's
    /// voice: that is `speech`).
    pub fn is_valid(&self) -> bool {
        let pack_ok = valid_pack_ref;
        match self {
            Self::Silent | Self::Speech => true,
            Self::Tone { tone } | Self::ToneSpeech { tone } => TONE_IDS.contains(&tone.as_str()),
            Self::File { file } => valid_file_id(file),
            Self::Voice { pack } => pack_ok(pack),
            Self::ToneVoice { tone, pack } => TONE_IDS.contains(&tone.as_str()) && pack_ok(pack),
            Self::PackSound { pack, sound } => pack_ok(pack) && super::valid_rule_id(sound),
        }
    }

    /// The voice pack it names, if any (then it is a rule's own choice only).
    pub fn pack(&self) -> Option<&str> {
        match self {
            Self::Voice { pack } | Self::ToneVoice { pack, .. } => Some(pack),
            _ => None,
        }
    }

    /// The content pack sound it plays, if any (`pack`, `sound`).
    pub fn pack_sound(&self) -> Option<(&str, &str)> {
        match self {
            Self::PackSound { pack, sound } => Some((pack, sound)),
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
    /// A sound library id, or `pack:<pack>:<sound>` for a content pack's sound (played only on
    /// this computer, like a library file).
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
    /// What the stream overlay plays differently (empty: the same as this PC).
    #[serde(default)]
    pub stream: StreamSounds,
}

/// The stream overlay's own choices. Whatever is absent follows the PC's.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StreamSounds {
    pub info: Option<SoundChoice>,
    pub warn: Option<SoundChoice>,
    pub critical: Option<SoundChoice>,
    /// By rule id; `None`: the severity's sound, even where the PC's rule has its own.
    pub rules: BTreeMap<String, Option<SoundChoice>>,
    /// The callout voice ([`SoundSettings::voice`]).
    pub voice: Option<String>,
}

impl StreamSounds {
    fn severity_mut(&mut self, severity: &str) -> &mut Option<SoundChoice> {
        match severity {
            "critical" => &mut self.critical,
            "warn" => &mut self.warn,
            _ => &mut self.info,
        }
    }

    fn severity(&self, severity: &str) -> Option<&SoundChoice> {
        match severity {
            "critical" => self.critical.as_ref(),
            "warn" => self.warn.as_ref(),
            _ => self.info.as_ref(),
        }
    }

    /// Every choice set apart for the stream.
    pub fn choices(&self) -> impl Iterator<Item = &SoundChoice> {
        [&self.info, &self.warn, &self.critical]
            .into_iter()
            .flatten()
            .chain(self.rules.values().flatten())
    }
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
            stream: StreamSounds::default(),
        }
    }

    /// The settings as the stream overlay plays them: these, with what was set apart for the
    /// stream in place.
    pub fn for_stream(&self) -> Self {
        let mut out = self.clone();
        let own = std::mem::take(&mut out.stream);
        for sev in SEVERITIES {
            if let Some(c) = own.severity(sev) {
                *out.severity_mut(sev) = c.clone();
            }
        }
        for (id, c) in own.rules {
            match c {
                Some(c) => out.rules.insert(id, c),
                None => out.rules.remove(&id),
            };
        }
        if own.voice.is_some() {
            out.voice = own.voice;
        }
        out
    }

    /// The voice that speaks: the saved pick while it is bundled, else the default.
    pub fn effective_voice(&self) -> &str {
        self.effective_voice_in(&InstalledPacks::default())
    }

    /// The voice that speaks: the saved pick while it is bundled or an installed voice pack
    /// with its sounds on, else the default.
    pub fn effective_voice_in(&self, packs: &InstalledPacks) -> &str {
        match self.voice.as_deref() {
            Some(v) if super::voice::valid_voice(v) || packs.is_voice(v) => v,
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
            .chain(self.stream.choices())
            .filter_map(SoundChoice::file)
    }

    /// Whether one of this PC's alert or event choices plays library file `id` now (not the
    /// stream's): what a paired device may ask for.
    pub fn plays_file(&self, id: &str) -> bool {
        [&self.info, &self.warn, &self.critical]
            .into_iter()
            .chain(self.rules.values())
            .chain(self.events.values())
            .any(|c| c.file() == Some(id))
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
        // The stream's: a severity's tone; a rule goes back to its severity, not to the PC's own.
        let names = |c: &Option<SoundChoice>| c.as_ref().and_then(SoundChoice::file) == Some(file);
        for s in SEVERITIES {
            let c = self.stream.severity_mut(s);
            if names(c) {
                *c = Some(SoundChoice::tone(severity_tone(s)));
            }
        }
        for c in self.stream.rules.values_mut() {
            if names(c) {
                *c = None;
            }
        }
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
        self.plan_rule_in(
            &InstalledPacks::default(),
            id,
            severity,
            has_tone,
            speech,
            text,
        )
    }

    /// [`Self::plan_rule`] with the installed content packs: a pack sound plays while its pack
    /// is installed with sounds on, an installed voice pack speaks like a bundled one; a choice
    /// whose pack is gone plays the default (module doc).
    pub fn plan_rule_in(
        &self,
        packs: &InstalledPacks,
        id: &str,
        severity: &str,
        has_tone: bool,
        speech: Option<&str>,
        text: &str,
    ) -> Option<SoundPlan> {
        let own = self.rules.get(id).filter(|c| usable(c, packs, id));
        let stand_in = SoundChoice::tone(severity_tone(severity));
        let choice = match own {
            Some(c) => c,
            None if has_tone => present(self.severity(severity), packs, &stand_in),
            None => return None,
        };
        // A recorded line always has its words: the last resort when the alert has none.
        let line_words = choice.pack().and_then(|p| packs.line_words(p, id));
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
        let v = choice.pack().unwrap_or(self.effective_voice_in(packs));
        if plan.speech.is_some() && packs.has_line(v, id) {
            plan.voice = Some(VoiceLine {
                pack: v.to_string(),
                rule: id.to_string(),
            });
        }
        Some(plan)
    }

    /// The plan of a Game.log event of `kind` (silent unless chosen); speech says `text`.
    pub fn plan_event(&self, kind: &str, text: &str) -> Option<SoundPlan> {
        self.plan_event_in(&InstalledPacks::default(), kind, text)
    }

    /// [`Self::plan_event`] with the installed content packs (a pack sound that is gone plays
    /// the info tone: chosen, so never silent).
    pub fn plan_event_in(
        &self,
        packs: &InstalledPacks,
        kind: &str,
        text: &str,
    ) -> Option<SoundPlan> {
        let stand_in = SoundChoice::tone(severity_tone("info"));
        let choice = present(self.events.get(kind)?, packs, &stand_in);
        plan_of(choice, "info", |_| {
            Some(text.to_string()).filter(|s| !s.trim().is_empty())
        })
    }
}

/// Whether a rule's own choice can play now: a recorded voice with a line for the rule, a pack
/// sound of an installed pack with sounds on; anything else always.
fn usable(c: &SoundChoice, packs: &InstalledPacks, rule: &str) -> bool {
    match (c.pack(), c.pack_sound()) {
        (Some(p), _) => packs.has_line(p, rule),
        (_, Some((p, snd))) => packs.has_sound(p, snd),
        _ => true,
    }
}

/// A severity's or event's choice, or `stand_in` (the severity's tone) when it names a pack
/// sound that is gone.
fn present<'a>(
    c: &'a SoundChoice,
    packs: &InstalledPacks,
    stand_in: &'a SoundChoice,
) -> &'a SoundChoice {
    match c.pack_sound() {
        Some((p, snd)) if !packs.has_sound(p, snd) => stand_in,
        _ => c,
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
        SoundChoice::PackSound { pack, sound } => {
            (None, None, Some(InstalledPacks::file_id(pack, sound)))
        }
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
const KEY_STREAM_VOICE: &str = "telemetry_stream_voice";
const KEY_STREAM_RULES: &str = "telemetry_stream_rule_sounds";
/// A stream rule on its severity's sound.
const STREAM_DEFAULT: &str = "default";

fn severity_key(s: &str) -> String {
    format!("telemetry_sound_{s}")
}

fn stream_severity_key(s: &str) -> String {
    format!("telemetry_stream_sound_{s}")
}

fn known_voice(v: &str) -> bool {
    super::voice::valid_voice(v) || valid_pack_ref(v)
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
    // A bundled voice, or a well-formed pack id (an installed voice pack, or one that is gone:
    // kept, and [`SoundSettings::effective_voice_in`] reads it as the default).
    s.voice = t
        .get(KEY_VOICE)
        .and_then(|v| v.as_str())
        .filter(|v| super::voice::valid_voice(v) || valid_pack_ref(v))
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
    for sev in SEVERITIES {
        *s.stream.severity_mut(sev) = t
            .get(&stream_severity_key(sev))
            .and_then(|v| v.as_str())
            .and_then(SoundChoice::parse)
            .filter(|c| c.pack().is_none());
    }
    s.stream.voice = t
        .get(KEY_STREAM_VOICE)
        .and_then(|v| v.as_str())
        .filter(|v| known_voice(v))
        .map(str::to_string);
    if let Some(m) = t.get(KEY_STREAM_RULES).and_then(|v| v.as_table()) {
        s.stream.rules = m
            .iter()
            .filter(|(id, _)| super::valid_rule_id(id))
            .filter_map(|(id, v)| match v.as_str()? {
                STREAM_DEFAULT => Some((id.clone(), None)),
                c => Some((id.clone(), Some(SoundChoice::parse(c)?))),
            })
            .collect();
        super::migrate_rule_ids(&mut s.stream.rules);
    }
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
    match s
        .voice
        .as_deref()
        .filter(|v| super::voice::valid_voice(v) || valid_pack_ref(v))
    {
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
    write_stream(t, &s.stream);
}

fn write_stream(t: &mut toml::Table, s: &StreamSounds) {
    let mut put = |k: String, v: Option<String>| match v {
        Some(v) => {
            t.insert(k, toml::Value::String(v));
        }
        None => {
            t.remove(&k);
        }
    };
    for sev in SEVERITIES {
        let c = s
            .severity(sev)
            .filter(|c| c.is_valid() && c.pack().is_none());
        put(stream_severity_key(sev), c.map(SoundChoice::to_config));
    }
    put(
        KEY_STREAM_VOICE.into(),
        s.voice.clone().filter(|v| known_voice(v)),
    );
    let rules: toml::Table = s
        .rules
        .iter()
        .filter(|(id, c)| super::valid_rule_id(id) && c.as_ref().is_none_or(SoundChoice::is_valid))
        .map(|(id, c)| {
            let v = c
                .as_ref()
                .map_or_else(|| STREAM_DEFAULT.to_string(), SoundChoice::to_config);
            (id.clone(), toml::Value::String(v))
        })
        .collect();
    if rules.is_empty() {
        t.remove(KEY_STREAM_RULES);
    } else {
        t.insert(KEY_STREAM_RULES.into(), toml::Value::Table(rules));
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
            let packs: InstalledPacks =
                serde_json::from_value(c["packs"].clone()).unwrap_or_default();
            let got = if let Some(r) = c["rule"].as_array() {
                s.plan_rule_in(
                    &packs,
                    r[0].as_str().unwrap(),
                    r[1].as_str().unwrap(),
                    r[2].as_bool().unwrap(),
                    r[3].as_str(),
                    r[4].as_str().unwrap(),
                )
            } else {
                let e = c["event"].as_array().unwrap();
                s.plan_event_in(&packs, e[0].as_str().unwrap(), e[1].as_str().unwrap())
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
        // A pack that is gone (or an installed one the core does not know) is kept as picked and
        // reads as the default voice.
        let mut t = toml::Table::new();
        t.insert("telemetry_sound_voice".into(), "gone_pack".into());
        let back = read(Some(&t));
        assert_eq!(back.voice.as_deref(), Some("gone_pack"));
        assert_eq!(back.effective_voice(), DEFAULT_VOICE);
        t.insert("telemetry_sound_voice".into(), "Bad Pack!".into());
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
    fn the_stream_follows_the_pc_until_a_choice_is_set_apart() {
        let tone = |s: &SoundSettings, id: &str| {
            s.plan_rule(id, "critical", true, None, "text")
                .and_then(|p| p.tone)
        };
        let mut s = SoundSettings::default();
        s.rules
            .insert("hull_critical".into(), SoundChoice::tone("siren"));
        s.muted = true;
        assert_eq!(s.for_stream(), s, "nothing set apart: the same");
        // The rule's own on the PC, the severity's on the stream.
        s.stream.rules.insert("hull_critical".into(), None);
        s.stream.critical = Some(SoundChoice::tone("knock"));
        s.stream.rules.insert(
            "oxygen_low".into(),
            Some(SoundChoice::Voice {
                pack: "butler".into(),
            }),
        );
        s.stream
            .rules
            .insert("you_down".into(), Some(SoundChoice::Silent));
        s.stream.voice = Some("santa".into());
        let on = s.for_stream();
        assert_eq!(tone(&s, "hull_critical").as_deref(), Some("siren"));
        assert_eq!(tone(&on, "hull_critical").as_deref(), Some("knock"));
        assert_eq!(tone(&s, "missile_locked").as_deref(), Some("critical"));
        assert_eq!(tone(&on, "missile_locked").as_deref(), Some("knock"));
        assert_eq!(tone(&on, "you_down"), None);
        assert_eq!(on.voice.as_deref(), Some("santa"));
        assert_eq!(on.for_stream(), on);
        // Kept in config.toml, and gone from it once linked again.
        let mut t = toml::Table::new();
        write(&mut t, &s);
        assert_eq!(
            t["telemetry_stream_rule_sounds"]["hull_critical"].as_str(),
            Some("default")
        );
        assert_eq!(read(Some(&t)), s);
        s.stream = StreamSounds::default();
        write(&mut t, &s);
        assert!(!t.keys().any(|k| k.contains("stream")), "{t:?}");
        // What cannot be read follows the PC.
        let bad: toml::Table = toml::from_str(
            "telemetry_stream_sound_warn = \"voice:santa\"\ntelemetry_stream_voice = \"Bad One\"\n\
             [telemetry_stream_rule_sounds]\nhull_half = \"tone:nope\"\n",
        )
        .unwrap();
        assert_eq!(read(Some(&bad)).stream, StreamSounds::default());
    }

    #[test]
    fn forgetting_a_streams_file_keeps_it_apart_from_the_pc() {
        let f = "00000000000000ff".to_string();
        let mut s = SoundSettings::default();
        s.stream.warn = Some(SoundChoice::File { file: f.clone() });
        s.stream
            .rules
            .insert("g_load".into(), Some(SoundChoice::File { file: f.clone() }));
        assert_eq!(s.files().count(), 2);
        assert!(s.forget_file(&f));
        assert_eq!(s.stream.warn, Some(SoundChoice::tone("warn")));
        assert_eq!(s.stream.rules["g_load"], None);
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

    fn installed() -> InstalledPacks {
        let mut p = InstalledPacks::default();
        p.packs.insert(
            "example.night-flight".into(),
            InstalledPack {
                name: "Night flight".into(),
                voice: false,
                sounds: [("missile_locked".to_string(), String::new())].into(),
            },
        );
        p.packs.insert(
            "my.voice".into(),
            InstalledPack {
                name: "My voice".into(),
                voice: true,
                sounds: [("hull_half".to_string(), "Half hull.".to_string())].into(),
            },
        );
        p
    }

    #[test]
    fn pack_sounds_round_trip_through_config() {
        let c = SoundChoice::PackSound {
            pack: "example.night-flight".into(),
            sound: "missile_locked".into(),
        };
        assert_eq!(c.to_config(), "pack:example.night-flight:missile_locked");
        assert_eq!(SoundChoice::parse(&c.to_config()), Some(c.clone()));
        for bad in [
            "pack:..:x",
            "pack:a/b:x",
            "pack:con:x",
            "pack:ok.pack:Bad",
            "pack:ok.pack",
            "pack:system:x",
        ] {
            assert_eq!(SoundChoice::parse(bad), None, "{bad}");
        }
        assert!(SoundChoice::parse("voice:my.voice").is_some());
        let mut s = SoundSettings::default();
        s.rules.insert("missile_locked".into(), c.clone());
        s.events.insert("qt_route".into(), c.clone());
        s.warn = c.clone();
        s.voice = Some("my.voice".into());
        let mut t = toml::Table::new();
        write(&mut t, &s);
        assert_eq!(read(Some(&t)), s);
    }

    #[test]
    fn pack_sounds_play_while_installed_and_fall_back_when_gone() {
        let packs = installed();
        let none = InstalledPacks::default();
        let c = SoundChoice::PackSound {
            pack: "example.night-flight".into(),
            sound: "missile_locked".into(),
        };
        let mut s = SoundSettings::default();
        s.rules.insert("hull_half".into(), c.clone());
        let p = s
            .plan_rule_in(&packs, "hull_half", "warn", true, None, "x")
            .unwrap();
        assert_eq!(
            p.file.as_deref(),
            Some("pack:example.night-flight:missile_locked")
        );
        assert_eq!(p.fallback_tone, "warn");
        // Gone or switched off: the rule's default, never silent.
        let p = s
            .plan_rule_in(&none, "hull_half", "warn", true, None, "x")
            .unwrap();
        assert_eq!((p.tone.as_deref(), p.file), (Some("warn"), None));
        // A severity default and an event choice: the severity's tone.
        let mut s = SoundSettings {
            critical: c.clone(),
            ..SoundSettings::default()
        };
        s.events.insert("qt_route".into(), c.clone());
        let p = s
            .plan_rule_in(&none, "hull_critical", "critical", true, None, "x")
            .unwrap();
        assert_eq!(p.tone.as_deref(), Some("critical"));
        let p = s.plan_event_in(&none, "qt_route", "Route").unwrap();
        assert_eq!(p.tone.as_deref(), Some("info"));
        let p = s.plan_event_in(&packs, "qt_route", "Route").unwrap();
        assert!(p.file.unwrap().starts_with("pack:"));
    }

    #[test]
    fn an_installed_voice_pack_speaks_like_a_bundled_one() {
        let packs = installed();
        let s = SoundSettings {
            voice: Some("my.voice".into()),
            ..SoundSettings::migrated(true)
        };
        assert_eq!(s.effective_voice_in(&packs), "my.voice");
        assert_eq!(s.effective_voice(), super::super::voice::DEFAULT_VOICE);
        let p = s
            .plan_rule_in(&packs, "hull_half", "warn", true, Some("Hull half"), "x")
            .unwrap();
        assert_eq!(p.voice.as_ref().map(|v| v.pack.as_str()), Some("my.voice"));
        // No line for this rule: this computer's voice, as with a bundled pack.
        let p = s
            .plan_rule_in(&packs, "hull_critical", "critical", true, Some("Hull"), "x")
            .unwrap();
        assert!(p.voice.is_none() && p.speech.is_some());
        // A tones pack is not a voice; a rule's recorded voice of an installed pack works.
        assert!(!packs.has_line("example.night-flight", "missile_locked"));
        let mut s = SoundSettings::default();
        s.rules.insert(
            "hull_half".into(),
            SoundChoice::Voice {
                pack: "my.voice".into(),
            },
        );
        let p = s
            .plan_rule_in(&packs, "hull_half", "warn", true, None, "  ")
            .unwrap();
        // The alert's id in words, never the pack's own text.
        assert_eq!(p.speech.as_deref(), Some("hull half"));
        assert!(
            s.plan_rule_in(
                &InstalledPacks::default(),
                "hull_half",
                "warn",
                true,
                None,
                "x"
            )
            .unwrap()
            .voice
            .is_none()
        );
    }
}
