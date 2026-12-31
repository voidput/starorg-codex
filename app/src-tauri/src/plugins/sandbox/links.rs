//! Links and buttons of the sandboxed plugins (spec 22.16): which plugin a link names, what its
//! installed package declares, and which links the user allowed for good.
//!
//! "Always allow" is kept in `<data>/plugins/links.json` with the SHA-256 of the package it was
//! said for, so an update takes it back, and so does an uninstall. All it can do is show a page.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};
use starorg_core::fsutil;
use starorg_plugin_api::manifest::{LinkParamKind, OpenTarget};
use starorg_plugin_api::{Manifest, Plugin as _, PluginId};
use starorg_plugin_host::package::hex;
use starorg_plugin_host::sandbox::PackageState;

use super::install::Store;
use super::packages::Checked;
use super::plugin::SlotPlugin;
use super::services::links::HandError;
use crate::contract::open::OpenScreen;
use crate::contract::plugin_links::*;
use crate::contract::types::{AppError, CmdResult, ErrorCode};
use crate::pluginlink::Values;

/// A larger file is not one of ours.
const MAX_FILE: u64 = 64 * 1024;

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Allowed {
    /// Of the package, 64 hex digits.
    sha256: String,
    links: Vec<String>,
}

/// The links that open a page without a question, by row.
pub struct AlwaysLinks {
    path: Option<PathBuf>,
    /// Held from a read to its write.
    writing: Mutex<()>,
}

impl AlwaysLinks {
    pub fn new(data: Option<PathBuf>) -> AlwaysLinks {
        AlwaysLinks {
            path: data.map(|d| d.join("plugins").join("links.json")),
            writing: Mutex::default(),
        }
    }

    /// Nothing is allowed by a file that does not read.
    fn read(&self) -> BTreeMap<String, Allowed> {
        let bytes = self.path.as_ref();
        let bytes = bytes.and_then(|p| fsutil::read_limited(p, MAX_FILE).ok()?);
        (bytes.and_then(|b| serde_json::from_slice(&b).ok())).unwrap_or_default()
    }

    pub fn of(&self, slot: &str, file: &[u8; 32]) -> Vec<String> {
        let row = self.read().remove(slot);
        let row = row.filter(|a| a.sha256 == hex(file));
        row.map(|a| a.links).unwrap_or_default()
    }

    fn change(
        &self,
        change: impl FnOnce(&mut BTreeMap<String, Allowed>),
    ) -> Result<(), std::io::Error> {
        let _writing = self.writing.lock().unwrap_or_else(PoisonError::into_inner);
        let old = self.read();
        let mut new = old.clone();
        change(&mut new);
        match &self.path {
            Some(path) if new != old => fsutil::write_json(path, &new),
            _ => Ok(()),
        }
    }

    pub fn set(
        &self,
        slot: &str,
        file: &[u8; 32],
        link: &str,
        on: bool,
    ) -> Result<(), std::io::Error> {
        let sha256 = hex(file);
        self.change(|all| {
            let row = all.entry(slot.to_string()).or_default();
            if row.sha256 != sha256 {
                *row = Allowed {
                    sha256,
                    links: Vec::new(),
                };
            }
            row.links.retain(|l| l != link);
            if on {
                row.links.push(link.to_string());
            }
        })
    }

    /// The plugin of `slot` is gone.
    pub fn forget(&self, slot: &str) -> Result<(), std::io::Error> {
        self.change(|all| {
            all.remove(slot);
        })
    }
}

fn invalid(text: &str) -> AppError {
    AppError::new(ErrorCode::Invalid, text)
}

fn not_saved(e: std::io::Error) -> AppError {
    AppError::new(ErrorCode::Internal, format!("This was not saved: {e}"))
}

fn cannot_run() -> AppError {
    invalid("The plugin is off, cannot run now, or was changed. Nothing was done.")
}

/// A row with the id and name of its stub.
struct Row<'a> {
    plugin: &'a SlotPlugin,
    stub: Manifest,
}

impl Store {
    fn link_row(&self, slot: &str) -> Option<Row<'_>> {
        let plugin = self.plugins().iter().find(|p| p.slot().id == slot)?;
        let stub = Manifest::parse(plugin.slot().stub).ok()?;
        Some(Row { plugin, stub })
    }

    /// The row whose package has the id `id`. A private package's own id leads to its row; the
    /// id of a private row is no package's, and leads nowhere.
    fn row_of_package(&self, id: &PluginId) -> Option<Row<'_>> {
        let packages = self.packages();
        let row = self.link_row(id.as_str());
        if let Some(row) = row.filter(|r| !r.plugin.slot().is_private()) {
            return packages.is_installed(id).then_some(row);
        }
        // The keyring is asked only where it is asked anyway: a private plugin is installed and
        // may run. A link alone never makes it show a prompt.
        if !packages.developer() {
            return None;
        }
        let rows = self.plugins().iter().filter(|p| p.slot().is_private());
        let mut slots = rows
            .filter_map(|p| PluginId::parse(p.slot().id).ok())
            .filter(|slot| packages.is_installed(slot))
            .peekable();
        slots.peek()?;
        let list = packages.private_keys()?.read().ok()?;
        let slot = slots.find(|s| list.in_slot(s).is_some_and(|p| p.own_id == *id))?;
        self.link_row(slot.as_str())
    }

    fn has(&self, row: &Row<'_>, grant: &str) -> bool {
        (self.packages().grants(&row.stub.id).iter()).any(|g| g == grant)
    }

    /// The package of a row that may run, on or off.
    fn ready(&self, row: &Row<'_>) -> Option<Checked> {
        let packages = self.packages();
        (packages.state(&row.stub.id) == PackageState::Ready)
            .then(|| packages.check(row.plugin.slot(), &row.stub).ok())?
    }

    fn known_row(&self, slot: &str) -> CmdResult<Row<'_>> {
        let row = self.link_row(slot);
        row.ok_or_else(|| invalid("There is no such plugin."))
    }
}

