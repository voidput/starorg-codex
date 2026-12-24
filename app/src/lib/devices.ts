/**
 * Words and views for the Devices screen (docs/plans/specs/v2-devices-and-bindings.md, section
 * 12; v2-virpil-leds.md "First connect"): which state the screen is in and what it says, the
 * device list's lines, the layout's rows of dots, the signal picker, the rule editor's words and
 * the Virpil cards. Every string of the screen sits here. Pure: no store, no DOM, so node tests
 * read it.
 */
import type {
  BindingRule,
  BindingSkip,
  DeviceBinding,
  DeviceDetail,
  DeviceMode,
  DeviceOutput,
  DeviceSource,
  DeviceSummary,
  DeviceSupport,
  DevicesStatus,
  LayoutPreview,
  LinuxRule,
  OutputShown,
  RuleBlink,
  RuleWhen,
  SignalInfo,
} from './contract/devices';
import type { StatusTone } from './format';

/** The screen's top-level state, before any device is shown. */
export type ScreenState = 'unavailable' | 'store' | 'off' | 'provider' | 'empty' | 'list';

export const TEXT = {
  unavailable: 'Device lights are not part of this version.',
  store: 'Device lights are not part of the Microsoft Store version yet.',
  off: 'Devices are off. Turn them on in Settings to light your hardware from the game.',
  offNoLights: 'Devices are off. Turned on, this version lists your devices and keeps the lights you set up; no light changes yet.',
  about: "Experimental. Lights on your own hardware follow the game while it runs and go back to the device's own colours when it stops. Nothing is sent off this PC.",
  aboutNoLights: 'Experimental. This version lists your devices and lets you set up their lights. No light changes yet: nothing is sent to a device, and nothing off this PC.',
  boundNoLights: 'Your lights are set up and kept. They do not change yet in this version.',
  noBindingsNoLights: 'Click a light to choose what it will show once its lights work.',
  empty: 'No supported device found. Plug one in; it shows up here within a few seconds.',
  noBindings: 'Click a light to choose what it shows.',
  waiting: "Waiting for the game. Your lights show the device's own colours until then.",
  busy: 'Another program is using this device. Close it and press Try again.',
  error: 'The device stopped answering. Unplug it and plug it in again, or press Try again.',
  refused: 'The app stopped this device after it asked for something it may not do. The device plugin was stopped; see Settings → Add-ons → Plugins.',
  disconnected: 'Not connected. Its lights are kept for next time.',
  readOnly: 'These lights were set up in a newer version. They are shown here but cannot be changed.',
  unmappedNoLights: 'Positions for this model are not mapped yet.',
  unmapped: 'Positions for this model are not mapped yet. Use Test to find a light.',
  noAccess:
    'Linux does not let this app open the device yet. Save the rule below under the file name shown with it, run the two commands, then unplug the device and plug it in again. The app never changes system files for you.',
  noAccessOther: 'The system does not let this app open the device. Check that no other program holds it, then unplug it and plug it in again.',
  sameSettings: 'connected, same settings',
  openTelemetry: 'Open Live telemetry setup',
  openPlugins: 'Open Settings → Add-ons → Plugins',
  /** Virpil: what every Virpil card says while the driver's byte layout is not measured in. */
  noLightsYet:
    'Virpil lights do nothing yet. The app lists your device, but it sends nothing to it until support for its lights has been measured on real hardware and added in a later version. You can set up bindings now; they start working then.',
} as const;

/** Which state the screen shows before (or instead of) the device list. */
export function screenState(s: DevicesStatus | null): ScreenState {
  if (!s) return 'empty';
  if (s.availability === 'not_in_this_build') return 'unavailable';
  if (s.availability === 'store_build') return 'store';
  if (!s.enabled) return 'off';
  if (s.provider.state !== 'running') return 'provider';
  return Array.isArray(s.devices) && s.devices.length ? 'list' : 'empty';
}

/** A reason part as a sentence: first letter up, a full stop unless it has one. */
export function sentence(text: string): string {
  const t = text.trim();
  if (!t) return t;
  const s = t[0]!.toUpperCase() + t.slice(1);
  return /[.!?]$/.test(s) ? s : `${s}.`;
}

