//! Enhancement generators (spec 5, 6): `GameData` + stock strings + profile -> edits.
//!
//! Generators are pure. Each produces, per record, a payload (a stat block, a name tag or
//! mission text); [`Engine`] decides which record owns each loc key (the namesake rule of
//! spec 5.1), checks the result against the per-value rules of spec 7.3, and counts every
//! outcome in the coverage report (spec 13).
//!
//! Edits stay in parts (`prefix` + stock + `suffix`) until render time, so validation knows
//! exactly which text we added and nothing ever has to be stripped from a previous run.

pub mod check;
pub mod descs;
pub mod facts;
pub mod format;
pub mod items;
pub mod missions;
pub mod names;
pub mod obtain;
pub mod owned;
pub mod profile;
pub mod quest;
pub mod ships;
mod spawns;
pub mod tags;

use crate::ini::{Edits, IniError, StockIni, fold_key, strip_flag_suffix};
use crate::model::namesake::{Ownership, named_after, resolve};
use crate::model::{GameData, WeaponClass, is_placeholder_name, loc_key};
use crate::source::Warning;
use owned::OwnedBlueprints;
use profile::Profile;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

/// Which generator an edit comes from; also the coverage categories.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Category {
    Ships,
    Components,
    ShipWeapons,
    FpsWeapons,
    Missiles,
    ComponentTags,
    ShipWeaponTags,
    MissileTags,
    MissionTitles,
    MissionDescriptions,
    Branding,
    /// Sort prefixes and renames on ship name keys (addendum §6.5). Opt-in, no preset.
    ShipNames,
    /// The colour test line (`Profile::colour_test`). Opt-in, no preset.
    ColourTest,
    /// "Used in" lines on quest items (`Profile::quest_hints`, addendum §13).
    QuestHints,
    /// "WHERE TO GET" blocks on item and commodity descriptions (`Profile::obtain`, spec
    /// obtain-hints). With [`Self::ItemFacts`] the only one that extends an edit another
    /// category owns.
    ObtainHints,
    /// `Fits:`, `Illegal in:`, `Restores:`, `Storage:` lines on item and commodity
    /// descriptions (spec item-text-data).
    ItemFacts,
    /// Names for entity name keys stock lacks, and sibling descriptions for description keys
    /// stock lacks (`Profile::missing_names`, spec missing-names). The only category that
    /// adds keys instead of editing stock lines.
    MissingNames,
}

impl Category {
    pub const ALL: [Category; 17] = [
        Self::Ships,
        Self::Components,
        Self::ShipWeapons,
        Self::FpsWeapons,
        Self::Missiles,
        Self::ComponentTags,
        Self::ShipWeaponTags,
        Self::MissileTags,
        Self::MissionTitles,
        Self::MissionDescriptions,
        Self::Branding,
        Self::ShipNames,
        Self::ColourTest,
        Self::QuestHints,
        Self::ObtainHints,
        Self::ItemFacts,
        Self::MissingNames,
    ];

    pub fn name(&self) -> &'static str {
        match self {
            Self::Ships => "ships",
            Self::Components => "components",
            Self::ShipWeapons => "ship-weapons",
            Self::FpsWeapons => "fps-weapons",
            Self::Missiles => "missiles",
            Self::ComponentTags => "component-tags",
            Self::ShipWeaponTags => "ship-weapon-tags",
            Self::MissileTags => "missile-tags",
            Self::MissionTitles => "mission-titles",
            Self::MissionDescriptions => "mission-descriptions",
            Self::Branding => "branding",
            Self::ShipNames => "ship-names",
            Self::ColourTest => "colour-test",
            Self::QuestHints => "quest-hints",
            Self::ObtainHints => "obtain-hints",
            Self::ItemFacts => "item-facts",
            Self::MissingNames => "missing-names",
        }
    }

    /// Never writes into a key the game shows as an entity's name ([`Reason::NameKey`]):
    /// description text (stat blocks, hints) and contract title tags (a title key that also
    /// names a vehicle would show `[20 Rep]` in that vehicle's name). Name tags, ship names and
    /// missing names write names on purpose.
    pub fn spares_names(&self) -> bool {
        matches!(
            self,
            Self::Ships
                | Self::Components
                | Self::ShipWeapons
                | Self::FpsWeapons
                | Self::Missiles
                | Self::MissionTitles
                | Self::MissionDescriptions
                | Self::QuestHints
                | Self::ObtainHints
                | Self::ItemFacts
        )
    }

    /// May append to a key another category already wrote (after its text), instead of
    /// being left out as `owned-by-other`.
    pub fn extends(&self) -> bool {
        matches!(self, Self::ObtainHints | Self::ItemFacts)
    }
}

/// One generated edit, in parts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GenEdit {
    /// Stock key as spelled in stock (including any flag suffix).
    pub key: String,
    #[serde(skip)]
    pub line: usize,
    pub category: Category,
    /// Record short name (or contract group) whose data produced the text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub record: Option<String>,
    pub prefix: String,
    pub suffix: String,
    /// The stock part loses its trailing `\n` escapes and spaces (spec 5.1, 6.2).
    pub trim_stock: bool,
    /// Whole-value part in place of the stock part (a ship rename, addendum §6.5).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replace: Option<String>,
    /// Later categories that appended to `suffix` ([`Category::extends`]), in order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub extended_by: Vec<Category>,
    /// How a renamed placeholder name was found (missing names, [`Engine::rename`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rule: Option<&'static str>,
    /// A filled description ([`Engine::fill`]): `replace` is the text the description
    /// generators build on (as on a stock value), `extended_by` the ones that did.
    #[serde(skip)]
    pub fill: bool,
}

/// Drop trailing `\n` escapes, spaces and tabs.
pub fn trim_tail(s: &str) -> &str {
    let mut t = s;
    loop {
        let before = t.len();
        t = t.trim_end_matches([' ', '\t']);
        if let Some(x) = t.strip_suffix("\\n") {
            t = x;
        }
        if t.len() == before {
            return t;
        }
    }
}

