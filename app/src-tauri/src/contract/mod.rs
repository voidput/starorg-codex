//! The app <-> core command contract (issue #15).
//!
//! - [`types`]: every request and response shape, mirrored in `app/src/lib/contract/types.ts`.
//! - [`Backend`]: what the UI can ask for. Commands are thin: they unpack the request, call the
//!   backend off the main thread and forward progress as [`types::JOB_EVENT`] events.
//! - [`real::RealBackend`]: the default, over `starorg-core` and `starorg-data`.
//! - `mock::MockBackend`: synthetic data and in-memory state, for UI work without a game
//!   install (feature `mock-backend`) and for the contract tests. [`crate::run`] picks one;
//!   the commands do not change.
//!
//! Command names are snake_case and take one argument named `req` (or none), so the TS client
//! is a straight `invoke(name, { req })`.

pub mod app_switches;
pub mod assets;
pub mod cockpit;
pub mod design_draft_live;
pub mod design_drafts;
pub mod dev;
pub mod devices;
pub mod finder;
pub mod fleet;
pub mod game_overlay;
pub mod hotkeys;
pub mod joysticks;
pub mod lan;
#[cfg(any(test, feature = "mock-backend"))]
pub mod mock;
#[cfg(any(test, feature = "mock-backend"))]
pub mod mock_assets;
#[cfg(any(test, feature = "mock-backend"))]
pub mod mock_commodities;
#[cfg(any(test, feature = "mock-backend"))]
pub mod mock_dev;
#[cfg(any(test, feature = "mock-backend"))]
pub mod mock_devices;
#[cfg(any(test, feature = "mock-backend"))]
pub mod mock_finder;
#[cfg(any(test, feature = "mock-backend"))]
pub mod mock_game_overlay;
#[cfg(any(test, feature = "mock-backend"))]
pub mod mock_hotkeys;
#[cfg(any(test, feature = "mock-backend"))]
pub mod mock_joysticks;
#[cfg(any(test, feature = "mock-backend"))]
pub mod mock_lan;
#[cfg(any(test, feature = "mock-backend"))]
pub mod mock_loot;
#[cfg(any(test, feature = "mock-backend"))]
pub mod mock_overlay;
#[cfg(any(test, feature = "mock-backend"))]
pub mod mock_packs;
#[cfg(any(test, feature = "mock-backend"))]
pub mod mock_patch_repos;
#[cfg(any(test, feature = "mock-backend"))]
pub mod mock_plugins;
#[cfg(any(test, feature = "mock-backend"))]
pub mod mock_relay;
#[cfg(any(test, feature = "mock-backend"))]
pub mod mock_settings_backup;
#[cfg(any(test, feature = "mock-backend"))]
pub mod mock_shops;
#[cfg(any(test, feature = "mock-backend"))]
pub mod mock_telemetry;
#[cfg(any(test, feature = "mock-backend"))]
pub mod mock_trade_log;
pub mod nav;
pub mod open;
pub mod overlay;
pub mod packs;
mod pc_values;
pub mod plugin_links;
pub mod plugin_packages;
pub mod plugins;
pub mod real;
pub mod refinery;
pub mod relay;
pub mod relay_slot;
pub mod schema;
pub(crate) mod server_values;
pub mod settings_backup;
pub mod signals;
pub mod strings_query;
pub mod telemetry;
pub mod timers;
pub mod trade_log;
pub mod types;

use std::sync::Arc;
use tauri::Emitter;
use types::*;

/// The channel whose blueprints `channel` shares (`LIVE` for HOTFIX), `None` when it keeps its
/// own ([`starorg_core::blueprints::store_channel`]). Both backends say it the same way.
pub fn shared_with(channel: &str) -> Option<String> {
    let owner = starorg_core::blueprints::store_channel(channel);
    (owner != channel).then(|| owner.to_string())
}

/// Called with each progress update of a long job.
pub type Progress<'a> = &'a (dyn Fn(JobProgress) + Send + Sync);

/// `dumpers_sync` while the Dumper's Repo plugin is off (`network-off`).
pub const DUMPERS_OFF: &str =
    "Turn on the Dumper's Repo plugin under Settings > Add-ons > Plugins first.";