impl PluginLinkHost for Store {
    fn find(&self, id: &PluginId) -> Found {
        let Some(row) = self.row_of_package(id).filter(|r| self.has(r, "links")) else {
            return Found::Unknown;
        };
        let (slot, name) = (row.stub.id.to_string(), row.stub.name.clone());
        // The app calls every private plugin "Private plugin <n>"; its own id says which it is.
        let own_id = row.plugin.slot().is_private().then(|| id.to_string());
        let checked = row.plugin.enabled().then(|| self.ready(&row)).flatten();
        let Some(checked) = checked else {
            return Found::Off { slot, name, own_id };
        };
        let file = checked.file();
        Found::On(FoundPlugin {
            always: self.always().of(&slot, &file),
            links: checked.links().to_vec(),
            slot,
            name,
            own_id,
            file,
        })
    }

    fn is_still(&self, slot: &str, file: [u8; 32]) -> CmdResult<()> {
        let row = self.known_row(slot)?;
        let ok = row.plugin.enabled()
            && self.has(&row, "links")
            && self.packages().state(&row.stub.id) == PackageState::Ready
            && self.packages().installed_file(&row.stub.id) == Some(file);
        if ok { Ok(()) } else { Err(cannot_run()) }
    }

    fn hand(&self, slot: &str, file: [u8; 32], link: &str, values: Values) -> CmdResult<()> {
        self.is_still(slot, file)?;
        let done = self.known_row(slot)?.plugin.hand_link(link, values);
        done.map_err(|e| {
            invalid(match e {
                HandError::NotRunning => "The plugin does not run yet. Try again in a moment.",
                HandError::Busy => "The plugin is busy. Try again in a moment.",
            })
        })
    }

    fn allow_always(&self, slot: &str, file: [u8; 32], link: &str) -> CmdResult<()> {
        self.is_still(slot, file)?;
        // For the file of the question, also when another one comes in this moment.
        self.always()
            .set(slot, &file, link, true)
            .map_err(not_saved)
    }

    fn ask_again(&self, slot: &str, link: &str) -> CmdResult<()> {
        let row = self.known_row(slot)?;
        let file = self.packages().installed_file(&row.stub.id);
        let file = file.ok_or_else(cannot_run)?;
        self.always()
            .set(slot, &file, link, false)
            .map_err(not_saved)
    }

    fn declared(&self, slot: &str) -> CmdResult<PluginLinks> {
        let row = self.known_row(slot)?;
        let Some(checked) = self.ready(&row) else {
            return Ok(PluginLinks::default());
        };
        let always = self.always().of(slot, &checked.file());
        let links = checked.links().iter().filter(|_| self.has(&row, "links"));
        let opens = checked.opens().iter().filter(|_| self.has(&row, "opens"));
        Ok(PluginLinks {
            file: hex(&checked.file()),
            links: links
                .map(|l| PluginLink {
                    name: l.name.clone(),
                    label: l.label.clone(),
                    opens_page: l.opens_page,
                    always: l.opens_page && always.contains(&l.name),
                    params: (l.params.iter())
                        .map(|p| PluginLinkParam {
                            name: p.name.clone(),
                            required: p.required,
                            kind: param_kind(&p.kind),
                        })
                        .collect(),
                })
                .collect(),
            opens: opens
                .map(|o| {
                    let (address, screen) = match &o.target {
                        OpenTarget::Web { host, path } => (Some(format!("{host}{path}")), None),
                        OpenTarget::Screen(name) => (None, OpenScreen::from_name(name)),
                    };
                    PluginOpen {
                        name: o.name.clone(),
                        label: o.label.clone(),
                        address,
                        screen,
                    }
                })
                .collect(),
        })
    }

    fn open(&self, slot: &str, name: &str, file: &str) -> CmdResult<(PluginOpened, String)> {
        let row = self.known_row(slot)?;
        let checked = self.ready(&row).filter(|_| self.has(&row, "opens"));
        let checked = checked.ok_or_else(cannot_run)?;
        if hex(&checked.file()) != file {
            return Err(invalid(
                "The plugin was changed since this button was shown. Nothing was opened. Look at \
                 the button again.",
            ));
        }
        let open = checked.opens().iter().find(|o| o.name == name);
        let open = open.ok_or_else(|| invalid("The plugin has no such button."))?;
        let screen = match &open.target {
            OpenTarget::Screen(name) => {
                let screen = OpenScreen::from_name(name);
                Some(screen.ok_or_else(|| invalid("The plugin has no such button."))?)
            }
            OpenTarget::Web { host, path } => {
                let opened = row.plugin.open_in_browser(&format!("https://{host}{path}"));
                opened.map_err(|_| {
                    AppError::new(ErrorCode::Internal, "Your browser could not be opened.")
                })?;
                None
            }
        };
        Ok((PluginOpened { screen }, row.stub.name))
    }
}

fn param_kind(k: &LinkParamKind) -> PluginLinkParamKind {
    match k {
        LinkParamKind::Text { max_chars } => PluginLinkParamKind::Text {
            max_length: *max_chars,
        },
        LinkParamKind::Number { min, max } => PluginLinkParamKind::Number {
            min: *min,
            max: *max,
        },
        LinkParamKind::Bool => PluginLinkParamKind::Bool,
        LinkParamKind::Choice { choices } => PluginLinkParamKind::Choice {
            choices: choices.clone(),
        },
    }
}
