/**
 * A game identifier in words (`humanName`), apart from telemetry.ts, so a page that only names an
 * action does not load the rest of it. Pure; node tests (tests/telemetry.test.ts).
 */
/**
 * Readable names for the game's actions and categories whose raw name reads badly (a camelCase
 * identifier, a run-together word, a prefix, an acronym). Every other name goes through the
 * fallback in `humanName`. Emotes are "Emote: At ease" here; the Actions page's Emotes group
 * shows them without the prefix (`emoteWord`).
 */
const NAME: Readonly<Record<string, string>> = {
  // Categories (the Actions page's and tab's group headings).
  lights_controller: 'Lights', player: 'On foot', player_choice: 'Inventory', player_emotes: 'Emotes',
  player_input_optical_tracking: 'Head tracking and VR', seat_general: 'Seat, doors and modes', spaceship_docking: 'Docking',
  spaceship_general: 'Ship', spaceship_mining: 'Mining', spaceship_movement: 'Flight', spaceship_power: 'Power',
  spaceship_quantum: 'Quantum', spaceship_radar: 'Radar', spaceship_salvage: 'Salvage', spaceship_scanning: 'Scanning',
  spaceship_target_hailing: 'Hailing', spaceship_weapons: 'Weapons', spaceship_hud: 'HUD', spaceship_operator_modes: 'Operator modes',
  // On foot.
  mobiglas: 'Mobiglas', toggleEquipHelmet: 'Helmet on / off', toggle_flashlight: 'Flashlight', v_starmap: 'Starmap',
  visor_wipe: 'Visor wipe', pc_pit_inventory: 'Inventory',
  // Head tracking and VR.
  foip_cyclechannel: 'FOIP: cycle channel', foip_viewownplayer: 'FOIP: view own face', headtrack_enabled: 'Head tracking on / off',
  headtrack_recenter_device: 'Recenter head tracking', hmd_recenter: 'Recenter VR headset', hmd_theater_mode_toggle: 'VR theater mode',
  hmd_toggle: 'VR headset on / off',
  // Run-together words.
  v_flightready: 'Flight ready', v_ifcs_reset_gmeter_max: 'Reset peak G',
  // Ship actions, in the words of their button (`ACTION_WORDS` names the cockpit's own first):
  // what a press does, never "toggle" or "set" from the identifier; on, off and on / off.
  v_close_all_doors: 'Close doors', v_open_all_doors: 'Open doors', v_toggle_all_doors: 'Doors open / close',
  v_lock_all_doors: 'Lock doors', v_unlock_all_doors: 'Unlock doors', v_toggle_all_doorlocks: 'Doors lock / unlock',
  v_lock_all_ports: 'Lock ports', v_unlock_all_ports: 'Unlock ports', v_toggle_all_portlocks: 'Ports lock / unlock',
  v_light_amplification_on: 'Light amp on', v_light_amplification_off: 'Light amp off', v_light_amplification_toggle: 'Light amp on / off',
  v_operator_mode_cycle_back: 'Previous operator mode', v_operator_mode_cycle_forward: 'Next operator mode',
  v_toggle_docking_request: 'Docking request', v_toggle_mining_laser_type: 'Mining laser type',
  v_mining_use_consumable1: 'Mining consumable 1', v_mining_use_consumable2: 'Mining consumable 2', v_mining_use_consumable3: 'Mining consumable 3',
  v_mining_use_permanent_modifier: 'Mining modifier',
  v_flight_advanced_hud_on: 'Adv. HUD on', v_flight_advanced_hud_off: 'Adv. HUD off', v_flight_advanced_hud_toggle: 'Adv. HUD on / off',
  v_ifcs_command_on: 'Command on', v_ifcs_command_off: 'Command off', v_ifcs_command_toggle: 'Command on / off',
  v_ifcs_core_on: 'IFCS on', v_ifcs_core_off: 'IFCS off', v_ifcs_core_toggle: 'IFCS on / off',
  v_ifcs_gravity_compensation_on: 'Gravity comp on', v_ifcs_gravity_compensation_off: 'Gravity comp off', v_ifcs_gravity_compensation_toggle: 'Gravity comp on / off',
  v_ifcs_speed_limiter_on: 'Speed limiter on', v_ifcs_speed_limiter_off: 'Speed limiter off', v_ifcs_speed_limiter_toggle: 'Speed limiter on / off',
  v_ifcs_speed_limiter_up: 'Speed limit up', v_ifcs_speed_limiter_down: 'Speed limit down',
  v_ifcs_stability_on: 'Stability on', v_ifcs_stability_off: 'Stability off', v_ifcs_stability_toggle: 'Stability on / off',
  v_ifcs_toggle_esp: 'ESP on / off',
  v_ifcs_vector_decoupling_on: 'Decoupled on', v_ifcs_vector_decoupling_off: 'Decoupled off', v_ifcs_vector_decoupling_toggle: 'Decoupled on / off',
  v_ifcs_wind_compensation_on: 'Wind comp on', v_ifcs_wind_compensation_off: 'Wind comp off', v_ifcs_wind_compensation_toggle: 'Wind comp on / off',
  v_ifcs_throttle_swap_mode: 'Throttle mode swap', v_ifcs_throttle_set_sticky: 'Sticky throttle', v_ifcs_throttle_set_normal: 'Normal throttle',
  v_master_mode_cycle: 'Cycle mode', v_transform_cycle: 'Cycle transform', v_transform_deploy: 'Transform deploy', v_transform_retract: 'Transform retract',
  v_vtol_on: 'VTOL on', v_vtol_off: 'VTOL off', v_vtol_toggle: 'VTOL on / off',
  v_salvage_toggle_gimbal_mode: 'Salvage gimbal mode', v_salvage_toggle_beam_spacing_axis: 'Beam spacing axis',
  tractor_beam_vehicle_increase_distance: 'Tractor beam farther', tractor_beam_vehicle_decrease_distance: 'Tractor beam closer',
  v_scanning_trigger_scan: 'Scan', v_inc_scan_focus_level: 'Scan focus +', v_dec_scan_focus_level: 'Scan focus -', v_target_hail: 'Hail target',
  v_weapon_gimbals_state_set_locked: 'Gimbals locked', v_weapon_gimbals_state_set_unlocked: 'Gimbals unlocked', v_weapon_gimbals_state_toggle: 'Gimbals lock / unlock',
  v_weapon_pip_combination_type_set_combined_weapon_group: 'Pips combined', v_weapon_pip_combination_type_set_single: 'Pips single', v_weapon_pip_combination_type_toggle: 'Pip grouping',
  v_weapon_pip_fade_on: 'Pip fade on', v_weapon_pip_fade_off: 'Pip fade off', v_weapon_pip_fade_toggle: 'Pip fade on / off',
  v_weapon_pip_prec_line_on: 'Precision lines on', v_weapon_pip_prec_line_off: 'Precision lines off', v_weapon_pip_prec_line_toggle: 'Precision lines on / off',
  v_weapon_pip_set_lead: 'Pip lead', v_weapon_pip_set_lag: 'Pip lag', v_weapon_pip_toggle_lead_lag: 'Pip lead / lag',
  v_weapon_staggered_fire_on: 'Stagger on', v_weapon_staggered_fire_off: 'Stagger off', v_weapon_staggered_fire_toggle: 'Stagger on / off',
  v_weapon_ui_scale_on: 'Magnify on', v_weapon_ui_scale_off: 'Magnify off', v_weapon_ui_scale_toggle: 'Magnify on / off',
};
/** The fallback's words in their usual spelling. */
const WORD: Readonly<Record<string, string>> = {
  ifcs: 'IFCS', atc: 'ATC', esp: 'ESP', hud: 'HUD', vtol: 'VTOL', ui: 'UI', hmd: 'VR headset', foip: 'FOIP', qdrive: 'quantum drive',
  gmeter: 'G-meter', gforce: 'G-force', gsafe: 'G-safe', doorlocks: 'door locks', portlocks: 'port locks', atease: 'at ease',
  consumable1: 'consumable 1', consumable2: 'consumable 2', consumable3: 'consumable 3', scm: 'SCM', nav: 'NAV', pip: 'pip',
  inc: 'increase', dec: 'decrease', prec: 'precision',
};

