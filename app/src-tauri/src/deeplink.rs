//! The `starorg-codex://` links: how they reach the app and what the app does with them. Six
//! kinds, routed by host in [`deliver`]:
//!
//! - `starorg-codex://open/<screen>?q=<text>` ([`crate::openlink`]): opens a screen with its
//!   search filled in. Only navigates; works in every build, with or without the relay.
//! - `starorg-codex://nav/go?...` ([`crate::navlink`]): the Navigation page on one spot. An open
//!   link from there on.
//! - `starorg-codex://fleet/import?ships=...` ([`crate::fleetlink`]): the Ships screen's import
//!   dialog with a list in its paste box. Fills the box only; works in every build.
//! - `starorg-codex://plugin/<id>/<link>?...` ([`crate::pluginlink`]): a question about a link a
//!   sandboxed plugin declares. Nothing happens without the user's press, and the window comes
//!   forward the same way whether or not there is such a plugin.
//! - `starorg-codex://overlay/...` ([`receive_overlay`]): the overlay card's two test buttons.
//! - `starorg-codex://relay/join?...` (docs/plans/specs/telemetry-relay.md, "Join link"): the
//!   rest of this page.
//!
//! A link reaches the app three ways, all on Linux and Windows:
//!
//! 1. **Cold start**: the OS starts `starorg-codex-app "<link>"`. The deep-link plugin reads
//!    that argument while it starts; [`at_setup`] picks it up with `get_current()`. The page
//!    may not be loaded yet, so the link is only held here until the UI asks for it
//!    (`relay_pending_link`, `open_pending_link` for an open link, `open_pending_fleet_link` for a
//!    ship list, `plugin_link_pending` for a plugin link).
//! 2. **Second instance**: the app already runs. The single-instance plugin (registered
//!    first) finds it, hands it the new process's arguments and ends the new process;
//!    [`on_second_instance`] runs in the running app.
//! 3. **The plugin's open-url event**: with its `deep-link` feature, single-instance first
//!    passes those arguments to the deep-link plugin, which fires `on_open_url`.
//!
//! Paths 2 and 3 see the same launch: a link the plugin takes ([`plugin_takes`]) is handled
//! by its open-url event only, anything else with the scheme by the callback (and refused). A
//! ship list or plugin link is the exception ([`command_line_only`]): its strict check needs the
//! text as it was sent, which only the command line has, so paths 1 and 2 read it there and path 3
//! passes it over.
//! [`PendingLinks`] also treats a link it holds already as one arrival.
//!
//! What the app does with a join link: it checks it with [`starorg_relay::parse_join_link`] and
//! nothing else, keeps it as the pending join (the latest wins, it expires after
//! [`PENDING_TTL`], it is cleared when the UI fetches or dismisses it), brings the main window
//! to the front (also out of the tray) and emits [`RELAY_LINK_EVENT`] so the UI opens its
//! confirm dialog. The link never turns on Live telemetry, the relay or a data group and never
//! carries a token: only `relay_accept_join`, after the user clicked Join, saves its address,
//! room and invite. Anything that is not a valid join link is dropped with one Activity line
//! that gives its length and the reason, never the link itself.
//!
//! **Stream overlay links** (`starorg-codex://overlay/sample`, `overlay/sample-off`,
//! `overlay/test-alert`; [`receive_overlay`]) come the same three ways. They are how a program
//! on this PC (the OBS plugin) presses the overlay card's Sample data and Test alert: made-up
//! values and one sample card on the overlay pages, nothing else. Such a link acts only while
//! the overlay is on and listening and never turns it, Live telemetry or anything else on; it
//! carries no value (a query, a fragment or any other path is refused), does not bring the
//! window forward, and a repeated `sample` does not restart the 5 minutes. One Activity line
//! each. They do not need the relay.
//!
//! Only `[exe, link]` is a link launch: that is how the OS starts a handler, and the only form
//! the deep-link plugin accepts. A link next to other arguments is refused, and a link is never
//! a worker argument: `main.rs` runs the worker subcommands (`worker_main`) before any of this,
//! and they match their own names only.
//!
//! Registration: the installers register the scheme (deb and rpm through the generated
//! `.desktop` file, NSIS through the bundler, the Store package through `app/scripts/msix.ts`).
//! Dev and portable runs register at start-up ([`register_scheme`]), but never over a handler
//! an installed copy set, never inside a package (Store, Flatpak, Snap) and never from
//! `/usr` or `/opt` (a packaged install). A build without the relay registers too (open,
//! ship list and overlay links work there); its relay join links are ignored with an Activity line.