/// Everything the UI can ask of the core. Implementations must be cheap to call from many
/// threads; long jobs report through `progress`.
/// Developer mode (addendum 7) is the [`dev::DevBackend`] half; its assets (7.16) the
/// [`assets::AssetBackend`] half; live telemetry (experimental) the
/// [`telemetry::TelemetryBackend`] half; the telemetry relay the [`relay::RelayBackend`] half;
/// LAN view the [`lan::LanBackend`] half; the stream overlay the [`overlay::OverlayBackend`]
/// half; the game overlay the [`game_overlay::GameOverlayBackend`] half; the global keys the
/// [`hotkeys::HotkeyBackend`] half; the Plugins list the [`plugins::PluginBackend`] half; device lights the
/// [`devices::DeviceBackend`] half; joystick slots the [`joysticks::JoystickBackend`] half; Navigation the
/// [`nav::NavBackend`] half; Settings backup the [`settings_backup::SettingsBackupBackend`] half;
/// the Trade log the [`trade_log::TradeLogBackend`] half;
/// content packs the
/// [`packs::PacksBackend`] half;
/// the cockpit layouts file the [`cockpit::CockpitBackend`] half; an assistant's drafts the
/// [`design_drafts::DesignDraftsBackend`] half; the refinery orders file the
/// [`refinery::RefineryBackend`] half; the hangar and zone timers the [`timers::TimersBackend`] half.
pub trait Backend:
    dev::DevBackend
    + assets::AssetBackend
    + telemetry::TelemetryBackend
    + relay::RelayBackend
    + lan::LanBackend
    + overlay::OverlayBackend
    + game_overlay::GameOverlayBackend
    + hotkeys::HotkeyBackend
    + plugins::PluginBackend
    + devices::DeviceBackend
    + joysticks::JoystickBackend
    + nav::NavBackend
    + settings_backup::SettingsBackupBackend
    + trade_log::TradeLogBackend
    + packs::PacksBackend
    + cockpit::CockpitBackend
    + design_drafts::DesignDraftsBackend
    + refinery::RefineryBackend
    + timers::TimersBackend
    + Send
    + Sync
    + 'static
{
    fn overview(&self) -> CmdResult<Overview>;
    fn discover_installs(&self, deep: bool) -> CmdResult<Vec<InstallSummary>>;
    /// Opens the native folder picker in the real backend; the webview never sends a path.
    fn pick_install_folder(&self) -> CmdResult<Option<InstallSummary>>;
    /// The review step: what `setup` + apply would write, without writing game files (the
    /// real backend registers the install and fills its cache in the app folders). Real backend:
    /// `counts` come from an M1 dry-run apply per channel with the chosen preset (a channel
    /// already set up: with its own profile).
    fn plan_setup(&self, req: SetupRequest) -> CmdResult<SetupPlan>;
    /// Consent per channel. A channel already set up keeps its profile and setup time; only
    /// new channels get the chosen preset.
    fn setup(&self, req: SetupRequest) -> CmdResult<SetupResult>;
    fn channel_status(&self, req: ChannelRef) -> CmdResult<ChannelSummary>;

    /// Guards (game running, lock, Data.p4k busy) come back as `result: skipped`, not `Err`.
    fn apply(&self, req: ApplyRequest, progress: Progress<'_>) -> CmdResult<ApplyReport>;
    /// `needs-decision` while another tool's file is in place and `allow_foreign` is false.
    fn remove_changes(&self, req: RemoveRequest) -> CmdResult<ApplyReport>;
    fn undo_last_apply(&self, req: ChannelRef) -> CmdResult<ApplyReport>;
    fn restore_backup(&self, req: RestoreRequest) -> CmdResult<ApplyReport>;
    fn list_backups(&self, req: ChannelRef) -> CmdResult<BackupList>;
    fn backup_now(&self, req: ChannelRef) -> CmdResult<BackupView>;
    fn delete_backup(&self, req: BackupRef) -> CmdResult<BackupList>;
    /// Stops a running job at its next step; the job's call then fails with `cancelled`.
    fn cancel_job(&self, job: String) -> CmdResult<()>;
    /// One Activity line for an automatic apply that did not run (spec apply-on-game-close):
    /// nothing to apply, or another tool's file in place. Writes nothing to the game folder.
    fn note_auto_apply(&self, req: AutoApplyNote) -> CmdResult<()>;

    fn build_preview(&self, req: PreviewRequest) -> CmdResult<Vec<PreviewItem>>;
    /// Extract the channel's game data (and the Where to get datasets) into the cache, as
    /// apply would, without writing to the game folder. A job (`extract`); `needs-decision`
    /// for a channel that is not set up. Returns the channel's summary (cache `fresh`).
    fn read_game_data(&self, req: ReadGameDataRequest) -> CmdResult<ChannelSummary>;
    /// Labels for the core's stat line and tag element ids.
    fn profile_schema(&self) -> CmdResult<ProfileSchema>;
    /// The UEX folder and files the WHERE TO GET shop line reads (spec obtain-hints). Reads
    /// only file metadata; nothing is downloaded (that is `fetch_uex`).
    fn obtain_status(&self) -> CmdResult<ObtainStatus>;
    /// Whether a UEX API token is saved (keyring or file); never the token.
    fn uex_token_status(&self) -> CmdResult<UexTokenStatus>;
    /// Save the UEX token; `null` or empty removes it.
    fn set_uex_token(&self, req: UexTokenRequest) -> CmdResult<UexTokenStatus>;
    /// "Fetch now": download both UEX files into the UEX folder (`network-off` while
    /// "Download UEX market prices" is off).
    fn fetch_uex(&self) -> CmdResult<ObtainStatus>;
    /// Whether a Dumper's Repo sync key is saved, and the last upload run; never the key.
    fn dumpers_status(&self) -> CmdResult<DumpersStatus>;
    /// Save the sync key; `null` or empty removes it.
    fn set_dumpers_key(&self, req: DumpersKeyRequest) -> CmdResult<DumpersStatus>;
    /// "Sync now": upload the owned LIVE blueprints the account is missing (`network-off`
    /// while "Upload blueprints to Dumper's Repo" is off).
    fn dumpers_sync(&self) -> CmdResult<DumpersSyncReport>;
    /// The Loot screen's list: every loot area or every item that drops in one, summaries
    /// only (`state: missing` while the channel's loot data is not cached). Built once per
    /// build from the cached datasets; nothing is extracted.
    fn loot_list(&self, req: LootListRequest) -> CmdResult<LootList>;
    /// One area's items or one item's areas, likeliest first (rough odds per spawned box).
    fn loot_detail(&self, req: LootDetailRequest) -> CmdResult<LootDetail>;
    /// Every Wikelo trade of the channel's cached data (`missing` until "Read game data").
    fn wikelo_list(&self, req: WikeloListRequest) -> CmdResult<WikeloList>;
    /// One Wikelo trade: rewards, hand-ins expanded through their blueprints, raw totals.
    fn wikelo_detail(&self, req: WikeloDetailRequest) -> CmdResult<WikeloDetail>;
    /// The Blueprints page's Plan materials: one craft of each listed blueprint, expanded
    /// down to raw materials (`missing` until "Read game data").
    fn blueprint_materials(&self, req: BlueprintMaterialsRequest) -> CmdResult<BlueprintMaterials>;
    /// The Shops screen: every UEX item terminal by system and place, with what it sells
    /// (`state: missing` while the UEX files are not there). Reads the UEX files and the
    /// channel's cached item data; nothing is downloaded or extracted.
    fn shop_inventory(&self, req: ShopInventoryRequest) -> CmdResult<ShopDirectory>;
    /// One shop's items by category, with prices and the game record when linked.
    fn shop_items(&self, req: ShopItemsRequest) -> CmdResult<ShopItems>;
    /// Every shop that sells (or buys) an item: the items a name matches, and one item's
    /// shops cheapest first. Same data and rules as `shop_inventory`.
    fn shop_item_search(&self, req: ShopItemSearchRequest) -> CmdResult<ShopItemSearch>;
    /// The Commodities screen: every tradable resource of the channel's build as list rows
    /// (summaries only), from its cached game data; nothing is extracted or downloaded.
    fn commodity_list(&self, req: CommodityListRequest) -> CmdResult<CommodityDirectory>;
    /// One resource in full: forms, quality, volatility, cargo, where it is mined and the
    /// UEX kiosk prices when the UEX files are there.
    fn commodity_detail(&self, req: CommodityDetailRequest) -> CmdResult<CommodityInfo>;
    /// The Commodities screen's Mining tab: every mineable resource of the channel's build
    /// as list rows, from its cached game data; nothing is extracted or downloaded.
    fn mining_list(&self, req: MiningListRequest) -> CmdResult<MiningDirectory>;
    /// One mineral in full: places with their quality, rock profile, difficulty and the
    /// laser estimate.
    fn mining_detail(&self, req: MiningDetailRequest) -> CmdResult<MiningInfo>;
    /// What a scanned RS signature can be: the rocks and how many of them, with the ores they
    /// can hold; the closest when nothing adds up. The MCP tool `scan_signature` answers the same.
    fn mining_scan(&self, req: MiningScanRequest) -> CmdResult<MiningScan>;
    fn get_profile(&self, req: ChannelRef) -> CmdResult<Profile>;
    fn preset_profile(&self, preset: Preset) -> CmdResult<Profile>;
    fn save_profile(&self, req: SaveProfileRequest) -> CmdResult<Profile>;
    fn copy_profile(&self, req: CopyProfileRequest) -> CmdResult<Profile>;

    fn query_strings(&self, req: StringsQuery) -> CmdResult<StringsPage>;
    /// Run the loc-reference pass for the channel's build (an extraction, about 1-3 s plus
    /// reading Data.p4k) when its groups are approximate; returns the new state. `busy` while
    /// another extraction runs.
    fn read_string_groups(&self, req: ChannelRef) -> CmdResult<GroupState>;
    fn string_detail(&self, req: KeyRequest) -> CmdResult<StringDetail>;
    fn set_override(&self, req: OverrideRequest) -> CmdResult<OverrideResult>;
    fn reset_override(&self, req: KeyRequest) -> CmdResult<StringDetail>;
    fn list_overrides(&self, req: ChannelRef) -> CmdResult<Vec<OverrideEntry>>;

    /// Answers at once: an enabled patch reads `checking` unless the channel's table is
    /// already built; [`Backend::patch_states`] gives the states.
    fn list_patches(&self, req: ChannelRef) -> CmdResult<Vec<PatchView>>;
    /// [`Backend::list_patches`] with every state worked out (builds the table if needed).
    fn patch_states(&self, req: ChannelRef) -> CmdResult<Vec<PatchView>>;
    fn set_patch_enabled(&self, req: PatchToggle) -> CmdResult<PatchView>;
    fn patch_detail(&self, req: PatchRef) -> CmdResult<PatchDetail>;
    fn add_user_patch(&self, req: NewPatch) -> CmdResult<PatchView>;
    /// Real backend: file picker for a `.patch.toml`; the webview never sends a path.
    fn import_user_patch(&self, req: ChannelRef) -> CmdResult<PatchView>;
    /// Real backend: also a save dialog.
    fn export_user_patch(&self, req: PatchRef) -> CmdResult<PatchExport>;
    /// User patches only; built-in ones can be switched off, not deleted.
    fn delete_user_patch(&self, req: PatchRef) -> CmdResult<Vec<PatchView>>;

    // Patch repos (spec patch-repos). Nothing is requested while the master switch is off,
    // and nothing for the official repo while the app has no id for it.
    /// The official repo, the added ones in list order, and ignored config entries.
    fn list_patch_repos(&self) -> CmdResult<PatchReposView>;
    /// A repo's switch. An added repo with no pin is refused (it needs a review first);
    /// switching one on checks it when the master switch is on.
    fn set_patch_repo_enabled(&self, req: RepoEnableRequest) -> CmdResult<PatchReposView>;
    /// `start` and `screen`: the repos that are due (6 hours, 30 minutes after a failure; the
    /// official one and at most 5 added ones). `manual`: that repo or every one that is on,
    /// now. Never while GitHub's request limit is used up.
    fn check_patch_repos(&self, req: RepoCheckRequest) -> CmdResult<PatchReposView>;
    /// The Add dialog's Fetch: download the repo at the address into a candidate, with no
    /// config entry yet, and show it as a first review.
    fn preview_patch_repo(&self, req: RepoUrlRequest) -> CmdResult<RepoReview>;
    /// Cancel in a review: the candidate is deleted (a first add: its record too).
    fn cancel_patch_repo_preview(&self, req: RepoKeyRequest) -> CmdResult<()>;
    /// Add: the previewed `commit` becomes the first pin; the entry is written switched off.
    fn add_patch_repo(&self, req: RepoCommitRequest) -> CmdResult<PatchReposView>;
    /// Review update: the waiting candidate against the pin. A repo the command-line tool
    /// added has neither: it is fetched first, as the Add dialog does.
    fn review_patch_repo(&self, req: RepoKeyRequest) -> CmdResult<RepoReview>;
    /// Accept update: refused when the candidate is no longer `commit`.
    fn accept_patch_repo(&self, req: RepoCommitRequest) -> CmdResult<PatchReposView>;
    /// An added repo's entry, record, store folder and patch switches in every channel.
    fn remove_patch_repo(&self, req: RepoKeyRequest) -> CmdResult<PatchReposView>;
    /// A listed repo's access token: saved in the keyring (the repo is then read as private),
    /// or deleted. No request.
    fn set_patch_repo_token(&self, req: RepoTokenRequest) -> CmdResult<PatchReposView>;
    /// Ask GitHub for a listed repo and its newest commit with the token given (or the saved
    /// one when none is given): a plain sentence on success. Saves nothing.
    fn test_patch_repo_token(&self, req: RepoTokenRequest) -> CmdResult<String>;
    /// Copy to own patches: a repo patch written as an own patch (`user-<id>`, made unique),
    /// then the repo patch switched off in this channel only.
    fn copy_patch_to_own(&self, req: PatchRef) -> CmdResult<PatchView>;

    fn activity(&self, limit: u32) -> CmdResult<Vec<LogEntry>>;

    fn get_settings(&self) -> CmdResult<Settings>;
    fn save_settings(&self, req: Settings) -> CmdResult<Settings>;

    /// Developer mode, the Developer tools plugin's switch (`settings.advanced.developer_mode`).
    fn developer_mode(&self) -> bool {
        self.get_settings().is_ok_and(|s| s.advanced.developer_mode)
    }

    /// Switch Developer mode through `save_settings`, as Settings did in 1.x (off stops the
    /// explorer and asset workers).
    fn set_developer_mode(&self, on: bool) -> CmdResult<()> {
        let mut s = self.get_settings()?;
        if s.advanced.developer_mode != on {
            s.advanced.developer_mode = on;
            self.save_settings(s)?;
        }
        Ok(())
    }

    /// The Dumper's Repo plugin's switch: `settings.network.dumpers`, the 2.1 Settings switch
    /// "Upload blueprints to Dumper's Repo" (one value, so an update keeps it as it was).
    fn dumpers_switch(&self) -> bool {
        self.get_settings().is_ok_and(|s| s.network.dumpers)
    }

    /// Switch Dumper's Repo through `save_settings`. Off: `dumpers_sync` and the automatic run
    /// refuse, so nothing more is sent; the saved key stays.
    fn set_dumpers_switch(&self, on: bool) -> CmdResult<()> {
        let mut s = self.get_settings()?;
        if s.network.dumpers != on {
            s.network.dumpers = on;
            self.save_settings(s)?;
        }
        Ok(())
    }

    fn list_characters(&self, req: ChannelRef) -> CmdResult<CharactersView>;
    fn set_active_character(&self, req: SetActiveCharacter) -> CmdResult<CharactersView>;
    fn owned_blueprints(&self, req: CharacterRequest) -> CmdResult<Vec<OwnedBlueprint>>;
    /// Every blueprint of the channels' builds with each channel's owners (addendum §7.19).
    /// Reads cached game data only; a channel whose build was not read has no catalogue.
    fn blueprint_finder(&self, req: BlueprintFinderRequest) -> CmdResult<BlueprintFinder>;
    /// Real backend: file picker for Smart Citizen's `owned-blueprints.json`, then import.
    fn import_smart_citizen(&self, req: ImportRequest) -> CmdResult<ImportReport>;
    /// Re-read every log of the channel from the start; dry run first, then confirm.
    fn rescan_logs(&self, req: RescanRequest) -> CmdResult<RescanReport>;
    /// Deletes one character's owned set (`<geid>.json`) and its entry in the character list.
    fn forget_character(&self, req: CharacterRequest) -> CmdResult<CharactersView>;
    /// Reset one character's owned blueprints: what was received up to the reset time goes
    /// and stays gone on a re-scan; dry run first, then confirm.
    fn reset_character(&self, req: ResetCharacterRequest) -> CmdResult<ResetReport>;
    /// Mark one blueprint of the build as owned by a known character, or take the mark back.
    fn set_blueprint_owned(
        &self,
        req: SetBlueprintOwnedRequest,
    ) -> CmdResult<SetBlueprintOwnedResult>;

    /// Catalogue, fleet and ship-name settings of one channel (addendum §6).
    fn fleet_view(&self, req: FleetViewRequest) -> CmdResult<FleetView>;
    /// Dry run first; a real import replaces the fleet (or merges) and appends new hulls to
    /// the shared order list.
    fn fleet_import(&self, req: FleetImportRequest) -> CmdResult<FleetImportReport>;
    fn fleet_match(&self, req: FleetMatchRequest) -> CmdResult<FleetView>;
    fn save_ship_names(&self, req: SaveShipNamesRequest) -> CmdResult<FleetView>;
    /// Forget the imported fleet; hand matches and the order list stay.
    fn fleet_clear(&self, req: ChannelRef) -> CmdResult<FleetView>;

    fn starorg_status(&self, channel: String) -> CmdResult<StarOrgStatus>;
    /// Loopback PKCE sign-in in the system browser; waits for the browser (or
    /// `starorg_cancel_login`).
    fn starorg_login(&self, channel: String) -> CmdResult<StarOrgStatus>;
    /// Stops a waiting sign-in; it then fails with `cancelled`.
    fn starorg_cancel_login(&self) -> CmdResult<()>;
    /// Revokes the token on the server when the network switch is on, and forgets it here.
    fn starorg_logout(&self, channel: String) -> CmdResult<StarOrgStatus>;
    /// The org the blueprint routes go through.
    fn set_starorg_guild(&self, req: StarOrgGuildRequest) -> CmdResult<StarOrgStatus>;
    fn set_sync_characters(&self, req: SyncCharactersRequest) -> CmdResult<StarOrgStatus>;
    /// StarOrg owned set -> one character's set (union). Refused while not connected.
    fn starorg_pull(&self, req: StarOrgPullRequest) -> CmdResult<SyncReport>;
    /// Union of the ticked characters' sets -> StarOrg. Never pushes removals.
    fn starorg_push(&self, channel: String) -> CmdResult<SyncReport>;
    /// "Sync now": pull, push and fleet, as far as the "What to sync" switches allow.
    fn starorg_sync(&self, channel: String) -> CmdResult<SyncRun>;

    fn hooks_status(&self) -> CmdResult<HooksStatus>;
    fn hooks_install(&self) -> CmdResult<HooksStatus>;
    fn hooks_uninstall(&self) -> CmdResult<HooksStatus>;

    fn doctor(&self) -> CmdResult<DoctorReport>;
    /// Redacted doctor + recent log, shown in full before it is copied or saved.
    fn export_diagnostics(&self) -> CmdResult<Diagnostics>;
    /// Save the same text through a native save dialog. The path shown back is for display;
    /// `None` = cancelled (or no dialog, as in the browser mock).
    fn save_diagnostics(&self) -> CmdResult<Option<String>>;

    // Updates (docs/updates.md): both backends delegate to a `crate::update::Updater`.
    fn update_status(&self) -> CmdResult<UpdateStatus>;
    /// `force: false` = the start-up check (switch on and 24 h since the last one), `true` =
    /// "Check now" (`network-off` while the switch is off).
    fn check_for_updates(&self, req: UpdateCheckRequest) -> CmdResult<UpdateStatus>;
    fn set_update_prefs(&self, req: UpdatePrefs) -> CmdResult<UpdateStatus>;
    /// "Skip this version"; an empty string clears it.
    fn skip_update(&self, version: String) -> CmdResult<UpdateStatus>;
    /// The available release's page in the system browser (https://github.com only).
    fn open_release_page(&self) -> CmdResult<()>;
    /// AppImage / NSIS / MSI with a real key: download, verify, install, restart.
    fn install_update(&self) -> CmdResult<UpdateStatus>;

    /// Footer / About links (Support, Buy me a coffee) in the system browser. The webview
    /// names an allowlisted link; the URL lives in Rust ([`ExternalLink::url`]).
    fn open_link(&self, link: ExternalLink) -> CmdResult<()>;
    /// "Open in Lab": a StarOrg Lab page in the system browser ([`LabRequest::url`]).
    fn open_lab(&self, req: LabRequest) -> CmdResult<()>;
    /// Ctrl+K: ships, missions, blueprints and items by name, from cached data only.
    fn palette_search(&self, req: PaletteSearchRequest) -> CmdResult<PaletteSearch>;
    /// Home's "What changed this patch": the player's ships and blueprints in the channel's
    /// current build against the one read before it. Cached data only; nothing is sent.
    fn patch_news(&self, req: ChannelRef) -> CmdResult<PatchNews>;
    /// The Lab page of an item or of what a blueprint makes; `None` when it has none, or while
    /// the build's game data was not read. Cached data only.
    fn lab_item(&self, req: LabItemRequest) -> CmdResult<Option<LabTarget>>;

    // Experimental local MCP server (docs/mcp.md): off at every start, loopback only.
    fn mcp_status(&self) -> CmdResult<McpStatus>;
    /// Start (`enabled: true`) or stop the server; returns its state.
    fn set_mcp_enabled(&self, req: McpToggle) -> CmdResult<McpStatus>;
    /// Let an assistant connected over MCP (this server or the CLI's) read the cockpit designs
    /// and hand in drafts. Saved; the servers read it at every request.
    fn set_mcp_design_drafts(&self, req: McpToggle) -> CmdResult<McpStatus>;
    /// The server's memory-only switch and its start attempts (the Plugins list's row).
    fn mcp_switch(&self) -> crate::mcp::McpSwitch;

    // Memory limit of the Developer mode and MCP workers (addendum 7.18).
    fn memory_status(&self) -> CmdResult<MemoryStatus>;
    /// Save the limit (`config.toml` `[dev] memory_limit_gb`); `gb: None` resets it.
    fn set_memory_limit(&self, req: MemoryLimitRequest) -> CmdResult<MemoryStatus>;

    // Storage (Settings > Storage and help; docs/user-guide.md#storage).
    /// Sizes per area and the cache folder's cap. Walks the folders (read only); the real
    /// backend keeps the sizes until something may have changed them (or 5 minutes).
    fn storage_status(&self) -> CmdResult<StorageStatus>;
    /// "Measure again": `storage_status`, walking the folders now.
    fn storage_measure(&self) -> CmdResult<StorageStatus>;
    /// "Clear asset cache": `busy` while an asset export or preview is running.
    fn storage_clear_assets(&self) -> CmdResult<StorageStatus>;
    /// "Clean up old game data caches", before it runs: the dataset cache folders it would
    /// remove (older builds, stale copies, channels no longer installed) with their sizes.
    fn storage_old_caches(&self) -> CmdResult<OldCaches>;
    /// "Clean up old game data caches": remove the folders the user confirmed that are still
    /// old (a folder being read stays; nothing not confirmed goes), say so in Activity,
    /// measure again.
    fn storage_clean_old_caches(&self, req: CleanOldCachesRequest) -> CmdResult<OldCachesCleaned>;

    // Settings > Look and window: tray switches (`config.toml` `[window]`; crate::tray).
    fn window_settings(&self) -> CmdResult<WindowSettings>;
    /// Save the switches; the tray icon is added or removed at once.
    fn set_window_settings(&self, req: WindowSettingsRequest) -> CmdResult<WindowSettings>;
    /// "Start StarOrg Codex when the PC starts", as the system has it now (crate::autostart).
    fn autostart_status(&self) -> CmdResult<AutostartStatus>;
    /// Write this copy's entry, or take the app's own entry out.
    fn set_autostart(&self, req: AutostartRequest) -> CmdResult<AutostartStatus>;
}

/// Managed state: the selected backend.
#[derive(Clone)]
pub struct BackendState(pub Arc<dyn Backend>);

impl BackendState {
    pub fn new(b: impl Backend) -> Self {
        Self(Arc::new(b))
    }
}

/// Run a backend call on the blocking pool (real implementations read and hash files).
pub(crate) async fn run<T: Send + 'static>(
    state: &BackendState,
    f: impl FnOnce(&dyn Backend) -> CmdResult<T> + Send + 'static,
) -> CmdResult<T> {
    let b = state.0.clone();
    tauri::async_runtime::spawn_blocking(move || f(b.as_ref()))
        .await
        .map_err(|e| AppError::new(ErrorCode::Internal, format!("backend task failed: {e}")))?
}

