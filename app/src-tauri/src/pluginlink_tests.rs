//! Plugin links (crate::pluginlink): the strict reader, the declaration check, and the one
//! question at a time. Every id, name and value is made up.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};

use starorg_plugin_api::Manifest;

use super::*;
use crate::contract::plugin_links::{FoundPlugin, PluginLinks, PluginOpened, Who};

const ID: &str = "org.example.notes";
const SLOT: &str = "tools.starorg.private1";
const NAME: &str = "Private plugin 1";
/// What the question calls it, in its maker's words.
const SHOWN: &str = "Example notes";
const MAKER: &str = "my key";

const LINKS: &str = r#"
[plugin]
id = "org.example.notes"
name = "Notes"
description = "Made up."
version = "1.0.0"
api = "1"
kind = ["sink"]
[capabilities]
links = true
[links.show]
label = "Show the notes"
opens_page = true
[links.add]
label = "Add a note"
[links.add.params.note]
type = "text"
max_length = 12
required = true
[links.add.params.count]
type = "number"
min = -5
max = 99.5
[links.add.params.loud]
type = "bool"
[links.add.params.kind]
type = "choice"
choices = ["short", "long"]
"#;

fn declared() -> Vec<LinkDecl> {
    Manifest::parse(LINKS).unwrap().links
}

fn link(rest: &str) -> String {
    format!("starorg-codex://plugin/{ID}/{rest}")
}

fn read(rest: &str) -> Result<Values, LinkRefusal> {
    let read = parse(&link(rest))?;
    check(&read, &declared()).map(|(_, values)| values)
}

#[test]
fn a_link_gives_checked_values() {
    let values = read("add?note=a+b%2B%C3%A9&count=-1.50&loud=true&kind=long").unwrap();
    let want = [
        ("count", LinkValue::Number(-1.5)),
        ("kind", LinkValue::Text("long".into())),
        ("loud", LinkValue::Bool(true)),
        ("note", LinkValue::Text("a b+é".into())),
    ];
    let want: Values = want.map(|(k, v)| (k.to_string(), Opaque(v))).into();
    assert_eq!(values, want);
    assert!(!format!("{values:?}").contains("a b"), "no value in Debug");
    assert_eq!(read("show"), Ok(Values::new()));
    // The example the page copies (app/tests/pluginlinks.test.ts has the same text).
    assert_eq!(
        read("add?count=1&kind=short&loud=true&note=example")
            .unwrap()
            .len(),
        4
    );
}

#[test]
fn only_one_spelling_is_a_plugin_link() {
    use LinkRefusal::*;
    let ok = link("show");
    assert!(parse(&ok).is_ok());
    let long = link(&format!("add?note={}", "x".repeat(MAX_LINK)));
    for (raw, why) in [
        (long, TooLong),
        (ok.replacen("starorg", "StarOrg", 1), NotAPluginLink),
        (ok.replacen("plugin/", "PLUGIN/", 1), NotAPluginLink),
        (ok.replacen("plugin/", "plugins/", 1), NotAPluginLink),
        (ok.replacen("plugin/", "plugin:80/", 1), NotAPluginLink),
        (ok.replacen("plugin/", "plugin:/", 1), NotAPluginLink),
        (ok.replacen("plugin/", "user@plugin/", 1), NotAPluginLink),
        (ok.replacen("plugin/", "a:b@plugin/", 1), NotAPluginLink),
        (ok.replacen("plugin/", "plugin//", 1), NotAPluginLink),
        (ok.replacen("plugin/", "plugin/x/../", 1), NotAPluginLink),
        (ok.replacen("://", ":", 1), NotAPluginLink),
        (ok.replacen("org.", "ORG.", 1), NotAPluginLink),
        (ok.replacen("org.", "%6Frg.", 1), NotAPluginLink),
        (ok.replacen("org.", "оrg.", 1), NotAPluginLink),
        (ok.replacen("org.example.notes", "notes", 1), NotAPluginLink),
        (format!(" {ok}"), NotAPluginLink),
        (format!("{ok}\n"), NotAPluginLink),
        (format!("{ok}/"), NotAPluginLink),
        (format!("{ok}/x"), NotAPluginLink),
        (format!("{ok}#x"), NotAPluginLink),
        (link("Show"), NotAPluginLink),
        (link("sh%6Fw"), NotAPluginLink),
        (link(""), NotAPluginLink),
        (format!("starorg-codex://plugin/{ID}"), NotAPluginLink),
        ("starorg-codex://plugin/".into(), NotAPluginLink),
        (link("show?"), Parts),
        (link("add?note"), Parts),
        (link("add?=x"), Parts),
        (link("add?note=a&"), Parts),
        (link("add?note=a&note=a"), Parts),
        (link("add?note=a&n%6Fte=b"), Parts),
        (link("add?NOTE=a"), Parts),
        (link("add?a=1&b=1&c=1&d=1&e=1&f=1&g=1&h=1&i=1"), Parts),
        (link("add?note=%"), BadEncoding),
        (link("add?note=%zz"), BadEncoding),
        (link("add?note=%ff"), BadEncoding),
        (link("add?note=a%00"), BadCharacters),
        (link("add?note=a%0Ab"), BadCharacters),
        (link("add?note=a%1Bb"), BadCharacters),
        (link("add?note=a%C2%85b"), BadCharacters),
        (link("add?note=a%E2%80%AEb"), BadCharacters),
        (link("add?note=a%E2%80%8Bb"), BadCharacters),
        (link("add?note=a%E3%85%A4b"), BadCharacters),
    ] {
        assert_eq!(parse(&raw).err(), Some(why), "{raw}");
    }
}

