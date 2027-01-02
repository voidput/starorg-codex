//! Content packs in contract form (docs/plans/specs/v2-content-packs.md, K1 and K2): the Packs
//! section of Settings -> Add-ons, and the hand-off of a pack's looks and panels to the
//! designer. Self-contained like [`super::lan`]: types, the [`PacksBackend`] half of the
//! backend and the commands live here; both backends implement it over [`crate::packs`].
//! Mirrored in `app/src/lib/contract/packs.ts`.
//!
//! - **Preview before install.** `packs_preview_file` / `packs_preview_folder` open a native
//!   dialog (the webview never sends a path), read and check the pack into memory and return
//!   exactly what it holds and what is skipped, with a token. Nothing is written.
//!   `packs_install { token }` installs that checked copy, not the file again.
//! - **Nothing is overwritten silently**: an installed id needs `replace: true`
//!   (`needs-decision` otherwise); the same bytes again are refused.
//! - Installing writes only `<data>/packs/`; it changes no setting and turns nothing in use on.
//! - `packs_remove_plan` says what would dangle (a setting or a saved layout that names the
//!   pack or one of its items) before `packs_remove`; removing changes no setting either.
//! - `packs_sound_data` returns a pack sound's bytes by pack id and alert id only, like
//!   `telemetry_sound_data`; `packs_documents` returns the looks or panels of every pack with
//!   that kind switched on, as JSON text, for the designer's parsers (K2 hand-off).
//! - `packs_export` builds a `.codexpack` by allowlist from the user's own sounds, the user's
//!   own looks and panels the window hands over (rebuilt there by the sharing clean-up), and,
//!   if ticked, bundled voice callouts, which `packs_export_options` offers unticked.
//! - After an install, a remove or a kind switch every window is told ([`PACKS_EVENT`]): the
//!   designer and the display window read the pack looks and panels again.

use super::cockpit::CockpitDoc;
use super::types::*;
use super::{BackendState, run};
use crate::designer::refs::{self, Item, Place};
use crate::packs::store::{IndexState, InstallError, Installed, Store};
use crate::packs::{self, PackContents, export};
pub use crate::packs::{PackDoc, PackInfo, PackKind, PackOrigin, PackSkip, PackSound};
use serde::{Deserialize, Serialize};
use starorg_core::telemetry::sound_library::SoundFile;
use starorg_core::telemetry::sounds::{SoundChoice, SoundSettings};
use std::ffi::OsStr;
use std::path::PathBuf;
use std::sync::Mutex;

/// A pack as the Packs list shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackView {
    pub info: PackInfo,
    /// `null` for a pack folder in `packs/dev/` (shown as "local").
    pub origin: Option<PackOrigin>,
    pub local: bool,
    pub kinds: Vec<PackKind>,
    /// Kinds offered in the app (each has its own switch).
    pub kinds_on: Vec<PackKind>,
    pub sounds: Vec<PackSound>,
    pub docs: Vec<PackDoc>,
    pub skipped: Vec<PackSkip>,
    pub has_icon: bool,
    pub has_license: bool,
}

/// What `packs/installed.json` turned out to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PacksIndexState {
    Ok,
    /// Some entries do not read: kept as they are, not listed.
    Partial,
    /// The file does not read: nothing is listed, and nothing is written over it.
    Damaged,
}

/// The state of the list itself. `packs_start_clean` is the way on from `partial` and `damaged`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PacksIndex {
    pub state: PacksIndexState,
    /// Entries that do not read.
    pub unread: u32,
    /// Lists put aside in `packs/` (file names), oldest first; the user's to delete.
    pub copies: Vec<String>,
}

/// `packs_list` and every change: the installed packs, the dev folders, and the dev folders
/// that could not be read (`file` is the folder's name).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PacksStatus {
    pub packs: Vec<PackView>,
    pub dev: Vec<PackView>,
    pub dev_errors: Vec<PackSkip>,
    pub index: PacksIndex,
}

