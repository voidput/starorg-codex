//! The desktop's main monitor, and how many pixels each monitor really has.
//!
//! GDK has no primary monitor under Wayland, and it counts a fractional scale as the next whole
//! one, so a 5120x2160 monitor at 1.25 reads as 8192x3456. The compositor knows both: KDE's order
//! of outputs (`kde_output_order_v1`, the first is the primary) and each output's mode. They are
//! asked over a short connection of our own to the Wayland socket ([`wayland`]): no window, no
//! process, a few milliseconds. Where nobody names a primary, [`choose`] takes the largest
//! landscape monitor, never just the first in the list.

use crate::game_overlay::Area;
use tauri::Runtime;

/// One output as the compositor describes it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Output {
    /// The connector (`DP-2`).
    pub name: String,
    /// Its corner in logical px, as GDK counts it.
    pub at: (i32, i32),
    /// The picture sent to it, turned as the monitor is; `None` when not told.
    pub pixels: Option<(u32, u32)>,
}

/// What the compositor said.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Told {
    pub outputs: Vec<Output>,
    /// Connectors, the primary first; empty where the compositor has no such order.
    pub order: Vec<String>,
}

/// The monitors now.
pub struct Monitors {
    pub list: Vec<tauri::Monitor>,
    /// The main one, an index into `list`; `None` only without monitors.
    pub main: Option<usize>,
    /// Each one's real pixels, as `list`.
    pub pixels: Vec<(u32, u32)>,
}

pub fn now<R: Runtime>(app: &tauri::AppHandle<R>) -> Monitors {
    let list = app.available_monitors().unwrap_or_default();
    let named = app.primary_monitor().ok().flatten().and_then(|p| {
        list.iter()
            .position(|m| m.position() == p.position() && m.size() == p.size())
    });
    let areas: Vec<Area> = list.iter().map(Area::of).collect();
    let told = if list.is_empty() {
        Told::default()
    } else {
        ask()
    };
    let pixels = list
        .iter()
        .zip(&areas)
        .map(|(m, a)| pixels(a, &told).unwrap_or((m.size().width, m.size().height)))
        .collect();
    Monitors {
        main: choose(named, &areas, &told),
        list,
        pixels,
    }
}

/// The main monitor among `areas`: the one the window system names, else the first of the
/// compositor's order that is there, else the largest landscape one, else the largest.
pub fn choose(named: Option<usize>, areas: &[Area], told: &Told) -> Option<usize> {
    let ordered = || {
        told.order.iter().find_map(|name| {
            let o = told.outputs.iter().find(|o| o.name == *name)?;
            areas.iter().position(|a| (a.x, a.y) == o.at)
        })
    };
    let largest = || {
        let size = |a: &Area| i64::from(a.width) * i64::from(a.height);
        // The first of equals: `max_by_key` alone would take the last.
        (0..areas.len())
            .rev()
            .max_by_key(|&i| (areas[i].width >= areas[i].height, size(&areas[i])))
    };
    named.or_else(ordered).or_else(largest)
}

fn pixels(area: &Area, told: &Told) -> Option<(u32, u32)> {
    let here = |o: &&Output| o.at == (area.x, area.y);
    told.outputs.iter().find(here)?.pixels
}

/// Nothing is told off Wayland: there the window system's own answers are right.
#[cfg(target_os = "linux")]
fn ask() -> Told {
    if crate::gpu::session_now() != crate::gpu::Session::Wayland {
        return Told::default();
    }
    static LAST: std::sync::Mutex<Option<Told>> = std::sync::Mutex::new(None);
    let mut last = LAST
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    known(&mut last, wayland::ask())
}

/// A compositor too busy to answer once does not make another monitor the main one: what it said
/// last still holds. Monitors that moved meanwhile are not found in it, and are guessed.
#[cfg(target_os = "linux")]
fn known(last: &mut Option<Told>, now: Option<Told>) -> Told {
    if now.is_some() {
        *last = now;
    }
    last.clone().unwrap_or_default()
}

#[cfg(not(target_os = "linux"))]
fn ask() -> Told {
    Told::default()
}