#[test]
fn a_link_is_held_to_its_declaration() {
    use LinkRefusal::*;
    for (rest, why) in [
        ("other", NoSuchLink),
        ("show?note=a", UnknownPart),
        ("add?note=a&other=1", UnknownPart),
        ("add", MissingPart),
        ("add?count=1", MissingPart),
        ("add?note=", BadValue),
        ("add?note=%20a", BadValue),
        ("add?note=+", BadValue),
        ("add?note=1234567890123", BadValue),
        ("add?note=a&loud=1", BadValue),
        ("add?note=a&loud=TRUE", BadValue),
        ("add?note=a&kind=Long", BadValue),
        ("add?note=a&kind=long%20", BadValue),
        ("add?note=a&count=-5.1", BadValue),
        ("add?note=a&count=99.6", BadValue),
        ("add?note=a&count=%2B1", BadValue),
        ("add?note=a&count=1e1", BadValue),
        ("add?note=a&count=01", BadValue),
        ("add?note=a&count=1.", BadValue),
        ("add?note=a&count=.5", BadValue),
        ("add?note=a&count=0x1", BadValue),
        ("add?note=a&count=NaN", BadValue),
        ("add?note=a&count=inf", BadValue),
        ("add?note=a&count=1.0000001", BadValue),
    ] {
        assert_eq!(read(rest).err(), Some(why), "{rest}");
    }
    // Twelve characters, not bytes; and no "minus zero".
    assert!(
        read("add?note=%C3%A9%C3%A9%C3%A9%C3%A9%C3%A9%C3%A9%C3%A9%C3%A9%C3%A9%C3%A9%C3%A9%C3%A9")
            .is_ok()
    );
    let zero = read("add?note=a&count=-0").unwrap();
    let Opaque(LinkValue::Number(n)) = zero["count"] else {
        panic!()
    };
    assert!(n.is_sign_positive());
}

/// One installed plugin.
#[derive(Default)]
struct Host {
    off: AtomicBool,
    changed: AtomicBool,
    always: Mutex<Vec<String>>,
    got: Mutex<Vec<(String, Values)>>,
    /// The next link handed over waits in there: "it came" and "go on".
    gate: Mutex<Option<(Sender<()>, Receiver<()>)>>,
}

const FILE: [u8; 32] = [7; 32];

impl PluginLinkHost for Host {
    fn find(&self, id: &PluginId) -> Found {
        let (slot, name) = (SLOT.to_string(), NAME.to_string());
        let who = Who {
            shown: SHOWN.into(),
            maker: Some(MAKER.into()),
            own_id: Some(id.to_string()),
        };
        match id.as_str() {
            "org.example.panics" => panic!("made up"),
            ID if self.off.load(Ordering::SeqCst) => Found::Off { slot, name, who },
            ID => Found::On(FoundPlugin {
                slot,
                name,
                who,
                file: FILE,
                links: declared(),
                always: self.always.lock().unwrap().clone(),
            }),
            _ => Found::Unknown,
        }
    }
    fn is_still(&self, _: &str, file: [u8; 32]) -> CmdResult<()> {
        let gone = self.off.load(Ordering::SeqCst) || self.changed.load(Ordering::SeqCst);
        match !gone && file == FILE {
            true => Ok(()),
            false => Err(AppError::new(ErrorCode::Invalid, "changed")),
        }
    }
    fn hand(&self, slot: &str, file: [u8; 32], link: &str, values: Values) -> CmdResult<()> {
        if let Some((came, go)) = self.gate.lock().unwrap().take() {
            came.send(()).unwrap();
            go.recv().unwrap();
        }
        self.is_still(slot, file)?;
        self.got.lock().unwrap().push((link.into(), values));
        Ok(())
    }
    fn allow_always(&self, slot: &str, file: [u8; 32], link: &str) -> CmdResult<()> {
        self.is_still(slot, file)?;
        self.always.lock().unwrap().push(link.into());
        Ok(())
    }
    fn ask_again(&self, _: &str, _: &str) -> CmdResult<()> {
        unreachable!()
    }
    fn declared(&self, _: &str) -> CmdResult<PluginLinks> {
        unreachable!()
    }
    fn open(&self, _: &str, _: &str, _: &str) -> CmdResult<(PluginOpened, String)> {
        unreachable!()
    }
}

