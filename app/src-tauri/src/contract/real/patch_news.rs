//! Home's "What changed this patch" (docs/plans/specs/patch-news.md).
//!
//! - Each time this app has a build's game data in hand (`loaded`, the Blueprints catalogue),
//!   a summary of every ship and blueprint of it is kept in
//!   `<data>/patch-news/<install>-<CHANNEL>.json.gz` (`starorg_core::patch_news`), once per
//!   build and channel per run.
//! - `patch_news` compares the channel's current build with the one read before it, for the
//!   fleet's ships and every character's blueprints of the channel's store. The recipes come
//!   from the Plan materials index when it is cached for the build; nothing is extracted,
//!   downloaded or sent.
//! - No build before the current one is kept (the first run after an app update, or a game
//!   update not read yet): the newest entry of an older build still in the game data cache
//!   (`cache/<install>/<CHANNEL>/`, by its change number) is summarised as the build before,
//!   once per run. None, or not clear which: "first build" stays.
//! - Shop prices: the cheapest UEX price (player-reported, `uex-item-prices.json` in the UEX
//!   folder) of the item each blueprint makes, kept for the current build each time that file
//!   changes. A build keeps the prices it last had while it was current; a price change shows
//!   only when both builds have prices.

use super::first_seen::local_build;
use super::*;
use serde_json::Value;
use starorg_core::patch_news::{self as news, Costs, File, Owned, Recipe, ShopRow, Slot};
use starorg_mcp::wikelo::{Amount, Need, WikeloState};

/// The builds noted this run, and the lock held while the file is read and written.
#[derive(Default)]
pub(super) struct PatchNewsHost {
    /// (install, channel, game data key).
    noted: Mutex<HashSet<(String, String, String)>>,
    /// (install, channel, current game data key): the cache was looked through for an older
    /// build.
    earlier: Mutex<HashSet<(String, String, String)>>,
    /// Held while a channel's file is read and written again.
    writing: Mutex<()>,
}

/// The UEX item prices file is not read past this.
const MAX_PRICES_FILE: u64 = 64 * 1024 * 1024;

/// The rows of `uex-item-prices.json` (`{ prices: [{ item_uuid, item_name, price_buy }] }`).
fn shop_rows(prices: &Value) -> Vec<ShopRow<'_>> {
    prices
        .get("prices")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|r| {
            Some(ShopRow {
                record: r.get("item_uuid").and_then(Value::as_str),
                name: r.get("item_name").and_then(Value::as_str),
                price: r.get("price_buy")?.as_f64()?,
            })
        })
        .collect()
}

/// `1`, `0.5`, `12.25`: no trailing zeros.
fn amount(v: f64) -> String {
    let s = format!("{v:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// `2 SCU Iron (quality 300+)`, `1x Filler Frame`.
fn amount_text(a: &Amount) -> String {
    let unit = if a.unit == "x" {
        "x".to_string()
    } else {
        format!(" {}", a.unit)
    };
    let quality = a
        .min_quality
        .filter(|q| *q > 0.0)
        .map(|q| format!(" (quality {}+)", amount(q)))
        .unwrap_or_default();
    format!("{}{unit} {}{quality}", amount(a.amount), a.name)
}

/// What is compared: key, amount and least quality.
fn amount_id(a: &Amount) -> String {
    format!(
        "{}:{}:{}",
        a.key,
        amount(a.amount),
        a.min_quality.map(amount).unwrap_or_default()
    )
}

/// One craft's first tier, by slot: what each slot asks for, a choice as its options.
fn recipe_of(need: &Need) -> Recipe {
    let mut out = Recipe::new();
    let Some(r) = &need.recipe else {
        return out;
    };
    let mut slots: Vec<(String, Slot)> = r
        .parts
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let base = p
                .label
                .clone()
                .or_else(|| p.options.first().map(|o| o.what.name.clone()))
                .unwrap_or_else(|| format!("Part {}", i + 1));
            let mut ids: Vec<String> = p.options.iter().map(|o| amount_id(&o.what)).collect();
            ids.sort();
            let texts: Vec<String> = p.options.iter().map(|o| amount_text(&o.what)).collect();
            let text = if p.options.len() > 1 {
                format!("choose {} of: {}", p.pick, texts.join(", "))
            } else {
                texts.join("")
            };
            let id = format!("{}/{}", p.pick, ids.join("|"));
            (base, Slot { id, text })
        })
        .collect();
    // Parts of one label are numbered by what they ask for, never by their place.
    slots.sort_by(|a, b| (&a.0, &a.1.id).cmp(&(&b.0, &b.1.id)));
    for (base, slot) in slots {
        let mut label = base.clone();
        let mut n = 2;
        while out.contains_key(&label) {
            label = format!("{base} ({n})");
            n += 1;
        }
        out.insert(label, slot);
    }
    out
}

