//! Ctrl+K's search (`palette_search`): the build's ships, missions and blueprints from the
//! cached game data, items from the Shops and Loot screens' own indexes. Nothing here extracts.

use super::*;
use starorg_core::palette::PaletteIndex;

impl RealBackend {
    /// The channel's index, built once per build (and per Developer mode setting).
    fn palette_index(&self, t: &ChannelRef) -> CmdResult<Arc<PaletteIndex>> {
        let f = self.resolve(t)?;
        let ch = f.channel(&t.channel)?.clone();
        // One build at a time: the next keystroke waits for this one and reuses it.
        let mut kept = dev::lock_or(&self.palette);
        let d = self.loaded(&f, &ch, false)?;
        let records = self.dev_on().is_ok();
        let key = format!("{}/{}/{records}", t.install, d.key);
        if let Some((k, x)) = kept.as_ref()
            && *k == key
        {
            return Ok(x.clone());
        }
        let blueprints = self.bp_catalog(&f, &ch, true).unwrap_or_default();
        let hulls = Catalog::build(&d.game_data, &d.stock).hulls;
        let x = Arc::new(PaletteIndex::build(
            &d.game_data,
            &d.stock,
            &hulls,
            &blueprints,
            records,
        ));
        *kept = Some((key, x.clone()));
        Ok(x)
    }

    pub(super) fn palette_search_of(&self, req: PaletteSearchRequest) -> CmdResult<PaletteSearch> {
        let index = match &req.target {
            Some(t) => self.palette_index(t),
            None => Err(err(ErrorCode::NeedsDecision, "no channel")),
        };
        let game_data = match &index {
            Ok(_) => PaletteDataState::Ready,
            Err(e) if e.code == ErrorCode::NotFound => PaletteDataState::Missing,
            Err(e) if e.code == ErrorCode::NeedsDecision => PaletteDataState::NotSetUp,
            Err(_) => return Err(index.unwrap_err()),
        };
        let limit = req.limit as usize;
        let groups = index
            .map(|x| x.search(&req.query, limit))
            .unwrap_or_default();
        let shops = self.shop_item_search_of(ShopItemSearchRequest {
            target: req.target.clone(),
            query: req.query.clone(),
            key: None,
        });
        let loot = self.loot_list_of(LootListRequest {
            target: req.target,
            view: LootView::Items,
        });
        Ok(palette_result(
            game_data, groups, shops, &loot, &req.query, limit,
        ))
    }
}
