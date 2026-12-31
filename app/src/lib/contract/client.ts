/**
 * Typed client for the command contract (app/src-tauri/src/contract/mod.rs).
 *
 * Two transports behind one interface:
 * - `tauri`: `invoke(name, args)` + the `job-progress` event, inside the app window.
 * - `mock`: the in-browser mock (mock.ts), for `npm run dev` / headless renders without Tauri.
 * Selection is at runtime: outside Tauri, or with `?backend=mock`, the mock is used.
 */
import type * as T from './types';
import type { DevCommandMap } from './dev';
import type { AssetCommandMap } from './assets';
import type { DisplayStatus, TelemetryAlert, TelemetryCommandMap, TelemetryEvent, TelemetryStatusEvent } from './telemetry';
import type { RelayCommandMap, RelayEvent } from './relay';
import type { LanCommandMap, LanEvent } from './lan';
import type { OverlayCommandMap } from './overlay';
import type { PluginCommandMap, PluginList } from './plugins';
import type { DeviceCommandMap } from './devices';
import type { GameOverlayArrangeMessage, GameOverlayCommandMap, GameOverlayStatus } from './gameOverlay';
import type { HotkeyAction, HotkeyCommandMap, HotkeysStatus } from './hotkeys';
import type { JoystickCommandMap } from './joysticks';
import type { NavCommandMap } from './nav';
import type { SettingsBackupCommandMap } from './settingsbackup';
import type { TradeLogCommandMap } from './tradelog';
import type { RefineryCommandMap } from './refinery';
import type { TimersCommandMap } from './timers';
import type { AppSwitchAsk, AppSwitchCommandMap } from './appSwitches';
import type { PacksCommandMap } from './packs';
import type { DesignDraftCommandMap, DesignDraftCommentsEvent, DesignDraftDisplayEvent } from './designDrafts';
import type { CockpitCommandMap, CockpitLayoutsEvent } from './cockpit';
import type { OpenCommandMap, OpenLink } from './open';
import type { PluginLinkCommandMap } from './pluginlinks';
import { CONTRACT_VERSION, JOB_EVENT } from './types';

/** Event name of live telemetry (telemetry.ts has it too; kept here so the transport needs no runtime import of it). */
const TELEMETRY_EVENT = 'telemetry';
/** Event name of a telemetry status change made by one window (telemetry.ts has it too). */
const TELEMETRY_STATUS_EVENT = 'telemetry-status';
/** Event name of an alert settings change made by one window (telemetry.ts has it too). */
const TELEMETRY_ALERTS_EVENT = 'telemetry-alerts';
/** Event name of the telemetry display window opening or closing (display.ts has it too). */
const DISPLAY_EVENT = 'telemetry-display';
/** Event name of the telemetry relay's connection (relay.ts has it too). */
const RELAY_EVENT = 'relay';
/** Event name of "a join link is waiting" (relay.ts has it too). */
const RELAY_LINK_EVENT = 'relay-link';
const RELAY_TEAM_EVENT = 'relay-team';
/** Event name of "the reconnect question or the leave clock changed" (relay.ts has it too). */
const RELAY_ASK_EVENT = 'relay-ask';
/** Event name of "an open link arrived" (open.ts has it too). */
const OPEN_LINK_EVENT = 'open-link';
/** Event name of "a ship list arrived by link" (open.ts has it too). */
const FLEET_LINK_EVENT = 'fleet-link';
/** Event name of "a plugin link arrived" (pluginlinks.ts has it too; same reason). */
const PLUGIN_LINK_EVENT = 'plugin-link';
/** Event name of LAN view's pairing requests and device changes (lan.ts has it too). */
const LAN_EVENT = 'lan';
/** Event name of the Plugins list after a host pass that changed it (plugins.ts has it too). */
const PLUGINS_EVENT = 'plugins';

