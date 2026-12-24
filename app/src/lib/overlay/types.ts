/**
 * What the stream overlay's event stream carries (app/src-tauri/src/overlay.rs and
 * overlay/project.rs build every value by allowlist; the page gets nothing else). Kept apart from
 * lib/contract so the overlay bundle imports no contract code.
 */

export type Corner = 'tl' | 'tr' | 'bl' | 'br' | 'top' | 'bottom' | 'left' | 'right' | 'center';
export type OverlayTheme = 'hud' | 'dark' | 'light';
export type HideShow = 'hide' | 'show';
export type Stale = 'hide' | 'dim';
/** `shields`, `hull_fuel` and `speed` are parts of the ship bar placed alone; all read `bar`. */
export type WidgetName = 'bar' | 'shields' | 'hull_fuel' | 'speed' | 'alerts' | 'mission' | 'session';
/** Gauges and a shield diagram (`graphic`, the default) or label and value text (`text`). */
export type Style = 'graphic' | 'text';
/** The frames' colour and shape: the overlay's own, or the ship maker's (only when served). */
export type Accent = 'default' | 'maker';
export type OnOff = 'on' | 'off';
/** A cockpit lamp's state (`bar.systems`). */
export type LampWord = 'off' | 'nominal' | 'minor' | 'major' | 'unknown';
/** The system lamps the projection serves. */
export type SystemKey = 'pwr' | 'wpn' | 'thr' | 'shld' | 'cool' | 'qdrv';
export type Link = 'streaming' | 'idle' | 'replay' | 'sample';
export type Severity = 'info' | 'warn' | 'critical';

/** How an overlay looks; every field is also a URL option (lib/overlay/options.ts). */
export interface Cosmetics {
  w: number;
  h: number;
  corner: Corner;
  theme: OverlayTheme;
  bg: number;
  scale: number;
  stale: Stale;
  foot: HideShow;
  empty: HideShow;
  style: Style;
  accent: Accent;
  /** Short motion (LOW pulse, shield hit flash, alerts sliding in); also off under reduced motion. */
  anim: OnOff;
}

/** `hello.overlay` and `config`. */
export interface OverlayConfig {
  id: string;
  widgets: WidgetName[];
  cosmetics: Cosmetics;
  /** "Play alert sounds in the overlay" is on and the overlay shows alerts (absent from an older app: off). */
  sound?: boolean;
}

export interface Hello {
  v: number;
  build: string;
  overlay: OverlayConfig;
}

/** `bar`: the ship status bar's values (0..1 fractions; null: not known). */
export interface BarData {
  mode: 'ship' | 'foot' | 'away';
  class: string | null;
  seat_pilot: boolean;
  speed: number | null;
  g: number | null;
  hull: number | null;
  shield: number | null;
  hydrogen: number | null;
  quantum_fuel: number | null;
  qt_state: string | null;
  qt_eta_s: number | null;
  health: number | null;
  oxygen: number | null;
  /** 0..1 per shield face (F1..Fn; the order is not confirmed for every ship). */
  shield_faces: number[];
  /** The shield emitters are switched off. */
  shield_off: boolean;
  /** Quantum drive spool, 0..1; null without quantum data. */
  qt_spool: number | null;
  /** The system lamps the frame has. */
  systems: Partial<Record<SystemKey, LampWord>>;
  /** Only when the overlay's saved accent is the ship maker's: maker id, `other`, or null (no ship). */
  maker?: string | null;
  /** Only with their privacy switches on. */
  ship_name?: string;
  place?: string;
  qt_destination?: string;
  crime_stat?: number;
}

/**
 * What an alert plays on an overlay with alert sounds (overlay/project.rs `overlay_sound`): the
 * PC's plan without its words. `spoken`: the plan speaks; the page plays `voice` (a bundled
 * pack's line) or else the stand-in tone, never this computer's voice.
 */
export interface AlertSound {
  tone: string | null;
  voice: { pack: string; rule: string } | null;
  fallback_tone: string;
  spoken: boolean;
}

export interface AlertData {
  seq: number;
  rule: string;
  severity: Severity;
  title: string;
  text?: string;
  ttl_ms: number;
  /** Only on an overlay that plays alert sounds, and only when the PC has a sound for it. */
  sound?: AlertSound;
}

export interface MissionData {
  tracked: boolean;
  title?: string;
  objective?: string;
  done?: number;
  total?: number;
  ends_at_ms?: number;
  reward_auec?: number;
  blueprint_count?: number;
}

export interface SessionData {
  played_s: number | null;
  deaths: number | null;
  ships_lost: number | null;
  missions_done: number | null;
  missions_accepted: number | null;
  kills?: number;
  earned?: number | null;
  net?: number | null;
  partial?: boolean;
  shard?: string;
  shard_count?: number;
  handle?: string;
}
