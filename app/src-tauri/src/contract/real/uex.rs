//! UEX market data in the real backend: the token (Settings -> Online and privacy) and "Fetch now",
//! over [`starorg_net::uex`].
//!
//! - Nothing is sent while "Download UEX market prices" is off (`network-off`).
//! - The token lives in [`crate::tokens`] (keyring entry `uex`, or `uex.token`); `app.json`
//!   keeps only where it is, so the status never touches the keyring. The token is never
//!   returned, logged or put in an error.
//! - All three files land in the UEX folder `obtain_status` reports (`<cache>/mcp/uex`), the one
//!   WHERE TO GET, the Sources card and the MCP server read.

use super::convert::err;
use super::dev::lock_or;
use super::*;
use crate::tokens::Slot;
use starorg_net::uex::{self, UexError, UexTransport};

/// What "Fetch now" needs from outside; tests swap the transport.
pub struct UexDeps {
    pub transport: Arc<dyn UexTransport>,
    /// Held while a fetch runs: a second one is `busy`.
    pub running: Mutex<()>,
    /// The Shops screen's tools when no install is known (UEX files only, nothing linked).
    bare: Mutex<Option<Arc<starorg_mcp::tools::Tools>>>,
}

impl Default for UexDeps {
    fn default() -> Self {
        Self::with(Arc::new(uex::HttpTransport::new()))
    }
}

impl UexDeps {
    pub fn with(transport: Arc<dyn UexTransport>) -> Self {
        Self {
            transport,
            running: Mutex::new(()),
            bare: Mutex::new(None),
        }
    }
}

/// The bare shop tools never extract (no channel, and the Shops screen reads the cache only).
struct NoExtract;

impl starorg_mcp::worker::Extractor for NoExtract {
    fn extract(
        &self,
        _p4k: &Path,
        dataset: &str,
        _out: &Path,
    ) -> Result<starorg_mcp::worker::Measurement, String> {
        Err(format!("{dataset}: not extracted for the Shops screen"))
    }
}

fn uex_off() -> AppError {
    err(
        ErrorCode::NetworkOff,
        "Turn on \"Download UEX market prices\" under Settings > Online and privacy first.",
    )
}

fn store_label(k: TokenStoreKind) -> &'static str {
    match k {
        TokenStoreKind::Keyring => "keyring",
        TokenStoreKind::File => "file",
    }
}

impl RealBackend {
    /// `<cache>/mcp/uex`.
    pub(super) fn uex_dir(&self) -> PathBuf {
        starorg_mcp::tools::uex_dir(&self.dirs().cache.join("mcp"))
    }

    pub(super) fn uex_token_view(&self) -> UexTokenStatus {
        let store = self.app_file().uex_token;
        UexTokenStatus {
            set: store.is_some(),
            store,
        }
    }

    pub(super) fn save_uex_token(&self, req: UexTokenRequest) -> CmdResult<UexTokenStatus> {
        let token = uex::clean_token(req.token.as_deref().unwrap_or(""))
            .map_err(|m| err(ErrorCode::Invalid, m))?;
        let tokens = self.starorg.tokens.clone();
        let mut a = self.app_file();
        match token {
            Some(t) => {
                let kind = tokens
                    .set(Slot::Uex, &t)
                    .map_err(|e| err(ErrorCode::Internal, format!("UEX token not saved: {e}")))?;
                a.uex_token = Some(kind);
                self.save_app_file(&a)?;
                self.log(
                    LogLevel::Info,
                    Some(JobKind::Uex),
                    None,
                    &format!("UEX token saved ({})", store_label(kind)),
                );
            }
            None => {
                // The app file forgets it even when the keyring refuses the delete: the token
                // is never read or sent again. The failure is reported after.
                let removed = tokens.delete(Slot::Uex);
                a.uex_token = None;
                self.save_app_file(&a)?;
                if let Err(e) = removed {
                    let place = e.kept_in.place();
                    let msg = format!(
                        "UEX token no longer used, but it could not be removed from {place} ({e}); remove it there by hand"
                    );
                    self.log(LogLevel::Warn, Some(JobKind::Uex), None, &msg);
                    return Err(err(ErrorCode::Internal, msg));
                }
                self.log(
                    LogLevel::Info,
                    Some(JobKind::Uex),
                    None,
                    "UEX token removed",
                );
            }
        }
        Ok(self.uex_token_view())
    }