use crate::contract::relay::{RelayLinkRefusal, RelayPendingLink};
use crate::contract::types::LogLevel;
use crate::relay::RelayHost;
use std::ffi::OsString;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

pub use crate::contract::relay::RELAY_LINK_EVENT;

/// The scheme, without `://` (also in `tauri.conf.json` and `app/scripts/msix.ts`; tests keep
/// the three in step).
pub const SCHEME: &str = starorg_relay::link::SCHEME;

/// A pending link nobody fetched is forgotten after this.
pub const PENDING_TTL: Duration = Duration::from_secs(10 * 60);

/// Longest link looked at (the same bound as the relay crate's parser).
pub const MAX_LINK: usize = 2048;

// ---------------------------------------------------------------------------------------
// The pending link
// ---------------------------------------------------------------------------------------

struct Pending {
    link: String,
    at: Instant,
}

/// The one join link waiting for the user's confirm dialog. Holds a link that
/// [`check_link`] accepted; acts on nothing.
#[derive(Default)]
pub struct PendingLinks(Mutex<Option<Pending>>);

/// What [`PendingLinks::offer_at`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Offer {
    /// Kept (replacing an older link): show the window and tell the UI.
    New,
    /// The same link is pending already (one launch seen by two paths): nothing to do.
    Same,
}

impl PendingLinks {
    fn lock(&self) -> std::sync::MutexGuard<'_, Option<Pending>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Keep `link` as the pending join; the latest wins.
    pub fn offer_at(&self, link: String, now: Instant) -> Offer {
        let mut p = self.lock();
        if let Some(old) = p.as_ref()
            && old.link == link
            && now.saturating_duration_since(old.at) < PENDING_TTL
        {
            return Offer::Same;
        }
        *p = Some(Pending { link, at: now });
        Offer::New
    }

    /// The pending link, cleared; `None` when there is none or it expired.
    pub fn take_at(&self, now: Instant) -> Option<String> {
        self.lock()
            .take()
            .filter(|p| now.saturating_duration_since(p.at) < PENDING_TTL)
            .map(|p| p.link)
    }

    /// [`Self::take_at`], and it stays pending: the dialog can only say what is missing first.
    #[cfg(feature = "relay-plugin")]
    pub fn peek_at(&self, now: Instant) -> Option<String> {
        self.lock()
            .as_ref()
            .filter(|p| now.saturating_duration_since(p.at) < PENDING_TTL)
            .map(|p| p.link.clone())
    }

    /// Forget the pending link (the user closed the dialog).
    pub fn dismiss(&self) {
        *self.lock() = None;
    }

    /// A link is pending and not expired.
    pub fn is_pending_at(&self, now: Instant) -> bool {
        self.lock()
            .as_ref()
            .is_some_and(|p| now.saturating_duration_since(p.at) < PENDING_TTL)
    }
}

/// Why a link was dropped, for the Activity line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dropped {
    /// Longer than [`MAX_LINK`].
    TooLong,
    /// The link came with other command-line arguments.
    ExtraArguments,
    /// [`starorg_relay::parse_join_link`] refused it.
    Refused(starorg_relay::LinkError),
    /// This build has no relay ([`crate::relay::RELAY_AVAILABLE`]): every link is ignored.
    NotAvailable,
}

impl Dropped {
    /// Short reason; never a part of the link.
    pub fn reason(&self) -> String {
        match self {
            Dropped::TooLong => "it is too long".into(),
            Dropped::ExtraArguments => "it came with other command-line arguments".into(),
            Dropped::Refused(e) => RelayLinkRefusal::of(e).message,
            Dropped::NotAvailable => "sharing with a relay is not available in this version".into(),
        }
    }
}

