//! Injuries from Game.log's HUD notices (sc-telemetry `gamelog-parser-plan.md`, parser 8).
//!
//! - **Notice**: `<Minor|Moderate|Severe> Injury Detected - <Head|Torso|Left arm|Right arm|Left
//!   leg|Right leg> - Tier <1-3> Treatment Required : ` inside `Added notification "..."`
//!   ([`parse_notice`]). Seen in real logs of 4.10.191 to 4.10.201 and 5.0.202 / 5.0.205, always
//!   with that spacing, that capitalisation and the trailing ` : `; the game pairs the severity
//!   with a tier (minor 3, moderate 2, severe 1). Read tolerantly: case, spacing around the
//!   dashes and the trailing colon do not matter; a severity or part this module does not know is
//!   kept as text ([`Severity::Other`], [`Part::Other`]), never dropped.
//! - **State** ([`Injuries`]): the last notice per body part (severity, tier, first and last
//!   seen). The same notice again for a part updates it; it never adds a second row.
//! - **Cleared by**: a med bed's `<MED BED HEAL>` line, for the parts it marks `true` (only up to
//!   4.10.197; [`healed_parts`]); your own death (the `Standby, Local Emergency Services Are En
//!   Route` notice) and any respawn; back at the menu, a new Game.log or game start. Nothing in a
//!   current build says "healed" otherwise (a med pen or a bed after 4.10.197 writes no line),
//!   so a part is no longer shown [`INJURY_MAX_MS`] after its last notice, and every row carries
//!   its time: the UI shows its age, "last reported", never "current".
//!
//! Body parts and severities only: never the actor's name or id of the heal line, the bed or the
//! ship it is in.

use serde::Serialize;
use std::collections::HashMap;

/// An injury is no longer shown this long (log time) after its last notice. In the owner's logs
/// (29 files, 4.10.191 to 5.0.205) every injury that a later line resolved (a med bed heal or a
/// respawn: 90 cases) was resolved within 25 minutes of its notice (longest 1508 s, med bed
/// median 8 min); 30 minutes covers all of them with room to spare.
pub const INJURY_MAX_MS: i64 = 30 * 60_000;
/// The same notice for the same part within this long (log time) is one event: the game logs a
/// notice once, but a burst of hits can repeat it.
pub const AGAIN_MS: i64 = 60_000;
/// Longest severity or part text kept from a notice the module does not know.
pub const WORD_MAX: usize = 24;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Minor,
    /// A word this module does not know; kept as text beside it. Ranks above minor: an unknown
    /// word is not taken lightly.
    Other,
    Moderate,
    Severe,
}

impl Severity {
    pub fn key(self) -> &'static str {
        match self {
            Severity::Minor => "minor",
            Severity::Moderate => "moderate",
            Severity::Severe => "severe",
            Severity::Other => "other",
        }
    }

    fn of(word: &str) -> Severity {
        match word.to_ascii_lowercase().as_str() {
            "minor" => Severity::Minor,
            "moderate" => Severity::Moderate,
            "severe" => Severity::Severe,
            _ => Severity::Other,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    Head,
    Torso,
    LeftArm,
    RightArm,
    LeftLeg,
    RightLeg,
    /// A part this module does not know; kept as text beside it.
    Other,
}

impl Part {
    pub const KNOWN: [Part; 6] = [
        Part::Head,
        Part::Torso,
        Part::LeftArm,
        Part::RightArm,
        Part::LeftLeg,
        Part::RightLeg,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Part::Head => "head",
            Part::Torso => "torso",
            Part::LeftArm => "left_arm",
            Part::RightArm => "right_arm",
            Part::LeftLeg => "left_leg",
            Part::RightLeg => "right_leg",
            Part::Other => "other",
        }
    }

    /// Words for a line: `left arm`.
    pub fn words(self) -> &'static str {
        match self {
            Part::Head => "head",
            Part::Torso => "torso",
            Part::LeftArm => "left arm",
            Part::RightArm => "right arm",
            Part::LeftLeg => "left leg",
            Part::RightLeg => "right leg",
            Part::Other => "other",
        }
    }

    /// Short and upper case, for a compact line: `L ARM`.
    pub fn short(self) -> &'static str {
        match self {
            Part::Head => "HEAD",
            Part::Torso => "TORSO",
            Part::LeftArm => "L ARM",
            Part::RightArm => "R ARM",
            Part::LeftLeg => "L LEG",
            Part::RightLeg => "R LEG",
            Part::Other => "OTHER",
        }
    }

    /// `Left arm`, `left  ARM`, `LeftArm`, `left_arm` -> [`Part::LeftArm`].
    fn of(text: &str) -> Part {
        let k: String = text
            .chars()
            .filter(|c| c.is_ascii_alphabetic())
            .map(|c| c.to_ascii_lowercase())
            .collect();
        match k.as_str() {
            "head" => Part::Head,
            "torso" => Part::Torso,
            "leftarm" => Part::LeftArm,
            "rightarm" => Part::RightArm,
            "leftleg" => Part::LeftLeg,
            "rightleg" => Part::RightLeg,
            _ => Part::Other,
        }
    }
}