/** Command name -> [arguments object, result]. Argument names match the Rust parameters. */
export interface CommandMap extends DevCommandMap, AssetCommandMap, TelemetryCommandMap, RelayCommandMap, LanCommandMap, OverlayCommandMap, GameOverlayCommandMap, HotkeyCommandMap, PluginCommandMap, PluginLinkCommandMap, PacksCommandMap, CockpitCommandMap, DesignDraftCommandMap, DeviceCommandMap, JoystickCommandMap, NavCommandMap, RefineryCommandMap, TimersCommandMap, AppSwitchCommandMap, OpenCommandMap, SettingsBackupCommandMap, TradeLogCommandMap {
  overview: [Record<string, never>, T.Overview];
  discover_installs: [{ deep: boolean }, T.InstallSummary[]];
  pick_install_folder: [Record<string, never>, T.InstallSummary | null];
  plan_setup: [{ req: T.SetupRequest }, T.SetupPlan];
  setup: [{ req: T.SetupRequest }, T.SetupResult];
  channel_status: [{ req: T.ChannelRef }, T.ChannelSummary];
  apply: [{ req: T.ApplyRequest }, T.ApplyReport];
  remove_changes: [{ req: T.RemoveRequest }, T.ApplyReport];
  undo_last_apply: [{ req: T.ChannelRef }, T.ApplyReport];
  restore_backup: [{ req: T.RestoreRequest }, T.ApplyReport];
  list_backups: [{ req: T.ChannelRef }, T.BackupList];
  backup_now: [{ req: T.ChannelRef }, T.BackupView];
  delete_backup: [{ req: T.BackupRef }, T.BackupList];
  cancel_job: [{ job: string }, null];
  note_auto_apply: [{ req: T.AutoApplyNote }, null];
  build_preview: [{ req: T.PreviewRequest }, T.PreviewItem[]];
  read_game_data: [{ req: T.ReadGameDataRequest }, T.ChannelSummary];
  profile_schema: [Record<string, never>, T.ProfileSchema];
  obtain_status: [Record<string, never>, T.ObtainStatus];
  uex_token_status: [Record<string, never>, T.UexTokenStatus];
  set_uex_token: [{ req: T.UexTokenRequest }, T.UexTokenStatus];
  fetch_uex: [Record<string, never>, T.ObtainStatus];
  dumpers_status: [Record<string, never>, T.DumpersStatus];
  set_dumpers_key: [{ req: T.DumpersKeyRequest }, T.DumpersStatus];
  dumpers_sync: [Record<string, never>, T.DumpersSyncReport];
  loot_list: [{ req: T.LootListRequest }, T.LootList];
  loot_detail: [{ req: T.LootDetailRequest }, T.LootDetail];
  wikelo_list: [{ req: { target: T.ChannelRef | null } }, T.WikeloList];
  wikelo_detail: [{ req: { target: T.ChannelRef | null; id: string } }, T.WikeloDetail];
  blueprint_materials: [{ req: T.BlueprintMaterialsRequest }, T.BlueprintMaterials];
  shop_inventory: [{ req: T.ShopInventoryRequest }, T.ShopDirectory];
  shop_items: [{ req: T.ShopItemsRequest }, T.ShopItems];
  shop_item_search: [{ req: T.ShopItemSearchRequest }, T.ShopItemSearch];
  commodity_list: [{ req: T.CommodityListRequest }, T.CommodityDirectory];
  commodity_detail: [{ req: T.CommodityDetailRequest }, T.CommodityInfo];
  mining_list: [{ req: T.MiningListRequest }, T.MiningDirectory];
  mining_detail: [{ req: T.MiningDetailRequest }, T.MiningInfo];
  mining_scan: [{ req: T.MiningScanRequest }, T.MiningScan];
  get_profile: [{ req: T.ChannelRef }, T.Profile];
  preset_profile: [{ preset: T.Preset }, T.Profile];
  save_profile: [{ req: T.SaveProfileRequest }, T.Profile];
  copy_profile: [{ req: T.CopyProfileRequest }, T.Profile];
  query_strings: [{ req: T.StringsQuery }, T.StringsPage];
  read_string_groups: [{ req: T.ChannelRef }, T.GroupState];
  string_detail: [{ req: T.KeyRequest }, T.StringDetail];
  set_override: [{ req: T.OverrideRequest }, T.OverrideResult];
  reset_override: [{ req: T.KeyRequest }, T.StringDetail];
  list_overrides: [{ req: T.ChannelRef }, T.OverrideEntry[]];
  list_patches: [{ req: T.ChannelRef }, T.PatchView[]];
  patch_states: [{ req: T.ChannelRef }, T.PatchView[]];
  set_patch_enabled: [{ req: T.PatchToggle }, T.PatchView];
  patch_detail: [{ req: T.PatchRef }, T.PatchDetail];
  add_user_patch: [{ req: T.NewPatch }, T.PatchView];
  import_user_patch: [{ req: T.ChannelRef }, T.PatchView];
  export_user_patch: [{ req: T.PatchRef }, T.PatchExport];
  delete_user_patch: [{ req: T.PatchRef }, T.PatchView[]];
  list_patch_repos: [Record<string, never>, T.PatchReposView];
  set_patch_repo_enabled: [{ req: T.RepoEnableRequest }, T.PatchReposView];
  check_patch_repos: [{ req: T.RepoCheckRequest }, T.PatchReposView];
  preview_patch_repo: [{ req: T.RepoUrlRequest }, T.RepoReview];
  cancel_patch_repo_preview: [{ req: T.RepoKeyRequest }, null];
  add_patch_repo: [{ req: T.RepoCommitRequest }, T.PatchReposView];
  review_patch_repo: [{ req: T.RepoKeyRequest }, T.RepoReview];
  accept_patch_repo: [{ req: T.RepoCommitRequest }, T.PatchReposView];
  remove_patch_repo: [{ req: T.RepoKeyRequest }, T.PatchReposView];
  set_patch_repo_token: [{ req: T.RepoTokenRequest }, T.PatchReposView];
  test_patch_repo_token: [{ req: T.RepoTokenRequest }, string];
  copy_patch_to_own: [{ req: T.PatchRef }, T.PatchView];
  activity: [{ limit: number }, T.LogEntry[]];
  get_settings: [Record<string, never>, T.Settings];
  save_settings: [{ req: T.Settings }, T.Settings];
  list_characters: [{ req: T.ChannelRef }, T.CharactersView];
  set_active_character: [{ req: T.SetActiveCharacter }, T.CharactersView];
  owned_blueprints: [{ req: T.CharacterRequest }, T.OwnedBlueprint[]];
  blueprint_finder: [{ req: T.BlueprintFinderRequest }, T.BlueprintFinder];
  import_smart_citizen: [{ req: T.ImportRequest }, T.ImportReport];
  rescan_logs: [{ req: T.RescanRequest }, T.RescanReport];
  forget_character: [{ req: T.CharacterRequest }, T.CharactersView];
  reset_character: [{ req: T.ResetCharacterRequest }, T.ResetReport];
  set_blueprint_owned: [{ req: T.SetBlueprintOwnedRequest }, T.SetBlueprintOwnedResult];
  fleet_view: [{ req: T.FleetViewRequest }, T.FleetView];
  fleet_import: [{ req: T.FleetImportRequest }, T.FleetImportReport];
  fleet_match: [{ req: T.FleetMatchRequest }, T.FleetView];
  save_ship_names: [{ req: T.SaveShipNamesRequest }, T.FleetView];
  fleet_clear: [{ req: T.ChannelRef }, T.FleetView];
  starorg_status: [{ channel: string }, T.StarOrgStatus];
  starorg_login: [{ channel: string }, T.StarOrgStatus];
  starorg_cancel_login: [Record<string, never>, null];
  starorg_logout: [{ channel: string }, T.StarOrgStatus];
  set_starorg_guild: [{ req: T.StarOrgGuildRequest }, T.StarOrgStatus];
  set_sync_characters: [{ req: T.SyncCharactersRequest }, T.StarOrgStatus];
  starorg_pull: [{ req: T.StarOrgPullRequest }, T.SyncReport];
  starorg_push: [{ channel: string }, T.SyncReport];
  starorg_sync: [{ channel: string }, T.SyncRun];
  hooks_status: [Record<string, never>, T.HooksStatus];
  hooks_install: [Record<string, never>, T.HooksStatus];
  hooks_uninstall: [Record<string, never>, T.HooksStatus];
  doctor: [Record<string, never>, T.DoctorReport];
  export_diagnostics: [Record<string, never>, T.Diagnostics];
  save_diagnostics: [Record<string, never>, string | null];
  update_status: [Record<string, never>, T.UpdateStatus];
  check_for_updates: [{ req: T.UpdateCheckRequest }, T.UpdateStatus];
  set_update_prefs: [{ req: T.UpdatePrefs }, T.UpdateStatus];
  skip_update: [{ version: string }, T.UpdateStatus];
  open_release_page: [Record<string, never>, null];
  install_update: [Record<string, never>, T.UpdateStatus];
  open_link: [{ link: T.ExternalLink }, null];
  open_lab: [{ req: T.LabRequest }, null];
  lab_item: [{ req: T.LabItemRequest }, T.LabTarget | null];
  palette_search: [{ req: T.PaletteSearchRequest }, T.PaletteSearch];
  patch_news: [{ req: T.ChannelRef }, T.PatchNews];
  mcp_status: [Record<string, never>, T.McpStatus];
  set_mcp_enabled: [{ req: T.McpToggle }, T.McpStatus];
  set_mcp_design_drafts: [{ req: T.McpToggle }, T.McpStatus];
  memory_status: [Record<string, never>, T.MemoryStatus];
  set_memory_limit: [{ req: T.MemoryLimitRequest }, T.MemoryStatus];
  storage_status: [Record<string, never>, T.StorageStatus];
  storage_measure: [Record<string, never>, T.StorageStatus];
  storage_clear_assets: [Record<string, never>, T.StorageStatus];
  storage_old_caches: [Record<string, never>, T.OldCaches];
  storage_clean_old_caches: [{ req: T.CleanOldCachesRequest }, T.OldCachesCleaned];
  window_settings: [Record<string, never>, T.WindowSettings];
  set_window_settings: [{ req: T.WindowSettingsRequest }, T.WindowSettings];
  autostart_status: [Record<string, never>, T.AutostartStatus];
  set_autostart: [{ req: { on: boolean } }, T.AutostartStatus];
}

