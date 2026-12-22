/**
 * Type-checks samples.gen.json (real output of the Rust mock, written by
 * `UPDATE_CONTRACT_SAMPLES=1 cargo test -p starorg-codex-app`) against the TS mirror.
 * `npm run check` fails when a field is missing, renamed, of another JSON type, or extra.
 * String-union values are checked by the Rust test `ts_unions_list_every_variant`.
 */
import samples from './samples.gen.json';
import type * as T from './types';

interface Samples {
  contract: number;
  job_event: string;
  error: T.AppError;
  overview_first_run: T.Overview;
  overview: T.Overview;
  discover_installs: T.InstallSummary[];
  pick_install_folder: T.InstallSummary | null;
  plan_setup: T.SetupPlan;
  setup: T.SetupResult;
  channel_status: T.ChannelSummary;
  apply: T.ApplyReport;
  job_progress: T.JobProgress;
  list_backups: T.BackupList;
  backup_now: T.BackupView;
  remove_changes: T.ApplyReport;
  profile_schema: T.ProfileSchema;
  obtain_status: T.ObtainStatus;
  uex_token_status: T.UexTokenStatus;
  set_uex_token: T.UexTokenStatus;
  fetch_uex: T.ObtainStatus;
  loot_list_missing: T.LootList;
  loot_list: T.LootList;
  loot_detail: T.LootDetail;
  loot_detail_item: T.LootDetail;
  loot_detail_gear: T.LootDetail;
  loot_detail_body: T.LootDetail;
  wikelo_list_missing: T.WikeloList;
  wikelo_list: T.WikeloList;
  wikelo_detail: T.WikeloDetail;
  blueprint_materials_missing: T.BlueprintMaterials;
  blueprint_materials: T.BlueprintMaterials;
  shop_inventory: T.ShopDirectory;
  shop_inventory_missing: T.ShopDirectory;
  shop_inventory_linked: T.ShopDirectory;
  shop_items: T.ShopItems;
  shop_items_all: T.ShopItems[];
  shop_items_all_linked: T.ShopItems[];
  shop_item_search: T.ShopItemSearch;
  shop_item_search_missing: T.ShopItemSearch;
  shop_item_catalogue: { item: T.ShopItemMatch; offers: T.ShopItemOffer[] }[];
  shop_item_catalogue_linked: { item: T.ShopItemMatch; offers: T.ShopItemOffer[] }[];
  mining_list_not_read: T.MiningDirectory;
  mining_list: T.MiningDirectory;
  mining_detail: T.MiningInfo;
  mining_details_all: T.MineralDetail[];
  commodity_list_not_read: T.CommodityDirectory;
  commodity_list: T.CommodityDirectory;
  commodity_list_priced: T.CommodityDirectory;
  commodity_detail: T.CommodityInfo;
  commodity_details_all: T.CommodityDetail[];
  commodity_details_all_priced: T.CommodityDetail[];
  list_overrides: T.OverrideEntry[];
  add_user_patch: T.PatchView;
  export_user_patch: T.PatchExport;
  build_preview: T.PreviewItem[];
  read_game_data: T.ChannelSummary;
  get_profile: T.Profile;
  query_strings: T.StringsPage;
  query_strings_by_size: T.StringsPage;
  query_strings_by_owner: T.StringsPage;
  read_string_groups: T.GroupState;
  string_detail: T.StringDetail;
  set_override: T.OverrideResult;
  set_override_rejected: T.OverrideResult;
  list_patches: T.PatchView[];
  list_patches_with_repos: T.PatchView[];
  list_patch_repos: T.PatchReposView;
  review_patch_repo: T.RepoReview;
  preview_patch_repo: T.RepoReview;
  add_patch_repo: T.PatchReposView;
  copy_patch_to_own: T.PatchView;
  activity: T.LogEntry[];
  blueprint_finder: T.BlueprintFinder;
  blueprint_finder_live: T.BlueprintFinder;
  get_settings: T.Settings;
  list_characters: T.CharactersView;
  owned_blueprints: T.OwnedBlueprint[];
  import_smart_citizen: T.ImportReport;
  rescan_logs: T.RescanReport;
  reset_character: T.ResetReport;
  starorg_status: T.StarOrgStatus;
  starorg_pull: T.SyncReport;
  starorg_push: T.SyncReport;
  starorg_sync: T.SyncRun;
  set_starorg_guild: T.StarOrgStatus;
  patch_detail: T.PatchDetail;
  export_diagnostics: T.Diagnostics;
  save_diagnostics: string | null;
  hooks_status: T.HooksStatus;
  doctor: T.DoctorReport;
  fleet_view: T.FleetView;
  fleet_import: T.FleetImportReport;
  fleet_import_applied: T.FleetImportReport;
  fleet_match: T.FleetView;
  save_ship_names: T.FleetView;
  fleet_clear: T.FleetView;
  update_status: T.UpdateStatus;
  check_for_updates: T.UpdateStatus;
  check_for_updates_failed: T.UpdateStatus;
  check_for_updates_store: T.UpdateStatus;
  dev_status: T.DevStatus;
  dev_open: T.DevStatus;
  dev_types: T.TypeCount[];
  dev_tree: T.TreePage;
  dev_tree_type: T.TreePage;
  dev_tree_path: T.TreePage;
  dev_tree_folder: T.TreePage;
  dev_tree_sections: T.TreePage;
  dev_tree_section: T.TreePage;
  dev_tree_models: T.TreePage;
  dev_tree_folded: T.TreePage;
  dev_list_folded: T.ListPage;
  dev_list: T.ListPage;
  dev_list_node: T.ListPage;
  dev_list_query: T.ListPage;
  dev_list_grouped: T.ListPage;
  dev_list_typo: T.ListPage;
  dev_list_abbrev: T.ListPage;
  dev_list_filters: T.ListPage;
  dev_list_changed: T.ListPage;
  dev_owner: T.SearchHit[];
  dev_compare: T.DevCompare | null;
  dev_compare_clear: T.DevCompare | null;
  dev_status_compared: T.DevStatus;
  dev_search: T.SearchPage;
  dev_search_guid: T.SearchPage;
  dev_search_type: T.SearchPage;
  dev_record: T.RecordView;
  dev_record_cut: T.RecordView;
  dev_record_pointer: T.RecordView;
  dev_record_combat_ship: T.Combat | null;
  dev_record_combat_weapon: T.Combat | null;
  dev_record_combat_missile: T.Combat | null;
  dev_record_combat_none: T.Combat | null;
  dev_record_sources_loot: T.RecordSources;
  dev_record_sources_ore: T.RecordSources;
  dev_record_sources_none: T.RecordSources;
  dev_export_record: T.DevExportResult;
  dev_export_type: T.DevExportResult;
  dev_sources: T.DevSource[];
  dev_add_source: T.DevSource[];
  dev_dataset: T.DatasetInfo;
  dev_table: T.TableInfo;
  dev_table_kv: T.TableInfo;
  dev_rows: T.RowsPage;
  dev_rows_filtered: T.RowsPage;
  dev_rows_group: T.RowsPage;
  dev_table_weapons: T.TableInfo;
  dev_groups: T.GroupPage;
  dev_groups_open: T.GroupPage;
  dev_row: T.DevRowDetail;
  dev_row_loc: T.DevRowDetail;
  dev_diff: T.DevDiffSummary;
  dev_diff_summary: T.DevDiffSummary;
  dev_diff_records: T.DevDiffRecords;
  dev_diff_records_added: T.DevDiffRecords;
  dev_diff_records_group: T.DevDiffRecords;
  dev_diff_groups: T.GroupPage;
  dev_diff_groups_open: T.GroupPage;
  dev_diff_record: T.DevFieldDiff;
  dev_rows_readable: T.RowsPage;
  dev_diff_records_query: T.DevDiffRecords;
  dev_diff_record_ship: T.DevFieldDiff;
  dev_diff_search: T.DevDiffSearch;
  dev_close: T.DevStatus;
  dev_dump_releases_off: T.DumpReleases;
  dev_dump_releases: T.DumpReleases;
  dev_download_dump: T.DevSource[];
  dev_dump_releases_cached: T.DumpReleases;
  asset_cache_clear: T.AssetCacheStatus;
  asset_cache_move: T.AssetCacheStatus;
  asset_cache_pick: T.AssetCacheStatus;
  asset_cache_reset: T.AssetCacheStatus;
  asset_cache_status: T.AssetCacheStatus;
  asset_close: T.AssetStatus;
  asset_export_model: T.AssetExportResult;
  asset_export_model_cached: T.AssetExportResult;
  asset_export_model_full: T.AssetExportResult;
  asset_export_sounds: T.AssetExportResult;
  asset_extract: T.AssetExportResult;
  asset_model_info: T.AssetModelInfo;
  asset_model_paints: T.ModelPaints;
  asset_export_model_paint: T.AssetExportResult;
  asset_export_model_print: T.AssetExportResult;
  print_options_default: T.PrintOptions;
  print_options_example: T.PrintOptions;
  print_scale_modes: T.ScaleMode[];
  asset_model_info_known: T.AssetModelInfo;
  asset_model_view: T.AssetModelView;
  asset_model_view_cached: T.AssetModelView;
  asset_model_view_item: T.AssetModelView;
  asset_list: T.DirPage;
  asset_list_data: T.DirPage;
  asset_list_page: T.DirPage;
  asset_preview: T.AssetPreview;
  asset_preview_audio: T.AssetPreview;
  asset_preview_cached: T.AssetPreview;
  asset_preview_cryxml: T.AssetPreview;
  asset_preview_none: T.AssetPreview;
  asset_preview_text: T.AssetPreview;
  asset_search: T.FileSearch;
  asset_sound: T.AssetAudio;
  asset_sound_cached: T.AssetAudio;
  asset_sounds: T.RecordSounds;
  asset_sounds_item: T.RecordSounds;
  asset_sounds_none: T.RecordSounds;
  asset_sound_search: T.TriggerSearch;
  asset_sound_search_words: T.TriggerSearch;
  asset_trigger: T.TriggerInfo;
  asset_status: T.AssetStatus;
  asset_status_open: T.AssetStatus;
  mcp_status: T.McpStatus;
  set_mcp_enabled: T.McpStatus;
  memory_status: T.MemoryStatus;
  set_memory_limit: T.MemoryStatus;
  storage_status: T.StorageStatus;
  storage_clear_assets: T.StorageStatus;
  window_settings: T.WindowSettings;
  set_window_settings: T.WindowSettings;
  open_link: null;
  telemetry_event: string;
  telemetry_status: T.TelemetryStatus;
  telemetry_configure: T.TelemetryConfigureResult;
  telemetry_start: T.TelemetryStatus;
  telemetry_stop: T.TelemetryStatus;
  telemetry_actions: T.TelemetryActions;
  telemetry_trigger: T.TelemetryTriggerResult;
  telemetry_trigger_refused: T.TelemetryTriggerResult;
  telemetry_event_status: T.TelemetryEvent;
  telemetry_event_frame: T.TelemetryEvent;
  telemetry_event_replay: T.TelemetryEvent;
  telemetry_history: T.TelemetryHistory;
  telemetry_record: T.TelemetryStatus;
  telemetry_passphrase: T.TelemetryStatus;
  telemetry_no_passphrase_yet: T.TelemetryStatus;
  telemetry_passphrase_remember: T.TelemetryStatus;
  telemetry_passphrase_forget: T.TelemetryStatus;
  telemetry_port_notice: T.TelemetryStatus;
  telemetry_port_choice: T.TelemetryStatus;
  telemetry_recordings: T.TelemetryRecordings;
  telemetry_recording_delete: T.TelemetryRecordings;
  telemetry_replay_start: T.TelemetryStatus;
  telemetry_replay_control: T.TelemetryStatus;
  telemetry_event_alert: T.TelemetryEvent;
  telemetry_alerts: T.TelemetryAlerts;
  telemetry_alerts_configure: T.TelemetryAlerts;
  telemetry_alerts_mute: T.TelemetryAlerts;
  telemetry_alert_test: T.TelemetryAlert;
  telemetry_alert_test_event: T.TelemetryAlert;
  telemetry_sounds: T.TelemetrySoundLibrary;
  telemetry_sound_import: T.TelemetrySoundLibrary;
  telemetry_sound_rename: T.TelemetrySoundLibrary;
  telemetry_sound_data: T.TelemetrySoundData;
  telemetry_gamelog: T.GameLogView | null;
  telemetry_people_clear: T.GameLogView | null;
  telemetry_sessions: T.TelemetrySessions;
  telemetry_sessions_clear: T.TelemetrySessions;
  telemetry_usage: T.TelemetryUsage;
  telemetry_missions: T.MissionsView | null;
  telemetry_missions_joined: T.MissionsView | null;
  telemetry_mission_history: T.TelemetryMissionHistory;
  telemetry_mission_history_clear: T.TelemetryMissionHistory;
  telemetry_mission_cooldowns: T.MissionCooldowns | null;
  telemetry_control_states: T.TelemetryControlStates;
  telemetry_bridge_status: T.TelemetryBridgeStatus;
  telemetry_bridge_configure: T.TelemetryBridgeStatus;
  telemetry_bridge_triggers: T.TelemetryBridgeStatus;
  telemetry_event_gamelog: T.TelemetryEvent;
  relay_event: string;
  relay_status: T.RelayStatus;
  relay_status_sharing: T.RelayStatus;
  relay_status_unavailable: T.RelayStatus;
  set_relay_settings: T.RelayStatus;
  relay_sign_in: T.RelayStatus;
  relay_cancel_sign_in: T.RelayStatus;
  relay_paste_token: T.RelayStatus;
  relay_sign_out: T.RelayStatus;
  relay_retry: T.RelayStatus;
  relay_parse_link: T.RelayLinkCheck;
  relay_parse_link_refused: T.RelayLinkCheck;
  relay_accept_join: T.RelayStatus;
  relay_event_connected: T.RelayEvent;
  relay_event_unreachable: T.RelayEvent;
  relay_link_event: string;
  relay_pending_link: T.RelayPendingLink | null;
  relay_pending_link_none: T.RelayPendingLink | null;
  relay_dismiss_link: null;
  lan_event: string;
  lan_status: T.LanStatus;
  lan_status_unavailable: T.LanStatus;
  lan_status_port_in_use: T.LanStatus;
  lan_status_not_private: T.LanStatus;
  lan_status_manual: T.LanStatus;
  lan_status_pair_expired: T.LanStatus;
  lan_event_request: T.LanEvent;
  lan_pair_qr: T.LanPairQr;
  lan_pair_qr_closed: T.LanPairQr | null;
}

/** String unions become `string` (JSON imports infer `string`), structure stays. */
type Widen<X> = X extends string
  ? string
  : X extends number
    ? number
    : X extends boolean
      ? boolean
      : X extends null
        ? null
        : X extends readonly (infer U)[]
          ? Widen<U>[]
          : X extends object
            ? { [K in keyof X]: Widen<X[K]> }
            : X;

type KeysOf<B> = B extends unknown ? keyof B : never;
type At<B, K extends PropertyKey> = B extends unknown ? (K extends keyof B ? B[K] : never) : never;

/** Rejects keys that exist in the JSON but not in the TS type (a field Rust added). */
type NoExtra<A, B> = A extends readonly (infer U)[]
  ? NoExtra<U, B extends readonly (infer V)[] ? V : never>[]
  : A extends object
    ? [Exclude<keyof A, KeysOf<B>>] extends [never]
      ? { [K in keyof A]: NoExtra<A[K], At<B, K>> }
      : { __extra_fields_not_in_types_ts: Exclude<keyof A, KeysOf<B>> }
    : A;

export const checkedSamples: Widen<Samples> = samples;
export const noExtraFields: NoExtra<typeof samples, Samples> = samples;