/// One injury notice, read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub severity: Severity,
    /// The severity as the notice wrote it (spacing collapsed, at most [`WORD_MAX`]).
    pub severity_text: String,
    pub part: Part,
    /// The part as the notice wrote it (spacing collapsed, at most [`WORD_MAX`]).
    pub part_text: String,
    /// The treatment tier (one digit); `None` when the notice has none.
    pub tier: Option<u8>,
}

impl Notice {
    /// `left arm`, or the notice's own words for a part this module does not know.
    pub fn part_words(&self) -> String {
        match self.part {
            Part::Other => self.part_text.to_lowercase(),
            p => p.words().into(),
        }
    }

    /// `Severe injury: torso. Tier 1 treatment`.
    pub fn line(&self) -> String {
        let sev = match self.severity {
            Severity::Other => self.severity_text.clone(),
            s => s.key().into(),
        };
        let mut sev = sev.to_lowercase();
        if let Some(c) = sev.get(..1) {
            sev = c.to_uppercase() + &sev[1..];
        }
        match self.tier {
            Some(t) => format!("{sev} injury: {}. Tier {t} treatment", self.part_words()),
            None => format!("{sev} injury: {}", self.part_words()),
        }
    }
}

fn collapse(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(WORD_MAX)
        .collect()
}

fn wordy(s: &str) -> bool {
    !s.is_empty()
        && s.chars().count() <= WORD_MAX
        && s.chars()
            .all(|c| c.is_alphanumeric() || c == ' ' || c == '_' || c == '\'')
}

/// HUD notice text -> the injury it reports, else `None`.
///
/// `Severe Injury Detected - Torso - Tier 1 Treatment Required : ` (as every real log writes
/// it). Case is ignored; any spacing around the dashes; the trailing colon is optional; the tier
/// is any one digit and may be missing; a severity or part this module does not know is kept as
/// text. The severity is one word; the part up to [`WORD_MAX`] characters.
pub fn parse_notice(text: &str) -> Option<Notice> {
    let t = text
        .trim_end_matches(|c: char| c.is_whitespace() || c == ':')
        .trim();
    let low = t.to_ascii_lowercase();
    let at = low.find("injury detected")?;
    // Same byte length in lower case (ASCII only changes): cut the original text there.
    let sev = t.get(..at)?.trim();
    if sev.split_whitespace().count() != 1 || !wordy(sev) {
        return None;
    }
    let rest = t.get(at + "injury detected".len()..)?.trim_start();
    let rest = rest.strip_prefix(['-', '–', '—'])?.trim();
    // The part runs to the last dash before `tier`; without a tier, to the end.
    let low_rest = rest.to_ascii_lowercase();
    let (part, tier) = match low_rest.rfind("tier") {
        Some(i) => {
            let head = rest.get(..i)?.trim_end();
            let head = head.strip_suffix(['-', '–', '—'])?.trim_end();
            let after = low_rest.get(i + 4..)?.trim_start();
            let d = after.chars().next().filter(char::is_ascii_digit)?;
            if after[1..].starts_with(|c: char| c.is_ascii_digit()) {
                return None;
            }
            (head, Some(d as u8 - b'0'))
        }
        None => {
            let head = low_rest
                .find(" - ")
                .map_or(rest, |i| &rest[..i])
                .trim_end_matches(['-', '–', '—'])
                .trim();
            (head, None)
        }
    };
    let part = part.trim();
    if !wordy(part) {
        return None;
    }
    Some(Notice {
        severity: Severity::of(sev),
        severity_text: collapse(sev),
        part: Part::of(part),
        part_text: collapse(part),
        tier,
    })
}

/// `<MED BED HEAL> ... head: true torso: false leftArm: ...` -> the parts it treated, in
/// [`Part::KNOWN`] order. `None` when the line is not one, or has none of the six fields.
/// Only the booleans are read: never the actor, the bed or the vehicle.
pub fn healed_parts(body: &str) -> Option<Vec<Part>> {
    if !body.contains("<MED BED HEAL>") {
        return None;
    }
    let keys = [
        ("head:", Part::Head),
        ("torso:", Part::Torso),
        ("leftArm:", Part::LeftArm),
        ("rightArm:", Part::RightArm),
        ("leftLeg:", Part::LeftLeg),
        ("rightLeg:", Part::RightLeg),
    ];
    let mut any = false;
    let mut out = Vec::new();
    for (k, p) in keys {
        let Some(i) = body.find(&format!(" {k}")) else {
            continue;
        };
        any = true;
        let v = body[i + 1 + k.len()..].trim_start();
        if v.get(..4).is_some_and(|w| w.eq_ignore_ascii_case("true")) {
            out.push(p);
        }
    }
    any.then_some(out)
}

