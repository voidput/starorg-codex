/**
 * What setup asks and does (docs/plans/specs/feature-setup.md): the features the player ticks,
 * the steps those need, and the changes that "Set up" makes. Pure rules over the draft and what is
 * there now (`Facts`), unit-tested in tests/featureflow.test.ts; SetupWizard.svelte reads the
 * facts from the stores, setupApply.ts carries the changes out.
 *
 * - A feature shows as it is now until the player ticks or unticks it (`draft.want`), so opened
 *   again setup changes only what the player changes, and nothing at all when nothing was.
 * - A child (extra screens, the overlays, the phone) needs Live telemetry: ticking it ticks that.
 * - Unticking switches off and never deletes: game text, display sets, cockpits, overlays and
 *   paired devices stay.
 */
import type { InstallSummary, WindowSettings, AutostartStatus } from '../../lib/contract/types';
import { autoWhat, parseAutoWhat, type AutoTrigger, type AutoWhatSaved } from '../../lib/displayAutoOpen.ts';
import type { MonitorInfo } from '../../lib/display.ts';
import { freshSetId, setProblem, type DisplaySet, type SetEntry } from '../../lib/displaySets.ts';
import type { Draft } from './draft.svelte.ts';
import { TELEMETRY, setWish, wanted as extraWanted, type ExtraRow } from './extras.ts';
import { entriesFrom, freeSetName, screenLines, setChanges, windowWords, type ScreenLine } from './screens.ts';
import { startupChain } from './startupChain.ts';
import { mainCockpit } from './suggest.ts';

export type FeatureId = 'strings' | 'telemetry' | 'screens' | 'gameOverlay' | 'streamOverlay' | 'phone';
export type StepId = 'features' | 'install' | 'channels' | 'enhancements' | 'telemetry' | 'cockpit' | 'screens' | 'overlays' | 'prefs' | 'startup' | 'review' | 'apply';
/** Setup opened for one thing only. */
export type OnlyId = FeatureId | 'startup';

export const CHILDREN = ['screens', 'gameOverlay', 'streamOverlay', 'phone'] as const satisfies readonly FeatureId[];
export const FEATURES = ['strings', 'telemetry', ...CHILDREN] as const satisfies readonly FeatureId[];
const isChild = (id: FeatureId): boolean => (CHILDREN as readonly FeatureId[]).includes(id);

export const FEATURE_TEXT: Readonly<Record<FeatureId, { name: string; text: string; experimental?: true }>> = {
  strings: { name: 'Better game text', text: "Item stats in names, blueprint details and text fixes, written into the game's text file. A backup is made first." },
  telemetry: { name: 'Live telemetry (cockpit)', text: 'Your ship, health and shields while you play, read from the game on this PC.' },
  screens: { name: 'Extra screens and MFDs', text: 'Cockpits on your other monitors or a touch strip.' },
  gameOverlay: { name: 'Overlay over the game', text: 'One of your overlays on top of the running game. Not every desktop can show it.', experimental: true },
  streamOverlay: { name: 'Overlay for streaming (OBS)', text: 'A transparent browser source for OBS, served only on this PC.' },
  phone: { name: 'Phone or tablet', text: 'Live data on a device on your network. Only devices you pair can see it.' },
};

/** What unticking one that is on does, said beside it and in Review. */
export const OFF_TEXT: Readonly<Record<FeatureId, string>> = {
  strings: 'Applied game text stays. To take it out, use Remove changes on Home.',
  telemetry: 'Turns Live telemetry off and takes its line out of USER.cfg. Cockpits, display sets and overlays stay.',
  screens: 'Stops opening displays with the game. Saved display sets stay.',
  gameOverlay: 'Turns the overlay off. Your overlays stay.',
  streamOverlay: 'Stops serving it on this PC. Sources in OBS show nothing until it is on again.',
  phone: 'Turns LAN view off. Paired devices stay paired.',
};

/** Words for a plugin under "More"; others use the plugin's own. */
export const MORE_TEXT: Readonly<Record<string, { name: string; text: string }>> = {
  'tools.starorg.relay': { name: 'Share with your team', text: 'Send the live data you choose to a relay. Nothing is sent until you start sharing.' },
  'tools.starorg.mcp': { name: 'Assistant server', text: 'Lets an assistant on this PC look up game data. You choose its memory limit before it starts.' },
};
/** What ticking one does, where it is not just its switch. */
const MORE_ON: Readonly<Record<string, string>> = {
  'tools.starorg.relay': 'Turns on Share with your team. Nothing is sent until you start sharing.',
  'tools.starorg.mcp': 'Leaves the Assistant server off until you choose its memory limit, right after this.',
};
export const moreName = (r: Pick<ExtraRow, 'id' | 'name'>): string => MORE_TEXT[r.id]?.name ?? r.name;