impl GenEdit {
    pub fn stock_part<'a>(&'a self, stock_value: &'a str) -> &'a str {
        if let Some(r) = &self.replace {
            r
        } else if self.trim_stock {
            trim_tail(stock_value)
        } else {
            stock_value
        }
    }

    pub fn value(&self, stock_value: &str) -> String {
        format!(
            "{}{}{}",
            self.prefix,
            self.stock_part(stock_value),
            self.suffix
        )
    }

    /// The text we added (for loc patches' `from_part = "generated"`); a rename counts.
    pub fn generated_part(&self) -> String {
        format!(
            "{}{}{}",
            self.prefix,
            self.replace.as_deref().unwrap_or_default(),
            self.suffix
        )
    }
}

/// What a record would write into a key; equal payloads count as "the same text"
/// (namesake rule step 4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Payload {
    /// Stat lines, placed after (or above) the stock prose.
    Block(Vec<String>),
    /// A name tag, placed per the tag style.
    Tag { prefix: String, suffix: String },
    /// Text appended after the trimmed stock value.
    Append(String),
    /// A sort prefix and an optional whole-value rename (ship names).
    Name {
        prefix: String,
        replace: Option<String>,
    },
}

/// Why a candidate key was left as stock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Reason {
    ContendersDiffer,
    Placeholder,
    NotInStock,
    /// Two stock keys fold to the same key (spec 4.3).
    Collision,
    FormatKey,
    DroppedByValidation,
    /// Another generator already owns the key.
    OwnedByOther,
    /// A key offered as new is in stock after all.
    InStock,
    /// Stock is only `~mission(...)` placeholders the game fills in at run time
    /// ([`check::is_runtime_mission_value`]); added text would break the mission's text.
    RuntimeText,
    /// A description generator or the title tags were offered a key the game shows as an
    /// entity's name (an item whose description reference points at a name key, a contract
    /// title key that also names a vehicle): the text would show in every list, notification
    /// and title that names it.
    NameKey,
}

impl Reason {
    pub fn name(&self) -> &'static str {
        match self {
            Self::ContendersDiffer => "contenders-differ",
            Self::Placeholder => "placeholder",
            Self::NotInStock => "not-in-stock",
            Self::Collision => "collision",
            Self::FormatKey => "format-key",
            Self::DroppedByValidation => "dropped-by-validation",
            Self::OwnedByOther => "owned-by-other",
            Self::InStock => "in-stock",
            Self::RuntimeText => "runtime-text",
            Self::NameKey => "name-key",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CategoryCoverage {
    /// Keys some record had text for.
    pub candidates: usize,
    pub written: usize,
    /// Left as stock, by reason.
    #[serde(default)]
    pub left: BTreeMap<Reason, usize>,
    /// Written keys whose stock value ends inside an open EM tag.
    #[serde(default)]
    pub open_tail: usize,
    /// Written keys whose reference matched stock only after case folding.
    #[serde(default)]
    pub case_folded: usize,
}

impl CategoryCoverage {
    pub fn left_for(&self, r: Reason) -> usize {
        self.left.get(&r).copied().unwrap_or(0)
    }

    pub fn written_share(&self) -> f64 {
        if self.candidates == 0 {
            1.0
        } else {
            self.written as f64 / self.candidates as f64
        }
    }
}

/// A key left as stock because its records would write different text.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Contest {
    pub category: Category,
    pub key: String,
    pub records: Vec<String>,
}

/// Coverage report of one build (spec 13). Counts only; no prose.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Coverage {
    pub schema: u32,
    #[serde(default)]
    pub categories: BTreeMap<Category, CategoryCoverage>,
    /// Up to [`MAX_CONTESTS`] diagnostics per category (not part of the baseline).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub contested: Vec<Contest>,
}

pub const COVERAGE_SCHEMA: u32 = 1;
pub const MAX_CONTESTS: usize = 20;
/// M2 acceptance (spec 14): written share at least this, per category.
pub const MIN_WRITTEN: f64 = 0.90;
/// M2 acceptance: "contenders-differ" at most this share of candidates.
pub const MAX_CONTESTED: f64 = 0.05;
/// CI gate (spec 13): a category's written count may fall at most this far below baseline.
pub const BASELINE_SLACK: f64 = 0.02;

impl Coverage {
    pub fn get(&self, c: Category) -> CategoryCoverage {
        self.categories.get(&c).cloned().unwrap_or_default()
    }

    /// Categories missing the M2 thresholds, as messages.
    pub fn threshold_failures(&self) -> Vec<String> {
        let mut out = Vec::new();
        for (c, v) in &self.categories {
            if v.candidates == 0 {
                continue;
            }
            if v.written_share() < MIN_WRITTEN {
                out.push(format!(
                    "{}: {:.1}% written ({} of {}), need {:.0}%",
                    c.name(),
                    v.written_share() * 100.0,
                    v.written,
                    v.candidates,
                    MIN_WRITTEN * 100.0
                ));
            }
            let contested = v.left_for(Reason::ContendersDiffer) as f64 / v.candidates as f64;
            if contested > MAX_CONTESTED {
                out.push(format!(
                    "{}: contenders-differ {:.1}% of candidates, at most {:.0}%",
                    c.name(),
                    contested * 100.0,
                    MAX_CONTESTED * 100.0
                ));
            }
        }
        out
    }

    /// Categories whose written count fell more than 2% below `baseline` (spec 13).
    pub fn baseline_failures(&self, baseline: &Coverage) -> Vec<String> {
        baseline
            .categories
            .iter()
            .filter_map(|(c, b)| {
                let now = self.get(*c).written;
                let floor = (b.written as f64 * (1.0 - BASELINE_SLACK)).floor() as usize;
                (now < floor).then(|| {
                    format!(
                        "{}: {} written, baseline {} (floor {})",
                        c.name(),
                        now,
                        b.written,
                        floor
                    )
                })
            })
            .collect()
    }