/// The check a link gets before it is held: its length, then the relay crate's parser.
/// Returns the link in the URL parser's form, so the same link read from the command line
/// and from the plugin's event compares equal.
pub fn check_link(raw: &str) -> Result<String, Dropped> {
    if raw.len() > MAX_LINK {
        return Err(Dropped::TooLong);
    }
    let link = raw.trim();
    starorg_relay::parse_join_link(link).map_err(Dropped::Refused)?;
    let link = tauri::Url::parse(link)
        .map(String::from)
        .unwrap_or_else(|_| link.to_string());
    // The parser's form is the same link; checked again all the same.
    starorg_relay::parse_join_link(&link).map_err(Dropped::Refused)?;
    Ok(link)
}

/// The Activity line for a dropped link: its length and the reason only.
pub fn dropped_line(len: usize, why: &Dropped) -> String {
    format!(
        "Telemetry relay: a link was ignored ({len} characters): {}",
        why.reason()
    )
}

/// Check `raw` and hold it as the pending join (at `now`). Writes one Activity line either
/// way. Returns whether the window should come forward and the UI be told.
///
/// A host without the relay ([`RelayHost::available`]) holds nothing: the link is not even
/// parsed, the window stays where it is, and the Activity line says why.
pub fn receive_at(host: &RelayHost, raw: &str, now: Instant) -> bool {
    if !host.available() {
        host.log_line(
            LogLevel::Info,
            dropped_line(raw.len(), &Dropped::NotAvailable),
        );
        return false;
    }
    match check_link(raw) {
        Ok(link) => match host.links().offer_at(link, now) {
            Offer::New => {
                host.log_line(
                    LogLevel::Info,
                    "Telemetry relay: a join link is waiting for you to confirm it \
                     (nothing was turned on)"
                        .into(),
                );
                true
            }
            Offer::Same => false,
        },
        Err(why) => {
            host.log_line(LogLevel::Warn, dropped_line(raw.len(), &why));
            false
        }
    }
}

/// `relay_pending_link`: the pending link with the dialog's view of it, cleared.
pub fn take_pending(host: &RelayHost) -> Option<RelayPendingLink> {
    if !host.available() {
        return None;
    }
    #[cfg(feature = "relay-plugin")]
    if host.missing_plugin().is_some() {
        let link = host.links().peek_at(Instant::now())?;
        let check = host.parse_link(&link);
        return Some(RelayPendingLink { link, check });
    }
    let link = host.links().take_at(Instant::now())?;
    let check = host.parse_link(&link);
    Some(RelayPendingLink { link, check })
}

// ---------------------------------------------------------------------------------------
// Stream overlay links
// ---------------------------------------------------------------------------------------

/// What a `starorg-codex://overlay/...` link asks for: one of the overlay card's two test
/// buttons. There is no link for anything else on the card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayLink {
    /// Sample data on (it turns itself off after [`crate::overlay::SAMPLE_MAX`]).
    Sample,
    /// Sample data off.
    SampleOff,
    /// One sample alert card on every overlay that shows alerts.
    TestAlert,
}

/// The link's host part.
pub const OVERLAY_LINK_HOST: &str = "overlay";

/// Whether `raw` is addressed to the overlay (`starorg-codex://overlay`, then nothing, `/`,
/// `?` or `#`): such a link is never looked at as a join link, valid or not.
pub fn is_overlay_link(raw: &str) -> bool {
    let prefix = format!("{SCHEME}://{OVERLAY_LINK_HOST}");
    let raw = raw.trim();
    raw.get(..prefix.len())
        .is_some_and(|p| p.eq_ignore_ascii_case(&prefix))
        && matches!(
            raw.as_bytes().get(prefix.len()),
            None | Some(b'/' | b'?' | b'#')
        )
}

