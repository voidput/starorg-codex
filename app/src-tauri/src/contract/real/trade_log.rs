//! The Trade log on the real backend: its switch in `config.toml`, the channel it follows, and
//! commodity names from the cached game data. The reader and the file are [`crate::tradelog`]'s.

use std::collections::BTreeSet;
use std::sync::Arc;

use starorg_core::config::Config;
use starorg_core::running;

use super::joysticks::{set_switch, switch_of};
use super::{Found, RealBackend, io};
use crate::contract::trade_log::{Names, TradeLogBackend};
use crate::contract::types::{ChannelRef, CmdResult, LogLevel};
use crate::tradelog::{TradeLogHost, TradeSource};

const KEY: &str = "trade_log";

impl RealBackend {
    /// The install the app opens on (as `overview` picks it), else the first one.
    fn trade_log_install(&self) -> Option<Found> {
        let mut found = self.installs();
        let set_up = |f: &Found| f.install.channels.iter().any(|c| self.is_set_up(f, c));
        let at = found
            .iter()
            .position(|f| f.id.is_some() && set_up(f))
            .or_else(|| found.iter().position(|f| f.id.is_some()))
            .unwrap_or(0);
        (at < found.len()).then(|| found.swap_remove(at))
    }
}

impl TradeLogBackend for RealBackend {
    fn trade_log_switch(&self) -> bool {
        switch_of(&self.config(), KEY)
    }

    fn trade_log_set_switch(&self, on: bool) -> CmdResult<()> {
        let _cfg = self.config_lock();
        let mut cfg = Config::load(self.dirs()).map_err(io)?;
        set_switch(&mut cfg, KEY, on);
        cfg.save(self.dirs()).map_err(io)
    }

    fn trade_log_host(&self) -> &Arc<TradeLogHost> {
        &self.trade_log
    }

    fn trade_log_now_ms(&self) -> i64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(0))
    }

    /// With one channel no process is looked at. The app's own choice comes first, so a game whose
    /// channel cannot be told counts for that one.
    fn trade_log_source(&self) -> Option<TradeSource> {
        let f = self.trade_log_install()?;
        let default = self.config().default_channel;
        let mut channels: Vec<_> = f.install.channels.iter().collect();
        if channels.len() > 1 {
            channels.sort_by_key(|c| {
                (
                    default.as_deref() != Some(c.name.as_str()),
                    !self.is_set_up(&f, c),
                )
            });
            let seen = running::scan();
            let game = channels.iter().position(|c| {
                seen.iter()
                    .any(|s| running::blocks(s, f.install.prefix.as_deref(), &c.name, &c.dir))
            });
            channels.swap(0, game.unwrap_or(0));
        }
        channels.first().map(|c| TradeSource {
            channel: c.name.clone(),
            dir: c.dir.clone(),
        })
    }

    fn trade_log_names(&self, channel: &str, ids: &BTreeSet<String>) -> Names {
        let mut out = Names::new();
        let Some(f) = self.trade_log_install() else {
            return out;
        };
        let others = f.install.channels.iter().map(|c| c.name.as_str());
        for name in std::iter::once(channel).chain(others.filter(|c| *c != channel)) {
            if out.len() == ids.len() {
                break;
            }
            let (tools, ch) = self.shop_tools(Some(&ChannelRef {
                install: f.ui_id(),
                channel: name.to_owned(),
            }));
            let Some(known) = ch.and_then(|c| tools.commodity_names(&c)) else {
                continue;
            };
            for id in ids {
                if let Some(n) = known.get(id) {
                    out.entry(id.clone()).or_insert_with(|| n.clone());
                }
            }
        }
        out
    }

    fn trade_log_cleared(&self) {
        self.sizes_changed();
        self.log(LogLevel::Info, None, None, "Trade log: cleared");
    }
}