struct Case {
    host: Host,
    desk: LinkDesk,
    now: Instant,
}

impl Case {
    fn new() -> Case {
        Case {
            host: Host::default(),
            desk: LinkDesk::default(),
            now: Instant::now(),
        }
    }
    fn send(&self, raw: &str) -> String {
        match parse(raw) {
            Ok(link) => self.desk.receive(&link, Some(&self.host), self.now).1,
            Err(why) => refused_line(raw, why).1,
        }
    }
    fn pending(&self) -> Option<PluginLinkPending> {
        self.desk.pending(self.now)
    }
    fn answer(&self, a: PluginLinkAnswer) -> CmdResult<(PluginLinkAnswered, Option<Line>)> {
        let ticket = self.pending().and_then(|p| p.ticket()).unwrap();
        self.desk.answer(ticket, a, Some(&self.host), self.now)
    }
    fn got(&self) -> usize {
        self.host.got.lock().unwrap().len()
    }
}

#[test]
fn nothing_goes_to_the_plugin_before_the_yes() {
    let c = Case::new();
    let line = c.send(&link("add?note=my+secret&count=2"));
    assert_eq!(
        line,
        "Plugin link: add for \"Private plugin 1\" waits for your answer"
    );
    let Some(PluginLinkPending::Ask {
        id,
        plugin,
        maker,
        own_id,
        label,
        values,
        opens_page,
        ..
    }) = c.pending()
    else {
        panic!()
    };
    assert_eq!((id.as_str(), plugin.as_str()), (SLOT, SHOWN));
    assert_eq!(
        (maker.as_deref(), own_id.as_deref()),
        (Some(MAKER), Some(ID))
    );
    assert_eq!((label.as_str(), opens_page), ("Add a note", false));
    let shown: Vec<_> = values.iter().map(|v| (&*v.name, &*v.text)).collect();
    // In the package's order, whatever the link's.
    assert_eq!(shown, [("note", "my secret"), ("count", "2")]);
    assert_eq!(c.got(), 0);
    // It is asked about every time.
    assert!(c.answer(PluginLinkAnswer::Always).is_err());
    assert_eq!(c.got(), 0);
    let (done, line) = c.answer(PluginLinkAnswer::Open).unwrap();
    assert_eq!(done.page, None);
    assert_eq!(line.unwrap().1, "Plugin link: \"Private plugin 1\" got add");
    assert_eq!(c.host.got.lock().unwrap()[0].0, "add");
    assert_eq!(c.pending(), None);

    c.send(&link("add?note=x"));
    let (_, line) = c.answer(PluginLinkAnswer::Cancel).unwrap();
    assert!(!line.unwrap().1.contains('x'));
    assert_eq!((c.got(), c.pending()), (1, None));
}

#[test]
fn only_a_link_that_opens_the_page_is_allowed_for_good() {
    let c = Case::new();
    c.send(&link("show"));
    let (done, _) = c.answer(PluginLinkAnswer::Open).unwrap();
    assert_eq!(done.page.as_deref(), Some(SLOT));
    assert!(c.host.always.lock().unwrap().is_empty());
    c.send(&link("show"));
    c.answer(PluginLinkAnswer::Always).unwrap();
    c.send(&link("show"));
    let page = PluginLinkPending::Page { id: SLOT.into() };
    assert_eq!(c.pending(), Some(page));
    assert_eq!(c.pending(), None, "told once");
    assert_eq!(c.got(), 0, "the plugin hears of none");
    // One that carries something is asked about, whatever the list says.
    c.host.always.lock().unwrap().push("add".into());
    c.send(&link("add?note=a"));
    assert!(matches!(c.pending(), Some(PluginLinkPending::Ask { .. })));
}

