/**
 * Live telemetry (experimental): types mirrored from app/src-tauri/src/contract/telemetry.rs
 * (and the starorg-telemetry shapes it re-exports) plus the client calls. Re-exported by
 * types.ts. The app reads Star Citizen's own local service on 127.0.0.1 only, and only while
 * the user has turned it on (Settings > Advanced > Experimental); it is offered for 5.0+ builds only.
 */
import { call } from './client';
import type { ChannelRef, TokenStoreKind } from './types';
import type { DisplayFrame, DisplayMode, DisplaySlot } from '../display';
export type { DisplayFrame, DisplayMode };

/** Event name of `TelemetryEvent`. */
export const TELEMETRY_EVENT = 'telemetry';
/**
 * Event name of a status change made by one window's command (start, stop, release, replay,
 * configure, record): the other windows read the status again (`TELEMETRY_STATUS_EVENT` in
 * contract/telemetry.rs).
 */
export const TELEMETRY_STATUS_EVENT = 'telemetry-status';

/**
 * Event name of a change of the alert settings made by one window's command (configure, mute, a
 * deleted sound): the other windows read them again, so who plays and Mute agree at once
 * (`TELEMETRY_ALERTS_EVENT` in contract/telemetry.rs; payload `TelemetryStatusEvent`).
 */
export const TELEMETRY_ALERTS_EVENT = 'telemetry-alerts';

/** `TELEMETRY_STATUS_EVENT`'s payload: the label of the window whose command changed it. */
export interface TelemetryStatusEvent {
  from: string;
}

/**
 * `telemetry_display_open`: the telemetry display window's last state, as it saved it
 * (display.rs `DisplayOpenRequest`). Size in logical px, position in physical px (null where
 * the OS gives none, as on Wayland).
 */
export interface DisplayOpenRequest {
  width: number | null;
  height: number | null;
  x: number | null;
  y: number | null;
  fullscreen: boolean;
  monitor: string | null;
  /** Its frame (display.rs `frame_for` decides when null: saved size borderless, nothing windowed). */
  frame?: DisplayFrame | null;
  /** The monitor chosen by name and place (display.rs `MonitorAt`); it wins over `monitor`. */
  on?: { name: string | null; x: number; y: number } | null;
}

/** `telemetry_display_mode`: the mode wanted, and the display's saved state (a reopen while fullscreen opens at that size). */
export interface DisplayModeRequest {
  mode: DisplayMode;
  saved: DisplayOpenRequest;
}

/** One monitor (display.rs `DisplayMonitor`): rectangle in physical px, its scale factor. */
export interface DisplayMonitor {
  /** What saved places are matched by: on Linux the model, on Windows a device path (never shown: display.ts `monitorName`); null when it has none. */
  name: string | null;
  /** What the player reads (monitor_models.rs); null when nothing names it. */
  model?: string | null;
  x: number;
  y: number;
  width: number;
  height: number;
  scale: number;
  /** The desktop's main one (main_monitor.rs). */
  primary: boolean;
  /** The pixels it really has: under Wayland `width` and `height` are GTK's, by a scale rounded up. */
  pixel_width: number;
  pixel_height: number;
}

/** `telemetry_display_monitors` (display.rs `DisplayMonitors`): `can_place` false under Wayland, where the desktop places windows. */
export interface DisplayMonitors {
  monitors: DisplayMonitor[];
  can_place: boolean;
}

/** One open display (`telemetry_display_windows`; display.rs `DisplayWindow`): its mode and the monitor it is on. */
export interface DisplayWindow {
  slot: DisplaySlot;
  mode: DisplayMode;
  /** Null when the system does not say. */
  monitor: DisplayMonitor | null;
}

/** Whether one display is open (also the `telemetry-display` event's payload), and its mode while open. */
export interface DisplayStatus {
  slot: DisplaySlot;
  open: boolean;
  /** Null while closed. */
  mode: DisplayMode | null;
}

export interface TelemetrySettings {
  enabled: boolean;
  /** telemetry_port: a dial candidate (the game's own Game.log line wins), 1024-65535. */
  port: number;
  /** The "Metrics + actions" choice; counts only with `enabled` on. */
  triggers: boolean;
  /** "Record sessions" (its own switch, `telemetry_record`); counts only with `enabled` on. */
  record: boolean;
  /** "Read Game.log events" (its own switch, off by default); counts only with `enabled` on. */
  gamelog: boolean;
  /** "People": keep the handles Game.log names, memory only; counts only with `gamelog` on. */
  people: boolean;
  /** "Shard history": keep the shards joined in the data folder, read logbackups in; counts only with `gamelog` on. */
  sessions: boolean;
  /** "Missions": follow the contracts Game.log names (`telemetry_missions`); the ended ones go to the mission history file (`telemetry_mission_history`). Counts only with `gamelog` on. */
  missions: boolean;
}

export type CvarState = 'no-file' | 'missing' | 'set' | 'other';

export interface TelemetryCfgLine {
  line: string;
  state: CvarState;
  value: string | null;
}

export interface TelemetryChannel {
  install: string;
  channel: string;
  game_version: string | null;
  offered: boolean;
  /** Why not offered. */
  reason: string | null;
  user_cfg: string;
  telemetry_line: TelemetryCfgLine;
  triggers_line: TelemetryCfgLine;
  /** `server.game.telemetry.debug.displayinfo = 1`: written with the telemetry line, never over the user's own value. */
  displayinfo_line: TelemetryCfgLine;
  exe_found: boolean;
}

export interface TelemetrySchemaInfo {
  key: string;
  /** cache | extracted | synthetic */
  origin: string;
  files: number;
}

export type HelpOs = 'windows' | 'linux';

export type LinkState = 'disabled' | 'no_schema' | 'connecting' | 'connected' | 'game_not_running' | 'passphrase_refused' | 'no_passphrase_yet' | 'unreachable';

export type LinkStatus =
  | { state: 'disabled' }
  | { state: 'no_schema'; reason: string }
  | { state: 'connecting' }
  | { state: 'connected' }
  | { state: 'game_not_running' }
  /** The game answered and refused every passphrase tried (so it runs). `tried`: source names only ("typed", "remembered on this PC", "USER.cfg", "game profile"). */
  | { state: 'passphrase_refused'; tried: string[] }
  /** The game answered that it has not made its passphrase yet (so it runs). */
  | { state: 'no_passphrase_yet' }
  | { state: 'unreachable'; reason: string };

export interface TelemetryStatus {
  settings: TelemetrySettings;
  channels: TelemetryChannel[];
  help_os: HelpOs;
  /** The optional "fix the port" note (launcher variables); not a requirement. */
  env_help: string;
  /** The address being dialled, else 127.0.0.1:2942. Always loopback. */
  endpoint: string;
  /** How the running game stream finds the game (null: no game stream). */
  discovery: TelemetryDiscovery | null;
  link: LinkStatus;
  streaming: ChannelRef | null;
  session: number;
  schema: TelemetrySchemaInfo | null;
  ui_hz: number;
  dangerous: string[];
  /** Frames from the synthetic generator (mock backend). */
  mock: boolean;
  /** A recording plays instead of the game (the "Replay" mode). */
  replay: TelemetryReplayState | null;
  /** The recording being written now. */
  recording: string | null;
  /** Why the last recording could not start or stopped early. */
  record_error: string | null;
  /** "Remember passphrase on this PC" (opt-in; never a value). */
  passphrase_memory: TelemetryPassphraseMemory;
  /** "Keep <Settings port>" was answered for this log port (null: not chosen). */
  port_kept_over: number | null;
}

/** "Remember passphrase on this PC": a typed passphrase kept in the OS keyring (or a private file in the app's folder when there is none). Never a value. */
export interface TelemetryPassphraseMemory {
  remember: boolean;
  /** A passphrase is remembered for at least one channel. */
  saved: boolean;
  /** Where (null: nothing saved). */
  store: TokenStoreKind | null;
}

/** The game's log names a port other than the one chosen in Settings: the page asks which. */
export interface TelemetryPortNotice {
  log_port: number;
  settings_port: number;
}

/** `use_log`: save the log's port to Settings. `keep_settings`: keep the Settings port over the log while it names this port. */
export type TelemetryPortChoice = 'use_log' | 'keep_settings';

export interface TelemetryPortChoiceRequest {
  choice: TelemetryPortChoice;
  /** The log port the notice showed. */
  log_port: number;
}

