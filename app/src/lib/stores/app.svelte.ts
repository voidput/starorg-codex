/**
 * App state over the contract: overview, the current install and channel, settings, the running
 * job. Components read `app.*` and call the actions; nothing else talks to the transport.
 *
 * Writing actions (apply, remove, undo, restore) go through `write()`: M1 reports guards and
 * refusals as a returned report (`skipped`, `needs-decision`, ...), so each result is turned
 * into words by `describeOutcome` instead of being toasted as success.
 */
import { api, ContractError, toContractError } from '@/lib/contract/client';
import { foreignOf, type ForeignChannel } from '@/lib/foreign';
import type * as T from '@/lib/contract/types';
import { applyAppearance } from '@/lib/theme';
import { normalizeUiScale, uiScaleLabel, type UiScale } from '@/lib/uiscale';
import { toast } from './toast.svelte';
import { findNav, isScreen, type ScreenId } from '@/lib/nav';
import { describeOutcome, type Action, type Outcome } from '@/lib/outcome';
import { blockedReason, warningText } from '@/lib/messages';
import { hiddenOlder, visibleChannels, type HiddenChannel } from '@/lib/channelvis';

function initialScreen(): ScreenId {
  try {
    const s = new URLSearchParams(window.location.search).get('screen');
    return isScreen(s) ? s : 'home';
  } catch {
    return 'home';
  }
}

/** Unsaved edits a screen holds (Enhancements). Navigation and Apply ask before dropping them. */
export interface Draft {
  label: string;
  save: () => Promise<boolean>;
  discard: () => void;
}

/** A pending step that waits on the unsaved-changes dialog. */
export interface Pending {
  kind: 'leave' | 'apply';
  /** What happens next, in words ("open Strings", "switch to HOTFIX"). */
  what: string;
  proceed: () => void;
}

const ACTION_NAME: Record<Action, string> = { apply: 'Apply', remove: 'Remove', undo: 'Undo', restore: 'Restore' };

class AppState {
  overview = $state<T.Overview | null>(null);
  settings = $state<T.Settings | null>(null);
  loading = $state(true);
  error = $state<ContractError | null>(null);
  installId = $state<string | null>(null);
  channelName = $state<string | null>(null);
  job = $state<T.JobProgress | null>(null);
  busy = $state(false);
  /** The wizard is open (first run, or re-run from Settings). */
  wizard = $state(false);
  /** Current screen; `?screen=` deep-links it (headless renders). */
  screen = $state<ScreenId>(initialScreen());
  /** Bumped on every navigation so the frame moves focus to <main>. */
  navSeq = $state(0);
  /** Refresh counter: screens reload their data when this or the channel changes. */
  rev = $state(0);
  /** Unsaved edits of the open screen, registered by that screen. */
  draft = $state.raw<Draft | null>(null);
  /** A search the Strings screen takes on its next open (a loc key from the Dev screens). */
  stringsSearch = $state<string | null>(null);
  /** A Settings section (card id, e.g. 'network') the Settings screen scrolls to on its next open. */
  settingsSection = $state<string | null>(null);
  /** An Enhancements tab (e.g. 'blueprints') the Enhancements screen opens on its next open. */
  enhancementsTab = $state<string | null>(null);
  pending = $state.raw<Pending | null>(null);
  /** The last Interface size change, for the shell's polite live region. */
  scaleNote = $state('');

  install = $derived(this.overview?.installs.find((i) => i.id === this.installId) ?? this.overview?.installs[0] ?? null);
  /** Every channel of the install, older ones included (setup, diagnostics). */
  allChannels = $derived(this.install?.channels ?? []);
  /** Settings > Game > "Show older channels" (off until settings are read). */
  showOlderChannels = $derived(!!this.settings?.show_older_channels);
  /**
   * The channels the app shows: the switcher, Home's other channels, the channel pickers. A
   * non-LIVE channel older than LIVE is left out unless "Show older channels" is on (display
   * only: nothing is deleted, launch hooks and auto re-apply still see it).
   */
  channels = $derived(visibleChannels(this.allChannels, this.showOlderChannels));
  /** Channels left out because they are older than LIVE, with both versions (Settings' note);
   * empty while "Show older channels" is on. Words: `hiddenReason` in lib/channelvis.ts. */
  hiddenChannels = $derived<HiddenChannel[]>(this.showOlderChannels ? [] : hiddenOlder(this.allChannels));
  /** A hidden current channel falls back to LIVE (then the first shown one). */
  channel = $derived(this.channels.find((c) => c.channel === this.channelName) ?? this.channels.find((c) => c.channel.trim().toUpperCase() === 'LIVE') ?? this.channels[0] ?? null);
  target = $derived<T.ChannelRef | null>(this.install && this.channel ? { install: this.install.id, channel: this.channel.channel } : null);
  /** Stable key of the target, for effects that must not re-run on every refresh. */
  targetKey = $derived(this.install && this.channel ? `${this.install.id}/${this.channel.channel}` : '');
  /** Why writing to the game is blocked now (shown next to the status pill; disables writes). */
  blocked = $derived(blockedReason(this.channel, this.busy));

