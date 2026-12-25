//! What a domain is (port of `sc-gamedata/src/domains/types.ts`).

use crate::glob::GlobSet;
use crate::localization::Localization;
use crate::records::RecordSet;
use serde_json::{Map, Value};
use std::sync::Mutex;

/// Raw archive files, for domains whose data is not in the DataCore (object containers).
pub trait FileSource: Sync {
    /// Every archive entry name, as stored (backslash separated, `Data\...`).
    fn names(&self) -> &[String];
    /// Read one entry by exact name, then case-insensitively; `Err` when absent or unreadable.
    fn read(&self, name: &str) -> Result<Vec<u8>, String>;
}

/// Entry names a domain's `files` globs select, as `starbreaker p4k extract --filter` does:
/// case-sensitive, against the name with `\\` turned into `/` (`Data/ObjectContainers/...`).
pub fn files_matching<'a>(files: &'a dyn FileSource, globs: &[&str]) -> Vec<&'a str> {
    let globs: Vec<crate::glob::Glob> = globs
        .iter()
        .map(|g| crate::glob::Glob::case_sensitive(g))
        .collect();
    files
        .names()
        .iter()
        .filter(|n| {
            let n = n.replace('\\', "/");
            globs.iter().any(|g| g.is_match(&n))
        })
        .map(String::as_str)
        .collect()
}

/// A [`FileSource`] with no files.
pub struct NoFiles;

impl FileSource for NoFiles {
    fn names(&self) -> &[String] {
        &[]
    }
    fn read(&self, name: &str) -> Result<Vec<u8>, String> {
        Err(format!("{name}: no archive files in this run"))
    }
}

/// Every archive file glob a domain may read: its `files` and what it `follows`.
pub fn declared_files(domain: &dyn Domain) -> Vec<&'static str> {
    [domain.files(), domain.follows()].concat()
}

/// The part of an archive a domain declared ([`declared_files`]); the rest is not listed and
/// cannot be read. What goes wrong is kept for [`DeclaredFiles::check`], because a domain
/// turns a failed read into a warning.
pub struct DeclaredFiles<'a> {
    inner: &'a dyn FileSource,
    set: GlobSet,
    names: Vec<String>,
    problem: Mutex<Option<String>>,
}

impl<'a> DeclaredFiles<'a> {
    pub fn new(inner: &'a dyn FileSource, globs: &[&str]) -> Self {
        let set = GlobSet::new(globs);
        let names = if globs.is_empty() {
            Vec::new()
        } else {
            let listed = |n: &&String| set.is_match(&n.replace('\\', "/"));
            inner.names().iter().filter(listed).cloned().collect()
        };
        Self {
            inner,
            set,
            names,
            problem: Mutex::new(None),
        }
    }

    /// The first read of an undeclared file, or of a listed file that failed (damaged, or
    /// being replaced by the launcher): the dataset must not be kept.
    pub fn check(&self) -> Result<(), DomainError> {
        self.problem
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
            .map_or(Ok(()), |p| Err(DomainError::Message(p)))
    }

    fn fail(&self, problem: String) -> Result<Vec<u8>, String> {
        self.problem
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get_or_insert_with(|| problem.clone());
        Err(problem)
    }
}

impl FileSource for DeclaredFiles<'_> {
    fn names(&self) -> &[String] {
        &self.names
    }

    fn read(&self, name: &str) -> Result<Vec<u8>, String> {
        if !self.set.is_match(&name.replace('\\', "/")) {
            return self.fail(format!(
                "{name}: read outside the domain's declared files (Domain::files, Domain::follows)"
            ));
        }
        match self.inner.read(name) {
            Err(e) if self.names.iter().any(|n| n.eq_ignore_ascii_case(name)) => {
                self.fail(format!("cannot read an archive file: {e}"))
            }
            r => r,
        }
    }
}

/// What a domain gets to work with (`ParseContext`).
pub struct ParseContext<'a> {
    /// The records this domain's filters select, in `sc-gamedata` load order.
    pub records: &'a RecordSet,
    /// The string table; empty when the run has none.
    pub localization: &'a Localization,
    /// Archive files. TypeScript domains read only what their `files` globs (and
    /// `moreFiles`) extracted; a port must read no more than that.
    pub files: &'a dyn FileSource,
    warnings: Mutex<Vec<String>>,
}

impl<'a> ParseContext<'a> {
    pub fn new(
        records: &'a RecordSet,
        localization: &'a Localization,
        files: &'a dyn FileSource,
    ) -> Self {
        Self {
            records,
            localization,
            files,
            warnings: Mutex::new(Vec::new()),
        }
    }

    /// A non-fatal finding, printed by the harness (the TypeScript logs these).
    pub fn warn(&self, message: impl Into<String>) {
        self.warnings
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(message.into());
    }

