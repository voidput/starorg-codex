//! The host side of a plugin's context: one value per start (spec sections 3 and 7).
//!
//! Every call checks that the start it belongs to is still live, so a thread a plugin left
//! behind after `stop` reaches nothing.

use std::sync::Arc;
use std::sync::mpsc::Sender;

use starorg_plugin_api::{CtxBackend, Denied, LogLevel, PluginState, Report};
use starorg_signals::{Publisher, Subscription};

use crate::host::{Msg, Shared, lock};

pub(crate) struct CtxLink {
    shared: Arc<Shared>,
    idx: usize,
    run: u64,
    tx: Sender<Msg>,
}

impl CtxLink {
    pub(crate) fn new(shared: Arc<Shared>, idx: usize, run: u64, tx: Sender<Msg>) -> CtxLink {
        CtxLink {
            shared,
            idx,
            run,
            tx,
        }
    }

    fn live(&self) -> bool {
        self.shared.live(self.idx, self.run)
    }
}

impl CtxBackend for CtxLink {
    fn subscribe(&self, pattern: &str) -> Result<Subscription, Denied> {
        Err(Denied::new(pattern, "the broker is not built yet"))
    }

    fn publisher(&self, family: &str) -> Result<Publisher, Denied> {
        Err(Denied::new(family, "the broker is not built yet"))
    }

    fn dependency(&self, id: &str) -> Result<PluginState, Denied> {
        if !self.live() {
            return Err(Denied::new(id, "the plugin is not running"));
        }
        let st = &self.shared.statics[self.idx];
        let Some(&dep) = st
            .requires
            .iter()
            .chain(&st.optional)
            .find(|&&d| self.shared.statics[d].manifest.id.as_str() == id)
        else {
            return Err(Denied::new(id, "not in requires or optional"));
        };
        Ok(lock(&self.shared.view).list[dep].state.clone())
    }

    fn report(&self, report: Report) {
        let _ = self.tx.send(Msg::Report {
            idx: self.idx,
            run: self.run,
            report,
        });
    }

    fn log(&self, level: LogLevel, line: &str) {
        if self.live() {
            self.shared.push_log(self.idx, level, line);
        }
    }
}
