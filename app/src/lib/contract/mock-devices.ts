/**
 * Device lights in the in-browser mock. No JSON import here, so node can load it.
 *
 * By default: the Rust samples (the real registry and engine over the mock device): a test
 * panel with three bindings (one-click, one with a map, one for a signal this build does not
 * know), a test strip, a remembered panel that is not plugged in, and three made-up
 * Virpil-like devices: one not supported yet, one untested family, one the system does not let
 * the app open (the Linux rule card). The game is not running, so the panel waits for it.
 *
 * `&devices=` picks another state for renders: `off` (the switch off), `unavailable` (a build
 * without the `virpil` feature), `store` (the Store build), `waiting` (Live telemetry waits
 * for a channel), `telemetryoff` (Live telemetry off), `empty` (on, nothing plugged in),
 * `live` (the game streams: the panel follows it), `readonly` (lights set up in a newer
 * version), `busy` and `error` (the strip in that state).
 *
 * Changes (bind, customise, options, forget, Test, "Try this device") change the demo's state
 * with the backend's rules in small; nothing is saved.
 */
import type * as T from './types';

export interface DevicesMockData {
  list: T.DevicesStatus;
  off?: T.DevicesStatus;
  unavailable?: T.DevicesStatus;
  waiting?: T.DevicesStatus;
  outputs: T.DeviceDetail[];
  bindings: T.DeviceBindings[];
  catalogue: T.SignalsCatalogue;
}

/** What a change to a table a newer version wrote says (as `ops::READ_ONLY`). */
export const READ_ONLY = 'These lights were set up in a newer version. They are shown here but cannot be changed.';

const LEVELS = [0, 85, 170, 255];

/** The nearest colour a 2-bit light shows (as the engine's `colour::map`), for the mock's views. */
export function nearest2bit(hex: string): string {
  const m = /^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(hex);
  if (!m) return hex;
  const ch = [m[1]!, m[2]!, m[3]!].map((x) => parseInt(x, 16));
  if (ch.every((v) => v === 0)) return '#000000';
  let idx = ch.map((v) => LEVELS.reduce((best, l, i) => (Math.abs(v - l) < Math.abs(v - LEVELS[best]!) ? i : best), 0));
  if (idx.every((i) => i === 0)) {
    const top = Math.max(...ch);
    idx = ch.map((v) => (v === top ? 1 : 0));
  }
  return `#${idx.map((i) => LEVELS[i]!.toString(16).padStart(2, '0')).join('')}`;
}

const isColour = (s: string) => /^#[0-9a-f]{6}$/i.test(s);

/** The defaults table in words (as `view::default_lines`, lights only). */
export function defaultLines(sig: T.SignalInfo | undefined): T.DefaultLine[] {
  const line = (text: string, show: string, blink: T.RuleBlink): T.DefaultLine => ({ text, show, blink, shown: isColour(show) ? nearest2bit(show) : null });
  const none = line("No value: the device's own colour", 'release', 'none');
  switch (sig?.kind) {
    case 'state':
      return [line('Caution: amber, slow blink', '#ffbf00', 'slow'), line('On: green', '#00ff00', 'none'), line('Off, or a state with no on or off: off', 'off', 'none'), none];
    case 'bool':
      return [line('Yes: green', '#00ff00', 'none'), line('No: off', 'off', 'none'), none];
    case 'alert_level':
    case 'alert_pulse': {
      const [what, c, b]: [string, string, T.RuleBlink] =
        sig.severity === 'critical' ? ['Active: red, fast blink', '#ff0000', 'fast'] : sig.severity === 'warn' ? ['Active: amber, slow blink', '#ffbf00', 'slow'] : ['Active: white', '#ffffff', 'none'];
      return [line(what, c, b), line('Not active: the next binding on this light decides', 'pass', 'none')];
    }
    case 'pulse':
      return [line('The next binding on this light decides', 'pass', 'none')];
    default:
      return [line("The device's own colour (a number needs your own rules on a light)", 'release', 'none')];
  }
}

