/**
 * Setup wizard state. Steps derive from the draft and what is there now (`stepsFor`, features.ts;
 * spec 9.4: "steps derive from state, so an interrupted setup resumes"); the draft is kept in
 * localStorage per viewer until setup succeeds. Setup opened for one thing keeps a draft of its own.
 */
import { ACK_LABEL, ackKey, foreignOf, type ForeignChannel } from '../../lib/foreign.ts';
export { ackKey };
import { LAN, OVERLAY, TELEMETRY, type Extras } from './extras.ts';
import type { SetupPlan, ChannelSummary, InstallSummary, Preset, Settings, SetupRequest, TagPlacement, Theme } from '@/lib/contract/types';

import type { AutoTrigger } from '../../lib/displayAutoOpen.ts';
import { featureBlock, type Facts, type FeatureId, type OnlyId, type StepId, type TelemetryMode } from './features.ts';
import type { ScreenLine } from './screens.ts';
import type { Activity } from './suggest.ts';
export { stepsFor } from './features.ts';
export type { StepId } from './features.ts';

/** Every step there can be, in order; `stepsFor` says which ones this setup has. */
export const STEP_META: { id: StepId; title: string; short: string }[] = [
  { id: 'features', title: 'What do you want to use?', short: 'Features' },
  { id: 'install', title: 'Find your game', short: 'Game' },
  { id: 'channels', title: 'Choose channels', short: 'Channels' },
  { id: 'enhancements', title: 'Pick enhancements', short: 'Enhancements' },
  { id: 'telemetry', title: 'Live telemetry', short: 'Telemetry' },
  { id: 'cockpit', title: 'Your cockpit', short: 'Cockpit' },
  { id: 'screens', title: 'Screens and MFDs', short: 'Screens' },
  { id: 'overlays', title: 'Overlays and phone', short: 'Overlays' },
  { id: 'prefs', title: 'Preferences', short: 'Preferences' },
  { id: 'startup', title: 'Starting up', short: 'Starting up' },
  { id: 'review', title: 'Review', short: 'Review' },
  { id: 'apply', title: 'Result', short: 'Result' },
];
export const stepMeta = (id: StepId) => STEP_META.find((s) => s.id === id)!;

export interface ChannelChoice {
  consent: boolean;
  /** For a non-English channel: null = not answered yet (the wizard asks, never defaults). */
  switch_language: boolean | null;
}

export interface Draft {
  install: string | null;
  channels: Record<string, ChannelChoice>;
  preset: Preset;
  fix_known_bugs: boolean;
  /** Component name tag before or after the item name (Enhancements step). The wizard
   *  starts with after (suffix); a draft saved before this was asked has none, and loadDraft
   *  fills in that default too (nothing was chosen yet). A SetupRequest without the field
   *  still means prefix in Rust, so older callers are unchanged. */
  component_tag_placement: TagPlacement;
  /** App settings asked in setup; null until seeded from the saved Settings (or the defaults). */
  prefs: Prefs | null;
  /** Plugins under "More": ticks by row id (extras.ts); a row with none keeps its current state. */
  extras: Extras;
  v: 2;
  /** The features ticked or unticked here; one with no entry is as it is now. Every field below
   *  works the same way: null, or absent, shows and keeps what is there. */
  want: Partial<Record<FeatureId, boolean>>;
  /** On already, and the player asked to go over its steps again. */
  revisit: Partial<Record<FeatureId, boolean>>;
  /** Setup was opened for this one thing. */
  only: OnlyId | null;
  activity: Activity | null;
  /** `install/CHANNEL`, and what may be done with the game. */
  telemetry: { channel: string | null; mode: TelemetryMode | null };
  mainCockpit: string | null;
  /** `new`, or the id of the display set to change. */
  screens: { target: string | null; name: string | null; lines: ScreenLine[] | null };
  /** An overlay's place, or `copy:` and a ready-made one's id; the monitor as in `monitorKey`. */
  gameOverlay: { design: string | null; monitor: string | null };
  /** `what`: `last`, `new` (the set made here) or `set:<id>`. */
  startup: { autostart: boolean | null; minimized: boolean | null; where: 'tray' | 'taskbar' | null; openOn: boolean | null; what: 'last' | 'new' | `set:${string}` | null; trigger: AutoTrigger | null; close: boolean | null };
  /** The open step, and every step seen, for resuming and the rail. */
  at: StepId;
  visited: StepId[];
  /** `ackKey` of the other tools' files the user agreed to back up and replace (Review). Never
   *  saved with the draft: a resumed setup asks again. */
  replace_ack: string | null;
}