/** How the running game stream finds the game. Never a passphrase value. */
export interface TelemetryDiscovery {
  /** 127.0.0.1:<port> being dialled (null before the first attempt). */
  dialling: string | null;
  /** Where it came from in plain words ("from the game's log", "the game's default"...). */
  dialling_from: string | null;
  /** One plain line about GRPC_CLIENT_SERVER_PORT. */
  launcher_var: string;
  /** GRPC_CLIENT_SERVER_EXTERNAL is on somewhere. */
  external_warning: string | null;
  /** What the current Game.log says that needs acting on. */
  notes: string[];
  /** The passphrase sources the last refusal tried, by name (null: none since the last connection). */
  refused_tried: string[] | null;
  /** Sources holding a passphrase that cannot be sent ("USER.cfg: <reason>"). */
  unusable: string[];
  /** A typed passphrase is held for this channel (memory only). */
  typed: boolean;
  /** The source whose passphrase the game took on the last connection, by name ("game profile", "USER.cfg", "typed", "remembered on this PC", "none needed"); null: not connected since a refusal. */
  worked_with: string | null;
  /** A passphrase remembered on this PC is held for this channel (never its value). */
  remembered: boolean;
  /** The game's log names a port other than the one chosen in Settings, unanswered (until then the log's port is dialled). */
  port_notice: TelemetryPortNotice | null;
}

export interface TelemetryReplayState {
  /** The recording's file name. */
  name: string;
  /** Unix ms of its first frame. */
  start_ms: number;
  position_ms: number;
  duration_ms: number;
  playing: boolean;
  /** 0.25-16. */
  speed: number;
  /** At the last frame; Play starts over. */
  ended: boolean;
}

/** The graphs' series, one value a second (null: not sent then). Health 0-100, oxygen and the ship's fractions 0-1, speed and vertical speed m/s, heart rate bpm, body temperature °C. */
export interface TelemetrySeries {
  speed: (number | null)[];
  g: (number | null)[];
  hydrogen_fuel: (number | null)[];
  quantum_fuel: (number | null)[];
  hull: (number | null)[];
  shield: (number | null)[];
  health: (number | null)[];
  oxygen: (number | null)[];
  heart_rate: (number | null)[];
  body_temperature: (number | null)[];
  boost: (number | null)[];
  vsi: (number | null)[];
}

export type TelemetrySeriesKey = keyof TelemetrySeries;

export interface TelemetryHistory {
  epoch: number;
  /** The caller's points are gone: this is the whole ring. */
  reset: boolean;
  interval_ms: number;
  capacity: number;
  /** Unix ms per sample (a replay: when it was recorded). */
  t_ms: number[];
  series: TelemetrySeries;
}

export interface TelemetryHistoryRequest {
  epoch: number | null;
  since_ms: number | null;
}

export interface TelemetryRecording {
  /** File name; the webview names a recording by this, never by a path. */
  name: string;
  bytes: number;
  started_ms: number | null;
  duration_ms: number | null;
  channel: string | null;
  schema: string | null;
}

export interface TelemetryRecordings {
  /** Newest first. */
  items: TelemetryRecording[];
  folder: string;
  /** Being written (not deletable until the stream stops). */
  recording: string | null;
  replaying: string | null;
  max_files: number;
  max_total_bytes: number;
  max_file_bytes: number;
  record_hz: number;
}

export interface TelemetryRecordingRef {
  name: string;
}

/** Each field left null stays as it is. */
export interface TelemetryReplayControl {
  playing: boolean | null;
  seek_ms: number | null;
  speed: number | null;
}

export interface TelemetryConfigureRequest {
  target: ChannelRef | null;
  settings: TelemetrySettings;
  replace_other: boolean;
}

/** `failed`: an optional line (displayinfo) could not be written or taken out; the reason is in `warnings`. */
export type LineOutcome = 'already-set' | 'written' | 'needs-decision' | 'not-ours' | 'still-used' | 'reverted' | 'changed-since' | 'failed';

export interface TelemetryLineChange {
  line: string;
  outcome: LineOutcome;
  value: string | null;
}

export interface TelemetryConfigureResult {
  status: TelemetryStatus;
  telemetry_line: TelemetryLineChange | null;
  triggers_line: TelemetryLineChange | null;
  displayinfo_line: TelemetryLineChange | null;
  warnings: string[];
}

export interface TriggerableAction {
  action_name: string;
  category: string;
  holdable: boolean;
}

export interface TelemetryActions {
  actions: TriggerableAction[];
  triggers_active: boolean;
  dangerous: string[];
  /** game | mock | none */
  source: string;
  error: string | null;
}

export interface TelemetryTriggerRequest {
  action: string;
  /** 1-10000, holdable actions only. */
  hold_ms: number | null;
  confirmed: boolean;
}

/** `in_flight`: the last press of this action (from this screen or a bridge client) still waits for the game. */
export type RefusalReason = 'disabled' | 'invalid_name' | 'invalid_hold' | 'not_listed' | 'hold_not_allowed' | 'needs_confirm' | 'in_flight' | 'debounced';

export interface TelemetryRefusal {
  reason: RefusalReason;
  message: string;
}

export interface TriggerOutcome {
  /** OK, UNKNOWN_ACTION, MAP_INACTIVE, RATE_LIMITED, FAILED, HOLD_NOT_ALLOWED, FILTERED, ... */
  status: string;
  message: string;
}

export interface TelemetryTriggerResult {
  action: string;
  outcome: TriggerOutcome | null;
  refused: TelemetryRefusal | null;
  error: string | null;
}

export interface TelemetryVitals {
  /** 0-100. */
  health: number | null;
  /** 0-1. */
  oxygen: number | null;
  heart_rate: number | null;
  /** °C. */
  body_temperature: number | null;
  gravity: number | null;
  /** Food, 0-1 (current / max); 1 is full. */
  hunger: number | null;
  /** Drink, 0-1; 1 is full. */
  thirst: number | null;
}

/** Mirrors `starorg_telemetry::frames::LampLevel`. */
export type TelemetryLampLevel = 'off' | 'nominal' | 'minor' | 'major' | 'unknown';

/** One cockpit warning light (`vehicle.state.annunciators.<key>`). */
export interface TelemetryLamp {
  /** pwr | wpn | thr | shld | cool | qdrv | radr | prox | hit | misl */
  key: string;
  level: TelemetryLampLevel;
  flashing: boolean;
}

export interface TelemetryCountermeasures {
  decoy: number | null;
  noise: number | null;
}

/** Mirrors `starorg_telemetry::frames::QuantumState`. */
export type TelemetryQuantumState = 'off' | 'idle' | 'aligning' | 'traveling' | 'cooldown';

export interface TelemetryQuantum {
  state: TelemetryQuantumState;
  /** 0-1; missing in the frame is 0. */
  spool: number;
  calibration: number;
  /** Not yet seen in a real frame: shown only when present. */
  destination: string | null;
  eta_s: number | null;
  distance_m: number | null;
}

/** The player's seat and status (`actor.state`). */
export interface TelemetryActor {
  /** "Pilot", "Turret Top": the seat name without ship prefix, id and "Seat". */
  seat: string | null;
  /** flight | guns | quantum | scan | mining | salvage | refuel | missile | turret | inactive */
  operator_mode: string | null;
  /** seated | on_foot | eva ... (lower case) */
  locomotion: string | null;
  /** Assumed 0-5; not confirmed above 0. */
  crime_stat: number | null;
}

/** Where the player is (`actor.state.location`); null on builds without it. */
export interface TelemetryPlace {
  /** Outer to inner: system, star, planet, station. */
  path: string[];
  /** The innermost name. */
  name: string | null;
  /** Not yet seen in a real frame. */
  jurisdiction: string | null;
  armistice: boolean | null;
}

export interface TelemetryShip {
  name: string | null;
  class_name: string | null;
  /** m/s. */
  speed: number | null;
  /** 0-1 from here on, unless named. */
  hydrogen_fuel: number | null;
  quantum_fuel: number | null;
  hull: number | null;
  shield: number | null;
  shield_faces: number[];
  g: number | null;
  boost: number | null;
  /** Vertical speed, m/s. */
  vsi: number | null;
  master_mode: string | null;
  gear: string | null;
  lights: boolean | null;
  /** Whole degrees 0-359; null with no reference body. */
  heading: number | null;
  /** Metres; null in deep space. */
  altitude: number | null;
  /** The session's peak G, not a limit. */
  g_peak: number | null;
  g_safe: boolean | null;
  /** ship | ground | gravlev | boat */
  vehicle_type: string | null;
  lamps: TelemetryLamp[];
  /** The power switches that read off, in order. */
  power_off: string[];
  /** The frame reports at least one power switch. */
  power_known: boolean;
  countermeasures: TelemetryCountermeasures | null;
  quantum: TelemetryQuantum | null;
}