/** Where "Customise" starts (as `view::seed_rules`). */
export function seedRules(sig: T.SignalInfo | undefined): T.BindingRule[] {
  const r = (when: T.RuleWhen, show: string, blink: T.RuleBlink = 'none'): T.BindingRule => ({ when, show, blink, shown: isColour(show) ? nearest2bit(show) : null });
  switch (sig?.kind) {
    case 'state':
      return [r({ kind: 'caution' }, '#ffbf00', 'slow'), ...sig.states.map((k) => r({ kind: 'state', key: k }, 'off')), r({ kind: 'no_value' }, 'release')];
    case 'bool':
      return [r({ kind: 'state', key: 'ON' }, '#00ff00'), r({ kind: 'state', key: 'OFF' }, 'off'), r({ kind: 'no_value' }, 'release')];
    case 'alert_level':
    case 'alert_pulse':
      return [r({ kind: 'active' }, sig.severity === 'critical' ? '#ff0000' : sig.severity === 'warn' ? '#ffbf00' : '#ffffff', sig.severity === 'critical' ? 'fast' : sig.severity === 'warn' ? 'slow' : 'none'), r({ kind: 'any' }, 'pass')];
    case 'number':
      return [r({ kind: 'no_value' }, 'release'), r({ kind: 'below', value: 25 }, '#ff0000'), r({ kind: 'any' }, '#00ff00')];
    case 'count':
      return [r({ kind: 'no_value' }, 'release'), r({ kind: 'at_least', value: 1 }, '#00ff00'), r({ kind: 'any' }, 'off')];
    default:
      return [r({ kind: 'any' }, 'pass')];
  }
}

function defaultPriority(sig: T.SignalInfo | undefined): number {
  if (sig?.kind !== 'alert_level' && sig?.kind !== 'alert_pulse') return 0;
  return sig.severity === 'critical' ? 120 : sig.severity === 'warn' ? 110 : 100;
}

/** The URL switch's sample and state. */
export function devicesMockFor(param: string | null, d: DevicesMockData): DevicesMockData {
  const out = structuredClone(d);
  const base = out.list;
  switch (param) {
    case 'off':
      out.list = out.off ?? { ...base, enabled: false, devices: base.devices.filter((x) => x.remembered).map((x) => ({ ...x, state: 'disconnected', connected: 0, mode: null })) };
      break;
    case 'unavailable':
      out.list = out.unavailable ?? { ...base, availability: 'not_in_this_build' };
      break;
    case 'store':
      out.list = { ...(out.unavailable ?? base), availability: 'store_build' };
      break;
    case 'waiting':
      out.list = out.waiting ?? { ...base, provider: { state: 'waiting', reason: 'pick a channel', setup: 'telemetry' } };
      break;
    case 'telemetryoff':
      out.list = { ...base, provider: { state: 'off', reason: null, setup: 'telemetry' }, devices: base.devices.map((x) => (x.mode ? { ...x, mode: 'released' } : x)) };
      break;
    case 'empty':
      out.list = { ...base, devices: [] };
      break;
    case 'live':
      out.list = { ...base, devices: base.devices.map((x) => (x.mode ? { ...x, mode: 'live' } : x)) };
      for (const o of out.outputs) if (o.device.mode) o.device.mode = 'live';
      {
        const panel = out.outputs.find((o) => o.device.label === 'Right panel');
        if (panel?.outputs[0]) panel.outputs[0].shown = { kind: 'colour', colour: '#00ff00' };
      }
      break;
    case 'readonly':
      out.list = { ...base, read_only: true };
      for (const o of out.outputs) o.read_only = true;
      for (const b of out.bindings) b.read_only = true;
      break;
    case 'busy':
    case 'error':
      out.list = { ...base, devices: base.devices.map((x) => (x.model === 'Test strip' ? { ...x, state: param, connected: 0 } : x)) };
      for (const o of out.outputs) if (o.device.model === 'Test strip') Object.assign(o.device, { state: param, connected: 0 });
      break;
  }
  return out;
}

