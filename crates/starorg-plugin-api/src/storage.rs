//! A plugin's own key-value space (the `storage` capability; host task H16).
//!
//! This crate only names the shape; the host keeps the data. A plugin reaches its space with
//! [`crate::PluginCtx::storage`], and only its own: the space is chosen by the host from the
//! plugin's id, never by a name the plugin passes.

use std::fmt;
use std::sync::Arc;

/// Longest key, in bytes.
pub const MAX_KEY_LEN: usize = 64;

/// Why a storage call failed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum StorageError {
    /// The change would make the space larger than the manifest's `storage`.
    #[error("storage is full: {needed} bytes needed, {cap} allowed")]
    Full { needed: u64, cap: u64 },
    /// A key is 1 to 64 bytes of `a-z`, `0-9`, `.`, `_`, `-` and `:`.
    #[error("not a storage key")]
    BadKey,
    /// A value is one line of text: no control characters.
    #[error("a stored value is one line of text with no control characters")]
    BadValue,
    /// The plugin is not running.
    #[error("the plugin is not running")]
    NotRunning,
    /// The host could not read or write the space. The text names no path.
    #[error("storage could not be read or written: {0}")]
    Io(String),
}

/// The host side of [`Storage`]. Implemented by the host, one value per plugin start.
pub trait StorageBackend: Send + Sync {
    fn get(&self, key: &str) -> Result<Option<String>, StorageError>;
    fn set(&self, key: &str, value: &str) -> Result<(), StorageError>;
    fn remove(&self, key: &str) -> Result<(), StorageError>;
    /// Every key, sorted.
    fn keys(&self) -> Result<Vec<String>, StorageError>;
    /// Bytes used now and the cap, as the host counts them.
    fn usage(&self) -> Result<(u64, u64), StorageError>;
}

/// A plugin's key-value space. Values are short text; the space is capped by the manifest's
/// `storage` size.
#[derive(Clone)]
pub struct Storage {
    backend: Arc<dyn StorageBackend>,
}

impl fmt::Debug for Storage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Storage").finish_non_exhaustive()
    }
}

impl Storage {
    /// Made by the host.
    pub fn new(backend: Arc<dyn StorageBackend>) -> Storage {
        Storage { backend }
    }

    pub fn get(&self, key: &str) -> Result<Option<String>, StorageError> {
        check_key(key)?;
        self.backend.get(key)
    }

    pub fn set(&self, key: &str, value: &str) -> Result<(), StorageError> {
        check_key(key)?;
        if value.chars().any(char::is_control) {
            return Err(StorageError::BadValue);
        }
        self.backend.set(key, value)
    }

    pub fn remove(&self, key: &str) -> Result<(), StorageError> {
        check_key(key)?;
        self.backend.remove(key)
    }

    pub fn keys(&self) -> Result<Vec<String>, StorageError> {
        self.backend.keys()
    }

    /// `(used, cap)` in bytes.
    pub fn usage(&self) -> Result<(u64, u64), StorageError> {
        self.backend.usage()
    }
}

/// A key is 1 to [`MAX_KEY_LEN`] bytes of `a-z`, `0-9`, `.`, `_`, `-` and `:`.
pub fn check_key(key: &str) -> Result<(), StorageError> {
    let ok = !key.is_empty()
        && key.len() <= MAX_KEY_LEN
        && key
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-:".contains(&b));
    if ok {
        Ok(())
    } else {
        Err(StorageError::BadKey)
    }
}
