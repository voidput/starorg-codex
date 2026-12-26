/**
 * Live telemetry (experimental) state, shared by Settings > Advanced > Experimental, the sidebar (the
 * screen shows only while the feature is on) and the Live telemetry screen.
 *
 * Frames arrive at most 10 a second through one `onTelemetry` listener; the latest is kept in
 * a raw state (no deep proxy), so a panel re-renders only the values it reads. Events of an
 * older stream (a lower session number) are dropped.
 *
 * The graphs' history is polled once a second while a screen watches it ([`watchHistory`]),
 * only what is new each time, so the graphs redraw at 1 Hz, never at the frame rate. A replay
 * of a recording comes through the same events, with its position in `replay`. The Game.log
 * view (Events, Sessions and People panels) comes through the same listener, at most twice a
 * second, also as one raw value.
 *
 * Two windows can show it (the main window's Live screen and the telemetry display): each has
 * its own instance of this store over the one stream. A window's view `release`s the stream
 * when it closes (it stops only when no other window holds it), and a status change made by
 * the other window's command (`telemetry-status`) makes this one read the status again. Only
 * the main window shows alerts (`quietAlerts` in the display, which may play their sounds instead:
 * docs/plans/specs/alert-sounds.md).
 */
import { api, toContractError } from '@/lib/contract/client';
import {
  telemetryApi,
  type GameLogView,
  type LinkStatus,
  type TelemetryConfigureRequest,
  type TelemetryConfigureResult,
  type TelemetryContext,
  type TelemetryFrame,
  type TelemetryPerf,
  type TelemetryHistory,
  type TelemetryRecordings,
  type TelemetrySessions,
  type TelemetryUsage,
  type TelemetryReplayControl,
  type TelemetryReplayState,
  type TelemetryStatus,
} from '@/lib/contract/telemetry';
import type { ChannelRef } from '@/lib/contract/types';
import { Latest, mergeHistory, pinStep, sessionStep, sessionsReload } from '@/lib/telemetry';
import { windowLabel } from '@/lib/display';
import { StreamHolds, countsAsUserStop, type HoldReason } from '@/lib/streamHolds';
import { toast } from './toast.svelte';
import { telemetryAlerts } from './telemetryAlerts.svelte';

/** The join history is read again at most this often while its revision moves (a backfill). */
const SESSIONS_EVERY_MS = 1000;

/** How often the graphs' history is asked for (they redraw at most this often). */
export const HISTORY_POLL_MS = 1000;

/** No new frame for this long: the frame is stale (as the Rust control states' `stale`). */
export const FRAME_STALE_MS = 3000;

class TelemetryState {
  status = $state<TelemetryStatus | null>(null);
  /** The latest frame of the running stream. */
  frame = $state.raw<TelemetryFrame | null>(null);
  /** The last frame's `game.debug` values on this stream and when they came (the game may send them on some frames only). */
  perf = $state.raw<{ v: TelemetryPerf; at: number } | null>(null);
  link = $state.raw<LinkStatus>({ state: 'disabled' });
  /** The Game.log reader's latest view ("Read Game.log events" on and the stream running). */
  gamelog = $state.raw<GameLogView | null>(null);
  /** The live stream's debounced game context (on foot, pilot...); null in a replay. */
  context = $state.raw<TelemetryContext | null>(null);
  /** LAN view's paired page only: the PC's ship maker word (lib/makerTheme.ts `parseRemoteMaker`); undefined until an event has it. */
  maker = $state<string | null | undefined>(undefined);
  /** Frames seen on this stream (the screen shows the rate). */
  count = $state(0);
  /** No new frame for 3 s (`FRAME_STALE_MS`), from the frames' own arrival, so it holds whether
   *  or not anything reads the control states. Meaningful only while `frame` is set. */
  frameStale = $state(false);
  private staleTimer: ReturnType<typeof setTimeout> | null = null;
  /** The first press of this app session was confirmed (the dialog asks once per session). */
  confirmed = $state(false);
  busy = $state(false);
  /** A start is on its way: the first one of a build scans StarCitizen.exe for a few seconds. */
  starting = $state(false);
  /** The channel picked in Settings or on the screen (`<install>/<CHANNEL>`); kept while the app runs. */
  picked = $state<string | null>(null);
  /** `picked` as a stopped stream pinned it ([`pinStep`]), until a pick or another stream changes it. */
  private autoPin: string | null = null;
  /** The replay playing instead of the game, as of its latest event. */
  replay = $state.raw<TelemetryReplayState | null>(null);
  /** The graphs' history (one sample a second), replaced whole at each poll. */
  history = $state.raw<TelemetryHistory | null>(null);
  /** The recordings list, once asked for. */
  recordings = $state.raw<TelemetryRecordings | null>(null);
  /** The server and shard join history, once asked for (read again when its revision moves). */
  sessions = $state.raw<TelemetrySessions | null>(null);
  /** The long-term totals (menu and arena time, launches, seat time), once asked for (read again when `usage_rev` moves). */
  usage = $state.raw<TelemetryUsage | null>(null);