export function createDevicesMock(start: DevicesMockData, fail: (code: T.ErrorCode, message: string) => never) {
  const s = structuredClone(start);
  const sig = (id: string) => s.catalogue.signals.find((x) => x.id === id);
  const on = () => s.list.enabled && s.list.availability === 'available';
  const detailOf = (id: string) => s.outputs.find((o) => o.device.id === id);
  const bindingsOf = (id: string): T.DeviceBindings => {
    let b = s.bindings.find((x) => x.device === id);
    if (!b) {
      b = { device: id, read_only: s.list.read_only, bindings: [] };
      s.bindings.push(b);
    }
    return b;
  };
  let lastExport: { device: string; bindings: T.DeviceBinding[] } | null = null;
  const previews = new Map<string, { device: string; bindings: T.DeviceBinding[] }>();
  let tokens = 0;
  const writable = () => {
    if (s.list.read_only) fail('invalid', READ_ONLY);
  };

  /** Counts on the list and the dots follow the bindings. */
  function settle(id: string) {
    const b = bindingsOf(id);
    b.bindings.forEach((x, i) => (x.index = i));
    const usable = new Set(b.bindings.filter((x) => x.enabled && !x.skipped).map((x) => x.output));
    const row = s.list.devices.find((d) => d.id === id);
    if (row) {
      row.bound = usable.size;
      row.remembered = true;
    }
    const d = detailOf(id);
    if (d) {
      d.device.bound = usable.size;
      d.device.remembered = true;
      for (const o of d.outputs) o.bindings = b.bindings.filter((x) => x.output === o.id).length;
    }
  }

  /** The binding at an index, only while it is the one the screen showed there. */
  function at(b: T.DeviceBindings, index: number, expect: T.BindingExpect | null | undefined): void {
    const x = b.bindings[index];
    if (!x || x.output !== expect?.output || x.signal !== expect.signal) fail('stale', 'That binding changed in the meantime; the list was read again.');
  }

  function view(id: string, input: T.BindingInput, index: number): T.DeviceBinding {
    const info = sig(input.signal);
    if (!info) fail('invalid', `unknown signal: ${input.signal}`);
    if (info!.class === 'identity') fail('invalid', 'Signals that can name a person or a place cannot light a device in this version.');
    const d = detailOf(id);
    if (d && d.outputs.length && !d.outputs.some((o) => o.id === input.output)) fail('invalid', 'This device has no such light.');
    const rules = input.rules ?? null;
    if (rules && rules.length > 16) fail('invalid', 'A light keeps 16 rules at most.');
    return {
      index,
      output: input.output,
      signal: input.signal,
      enabled: input.enabled ?? true,
      priority: input.priority ?? null,
      effective_priority: input.priority ?? defaultPriority(info),
      rules: rules ? rules.map((r) => ({ ...r, shown: isColour(r.show) ? nearest2bit(r.show) : null })) : null,
      defaults: rules ? [] : defaultLines(info),
      seed: rules ? [] : seedRules(info),
      skipped: null,
      verified: info!.verified,
    };
  }

  const handlers = {
    devices_list: ({ req }: { req: { channel: T.ChannelRef } }): T.DevicesStatus => ({ ...structuredClone(s.list), channel: req.channel }),
    device_outputs: ({ req }: { req: T.DeviceRequest }): T.DeviceDetail => {
      const d = detailOf(req.device);
      if (d) return structuredClone(d);
      const row = s.list.devices.find((x) => x.id === req.device);
      if (!row) return fail('not-found', 'No such device.');
      return { device: structuredClone(row), mapped: true, outputs: [], groups: [], linux_rule: null, options: { label: row.label, idle: 'release', accept: ['game'] }, read_only: s.list.read_only };
    },
    device_bindings: ({ req }: { req: T.DeviceRequest }): T.DeviceBindings => structuredClone(bindingsOf(req.device)),
    device_binding_save: ({ req }: { req: T.DeviceBindingSaveRequest }): T.DeviceBindings => {
      writable();
      const b = bindingsOf(req.device);
      const i = req.index ?? null;
      if (i === null) b.bindings.push(view(req.device, req.binding, b.bindings.length));
      else {
        at(b, i, req.expect);
        b.bindings[i] = view(req.device, req.binding, i);
      }
      settle(req.device);
      return structuredClone(b);
    },
    device_binding_delete: ({ req }: { req: T.DeviceBindingDeleteRequest }): T.DeviceBindings => {
      writable();
      const b = bindingsOf(req.device);
      at(b, req.index, req.expect);
      b.bindings.splice(req.index, 1);
      settle(req.device);
      return structuredClone(b);
    },
    device_options_save: ({ req }: { req: T.DeviceOptionsRequest }): T.DeviceDetail => {
      writable();
      const label = req.label?.trim() || null;
      if (label && label.length > 64) fail('invalid', 'A name is one line of at most 64 characters.');
      if (!req.accept.length) fail('invalid', 'A device follows the game at least.');
      const d = handlers.device_outputs({ req });
      d.options = { label, idle: req.idle, accept: req.accept };
      d.device.label = label;
      d.device.remembered = true;
      const known = detailOf(req.device);
      if (known) Object.assign(known, structuredClone(d));
      else s.outputs.push(structuredClone(d));
      const row = s.list.devices.find((x) => x.id === req.device);
      if (row) (row.label = label), (row.remembered = true);
      return d;
    },
    device_forget: ({ req }: { req: T.DeviceRequest }): T.DevicesStatus => {
      writable();
      s.bindings = s.bindings.filter((b) => b.device !== req.device);
      const row = s.list.devices.find((x) => x.id === req.device);
      if (row && row.connected === 0 && row.state === 'disconnected') s.list.devices = s.list.devices.filter((x) => x.id !== req.device);
      else if (row) (row.remembered = false), (row.label = null), (row.bound = 0);
      return handlers.devices_list({ req });
    },
    device_test_output: ({ req }: { req: { device: string; output: string } }): null => {
      if (!on()) fail('invalid', 'Device lights are off.');
      const d = detailOf(req.device);
      const o = d?.outputs.find((x) => x.id === req.output);
      if (!d || d.device.connected === 0) fail('invalid', 'the device is not connected');
      if (!o) fail('invalid', 'this device has no such light');
      const before = o!.shown;
      o!.testing = true;
      o!.shown = { kind: 'colour', colour: '#ffffff' };
      setTimeout(() => {
        o!.testing = false;
        o!.shown = before;
      }, 2000);
      return null;
    },
    device_retry: ({ req }: { req: T.DeviceRequest }): T.DevicesStatus => {
      const row = s.list.devices.find((x) => x.id === req.device);
      if (row && (row.state === 'busy' || row.state === 'error' || row.state === 'refused')) Object.assign(row, { state: 'connected', connected: 1 });
      return handlers.devices_list({ req });
    },
    device_try: ({ req }: { req: { device: string; works: boolean } }): null => {
      const row = s.list.devices.find((x) => x.id === req.device);
      if (row?.support?.status !== 'untested') fail('invalid', 'This device has nothing to try.');
      row!.support!.tried = req.works;
      const d = detailOf(req.device);
      if (d?.device.support) d.device.support.tried = req.works;
      return null;
    },
    // Layout files: the mock's "file" is kept in memory; importing reads the last export back.
    device_layout_export: ({ req }: { req: T.DeviceRequest }): T.DeviceLayoutExport => {
      const b = bindingsOf(req.device);
      const model = req.device.replace(/\/.*$/, '');
      const file_name = `lights-${model.replace(/:/g, '-')}.toml`;
      lastExport = { device: model, bindings: structuredClone(b.bindings) };
      return { path: `mock-layouts/${file_name}`, file_name, lights: b.bindings.length };
    },
    device_layout_import: ({ req }: { req: T.DeviceRequest & { token?: string | null } }): T.DeviceLayoutImport => {
      writable();
      if (req.token) {
        const p = previews.get(req.token);
        if (!p || p.device !== req.device) fail('invalid', 'That preview is gone: import the file again.');
        previews.delete(req.token!);
        const b = bindingsOf(req.device);
        b.bindings = p!.bindings.map((x, i) => ({ ...x, index: i }));
        settle(req.device);
        return { preview: null, bindings: structuredClone(b) };
      }
      if (!lastExport) return { preview: null, bindings: null };
      if (lastExport.device !== req.device.replace(/\/.*$/, '')) fail('invalid', `This layout is for another device (${lastExport.device}); this one is ${req.device.replace(/\/.*$/, '')}.`);
      const keep = lastExport.bindings.filter((x) => x.skipped === null);
      const skipped = lastExport.bindings.filter((x) => x.skipped !== null).map((x) => ({ output: x.output, signal: x.signal, why: x.skipped! }));
      const token = `layout-${++tokens}`;
      previews.set(token, { device: req.device, bindings: keep });
      return { preview: { token, model: detailOf(req.device)?.device.model ?? null, lights: keep.length, replaces: bindingsOf(req.device).bindings.length, skipped, warnings: [] }, bindings: null };
    },
    device_bindings_copy: ({ req }: { req: { from: T.ChannelRef; to: T.ChannelRef } }): T.DevicesStatus => {
      writable();
      if (req.from.channel === req.to.channel && req.from.install === req.to.install) fail('invalid', 'Pick another channel to copy the lights from.');
      // One table per page in the mock: copying keeps what is shown.
      return handlers.devices_list({ req: { channel: req.to } });
    },
    signals_catalogue: (): T.SignalsCatalogue => structuredClone(s.catalogue),
  };
  return { handlers };
}