/// One `#[tauri::command]` per backend method that takes no progress callback.
macro_rules! commands {
    ($( $name:ident ( $($arg:ident : $ty:ty),* ) -> $ret:ty ;)*) => {
        $(
            #[tauri::command(rename_all = "snake_case")]
            pub async fn $name(
                state: tauri::State<'_, BackendState>,
                $($arg: $ty),*
            ) -> CmdResult<$ret> {
                run(&state, move |b| b.$name($($arg),*)).await
            }
        )*
    };
}

commands! {
    overview() -> Overview;
    discover_installs(deep: bool) -> Vec<InstallSummary>;
    pick_install_folder() -> Option<InstallSummary>;
    plan_setup(req: SetupRequest) -> SetupPlan;
    setup(req: SetupRequest) -> SetupResult;
    channel_status(req: ChannelRef) -> ChannelSummary;
    remove_changes(req: RemoveRequest) -> ApplyReport;
    undo_last_apply(req: ChannelRef) -> ApplyReport;
    restore_backup(req: RestoreRequest) -> ApplyReport;
    list_backups(req: ChannelRef) -> BackupList;
    backup_now(req: ChannelRef) -> BackupView;
    delete_backup(req: BackupRef) -> BackupList;
    cancel_job(job: String) -> ();
    note_auto_apply(req: AutoApplyNote) -> ();
    build_preview(req: PreviewRequest) -> Vec<PreviewItem>;
    read_game_data(req: ReadGameDataRequest) -> ChannelSummary;
    profile_schema() -> ProfileSchema;
    obtain_status() -> ObtainStatus;
    uex_token_status() -> UexTokenStatus;
    set_uex_token(req: UexTokenRequest) -> UexTokenStatus;
    fetch_uex() -> ObtainStatus;
    dumpers_status() -> DumpersStatus;
    set_dumpers_key(req: DumpersKeyRequest) -> DumpersStatus;
    dumpers_sync() -> DumpersSyncReport;
    loot_list(req: LootListRequest) -> LootList;
    loot_detail(req: LootDetailRequest) -> LootDetail;
    wikelo_list(req: WikeloListRequest) -> WikeloList;
    wikelo_detail(req: WikeloDetailRequest) -> WikeloDetail;
    blueprint_materials(req: BlueprintMaterialsRequest) -> BlueprintMaterials;
    shop_inventory(req: ShopInventoryRequest) -> ShopDirectory;
    shop_items(req: ShopItemsRequest) -> ShopItems;
    shop_item_search(req: ShopItemSearchRequest) -> ShopItemSearch;
    commodity_list(req: CommodityListRequest) -> CommodityDirectory;
    commodity_detail(req: CommodityDetailRequest) -> CommodityInfo;
    mining_list(req: MiningListRequest) -> MiningDirectory;
    mining_detail(req: MiningDetailRequest) -> MiningInfo;
    mining_scan(req: MiningScanRequest) -> MiningScan;
    get_profile(req: ChannelRef) -> Profile;
    preset_profile(preset: Preset) -> Profile;
    save_profile(req: SaveProfileRequest) -> Profile;
    copy_profile(req: CopyProfileRequest) -> Profile;
    query_strings(req: StringsQuery) -> StringsPage;
    read_string_groups(req: ChannelRef) -> GroupState;
    string_detail(req: KeyRequest) -> StringDetail;
    set_override(req: OverrideRequest) -> OverrideResult;
    reset_override(req: KeyRequest) -> StringDetail;
    list_overrides(req: ChannelRef) -> Vec<OverrideEntry>;
    list_patches(req: ChannelRef) -> Vec<PatchView>;
    patch_states(req: ChannelRef) -> Vec<PatchView>;
    set_patch_enabled(req: PatchToggle) -> PatchView;
    patch_detail(req: PatchRef) -> PatchDetail;
    add_user_patch(req: NewPatch) -> PatchView;
    import_user_patch(req: ChannelRef) -> PatchView;
    export_user_patch(req: PatchRef) -> PatchExport;
    delete_user_patch(req: PatchRef) -> Vec<PatchView>;
    list_patch_repos() -> PatchReposView;
    set_patch_repo_enabled(req: RepoEnableRequest) -> PatchReposView;
    check_patch_repos(req: RepoCheckRequest) -> PatchReposView;
    preview_patch_repo(req: RepoUrlRequest) -> RepoReview;
    cancel_patch_repo_preview(req: RepoKeyRequest) -> ();
    add_patch_repo(req: RepoCommitRequest) -> PatchReposView;
    review_patch_repo(req: RepoKeyRequest) -> RepoReview;
    accept_patch_repo(req: RepoCommitRequest) -> PatchReposView;
    remove_patch_repo(req: RepoKeyRequest) -> PatchReposView;
    set_patch_repo_token(req: RepoTokenRequest) -> PatchReposView;
    test_patch_repo_token(req: RepoTokenRequest) -> String;
    copy_patch_to_own(req: PatchRef) -> PatchView;
    activity(limit: u32) -> Vec<LogEntry>;
    get_settings() -> Settings;
    list_characters(req: ChannelRef) -> CharactersView;
    set_active_character(req: SetActiveCharacter) -> CharactersView;
    owned_blueprints(req: CharacterRequest) -> Vec<OwnedBlueprint>;
    blueprint_finder(req: BlueprintFinderRequest) -> BlueprintFinder;
    import_smart_citizen(req: ImportRequest) -> ImportReport;
    rescan_logs(req: RescanRequest) -> RescanReport;
    forget_character(req: CharacterRequest) -> CharactersView;
    reset_character(req: ResetCharacterRequest) -> ResetReport;
    set_blueprint_owned(req: SetBlueprintOwnedRequest) -> SetBlueprintOwnedResult;
    fleet_view(req: FleetViewRequest) -> FleetView;
    fleet_import(req: FleetImportRequest) -> FleetImportReport;
    fleet_match(req: FleetMatchRequest) -> FleetView;
    save_ship_names(req: SaveShipNamesRequest) -> FleetView;
    fleet_clear(req: ChannelRef) -> FleetView;
    starorg_status(channel: String) -> StarOrgStatus;
    starorg_login(channel: String) -> StarOrgStatus;
    starorg_cancel_login() -> ();
    starorg_logout(channel: String) -> StarOrgStatus;
    set_starorg_guild(req: StarOrgGuildRequest) -> StarOrgStatus;
    set_sync_characters(req: SyncCharactersRequest) -> StarOrgStatus;
    starorg_pull(req: StarOrgPullRequest) -> SyncReport;
    starorg_push(channel: String) -> SyncReport;
    starorg_sync(channel: String) -> SyncRun;
    hooks_status() -> HooksStatus;
    hooks_install() -> HooksStatus;
    hooks_uninstall() -> HooksStatus;
    doctor() -> DoctorReport;
    export_diagnostics() -> Diagnostics;
    save_diagnostics() -> Option<String>;
    update_status() -> UpdateStatus;
    check_for_updates(req: UpdateCheckRequest) -> UpdateStatus;
    set_update_prefs(req: UpdatePrefs) -> UpdateStatus;
    skip_update(version: String) -> UpdateStatus;
    open_release_page() -> ();
    install_update() -> UpdateStatus;
    open_link(link: ExternalLink) -> ();
    open_lab(req: LabRequest) -> ();
    lab_item(req: LabItemRequest) -> Option<LabTarget>;
    palette_search(req: PaletteSearchRequest) -> PaletteSearch;
    patch_news(req: ChannelRef) -> PatchNews;
    mcp_status() -> McpStatus;
    set_mcp_enabled(req: McpToggle) -> McpStatus;
    set_mcp_design_drafts(req: McpToggle) -> McpStatus;
    memory_status() -> MemoryStatus;
    set_memory_limit(req: MemoryLimitRequest) -> MemoryStatus;
    storage_status() -> StorageStatus;
    storage_measure() -> StorageStatus;
    storage_clear_assets() -> StorageStatus;
    storage_old_caches() -> OldCaches;
    storage_clean_old_caches(req: CleanOldCachesRequest) -> OldCachesCleaned;
    window_settings() -> WindowSettings;
    set_window_settings(req: WindowSettingsRequest) -> WindowSettings;
    autostart_status() -> AutostartStatus;
    set_autostart(req: AutostartRequest) -> AutostartStatus;
}

