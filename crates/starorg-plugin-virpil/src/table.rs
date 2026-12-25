//! The device table (`data/devices.toml`): load, check, and the step from identity codes to a
//! model, a family or unknown (tasks V3 and V4).

use std::collections::BTreeSet;

use serde::Deserialize;

use crate::proto::{Family, Identity, LED_SLOTS};

/// The table compiled into the plugin.
pub const DEVICES_TOML: &str = include_str!("../data/devices.toml");

/// The schema this code reads.
pub const SCHEMA: u32 = 1;

/// What a model or family drives with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Leds(Family),
    /// No LEDs (the pedals): listed, never written to.
    NoLeds,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Status {
    /// Frames and reset seen working on that model by us, with a date and OS.
    Measured,
    /// Known from the vendor's tool only, or not at all.
    Untested,
}

impl Status {
    pub const fn as_str(self) -> &'static str {
        match self {
            Status::Measured => "measured",
            Status::Untested => "untested",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Codes {
    pub base: u8,
    pub grip: u8,
}

/// A family rule's codes. Empty: matches nothing.
#[derive(Clone, Debug, PartialEq, Eq, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub base: Option<u8>,
    pub grip: Option<u8>,
}

impl Rule {
    fn is_empty(&self) -> bool {
        self.base.is_none() && self.grip.is_none()
    }

