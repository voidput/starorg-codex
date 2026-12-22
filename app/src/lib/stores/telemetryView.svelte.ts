/**
 * The Live telemetry page's derived state, shared by the main window's Live screen
 * (TelemetryScreen.svelte) and the telemetry display window (DisplayApp.svelte), so both show
 * the same values from the same rules: the channel picked, the link and phase, the cockpit's
 * hero, where you are, the missions view read every few seconds, the run history's counts,
 * the away block and the arena chip, and Start / Stop / Back to live.
 *
 * Call `createTelemetryView` while a component initialises (it sets up effects); read the
 * values through the returned getters so they stay reactive.
 */
import { untrack } from 'svelte';
import { telemetryApi, type MissionsView, type TelemetryChannel } from '@/lib/contract/telemetry';
import { contextWord, linkView, NO_PASSPHRASE_YET, pagePhase, passphraseHelp, statusHero, telemetryTarget, whereText, annunciators } from '@/lib/telemetry';
import { awayBlock, awayShown, awayView, historyCounts, historyReadKey } from '@/lib/usage';
import { PERF_HOLD_MS, perfItems, perfMissingNote } from '@/lib/session';
import { telemetry } from './telemetry.svelte';
import { liveStartNeeded } from '@/lib/streamHolds';
import { app } from './app.svelte';

export interface TelemetryViewOptions {
  /**
   * Start the chosen channel when the view opens or the channel changes (the Live screen).
   * Off for the display window, which joins the stream the main window runs instead.
   */
  autoStart: boolean;
  /** How often the missions view is read (ms); 0 while another panel reads it. Reactive. */
  missionsPollMs: () => number;
}

const key = (c: { install: string; channel: string }) => `${c.install}/${c.channel}`;