const KEY = 'starorg:setup-draft';
/** The steps of a draft from before 2.3 (no `v`), whose place was an index (`reached`). */
const V1_STEPS = ['install', 'channels', 'enhancements', 'prefs', 'plugins', 'review', 'apply'] as const;
/** Index the removed "Game data source" step had (after Channels). */
const LEGACY_SOURCE_STEP = 2;
/** Index of the Plugins step (2026-12-25 to 2.2, after Preferences). */
const PLUGINS_STEP = 4;

export function emptyDraft(): Draft {
  return {
    install: null,
    channels: {},
    preset: 'recommended',
    fix_known_bugs: true,
    component_tag_placement: 'suffix',
    prefs: null,
    extras: {},
    v: 2,
    want: {},
    revisit: {},
    only: null,
    activity: null,
    telemetry: { channel: null, mode: null },
    mainCockpit: null,
    screens: { target: null, name: null, lines: null },
    gameOverlay: { design: null, monitor: null },
    startup: { autostart: null, minimized: null, where: null, openOn: null, what: null, trigger: null, close: null },
    at: 'features',
    visited: ['features'],
    replace_ack: null,
  };
}

/** Its own key for setup opened for one thing, so it never replaces a half-done setup. */
const keyOf = (only: OnlyId | null): string => (only ? `${KEY}:${only}` : KEY);

type Saved = Partial<Draft> & { data_source?: unknown; reached?: unknown };

/** A draft from before 2.3: setup was for the game text only. Its choices stay, and it goes on at
 *  the first step, with the steps it had seen marked as such. */
function fromV1({ reached: at, data_source, ...saved }: Saved): Draft {
  let reached = typeof at === 'number' ? at : 0;
  // Saved before the Plugins step was added: it has no `extras`, and Review and Apply moved down by one.
  if (!('extras' in saved) && reached >= PLUGINS_STEP) reached += 1;
  // Saved before the "Game data source" step was removed (2026-11-17; game data is always read
  // on this computer): the steps after it moved up by one.
  if (data_source !== undefined && reached > LEGACY_SOURCE_STEP) reached -= 1;
  const seen = V1_STEPS.slice(0, reached + 1).filter((s) => s !== 'plugins' && s !== 'apply');
  // Its Plugins step also had what is a part of its own now.
  const { [TELEMETRY]: tele, [OVERLAY]: streamOverlay, [LAN]: phone, ...extras } = saved.extras ?? {};
  const telemetry = streamOverlay || phone ? true : tele;
  const want = { strings: true, ...(telemetry !== undefined && { telemetry }), ...(streamOverlay !== undefined && { streamOverlay }), ...(phone !== undefined && { phone }) };
  return { ...emptyDraft(), ...saved, extras, v: 2, want, at: 'features', visited: ['features', ...seen], replace_ack: null };
}

export function loadDraft(only: OnlyId | null = null): Draft | null {
  try {
    const s = localStorage.getItem(keyOf(only));
    if (!s) return null;
    const saved = JSON.parse(s) as Saved;
    if (saved.v !== 2) return fromV1(saved);
    const empty = emptyDraft();
    return {
      ...empty,
      ...saved,
      telemetry: { ...empty.telemetry, ...saved.telemetry },
      screens: { ...empty.screens, ...saved.screens },
      gameOverlay: { ...empty.gameOverlay, ...saved.gameOverlay },
      startup: { ...empty.startup, ...saved.startup },
      visited: Array.isArray(saved.visited) ? saved.visited : empty.visited,
      only,
      replace_ack: null,
    };
  } catch {
    return null;
  }
}

export function saveDraft(d: Draft): void {
  try {
    localStorage.setItem(keyOf(d.only), JSON.stringify({ ...d, replace_ack: null }));
  } catch {
    /* fine */
  }
}

export function clearDraft(only: OnlyId | null = null): void {
  try {
    localStorage.removeItem(keyOf(only));
  } catch {
    /* fine */
  }
}

