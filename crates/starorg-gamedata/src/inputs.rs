//! Every archive entry the datasets can read, in one place.
//!
//! The list is not written down here: it is what the code that reads declares.
//! [`crate::source::open`] reads only [`CORE_ENTRIES`], and [`crate::pipeline::run`] hands a
//! domain only the files its [`Domain::files`](crate::domain::Domain::files) and
//! [`Domain::follows`](crate::domain::Domain::follows) name
//! ([`crate::domain::DeclaredFiles`]); reading anything else fails the dataset. So a patch
//! that leaves these entries alone leaves every dataset as it was.

use crate::domain::declared_files;
use crate::domains;
use crate::glob::GlobSet;
use crate::source::CORE_ENTRIES;
use std::path::Path;

pub use starorg_data::directory::Entry;

/// Globs over the archive's entry names (`/` separated, case-insensitive), sorted.
pub fn globs() -> Vec<String> {
    let mut v: Vec<String> = CORE_ENTRIES.iter().map(|e| e.replace('\\', "/")).collect();
    for d in domains::all() {
        v.extend(declared_files(d).iter().map(|g| g.to_string()));
    }
    v.sort();
    v.dedup();
    v
}

/// The input entries of an archive with their checksums, from its directory only, sorted by
/// name (entries of one name in the archive's order, which decides the one read).
pub fn entries(p4k: &Path) -> Result<Vec<Entry>, String> {
    let globs = globs();
    let set = GlobSet::new(&globs.iter().map(String::as_str).collect::<Vec<_>>());
    let mut v =
        starorg_data::directory::entries(p4k, |n| set.is_match(n)).map_err(|e| e.to_string())?;
    v.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_inputs_are_the_core_entries_and_every_domains_files() {
        assert_eq!(
            globs(),
            [
                "**/Libs/Planets/resources/*.resource",
                "**/ObjectContainers/PU/system/*/*.socpak",
                "**/ObjectContainers/PU/system/*/*system.socpak",
                "**/Scripts/Entities/Vehicles/Implementations/Xml/**",
                "Data/Game.dcb",
                "Data/Game2.dcb",
                "Data/Localization/english/global.ini",
                "Data/ObjectContainers/**/*.socpak",
                "Data/Scripts/Loadouts/**",
            ]
        );
    }
}