  /** The feature is on: the sidebar shows the screen. */
  enabled = $derived(!!this.status?.settings.enabled);
  streaming = $derived(this.status?.streaming ?? null);
  /** The channel whose star map the open contracts' places are from: the streamed one, in a replay the one picked. */
  mapChannel = $derived(this.streaming?.channel ?? this.picked?.split('/').pop() ?? null);

  /** This window does not play or toast alerts (the telemetry display; the main window does). */
  quietAlerts = false;

  /** The stream session the events belong to (read by the ship maker theme: a new one starts afresh). */
  session = $state(0);
  private unlisten: Promise<() => void> | null = null;
  private unlistenStatus: Promise<() => void> | null = null;

  /** Read the status again when another window's command changed it (once per page). */
  followOthers(): void {
    if (typeof window === 'undefined') return;
    const me = windowLabel(window.location.search);
    this.unlistenStatus ??= api.onTelemetryStatus((e) => {
      // `pc`: a paired device's periodic read (lib/remote/transport.ts): no toast for each
      // failed one, the next read comes in a few seconds.
      if (e.from !== me) void this.load(e.from === 'pc');
    });
  }

  /**
   * Take the stream's events from now on, whoever started it: the telemetry display shows a
   * replay the main window plays, or a stream it has not joined yet (the main window starts
   * listening with its own start).
   */
  follow(): void {
    this.followOthers();
    this.listen();
  }

  private listen(): void {
    this.unlisten ??= api.onTelemetry((e) => {
      const step = sessionStep(this.session, e.session);
      if (step === 'stale') return;
      if (step === 'new') {
        // A new stream (another channel): the old one's frame is not shown under it.
        this.frame = null;
        this.perf = null;
        this.gamelog = null;
        this.context = null;
        this.count = 0;
        this.replay = null;
      }
      this.session = e.session;
      if (e.status) this.link = e.status;
      if (e.replay) this.replay = e.replay;
      if (e.gamelog) this.gamelog = e.gamelog;
      if (e.context) this.context = e.context;
      if (e.maker !== undefined) this.maker = e.maker;
      if (e.frame) {
        this.frame = e.frame;
        if (this.frameStale) this.frameStale = false;
        if (this.staleTimer) clearTimeout(this.staleTimer);
        this.staleTimer = setTimeout(() => (this.frameStale = true), FRAME_STALE_MS);
        if (e.frame.snapshot.perf) this.perf = { v: e.frame.snapshot.perf, at: e.frame.received_ms };
        this.count++;
      }
      // The display window takes them quiet: no toast or list, a sound only when it is the one that plays.
      if (e.alerts?.length) telemetryAlerts.take(e.alerts, this.quietAlerts);
    });
  }

