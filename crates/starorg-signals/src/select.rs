//! Which signals a subscriber asks for, and who may have them.

use crate::catalogue::{Class, SignalDef, SignalId};

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum SelectorError {
    #[error("not a signal pattern: {0:?}")]
    Syntax(String),
    #[error("no signal is called {0:?}")]
    Unknown(String),
    /// Also the answer for `identity.*`: a wildcard never matches an identity signal.
    #[error("the pattern {0:?} matches no signal")]
    MatchesNothing(String),
}

/// A set of signals, from patterns such as `control.*`, `ship.fuel.*` or `identity.shard`.
///
/// A wildcard never matches a signal of class [`Class::Identity`], whatever its family: those
/// are named one by one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selector {
    ids: Vec<SignalId>,
}

impl Selector {
    pub fn parse<S: AsRef<str>>(patterns: &[S]) -> Result<Selector, SelectorError> {
        let mut ids = Vec::new();
        for pattern in patterns {
            let pattern = pattern.as_ref();
            match pattern.strip_suffix(".*") {
                Some(stem) => {
                    check(stem, pattern)?;
                    let before = ids.len();
                    ids.extend(SignalId::all().filter(|id| {
                        let def = id.def();
                        def.class == Class::Plain
                            && def
                                .id
                                .strip_prefix(stem)
                                .is_some_and(|rest| rest.starts_with('.'))
                    }));
                    if ids.len() == before {
                        return Err(SelectorError::MatchesNothing(pattern.into()));
                    }
                }
                None => {
                    check(pattern, pattern)?;
                    ids.push(
                        SignalId::of(pattern)
                            .ok_or_else(|| SelectorError::Unknown(pattern.into()))?,
                    );
                }
            }
        }
        Ok(Selector::of(ids))
    }

    pub fn of(mut ids: Vec<SignalId>) -> Selector {
        ids.sort_unstable();
        ids.dedup();
        Selector { ids }
    }

    pub fn ids(&self) -> &[SignalId] {
        &self.ids
    }
}

/// Lower case segments of `a-z`, `0-9` and `_`, joined by single dots.
fn check(id: &str, pattern: &str) -> Result<(), SelectorError> {
    let ok = !id.is_empty()
        && id.split('.').all(|seg| {
            !seg.is_empty()
                && seg
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        });
    if ok {
        Ok(())
    } else {
        Err(SelectorError::Syntax(pattern.into()))
    }
}

/// Decides, per signal, whether a subscriber may read it. The bus asks; it does not decide.
pub trait Access {
    fn allows(&self, def: &SignalDef) -> bool;
}

/// For tests.
pub struct AllowAll;

impl Access for AllowAll {
    fn allows(&self, _: &SignalDef) -> bool {
        true
    }
}

/// Refuses every identity signal.
pub struct PlainOnly;

impl Access for PlainOnly {
    fn allows(&self, def: &SignalDef) -> bool {
        def.class == Class::Plain
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(s: &Selector) -> Vec<&'static str> {
        s.ids().iter().map(|i| i.as_str()).collect()
    }

    #[test]
    fn a_wildcard_takes_the_subtree_and_nothing_else() {
        let s = Selector::parse(&["ship.fuel.*"]).unwrap();
        assert_eq!(names(&s), ["ship.fuel.hydrogen", "ship.fuel.quantum"]);
        // "ship.shield.*" does not take "ship.shield" itself.
        let s = Selector::parse(&["ship.shield.*"]).unwrap();
        assert_eq!(names(&s), ["ship.shield.faces"]);
    }

    #[test]
    fn no_wildcard_matches_an_identity_signal() {
        for def in crate::catalogue::signals() {
            let mut stem = def.id;
            while let Some((head, _)) = stem.rsplit_once('.') {
                stem = head;
                let Ok(s) = Selector::parse(&[format!("{stem}.*")]) else {
                    continue;
                };
                assert!(
                    s.ids().iter().all(|i| i.def().class == Class::Plain),
                    "{stem}.*"
                );
            }
        }
        assert_eq!(
            Selector::parse(&["identity.*"]),
            Err(SelectorError::MatchesNothing("identity.*".into()))
        );
        let s = Selector::parse(&["mission.*"]).unwrap();
        assert!(!names(&s).contains(&"mission.tracked.title"));
        assert!(names(&s).contains(&"mission.active.count"));
    }

    #[test]
    fn exact_ids_and_errors() {
        let s = Selector::parse(&["identity.shard", "control.gear", "control.gear"]).unwrap();
        assert_eq!(s.ids().len(), 2);
        assert_eq!(
            Selector::parse(&["control.warp"]),
            Err(SelectorError::Unknown("control.warp".into()))
        );
        for bad in [
            "",
            "*",
            "control.",
            "Control.gear",
            "control..gear",
            "a.*.b",
            ".*",
        ] {
            assert_eq!(
                Selector::parse(&[bad]),
                Err(SelectorError::Syntax(bad.into())),
                "{bad:?}"
            );
        }
    }
}
