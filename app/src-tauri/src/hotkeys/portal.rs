//! Wayland: the desktop portal `org.freedesktop.portal.GlobalShortcuts` (KDE Plasma, GNOME 48 and
//! later, Hyprland) holds the keys and says when one was pressed, over the session bus. The keys of
//! [`super::keys`] are only what the app suggests the first time: the player confirms them in the
//! desktop's window, which also remembers them, so later starts ask nothing.
//!
//! The portal answers only programs it can name, by a `.desktop` file. An app started from a menu
//! has one; an AppImage started by hand is named here ([`APP_IDS`]).
//!
//! One thread and one private connection for each start; both end with it, and the desktop lets go
//! of the keys when the connection closes.

use super::{Action, Back, Grab, KeyLive, Keys, Live, Route, State};
use dbus::arg::{PropMap, RefArg, Variant};
use dbus::channel::{BusType, Channel};
use dbus::{Message, Path};
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const DEST: &str = "org.freedesktop.portal.Desktop";
const OBJECT: &str = "/org/freedesktop/portal/desktop";
const SHORTCUTS: &str = "org.freedesktop.portal.GlobalShortcuts";
const REQUEST: &str = "org.freedesktop.portal.Request";
const SESSION: &str = "org.freedesktop.portal.Session";
const REGISTRY: &str = "org.freedesktop.host.portal.Registry";

/// Names of the app's `.desktop` file, the first that exists counts: made by the player or a
/// package, written for the links ([`crate::deeplink::register_scheme`]), made by the installer.
const APP_IDS: [&str; 4] = [
    "starorg-codex-app",
    "tools.starorg.codex",
    "starorg-codex-app-handler",
    "StarOrg Codex",
];

/// The portal may have to start first.
const DEADLINE: Duration = Duration::from_secs(10);
/// How soon a stop, or a wish for the desktop's window, is seen. A key wakes the thread at once.
const LOOK: Duration = Duration::from_millis(300);
/// The first start of an AppImage writes its `.desktop` file at the same time.
const TRIES: u32 = 3;

#[derive(Default)]
pub(super) struct Portal {
    /// The sender dropped: the thread ends. A message: show the desktop's window.
    run: Mutex<Option<(Sender<()>, JoinHandle<()>)>>,
}

impl Grab for Portal {
    fn route(&self) -> Route {
        Route::Portal
    }

    fn start(&self, keys: Keys, back: Back) {
        let (tx, rx) = channel();
        let mine = back.clone();
        let spawned = std::thread::Builder::new()
            .name("starorg-hotkeys".into())
            .spawn(move || match hold(&keys, &mine, &rx) {
                Ok(()) | Err(End::Stopped) => {}
                Err(End::Refused) => mine.refused(),
                Err(End::Failed(why)) => mine.live(Live::failed(why)),
            });
        match spawned {
            Ok(t) => *super::lock(&self.run) = Some((tx, t)),
            Err(e) => back.live(Live::failed(e.to_string())),
        }
    }

    /// Waits for the thread: its session, closing late, could take the keys of the next one along.
    fn stop(&self) {
        let run = super::lock(&self.run).take();
        if let Some((tx, thread)) = run {
            drop(tx);
            let _ = thread.join();
        }
    }

    fn configure(&self) {
        if let Some((tx, _)) = super::lock(&self.run).as_ref() {
            let _ = tx.send(());
        }
    }
}

enum End {
    Stopped,
    /// The player closed the desktop's window without a yes.
    Refused,
    Failed(String),
}

fn failed(why: &str) -> End {
    End::Failed(why.into())
}

const NO_PORTAL: &str = "This desktop gives apps no global keys. Bind the command below to a \
                         shortcut of the desktop instead.";
const NO_NAME: &str = "Your desktop does not know this app, so it gives it no keys. Start StarOrg \
                       Codex from the application menu, then try again.";
const LOST: &str = "The desktop let go of the keys. Try again.";

fn hold(keys: &Keys, back: &Back, rx: &Receiver<()>) -> Result<(), End> {
    let connect = || {
        let mut chan = Channel::get_private(BusType::Session).map_err(|_| failed(NO_PORTAL))?;
        chan.register().map_err(|_| failed(NO_PORTAL))?;
        Ok(chan)
    };
    hold_on(connect, keys, back, rx)
}