#[test]
fn one_question_at_a_time_for_ten_minutes() {
    let mut c = Case::new();
    c.send(&link("show"));
    let first = c.pending();
    let line = c.send(&link("add?note=a"));
    assert!(line.contains("another one waits"), "{line}");
    assert_eq!(c.pending(), first, "a later link never takes its place");
    let ticket = first.unwrap().ticket().unwrap();
    let wrong = |t| {
        c.desk
            .answer(t, PluginLinkAnswer::Open, Some(&c.host), c.now)
    };
    assert!(wrong(ticket + 1).is_err());
    c.now += PENDING_TTL;
    let late = c
        .desk
        .answer(ticket, PluginLinkAnswer::Open, Some(&c.host), c.now);
    assert!(late.is_err());
    c.send(&link("add?note=a"));
    assert_ne!(c.pending().unwrap().ticket(), Some(ticket));
}

#[test]
fn a_plugin_changed_since_the_question_gets_nothing() {
    let c = Case::new();
    c.send(&link("add?note=a"));
    c.host.changed.store(true, Ordering::SeqCst);
    assert!(c.answer(PluginLinkAnswer::Open).is_err());
    c.host.changed.store(false, Ordering::SeqCst);
    c.host.off.store(true, Ordering::SeqCst);
    assert!(c.answer(PluginLinkAnswer::Open).is_err());
    assert_eq!(c.got(), 0);
    // The question is still there to be turned down.
    c.answer(PluginLinkAnswer::Cancel).unwrap();
    assert_eq!(c.pending(), None);
}

/// While a yes is carried out the place is taken and the question is not shown again; it comes back
/// only when the yes did not work.
#[test]
fn an_answer_being_carried_out_keeps_its_place() {
    let c = Case::new();
    for works in [false, true] {
        c.host.changed.store(!works, Ordering::SeqCst);
        c.send(&link("add?note=first"));
        let ticket = c.pending().unwrap().ticket().unwrap();
        let ((came, comes), (goes, go)) = (channel(), channel());
        *c.host.gate.lock().unwrap() = Some((came, go));
        std::thread::scope(|s| {
            let yes = s.spawn(|| {
                let host = Some(&c.host as &dyn PluginLinkHost);
                let done = c.desk.answer(ticket, PluginLinkAnswer::Open, host, c.now);
                done.is_ok()
            });
            comes.recv().unwrap();
            assert_eq!(c.pending(), None);
            assert!(c.send(&link("add?note=second")).contains("another one"));
            for a in [PluginLinkAnswer::Open, PluginLinkAnswer::Cancel] {
                assert!(c.desk.answer(ticket, a, Some(&c.host), c.now).is_err());
            }
            // It does not grow too old meanwhile.
            let late = c.now + PENDING_TTL;
            let second = parse(&link("show")).unwrap();
            let line = c.desk.receive(&second, Some(&c.host), late).1;
            assert!(line.contains("another one"), "{line}");
            goes.send(()).unwrap();
            assert_eq!(yes.join().unwrap(), works);
        });
        assert_eq!(c.got(), usize::from(works));
        let left = c.pending().and_then(|p| p.ticket());
        assert_eq!(left, (!works).then_some(ticket));
        if !works {
            c.answer(PluginLinkAnswer::Cancel).unwrap();
        }
    }
}

/// "Always" is for the copy the question was about.
#[test]
fn always_is_not_saved_for_another_copy() {
    let c = Case::new();
    c.send(&link("show"));
    c.host.changed.store(true, Ordering::SeqCst);
    assert!(c.answer(PluginLinkAnswer::Always).is_err());
    assert!(c.host.always.lock().unwrap().is_empty());
}

/// The report says that there was a link or a press, and no name out of a package.
#[test]
fn the_diagnostics_report_has_no_name_of_a_link() {
    let c = Case::new();
    let mut lines = Vec::new();
    for a in [PluginLinkAnswer::Cancel, PluginLinkAnswer::Open] {
        lines.push(c.send(&link("add?note=secret")));
        lines.push(c.answer(a).unwrap().1.unwrap().1);
    }
    lines.push(c.send(&link("show")));
    lines.push(c.answer(PluginLinkAnswer::Always).unwrap().1.unwrap().1);
    lines.push(c.send(&link("show")));
    assert!(
        lines
            .iter()
            .all(|l| l.contains("add") || l.contains("show"))
    );
    lines.push(press_line(NAME, "manual"));
    lines.extend([UNKNOWN_LINE.into(), OVER_LINE.into()]);
    lines.push(c.send(&link("add?NOTE")));
    lines.push("Link: opened Mining (nothing else changed)".into());
    let entry = |message: &String| crate::contract::types::LogEntry {
        id: 1,
        time: "t".into(),
        level: LogLevel::Info,
        job: None,
        channel: None,
        message: message.clone(),
    };
    let log: Vec<_> = lines.iter().map(entry).collect();
    let text = crate::contract::real::diag::recent_log(log.iter());
    let mut said: Vec<&str> = text.lines().skip(1).collect();
    assert_eq!(said.len(), lines.len());
    assert_eq!(said[0], "t info Link: opened Mining (nothing else changed)");
    said.sort_unstable();
    said.dedup();
    assert_eq!(
        said[1..],
        ["t info Plugin button", "t info Plugin link"],
        "{text}"
    );
}