/// The overlay link in `raw`, or why it is refused. Exactly three links exist; nothing in a
/// link is a value.
pub fn parse_overlay_link(raw: &str) -> Result<OverlayLink, &'static str> {
    if raw.len() > MAX_LINK {
        return Err("it is too long");
    }
    let Ok(u) = tauri::Url::parse(raw.trim()) else {
        return Err("it is not a link the app knows");
    };
    // The URL parser lowers the scheme but not this kind of host.
    if u.scheme() != SCHEME
        || !u
            .host_str()
            .is_some_and(|h| h.eq_ignore_ascii_case(OVERLAY_LINK_HOST))
    {
        return Err("it is not a link the app knows");
    }
    if !u.username().is_empty() || u.password().is_some() || u.port().is_some() {
        return Err("it is not a link the app knows");
    }
    if u.query().is_some() || u.fragment().is_some() {
        return Err("an overlay link carries no options");
    }
    match u.path() {
        "/sample" => Ok(OverlayLink::Sample),
        "/sample-off" => Ok(OverlayLink::SampleOff),
        "/test-alert" => Ok(OverlayLink::TestAlert),
        _ => Err("it is not a link the app knows"),
    }
}

/// What [`receive_overlay`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayOutcome {
    Done(OverlayLink),
    /// Sample data was on (or off) already: nothing changed, the 5 minutes were not restarted.
    NoChange(OverlayLink),
    /// Refused or not possible now; the reason is in the Activity line.
    Ignored,
}

/// Do what an overlay link asks, if the overlay is on and listening. Writes one Activity line
/// (its length and the reason when ignored, never the link). Turns nothing on but sample
/// data; never shows the window.
pub fn receive_overlay<B: crate::contract::overlay::OverlayBackend + ?Sized>(
    b: &B,
    raw: &str,
) -> OverlayOutcome {
    let ignored = |why: &str| {
        b.overlay_activity(
            &format!(
                "Stream overlay: a link was ignored ({} characters): {why}",
                raw.len()
            ),
            true,
        );
        OverlayOutcome::Ignored
    };
    let host = b.overlay_host();
    if !host.available() {
        return ignored("the stream overlay is not part of this build");
    }
    let link = match parse_overlay_link(raw) {
        Ok(l) => l,
        Err(why) => return ignored(why),
    };
    if host.port().is_none() {
        return ignored("the stream overlay is not on (a link never turns it on)");
    }
    match link {
        OverlayLink::Sample if host.sample() => OverlayOutcome::NoChange(link),
        OverlayLink::Sample => {
            host.set_sample(true);
            b.overlay_activity(
                "Stream overlay: sample data turned on by a link from another program on this \
                 PC (it turns itself off after 5 minutes)",
                false,
            );
            OverlayOutcome::Done(link)
        }
        OverlayLink::SampleOff if !host.sample() => OverlayOutcome::NoChange(link),
        OverlayLink::SampleOff => {
            host.set_sample(false);
            b.overlay_activity(
                "Stream overlay: sample data turned off by a link from another program on this PC",
                false,
            );
            OverlayOutcome::Done(link)
        }
        OverlayLink::TestAlert if host.alert_pages() == 0 => {
            ignored("no OBS page is connected to show a test alert")
        }
        OverlayLink::TestAlert => {
            host.test_alert(None, None);
            b.overlay_activity(
                "Stream overlay: test alert sent by a link from another program on this PC",
                false,
            );
            OverlayOutcome::Done(link)
        }
    }
}

// ---------------------------------------------------------------------------------------
// The command line
// ---------------------------------------------------------------------------------------

/// The worker subcommands `worker_main` (lib.rs) runs before any window.
pub const WORKER_SUBCOMMANDS: &[&str] = &[
    "extract-worker",
    "dev-worker",
    "asset-worker",
    starorg_mcp::worker::WORKER_ARG,
];

/// What a command line asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Launch {
    /// A worker subcommand (handled in `main.rs`, never a link).
    Worker,
    /// `--overlay toggle | show | hide`: the game overlay (crate::game_overlay) of the running app.
    Overlay(crate::game_overlay::Switch),
    /// The window.
    Window {
        /// `--minimized` (Settings -> Look and window).
        minimized: bool,
        link: LinkArg,
    },
}

/// A link on the command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkArg {
    None,
    /// Exactly `[exe, link]`.
    Link(String),
    /// A `starorg-codex:` argument next to other arguments (its length, for the Activity line).
    WithOthers(usize),
}

fn is_link_arg(a: &str) -> bool {
    a.get(..SCHEME.len() + 1)
        .is_some_and(|p| p.eq_ignore_ascii_case(&format!("{SCHEME}:")))
}