export function createTelemetryView(opts: TelemetryViewOptions) {
  const st = $derived(telemetry.status);
  const offered = $derived(st?.channels.filter((c) => c.offered) ?? []);
  const target = $derived<TelemetryChannel | null>(telemetryTarget(offered, telemetry.picked, st?.streaming ?? null, app.targetKey));
  const targetKey = $derived(target ? key(target) : '');
  const running = $derived(!!st?.streaming);
  const view = $derived(linkView(telemetry.link, running));
  const replay = $derived(telemetry.replay ?? st?.replay ?? null);

  const enabled = $derived(!!st?.settings.enabled);
  const gamelogOn = $derived(enabled && !!st?.settings.gamelog);
  const peopleOn = $derived(gamelogOn && !!st?.settings.people);
  /** "Shard history": rows are kept and logbackups read in (its own switch under Game.log events). */
  const sessionsOn = $derived(gamelogOn && !!st?.settings.sessions);
  /** "Missions": open contracts, cooldowns, earnings and server health (its own switch under Game.log events). */
  const missionsOn = $derived(gamelogOn && !!st?.settings.missions);

  // Start for the chosen channel when the view opens or the channel changes, or join it when it
  // runs already (the display window started it): this window then listens and holds it, so the
  // display closing does not stop it under this page. Keyed on primitives only, so a Stop (a new
  // status) does not start it again.
  if (opts.autoStart) {
    $effect(() => {
      const k = targetKey;
      if (!k || !enabled) return;
      untrack(() => {
        const t = offered.find((c) => key(c) === k);
        if (!t) return;
        const streaming = st?.streaming ? key(st.streaming) : '';
        // This window holds it already for its background wait: that Rust hold is this page's too
        // (a start would restart the stream, alone).
        const holding = telemetry.holds.has('view') || telemetry.holds.has('background');
        if (liveStartNeeded({ target: k, streaming, holding })) void telemetry.start({ install: t.install, channel: t.channel });
        else if (streaming === k) telemetry.holds.add('view');
      });
    });
  }

  const frame = $derived(telemetry.frame);
  const hasFrame = $derived(!!frame);
  const inShip = $derived(!!frame?.snapshot.ship);
  const inReplay = $derived(!!replay);
  const linkReason = $derived(
    telemetry.link.state === 'unreachable' || telemetry.link.state === 'no_schema'
      ? telemetry.link.reason
      : telemetry.link.state === 'passphrase_refused'
        ? passphraseHelp(telemetry.link.tried)
        : telemetry.link.state === 'no_passphrase_yet'
          ? NO_PASSPHRASE_YET
          : undefined,
  );
  /** The app sees this channel's game process (the header's "Game running"), whatever the telemetry link says. */
  const gameProcess = $derived(
    !!target && !!app.overview?.installs.some((i) => i.id === target.install && Array.isArray(i.channels) && i.channels.some((c) => c.channel === target.channel && c.game_running)),
  );
  const lineState = $derived(target?.telemetry_line.state ?? null);
  const phase = $derived(pagePhase({ link: telemetry.link, running, starting: telemetry.starting, replay: inReplay, hasFrame, inShip }));
  const hero = $derived(statusHero(phase, lineState, linkReason, target?.displayinfo_line.state ?? null, gameProcess));
  const where = $derived(gamelogOn && telemetry.gamelog ? whereText(telemetry.gamelog) : null);
  const connected = $derived(!inReplay && telemetry.link.state === 'connected');
  const gameContext = $derived(contextWord(telemetry.context, connected));
  /** This PC's game.debug values (the displayinfo line), held a while after the last frame that had them; the frame's arrival is the clock. */
  const perfNow = $derived(telemetry.perf && frame && frame.received_ms - telemetry.perf.at < PERF_HOLD_MS ? telemetry.perf.v : null);
  /** The note when frames come without them (needs a restart, or the line is missing). */
  const perfNote = $derived(perfMissingNote(!!perfNow, connected && hasFrame, target?.displayinfo_line.state));
  /** "This PC" items for the Now tab's line (Game.log's shard wins, as on the Server card). */
  const pcItems = $derived(perfItems(perfNow, gamelogOn ? telemetry.gamelog?.session.shard : null));
  const warnings = $derived(frame ? annunciators(frame.snapshot, frame.raw, telemetry.context?.mode ?? null).length : 0);

  function toggle() {
    if (running) {
      // Keep the channel that was streaming: without the pin, Stop would fall back to
      // another channel and the effect above would start that one.
      if (targetKey) telemetry.picked = targetKey;
      void telemetry.stop();
    } else if (target) void telemetry.start({ install: target.install, channel: target.channel });
  }

  /**
   * The cockpit's Start: always (re)starts the channel. A stream that is set but not reading
   * (no schema, a link that dropped) is stopped first, so this never lands on "Stopped".
   */
  async function startFresh() {
    const t = target;
    if (!t) return;
    if (running) {
      // Pinned, so the effect above does not pick another channel between stop and start.
      telemetry.picked = key(t);
      await telemetry.stop(true);
    }
    void telemetry.start({ install: t.install, channel: t.channel });
  }

  async function backToLive() {
    await telemetry.stop(true);
    if (target) void telemetry.start({ install: target.install, channel: target.channel });
  }

  // ---- Missions view and the run history's counts -------------------------------------------
  /** Open contracts: the Missions panel's own count while shown, else read here. */
  let openContracts = $state<number | null>(null);
  /** The missions view read here (for the session and server cards and the away block). */
  let missionsView = $state.raw<MissionsView | null>(null);
  let missionsLoaded = $state(false);
  let missionsAt = $state(Date.now());
  /** The run history's revision as the Missions panel last read it. */
  let missionsRev = $state<number | null>(null);
  /** Rows of the mission run history (read here, and kept current by the stats panel too). */
  let savedRuns = $state(0);
  /** Completed runs in that history (the away block; null until read). */
  let savedComplete = $state<number | null>(null);

  $effect(() => {
    const every = opts.missionsPollMs();
    if (!missionsOn || every <= 0) return;
    let alive = true;
    const poll = () =>
      telemetryApi
        .missions()
        .then((v) => {
          if (!alive) return;
          openContracts = v && Array.isArray(v.active) ? v.active.length : null;
          if (v) missionsRev = v.history_rev ?? missionsRev;
          missionsView = v;
          missionsLoaded = true;
          missionsAt = Date.now();
        })
        .catch(() => {
          if (alive) missionsLoaded = true;
        });
    void poll();
    const t = setInterval(poll, every);
    return () => {
      alive = false;
      clearInterval(t);
    };
  });

  /** The long-term totals' revision: read again when it moves (the away block and the Stats tab). */
  const usageRev = $derived(telemetry.gamelog?.usage_rev ?? null);
  $effect(() => {
    telemetry.usageChanged(usageRev);
  });

  // ---- Away (package D) ----------------------------------------------------------------------
  /** A slow clock for "the game is closed" (the log's age) and "for how long". */
  let awayNow = $state(Date.now());
  $effect(() => {
    const t = setInterval(() => (awayNow = Date.now()), 15_000);
    return () => clearInterval(t);
  });
  const awayKind = $derived(
    inReplay
      ? null
      : awayView({
          context: telemetry.context,
          place: missionsOn ? (missionsView?.place ?? null) : null,
          gamelog: gamelogOn ? telemetry.gamelog : null,
          liveFrame: connected && hasFrame,
          now: awayNow,
        }),
  );
  // The run history's counts: on open, when its revision moves (a run ended, a Clear) and when
  // you go away; a primitive key, so no reload loop.
  const historyKey = $derived(historyReadKey(missionsRev, awayKind));
  $effect(() => {
    void historyKey;
    let alive = true;
    telemetryApi
      .missionHistory()
      .then((h) => {
        if (!alive) return;
        const c = historyCounts(h);
        savedRuns = c.runs;
        savedComplete = c.complete;
      })
      .catch(() => {});
    return () => {
      alive = false;
    };
  });
  const away = $derived.by(() => {
    const k = awayKind;
    if (k === null || k === 'arena' || !awayShown(k, { phase, hero, inShip })) return null;
    const since = k === 'closed' ? (telemetry.gamelog?.log_written_ms ?? null) : telemetry.context?.since != null ? telemetry.context.since * 1000 : null;
    const block = awayBlock(k, {
      since_ms: since,
      summary: missionsOn ? (missionsView?.summary ?? null) : null,
      wallet: missionsOn ? (missionsView?.wallet ?? null) : null,
      stints: telemetry.sessions?.items ?? null,
      complete: savedComplete,
      usage: telemetry.usage?.usage ?? null,
      now: awayNow,
    });
    return { kind: k, block };
  });
  const arena = $derived(awayKind === 'arena' ? (missionsView?.summary.arena ?? null) : null);

  return {
    get st() {
      return st;
    },
    get offered() {
      return offered;
    },
    get target() {
      return target;
    },
    get targetKey() {
      return targetKey;
    },
    get running() {
      return running;
    },
    get view() {
      return view;
    },
    get replay() {
      return replay;
    },
    get enabled() {
      return enabled;
    },
    get gamelogOn() {
      return gamelogOn;
    },
    get peopleOn() {
      return peopleOn;
    },
    get sessionsOn() {
      return sessionsOn;
    },
    get missionsOn() {
      return missionsOn;
    },
    get frame() {
      return frame;
    },
    get hasFrame() {
      return hasFrame;
    },
    get inShip() {
      return inShip;
    },
    get inReplay() {
      return inReplay;
    },
    get phase() {
      return phase;
    },
    get hero() {
      return hero;
    },
    get where() {
      return where;
    },
    get connected() {
      return connected;
    },
    get gameContext() {
      return gameContext;
    },
    get warnings() {
      return warnings;
    },
    get perfNow() {
      return perfNow;
    },
    get perfNote() {
      return perfNote;
    },
    get pcItems() {
      return pcItems;
    },
    get openContracts() {
      return openContracts;
    },
    set openContracts(v: number | null) {
      openContracts = v;
    },
    get missionsView() {
      return missionsView;
    },
    get missionsLoaded() {
      return missionsLoaded;
    },
    get missionsAt() {
      return missionsAt;
    },
    get missionsRev() {
      return missionsRev;
    },
    set missionsRev(v: number | null) {
      missionsRev = v;
    },
    get savedRuns() {
      return savedRuns;
    },
    set savedRuns(v: number) {
      savedRuns = v;
    },
    get savedComplete() {
      return savedComplete;
    },
    set savedComplete(v: number | null) {
      savedComplete = v;
    },
    get usageRev() {
      return usageRev;
    },
    get awayKind() {
      return awayKind;
    },
    get away() {
      return away;
    },
    get arena() {
      return arena;
    },
    toggle,
    startFresh,
    backToLive,
  };
}

export type TelemetryView = ReturnType<typeof createTelemetryView>;