/// Saves the settings, then zooms the window's webview to the saved interface size
/// (Settings -> Appearance; [`crate::uiscale`]). Not in `commands!`: it needs the app handle.
#[tauri::command(rename_all = "snake_case")]
pub async fn save_settings<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    state: tauri::State<'_, BackendState>,
    req: Settings,
) -> CmdResult<Settings> {
    let saved = run(&state, move |b| b.save_settings(req)).await?;
    crate::uiscale::apply(&app, saved.appearance.ui_scale);
    Ok(saved)
}

/// Apply streams [`JOB_EVENT`] events while it runs.
#[tauri::command(rename_all = "snake_case")]
pub async fn apply<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    state: tauri::State<'_, BackendState>,
    req: ApplyRequest,
) -> CmdResult<ApplyReport> {
    run(&state, move |b| {
        let emit = move |p: JobProgress| {
            let _ = app.emit(JOB_EVENT, p);
        };
        b.apply(req, &emit)
    })
    .await
}

/// Every contract command, for `tauri::generate_handler!` (see `crate::builder`).
#[macro_export]
macro_rules! contract_handler {
    ($($extra:path),* $(,)?) => {
        tauri::generate_handler![
            $($extra,)*
            $crate::contract::overview,
            $crate::contract::discover_installs,
            $crate::contract::pick_install_folder,
            $crate::contract::plan_setup,
            $crate::contract::setup,
            $crate::contract::channel_status,
            $crate::contract::apply,
            $crate::contract::remove_changes,
            $crate::contract::undo_last_apply,
            $crate::contract::restore_backup,
            $crate::contract::list_backups,
            $crate::contract::backup_now,
            $crate::contract::delete_backup,
            $crate::contract::cancel_job,
            $crate::contract::note_auto_apply,
            $crate::contract::build_preview,
            $crate::contract::read_game_data,
            $crate::contract::profile_schema,
            $crate::contract::obtain_status,
            $crate::contract::uex_token_status,
            $crate::contract::set_uex_token,
            $crate::contract::fetch_uex,
            $crate::contract::dumpers_status,
            $crate::contract::set_dumpers_key,
            $crate::contract::dumpers_sync,
            $crate::contract::loot_list,
            $crate::contract::loot_detail,
            $crate::contract::wikelo_list,
            $crate::contract::wikelo_detail,
            $crate::contract::blueprint_materials,
            $crate::contract::shop_inventory,
            $crate::contract::shop_items,
            $crate::contract::shop_item_search,
            $crate::contract::commodity_list,
            $crate::contract::commodity_detail,
            $crate::contract::mining_list,
            $crate::contract::mining_detail,
            $crate::contract::mining_scan,
            $crate::contract::get_profile,
            $crate::contract::preset_profile,
            $crate::contract::save_profile,
            $crate::contract::copy_profile,
            $crate::contract::query_strings,
            $crate::contract::read_string_groups,
            $crate::contract::string_detail,
            $crate::contract::set_override,
            $crate::contract::reset_override,
            $crate::contract::list_overrides,
            $crate::contract::list_patches,
            $crate::contract::patch_states,
            $crate::contract::set_patch_enabled,
            $crate::contract::patch_detail,
            $crate::contract::add_user_patch,
            $crate::contract::import_user_patch,
            $crate::contract::export_user_patch,
            $crate::contract::delete_user_patch,
            $crate::contract::list_patch_repos,
            $crate::contract::set_patch_repo_enabled,
            $crate::contract::check_patch_repos,
            $crate::contract::preview_patch_repo,
            $crate::contract::cancel_patch_repo_preview,
            $crate::contract::add_patch_repo,
            $crate::contract::review_patch_repo,
            $crate::contract::accept_patch_repo,
            $crate::contract::remove_patch_repo,
            $crate::contract::set_patch_repo_token,
            $crate::contract::test_patch_repo_token,
            $crate::contract::copy_patch_to_own,
            $crate::contract::activity,
            $crate::contract::get_settings,
            $crate::contract::save_settings,
            $crate::contract::list_characters,
            $crate::contract::set_active_character,
            $crate::contract::owned_blueprints,
            $crate::contract::blueprint_finder,
            $crate::contract::import_smart_citizen,
            $crate::contract::rescan_logs,
            $crate::contract::forget_character,
            $crate::contract::reset_character,
            $crate::contract::set_blueprint_owned,
            $crate::contract::fleet_view,
            $crate::contract::fleet_import,
            $crate::contract::fleet_match,
            $crate::contract::save_ship_names,
            $crate::contract::fleet_clear,
            $crate::contract::starorg_status,
            $crate::contract::starorg_login,
            $crate::contract::starorg_cancel_login,
            $crate::contract::starorg_logout,
            $crate::contract::set_starorg_guild,
            $crate::contract::set_sync_characters,
            $crate::contract::starorg_pull,
            $crate::contract::starorg_push,
            $crate::contract::starorg_sync,
            $crate::contract::hooks_status,
            $crate::contract::hooks_install,
            $crate::contract::hooks_uninstall,
            $crate::contract::doctor,
            $crate::contract::export_diagnostics,
            $crate::contract::save_diagnostics,
            $crate::contract::update_status,
            $crate::contract::check_for_updates,
            $crate::contract::set_update_prefs,
            $crate::contract::skip_update,
            $crate::contract::open_release_page,
            $crate::contract::install_update,
            $crate::contract::open_link,
            $crate::contract::open_lab,
            $crate::contract::lab_item,
            $crate::contract::palette_search,
            $crate::contract::patch_news,
            $crate::contract::dev::dev_status,
            $crate::contract::dev::dev_open,
            $crate::contract::dev::dev_close,
            $crate::contract::dev::dev_types,
            $crate::contract::dev::dev_tree,
            $crate::contract::dev::dev_list,
            $crate::contract::dev::dev_owner,
            $crate::contract::dev::dev_referenced_by,
            $crate::contract::dev::dev_compare,
            $crate::contract::dev::dev_search,
            $crate::contract::dev::dev_record,
            $crate::contract::dev::dev_record_combat,
            $crate::contract::dev::dev_record_sources,
            $crate::contract::dev::dev_export_record,
            $crate::contract::dev::dev_export_type,
            $crate::contract::dev::dev_sources,
            $crate::contract::dev::dev_add_source,
            $crate::contract::dev::dev_remove_source,
            $crate::contract::dev::dev_dump_releases,
            $crate::contract::dev::dev_refresh_dump_releases,
            $crate::contract::dev::dev_download_dump,
            $crate::contract::dev::dev_dataset,
            $crate::contract::dev::dev_table,
            $crate::contract::dev::dev_rows,
            $crate::contract::dev::dev_row,
            $crate::contract::dev::dev_groups,
            $crate::contract::dev::dev_diff,
            $crate::contract::dev::dev_diff_summary,
            $crate::contract::dev::dev_diff_records,
            $crate::contract::dev::dev_diff_groups,
            $crate::contract::dev::dev_diff_record,
            $crate::contract::dev::dev_diff_search,
            $crate::contract::assets::asset_status,
            $crate::contract::assets::asset_close,
            $crate::contract::assets::asset_list,
            $crate::contract::assets::asset_search,
            $crate::contract::assets::asset_preview,
            $crate::contract::assets::asset_extract,
            $crate::contract::assets::asset_sounds,
            $crate::contract::assets::asset_sound_search,
            $crate::contract::assets::asset_trigger,
            $crate::contract::assets::asset_sound,
            $crate::contract::assets::asset_export_sounds,
            $crate::contract::assets::asset_export_model,
            $crate::contract::assets::asset_model_info,
            $crate::contract::assets::asset_model_paints,
            $crate::contract::assets::asset_model_view,
            $crate::contract::assets::asset_model_chunk,
            $crate::contract::assets::asset_cache_status,
            $crate::contract::assets::asset_cache_pick,
            $crate::contract::assets::asset_cache_reset,
            $crate::contract::assets::asset_cache_clear,
            $crate::contract::assets::asset_cache_move,
            $crate::contract::mcp_status,
            $crate::contract::set_mcp_enabled,
            $crate::contract::set_mcp_design_drafts,
            $crate::contract::memory_status,
            $crate::contract::set_memory_limit,
            $crate::contract::storage_status,
            $crate::contract::storage_measure,
            $crate::contract::storage_clear_assets,
            $crate::contract::storage_old_caches,
            $crate::contract::storage_clean_old_caches,
            $crate::contract::window_settings,
            $crate::contract::set_window_settings,
            $crate::contract::autostart_status,
            $crate::contract::set_autostart,
            $crate::contract::telemetry::telemetry_status,
            $crate::contract::telemetry::telemetry_configure,
            $crate::contract::telemetry::telemetry_start,
            $crate::contract::telemetry::telemetry_stop,
            $crate::contract::telemetry::telemetry_actions,
            $crate::contract::telemetry::telemetry_trigger,
            $crate::contract::telemetry::telemetry_history,
            $crate::contract::telemetry::telemetry_record,
            $crate::contract::telemetry::telemetry_passphrase,
            $crate::contract::telemetry::telemetry_passphrase_remember,
            $crate::contract::telemetry::telemetry_passphrase_forget,
            $crate::contract::telemetry::telemetry_port_choice,
            $crate::contract::telemetry::telemetry_recordings,
            $crate::contract::telemetry::telemetry_recording_delete,
            $crate::contract::telemetry::telemetry_replay_start,
            $crate::contract::telemetry::telemetry_replay_control,
            $crate::contract::telemetry::telemetry_alerts,
            $crate::contract::telemetry::telemetry_alerts_configure,
            $crate::contract::telemetry::telemetry_alerts_mute,
            $crate::contract::telemetry::telemetry_alert_test,
            $crate::contract::telemetry::telemetry_sounds,
            $crate::contract::telemetry::telemetry_sound_import,
            $crate::contract::telemetry::telemetry_sound_rename,
            $crate::contract::telemetry::telemetry_sound_delete,
            $crate::contract::telemetry::telemetry_sound_data,
            $crate::contract::telemetry::telemetry_log_watches,
            $crate::contract::telemetry::telemetry_log_watch_save,
            $crate::contract::telemetry::telemetry_log_watch_remove,
            $crate::contract::telemetry::telemetry_log_watch_test,
            $crate::contract::telemetry::telemetry_gamelog,
            $crate::contract::telemetry::telemetry_people_clear,
            $crate::contract::telemetry::telemetry_sessions,
            $crate::contract::telemetry::telemetry_sessions_clear,
            $crate::contract::telemetry::telemetry_usage,
            $crate::contract::telemetry::telemetry_missions,
            $crate::contract::telemetry::telemetry_mission_history,
            $crate::contract::telemetry::telemetry_mission_history_clear,
            $crate::contract::telemetry::telemetry_mission_cooldowns,
            $crate::contract::telemetry::telemetry_control_states,
            $crate::contract::telemetry::telemetry_signals,
            $crate::contract::telemetry::telemetry_bridge_status,
            $crate::contract::telemetry::telemetry_bridge_configure,
            $crate::contract::telemetry::telemetry_bridge_triggers,
            $crate::contract::telemetry::telemetry_release,
            $crate::contract::telemetry::telemetry_display_open,
            $crate::contract::telemetry::telemetry_display_close,
            $crate::contract::telemetry::telemetry_display_status,
            $crate::contract::telemetry::telemetry_display_windows,
            $crate::contract::telemetry::telemetry_display_mode,
            $crate::contract::telemetry::telemetry_display_monitors,
            $crate::contract::relay::relay_status,
            $crate::contract::relay::set_relay_settings,
            $crate::contract::relay::relay_sign_in,
            $crate::contract::relay::relay_cancel_sign_in,
            $crate::contract::relay::relay_paste_token,
            $crate::contract::relay::relay_sign_out,
            $crate::contract::relay::relay_retry,
            $crate::contract::relay::relay_parse_link,
            $crate::contract::relay::relay_accept_join,
            $crate::contract::relay::relay_pending_link,
            $crate::contract::relay::relay_dismiss_link,
            $crate::contract::relay::relay_team,
            $crate::contract::relay::relay_need_help,
            $crate::contract::relay::relay_answer,
            $crate::contract::relay::relay_slot,
            $crate::contract::relay::relay_slot_answer,
            $crate::contract::relay::relay_forget_saved,
            $crate::contract::relay::relay_check_address,
            $crate::contract::relay::relay_confirm_address,
            $crate::contract::open::open_pending_link,
            $crate::contract::open::open_pending_fleet_link,
            $crate::contract::lan::lan_status,
            $crate::contract::lan::lan_configure,
            $crate::contract::lan::lan_pair_begin,
            $crate::contract::lan::lan_pair_renew,
            $crate::contract::lan::lan_pair_qr,
            $crate::contract::lan::lan_pair_cancel,
            $crate::contract::lan::lan_pair_decide,
            $crate::contract::lan::lan_device_update,
            $crate::contract::lan::lan_device_screen,
            $crate::contract::lan::lan_device_remove,
            $crate::contract::lan::lan_devices_clear,
            $crate::contract::overlay::overlay_status,
            $crate::contract::overlay::overlay_configure,
            $crate::contract::overlay::overlay_views,
            $crate::contract::overlay::overlay_view_update,
            $crate::contract::overlay::overlay_view_duplicate,
            $crate::contract::overlay::overlay_view_reset,
            $crate::contract::overlay::overlay_url,
            $crate::contract::overlay::overlay_sample,
            $crate::contract::overlay::overlay_test_alert,
            $crate::contract::plugins::plugins_list,
            $crate::contract::plugins::plugin_set_enabled,
            $crate::contract::plugins::plugin_retry,
            $crate::contract::plugins::plugins_audit,
            $crate::contract::plugins::plugin_set_option,
            $crate::contract::plugins::plugin_review_index,
            $crate::contract::plugins::plugin_review_file,
            $crate::contract::plugins::plugin_review_cancel,
            $crate::contract::plugins::plugin_install,
            $crate::contract::plugins::plugin_set_log,
            $crate::contract::plugins::plugin_set_data_limit,
            $crate::contract::plugins::plugin_delete_data,
            $crate::contract::plugins::plugin_start_empty,
            $crate::contract::plugins::plugin_sign_in,
            $crate::contract::plugins::plugin_sign_out,
            $crate::contract::plugins::plugin_uninstall,
            $crate::contract::plugins::plugins_remove_all,
            $crate::contract::plugins::plugins_repair_stop_list,
            $crate::contract::plugins::plugins_kept_data,
            $crate::contract::plugins::plugin_delete_kept,
            $crate::contract::plugins::plugin_values,
            $crate::contract::plugins::private_keys,
            $crate::contract::plugins::private_keys_retry,
            $crate::contract::plugins::private_key_add,
            $crate::contract::plugins::private_key_remove,
            $crate::contract::plugins::private_keys_start_anew,
            $crate::contract::plugin_links::plugin_link_pending,
            $crate::contract::plugin_links::plugin_link_answer,
            $crate::contract::plugin_links::plugin_links,
            $crate::contract::plugin_links::plugin_link_ask_again,
            $crate::contract::plugin_links::plugin_open,
            $crate::contract::devices::devices_list,
            $crate::contract::devices::device_outputs,
            $crate::contract::devices::device_bindings,
            $crate::contract::devices::device_binding_save,
            $crate::contract::devices::device_binding_delete,
            $crate::contract::devices::device_options_save,
            $crate::contract::devices::device_forget,
            $crate::contract::devices::device_test_output,
            $crate::contract::devices::device_retry,
            $crate::contract::devices::device_try,
            $crate::contract::devices::device_layout_export,
            $crate::contract::devices::device_layout_import,
            $crate::contract::devices::device_bindings_copy,
            $crate::contract::devices::signals_catalogue,
            $crate::contract::joysticks::joystick_slots,
            $crate::contract::joysticks::joystick_slots_save,
            $crate::contract::nav::nav_daylight,
            $crate::contract::nav::nav_read,
            $crate::contract::nav::nav_way,
            $crate::contract::nav::nav_live,
            $crate::contract::nav::nav_go,
            $crate::contract::nav::nav_fix,
            $crate::contract::nav::nav_here,
            $crate::contract::nav::nav_forget,
            $crate::contract::settings_backup::settings_backup_overview,
            $crate::contract::settings_backup::settings_backup_list,
            $crate::contract::settings_backup::settings_backup_now,
            $crate::contract::settings_backup::settings_backup_compare,
            $crate::contract::settings_backup::settings_backup_restore,
            $crate::contract::settings_backup::settings_backup_delete,
            $crate::contract::settings_backup::settings_backup_open,
            $crate::contract::settings_backup::settings_backup_pick_folder,
            $crate::contract::settings_backup::settings_backup_forget_folder,
            $crate::contract::settings_backup::settings_backup_joysticks,
            $crate::contract::trade_log::trade_log_view,
            $crate::contract::trade_log::trade_log_read_old,
            $crate::contract::trade_log::trade_log_clear,
            $crate::contract::overlay::overlay_obs_info,
            $crate::contract::overlay::overlay_obs_add,
            $crate::contract::overlay::overlay_obs_forget,
            $crate::contract::game_overlay::game_overlay_status,
            $crate::contract::game_overlay::game_overlay_set,
            $crate::contract::game_overlay::game_overlay_preview,
            $crate::contract::game_overlay::game_overlay_hide,
            $crate::contract::game_overlay::game_overlay_retry,
            $crate::contract::game_overlay::game_overlay_rule,
            $crate::contract::game_overlay::game_overlay_ready,
            $crate::contract::game_overlay::game_overlay_arrange,
            $crate::contract::game_overlay::game_overlay_arrange_stop,
            $crate::contract::game_overlay::game_overlay_arrange_saved,
            $crate::contract::game_overlay::game_overlay_arrange_beat,
            $crate::contract::game_overlay::game_overlay_arrange_save,
            $crate::contract::game_overlay::game_overlay_arrange_end,
            $crate::contract::game_overlay::game_overlay_fov,
            $crate::contract::hotkeys::hotkeys_status,
            $crate::contract::hotkeys::hotkeys_set,
            $crate::contract::hotkeys::hotkeys_configure,
            $crate::contract::packs::packs_list,
            $crate::contract::packs::packs_preview_file,
            $crate::contract::packs::packs_preview_folder,
            $crate::contract::packs::packs_cancel_preview,
            $crate::contract::packs::packs_install,
            $crate::contract::packs::packs_remove_plan,
            $crate::contract::packs::packs_remove,
            $crate::contract::packs::packs_set_kind,
            $crate::contract::packs::packs_start_clean,
            $crate::contract::packs::packs_sound_data,
            $crate::contract::packs::packs_documents,
            $crate::contract::packs::packs_export_options,
            $crate::contract::packs::packs_export,
            $crate::contract::cockpit::cockpit_layouts_get,
            $crate::contract::cockpit::cockpit_layouts_save,
            $crate::contract::design_drafts::design_drafts_get,
            $crate::contract::design_drafts::design_draft_answer,
            $crate::contract::design_drafts::design_draft_save,
            $crate::contract::design_drafts::design_picture_answer,
            $crate::contract::design_draft_live::design_draft_round,
            $crate::contract::design_draft_live::design_draft_go_back,
            $crate::contract::design_draft_live::design_draft_comments,
            $crate::contract::design_draft_live::design_draft_comment_put,
            $crate::contract::design_draft_live::design_draft_comment_reopen,
            $crate::contract::design_draft_live::design_draft_comments_delete,
            $crate::contract::design_draft_live::design_draft_show,
            $crate::contract::design_draft_live::design_draft_hide,
            $crate::contract::design_draft_live::design_draft_on_display,
            $crate::contract::refinery::refinery_orders_get,
            $crate::contract::refinery::refinery_orders_save,
            $crate::contract::timers::timers_get,
            $crate::contract::timers::timers_change,
            $crate::contract::app_switches::app_switches_get,
            $crate::contract::app_switches::app_switch_set,
        ]
    };
}

