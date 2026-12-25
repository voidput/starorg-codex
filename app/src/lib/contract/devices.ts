/**
 * Device lights in contract form (app/src-tauri/src/contract/devices.rs;
 * docs/plans/specs/v2-devices-and-bindings.md, section 11): the devices the registry knows or
 * the channel's profile remembers, their lights, what each binding shows, and the commands
 * that change them. Re-exported by types.ts.
 *
 * Everything is off unless the user turns `[experimental] devices` on. Layout files and the
 * diagnostics report never carry a serial number.
 */
import type { ChannelRef } from './types';
import { call } from './client';

/** Event name of [`DevicesEvent`]: a device came, went or changed state, or a light's shown state changed. */
export const DEVICES_EVENT = 'devices';

export interface DevicesEvent {
  /** `devices` or `outputs`. */
  reason: string;
}

export type DevicesAvailability = 'available' | 'not_in_this_build' | 'store_build';

export type DeviceProviderState = 'running' | 'off' | 'waiting' | 'failed' | 'unavailable';

export interface DeviceProvider {
  state: DeviceProviderState;
  /** The provider's own reason, shown as is. */
  reason: string | null;
  /** Live telemetry's Settings anchor. */
  setup: string | null;
}

export type DeviceStateName = 'connected' | 'disconnected' | 'no_access' | 'busy' | 'error' | 'refused';

export type DeviceMode = 'live' | 'idle' | 'released' | 'unbound';

export type DeviceIdle = 'release' | 'off';

export type DeviceSource = 'game' | 'replay' | 'mock';

export type DeviceSupportStatus = 'measured' | 'untested' | 'unknown' | 'no_leds';

/** The driver's own card for a device (Virpil). No serial. */
export interface DeviceSupport {
  plugin: string;
  status: DeviceSupportStatus;
  model: string | null;
  leds: number;
  report_len: number | null;
  frames: number;
  resets: number;
  last_error: string | null;
  tried: boolean;
  /** False while the driver's byte layout is not measured in: its lights do nothing yet. */
  lights_work: boolean;
}

export interface DeviceSummary {
  /** The key in the profile (with the serial when the device has one). */
  id: string;
  /** The same without the serial. */
  model_id: string;
  label: string | null;
  model: string | null;
  state: DeviceStateName;
  remembered: boolean;
  connected: number;
  bound: number;
  mode: DeviceMode | null;
  support: DeviceSupport | null;
}

export interface DevicesStatus {
  channel: ChannelRef;
  availability: DevicesAvailability;
  enabled: boolean;
  /** The device plugin can light anything at all in this version: while false no text says that lights follow the game. */
  lights_work: boolean;
  provider: DeviceProvider;
  driving: ChannelRef | null;
  read_only: boolean;
  load_error: string | null;
  warnings: string[];
  devices: DeviceSummary[];
}

export type OutputShown =
  | { kind: 'release' }
  | { kind: 'off' }
  | { kind: 'colour'; colour: string }
  | { kind: 'level'; level: number }
  | { kind: 'text'; text: string };

export type OutputKindName = 'indicator' | 'level' | 'text' | 'image' | 'haptic';

export interface DeviceOutput {
  id: string;
  label: string;
  kind: OutputKindName;
  /** Every colour this light can show (`#rrggbb`), the swatch grid. */
  colours: string[];
  steps: number | null;
  chars: number | null;
  bindable: boolean;
  shown: OutputShown;
  testing: boolean;
  bindings: number;
}

export interface DeviceGroup {
  name: string;
  outputs: string[];
}

export interface LinuxRule {
  file: string;
  rule: string;
  commands: string[];
  note: string;
}

export interface DeviceOptions {
  label: string | null;
  idle: DeviceIdle;
  accept: DeviceSource[];
}

export interface DeviceDetail {
  device: DeviceSummary;
  mapped: boolean;
  outputs: DeviceOutput[];
  groups: DeviceGroup[];
  linux_rule: LinuxRule | null;
  options: DeviceOptions;
  read_only: boolean;
}

export type RuleWhen =
  | { kind: 'state'; key: string }
  | { kind: 'caution' }
  | { kind: 'no_value' }
  | { kind: 'active' }
  | { kind: 'below'; value: number }
  | { kind: 'at_least'; value: number }
  | { kind: 'any' };

export type RuleBlink = 'none' | 'slow' | 'fast';

export interface BindingRule {
  when: RuleWhen;
  /** `#rrggbb`, `off`, `release`, `pass`, `level` or `text`. */
  show: string;
  blink: RuleBlink;
  /** The colour the light will really show; ignored on input. */
  shown?: string | null;
}

export interface DefaultLine {
  text: string;
  show: string;
  blink: RuleBlink;
  shown: string | null;
}

export type BindingSkip = 'unknown_signal' | 'no_such_output' | 'identity_signal' | 'not_bindable';

export interface DeviceBinding {
  index: number;
  output: string;
  signal: string;
  enabled: boolean;
  priority: number | null;
  effective_priority: number;
  rules: BindingRule[] | null;
  defaults: DefaultLine[];
  seed: BindingRule[];
  skipped: BindingSkip | null;
  verified: boolean;
}

