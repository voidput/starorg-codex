//! Output and input kinds, the descriptor a driver gives, and the state the engine asks an
//! output to show (spec section 3).

use std::fmt;
use std::str::FromStr;

/// Longest output or input id.
pub const MAX_OUTPUT_ID: usize = 32;
/// Most outputs one descriptor may list.
pub const MAX_OUTPUTS: usize = 256;

/// An output's id, stable for a model: from the driver's table (for an LED, its address),
/// never from a position on the screen. `a-z`, `0-9`, `.`, `_`, `-`; 1 to 32 bytes.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct OutputId(String);

impl OutputId {
    pub fn new(id: &str) -> Option<OutputId> {
        let ok = !id.is_empty()
            && id.len() <= MAX_OUTPUT_ID
            && id
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b));
        ok.then(|| OutputId(id.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for OutputId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A colour, 8 bits a channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Rgb8 {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb8 {
    pub const BLACK: Rgb8 = Rgb8::new(0, 0, 0);

    pub const fn new(r: u8, g: u8, b: u8) -> Rgb8 {
        Rgb8 { r, g, b }
    }

    pub const fn is_black(self) -> bool {
        self.r == 0 && self.g == 0 && self.b == 0
    }
}

impl fmt::Display for Rgb8 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }
}

impl FromStr for Rgb8 {
    type Err = ();

    /// `#rrggbb`, hex digits in either case.
    fn from_str(s: &str) -> Result<Rgb8, ()> {
        let hex = s.strip_prefix('#').ok_or(())?;
        if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(());
        }
        let ch = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).map_err(|_| ());
        Ok(Rgb8::new(ch(0)?, ch(2)?, ch(4)?))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ColourDepth {
    OnOff,
    Brightness {
        levels: u16,
    },
    /// `bits` per channel; `levels` are the nominal 0..=255 values of each step, as measured,
    /// lowest first.
    Rgb {
        bits: u8,
        levels: Vec<u8>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OutputKind {
    /// One LED.
    Indicator {
        colour: ColourDepth,
    },
    /// A bar or gauge.
    Level {
        steps: u16,
    },
    Text {
        chars: u8,
    },
    /// Declared; not bindable in P3.
    Image {
        width: u16,
        height: u16,
    },
    /// Declared; not bindable in P3.
    Haptic,
}

/// Declared now, read in P4.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputKind {
    Button,
    Encoder,
    Axis,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Output {
    pub id: OutputId,
    pub kind: OutputKind,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Input {
    pub id: OutputId,
    pub kind: InputKind,
    pub label: String,
}

/// A named group of output ids, in display order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub name: String,
    pub outputs: Vec<OutputId>,
}

/// What a device has, from the driver's own table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Descriptor {
    /// The driver's model name; "untested" families say so.
    pub model: String,
    pub outputs: Vec<Output>,
    /// Empty until P4.
    pub inputs: Vec<Input>,
    pub layout: Vec<Group>,
    /// False: LEDs are shown by address, positions unknown.
    pub mapped: bool,
}

impl Descriptor {
    /// Unique output ids, at most [`MAX_OUTPUTS`], and every layout entry names an output.
    /// The registry refuses a descriptor that fails this (a driver bug).
    pub fn check(&self) -> Result<(), String> {
        if self.outputs.len() > MAX_OUTPUTS {
            return Err(format!("more than {MAX_OUTPUTS} outputs"));
        }
        let mut seen = std::collections::BTreeSet::new();
        for o in &self.outputs {
            if !seen.insert(&o.id) {
                return Err(format!("output {} listed twice", o.id));
            }
        }
        for g in &self.layout {
            if let Some(o) = g.outputs.iter().find(|o| !seen.contains(o)) {
                return Err(format!("group {} names no output {o}", g.name));
            }
        }
        Ok(())
    }

    pub fn output(&self, id: &OutputId) -> Option<&Output> {
        self.outputs.iter().find(|o| &o.id == id)
    }
}

/// What the engine asks one output to show.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum OutputState {
    /// Not ours: the device shows its own colour. An unbound output is always this.
    #[default]
    Release,
    /// Ours, dark.
    Off,
    /// Already mapped to a colour the output can show.
    Colour(Rgb8),
    Level(u16),
    Text(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_ids_and_colours_parse_strictly() {
        assert!(OutputId::new("led.4").is_some());
        for bad in ["", "LED", "led 4", "led/4", &"x".repeat(33)] {
            assert!(OutputId::new(bad).is_none(), "{bad:?}");
        }
        assert_eq!("#ff8000".parse::<Rgb8>(), Ok(Rgb8::new(255, 128, 0)));
        assert_eq!("#FF8000".parse::<Rgb8>(), Ok(Rgb8::new(255, 128, 0)));
        assert_eq!(Rgb8::new(255, 128, 0).to_string(), "#ff8000");
        for bad in ["ff8000", "#ff80", "#ff800g", "#ff80000"] {
            assert!(bad.parse::<Rgb8>().is_err(), "{bad:?}");
        }
    }

    #[test]
    fn a_descriptor_with_twice_an_id_or_a_stray_group_entry_fails_its_check() {
        let led = |i: &str| Output {
            id: OutputId::new(i).unwrap(),
            kind: OutputKind::Indicator {
                colour: ColourDepth::OnOff,
            },
            label: i.into(),
        };
        let mut d = Descriptor {
            model: "Test".into(),
            outputs: vec![led("a"), led("b")],
            inputs: vec![],
            layout: vec![Group {
                name: "G".into(),
                outputs: vec![OutputId::new("a").unwrap()],
            }],
            mapped: true,
        };
        assert!(d.check().is_ok());
        d.layout[0].outputs.push(OutputId::new("c").unwrap());
        assert!(d.check().is_err());
        d.layout.clear();
        d.outputs.push(led("a"));
        assert!(d.check().is_err());
    }
}
