<script lang="ts">
  /**
   * Home's one "what to do now" box: the most urgent condition with its button, and any further
   * conditions as short lines under it (each with its own button). Words come from lib/home.ts.
   */
  import CircleCheck from '@lucide/svelte/icons/circle-check';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import RefreshCw from '@lucide/svelte/icons/refresh-cw';
  import CircleAlert from '@lucide/svelte/icons/circle-alert';
  import Replace from '@lucide/svelte/icons/replace';
  import Wand from '@lucide/svelte/icons/wand-sparkles';
  import Rocket from '@lucide/svelte/icons/rocket';
  import RotateCw from '@lucide/svelte/icons/rotate-cw';
  import Archive from '@lucide/svelte/icons/archive';
  import Gamepad from '@lucide/svelte/icons/gamepad-2';
  import FolderSearch from '@lucide/svelte/icons/folder-search';
  import LoaderCircle from '@lucide/svelte/icons/loader-circle';
  import AlarmClock from '@lucide/svelte/icons/alarm-clock';
  import AlarmClockOff from '@lucide/svelte/icons/alarm-clock-off';
  import { Button } from '@/components/ui/button';
  import type { BoxAction, BoxButton, HomeBox } from '@/lib/home';
  import { cn } from '@/lib/utils';

  let {
    boxes,
    blocked = null,
    internal = false,
    onaction,
    class: className = '',
  }: { boxes: HomeBox[]; blocked?: string | null; internal?: boolean; onaction: (a: BoxAction) => void; class?: string } = $props();

  const ICON = {
    loading: LoaderCircle,
    'no-install': FolderSearch,
    running: Gamepad,
    setup: Wand,
    interrupted: CircleAlert,
    foreign: Replace,
    stale: RefreshCw,
    'not-applied': Rocket,
    'build-error': TriangleAlert,
    ok: CircleCheck,
  } as const;
  const BTN_ICON: Record<BoxAction, typeof Rocket> = { apply: RotateCw, replace: Replace, setup: Wand, backups: Archive, refresh: RefreshCw, 'find-game': Wand, queue: AlarmClock, unqueue: AlarmClockOff };
  const TONE = {
    ok: { box: 'border-border bg-muted/45', icon: 'text-success' },
    warn: { box: 'border-warning/35 bg-warning/[0.07]', icon: 'text-warning' },
    setup: { box: 'border-primary/35 bg-primary/[0.07]', icon: 'text-primary' },
    info: { box: 'border-info/35 bg-info/[0.07]', icon: 'text-info' },
    error: { box: 'border-destructive/35 bg-destructive/[0.07]', icon: 'text-destructive' },
  } as const;

  const first = $derived(boxes[0]);
  const rest = $derived(boxes.slice(1));
  const why = (b: BoxButton) => (b.writes && blocked ? blocked : undefined);
</script>

{#snippet items(list: NonNullable<HomeBox['items']>, label: string)}
  <!-- What changed, one line each: a real list (read as one by screen readers), no colour. -->
  <ul class="text-foreground/90 my-1 list-disc space-y-0.5 pl-4 text-[12.5px]" aria-label={label} data-testid="stale-reasons">
    {#each list as it, i (i)}
      <li>
        {it.text}
        {#if it.notes.length}
          <ul class="text-muted-foreground mt-0.5 list-[circle] space-y-0.5 pl-4">
            {#each it.notes as n, j (j)}<li>{n}</li>{/each}
          </ul>
        {/if}
      </li>
    {/each}
  </ul>
{/snippet}

{#if first}
  {@const Icon = ICON[first.kind]}
  <div class={cn('rounded-lg border', TONE[first.tone].box, className)} data-testid="home-action" data-kind={first.kind}>
    <div class="flex flex-wrap items-center gap-x-3.5 gap-y-3 px-4 py-3.5">
      <Icon class={cn('size-4 shrink-0 self-start mt-0.5', TONE[first.tone].icon, first.kind === 'loading' && 'animate-spin motion-reduce:animate-none')} aria-hidden="true" />
      <div class="min-w-0 flex-[1_1_260px]">
        <h3 class="text-[13.5px] font-semibold">{first.title}</h3>
        {#if first.items?.length}
          {@render items(first.items, 'What changed since the last apply')}
        {/if}
        <p class="text-muted-foreground text-[12.5px]">{first.body}</p>
        {#if first.note}<p class="text-muted-foreground mt-1 text-[12.5px]">{first.note}</p>{/if}
        {#if internal && first.detail}<p class="mono text-muted-foreground mt-1 text-[11.5px] break-all">{first.detail}</p>{/if}
      </div>
      {#if first.buttons.length}
        <div class="ml-auto flex shrink-0 flex-wrap items-center gap-2">
          {#each first.buttons as b, i (b.action)}
            {@const BIcon = BTN_ICON[b.action]}
            <Button variant={i === 0 ? 'default' : 'outline'} size="sm" disabled={!!why(b)} title={why(b)} onclick={() => onaction(b.action)}><BIcon aria-hidden="true" /> {b.label}</Button>
          {/each}
        </div>
      {/if}
    </div>
    {#if rest.length}
      <ul class="border-border/70 divide-border/70 divide-y border-t" aria-label="Also">
        {#each rest as r (r.kind)}
          {@const RIcon = ICON[r.kind]}
          <li class="flex flex-wrap items-center gap-x-3.5 gap-y-2 px-4 py-2.5">
            <RIcon class={cn('size-4 shrink-0 self-start mt-0.5', TONE[r.tone].icon)} aria-hidden="true" />
            <div class="min-w-0 flex-[1_1_260px] text-[12.5px]">
              <span class="font-semibold">{r.title}.</span>{' '}<span class="text-muted-foreground">{r.body}</span>
              {#if r.items?.length}{@render items(r.items, `${r.title}: what changed`)}{/if}
              {#if r.note}<span class="text-muted-foreground">{' '}{r.note}</span>{/if}
              {#if internal && r.detail}<span class="mono text-muted-foreground block text-[11.5px] break-all">{r.detail}</span>{/if}
            </div>
            {#if r.buttons.length}
              <div class="ml-auto flex shrink-0 flex-wrap items-center gap-2">
                {#each r.buttons as b (b.action)}
                  {@const BIcon = BTN_ICON[b.action]}
                  <Button variant="outline" size="sm" disabled={!!why(b)} title={why(b)} onclick={() => onaction(b.action)}><BIcon aria-hidden="true" /> {b.label}</Button>
                {/each}
              </div>
            {/if}
          </li>
        {/each}
      </ul>
    {/if}
  </div>
{/if}