/** Default choice for a channel the first time it is shown: English channels with a build are ticked. */
export function defaultChoice(c: ChannelSummary): ChannelChoice {
  return { consent: c.language !== 'other' && !c.build_error, switch_language: c.language === 'other' ? null : false };
}

export function ensureChoices(d: Draft, install: InstallSummary | null): void {
  if (!install) return;
  for (const c of install.channels) d.channels[c.channel] ??= defaultChoice(c);
  for (const k of Object.keys(d.channels)) if (!install.channels.some((c) => c.channel === k)) delete d.channels[k];
}

/** Why the user cannot leave a step yet; null = ok. `facts` for the steps of features.ts. */
export function blocker(step: StepId, d: Draft, install: InstallSummary | null, facts: Facts | null = null): string | null {
  switch (step) {
    case 'install':
      return install ? null : 'Choose an install, or browse to the folder that contains LIVE.';
    case 'channels': {
      if (!install) return 'Choose an install first.';
      const picked = install.channels.filter((c) => d.channels[c.channel]?.consent);
      if (!picked.length) return 'Choose at least one channel.';
      const open = picked.find((c) => c.language === 'other' && d.channels[c.channel]?.switch_language !== true);
      return open ? `Answer the language question for ${open.channel}.` : null;
    }
    case 'review':
      return install ? ackBlock(d, foreignPicked(d, install)) : 'Choose an install first.';
    default:
      return facts && featureBlock(step, d, facts);
  }
}

/**
 * Ticked channels that hold another tool's file: setup backs it up and replaces it. With the
 * Review plan, also a file the dry run found that the earlier scan did not (`replaces_tool`).
 */
export function foreignPicked(d: Draft, install: InstallSummary, plan: SetupPlan | null = null): ForeignChannel[] {
  const out = install.channels.filter((c) => d.channels[c.channel]?.consent).flatMap((c) => foreignOf(c) ?? []);
  for (const c of plan?.channels ?? []) {
    if (!c.replaces_tool || !d.channels[c.channel]?.consent) continue;
    const have = out.find((f) => f.channel === c.channel);
    if (!have) out.push({ channel: c.channel, tool: c.replaces_tool });
    else have.tool ??= c.replaces_tool === 'another tool' ? null : c.replaces_tool;
  }
  return out;
}

export function ackBlock(d: Draft, fs: ForeignChannel[]): string | null {
  return fs.length && d.replace_ack !== ackKey(fs) ? `Tick "${ACK_LABEL}" to let setup replace ${fs.map((f) => `${f.channel}'s`).join(' and ')} file.` : null;
}

/** How long Review waits before asking again while another process reads game data. */
export const BUSY_RETRY_MS = 3000;

/** A Review plan that could not read a channel's game data (`game-data` warning, "<channel>: why"). */
export function unreadChannels(plan: SetupPlan): { channel: string; why: string }[] {
  return plan.warnings
    .filter((w) => w.kind === 'game-data')
    .map((w) => {
      const i = w.detail.indexOf(': ');
      return i > 0 ? { channel: w.detail.slice(0, i), why: w.detail.slice(i + 2) } : { channel: '', why: w.detail };
    });
}

/**
 * Why "Set up and apply" cannot run from Review: the dry run is still reading (or waiting for
 * another read), a channel's game data could not be read, or another tool's file is not
 * acknowledged. `plan` null = not answered yet.
 */
export function reviewBlock(d: Draft, install: InstallSummary | null, plan: SetupPlan | null): string | null {
  if (!install) return 'Choose an install first.';
  if (!plan) return 'Wait until the review has read the game data.';
  const bad = unreadChannels(plan);
  if (bad.length) return `Could not read the game data of ${bad.map((b) => b.channel || 'a channel').join(' and ')}. Press Try again.`;
  return ackBlock(d, foreignPicked(d, install, plan));
}

export function request(d: Draft, install: InstallSummary): SetupRequest {
  return {
    install: install.id,
    channels: install.channels.map((c) => ({
      channel: c.channel,
      consent: !!d.channels[c.channel]?.consent,
      switch_language: d.channels[c.channel]?.switch_language === true,
    })),
    preset: d.preset,
    fix_known_bugs: d.fix_known_bugs,
    component_tag_placement: d.component_tag_placement,
  };
}

