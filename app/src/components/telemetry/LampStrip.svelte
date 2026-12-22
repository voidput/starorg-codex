<script lang="ts">
  /**
   * The Live cockpit's ten warning lights as the game reports them
   * (`vehicle.state.annunciators`; docs/plans/specs/telemetry-xeon-port.md, package A): each
   * lamp the frame has, in cockpit order, with its state in words (OK, OFF, CAUTION, WARNING),
   * so colour is never the only signal. A flashing lamp says "flashing" and carries a still
   * hatch band (nothing blinks). Nothing is shown on a build without the block.
   *
   * With the cockpit's buttons on (docs/plans/specs/telemetry-interactive-cockpit.md, stage 1.5)
   * the lamps are ten equal lenses, 5x2 (ten in one row on a very wide page): the lamp's short
   * name and word stay the face, and a lamp that owns a switch presses it (SHLD and WPN switch
   * their power, THR and PWR arm to switch off, QDRV arms, RADR pings, PROX toggles); its corner
   * badge carries the switch state where the game confirms it (no word, the mark alone, where not). COOL, HIT and
   * MISL own no action and stay plain lenses (the same box and edge weight in the muted border
   * colour, no badge): the state is colour, word and badge, never the box. A red triangle marks a lamp held
   * 1 s to arm; on the page a one-line legend under the lenses says what the marks mean. On a
   * phone two equal columns of equal rows; the lens stacks name, badge and word from the top, so
   * a row's words share a line; an inert lens says "PC only" (the full reason is described).
   * Off: the chips as before.
   */
  import type { Snippet } from 'svelte';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import CockpitButton from '@/components/telemetry/controls/CockpitButton.svelte';
  import type { TelemetryLamp } from '@/lib/contract/telemetry';
  import { LAMP_CONTROL } from '@/lib/cockpit/cockpitControls';
  import { cockpitPress } from '@/lib/cockpit/cockpitPress.svelte';
  import { lampViews, type LampView } from '@/lib/telemetry';
  import { cn } from '@/lib/utils';

  let { lamps, wide = false }: { lamps: TelemetryLamp[] | null; /** Ten in one row once the page is 1500 px wide (the Live page, not the strip). */ wide?: boolean } = $props();

  const cp = cockpitPress();
  const list = $derived(lampViews(lamps));
  const tone = {
    success: 'border-success/40 text-success',
    warning: 'border-warning/50 bg-warning/10 text-warning',
    destructive: 'border-destructive/50 bg-destructive/10 text-destructive',
    muted: 'border-border text-muted-foreground',
  } as const;
  /** A lens's resting look: a lit lamp tints the whole lens; the word carries the level's colour. */
  const lensTone = { success: '', warning: 'border-warning bg-warning/10', destructive: 'border-destructive bg-destructive/10', muted: '' } as const;
  const wordTone = { success: 'text-success', warning: 'text-warning', destructive: 'text-destructive', muted: 'text-muted-foreground' } as const;
</script>

{#snippet lensFace(l: LampView, badge: Snippet | null)}
  <!-- A narrow lens (a phone) stacks name, badge and word; a wide one keeps name and badge on a line. -->
  <span class="flex min-h-3 min-w-0 flex-nowrap items-center @max-[519px]/tele:flex-wrap @max-[400px]/lamps:flex-wrap justify-between gap-x-1 gap-y-1">
    <span class="text-muted-foreground text-[11.5px] leading-none font-semibold tracking-wide uppercase @max-[519px]/tele:basis-full @max-[400px]/lamps:basis-full" aria-hidden="true">{l.key}</span>
    <span class="sr-only">{l.label}:</span>
    {#if badge}{@render badge()}{/if}
  </span>
  <span class={cn('text-[12.5px] leading-tight font-semibold tracking-wide @max-[519px]/tele:text-[11.5px] @max-[519px]/tele:tracking-tight', wordTone[l.tone])}>{l.word}{#if l.flashing}<span class="sr-only"> flashing</span>{/if}</span>
  {#if l.flashing}<span class={cn('lamp-hatch pointer-events-none absolute inset-x-0 bottom-0 h-1 rounded-b-[inherit]', wordTone[l.tone])} aria-hidden="true"></span>{/if}
{/snippet}

{#if list.length}
  {#if cp?.on}
    <!-- Its own container: five lenses in a narrow column (the strip on a 1280 px panel) stack
         name, badge and word as on a phone, so nothing runs over the lens's edge. -->
    <div class="@container/lamps min-w-0">
    <ul aria-label="Cockpit lights" class={cn('ck-lenses grid grid-cols-5 gap-2', wide && 'ck-lenses-wide')}>
      {#each list as l (l.key)}
        {@const ctl = LAMP_CONTROL[l.key] ?? null}
        <li class="grid min-w-0">
          {#if ctl && cp.shows(ctl)}
            <CockpitButton control={ctl} look="lens" label="{l.label} lamp" short={l.key} tone={lensTone[l.tone]} class="lens">
              {#snippet face(badge)}{@render lensFace(l, badge)}{/snippet}
            </CockpitButton>
          {:else}
            <div class={cn('lens relative grid min-w-0 content-center gap-0.5 rounded-md border px-2 py-1 @max-[519px]/tele:content-start @max-[519px]/tele:px-1 @max-[400px]/lamps:content-start @max-[400px]/lamps:px-1', cp.touch ? 'min-h-11' : 'min-h-8', lensTone[l.tone] || 'border-border')}>
              {@render lensFace(l, null)}
            </div>
          {/if}
        </li>
      {/each}
    </ul>
    </div>
    {#if wide}
      <p class="ck-legend text-muted-foreground flex flex-wrap items-center gap-x-4 gap-y-0.5 text-[11.5px]">
        <span class="inline-flex items-center gap-1"><TriangleAlert class="text-destructive size-3" aria-hidden="true" />Hold 1 s to arm, let go to send</span>
      </p>
    {/if}
  {:else}
    <ul aria-label="Cockpit lights" class="flex flex-wrap gap-1.5">
      {#each list as l (l.key)}
        <li class={cn('relative inline-flex items-center gap-1.5 overflow-hidden rounded-md border px-2 py-0.5 text-[12px]', tone[l.tone])}>
          <span class="text-foreground">{l.label}</span>
          <span class="mono text-[11.5px] font-semibold">{l.word}{l.flashing ? ' · flashing' : ''}</span>
          {#if l.flashing}<span class="lamp-hatch pointer-events-none absolute inset-x-0 bottom-0 h-[3px]" aria-hidden="true"></span>{/if}
        </li>
      {/each}
    </ul>
  {/if}
{/if}

<style>
  /* Flashing: a still hazard band in the lamp's colour, never a blink. */
  .lamp-hatch {
    background: repeating-linear-gradient(135deg, currentColor 0 4px, transparent 4px 8px);
    opacity: 0.85;
  }
  /* A phone: two equal columns, every row as high as the tallest (ten equal lenses, five rows). */
  @container tele (max-width: 519px) {
    .ck-lenses {
      grid-template-columns: repeat(2, minmax(0, 1fr));
      grid-auto-rows: 1fr;
    }
  }
  @container tele (min-width: 1500px) {
    .ck-lenses-wide {
      grid-template-columns: repeat(10, minmax(0, 1fr));
    }
  }
</style>