/**
 * The player's own game as it measures itself (`game.debug`): sent only with the displayinfo
 * line in USER.cfg (read at game start). Not yet seen in a real frame. Each value is null when
 * absent (a 0 is no value). `fps` is this PC's frame rate, not the server's.
 */
export interface TelemetryPerf {
  fps: number | null;
  frame_time_ms: number | null;
  gpu_ms: number | null;
  /** `game.debug.shard_id`, memory only; the Game.log reader's shard wins where both show. */
  shard_id: string | null;
  /** `USE1B · 010`. */
  shard_short: string | null;
}

export interface TelemetrySnapshot {
  vitals: TelemetryVitals;
  ship: TelemetryShip | null;
  actor: TelemetryActor;
  place: TelemetryPlace | null;
  /** Null on a frame without `game.debug`. */
  perf: TelemetryPerf | null;
}

/** Any JSON value (the raw frame). */
export type TelemetryJson = string | number | boolean | null | TelemetryJson[] | { [k: string]: TelemetryJson };

export interface TelemetryFrame {
  seq: number;
  received_ms: number;
  snapshot: TelemetrySnapshot;
  /** The whole frame, proto field names, enums by name, int64 as strings. */
  raw: { [k: string]: TelemetryJson };
  /** The quantum floor of the body the player is at, from the streamed build's game data (an estimate); null or absent: no body, or that data is not read. */
  qt_floor?: TelemetryQtFloor | null;
  /** The streamed build's planet and moon data (`game-bodies`) is not read yet: no floor can be known ("Read game data"). */
  qt_no_data?: boolean;
  /** The seat's guns by name with their state; empty or absent: the seat reports none. */
  guns?: TelemetryGun[];
}

/** Mirrors `starorg_telemetry::guns::Gun`. No heat, no ammunition: the game sends neither. */
export interface TelemetryGun {
  /** The model's name from the build's game data, else its class tidied; empty when the game sent none. */
  name: string;
  state: 'ready' | 'not_ready' | 'off' | 'unknown';
}

/** Mirrors `starorg_telemetry::qtfloor::QtFloor`: the lowest altitude a quantum drive may engage at on one planet or moon (an estimate from game data, never checked in flight). */
export interface TelemetryQtFloor {
  /** The body's name. */
  body: string;
  /** Metres: the higher of `min_m` and `air_m`. */
  floor_m: number;
  /** Metres where the modelled air thins to the game's quantum pressure ceiling; null without a model. */
  air_m: number | null;
  /** The game's global minimum altitude for quantum travel; null when the build's data lacks it. */
  min_m: number | null;
}

/** Mirrors `starorg_telemetry::gamelog::EventKind`. `refinery_done`: refinery work ready to collect (a HUD notice naming the station, never the order). `injury`: a HUD injury notice (your own body part, severity and treatment tier). */
export type GameLogEventKind =
  | 'log_started'
  | 'session_join'
  | 'session_shard_change'
  | 'session_leave'
  | 'session_system'
  | 'session_queue'
  | 'session_hub_down'
  | 'session_hub_up'
  | 'session_disconnect'
  | 'session_dropped'
  | 'nearby_ship'
  | 'qt_route'
  | 'qt_arrived'
  | 'zone'
  | 'vehicle_released'
  | 'vehicle_destroyed'
  | 'corpse_items'
  | 'spawned'
  | 'respawned'
  | 'refinery_done'
  | 'injury';

/** Mirrors `starorg_telemetry::gamelog::EventData`: typed fields of some events (class names and counts only). */
export type GameLogEventData =
  | { type: 'qt_arrived'; class: string; own: boolean }
  | { type: 'nearby_ship'; count: number; class: string | null; classes: string[] }
  | { type: 'zone'; kind: string }
  | { type: 'corpse_items'; count: number }
  /** A respawn; `died` when a corpse list near you came just before it. */
  | { type: 'respawned'; died: boolean }
  /** A vehicle destroyed: `own` = a ship you flew; `soft` = disabled (level 1), else lost. */
  | { type: 'vehicle_destroyed'; class: string; own: boolean; soft: boolean }
  /** An Arena Commander loading screen: the mode and map tokens as the log writes them. */
  | { type: 'arena'; mode: string; map: string | null }
  /** Refinery work ready: how many orders (1 for the singular notice) and the station. */
  | { type: 'refinery_done'; count: number; station: string }
  /** An injury notice: severity `minor` | `moderate` | `severe` | `other`, part `head` | `torso` | `left_arm` | `right_arm` | `left_leg` | `right_leg` | `other`, the part in words, the treatment tier. */
  | { type: 'injury'; severity: string; part: string; part_text: string; tier: number | null };

/** One line of the Events panel; never carries an entity id, an address or a handle. */
export interface GameLogEvent {
  seq: number;
  kind: GameLogEventKind;
  /** Log time, Unix ms. */
  t_ms: number | null;
  detail: string;
  /** Typed fields for some kinds; null for the others. */
  data: GameLogEventData | null;
}

export interface GameLogSession {
  channel: string | null;
  build: string | null;
  shard: string | null;
  region_code: string | null;
  region_name: string | null;
  shard_short: string | null;
  system: string | null;
  joined_ms: number | null;
  log_started: string | null;
  /** `legacy` for the 5.0 login queue; cleared on join. */
  queue_name: string | null;
  queue_position: number | null;
  queue_eta_s: number | null;
  /** Log time of the last queue line, Unix ms. */
  queue_at_ms: number | null;
  /** up | down */
  hub: string | null;
  /** The hub line's status / initiate code. */
  hub_status: number | null;
  hub_at_ms: number | null;
  disconnects: number;
  last_disconnect_reason: string | null;
  /** The disconnect line's cause code. */
  last_disconnect_cause: number | null;
  last_disconnect_at_ms: number | null;
  last_disconnect_uptime_s: number | null;
  last_disconnect_expected: boolean | null;
  /** Seconds the last loading screen stayed up. */
  last_load_s: number | null;
  /** Seconds the last login handshake took. */
  login_s: number | null;
}

export interface GameLogZone {
  /** armistice | monitored | ungoverned | jurisdiction | other */
  kind: string;
  text: string;
  since_ms: number | null;
}

export interface GameLogNearby {
  class: string;
  display: string;
  /** Ship instances seen this shard, not people. */
  count: number;
  first_ms: number | null;
  last_ms: number | null;
}

export interface GameLogQt {
  /** idle | routed */
  state: string;
  destination: string | null;
  fuel_estimate: number | null;
  since_ms: number | null;
  last_arrival: string | null;
}

export interface GameLogSignals {
  zone: GameLogZone | null;
  armistice: boolean;
  jurisdiction: string | null;
  location: string | null;
  qt: GameLogQt;
  /** source: telemetry (the frame's vehicle) | game_log (the last seat release); the newer wins. */
  own_ship: { class: string; display: string; source: string } | null;
  nearby: GameLogNearby[];
  nearby_count: number;
  nearby_classes: number;
  deaths: number;
  respawns: number;
  vehicles_destroyed: number;
  /** The ATC you last hailed, read from Game.log: a hint at the place near you, never the frame's place. Null when none or it ended. */
  atc: { name: string; since_ms: number | null } | null;
  /** Injuries the game's HUD reported, one per body part, worst first; empty when none (or none in the last 30 minutes). Mirrors `starorg_telemetry::gamelog::injuries::InjuryView`. */
  injuries: GameLogInjury[];
}

/** One body part's last injury notice (Game.log): last reported, not a live reading. */
export interface GameLogInjury {
  /** head | torso | left_arm | right_arm | left_leg | right_leg | other */
  part: string;
  /** The notice's own words for the part ("Left arm"). */
  part_text: string;
  /** minor | moderate | severe | other */
  severity: string;
  /** The notice's own word for the severity. */
  severity_text: string;
  /** The treatment tier the notice names (1 is the most serious); null when it names none. */
  tier: number | null;
  /** Log time of the first notice for this part, Unix ms. */
  first_ms: number | null;
  /** Log time of the last notice for this part, Unix ms: its age. */
  last_ms: number | null;
}

export type PersonRelation = 'crew' | 'party' | 'party_likely' | 'nearby';

export interface GameLogPerson {
  name: string;
  relation: PersonRelation;
  relations: PersonRelation[];
  /** crew | party | party? | nearby */
  label: string;
  sources: string[];
  first_ms: number | null;
  last_ms: number | null;
  count: number;
  ship: string | null;
  left: boolean;
  leader: boolean;
  valid_handle: boolean;
}