/** What the provider line says while Live telemetry is not running (the lights show the device's own colours). */
export function providerText(s: DevicesStatus): string {
  const p = s.provider;
  const own = s.lights_work ? " Your lights show the device's own colours until then." : '';
  switch (p.state) {
    case 'off':
      return s.lights_work ? `Live telemetry is off: the lights follow the game through it.${own}` : 'Live telemetry is off. Device lights need it.';
    case 'waiting':
      return `Waiting for Live telemetry${p.reason ? `: ${p.reason.trim().replace(/[.]$/, '')}` : ''}.${own}`;
    case 'failed':
      return `Live telemetry stopped after an error${p.reason ? `: ${p.reason.trim().replace(/[.]$/, '')}` : ''}.${own}`;
    case 'unavailable':
      return 'Live telemetry is not part of this version, and device lights need it.';
    case 'running':
      return '';
  }
}

/** "Lights for LIVE", and which channel drives the devices when it is another one. */
export function channelLine(s: DevicesStatus): string {
  const head = `Lights for ${s.channel.channel}`;
  if (s.driving && (s.driving.channel !== s.channel.channel || s.driving.install !== s.channel.install)) {
    if (!s.lights_work) return head;
    return `${head}. The game streams ${s.driving.channel} now, so its lights drive your devices.`;
  }
  return head;
}

/** The device's name on the screen: the user's label, else the model, else its id. */
export function deviceName(d: DeviceSummary): string {
  return d.label ?? d.model ?? (d.support ? 'Virpil device' : 'Device') + ` ${d.model_id}`;
}

export interface StateChip {
  label: string;
  tone: StatusTone;
}

/** The device's state as a text chip (never colour alone). */
export function stateChip(d: DeviceSummary): StateChip {
  switch (d.state) {
    case 'connected':
      return { label: 'Connected', tone: 'success' };
    case 'disconnected':
      return { label: 'Not connected', tone: 'muted' };
    case 'no_access':
      return { label: 'No permission', tone: 'warning' };
    case 'busy':
      return { label: 'In use', tone: 'warning' };
    case 'error':
      return { label: 'Not answering', tone: 'destructive' };
    case 'refused':
      return { label: 'Stopped', tone: 'destructive' };
  }
}

/** The list row's second line. */
export function rowLine(d: DeviceSummary): string {
  const parts: string[] = [];
  if (d.connected > 1) parts.push(`${d.connected} ${TEXT.sameSettings}`);
  if (d.label && d.model) parts.push(d.model);
  parts.push(d.bound === 1 ? '1 light bound' : `${d.bound} lights bound`);
  return parts.join(' · ');
}

/** Whether this device's lights can change at all: a driver that cannot send yet says no. */
export const lightsWork = (d: DeviceSummary): boolean => d.support?.lights_work ?? true;

/** What the device card says under its name: the state's text, or the engine's mode. */
export function deviceText(d: DeviceSummary, s: DevicesStatus | null, rule: LinuxRule | null): string | null {
  switch (d.state) {
    case 'disconnected':
      return TEXT.disconnected;
    case 'no_access':
      return rule ? TEXT.noAccess : TEXT.noAccessOther;
    case 'busy':
      return TEXT.busy;
    case 'error':
      return TEXT.error;
    case 'refused':
      return TEXT.refused;
    case 'connected':
      break;
  }
  if (!lightsWork(d)) return d.bound ? TEXT.boundNoLights : TEXT.noBindingsNoLights;
  if (s && s.provider.state !== 'running') return providerText(s);
  return modeText(d.mode, d.bound);
}

export function modeText(mode: DeviceMode | null, bound: number): string | null {
  if (!bound || mode === 'unbound') return TEXT.noBindings;
  switch (mode) {
    case 'idle':
      return TEXT.waiting;
    case 'live':
      return 'Following the game.';
    case 'released':
      return "Live telemetry is not running: the device shows its own colours.";
    default:
      return null;
  }
}

/** Try again on a device: busy, not answering, stopped. */
export const canRetry = (d: DeviceSummary) => d.state === 'busy' || d.state === 'error' || d.state === 'refused';

/** A dot's look: the colour it shows now and words for it (never colour alone). */
export interface DotView {
  /** CSS colour of the dot, `null`: the device's own colour (drawn hollow). */
  fill: string | null;
  text: string;
}

