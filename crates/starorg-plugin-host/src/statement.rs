//! The signed statement of the plugin index (task S5, `docs/plans/specs/plugin-sandbox.md`
//! section 13): verify, then parse.
//!
//! `statement/<id>.json` lies beside `index.json` with a detached `.sig` made by a plugin key
//! the way a package's is (minisign, prehashed, wrapped once in base64). [`verify_statement`]
//! checks the signature with the package reader's own code (legacy signatures refused, the app
//! updater's key never a plugin key) and only then parses the bytes with
//! [`starorg_core::source::plugin_index::parse_statement`], whose fixed `kind` keeps a package
//! and its signature from passing for a statement. [`take_statement`] then applies the
//! counter rule; on any refusal the state is left as it was.
//!
//! [`take_read`] does that for one whole read of the index. Also the bridge from the index's
//! types to the package reader's ([`expected`]). Used by `crate::installer`.

use std::fmt;

use starorg_core::source::plugin_index::{
    IndexEntry, IndexId, IndexRead, IndexState, IndexVersion, MAX_STATEMENT_BYTES, RawStatement,
    StateError, Statement, StatementError, parse_statement,
};
use starorg_plugin_api::{PluginId, Version};

use crate::package::{Expected, PackageError, PluginKeys, verify_minisign};

/// Why a statement was not taken. The text never holds a byte of the statement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatementRefused {
    /// The signature is missing, bad, legacy or by a key that is not a plugin key.
    Signature(PackageError),
    /// Signed, but not a statement for this plugin, or older than one already seen.
    Statement(StatementError),
}

impl fmt::Display for StatementRefused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            // The package reader's texts name "the package"; a statement is not one.
            StatementRefused::Signature(PackageError::Unsigned) => {
                f.write_str("the statement is not signed")
            }
            StatementRefused::Signature(PackageError::LegacySignature) => {
                f.write_str("the statement's signature is a legacy signature")
            }
            StatementRefused::Signature(PackageError::UnknownKey) => {
                f.write_str("the statement is not signed by a plugin key")
            }
            StatementRefused::Signature(_) => f.write_str("the statement's signature is not valid"),
            StatementRefused::Statement(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for StatementRefused {}

/// Checks the signature of `json` by one of `keys`, then parses it as the statement of `id`.
pub fn verify_statement(
    json: &[u8],
    signature: &[u8],
    keys: &PluginKeys,
    id: &IndexId,
) -> Result<Statement, StatementRefused> {
    if json.len() as u64 > MAX_STATEMENT_BYTES {
        return Err(StatementRefused::Statement(StatementError::TooBig));
    }
    verify_minisign(json, signature, keys).map_err(StatementRefused::Signature)?;
    parse_statement(json, id).map_err(StatementRefused::Statement)
}

/// [`verify_statement`] on a statement as read, then the counter rule
/// ([`IndexState::take_statement`]). On any refusal `state` is unchanged.
pub fn take_statement(
    state: &mut IndexState,
    raw: &RawStatement,
    keys: &PluginKeys,
) -> Result<Statement, StatementRefused> {
    let s = verify_statement(&raw.json, &raw.signature, keys, &raw.id)?;
    state
        .take_statement(&s)
        .map_err(StatementRefused::Statement)?;
    Ok(s)
}

/// Stores one good read of the index: its blocks, each statement that verifies by its own
/// slot's keys, and for those ids what the index lists. Returns the ids with a valid statement.
/// `keys`: the keys of an id, `None` for one without a slot.
pub fn take_read<'k>(
    state: &mut IndexState,
    read: &IndexRead,
    keys: impl Fn(&IndexId) -> Option<&'k PluginKeys>,
    now: u64,
) -> Result<Vec<IndexId>, StateError> {
    let mut next = state.clone();
    next.take_index(&read.index, now)?;
    let mut valid = Vec::new();
    for raw in &read.statements {
        if keys(&raw.id).is_some_and(|k| take_statement(&mut next, raw, k).is_ok()) {
            valid.push(raw.id.clone());
        }
    }
    next.take_listing(&read.index, &valid, now)?;
    *state = next;
    Ok(valid)
}

/// The package reader's version of an index version.
pub fn version(v: IndexVersion) -> Version {
    Version::new(v.major, v.minor, v.patch)
}

/// What the package reader must find, from the index entry of `id` and the lowest version
/// allowed: the highest of `minimum` (the signed minimum and `MIN_AT_BUILD`,
/// [`IndexState::minimum`]) and `floor` (the version floor of `installed.toml`). `None` when
/// the id does not pass the plugin API's rule (the two rules are the same).
pub fn expected(
    id: &IndexId,
    entry: &IndexEntry,
    minimum: IndexVersion,
    floor: Option<Version>,
) -> Option<Expected> {
    let id = PluginId::parse(id.as_str()).ok()?;
    let minimum = floor.map_or(version(minimum), |f| f.max(version(minimum)));
    Some(Expected {
        id,
        version: version(entry.version),
        size: entry.size,
        sha256: entry.sha256_bytes(),
        minimum,
    })
}