export type Command = keyof CommandMap;
export type Args<K extends Command> = CommandMap[K][0];
export type Result<K extends Command> = CommandMap[K][1];

/** Same order as `COMMAND_NAMES` in contract/mod.rs (a Rust test compares them). */
export const COMMANDS = [
  'overview',
  'discover_installs',
  'pick_install_folder',
  'plan_setup',
  'setup',
  'channel_status',
  'apply',
  'remove_changes',
  'undo_last_apply',
  'restore_backup',
  'list_backups',
  'backup_now',
  'delete_backup',
  'cancel_job',
  'note_auto_apply',
  'build_preview',
  'read_game_data',
  'profile_schema',
  'obtain_status',
  'uex_token_status',
  'set_uex_token',
  'fetch_uex',
  'dumpers_status',
  'set_dumpers_key',
  'dumpers_sync',
  'loot_list',
  'loot_detail',
  'wikelo_list',
  'wikelo_detail',
  'blueprint_materials',
  'shop_inventory',
  'shop_items',
  'shop_item_search',
  'commodity_list',
  'commodity_detail',
  'mining_list',
  'mining_detail',
  'mining_scan',
  'get_profile',
  'preset_profile',
  'save_profile',
  'copy_profile',
  'query_strings',
  'read_string_groups',
  'string_detail',
  'set_override',
  'reset_override',
  'list_overrides',
  'list_patches',
  'patch_states',
  'set_patch_enabled',
  'patch_detail',
  'add_user_patch',
  'import_user_patch',
  'export_user_patch',
  'delete_user_patch',
  'list_patch_repos',
  'set_patch_repo_enabled',
  'check_patch_repos',
  'preview_patch_repo',
  'cancel_patch_repo_preview',
  'add_patch_repo',
  'review_patch_repo',
  'accept_patch_repo',
  'remove_patch_repo',
  'set_patch_repo_token',
  'test_patch_repo_token',
  'copy_patch_to_own',
  'activity',
  'get_settings',
  'save_settings',
  'list_characters',
  'set_active_character',
  'owned_blueprints',
  'blueprint_finder',
  'import_smart_citizen',
  'rescan_logs',
  'forget_character',
  'reset_character',
  'set_blueprint_owned',
  'fleet_view',
  'fleet_import',
  'fleet_match',
  'save_ship_names',
  'fleet_clear',
  'starorg_status',
  'starorg_login',
  'starorg_cancel_login',
  'starorg_logout',
  'set_starorg_guild',
  'set_sync_characters',
  'starorg_pull',
  'starorg_push',
  'starorg_sync',
  'hooks_status',
  'hooks_install',
  'hooks_uninstall',
  'doctor',
  'export_diagnostics',
  'save_diagnostics',
  'update_status',
  'check_for_updates',
  'set_update_prefs',
  'skip_update',
  'open_release_page',
  'install_update',
  'open_link',
  'open_lab',
  'lab_item',
  'palette_search',
  'patch_news',
  'dev_status',
  'dev_open',
  'dev_close',
  'dev_types',
  'dev_tree',
  'dev_list',
  'dev_owner',
  'dev_referenced_by',
  'dev_compare',
  'dev_search',
  'dev_record',
  'dev_record_combat',
  'dev_record_sources',
  'dev_export_record',
  'dev_export_type',
  'dev_sources',
  'dev_add_source',
  'dev_remove_source',
  'dev_dump_releases',
  'dev_refresh_dump_releases',
  'dev_download_dump',
  'dev_dataset',
  'dev_table',
  'dev_rows',
  'dev_row',
  'dev_groups',
  'dev_diff',
  'dev_diff_summary',
  'dev_diff_records',
  'dev_diff_groups',
  'dev_diff_record',
  'dev_diff_search',
  'asset_status',
  'asset_close',
  'asset_list',
  'asset_search',
  'asset_preview',
  'asset_extract',
  'asset_sounds',
  'asset_sound_search',
  'asset_trigger',
  'asset_sound',
  'asset_export_sounds',
  'asset_export_model',
  'asset_model_info',
  'asset_model_paints',
  'asset_model_view',
  'asset_model_chunk',
  'asset_cache_status',
  'asset_cache_pick',
  'asset_cache_reset',
  'asset_cache_clear',
  'asset_cache_move',
  'mcp_status',
  'set_mcp_enabled',
  'set_mcp_design_drafts',
  'memory_status',
  'set_memory_limit',
  'storage_status',
  'storage_measure',
  'storage_clear_assets',
  'storage_old_caches',
  'storage_clean_old_caches',
  'window_settings',
  'set_window_settings',
  'autostart_status',
  'set_autostart',
  'telemetry_status',
  'telemetry_configure',
  'telemetry_start',
  'telemetry_stop',
  'telemetry_actions',
  'telemetry_trigger',
  'telemetry_history',
  'telemetry_record',
  'telemetry_passphrase',
  'telemetry_passphrase_remember',
  'telemetry_passphrase_forget',
  'telemetry_port_choice',
  'telemetry_recordings',
  'telemetry_recording_delete',
  'telemetry_replay_start',
  'telemetry_replay_control',
  'telemetry_alerts',
  'telemetry_alerts_configure',
  'telemetry_alerts_mute',
  'telemetry_alert_test',
  'telemetry_sounds',
  'telemetry_sound_import',
  'telemetry_sound_rename',
  'telemetry_sound_delete',
  'telemetry_sound_data',
  'telemetry_log_watches',
  'telemetry_log_watch_save',
  'telemetry_log_watch_remove',
  'telemetry_log_watch_test',
  'telemetry_gamelog',
  'telemetry_people_clear',
  'telemetry_sessions',
  'telemetry_sessions_clear',
  'telemetry_usage',
  'telemetry_missions',
  'telemetry_mission_history',
  'telemetry_mission_history_clear',
  'telemetry_mission_cooldowns',
  'telemetry_control_states',
  'telemetry_signals',
  'telemetry_bridge_status',
  'telemetry_bridge_configure',
  'telemetry_bridge_triggers',
  'telemetry_release',
  'telemetry_display_open',
  'telemetry_display_close',
  'telemetry_display_status',
  'telemetry_display_windows',
  'telemetry_display_mode',
  'telemetry_display_monitors',
  'relay_status',
  'set_relay_settings',
  'relay_sign_in',
  'relay_cancel_sign_in',
  'relay_paste_token',
  'relay_sign_out',
  'relay_retry',
  'relay_parse_link',
  'relay_accept_join',
  'relay_pending_link',
  'relay_dismiss_link',
  'relay_team',
  'relay_need_help',
  'relay_answer',
  'relay_slot',
  'relay_slot_answer',
  'relay_forget_saved',
  'relay_check_address',
  'relay_confirm_address',
  'open_pending_link',
  'open_pending_fleet_link',
  'lan_status',
  'lan_configure',
  'lan_pair_begin',
  'lan_pair_renew',
  'lan_pair_qr',
  'lan_pair_cancel',
  'lan_pair_decide',
  'lan_device_update',
  'lan_device_screen',
  'lan_device_remove',
  'lan_devices_clear',
  'overlay_status',
  'overlay_configure',
  'overlay_views',
  'overlay_view_update',
  'overlay_view_duplicate',
  'overlay_view_reset',
  'overlay_url',
  'overlay_sample',
  'overlay_test_alert',
  'plugins_list',
  'plugin_set_enabled',
  'plugin_retry',
  'plugins_audit',
  'plugin_set_option',
  'plugin_review_index',
  'plugin_review_file',
  'plugin_review_cancel',
  'plugin_install',
  'plugin_set_log',
  'plugin_set_data_limit',
  'plugin_delete_data',
  'plugin_start_empty',
  'plugin_sign_in',
  'plugin_sign_out',
  'plugin_uninstall',
  'plugins_remove_all',
  'plugins_repair_stop_list',
  'plugins_kept_data',
  'plugin_delete_kept',
  'plugin_values',
  'private_keys',
  'private_keys_retry',
  'private_key_add',
  'private_key_remove',
  'private_keys_start_anew',
  'plugin_link_pending',
  'plugin_link_answer',
  'plugin_links',
  'plugin_link_ask_again',
  'plugin_open',
  'devices_list',
  'device_outputs',
  'device_bindings',
  'device_binding_save',
  'device_binding_delete',
  'device_options_save',
  'device_forget',
  'device_test_output',
  'device_retry',
  'device_try',
  'device_layout_export',
  'device_layout_import',
  'device_bindings_copy',
  'signals_catalogue',
  'joystick_slots',
  'joystick_slots_save',
  'nav_daylight',
  'nav_read',
  'nav_way',
  'nav_live',
  'nav_go',
  'nav_fix',
  'nav_here',
  'nav_forget',
  'settings_backup_overview',
  'settings_backup_list',
  'settings_backup_now',
  'settings_backup_compare',
  'settings_backup_restore',
  'settings_backup_delete',
  'settings_backup_open',
  'settings_backup_pick_folder',
  'settings_backup_forget_folder',
  'settings_backup_joysticks',
  'trade_log_view',
  'trade_log_read_old',
  'trade_log_clear',
  'overlay_obs_info',
  'overlay_obs_add',
  'overlay_obs_forget',
  'game_overlay_status',
  'game_overlay_set',
  'game_overlay_preview',
  'game_overlay_hide',
  'game_overlay_retry',
  'game_overlay_rule',
  'game_overlay_ready',
  'game_overlay_arrange',
  'game_overlay_arrange_stop',
  'game_overlay_arrange_saved',
  'game_overlay_arrange_beat',
  'game_overlay_arrange_save',
  'game_overlay_arrange_end',
  'game_overlay_fov',
  'hotkeys_status',
  'hotkeys_set',
  'hotkeys_configure',
  'packs_list',
  'packs_preview_file',
  'packs_preview_folder',
  'packs_cancel_preview',
  'packs_install',
  'packs_remove_plan',
  'packs_remove',
  'packs_set_kind',
  'packs_start_clean',
  'packs_sound_data',
  'packs_documents',
  'packs_export_options',
  'packs_export',
  'cockpit_layouts_get',
  'cockpit_layouts_save',
  'design_drafts_get',
  'design_draft_answer',
  'design_draft_save',
  'design_picture_answer',
  'design_draft_round',
  'design_draft_go_back',
  'design_draft_comments',
  'design_draft_comment_put',
  'design_draft_comment_reopen',
  'design_draft_comments_delete',
  'design_draft_show',
  'design_draft_hide',
  'design_draft_on_display',
  'refinery_orders_get',
  'refinery_orders_save',
  'timers_get',
  'timers_change',
  'app_switches_get',
  'app_switch_set',
] as const satisfies readonly Command[];