  private take(s: TelemetryStatus): TelemetryStatus {
    // A stream that ended (here, or the display window's Stop) keeps its channel picked.
    const pin = pinStep({ picked: this.picked, auto: this.autoPin }, this.status?.streaming, s.streaming);
    this.picked = pin.picked;
    this.autoPin = pin.auto;
    this.status = s;
    if (s.session > this.session) {
      this.session = s.session;
      this.frame = null;
      this.perf = null;
      this.gamelog = null;
      this.context = null;
      this.count = 0;
    }
    if (!s.streaming) this.context = null;
    // Switched off: the panels empty at once (the host dropped what it held).
    if (!s.settings.enabled || !s.settings.gamelog) this.gamelog = null;
    else if (!s.settings.people && this.gamelog?.people) this.gamelog = { ...this.gamelog, people: null };
    // The answer of a start may come after the stream's first statuses.
    if (!s.streaming || this.link.state === 'disabled') this.link = s.link;
    // A replay's events are newer than the answer that started it; none in the answer ends it.
    if (!s.replay) this.replay = null;
    else if (!this.replay || this.replay.name !== s.replay.name) this.replay = s.replay;
    return s;
  }

  /** Read the status; `quiet`: no toast when it fails. */
  async load(quiet = false): Promise<TelemetryStatus | null> {
    this.followOthers();
    try {
      return this.take(await telemetryApi.status());
    } catch (e) {
      if (!quiet) toast('error', 'Could not read the live telemetry state', toContractError(e).message);
      return null;
    }
  }

  /** Save the switches (throws, so the caller can show the reason inline). */
  async configure(req: TelemetryConfigureRequest): Promise<TelemetryConfigureResult> {
    this.busy = true;
    try {
      const r = await telemetryApi.configure(req);
      this.take(r.status);
      if (!r.status.settings.enabled) {
        this.frame = null;
        this.link = { state: 'disabled' };
      }
      return r;
    } catch (e) {
      // Nothing saved; read the switches and lines again so the screen shows what is there.
      void this.load();
      throw e;
    } finally {
      this.busy = false;
    }
  }

  /** A stream is wanted (the screen is open); a stop or release while a start is on its way wins. */
  private wanted = false;

  /** A channel asked for while a start was on its way; started after it. */
  private queued: ChannelRef | null = null;

  /** Why this window holds the stream ('view', 'background'): lib/streamHolds.ts. */
  readonly holds = new StreamHolds();

  /** Times the user stopped the live stream here (not a restart, not a replay): ends the display's background wait. */
  userStops = $state(0);

  /**
   * Start (or join) the stream for `why`. Resolves true when a live stream runs after it. A
   * 'background' start is quiet: no toast without a user action behind it.
   */
  async start(target: ChannelRef, why: HoldReason = 'view'): Promise<boolean> {
    this.holds.add(why);
    // One start at a time: a second click must not run a second scan of the exe. Another
    // channel picked meanwhile starts once this one has answered.
    if (this.starting) {
      this.wanted = true;
      this.queued = target;
      return false;
    }
    this.wanted = true;
    this.starting = true;
    this.listen();
    try {
      await this.unlisten;
      const s = await telemetryApi.start(target);
      if (!this.wanted) {
        // The view closed meanwhile: let go (another window may hold the stream).
        this.take(await telemetryApi.release());
        return false;
      }
      this.take(s);
    } catch (e) {
      if (why !== 'background') toast('error', 'Live telemetry not started', toContractError(e).message);
    } finally {
      this.starting = false;
    }
    const next = this.queued;
    this.queued = null;
    const now = this.status?.streaming;
    if (next && this.wanted && (!now || now.install !== next.install || now.channel !== next.channel)) await this.start(next);
    return !!this.status?.streaming && !this.status.replay;
  }

  /** The People panel's Clear: the host forgets everyone it listed. */
  async clearPeople(): Promise<void> {
    try {
      const v = await telemetryApi.clearPeople();
      if (v) this.gamelog = v;
    } catch (e) {
      toast('error', 'People not cleared', toContractError(e).message);
    }
  }