    fn matches(&self, id: &Identity) -> bool {
        !self.is_empty()
            && self.base.is_none_or(|b| b == id.base)
            && self.grip.is_none_or(|g| g == id.grip)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Measured {
    pub date: String,
    pub os: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LedEntry {
    pub address: u8,
    pub label: String,
    pub group: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Model {
    pub id: String,
    pub name: String,
    family: String,
    /// Identity codes. Absent: not in the repository yet, never matched.
    #[serde(rename = "match")]
    pub codes: Option<Codes>,
    /// The USB product id, a second check beside the codes.
    pub usb_product: Option<u16>,
    pub status: Status,
    pub measured: Option<Measured>,
    /// Labelled LEDs: each address lit by itself and its position written down.
    pub leds: Option<Vec<LedEntry>>,
    /// Addresses `0..led_count` work; positions unknown.
    pub led_count: Option<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FamilyRule {
    id: String,
    pub status: Status,
    #[serde(rename = "match", default)]
    pub rule: Rule,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    schema: u32,
    #[serde(default)]
    model: Vec<Model>,
    #[serde(default)]
    family: Vec<FamilyRule>,
}

fn kind_of(name: &str) -> Option<Kind> {
    if name == "none" {
        return Some(Kind::NoLeds);
    }
    Family::ALL
        .into_iter()
        .find(|f| f.name() == name)
        .map(Kind::Leds)
}

impl Model {
    pub fn kind(&self) -> Kind {
        kind_of(&self.family).unwrap_or(Kind::NoLeds)
    }

    /// The addresses this model has, lowest first.
    pub fn addresses(&self) -> Vec<u8> {
        match (&self.leds, self.led_count) {
            (Some(leds), _) => {
                let mut a: Vec<u8> = leds.iter().map(|l| l.address).collect();
                a.sort_unstable();
                a
            }
            (None, Some(n)) => (0..n).collect(),
            (None, None) => Vec::new(),
        }
    }

    /// Whether every LED has a label (position known).
    pub fn mapped(&self) -> bool {
        self.leds.is_some()
    }
}

impl FamilyRule {
    pub fn family(&self) -> Option<Family> {
        match kind_of(&self.id) {
            Some(Kind::Leds(f)) => Some(f),
            _ => None,
        }
    }
}

/// The loaded, checked table.
#[derive(Clone, Debug)]
pub struct Table {
    pub models: Vec<Model>,
    pub families: Vec<FamilyRule>,
}

/// What an identity read resolves to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Resolved<'a> {
    /// A model entry. Driven when `status` is measured; untested ones after "Try this device".
    Model(&'a Model),
    /// A family rule matched, nobody measured this model: untested, LEDs by address.
    Family(Family),
    /// No entry and no rule (or no identity to look up): listed, never driven.
    Unknown,
}

impl Table {
    /// The compiled-in table. Its checks run in the tests, so this cannot fail in a release.
    pub fn builtin() -> Table {
        Table::parse(DEVICES_TOML).expect("data/devices.toml passes its checks (table tests)")
    }

    /// Parses and checks. Every problem is listed.
    pub fn parse(text: &str) -> Result<Table, Vec<String>> {
        let file: File = toml::from_str(text).map_err(|e| vec![e.message().to_string()])?;
        let mut errors = Vec::new();
        if file.schema != SCHEMA {
            errors.push(format!(
                "schema {} (this build reads {SCHEMA})",
                file.schema
            ));
        }
        let mut ids = BTreeSet::new();
        let mut keys: Vec<(&Codes, Option<u16>, &str)> = Vec::new();
        for m in &file.model {
            let at = &m.id;
            if !ids.insert(m.id.as_str()) {
                errors.push(format!("{at}: id listed twice"));
            }
            if kind_of(&m.family).is_none() {
                errors.push(format!("{at}: no family {:?}", m.family));
            }
            if m.status == Status::Measured && m.measured.is_none() {
                errors.push(format!("{at}: measured with no date"));
            }
            if let Some(ms) = &m.measured
                && (ms.date.is_empty() || ms.os.is_empty())
            {
                errors.push(format!("{at}: measured with no date or OS"));
            }
            match (&m.leds, m.led_count) {
                (Some(_), Some(_)) => {
                    errors.push(format!("{at}: both leds and led_count"));
                }
                (Some(leds), None) => {
                    let mut seen = BTreeSet::new();
                    for l in leds {
                        if usize::from(l.address) >= LED_SLOTS {
                            errors.push(format!(
                                "{at}: address {} outside the {LED_SLOTS} a frame carries",
                                l.address
                            ));
                        }
                        if !seen.insert(l.address) {
                            errors.push(format!("{at}: address {} listed twice", l.address));
                        }
                        if l.label.trim().is_empty() {
                            errors.push(format!("{at}: address {} has no label", l.address));
                        }
                    }
                }
                (None, Some(n)) => {
                    if usize::from(n) > LED_SLOTS {
                        errors.push(format!(
                            "{at}: led_count {n} over the {LED_SLOTS} a frame carries"
                        ));
                    }
                }
                (None, None) => errors.push(format!("{at}: neither leds nor led_count")),
            }
            if kind_of(&m.family) == Some(Kind::NoLeds) && !m.addresses().is_empty() {
                errors.push(format!("{at}: family none with LEDs"));
            }
            if let Some(c) = &m.codes {
                if let Some((_, _, other)) = keys.iter().find(|(k, p, _)| {
                    *k == c && (p.is_none() || m.usb_product.is_none() || *p == m.usb_product)
                }) {
                    errors.push(format!("{at}: matches the same codes as {other}"));
                }
                keys.push((c, m.usb_product, at));
            }
        }
        let mut fams = BTreeSet::new();
        for f in &file.family {
            let at = &f.id;
            if !matches!(kind_of(&f.id), Some(Kind::Leds(_))) {
                errors.push(format!("family {at}: not a family with LEDs"));
            }
            if !fams.insert(f.id.as_str()) {
                errors.push(format!("family {at}: listed twice"));
            }
            if f.status != Status::Untested {
                errors.push(format!("family {at}: a family rule is untested"));
            }
        }
        if errors.is_empty() {
            Ok(Table {
                models: file.model,
                families: file.family,
            })
        } else {
            Err(errors)
        }
    }

    /// Codes to model, family or unknown. `identity` is `None` when no identity read could be
    /// made (nothing measured): that is unknown.
    pub fn resolve(&self, identity: Option<&Identity>, product: u16) -> Resolved<'_> {
        let Some(id) = identity else {
            return Resolved::Unknown;
        };
        if let Some(m) = self.models.iter().find(|m| {
            m.codes
                .as_ref()
                .is_some_and(|c| c.base == id.base && c.grip == id.grip)
                && m.usb_product.is_none_or(|p| p == product)
        }) {
            return Resolved::Model(m);
        }
        if let Some(f) = self
            .families
            .iter()
            .find(|f| f.rule.matches(id))
            .and_then(FamilyRule::family)
        {
            return Resolved::Family(f);
        }
        Resolved::Unknown
    }

    /// A product our table marks as having no LEDs, known by its USB product id alone. Such a
    /// device gets no identity read (spec Open 6).
    pub fn no_leds_product(&self, product: u16) -> Option<&Model> {
        self.models
            .iter()
            .find(|m| m.kind() == Kind::NoLeds && m.usb_product == Some(product))
    }

    pub fn model(&self, id: &str) -> Option<&Model> {
        self.models.iter().find(|m| m.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn errors(text: &str) -> Vec<String> {
        Table::parse(text).unwrap_err()
    }

    const ONE: &str = r#"
schema = 1
[[model]]
id = "a"
name = "A"
family = "panel"
status = "untested"
led_count = 2
"#;

    #[test]
    fn the_builtin_table_passes_and_has_the_panel_both_grips_and_the_pedals() {
        let t = Table::builtin();
        let panel = t.model("control-panel-3").unwrap();
        assert_eq!(panel.kind(), Kind::Leds(Family::Panel));
        assert_eq!(panel.status, Status::Measured);
        assert_eq!(panel.addresses(), (0..10).collect::<Vec<u8>>());
        for side in ["alpha-prime-left", "alpha-prime-right"] {
            let g = t.model(side).unwrap();
            assert_eq!(g.kind(), Kind::Leds(Family::PrimeGrip));
            assert_eq!(g.status, Status::Measured);
            assert_eq!(g.addresses().len(), 9);
            assert!(!g.mapped());
        }
        let pedals = t.model("r1-pedals").unwrap();
        assert_eq!(pedals.kind(), Kind::NoLeds);
        assert!(pedals.addresses().is_empty());
        assert_eq!(
            t.families
                .iter()
                .filter_map(FamilyRule::family)
                .collect::<Vec<_>>(),
            [Family::OlderGrip]
        );
    }

    #[test]
    fn the_builtin_table_carries_no_codes_until_they_are_measured_in() {
        // Spec Open 1: the codes stay in the owner's notes for now. When they come in, this
        // test goes, together with the provenance note.
        let t = Table::builtin();
        assert!(t.models.iter().all(|m| m.codes.is_none()));
        assert!(t.models.iter().all(|m| m.usb_product.is_none()));
        assert!(t.families.iter().all(|f| f.rule.is_empty()));
    }

    #[test]
    fn a_duplicate_id_is_refused() {
        let text = format!("{ONE}{}", ONE.replace("schema = 1", ""));
        assert!(errors(&text).iter().any(|e| e.contains("id listed twice")));
    }

    #[test]
    fn a_duplicate_address_in_one_model_is_refused() {
        let text = r#"
schema = 1
[[model]]
id = "a"
name = "A"
family = "panel"
status = "untested"
leds = [{ address = 1, label = "X" }, { address = 1, label = "Y" }]
"#;
        assert!(
            errors(text)
                .iter()
                .any(|e| e.contains("address 1 listed twice"))
        );
    }

    #[test]
    fn an_address_outside_the_frame_is_refused() {
        let text = r#"
schema = 1
[[model]]
id = "a"
name = "A"
family = "panel"
status = "untested"
leds = [{ address = 32, label = "X" }]
"#;
        assert!(
            errors(text)
                .iter()
                .any(|e| e.contains("address 32 outside"))
        );
        let count = ONE.replace("led_count = 2", "led_count = 33");
        assert!(errors(&count).iter().any(|e| e.contains("led_count 33")));
    }

    #[test]
    fn a_measured_entry_with_no_date_is_refused() {
        let text = ONE.replace("untested", "measured");
        assert!(
            errors(&text)
                .iter()
                .any(|e| e.contains("measured with no date"))
        );
    }

    #[test]
    fn two_entries_matching_the_same_codes_are_refused() {
        let a = ONE.replace(
            "led_count = 2",
            "led_count = 2\nmatch = { base = 1, grip = 2 }",
        );
        let b = a
            .replace("schema = 1", "")
            .replace("id = \"a\"", "id = \"b\"");
        assert!(
            errors(&format!("{a}{b}"))
                .iter()
                .any(|e| e.contains("b: matches the same codes as a"))
        );
        // Different product ids tell them apart.
        let a2 = a.replace("led_count = 2", "led_count = 2\nusb_product = 1");
        let b2 = b.replace("led_count = 2", "led_count = 2\nusb_product = 2");
        assert!(Table::parse(&format!("{a2}{b2}")).is_ok());
    }

    #[test]
    fn unknown_keys_families_and_schemas_are_refused() {
        assert!(!errors(&ONE.replace("led_count", "leds_count")).is_empty());
        assert!(
            errors(&ONE.replace("\"panel\"", "\"aux\""))
                .iter()
                .any(|e| e.contains("no family"))
        );
        assert!(
            errors(&ONE.replace("schema = 1", "schema = 2"))
                .iter()
                .any(|e| e.contains("schema 2"))
        );
    }

    fn table() -> Table {
        Table::parse(
            r#"
schema = 1
[[model]]
id = "measured-panel"
name = "Measured panel"
family = "panel"
status = "measured"
measured = { date = "2000-01-01", os = "linux" }
match = { base = 1, grip = 2 }
led_count = 3

[[model]]
id = "untested-grip"
name = "Untested grip"
family = "prime-grip"
status = "untested"
match = { base = 1, grip = 3 }
usb_product = 0x0042
led_count = 4

[[family]]
id = "older-grip"
status = "untested"
match = { grip = 9 }
"#,
        )
        .unwrap()
    }

    fn ident(base: u8, grip: u8) -> Identity {
        Identity {
            base,
            grip,
            board: 0,
            side: 0,
        }
    }

    #[test]
    fn codes_resolve_to_measured_untested_family_or_unknown() {
        let t = table();
        let cases: &[(Option<Identity>, u16, &str)] = &[
            (Some(ident(1, 2)), 0x0001, "model measured-panel"),
            (Some(ident(1, 3)), 0x0042, "model untested-grip"),
            // The product id is a second check.
            (Some(ident(1, 3)), 0x0043, "unknown"),
            (Some(ident(7, 9)), 0x0001, "family older-grip"),
            (Some(ident(1, 1)), 0x0001, "unknown"),
            // The side value is not used.
            (
                Some(Identity {
                    side: 5,
                    ..ident(1, 2)
                }),
                0x0001,
                "model measured-panel",
            ),
            // No identity read: unknown.
            (None, 0x0001, "unknown"),
        ];
        for (id, product, want) in cases {
            let got = match t.resolve(id.as_ref(), *product) {
                Resolved::Model(m) => format!("model {}", m.id),
                Resolved::Family(f) => format!("family {}", f.name()),
                Resolved::Unknown => "unknown".into(),
            };
            assert_eq!(&got, want, "{id:?} {product:04x}");
        }
        assert_eq!(
            t.model("untested-grip").map(|m| m.status),
            Some(Status::Untested)
        );
    }

    #[test]
    fn an_empty_family_rule_matches_nothing() {
        let t = Table::builtin();
        for base in [0u8, 1, 0xff] {
            for grip in [0u8, 1, 0xff] {
                assert_eq!(t.resolve(Some(&ident(base, grip)), 0), Resolved::Unknown);
            }
        }
    }
}