export function dotView(s: OutputShown, testing = false): DotView {
  if (testing) return { fill: '#ffffff', text: 'Test: white' };
  switch (s.kind) {
    case 'release':
      return { fill: null, text: "Device's own colour" };
    case 'off':
      return { fill: '#000000', text: 'Off' };
    case 'colour':
      return { fill: s.colour, text: colourName(s.colour) };
    case 'level':
      return { fill: null, text: `Level ${s.level}` };
    case 'text':
      return { fill: null, text: `Shows "${s.text}"` };
  }
}

/** A colour in words, for screen readers and the swatch's title: its name where it has one. */
export function colourName(hex: string): string {
  const names: Record<string, string> = {
    '#000000': 'off',
    '#ffffff': 'white',
    '#ff0000': 'red',
    '#00ff00': 'green',
    '#0000ff': 'blue',
    '#ffff00': 'yellow',
    '#00ffff': 'cyan',
    '#ff00ff': 'magenta',
    '#ffaa00': 'amber',
    '#ffbf00': 'amber',
    '#ff5500': 'orange',
    '#aaaaaa': 'grey',
    '#555555': 'dim grey',
  };
  return names[hex.toLowerCase()] ?? hex.toLowerCase();
}

export interface LayoutRow {
  name: string;
  outputs: DeviceOutput[];
}

/** The layout's rows: the descriptor's groups in order; an unmapped model one plain row by address. */
export function layoutRows(d: DeviceDetail): LayoutRow[] {
  const outs = Array.isArray(d.outputs) ? d.outputs : [];
  if (!d.mapped || !d.groups.length) return outs.length ? [{ name: d.mapped ? 'Lights' : 'By address', outputs: outs }] : [];
  const byId = new Map(outs.map((o) => [o.id, o]));
  const rows = d.groups.map((g) => ({ name: g.name, outputs: g.outputs.map((id) => byId.get(id)).filter((o): o is DeviceOutput => !!o) }));
  const placed = new Set(d.groups.flatMap((g) => g.outputs));
  const rest = outs.filter((o) => !placed.has(o.id));
  return rest.length ? [...rows, { name: 'Other', outputs: rest }] : rows;
}

/** The bindings of one output, in the order the engine asks them: higher priority first, ties in file order. */
export function bindingsOf(list: DeviceBinding[], output: string): DeviceBinding[] {
  return (Array.isArray(list) ? list : []).filter((b) => b.output === output).sort((a, b) => b.effective_priority - a.effective_priority || a.index - b.index);
}

export const FAMILY_LABEL: Record<string, string> = {
  control: 'Ship controls',
  ship: 'Ship',
  alert: 'Alerts',
  mission: 'Missions',
  game: 'Game',
  identity: 'Identity',
};

/** A signal's name in words: `control.ifcs.g_safe` reads "Ifcs g safe" under its family. */
export function signalName(id: string): string {
  const rest = id.split('.').slice(1).join(' ').replace(/_/g, ' ').trim();
  return rest ? rest[0]!.toUpperCase() + rest.slice(1) : id;
}

export const NOT_CONFIRMED = 'Not confirmed in game yet';

export interface PickerGroup {
  family: string;
  label: string;
  signals: SignalInfo[];
}

/** The picker's list: bindable signals matching the search, grouped by family in catalogue order. */
export function pickerGroups(signals: SignalInfo[], query: string): PickerGroup[] {
  const q = query.trim().toLowerCase();
  const out: PickerGroup[] = [];
  for (const s of Array.isArray(signals) ? signals : []) {
    if (!s.bindable) continue;
    if (q && !s.id.toLowerCase().includes(q) && !signalName(s.id).toLowerCase().includes(q) && !(FAMILY_LABEL[s.family] ?? '').toLowerCase().includes(q)) continue;
    let g = out.find((x) => x.family === s.family);
    if (!g) out.push((g = { family: s.family, label: FAMILY_LABEL[s.family] ?? s.family, signals: [] }));
    g.signals.push(s);
  }
  return out;
}

/** Why a stored binding does nothing here. */
export function skipText(s: BindingSkip): string {
  switch (s) {
    case 'unknown_signal':
      return 'Made by a newer version: this version does not know the signal. It is kept.';
    case 'no_such_output':
      return 'This device has no such light. It is kept.';
    case 'identity_signal':
      return 'Signals that can name a person or a place cannot light a device in this version.';
    case 'not_bindable':
      return 'This output cannot be lit in this version.';
  }
}