  private unlisten: (() => void) | null = null;

  async init(): Promise<void> {
    this.unlisten ??= await api.onJob((p) => {
      this.job = p.phase === 'running' ? p : null;
    });
    await Promise.all([this.refresh(), this.loadSettings()]);
    if (this.overview?.first_run) this.wizard = true;
  }

  async refresh(): Promise<void> {
    this.loading = true;
    try {
      const o = await api.overview();
      this.overview = o;
      this.error = null;
      this.rev++;
      const inst = o.installs.find((i) => i.id === (this.installId ?? o.active_install)) ?? o.installs.find((i) => i.saved) ?? o.installs[0];
      this.installId = inst?.id ?? null;
      if (!this.channelName || !inst?.channels.some((c) => c.channel === this.channelName)) {
        this.channelName = o.default_channel ?? inst?.channels.find((c) => c.set_up)?.channel ?? inst?.channels[0]?.channel ?? null;
      }
      this.settleChannel();
    } catch (e) {
      this.error = toContractError(e);
    } finally {
      this.loading = false;
    }
  }

  /**
   * Read the overview again without a spinner, and take it only when something changed (the
   * game closed, the launcher patched the game, a new channel appeared). Screens reload only
   * then. Skipped while a job or another refresh runs.
   */
  async refreshQuiet(): Promise<void> {
    if (this.loading || this.busy || this.job || !this.overview) return;
    try {
      const o = await api.overview();
      if (this.loading || this.busy || this.job) return;
      if (JSON.stringify(o) === JSON.stringify(this.overview)) return;
      this.overview = o;
      this.error = null;
      this.rev++;
      this.settleChannel();
    } catch {
      // The next full refresh reports it.
    }
  }

  /**
   * Keep the game status current: check when the window gets focus or becomes visible, every
   * 10 s while a channel shows the game running (so Apply unlocks soon after it closes), and
   * every 60 s otherwise (so a patch from the launcher shows as "Game updated"). Returns the stop.
   */
  watchStatus(): () => void {
    let last = Date.now();
    const check = () => {
      last = Date.now();
      void this.refreshQuiet();
    };
    const onShow = () => {
      if (document.visibilityState === 'visible') check();
    };
    const timer = setInterval(() => {
      if (document.visibilityState !== 'visible') return;
      const running = this.overview?.installs.some((i) => i.channels.some((c) => c.game_running)) ?? false;
      if (Date.now() - last >= (running ? 10_000 : 60_000)) check();
    }, 5_000);
    window.addEventListener('focus', onShow);
    document.addEventListener('visibilitychange', onShow);
    return () => {
      clearInterval(timer);
      window.removeEventListener('focus', onShow);
      document.removeEventListener('visibilitychange', onShow);
    };
  }

  async loadSettings(): Promise<void> {
    try {
      const s = await api.getSettings();
      // Settings from before Interface size have no value: 100%.
      s.appearance.ui_scale = normalizeUiScale(s.appearance.ui_scale);
      this.settings = s;
      applyAppearance(this.settings.appearance);
      this.settleChannel();
    } catch (e) {
      toast('error', 'Could not read settings', toContractError(e).message);
    }
  }

  /**
   * The current channel is hidden (older than LIVE, "Show older channels" off): switch to the
   * one shown in its place (LIVE), so turning the switch on again does not jump back. Waits for
   * the settings, so a saved "on" is not undone by the first overview.
   */
  private settleChannel(): void {
    if (!this.settings || !this.channelName) return;
    const shown = this.channel?.channel;
    if (shown && shown !== this.channelName && !this.channels.some((c) => c.channel === this.channelName)) this.channelName = shown;
  }

  /** Saves and resolves once Rust has written app.json; false when the save failed. */
  async saveSettings(s: T.Settings): Promise<boolean> {
    const before = this.settings;
    this.settings = s;
    applyAppearance(s.appearance);
    try {
      this.settings = await api.saveSettings(s);
      this.settleChannel();
      return true;
    } catch (e) {
      this.settings = before;
      if (before) applyAppearance(before.appearance);
      toast('error', 'Settings not saved', toContractError(e).message);
      return false;
    }
  }