/// Exactly `[exe, --overlay, word]`; anything else is a launch like any other.
fn overlay_flag(args: &[OsString]) -> Option<crate::game_overlay::Switch> {
    use crate::game_overlay::Switch;
    match args {
        [_, flag, word] if flag == "--overlay" => match word.to_str()? {
            "toggle" => Some(Switch::Toggle),
            "show" => Some(Switch::Show),
            "hide" => Some(Switch::Hide),
            _ => None,
        },
        _ => None,
    }
}

/// Classify a command line (`args[0]` is the program).
pub fn classify(args: &[OsString]) -> Launch {
    if args
        .get(1)
        .and_then(|a| a.to_str())
        .is_some_and(|a| WORKER_SUBCOMMANDS.contains(&a))
    {
        return Launch::Worker;
    }
    if let Some(s) = overlay_flag(args) {
        return Launch::Overlay(s);
    }
    let minimized = crate::tray::minimized_flag(args);
    let found = args
        .iter()
        .skip(1)
        .filter_map(|a| a.to_str())
        .find(|a| is_link_arg(a));
    let link = match found {
        None => LinkArg::None,
        Some(l) if args.len() == 2 => LinkArg::Link(l.to_string()),
        Some(l) => LinkArg::WithOthers(l.len()),
    };
    Launch::Window { minimized, link }
}

/// A first launch that shows no window: `--minimized`, and `--overlay`, a key pressed in the game,
/// which must not put the app over it.
pub fn starts_hidden(args: &[OsString]) -> bool {
    matches!(classify(args), Launch::Overlay(_)) || crate::tray::minimized_flag(args)
}

// ---------------------------------------------------------------------------------------
// Start-up registration for dev and portable runs
// ---------------------------------------------------------------------------------------

/// What [`register_scheme`] decided.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Registration {
    Register,
    Skip(&'static str),
}

/// Linux: register this program as the link's handler? `default` is what
/// `xdg-mime query default x-scheme-handler/starorg-codex` printed (`None` when it failed),
/// `own` the handler file the deep-link plugin writes (`<binary>-handler.desktop`).
pub fn linux_decision(
    exe: &std::path::Path,
    appimage: bool,
    sandboxed: bool,
    default: Option<&str>,
    own: &str,
) -> Registration {
    if sandboxed {
        return Registration::Skip("running in a Flatpak or Snap");
    }
    if !appimage && (exe.starts_with("/usr") || exe.starts_with("/opt")) {
        return Registration::Skip("installed from a package, which registers the link");
    }
    let Some(default) = default else {
        return Registration::Skip("xdg-mime is not available");
    };
    let default = default.trim();
    if !default.is_empty() && default != own {
        return Registration::Skip("another program handles the link");
    }
    Registration::Register
}

/// Windows: register this program as the link's handler? `existing` is the program the
/// link's `shell\open\command` names now (`None`: no handler), `exists` whether a file is
/// there.
pub fn windows_decision(
    store: bool,
    exe: &str,
    existing: Option<&str>,
    exists: impl Fn(&str) -> bool,
) -> Registration {
    if store || exe.to_ascii_lowercase().contains("\\windowsapps\\") {
        return Registration::Skip("the Store package registers the link");
    }
    match existing {
        None => Registration::Register,
        Some(e) if e.eq_ignore_ascii_case(exe) => Registration::Skip("already registered"),
        Some(e) if exists(e) => Registration::Skip("another copy of the app handles the link"),
        // The program it names is gone (a moved portable copy): take it over.
        Some(_) => Registration::Register,
    }
}

/// The program in a `shell\open\command` value: `"C:\path\app.exe" "%1"` -> `C:\path\app.exe`.
pub fn command_program(cmd: &str) -> Option<&str> {
    let cmd = cmd.trim();
    if let Some(rest) = cmd.strip_prefix('"') {
        rest.split('"').next().filter(|s| !s.is_empty())
    } else {
        cmd.split_whitespace().next()
    }
}