/// Of a plugin that is not here nothing is said but that; of a refused link, never its text.
#[test]
fn the_lines_say_nothing_of_the_link() {
    let c = Case::new();
    let unknown = link("show").replace(ID, "org.example.secretplugin");
    for raw in [
        unknown.as_str(),
        "starorg-codex://plugin/org.example.panics/show",
    ] {
        assert_eq!(c.send(raw), UNKNOWN_LINE);
        assert_eq!(c.pending(), Some(PluginLinkPending::Ignored));
        assert_eq!(c.pending(), None);
    }
    // The same without any plugins at all.
    assert_eq!(
        c.desk
            .receive(&parse(&link("show")).unwrap(), None, c.now)
            .1,
        UNKNOWN_LINE
    );
    for rest in [
        "secretlink",
        "add?secretkey=secret",
        "add?note=a&kind=secret",
    ] {
        let line = c.send(&link(rest));
        assert!(line.contains(NAME) && !line.contains("secret"), "{line}");
        assert!(!line.contains(SHOWN) && !line.contains(MAKER), "{line}");
        assert_eq!(c.pending(), Some(PluginLinkPending::Ignored));
    }
    let line = c.send("starorg-codex://plugin/secret");
    assert!(!line.contains("secret"), "{line}");

    c.host.off.store(true, Ordering::SeqCst);
    let line = c.send(&link("secretlink?a=secret"));
    assert!(line.contains(NAME) && !line.contains("secret"), "{line}");
    let Some(PluginLinkPending::Off { id, .. }) = c.pending() else {
        panic!()
    };
    assert_eq!(id, SLOT);
    // A yes to that question does nothing.
    let (done, line) = c.answer(PluginLinkAnswer::Open).unwrap();
    assert_eq!((done.page, line, c.got()), (None, None, 0));
}

#[test]
fn six_a_minute_are_looked_at() {
    let desk = LinkDesk::default();
    let t = Instant::now();
    for _ in 0..PER_MINUTE {
        assert_eq!(desk.arrives(t), Arrival::Counted);
    }
    assert_eq!(desk.arrives(t), Arrival::Over { say: true });
    let late = t + Duration::from_secs(59);
    assert_eq!(desk.arrives(late), Arrival::Over { say: false });
    let next = t + Duration::from_secs(60);
    assert_eq!(desk.arrives(next), Arrival::Counted);
}

#[test]
fn fifteen_in_ten_minutes_are_looked_at() {
    let desk = LinkDesk::default();
    let t = Instant::now();
    let at = |s: u64| t + Duration::from_secs(s);
    // One every 20 seconds is never too many for a minute.
    for n in 0..PER_LONG as u64 {
        assert_eq!(desk.arrives(at(n * 20)), Arrival::Counted, "{n}");
    }
    assert_eq!(desk.arrives(at(300)), Arrival::Over { say: true });
    assert_eq!(desk.arrives(at(599)), Arrival::Over { say: false });
    assert_eq!(desk.arrives(at(600)), Arrival::Counted, "the first is over");
    assert_eq!(desk.arrives(at(601)), Arrival::Over { say: true });
}

#[test]
fn routing_reads_every_spelling_of_the_host() {
    for raw in [
        "starorg-codex://plugin/a.b/c",
        "STARORG-CODEX://Plugin/a.b/c",
        "starorg-codex://user@plugin/a",
        "starorg-codex://plugin:80/a",
        "starorg-codex://plugin",
    ] {
        assert!(is_plugin_link(raw), "{raw}");
        let form = tauri::Url::parse(raw).unwrap();
        assert!(is_plugin_link(form.as_str()), "{form}");
    }
    for raw in [
        "starorg-codex://open/mining?q=plugin",
        "starorg-codex://nav/go?plugin",
        "starorg-codex://fleet/import?ships=plugin",
        "starorg-codex://elsewhere/join",
        "https://plugin/a",
    ] {
        assert!(!is_plugin_link(raw), "{raw}");
    }
}