/**
 * A game identifier in words, never the raw identifier: a cockpit action's plain words
 * (`ACTION_WORDS`), a known name (`NAME`), else the words
 * split at underscores and camelCase, a leading `v_` dropped, acronyms spelled (`WORD`), the first
 * letter capital. `spaceship_power` "Power", `v_power_toggle_shields` "Shields",
 * `toggleEquipHelmet` "Helmet on / off", `emote_atease` "Emote: At ease".
 */
export function humanName(id: string): string {
  // Own keys only: `constructor` or `__proto__` (valid action names) are not table entries.
  const known = (Object.hasOwn(ACTION_WORDS, id) ? ACTION_WORDS[id] : undefined) ?? (Object.hasOwn(NAME, id) ? NAME[id] : undefined);
  if (known) return known;
  if (/^emote_/.test(id)) return `Emote: ${emoteWord(id)}`;
  return words(id.replace(/^v_/, '')) || id;
}

/** An emote without its prefix, for the Emotes group: `emote_atease` "At ease". */
export function emoteWord(id: string): string {
  return words(id.replace(/^emote_/, '')) || id;
}

function words(raw: string): string {
  const parts = raw
    .replace(/([a-z0-9])([A-Z])/g, '$1 $2')
    .split(/[_\s]+/)
    .filter(Boolean)
    .map((w) => (Object.hasOwn(WORD, w.toLowerCase()) ? WORD[w.toLowerCase()] : undefined) ?? w.toLowerCase());
  const s = parts.join(' ').trim();
  return s ? s[0]!.toUpperCase() + s.slice(1) : '';
}