export interface GameLogPeople {
  counts: { crew: number; party: number; party_likely: number; nearby: number; total: number };
  people: GameLogPerson[];
  self_name: string | null;
}

export interface GameLogView {
  /** game_log | mock */
  source: string;
  found: boolean;
  rotations: number;
  last_line_ms: number | null;
  /** When Game.log was last written (Unix ms); null for the mock or without a file. */
  log_written_ms: number | null;
  session: GameLogSession;
  signals: GameLogSignals;
  /** Oldest first, at most 200. */
  events: GameLogEvent[];
  /** null while People is off (no handle is kept then). */
  people: GameLogPeople | null;
  /** The shard stint you are on now; null off a shard. */
  stint: TelemetryStint | null;
  /** The join history's revision: when it moves, read `telemetry_sessions` again. */
  sessions_rev: number;
  /** The long-term totals' revision: when it moves, read `telemetry_usage` again. */
  usage_rev: number;
}

/** Mirrors `starorg_telemetry::gamelog::LeftReason`. */
export type LeftReason = 'leave' | 'shard_change' | 'disconnect' | 'dropped' | 'log_end';

/** One shard stint (join to leave). Never an address, a port, a session id or a handle. */
export interface TelemetryStint {
  channel: string | null;
  build: string | null;
  shard: string;
  shard_short: string | null;
  region_code: string | null;
  region: string | null;
  log_started: string | null;
  joined_ms: number;
  /** null while still on the shard. */
  left_ms: number | null;
  left_reason: LeftReason | null;
  uptime_s: number | null;
  systems: string[];
  disconnects: number;
  dropped: boolean;
  /** A short hash of the shard's node on this stint (absent: none read; unverified on 5.0). Never the node id itself. */
  instance?: string;
}

/** The server and shard join history, newest first. */
export interface TelemetrySessions {
  items: TelemetryStint[];
  max_items: number;
  /** The history file (null on the mock: memory only). */
  path: string | null;
  revision: number;
  /** logbackups files still to read in while the reader runs. */
  backfill_pending: number;
  error: string | null;
}

/** Time in one ship class, in one role and seat (mirrors `gamelog::usage::ShipUse`). */
export interface ShipUse {
  /** The game's class name (`MOCK_Fighter`). */
  class: string;
  /** pilot | gunner | crew */
  role: string;
  /** The seat's label (`Copilot`); null when the frame gave none. */
  seat: string | null;
  seconds: number;
  /** Times you left the pilot seat of this class (pilot rows only). */
  flights: number;
}

/** The long-term totals (mirrors `gamelog::usage::Usage`): no player name, balance, amount or shard id. */
export interface TelemetryUsageTotals {
  /** When counting started, or the last Clear (Unix ms); null before anything was counted. */
  since_ms: number | null;
  /** Game starts seen by the live reader. */
  launches: number;
  menu_s: number;
  arena_s: number;
  arena_matches: number;
  ships: ShipUse[];
}

/** `telemetry_usage`: the totals kept beside the join history ("Shard history", same Clear). */
export interface TelemetryUsage {
  usage: TelemetryUsageTotals;
  /** The file (null on the mock: memory only). */
  path: string | null;
  revision: number;
  error: string | null;
}

/** How a contract ended. */
export type MissionResult = 'complete' | 'fail' | 'abandon' | 'withdrawn' | 'expired';
/** `pu`: on a Persistent Universe shard; `arena`: an Arena Commander or Star Marine match. */
export type MissionPlace = 'menu' | 'pu' | 'arena';
/** Where an open contract's expiry comes from: `game` = the game's own end time for the tracked contract (a live frame); `none` = no time limit known (game data has none yet). */
export type MissionLimitBasis = 'gamedata' | 'game' | 'none';
/** How the tracked row was found: by title; only by the frame's contract id (`id_unverified`: that it is Game.log's mission id is not verified); or made from the frame (`synthesised`, key `tracked`). */
export type TrackedMatch = 'title' | 'id_unverified' | 'synthesised';

/** The tracked contract of the latest live frame. */
export interface TrackedContract {
  /** The frame carries a tracked contract at all. */
  present: boolean;
  /** ...with details (often only a revision number comes). */
  has_details: boolean;
  title: string | null;
  objective: string | null;
  objectives_completed: number | null;
  objectives_total: number | null;
  /** When the game ends it, Unix ms. */
  ends_at_ms: number | null;
  /** Null: no row is marked. */
  matched: TrackedMatch | null;
}

/** A wait in minutes: `max` is the firm bound, `min` an estimate. */
export interface MinutesRange {
  min: number;
  max: number;
}

/** Planning details of a contract from game data. */
export interface ContractDetails {
  cooldown_min: MinutesRange | null;
  respawn_min: MinutesRange | null;
  crime_stat: { min: number; max: number } | null;
  min_standing: { name: string; label: string | null; min_reputation: number | null } | null;
  /** At most 4, one per faction and track: gains before losses, guilds first, then record name; a faction's standing, then its affinity (`affinity` true). */
  reputation: { faction: string; label: string; amount: number; affinity: boolean }[];
  once_only: boolean;
  systems: string[];
  item_rewards: number;
}

/** The blueprints a contract can award and how many you own. */
export interface ContractRewards {
  total: number;
  owned: number;
  /** Only a display name another blueprint shares matched. */
  unsure: number;
  /** At most 6 names. */
  missing: string[];
  /** False: no owned blueprints are known for this channel, so `owned` says nothing. */
  owned_known: boolean;
}

export interface MissionCounts {
  accepted: number;
  complete: number;
  fail: number;
  abandon: number;
  withdrawn: number;
  expired: number;
  /** Connections lost (not your own quit or exit to menu). */
  dropped: number;
  inventory_ok: number;
  inventory_failed: number;
}

/** A star map place an open contract names (missions/places.rs). */
export interface ContractPlace {
  name: string;
  /** Its star map record (`Stanton1_Lorville`): the Lab map's id. */
  record: string;
  system: string;
}
/** Where an open contract is, as far as its words or game data say. */
export interface ContractMap {
  /** At most three, in text order. */
  places: ContractPlace[];
  /** Only without a place: the one system game data gives the contract. */
  system: string | null;
}

/** How far a step is, as far as Game.log says; `named`: its name came and no state (missions.rs `StepState`). */
export type StepState = 'named' | 'now' | 'done' | 'failed' | 'withdrawn';
/** One step of an open contract, in the order Game.log brought them. */
export interface MissionStep {
  /** Null: the game showed no text for it. */
  text: string | null;
  kind: 'pickup' | 'dropoff' | null;
  state: StepState;
}
/** An open contract. `key` is a short code made from the mission, never the game's id. */
export interface ActiveMission {
  key: string;
  title: string;
  contract: string | null;
  mission_type: string | null;
  giver: string | null;
  accepted_ms: number | null;
  /** Someone else's contract you joined. */
  shared: boolean;
  /** The title carried a [BP] tag. */
  blueprint: boolean;
  /** The game's own words, which can name a place. A paired device gets it, and the title. */
  objective: string | null;
  objectives_done: number | null;
  objectives_total: number | null;
  /** The steps Game.log named; absent without any, and always on a paired device. */
  steps?: MissionStep[];
  /** Null without a known time limit (`expires_basis: 'none'`). */
  expires_ms: number | null;
  expires_basis: MissionLimitBasis;
  /** The contract the game tracks: false with no frame or another one tracked; null when the game tracks one but says too little to match. */
  tracked: boolean | null;
  /** From game data; absent without it or none for this contract. */
  details?: ContractDetails;
  /** Absent when it awards no blueprint or game data is not read. */
  rewards?: ContractRewards;
  /** Absent when neither place nor system is sure, and always on a paired device (places stay on the PC). */
  map?: ContractMap;
}

/** A finished contract. */
export interface MissionRun {
  key: string;
  contract: string | null;
  /** In the live view: the game's own title (it can name a player; memory only). In the
   * history: never saved; the contract's in-game title from game data, when loaded, else null. */
  title: string | null;
  mission_type: string | null;
  accepted_ms: number | null;
  ended_ms: number | null;
  dur_s: number | null;
  result: MissionResult;
  shared: boolean;
}

/** The current session: one server connection, or the menu before it. */
export interface MissionSession {
  start_ms: number | null;
  game_start_ms: number | null;
  counts: MissionCounts;
  /** Contracts accepted or ended on this visit (reset by a join from outside the PU; a shard move keeps it): the farm's quiet mode. */
  visit_touched: number;
}