    /// The baseline form: counts only.
    pub fn baseline(&self) -> Coverage {
        Coverage {
            schema: self.schema,
            categories: self.categories.clone(),
            contested: Vec::new(),
        }
    }
}

/// A key stock lacks, with the whole value we give it ([`Engine::add`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AddedKey {
    /// The key as the record references it (no `@`).
    pub key: String,
    pub category: Category,
    /// Record short name whose data produced the value.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub record: Option<String>,
    pub value: String,
    /// How the value was found (`variant`, `description`, `readable` for missing names,
    /// `sibling-description` for a filled description).
    pub rule: &'static str,
    /// A filled description ([`Engine::fill`]): the description generators build on
    /// `value` as on a stock value and are listed in `extended_by`.
    #[serde(skip)]
    pub fill: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub extended_by: Vec<Category>,
}

/// Output of [`generate`].
#[derive(Debug, Clone, Default)]
pub struct Generated {
    /// By stock line.
    pub edits: BTreeMap<usize, GenEdit>,
    /// Keys stock lacks, by folded key; rendered after the stock lines.
    pub added: BTreeMap<String, AddedKey>,
    pub coverage: Coverage,
    pub warnings: Vec<Warning>,
}

impl Generated {
    /// Final values for the writer.
    pub fn to_edits(&self, stock: &StockIni) -> Edits {
        let mut e = Edits::new();
        for g in self.edits.values() {
            let sv = stock.value_at(g.line).unwrap_or_default();
            // Values were checked in `offer`; set() matches by key again.
            let _ = e.set(stock, &g.key, g.value(sv));
        }
        for a in self.added.values() {
            // Checked in `add`.
            let _ = e.add(stock, &a.key, a.value.clone());
        }
        e
    }

    /// Keys category `c` wrote, its extensions of other categories' edits and its added
    /// keys included.
    pub fn count(&self, c: Category) -> usize {
        self.edits
            .values()
            .filter(|e| e.category == c || e.extended_by.contains(&c))
            .count()
            + self
                .added
                .values()
                .filter(|a| a.category == c || a.extended_by.contains(&c))
                .count()
    }
}

/// A record's claim on a key.
#[derive(Debug, Clone)]
pub struct Claim {
    pub record: String,
    /// Loc reference (with or without `@`).
    pub key: String,
    pub payload: Option<Payload>,
    /// The record's display name is a placeholder (template, test record).
    pub placeholder: bool,
    /// Player-hull rule (spec 5.2): false for AI/PU/unmanned variants.
    pub player: bool,
}

/// Owns the stock index, the profile and the result while generators run.
pub struct Engine<'a> {
    pub stock: &'a StockIni,
    pub profile: &'a Profile,
    pub out: Generated,
    /// Folded keys some record uses as its name ([`name_keys`]): no stat block or appended
    /// text goes there (`name-key`). Empty unless set.
    pub name_keys: HashSet<String>,
}

impl<'a> Engine<'a> {
    pub fn new(stock: &'a StockIni, profile: &'a Profile) -> Self {
        let mut out = Generated::default();
        out.coverage.schema = COVERAGE_SCHEMA;
        Self {
            stock,
            profile,
            out,
            name_keys: HashSet::new(),
        }
    }

    fn cov(&mut self, c: Category) -> &mut CategoryCoverage {
        self.out.coverage.categories.entry(c).or_default()
    }

    fn left(&mut self, c: Category, r: Reason) {
        *self.cov(c).left.entry(r).or_default() += 1;
    }

    /// Turn a payload into parts for a given stock value.
    fn parts(&self, payload: &Payload, stock_value: &str) -> (String, String, bool) {
        match payload {
            Payload::Block(lines) => {
                let body = format!("{}\\n{}", self.profile.header, lines.join("\\n"));
                if trim_tail(stock_value).is_empty() {
                    (String::new(), body, true)
                } else if self.profile.stats_above {
                    (format!("{body}\\n\\n------\\n\\n"), String::new(), true)
                } else {
                    (String::new(), format!("\\n\\n{body}"), true)
                }
            }
            Payload::Tag { prefix, suffix } => (prefix.clone(), suffix.clone(), false),
            Payload::Append(s) => (String::new(), s.clone(), true),
            Payload::Name { prefix, .. } => (prefix.clone(), String::new(), false),
        }
    }

