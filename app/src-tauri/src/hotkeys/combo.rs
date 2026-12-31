//! A key with its modifiers, as the player reads it (`Ctrl+Alt+O`), and the two other ways the
//! systems write it.

/// Keys with a name of their own: ours, the X keysym (the portal's), the web's code (the
/// global-shortcut plugin's).
const NAMED: [(&str, &str, &str); 18] = [
    ("Space", "space", "Space"),
    ("Insert", "Insert", "Insert"),
    ("Delete", "Delete", "Delete"),
    ("Home", "Home", "Home"),
    ("End", "End", "End"),
    ("PageUp", "Page_Up", "PageUp"),
    ("PageDown", "Page_Down", "PageDown"),
    ("Up", "Up", "ArrowUp"),
    ("Down", "Down", "ArrowDown"),
    ("Left", "Left", "ArrowLeft"),
    ("Right", "Right", "ArrowRight"),
    ("Pause", "Pause", "Pause"),
    ("ScrollLock", "Scroll_Lock", "ScrollLock"),
    ("Minus", "minus", "Minus"),
    ("Equal", "equal", "Equal"),
    ("Comma", "comma", "Comma"),
    ("Period", "period", "Period"),
    ("Slash", "slash", "Slash"),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Combo {
    ctrl: bool,
    alt: bool,
    shift: bool,
    logo: bool,
    key: String,
}

/// Why a text is no key for a hotkey.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BadCombo {
    Unknown,
    /// Without Ctrl, Alt or Super it would be taken from the game and from typing.
    NoModifier,
}

/// F1 to F24.
fn function_key(k: &str) -> Option<u8> {
    let n: u8 = k.strip_prefix('F')?.parse().ok()?;
    ((1..=24).contains(&n) && k == format!("F{n}")).then_some(n)
}

/// The X keysym and the web's code of our key name.
fn names(k: &str) -> Option<(String, String)> {
    if let [c] = k.as_bytes() {
        let c = *c as char;
        if c.is_ascii_uppercase() {
            return Some((c.to_ascii_lowercase().into(), format!("Key{c}")));
        }
        if c.is_ascii_digit() {
            return Some((c.into(), format!("Digit{c}")));
        }
    }
    if function_key(k).is_some() {
        return Some((k.into(), k.into()));
    }
    let n = NAMED.iter().find(|n| n.0 == k)?;
    Some((n.1.into(), n.2.into()))
}

impl Combo {
    /// Exactly the form [`Self::text`] writes, but for the order of the modifiers.
    pub fn parse(text: &str) -> Result<Self, BadCombo> {
        let mut parts: Vec<&str> = text.split('+').collect();
        let key = parts.pop().unwrap_or_default();
        names(key).ok_or(BadCombo::Unknown)?;
        let mut c = Combo {
            ctrl: false,
            alt: false,
            shift: false,
            logo: false,
            key: key.into(),
        };
        for m in parts {
            let slot = match m {
                "Ctrl" => &mut c.ctrl,
                "Alt" => &mut c.alt,
                "Shift" => &mut c.shift,
                "Super" => &mut c.logo,
                _ => return Err(BadCombo::Unknown),
            };
            if std::mem::replace(slot, true) {
                return Err(BadCombo::Unknown);
            }
        }
        // F13 to F24, Pause and Scroll Lock: keys of a pad or a macro, bound to nothing in the game.
        let spare =
            function_key(key).is_some_and(|n| n > 12) || ["Pause", "ScrollLock"].contains(&key);
        if !(c.ctrl || c.alt || c.logo || spare) {
            return Err(BadCombo::NoModifier);
        }
        Ok(c)
    }

    fn joined(&self, names: [&str; 4], key: &str) -> String {
        [self.ctrl, self.alt, self.shift, self.logo]
            .into_iter()
            .zip(names)
            .filter_map(|(on, n)| on.then_some(n))
            .chain([key])
            .collect::<Vec<_>>()
            .join("+")
    }

    pub fn text(&self) -> String {
        self.joined(["Ctrl", "Alt", "Shift", "Super"], &self.key)
    }

    /// The shortcuts XDG specification's form, for the portal's `preferred_trigger`.
    pub fn trigger(&self) -> String {
        let (sym, _) = names(&self.key).expect("parsed");
        self.joined(["CTRL", "ALT", "SHIFT", "LOGO"], &sym)
    }

    /// The global-shortcut plugin's form.
    pub fn accelerator(&self) -> String {
        let (_, code) = names(&self.key).expect("parsed");
        self.joined(["Control", "Alt", "Shift", "Super"], &code)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_combo_reads_back_and_has_both_system_forms() {
        for (text, trigger, accel) in [
            ("Ctrl+Alt+O", "CTRL+ALT+o", "Control+Alt+KeyO"),
            ("Ctrl+Shift+7", "CTRL+SHIFT+7", "Control+Shift+Digit7"),
            ("Super+PageUp", "LOGO+Page_Up", "Super+PageUp"),
            ("Alt+F4", "ALT+F4", "Alt+F4"),
            ("F13", "F13", "F13"),
            ("Pause", "Pause", "Pause"),
        ] {
            let c = Combo::parse(text).unwrap();
            assert_eq!(
                (c.text(), c.trigger(), c.accelerator()),
                (text.into(), trigger.into(), accel.into())
            );
        }
        assert_eq!(Combo::parse("Alt+Ctrl+O").unwrap().text(), "Ctrl+Alt+O");
    }

    #[test]
    fn a_key_the_game_or_typing_needs_is_refused() {
        for t in ["O", "Shift+O", "F1", "F12", "Space", "Shift+F5"] {
            assert_eq!(Combo::parse(t), Err(BadCombo::NoModifier), "{t}");
        }
        for t in [
            "",
            "Ctrl",
            "Ctrl+",
            "Ctrl+o",
            "Ctrl+Ctrl+O",
            "Ctrl+F25",
            "Ctrl+F01",
            "Meta+O",
            "Ctrl+é",
            "Ctrl + O",
        ] {
            assert_eq!(Combo::parse(t), Err(BadCombo::Unknown), "{t}");
        }
    }

    /// The plugin knows every key we offer.
    #[cfg(any(windows, target_os = "linux"))]
    #[test]
    fn the_plugin_reads_every_key() {
        use tauri_plugin_global_shortcut::Shortcut;
        let one = ('A'..='Z').chain('0'..='9').map(String::from);
        let f = (1..=24).map(|n| format!("F{n}"));
        for k in one.chain(f).chain(NAMED.iter().map(|n| n.0.to_owned())) {
            let a = Combo::parse(&format!("Ctrl+{k}")).unwrap().accelerator();
            assert!(a.parse::<Shortcut>().is_ok(), "{a}");
        }
    }
}