/**
 * The cockpit's actions in plain words, what a press does (the status line's "Thrusters off:
 * sent."), and the dangerous ones' dialog question; other actions keep their `humanName`.
 */
export const ACTION_WORDS: Readonly<Record<string, string>> = {
  v_lights: 'Lights', v_lights_on: 'Lights on', v_lights_off: 'Lights off',
  v_toggle_landing_system: 'Gear', v_deploy_landing_system: 'Gear down', v_retract_landing_system: 'Gear up',
  v_master_mode_set_nav: 'NAV mode', v_master_mode_set_scm: 'SCM mode',
  v_power_toggle_shields: 'Shields', v_power_set_shields_on: 'Shields on', v_power_set_shields_off: 'Shields off',
  v_power_toggle_weapons: 'Weapons', v_power_set_weapons_on: 'Weapons on', v_power_set_weapons_off: 'Weapons off',
  v_power_toggle_thrusters: 'Thrusters on or off', v_power_set_thrusters_on: 'Thrusters on', v_power_set_thrusters_off: 'Thrusters off',
  v_power_toggle: 'Power on or off', v_power_set_on: 'Power on', v_power_set_off: 'Power off',
  v_ifcs_toggle_gforce_safety: 'G-safe', v_ifcs_gsafe_on: 'G-safe on', v_ifcs_gsafe_off: 'G-safe off',
  v_ifcs_reset_gmeter_max: 'Peak G reset',
  v_ifcs_proximity_assist_toggle: 'Prox assist', v_ifcs_proximity_assist_on: 'Prox assist on', v_ifcs_proximity_assist_off: 'Prox assist off',
  v_invoke_ping: 'Radar ping', v_toggle_qdrive_engagement: 'Quantum drive',
};