/** The Enhancements step's tag placement choice, with a sample name for each; the first is
 *  the wizard's default. */
export const TAG_PLACEMENTS: { id: TagPlacement; title: string; example: string }[] = [
  { id: 'suffix', title: 'After the name', example: 'Bracer [M-S2-C]' },
  { id: 'prefix', title: 'Before the name', example: '[M-S2-C] Bracer' },
];

/** Review text for the tag placement. */
export function placementSummary(p: TagPlacement): string {
  const t = TAG_PLACEMENTS.find((x) => x.id === p) ?? TAG_PLACEMENTS[0]!;
  return `${t.title} (${t.example})`;
}

/** Ticked channels that are already set up: setup keeps their saved settings (profile.toml),
 *  so the Enhancements step's choices (preset, text fixes, tag placement) apply only to the
 *  others. */
export function keptChannels(d: Draft, install: InstallSummary | null): string[] {
  return (install?.channels ?? []).filter((c) => c.set_up && d.channels[c.channel]?.consent).map((c) => c.channel);
}

/** The note for {@link keptChannels}; null when every ticked channel is new. */
export function keptNote(kept: string[]): string | null {
  if (!kept.length) return null;
  const names = kept.join(' and ');
  return `${names} ${kept.length === 1 ? 'is' : 'are'} already set up and ${kept.length === 1 ? 'keeps its' : 'keep their'} current settings; these choices apply to newly set-up channels only.`;
}

/**
 * The basic app settings the Preferences step asks (all existing Settings fields, saved with
 * save_settings on Apply). Network switches default off (docs/privacy.md), except patch
 * repositories, which is on as in Settings (spec patch-repos).
 */
export interface Prefs {
  /** settings.network.check_updates. Asked in every build: the Microsoft Store build asks the Store (through Windows), never GitHub. */
  check_updates: boolean;
  theme: Theme;
  reduce_effects: boolean;
  /** settings.network.starorg: offer the starorg.tools sign-in. */
  starorg: boolean;
  /** settings.patch_repos.download: text fixes from patch repositories. On by default. */
  patch_repos: boolean;
}

/** Defaults when no saved Settings could be read: as Rust's (theme.ts `defaultAppearance`). */
export function defaultPrefs(linux: boolean): Prefs {
  return { check_updates: false, theme: 'dark', reduce_effects: linux, starorg: false, patch_repos: true };
}

/** The current values, so running setup again shows (and keeps) what is saved. */
export function prefsFrom(s: Settings): Prefs {
  return { check_updates: s.network.check_updates, theme: s.appearance.theme, reduce_effects: s.appearance.reduce_effects, starorg: s.network.starorg, patch_repos: s.patch_repos?.download ?? true };
}

/** Settings with the step's choices; everything else as saved. The Store build has the same update
 *  switch (it asks the Microsoft Store instead of GitHub). */
export function withPrefs(s: Settings, p: Prefs): Settings {
  return {
    ...s,
    appearance: { ...s.appearance, theme: p.theme, reduce_effects: p.reduce_effects },
    network: { ...s.network, check_updates: p.check_updates, starorg: p.starorg },
    // A draft saved by an older version has no patch_repos: keep the default (on).
    patch_repos: { ...s.patch_repos, download: p.patch_repos ?? true },
  };
}

const THEME_NAME: Record<Theme, string> = { system: 'Same as the system', dark: 'Dark', light: 'Light' };

/** Review rows for the Preferences step. */
export function prefsSummary(p: Prefs, store: boolean): { label: string; value: string }[] {
  const rows: { label: string; value: string }[] = [];
  const on = store ? 'Check automatically (asks the Microsoft Store through Windows, at most once a day)' : 'Check automatically (api.github.com, at most once a day)';
  rows.push({ label: 'Updates', value: p.check_updates ? on : 'Do not check (no request)' });
  rows.push({ label: 'Appearance', value: `${THEME_NAME[p.theme]}${p.reduce_effects ? ', reduced effects' : ''}` });
  rows.push({ label: 'StarOrg Tools', value: p.starorg ? 'Sign-in offered (nothing sent until you sign in)' : 'Off' });
  rows.push({ label: 'Patch repositories', value: (p.patch_repos ?? true) ? 'Download text fixes (github.com; the request names only the repository)' : 'Off (no request)' });
  return rows;
}