export type TelemetryMode = 'metrics' | 'actions';
export interface TeleChannel {
  install: string;
  channel: string;
  offered: boolean;
  user_cfg: string;
  line: { line: string; state: 'no-file' | 'missing' | 'set' | 'other' };
}

/** What is there now. A part that is not read yet is null and changes nothing. */
export interface Facts {
  /** Nothing was ever set up. */
  firstRun: boolean;
  on: Readonly<Record<FeatureId, boolean>>;
  /** This build has it. */
  has: Readonly<Record<FeatureId, boolean>>;
  more: readonly ExtraRow[];
  /** The app knows an install of the game already. */
  installSaved: boolean;
  installs: readonly Pick<InstallSummary, 'id'>[];
  tele: { channels: readonly TeleChannel[]; /** `install/CHANNEL` it is for now; while it is off, the one its settings page shows too. */ target: string | null; mode: TelemetryMode } | null;
  /** The cockpit picked for the Live telemetry page; null: none was. */
  mainCockpit: string | null;
  nameOf: (id: string) => string | null;
  monitors: readonly MonitorInfo[];
  sets: readonly DisplaySet[];
  /** The sets were saved by a newer app: not to be written. */
  setsLocked: boolean;
  auto: { open: boolean; close: boolean; trigger: AutoTrigger; what: string };
  gameOverlay: { design: string | null; /** Its screen, as `monitorKey`. */ monitor: string; /** Yours. */ designs: readonly { id: string; name: string }[]; ready: readonly { id: string; name: string }[]; /** Room for a copy. */ room: boolean; screenWords: (monitor: string) => string } | null;
  window: WindowSettings | null;
  autostart: AutostartStatus | null;
}

/** The Live telemetry page's cockpit while none was picked (lib/liveRoom.ts). */
export const DEFAULT_COCKPIT = 'builtin-design-dashboard';
export const telKey = (c: { install: string; channel: string }): string => `${c.install}/${c.channel}`;

// ---- Ticks -------------------------------------------------------------------------------------

export const wants = (d: Draft, f: Facts, id: FeatureId): boolean => f.has[id] && (d.want[id] ?? f.on[id]);
const listed = (names: string[]): string => names.join(', ');

/** Tick or untick one, with what goes with it. The answer is what else changed, in words, or null. */
export function setWant(d: Draft, f: Facts, id: FeatureId, on: boolean): string | null {
  const parent = wants(d, f, 'telemetry');
  const had = [...CHILDREN.filter((c) => wants(d, f, c)).map((c) => FEATURE_TEXT[c].name), ...teleRows(f).filter((r) => extraWanted(f.more, d.extras, r.id)).map(moreName)];
  d.want[id] = on;
  if (!on) delete d.revisit[id];
  if (on && id === 'telemetry' && !parent) {
    // What is on now went off only with the untick: it comes back as it is.
    const back: string[] = [];
    for (const c of CHILDREN) if (f.has[c] && f.on[c] && d.want[c] === false) (delete d.want[c], back.push(FEATURE_TEXT[c].name));
    for (const r of teleRows(f)) if (r.on && d.extras[r.id] === false) (d.extras = setWish(f.more, d.extras, r.id, true)), back.push(moreName(r));
    const { [TELEMETRY]: _, ...wish } = d.extras;
    d.extras = wish;
    if (back.length) return `Ticked again with it: ${listed(back)}.`;
  }
  if (on && isChild(id) && !parent) {
    d.want.telemetry = true;
    return `Live telemetry is ticked too: ${FEATURE_TEXT[id].name} needs it.`;
  }
  if (!on && id === 'telemetry') {
    for (const c of CHILDREN) if (wants(d, f, c)) (d.want[c] = false), delete d.revisit[c];
    for (const r of teleRows(f)) if (extraWanted(f.more, d.extras, r.id)) d.extras = setWish(f.more, d.extras, r.id, false);
    if (had.length) return `Unticked with it: ${listed(had)}.`;
  }
  return null;
}