    /// Offer an edit for a candidate key. Counts the outcome; returns true when written.
    pub fn offer(
        &mut self,
        cat: Category,
        key: &str,
        record: Option<String>,
        payload: &Payload,
    ) -> bool {
        self.cov(cat).candidates += 1;
        let line = match self.stock.find(key) {
            Ok(l) => l,
            Err(IniError::AmbiguousKey { .. }) => {
                self.left(cat, Reason::Collision);
                return false;
            }
            Err(_) => {
                let folded = fold_key(key.strip_prefix('@').unwrap_or(key));
                if self.out.added.get(&folded).is_some_and(|a| a.fill) {
                    return self.build_added(cat, &folded, payload);
                }
                self.left(cat, Reason::NotInStock);
                return false;
            }
        };
        // Text placed after (or above) a description never goes into a name: CIG points a
        // few descriptions at the item's own name key (or another record's), and the game
        // shows that key wherever it names the thing ("Received Blueprint: %s", lists, HUD).
        // Likewise a contract title key that is also an entity's name gets no title tag.
        if cat.spares_names() && self.is_name_key(self.stock.key_at(line).unwrap_or(key)) {
            self.left(cat, Reason::NameKey);
            return false;
        }
        if let Some(e) = self.out.edits.get(&line) {
            if e.fill {
                return self.build_fill(cat, line, payload);
            }
            if let (true, Payload::Append(text)) = (cat.extends(), payload) {
                return self.extend(cat, line, text);
            }
            self.left(cat, Reason::OwnedByOther);
            return false;
        }
        let stock_key = self.stock.key_at(line).unwrap_or_default().to_string();
        let sv = self.stock.value_at(line).unwrap_or_default();
        if check::is_format_value(sv) {
            self.left(cat, Reason::FormatKey);
            return false;
        }
        // The one gate for every generator writing a stock line (mission title tags and
        // description blocks, stat blocks, hints, name tags): a value the game fills in at
        // run time stays byte-identical to stock. Counted, never warned (dozens per build).
        if check::is_runtime_mission_value(sv) {
            self.left(cat, Reason::RuntimeText);
            return false;
        }
        if matches!(payload, Payload::Tag { .. }) && is_placeholder_name(Some(sv.trim())) {
            self.left(cat, Reason::Placeholder);
            return false;
        }
        // Shared sentinel keys (`LOC_PLACEHOLDER`, `LOC_EMPTY`, ...) and placeholder text are
        // used by many records and UI slots at once: an item whose description points at one
        // must not write into it, or the game shows that item's stats on contracts and menus.
        if is_sentinel_key(&stock_key) || is_placeholder_text(sv) {
            self.left(cat, Reason::Placeholder);
            return false;
        }
        let (prefix, suffix, trim_stock) = self.parts(payload, sv);
        let replace = match payload {
            Payload::Name { replace, .. } => replace.clone(),
            _ => None,
        };
        let stock_part = match &replace {
            Some(r) => r.as_str(),
            None if trim_stock => trim_tail(sv),
            None => sv,
        };
        let checked = match &replace {
            Some(_) => check::check_replaced(sv, &format!("{prefix}{stock_part}{suffix}")),
            None => check::check_generated(sv, stock_part, &prefix, &suffix),
        };
        if let Err(rule) = checked {
            self.left(cat, Reason::DroppedByValidation);
            self.out.warnings.push(Warning::new(
                "dropped-edit",
                format!("{stock_key}: generated value dropped ({})", rule.name()),
            ));
            return false;
        }
        let len = prefix.len() + stock_part.len() + suffix.len();
        if len > check::WARN_LEN {
            self.out.warnings.push(Warning::new(
                "long-value",
                format!("{stock_key}: {len} bytes"),
            ));
        }
        let open_tail = check::tokens(sv).open_tail && !suffix.is_empty();
        let folded_only = strip_flag_suffix(&stock_key) != key.strip_prefix('@').unwrap_or(key);
        let c = self.cov(cat);
        c.written += 1;
        if open_tail {
            c.open_tail += 1;
        }
        if folded_only {
            c.case_folded += 1;
        }
        self.out.edits.insert(
            line,
            GenEdit {
                key: stock_key,
                line,
                category: cat,
                record,
                prefix,
                suffix,
                trim_stock,
                replace,
                extended_by: Vec::new(),
                rule: None,
                fill: false,
            },
        );
        true
    }

    /// Replace a stock name whose value is a placeholder (`<= PLACEHOLDER =>`,
    /// `Placeholder - ...`, empty) with a whole value (spec missing-names): no CIG text is
    /// lost. Counts the outcome; returns true when written. A real stock name is never
    /// replaced (`in-stock`).
    pub fn rename(
        &mut self,
        cat: Category,
        key: &str,
        record: Option<String>,
        value: &str,
        rule: &'static str,
    ) -> bool {
        self.cov(cat).candidates += 1;
        let line = match self.stock.find(key) {
            Ok(l) => l,
            Err(IniError::AmbiguousKey { .. }) => {
                self.left(cat, Reason::Collision);
                return false;
            }
            Err(_) => {
                self.left(cat, Reason::NotInStock);
                return false;
            }
        };
        if self.out.edits.contains_key(&line) {
            self.left(cat, Reason::OwnedByOther);
            return false;
        }
        let stock_key = self.stock.key_at(line).unwrap_or_default().to_string();
        let sv = self.stock.value_at(line).unwrap_or_default();
        if check::is_runtime_mission_value(sv) {
            self.left(cat, Reason::RuntimeText);
            return false;
        }
        if !is_placeholder_name(Some(sv.trim())) {
            self.left(cat, Reason::InStock);
            return false;
        }
        if is_sentinel_key(&stock_key) {
            self.left(cat, Reason::Placeholder);
            return false;
        }
        let checked = if value.trim().is_empty() {
            Err(check::Rule::ControlChar)
        } else {
            check::check_replaced(sv, value)
        };
        if let Err(rule) = checked {
            self.left(cat, Reason::DroppedByValidation);
            self.out.warnings.push(Warning::new(
                "dropped-edit",
                format!("{stock_key}: generated value dropped ({})", rule.name()),
            ));
            return false;
        }
        self.cov(cat).written += 1;
        self.out.edits.insert(
            line,
            GenEdit {
                key: stock_key,
                line,
                category: cat,
                record,
                prefix: String::new(),
                suffix: String::new(),
                trim_stock: false,
                replace: Some(value.to_string()),
                extended_by: Vec::new(),
                rule: Some(rule),
                fill: false,
            },
        );
        true
    }

    /// Add a key stock lacks with a whole value (a name CIG references but never wrote,
    /// spec missing-names). Counts the outcome; returns true when added. The value goes
    /// through the generated whole-value rules with an empty stock value, so it can bring
    /// no variables, format specifiers, open tags, raw `@` keys or placeholders.
    pub fn add(
        &mut self,
        cat: Category,
        key: &str,
        record: Option<String>,
        value: &str,
        rule: &'static str,
    ) -> bool {
        self.cov(cat).candidates += 1;
        let key = key.strip_prefix('@').unwrap_or(key);
        let folded = fold_key(key);
        if !matches!(self.stock.find(key), Err(IniError::UnknownKey(_))) {
            self.left(cat, Reason::InStock);
            return false;
        }
        if self.out.added.contains_key(&folded) {
            self.left(cat, Reason::OwnedByOther);
            return false;
        }
        let checked = if value.trim().is_empty() || !crate::ini::is_addable_key(key) {
            Err(check::Rule::ControlChar)
        } else {
            check::check_added(value)
        };
        if let Err(rule) = checked {
            self.left(cat, Reason::DroppedByValidation);
            self.out.warnings.push(Warning::new(
                "dropped-edit",
                format!("{key}: added value dropped ({})", rule.name()),
            ));
            return false;
        }
        self.cov(cat).written += 1;
        self.out.added.insert(
            folded,
            AddedKey {
                key: key.to_string(),
                category: cat,
                record,
                value: value.to_string(),
                rule,
                fill: false,
                extended_by: Vec::new(),
            },
        );
        true
    }

