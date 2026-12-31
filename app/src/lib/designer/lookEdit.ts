/**
 * The look editor's model (docs/plans/specs/v2-panel-designer.md 5.2): token edits, the
 * `checkLook` failures laid out beside the tokens that cause them, the contrast figures shown
 * next to the preview, and the fixed sample page the preview draws (every element kind and
 * every tone). Pure; node tests (tests/designerlookedit.test.ts).
 */
import { MIN_LARGE_CONTRAST, MIN_TEXT_CONTRAST, LARGE_PX, checkLook, contrastRatio, parseColour, type ColourToken, type Look, type LookFailure } from './look.ts';
import { PANEL_FORMAT, PANEL_VERSION, type Panel } from './panel.ts';

export type LookGroup = 'colour' | 'shape' | 'type' | 'effects' | 'frame' | 'variants';

/** The look with one token changed (the group's object replaced, nothing shared). */
export function setToken<G extends LookGroup>(look: Look, group: G, key: keyof Look[G], value: unknown): Look {
  return { ...look, [group]: { ...(look[group] as object), [key]: value } } as Look;
}

export const TOKEN_WORDS: Readonly<Record<ColourToken, string>> = {
  bg: 'Background',
  surface: 'Panel surface',
  edge: 'Edges',
  heading: 'Headings',
  muted: 'Muted text',
  text: 'Values and text',
  accent: 'Accent',
  on_accent: 'Text on accent',
  track: 'Tracks',
  ok: 'OK tone',
  warn: 'Caution tone',
  danger: 'Warning tone',
};

/** A failure in words, naming both tokens and the figure against what is needed. */
export function failureWords(f: LookFailure): string {
  if (f.kind === 'contrast') return `${TOKEN_WORDS[f.fg]} on ${TOKEN_WORDS[f.bg].toLowerCase()}: ${f.ratio}:1, needs ${f.need}:1`;
  if (f.kind === 'tones') return `${TOKEN_WORDS[f.a]} and ${TOKEN_WORDS[f.b].toLowerCase()} look too alike (${f.distance}, needs ${f.need})`;
  if (f.kind === 'palette') {
    const on = f.on === 'key' ? 'a key at rest' : f.on === 'accent' ? 'another palette colour' : TOKEN_WORDS[f.on].toLowerCase();
    return f.by === 'contrast' ? `Palette colour ${f.n}, ${on}: ${f.figure}:1, needs ${f.need}:1` : `Palette colour ${f.n} and ${on} look too alike (${f.figure}, needs ${f.need})`;
  }
  return `See-through surface at ${Math.round(f.alpha * 100)} %, needs ${Math.round(f.need * 100)} % (or turn the floor off knowingly)`;
}

/** Every failure under each token it involves (both sides of a pair). */
export function failuresByToken(failures: readonly LookFailure[]): Partial<Record<ColourToken, string[]>> {
  const out: Partial<Record<ColourToken, string[]>> = {};
  const add = (t: ColourToken, w: string) => (out[t] ??= []).push(w);
  for (const f of failures) {
    const w = failureWords(f);
    if (f.kind === 'contrast') {
      add(f.fg, w);
      add(f.bg, w);
      // A pair on the surface also depends on the bg under a see-through surface.
      if (f.bg === 'surface') add('bg', w);
    } else if (f.kind === 'tones') {
      add(f.a, w);
      add(f.b, w);
    } else if (f.kind === 'palette') add(f.on === 'key' || f.on === 'accent' ? 'accent' : f.on, w);
    else add('surface', w);
  }
  return out;
}

export interface ContrastFigure {
  fg: ColourToken;
  bg: ColourToken;
  ratio: number;
  need: number;
  ok: boolean;
}

/**
 * The figures shown beside the preview: each pair `checkLook` checks, measured as drawn (the
 * surface over an opaque bg; a see-through bg as the surface made opaque). Pass or fail comes
 * from `checkLook`, which also knows the floor and the unknown backdrop.
 */
export function contrastFigures(look: Look): ContrastFigure[] {
  const c = look.colour;
  const failing = new Set(checkLook(look).flatMap((f) => (f.kind === 'contrast' ? [`${f.fg}/${f.bg}`] : [])));
  const bg = parseColour(c.bg);
  const opaque = bg && bg[3] >= 1;
  const large = look.type.value_size >= LARGE_PX;
  const pair = (fg: ColourToken, on: ColourToken, need: number): ContrastFigure => {
    const ratio = on === 'accent' ? contrastRatio(c[fg], c.accent) : contrastRatio(c[fg], c.surface, opaque ? c.bg.slice(0, 7) : undefined);
    return { fg, bg: on, ratio: Math.round(ratio * 10) / 10, need, ok: !failing.has(`${fg}/${on}`) };
  };
  return [
    pair('text', 'surface', MIN_TEXT_CONTRAST),
    pair('heading', 'surface', MIN_TEXT_CONTRAST),
    pair('muted', 'surface', MIN_TEXT_CONTRAST),
    pair('on_accent', 'accent', MIN_TEXT_CONTRAST),
    ...(['ok', 'warn', 'danger'] as const).map((t) => pair(t, 'surface', large ? MIN_LARGE_CONTRAST : MIN_TEXT_CONTRAST)),
  ];
}