// Compile-time: COMMANDS covers every key of CommandMap.
type _Missing = Exclude<Command, (typeof COMMANDS)[number]>;
const _allListed: _Missing extends never ? true : _Missing = true;
void _allListed;

export interface Transport {
  /** `remote`: LAN view's paired page (lib/remote/transport.ts), read-only views over signed HTTP. */
  readonly kind: 'tauri' | 'mock' | 'remote';
  call<K extends Command>(cmd: K, args: Args<K>): Promise<Result<K>>;
  /** Subscribe to job progress; returns the unsubscribe function. */
  onJob(cb: (p: T.JobProgress) => void): Promise<() => void>;
  /** Subscribe to live telemetry events (status changes and frames); returns the unsubscribe function. */
  onTelemetry(cb: (e: TelemetryEvent) => void): Promise<() => void>;
  /** Subscribe to telemetry status changes made by a window's command (the mock has one window: never). */
  onTelemetryStatus(cb: (e: TelemetryStatusEvent) => void): Promise<() => void>;
  /** Subscribe to alert settings changes made by a window's command (the mock has one window: never). */
  onTelemetryAlerts(cb: (e: TelemetryStatusEvent) => void): Promise<() => void>;
  /** Subscribe to the telemetry display window opening and closing. */
  onTelemetryDisplay(cb: (e: DisplayStatus) => void): Promise<() => void>;
  /** Subscribe to the telemetry relay's connection events; returns the unsubscribe function. */
  onRelay(cb: (e: RelayEvent) => void): Promise<() => void>;
  /** Subscribe to "a join link is waiting" (no payload; fetch it with `relay_pending_link`). */
  onRelayLink(cb: () => void): Promise<() => void>;
  /** The team changed: ask with `relayApi.team()`. */
  onRelayTeam(cb: () => void): Promise<() => void>;
  /** The reconnect question or the leave clock changed: read `relayApi.status()` again. */
  onRelayAsk(cb: () => void): Promise<() => void>;
  /** Subscribe to "an open link arrived" (`starorg-codex://open/...`; also fetch `open_pending_link` on mount). */
  onOpenLink(cb: (l: OpenLink) => void): Promise<() => void>;
  /** Subscribe to "a ship list arrived by link" (no payload; fetch it with `open_pending_fleet_link`). */
  onFleetLink(cb: () => void): Promise<() => void>;
  /** Subscribe to "a plugin link arrived" (no payload; fetch it with `plugin_link_pending`). */
  onPluginLink(cb: () => void): Promise<() => void>;
  /** Subscribe to LAN view's pairing requests and device changes (never in a build without it). */
  onLan(cb: (e: LanEvent) => void): Promise<() => void>;
  /** Subscribe to the Plugins list after a host pass that changed it (the mock: never). */
  onPlugins(cb: (e: PluginList) => void): Promise<() => void>;
  /** Subscribe to a window's save of the cockpit layouts file (the designer's panels, looks and designs). */
  onCockpitLayouts(cb: (e: CockpitLayoutsEvent) => void): Promise<() => void>;
  /** Subscribe to "an assistant's drafts changed, or their switch went off" (no payload; read them again). */
  onDesignDrafts(cb: () => void): Promise<() => void>;
  /** Subscribe to "a draft's comments changed, or an assistant began or stopped waiting". */
  onDesignDraftComments(cb: (e: DesignDraftCommentsEvent) => void): Promise<() => void>;
  /** Subscribe to "a draft came on a display, went off, or has a new round there" (every slot's). */
  onDesignDraftDisplay(cb: (e: DesignDraftDisplayEvent) => void): Promise<() => void>;
  /** Subscribe to "a content pack was added, removed or switched" (no payload). */
  onPacks(cb: () => void): Promise<() => void>;
  /** Subscribe to the game overlay's status, on each change. */
  onGameOverlay(cb: (s: GameOverlayStatus) => void): Promise<() => void>;
  /** The main window: an arrangement to save, and that arranging ended. */
  onGameOverlayArrange(cb: (m: GameOverlayArrangeMessage) => void): Promise<() => void>;
  /** The game overlay's own window: what the app sends its page. */
  onGameOverlayPage(cb: (m: unknown) => void): Promise<() => void>;
  /** The global keys' state changed. */
  onHotkeys(cb: (s: HotkeysStatus) => void): Promise<() => void>;
  /** A global key was pressed whose action this window carries out. */
  onHotkey(cb: (a: HotkeyAction) => void): Promise<() => void>;
  /** The main window: a cockpit's switch needs its question asked here. */
  onAppSwitchAsk(cb: (a: AppSwitchAsk) => void): Promise<() => void>;
  /** Subscribe to "a timer changed in some window" (no payload; read them again). */
  onTimers(cb: () => void): Promise<() => void>;
  /** Subscribe to the hangar and zone timers' alerts as they come due (no stream needed). */
  onTimerAlerts(cb: (a: TelemetryAlert[]) => void): Promise<() => void>;
}