/// [`hold`] over registered connections of `connect`.
fn hold_on(
    connect: impl Fn() -> Result<Channel, End>,
    keys: &Keys,
    back: &Back,
    rx: &Receiver<()>,
) -> Result<(), End> {
    let mut s = open(connect, rx)?;
    let version = s.version();
    let bound = s.bind(keys, back, rx)?;
    let live = |keys| Live {
        state: State::On,
        error: None,
        keys,
        can_configure: version >= 2,
    };
    back.live(live(bound));
    loop {
        match rx.try_recv() {
            Ok(()) => s.configure(),
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => return Ok(()),
        }
        let Some(m) = s.next(LOOK)? else {
            continue;
        };
        match event(&m, &s.session) {
            Some(Event::Key(a, down)) => back.key(a, down),
            Some(Event::Changed(k)) => back.live(live(k)),
            Some(Event::Closed) => return Err(failed(LOST)),
            None => {}
        }
    }
}

struct Session {
    chan: Channel,
    session: Path<'static>,
}

/// A connection with a session of the portal on it.
fn open(connect: impl Fn() -> Result<Channel, End>, rx: &Receiver<()>) -> Result<Session, End> {
    let mut last = failed(NO_PORTAL);
    for n in 0..TRIES {
        if n > 0 {
            let end = Instant::now() + Duration::from_secs(2);
            while Instant::now() < end {
                stopped(rx)?;
                std::thread::sleep(LOOK);
            }
        }
        match Session::open(connect()?, rx) {
            Ok(s) => return Ok(s),
            // Only a missing name can be there the next time.
            Err(End::Failed(why)) if why == NO_NAME => last = failed(NO_NAME),
            Err(e) => return Err(e),
        }
    }
    Err(last)
}

fn stopped(rx: &Receiver<()>) -> Result<(), End> {
    match rx.try_recv() {
        Err(TryRecvError::Disconnected) => Err(End::Stopped),
        _ => Ok(()),
    }
}

fn call(member: &str) -> Message {
    on(SHORTCUTS, member)
}

fn on(iface: &str, member: &str) -> Message {
    Message::new_method_call(DEST, OBJECT, iface, member).expect("valid names")
}

fn text(s: &str) -> Variant<Box<dyn RefArg>> {
    Variant(Box::new(s.to_owned()))
}

fn options(of: &[(&str, &str)]) -> PropMap {
    of.iter().map(|(k, v)| ((*k).to_owned(), text(v))).collect()
}

impl Session {
    fn open(chan: Channel, rx: &Receiver<()>) -> Result<Session, End> {
        // Refused: no such file, or the desktop knows the app already. The portal's next answer
        // tells which.
        for id in APP_IDS {
            let m = on(REGISTRY, "Register").append2(id, PropMap::new());
            if chan.send_with_reply_and_block(m, DEADLINE).is_ok() {
                break;
            }
        }
        for iface in [SHORTCUTS, REQUEST, SESSION] {
            let rule = format!("type='signal',sender='{DEST}',interface='{iface}'");
            let m = Message::new_method_call(
                "org.freedesktop.DBus",
                "/org/freedesktop/DBus",
                "org.freedesktop.DBus",
                "AddMatch",
            )
            .expect("valid names")
            .append1(rule);
            let _ = chan.send_with_reply_and_block(m, DEADLINE);
        }
        let mut s = Session {
            chan,
            session: Path::from("/"),
        };
        let o = options(&[
            ("handle_token", "starorg_create"),
            ("session_handle_token", "starorg_keys"),
        ]);
        let r = s.ask(call("CreateSession").append1(o), rx)?;
        let handle = r.get("session_handle").and_then(|v| v.as_str());
        s.session = handle
            .and_then(|h| Path::new(h.to_owned()).ok())
            .ok_or_else(|| failed(NO_PORTAL))?;
        Ok(s)
    }

    /// 0: it does not say.
    fn version(&self) -> u32 {
        let m = on("org.freedesktop.DBus.Properties", "Get").append2(SHORTCUTS, "version");
        self.chan
            .send_with_reply_and_block(m, DEADLINE)
            .ok()
            .and_then(|r| r.read1::<Variant<u32>>().ok())
            .map_or(0, |v| v.0)
    }

    /// The next message; `None`: none within `at_most`.
    fn next(&mut self, at_most: Duration) -> Result<Option<Message>, End> {
        match self.chan.blocking_pop_message(at_most) {
            Ok(m) if m.is_some() || self.chan.is_connected() => {
                if let Some(reply) = m.as_ref().and_then(dbus::channel::default_reply) {
                    let _ = self.chan.send(reply);
                }
                Ok(m)
            }
            _ => Err(failed(LOST)),
        }
    }