const teleRows = (f: Facts): ExtraRow[] => f.more.filter((r) => r.requires.includes(TELEMETRY));

/** The same for a plugin under "More". */
export function setMore(d: Draft, f: Facts, id: string, on: boolean): string | null {
  const row = f.more.find((r) => r.id === id);
  if (!row) return null;
  const { [TELEMETRY]: _, ...wish } = setWish(f.more, d.extras, id, on);
  d.extras = wish;
  if (!on || !row.requires.includes(TELEMETRY) || wants(d, f, 'telemetry')) return null;
  d.want.telemetry = true;
  return `Live telemetry is ticked too: ${moreName(row)} needs it.`;
}
export const wantsMore = (d: Draft, f: Facts, id: string): boolean => extraWanted(f.more, d.extras, id);

/** A feature whose steps are asked: ticked, and new or opened again by the player. */
export const active = (d: Draft, f: Facts, id: FeatureId): boolean => wants(d, f, id) && (!f.on[id] || !!d.revisit[id] || d.only === id);

/** Open setup for one thing: ticked, with its own steps. */
export function setOnly(d: Draft, f: Facts, only: OnlyId): void {
  d.only = only;
  if (only === 'startup') return;
  setWant(d, f, only, true);
  if (f.on[only]) d.revisit[only] = true;
}

/** "Use the recommended setup": better game text with the wizard's own choices, nothing else. */
export function recommend(d: Draft, f: Facts): void {
  d.want = f.on.strings ? {} : { strings: true };
  d.revisit = f.on.strings ? { strings: true } : {};
  d.extras = {};
  d.preset = 'recommended';
  d.fix_known_bugs = true;
  d.component_tag_placement = 'suffix';
  d.channels = {};
}

// ---- Steps -------------------------------------------------------------------------------------

export function stepsFor(d: Draft, f: Facts): StepId[] {
  const strings = active(d, f, 'strings');
  const tele = active(d, f, 'telemetry');
  // With several installs, going over the game text again can also mean another install.
  const install = ((strings || (tele && !f.on.telemetry)) && !f.installSaved) || (strings && !f.firstRun && f.installs.length > 1);
  const out: StepId[] = d.only ? [] : ['features'];
  if (d.only !== 'startup') {
    if (install) out.push('install');
    if (strings) out.push('channels', 'enhancements');
    if (tele) out.push('telemetry', 'cockpit');
    if (active(d, f, 'screens')) out.push('screens');
    if (active(d, f, 'gameOverlay') || active(d, f, 'streamOverlay') || active(d, f, 'phone')) out.push('overlays');
  }
  if (!d.only && f.firstRun) out.push('prefs');
  if (!d.only || d.only === 'startup' || d.only === 'screens') out.push('startup');
  return [...out, 'review', 'apply'];
}

/** The first step of a feature. */
export const FIRST_STEP: Readonly<Record<FeatureId, StepId>> = { strings: 'channels', telemetry: 'telemetry', screens: 'screens', gameOverlay: 'overlays', streamOverlay: 'overlays', phone: 'overlays' };

// ---- What is picked in each step, with what is there now where nothing was ---------------------

/** The channels Live telemetry can be for: of the chosen install, else of any. */
export function teleOffered(d: Draft, f: Facts): TeleChannel[] {
  const all = (f.tele?.channels ?? []).filter((c) => c.offered);
  const mine = all.filter((c) => c.install === d.install);
  return mine.length && !f.on.telemetry ? mine : all;
}
export function teleTarget(d: Draft, f: Facts): TeleChannel | null {
  const list = teleOffered(d, f);
  const by = (k: string | null) => list.find((c) => telKey(c) === k);
  return by(d.telemetry.channel) ?? by(f.tele?.target ?? null) ?? list[0] ?? null;
}
export const teleMode = (d: Draft, f: Facts): TelemetryMode => d.telemetry.mode ?? f.tele?.mode ?? 'metrics';

/** The Live telemetry page's cockpit: picked here, the saved one, else the suggestion. */
export const cockpitChoice = (d: Draft, f: Facts): string => d.mainCockpit ?? f.mainCockpit ?? mainCockpit(d.activity ?? 'all');