    /// Fill a description key whose stock text is missing or a placeholder with a whole
    /// value (spec missing-names, "Descriptions"): added when stock lacks the key
    /// ([`Self::add`]), renamed when stock holds a placeholder ([`Self::rename`]). Counts
    /// the outcome; returns true when written. Description generators offered the key
    /// afterwards build on the filled text as on a stock value: the first one as if it owned
    /// the line, later ones only when they extend ([`Category::extends`]).
    pub fn fill(
        &mut self,
        cat: Category,
        key: &str,
        record: Option<String>,
        value: &str,
        rule: &'static str,
    ) -> bool {
        let key = key.strip_prefix('@').unwrap_or(key);
        let line = match self.stock.find(key) {
            Ok(line) => line,
            Err(IniError::UnknownKey(_)) => {
                let added = self.add(cat, key, record, value, rule);
                if added && let Some(a) = self.out.added.get_mut(&fold_key(key)) {
                    a.fill = true;
                }
                return added;
            }
            Err(_) => {
                self.cov(cat).candidates += 1;
                self.left(cat, Reason::Collision);
                return false;
            }
        };
        let renamed = self.rename(cat, key, record, value, rule);
        if renamed && let Some(e) = self.out.edits.get_mut(&line) {
            e.fill = true;
            e.trim_stock = true;
        }
        renamed
    }

    /// Is `key` (with or without `@` or a flag suffix) one some record uses as its name?
    pub fn is_name_key(&self, key: &str) -> bool {
        !self.name_keys.is_empty() && self.name_keys.contains(&fold_key(key))
    }

    /// Is `key` a description [`Self::fill`] added (stock lacks it)?
    pub fn is_filled(&self, key: &str) -> bool {
        let key = key.strip_prefix('@').unwrap_or(key);
        self.out.added.get(&fold_key(key)).is_some_and(|a| a.fill)
    }

    /// The parts a description generator writes around a filled text: the payload's parts
    /// when nothing built on it yet, else the earlier parts plus an extension.
    fn fill_parts(
        &mut self,
        cat: Category,
        payload: &Payload,
        base: &str,
        prior: Option<(&str, &str, &[Category])>,
    ) -> Option<(String, String)> {
        match prior {
            None => {
                let (prefix, suffix, _) = self.parts(payload, base);
                Some((prefix, suffix))
            }
            Some((prefix, suffix, by)) => match (cat.extends(), payload) {
                (true, Payload::Append(text)) if !by.contains(&cat) => {
                    Some((prefix.to_string(), format!("{suffix}{text}")))
                }
                _ => {
                    self.left(cat, Reason::OwnedByOther);
                    None
                }
            },
        }
    }

    /// Record a dropped value on a filled description.
    fn drop_fill(&mut self, cat: Category, key: &str, rule: check::Rule) {
        self.left(cat, Reason::DroppedByValidation);
        self.out.warnings.push(Warning::new(
            "dropped-edit",
            format!("{key}: {} dropped ({})", cat.name(), rule.name()),
        ));
    }

    /// Build on a renamed placeholder description ([`Self::fill`]): the whole value is
    /// `prefix + filled text + suffix`, checked against the stock placeholder.
    fn build_fill(&mut self, cat: Category, line: usize, payload: &Payload) -> bool {
        let Some(e) = self.out.edits.get(&line) else {
            return false;
        };
        let base = e.replace.clone().unwrap_or_default();
        let key = e.key.clone();
        let (p0, s0, by) = (e.prefix.clone(), e.suffix.clone(), e.extended_by.clone());
        let prior = (!by.is_empty()).then_some((p0.as_str(), s0.as_str(), by.as_slice()));
        let Some((prefix, suffix)) = self.fill_parts(cat, payload, &base, prior) else {
            return false;
        };
        let value = format!("{prefix}{base}{suffix}");
        let sv = self.stock.value_at(line).unwrap_or_default();
        if let Err(rule) = check::check_replaced(sv, &value) {
            self.drop_fill(cat, &key, rule);
            return false;
        }
        if value.len() > check::WARN_LEN {
            self.out.warnings.push(Warning::new(
                "long-value",
                format!("{key}: {} bytes", value.len()),
            ));
        }
        self.cov(cat).written += 1;
        if let Some(e) = self.out.edits.get_mut(&line) {
            e.prefix = prefix;
            e.suffix = suffix;
            e.extended_by.push(cat);
        }
        true
    }

    /// Build on an added description ([`Self::fill`]): the new whole value goes through the
    /// added-value rules again; when it fails, the filled text stays as it was.
    fn build_added(&mut self, cat: Category, folded: &str, payload: &Payload) -> bool {
        let Some(a) = self.out.added.get(folded) else {
            return false;
        };
        let (key, current, by) = (a.key.clone(), a.value.clone(), a.extended_by.clone());
        // Nothing built yet: `current` is the filled text; else the parts are inside it.
        let prior = (!by.is_empty()).then_some(("", "", by.as_slice()));
        let Some((prefix, suffix)) = self.fill_parts(cat, payload, &current, prior) else {
            return false;
        };
        let value = format!("{prefix}{current}{suffix}");
        if let Err(rule) = check::check_added(&value) {
            self.drop_fill(cat, &key, rule);
            return false;
        }
        if value.len() > check::WARN_LEN {
            self.out.warnings.push(Warning::new(
                "long-value",
                format!("{key}: {} bytes", value.len()),
            ));
        }
        self.cov(cat).written += 1;
        if let Some(a) = self.out.added.get_mut(folded) {
            a.value = value;
            a.extended_by.push(cat);
        }
        true
    }