  /** The explicit stop. `restart`: the stop half of a restart (the cockpit's Start, Back to live), not the user stopping. */
  async stop(restart = false): Promise<void> {
    this.wanted = false;
    this.queued = null;
    if (countsAsUserStop({ streaming: !!this.status?.streaming || this.starting, replay: !!this.status?.replay, restart })) this.userStops++;
    if (!this.status?.streaming && !this.status?.replay) return;
    try {
      this.take(await telemetryApi.stop());
      this.frame = null;
      this.replay = null;
      this.gamelog = null;
      this.link = { state: 'disabled' };
    } catch (e) {
      toast('error', 'Live telemetry not stopped', toContractError(e).message);
    }
  }

  /**
   * This window's view closed: let go of the stream. It stops (as `stop` does) only when no other
   * window holds it; the telemetry display keeps it running. Always asked: this window's status
   * may be older than the other window's last change.
   */
  async release(why: HoldReason = 'view'): Promise<void> {
    // Another reason still needs the stream: keep the window's hold.
    if (!this.holds.release(why)) return;
    this.wanted = false;
    this.queued = null;
    try {
      const s = this.take(await telemetryApi.release());
      if (!s.streaming && !s.replay) {
        this.frame = null;
        this.replay = null;
        this.gamelog = null;
        this.link = { state: 'disabled' };
      }
    } catch (e) {
      toast('error', 'Live telemetry not stopped', toContractError(e).message);
    }
  }

  /** "Record sessions" on or off (its own switch; throws so Settings can show why). */
  async setRecord(on: boolean): Promise<void> {
    this.busy = true;
    try {
      this.take(await telemetryApi.record(on));
    } finally {
      this.busy = false;
    }
  }

  private sessionsReq = new Latest();
  private sessionsLoading = 0;
  private sessionsAt = 0;
  private sessionsTimer: ReturnType<typeof setTimeout> | null = null;

  /** Read the join history (an answer overtaken by a newer read or a Clear is dropped). */
  async loadSessions(): Promise<void> {
    const n = this.sessionsReq.next();
    this.sessionsAt = Date.now();
    this.sessionsLoading++;
    try {
      const v = await telemetryApi.sessions();
      if (this.sessionsReq.current(n)) this.sessions = v;
    } catch (e) {
      if (this.sessionsReq.current(n)) toast('error', 'Could not read the session history', toContractError(e).message);
    } finally {
      this.sessionsLoading--;
    }
  }

  /** The Game.log view's `sessions_rev` moved (or a panel mounted): read again, at most once a second. */
  sessionsChanged(rev: number | null): void {
    if (this.sessionsTimer) return;
    const r = sessionsReload(rev, this.sessions?.revision ?? null, this.sessionsLoading > 0, Date.now() - this.sessionsAt, SESSIONS_EVERY_MS);
    if (r.at === 'now') void this.loadSessions();
    else if (r.at === 'later')
      this.sessionsTimer = setTimeout(() => {
        this.sessionsTimer = null;
        void this.loadSessions();
      }, r.waitMs);
  }

  /** A list answered elsewhere (Settings > Storage and help's Clear): it is the newest. The totals went with it. */
  takeSessions(v: TelemetrySessions): void {
    this.sessionsReq.next();
    this.sessions = v;
    void this.loadUsage();
  }

  /** The Sessions panel's Clear: the whole join history goes, and the long-term totals beside it. */
  async clearSessions(): Promise<void> {
    const n = this.sessionsReq.next();
    try {
      const v = await telemetryApi.clearSessions();
      if (this.sessionsReq.current(n)) this.sessions = v;
    } catch (e) {
      toast('error', 'Session history not cleared', toContractError(e).message);
    }
    void this.loadUsage();
  }

  private usageReq = new Latest();
  private usageLoading = 0;
  private usageAt = 0;
  private usageTimer: ReturnType<typeof setTimeout> | null = null;