/** Save waits while anything fails (5.2: "Save names it"; this build blocks until fixed). */
export const lookSaveBlocked = (look: Look): boolean => checkLook(look).length > 0;

/** `#rrggbb` and an alpha 0-1 as one token value (`#rrggbbaa` when see-through). */
export function withAlpha(hex: string, alpha: number): string {
  const rgb = hex.slice(0, 7).toLowerCase();
  if (alpha >= 1) return rgb;
  const a = Math.max(0, Math.min(255, Math.round(alpha * 255)));
  return `${rgb}${a.toString(16).padStart(2, '0')}`;
}

export function alphaOf(hex: string): number {
  return parseColour(hex)?.[3] ?? 1;
}

// ---- The preview's sample page ------------------------------------------------------------------

const panel = (name: string, size: [number, number], elements: Panel['elements']): Panel => ({ format: PANEL_FORMAT, version: PANEL_VERSION, name, size: { default: size, min: size, max: size }, elements });

/**
 * A fixed page of sample panels covering every element kind and every tone (ok, caution,
 * warning, dim forced by tone rules that always hold on the sample values), for the look editor.
 */
export const LOOK_SAMPLE_PANELS: readonly { panel: Panel; at: [number, number, number, number] }[] = [
  {
    at: [0, 0, 12, 3],
    panel: panel('Flight', [12, 3], [
      { kind: 'readout', at: [0, 0, 12, 8], signal: 'ship.speed', label: 'Speed', format: 'int', unit: 'm/s', tones: [{ above: -1e9, tone: 'ok' }] },
      { kind: 'gauge', at: [12, 0, 12, 12], signal: 'ship.fuel.quantum', label: 'Quantum' },
      { kind: 'bar', at: [0, 8, 12, 5], signal: 'ship.hull', label: 'Hull' },
      { kind: 'tape', at: [0, 13, 24, 6], signal: 'ship.heading' },
      { kind: 'text', at: [0, 19, 24, 5], text: 'Notes stay small', role: 'note' },
    ]),
  },
  {
    at: [12, 0, 12, 3],
    panel: panel('Tones', [12, 3], [
      { kind: 'readout', at: [0, 0, 12, 8], signal: 'ship.g', label: 'Caution', format: '1dp', tones: [{ above: -1e9, tone: 'warn' }] },
      { kind: 'readout', at: [12, 0, 12, 8], signal: 'ship.hull', label: 'Warning', format: 'percent', tones: [{ above: -1e9, tone: 'danger' }] },
      { kind: 'readout', at: [0, 8, 12, 8], signal: 'ship.boost', label: 'Dim', format: 'percent', tones: [{ above: -1e9, tone: 'dim' }] },
      { kind: 'compass', at: [12, 8, 12, 16], signal: 'ship.heading' },
      { kind: 'timer', at: [0, 16, 12, 8], signal: 'ship.quantum.eta', label: 'ETA' },
    ]),
  },
  {
    at: [0, 3, 12, 3],
    panel: panel('Systems', [12, 3], [
      { kind: 'lamps', at: [0, 0, 24, 6], items: [{ signal: 'control.lights', label: 'Lights' }, { signal: 'control.gear', label: 'Gear' }, { signal: 'control.power.shields', label: 'Shields' }], columns: 3 },
      { kind: 'lamp', at: [0, 6, 8, 6], signal: 'control.master_mode', label: 'Mode' },
      { kind: 'button', at: [8, 6, 16, 6], action: 'v_lights', label: 'Lights', state: 'control.lights' },
      { kind: 'guns', at: [0, 18, 10, 6], rows: 2 },
      { kind: 'shield', at: [0, 12, 10, 6], signal: 'ship.shield.faces', total: true },
      { kind: 'spark', at: [10, 12, 14, 6], signal: 'ship.speed' },
      { kind: 'frame', at: [10, 18, 14, 1], edge: 'bottom' },
      { kind: 'list', at: [10, 19, 14, 5], signal: 'alert.fired', rows: 2 },
    ]),
  },
  {
    at: [12, 3, 12, 3],
    panel: panel('Words', [12, 3], [
      { kind: 'text', at: [0, 0, 24, 6], text: 'Title words', role: 'title' },
      { kind: 'text', at: [0, 6, 24, 5], text: 'A label', role: 'label' },
      { kind: 'stack', at: [0, 11, 24, 13], cases: [{ when: { signal: 'game.running', is: true }, elements: [{ kind: 'bar', at: [0, 11, 24, 6], signal: 'ship.fuel.hydrogen', label: 'Fuel', dir: 'right' }, { kind: 'bar', at: [0, 17, 24, 7], signal: 'ship.shield', label: 'Shield' }] }], else: [{ kind: 'text', at: [0, 11, 24, 13], text: 'Game not running', role: 'note', align: 'center' }] },
    ]),
  },
  {
    at: [0, 6, 12, 4],
    panel: panel('Instruments', [12, 4], [
      { kind: 'dial', at: [0, 0, 7, 24], signal: 'ship.speed', label: 'Speed', format: 'int', min: 0, max: 1200, tones: [{ above: 1000, tone: 'warn' }] },
      { kind: 'levels', at: [7, 0, 6, 24], style: 'nested', items: [{ signal: 'ship.hull', label: 'Hull' }, { signal: 'ship.boost', label: 'Boost' }] },
      { kind: 'ship', at: [13, 0, 7, 24], signal: 'ship.shield.faces', hull: 'ship.hull', marks: [{ signal: 'ship.lamp.prox', label: 'Proximity', icon: 'circle-dot' }] },
      { kind: 'body', at: [20, 0, 4, 24] },
    ]),
  },
  {
    at: [12, 6, 12, 4],
    panel: panel('Over time', [12, 4], [
      { kind: 'chart', at: [0, 0, 11, 14], items: [{ signal: 'ship.shield', label: 'Shields' }], area: true },
      { kind: 'jump_view', at: [11, 0, 7, 14] },
      { kind: 'progress', at: [18, 0, 6, 14], signal: 'ship.quantum.progress', label: 'Jump done' },
      { kind: 'steps', at: [0, 14, 24, 5], steps: [{ label: 'Idle', when: { signal: 'ship.quantum.state', is: 'idle' } }, { label: 'Align', when: { signal: 'ship.quantum.state', is: 'aligning' } }, { label: 'Jump', when: { signal: 'ship.quantum.state', is: 'traveling' } }] },
      { kind: 'banner', at: [0, 19, 16, 5], items: [{ when: { signal: 'game.running', is: true }, text: 'Missile lock', tone: 'warn' }], calm: 'All clear' },
      { kind: 'clock', at: [16, 19, 8, 5], zone: 'utc' },
    ]),
  },
  {
    at: [0, 10, 24, 3],
    panel: panel('Navigation', [24, 3], [
      { kind: 'nav_strip', at: [0, 0, 10, 24] },
      { kind: 'nav_radar', at: [10, 0, 4, 24] },
      { kind: 'daylight', at: [14, 0, 5, 14] },
      { kind: 'qt_floor', at: [14, 14, 5, 10] },
      { kind: 'timers', at: [19, 0, 5, 12] },
      { kind: 'logbook', at: [19, 12, 5, 12], of: 'cooldowns' },
    ]),
  },
  {
    at: [0, 13, 24, 2],
    panel: panel('Controls', [24, 2], [
      { kind: 'toggle', at: [0, 0, 3, 24], when: { signal: 'control.lights', is: 'ON' }, on: 'v_lights_on', off: 'v_lights_off', label: 'Lights' },
      { kind: 'wheel_menu', at: [3, 0, 2, 24], items: [{ label: 'Emotes', icon: 'hand', items: [{ label: 'Wave', action: 'emote_wave' }] }, { label: 'Pages', go: 'overview' }] },
      { kind: 'selector', at: [5, 0, 6, 24], items: [{ label: 'SCM', action: 'v_master_mode_set_scm', when: { signal: 'control.master_mode', is: 'SCM' } }, { label: 'NAV', action: 'v_master_mode_set_nav', when: { signal: 'control.master_mode', is: 'NAV' } }] },
      { kind: 'stepper', at: [11, 0, 4, 24], minus: 'v_dec_scan_focus_level', plus: 'v_inc_scan_focus_level', label: 'Focus' },
      { kind: 'sounds', at: [15, 0, 2, 24] },
      { kind: 'app_switch', at: [17, 0, 2, 24], switch: 'telemetry' },
      { kind: 'map', at: [19, 0, 1, 14] },
      { kind: 'emotes', at: [19, 14, 1, 10] },
      { kind: 'page', at: [20, 0, 2, 12], go: 'next' },
      { kind: 'pages', at: [20, 12, 2, 12], go: 'overview' },
      { kind: 'wheel', at: [22, 0, 2, 24], items: [{ label: 'Wave', action: 'emote_wave' }, { label: 'Salute', action: 'emote_salute' }, { label: 'Point', action: 'emote_point' }, { label: 'Cheer', action: 'emote_cheer' }] },
    ]),
  },
  {
    at: [0, 12, 24, 5],
    panel: panel('Team', [24, 5], [
      { kind: 'party', at: [0, 0, 12, 24], size: 'compact' },
      { kind: 'fleet', at: [12, 0, 6, 24], size: 'strip' },
      { kind: 'target', at: [18, 0, 6, 8] },
      { kind: 'squad', at: [18, 8, 6, 8] },
      { kind: 'help', at: [18, 16, 6, 8] },
    ]),
  },
];