    /// Append `text` to the suffix of the edit another category wrote on `line` (stock,
    /// then that edit's text, then ours). The combined value is checked again; when it
    /// fails, only the extension is dropped and the earlier edit stays as it was. A rename
    /// or an untrimmed edit (a name tag) is never extended: `owned-by-other`.
    fn extend(&mut self, cat: Category, line: usize, text: &str) -> bool {
        let Some(e) = self.out.edits.get(&line) else {
            return false;
        };
        if e.replace.is_some() || !e.trim_stock || e.extended_by.contains(&cat) {
            self.left(cat, Reason::OwnedByOther);
            return false;
        }
        let sv = self.stock.value_at(line).unwrap_or_default();
        let stock_part = e.stock_part(sv);
        let suffix = format!("{}{text}", e.suffix);
        let stock_key = e.key.clone();
        let prefix_len = e.prefix.len();
        let len = prefix_len + stock_part.len() + suffix.len();
        let checked = check::check_generated(sv, stock_part, &e.prefix, &suffix);
        let open_tail = check::tokens(sv).open_tail;
        if let Err(rule) = checked {
            self.left(cat, Reason::DroppedByValidation);
            self.out.warnings.push(Warning::new(
                "dropped-edit",
                format!("{stock_key}: {} dropped ({})", cat.name(), rule.name()),
            ));
            return false;
        }
        if len > check::WARN_LEN {
            self.out.warnings.push(Warning::new(
                "long-value",
                format!("{stock_key}: {len} bytes"),
            ));
        }
        let c = self.cov(cat);
        c.written += 1;
        if open_tail {
            c.open_tail += 1;
        }
        if let Some(e) = self.out.edits.get_mut(&line) {
            e.suffix = suffix;
            e.extended_by.push(cat);
        }
        true
    }

    /// Resolve ownership of every key the claims reference and offer the winners
    /// (namesake rule, spec 5.1).
    pub fn assign(&mut self, cat: Category, claims: Vec<Claim>) {
        let mut by_key: BTreeMap<String, (String, Vec<Claim>)> = BTreeMap::new();
        for c in claims {
            let Some(k) = loc_key(&c.key) else { continue };
            let k = k.to_string();
            let e = by_key
                .entry(fold_key(&k))
                .or_insert_with(|| (k.clone(), Vec::new()));
            if !e.1.iter().any(|x| x.record == c.record) {
                e.1.push(c);
            }
        }
        for (_, (key, mut all)) in by_key {
            all.sort_by(|a, b| a.record.cmp(&b.record));
            let live: Vec<&Claim> = all.iter().filter(|c| !c.placeholder).collect();
            if live.is_empty() {
                if all.iter().any(|c| c.payload.is_some()) {
                    self.cov(cat).candidates += 1;
                    self.left(cat, Reason::Placeholder);
                }
                continue;
            }
            let payload_of = |r: &str| {
                live.iter()
                    .find(|c| c.record == r)
                    .and_then(|c| c.payload.clone())
            };
            let own = if let Some(n) = live.iter().find(|c| named_after(&key, &c.record)) {
                Ownership::Namesake(n.record.clone())
            } else {
                let players: Vec<String> = live
                    .iter()
                    .filter(|c| c.player)
                    .map(|c| c.record.clone())
                    .collect();
                let pool = if players.is_empty() {
                    live.iter().map(|c| c.record.clone()).collect()
                } else {
                    players
                };
                match resolve(&key, &pool, payload_of) {
                    Some(o) => o,
                    None => continue,
                }
            };
            match &own {
                Ownership::Contested(records) => {
                    if records.iter().any(|r| payload_of(r).is_some()) {
                        self.cov(cat).candidates += 1;
                        self.left(cat, Reason::ContendersDiffer);
                        let shown = self
                            .out
                            .coverage
                            .contested
                            .iter()
                            .filter(|c| c.category == cat)
                            .count();
                        if shown < MAX_CONTESTS {
                            self.out.coverage.contested.push(Contest {
                                category: cat,
                                key: key.clone(),
                                records: records.clone(),
                            });
                        }
                    }
                }
                own => {
                    let w = own.writer().unwrap_or_default().to_string();
                    if let Some(p) = payload_of(&w) {
                        self.offer(cat, &key, Some(w), &p);
                    }
                }
            }
        }
    }
}

/// Folded keys `gd` uses as a display name: every entity class's `AttachDef` name, the name
/// and short-name keys of items and the name keys of ships. Shared sentinel keys
/// (`LOC_PLACEHOLDER`, ...) are left out: [`Engine::offer`] has its own reason for them.
pub fn name_keys(gd: &GameData) -> HashSet<String> {
    let items = gd
        .components
        .iter()
        .map(|c| &c.item)
        .chain(gd.weapons.iter().map(|w| &w.item))
        .chain(gd.missiles.iter().map(|m| &m.item))
        .flat_map(|i| [i.loc.name.as_deref(), i.loc.short_name.as_deref()]);
    let ships = gd.ships.iter().map(|s| s.loc.name.as_deref());
    let names = gd.item_names.iter().map(|n| Some(n.name.as_str()));
    items
        .chain(ships)
        .chain(names)
        .flatten()
        .filter_map(loc_key)
        .filter(|k| !is_sentinel_key(k))
        .map(fold_key)
        .collect()
}

/// Stock display name of a loc reference, when it is real text.
pub fn stock_name<'s>(stock: &'s StockIni, reference: Option<&str>) -> Option<&'s str> {
    let v = stock.value(loc_key(reference?)?)?.trim();
    (!is_placeholder_name(Some(v))).then_some(v)
}