export interface ScreensChoice {
  /** `keep`: the saved sets stay as they are. */
  target: 'keep' | 'new' | string;
  set: DisplaySet | null;
  name: string;
  lines: ScreenLine[];
  /** The set as it will be saved; null for `keep`. */
  next: DisplaySet | null;
}
export function screensChoice(d: Draft, f: Facts): ScreensChoice {
  const picked = f.sets.find((s) => s.id === d.screens.target) ?? null;
  const target = picked && !f.setsLocked ? picked.id : f.setsLocked || (d.screens.target !== 'new' && f.sets.length) ? 'keep' : 'new';
  const set = target === picked?.id ? picked : null;
  const lines = screenLines(f.monitors, d.activity ?? 'all', set, d.screens.lines, f.nameOf);
  const name = d.screens.name ?? set?.name ?? freeSetName(f.sets);
  const next = target === 'keep' ? null : { id: set?.id ?? freshSetId(f.sets), name, entries: entriesFrom(set, f.monitors, lines) };
  return { target, set, name, lines, next };
}
/** What "Change <set>" changes, line by line. */
export function setDiff(c: ScreensChoice, f: Facts): string[] {
  if (!c.set || !c.next) return [];
  return [...(c.next.name.trim() !== c.set.name ? [`Its name: ${c.next.name.trim()}.`] : []), ...setChanges(c.set, c.next.entries, f.monitors, f.nameOf)];
}

/** Value of "a copy of a ready-made overlay" in the overlay choice. */
export const COPY = 'copy:';
export function overlayChoice(d: Draft, f: Facts): { design: string | null; monitor: string } {
  const g = f.gameOverlay;
  if (!g) return { design: null, monitor: 'main' };
  const there = (id: string | null) => !!id && (g.designs.some((x) => x.id === id) || (g.room && g.ready.some((x) => COPY + x.id === id)));
  const design = [d.gameOverlay.design, g.design, g.designs[0]?.id ?? null, g.ready[0] ? COPY + g.ready[0].id : null].find(there) ?? null;
  return { design, monitor: d.gameOverlay.monitor ?? g.monitor };
}
export function overlayName(design: string | null, f: Facts): string {
  const g = f.gameOverlay;
  return (design?.startsWith(COPY) ? g?.ready.find((x) => COPY + x.id === design) : g?.designs.find((x) => x.id === design))?.name ?? 'your overlay';
}

export interface StartupChoice {
  autostart: boolean;
  minimized: boolean;
  where: 'tray' | 'taskbar';
  openOn: boolean;
  /** `new`: the set this setup makes. */
  what: 'last' | 'new' | AutoWhatSaved;
  trigger: AutoTrigger;
  close: boolean;
}
export function startupChoice(d: Draft, f: Facts): StartupChoice {
  const s = d.startup;
  const w = f.window;
  const screens = wants(d, f, 'screens') && wants(d, f, 'telemetry');
  const c = active(d, f, 'screens') ? screensChoice(d, f) : null;
  const saved = parseAutoWhat(f.auto.what);
  // Not on yet: the set of this setup is what the player means.
  const what = s.what ?? (!f.auto.open && c && c.target !== 'keep' ? (c.target === 'new' ? 'new' : (`set:${c.target}` as const)) : saved);
  return {
    autostart: s.autostart ?? f.autostart?.state === 'on',
    minimized: s.minimized ?? !!w?.start_minimized,
    where: !w?.tray_available ? 'taskbar' : (s.where ?? (w.start_to_taskbar ? 'taskbar' : 'tray')),
    openOn: screens && (s.openOn ?? f.auto.open),
    what: what === 'new' && c?.target !== 'new' ? saved : what,
    trigger: s.trigger ?? f.auto.trigger,
    close: s.close ?? f.auto.close,
  };
}

/** The new set is saved as `id`: trying again changes that one, and what opens with the game stays it. */
export function newSetSaved(d: Draft, id: string): void {
  d.screens.target = id;
  if (d.startup.what === 'new') d.startup.what = `set:${id}`;
}

/** Review's sentence on how it all starts. */
export function chainOf(d: Draft, f: Facts): string {
  const s = startupChoice(d, f);
  const c = active(d, f, 'screens') ? screensChoice(d, f) : null;
  const saved = s.what === 'new' || s.what === 'last' ? null : autoWhat(s.what, f.sets);
  const set = s.what === 'new' ? c?.next : saved?.kind === 'set' ? (c?.set?.id === saved.set.id ? c.next : saved.set) : null;
  return startupChain({
    withPc: s.autostart,
    minimized: s.minimized ? s.where : null,
    displays: s.openOn ? { set: set?.name.trim() ?? null, lines: set ? windowWords(set.entries, f.monitors, f.nameOf) : [], trigger: s.trigger, close: s.close } : null,
    overlay: f.gameOverlay && wants(d, f, 'gameOverlay') && wants(d, f, 'telemetry') ? f.gameOverlay.screenWords(overlayChoice(d, f).monitor) : null,
  });
}

