//! Rust port of `sc-gamedata`: Star Citizen game data domains read from `Data.p4k` and
//! written as the same JSON datasets (`game-<domain>.json`) the published dumps carry.
//!
//! Layers, each a port of one `sc-gamedata` module:
//!
//! - [`records`] (`records.ts`): records, record sets, reference following, accessors;
//! - [`entity`] (`entity.ts`): components of `EntityClassDefinition` records;
//! - [`localization`] (`localization.ts`): the string table, `localize`, overlays, and the
//!   published-dump redaction (off by default);
//! - [`overlays`] (`sources/overlays.ts`): the community pack registry, fetching (HTTP
//!   supplied by the caller), installed packs, loading a pack from disk;
//! - [`search_index`] (`search-index.ts`): `game-search-index.json`, derived from the
//!   item-tags and ships datasets;
//! - [`cryxml`] (`cryxml.ts`): CryXmlB documents in raw archive files;
//! - [`glob`] (`glob.ts`), [`collate`] (`Intl.Collator`/`localeCompare` orders);
//! - [`output`]: `JSON.stringify(_, null, 2)`-exact writing and the dataset header;
//! - [`domain`] + [`domains`]: the `Domain` trait and the registry;
//! - [`pipeline`]: extraction scoping and running a domain;
//! - [`query`] (`query/*.ts`): fuzzy find, where an item comes from, shops (reads datasets);
//! - [`compare`]: the byte compare and path diff the `gamedata-port` harness uses against golden dumps;
//! - [`schemas`]: the `_schema` stamp of each dataset (put on by the MCP store, outside the
//!   extraction code so it never changes a dataset's cache key);
//! - [`inputs`]: every archive entry the datasets can read (the MCP cache's archive identity);
//! - [`source`]: the real archive via `starorg-data`'s StarBreaker adapter;
//! - [`fixtures`]: in-memory sources for tests.

pub mod collate;
pub mod compare;
pub mod cryxml;
pub mod domain;
pub mod domains;
pub mod entity;
pub mod fixtures;
pub mod glob;
pub mod helpers_gameplay;
pub mod helpers_items;
pub mod helpers_ships;
pub mod helpers_world;
pub mod inputs;
pub mod js;
pub mod localization;
pub mod output;
pub mod overlays;
pub mod pipeline;
pub mod query;
pub mod records;
pub mod schemas;
pub mod search_index;
pub mod source;
pub mod strings;