    /// The saved token, when the app file says there is one.
    fn uex_token(&self) -> CmdResult<Option<String>> {
        if self.app_file().uex_token.is_none() {
            return Ok(None);
        }
        match self.starorg.tokens.get(Slot::Uex) {
            Ok(t) => Ok(t.map(|(t, _)| t)),
            Err(e) => Err(err(
                ErrorCode::Internal,
                format!("cannot read the UEX token: {e}"),
            )),
        }
    }

    pub(super) fn run_fetch_uex(&self) -> CmdResult<ObtainStatus> {
        if !self.settings().network.uex {
            return Err(uex_off());
        }
        let Ok(_running) = self.uex.running.try_lock() else {
            return Err(err(
                ErrorCode::Busy,
                "UEX market data is already being downloaded",
            ));
        };
        let token = self.uex_token()?;
        let job = self.job_start(JobKind::Uex, None, 1, "Downloading UEX market data");
        let started = std::time::Instant::now();
        let r = uex::fetch_market(
            self.uex.transport.as_ref(),
            &self.uex_dir(),
            token.as_deref(),
        );
        match r {
            Ok(rep) => {
                let msg = format!(
                    "Downloaded UEX market data: {} prices for {} items, {} for {} commodities, at {} terminals ({:.1} MB, {:.1} s)",
                    group(rep.prices),
                    group(rep.items),
                    group(rep.commodity_prices),
                    group(rep.commodities),
                    group(rep.terminals),
                    rep.bytes as f64 / 1_000_000.0,
                    started.elapsed().as_secs_f64()
                );
                self.log(LogLevel::Info, Some(JobKind::Uex), None, &msg);
                self.job_end(job, JobPhase::Done, &msg, None);
                Ok(self.obtain_status_now())
            }
            Err(e) => {
                let code = match e {
                    UexError::Token(_) => ErrorCode::Invalid,
                    _ => ErrorCode::Internal,
                };
                // UexError text never holds the token (starorg_net::uex).
                let msg = e.to_string();
                self.log(LogLevel::Warn, Some(JobKind::Uex), None, &msg);
                self.job_end(job, JobPhase::Failed, &msg, None);
                Err(err(code, msg))
            }
        }
    }

    pub(super) fn obtain_status_now(&self) -> ObtainStatus {
        obtain_status_in(&self.uex_dir())
    }

    /// The Shops screen's tools and channel: the install's (the Sources card's, sharing its
    /// dataset cache) when `target` resolves, else tools over the UEX folder alone.
    pub(super) fn shop_tools(
        &self,
        target: Option<&ChannelRef>,
    ) -> (Arc<starorg_mcp::tools::Tools>, Option<String>) {
        if let Some(t) = target
            && let Ok(f) = self.resolve(t)
            && let Ok(tools) = self.origin_tools(&f)
        {
            return (tools, Some(t.channel.clone()));
        }
        let mut g = lock_or(&self.uex.bare);
        let tools = g.get_or_insert_with(|| {
            Arc::new(starorg_mcp::tools::Tools::new(
                starorg_mcp::store::Store::new(starorg_mcp::config_for(
                    None,
                    self.dirs(),
                    Arc::new(NoExtract),
                ))
                .with_notify(self.store_notify()),
            ))
        });
        (tools.clone(), None)
    }

    /// `read_game_data`'s last step: extract what the Shops screen links rows with (item-tags,
    /// ship-components) through the Sources card's tools, so the same worker, memory limit
    /// and dataset cache. Skipped for test sources, which have no `Data.p4k` to read.
    pub(super) fn warm_shop_links(&self, f: &Found, channel: &str) -> Result<(), String> {
        if !self.cfg.source.obtain_hints() {
            return Ok(());
        }
        let tools = self.origin_tools(f).map_err(|e| e.message)?;
        tools.warm_shop_links(channel).map_err(|e| e.0)
    }

    pub(super) fn shop_directory(&self, req: ShopInventoryRequest) -> ShopDirectory {
        let (tools, ch) = self.shop_tools(req.target.as_ref());
        tools.shop_directory(ch.as_deref())
    }

    pub(super) fn shop_items_of(&self, req: ShopItemsRequest) -> ShopItems {
        let (tools, ch) = self.shop_tools(req.target.as_ref());
        tools.shop_items(ch.as_deref(), req.terminal)
    }

