//! A plugin's own live values (spec 22.11): `value_set` into the one map this PC's cockpit
//! windows read. The checks and the map are `starorg_plugin_host::sandbox::values`; nothing here
//! or there touches the signal bus.

use starorg_plugin_api::PluginId;
use starorg_plugin_api::manifest::ValueDecl;
use starorg_plugin_api::wasm::Action;
use starorg_plugin_host::sandbox::values::{LiveValues, PluginValues, Set, slug};
use starorg_plugin_host::sandbox::{Cx, Outcome, Service, StopCause};

use super::super::slots::SlotDef;
use super::Audit;

pub struct ValuesService {
    map: PluginValues,
    slug: Option<String>,
    declared: Vec<ValueDecl>,
    audit: Audit,
    /// Dropped with the instance, also after a panic: its values go with it.
    live: Option<LiveValues>,
    counts: Set,
}

impl ValuesService {
    pub fn new(
        map: PluginValues,
        slot: &SlotDef,
        declared: Vec<ValueDecl>,
        audit: Audit,
    ) -> ValuesService {
        let id = PluginId::parse(slot.id).ok();
        ValuesService {
            map,
            slug: id.as_ref().and_then(slug).map(str::to_string),
            declared,
            audit,
            live: None,
            counts: Set::default(),
        }
    }
}

impl Service for ValuesService {
    fn name(&self) -> &'static str {
        "values"
    }

    fn grants(&self) -> &'static [&'static str] {
        &["values"]
    }

    fn on_start(&mut self, cx: &mut Cx<'_>) {
        // As many as the user agreed to; a package declares exactly that many.
        let most = cx.granted.value_count().unwrap_or(0) as usize;
        let declared = &self.declared[..self.declared.len().min(most)];
        self.live = (self.slug.as_deref()).map(|slug| self.map.start(slug, declared));
        self.counts = Set::default();
    }

    fn on_action(&mut self, action: &Action, cx: &mut Cx<'_>) -> Outcome {
        let Action::ValueSet { values } = action else {
            return Outcome::NotMine;
        };
        let Some(live) = &mut self.live else {
            return Outcome::Denied("not_started");
        };
        if !live.may_set(cx.now) {
            return Outcome::Denied("rate");
        }
        let done = live.set(values);
        self.counts.undeclared += done.undeclared;
        self.counts.refused += done.refused;
        self.counts.over += done.over;
        Outcome::Taken
    }

    fn on_stop(&mut self, _: StopCause) {
        self.live = None;
        let Set {
            undeclared,
            refused,
            over,
        } = std::mem::take(&mut self.counts);
        if undeclared + refused + over > 0 {
            (self.audit)(
                "values",
                &[
                    ("undeclared", undeclared as u64),
                    ("refused", refused as u64),
                    ("over", over as u64),
                ],
            );
        }
    }
}