/// One body part's injury, as the UI gets it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InjuryView {
    /// `head`, `torso`, `left_arm`, `right_arm`, `left_leg`, `right_leg` or `other`.
    pub part: String,
    /// The notice's own words for the part (`Left arm`).
    pub part_text: String,
    /// `minor`, `moderate`, `severe` or `other`.
    pub severity: String,
    /// The notice's own word for the severity.
    pub severity_text: String,
    pub tier: Option<u8>,
    /// Log time of the first notice for this part (Unix ms).
    pub first_ms: Option<i64>,
    /// Log time of the last notice for this part (Unix ms): the age the UI shows.
    pub last_ms: Option<i64>,
}

/// Counts and words only, for the `game.log.injuries*` signals.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Summary {
    pub count: u32,
    /// The worst severity shown; `None` without any.
    pub worst: Option<Severity>,
    /// `TORSO T1 · L ARM T3`, worst first, from a fixed list of words (`OTHER` for a part this
    /// module does not know); empty without any.
    pub text: String,
}

#[derive(Debug, Clone)]
struct Entry {
    notice: Notice,
    first: Option<i64>,
    last: Option<i64>,
}

/// The injuries reported since the last clear, one per body part.
#[derive(Debug, Default, Clone)]
pub struct Injuries {
    /// Keyed by the part's key, or `other:<words>` for a part this module does not know.
    parts: HashMap<String, Entry>,
}

fn slot(n: &Notice) -> String {
    match n.part {
        Part::Other => format!("other:{}", n.part_text.to_lowercase()),
        p => p.key().into(),
    }
}

impl Injuries {
    /// A notice at log time `t`. True when it is news: a part not shown, a new severity or tier,
    /// or the same one again more than [`AGAIN_MS`] after the last.
    pub fn notice(&mut self, n: Notice, t: Option<i64>) -> bool {
        let key = slot(&n);
        let live = self.parts.get(&key).filter(|e| !aged(e.last, t));
        let news = match live {
            None => true,
            Some(e) => {
                e.notice.severity != n.severity
                    || e.notice.tier != n.tier
                    || match (e.last, t) {
                        (Some(l), Some(now)) => now - l > AGAIN_MS,
                        _ => false,
                    }
            }
        };
        let first = live.map_or(t, |e| e.first.or(t));
        self.parts.insert(
            key,
            Entry {
                notice: n,
                first,
                last: t,
            },
        );
        news
    }

    /// A med bed treated these parts. True when one was shown.
    pub fn heal(&mut self, parts: &[Part]) -> bool {
        let before = self.parts.len();
        self.parts.retain(|_, e| !parts.contains(&e.notice.part));
        self.parts.len() != before
    }

    /// Death, respawn, menu, a new log. True when something was there.
    pub fn clear(&mut self) -> bool {
        let had = !self.parts.is_empty();
        self.parts.clear();
        had
    }

    /// Worst first (severity, then tier, then the newest), aged ones left out. `last_t`: the
    /// newest log time.
    fn shown(&self, last_t: Option<i64>) -> Vec<&Entry> {
        let mut v: Vec<&Entry> = self
            .parts
            .values()
            .filter(|e| !aged(e.last, last_t))
            .collect();
        v.sort_by(|a, b| {
            b.notice
                .severity
                .cmp(&a.notice.severity)
                .then_with(|| {
                    a.notice
                        .tier
                        .unwrap_or(u8::MAX)
                        .cmp(&b.notice.tier.unwrap_or(u8::MAX))
                })
                .then_with(|| b.last.cmp(&a.last))
                .then_with(|| slot(&a.notice).cmp(&slot(&b.notice)))
        });
        v
    }

    pub fn view(&self, last_t: Option<i64>) -> Vec<InjuryView> {
        self.shown(last_t)
            .into_iter()
            .map(|e| InjuryView {
                part: e.notice.part.key().into(),
                part_text: e.notice.part_text.clone(),
                severity: e.notice.severity.key().into(),
                severity_text: e.notice.severity_text.clone(),
                tier: e.notice.tier,
                first_ms: e.first,
                last_ms: e.last,
            })
            .collect()
    }

    pub fn summary(&self, last_t: Option<i64>) -> Summary {
        let shown = self.shown(last_t);
        let text = shown
            .iter()
            .map(|e| {
                // Words from a fixed list only (a part this module does not know is OTHER): the
                // signal is plain class.
                let part = e.notice.part.short();
                match e.notice.tier {
                    Some(t) => format!("{part} T{t}"),
                    None => part.to_owned(),
                }
            })
            .collect::<Vec<_>>()
            .join(" · ");
        Summary {
            count: shown.len() as u32,
            worst: shown.first().map(|e| e.notice.severity),
            text,
        }
    }
}

/// Last seen more than [`INJURY_MAX_MS`] before `now` (both log times; unknown: not aged).
fn aged(last: Option<i64>, now: Option<i64>) -> bool {
    matches!((last, now), (Some(l), Some(n)) if n - l > INJURY_MAX_MS)
}

#[cfg(test)]
mod tests;
