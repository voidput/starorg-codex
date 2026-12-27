//! `item-facts` generator (spec item-text-data): short lines after the description of paints
//! (`Fits:`), commodities (`Illegal in:`, `Controlled:`), consumables (`Restores:`,
//! `Effects:`) and worn items (`Storage:`), each behind its own `[enhance]` switch.
//!
//! What the stock text already says is left out: the game writes a capacity and food values
//! into many descriptions, and only a different number is worth a line.

use super::format::{d1, int, line, pos};
use super::obtain::clean;
use super::profile::Profile;
use super::{Category, Claim, Engine, Payload};
use crate::model::{ConsumableFact, ItemFacts, LawFact, ObtainHints, loc_key};

/// Ships named in a `Fits:` line before the rest are only counted.
pub const MAX_FITS: usize = 12;

fn names(list: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for n in list {
        let n = clean(n);
        if !n.is_empty() && !out.contains(&n) {
            out.push(n);
        }
    }
    out
}

/// `Fits: 300i, 315p`.
fn paint_line(ships: &[String]) -> Option<String> {
    let ships = names(ships);
    let more = ships.len().saturating_sub(MAX_FITS);
    let shown = ships[..ships.len() - more].join(", ");
    match (shown.is_empty(), more) {
        (true, _) => None,
        (_, 0) => Some(format!("Fits: {shown}")),
        (_, n) => Some(format!("Fits: {shown} +{n} more")),
    }
}