/** The session's wallet changes from live frames and contract payouts (memory only). Never the balance itself. */
export interface MissionWallet {
  /** Income minus spent; null: no wallet sample in this session yet. */
  net: number | null;
  income: number | null;
  spent: number | null;
  /** The sums miss part of the session (no sample yet, or the first one came late). */
  partial: boolean;
  /** [Unix ms, net], at most 120 points, starting at 0. */
  series: [number, number][];
  /** Payouts of the runs that ended in this session; null: none measured. */
  mission_income: number | null;
  /** Payout per run key, for the `recent` runs that have one. */
  payouts: Record<string, number>;
}

/** How the server looks from what the client logged: `unknown` = not on a server and no drop in the last hour. */
export type HealthLevel = 'ok' | 'degraded' | 'bad' | 'unknown';

/** Server health from Game.log only: inventory request results (5 min), unexpected disconnects (1 h), the backend hub link. No shard, address, disconnect code or reason text. */
export interface ServerHealth {
  level: HealthLevel;
  /** 0 to 100. */
  score: number;
  /** Why the score is lower, at most 3 short lines. */
  reasons: string[];
  /** Failed inventory requests of the last 5 minutes, percent. */
  inventory_fail_pct: number;
  inventory_requests: number;
  /** Unexpected disconnects of the last hour. */
  disconnects_1h: number;
  hub_down: boolean;
}

/** What a session timeline entry is about. */
export type TimelineKind = 'join' | 'shard' | 'accept' | 'end' | 'income' | 'spend' | 'disconnect' | 'blueprint' | 'death' | 'ship' | 'arena' | 'refinery';

/** One session timeline entry; `auec` only for income and spend (memory only, never the balance). */
export interface TimelineEntry {
  /** Log time (wall time for wallet changes), Unix ms. */
  t_ms: number | null;
  kind: TimelineKind;
  text: string;
  auec: number | null;
}

/** An Arena Commander match in progress. The log has no score, kills or wave for you. */
export interface ArenaInfo {
  mode: string | null;
  map: string | null;
  since_ms: number | null;
  deaths: number;
  ships_lost: number;
}

/** The session card (package C). Memory only. */
export interface SessionSummary {
  /** Seconds from the session's start to now (to the log's last line once the game is closed). */
  play_s: number | null;
  /** Net per hour; null under 15 minutes of play or without a net. */
  rate_h: number | null;
  shards: number;
  /** Unexpected disconnects. */
  disconnects: number;
  deaths: number;
  blueprints: number;
  /** Newest first, at most 3. */
  blueprint_names: string[];
  ships_lost: number;
  ships_disabled: number;
  /** The last location inventory opened on this shard. */
  last_place: string | null;
  arena: ArenaInfo | null;
  /** Newest first, at most 60. */
  timeline: TimelineEntry[];
}

/** The live frame's `game.debug` values (unverified: never seen in a real frame). Each null when absent. */
export interface ServerNet {
  ping_ms: number | null;
  packet_loss_pct: number | null;
  server_fps: number | null;
}

/** `telemetry_missions`: the contracts Game.log names (the view is memory only; no mission id, handle or wallet balance). */
export interface MissionsView {
  version: number;
  place: MissionPlace;
  session: MissionSession;
  /** Newest accept first. */
  active: ActiveMission[];
  /** Newest first, at most 20. */
  recent: MissionRun[];
  /** Finished runs held in memory (at most 500). */
  runs_held: number;
  /** The tracked contract of the latest live frame. */
  tracked_contract: TrackedContract;
  /** The rows were joined with the streamed channel's game data. */
  game_data: boolean;
  /** Wallet changes of this session and payouts (needs a live stream). */
  wallet: MissionWallet;
  /** Server health from Game.log, with the debug terms when fresh ones came (also what the bridge's `/api/missions` serves). */
  health: ServerHealth;
  /** The session card. */
  summary: SessionSummary;
  /** The live frame's debug values; null when none came in the last 30 s. */
  net: ServerNet | null;
  /** The run history file's revision: read `telemetry_mission_history` again when it moves. */
  history_rev: number;
  /** `logbackups/` files still to read into the run history. */
  backfill_pending: number;
}

/** `telemetry_mission_history`: the runs that ended, kept in a file in the data folder ("Missions"), newest end first. No mission id, handle, giver, shard or amount. */
export interface TelemetryMissionHistory {
  items: MissionRun[];
  max_items: number;
  /** The history file (null on the mock: memory only). */
  path: string | null;
  revision: number;
  /** The last Clear (Unix ms): no run that ended before it comes back. */
  cleared_ms: number | null;
  error: string | null;
}

/** Where a cooldown's times come from: game data (cooldown + respawn), `config` (packaged or `[mission_cooldowns]` in config.toml), `observed` (shortest of at least 3 gaps between your runs), or `none` (no time known). */
export type CooldownBasis = 'gamedata' | 'config' | 'observed' | 'none';

/** One contract you finished, until it is back on the board. `key` is a short code made from the mission, never the game's id. */
export interface MissionCooldown {
  key: string;
  contract: string;
  title: string;
  last_end_ms: number;
  result: MissionResult;
  /** The earliest it can be back: an estimate, never shown as "available". */
  earliest_ms: number | null;
  /** The latest it is back: the firm bound (null for `observed` and `none`). */
  latest_ms: number | null;
  basis: CooldownBasis;
}

/** How far a cooldown has run: `maybe` from its earliest time (an estimate: "May be up"), `up` from its latest (the firm bound). Not served: `readyStage` in lib/missions.ts works it out (the Rust `cooldowns::ready_stage`). */
export type ReadyStage = 'maybe' | 'up';

/** One completed run of a farm row. */
export interface FarmRun {
  ended_ms: number;
  dur_s: number | null;
  /** Its measured payout (memory only); null when none was seen. */
  auec: number | null;
}

/** A contract you farm: completed at least twice since the farm session's start, and open again or on cooldown. */
export interface FarmRow {
  key: string;
  contract: string;
  title: string;
  /** Completed, your own, since the farm session's start. */
  runs: number;
  /** Median of the payouts measured for it this app run. */
  typical_auec: number | null;
  /** How many payouts that median comes from. */
  typical_samples: number;
  /** Open again now: since its accept. */
  running_since_ms: number | null;
  /** On cooldown: its last end and the cooldown's bounds. */
  last_end_ms: number | null;
  earliest_ms: number | null;
  latest_ms: number | null;
  /** Newest first, at most 5. */
  last_runs: FarmRun[];
}

/** The chain of your runs with idle gaps of at most 30 minutes that ends now. */
export interface FarmSession {
  start_ms: number;
  runs: number;
  /** Known values summed; null while no completed run has a value. */
  earned: number | null;
  /** Some completed run has no value at all. */
  partial: boolean;
  /** Some value is the contract's median payout, not a measured one. */
  estimated: boolean;
  /** aUEC per hour; null under 15 minutes of session or without earnings. */
  rate_h: number | null;
}

/** The farm: its session, at most 4 rows, and quiet (not on a PU server, or nothing touched on this visit and nothing open). */
export interface MissionFarm {
  session: FarmSession | null;
  rows: FarmRow[];
  quiet: boolean;
}

/** `telemetry_mission_cooldowns`: soonest first, at most 8 (computed on each call; nothing stored). */
export interface MissionCooldowns {
  items: MissionCooldown[];
  /** Contracts with a timer from the streamed channel's game data (0: none loaded). */
  gamedata_timers: number;
  /** Contracts with a timer from the packaged list or config.toml. */
  config_timers: number;
  /** Gaps an `observed` time needs. */
  observed_min_samples: number;
  /** The contracts you farm and the farm session (memory only). */
  farm: MissionFarm;
}

export interface TelemetryEvent {
  session: number;
  status: LinkStatus | null;
  frame: TelemetryFrame | null;
  /** In a replay: its position (its own events may carry only this). */
  replay: TelemetryReplayState | null;
  /** Alerts this frame fired (none while Notifications is off). */
  alerts: TelemetryAlert[];
  /** The Game.log reader's view, when it changed (at most twice a second). */
  gamelog: GameLogView | null;
  /** The debounced game context of a live stream, on its frames and status changes; null in a replay. */
  context: TelemetryContext | null;
  /**
   * LAN view's projection only (app/src-tauri/src/lan/project.rs), never in the window's events:
   * the ship maker theme as the PC applies it. null: the setting is Default; `none`: Auto with
   * no ship now; else the maker id of the ship, or `other` (docs/plans/specs/maker-theme.md).
   */
  maker?: string | null;
}

/** What the player is doing (held 1.5 s before it changes, going offline 5 s). */
export type ContextMode = 'offline' | 'loading' | 'menu' | 'onfoot' | 'eva' | 'pilot' | 'gunner' | 'crew';

