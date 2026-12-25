<script lang="ts">
  /**
   * The display window showing a screen design (docs/plans/specs/v2-panel-designer.md 5.4) in
   * place of its classic pages: the same stream handling as DisplayShell.svelte (join the stream
   * the main window runs, or start the chosen channel and hold it when opened alone; once per
   * channel, never during a replay) and the same bar (`bar`: drag handle, Start / Stop, Follow,
   * Mute, mode, Close), with the design under it. The window's hold keeps the stream running when
   * the main window lets go (Cockpit view or Live telemetry closed).
   */
  import { untrack, type Snippet } from 'svelte';
  import Toaster from '@/components/shell/Toaster.svelte';
  import type { ShellBar } from './DisplayShell.svelte';
  import { displayStartStep, joinStep, telemetryToggle } from '@/lib/display';
  import { placeText } from '@/lib/telemetry';
  import { telemetry } from '@/lib/stores/telemetry.svelte';
  import { createTelemetryView } from '@/lib/stores/telemetryView.svelte';

  let { bar, children }: { bar: Snippet<[ShellBar]>; children: Snippet } = $props();

  const v = createTelemetryView({ autoStart: false, missionsPollMs: () => 0 });
  const st = $derived(v.st);
  const streamKey = $derived(st?.streaming ? `${st.streaming.install}/${st.streaming.channel}` : '');
  let joined = '';
  $effect(() => {
    void streamKey;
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
    const o = { canStart: true, enabled: enabledNow, target: targetNow, replay: replayNow };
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
  const shortPlace = $derived(placeText(v.frame?.snapshot.place ?? null)?.short ?? v.where);
  const toggle = $derived(telemetryToggle({ enabled: !!st?.settings.enabled && v.offered.length > 0, streaming: !!st?.streaming, replay: !!v.replay, starting: telemetry.starting, canStart: !!v.target, offersStart: v.hero?.action === 'start' }));
  function ontoggle() {
    if (!toggle || toggle.disabled) return;
    if (toggle.kind === 'stop') void telemetry.stop();
    else void v.startFresh();
  }
</script>

<div class="flex h-full min-h-0 flex-col">
  {@render bar({ link, channel: v.target?.channel ?? null, now: v.gameContext?.word ?? null, place: shortPlace, toggle, ontoggle })}
  <div class="min-h-0 flex-1">{@render children()}</div>
</div>
<Toaster />
