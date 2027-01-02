//! The server whose address the user enters for a private plugin (`user_server`, spec 22.15.13):
//! the file the address is kept in, and the one place where it takes the place of the host the
//! plugin writes ([`USER_SERVER_HOST`]). The plugin is never told it: a request to the address
//! under its own name is refused, so that a plugin cannot find it out by trying.
//!
//! An instance has the address it was started with for as long as it lives. A change is made
//! with the plugin stopped ([`super::Services::set_server`]), so no instance ever has the sign-in
//! of one address and the other address.

use std::path::{Path, PathBuf};

use starorg_core::fsutil;
use starorg_plugin_api::manifest::USER_SERVER_HOST;
use starorg_plugin_host::sandbox::Granted;
use starorg_plugin_net::{HttpAnswer, NamedHost, PostFailure, ServerAddress, Ticket};

use super::net::hosts;

/// A larger file is not one of ours.
const MAX_FILE: u64 = 1024;

const NOT_GONE: &str = "StarOrg Codex could not remove the old address of this plugin's server. \
                        Close programs that may hold its files and try again.";
const NOT_KEPT: &str = "StarOrg Codex could not save the address (disk full, or no right to write \
                        in the app's data folder). The plugin has no address now.";

/// `<data>/plugins/servers/<slot>.txt`: the host name and nothing else.
pub struct ServerFile(Option<PathBuf>);

impl ServerFile {
    /// `data`: the app's data folder.
    pub fn new(data: Option<&Path>, slot: &str) -> ServerFile {
        ServerFile(data.map(|d| d.join("plugins/servers").join(format!("{slot}.txt"))))
    }

    /// `None`: there is none, or what is there is no address.
    pub fn read(&self) -> Option<ServerAddress> {
        let bytes = fsutil::read_limited(self.0.as_ref()?, MAX_FILE).ok()??;
        ServerAddress::from_host(std::str::from_utf8(&bytes).ok()?).ok()
    }

    pub fn is_there(&self) -> bool {
        (self.0.as_ref()).is_some_and(|p| !matches!(p.try_exists(), Ok(false)))
    }

    /// An error is a text for the window, without the address.
    pub fn remove(&self) -> Result<(), String> {
        let Some(path) = &self.0 else { return Ok(()) };
        match fsutil::remove_retry(path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(_) => Err(NOT_GONE.into()),
        }
    }

    pub fn write(&self, address: &ServerAddress) -> Result<(), String> {
        let path = self.0.as_ref().ok_or(NOT_KEPT)?;
        let dir = path.parent().ok_or(NOT_KEPT)?;
        std::fs::create_dir_all(dir)
            .and_then(|()| fsutil::write_atomic(path, address.expose_host().as_bytes()))
            .map_err(|_| NOT_KEPT.into())
    }
}

/// Whose sign-in an instance has: of the host its package names, or of the server the user
/// entered. No `Debug`.
pub enum Place {
    Named(String),
    /// `None`: no address was entered yet.
    User(Option<ServerAddress>),
}

impl Place {
    pub fn new(host: &str, server: Option<&ServerAddress>) -> Place {
        if host == USER_SERVER_HOST {
            Place::User(server.cloned())
        } else {
            Place::Named(host.into())
        }
    }

    pub fn host(&self) -> Option<&str> {
        match self {
            Place::Named(host) => Some(host),
            Place::User(server) => server.as_ref().map(ServerAddress::expose_host),
        }
    }

    /// The host is there, and among the grants that are on.
    pub fn is_granted(&self, granted: &Granted) -> bool {
        match self {
            Place::Named(host) => granted.net().any(|n| n.host == host),
            Place::User(server) => server.is_some() && granted.has("user_server"),
        }
    }
}

/// Where a request goes, and what it may reach there. No `Debug`.
pub(super) struct Way {
    pub host: String,
    pub granted: Vec<NamedHost>,
    /// It is the user's server: the plugin is told nothing that says which.
    pub hidden: bool,
}

/// For the host a plugin writes. Without an address nothing is granted, so it is refused.
pub(super) fn way(host: &str, granted: &Granted, server: Option<&ServerAddress>) -> Way {
    if host != USER_SERVER_HOST {
        return Way {
            host: host.into(),
            granted: hosts(granted),
            hidden: false,
        };
    }
    let server = server.filter(|_| granted.has("user_server"));
    let to = server.map(|s| NamedHost {
        host: s.expose_host().into(),
        prefix: None,
    });
    Way {
        host: to.as_ref().map_or(host, |t| &t.host).into(),
        granted: to.into_iter().collect(),
        hidden: true,
    }
}

/// The bytes that count for the day: as if it went to the host the plugin wrote, so that they do
/// not say how long the address is.
pub(super) fn counted(ticket: &Ticket, wrote: &str) -> u64 {
    ticket.wire_len() - ticket.request().host.len() as u64 + wrote.len() as u64
}

/// What the plugin is told of a request to the user's server: not that its name leads into a
/// local network, which is something about the address.
pub(super) fn told(
    result: Result<HttpAnswer, PostFailure>,
    hidden: bool,
) -> Result<HttpAnswer, PostFailure> {
    match result {
        Err(PostFailure::Address(_)) if hidden => Err(PostFailure::Network),
        other => other,
    }
}
