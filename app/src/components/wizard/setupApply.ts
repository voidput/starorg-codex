/**
 * Carries out what Review listed (`changes`, features.ts), all but the game text, which the wizard
 * runs last with its own progress. Each change goes through the store or command that its own page
 * uses. Never throws: a change that cannot be made is a line that says why, and the rest goes on.
 * Safe to run again: what was made is no longer a change.
 */
import { api, toContractError } from '@/lib/contract/client';
import { pluginsApi } from '@/lib/contract/plugins';
import { BUILTIN_OVERLAYS } from '@/lib/designer/builtins/overlays';
import { copyName } from '@/lib/designer/editor';
import { putOverlayDesign } from '@/lib/designer/layouts';
import { MAX_OVERLAYS, freeOverlaySlot, type OverlaySlot } from '@/lib/designer/overlayDesigns';
import { writeScreen } from '@/lib/designer/screenChoice';
import { designer } from '@/lib/designer/store.svelte';
import { LIVE_WIN } from '@/lib/liveRoom';
import { autoOpenSetting } from '@/lib/stores/displayAutoOpen.svelte';
import { displays } from '@/lib/stores/displays.svelte';
import { gameOverlay } from '@/lib/stores/gameOverlay.svelte';
import { plugins } from '@/lib/stores/plugins.svelte';
import { telemetry } from '@/lib/stores/telemetry.svelte';
import type { Draft } from './draft.svelte';
import { LAN, OVERLAY, TELEMETRY } from './extras';
import { applyExtras } from './extrasApply';
import { COPY, changes, cockpitChoice, newSetSaved, overlayChoice, screensChoice, startupChoice, teleMode, teleTarget, type Change } from './features';
import { monitorOf, type SetupState } from './setupState.svelte';

/** Where a line's button goes. */
export type Place = 'live' | 'telemetry-settings' | 'displays' | 'game-overlay' | 'share-overlay' | 'share-lan' | 'window' | `plugin:${string}`;
export interface ResultLine {
  id: string;
  name: string;
  /** `kept`: nothing was changed, and the text says why. */
  state: 'done' | 'kept' | 'failed';
  text: string;
  /** What the player does next. */
  next?: string;
  go?: { label: string; place: Place };
}

const RESTART = 'If the game is running, restart it: it reads USER.cfg at start.';
const NOT_KEPT = 'This window cannot store settings.';
class Refused extends Error {}
const refuse = (why: string): never => {
  throw new Refused(why);
};
const why = (e: unknown): string => (e instanceof Refused ? e.message : toContractError(e).message);

const FIX: Partial<Record<string, { label: string; place: Place }>> = {
  telemetry: { label: 'Live telemetry settings', place: 'telemetry-settings' },
  cockpit: { label: 'Open Live telemetry', place: 'live' },
  screens: { label: 'Display settings', place: 'displays' },
  auto: { label: 'Display settings', place: 'displays' },
  gameOverlay: { label: 'Open Game overlay', place: 'game-overlay' },
  streamOverlay: { label: 'Add it to OBS', place: 'share-overlay' },
  phone: { label: 'Pair your phone or tablet', place: 'share-lan' },
  window: { label: 'Window settings', place: 'window' },
  autostart: { label: 'Window settings', place: 'window' },
};
const fix = (id: string) => (id.startsWith('more:') ? { label: 'Open settings', place: `plugin:${id.slice(5)}` as Place } : FIX[id]);

type Partial1 = Pick<ResultLine, 'state' | 'text'> & Partial<ResultLine>;
const done = (text: string, more: Partial<ResultLine> = {}): Partial1 => ({ state: 'done', text, ...more });