/// The little of the Wayland protocol this needs, read and written by hand: a client library
/// would be a new dependency for five messages. Anything unexpected ends it with `None`.
#[cfg(target_os = "linux")]
mod wayland {
    use super::{Output, Told};
    use std::io::{Read, Write};
    use std::os::unix::net::UnixStream;
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    /// All of it, so that a compositor that hangs costs no more than this.
    const TIME: Duration = Duration::from_millis(300);
    /// More messages than any desktop has reason to send here.
    const MESSAGES: usize = 4096;

    const DISPLAY: u32 = 1;
    const REGISTRY: u32 = 2;
    /// `wl_output.mode`: the mode in use.
    const CURRENT: u32 = 1;

    pub(super) fn ask() -> Option<Told> {
        let name = std::env::var_os("WAYLAND_DISPLAY").filter(|v| !v.is_empty())?;
        let mut path = PathBuf::from(name);
        if path.is_relative() {
            path = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?).join(path);
        }
        ask_on(UnixStream::connect(path).ok()?, TIME)
    }

    struct Message {
        object: u32,
        opcode: u16,
        body: Vec<u8>,
    }

    /// Reads a message's arguments in order.
    struct Args<'a>(&'a [u8]);

    impl Args<'_> {
        fn u32(&mut self) -> Option<u32> {
            let (v, rest) = self.0.split_first_chunk::<4>()?;
            self.0 = rest;
            Some(u32::from_ne_bytes(*v))
        }

        fn i32(&mut self) -> Option<i32> {
            self.u32().map(u32::cast_signed)
        }

        fn string(&mut self) -> Option<String> {
            let len = self.u32()? as usize;
            let text = self.0.get(..len)?.strip_suffix(&[0])?;
            let text = String::from_utf8_lossy(text).into_owned();
            self.0 = self.0.get(len.next_multiple_of(4)..)?;
            Some(text)
        }
    }

    struct Wire {
        socket: UnixStream,
        until: Instant,
        /// The next object's id: they have to follow one another.
        next: u32,
    }

    impl Wire {
        fn id(&mut self) -> u32 {
            self.next += 1;
            self.next - 1
        }

        fn send(&mut self, object: u32, opcode: u16, body: &[u8]) -> Option<()> {
            let len = u32::try_from(8 + body.len()).ok()?;
            let mut m = Vec::with_capacity(8 + body.len());
            m.extend(object.to_ne_bytes());
            m.extend((len << 16 | u32::from(opcode)).to_ne_bytes());
            m.extend(body);
            self.socket.write_all(&m).ok()
        }

        fn fill(&mut self, buf: &mut [u8]) -> Option<()> {
            let mut at = 0;
            while at < buf.len() {
                let left = self.until.checked_duration_since(Instant::now())?;
                // Zero would mean no limit.
                let left = left.max(Duration::from_millis(1));
                self.socket.set_read_timeout(Some(left)).ok()?;
                match self.socket.read(&mut buf[at..]) {
                    Ok(0) => return None,
                    Ok(n) => at += n,
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                    Err(_) => return None,
                }
            }
            Some(())
        }

        fn read(&mut self) -> Option<Message> {
            let mut head = [0; 8];
            self.fill(&mut head)?;
            let mut a = Args(&head);
            let (object, second) = (a.u32()?, a.u32()?);
            let mut body = vec![0; ((second >> 16) as usize).checked_sub(8)?];
            self.fill(&mut body)?;
            Some(Message {
                object,
                opcode: (second & 0xffff) as u16,
                body,
            })
        }

        /// Everything the compositor has to say to what was sent so far (`wl_display.sync`).
        fn answers(&mut self) -> Option<Vec<Message>> {
            let done = self.id();
            self.send(DISPLAY, 0, &done.to_ne_bytes())?;
            let mut all = Vec::new();
            while all.len() < MESSAGES {
                let m = self.read()?;
                if m.object == done {
                    return Some(all);
                }
                if (m.object, m.opcode) == (DISPLAY, 0) {
                    return None;
                }
                all.push(m);
            }
            None
        }

        /// `wl_registry.bind`.
        fn bind(&mut self, global: u32, interface: &str, version: u32) -> Option<u32> {
            let id = self.id();
            let mut b = Vec::new();
            b.extend(global.to_ne_bytes());
            b.extend(u32::try_from(interface.len() + 1).ok()?.to_ne_bytes());
            b.extend(interface.as_bytes());
            b.resize(b.len() + 1, 0);
            b.resize(b.len().next_multiple_of(4), 0);
            b.extend(version.to_ne_bytes());
            b.extend(id.to_ne_bytes());
            self.send(REGISTRY, 0, &b)?;
            Some(id)
        }
    }

    /// An output while its events come in, with the ids of its two objects.
    #[derive(Default)]
    struct Building {
        output: u32,
        place: u32,
        out: Output,
        turned: bool,
        mode: Option<(u32, u32)>,
    }

    pub(super) fn ask_on(socket: UnixStream, time: Duration) -> Option<Told> {
        socket.set_write_timeout(Some(time)).ok()?;
        let mut w = Wire {
            socket,
            until: Instant::now() + time,
            next: REGISTRY,
        };
        let registry = w.id();
        w.send(DISPLAY, 1, &registry.to_ne_bytes())?;
        let (mut screens, mut places, mut order) = (Vec::new(), None, None);
        for m in w.answers()? {
            if (m.object, m.opcode) != (REGISTRY, 0) {
                continue;
            }
            let mut a = Args(&m.body);
            let (global, interface, version) = (a.u32()?, a.string()?, a.u32()?);
            match interface.as_str() {
                // From version 4 on it tells its connector.
                "wl_output" => screens.push((global, version.min(4))),
                "zxdg_output_manager_v1" => places = Some(global),
                "kde_output_order_v1" => order = Some(global),
                _ => {}
            }
        }
        let mut all = Vec::new();
        for (global, version) in screens {
            all.push(Building {
                output: w.bind(global, "wl_output", version)?,
                ..Building::default()
            });
        }
        if let Some(global) = places {
            let manager = w.bind(global, "zxdg_output_manager_v1", 1)?;
            for b in &mut all {
                b.place = w.id();
                let body = [b.place.to_ne_bytes(), b.output.to_ne_bytes()].concat();
                w.send(manager, 1, &body)?;
            }
        }
        let order = match order {
            Some(global) => w.bind(global, "kde_output_order_v1", 1)?,
            None => 0,
        };
        let mut told = Told::default();
        let mut own_place = Vec::new();
        for m in w.answers()? {
            let mut a = Args(&m.body);
            if m.object == order && m.opcode == 0 {
                told.order.push(a.string()?);
            } else if let Some(b) = all.iter_mut().find(|b| b.place == m.object) {
                if m.opcode == 0 {
                    b.out.at = (a.i32()?, a.i32()?);
                    own_place.push(b.output);
                }
            } else if let Some(b) = all.iter_mut().find(|b| b.output == m.object) {
                match m.opcode {
                    0 => {
                        let at = (a.i32()?, a.i32()?);
                        // The other object's word counts: some compositors always say 0, 0 here.
                        if !own_place.contains(&b.output) {
                            b.out.at = at;
                        }
                        let (_w, _h, _subpixel) = (a.i32()?, a.i32()?, a.i32()?);
                        let (_make, _model) = (a.string()?, a.string()?);
                        // 90 and 270 degrees, mirrored or not.
                        b.turned = a.i32()? % 2 == 1;
                    }
                    1 if a.u32()? & CURRENT != 0 => {
                        let side = |v: i32| u32::try_from(v).ok().filter(|v| *v > 0);
                        b.mode = side(a.i32()?).zip(side(a.i32()?));
                    }
                    4 => b.out.name = a.string()?,
                    _ => {}
                }
            }
        }
        told.outputs = all
            .into_iter()
            .map(|b| Output {
                pixels: b.mode.map(|(w, h)| if b.turned { (h, w) } else { (w, h) }),
                ..b.out
            })
            .collect();
        Some(told)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn event(object: u32, opcode: u16, args: &[&[u8]]) -> Vec<u8> {
            let body = args.concat();
            let len = 8 + body.len() as u32;
            let second = len << 16 | u32::from(opcode);
            [&object.to_ne_bytes()[..], &second.to_ne_bytes(), &body].concat()
        }

        fn text(s: &str) -> Vec<u8> {
            let mut b = (s.len() as u32 + 1).to_ne_bytes().to_vec();
            b.extend(s.as_bytes());
            b.resize((b.len() + 1).next_multiple_of(4), 0);
            b
        }

        fn ints(v: &[i32]) -> Vec<u8> {
            v.iter().flat_map(|n| n.to_ne_bytes()).collect()
        }

        /// A compositor that has its answers ready: the ids a client has to pick are known.
        fn answer(events: &[Vec<u8>]) -> Option<Told> {
            let (ours, mut theirs) = UnixStream::pair().unwrap();
            theirs.write_all(&events.concat()).unwrap();
            let told = ask_on(ours, Duration::from_millis(200));
            // What was asked is whole messages with ids that follow one another.
            theirs
                .set_read_timeout(Some(Duration::from_millis(50)))
                .unwrap();
            let mut sent = Vec::new();
            let _ = theirs.read_to_end(&mut sent);
            let mut rest = &sent[..];
            while !rest.is_empty() {
                let len = (Args(&rest[4..]).u32().unwrap() >> 16) as usize;
                assert!(len >= 8 && len.is_multiple_of(4), "{len}");
                rest = &rest[len..];
            }
            told
        }

        fn global(n: i32, interface: &str, version: i32) -> Vec<u8> {
            event(
                REGISTRY,
                0,
                &[&ints(&[n]), &text(interface), &ints(&[version])],
            )
        }

        fn output(id: u32, at: [i32; 2], turn: i32, mode: [i32; 2], name: &str) -> Vec<u8> {
            [
                event(
                    id,
                    0,
                    &[
                        &ints(&[at[0], at[1], 600, 340, 0]),
                        &text("Mock"),
                        &text("MOCK"),
                        &ints(&[turn]),
                    ],
                ),
                // A mode it could have, then the one it has.
                event(id, 1, &[&ints(&[0, 640, 480, 60_000])]),
                event(id, 1, &[&ints(&[1, mode[0], mode[1], 60_000])]),
                event(id, 3, &[&ints(&[2])]),
                event(id, 4, &[&text(name)]),
                event(id, 2, &[]),
            ]
            .concat()
        }

        #[test]
        fn kwin_tells_its_order_and_each_outputs_pixels() {
            let told = answer(&[
                global(1, "wl_compositor", 6),
                global(64, "wl_output", 4),
                global(65, "wl_output", 4),
                global(33, "zxdg_output_manager_v1", 3),
                global(70, "kde_output_order_v1", 1),
                event(3, 0, &[&ints(&[7])]),
                // 4 and 5 the outputs, 6 the manager, 7 and 8 the places, 9 the order.
                event(DISPLAY, 1, &[&ints(&[3])]),
                output(4, [0, 0], 1, [2560, 1440], "DP-1"),
                output(5, [0, 0], 0, [5120, 2160], "DP-2"),
                event(7, 0, &[&ints(&[5248, 720])]),
                event(7, 1, &[&ints(&[1152, 2048])]),
                event(8, 0, &[&ints(&[1152, 720])]),
                event(9, 0, &[&text("DP-2")]),
                event(9, 0, &[&text("DP-1")]),
                event(9, 1, &[]),
                event(10, 0, &[&ints(&[8])]),
            ])
            .unwrap();
            assert_eq!(told.order, ["DP-2", "DP-1"]);
            let of = |name: &str, at, pixels| Output {
                name: name.into(),
                at,
                pixels: Some(pixels),
            };
            assert_eq!(
                told.outputs,
                [
                    of("DP-1", (5248, 720), (1440, 2560)),
                    of("DP-2", (1152, 720), (5120, 2160)),
                ]
            );
        }

        #[test]
        fn another_compositor_has_no_order_and_that_is_no_error() {
            let told = answer(&[
                global(5, "wl_output", 4),
                event(3, 0, &[&ints(&[7])]),
                output(4, [10, 20], 0, [1920, 1080], "HDMI-A-1"),
                event(5, 0, &[&ints(&[8])]),
            ])
            .unwrap();
            assert!(told.order.is_empty());
            assert_eq!(told.outputs[0].at, (10, 20), "the output's own word");
        }

        #[test]
        fn silence_an_error_and_nonsense_are_no_answer() {
            let start = Instant::now();
            assert_eq!(answer(&[]), None, "it never answers");
            assert!(start.elapsed() < Duration::from_secs(2));
            let refused = event(DISPLAY, 0, &[&ints(&[1, 0]), &text("no")]);
            assert_eq!(answer(&[refused]), None);
            assert_eq!(answer(&[vec![0; 64]]), None);
            // A string longer than its message.
            let cut = event(REGISTRY, 0, &[&ints(&[1, 900, 0])]);
            assert_eq!(answer(&[cut, event(3, 0, &[&ints(&[7])])]), None);
        }

        /// Prints what this desktop says. Opens no window. By hand:
        /// `cargo test -p starorg-codex-app --lib this_desktop -- --ignored --nocapture`
        #[test]
        #[ignore = "needs a Wayland session"]
        fn this_desktop() {
            let start = Instant::now();
            let told = ask();
            println!("{:?}: {told:#?}", start.elapsed());
            assert!(told.is_some());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(x: i32, y: i32, width: i32, height: i32) -> Area {
        Area {
            x,
            y,
            width,
            height,
        }
    }

    /// The owner's desk as GDK lists it: a portrait monitor first, the primary second.
    fn desk() -> Vec<Area> {
        vec![
            area(5248, 720, 1152, 2048),
            area(1152, 720, 4096, 1728),
            area(0, 720, 1152, 2048),
            area(1966, 0, 2560, 720),
        ]
    }

    fn told(order: &[&str]) -> Told {
        let of = |name: &str, x, y, pixels| Output {
            name: name.into(),
            at: (x, y),
            pixels: Some(pixels),
        };
        Told {
            outputs: vec![
                of("DP-1", 5248, 720, (1440, 2560)),
                of("DP-2", 1152, 720, (5120, 2160)),
                of("DP-3", 0, 720, (1440, 2560)),
                of("DP-5", 1966, 0, (2560, 720)),
            ],
            order: order.iter().map(|s| (*s).to_owned()).collect(),
        }
    }

    #[test]
    fn the_desktops_order_names_the_main_monitor_not_the_list() {
        let t = told(&["DP-2", "DP-3", "DP-1", "DP-5"]);
        assert_eq!(choose(None, &desk(), &t), Some(1));
        // The player's own choice, even a small one.
        let t = told(&["DP-5", "DP-2"]);
        assert_eq!(choose(None, &desk(), &t), Some(3));
        // One that is off or unplugged is passed over.
        let t = told(&["HDMI-A-1", "DP-3"]);
        assert_eq!(choose(None, &desk(), &t), Some(2));
        // X11 and Windows name one themselves.
        assert_eq!(choose(Some(0), &desk(), &t), Some(0));
    }

    #[test]
    fn without_an_order_it_is_the_largest_landscape_monitor() {
        assert_eq!(choose(None, &desk(), &Told::default()), Some(1));
        let mut d = desk();
        d[1] = area(1152, 720, 1280, 720);
        assert_eq!(
            choose(None, &d, &Told::default()),
            Some(3),
            "a portrait one is larger"
        );
        let portrait = [area(0, 0, 1080, 1920), area(1080, 0, 1440, 2560)];
        assert_eq!(choose(None, &portrait, &Told::default()), Some(1));
        let twins = [area(0, 0, 1920, 1080), area(1920, 0, 1920, 1080)];
        assert_eq!(choose(None, &twins, &Told::default()), Some(0));
        assert_eq!(choose(None, &[], &told(&["DP-2"])), None);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn one_missed_answer_does_not_change_the_main_monitor() {
        let mut last = None;
        assert_eq!(known(&mut last, None), Told::default());
        let t = told(&["DP-5"]);
        assert_eq!(known(&mut last, Some(t.clone())), t);
        assert_eq!(known(&mut last, None), t);
        let u = told(&["DP-3"]);
        assert_eq!(known(&mut last, Some(u.clone())), u);
    }

    #[test]
    fn a_monitors_pixels_are_its_mode_not_the_rounded_scale() {
        let t = told(&[]);
        let all: Vec<_> = desk().iter().map(|a| pixels(a, &t)).collect();
        assert_eq!(all[1], Some((5120, 2160)));
        assert_eq!(all[0], Some((1440, 2560)));
        assert_eq!(pixels(&area(1, 1, 5, 5), &t), None);
    }
}