export interface TelemetryContext {
  mode: ContextMode;
  /** ship | ground | gravlev | boat */
  vehicle_type: string | null;
  /** Ship class (never an entity id). */
  ship: string | null;
  /** nav | scm | stealth */
  master: string | null;
  /** Unix seconds it was committed; null before the first frame. */
  since: number | null;
}

/** Their own choice, off by default; Metrics never turns them on. */
export type TelemetryNotifications = 'off' | 'in_app' | 'in_app_sound';

export type AlertSeverity = 'info' | 'warn' | 'critical';

export type AlertScope = 'any' | 'vehicle' | 'pilot' | 'on_foot';

export interface TelemetryAlert {
  rule: string;
  severity: AlertSeverity;
  text: string;
  /** The words its sound plan speaks (mirrors `plan.speech`; null without `pc_sound`). */
  speech: string | null;
  /** The tone its sound plan plays (mirrors `plan.tone`; null without `pc_sound`). */
  sound: string | null;
  value: number | null;
  at_ms: number;
  test: boolean;
  /** What to play, resolved on the PC from the user's sound choices; null: silent. */
  plan: TelemetrySoundPlan | null;
  /** The PC's own windows may play it ("In app + sound"); a paired device goes by its own switch. */
  pc_sound: boolean;
  /** A Game.log event's sound (rule `event:<kind>`): no toast, no Alerts panel entry. */
  sound_only: boolean;
  /** About a relay's teammate: for this PC's windows only, never served to anything else. */
  local_only?: boolean;
}

/** One alert's sound (starorg_core::telemetry::sounds::SoundPlan): empty parts play nothing. */
export interface TelemetrySoundPlan {
  /** A built-in tone id. */
  tone: string | null;
  /** Words to speak, after the tone. */
  speech: string | null;
  /** A sound library id. */
  file: string | null;
  /** The severity's tone, played when the file cannot be read or decoded. */
  fallback_tone: string;
  /** A bundled voice pack's recorded line, played instead of speaking `speech` (which stays the fallback). */
  voice: TelemetryVoiceLine | null;
}

/** One recorded callout of a bundled voice pack (starorg_core::telemetry::sounds::VoiceLine): `app/src/assets/voice/<pack>/<rule>.ogg`. */
export interface TelemetryVoiceLine {
  pack: string;
  rule: string;
}

/**
 * What one alert or event plays (`config.toml`: silent, speech, tone:<id>, tone_speech:<id>, file:<id>;
 * a rule's own choice also voice:<pack>, tone_voice:<tone>:<pack>: a bundled voice pack's line, alone or after a tone).
 */
export type TelemetrySoundChoice =
  | { kind: 'silent' }
  | { kind: 'speech' }
  | { kind: 'tone'; tone: string }
  | { kind: 'tone_speech'; tone: string }
  | { kind: 'file'; file: string }
  | { kind: 'voice'; pack: string }
  | { kind: 'tone_voice'; tone: string; pack: string }
  /** One sound of an installed content pack (Settings -> Add-ons): `sound` is its alert id there. */
  | { kind: 'pack_sound'; pack: string; sound: string };

/** Sound choices and this PC's playback preferences (docs/plans/specs/alert-sounds.md). */
export interface TelemetrySoundSettings {
  info: TelemetrySoundChoice;
  warn: TelemetrySoundChoice;
  critical: TelemetrySoundChoice;
  /** A rule's own choice, by rule id (over its severity's). */
  rules: { [rule: string]: TelemetrySoundChoice };
  /** A Game.log event kind's choice (silent when absent). */
  events: { [kind: string]: TelemetrySoundChoice };
  /** 0-100. */
  volume: number;
  /** Tones and sound files, 0-100 of `volume`. */
  tone_volume: number;
  /** Spoken callouts, 0-100 of `volume`. */
  speech_volume: number;
  /** Nothing plays; toasts and the Alerts panel stay. */
  muted: boolean;
  critical_only: boolean;
  /** The display window plays while it is open, instead of the main window. */
  display: boolean;
  /** Spoken callouts' voice: `system` (this computer's) or a bundled voice pack id; null: the default (`DEFAULT_VOICE`). */
  voice: string | null;
  /** What the stream overlay plays differently (`lib/streamSounds.ts`). */
  stream: TelemetryStreamSounds;
}

/** The stream overlay's own choices; whatever is null or absent follows this PC's. */
export interface TelemetryStreamSounds {
  info: TelemetrySoundChoice | null;
  warn: TelemetrySoundChoice | null;
  critical: TelemetrySoundChoice | null;
  /** By rule id; null: its severity's sound, even where this PC's rule has its own. */
  rules: { [rule: string]: TelemetrySoundChoice | null };
  voice: string | null;
}

export type TelemetrySoundFormat = 'wav' | 'ogg' | 'mp3';

/** One of the user's own sounds, copied into the app's data folder. */
export interface TelemetrySoundFile {
  /** First 16 hex digits of the SHA-256. */
  id: string;
  name: string;
  format: TelemetrySoundFormat;
  bytes: number;
  duration_ms: number;
  sha256: string;
}

export interface TelemetrySoundLibrary {
  files: TelemetrySoundFile[];
  max_files: number;
  max_bytes: number;
  max_duration_ms: number;
  /** The folder they are kept in. */
  path: string;
}

export interface TelemetrySoundRef {
  id: string;
}

/** One of the user's Game.log watches (Rust `starorg_core::telemetry::watches`): the signals `game.log.watch<slot>`. */
export interface TelemetryLogWatch {
  /** 1 to 8. */
  slot: number;
  name: string;
  /** Plain text; `*` is anything within the line. Upper and lower case differ. */
  pattern: string;
  active_s: number;
}

export interface TelemetryLogWatches {
  /** By slot. */
  watches: TelemetryLogWatch[];
  max: number;
  pattern_min: number;
  pattern_max: number;
  active_max_s: number;
}

/** A pattern against the Game.log there is now: for the Settings page only, never kept. */
export interface TelemetryLogWatchResult {
  found: boolean;
  matched: number;
  first_ms: number | null;
  last_ms: number | null;
  /** The newest five, newest first. */
  lines: { t_ms: number | null; text: string }[];
}

export interface TelemetrySoundRename {
  id: string;
  name: string;
}

/** `telemetry_alerts_mute`: the quick Mute's new state (nothing else changes). */
export interface TelemetryAlertsMute {
  muted: boolean;
  /** With sound on: every alert (false) or critical ones only (true). Also chooses In app + sound. */
  critical_only?: boolean;
}

export interface TelemetrySoundData {
  id: string;
  mime: string;
  /** Base64. */
  data: string;
}

/** A Game.log event kind with a sound of its own (silent unless chosen). */
export interface TelemetryEventSoundKind {
  kind: string;
  label: string;
}

/** The user's change to a default rule; null keeps the default. */
export interface TelemetryRuleOverride {
  enabled: boolean | null;
  cooldown_s: number | null;
  value: number | null;
  rearm: number | null;
}

export interface TelemetryAlertSettings {
  notifications: TelemetryNotifications;
  overrides: { [rule: string]: TelemetryRuleOverride };
  /** Count only with in_app_sound. */
  sounds: TelemetrySoundSettings;
}

export interface TelemetryAlertRule {
  id: string;
  description: string;
  /** threshold | transition | edge | composite | event */
  kind: string;
  severity: AlertSeverity;
  scope: AlertScope;
  path: string | null;
  op: string | null;
  /** fraction (0-1, shown as %) | count | value */
  unit: string | null;
  message: string;
  /** Its spoken callout, or null. */
  speech: string | null;
  sound: string | null;
  verified: boolean;
  debounce_s: number;
  enabled: boolean;
  cooldown_s: number;
  threshold: number | null;
  rearm: number | null;
  default_enabled: boolean;
  default_cooldown_s: number;
  default_threshold: number | null;
  default_rearm: number | null;
}

export interface TelemetryAlerts {
  settings: TelemetryAlertSettings;
  rules: TelemetryAlertRule[];
  /** Newest first. */
  recent: TelemetryAlert[];
  recent_max: number;
  /** A stream runs and notifications are on. */
  evaluating: boolean;
  /** Rule ids whose condition holds in the latest frame, fired or not. */
  active: string[];
  /** Saved overrides that no longer fit (skipped). */
  warnings: string[];
  /** The built-in tone ids, in menu order. */
  tones: string[];
  /** The Game.log events that can have a sound of their own. */
  event_sounds: TelemetryEventSoundKind[];
}

export interface TelemetryAlertTestRequest {
  rule: string;
}