/** A rule's condition in words. */
export function whenText(w: RuleWhen): string {
  switch (w.kind) {
    case 'state':
      return `State is ${w.key}`;
    case 'caution':
      return 'Caution';
    case 'no_value':
      return 'No value (N/A, no data, no ship)';
    case 'active':
      return 'Alert is active';
    case 'below':
      return `Below ${w.value}`;
    case 'at_least':
      return `${w.value} or more`;
    case 'any':
      return 'Anything else';
  }
}

/** What a rule shows, in words. */
export function showText(show: string): string {
  switch (show) {
    case 'off':
      return 'off';
    case 'release':
      return "the device's own colour";
    case 'pass':
      return 'nothing (the next binding decides)';
    case 'level':
      return 'the value as a level';
    case 'text':
      return 'the value as text';
    default:
      return colourName(show);
  }
}

export const BLINK_OPTIONS: { id: RuleBlink; label: string }[] = [
  { id: 'none', label: 'Steady' },
  { id: 'slow', label: 'Slow blink' },
  { id: 'fast', label: 'Fast blink' },
];

export function blinkText(b: RuleBlink): string {
  return BLINK_OPTIONS.find((o) => o.id === b)?.label ?? b;
}

/** The conditions a rule can have for a signal, for the editor's choice. */
export function whenChoices(sig: SignalInfo | undefined): RuleWhen[] {
  const out: RuleWhen[] = [];
  for (const k of sig?.states ?? []) out.push({ kind: 'state', key: k });
  if (sig?.kind === 'state') out.push({ kind: 'caution' });
  if (sig?.kind === 'alert_level' || sig?.kind === 'alert_pulse') out.push({ kind: 'active' });
  if (sig?.kind === 'number' || sig?.kind === 'count') out.push({ kind: 'below', value: 25 }, { kind: 'at_least', value: 25 });
  out.push({ kind: 'no_value' }, { kind: 'any' });
  return out;
}

export const whenKey = (w: RuleWhen) => (w.kind === 'state' ? `state:${w.key}` : w.kind === 'below' || w.kind === 'at_least' ? w.kind : w.kind);

/** The rules "Customise" starts from: the user's map, or the defaults written out as rules. */
export function draftRules(b: DeviceBinding): BindingRule[] {
  const src = b.rules ?? b.seed;
  return (Array.isArray(src) ? src : []).map((r) => ({ when: { ...r.when }, show: r.show, blink: r.blink }));
}

/** What is wrong with a draft, or `null`. The backend checks again. */
export function draftProblem(rules: BindingRule[]): string | null {
  if (rules.length > 16) return 'A light keeps 16 rules at most.';
  for (const r of rules) {
    if ((r.when.kind === 'below' || r.when.kind === 'at_least') && !Number.isFinite(r.when.value)) return 'A rule needs a number.';
    if (r.when.kind === 'state' && !r.when.key.trim()) return 'A state rule needs a state.';
  }
  return null;
}

/** Moves a rule up or down (rules are tried in order: the first that matches decides). */
export function moveRule(rules: BindingRule[], i: number, by: -1 | 1): BindingRule[] {
  const j = i + by;
  if (j < 0 || j >= rules.length) return rules;
  const out = rules.slice();
  [out[i], out[j]] = [out[j]!, out[i]!];
  return out;
}

/** "Also follow replays and the test generator". */
export const acceptsTests = (accept: DeviceSource[]) => accept.includes('replay') || accept.includes('mock');
export const acceptFor = (tests: boolean): DeviceSource[] => (tests ? ['game', 'replay', 'mock'] : ['game']);

export const IDLE_OPTIONS = [
  { id: 'release' as const, label: "Device's own colours" },
  { id: 'off' as const, label: 'All off' },
];

// --- Virpil cards (v2-virpil-leds.md "First connect", task V9) ---------------------------------

/** The one-time note when a Virpil device shows up the first time (dismissed per PC). */
export const FIRST_CONNECT = {
  key: 'starorg.devices.virpilNoteSeen',
  title: 'About Virpil LEDs',
  /** Only once lights work. */
  text: 'Codex sets LED colours while the game runs and gives them back when it stops. It does not change the device\'s stored colours, axes, buttons or firmware. VPC Software keeps doing those.',
} as const;