// ---- What setup does ---------------------------------------------------------------------------

/** One change setup makes, in the order it makes them. */
export interface Change {
  id: 'prefs' | 'telemetry' | 'cockpit' | 'screens' | 'auto' | 'gameOverlay' | 'streamOverlay' | 'phone' | 'window' | 'autostart' | 'strings' | `more:${string}`;
  /** What it is, for the result. */
  name: string;
  text: string;
  on?: boolean;
}

const and = (names: string[]): string => (names.length < 2 ? (names[0] ?? '') : `${names.slice(0, -1).join(', ')} and ${names.at(-1)}`);

export function changes(d: Draft, f: Facts): Change[] {
  const out: Change[] = [];
  const add = (id: Change['id'], name: string, text: string, on = true): void => void out.push({ id, name, text, on });
  const parts = (id: OnlyId) => !d.only || d.only === id;
  if (!d.only && f.firstRun && d.visited.includes('prefs')) add('prefs', 'Preferences', 'Saves your preferences.');

  // Live telemetry on goes before what needs it, off goes after.
  const teleWant = wants(d, f, 'telemetry');
  const tele = (): void => {
    if (!teleWant) return add('telemetry', 'Live telemetry', OFF_TEXT.telemetry, false);
    const t = teleTarget(d, f);
    const words = `${t ? ` for ${t.channel}` : ''}${teleMode(d, f) === 'actions' ? ', with game actions' : ''}`;
    const line = t && (t.line.state === 'missing' || t.line.state === 'no-file') ? ` Adds its line to ${t.channel}'s USER.cfg.` : '';
    add('telemetry', 'Live telemetry', `${f.on.telemetry ? 'Changes' : 'Turns on'} Live telemetry${words}.${line}`);
  };
  const teleChanged = () => {
    const t = teleTarget(d, f);
    if (!t) return false;
    return telKey(t) !== (f.tele?.target ?? null) || teleMode(d, f) !== f.tele?.mode || t.line.state === 'missing' || t.line.state === 'no-file';
  };
  if (teleWant && (!f.on.telemetry || (active(d, f, 'telemetry') && teleChanged()))) tele();

  // On: one that others need first; off: the other way round. Setup opened for one thing changes
  // these only when Live telemetry, which they need, goes.
  const more = f.more.filter((r) => wantsMore(d, f, r.id) !== r.on);
  for (const r of [...more.filter((x) => !x.on), ...more.filter((x) => x.on).reverse()]) {
    add(`more:${r.id}`, moreName(r), r.on ? `Turns off ${moreName(r)}.` : MORE_ON[r.id] ?? `Turns on ${moreName(r)}.`, !r.on);
  }
  const simple = (id: 'streamOverlay' | 'phone', on: string) => {
    const want = wants(d, f, id);
    if (f.has[id] && want !== f.on[id] && (parts(id) || d.only === 'telemetry')) add(id, FEATURE_TEXT[id].name, want ? on : OFF_TEXT[id], want);
  };
  simple('streamOverlay', 'Serves your overlay for OBS on this PC only. You add the browser source in OBS afterwards.');
  simple('phone', 'Turns on LAN view on your home network. Only devices you pair can see the live data.');

  if (active(d, f, 'telemetry') && cockpitChoice(d, f) !== (f.mainCockpit ?? DEFAULT_COCKPIT)) {
    add('cockpit', 'Your cockpit', `Shows ${f.nameOf(cockpitChoice(d, f)) ?? 'the chosen cockpit'} on the Live telemetry page.`);
  }
  if (active(d, f, 'screens')) {
    const c = screensChoice(d, f);
    if (c.target === 'new' && c.next) add('screens', 'Screens and MFDs', `Saves a new display set, ${c.next.name.trim()}: ${windowWords(c.next.entries, f.monitors, f.nameOf).join(', ')}.`);
    else if (setDiff(c, f).length) add('screens', 'Screens and MFDs', `Changes the display set ${c.set!.name}: ${setDiff(c, f).join(' ')}`);
  }
  autoChange(d, f, add);

  if (f.gameOverlay && (parts('gameOverlay') || d.only === 'telemetry')) {
    const want = wants(d, f, 'gameOverlay');
    const c = overlayChoice(d, f);
    const name = overlayName(c.design, f);
    if (!want && f.on.gameOverlay && f.has.gameOverlay) add('gameOverlay', 'Overlay over the game', OFF_TEXT.gameOverlay, false);
    else if (active(d, f, 'gameOverlay') && (!f.on.gameOverlay || c.design !== f.gameOverlay.design || c.monitor !== f.gameOverlay.monitor)) {
      add('gameOverlay', 'Overlay over the game', `${c.design?.startsWith(COPY) ? `Adds a copy of ${name} to your overlays and shows it` : `Shows ${name}`} over the game on ${f.gameOverlay.screenWords(c.monitor)} (experimental).`);
    }
  }
  if (!teleWant && f.on.telemetry) tele();

  if (!d.only || d.only === 'startup' || d.only === 'screens') {
    const s = startupChoice(d, f);
    const w = f.window;
    if (w && (s.minimized !== w.start_minimized || (s.minimized && w.tray_available && (s.where === 'taskbar') !== w.start_to_taskbar))) {
      add('window', 'Start minimized', s.minimized ? `Starts the app minimized to the ${s.where}.` : 'Starts the app with its window shown.', s.minimized);
    }
    if (f.autostart?.available && d.startup.autostart !== null && d.startup.autostart !== (f.autostart.state === 'on')) {
      add('autostart', 'Start with the PC', d.startup.autostart ? 'Starts StarOrg Codex when the PC starts.' : 'Stops starting StarOrg Codex when the PC starts.', d.startup.autostart);
    }
  }
  if (active(d, f, 'strings') && parts('strings')) {
    const ch = Object.keys(d.channels).filter((c) => d.channels[c]?.consent);
    add('strings', 'Better game text', `Backs up and writes the game text of ${and(ch) || 'the chosen channels'}.`);
  }
  return out;
}

