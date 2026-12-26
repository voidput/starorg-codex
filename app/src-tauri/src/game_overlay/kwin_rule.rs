//! The second way over a fullscreen game, for KDE Plasma without gtk-layer-shell: a window rule.
//!
//! A Wayland client cannot place its window or keep it on top, and KWin lifts a focused
//! fullscreen window (the game) to its Active layer, over "keep above". A rule that forces the
//! Overlay layer is what gets over it. The keys, and the fact that KWin (Plasma 6) applies only
//! the rules named in `[General]` `Order`, come from GameHail's `scripts/install-kwin-rule.sh`
//! (MIT, same author).
//!
//! This changes a file of the player's desktop, so nothing here runs by itself: [`install`] and
//! [`remove`] are for the player's own button. Only the group [`GROUP`] and its entry in `Order`
//! are touched; every other line stays as it is, and [`remove`] takes both away again.
//! [`update`] moves a rule that is installed and never makes one.

use std::path::{Path, PathBuf};
use std::time::Duration;

use super::{Area, TITLE};

/// The rule's group in `kwinrulesrc`, and its name in `Order`.
pub const GROUP: &str = "starorg-codex-overlay";
const GENERAL: &str = "General";
const ORDER: &str = "Order";
/// KWin answers a reconfigure at once and reads its rules 200 ms later (6.8).
pub const READ_AGAIN: Duration = Duration::from_millis(600);
/// Far more than any real rules file.
const MAX_BYTES: u64 = 4 << 20;

#[derive(Debug, thiserror::Error)]
pub enum RuleError {
    #[error("there is no KWin rules file to use: neither XDG_CONFIG_HOME nor HOME is set")]
    NoHome,
    #[error("the KWin rules file cannot be read or written: {0}")]
    Io(#[from] std::io::Error),
    #[error("the KWin rules file is locked by the system's settings")]
    Locked,
    #[error("the rule is saved, but KWin did not read it: {0}")]
    Kwin(String),
}

/// Where KWin reads its rules: `$XDG_CONFIG_HOME/kwinrulesrc`, else `~/.config/kwinrulesrc`.
pub fn rules_file() -> Result<PathBuf, RuleError> {
    let var = |k| std::env::var_os(k).map(PathBuf::from);
    var("XDG_CONFIG_HOME")
        .filter(|p| p.is_absolute())
        .or_else(|| {
            var("HOME")
                .filter(|p| p.is_absolute())
                .map(|h| h.join(".config"))
        })
        .map(|d| d.join("kwinrulesrc"))
        .ok_or(RuleError::NoHome)
}

/// The rule for a window at `area` (logical px over all monitors). `2` is "force". `keys`: it may
/// have the keyboard, only ever while the player arranges it on screen.
///
/// Only keys KWin 6.8 takes as they are: one it converts (`noborder`) makes it write the whole
/// file again. It also does that, on any reconfigure and without us, when the file holds a rule
/// that forces nothing, and drops that rule.
fn lines(area: Area, keys: bool) -> Vec<String> {
    let forced = [
        ("layer", "overlay".to_owned()),
        ("above", "true".to_owned()),
        // Never take the keyboard away from the game.
        ("acceptfocus", keys.to_string()),
        ("skiptaskbar", "true".to_owned()),
        ("skipswitcher", "true".to_owned()),
        ("skippager", "true".to_owned()),
        // None named means all of them.
        ("desktops", String::new()),
        ("position", format!("{},{}", area.x, area.y)),
        ("size", format!("{},{}", area.width, area.height)),
    ];
    let mut out = vec![
        "Description=StarOrg Codex game overlay (made by StarOrg Codex)".to_owned(),
        format!("title={TITLE}"),
        "titlematch=1".to_owned(),
    ];
    for (key, value) in forced {
        out.push(format!("{key}={value}"));
        out.push(format!("{key}rule=2"));
    }
    out
}

/// The group a line opens: `[name]`. KConfig's nested groups (`[a][b]`) keep their whole text.
fn header(line: &str) -> Option<&str> {
    line.trim().strip_prefix('[')?.strip_suffix(']')
}

/// A KConfig key marked immutable (`[$i]`) on `line`.
fn immutable(line: &str) -> bool {
    line.split('=').next().unwrap_or(line).contains("[$i]")
}

/// The rules file as lines, without our group and our entry in `Order`.
struct Rules {
    lines: Vec<String>,
}

impl Rules {
    fn parse(text: &str) -> Result<Self, RuleError> {
        let mut lines = Vec::new();
        let mut group = String::new();
        for line in text.lines() {
            // `[$i]` alone locks the file, after a group's name that group.
            if immutable(line)
                && (header(line).is_some_and(|h| h == "$i" || h.starts_with(GENERAL))
                    || (group == GENERAL && line.starts_with(ORDER)))
            {
                return Err(RuleError::Locked);
            }
            if let Some(h) = header(line) {
                group = h.to_owned();
            }
            if group != GROUP {
                lines.push(line.to_owned());
            }
        }
        Ok(Self { lines })
    }

