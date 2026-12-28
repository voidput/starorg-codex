<script lang="ts">
  /**
   * The Live cockpit's warning band, from two sources (`annunciators()` in lib/telemetry.ts):
   * the game's own cockpit lamps that are lit (minor as a warning, major as destructive,
   * "(flashing)" when they blink), then the app's thresholds (Health low, Hull critical, G-safe
   * off, …). Destructive ones first, each as icon + label in a tinted outline (never colour alone).
   * "All clear." at the same height when there are none, so nothing below jumps.
   *
   * With the cockpit's buttons on (docs/plans/specs/telemetry-interactive-cockpit.md, stage 1.5),
   * "Shields off" and "G-safe off" carry a "Turn on" button right after the warning (a tap only),
   * and `noLamps` leaves out the lamp-sourced warnings (the lamp lenses show them already). The
   * status region then holds the words only, never the buttons.
   * A warning that turns up rises in and one that clears fades out (120 ms, lib/motion.ts); the
   * band keeps its height, so nothing under it moves. None of it on open.
   */
  import CircleCheck from '@lucide/svelte/icons/circle-check';
  import CircleX from '@lucide/svelte/icons/circle-x';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import CockpitButton from '@/components/telemetry/controls/CockpitButton.svelte';
  import type { CockpitControl } from '@/lib/cockpit/cockpitControls';
  import { cockpitPress } from '@/lib/cockpit/cockpitPress.svelte';
  import { sortWarnings, type Annunciator } from '@/lib/telemetry';
  import { cn } from '@/lib/utils';
  import { MOTION, leave, rise } from '@/lib/motion';

  let { items, noLamps = false }: { items: Annunciator[]; noLamps?: boolean } = $props();

  /** The warnings that own a switch, and the switch "Turn on" presses. */
  const TURN_ON: Record<string, { control: CockpitControl; what: string }> = {
    'shields-off': { control: 'shields', what: 'shields' },
    'gsafe-off': { control: 'gsafe', what: 'G-safe' },
  };

  const cp = cockpitPress();
  const list = $derived(Array.isArray(items) ? sortWarnings(cp?.on && noLamps ? items.filter((w) => !w.id.startsWith('lamp-')) : items) : []);
  const withButtons = $derived(!!cp?.on && list.some((w) => !!TURN_ON[w.id] && cp.shows(TURN_ON[w.id]!.control)));
</script>

{#snippet chip(w: Annunciator, hidden: boolean)}
  <span class={cn('inline-flex items-center gap-1.5 rounded-md border px-2.5 py-1 text-[14px] leading-tight font-semibold', w.tone === 'destructive' ? 'border-destructive/50 bg-destructive/10 text-destructive' : 'border-warning/50 bg-warning/10 text-warning')} aria-hidden={hidden || undefined}>
    {#if w.tone === 'destructive'}<CircleX class="size-4 shrink-0" aria-hidden="true" />{:else}<TriangleAlert class="size-4 shrink-0" aria-hidden="true" />{/if}
    {w.label}
  </span>
{/snippet}

{#if withButtons && cp}
  <div class="flex min-h-9 flex-wrap items-center gap-2">
    <p class="sr-only" role="status">{list.map((w) => w.label).join(', ')}</p>
    {#each list as w (w.id)}
      {@const t = TURN_ON[w.id]}
      {#if t && cp.shows(t.control)}
        <span class="inline-flex items-center gap-1.5" in:rise={{ duration: MOTION.fast }} out:leave>
          {@render chip(w, true)}
          <CockpitButton control={t.control} look="inline" label="Turn on {t.what}" tapOnly>
            {#snippet face(badge)}<span>Turn on</span><span class="sr-only"> {t.what}</span>{@render badge()}{/snippet}
          </CockpitButton>
        </span>
      {:else}
        <span class="inline-flex" in:rise={{ duration: MOTION.fast }} out:leave>{@render chip(w, true)}</span>
      {/if}
    {/each}
  </div>
{:else}
  <div class="flex min-h-9 flex-wrap items-center gap-1.5" role="status">
    {#each list as w (w.id)}
      <span class="inline-flex" in:rise={{ duration: MOTION.fast }} out:leave>{@render chip(w, false)}</span>
    {/each}
    {#if !list.length}
      <span class="text-muted-foreground inline-flex items-center gap-1.5 text-[13px]"><CircleCheck class="size-4 shrink-0" aria-hidden="true" />All clear.</span>
    {/if}
  </div>
{/if}