function autoChange(d: Draft, f: Facts, add: (id: Change['id'], name: string, text: string, on?: boolean) => void): void {
  if (d.only && d.only !== 'startup' && d.only !== 'screens' && d.only !== 'telemetry') return;
  const s = startupChoice(d, f);
  if (!s.openOn) {
    // Only when the player unticked it here. With Live telemetry off already, or not read, the
    // displays cannot open either, but nobody asked to change the switch.
    const off = d.startup.openOn === false || d.want.screens === false || (d.want.telemetry === false && f.on.telemetry);
    if (f.auto.open && off) add('auto', 'Open with the game', 'Stops opening displays with the game. Saved display sets stay.', false);
    return;
  }
  const what = s.what === 'new' ? null : s.what;
  if (f.auto.open && what === parseAutoWhat(f.auto.what) && s.trigger === f.auto.trigger && s.close === f.auto.close) return;
  const set = what === null ? screensChoice(d, f).name.trim() : (f.sets.find((x) => `set:${x.id}` === what)?.name ?? 'what you opened last');
  const when = s.trigger === 'start' ? 'as soon as the game starts' : 'when you are in the game on a server';
  add('auto', 'Open with the game', `Opens ${set} ${when}${s.close ? ', and closes it with the game' : ''}.`);
}

// ---- Why a step cannot be left -------------------------------------------------------------------

export const NO_TELEMETRY_CHANNEL = 'Live telemetry needs game version 5.0 or newer. None of your channels has it.';

/** The steps this module knows; null: nothing stands in the way. */
export function featureBlock(step: StepId, d: Draft, f: Facts): string | null {
  if (step === 'features') {
    const any = FEATURES.some((id) => wants(d, f, id)) || f.more.some((r) => wantsMore(d, f, r.id));
    return any || changes(d, f).length ? null : 'Tick at least one thing, or close setup.';
  }
  if (step === 'telemetry') {
    if (!f.tele) return 'Wait until the channels have been read.';
    return teleTarget(d, f) ? null : NO_TELEMETRY_CHANNEL;
  }
  if (step === 'screens') {
    const c = screensChoice(d, f);
    if (!c.next) return null;
    if (!(c.next.entries as SetEntry[]).length) return 'Tick at least one screen, or go back and untick Extra screens and MFDs.';
    return setProblem(c.next, f.sets);
  }
  return null;
}