/** Colour class of an action button; the text is always there too (crates/starorg-telemetry controls.rs). */
export type TelemetryControlTone = 'lit' | 'muted' | 'na' | 'warn' | 'crit' | 'caution';

/** One mapped action's state on the latest frame (the bridge's `/api/control-states` entry). */
export interface TelemetryControlState {
  action_name: string;
  group: string;
  /** At most 24 characters: `DOWN`, `NAV · SPOOLING`, `NO DATA`, `NO SHIP`, `NO MINING`, `N/A`. */
  text: string;
  tone: TelemetryControlTone;
  /** Two-state groups: on or off; null for values, cycles and unknown states. */
  on: boolean | null;
  /** The action matches the current state. */
  lit: boolean;
  /** A state the pilot normally does not want (gear down in flight, doors open, shields off). */
  caution: boolean;
  /** The field was seen changing in a recording (false: shown with a `?`). */
  verified: boolean;
  available: boolean;
  /** `no data` | `no ship` | `no <capability>` | `absent`; null when available. */
  reason: string | null;
}

/** How a map group reads its field. */
export type TelemetryControlKind = 'bool' | 'enum' | 'availability' | 'annunciator' | 'value' | 'any_bool';

/** What the panel shows about a group besides its state. */
export interface TelemetryControlGroup {
  id: string;
  kind: TelemetryControlKind;
  verified: boolean;
  note: string | null;
  known_issue: string | null;
}

/** `telemetry_control_states`: every mapped action resolved against the latest frame. */
export interface TelemetryControlStates {
  controls: TelemetryControlState[];
  groups: TelemetryControlGroup[];
  /** Seconds since the latest frame; null before the first. */
  frame_age_s: number | null;
  /** No frame for over 3 s: every state reads NO DATA. */
  stale: boolean;
  /** Game data knew the ship class (needed for NO MINING and the like). */
  caps_known: boolean;
}

/**
 * One signal's value in `telemetry_signals` (app/src-tauri/src/contract/signals.rs): `null` is
 * NO DATA; `{ special: 'na' }` N/A and `{ special: 'no_ship' }` NO SHIP; a state is its key with
 * its flags; a ratio list an array (0..1); an alert level `{ active, value }`; a pulse its count.
 */
export type SignalWire =
  | null
  | boolean
  | number
  | string
  | number[]
  | { special: 'na' | 'no_ship' | 'needs_log' | 'stale' }
  | { key: string; on: boolean | null; pending: boolean; caution: boolean }
  | { active: boolean; value: number | null }
  | { count: number };

/** `telemetry_signals`: every plain signal's latest value on the bus; identity-class signals are never in it. */
export interface TelemetrySignals {
  /** The catalogue version of the build that answered. */
  version: number;
  /** The bus's sequence number: unchanged means nothing changed. */
  seq: number;
  /** When the answer was made (Unix ms). */
  at_ms: number;
  values: Record<string, SignalWire>;
  /**
   * The live values of the plugins that run, by id (`plugin.<slug>.<name>`), encoded as a signal's:
   * `null` not set yet, `{special: 'na'}` not available, `{special: 'stale'}` not set again in time. Only this PC's own windows get the block; no signals.
   */
  plugin_values?: Record<string, SignalWire>;
  /**
   * This PC's own values by id (`pc.*`, lib/designer/pcValues.ts): where the player is and goes and the
   * quantum floor there; `null` no data. Only this PC's own windows get the block; no signals.
   */
  pc_values?: Record<string, SignalWire>;
  /**
   * The server the player is on by id (`pc.shard`, `pc.region`, lib/designer/serverValues.ts); `null` on
   * none, `{special: 'needs_log'}` while "Read Game.log events" is off. Only the player's own screens on
   * this PC get the block: the app's windows and the overlay over the game.
   */
  server_values?: Record<string, SignalWire>;
}

/** `telemetry_bridge_configure`: the telemetry bridge's switch and port (saved). */
export interface TelemetryBridgeSettings {
  /** Serve the telemetry to programs on this PC (off by default). */
  enabled: boolean;
  /** Loopback port, 1024 to 65535, not Live telemetry's own port. */
  port: number;
}

/**
 * `telemetry_bridge_triggers`: key presses from programs using the bridge (saved; off and empty
 * by default; count only with "Allow game actions" on as well).
 */
export interface TelemetryBridgeTriggers {
  /** "Allow key presses from the bridge". */
  allow_triggers: boolean;
  /** Dangerous actions a bridge client may press (with its own confirmation), sorted. */
  approved: string[];
}

/** Where the telemetry bridge stands. */
export type TelemetryBridgeState = 'off' | 'waiting' | 'listening' | 'port_in_use' | 'failed';

/** `telemetry_bridge_status`: the telemetry bridge for Settings -> Advanced -> Experimental. */
export interface TelemetryBridgeStatus {
  settings: TelemetryBridgeSettings;
  /** The port the bridge uses unless set otherwise. */
  default_port: number;
  state: TelemetryBridgeState;
  /** Listening on this port (`state` is `listening`). */
  listening_port: number | null;
  /** Why it waits or failed, in plain words. */
  detail: string | null;
  /** Programs reading the live event stream now. */
  streams: number;
  /** Key presses from the bridge (saved). */
  triggers: TelemetryBridgeTriggers;
  /** "Allow game actions" in Live telemetry (key presses from the bridge need it too). */
  game_actions_on: boolean;
  /** The dangerous actions, sorted (the ones that can be approved). */
  dangerous: string[];
}

export interface TelemetryCommandMap {
  telemetry_status: [Record<string, never>, TelemetryStatus];
  telemetry_configure: [{ req: TelemetryConfigureRequest }, TelemetryConfigureResult];
  telemetry_start: [{ req: ChannelRef }, TelemetryStatus];
  telemetry_stop: [Record<string, never>, TelemetryStatus];
  telemetry_actions: [Record<string, never>, TelemetryActions];
  telemetry_trigger: [{ req: TelemetryTriggerRequest }, TelemetryTriggerResult];
  telemetry_history: [{ req: TelemetryHistoryRequest }, TelemetryHistory];
  telemetry_record: [{ req: { on: boolean } }, TelemetryStatus];
  telemetry_passphrase: [{ req: { value: string | null } }, TelemetryStatus];
  telemetry_passphrase_remember: [{ req: { on: boolean } }, TelemetryStatus];
  telemetry_passphrase_forget: [Record<string, never>, TelemetryStatus];
  telemetry_port_choice: [{ req: TelemetryPortChoiceRequest }, TelemetryStatus];
  telemetry_recordings: [Record<string, never>, TelemetryRecordings];
  telemetry_recording_delete: [{ req: TelemetryRecordingRef }, TelemetryRecordings];
  telemetry_replay_start: [{ req: TelemetryRecordingRef }, TelemetryStatus];
  telemetry_replay_control: [{ req: TelemetryReplayControl }, TelemetryStatus];
  telemetry_alerts: [Record<string, never>, TelemetryAlerts];
  telemetry_alerts_configure: [{ req: TelemetryAlertSettings }, TelemetryAlerts];
  telemetry_alerts_mute: [{ req: TelemetryAlertsMute }, TelemetryAlerts];
  telemetry_alert_test: [{ req: TelemetryAlertTestRequest }, TelemetryAlert];
  telemetry_sounds: [Record<string, never>, TelemetrySoundLibrary];
  telemetry_sound_import: [Record<string, never>, TelemetrySoundLibrary];
  telemetry_sound_rename: [{ req: TelemetrySoundRename }, TelemetrySoundLibrary];
  telemetry_sound_delete: [{ req: TelemetrySoundRef }, TelemetrySoundLibrary];
  telemetry_sound_data: [{ req: TelemetrySoundRef }, TelemetrySoundData];
  telemetry_log_watches: [Record<string, never>, TelemetryLogWatches];
  telemetry_log_watch_save: [{ req: TelemetryLogWatch }, TelemetryLogWatches];
  telemetry_log_watch_remove: [{ req: { slot: number } }, TelemetryLogWatches];
  telemetry_log_watch_test: [{ req: { pattern: string } }, TelemetryLogWatchResult];
  telemetry_gamelog: [Record<string, never>, GameLogView | null];
  telemetry_people_clear: [Record<string, never>, GameLogView | null];
  telemetry_sessions: [Record<string, never>, TelemetrySessions];
  telemetry_sessions_clear: [Record<string, never>, TelemetrySessions];
  telemetry_usage: [Record<string, never>, TelemetryUsage];
  telemetry_missions: [Record<string, never>, MissionsView | null];
  telemetry_mission_history: [Record<string, never>, TelemetryMissionHistory];
  telemetry_mission_history_clear: [Record<string, never>, TelemetryMissionHistory];
  telemetry_mission_cooldowns: [Record<string, never>, MissionCooldowns | null];
  telemetry_control_states: [Record<string, never>, TelemetryControlStates];
  telemetry_signals: [Record<string, never>, TelemetrySignals];
  telemetry_bridge_status: [Record<string, never>, TelemetryBridgeStatus];
  telemetry_bridge_configure: [{ req: TelemetryBridgeSettings }, TelemetryBridgeStatus];
  telemetry_bridge_triggers: [{ req: TelemetryBridgeTriggers }, TelemetryBridgeStatus];
  telemetry_release: [Record<string, never>, TelemetryStatus];
  telemetry_display_open: [{ req: DisplayOpenRequest; focus?: boolean; slot?: DisplaySlot; place?: boolean }, DisplayStatus];
  telemetry_display_close: [{ slot?: DisplaySlot }, DisplayStatus];
  telemetry_display_status: [{ slot?: DisplaySlot }, DisplayStatus];
  telemetry_display_windows: [Record<string, never>, DisplayWindow[]];
  telemetry_display_mode: [{ req: DisplayModeRequest; slot?: DisplaySlot }, DisplayStatus];
  telemetry_display_monitors: [Record<string, never>, DisplayMonitors];
}

