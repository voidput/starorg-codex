/**
 * Synthetic values for the contact sheets: the browser mock's (lib/contract/mock-signals.ts) with
 * what a sheet needs on top. No game data, no player data.
 *
 * | Name | What it shows |
 * |---|---|
 * | foot, ship, quantum, ground, mining, salvage | the player doing that, all well |
 * | combat | guns mode, a shield face down, a missile on its way |
 * | none | the game does not answer: NO DATA everywhere |
 * | na | a ship or a build that sends none of it: N/A everywhere |
 * | low | every level nearly empty, every caution on: the widest tone words |
 * | high | full levels and the longest figures and state words |
 * | nofix, stale, arrived | in a ship, Navigation with no fix yet, a fix too old to follow, there |
 * | hidden | in a ship, the position not allowed on this screen: no `nav.*` at all |
 */
import type { SignalWire, TelemetrySignals } from '../../src/lib/contract/telemetry.ts';
import type { FollowPage } from '../../src/lib/followPage.ts';
import { SIGNALS, type SignalDef } from '../../src/lib/designer/signals.ts';
import { PREVIEW_T, sampleValues } from '../../src/lib/designer/viewer.ts';

export const SAMPLES = ['foot', 'ship', 'quantum', 'ground', 'mining', 'salvage', 'combat', 'none', 'na', 'low', 'high', 'nofix', 'stale', 'arrived', 'hidden'] as const;
export type SampleName = (typeof SAMPLES)[number];
export interface Sample {
  values: TelemetrySignals | null;
  context: FollowPage | null;
}

const NOW = Date.UTC(2026, 0, 1, 20, 0, 0);
const state = (key: string, on: boolean | null = null, caution = false): SignalWire => ({ key, on, pending: false, caution });

function extreme(d: SignalDef, high: boolean): SignalWire {
  const k = d.kind;
  switch (k.t) {
    case 'bool':
      return high;
    case 'state': {
      const longest = [...k.keys].sort((a, b) => b.length - a.length)[0]!;
      return state(high ? longest : (k.keys.find((x) => x === 'major' || x === 'MAJOR' || x === 'critical' || x === 'OFF') ?? k.keys[0]!), high, !high);
    }
    case 'number': {
      if (k.min !== null && k.max !== null) return k.min + (k.max - k.min) * (high ? 1 : 0.04);
      const big: Record<string, number> = { 'm/s': 1325, m: 98_760, G: 12.4, s: 5025, ms: 412, fps: 144, bpm: 188, '°C': -273, 'kg/m³': 1.22, '%': 100, '': 88.5 };
      if (d.id === 'ship.quantum.distance') return high ? 48_600_000_000 : 1_000;
      return high ? (big[k.unit] ?? 999) : k.unit === '°C' ? 34.2 : 0;
    }
    case 'count':
      return high ? 128 : 0;
    case 'ratios':
      return high ? [1, 1, 1, 1] : [0.04, 0, 0.12, 0.2];
    case 'alert_level':
      return { active: !high, value: null };
    case 'alert_pulse':
    case 'pulse':
      return { count: high ? 12 : 0 };
    case 'time_ms':
      return NOW + (high ? 5 * 3600_000 + 754_000 : 9_000);
    case 'text':
      return high ? 'SYN_Ship_With_A_Long_Name' : 'SYN_Ship_001';
  }
}

/** Navigation's states other than the way itself (lib/designer/nav.ts), over the ship sample. */
function navState(name: 'nofix' | 'stale' | 'arrived' | 'hidden', now: number): Sample {
  const base = sampleValues('ship', PREVIEW_T, now);
  const values: Record<string, SignalWire> = { ...base.values };
  const na = { special: 'na' } as SignalWire;
  if (name === 'hidden') for (const k of Object.keys(values)) if (k.startsWith('nav.')) delete values[k];
  if (name === 'nofix') {
    for (const k of Object.keys(values)) if (k.startsWith('nav.') && k !== 'nav.dest' && k !== 'nav.dest.body') values[k] = na;
    Object.assign(values, { 'nav.step': state('locate'), 'nav.quality': state('none') });
  }
  if (name === 'stale') Object.assign(values, { 'nav.step': state('again'), 'nav.quality': state('poor') });
  if (name === 'arrived') Object.assign(values, { 'nav.step': state('arrived'), 'nav.quality': state('fix'), 'nav.distance': 120 });
  return { values: { ...base, values }, context: 'ship' };
}

export function sampleOf(name: SampleName, now = NOW): Sample {
  if (name === 'none') return { values: null, context: null };
  if (name === 'nofix' || name === 'stale' || name === 'arrived' || name === 'hidden') return navState(name, now);
  if (name === 'na' || name === 'low' || name === 'high') {
    const base = sampleValues('ship', PREVIEW_T, now);
    const values: Record<string, SignalWire> = { ...base.values };
    for (const d of SIGNALS) {
      if (d.identity || d.family === 'game') continue;
      values[d.id] = name === 'na' ? ({ special: 'na' } as SignalWire) : extreme(d, name === 'high');
    }
    if (name !== 'na') values['game.crime_stat'] = name === 'low' ? 5 : 0;
    return { values: { ...base, values }, context: null };
  }
  if (name === 'combat') {
    const base = sampleValues('ship', PREVIEW_T, now);
    return {
      values: {
        ...base,
        values: {
          ...base.values,
          'control.operator_mode': state('GUNS'),
          'control.operator_guns': state('GUNS'),
          'ship.shield': 0.41,
          'ship.shield.faces': [0.82, 0, 0.55, 0.27],
          'ship.hull': 0.63,
          'ship.lamp.misl': { key: 'major', on: null, pending: true, caution: false },
          'ship.lamp.hit': { key: 'minor', on: null, pending: true, caution: false },
          'ship.countermeasures.decoy': 7,
          'ship.countermeasures.noise': 0,
          'alert.missile_incoming': { active: true, value: null },
          'alert.shield_face_down': { active: true, value: null },
          'alert.noise_empty': { active: true, value: null },
          'alert.active.count': 3,
          'alert.active.severity': state('critical'),
        },
      },
      context: 'ship',
    };
  }
  return { values: sampleValues(name, PREVIEW_T, now), context: name };
}
