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
import type { OnlyId } from '@/components/wizard/features';
import { setupDone, setupOpensItself } from '@/lib/setupDone';
import { screenOf } from '@/lib/palette';
import { applyAppearance } from '@/lib/theme';
import { normalizeUiScale, uiScaleLabel, type UiScale } from '@/lib/uiscale';
import { toast } from './toast.svelte';
import { findNav, landingOf, titleOf, type OldScreenId, type ScreenId } from '@/lib/nav';
import { LINK_TTL_MS, fleetLinkOf, listExpired, type WaitingList } from '@/lib/fleetlink';
import { openRequestOf, searchFor, type OpenRequest } from '@/lib/openlink';
import { describeOutcome, type Action, type Outcome } from '@/lib/outcome';
import { blockedReason, warningText } from '@/lib/messages';
import { hiddenOlder, visibleChannels, type HiddenChannel } from '@/lib/channelvis';
import { ApplyQueue, autoTitle, feedQueue, notDoneTail, queuedToast, queueRefusal, TRIGGER_WORDS, type Decision } from '@/lib/applyQueue';

function initialPlace(): { screen: ScreenId; settings: boolean } {
  try {
    return landingOf(new URLSearchParams(window.location.search).get('screen')) ?? { screen: 'home', settings: false };
  } catch {
    return { screen: 'home', settings: false };
  }
}
const FIRST = initialPlace();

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
  /** Settings > Look > "Show internal names": ids, class names, paths and raw codes. */
  readonly internalNames = $derived(!!this.settings?.appearance.show_internal_names);
  loading = $state(true);
  error = $state<ContractError | null>(null);
  installId = $state<string | null>(null);
  channelName = $state<string | null>(null);
  job = $state<T.JobProgress | null>(null);
  busy = $state(false);
  /** The wizard is open (first run, or opened again at any time). */
  wizard = $state(false);
  /** The one thing setup is open for ("Change" beside a feature); null: all of it. */
  wizardOnly = $state<OnlyId | null>(null);
  /** What had the keyboard when setup opened: it gets it back (App.svelte), unless setup closes to go somewhere else. */
  wizardFrom: HTMLElement | null = null;
  /** Open setup: all of it, or straight at one thing. */
  openWizard(only: OnlyId | null = null): void {
    this.wizardFrom = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    this.wizardOnly = only;
    this.wizard = true;
  }
  /** "Set up LIVE": the game text only. Someone who never finished the first setup goes on with that one, where it was left. */
  setUpText(): void {
    this.openWizard(this.overview?.first_run && !setupDone() ? null : 'strings');
  }
  /** Current screen; `?screen=` deep-links it (headless renders). */
  screen = $state<ScreenId>(FIRST.screen);
  /** Cockpits opens its "Display settings" part on its next open (a link to the older Display window page). */
  displaySettings = $state(FIRST.settings);
  /** What Cockpit view shows on its next open, taken once by it (`viewHere`, lib/designer/show.ts): kept here too, so it needs no storage. */
  viewNext: { id: string; full: boolean; theme: string | null } | null = null;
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
  /** A search from a `starorg-codex://open/...` link, for one screen to take once
   * (`takeOpenSearch`). Dropped when the user navigates to another screen first. */
  openRequest = $state.raw<OpenRequest | null>(null);
  /** Entries of a `starorg-codex://fleet/import` link, for the Ships screen's import box to take
   * once. In memory only. That screen may lack a set-up channel or game data first: they wait there
   * for `LINK_TTL_MS`, until a newer list replaces them, the user discards them or goes elsewhere. */
  fleetLink = $state.raw<WaitingList | null>(null);
  private fleetLinkTimer: ReturnType<typeof setTimeout> | undefined;
  /** What Ctrl+K picked, for its screen to select once (`takePick`); dropped like `openRequest`. */
  pick = $state.raw<T.HitTarget | null>(null);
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

  /**
   * "Apply when game closes" and "Always apply automatically when needed" (lib/applyQueue.ts):
   * fed every status read; what it returns runs through `write` like the button. The queue is
   * in memory only. `queueRev` makes the queued state reactive (the queue is a plain object).
   */
  private queue = new ApplyQueue();
  private queueRev = $state(0);
  /** An apply the app started by itself, while it runs (the header's line). */
  autoRun = $state.raw<{ channel: string; trigger: T.AutoApply; queued: boolean } | null>(null);
  /** Settings > Game > "Always apply automatically when needed". */
  autoApply = $derived(!!this.settings?.auto_apply);
  /** Apply on the current channel would queue now ("Apply when game closes"). */
  canQueue = $derived(!!this.channel?.set_up && !!this.channel.game_running && !this.busy);
  /** Channels with "Apply when game closes" queued, as `install/channel`. */
  queuedKeys = $derived.by(() => {
    void this.queueRev;
    return this.queue.queuedKeys();
  });
  /** The current channel's Apply is queued for when its game closes. */
  queued = $derived(!!this.install && !!this.channel && this.queuedKeys.includes(`${this.install.id}/${this.channel.channel}`));

  private unlisten: (() => void) | null = null;

  async init(): Promise<void> {
    this.unlisten ??= await api.onJob((p) => {
      this.job = p.phase === 'running' ? p : null;
    });
    await Promise.all([this.refresh(), this.loadSettings()]);
    // Someone who set up without the game text has no channel set up, and is done all the same;
    // "Set up later" is an answer too.
    if (setupOpensItself(!!this.overview?.first_run)) this.openWizard();
    else this.stepQueue();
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
    this.stepQueue();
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
      if (JSON.stringify(o) !== JSON.stringify(this.overview)) {
        this.overview = o;
        this.error = null;
        this.rev++;
        this.settleChannel();
      }
      // Every read counts for the queue: a game exit settles over two reads.
      this.stepQueue();
    } catch {
      // The next full refresh reports it.
    }
  }

  /** Feed the queue this status read and run what it says (one apply at a time). */
  private stepQueue(): void {
    const out = feedQueue(this.queue, {
      now: Date.now(),
      overview: this.overview,
      wizard: this.wizard,
      settingsRead: !!this.settings,
      auto: this.autoApply,
      busy: this.busy,
      job: !!this.job,
    });
    this.queueRev++;
    for (const d of out) void this.runDecision(d);
  }

  private async runDecision(d: Decision): Promise<void> {
    const target = { install: d.install, channel: d.channel };
    if (d.kind === 'note') {
      if (d.toast) toast(d.tone, d.title, `${d.detail} (${d.channel}: ${TRIGGER_WORDS[d.trigger]})`, { label: 'View in Activity', run: () => this.go('activity') });
      // Also in Activity: the toast is easy to miss with the app in the tray.
      await api.noteAutoApply({ target, trigger: d.trigger, kind: d.log }).catch(() => {});
      return;
    }
    const run = { channel: d.channel, trigger: d.trigger, queued: d.queued };
    this.autoRun = run;
    // Unsaved edits on the open screen are not part of it: say so in the result.
    const draft = this.draft?.label ?? null;
    let result: T.ApplyResult | 'error' | null = null;
    try {
      await this.write(
        'apply',
        async () => {
          result = 'error';
          const r = await api.apply({ target, dry_run: false, auto: d.trigger });
          result = r.result;
          return r;
        },
        { channel: d.channel, auto: d.trigger, unsaved: draft },
      );
    } finally {
      // A skip, or `write` returning before it ran (another write started first), is not an
      // attempt: the next trigger tries again.
      this.queue.settled(d.key, result);
      if (this.autoRun === run) this.autoRun = null;
    }
  }

  /**
   * Header Apply while the game of the channel runs: queue it for when the game closes, or
   * cancel the queue (aria-pressed). Not while the channel is not set up, nor over another
   * tool's file (only Apply by hand, with its confirm, replaces that). With unsaved edits on
   * the open screen it asks first (Save & apply / Apply saved settings / Cancel), like Apply.
   */
  toggleQueue(): void {
    const ch = this.channel;
    const inst = this.install;
    if (!ch || !inst || !ch.set_up) return;
    if (this.queue.isQueued(inst.id, ch.channel)) {
      this.queue.toggle(inst.id, ch.channel);
      this.queueRev++;
      toast('info', `Apply when ${ch.channel} closes: cancelled`);
      return;
    }
    if (!ch.game_running) return;
    const no = queueRefusal(ch);
    if (no) {
      toast('warning', no.title, no.detail);
      return;
    }
    this.guarded('apply', `apply to ${ch.channel} when the game closes`, () => this.queueOn(inst.id, ch.channel));
  }

  /** Queue the channel (no toggle): "Save & apply" while the game runs, and the unsaved dialog. */
  private queueOn(install: string, channel: string): void {
    if (!this.queue.isQueued(install, channel)) this.queue.toggle(install, channel);
    this.queueRev++;
    const w = queuedToast(channel, this.draft?.label ?? null);
    toast('info', w.title, w.detail);
  }

  /** "Apply when game closes" is queued for this channel. */
  isQueued(channel: string): boolean {
    return !!this.install && this.queuedKeys.includes(`${this.install.id}/${channel}`);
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
      // Hidden (minimised, in the tray): only while an apply may be waiting on the game.
      const armed = this.queue.armed(this.autoApply);
      const waiting = this.queue.waiting();
      if (document.visibilityState !== 'visible' && !armed && !waiting && !this.autoApply) return;
      const running = this.overview?.installs.some((i) => i.channels.some((c) => c.game_running)) ?? false;
      const every = waiting ? 0 : armed ? 5_000 : running ? 10_000 : 60_000;
      if (Date.now() - last >= every) check();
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

  /** The unsaved-changes dialog closed without going on. A ship list that asked for the Ships
   * screen does not open there later by itself. */
  cancelPending(): void {
    this.pending = null;
    if (this.screen !== 'ships') this.loseFleetLink('you stayed on this page');
  }

  go(to: ScreenId | OldScreenId): void {
    const { screen: s, settings } = landingOf(to)!;
    if (settings) this.displaySettings = true;
    if (this.openRequest && this.openRequest.screen !== s) this.openRequest = null;
    if (this.pick && screenOf(this.pick) !== s) this.pick = null;
    if (s === this.screen) {
      this.navSeq++;
      return;
    }
    this.guarded('leave', `open ${titleOf(findNav(s))}`, () => {
      this.screen = s;
      this.navSeq++;
      if (s !== 'ships') this.loseFleetLink('you left the Ships page');
    });
  }

  /**
   * An open link (lib/openlink.ts): the screen, and its search for that screen to take. Only
   * navigates (with the unsaved-changes guard, as the sidebar): nothing is applied or saved.
   * A screen that needs setup, or a page of the live data while Live telemetry is off, shows what the
   * shell shows for it then (App.svelte).
   */
  openLink(l: unknown): void {
    const req = openRequestOf(l);
    if (!req) return;
    this.openRequest = req;
    this.go(req.screen);
  }

  /** The search an open link left for `screen` (empty: the link had none), cleared; null when
   * no link is waiting for it. Screens call it in an effect, so a link for the screen already
   * open arrives too; an empty search leaves the screen's own search as it is. */
  takeOpenSearch(screen: ScreenId): string | null {
    const q = searchFor(this.openRequest, screen);
    if (q !== null) this.openRequest = null;
    return q;
  }

  /**
   * A ship list from a link (lib/fleetlink.ts): the Ships screen, whose import dialog takes the
   * list. Navigates as an open link does; on the Ships screen already, nothing moves the focus
   * out of an open dialog. Checks, imports and saves nothing.
   */
  openFleetLink(l: unknown): void {
    const ships = fleetLinkOf(l);
    if (!ships) return;
    this.dropFleetLink();
    this.fleetLink = { ships, at: Date.now() };
    this.fleetLinkTimer = setTimeout(() => this.loseFleetLink('it waited for 10 minutes'), LINK_TTL_MS);
    if (this.screen !== 'ships') this.go('ships');
  }

  /** The waiting ship list, cleared; null when there is none or it waited too long (the timer
   * stands still while the computer sleeps). */
  takeFleetLink(): string[] | null {
    const l = this.fleetLink;
    if (l && listExpired(l, Date.now())) {
      this.loseFleetLink('it waited for 10 minutes');
      return null;
    }
    this.dropFleetLink();
    return l?.ships ?? null;
  }

  dropFleetLink(): void {
    clearTimeout(this.fleetLinkTimer);
    this.fleetLink = null;
  }

  /** Drop a waiting ship list and say so: it never goes unseen. */
  private loseFleetLink(why: string): void {
    if (!this.fleetLink) return;
    this.dropFleetLink();
    toast('info', 'The ship list from a link was dropped', `Not imported: ${why}. Open the link again to use it.`, undefined, null);
  }

  /** Ctrl+K: the hit's screen, with the hit selected there. */
  openPick(t: T.HitTarget): void {
    this.pick = t;
    this.go(screenOf(t));
  }

  /** The pick waiting for `screen`, cleared; null when there is none. Called in an effect, so a
   * pick for the screen already open arrives too. */
  takePick(screen: ScreenId): T.HitTarget | null {
    const p = this.pick;
    if (!p || screenOf(p) !== screen) return null;
    this.pick = null;
    return p;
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

  /** Header / palette Apply: asks first when the open screen has unsaved edits. While the game
   *  runs it queues instead ("Apply when game closes"). */
  requestApply(): void {
    if (this.canQueue) {
      this.toggleQueue();
      return;
    }
    if (this.blocked || !this.channel?.set_up) return;
    this.guarded('apply', `apply to ${this.channel.channel}`, () => void this.applyOrAsk());
  }

  /**
   * Every user-started apply goes through here (header, Home, palette, "Save & apply"): when
   * another tool's file is in place it asks first (ReplaceDialog), otherwise it applies.
   */
  async applyOrAsk(): Promise<void> {
    // "Save & apply" while the game runs: saved now, applied when it closes.
    if (this.canQueue && this.install && this.channel) {
      if (queueRefusal(this.channel)) this.toggleQueue();
      else this.queueOn(this.install.id, this.channel.channel);
      return;
    }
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
  async write(
    action: Action,
    run: () => Promise<T.ApplyReport>,
    opts: { inline?: boolean; channel?: string; auto?: T.AutoApply; target?: T.ChannelRef; unsaved?: string | null } = {},
  ): Promise<Outcome | null> {
    if (this.busy) return null;
    this.busy = true;
    // A writing action by hand wins over the queue: whatever waits for this channel (a queue,
    // a game exit settling) is dropped, so nothing automatic runs right after it.
    if (opts.target && !opts.auto) {
      this.queue.manual(opts.target.install, opts.target.channel);
      this.queueRev++;
    }
    try {
      // Warnings in plain words (with the key or patch they are about) in the toast; the report
      // keeps its raw detail.
      const r = await run();
      const o = describeOutcome(r, action, warningText);
      if (!o.done && opts.inline) throw new ContractError({ code: 'needs-decision', message: o.title, detail: o.detail });
      if (opts.auto) {
        o.title = autoTitle(o.title, opts.auto);
        if (!o.done) o.detail = `${o.detail ?? ''} ${notDoneTail(r.result, this.autoApply)}`.trim();
        if (opts.unsaved) o.detail = `${o.detail ?? ''} Unsaved changes on ${opts.unsaved} were not included.`.trim();
      }
      this.report(o);
      return o;
    } catch (e) {
      const err = toContractError(e);
      if (opts.inline) throw err;
      const where = opts.channel ?? this.target?.channel ?? 'the channel';
      if (err.code === 'cancelled') toast('info', err.message);
      else toast('error', `${ACTION_NAME[action]} on ${where} failed${opts.auto ? ` (automatic apply: ${TRIGGER_WORDS[opts.auto]})` : ''}`, err.detail ?? err.message, { label: 'View in Activity', run: () => this.go('activity') });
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
    // A click wins over the queue (`write` drops whatever waited for this channel); a preview
    // writes nothing and leaves it.
    return this.write('apply', () => api.apply({ target, dry_run: dryRun }), dryRun ? {} : { target });
  }
}

export const app = new AppState();