/** Same order as `TELEMETRY_COMMAND_NAMES` in contract/telemetry.rs (a Rust test compares them). */
export const TELEMETRY_COMMANDS = [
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
] as const satisfies readonly (keyof TelemetryCommandMap)[];

const none = {} as Record<string, never>;

export const telemetryApi = {
  status: () => call('telemetry_status', none),
  /** Saves the switches and changes the target's USER.cfg; off releases every line and stops the stream. */
  configure: (req: TelemetryConfigureRequest) => call('telemetry_configure', { req }),
  /** Streams one channel; events arrive through `onTelemetry`. */
  start: (req: ChannelRef) => call('telemetry_start', { req }),
  /** The explicit stop (Stop, Back to live): for every window. */
  stop: () => call('telemetry_stop', none),
  /** This window's view closed: the stream stops only if no other window (the telemetry display) still holds it. */
  release: () => call('telemetry_release', none),
  /**
   * Open a display (`slot`) at its last size and place, or bring it to the front.
   * `focus` false: opened without taking the focus (the open when the game starts; an open one is left as it is).
   * `place`: an open one goes where `req` says, by opening again there (a display set).
   */
  displayOpen: (req: DisplayOpenRequest, o: { slot: DisplaySlot; focus?: boolean; place?: boolean }) => call('telemetry_display_open', { req, ...o }),
  displayClose: (slot: DisplaySlot) => call('telemetry_display_close', { slot }),
  displayStatus: (slot: DisplaySlot) => call('telemetry_display_status', { slot }),
  /** The open displays with their monitors (the main window only). */
  displayWindows: () => call('telemetry_display_windows', none),
  /** Windowed, borderless or fullscreen for the open display (closed: nothing; display.rs `set_mode`). */
  displayMode: (req: DisplayModeRequest, slot: DisplaySlot) => call('telemetry_display_mode', { req, slot }),
  /** The monitors there are now, and whether the app may place the window (not under Wayland). */
  displayMonitors: () => call('telemetry_display_monitors', none),
  actions: () => call('telemetry_actions', none),
  trigger: (req: TelemetryTriggerRequest) => call('telemetry_trigger', { req }),
  /** The graphs' history since the last answer (`epoch`/`since_ms` of it; null for all). */
  history: (req: TelemetryHistoryRequest) => call('telemetry_history', { req }),
  /** "Record sessions" on or off (saved; off ends a recording in progress). */
  record: (on: boolean) => call('telemetry_record', { req: { on } }),
  /** Hold a typed passphrase for the streamed channel (memory only, this app session); null forgets it. */
  passphrase: (value: string | null) => call('telemetry_passphrase', { req: { value } }),
  /** "Remember passphrase on this PC" on (a typed one held now is kept at once) or off (every remembered one forgotten). */
  rememberPassphrase: (on: boolean) => call('telemetry_passphrase_remember', { req: { on } }),
  /** Forget every remembered passphrase; the switch stays. */
  forgetPassphrases: () => call('telemetry_passphrase_forget', none),
  /** The answer to the port notice; the stream follows it at once. */
  portChoice: (req: TelemetryPortChoiceRequest) => call('telemetry_port_choice', { req }),
  recordings: () => call('telemetry_recordings', none),
  deleteRecording: (name: string) => call('telemetry_recording_delete', { req: { name } }),
  /** Plays a recording into the screen in place of the stream; events arrive through `onTelemetry`. */
  replayStart: (name: string) => call('telemetry_replay_start', { req: { name } }),
  replayControl: (req: TelemetryReplayControl) => call('telemetry_replay_control', { req }),
  alerts: () => call('telemetry_alerts', none),
  /** Notifications, sounds and every rule override (a misfit refuses the whole request). */
  configureAlerts: (req: TelemetryAlertSettings) => call('telemetry_alerts_configure', { req }),
  /** The quick Mute: only that switch, from what is saved now (never a window's older copy). */
  muteAlerts: (muted: boolean) => call('telemetry_alerts_mute', { req: { muted } }),
  /** Sound on for every alert, or the critical ones only; also chooses "In app + sound". */
  soundOn: (critical_only: boolean) => call('telemetry_alerts_mute', { req: { muted: false, critical_only } }),
  /** A rule id, or `event:<kind>` for a Game.log event's sound. */
  testAlert: (req: TelemetryAlertTestRequest) => call('telemetry_alert_test', { req }),
  /** The user's own alert sounds (copies in the app's data folder). */
  sounds: () => call('telemetry_sounds', none),
  /** Opens the file dialog on the Rust side and copies the pick in (`cancelled` when none). */
  importSound: () => call('telemetry_sound_import', none),
  renameSound: (req: TelemetrySoundRename) => call('telemetry_sound_rename', { req }),
  deleteSound: (id: string) => call('telemetry_sound_delete', { req: { id } }),
  /** A library sound's bytes by id (base64). */
  soundData: (id: string) => call('telemetry_sound_data', { req: { id } }),
  /** The user's Game.log watches (config.toml on this PC only). */
  logWatches: () => call('telemetry_log_watches', none),
  saveLogWatch: (req: TelemetryLogWatch) => call('telemetry_log_watch_save', { req }),
  removeLogWatch: (slot: number) => call('telemetry_log_watch_remove', { req: { slot } }),
  /** Reads the current Game.log once; the only answer with lines of it. Nothing of it is kept. */
  testLogWatch: (pattern: string) => call('telemetry_log_watch_test', { req: { pattern } }),
  /** The Game.log view now (null while the reader does not run). */
  gamelog: () => call('telemetry_gamelog', none),
  /** Forget every person the People panel lists. */
  clearPeople: () => call('telemetry_people_clear', none),
  /** The server and shard join history, newest first. */
  sessions: () => call('telemetry_sessions', none),
  clearSessions: () => call('telemetry_sessions_clear', none),
  /** The long-term totals: menu and arena time, launches, seat time and flights per ship. */
  usage: () => call('telemetry_usage', none),
  /** The contracts Game.log names (null while the reader does not run or "Missions" is off). */
  missions: () => call('telemetry_missions', none),
  /** The runs that ended, kept in the data folder, newest end first (works with the reader off). */
  missionHistory: () => call('telemetry_mission_history', none),
  /** Forget the whole mission history for good (a log read again brings none of it back). */
  clearMissionHistory: () => call('telemetry_mission_history_clear', none),
  /** When the contracts you finished come back (null while the reader does not run or "Missions" is off). */
  missionCooldowns: () => call('telemetry_mission_cooldowns', none),
  /** Every mapped action's state on the latest frame (poll while the Actions panel shows). */
  controlStates: () => call('telemetry_control_states', none),
  /** Every plain signal's latest value (poll while a custom panel shows; lib/stores/signals.svelte.ts). */
  signals: () => call('telemetry_signals', none),
  /** The telemetry bridge's switch, port and state (poll while its card shows). */
  bridgeStatus: () => call('telemetry_bridge_status', none),
  /** Save the bridge's switch and port; the server starts, moves or stops to match. */
  configureBridge: (req: TelemetryBridgeSettings) => call('telemetry_bridge_configure', { req }),
  /** Save key presses from the bridge and the approved dangerous actions. */
  bridgeTriggers: (req: TelemetryBridgeTriggers) => call('telemetry_bridge_triggers', { req }),
};