    /// A call the portal answers later, by a signal: at once, or when the player closed a window.
    fn ask(&mut self, m: Message, rx: &Receiver<()>) -> Result<PropMap, End> {
        let reply = self
            .chan
            .send_with_reply_and_block(m, DEADLINE)
            .map_err(|e| {
                eprintln!("hotkeys: the portal said no: {e}");
                failed(match e.name() {
                    Some("org.freedesktop.portal.Error.NotAllowed") => NO_NAME,
                    _ => NO_PORTAL,
                })
            })?;
        let request: Path = reply.read1().map_err(|_| failed(NO_PORTAL))?;
        let request = request.into_static();
        loop {
            stopped(rx)?;
            let Some(m) = self.next(LOOK)? else {
                continue;
            };
            if let Some(answer) = response(&m, &request) {
                return answer;
            }
        }
    }

    fn bind(
        &mut self,
        keys: &Keys,
        back: &Back,
        rx: &Receiver<()>,
    ) -> Result<std::collections::BTreeMap<Action, KeyLive>, End> {
        back.live(Live {
            state: State::Starting,
            ..Default::default()
        });
        // Those already known to the desktop keep the key they have there.
        let list: Vec<(String, PropMap)> = keys
            .iter()
            .map(|(a, combo)| {
                let mut o = options(&[("description", a.label())]);
                if let Some(c) = combo {
                    o.insert("preferred_trigger".into(), text(&c.trigger()));
                }
                (a.id().to_owned(), o)
            })
            .collect();
        let m = call("BindShortcuts")
            .append3(&self.session, list, "")
            .append1(options(&[("handle_token", "starorg_bind")]));
        let r = self.ask(m, rx)?;
        Ok(r.get("shortcuts").map(|v| shown(&*v.0)).unwrap_or_default())
    }

    fn configure(&mut self) {
        let m = call("ConfigureShortcuts").append3(&self.session, "", PropMap::new());
        if let Err(e) = self.chan.send_with_reply_and_block(m, DEADLINE) {
            eprintln!("hotkeys: the desktop shows no window: {e}");
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if self.chan.is_connected()
            && let Ok(m) = Message::new_method_call(DEST, &self.session, SESSION, "Close")
        {
            let _ = self
                .chan
                .send_with_reply_and_block(m, Duration::from_secs(1));
        }
    }
}

/// The answer to `request`, when `m` is it.
fn response(m: &Message, request: &Path) -> Option<Result<PropMap, End>> {
    if m.interface().as_deref() != Some(REQUEST)
        || m.member().as_deref() != Some("Response")
        || m.path().as_ref() != Some(request)
    {
        return None;
    }
    Some(match m.read2::<u32, PropMap>() {
        Ok((0, r)) => Ok(r),
        Ok((1, _)) => Err(End::Refused),
        _ => Err(failed("The desktop did not set the keys. Try again.")),
    })
}

#[derive(Debug, PartialEq)]
enum Event {
    Key(Action, bool),
    Changed(std::collections::BTreeMap<Action, KeyLive>),
    Closed,
}

fn event(m: &Message, session: &Path) -> Option<Event> {
    let (iface, member) = (m.interface()?, m.member()?);
    match (&*iface, &*member) {
        (SHORTCUTS, "Activated" | "Deactivated") => {
            let (s, id): (Path, String) = m.read2().ok()?;
            let a = Action::from_id(&id).filter(|_| s == *session)?;
            Some(Event::Key(a, &*member == "Activated"))
        }
        (SHORTCUTS, "ShortcutsChanged") => {
            let (s, list): (Path, Vec<(String, PropMap)>) = m.read2().ok()?;
            (s == *session).then(|| Event::Changed(shown(&list)))
        }
        (SESSION, "Closed") => (m.path()? == *session).then_some(Event::Closed),
        _ => None,
    }
}

/// `a(sa{sv})`: each shortcut's key as the desktop names it.
fn shown(list: &dyn RefArg) -> std::collections::BTreeMap<Action, KeyLive> {
    let one = |s: &dyn RefArg| {
        let mut it = s.as_iter()?;
        let a = Action::from_id(it.next()?.as_str()?)?;
        let props: Vec<_> = it.next()?.as_iter()?.collect();
        let shown = props
            .as_chunks::<2>()
            .0
            .iter()
            .find(|kv| kv[0].as_str() == Some("trigger_description"))
            .and_then(|kv| kv[1].as_str())
            .filter(|t| !t.is_empty())
            .map(str::to_owned);
        Some((a, KeyLive { shown, error: None }))
    };
    list.as_iter()
        .into_iter()
        .flatten()
        .filter_map(one)
        .collect()
}

#[cfg(test)]
#[path = "portal_tests.rs"]
mod tests;