  /**
   * Interface size (Settings → Appearance, Ctrl+= / Ctrl+- / Ctrl+0, the palette): saved at
   * once; Rust zooms the window when the save lands. Says the new size for screen readers.
   */
  setUiScale(p: UiScale | ((current: number) => UiScale)): Promise<void> {
    // One save at a time, each from the last saved size: quick key repeats step in order.
    this.scaleQueue = this.scaleQueue.then(async () => {
      const s = this.settings;
      if (!s) return;
      const next = typeof p === 'function' ? p(s.appearance.ui_scale) : p;
      if (s.appearance.ui_scale === next) return;
      if (await this.saveSettings({ ...s, appearance: { ...s.appearance, ui_scale: next } })) this.scaleNote = `Interface size ${uiScaleLabel(next)}`;
    });
    return this.scaleQueue;
  }
  private scaleQueue: Promise<void> = Promise.resolve();

  /** Run `proceed` now, or after the unsaved-changes dialog when a screen holds a draft. */
  private guarded(kind: Pending['kind'], what: string, proceed: () => void): void {
    if (this.draft) this.pending = { kind, what, proceed };
    else proceed();
  }

  go(s: ScreenId): void {
    if (s === this.screen) {
      this.navSeq++;
      return;
    }
    this.guarded('leave', `open ${findNav(s).label}`, () => {
      this.screen = s;
      this.navSeq++;
    });
  }

  /** A tab of the open screen that has its own sidebar entry (Commodities | Mining): the
   * sidebar follows, focus stays on the tab control. */
  retab(s: ScreenId): void {
    this.screen = s;
  }

  selectChannel(name: string): void {
    if (name === this.channelName || name === this.channel?.channel) {
      this.channelName = name;
      return;
    }
    this.guarded('leave', `switch to ${name}`, () => {
      this.channelName = name;
    });
  }

  /** Header / palette Apply: asks first when the open screen has unsaved edits. */
  requestApply(): void {
    if (this.blocked || !this.channel?.set_up) return;
    this.guarded('apply', `apply to ${this.channel.channel}`, () => void this.applyOrAsk());
  }

  /**
   * Every user-started apply goes through here (header, Home, palette, "Save & apply"): when
   * another tool's file is in place it asks first (ReplaceDialog), otherwise it applies.
   */
  async applyOrAsk(): Promise<void> {
    const f = this.channel ? foreignOf(this.channel) : null;
    if (f) this.replaceAsk = f;
    else await this.apply();
  }

  /** Set by setup's "Restore the original": Backups opens that channel's restore confirm. */
  restoreForeignFor = $state<string | null>(null);

  /** The channel whose other-tool file an apply would replace, while the confirm is open. */
  replaceAsk = $state.raw<ForeignChannel | null>(null);

  /** Stop the running job, when it can be stopped. */
  async cancel(): Promise<void> {
    const j = this.job;
    if (!j?.cancellable) return;
    try {
      await api.cancelJob(j.job);
    } catch (e) {
      toast('error', 'Could not stop the job', toContractError(e).message);
    }
  }

  /** Show an outcome as a toast; warnings and errors keep a way to the log. */
  report(o: Outcome): void {
    const toActivity = { label: 'View in Activity', run: () => this.go('activity') };
    toast(o.tone, o.title, o.detail, o.tone === 'warning' || o.tone === 'error' ? toActivity : undefined);
  }

  /**
   * Run one writing action and report what it did. With `inline`, a not-done outcome is thrown
   * (as a ContractError) so the dialog that started it stays open and shows the reason.
   */
  async write(action: Action, run: () => Promise<T.ApplyReport>, opts: { inline?: boolean } = {}): Promise<Outcome | null> {
    if (this.busy) return null;
    this.busy = true;
    try {
      // Warnings in plain words (with the key or patch they are about) in the toast; the report
      // keeps its raw detail.
      const r = await run();
      const o = describeOutcome(r, action, warningText);
      if (!o.done && opts.inline) throw new ContractError({ code: 'needs-decision', message: o.title, detail: o.detail });
      this.report(o);
      return o;
    } catch (e) {
      const err = toContractError(e);
      if (opts.inline) throw err;
      if (err.code === 'cancelled') toast('info', err.message);
      else toast('error', `${ACTION_NAME[action]} on ${this.target?.channel ?? 'the channel'} failed`, err.detail ?? err.message, { label: 'View in Activity', run: () => this.go('activity') });
      return null;
    } finally {
      this.busy = false;
      this.job = null;
      await this.refresh();
    }
  }

  /** Apply to the current channel; reports through toasts. */
  async apply(dryRun = false): Promise<Outcome | null> {
    const target = this.target;
    if (!target || this.blocked) return null;
    return this.write('apply', () => api.apply({ target, dry_run: dryRun }));
  }
}

export const app = new AppState();