/// Run every enabled generator in the fixed order (spec 4.3): stat blocks (description
/// keys), name tags (name keys), missions, branding. No ship names (see [`generate_with`]).
pub fn generate(
    gd: &GameData,
    stock: &StockIni,
    profile: &Profile,
    owned: &dyn OwnedBlueprints,
) -> Generated {
    generate_with(gd, stock, profile, owned, None, None)
}

/// [`generate`], then the `ship-names` category when `ship_names` is given (the channel's
/// active settings, addendum §6.5). It runs last: any other generator that ever writes a
/// ship name key owns it first. `obtain` feeds the `obtain-hints` category (spec
/// obtain-hints); without it only craft and reward lines from `gd` can be written, and only
/// for classes the hints name a description key for, so `None` writes no obtain block.
pub fn generate_with(
    gd: &GameData,
    stock: &StockIni,
    profile: &Profile,
    owned: &dyn OwnedBlueprints,
    ship_names: Option<&crate::fleet::store::ShipNames>,
    obtain: Option<&crate::model::ObtainHints>,
) -> Generated {
    generate_named(
        gd,
        stock,
        profile,
        owned,
        ship_names,
        obtain,
        &names::Curated::new(),
    )
}

/// [`generate_with`] with curated names (`patch::curated_names` of the active patch set):
/// the first tier of the name chain every generator reads ([`names::Resolver`]). `apply`
/// and the app pass the same patch set they merge; `build` (no patches) passes none.
pub fn generate_named(
    gd: &GameData,
    stock: &StockIni,
    profile: &Profile,
    owned: &dyn OwnedBlueprints,
    ship_names: Option<&crate::fleet::store::ShipNames>,
    obtain: Option<&crate::model::ObtainHints>,
    curated: &names::Curated,
) -> Generated {
    let names = names::Resolver::new(gd, stock, curated, profile.missing_names);
    let mut en = Engine::new(stock, profile);
    en.name_keys = name_keys(gd);
    let p = profile;
    let item_placeholder = |name: Option<&str>| stock_name(stock, name).is_none();

    // Before every description generator: they build on a filled description as on stock.
    if p.missing_names {
        descs::generate(&mut en, gd, &names);
    }

    if p.ships {
        let claims = gd
            .ships
            .iter()
            .filter(|s| !s.is_template)
            .filter_map(|s| {
                Some(Claim {
                    record: s.short_name().to_string(),
                    key: s.loc.desc.clone()?,
                    payload: ships::ship_lines(s, stock, p).map(Payload::Block),
                    placeholder: item_placeholder(s.loc.name.as_deref()),
                    player: ships::is_player_hull(s.short_name()),
                })
            })
            .collect();
        en.assign(Category::Ships, claims);
    }
    if p.components {
        let claims = gd
            .components
            .iter()
            .filter(|c| {
                !c.item.is_template && !matches!(c.category.as_str(), "weapons" | "missiles")
            })
            .filter_map(|c| {
                Some(Claim {
                    record: c.item.short_name().to_string(),
                    key: c.item.loc.desc.clone()?,
                    payload: items::component_lines(c, p).map(Payload::Block),
                    placeholder: item_placeholder(c.item.loc.name.as_deref()),
                    player: ships::is_main_item(c.item.short_name()),
                })
            })
            .collect();
        en.assign(Category::Components, claims);
    }
    for (class, cat, on) in [
        (WeaponClass::Ship, Category::ShipWeapons, p.ship_weapons),
        (WeaponClass::Fps, Category::FpsWeapons, p.fps_weapons),
    ] {
        if !on {
            continue;
        }
        let claims = gd
            .weapons
            .iter()
            .filter(|w| w.class == class && !w.item.is_template)
            .filter_map(|w| {
                Some(Claim {
                    record: w.item.short_name().to_string(),
                    key: w.item.loc.desc.clone()?,
                    payload: items::weapon_lines(w, p).map(Payload::Block),
                    placeholder: item_placeholder(w.item.loc.name.as_deref()),
                    player: ships::is_main_item(w.item.short_name()),
                })
            })
            .collect();
        en.assign(cat, claims);
    }
    if p.missiles {
        let bombs = gd.bombs.iter().filter(|_| p.ordnance);
        let claims = gd
            .missiles
            .iter()
            .chain(bombs)
            .filter(|m| !m.item.is_template)
            .filter_map(|m| {
                Some(Claim {
                    record: m.item.short_name().to_string(),
                    key: m.item.loc.desc.clone()?,
                    payload: items::missile_lines(m, p).map(Payload::Block),
                    placeholder: item_placeholder(m.item.loc.name.as_deref()),
                    player: ships::is_main_item(m.item.short_name()),
                })
            })
            .collect();
        en.assign(Category::Missiles, claims);
    }

    // Name tags: name keys, and short-name keys when the option is on.
    let tag_payload = |style: &profile::TagStyle, elements: Option<Vec<tags::Element>>| {
        let t = tags::build(style, &elements?)?;
        let (prefix, suffix) = tags::place(style, &t);
        Some(Payload::Tag { prefix, suffix })
    };
    let mut fields: Vec<fn(&crate::model::LocKeys) -> Option<&String>> = vec![|l| l.name.as_ref()];
    if p.tags.short_names {
        fields.push(|l| l.short_name.as_ref());
    }
    for field in &fields {
        if p.tags.components.enabled {
            let claims = gd
                .components
                .iter()
                .filter(|c| !c.item.is_template)
                .filter_map(|c| {
                    let class = stock_name(stock, c.item.loc.desc.as_deref())
                        .and_then(tags::class_from_description);
                    Some(Claim {
                        record: c.item.short_name().to_string(),
                        key: field(&c.item.loc)?.clone(),
                        payload: tag_payload(&p.tags.components, items::component_tag(c, class)),
                        placeholder: item_placeholder(c.item.loc.name.as_deref()),
                        player: ships::is_main_item(c.item.short_name()),
                    })
                })
                .collect();
            en.assign(Category::ComponentTags, claims);
        }
        if p.tags.ship_weapons.enabled {
            let claims = gd
                .weapons
                .iter()
                .filter(|w| !w.item.is_template && w.class == WeaponClass::Ship)
                .filter_map(|w| {
                    Some(Claim {
                        record: w.item.short_name().to_string(),
                        key: field(&w.item.loc)?.clone(),
                        payload: tag_payload(&p.tags.ship_weapons, items::weapon_tag(w, p)),
                        placeholder: item_placeholder(w.item.loc.name.as_deref()),
                        player: ships::is_main_item(w.item.short_name()),
                    })
                })
                .collect();
            en.assign(Category::ShipWeaponTags, claims);
        }
        if p.tags.missiles.enabled {
            let claims = gd
                .missiles
                .iter()
                .filter(|m| !m.item.is_template)
                .filter_map(|m| {
                    Some(Claim {
                        record: m.item.short_name().to_string(),
                        key: field(&m.item.loc)?.clone(),
                        payload: tag_payload(&p.tags.missiles, Some(items::missile_tag(m))),
                        placeholder: item_placeholder(m.item.loc.name.as_deref()),
                        player: ships::is_main_item(m.item.short_name()),
                    })
                })
                .collect();
            en.assign(Category::MissileTags, claims);
        }
    }

    if p.missions {
        missions::generate(&mut en, gd, owned, &names);
    }

    if p.quest_hints {
        quest::generate(&mut en, gd);
    }

    // After every description generator: both extend their edits.
    if let Some(h) = obtain.filter(|_| p.facts_wanted().any()) {
        facts::generate(&mut en, h);
    }
    if p.obtain {
        let empty = crate::model::ObtainHints::default();
        obtain::generate(&mut en, gd, obtain.unwrap_or(&empty));
    }

    // Name keys: no description generator writes them, so its place changes nothing.
    if p.missing_names {
        names::generate(&mut en, &names);
    }

    if p.branding {
        let text = format!(
            "\\nText enhanced with StarOrg Codex v{}",
            env!("CARGO_PKG_VERSION")
        );
        en.offer(
            Category::Branding,
            "Frontend_PU_Version",
            None,
            &Payload::Append(text),
        );
    }

    if p.colour_test {
        en.offer(
            Category::ColourTest,
            profile::COLOUR_TEST_KEY,
            None,
            &Payload::Append(COLOUR_TEST_LINE.into()),
        );
    }

    if let Some(s) = ship_names {
        let cat = crate::fleet::Catalog::build(gd, stock);
        let plan = crate::fleet::names::plan(s, &cat);
        en.cov(Category::ShipNames);
        for e in plan.edits {
            en.offer(
                Category::ShipNames,
                &e.key,
                Some(e.hull),
                &Payload::Name {
                    prefix: e.prefix,
                    replace: e.replace,
                },
            );
        }
    }
    en.out
}