/** Thrown by `call` for every failure, so the UI can switch on `code`. */
export class ContractError extends Error implements T.AppError {
  code: T.ErrorCode;
  detail: string | null;
  constructor(e: T.AppError) {
    super(e.message);
    this.name = 'ContractError';
    this.code = e.code;
    this.detail = e.detail;
  }
}

export function toContractError(e: unknown): ContractError {
  if (e instanceof ContractError) return e;
  if (e && typeof e === 'object' && 'code' in e && 'message' in e) {
    const o = e as Partial<T.AppError>;
    return new ContractError({ code: (o.code as T.ErrorCode) ?? 'internal', message: String(o.message), detail: o.detail ?? null });
  }
  return new ContractError({ code: 'internal', message: typeof e === 'string' ? e : e instanceof Error ? e.message : String(e), detail: null });
}

async function tauriTransport(): Promise<Transport> {
  const { invoke } = await import('@tauri-apps/api/core');
  const { listen } = await import('@tauri-apps/api/event');
  return {
    kind: 'tauri',
    async call(cmd, args) {
      try {
        return await invoke(cmd, args as Record<string, unknown>);
      } catch (e) {
        throw toContractError(e);
      }
    },
    async onJob(cb) {
      return listen<T.JobProgress>(JOB_EVENT, (ev) => cb(ev.payload));
    },
    async onTelemetry(cb) {
      return listen<TelemetryEvent>(TELEMETRY_EVENT, (ev) => cb(ev.payload));
    },
    async onTelemetryStatus(cb) {
      return listen<TelemetryStatusEvent>(TELEMETRY_STATUS_EVENT, (ev) => cb(ev.payload));
    },
    async onTelemetryAlerts(cb) {
      return listen<TelemetryStatusEvent>(TELEMETRY_ALERTS_EVENT, (ev) => cb(ev.payload));
    },
    async onTelemetryDisplay(cb) {
      return listen<DisplayStatus>(DISPLAY_EVENT, (ev) => cb(ev.payload));
    },
    async onRelay(cb) {
      return listen<RelayEvent>(RELAY_EVENT, (ev) => cb(ev.payload));
    },
    async onRelayLink(cb) {
      return listen<null>(RELAY_LINK_EVENT, () => cb());
    },
    async onRelayTeam(cb) {
      return listen<null>(RELAY_TEAM_EVENT, () => cb());
    },
    async onRelayAsk(cb) {
      return listen<null>(RELAY_ASK_EVENT, () => cb());
    },
    async onOpenLink(cb) {
      return listen<OpenLink>(OPEN_LINK_EVENT, (ev) => cb(ev.payload));
    },
    async onFleetLink(cb) {
      return listen<null>(FLEET_LINK_EVENT, () => cb());
    },
    async onPluginLink(cb) {
      return listen<null>(PLUGIN_LINK_EVENT, () => cb());
    },
    async onLan(cb) {
      return listen<LanEvent>(LAN_EVENT, (ev) => cb(ev.payload));
    },
    async onPlugins(cb) {
      return listen<PluginList>(PLUGINS_EVENT, (ev) => cb(ev.payload));
    },
    async onCockpitLayouts(cb) {
      // cockpit.ts `COCKPIT_LAYOUTS_EVENT` (not imported: cockpit.ts imports this module).
      return listen<CockpitLayoutsEvent>('cockpit-layouts', (ev) => cb(ev.payload));
    },
    async onDesignDrafts(cb) {
      // designDrafts.ts `DESIGN_DRAFTS_EVENT` (not imported: designDrafts.ts imports this module).
      return listen<null>('design-drafts', () => cb());
    },
    async onDesignDraftComments(cb) {
      return listen<DesignDraftCommentsEvent>('design-draft-comments', (ev) => cb(ev.payload));
    },
    async onDesignDraftDisplay(cb) {
      return listen<DesignDraftDisplayEvent>('design-draft-display', (ev) => cb(ev.payload));
    },
    async onPacks(cb) {
      // packs.ts `PACKS_EVENT` (not imported: packs.ts imports this module).
      return listen<null>('packs', () => cb());
    },
    async onGameOverlay(cb) {
      // gameOverlay.ts `GAME_OVERLAY_EVENT` (not imported: gameOverlay.ts imports this module).
      return listen<GameOverlayStatus>('game-overlay-status', (ev) => cb(ev.payload));
    },
    async onGameOverlayArrange(cb) {
      return listen<GameOverlayArrangeMessage>('game-overlay-arrange', (ev) => cb(ev.payload));
    },
    async onHotkeys(cb) {
      // hotkeys.ts `HOTKEYS_EVENT` and `HOTKEY_EVENT` (not imported: hotkeys.ts imports this module).
      return listen<HotkeysStatus>('hotkeys-status', (ev) => cb(ev.payload));
    },
    async onHotkey(cb) {
      return listen<HotkeyAction>('hotkey', (ev) => cb(ev.payload));
    },
    async onAppSwitchAsk(cb) {
      // appSwitches.ts `APP_SWITCH_ASK_EVENT` (not imported: appSwitches.ts imports this module).
      return listen<AppSwitchAsk>('app-switch-ask', (ev) => cb(ev.payload));
    },
    async onGameOverlayPage(cb) {
      return listen<unknown>('game-overlay-page', (ev) => cb(ev.payload));
    },
    async onTimers(cb) {
      // timers.ts `TIMERS_EVENT` (not imported: timers.ts imports this module).
      return listen<null>('timers', () => cb());
    },
    async onTimerAlerts(cb) {
      // timers.ts `TIMER_ALERTS_EVENT`.
      return listen<TelemetryAlert[]>('timer-alerts', (ev) => cb(ev.payload));
    },
  };
}