  /** Read the long-term totals (an answer overtaken by a newer read is dropped). */
  async loadUsage(): Promise<void> {
    const n = this.usageReq.next();
    this.usageAt = Date.now();
    this.usageLoading++;
    try {
      const v = await telemetryApi.usage();
      if (this.usageReq.current(n)) this.usage = v;
    } catch (e) {
      if (this.usageReq.current(n)) toast('error', 'Could not read the play time totals', toContractError(e).message);
    } finally {
      this.usageLoading--;
    }
  }

  /** The Game.log view's `usage_rev` moved (or a panel mounted): read again, at most once a second. */
  usageChanged(rev: number | null): void {
    if (this.usageTimer) return;
    const r = sessionsReload(rev, this.usage?.revision ?? null, this.usageLoading > 0, Date.now() - this.usageAt, SESSIONS_EVERY_MS);
    if (r.at === 'now') void this.loadUsage();
    else if (r.at === 'later')
      this.usageTimer = setTimeout(() => {
        this.usageTimer = null;
        void this.loadUsage();
      }, r.waitMs);
  }

  async loadRecordings(): Promise<void> {
    try {
      this.recordings = await telemetryApi.recordings();
    } catch (e) {
      toast('error', 'Could not list the recordings', toContractError(e).message);
    }
  }

  async deleteRecording(name: string): Promise<void> {
    try {
      this.recordings = await telemetryApi.deleteRecording(name);
    } catch (e) {
      toast('error', 'Recording not deleted', toContractError(e).message);
    }
  }

  /** Play a recording into the screen in place of the stream. */
  async replayStart(name: string): Promise<void> {
    this.listen();
    try {
      await this.unlisten;
      // A start waiting for its answer must not start the game stream after this.
      this.queued = null;
      const s = await telemetryApi.replayStart(name);
      this.frame = null;
      this.count = 0;
      // A poll on its way is of the old stream: its answer must not land on the replay.
      this.historyReq.next();
      this.history = null;
      this.take(s);
      void this.loadRecordings();
    } catch (e) {
      toast('error', 'Replay not started', toContractError(e).message);
    }
  }

  async replayControl(c: Partial<TelemetryReplayControl>): Promise<void> {
    try {
      const s = await telemetryApi.replayControl({ playing: c.playing ?? null, seek_ms: c.seek_ms ?? null, speed: c.speed ?? null });
      if (s.replay) this.replay = s.replay;
      this.status = s;
    } catch (e) {
      toast('error', 'Replay', toContractError(e).message);
    }
  }

  private polling = 0;
  private historyTimer: ReturnType<typeof setInterval> | null = null;
  private historyBusy = false;
  private historyReq = new Latest();

  /** Ask for what is new in the history (skipped while an answer is on its way or the window is hidden). */
  async pollHistory(): Promise<void> {
    if (this.historyBusy) return;
    if (typeof document !== 'undefined' && document.visibilityState === 'hidden') return;
    this.historyBusy = true;
    const n = this.historyReq.next();
    try {
      const h = this.history;
      const next = await telemetryApi.history({ epoch: h?.epoch ?? null, since_ms: h?.t_ms.at(-1) ?? null });
      // The history was dropped meanwhile (a replay started): this answer is of what was before.
      if (!this.historyReq.current(n)) return;
      // A seek or a new stream meanwhile dropped the old one: merge only onto what is there now.
      this.history = mergeHistory(this.history, next);
    } catch {
      // The graphs keep what they have; the next poll tries again.
    } finally {
      this.historyBusy = false;
    }
  }

  /** Poll the history while the caller watches (a screen's mount); returns the unwatch. */
  watchHistory(): () => void {
    this.polling++;
    if (!this.historyTimer) {
      void this.pollHistory();
      this.historyTimer = setInterval(() => void this.pollHistory(), HISTORY_POLL_MS);
    }
    return () => {
      this.polling = Math.max(0, this.polling - 1);
      if (this.polling === 0 && this.historyTimer) {
        clearInterval(this.historyTimer);
        this.historyTimer = null;
      }
    };
  }
}

export const telemetry = new TelemetryState();
