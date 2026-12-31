<script lang="ts">
  /**
   * A header of app switches and clocks only, as small icon keys at the end of the page tabs
   * (lib/designer/headers.ts `microParts`): it takes no row of its own. Any other header is a row
   * over the page (HeaderRow.svelte). For a finger the key itself is 44 px, its face is smaller.
   */
  import { keepDragsQuiet } from '@/lib/cockpit/swipePage';
  import { clockText } from '@/lib/designer/instruments';
  import type { MicroPart } from '@/lib/designer/headers';
  import type { Look } from '@/lib/designer/look';
  import type { InputKind } from '@/lib/designer/shapes';
  import { signals } from '@/lib/stores/signals.svelte';
  import AppSwitchElement from './elements/AppSwitchElement.svelte';

  let { parts, look, input, preview = false }: { parts: readonly MicroPart[]; look: Look; input: InputKind; preview?: boolean } = $props();
</script>

<div {@attach keepDragsQuiet} class="hk" role="group" aria-label="Header row" data-touch={input === 'touch' || undefined} style:--hk-accent={look.colour.accent} style:--hk-on={look.colour.on_accent} style:--hk-edge={look.colour.edge} style:--hk-text={look.colour.text} style:--hk-muted={look.colour.muted} style:--hk-surface={look.colour.surface.slice(0, 7)} style:--hk-warn={look.colour.warn}>
  {#each parts as el, i (i)}
    {#if el.kind === 'app_switch'}
      <AppSwitchElement {el} pressable={input !== 'view'} {preview} micro />
    {:else}
      <span class="hk-clock" title={el.label ?? (el.zone === 'utc' ? 'UTC' : 'Local time')}>{clockText(signals.now, el.zone === 'utc' ? 'utc' : 'local', el.seconds ?? false)}{#if el.zone === 'utc'}<small> UTC</small>{/if}</span>
    {/if}
  {/each}
</div>

<style>
  .hk {
    display: flex;
    flex-shrink: 0;
    align-items: center;
    gap: 2px;
    color: var(--hk-text);
  }
  .hk-clock {
    padding: 0 6px;
    font-size: 13px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
</style>
