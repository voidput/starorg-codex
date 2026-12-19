<script lang="ts">
  /**
   * Header (spec 9.3): title + description left; channel switcher, status pill and Apply right.
   * Why Apply is off is said in words beside the pill (game running); while a job runs its
   * progress and Stop sit next to the button. The controls stay on one right-aligned row: below
   * `lg` the description and the status pill are dropped (the sidebar says where you are, the
   * switcher marks each channel's status) and the reason Apply is off becomes its warning icon
   * (words in the tooltip and for screen readers). When the row still does not fit (a job bar in
   * a narrow window) the controls move, as one row, under the title and the job bar shrinks.
   */
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import ChannelSwitcher from './ChannelSwitcher.svelte';
  import ApplyStatusPill from './ApplyStatusPill.svelte';
  import ApplyButton from './ApplyButton.svelte';
  import JobProgress from '@/components/common/JobProgress.svelte';
  import { app } from '@/lib/stores/app.svelte';
  import type { NavItem } from '@/lib/nav';

  let { page }: { page: NavItem } = $props();
  const ch = $derived(app.channel);
  const why = $derived(ch?.game_running ? app.blocked : null);
</script>

<header class="flex flex-wrap items-center gap-x-4 gap-y-2 border-b px-3 py-2 sm:px-6 sm:py-3">
  <div class="flex-[1_1_0%]">
    <h1 id="page-title" class="text-h1 whitespace-nowrap">{page.label}</h1>
    <p class="text-muted-foreground max-w-[80ch] max-lg:hidden">{page.description}</p>
  </div>
  {#if ch && app.install}
    <div class="ml-auto flex max-w-full min-w-0 items-center justify-end gap-2">
      <ChannelSwitcher channels={app.channels} value={ch.channel} onchange={(c) => app.selectChannel(c)} />
      <ApplyStatusPill channel={ch} class="max-lg:hidden" />
      {#if why}
        <span id="apply-blocked" class="text-warning flex min-w-0 shrink-0 items-center gap-1 text-[12px]" title={why}><TriangleAlert class="size-3.5 shrink-0" aria-hidden="true" /><span class="max-lg:sr-only">{why}</span></span>
      {/if}
      <!-- Also for a game data read or a market data download a screen started: those do
           not set `busy` (they do not block Apply's button themselves), and ran with no bar. -->
      {#if app.job && (app.busy || app.job.kind === 'extract' || app.job.kind === 'uex')}
        <JobProgress job={app.job} compact class="min-w-28" />
      {/if}
      <ApplyButton
        label={`Apply to ${ch.channel}`}
        class="shrink-0 whitespace-nowrap"
        busy={app.busy}
        disabled={!ch.set_up || !!app.blocked}
        describedby={why ? 'apply-blocked' : undefined}
        title={!ch.set_up ? `${ch.channel} is not set up` : (app.blocked ?? undefined)}
        onclick={() => app.requestApply()}
      />
    </div>
  {/if}
</header>
