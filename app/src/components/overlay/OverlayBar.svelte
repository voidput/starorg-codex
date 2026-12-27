<script lang="ts">
  /**
   * Ship status bar (docs/plans/specs/obs-overlay.md, "UI per widget"): ship class (or ship name
   * with its switch), speed, G, hull, shields, H2, QT fuel and QT time to arrival while
   * travelling, each with a thin bar. Off the pilot seat, fuel reads "unknown". On foot:
   * hidden, or health and oxygen with `foot=show`. Horizontal for wide boxes, a 2-column grid
   * for tall ones. A `part` (the shields, hull-fuel and speed presets) keeps only its own items,
   * without the title line. A bar's fill eases to a new value by `transform` (never its width,
   * which would lay the page out again on every reading).
   */
  import { clamp01 } from '@/lib/overlay/graphic';
  import { part as appear } from '@/lib/overlay/motion';
  import { overlayBarExtras, overlayBarItems, overlayBarTitle, type BarPart } from '@/lib/overlay/items';
  import type { BarData } from '@/lib/overlay/types';

  let { bar, showFoot, shape, plate, part = 'all' }: { bar: BarData | null; showFoot: boolean; shape: 'row' | 'grid'; plate: boolean; part?: BarPart } = $props();

  const items = $derived(overlayBarItems(bar, showFoot, part));
  const title = $derived(part === 'all' ? overlayBarTitle(bar) : null);
  const extras = $derived(part === 'all' ? overlayBarExtras(bar) : []);
</script>

{#if items.length > 0}
  <div class="ov-w ov-bar" data-shape={shape} data-plate={plate ? '' : undefined} data-widget={part === 'all' ? 'bar' : part} transition:appear>
    {#if title || extras.length}
      <div class="ov-head">
        {#if title}<div class="ov-title">{title}</div>{/if}
        {#each extras as x (x)}<div class="ov-extra">{x}</div>{/each}
      </div>
    {/if}
    {#each items as it (it.id)}
      <div class={['ov-item', { 'ov-low': it.low }]} data-item={it.id}>
        <div class="ov-line"><span class="ov-label">{it.label}</span><span class="ov-value">{it.text}</span></div>
        {#if it.bar !== null}
          <div class="ov-track"><div class="ov-fill" style:transform="scaleX({clamp01(it.bar)})"></div></div>
        {/if}
      </div>
    {/each}
  </div>
{/if}