/// Register the scheme for this program when it is a dev or portable run, off the start-up
/// path. Logs one line to stderr with what it did; never fails the app.
pub fn register_scheme<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    let app = app.clone();
    let _ = std::thread::Builder::new()
        .name("starorg-link-register".into())
        .spawn(move || {
            let decision = decide(&app);
            if decision == Registration::Register {
                use tauri_plugin_deep_link::DeepLinkExt;
                match app.deep_link().register(SCHEME) {
                    Ok(()) => eprintln!("{SCHEME}:// link registered for this program"),
                    Err(e) => eprintln!("{SCHEME}:// link not registered: {e}"),
                }
            } else if let Registration::Skip(why) = decision {
                eprintln!("{SCHEME}:// link not registered here: {why}");
            }
        });
}

#[cfg(target_os = "linux")]
fn decide<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> Registration {
    let Ok(exe) = tauri::utils::platform::current_exe() else {
        return Registration::Skip("the program's path is unknown");
    };
    let own = format!(
        "{}-handler.desktop",
        exe.file_name().unwrap_or_default().to_string_lossy()
    );
    let sandboxed = std::env::var_os("FLATPAK_ID").is_some() || std::env::var_os("SNAP").is_some();
    let default = std::process::Command::new("xdg-mime")
        .args(["query", "default", &format!("x-scheme-handler/{SCHEME}")])
        .stderr(std::process::Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
    linux_decision(
        &exe,
        tauri::Manager::env(app).appimage.is_some(),
        sandboxed,
        default.as_deref(),
        &own,
    )
}

#[cfg(windows)]
fn decide<R: tauri::Runtime>(_app: &tauri::AppHandle<R>) -> Registration {
    let Ok(exe) = tauri::utils::platform::current_exe() else {
        return Registration::Skip("the program's path is unknown");
    };
    let exe = exe.display().to_string();
    let exe = exe.strip_prefix(r"\\?\").unwrap_or(&exe).to_string();
    // HKEY_CLASSES_ROOT: the per-user handler (NSIS, a portable run) over a per-machine one.
    let existing = windows_registry::CLASSES_ROOT
        .open(format!(r"{SCHEME}\shell\open\command"))
        .and_then(|k| k.get_string(""))
        .ok();
    let program = existing.as_deref().and_then(command_program);
    windows_decision(cfg!(feature = "store"), &exe, program, |p| {
        std::path::Path::new(p).is_file()
    })
}

#[cfg(not(any(target_os = "linux", windows)))]
fn decide<R: tauri::Runtime>(_app: &tauri::AppHandle<R>) -> Registration {
    Registration::Skip("not supported on this system")
}

// ---------------------------------------------------------------------------------------
// The app shell
// ---------------------------------------------------------------------------------------

fn host<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> Option<RelayHost> {
    use crate::contract::relay::RelayBackend;
    use tauri::Manager;
    let b = app.try_state::<crate::contract::BackendState>()?;
    Some(RelayBackend::relay_host(b.0.as_ref()).clone())
}

/// An overlay link is done at once ([`receive_overlay`]; the window stays where it is). An open
/// or place link goes to [`deliver_open`], a ship list to [`deliver_fleet`], a plugin link to
/// [`deliver_plugin`]. Anything else is a relay link: hold `raw` if it is a valid join link, then bring the window forward and tell
/// the UI.
fn deliver<R: tauri::Runtime>(app: &tauri::AppHandle<R>, raw: &str) {
    if is_overlay_link(raw) {
        use tauri::Manager;
        if let Some(b) = app.try_state::<crate::contract::BackendState>() {
            receive_overlay(b.0.as_ref(), raw);
        }
        return;
    }
    if crate::openlink::is_open_link(raw) || crate::navlink::is_nav_link(raw) {
        deliver_open(app, raw);
        return;
    }
    if crate::fleetlink::is_fleet_link(raw) {
        deliver_fleet(app, raw);
        return;
    }
    if crate::pluginlink::is_plugin_link(raw) {
        deliver_plugin(app, raw);
        return;
    }
    let Some(host) = host(app) else {
        return;
    };
    if receive_at(&host, raw, Instant::now()) {
        use tauri::Emitter;
        crate::tray::show_main(app);
        let _ = app.emit(RELAY_LINK_EVENT, ());
    }
}

/// Hold `raw` if it is a valid open link ([`crate::openlink`]); then bring the window forward
/// and tell the UI which screen and search. Nothing else: no confirm dialog, no setting.
fn deliver_open<R: tauri::Runtime>(app: &tauri::AppHandle<R>, raw: &str) {
    use tauri::{Emitter, Manager};
    let Some(pending) = app.try_state::<crate::openlink::PendingOpen>() else {
        return;
    };
    let host = host(app);
    let log = |level, msg| {
        if let Some(h) = &host {
            h.log_line(level, msg);
        }
    };
    if let Some(link) = crate::openlink::receive_at(&pending, raw, Instant::now(), log) {
        crate::tray::show_main(app);
        let _ = app.emit(crate::contract::open::OPEN_LINK_EVENT, link);
    }
}

/// Hold `raw` if it is a valid ship list link ([`crate::fleetlink`]); then bring the window forward
/// and tell the UI to fetch it. The event has no list in it: other windows hear events too.
fn deliver_fleet<R: tauri::Runtime>(app: &tauri::AppHandle<R>, raw: &str) {
    use crate::contract::open::{FLEET_LINK_EVENT, FleetLink};
    use tauri::{Emitter, Manager};
    let Some(pending) = app.try_state::<crate::openlink::PendingOpen<FleetLink>>() else {
        return;
    };
    let host = host(app);
    let new = crate::fleetlink::receive_at(&pending, raw, Instant::now(), |level, msg| {
        if let Some(h) = &host {
            h.log_line(level, msg);
        }
    });
    if new {
        crate::tray::show_main(app);
        let _ = app.emit(FLEET_LINK_EVENT, ());
    }
}

/// A link for a sandboxed plugin ([`crate::pluginlink`]): count it, drop it unless it reads as one,
/// bring the window forward, then look for the plugin on another thread and tell the UI to fetch
/// what came of it. In this order for every link: whoever sent it learns nothing about what is
/// installed.
fn deliver_plugin<R: tauri::Runtime>(app: &tauri::AppHandle<R>, raw: &str) {
    use crate::contract::plugin_links::PLUGIN_LINK_EVENT;
    use crate::pluginlink::{Arrival, LinkDesk, OVER_LINE, parse, refused_line};
    use tauri::{Emitter, Manager};
    let Some(desk) = app.try_state::<LinkDesk>().map(|d| d.inner().clone()) else {
        return;
    };
    let now = Instant::now();
    if let Arrival::Over { say } = desk.arrives(now) {
        if let Some(h) = host(app).filter(|_| say) {
            h.log_line(LogLevel::Warn, OVER_LINE.into());
        }
        return;
    }
    // Says nothing of any plugin: it reads the text and nothing else.
    let link = match parse(raw) {
        Ok(link) => link,
        Err(why) => {
            if let Some(h) = host(app) {
                let (level, line) = refused_line(raw, why);
                h.log_line(level, line);
            }
            return;
        }
    };
    crate::tray::show_main(app);
    let app = app.clone();
    let look = move || {
        let backend = app.try_state::<crate::contract::BackendState>();
        let backend = backend.map(|b| b.0.clone());
        let packages = backend.as_ref().and_then(|b| b.plugins_packages());
        let (level, line) = desk.receive(&link, packages.map(|p| p.links()), now);
        if let Some(h) = host(&app) {
            h.log_line(level, line);
        }
        let _ = app.emit(PLUGIN_LINK_EVENT, ());
    };
    // Without a thread the link is dropped, like one too many.
    let _ = std::thread::Builder::new()
        .name("plugin-link".into())
        .spawn(look);
}

/// Whether the deep-link plugin takes `arg` from an `[exe, arg]` command line itself (its
/// rule: a URL whose scheme is the configured one) and hands it over by `get_current()` or
/// the open-url event. Anything else with the scheme's prefix is ours to refuse.
pub fn plugin_takes(arg: &str) -> bool {
    tauri::Url::parse(arg).is_ok_and(|u| u.scheme() == SCHEME)
}

/// Whether a link is read from the command line, never in the URL parser's form that the deep-link
/// plugin hands over. The same answer for both forms, so one arrival is handled once.
fn command_line_only(link: &str) -> bool {
    crate::fleetlink::is_fleet_link(link) || crate::pluginlink::is_plugin_link(link)
}

/// The links of a cold start with exactly `[exe, raw]`; `plugin` is its `get_current()`.
fn first_links(raw: String, plugin: Option<Vec<tauri::Url>>) -> Vec<String> {
    match plugin {
        // The plugin read it while it started.
        Some(urls) if !urls.is_empty() && !command_line_only(&raw) => {
            urls.into_iter().map(String::from).collect()
        }
        // Read as it was sent, or not a URL the plugin takes: refused by `deliver`, with its
        // Activity line.
        _ => vec![raw],
    }
}

/// One link of the plugin's open-url event. On Linux and Windows the single-instance plugin
/// fires it just before [`on_second_instance`], which has the same link as it was sent.
fn on_url<R: tauri::Runtime>(app: &tauri::AppHandle<R>, url: &str) {
    if !command_line_only(url) {
        deliver(app, url);
    }
}

fn log_dropped<R: tauri::Runtime>(app: &tauri::AppHandle<R>, len: usize, why: Dropped) {
    if let Some(h) = host(app) {
        h.log_line(LogLevel::Warn, dropped_line(len, &why));
    }
}

/// In the `setup` hook, after the tray (which may have hidden the window): the link this
/// process was started with, the open-url listener and the start-up registration.
pub fn at_setup<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    use tauri_plugin_deep_link::DeepLinkExt;
    let dl = app.deep_link();
    match classify(&std::env::args_os().collect::<Vec<_>>()) {
        Launch::Window {
            link: LinkArg::Link(raw),
            ..
        } => {
            for link in first_links(raw, dl.get_current().ok().flatten()) {
                deliver(app, &link);
            }
        }
        Launch::Window {
            link: LinkArg::WithOthers(len),
            ..
        } => log_dropped(app, len, Dropped::ExtraArguments),
        // It was not there to toggle or to show; asked to go, it stays away until the game ends.
        Launch::Overlay(s @ crate::game_overlay::Switch::Hide) => to_overlay(app, s),
        _ => {}
    }
    let handle = app.clone();
    dl.on_open_url(move |event| {
        for u in event.urls() {
            on_url(&handle, u.as_str());
        }
    });
    // Every build registers dev and portable runs: open links work without the relay (a
    // relay link in such a build reaches `deliver` and is ignored there).
    register_scheme(app);
}

pub(crate) fn to_overlay<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    s: crate::game_overlay::Switch,
) {
    use tauri::Manager;
    if let Some(b) = app.try_state::<crate::contract::BackendState>() {
        b.0.telemetry_host().game_overlay().switch(s);
    }
}

