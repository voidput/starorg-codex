//! Nearest colour (spec section 7): a stored colour is 8 bits a channel whatever the device;
//! at render time each channel goes to the nearest step the output can show. A colour that is
//! not black never maps to all-zero: the brightest channel is raised one step (with any channel
//! tied with it), so "dim red" does not turn into "off" and a dim grey stays grey.

use starorg_devices::{ColourDepth, OutputState, Rgb8};

/// The nearest of `levels` (sorted, lowest first; ties go to the lower step). Returns the step.
fn nearest(levels: &[u8], v: u8) -> usize {
    let mut best = 0;
    for (i, l) in levels.iter().enumerate() {
        if v.abs_diff(*l) < v.abs_diff(levels[best]) {
            best = i;
        }
    }
    best
}

/// `n` evenly spaced steps from 0 to 255.
fn even(n: u16) -> Vec<u8> {
    let n = n.max(2);
    (0..n)
        .map(|i| ((u32::from(i) * 255 + u32::from(n - 1) / 2) / u32::from(n - 1)) as u8)
        .collect()
}

/// What an indicator of this depth shows for a wanted colour.
pub fn map(depth: &ColourDepth, c: Rgb8) -> OutputState {
    if c.is_black() {
        return OutputState::Off;
    }
    match depth {
        ColourDepth::OnOff => OutputState::Colour(Rgb8::new(255, 255, 255)),
        ColourDepth::Brightness { levels } => {
            let steps = even(*levels);
            let mut i = nearest(&steps, c.r.max(c.g).max(c.b));
            if i == 0 {
                i = 1.min(steps.len() - 1);
            }
            let v = steps[i];
            OutputState::Colour(Rgb8::new(v, v, v))
        }
        ColourDepth::Rgb { levels, .. } => {
            let levels: Vec<u8> = if levels.len() >= 2 {
                let mut l = levels.clone();
                l.sort_unstable();
                l.dedup();
                l
            } else {
                vec![0, 255]
            };
            let mut idx = [
                nearest(&levels, c.r),
                nearest(&levels, c.g),
                nearest(&levels, c.b),
            ];
            if idx.iter().all(|i| levels[*i] == 0) {
                // The brightest channel goes up one step; channels tied with it go too, so a
                // dim grey stays grey.
                let ch = [c.r, c.g, c.b];
                let top = c.r.max(c.g).max(c.b);
                let zero = levels.iter().position(|l| *l == 0).unwrap_or(0);
                for i in 0..3 {
                    if ch[i] == top {
                        idx[i] = (zero + 1).min(levels.len() - 1);
                    }
                }
            }
            OutputState::Colour(Rgb8::new(levels[idx[0]], levels[idx[1]], levels[idx[2]]))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TWO_BIT: [u8; 4] = [0, 85, 170, 255];

    fn rgb2() -> ColourDepth {
        ColourDepth::Rgb {
            bits: 2,
            levels: TWO_BIT.to_vec(),
        }
    }

    #[test]
    fn every_two_bit_colour_maps_to_itself() {
        for r in TWO_BIT {
            for g in TWO_BIT {
                for b in TWO_BIT {
                    let c = Rgb8::new(r, g, b);
                    let want = if c.is_black() {
                        OutputState::Off
                    } else {
                        OutputState::Colour(c)
                    };
                    assert_eq!(map(&rgb2(), c), want, "{c}");
                }
            }
        }
    }

    #[test]
    fn dim_colours_never_go_dark_and_other_depths_map_sensibly() {
        assert_eq!(
            map(&rgb2(), Rgb8::new(30, 0, 0)),
            OutputState::Colour(Rgb8::new(85, 0, 0))
        );
        assert_eq!(
            map(&rgb2(), Rgb8::new(10, 20, 20)),
            OutputState::Colour(Rgb8::new(0, 85, 85))
        );
        assert_eq!(
            map(&rgb2(), Rgb8::new(20, 20, 20)),
            OutputState::Colour(Rgb8::new(85, 85, 85))
        );
        assert_eq!(map(&rgb2(), Rgb8::BLACK), OutputState::Off);
        assert_eq!(
            map(&ColourDepth::OnOff, Rgb8::new(1, 0, 0)),
            OutputState::Colour(Rgb8::new(255, 255, 255))
        );
        assert_eq!(
            map(&ColourDepth::Brightness { levels: 3 }, Rgb8::new(10, 0, 0)),
            OutputState::Colour(Rgb8::new(128, 128, 128))
        );
        assert_eq!(even(4), TWO_BIT);
    }
}
