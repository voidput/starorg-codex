/**
 * The telemetry bridge card (Settings -> Advanced -> Experimental -> Telemetry bridge): plain-word status,
 * the port check and the stream count. Pure, so node tests can run it. The bridge itself is
 * app/src-tauri/src/bridge.rs (docs/telemetry-bridge.md).
 */
import type { TelemetryBridgeStatus } from './contract/telemetry';
import type { StatusTone } from './format';

/** Shown above the switch, always: what turning it on means. */
export const BRIDGE_WARNING =
  'While the bridge is on, any program on this PC can read your live telemetry, without a password. Programs on other computers cannot reach it.';

/** Settings anchor of the card. */
export const BRIDGE_SECTION = 'telemetry-bridge';

export interface BridgeView {
  tone: StatusTone;
  label: string;
  sentence: string;
}

/** The status row: listening, port in use, failed, waiting for telemetry, or off. */
export function bridgeView(st: TelemetryBridgeStatus): BridgeView {
  switch (st.state) {
    case 'listening':
      return {
        tone: 'success',
        label: 'Listening',
        sentence: `Programs on this PC can read the telemetry at http://127.0.0.1:${st.listening_port ?? st.settings.port}.`,
      };
    case 'port_in_use':
      return {
        tone: 'destructive',
        label: 'Port in use',
        sentence: st.detail ?? `Port ${st.settings.port} is already in use by another program, so the bridge is off.`,
      };
    case 'failed':
      return { tone: 'destructive', label: 'Not started', sentence: st.detail ?? 'The bridge could not start.' };
    case 'waiting':
      return { tone: 'info', label: 'Waiting for telemetry', sentence: st.detail ?? 'Waiting for Live telemetry.' };
    case 'off':
      return { tone: 'muted', label: 'Off', sentence: 'Nothing is served. Turn the switch on to let programs on this PC read the telemetry.' };
  }
}

/** "2 programs connected" (only the live event stream counts). */
export function streamsText(n: number): string {
  if (n <= 0) return 'No program is reading the live stream.';
  return n === 1 ? '1 program is reading the live stream.' : `${n} programs are reading the live stream.`;
}

/** The port typed in the field, or why it does not fit. */
export function parsePort(text: string, telemetryPort: number | null): { port: number } | { error: string } {
  const t = text.trim();
  const n = /^\d+$/.test(t) ? Number(t) : NaN;
  if (!Number.isInteger(n) || n < 1024 || n > 65535) return { error: 'The port is a number from 1024 to 65535.' };
  if (telemetryPort !== null && n === telemetryPort) return { error: `Port ${n} is the one Live telemetry gives the game. Choose another port for the bridge.` };
  return { port: n };
}

/** Shown under "Allow key presses from the bridge", always: what turning it on means. */
export const TRIGGERS_WARNING =
  'While this is on, any program on this PC can press game keys through the bridge, without a password. Only actions the game lists can be pressed, and only while "Allow game actions" in Live telemetry is on as well.';

/** Above the dangerous actions list. */
export const DANGEROUS_HINT =
  'These can destroy your ship, throw you out of it, cut its power or dump cargo. Programs are refused all of them unless you tick one here, and a program must still confirm each press. The Live telemetry screen asks you itself, whatever is ticked.';

/** Plain words for a dangerous action (the raw name is shown beside it). */
const DANGEROUS_WORDS: Record<string, string> = {
  v_self_destruct: 'Self destruct',
  v_eject: 'Eject',
  v_emergency_exit: 'Emergency exit',
  v_power_set_off: 'Power off',
  v_power_toggle: 'Power on or off',
  v_power_set_thrusters_off: 'Thrusters off',
  v_power_toggle_thrusters: 'Thrusters on or off',
  v_toggle_qdrive_engagement: 'Quantum drive on or off',
  v_jettison_volatile_cargo: 'Jettison volatile cargo',
};

export function dangerousLabel(action: string): string {
  return DANGEROUS_WORDS[action] ?? action;
}

/** Why key presses from the bridge are still refused while its switch is on, or null. */
export function triggersNote(st: TelemetryBridgeStatus): string | null {
  if (!st.triggers.allow_triggers) return null;
  if (!st.game_actions_on) return 'Key presses are refused for now: turn on "Allow game actions" in Live telemetry as well.';
  if (!st.settings.enabled) return 'Key presses are refused for now: the bridge itself is off.';
  return null;
}

/** The approved list with `action` ticked or unticked: sorted, no repeats. */
export function withApproval(approved: readonly string[], action: string, on: boolean): string[] {
  const set = new Set(approved);
  if (on) set.add(action);
  else set.delete(action);
  return [...set].sort();
}