export interface DeviceBindings {
  device: string;
  read_only: boolean;
  bindings: DeviceBinding[];
}

export interface SignalInfo {
  id: string;
  family: string;
  kind: string;
  class: string;
  verified: boolean;
  states: string[];
  unit: string | null;
  severity: string | null;
  needs_ship: boolean;
  bindable: boolean;
}

export interface SignalsCatalogue {
  version: number;
  signals: SignalInfo[];
}

export interface BindingInput {
  output: string;
  signal: string;
  enabled?: boolean;
  priority?: number | null;
  rules?: BindingRule[] | null;
}

export interface DeviceRequest {
  channel: ChannelRef;
  device: string;
}

/** The binding the screen showed at an index; another one there now refuses the change (`stale`). */
export interface BindingExpect {
  output: string;
  signal: string;
}

export interface DeviceBindingSaveRequest extends DeviceRequest {
  binding: BindingInput;
  index?: number | null;
  /** Needed with `index`. */
  expect?: BindingExpect | null;
}

export interface DeviceBindingDeleteRequest extends DeviceRequest {
  index: number;
  expect: BindingExpect;
}

export interface DeviceOptionsRequest extends DeviceRequest {
  label: string | null;
  idle: DeviceIdle;
  accept: DeviceSource[];
}

export interface LayoutSkipped {
  output: string;
  signal: string;
  why: BindingSkip;
}

export interface DeviceLayoutExport {
  /** `null`: the save dialog was cancelled. */
  path: string | null;
  file_name: string;
  lights: number;
}

export interface LayoutPreview {
  token: string;
  model: string | null;
  lights: number;
  replaces: number;
  skipped: LayoutSkipped[];
  warnings: string[];
}

/** A preview first; with its token, the device's bindings. Both `null`: cancelled. */
export interface DeviceLayoutImport {
  preview: LayoutPreview | null;
  bindings: DeviceBindings | null;
}

export interface DeviceCommandMap {
  devices_list: [{ req: { channel: ChannelRef } }, DevicesStatus];
  device_outputs: [{ req: DeviceRequest }, DeviceDetail];
  device_bindings: [{ req: DeviceRequest }, DeviceBindings];
  device_binding_save: [{ req: DeviceBindingSaveRequest }, DeviceBindings];
  device_binding_delete: [{ req: DeviceBindingDeleteRequest }, DeviceBindings];
  device_options_save: [{ req: DeviceOptionsRequest }, DeviceDetail];
  device_forget: [{ req: DeviceRequest }, DevicesStatus];
  device_test_output: [{ req: { device: string; output: string } }, null];
  device_retry: [{ req: DeviceRequest }, DevicesStatus];
  device_try: [{ req: { device: string; works: boolean } }, null];
  device_layout_export: [{ req: DeviceRequest }, DeviceLayoutExport];
  device_layout_import: [{ req: DeviceRequest & { token?: string | null } }, DeviceLayoutImport];
  device_bindings_copy: [{ req: { from: ChannelRef; to: ChannelRef } }, DevicesStatus];
  signals_catalogue: [Record<string, never>, SignalsCatalogue];
}

/** Same order as `DEVICE_COMMAND_NAMES` in contract/devices.rs (a Rust test compares them). */
export const DEVICE_COMMANDS = [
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
] as const satisfies readonly (keyof DeviceCommandMap)[];

const none = {} as Record<string, never>;

type BindingAt = Pick<DeviceBinding, 'index' | 'output' | 'signal'>;
const expectOf = (b: BindingAt): BindingExpect => ({ output: b.output, signal: b.signal });

export const devicesApi = {
  list: (channel: ChannelRef) => call('devices_list', { req: { channel } }),
  outputs: (channel: ChannelRef, device: string) => call('device_outputs', { req: { channel, device } }),
  bindings: (channel: ChannelRef, device: string) => call('device_bindings', { req: { channel, device } }),
  /** Adds a binding, or with `at` replaces that one. */
  save: (channel: ChannelRef, device: string, binding: BindingInput, at: BindingAt | null = null) => call('device_binding_save', { req: { channel, device, binding, index: at?.index ?? null, expect: at ? expectOf(at) : null } }),
  remove: (channel: ChannelRef, device: string, at: BindingAt) => call('device_binding_delete', { req: { channel, device, index: at.index, expect: expectOf(at) } }),
  options: (channel: ChannelRef, device: string, o: DeviceOptions) => call('device_options_save', { req: { channel, device, ...o } }),
  forget: (channel: ChannelRef, device: string) => call('device_forget', { req: { channel, device } }),
  test: (device: string, output: string) => call('device_test_output', { req: { device, output } }),
  retry: (channel: ChannelRef, device: string) => call('device_retry', { req: { channel, device } }),
  tryDevice: (device: string, works: boolean) => call('device_try', { req: { device, works } }),
  exportLayout: (channel: ChannelRef, device: string) => call('device_layout_export', { req: { channel, device } }),
  importLayout: (channel: ChannelRef, device: string, token: string | null = null) => call('device_layout_import', { req: { channel, device, token } }),
  copy: (from: ChannelRef, to: ChannelRef) => call('device_bindings_copy', { req: { from, to } }),
  catalogue: () => call('signals_catalogue', none),
};