    pub(super) fn shop_item_search_of(&self, req: ShopItemSearchRequest) -> ShopItemSearch {
        let (tools, ch) = self.shop_tools(req.target.as_ref());
        tools.shop_item_search(ch.as_deref(), &req.query, req.key.as_deref())
    }

    /// The Commodities screen's list, through the same tools (and so the same per-build
    /// dataset cache) as Shops and the Sources card; cached data only.
    pub(super) fn commodity_list_of(&self, req: CommodityListRequest) -> CommodityDirectory {
        let (tools, ch) = self.shop_tools(req.target.as_ref());
        tools.commodity_list(ch.as_deref())
    }

    pub(super) fn commodity_detail_of(&self, req: CommodityDetailRequest) -> CommodityInfo {
        let (tools, ch) = self.shop_tools(req.target.as_ref());
        tools.commodity_detail(ch.as_deref(), &req.id)
    }

    /// The Mining tab, through the same tools and per-build cache; cached data only.
    pub(super) fn mining_list_of(&self, req: MiningListRequest) -> MiningDirectory {
        let (tools, ch) = self.shop_tools(req.target.as_ref());
        tools.mining_list(ch.as_deref())
    }

    pub(super) fn mining_detail_of(&self, req: MiningDetailRequest) -> MiningInfo {
        let (tools, ch) = self.shop_tools(req.target.as_ref());
        tools.mining_detail(ch.as_deref(), &req.id)
    }

    pub(super) fn mining_scan_of(&self, req: MiningScanRequest) -> MiningScan {
        let (tools, ch) = self.shop_tools(req.target.as_ref());
        tools.mining_scan(ch.as_deref(), req.signature)
    }

    /// "Read game data": the Mining tab's rock physics and laser datasets, under the same
    /// worker and memory limit as the Where to get datasets.
    /// Says why when this game data source extracts no datasets (a test source has no
    /// `Data.p4k`), so the Mining tab's "not read yet" is not a silent no-op.
    pub(super) fn warm_mining(&self, f: &Found, channel: &str) -> Result<(), String> {
        if !self.cfg.source.obtain_hints() {
            return Err(
                "this game data source extracts no datasets, so the mining physics and \
                        laser data stay not read"
                    .into(),
            );
        }
        let tools = self.origin_tools(f).map_err(|e| e.message)?;
        tools.warm_mining(channel).map_err(|e| e.0)
    }

    /// "Read game data": the star map (`game-starmap`), for the place links of open contracts,
    /// under the same worker and memory limit as the Where to get datasets.
    pub(super) fn warm_starmap(&self, f: &Found, channel: &str) -> Result<(), String> {
        if !self.cfg.source.obtain_hints() {
            return Err(
                "this game data source extracts no datasets, so the star map stays not read".into(),
            );
        }
        let tools = self.origin_tools(f).map_err(|e| e.message)?;
        tools.warm_starmap(channel).map_err(|e| e.0)
    }

    /// "Read game data": the Loot screen's NPC worn-gear dataset (`game-npc-loadouts`),
    /// under the same worker and memory limit as the Where to get datasets.
    pub(super) fn warm_npc_gear(&self, f: &Found, channel: &str) -> Result<(), String> {
        if !self.cfg.source.obtain_hints() {
            return Err(
                "this game data source extracts no datasets, so the NPC worn gear stays not read"
                    .into(),
            );
        }
        let tools = self.origin_tools(f).map_err(|e| e.message)?;
        tools.warm_npc_gear(channel).map_err(|e| e.0)
    }

    /// "Read game data": what the Wikelo screen reads (trades, blueprints, item names,
    /// strings), under the same worker and memory limit as the Where to get datasets.
    pub(super) fn warm_wikelo(&self, f: &Found, channel: &str) -> Result<(), String> {
        if !self.cfg.source.obtain_hints() {
            return Err(
                "this game data source extracts no datasets, so Wikelo stays not read".into(),
            );
        }
        let tools = self.origin_tools(f).map_err(|e| e.message)?;
        tools.warm_wikelo(channel).map_err(|e| e.0)
    }
}

/// `24,146`.
fn group(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn groups_thousands() {
        assert_eq!(super::group(7), "7");
        assert_eq!(super::group(826), "826");
        assert_eq!(super::group(2438), "2,438");
        assert_eq!(super::group(1_234_567), "1,234,567");
    }
}