impl RealBackend {
    fn patch_news_path(&self, install: &str, channel: &str) -> PathBuf {
        news::path(self.dirs(), install, channel)
    }

    /// Keep the summary of a build this app just read. Quiet: a failure only means the card
    /// has less to compare later, and it is not tried again this run.
    pub(super) fn note_patch_news(&self, install: &str, ch: &Channel, d: &LoadedData) {
        let Some(build) = local_build(&ch.name, &d.game_data, ch.build.as_ref()) else {
            return;
        };
        let mut noted = self
            .patch_news
            .noted
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let key = (
            install.to_string(),
            ch.name.to_ascii_uppercase(),
            d.key.clone(),
        );
        if noted.contains(&key) {
            return;
        }
        let _held = self.patch_news_writing();
        let path = self.patch_news_path(install, &ch.name);
        let mut file = File::load(&path);
        noted.insert(key);
        if file.has(&build.build, &d.key) {
            return;
        }
        file.note(news::Summary::of(
            &build.build,
            &d.key,
            &d.game_data,
            &d.stock,
        ));
        let _ = file.save(&path);
    }

    fn patch_news_writing(&self) -> MutexGuard<'_, ()> {
        self.patch_news
            .writing
            .lock()
            .unwrap_or_else(|p| p.into_inner())
    }

    /// The fleet's hulls and every character's blueprints in the channel's store (HOTFIX
    /// reads LIVE's), as stored: no log scan.
    fn patch_news_owned(&self, f: &Found, ch: &Channel) -> Owned {
        let mut owned = Owned::default();
        if let Ok(fleet) = FleetFile::load(self.dirs()) {
            for h in &fleet.hulls {
                owned.add_hull(&h.hull);
            }
        }
        let store = f.channel(blueprints::store_channel(&ch.name)).unwrap_or(ch);
        let data = self.data_dir(f, store);
        if let Ok(chars) = blueprints::load_characters(&data) {
            for g in chars.characters.keys() {
                if let Ok(set) = blueprints::load_set(&data, g) {
                    owned.add_blueprints(&set);
                }
            }
        }
        if let Ok(set) = blueprints::load_unattributed(&data) {
            owned.add_blueprints(&set);
        }
        owned
    }

    /// The recipes of every blueprint of the build, when the Plan materials are cached for it.
    fn patch_news_recipes(
        &self,
        req: &ChannelRef,
        keys: &[String],
    ) -> Option<HashMap<String, Recipe>> {
        let (tools, ch) = self.loot_tools(Some(req))?;
        let plan = tools.plan_materials(Some(&ch), keys);
        (plan.state == WikeloState::Ready).then(|| {
            plan.blueprints
                .into_iter()
                .map(|c| {
                    let r = c.need.as_ref().map(recipe_of).unwrap_or_default();
                    (c.key, r)
                })
                .collect()
        })
    }

    /// The UEX item prices file's size and time, when it is there.
    fn uex_prices_stamp(&self) -> Option<String> {
        let path = self.uex_dir().join(starorg_net::uex::PRICES_FILE);
        let meta = std::fs::metadata(path).ok().filter(|m| m.is_file())?;
        let at = meta
            .modified()
            .ok()?
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?;
        Some(format!("{}:{}", meta.len(), at.as_nanos()))
    }

    /// The cheapest shop price per blueprint of the build in `d`, from the UEX item prices.
    /// `None`: the file cannot be read; the summary keeps the prices it had.
    fn patch_news_prices(&self, d: &LoadedData) -> Option<HashMap<String, f64>> {
        let path = self.uex_dir().join(starorg_net::uex::PRICES_FILE);
        let bytes = fsutil::read_limited(&path, MAX_PRICES_FILE).ok()??;
        let v: Value = serde_json::from_slice(&bytes).ok()?;
        Some(news::cheapest_prices(&d.game_data, &d.stock, shop_rows(&v)))
    }

    /// When no build other than the current one is kept (the first run after an app update,
    /// or a game update not read yet): the newest entry of an older build still in the
    /// channel's game data cache is summarised as the build before. Once per run and current
    /// build. The cache is only read: nothing is extracted, downloaded, removed or marked as
    /// used. None, or not clear which entry: nothing is noted.
    pub(super) fn note_earlier_from_cache(&self, install: &str, ch: &Channel) {
        let Some(now) = ch.build.as_ref() else {
            return;
        };
        let (Some(change), true) = (now.change, self.ctx().use_cache) else {
            return;
        };
        let Ok(fp) = ch.fingerprint() else {
            return;
        };
        let key = KeyInputs::local(&fp, &self.ctx().starbreaker_commit).key();
        let once = (
            install.to_string(),
            ch.name.to_ascii_uppercase(),
            key.clone(),
        );
        let first = self
            .patch_news
            .earlier
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(once);
        let path = self.patch_news_path(install, &ch.name);
        if !first || File::load(&path).has_other(&now.version) {
            return;
        }
        let dir = self.dirs().channel_cache(install, &ch.name);
        let schemas = news::EARLIER_SCHEMA_FROM..=starorg_core::model::GAMEDATA_SCHEMA;
        let cache::Earlier::Entry(inputs) = cache::earlier_entry(&dir, &key, change, schemas)
        else {
            return;
        };
        let Some(l) = cache::peek(&dir, &inputs, self.ctx().min_stock_keys) else {
            return;
        };
        // The build the entry was keyed with, by another version than the current one.
        let Some(version) = l
            .game_data
            .build
            .as_ref()
            .filter(|b| b.change.is_none() || b.change == inputs.change)
            .map(|b| b.version.clone())
            .filter(|v| !v.is_empty() && *v != now.version)
        else {
            return;
        };
        let s = news::Summary::of(
            &version,
            &inputs.key(),
            &l.game_data,
            &StockIni::parse(l.base_ini),
        );
        let _held = self.patch_news_writing();
        let mut file = File::load(&path);
        if file.note_earlier(s, &now.version) {
            let _ = file.save(&path);
        }
    }

    pub(super) fn patch_news_of(&self, req: ChannelRef) -> CmdResult<PatchNews> {
        let f = self.resolve(&req)?;
        let ch = f.channel(&req.channel)?.clone();
        let Some(install) = f.id.clone() else {
            return Ok(PatchNews::not_read());
        };
        self.note_earlier_from_cache(&install, &ch);
        let path = self.patch_news_path(&install, &ch.name);
        let stamp = self.uex_prices_stamp();
        // A build whose summary is kept is answered from the file alone (the app's start reads
        // no game data for Home), unless shop prices newer than its own are to be kept.
        let manifest = ch.build.as_ref().map(|b| b.version.clone());
        let key = ch
            .fingerprint()
            .ok()
            .map(|fp| KeyInputs::local(&fp, &self.ctx().starbreaker_commit).key());
        let fresh = manifest.as_ref().zip(key.as_ref()).is_some_and(|(v, k)| {
            File::load(&path)
                .find(v, k)
                .is_some_and(|s| stamp.is_none() || s.prices_from() == stamp.as_deref())
        });
        let d = if fresh {
            None
        } else {
            match self.loaded(&f, &ch, false) {
                Ok(d) => Some(d),
                Err(e) if matches!(e.code, ErrorCode::NotFound | ErrorCode::NeedsDecision) => None,
                Err(e) => return Err(e),
            }
        };
        let build = match &d {
            Some(d) => local_build(&ch.name, &d.game_data, ch.build.as_ref()).map(|b| b.build),
            None => manifest,
        };
        let Some(build) = build else {
            return Ok(PatchNews::not_read());
        };
        if let Some(d) = &d {
            // `loaded` noted it, unless it was in memory before this run's first note.
            self.note_patch_news(&install, &ch, d);
        }
        let mut file = File::load(&path);
        // Recipes once per build, worked out without the lock (the Plan index may be built).
        let keys = file
            .get(&build)
            .filter(|s| !s.has_recipes())
            .map(news::Summary::blueprint_keys);
        let recipes = keys.and_then(|k| self.patch_news_recipes(&req, &k));
        let new_prices = file
            .get(&build)
            .is_some_and(|s| stamp.is_some() && s.prices_from() != stamp.as_deref());
        let prices = d
            .as_ref()
            .filter(|_| new_prices)
            .and_then(|d| self.patch_news_prices(d));
        if recipes.is_some() || prices.is_some() {
            let _held = self.patch_news_writing();
            file = File::load(&path);
            let costs = Costs {
                recipes,
                prices_from: prices.as_ref().and(stamp),
                prices,
            };
            if file.add_costs(&build, costs) {
                let _ = file.save(&path);
            }
        }
        if file.get(&build).is_none() {
            // Never "no earlier": the build is not read, or its summary could not be written.
            return Ok(match d {
                Some(_) => PatchNews::not_kept(&build),
                None => PatchNews::not_read(),
            });
        }
        let owned = self.patch_news_owned(&f, &ch);
        let report = file.report(&build, &owned);
        Ok(PatchNews::of(&build, report))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use starorg_mcp::wikelo::Part;

    fn need(name: &str, amount: f64, unit: &str, q: Option<f64>) -> Need {
        Need {
            what: Amount {
                key: name.to_ascii_lowercase(),
                name: name.into(),
                amount,
                unit: unit.into(),
                min_quality: q,
            },
            recipe: None,
        }
    }

    #[test]
    fn a_recipe_is_its_slots_and_their_order_does_not_count() {
        let made = |parts: Vec<Part>| Need {
            recipe: Some(starorg_mcp::wikelo::Recipe {
                blueprint: "bp".into(),
                crafts: 1.0,
                seconds: Some(90.0),
                parts,
                more_tiers: false,
                other_blueprints: 0,
            }),
            ..need("Filler Shield", 1.0, "x", None)
        };
        let frame = Part {
            label: Some("FRAME".into()),
            pick: 1,
            options: vec![need("Iron", 0.5, "SCU", Some(300.0))],
        };
        let choice = Part {
            label: Some("ASPECT".into()),
            pick: 1,
            options: vec![
                need("Gold", 1.0, "SCU", None),
                need("Tin", 2.0, "SCU", None),
            ],
        };
        let unnamed = Part {
            label: None,
            pick: 1,
            options: vec![need("Filler Wire", 2.0, "x", None)],
        };
        let r = recipe_of(&made(vec![frame.clone(), choice.clone(), unnamed]));
        assert_eq!(r["FRAME"].text, "0.5 SCU Iron (quality 300+)");
        assert_eq!(r["ASPECT"].text, "choose 1 of: 1 SCU Gold, 2 SCU Tin");
        assert_eq!(r["Filler Wire"].text, "2x Filler Wire");
        let mut swapped = choice.clone();
        swapped.options.reverse();
        let s = recipe_of(&made(vec![swapped, frame.clone()]));
        assert_eq!(s["ASPECT"].id, r["ASPECT"].id, "options in another order");
        let twice = recipe_of(&made(vec![frame.clone(), frame.clone()]));
        assert_eq!(twice.keys().collect::<Vec<_>>(), ["FRAME", "FRAME (2)"]);
        // Two parts of one label: numbered by what they ask for, not by their place.
        let other = Part {
            options: vec![need("Tin", 1.0, "SCU", None)],
            ..frame.clone()
        };
        let a = recipe_of(&made(vec![frame.clone(), other.clone()]));
        let b = recipe_of(&made(vec![other, frame.clone()]));
        assert_eq!(a, b, "the same parts in another order");
        assert!(recipe_of(&need("Raw", 1.0, "SCU", None)).is_empty());
    }
}