/// What a pack holds, before anything is written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackPreview {
    /// Pass to `packs_install` (or `packs_cancel_preview`).
    pub token: String,
    pub origin: PackOrigin,
    pub pack: PackView,
    /// Kinds this version does not know.
    pub unknown_kinds: Vec<String>,
    /// Unpacked size.
    pub bytes: u64,
    /// The version of this id installed now, if any (installing then needs `replace`).
    pub installed: Option<String>,
    /// The very same pack is installed (nothing to do).
    pub same: bool,
    /// Plain sentences: sound settings that name this id already (kept from a pack that was
    /// removed or switched off, or typed in by hand), and what they do once this pack is
    /// added. The author of a pack picks its id, so this is said before the install.
    pub named_by: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackPreviewRef {
    pub token: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackInstallRequest {
    pub token: String,
    /// The user confirmed replacing the installed copy of this id.
    pub replace: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackRef {
    pub id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackKindRequest {
    pub id: String,
    pub kind: PackKind,
    pub on: bool,
}

/// What removing a pack takes away, and what will point at nothing afterwards.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackRemovePlan {
    pub id: String,
    pub name: String,
    pub version: String,
    pub sounds: u32,
    pub looks: u32,
    pub panels: u32,
    pub screens: u32,
    pub overlays: u32,
    /// Plain sentences: a setting or a saved layout that names the pack or one of its items,
    /// and how it falls back. Empty: nothing dangles.
    pub dangling: Vec<String>,
}

/// One pack sound: of an installed pack, or (`preview` = its token) of the pack previewed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackSoundRef {
    pub pack: String,
    pub alert: String,
    pub preview: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackSoundData {
    pub pack: String,
    pub alert: String,
    pub mime: String,
    /// Base64.
    pub data: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackDocumentsRequest {
    pub kind: PackKind,
    /// The preview's token, for the looks or panels of the pack being previewed (their `id` is
    /// the file's name: nothing is installed yet).
    #[serde(default)]
    pub preview: Option<String>,
}

/// A look or panel from a pack, for the designer: its text is the pack's file as it came
/// (within the 256 KB cap), never run; the designer's parser checks it when it is opened.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackDocument {
    pub pack: String,
    pub pack_name: String,
    /// Given at install, never the pack's own; `dev-` and 16 hex digits of the folder's
    /// name, the pack's id, the kind and the file name for a dev folder (the same as long as those
    /// keep their names).
    pub id: String,
    pub kind: PackKind,
    pub name: String,
    pub text: String,
    pub local: bool,
    /// The pack's licence as it says (cleaned); `None`: none given.
    pub license: Option<String>,
    /// From an installed plugin's package: `pack` is the plugin's id and `pack_name` what
    /// the plugin list calls it.
    #[serde(default)]
    pub plugin: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PackExportSource {
    /// One of the user's own sound files.
    Own,
    /// A bundled voice pack's line (made with the paid voice plan).
    Voice,
}

/// A sound the Export dialog offers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackExportSound {
    pub alert: String,
    /// The alert rule or event kind in words.
    pub label: String,
    pub source: PackExportSource,
    /// Own sound: its library id.
    pub file: Option<String>,
    /// Voice line: the bundled pack id.
    pub pack: Option<String>,
    /// The own sound's name or the voice pack's name.
    pub name: String,
    /// Ticked when the dialog opens: own sounds yes, voice-plan callouts no (decision 10).
    pub ticked: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackExportOptions {
    pub sounds: Vec<PackExportSound>,
    /// Own sounds no alert uses are not offered (a pack sound is for an alert).
    pub unused_own: u32,
}

/// One ticked sound. A voice line carries its bytes (base64): the bundled files live in the
/// window's assets, not on disk; Rust checks them like any sound.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackExportPick {
    pub alert: String,
    pub source: PackExportSource,
    pub file: Option<String>,
    pub pack: Option<String>,
    pub data: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackExportRequest {
    pub id: String,
    pub name: String,
    /// The pack's version (`1.0.0`); empty: `1.0.0`.
    #[serde(default)]
    pub version: String,
    pub author: String,
    pub license: String,
    pub about: String,
    pub sounds: Vec<PackExportPick>,
    /// The user's own looks, panels and screens that were ticked.
    #[serde(default)]
    pub docs: Vec<PackExportDoc>,
}

/// One ticked look, panel or screen: its text as the designer's sharing writes it (rebuilt by
/// allowlist in the window). It carries no id; Rust names the file from its `name`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackExportDoc {
    pub kind: PackKind,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackExported {
    /// The file's name only (never its folder).
    pub file_name: String,
    pub bytes: u64,
    pub sounds: u32,
    pub looks: u32,
    pub panels: u32,
    pub screens: u32,
    pub overlays: u32,
}

/// Event name: a window installed, removed or switched a pack (no payload; read
/// `packs_documents` again).
pub const PACKS_EVENT: &str = "packs";

// ---- previews held in memory -------------------------------------------------------------

/// Previews waiting for Install, by token: at most [`PENDING_MAX`] per store (the oldest goes
/// first) and [`PENDING_ALL_MAX`] in all (tests run many stores at once).
struct Pending {
    token: String,
    root: PathBuf,
    origin: PackOrigin,
    contents: PackContents,
}

const PENDING_MAX: usize = 4;
const PENDING_ALL_MAX: usize = 16;
/// Longest voice line accepted from the window for an export (base64 of the 2 MB sound cap).
const VOICE_B64_MAX: usize = 3 * 1024 * 1024;

static PENDING: Mutex<Vec<Pending>> = Mutex::new(Vec::new());

fn pending() -> std::sync::MutexGuard<'static, Vec<Pending>> {
    PENDING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn invalid(m: impl Into<String>) -> AppError {
    AppError::new(ErrorCode::Invalid, m)
}

fn io(e: std::io::Error) -> AppError {
    AppError::new(ErrorCode::Internal, e.to_string())
}

/// Why the store changed nothing, for the window.
fn refused(e: InstallError) -> AppError {
    match e {
        InstallError::Same(_) => invalid(e.to_string()),
        InstallError::NeedsReplace { .. }
        | InstallError::Unreadable
        | InstallError::UnreadableEntry(_) => {
            AppError::new(ErrorCode::NeedsDecision, e.to_string())
        }
        InstallError::Io(e) => io(e),
    }
}

fn view_of(p: &Installed) -> PackView {
    PackView {
        info: clean_info(&p.info),
        origin: Some(p.origin),
        local: false,
        kinds: p.kinds.clone(),
        kinds_on: p.kinds_on.clone(),
        sounds: p.sounds.clone(),
        docs: p.docs.clone(),
        skipped: p.skipped.clone(),
        has_icon: p.has_icon,
        has_license: p.has_license,
    }
}

/// `installed.json` sits in a folder the user can edit: its text is cleaned again for display.
fn clean_info(i: &PackInfo) -> PackInfo {
    use crate::packs::manifest as m;
    use crate::packs::text::{clean, clean_opt};
    PackInfo {
        id: i.id.clone(),
        name: clean(&i.name, m::NAME_MAX),
        pack_version: i.pack_version.clone(),
        author: clean_opt(i.author.as_deref(), 200),
        license: clean_opt(i.license.as_deref(), m::LICENSE_MAX),
        about: clean_opt(i.about.as_deref(), m::ABOUT_MAX),
        sounds_kind: if i.sounds_kind == "voice" {
            "voice".into()
        } else {
            "tones".into()
        },
        legacy: i.legacy,
    }
}

/// `dev`: the folder's name in `packs/dev/` (`None`: a pack being previewed).
fn contents_view(c: &PackContents, dev: Option<&OsStr>) -> PackView {
    PackView {
        info: c.info.clone(),
        origin: None,
        local: dev.is_some(),
        kinds: c.kinds.clone(),
        kinds_on: c.kinds.clone(),
        sounds: c.sounds.iter().map(|(s, _)| s.clone()).collect(),
        docs: c
            .docs
            .iter()
            .map(|(d, _)| {
                let mut d = d.clone();
                if let Some(folder) = dev {
                    d.id = Some(dev_doc_id(folder, &c.info.id, &d));
                }
                d
            })
            .collect(),
        skipped: c.skipped.clone(),
        has_icon: c.icon.is_some(),
        has_license: c.license_text.is_some(),
    }
}

fn dev_doc_id(folder: &OsStr, pack: &str, d: &PackDoc) -> String {
    // An id of the layouts document's grammar, so a design can place it.
    // No part can hold a zero byte, so two folders of one pack never meet.
    let mut key = folder.as_encoded_bytes().to_vec();
    key.extend_from_slice(format!("\0{pack}\0{}\0{}", d.kind.word(), d.file).as_bytes());
    let sha = starorg_core::fsutil::sha256_hex(&key);
    format!("dev-{}", &sha[..16])
}

/// The list as it is now.
pub fn status_of(store: &Store) -> PacksStatus {
    let mut dev = Vec::new();
    let mut dev_errors = Vec::new();
    for (folder, r) in store.dev_folders() {
        match r {
            Ok(c) => dev.push(contents_view(&c, Some(&folder))),
            Err(e) => dev_errors.push(PackSkip {
                file: e.folder,
                reason: e.reason,
            }),
        }
    }
    PacksStatus {
        packs: store.list().iter().map(view_of).collect(),
        dev,
        dev_errors,
        index: index_of(store),
    }
}

fn index_of(store: &Store) -> PacksIndex {
    let (state, unread) = store.index_state();
    PacksIndex {
        state: match state {
            IndexState::Missing | IndexState::Whole => PacksIndexState::Ok,
            IndexState::Partial => PacksIndexState::Partial,
            IndexState::Damaged => PacksIndexState::Damaged,
        },
        unread: unread as u32,
        copies: store.damaged_copies(),
    }
}

fn mime_of(format: &str) -> &'static str {
    match format {
        "wav" => "audio/wav",
        "mp3" => "audio/mpeg",
        _ => "audio/ogg",
    }
}

/// A short label of an alert rule or event kind: its id in words ("Missile locked").
fn alert_label(id: &str) -> String {
    let words = id.replace('_', " ");
    let mut c = words.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

/// The sound settings that name the id of `c`, a pack about to be added, and what they do then
/// ([`PackPreview::named_by`]). Looks and panels get fresh ids, so no layout can name them.
pub fn named_by(c: &PackContents, sounds: &SoundSettings) -> Vec<String> {
    let id = c.info.id.as_str();
    let has = |alert: &str| c.sounds.iter().any(|(s, _)| s.alert == alert);
    let voice = c.info.sounds_kind == "voice" && !c.sounds.is_empty();
    // A bundled voice pack of the same id is the one a voice choice means, before and after.
    let bundled = starorg_core::telemetry::voice::pack(id).is_some();
    let mut out = Vec::new();
    if !bundled && sounds.voice.as_deref() == Some(id) {
        out.push(if voice {
            "The callout voice is set to this pack's id already: once added, its recordings speak your callouts.".to_string()
        } else {
            "The callout voice is set to this pack's id already, but this pack is not a voice: callouts stay as they are.".to_string()
        });
    }
    let (mut plays, mut lacks) = (Vec::new(), Vec::new());
    let mut note = |label: String, alert: Option<&str>, choice: &SoundChoice| {
        let there = match choice {
            SoundChoice::PackSound { pack, sound } if pack == id => has(sound),
            SoundChoice::Voice { pack } | SoundChoice::ToneVoice { pack, .. }
                if pack == id && !bundled =>
            {
                voice && alert.is_some_and(has)
            }
            _ => return,
        };
        if there { &mut plays } else { &mut lacks }.push(label);
    };
    for (sev, choice) in [
        ("info", &sounds.info),
        ("warn", &sounds.warn),
        ("critical", &sounds.critical),
    ] {
        note(format!("the default {sev} sound"), None, choice);
    }
    for (alert, choice) in sounds.rules.iter().chain(&sounds.events) {
        note(alert_label(alert), Some(alert), choice);
    }
    for (what, alert, choice) in stream_choices(sounds) {
        note(what, alert, choice);
    }
    let list = |v: &[String]| {
        const SHOWN: usize = 6;
        let more = v.len().saturating_sub(SHOWN);
        let names = v[..v.len() - more].join(", ");
        if more > 0 {
            format!("{names} and {more} more")
        } else {
            names
        }
    };
    if !plays.is_empty() {
        out.push(format!(
            "Your sound settings name this pack's id already: once added, its sounds play for {}.",
            list(&plays)
        ));
    }
    if !lacks.is_empty() {
        out.push(format!(
            "Your sound settings name this pack's id for a sound it does not have: the default stays for {}.",
            list(&lacks)
        ));
    }
    out
}

/// The choices set apart for the stream overlay: what each is for, its alert and the choice.
fn stream_choices(
    sounds: &SoundSettings,
) -> impl Iterator<Item = (String, Option<&str>, &SoundChoice)> {
    let s = &sounds.stream;
    [
        ("info", &s.info),
        ("warn", &s.warn),
        ("critical", &s.critical),
    ]
    .into_iter()
    .filter_map(|(sev, c)| {
        let what = format!("the default {sev} sound on stream");
        Some((what, None, c.as_ref()?))
    })
    .chain(s.rules.iter().filter_map(|(id, c)| {
        let what = format!("{} on stream", alert_label(id));
        Some((what, Some(id.as_str()), c.as_ref()?))
    }))
}

/// What names pack `p` today: sound settings and saved layouts (by the items' ids).
pub fn dangling(
    p: &Installed,
    sounds: &SoundSettings,
    layouts: Option<&CockpitDoc>,
) -> Vec<String> {
    let mut out = Vec::new();
    // A bundled voice pack of the same id keeps playing: only a pack id that is not bundled
    // dangles.
    let bundled = starorg_core::telemetry::voice::pack(&p.id).is_some();
    if !bundled {
        if sounds.voice.as_deref() == Some(p.id.as_str()) {
            out.push(format!(
                "The callout voice is set to {}: callouts are spoken by this computer's voice instead.",
                p.info.name
            ));
        }
        for (rule, c) in &sounds.rules {
            let names = match c {
                SoundChoice::Voice { pack } | SoundChoice::ToneVoice { pack, .. } => pack == &p.id,
                _ => false,
            };
            if names {
                out.push(format!(
                    "\"{}\" plays {}'s line: it plays its default sound instead.",
                    alert_label(rule),
                    p.info.name
                ));
            }
        }
    }
    // Pack sounds chosen for an alert, a severity or a Game.log event (by this pack's id,
    // bundled or not: a pack sound always comes from an installed pack).
    let names_sound = |c: &SoundChoice| c.pack_sound().is_some_and(|(pk, _)| pk == p.id);
    for (sev, c) in [
        ("info", &sounds.info),
        ("warn", &sounds.warn),
        ("critical", &sounds.critical),
    ] {
        if names_sound(c) {
            out.push(format!(
                "The default {sev} sound is from {}: it plays the {sev} tone instead.",
                p.info.name
            ));
        }
    }
    for (id, c) in sounds.rules.iter().chain(sounds.events.iter()) {
        if names_sound(c) {
            out.push(format!(
                "\"{}\" plays a sound from {}: it plays its default sound instead.",
                alert_label(id),
                p.info.name
            ));
        }
    }
    for (what, _, c) in stream_choices(sounds) {
        if names_sound(c) || (!bundled && c.pack() == Some(p.id.as_str())) {
            out.push(format!(
                "\"{what}\" is from {}: the stream plays the default sound instead.",
                p.info.name
            ));
        }
    }
    if let Some(doc) = layouts {
        for d in &p.docs {
            let Some(id) = &d.id else { continue };
            let name = crate::packs::text::clean(&d.name, packs::read::DOC_NAME_MAX);
            let (item, what, then) = match d.kind {
                PackKind::Look => (
                    Item::Look,
                    "look",
                    "it is drawn in the default look instead",
                ),
                PackKind::Panel => (Item::Panel, "panel", "its place shows \"missing\""),
                // A design holds no screen; where one is shown is the window's to say.
                PackKind::Sounds | PackKind::Mfd | PackKind::Overlay => continue,
            };
            for place in refs::uses(doc, item, id) {
                out.push(match place {
                    Place::Design { design } => {
                        format!("The design \"{design}\" uses the {what} \"{name}\": {then}.")
                    }
                    Place::Page { design, page } => format!(
                        "The page \"{page}\" of the design \"{design}\" uses the {what} \"{name}\": {then}."
                    ),
                    Place::Overlay { name: overlay } => format!(
                        "The panel overlay \"{overlay}\" uses the {what} \"{name}\": {}.",
                        if item == Item::Panel {
                            "it draws nothing"
                        } else {
                            then
                        }
                    ),
                    Place::OverlayDesign { name: overlay } => format!(
                        "The overlay design \"{overlay}\" uses the {what} \"{name}\": {}.",
                        if item == Item::Panel {
                            "its place stays empty"
                        } else {
                            then
                        }
                    ),
                });
            }
        }
    }
    out
}

/// The sounds the Export dialog offers: own sounds an alert or event uses (ticked), then the
/// bundled voice lines the user's choices use (unticked).
pub fn export_options(sounds: &SoundSettings, own: &[SoundFile]) -> PackExportOptions {
    let known = packs::read::known_alerts();
    let mut out: Vec<PackExportSound> = Vec::new();
    let mut used_files: Vec<&str> = Vec::new();
    let mut add = |alert: &str, c: &SoundChoice, out: &mut Vec<PackExportSound>| {
        if !known.iter().any(|k| k == alert) {
            return;
        }
        match c {
            SoundChoice::File { file } => {
                if let Some(f) = own.iter().find(|f| f.id == *file) {
                    used_files.push(&f.id);
                    out.push(PackExportSound {
                        alert: alert.into(),
                        label: alert_label(alert),
                        source: PackExportSource::Own,
                        file: Some(f.id.clone()),
                        pack: None,
                        name: f.name.clone(),
                        ticked: true,
                    });
                }
            }
            SoundChoice::Voice { pack } | SoundChoice::ToneVoice { pack, .. } => {
                if let Some(v) = starorg_core::telemetry::voice::pack(pack)
                    && v.lines.contains_key(alert)
                {
                    out.push(voice_item(alert, v));
                }
            }
            _ => {}
        }
    };
    for (rule, c) in &sounds.rules {
        add(rule, c, &mut out);
    }
    for (kind, c) in &sounds.events {
        add(kind, c, &mut out);
    }
    // The callout voice's lines, for the rules that have no line chosen of their own.
    if let Some(v) = sounds
        .voice
        .as_deref()
        .and_then(starorg_core::telemetry::voice::pack)
    {
        for alert in v.lines.keys() {
            if !out
                .iter()
                .any(|s| s.alert == *alert && s.source == PackExportSource::Voice)
            {
                out.push(voice_item(alert, v));
            }
        }
    }
    out.sort_by(|a, b| {
        a.alert
            .cmp(&b.alert)
            .then(a.ticked.cmp(&b.ticked).reverse())
    });
    let unused_own = own
        .iter()
        .filter(|f| !used_files.contains(&f.id.as_str()))
        .count() as u32;
    PackExportOptions {
        sounds: out,
        unused_own,
    }
}

fn voice_item(alert: &str, v: &starorg_core::telemetry::voice::VoicePack) -> PackExportSound {
    PackExportSound {
        alert: alert.into(),
        label: alert_label(alert),
        source: PackExportSource::Voice,
        file: None,
        pack: Some(v.id.clone()),
        name: v.name.clone(),
        ticked: false,
    }
}

/// The Packs half of the backend. The provided methods are the same for both backends; each
/// backend says where its store is and how it asks the user for a file.
pub trait PacksBackend {
    /// This backend's store (`<data>/packs`).
    fn packs_store(&self) -> Store;
    /// A native dialog: a `.codexpack` file, or a folder (`folder`). `None`: cancelled.
    fn packs_pick(&self, folder: bool) -> Option<PathBuf>;
    /// A native save dialog for an exported pack. `None`: cancelled.
    fn packs_save_to(&self, file_name: &str) -> Option<PathBuf>;
    /// The alert sound settings as saved.
    fn packs_sound_settings(&self) -> CmdResult<SoundSettings>;
    /// The user's own sound files.
    fn packs_own_sounds(&self) -> Vec<SoundFile>;
    /// One own sound's bytes, checked.
    fn packs_own_sound(&self, id: &str) -> Option<Vec<u8>>;
    /// The saved cockpit layouts document (`None`: it could not be read).
    fn packs_layouts(&self) -> Option<CockpitDoc>;
    /// After an install, remove or kind switch: the alert sounds learn what is installed now
    /// (`TelemetryHost::set_installed_packs`).
    fn packs_changed(&self);
    /// The looks, panels or screens of the installed plugins that are on. None in a build
    /// without sandboxed plugins.
    fn packs_plugin_documents(&self, _kind: PackKind) -> Vec<PackDocument> {
        Vec::new()
    }

    fn packs_list(&self) -> CmdResult<PacksStatus> {
        Ok(status_of(&self.packs_store()))
    }

    /// Add from a file: dialog, then read and check into memory. `null`: cancelled.
    fn packs_preview_file(&self) -> CmdResult<Option<PackPreview>> {
        self.packs_preview(false)
    }

    /// Add from a folder: dialog, then read and check into memory. `null`: cancelled.
    fn packs_preview_folder(&self) -> CmdResult<Option<PackPreview>> {
        self.packs_preview(true)
    }

    #[doc(hidden)]
    fn packs_preview(&self, folder: bool) -> CmdResult<Option<PackPreview>> {
        let Some(path) = self.packs_pick(folder) else {
            return Ok(None);
        };
        let (contents, origin) = packs::read_path(&path).map_err(invalid)?;
        Ok(Some(self.packs_hold(contents, origin)))
    }

    #[doc(hidden)]
    fn packs_hold(&self, contents: PackContents, origin: PackOrigin) -> PackPreview {
        let store = self.packs_store();
        let now = store.get(&contents.info.id);
        let token = starorg_core::fsutil::random_id(16);
        let preview = PackPreview {
            token: token.clone(),
            origin,
            pack: contents_view(&contents, None),
            unknown_kinds: contents.unknown_kinds.clone(),
            bytes: contents.bytes,
            installed: now.as_ref().map(|p| p.version.clone()),
            same: now.as_ref().is_some_and(|p| {
                p.sha256 == contents.sha256 && p.version == contents.info.pack_version
            }),
            named_by: self.packs_sound_settings().map_or_else(
                |_| {
                    vec!["Your sound settings could not be read: whether one names this pack's id already is not known.".into()]
                },
                |s| named_by(&contents, &s),
            ),
        };
        let mut p = pending();
        let root = store.root().to_path_buf();
        if p.iter().filter(|x| x.root == root).count() >= PENDING_MAX
            && let Some(i) = p.iter().position(|x| x.root == root)
        {
            p.remove(i);
        }
        if p.len() >= PENDING_ALL_MAX {
            p.remove(0);
        }
        p.push(Pending {
            token,
            root,
            origin,
            contents,
        });
        preview
    }

    fn packs_cancel_preview(&self, req: PackPreviewRef) -> CmdResult<()> {
        pending().retain(|p| p.token != req.token);
        Ok(())
    }

    /// Install the previewed copy. `needs-decision` when this id is installed and `replace` is
    /// false; `invalid` when the same pack is installed.
    fn packs_install(&self, req: PackInstallRequest) -> CmdResult<PacksStatus> {
        let store = self.packs_store();
        let (contents, origin) = {
            let p = pending();
            let held = p
                .iter()
                .find(|p| p.token == req.token && p.root == store.root())
                .ok_or_else(|| {
                    AppError::new(
                        ErrorCode::Stale,
                        "That preview is gone; add the pack again.",
                    )
                })?;
            (held.contents.clone(), held.origin)
        };
        match store.install(&contents, origin, req.replace) {
            Ok(_) => {}
            Err(e) => return Err(refused(e)),
        }
        pending().retain(|p| p.token != req.token);
        self.packs_changed();
        Ok(status_of(&store))
    }

    /// What removing pack `id` takes away and what would dangle. Changes nothing.
    fn packs_remove_plan(&self, req: PackRef) -> CmdResult<PackRemovePlan> {
        let p = self
            .packs_store()
            .get(&req.id)
            .ok_or_else(|| AppError::new(ErrorCode::NotFound, format!("No pack {}", req.id)))?;
        let sounds = self.packs_sound_settings()?;
        let count = |k: PackKind| p.docs.iter().filter(|d| d.kind == k).count() as u32;
        Ok(PackRemovePlan {
            id: p.id.clone(),
            name: clean_info(&p.info).name,
            version: p.version.clone(),
            sounds: p.sounds.len() as u32,
            looks: count(PackKind::Look),
            panels: count(PackKind::Panel),
            screens: count(PackKind::Mfd),
            overlays: count(PackKind::Overlay),
            dangling: dangling(&p, &sounds, self.packs_layouts().as_ref()),
        })
    }

    /// Remove pack `id`: its entry and its folder. No setting changes.
    fn packs_remove(&self, req: PackRef) -> CmdResult<PacksStatus> {
        let store = self.packs_store();
        if !store.remove(&req.id).map_err(refused)? {
            return Err(AppError::new(
                ErrorCode::NotFound,
                format!("No pack {}", req.id),
            ));
        }
        self.packs_changed();
        Ok(status_of(&store))
    }

    /// One kind's switch of an installed pack.
    fn packs_set_kind(&self, req: PackKindRequest) -> CmdResult<PacksStatus> {
        let store = self.packs_store();
        store
            .set_kind(&req.id, req.kind, req.on)
            .map_err(refused)?
            .ok_or_else(|| {
                AppError::new(
                    ErrorCode::NotFound,
                    format!("No pack {} with {}", req.id, req.kind.word()),
                )
            })?;
        self.packs_changed();
        Ok(status_of(&store))
    }

    /// Start a clean list of installed packs when the one on disk does not read (whole): the file
    /// is kept beside it under another name, and no pack folder is deleted. Nothing happens to a
    /// list that reads.
    fn packs_start_clean(&self) -> CmdResult<PacksStatus> {
        let store = self.packs_store();
        store.start_clean().map_err(io)?;
        self.packs_changed();
        Ok(status_of(&store))
    }

    /// A pack sound's bytes, by ids only: an installed pack, a dev folder (`dev` packs have
    /// no install) or the previewed pack (`preview`).
    fn packs_sound_data(&self, req: PackSoundRef) -> CmdResult<PackSoundData> {
        let store = self.packs_store();
        let not_found = || {
            AppError::new(
                ErrorCode::NotFound,
                format!("No sound {} in {}", req.alert, req.pack),
            )
        };
        let found = if let Some(t) = &req.preview {
            pending()
                .iter()
                .find(|p| &p.token == t && p.root == store.root() && p.contents.info.id == req.pack)
                .and_then(|p| {
                    p.contents
                        .sounds
                        .iter()
                        .find(|(s, _)| s.alert == req.alert)
                        .cloned()
                })
        } else if store.get(&req.pack).is_some() {
            Some(store.sound(&req.pack, &req.alert).map_err(invalid)?)
        } else {
            store
                .dev_pack(&req.pack)
                .and_then(|c| c.sounds.into_iter().find(|(s, _)| s.alert == req.alert))
        };
        let (s, bytes) = found.ok_or_else(not_found)?;
        Ok(PackSoundData {
            pack: req.pack.clone(),
            alert: s.alert,
            mime: mime_of(&s.format).into(),
            data: starorg_core::assetcache::base64(&bytes),
        })
    }

    /// Every look or panel of the packs with that kind switched on, of the dev folders, and of the
    /// installed plugins that are on.
    /// A file that changed on disk since install is left out.
    /// With `preview`: those of the previewed pack only.
    fn packs_documents(&self, req: PackDocumentsRequest) -> CmdResult<Vec<PackDocument>> {
        let store = self.packs_store();
        if let Some(t) = &req.preview {
            let p = pending();
            let held = p
                .iter()
                .find(|p| &p.token == t && p.root == store.root())
                .ok_or_else(|| {
                    AppError::new(
                        ErrorCode::Stale,
                        "That preview is gone; add the pack again.",
                    )
                })?;
            let c = &held.contents;
            return Ok(c
                .docs
                .iter()
                .filter(|(d, _)| d.kind == req.kind)
                .map(|(d, text)| PackDocument {
                    pack: c.info.id.clone(),
                    pack_name: c.info.name.clone(),
                    id: d.file.clone(),
                    kind: d.kind,
                    name: d.name.clone(),
                    text: text.clone(),
                    local: false,
                    license: c.info.license.clone(),
                    plugin: false,
                })
                .collect());
        }
        let mut out = Vec::new();
        for p in store.list() {
            if !p.kinds_on.contains(&req.kind) {
                continue;
            }
            let pack_name = clean_info(&p.info).name;
            for d in p.docs.iter().filter(|d| d.kind == req.kind) {
                let (Some(id), Ok(text)) = (&d.id, store.doc_text(&p, d)) else {
                    continue;
                };
                out.push(PackDocument {
                    pack: p.id.clone(),
                    pack_name: pack_name.clone(),
                    id: id.clone(),
                    kind: d.kind,
                    name: crate::packs::text::clean(&d.name, packs::read::DOC_NAME_MAX),
                    text,
                    local: false,
                    license: p.info.license.clone(),
                    plugin: false,
                });
            }
        }
        for (folder, c) in store
            .dev_folders()
            .into_iter()
            .filter_map(|(f, r)| Some((f, r.ok()?)))
        {
            for (d, text) in c.docs.iter().filter(|(d, _)| d.kind == req.kind) {
                out.push(PackDocument {
                    pack: c.info.id.clone(),
                    pack_name: c.info.name.clone(),
                    id: dev_doc_id(&folder, &c.info.id, d),
                    kind: d.kind,
                    name: d.name.clone(),
                    text: text.clone(),
                    local: true,
                    license: c.info.license.clone(),
                    plugin: false,
                });
            }
        }
        // Last, and never over an id that is there.
        for d in self.packs_plugin_documents(req.kind) {
            if out.iter().all(|o| o.id != d.id) {
                out.push(d);
            }
        }
        Ok(out)
    }

    fn packs_export_options(&self) -> CmdResult<PackExportOptions> {
        Ok(export_options(
            &self.packs_sound_settings()?,
            &self.packs_own_sounds(),
        ))
    }

    /// Build the pack, then a save dialog. `null`: cancelled (nothing written).
    fn packs_export(&self, req: PackExportRequest) -> CmdResult<Option<PackExported>> {
        let mut sounds = Vec::new();
        for s in &req.sounds {
            let bytes = match s.source {
                PackExportSource::Own => {
                    let id = s.file.as_deref().unwrap_or("");
                    self.packs_own_sound(id)
                        .ok_or_else(|| invalid(format!("No own sound {id}")))?
                }
                PackExportSource::Voice => {
                    let pack = s.pack.as_deref().unwrap_or("");
                    if !starorg_core::telemetry::voice::has_line(pack, &s.alert) {
                        return Err(invalid(format!("{pack} has no line for {}", s.alert)));
                    }
                    use base64::Engine;
                    let data = s.data.as_deref().unwrap_or("");
                    if data.len() > VOICE_B64_MAX {
                        return Err(invalid("The voice line is larger than a sound may be."));
                    }
                    base64::engine::general_purpose::STANDARD
                        .decode(data)
                        .map_err(|_| invalid("The voice line's bytes did not arrive."))?
                }
            };
            sounds.push(export::ExportSound {
                alert: s.alert.clone(),
                bytes,
                voice: s.source == PackExportSource::Voice,
            });
        }
        let meta = export::ExportMeta {
            id: req.id.clone(),
            name: req.name.clone(),
            version: req.version.clone(),
            author: req.author.clone(),
            license: req.license.clone(),
            about: req.about.clone(),
        };
        let docs: Vec<export::ExportDoc> = req
            .docs
            .iter()
            .map(|d| export::ExportDoc {
                kind: d.kind,
                text: d.text.clone(),
            })
            .collect();
        let bytes = export::build(&meta, &sounds, &docs).map_err(invalid)?;
        let file_name = format!("{}.codexpack", req.id);
        let Some(path) = self.packs_save_to(&file_name) else {
            return Ok(None);
        };
        starorg_core::fsutil::write_atomic(&path, &bytes).map_err(io)?;
        Ok(Some(PackExported {
            file_name: path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or(file_name),
            bytes: bytes.len() as u64,
            sounds: sounds.len() as u32,
            looks: docs.iter().filter(|d| d.kind == PackKind::Look).count() as u32,
            panels: docs.iter().filter(|d| d.kind == PackKind::Panel).count() as u32,
            screens: docs.iter().filter(|d| d.kind == PackKind::Mfd).count() as u32,
            overlays: docs.iter().filter(|d| d.kind == PackKind::Overlay).count() as u32,
        }))
    }
}

macro_rules! packs_commands {
    ($( $name:ident ( $($arg:ident : $ty:ty),* ) -> $ret:ty ;)*) => {
        $(
            #[tauri::command(rename_all = "snake_case")]
            pub async fn $name(
                state: tauri::State<'_, BackendState>,
                $($arg: $ty),*
            ) -> CmdResult<$ret> {
                run(&state, move |b| b.$name($($arg),*)).await
            }
        )*
    };
}

packs_commands! {
    packs_list() -> PacksStatus;
    packs_preview_file() -> Option<PackPreview>;
    packs_preview_folder() -> Option<PackPreview>;
    packs_cancel_preview(req: PackPreviewRef) -> ();
    packs_remove_plan(req: PackRef) -> PackRemovePlan;
    packs_export_options() -> PackExportOptions;
    packs_export(req: PackExportRequest) -> Option<PackExported>;
}

/// A pack being previewed is shown in the main window only: the display window, which may ask for
/// the sounds and documents of installed packs, never gets one of a preview.
fn preview_from(window: &str, preview: Option<&String>) -> CmdResult<()> {
    if preview.is_some() && crate::display::slot_of(window).is_some() {
        return Err(invalid("The display window cannot read a pack's preview."));
    }
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn packs_sound_data<R: tauri::Runtime>(
    window: tauri::Window<R>,
    state: tauri::State<'_, BackendState>,
    req: PackSoundRef,
) -> CmdResult<PackSoundData> {
    preview_from(window.label(), req.preview.as_ref())?;
    run(&state, move |b| b.packs_sound_data(req)).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn packs_documents<R: tauri::Runtime>(
    window: tauri::Window<R>,
    state: tauri::State<'_, BackendState>,
    req: PackDocumentsRequest,
) -> CmdResult<Vec<PackDocument>> {
    preview_from(window.label(), req.preview.as_ref())?;
    run(&state, move |b| b.packs_documents(req)).await
}

macro_rules! packs_changing {
    ($( $name:ident ( $($req:ident : $ty:ty)? ) ;)*) => {
        $(
            /// Runs, then tells every window ([`PACKS_EVENT`]).
            #[tauri::command(rename_all = "snake_case")]
            pub async fn $name<R: tauri::Runtime>(
                app: tauri::AppHandle<R>,
                state: tauri::State<'_, BackendState>,
                $($req: $ty,)?
            ) -> CmdResult<PacksStatus> {
                let r = run(&state, move |b| b.$name($($req)?)).await;
                if r.is_ok() {
                    use tauri::Emitter;
                    let _ = app.emit(PACKS_EVENT, ());
                }
                r
            }
        )*
    };
}

packs_changing! {
    packs_install(req: PackInstallRequest);
    packs_remove(req: PackRef);
    packs_set_kind(req: PackKindRequest);
    packs_start_clean();
}

/// Command names, in handler order (the TS client's `PACKS_COMMANDS` matches).
pub const PACKS_COMMAND_NAMES: &[&str] = &[
    "packs_list",
    "packs_preview_file",
    "packs_preview_folder",
    "packs_cancel_preview",
    "packs_install",
    "packs_remove_plan",
    "packs_remove",
    "packs_set_kind",
    "packs_start_clean",
    "packs_sound_data",
    "packs_documents",
    "packs_export_options",
    "packs_export",
];