/// The single-instance callback: another launch of the app, in this (the first) process.
/// A link the plugin takes arrives by the open-url event (fired just before this), but for a ship
/// list or a plugin link ([`command_line_only`]); any other link is refused here. A link never brings the window forward unless it is held. A plain
/// launch shows the window; `--minimized` (an autostart) changes nothing; `--overlay` shows or
/// hides the game overlay and leaves the window where it is, in or out of the tray.
pub fn on_second_instance<R: tauri::Runtime>(app: &tauri::AppHandle<R>, args: Vec<String>) {
    let args: Vec<OsString> = args.into_iter().map(OsString::from).collect();
    match classify(&args) {
        Launch::Worker => {}
        Launch::Overlay(s) => to_overlay(app, s),
        Launch::Window {
            link: LinkArg::Link(l),
            ..
        } => {
            if !plugin_takes(&l) || command_line_only(&l) {
                deliver(app, &l);
            }
        }
        Launch::Window {
            link: LinkArg::WithOthers(len),
            ..
        } => log_dropped(app, len, Dropped::ExtraArguments),
        Launch::Window {
            minimized: true,
            link: LinkArg::None,
        } => {}
        Launch::Window {
            link: LinkArg::None,
            ..
        } => crate::tray::show_main(app),
    }
}

#[cfg(test)]
#[path = "deeplink_tests.rs"]
mod tests;
