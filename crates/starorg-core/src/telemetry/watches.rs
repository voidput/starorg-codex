//! Game log watches: up to [`WATCHES`] patterns the user wrote, matched against each line of
//! `Game.log` while it is read (`starorg_telemetry::gamelog::watch`). Kept in `config.toml`
//! `[experimental] telemetry_log_watches` on this computer only: never in a design, a pack, the
//! diagnostics or anything the app serves.

use serde::{Deserialize, Serialize};

use super::TABLE;
use crate::config::Config;

/// Watches at most; a watch is known by its slot, 1 to this.
pub const WATCHES: usize = 8;
/// Characters of a pattern besides `*`, at least and (with `*`) at most.
pub const PATTERN_MIN: usize = 4;
pub const PATTERN_MAX: usize = 200;
pub const NAME_MAX: usize = 40;
/// "Active for" seconds.
pub const ACTIVE_MAX_S: u32 = 3600;
pub const ACTIVE_DEFAULT_S: u32 = 10;

const KEY: &str = "telemetry_log_watches";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogWatch {
    /// 1 to [`WATCHES`]: the signals `game.log.watch<slot>`.
    pub slot: u8,
    pub name: String,
    /// Plain text; `*` stands for anything within the line. Upper and lower case differ.
    pub pattern: String,
    /// How long the watch stays active after a match.
    pub active_s: u32,
}

/// Why a pattern cannot be used, in words for the user.
pub fn check_pattern(p: &str) -> Result<(), String> {
    if p.chars().any(char::is_control) {
        return Err("The pattern is one line of plain text.".into());
    }
    if p.chars().count() > PATTERN_MAX {
        return Err(format!("The pattern is {PATTERN_MAX} characters at most."));
    }
    let fixed = p
        .chars()
        .filter(|c| *c != '*' && !c.is_whitespace())
        .count();
    if fixed < PATTERN_MIN {
        return Err(format!(
            "The pattern needs at least {PATTERN_MIN} characters besides * and spaces."
        ));
    }
    Ok(())
}

impl LogWatch {
    /// Trimmed and checked; why not, in words for the user.
    pub fn checked(mut self) -> Result<LogWatch, String> {
        self.name = self.name.trim().to_owned();
        self.pattern = self.pattern.trim().to_owned();
        if !(1..=WATCHES as u8).contains(&self.slot) {
            return Err(format!("A watch is number 1 to {WATCHES}."));
        }
        if self.name.is_empty()
            || self.name.chars().count() > NAME_MAX
            || self.name.chars().any(char::is_control)
        {
            return Err(format!(
                "Give the watch a name of 1 to {NAME_MAX} characters."
            ));
        }
        if !(1..=ACTIVE_MAX_S).contains(&self.active_s) {
            return Err(format!("\"Active for\" is 1 to {ACTIVE_MAX_S} seconds."));
        }
        check_pattern(&self.pattern)?;
        Ok(self)
    }
}

/// The saved watches by slot. An entry that does not pass [`LogWatch::checked`] (changed by
/// hand) is left out; so is a second one for a slot.
pub fn log_watches(cfg: &Config) -> Vec<LogWatch> {
    let list = cfg
        .extra
        .get(TABLE)
        .and_then(|t| t.get(KEY))
        .and_then(|v| v.as_array());
    let mut out: Vec<LogWatch> = Vec::new();
    for v in list.into_iter().flatten() {
        if let Ok(w) = v.clone().try_into::<LogWatch>()
            && let Ok(w) = w.checked()
            && out.iter().all(|o| o.slot != w.slot)
        {
            out.push(w);
        }
    }
    out.sort_by_key(|w| w.slot);
    out
}

/// Save them (none: the key goes). The caller saves the config.
pub fn set_log_watches(cfg: &mut Config, watches: &[LogWatch]) {
    let entry = cfg
        .extra
        .entry(TABLE)
        .or_insert_with(|| toml::Value::Table(toml::Table::new()));
    if !entry.is_table() {
        *entry = toml::Value::Table(toml::Table::new());
    }
    let t = entry.as_table_mut().expect("made a table above");
    let list: Vec<toml::Value> = watches
        .iter()
        .filter_map(|w| toml::Value::try_from(w).ok())
        .collect();
    if list.is_empty() {
        t.remove(KEY);
    } else {
        t.insert(KEY.into(), toml::Value::Array(list));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(slot: u8, pattern: &str) -> LogWatch {
        LogWatch {
            slot,
            name: "Doors".into(),
            pattern: pattern.into(),
            active_s: 10,
        }
    }

    #[test]
    fn a_watch_is_checked() {
        assert_eq!(
            w(1, "  <Door> * open ").checked().unwrap().pattern,
            "<Door> * open"
        );
        for bad in ["", "***", "a*b*c", "a b c", "ab\ncd", &"x".repeat(201)] {
            assert!(w(1, bad).checked().is_err(), "{bad:?}");
        }
        assert!(w(1, &"x".repeat(200)).checked().is_ok());
        assert!(w(0, "door").checked().is_err());
        assert!(w(9, "door").checked().is_err());
        for (name, active_s) in [("", 5), ("a", 0), ("a", 3601), (&*"n".repeat(41), 5)] {
            let x = LogWatch {
                name: name.into(),
                active_s,
                ..w(1, "door")
            };
            assert!(x.checked().is_err());
        }
    }

    #[test]
    fn they_round_trip_and_a_broken_entry_is_left_out() {
        let mut cfg = Config::default();
        assert!(log_watches(&cfg).is_empty());
        let both = vec![w(2, "door open"), w(5, "hangar *")];
        set_log_watches(&mut cfg, &both);
        assert_eq!(log_watches(&cfg), both);
        let list = cfg.extra[TABLE][KEY].as_array().unwrap().clone();
        let mut more = list.clone();
        more.push(list[0].clone());
        more.push(toml::Value::String("x".into()));
        more.push(toml::Value::try_from(w(6, "ab")).unwrap());
        cfg.extra[TABLE].as_table_mut().unwrap()[KEY] = toml::Value::Array(more);
        assert_eq!(log_watches(&cfg), both);
        set_log_watches(&mut cfg, &[]);
        assert!(cfg.extra[TABLE].get(KEY).is_none());
    }
}