async function doTelemetry(d: Draft, s: SetupState, on: boolean): Promise<Partial1> {
  const now = telemetry.status ?? (await telemetry.load(true)) ?? refuse('Could not read the live telemetry state.');
  if (!on) {
    await telemetry.configure({ target: null, settings: { ...now.settings, enabled: false }, replace_other: false });
    return done('Off.');
  }
  const t = teleTarget(d, s.facts) ?? refuse('None of your channels has game version 5.0 or newer.');
  if (plugins.rows.find((p) => p.id === TELEMETRY)?.enabled === false) {
    const r = await pluginsApi.setEnabled(TELEMETRY, true);
    plugins.take(r.list);
    if (r.outcome === 'refused') refuse(r.message ?? 'The plugin refused the change.');
  }
  const r = await telemetry.configure({ target: { install: t.install, channel: t.channel }, settings: { ...now.settings, enabled: true, triggers: teleMode(d, s.facts) === 'actions' }, replace_other: false });
  const lines = [r.telemetry_line, r.triggers_line].filter((l) => !!l);
  if (lines.some((l) => l.outcome === 'needs-decision')) {
    return { state: 'kept', text: `${t.channel}'s USER.cfg has another value for this line, so the line was not changed.`, next: 'You decide in the Live telemetry settings.', go: FIX.telemetry };
  }
  const notes = Array.isArray(r.warnings) && r.warnings.length ? ` ${r.warnings.join(' ')}` : '';
  return done(`On for ${t.channel}.${notes}`, lines.some((l) => l.outcome === 'written') ? { next: RESTART } : {});
}

async function doOverlay(d: Draft, s: SetupState, on: boolean): Promise<Partial1> {
  if (!on) {
    if (!(await gameOverlay.set({ enabled: false }))) refuse(gameOverlay.error ?? 'The overlay could not be changed.');
    return done('Off. Your overlays stay.');
  }
  const c = overlayChoice(d, s.facts);
  let design = c.design ?? refuse('There is no overlay to show.');
  const monitor = monitorOf(c.monitor) ?? refuse('That screen is not known.');
  if (design.startsWith(COPY)) {
    const from = BUILTIN_OVERLAYS.find((b) => COPY + b.design.id === design)?.design ?? refuse('That ready-made overlay is gone.');
    let slot: OverlaySlot | null = null;
    await designer.change((l) => {
      slot = freeOverlaySlot(l.overlayDesigns ?? {}, designer.data.unread.overlayDesigns);
      if (!slot) throw new Refused(`You have ${MAX_OVERLAYS} overlays: delete one to add another.`);
      const names = designer.overlays.map((x) => x.name);
      return putOverlayDesign(l, slot, { ...structuredClone(from), name: names.includes(from.name) ? copyName(from.name, names) : from.name });
    });
    design = slot ?? refuse('The overlay was not added.');
    // Again: this copy, not one more.
    d.gameOverlay.design = design;
  }
  if (!(await gameOverlay.set({ design, ...monitor, enabled: true }))) refuse(gameOverlay.error ?? 'The overlay could not be changed.');
  return done(`On, on ${s.screenWords(c.monitor)} (experimental).`, { next: 'It comes and goes with the game by itself. Its page says when this desktop cannot show it.', go: FIX.gameOverlay });
}

async function switchRow(s: SetupState, id: string, on: boolean): Promise<Partial1> {
  const f = (await applyExtras(s.rows, { [id]: on })).find((x) => x.id === id);
  if (f?.failed) refuse(f.text);
  // Left off on purpose (the assistant server asks its question first).
  if (on && s.rows.find((r) => r.id === id)?.on === false) return { state: 'kept', text: 'Still off.', next: f?.text };
  return done(on ? 'On.' : 'Off.', f ? { next: f.text } : {});
}