/// A plain SCU amount, up to three decimals: `0.125`, `1`.
fn scu(v: f64) -> String {
    let s = format!("{v:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn law_lines(l: &LawFact) -> Vec<String> {
    let mut out = Vec::new();
    let illegal = names(&l.illegal_in);
    if !illegal.is_empty() {
        out.push(format!("Illegal in: {}", illegal.join(", ")));
    }
    for (max, places) in &l.limits {
        let places = names(places);
        if !places.is_empty() && max.is_finite() && *max >= 0.0 {
            let places = places.join(", ");
            out.push(format!("Controlled: {} SCU limit in {places}", scu(*max)));
        }
    }
    out
}

/// The number after `label` in the stock text (`NDR: 18`).
fn stated(stock: &str, label: &str) -> Option<f64> {
    let rest = stock.split_once(label)?.1.trim_start();
    let end = rest
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(rest.len());
    rest[..end].parse().ok()
}

/// `1800` -> `30 min`, `90` -> `90s`.
fn duration(seconds: f64) -> String {
    if seconds >= 60.0 && seconds % 60.0 == 0.0 {
        format!("{} min", int(seconds / 60.0))
    } else {
        format!("{}s", d1(seconds))
    }
}

fn squash(s: &str) -> String {
    s.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn consumable_lines(c: &ConsumableFact, stock: &str) -> Vec<String> {
    // The game's own `NDR:` (food) and `HEI:` (drink) are whole numbers.
    let new = |v: Option<f64>, label: &str| {
        pos(v).filter(|v| stated(stock, label).is_none_or(|s| (s - v).abs() >= 1.0))
    };
    let mut out = Vec::new();
    out.extend(
        line([
            new(c.hunger, "NDR:").map(|v| format!("Hunger {}", d1(v))),
            new(c.thirst, "HEI:").map(|v| format!("Thirst {}", d1(v))),
            pos(c.health).map(|v| format!("Health {}", d1(v))),
        ])
        .map(|s| format!("Restores: {s}")),
    );
    out.extend(line([
        pos(c.stun).map(|v| format!("Stun: {}", int(v))),
        pos(c.blood_drug).map(|v| format!("Blood drug level: +{}", d1(v))),
    ]));
    let said = stock
        .split_once("Effects:")
        .map(|(_, r)| squash(r.split("\\n").next().unwrap_or_default()))
        .unwrap_or_default();
    let effects: Vec<String> = c
        .effects
        .iter()
        .filter_map(|(name, seconds)| {
            let name = clean(name);
            match pos(*seconds) {
                _ if name.is_empty() => None,
                Some(s) => Some(format!("{name} ({})", duration(s))),
                None => (!said.contains(&squash(&name))).then_some(name),
            }
        })
        .collect();
    if !effects.is_empty() {
        out.push(format!("Effects: {}", effects.join(", ")));
    }
    out
}

/// `Storage: 10,000 µSCU`, unless the stock text gives that amount: as `10,000 µSCU`,
/// `10K µSCU`, or `10.0 µSCU`, which leaves the thousands out.
fn storage_line(micro_scu: f64, stock: &str) -> Option<String> {
    let v = pos(Some(micro_scu))?;
    let said = stock.split_once("µSCU").and_then(|(before, _)| {
        let t = before.trim_end();
        let (t, unit) = match t.strip_suffix(['k', 'K']) {
            Some(t) => (t.trim_end(), 1000.0),
            None => (t, 1.0),
        };
        let start = t
            .rfind(|c: char| !c.is_ascii_digit() && c != '.' && c != ',')
            .map_or(0, |i| i + t[i..].chars().next().map_or(1, char::len_utf8));
        t[start..]
            .replace(',', "")
            .parse::<f64>()
            .ok()
            .map(|n| n * unit)
    });
    let same = said.is_some_and(|s| (s - v).abs() < 0.5 || (s * 1000.0 - v).abs() < 0.5);
    (!same).then(|| format!("Storage: {} µSCU", int(v)))
}

fn lines(class: &str, f: &ItemFacts, p: &Profile, stock: &str) -> Vec<String> {
    let mut out = Vec::new();
    if p.paint_ships {
        out.extend(f.paint_ships.get(class).and_then(|s| paint_line(s)));
    }
    if p.law
        && let Some(l) = f.law.get(class)
    {
        out.extend(law_lines(l));
    }
    if p.consumables
        && let Some(c) = f.consumables.get(class)
    {
        out.extend(consumable_lines(c, stock));
    }
    if p.containers {
        let s = f.storage.get(class);
        out.extend(s.and_then(|v| storage_line(*v, stock)));
    }
    out
}

/// One append per description key of `hints.desc` with something to say. Variants sharing a
/// key that would say different things leave it as it is (namesake rule).
pub fn generate(en: &mut Engine, hints: &ObtainHints) {
    let claims = hints
        .desc
        .iter()
        .filter_map(|(class, key)| {
            let class = class.to_ascii_lowercase();
            let stock = en.stock.value(loc_key(key)?).unwrap_or_default();
            let text = lines(&class, &hints.facts, en.profile, stock).join("\\n");
            (!text.is_empty()).then(|| Claim {
                record: class,
                key: key.clone(),
                payload: Some(Payload::Append(format!("\\n\\n{text}"))),
                placeholder: false,
                player: true,
            })
        })
        .collect();
    en.assign(Category::ItemFacts, claims);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enhance::{Generated, generate_with, owned::NoneOwned};
    use crate::ini::StockIni;
    use crate::model::GameData;

    fn facts() -> ItemFacts {
        let v = |xs: &[&str]| xs.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        ItemFacts {
            paint_ships: [
                (
                    "paint_a".into(),
                    v(&["Test Ship", "Test Ship", "Other <Ship>"]),
                ),
                ("paint_b".into(), v(&["Test Ship"])),
                ("paint_c".into(), v(&["Other Ship"])),
            ]
            .into(),
            law: [(
                "testweed".to_string(),
                LawFact {
                    illegal_in: v(&["Testland", "Sample City"]),
                    limits: vec![(0.125, v(&["Testland"])), (1.0, vec![])],
                },
            )]
            .into(),
            consumables: [
                (
                    "food".to_string(),
                    ConsumableFact {
                        hunger: Some(18.0),
                        thirst: Some(6.0),
                        effects: vec![
                            ("Hydrating".into(), Some(1800.0)),
                            ("Hyper-Metabolic".into(), None),
                            ("Energizing".into(), None),
                        ],
                        ..Default::default()
                    },
                ),
                (
                    "pen".to_string(),
                    ConsumableFact {
                        health: Some(100.0),
                        blood_drug: Some(15.0),
                        ..Default::default()
                    },
                ),
            ]
            .into(),
            storage: [("vest".to_string(), 10_000.0), ("legs".into(), 7_500.0)].into(),
        }
    }

    const INI: &str = "paint_a_desc=A paint.\npaint_shared=Two paints.\nweed_desc=A plant.\\n\nfood_desc=NDR: 18\\nHEI: 9\\nEffects: Hyper-Metabolic\\n\\nFood.\npen_desc=A pen.\nvest_desc=Carrying Capacity: 5K µSCU\\n\\nA vest.\nlegs_desc=Carrying Capacity: 7.5 µSCU\\n\\nLegs.\n";

    fn run(p: &Profile) -> (Generated, StockIni) {
        let s = StockIni::parse(INI.as_bytes().to_vec());
        let desc = [
            ("paint_a", "@paint_a_desc"),
            ("paint_b", "@paint_shared"),
            ("paint_c", "@paint_shared"),
            ("testweed", "@weed_desc"),
            ("food", "@food_desc"),
            ("pen", "@pen_desc"),
            ("vest", "@vest_desc"),
            ("legs", "@legs_desc"),
        ];
        let h = ObtainHints {
            desc: desc.map(|(a, b)| (a.to_string(), b.to_string())).into(),
            facts: facts(),
            ..Default::default()
        };
        let g = generate_with(&GameData::default(), &s, p, &NoneOwned, None, Some(&h));
        (g, s)
    }

    fn text(g: &Generated, s: &StockIni, key: &str) -> Option<String> {
        let e = g.edits.values().find(|e| e.key == key)?;
        Some(e.value(s.value(key).unwrap_or_default()))
    }

    #[test]
    fn each_switch_adds_its_own_lines() {
        for p in [Profile::default(), Profile::minimal(), Profile::off()] {
            assert_eq!(run(&p).0.count(Category::ItemFacts), 0);
        }
        let base = Profile::off();
        let paints = Profile {
            paint_ships: true,
            ..base.clone()
        };
        let (g, s) = run(&paints);
        assert_eq!(
            text(&g, &s, "paint_a_desc").unwrap(),
            "A paint.\\n\\nFits: Test Ship, Other Ship"
        );
        // Two paints on one key that fit different ships: left as stock.
        assert_eq!(text(&g, &s, "paint_shared"), None);
        assert_eq!(g.count(Category::ItemFacts), 1);

        let law = Profile {
            law: true,
            ..base.clone()
        };
        let (g, s) = run(&law);
        assert_eq!(
            text(&g, &s, "weed_desc").unwrap(),
            "A plant.\\n\\nIllegal in: Testland, Sample City\\nControlled: 0.125 SCU limit in Testland"
        );
        assert_eq!(g.count(Category::ItemFacts), 1);

        let food = Profile {
            consumables: true,
            ..base.clone()
        };
        let (g, s) = run(&food);
        // The stock text has the hunger value and Hyper-Metabolic already.
        assert!(
            text(&g, &s, "food_desc").unwrap().ends_with(
                "Food.\\n\\nRestores: Thirst 6\\nEffects: Hydrating (30 min), Energizing"
            )
        );
        assert_eq!(
            text(&g, &s, "pen_desc").unwrap(),
            "A pen.\\n\\nRestores: Health 100\\nBlood drug level: +15"
        );

        let storage = Profile {
            containers: true,
            ..base
        };
        let (g, s) = run(&storage);
        assert!(
            text(&g, &s, "vest_desc")
                .unwrap()
                .ends_with("A vest.\\n\\nStorage: 10,000 µSCU")
        );
        assert_eq!(
            text(&g, &s, "legs_desc"),
            None,
            "the same amount, thousands left out"
        );
    }

    #[test]
    fn everything_has_them_all_and_long_ship_lists_are_cut() {
        assert_eq!(run(&Profile::everything()).0.count(Category::ItemFacts), 5);
        let many: Vec<String> = (0..15).map(|i| format!("Ship {i}")).collect();
        let l = paint_line(&many).unwrap();
        assert!(l.ends_with("Ship 11 +3 more"), "{l}");
        assert_eq!(paint_line(&[]), None);
        assert_eq!(duration(90.0), "90s");
        assert_eq!(storage_line(8_000.0, "holds 8,000 µSCU"), None);
        assert_eq!(storage_line(0.0, ""), None);
    }
}