/// What the colour test appends: each EM tag around its own name, so the game shows each
/// tag's style on the word that names it.
pub const COLOUR_TEST_LINE: &str =
    " Colour test: <EM1>EM1</EM1> <EM2>EM2</EM2> <EM3>EM3</EM3> <EM4>EM4</EM4> <EM5>EM5</EM5>";

/// Render the generated edits and run the whole-file checks.
pub fn render(stock: &StockIni, g: &Generated) -> Result<Vec<u8>, check::FileError> {
    let edits = g.to_edits(stock);
    let bytes = stock.render(&edits);
    check::check_file_with(stock, &bytes, edits.added_len())?;
    Ok(bytes)
}

/// The game's shared `LOC_*` sentinel keys (`LOC_PLACEHOLDER`, `LOC_EMPTY`, `LOC_INVALID`,
/// `LOC_UNINITIALIZED`, `LOC_DEBUG`, ...): reused by many records, never ours to edit.
pub(crate) fn is_sentinel_key(key: &str) -> bool {
    let k = key.trim_start_matches('@');
    k.len() > 4 && k[..4].eq_ignore_ascii_case("LOC_")
}

/// Stock text the game shows as a placeholder: `<= PLACEHOLDER =>`, `<= TEST NAME =>`,
/// `<-=MISSING=->`, ... Empty text is not a placeholder here (an item may have a blank
/// description of its own).
pub(crate) fn is_placeholder_text(value: &str) -> bool {
    let v = value.trim();
    if v.is_empty() || v.starts_with('@') {
        return false;
    }
    let squashed: String = v
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_lowercase();
    is_placeholder_name(Some(v)) || squashed.contains("=missing=")
}

#[cfg(test)]
mod sentinel_tests {
    use super::{is_placeholder_text, is_sentinel_key};

    #[test]
    fn shared_loc_sentinels_are_never_ours() {
        for k in [
            "LOC_PLACEHOLDER",
            "@LOC_PLACEHOLDER",
            "LOC_EMPTY",
            "loc_testDesc",
            "LOC_UNINITIALIZED",
        ] {
            assert!(is_sentinel_key(k), "{k}");
        }
        for k in [
            "item_DescRADR_AEGS_S01_Surveyor",
            "location_name",
            "LOC",
            "Loc",
        ] {
            assert!(!is_sentinel_key(k), "{k}");
        }
    }

    #[test]
    fn placeholder_text_is_skipped_but_blank_is_not() {
        assert!(is_placeholder_text("<= PLACEHOLDER =>"));
        assert!(is_placeholder_text("< = TEST NAME = >"));
        assert!(is_placeholder_text("<-=MISSING=->"));
        assert!(is_placeholder_text(" <- = Missing = -> "));
        assert!(!is_placeholder_text("Missing parts are sold separately."));
        assert!(!is_placeholder_text(""));
        assert!(!is_placeholder_text("Surveyor radar, made by Aegis."));
    }
}
