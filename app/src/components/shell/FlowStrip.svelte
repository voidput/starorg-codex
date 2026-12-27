<script lang="ts">
  /**
   * Make, Arrange, Show: the order of the work in Overlays & screens, above each of its pages
   * (UI redesign). The open step is marked; a step opens the page where it is done. Not a wizard:
   * every step can be opened at any time. On the Designer the strip is the first level: Make and
   * Arrange pick the tab row under it (the tab last open in that step), through `flow.ask`, so the
   * Designer's unsaved-changes guard runs. Show leaves for the Cockpits page.
   */
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import { flow, stepOfTab, tabForStep, type FlowStep } from '@/lib/designer/flow.svelte';
  import type { ScreenId } from '@/lib/nav';

  let { screen, ongo }: { screen: ScreenId; ongo: (id: ScreenId) => void } = $props();

  const STEPS: { id: FlowStep; n: number; label: string; text: string }[] = [
    { id: 'make', n: 1, label: 'Make', text: 'Panels, looks and alerts' },
    { id: 'arrange', n: 2, label: 'Arrange', text: 'Panels on a screen or an overlay' },
    { id: 'show', n: 3, label: 'Show', text: 'Second screen, over the game, on stream' },
  ];
  const step = $derived<FlowStep>(screen === 'tele-designer' ? stepOfTab(flow.tab) : 'show');

  function open(s: FlowStep) {
    if (s === step) return;
    if (s === 'show') return ongo('tele-screens');
    flow.ask = tabForStep(s, flow.last);
    if (screen !== 'tele-designer') ongo('tele-designer');
  }
</script>

<nav class="flowstrip mb-4 flex max-w-[1600px] items-stretch" aria-label="Steps">
  {#each STEPS as s, i (s.id)}
    {#if i}<ChevronRight class="text-muted-foreground mx-1 size-4 shrink-0 self-center" aria-hidden="true" />{/if}
    <button type="button" class="flowstep" data-flow-step={s.id} aria-current={step === s.id ? 'step' : undefined} onclick={() => open(s.id)}>
      <span class="flowstep-n" aria-hidden="true">{s.n}</span>
      <span class="min-w-0">
        <span class="eyebrow block">{s.label}</span>
        <span class="text-muted-foreground block truncate text-[12px] max-md:hidden">{s.text}</span>
      </span>
    </button>
  {/each}
</nav>