export function inTauri(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

function wantMock(): boolean {
  if (!inTauri()) return true;
  try {
    return new URLSearchParams(window.location.search).get('backend') === 'mock';
  } catch {
    return false;
  }
}

let transport: Promise<Transport> | null = null;

/** The transport for this window, chosen once. */
export function getTransport(): Promise<Transport> {
  transport ??= wantMock() ? import('./mock').then((m) => m.createMockTransport()) : tauriTransport();
  return transport;
}

/** Swap the transport (tests, or a "use mock data" switch). */
export function setTransport(t: Transport): void {
  transport = Promise.resolve(t);
}

export async function call<K extends Command>(cmd: K, args: Args<K>): Promise<Result<K>> {
  const t = await getTransport();
  return t.call(cmd, args);
}

const none = {} as Record<string, never>;

/** One function per command. */
export const api = {
  overview: async () => {
    const o = await call('overview', none);
    if (o.contract !== CONTRACT_VERSION) {
      throw new ContractError({ code: 'internal', message: `App and core disagree on the contract (core ${o.contract}, app ${CONTRACT_VERSION}).`, detail: null });
    }
    return o;
  },
  discoverInstalls: (deep = false) => call('discover_installs', { deep }),
  pickInstallFolder: () => call('pick_install_folder', none),
  planSetup: (req: T.SetupRequest) => call('plan_setup', { req }),
  setup: (req: T.SetupRequest) => call('setup', { req }),
  channelStatus: (req: T.ChannelRef) => call('channel_status', { req }),
  apply: (req: T.ApplyRequest) => call('apply', { req }),
  removeChanges: (req: T.RemoveRequest) => call('remove_changes', { req }),
  undoLastApply: (req: T.ChannelRef) => call('undo_last_apply', { req }),
  restoreBackup: (req: T.RestoreRequest) => call('restore_backup', { req }),
  listBackups: (req: T.ChannelRef) => call('list_backups', { req }),
  backupNow: (req: T.ChannelRef) => call('backup_now', { req }),
  deleteBackup: (req: T.BackupRef) => call('delete_backup', { req }),
  cancelJob: (job: string) => call('cancel_job', { job }),
  noteAutoApply: (req: T.AutoApplyNote) => call('note_auto_apply', { req }),
  buildPreview: (req: T.PreviewRequest) => call('build_preview', { req }),
  /** Extract the channel's game data (and Where to get datasets) so the preview has examples; a job. */
  readGameData: async (target: T.ChannelRef) => {
    const r = await call('read_game_data', { req: { target } });
    // Loaded lazily: the notice reads the app store, which imports this module.
    void import('@/lib/prebuiltNotice').then((m) => m.prebuiltNoticeOnce()).catch(() => {});
    return r;
  },
  profileSchema: () => call('profile_schema', none),
  /** The UEX folder and files the WHERE TO GET shop line reads (metadata only). */
  obtainStatus: () => call('obtain_status', none),
  /** Whether a UEX token is saved (keyring or file); never the token. */
  uexTokenStatus: () => call('uex_token_status', none),
  /** Save the UEX token; null or empty removes it. */
  setUexToken: (token: string | null) => call('set_uex_token', { req: { token } }),
  /** "Fetch now": download both UEX files (network-off unless "Download UEX market prices" is on). */
  fetchUex: () => call('fetch_uex', none),
  dumpersStatus: () => call('dumpers_status', none),
  /** Save the Dumper's Repo sync key; null or empty removes it. */
  setDumpersKey: (key: string | null) => call('set_dumpers_key', { req: { key } }),
  /** "Sync now": upload the owned LIVE blueprints the account is missing. */
  dumpersSync: () => call('dumpers_sync', none),
  /** The Loot screen's list: every loot area or every item that drops in one, summaries only (`state: missing` until the game data is read). */
  wikeloList: (target: T.ChannelRef | null) => call('wikelo_list', { req: { target } }),
  wikeloDetail: (target: T.ChannelRef | null, id: string) => call('wikelo_detail', { req: { target, id } }),
  /** One craft of each listed blueprint down to raw materials, for the Blueprints Plan list (`missing` until the game data is read). */
  blueprintMaterials: (target: T.ChannelRef | null, keys: string[]) => call('blueprint_materials', { req: { target, keys } }),
  lootList: (target: T.ChannelRef | null, view: T.LootView) => call('loot_list', { req: { target, view } }),
  /** One area's items or one item's areas, likeliest first (rough odds per spawned box). */
  lootDetail: (target: T.ChannelRef | null, view: T.LootView, id: string, filter: string | null = null, group_by: T.LootGroupBy | null = null, groups: string[] | null = null, sources: T.LootSource[] | null = null) =>
    call('loot_detail', { req: { target, view, id, filter, group_by, groups, sources } }),
  /** The Shops screen: every UEX item terminal by system and place (`state: missing` without the files). */
  shopInventory: (target: T.ChannelRef | null) => call('shop_inventory', { req: { target } }),
  /** One shop's items by category, linked to records through the channel's cached item data. */
  shopItems: (target: T.ChannelRef | null, terminal: number) => call('shop_items', { req: { target, terminal } }),
  /** Every shop that sells or buys an item: the items a name matches, and one item's shops cheapest first. */
  shopItemSearch: (target: T.ChannelRef | null, query: string, key: string | null = null) => call('shop_item_search', { req: { target, query, key } }),
  /** The Commodities screen: every tradable resource of the channel's build, list rows only (`not-read` until "Read game data"). */
  commodityList: (target: T.ChannelRef | null) => call('commodity_list', { req: { target } }),
  /** One resource in full: forms, quality, volatility, cargo, where mined, UEX kiosk prices. */
  commodityDetail: (target: T.ChannelRef | null, id: string) => call('commodity_detail', { req: { target, id } }),
  /** The Commodities screen's Mining tab: every mineable resource, list rows only (same states as the commodity list). */
  miningList: (target: T.ChannelRef | null) => call('mining_list', { req: { target } }),
  /** One mineral in full: places with quality, rock profile, difficulty and the laser estimate. */
  miningDetail: (target: T.ChannelRef | null, id: string) => call('mining_detail', { req: { target, id } }),
  /** What a scanned signature can be: the rocks, how many, and what they can hold; the closest when nothing adds up. */
  miningScan: (target: T.ChannelRef | null, signature: number) => call('mining_scan', { req: { target, signature } }),
  getProfile: (req: T.ChannelRef) => call('get_profile', { req }),
  presetProfile: (preset: T.Preset) => call('preset_profile', { preset }),
  saveProfile: (req: T.SaveProfileRequest) => call('save_profile', { req }),
  copyProfile: (req: T.CopyProfileRequest) => call('copy_profile', { req }),
  queryStrings: (req: T.StringsQuery) => call('query_strings', { req }),
  readStringGroups: (req: T.ChannelRef) => call('read_string_groups', { req }),
  stringDetail: (req: T.KeyRequest) => call('string_detail', { req }),
  setOverride: (req: T.OverrideRequest) => call('set_override', { req }),
  resetOverride: (req: T.KeyRequest) => call('reset_override', { req }),
  listOverrides: (req: T.ChannelRef) => call('list_overrides', { req }),
  listPatches: (req: T.ChannelRef) => call('list_patches', { req }),
  patchStates: (req: T.ChannelRef) => call('patch_states', { req }),
  setPatchEnabled: (req: T.PatchToggle) => call('set_patch_enabled', { req }),
  patchDetail: (req: T.PatchRef) => call('patch_detail', { req }),
  addUserPatch: (req: T.NewPatch) => call('add_user_patch', { req }),
  importUserPatch: (req: T.ChannelRef) => call('import_user_patch', { req }),
  exportUserPatch: (req: T.PatchRef) => call('export_user_patch', { req }),
  deleteUserPatch: (req: T.PatchRef) => call('delete_user_patch', { req }),
  listPatchRepos: () => call('list_patch_repos', none),
  setPatchRepoEnabled: (req: T.RepoEnableRequest) => call('set_patch_repo_enabled', { req }),
  checkPatchRepos: (req: T.RepoCheckRequest) => call('check_patch_repos', { req }),
  previewPatchRepo: (req: T.RepoUrlRequest) => call('preview_patch_repo', { req }),
  cancelPatchRepoPreview: (req: T.RepoKeyRequest) => call('cancel_patch_repo_preview', { req }),
  addPatchRepo: (req: T.RepoCommitRequest) => call('add_patch_repo', { req }),
  reviewPatchRepo: (req: T.RepoKeyRequest) => call('review_patch_repo', { req }),
  acceptPatchRepo: (req: T.RepoCommitRequest) => call('accept_patch_repo', { req }),
  setPatchRepoToken: (req: T.RepoTokenRequest) => call('set_patch_repo_token', { req }),
  testPatchRepoToken: (req: T.RepoTokenRequest) => call('test_patch_repo_token', { req }),
  removePatchRepo: (req: T.RepoKeyRequest) => call('remove_patch_repo', { req }),
  copyPatchToOwn: (req: T.PatchRef) => call('copy_patch_to_own', { req }),
  activity: (limit = 200) => call('activity', { limit }),
  getSettings: () => call('get_settings', none),
  saveSettings: (req: T.Settings) => call('save_settings', { req }),
  listCharacters: (req: T.ChannelRef) => call('list_characters', { req }),
  setActiveCharacter: (req: T.SetActiveCharacter) => call('set_active_character', { req }),
  ownedBlueprints: (req: T.CharacterRequest) => call('owned_blueprints', { req }),
  blueprintFinder: (req: T.BlueprintFinderRequest) => call('blueprint_finder', { req }),
  importSmartCitizen: (req: T.ImportRequest) => call('import_smart_citizen', { req }),
  rescanLogs: (req: T.RescanRequest) => call('rescan_logs', { req }),
  forgetCharacter: (req: T.CharacterRequest) => call('forget_character', { req }),
  resetCharacter: (req: T.ResetCharacterRequest) => call('reset_character', { req }),
  setBlueprintOwned: (req: T.SetBlueprintOwnedRequest) => call('set_blueprint_owned', { req }),
  fleetView: (req: T.FleetViewRequest) => call('fleet_view', { req }),
  fleetImport: (req: T.FleetImportRequest) => call('fleet_import', { req }),
  fleetMatch: (req: T.FleetMatchRequest) => call('fleet_match', { req }),
  saveShipNames: (req: T.SaveShipNamesRequest) => call('save_ship_names', { req }),
  fleetClear: (req: T.ChannelRef) => call('fleet_clear', { req }),
  starorgStatus: (channel: string) => call('starorg_status', { channel }),
  /** Opens the system browser and waits for it (or starorgCancelLogin). */
  starorgLogin: (channel: string) => call('starorg_login', { channel }),
  starorgCancelLogin: () => call('starorg_cancel_login', none),
  starorgLogout: (channel: string) => call('starorg_logout', { channel }),
  setStarorgGuild: (req: T.StarOrgGuildRequest) => call('set_starorg_guild', { req }),
  setSyncCharacters: (req: T.SyncCharactersRequest) => call('set_sync_characters', { req }),
  starorgPull: (req: T.StarOrgPullRequest) => call('starorg_pull', { req }),
  starorgPush: (channel: string) => call('starorg_push', { channel }),
  starorgSync: (channel: string) => call('starorg_sync', { channel }),
  hooksStatus: () => call('hooks_status', none),
  hooksInstall: () => call('hooks_install', none),
  hooksUninstall: () => call('hooks_uninstall', none),
  doctor: () => call('doctor', none),
  exportDiagnostics: () => call('export_diagnostics', none),
  /** Native save dialog (Tauri only); the path comes back for display, null = cancelled. */
  saveDiagnostics: () => call('save_diagnostics', none),
  updateStatus: () => call('update_status', none),
  /** force=false: the start-up check (switch on, at most once per 24 h); true: "Check now". */
  checkForUpdates: (force: boolean) => call('check_for_updates', { req: { force } }),
  setUpdatePrefs: (req: T.UpdatePrefs) => call('set_update_prefs', { req }),
  /** "Skip this version"; '' clears it. */
  skipUpdate: (version: string) => call('skip_update', { version }),
  /** Opens the release page in the system browser (Rust side, github.com only). */
  openReleasePage: () => call('open_release_page', none),
  installUpdate: () => call('install_update', none),
  /** Support / Buy me a coffee in the system browser. An allowlist: the URLs live in Rust. */
  openLink: (link: T.ExternalLink) => call('open_link', { link }),
  openLab: (req: T.LabRequest) => call('open_lab', { req }),
  /** The Lab page of an item; `null` when it has none or the game data was not read. Reads nothing. */
  labItem: (req: T.LabItemRequest) => call('lab_item', { req }),
  /** Ctrl+K: ships, missions, blueprints and items by name, from cached data only. */
  paletteSearch: (req: T.PaletteSearchRequest) => call('palette_search', { req }),
  /** Home's "What changed this patch": own ships and blueprints against the build read before. Cached data only. */
  patchNews: (req: T.ChannelRef) => call('patch_news', { req }),
  /** Experimental local MCP server: off at every start, 127.0.0.1 only. */
  mcpStatus: () => call('mcp_status', none),
  setMcpEnabled: (enabled: boolean) => call('set_mcp_enabled', { req: { enabled } }),
  /** Let an assistant read the cockpit designs and hand in drafts (saved, off by default). */
  setMcpDesignDrafts: (enabled: boolean) => call('set_mcp_design_drafts', { req: { enabled } }),
  /** Memory limit of the Developer mode and MCP workers (Settings > Advanced). */
  memoryStatus: () => call('memory_status', none),
  /** null resets to the default. */
  setMemoryLimit: (gb: number | null) => call('set_memory_limit', { req: { gb } }),
  /** Settings > Storage and help: sizes per area and the cache folder's cap. */
  storageStatus: () => call('storage_status', none),
  /** "Measure again": walks the folders now instead of the sizes kept from earlier. */
  storageMeasure: () => call('storage_measure', none),
  /** "Clear asset cache"; `busy` while an asset job runs. */
  storageClearAssets: () => call('storage_clear_assets', none),
  /** "Clean up old game data caches", before it runs: what it would remove. */
  storageOldCaches: () => call('storage_old_caches', none),
  /** "Clean up old game data caches": remove the confirmed folders that are still old (written to Activity). */
  storageCleanOldCaches: (req: T.CleanOldCachesRequest) => call('storage_clean_old_caches', { req }),
  /** Settings > Look and window: the tray switches and whether this desktop has a tray. */
  windowSettings: () => call('window_settings', none),
  setWindowSettings: (req: T.WindowSettingsRequest) => call('set_window_settings', { req }),
  autostartStatus: () => call('autostart_status', none),
  setAutostart: (on: boolean) => call('set_autostart', { req: { on } }),
  onJob: async (cb: (p: T.JobProgress) => void) => (await getTransport()).onJob(cb),
  /** Live telemetry events of the running stream (Settings > Advanced > Experimental). */
  onTelemetry: async (cb: (e: TelemetryEvent) => void) => (await getTransport()).onTelemetry(cb),
  /** A window's command changed the telemetry status (another window reads it again). */
  onTelemetryStatus: async (cb: (e: TelemetryStatusEvent) => void) => (await getTransport()).onTelemetryStatus(cb),
  /** A window's command changed the alert settings (configure, mute, a deleted sound): read them again. */
  onTelemetryAlerts: async (cb: (e: TelemetryStatusEvent) => void) => (await getTransport()).onTelemetryAlerts(cb),
  /** The telemetry display window opened or closed (the Live page's button). */
  onTelemetryDisplay: async (cb: (e: DisplayStatus) => void) => (await getTransport()).onTelemetryDisplay(cb),
  /** The telemetry relay's connection (Settings > Add-ons > Live telemetry > Share with a relay). */
  onRelay: async (cb: (e: RelayEvent) => void) => (await getTransport()).onRelay(cb),
  /** A `starorg-codex://relay/join` link reached the app: fetch it with `relayApi.pendingLink()`. */
  onRelayLink: async (cb: () => void) => (await getTransport()).onRelayLink(cb),
  onRelayTeam: async (cb: () => void) => (await getTransport()).onRelayTeam(cb),
  /** The reconnect question or the leave clock changed (relay-ask): read the status again. */
  onRelayAsk: async (cb: () => void) => (await getTransport()).onRelayAsk(cb),
  /** A `starorg-codex://open/<screen>?q=` link reached the app (also fetch `openApi.pendingLink()` on mount). */
  onOpenLink: async (cb: (l: OpenLink) => void) => (await getTransport()).onOpenLink(cb),
  /** A `starorg-codex://fleet/import` link reached the app: fetch it with `openApi.pendingFleetLink()`. */
  onFleetLink: async (cb: () => void) => (await getTransport()).onFleetLink(cb),
  /** A `starorg-codex://plugin/...` link reached the app: fetch it with `pluginLinksApi.pending()`. */
  onPluginLink: async (cb: () => void) => (await getTransport()).onPluginLink(cb),
  /** LAN view: a device asks to pair, or the device list changed (read `lanApi.status()` again). */
  onLan: async (cb: (e: LanEvent) => void) => (await getTransport()).onLan(cb),
  onCockpitLayouts: async (cb: (e: CockpitLayoutsEvent) => void) => (await getTransport()).onCockpitLayouts(cb),
  /** An assistant's drafts changed, or their switch went off. */
  onDesignDrafts: async (cb: () => void) => (await getTransport()).onDesignDrafts(cb),
  /** A draft's comments changed, or an assistant began or stopped waiting. */
  onDesignDraftComments: async (cb: (e: DesignDraftCommentsEvent) => void) => (await getTransport()).onDesignDraftComments(cb),
  /** A draft came on a display, went off, or has a new round there (every slot's). */
  onDesignDraftDisplay: async (cb: (e: DesignDraftDisplayEvent) => void) => (await getTransport()).onDesignDraftDisplay(cb),
  /** A content pack was added, removed or switched (the designer reads the pack items again). */
  onPacks: async (cb: () => void) => (await getTransport()).onPacks(cb),
  /** A timer changed in some window (the Timers page reads them again). */
  onTimers: async (cb: () => void) => (await getTransport()).onTimers(cb),
  /** A hangar, countdown or vault alert came due (the alerts store plays it). */
  onTimerAlerts: async (cb: (a: TelemetryAlert[]) => void) => (await getTransport()).onTimerAlerts(cb),
};