    /// The lines of `[General]` after its header.
    fn general(&self) -> Option<std::ops::Range<usize>> {
        let start = self.lines.iter().position(|l| header(l) == Some(GENERAL))? + 1;
        let len = self.lines[start..]
            .iter()
            .position(|l| header(l).is_some())
            .unwrap_or(self.lines.len() - start);
        Some(start..start + len)
    }

    fn order_line(&self) -> Option<usize> {
        self.general()?.find(|&i| {
            self.lines[i]
                .split_once('=')
                .is_some_and(|(k, _)| k.trim() == ORDER)
        })
    }

    fn order(&self) -> Vec<String> {
        self.order_line()
            .and_then(|i| self.lines[i].split_once('='))
            .map(|(_, v)| {
                v.split(',')
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Write `order` back; an empty one takes the key away, and `[General]` with it when that
    /// held nothing else.
    fn set_order(&mut self, order: &[String]) {
        let line = format!("{ORDER}={}", order.join(","));
        match (self.order_line(), self.general()) {
            (Some(i), _) if !order.is_empty() => self.lines[i] = line,
            (Some(i), _) => {
                self.lines.remove(i);
                if let Some(g) = self.general()
                    && self.lines[g.clone()].iter().all(|l| l.trim().is_empty())
                {
                    self.lines.drain(g.start - 1..g.end);
                }
            }
            (None, _) if order.is_empty() => {}
            (None, Some(g)) => self.lines.insert(g.start, line),
            (None, None) => {
                self.blank_before_end();
                self.lines.push(format!("[{GENERAL}]"));
                self.lines.push(line);
            }
        }
    }

    fn blank_before_end(&mut self) {
        if self.lines.last().is_some_and(|l| !l.trim().is_empty()) {
            self.lines.push(String::new());
        }
    }

    fn text(mut self) -> String {
        while self.lines.last().is_some_and(|l| l.trim().is_empty()) {
            self.lines.pop();
        }
        if self.lines.is_empty() {
            return String::new();
        }
        self.lines.join("\n") + "\n"
    }
}

/// `text` with our rule for a window at `area`, in place of an older one.
pub fn with_rule(text: &str, area: Area, keys: bool) -> Result<String, RuleError> {
    let mut rules = Rules::parse(text)?;
    let mut order = rules.order();
    if !order.iter().any(|r| r == GROUP) {
        order.push(GROUP.to_owned());
    }
    rules.set_order(&order);
    rules.blank_before_end();
    rules.lines.push(format!("[{GROUP}]"));
    rules.lines.extend(lines(area, keys));
    Ok(rules.text())
}

/// `text` without our rule.
pub fn without_rule(text: &str) -> Result<String, RuleError> {
    let mut rules = Rules::parse(text)?;
    let order = rules.order();
    let rest: Vec<String> = order.iter().filter(|r| *r != GROUP).cloned().collect();
    if rest.len() != order.len() {
        rules.set_order(&rest);
    }
    Ok(rules.text())
}

/// `text` with our rule, if there, letting no key in. Nothing else changes.
fn without_keys(text: &str) -> String {
    let mut ours = false;
    text.split_inclusive('\n')
        .map(|line| {
            if let Some(h) = header(line) {
                ours = h == GROUP;
            }
            if ours && line.trim_end() == "acceptfocus=true" {
                line.replace("true", "false")
            } else {
                line.to_owned()
            }
        })
        .collect()
}

/// Whether `text` holds our rule and KWin would apply it.
pub fn has_rule(text: &str) -> bool {
    text.lines().any(|l| header(l) == Some(GROUP))
        && Rules::parse(text).is_ok_and(|r| r.order().iter().any(|o| o == GROUP))
}

fn read(file: &Path) -> Result<String, RuleError> {
    let bytes = starorg_core::fsutil::read_limited(file, MAX_BYTES)?.unwrap_or_default();
    String::from_utf8(bytes).map_err(|e| RuleError::Io(std::io::Error::other(e)))
}

/// Write `new` when it differs from `old`; true when it was written.
fn write(file: &Path, old: &str, new: &str) -> Result<bool, RuleError> {
    if old == new {
        return Ok(false);
    }
    // A link (a dotfiles folder) stays a link: the file behind it is written.
    let target = std::fs::canonicalize(file).unwrap_or_else(|_| file.to_owned());
    starorg_core::fsutil::write_atomic(&target, new.as_bytes())?;
    Ok(true)
}

/// Whether the player installed the rule. A file that cannot be read has none.
pub fn installed(file: &Path) -> bool {
    read(file).is_ok_and(|t| has_rule(&t))
}

/// The player's own button: add the rule for a window at `area` and have KWin read its rules.
pub fn install(file: &Path, area: Area) -> Result<(), RuleError> {
    let old = read(file)?;
    if write(file, &old, &with_rule(&old, area, false)?)? {
        reconfigure()?;
    }
    Ok(())
}

/// Move the rule to `area`, with or without `keys`. False, with nothing written, when it is not installed.
pub fn update(file: &Path, area: Area, keys: bool) -> Result<bool, RuleError> {
    let old = read(file)?;
    if !has_rule(&old) {
        return Ok(false);
    }
    if write(file, &old, &with_rule(&old, area, keys)?)? {
        reconfigure()?;
        // Shown while the rule in force still lets it have the keyboard, KWin would give it the
        // focus, and leave it there: the game would hear no key.
        if !keys && without_keys(&old) != old {
            std::thread::sleep(READ_AGAIN);
        }
    }
    Ok(true)
}

/// Arranging is over: shut the keys out again, wherever the window is. True: KWin was told, and
/// has read it [`READ_AGAIN`] from now.
pub fn shut_keys(file: &Path) -> Result<bool, RuleError> {
    let old = read(file)?;
    let changed = write(file, &old, &without_keys(&old))?;
    if changed {
        reconfigure()?;
    }
    Ok(changed)
}

/// Undo [`install`].
pub fn remove(file: &Path) -> Result<(), RuleError> {
    let old = read(file)?;
    if !old.contains(GROUP) {
        return Ok(());
    }
    if write(file, &old, &without_rule(&old)?)? {
        reconfigure()?;
    }
    Ok(())
}

/// Have KWin read its settings again, over the session bus.
fn reconfigure() -> Result<(), RuleError> {
    let kwin = |e: dbus::Error| RuleError::Kwin(e.message().unwrap_or("no answer").to_owned());
    let bus = dbus::blocking::Connection::new_session().map_err(kwin)?;
    bus.with_proxy("org.kde.KWin", "/KWin", Duration::from_secs(2))
        .method_call::<(), _, _, _>("org.kde.KWin", "reconfigure", ())
        .map_err(kwin)
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Area = Area {
        x: 1920,
        y: 0,
        width: 3277,
        height: 1382,
    };
    const OTHERS: &str = "\
[General]
Order=some-rule,another
count=2

[another]
Description=Another
title=x

[some-rule]
Description=Mine
wmclass=mpv
";

    #[test]
    fn the_rule_is_added_after_the_players_own() {
        let t = with_rule(OTHERS, AREA, false).unwrap();
        assert!(has_rule(&t) && !has_rule(OTHERS));
        assert!(t.contains("Order=some-rule,another,starorg-codex-overlay\ncount=2\n"));
        assert!(t.starts_with("[General]\n"));
        // Everything the player had is there, in the same order.
        assert!(t.contains(OTHERS.split_once("count=2").unwrap().1));
        for line in [
            "layer=overlay",
            "layerrule=2",
            "acceptfocus=false",
            "acceptfocusrule=2",
            "desktops=",
            "desktopsrule=2",
            "position=1920,0",
            "size=3277,1382",
        ] {
            assert!(t.lines().any(|l| l == line), "{line}");
        }
    }

    #[test]
    fn no_key_makes_kwin_rewrite_the_file() {
        assert!(!with_rule("", AREA, false).unwrap().contains("noborder"));
    }

    #[test]
    fn removing_gives_the_file_back_as_it_was() {
        for before in [OTHERS, "", "[$Version]\nupdate_info=x\n"] {
            let t = with_rule(before, AREA, false).unwrap();
            assert_eq!(without_rule(&t).unwrap(), before);
            assert_eq!(without_rule(before).unwrap(), before);
        }
    }

    #[test]
    fn adding_twice_moves_the_one_rule() {
        let once = with_rule(OTHERS, AREA, false).unwrap();
        assert_eq!(with_rule(&once, AREA, false).unwrap(), once);
        let moved = with_rule(&once, Area { x: 0, ..AREA }, false).unwrap();
        assert_eq!(moved.matches("[starorg-codex-overlay]").count(), 1);
        assert!(moved.contains("position=0,0") && !moved.contains("position=1920,0"));
    }

    #[test]
    fn keys_are_let_in_and_shut_out_again_by_one_line() {
        let shut = with_rule(OTHERS, AREA, false).unwrap();
        let open = with_rule(&shut, AREA, true).unwrap();
        assert_eq!(open, shut.replace("acceptfocus=false", "acceptfocus=true"));
        assert_eq!(with_rule(&open, AREA, false).unwrap(), shut);
        assert_eq!(without_keys(&open), shut);
        assert_eq!(without_keys(&shut), shut);
    }

    /// Only our group, and no rule is made.
    #[test]
    fn shutting_the_keys_out_touches_no_rule_of_the_player() {
        let own = OTHERS.replace("wmclass=mpv", "acceptfocus=true");
        assert_eq!(without_keys(&own), own);
        let open = with_rule(&own, AREA, true).unwrap() + "\n[last]\nacceptfocus=true";
        assert_eq!(without_keys(&open).matches("acceptfocus=true").count(), 2);
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("kwinrulesrc");
        assert!(!shut_keys(&file).unwrap() && !file.exists());
        std::fs::write(&file, &own).unwrap();
        assert!(!shut_keys(&file).unwrap());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), own);
    }

    #[test]
    fn a_rule_kwin_does_not_apply_is_not_installed() {
        assert!(!has_rule("[starorg-codex-overlay]\nlayer=overlay\n"));
        assert!(!has_rule("[General]\nOrder=starorg-codex-overlay\n"));
    }

    #[test]
    fn a_file_locked_by_the_system_is_left_alone() {
        for locked in [
            "[$i]\n[General]\nOrder=a\n",
            "[General][$i]\nOrder=a\n",
            "[General]\nOrder[$i]=a\n",
        ] {
            assert!(
                matches!(with_rule(locked, AREA, false), Err(RuleError::Locked)),
                "{locked}"
            );
        }
    }

    #[test]
    fn update_never_makes_a_rule() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("kwinrulesrc");
        assert!(!update(&file, AREA, false).unwrap());
        assert!(!file.exists());
        std::fs::write(&file, OTHERS).unwrap();
        assert!(!update(&file, AREA, false).unwrap());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), OTHERS);
        assert!(!installed(&file));
    }

    #[test]
    fn a_linked_file_stays_a_link() {
        let dir = tempfile::tempdir().unwrap();
        let (real, link) = (dir.path().join("dotfiles-rules"), dir.path().join("rc"));
        std::fs::write(&real, OTHERS).unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let new = with_rule(OTHERS, AREA, false).unwrap();
        assert!(write(&link, OTHERS, &new).unwrap());
        assert!(link.is_symlink());
        assert_eq!(std::fs::read_to_string(&real).unwrap(), new);
        assert!(!write(&link, &new, &new).unwrap());
    }
}