async function one(c: Change, d: Draft, s: SetupState, prefs: () => Promise<string | null>, before: ReturnType<typeof startupChoice>, set: ReturnType<typeof screensChoice>, cockpit: string): Promise<Partial1> {
  const on = c.on !== false;
  if (c.id.startsWith('more:')) return { go: on ? fix(c.id) : undefined, ...(await switchRow(s, c.id.slice(5), on)) };
  switch (c.id) {
    case 'prefs': {
      const bad = await prefs();
      if (bad) refuse(bad);
      return done('Saved.');
    }
    case 'telemetry':
      return doTelemetry(d, s, on);
    case 'streamOverlay':
      return { go: on ? FIX.streamOverlay : undefined, ...(await switchRow(s, OVERLAY, on)) };
    case 'phone':
      return { go: on ? FIX.phone : undefined, ...(await switchRow(s, LAN, on)) };
    case 'cockpit': {
      writeScreen(LIVE_WIN, cockpit, displays.nameOf(cockpit));
      s.readCockpit();
      if (s.mainCockpit !== cockpit) refuse(NOT_KEPT);
      return done(`${displays.nameOf(cockpit) ?? 'The chosen cockpit'} shows on the Live telemetry page.`, { go: FIX.cockpit });
    }
    case 'screens': {
      const next = set.next ?? refuse('No screen was ticked.');
      if (!displays.saveSet({ ...next, name: next.name.trim() })) refuse('The display set was not saved.');
      // Again: this set, not one more.
      newSetSaved(d, next.id);
      return done(`${next.name.trim()} is saved.`, { go: FIX.screens });
    }
    case 'auto': {
      if (!on) {
        if (!autoOpenSetting.set('open', false)) refuse(NOT_KEPT);
        return done('Displays no longer open with the game.');
      }
      const id = d.screens.target;
      if (before.what === 'new' && !displays.sets.some((x) => x.id === id)) refuse('The display set was not saved, so there is nothing to open.');
      const what = before.what === 'new' ? (`set:${id}` as const) : before.what;
      const ok = [autoOpenSetting.setWhat(what), autoOpenSetting.setTrigger(before.trigger), autoOpenSetting.set('close', before.close), autoOpenSetting.set('open', true)].every(Boolean);
      if (!ok) refuse(NOT_KEPT);
      d.startup.what = what;
      return done('Your displays open with the game.', { go: FIX.auto });
    }
    case 'gameOverlay':
      return doOverlay(d, s, on);
    case 'window': {
      const w = s.window ?? refuse('Could not read the window settings.');
      s.window = await api.setWindowSettings({ close_to_tray: w.close_to_tray, minimize_to_tray: w.minimize_to_tray, start_minimized: before.minimized, start_to_taskbar: before.minimized && w.tray_available ? before.where === 'taskbar' : w.start_to_taskbar });
      return done(before.minimized ? `The app starts minimized to the ${before.where}.` : 'The app starts with its window shown.');
    }
    case 'autostart': {
      s.autostart = await api.setAutostart(on);
      if (on && s.autostart.state !== 'on') return { state: 'kept', text: "It is switched off in your system's startup settings.", next: 'Turn it on there.' };
      return done(on ? 'The app starts when the PC starts.' : 'The app no longer starts with the PC.');
    }
    default:
      return done('');
  }
}

/** `onsay`: each line as it is known. `prefs` saves the Preferences step; its answer is why it could not. */
export async function applyChanges(d: Draft, s: SetupState, prefs: () => Promise<string | null>, onsay: (l: ResultLine) => void): Promise<ResultLine[]> {
  // What was chosen, before the first change makes some of it "there now".
  const list = changes(d, s.facts).filter((c) => c.id !== 'strings');
  const before = startupChoice(d, s.facts);
  const set = screensChoice(d, s.facts);
  const cockpit = cockpitChoice(d, s.facts);
  const out: ResultLine[] = [];
  for (const c of list) {
    let l: ResultLine;
    try {
      l = { id: c.id, name: c.name, ...(await one(c, d, s, prefs, before, set, cockpit)) };
    } catch (e) {
      l = { id: c.id, name: c.name, state: 'failed', text: why(e), go: fix(c.id) };
    }
    out.push(l);
    onsay(l);
  }
  return out;
}