    pub fn take_warnings(&self) -> Vec<String> {
        std::mem::take(
            &mut self
                .warnings
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        )
    }
}

#[derive(Debug, thiserror::Error)]
pub enum DomainError {
    #[error("{0}")]
    Message(String),
    #[error("cannot serialise output: {0}")]
    Serialize(#[from] serde_json::Error),
}

/// A domain turns DataCore records into one dataset, `<name>.json`.
///
/// `filters` are `sc-gamedata`'s globs, copied verbatim: a record is handed to the domain
/// when the golden extraction pulled it out of the archive and one of these matches its
/// record path (see [`crate::pipeline::scope`]).
pub trait Domain: Sync {
    /// Output base name, `game-manufacturers`.
    fn name(&self) -> &'static str;
    fn description(&self) -> &'static str;
    fn filters(&self) -> &'static [&'static str];
    /// Archive file globs the TypeScript extracts as-is (`files`).
    fn files(&self) -> &'static [&'static str] {
        &[]
    }
    /// More archive files the domain may read, found by following what `files` hold (`moreFiles`).
    /// Together with `files` the only ones it can read ([`DeclaredFiles`]), and what decides
    /// whether a game patch makes its dataset be read again ([`crate::inputs`]).
    fn follows(&self) -> &'static [&'static str] {
        &[]
    }
    /// Whether output resolves `@keys` (`needsLocalization`).
    fn needs_localization(&self) -> bool {
        false
    }
    /// Drop the parts of a scoped record that [`Domain::parse`] never reads, as each record
    /// is loaded (memory: a domain handed 25,000 item records would otherwise hold them all
    /// as full JSON trees). Must not change the output: `scripts/compare-gamedata.sh` stays
    /// byte-identical. Default: keep everything.
    fn prune(&self, _record: &mut crate::records::GameRecord) {}
    /// The dataset body: every key after the `_source`/`_extracted`/`_build` header.
    fn parse(&self, ctx: &ParseContext<'_>) -> Result<Map<String, Value>, DomainError>;
}

/// Serialise a value into a body field; for domains building their body from structs.
pub fn field<T: serde::Serialize>(
    body: &mut Map<String, Value>,
    key: &str,
    value: &T,
) -> Result<(), DomainError> {
    body.insert(key.to_string(), serde_json::to_value(value)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::MemFiles;

    struct Broken(Vec<String>);
    impl FileSource for Broken {
        fn names(&self) -> &[String] {
            &self.0
        }
        fn read(&self, name: &str) -> Result<Vec<u8>, String> {
            Err(format!("{name}: CRC"))
        }
    }

    #[test]
    fn only_declared_files_can_be_read_and_a_failed_read_is_kept() {
        let mut f = MemFiles::default();
        f.insert(r"Data\Scripts\Loadouts\a.xml", vec![1]);
        f.insert(r"Data\Other\b.xml", vec![2]);
        let d = DeclaredFiles::new(&f, &["Data/Scripts/Loadouts/**"]);
        assert_eq!(d.names(), [r"Data\Scripts\Loadouts\a.xml"]);
        assert_eq!(d.read(r"data\scripts\loadouts\A.xml").unwrap(), vec![1]);
        // Declared, not in the archive: the domain's own matter.
        assert!(d.read(r"Data\Scripts\Loadouts\none.xml").is_err());
        assert!(d.check().is_ok());
        assert!(d.read(r"Data\Other\b.xml").is_err());
        assert!(d.check().unwrap_err().to_string().contains("declared"));

        let none = DeclaredFiles::new(&f, &[]);
        assert!(none.names().is_empty());
        assert!(none.read(r"Data\Other\b.xml").is_err());

        let broken = Broken(vec![r"Data\Scripts\Loadouts\a.xml".into()]);
        let d = DeclaredFiles::new(&broken, &["Data/Scripts/Loadouts/**"]);
        assert!(d.read(&broken.0[0]).is_err());
        assert!(d.check().unwrap_err().to_string().contains("CRC"));
    }

    #[test]
    fn files_match_like_starbreaker() {
        let mut f = MemFiles::default();
        f.insert(
            r"Data\ObjectContainers\PU\system\stanton\stantonsystem.socpak",
            vec![1],
        );
        f.insert(r"Data\objectcontainers\pu\system\x\xsystem.socpak", vec![2]);
        let hits = files_matching(&f, &["**/ObjectContainers/PU/system/*/*system.socpak"]);
        assert_eq!(hits.len(), 1, "case-sensitive");
        assert_eq!(f.read(hits[0]).unwrap(), vec![1]);
        assert!(NoFiles.read("x").is_err());
    }
}
