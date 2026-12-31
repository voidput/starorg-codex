<script lang="ts">
  /**
   * The display window showing a screen design (docs/plans/specs/v2-panel-designer.md 5.4). It joins
   * the stream the main window runs and the channel it switches to, or starts the chosen channel and
   * holds it when opened alone (`displayStartStep`): once per channel, so a Stop in either window keeps
   * it stopped, never during a replay. Over the design its bar (`bar`: drag handle, Start / Stop,
   * Mute, mode, Close), with the design under it; over that one line where nothing can start from here
   * (`displayWhy`: telemetry off, no channel, a passphrase, a missing USER.cfg line) and where to do it. The window's hold keeps the stream running when
   * the main window lets go (Cockpit view or Live telemetry closed).
   */
  import { untrack, type Snippet } from 'svelte';
  import Toaster from '@/components/shell/Toaster.svelte';
  import type { ShellBar } from './DisplayShell.svelte';
  import { displayStartStep, displayWhy, joinStep, telemetryToggle } from '@/lib/display';
  import { placeText } from '@/lib/telemetry';
  import { telemetry } from '@/lib/stores/telemetry.svelte';
  import { viewWin } from '@/lib/designer/viewer';
  import { mySlot } from '@/lib/displayWindow';
  import { viewPlaces } from '@/lib/stores/viewPlaces.svelte';
  import { createTelemetryView } from '@/lib/stores/telemetryView.svelte';

  let { bar, children, canStart = true }: { bar: Snippet<[ShellBar]>; children: Snippet; /** False: it neither starts nor joins a stream yet. */ canStart?: boolean } = $props();
  /** This display's "Place and destination" switch covers the bar's place too. */
  const places = viewPlaces(viewWin(mySlot()));

  const v = createTelemetryView({ autoStart: false, missionsPollMs: () => 0 });
  const st = $derived(v.st);
  const streamKey = $derived(st?.streaming ? `${st.streaming.install}/${st.streaming.channel}` : '');
  let joined = '';
  $effect(() => {
    void streamKey;
    if (!canStart) return;
    untrack(() => {
      const step = joinStep(joined, st?.streaming);
      joined = step.joined;
      if (step.join) void telemetry.start(step.join);
    });
  });
  const enabledNow = $derived(!!st?.settings.enabled);
  const replayNow = $derived(!!v.replay);
  const targetNow = $derived(v.targetKey);
  let started = '';
  $effect(() => {
    const o = { canStart, enabled: enabledNow, target: targetNow, replay: replayNow };
    untrack(() => {
      const step = displayStartStep({ ...o, streaming: streamKey, started });
      started = step.started;
      const t = v.target;
      if (step.start && t) {
        joined = step.started;
        void telemetry.start({ install: t.install, channel: t.channel });
      }
    });
  });

  const link = $derived(v.replay ? { tone: 'info' as const, label: 'Replay' } : st ? { tone: v.view.tone, label: v.view.label } : null);
  const shortPlace = $derived(places.on ? (placeText(v.frame?.snapshot.place ?? null)?.short ?? v.where) : null);
  const toggle = $derived(telemetryToggle({ enabled: !!st?.settings.enabled && v.offered.length > 0, streaming: !!st?.streaming, replay: !!v.replay, starting: telemetry.starting, canStart: !!v.target, offersStart: v.hero?.action === 'start' }));
  /** The cockpit alone would only read NO DATA: why, and where the step is. */
  const why = $derived(displayWhy({ loaded: !!st, enabled: enabledNow, offered: v.offered.length > 0, replay: replayNow, hero: v.hero }));
  function ontoggle() {
    if (!toggle || toggle.disabled) return;
    if (toggle.kind === 'stop') void telemetry.stop();
    else void v.startFresh();
  }
</script>

<div class="flex h-full min-h-0 flex-col" data-display-root>
  {@render bar({ link, channel: v.target?.channel ?? null, now: v.gameContext?.word ?? null, place: shortPlace, toggle, ontoggle })}
  <div class="relative min-h-0 flex-1">
    {@render children()}
    {#if why}
      <!-- Touches go through to the cockpit's page tabs. -->
      <p class="bg-popover text-popover-foreground pointer-events-none absolute bottom-3 left-1/2 z-40 w-max max-w-[calc(100%-1.5rem)] -translate-x-1/2 rounded-lg border px-4 py-2 text-center text-[15px] font-medium shadow-lg" role="status" data-display-why>{why}</p>
    {/if}
  </div>
</div>
<Toaster />