/// Command names, in the order of [`contract_handler!`]. The TS client has the same list
/// (`COMMANDS` in `app/src/lib/contract/client.ts`); a test compares them.
pub const COMMAND_NAMES: &[&str] = &[
    "overview",
    "discover_installs",
    "pick_install_folder",
    "plan_setup",
    "setup",
    "channel_status",
    "apply",
    "remove_changes",
    "undo_last_apply",
    "restore_backup",
    "list_backups",
    "backup_now",
    "delete_backup",
    "cancel_job",
    "note_auto_apply",
    "build_preview",
    "read_game_data",
    "profile_schema",
    "obtain_status",
    "uex_token_status",
    "set_uex_token",
    "fetch_uex",
    "dumpers_status",
    "set_dumpers_key",
    "dumpers_sync",
    "loot_list",
    "loot_detail",
    "wikelo_list",
    "wikelo_detail",
    "blueprint_materials",
    "shop_inventory",
    "shop_items",
    "shop_item_search",
    "commodity_list",
    "commodity_detail",
    "mining_list",
    "mining_detail",
    "mining_scan",
    "get_profile",
    "preset_profile",
    "save_profile",
    "copy_profile",
    "query_strings",
    "read_string_groups",
    "string_detail",
    "set_override",
    "reset_override",
    "list_overrides",
    "list_patches",
    "patch_states",
    "set_patch_enabled",
    "patch_detail",
    "add_user_patch",
    "import_user_patch",
    "export_user_patch",
    "delete_user_patch",
    "list_patch_repos",
    "set_patch_repo_enabled",
    "check_patch_repos",
    "preview_patch_repo",
    "cancel_patch_repo_preview",
    "add_patch_repo",
    "review_patch_repo",
    "accept_patch_repo",
    "remove_patch_repo",
    "set_patch_repo_token",
    "test_patch_repo_token",
    "copy_patch_to_own",
    "activity",
    "get_settings",
    "save_settings",
    "list_characters",
    "set_active_character",
    "owned_blueprints",
    "blueprint_finder",
    "import_smart_citizen",
    "rescan_logs",
    "forget_character",
    "reset_character",
    "set_blueprint_owned",
    "fleet_view",
    "fleet_import",
    "fleet_match",
    "save_ship_names",
    "fleet_clear",
    "starorg_status",
    "starorg_login",
    "starorg_cancel_login",
    "starorg_logout",
    "set_starorg_guild",
    "set_sync_characters",
    "starorg_pull",
    "starorg_push",
    "starorg_sync",
    "hooks_status",
    "hooks_install",
    "hooks_uninstall",
    "doctor",
    "export_diagnostics",
    "save_diagnostics",
    "update_status",
    "check_for_updates",
    "set_update_prefs",
    "skip_update",
    "open_release_page",
    "install_update",
    "open_link",
    "open_lab",
    "lab_item",
    "palette_search",
    "patch_news",
    "dev_status",
    "dev_open",
    "dev_close",
    "dev_types",
    "dev_tree",
    "dev_list",
    "dev_owner",
    "dev_referenced_by",
    "dev_compare",
    "dev_search",
    "dev_record",
    "dev_record_combat",
    "dev_record_sources",
    "dev_export_record",
    "dev_export_type",
    "dev_sources",
    "dev_add_source",
    "dev_remove_source",
    "dev_dump_releases",
    "dev_refresh_dump_releases",
    "dev_download_dump",
    "dev_dataset",
    "dev_table",
    "dev_rows",
    "dev_row",
    "dev_groups",
    "dev_diff",
    "dev_diff_summary",
    "dev_diff_records",
    "dev_diff_groups",
    "dev_diff_record",
    "dev_diff_search",
    "asset_status",
    "asset_close",
    "asset_list",
    "asset_search",
    "asset_preview",
    "asset_extract",
    "asset_sounds",
    "asset_sound_search",
    "asset_trigger",
    "asset_sound",
    "asset_export_sounds",
    "asset_export_model",
    "asset_model_info",
    "asset_model_paints",
    "asset_model_view",
    "asset_model_chunk",
    "asset_cache_status",
    "asset_cache_pick",
    "asset_cache_reset",
    "asset_cache_clear",
    "asset_cache_move",
    "mcp_status",
    "set_mcp_enabled",
    "set_mcp_design_drafts",
    "memory_status",
    "set_memory_limit",
    "storage_status",
    "storage_measure",
    "storage_clear_assets",
    "storage_old_caches",
    "storage_clean_old_caches",
    "window_settings",
    "set_window_settings",
    "autostart_status",
    "set_autostart",
    "telemetry_status",
    "telemetry_configure",
    "telemetry_start",
    "telemetry_stop",
    "telemetry_actions",
    "telemetry_trigger",
    "telemetry_history",
    "telemetry_record",
    "telemetry_passphrase",
    "telemetry_passphrase_remember",
    "telemetry_passphrase_forget",
    "telemetry_port_choice",
    "telemetry_recordings",
    "telemetry_recording_delete",
    "telemetry_replay_start",
    "telemetry_replay_control",
    "telemetry_alerts",
    "telemetry_alerts_configure",
    "telemetry_alerts_mute",
    "telemetry_alert_test",
    "telemetry_sounds",
    "telemetry_sound_import",
    "telemetry_sound_rename",
    "telemetry_sound_delete",
    "telemetry_sound_data",
    "telemetry_log_watches",
    "telemetry_log_watch_save",
    "telemetry_log_watch_remove",
    "telemetry_log_watch_test",
    "telemetry_gamelog",
    "telemetry_people_clear",
    "telemetry_sessions",
    "telemetry_sessions_clear",
    "telemetry_usage",
    "telemetry_missions",
    "telemetry_mission_history",
    "telemetry_mission_history_clear",
    "telemetry_mission_cooldowns",
    "telemetry_control_states",
    "telemetry_signals",
    "telemetry_bridge_status",
    "telemetry_bridge_configure",
    "telemetry_bridge_triggers",
    "telemetry_release",
    "telemetry_display_open",
    "telemetry_display_close",
    "telemetry_display_status",
    "telemetry_display_windows",
    "telemetry_display_mode",
    "telemetry_display_monitors",
    "relay_status",
    "set_relay_settings",
    "relay_sign_in",
    "relay_cancel_sign_in",
    "relay_paste_token",
    "relay_sign_out",
    "relay_retry",
    "relay_parse_link",
    "relay_accept_join",
    "relay_pending_link",
    "relay_dismiss_link",
    "relay_team",
    "relay_need_help",
    "relay_answer",
    "relay_slot",
    "relay_slot_answer",
    "relay_forget_saved",
    "relay_check_address",
    "relay_confirm_address",
    "open_pending_link",
    "open_pending_fleet_link",
    "lan_status",
    "lan_configure",
    "lan_pair_begin",
    "lan_pair_renew",
    "lan_pair_qr",
    "lan_pair_cancel",
    "lan_pair_decide",
    "lan_device_update",
    "lan_device_screen",
    "lan_device_remove",
    "lan_devices_clear",
    "overlay_status",
    "overlay_configure",
    "overlay_views",
    "overlay_view_update",
    "overlay_view_duplicate",
    "overlay_view_reset",
    "overlay_url",
    "overlay_sample",
    "overlay_test_alert",
    "plugins_list",
    "plugin_set_enabled",
    "plugin_retry",
    "plugins_audit",
    "plugin_set_option",
    "plugin_review_index",
    "plugin_review_file",
    "plugin_review_cancel",
    "plugin_install",
    "plugin_set_log",
    "plugin_set_data_limit",
    "plugin_delete_data",
    "plugin_start_empty",
    "plugin_sign_in",
    "plugin_sign_out",
    "plugin_uninstall",
    "plugins_remove_all",
    "plugins_repair_stop_list",
    "plugins_kept_data",
    "plugin_delete_kept",
    "plugin_values",
    "private_keys",
    "private_keys_retry",
    "private_key_add",
    "private_key_remove",
    "private_keys_start_anew",
    "plugin_link_pending",
    "plugin_link_answer",
    "plugin_links",
    "plugin_link_ask_again",
    "plugin_open",
    "devices_list",
    "device_outputs",
    "device_bindings",
    "device_binding_save",
    "device_binding_delete",
    "device_options_save",
    "device_forget",
    "device_test_output",
    "device_retry",
    "device_try",
    "device_layout_export",
    "device_layout_import",
    "device_bindings_copy",
    "signals_catalogue",
    "joystick_slots",
    "joystick_slots_save",
    "nav_daylight",
    "nav_read",
    "nav_way",
    "nav_live",
    "nav_go",
    "nav_fix",
    "nav_here",
    "nav_forget",
    "settings_backup_overview",
    "settings_backup_list",
    "settings_backup_now",
    "settings_backup_compare",
    "settings_backup_restore",
    "settings_backup_delete",
    "settings_backup_open",
    "settings_backup_pick_folder",
    "settings_backup_forget_folder",
    "settings_backup_joysticks",
    "trade_log_view",
    "trade_log_read_old",
    "trade_log_clear",
    "overlay_obs_info",
    "overlay_obs_add",
    "overlay_obs_forget",
    "game_overlay_status",
    "game_overlay_set",
    "game_overlay_preview",
    "game_overlay_hide",
    "game_overlay_retry",
    "game_overlay_rule",
    "game_overlay_ready",
    "game_overlay_arrange",
    "game_overlay_arrange_stop",
    "game_overlay_arrange_saved",
    "game_overlay_arrange_beat",
    "game_overlay_arrange_save",
    "game_overlay_arrange_end",
    "game_overlay_fov",
    "hotkeys_status",
    "hotkeys_set",
    "hotkeys_configure",
    "packs_list",
    "packs_preview_file",
    "packs_preview_folder",
    "packs_cancel_preview",
    "packs_install",
    "packs_remove_plan",
    "packs_remove",
    "packs_set_kind",
    "packs_start_clean",
    "packs_sound_data",
    "packs_documents",
    "packs_export_options",
    "packs_export",
    "cockpit_layouts_get",
    "cockpit_layouts_save",
    "design_drafts_get",
    "design_draft_answer",
    "design_draft_save",
    "design_picture_answer",
    "design_draft_round",
    "design_draft_go_back",
    "design_draft_comments",
    "design_draft_comment_put",
    "design_draft_comment_reopen",
    "design_draft_comments_delete",
    "design_draft_show",
    "design_draft_hide",
    "design_draft_on_display",
    "refinery_orders_get",
    "refinery_orders_save",
    "timers_get",
    "timers_change",
    "app_switches_get",
    "app_switch_set",
];

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_assets;
#[cfg(test)]
mod tests_dev;
#[cfg(test)]
mod tests_devices;
#[cfg(test)]
mod tests_game_overlay;
#[cfg(test)]
mod tests_hotkeys;
#[cfg(test)]
mod tests_joysticks;
#[cfg(test)]
mod tests_lan;
#[cfg(test)]
mod tests_loot;
#[cfg(test)]
mod tests_overlay;
#[cfg(test)]
mod tests_packs;
#[cfg(test)]
mod tests_plugins;
#[cfg(test)]
mod tests_relay;
#[cfg(test)]
mod tests_settings_backup;
#[cfg(test)]
mod tests_telemetry;
#[cfg(test)]
mod tests_trade_log;
