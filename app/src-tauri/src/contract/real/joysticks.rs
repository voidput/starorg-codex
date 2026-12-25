//! Joystick slots on the real backend: the channel's `actionmaps.xml` and `Game.log`, opened
//! read-only and closed again, and the saved order in the app's own channel folder
//! (`<data>/channels/<install>/<CHANNEL>/joystick-slots.json`).

use std::io::Read;
use std::path::{Path, PathBuf};

use starorg_core::config::Config;
use starorg_core::fsutil;
use starorg_core::paths::resolve_ci;

use super::{RealBackend, io};
use crate::contract::joysticks::{JoystickBackend, JoystickRead};
use crate::contract::types::{AppError, ChannelRef, CmdResult, ErrorCode};
use crate::joysticks::order::{Facts, Saved};
use crate::joysticks::{actionmaps, gamelog};

const CONTROLS: &[&str] = &[
    "user",
    "client",
    "0",
    "Profiles",
    "default",
    "actionmaps.xml",
];
const SAVED_JSON: &str = "joystick-slots.json";
/// A saved order has 11 bytes a bind; this is far above any real one.
const SAVED_LIMIT: u64 = 1 << 20;

const EXPERIMENTAL: &str = "experimental";
const KEY: &str = "joystick_slots";

/// `[experimental] <key>`; off unless it says `true`.
pub(super) fn switch_of(cfg: &Config, key: &str) -> bool {
    cfg.extra
        .get(EXPERIMENTAL)
        .and_then(|t| t.get(key))
        .and_then(toml::Value::as_bool)
        .unwrap_or(false)
}

/// Sets `[experimental] <key>`, keeping the table's other keys. Off removes the key.
pub(super) fn set_switch(cfg: &mut Config, key: &str, on: bool) {
    let entry = cfg
        .extra
        .entry(EXPERIMENTAL)
        .or_insert_with(|| toml::Value::Table(toml::Table::new()));
    if !entry.is_table() {
        *entry = toml::Value::Table(toml::Table::new());
    }
    let Some(t) = entry.as_table_mut() else {
        return;
    };
    if on {
        t.insert(key.into(), toml::Value::Boolean(true));
    } else {
        t.remove(key);
    }
    if t.is_empty() {
        cfg.extra.remove(EXPERIMENTAL);
    }
}

/// The plain file at `parts` under the channel folder, in its spelling on disk.
fn file(dir: &Path, parts: &[&str]) -> Option<PathBuf> {
    resolve_ci(dir, parts)
        .ok()
        .filter(|r| r.exists() && r.path.is_file())
        .map(|r| r.path)
}

fn modified_ms(path: &Path) -> Option<i64> {
    let t = std::fs::metadata(path).ok()?.modified().ok()?;
    let d = t.duration_since(std::time::UNIX_EPOCH).ok()?;
    i64::try_from(d.as_millis()).ok()
}

/// What the two files of a channel folder say. A file that cannot be opened counts as not
/// readable; no path or text of it goes into an error.
fn read_game(dir: &Path) -> Facts {
    let mut f = Facts::default();
    if let Some(path) = file(dir, CONTROLS) {
        // The time first: a file written while it is read then looks older, never newer.
        f.table_ms = modified_ms(&path);
        f.table = match fsutil::read_limited(&path, actionmaps::READ_LIMIT) {
            Ok(Some(bytes)) => Some(actionmaps::parse(&bytes)),
            Ok(None) => None,
            Err(_) => Some(Err(actionmaps::TableError::Unreadable)),
        };
    }
    if let Some(path) = file(dir, &["Game.log"]) {
        let mut head = Vec::new();
        let read = std::fs::File::open(&path)
            .and_then(|f| f.take(gamelog::HEAD_LIMIT).read_to_end(&mut head));
        if read.is_ok() {
            f.session = gamelog::parse(&head, modified_ms(&path).unwrap_or(0));
        }
    }
    f
}

impl JoystickBackend for RealBackend {
    fn joysticks_switch(&self) -> bool {
        switch_of(&self.config(), KEY)
    }

    fn joysticks_set_switch(&self, on: bool) -> CmdResult<()> {
        let _cfg = self.config_lock();
        let mut cfg = Config::load(self.dirs()).map_err(io)?;
        set_switch(&mut cfg, KEY, on);
        cfg.save(self.dirs()).map_err(io)
    }

    fn joysticks_read(&self, ch: &ChannelRef) -> CmdResult<JoystickRead> {
        let f = self.resolve(ch)?;
        let c = f.channel(&ch.channel)?;
        let mut facts = read_game(&c.dir);
        facts.running =
            starorg_core::running::game_running(f.install.prefix.as_deref(), &c.name, &c.dir)
                .is_some();
        let path = self.data_dir(&f, c).join(SAVED_JSON);
        let mut saved_unreadable = false;
        if f.id.is_some() {
            let read = fsutil::read_limited(&path, SAVED_LIMIT);
            facts.saved = read
                .as_ref()
                .ok()
                .and_then(|b| b.as_deref())
                .and_then(|b| serde_json::from_slice::<Saved>(b).ok())
                .and_then(Saved::checked);
            saved_unreadable = facts.saved.is_none() && !matches!(read, Ok(None));
        }
        Ok(JoystickRead {
            facts,
            saved_unreadable,
        })
    }

    fn joysticks_write_saved(&self, ch: &ChannelRef, saved: &Saved) -> CmdResult<()> {
        let mut f = self.resolve(ch)?;
        self.register(&mut f)?;
        let c = f.channel(&ch.channel)?;
        let dir = self.data_dir(&f, c);
        let text = serde_json::to_vec(saved)
            .map_err(|_| AppError::new(ErrorCode::Internal, "The order could not be saved."))?;
        std::fs::create_dir_all(&dir).map_err(io)?;
        fsutil::write_atomic(&dir.join(SAVED_JSON), &text).map_err(io)
    }
}
