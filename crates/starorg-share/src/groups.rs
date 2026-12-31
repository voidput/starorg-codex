//! The data groups a user can share, every one off by default (spec, "Nothing sent by
//! default").

use serde::{Deserialize, Serialize};

/// One switch in the relay settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Group {
    Ship,
    Pilot,
    Flight,
    Location,
    /// Named in the spec; the relay's web UI reads nothing for it yet, so it sends nothing.
    Crime,
    /// Named in the spec; the relay's web UI reads nothing for it yet, so it sends nothing.
    Contract,
    /// The shard you are on, and how its server does. Apart from location: it says which copy
    /// of the world, not where in it.
    Shard,
}

impl Group {
    pub const ALL: [Group; 7] = [
        Group::Ship,
        Group::Pilot,
        Group::Flight,
        Group::Location,
        Group::Crime,
        Group::Contract,
        Group::Shard,
    ];

    /// The name used in settings and in the frame's `shared` marker.
    pub fn name(self) -> &'static str {
        match self {
            Group::Ship => "ship",
            Group::Pilot => "pilot",
            Group::Flight => "flight",
            Group::Location => "location",
            Group::Crime => "crime",
            Group::Contract => "contract",
            Group::Shard => "shard",
        }
    }

    pub fn from_name(name: &str) -> Option<Group> {
        Group::ALL.into_iter().find(|g| g.name() == name)
    }

    /// Whether switching this group on can send anything at all in this version.
    pub fn sends_data(self) -> bool {
        !matches!(self, Group::Crime | Group::Contract)
    }

    /// Whether this group needs another one on before it sends anything. Flight fields live
    /// under `vehicle.state`: sent without the ship group they would draw as a ship with
    /// empty bars, so flight sends only together with ship.
    pub fn requires(self) -> Option<Group> {
        match self {
            Group::Flight => Some(Group::Ship),
            _ => None,
        }
    }

    /// Every field this group sends, as `<kind>:<path>`, to list next to its switch.
    pub fn fields(self) -> Vec<String> {
        crate::filter::group_fields(self)
    }
}

/// Which groups are switched on. `Default` is every group off.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct Selection {
    pub ship: bool,
    pub pilot: bool,
    pub flight: bool,
    pub location: bool,
    pub crime: bool,
    pub contract: bool,
    pub shard: bool,
}

impl Selection {
    /// Every group off.
    pub fn none() -> Self {
        Self::default()
    }

    pub fn is_on(&self, g: Group) -> bool {
        match g {
            Group::Ship => self.ship,
            Group::Pilot => self.pilot,
            Group::Flight => self.flight,
            Group::Location => self.location,
            Group::Crime => self.crime,
            Group::Contract => self.contract,
            Group::Shard => self.shard,
        }
    }

    pub fn set(&mut self, g: Group, on: bool) {
        let slot = match g {
            Group::Ship => &mut self.ship,
            Group::Pilot => &mut self.pilot,
            Group::Flight => &mut self.flight,
            Group::Location => &mut self.location,
            Group::Crime => &mut self.crime,
            Group::Contract => &mut self.contract,
            Group::Shard => &mut self.shard,
        };
        *slot = on;
    }

    pub fn with(mut self, g: Group) -> Self {
        self.set(g, true);
        self
    }

    /// The groups switched on.
    pub fn on(&self) -> Vec<Group> {
        Group::ALL.into_iter().filter(|g| self.is_on(*g)).collect()
    }

    /// The groups that really send something: on, able to send in this version, and with
    /// what they require also on. This is the frame's `shared` marker.
    pub fn sending(&self) -> Vec<Group> {
        Group::ALL
            .into_iter()
            .filter(|g| {
                self.is_on(*g) && g.sends_data() && g.requires().is_none_or(|r| self.is_on(r))
            })
            .collect()
    }

    pub fn sends(&self, g: Group) -> bool {
        self.sending().contains(&g)
    }

    /// False when nothing would be sent: then the app connects to nothing.
    pub fn sends_anything(&self) -> bool {
        !self.sending().is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_off_by_default() {
        let s = Selection::default();
        assert!(Group::ALL.iter().all(|g| !s.is_on(*g)));
        assert!(!s.sends_anything());
        // Missing keys in a stored config are off too.
        let s: Selection = serde_json::from_str("{}").unwrap();
        assert_eq!(s, Selection::none());
        let s: Selection = serde_json::from_str(r#"{"pilot":true}"#).unwrap();
        assert_eq!(s.on(), vec![Group::Pilot]);
    }

    #[test]
    fn sending_rules() {
        assert!(
            !Selection::none()
                .with(Group::Crime)
                .with(Group::Contract)
                .sends_anything()
        );
        let s = Selection::none().with(Group::Flight);
        assert!(!s.sends_anything(), "flight needs ship");
        let s = s.with(Group::Ship);
        assert_eq!(s.sending(), vec![Group::Ship, Group::Flight]);
        let s = Selection::none().with(Group::Location).with(Group::Crime);
        assert_eq!(s.sending(), vec![Group::Location]);
    }

    #[test]
    fn names_round_trip() {
        for g in Group::ALL {
            assert_eq!(Group::from_name(g.name()), Some(g));
            assert_eq!(
                serde_json::to_string(&g).unwrap(),
                format!("\"{}\"", g.name())
            );
            assert_eq!(g.fields().is_empty(), !g.sends_data(), "{g:?}");
        }
        assert_eq!(Group::from_name("balance"), None);
    }
}