export interface SupportCard {
  title: string;
  lines: string[];
  tone: StatusTone;
  /** "Try this device" (an untested model not tried yet). */
  canTry: boolean;
  /** "Copy device details" (no serial). */
  canCopy: boolean;
}

/** The driver's card for a device (measured, untested, unknown, no LEDs), always with the plain warning while Virpil lights do nothing yet. A device the app may not open has no model read yet. */
export function supportCard(s: DeviceSupport, state: DeviceSummary['state'] = 'connected'): SupportCard {
  const warn = s.lights_work ? [] : [TEXT.noLightsYet];
  if (s.status === 'unknown' && state !== 'connected') {
    return { title: 'Model not read yet', lines: ['The app reads which model this is once it may open the device.', ...warn], tone: 'muted', canTry: false, canCopy: true };
  }
  switch (s.status) {
    case 'measured':
      return { title: 'Measured model', lines: [...warn], tone: s.lights_work ? 'success' : 'warning', canTry: false, canCopy: false };
    case 'untested':
      return {
        title: 'Untested model',
        lines: [
          'Nobody has checked this model yet. Its lights are shown by address.',
          ...(!s.lights_work ? [] : [s.tried ? 'You tried it: its lights are driven in this run of the app.' : 'Try this device lights its first light, asks whether a light changed, then gives it back.']),
          ...warn,
        ],
        tone: 'warning',
        canTry: !s.tried && s.lights_work,
        canCopy: true,
      };
    case 'unknown':
      return {
        title: 'Not supported yet',
        lines: ['This Virpil device is listed, and nothing is sent to it. Copy its details (no serial number) to ask for support.', ...warn],
        tone: 'muted',
        canTry: false,
        canCopy: true,
      };
    case 'no_leds':
      return { title: 'No lights', lines: ['This product has no lights: it is listed and never written to.'], tone: 'muted', canTry: false, canCopy: false };
  }
}

/** "Copy device details": vendor, product and usage page, the driver's status and counters. Never the serial or the label. */
export function deviceDetails(d: DeviceSummary): string {
  const s = d.support;
  const lines = [`Device: ${d.model_id}`, `State: ${d.state}`];
  if (d.model) lines.push(`Model: ${d.model}`);
  if (s) {
    lines.push(`Driver: ${s.plugin}`, `Status: ${s.status}`, `Table model: ${s.model ?? 'none'}`, `LEDs: ${s.leds}`, `Report length: ${s.report_len ?? 'none'}`, `Frames: ${s.frames}, resets: ${s.resets}`, `Last error: ${s.last_error ?? 'none'}`);
  }
  return lines.join('\n');
}

/** The Linux rule card's text, as it is copied: the file name as a comment, then the rule. */
export function ruleFileText(r: LinuxRule): string {
  return `# ${r.file}\n${r.rule}\n`;
}

// --- Layout files and copying (task D16) --------------------------------------------------------

/** What an import would do, as the preview says it. */
export function importLine(p: LayoutPreview): string {
  const lights = p.lights === 1 ? '1 light' : `${p.lights} lights`;
  const have = p.replaces === 0 ? 'this device has none yet' : `replaces the ${p.replaces} you have on this device`;
  return `${lights}, ${have}.`;
}

/** The channels lights can be copied from: every other channel of the install. */
export function copyChoices(channels: { channel: string }[], current: string): { id: string; label: string }[] {
  return (Array.isArray(channels) ? channels : []).filter((c) => c.channel !== current).map((c) => ({ id: c.channel, label: c.channel }));
}

export const COPY_NOTE = "Copies every device's lights of that channel here, replacing the lights this channel has now. Each channel keeps its own lights; nothing else of the profile changes.";

/** Why an import leaves a binding out (nothing of it is kept). */
export function leftOutText(s: BindingSkip): string {
  switch (s) {
    case 'unknown_signal':
      return 'this version does not know the signal';
    case 'no_such_output':
      return 'this device has no such light';
    case 'identity_signal':
      return 'signals that can name a person or a place cannot light a device in this version';
    case 'not_bindable':
      return 'this output cannot be lit in this version';
  }
}
