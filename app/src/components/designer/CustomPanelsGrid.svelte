<script lang="ts">
  /** The preview card's grid (CustomPanelsPreview.svelte): drawn only while the card is open. */
  import { getCardCollapse } from '@/components/ui/card/collapse';
  import CustomPanel from './CustomPanel.svelte';
  import { BUILTIN_PANELS } from '@/lib/designer/builtins/index';
  import { BUILTIN_LOOKS } from '@/lib/designer/look';
  import { inputKindOf } from '@/lib/designer/shapes';
  import type { Panel } from '@/lib/designer/panel';
  import { designer } from '@/lib/designer/store.svelte';
  import { followPage } from '@/lib/followPage';
  import { telemetry } from '@/lib/stores/telemetry.svelte';

  const card = getCardCollapse();
  const open = $derived(card?.open ?? true);
  const coarse = typeof matchMedia === 'function' && matchMedia('(pointer: coarse)').matches;
  const input = inputKindOf({ coarsePointer: coarse, overlay: false });
  const context = $derived(followPage(telemetry.context, telemetry.frame?.snapshot));
  const panels = $derived<{ id: string; panel: Panel; own: boolean }[]>([
    ...Object.entries(designer.data.panels).map(([id, p]) => ({ id: `user-${id}`, panel: p.panel, own: true })),
    ...Object.entries(BUILTIN_PANELS).map(([id, panel]) => ({ id, panel, own: false })),
  ]);
</script>

{#if open}
  <ul class="cpg grid gap-2" aria-label="Custom panels">
    {#each panels as p (p.id)}
      <li class="min-w-0" style:grid-column="span {Math.min(24, p.panel.size.default[0])}" style:grid-row="span {p.panel.size.default[1]}" data-own={p.own || undefined}>
        <CustomPanel panel={p.panel} look={BUILTIN_LOOKS.hud} {input} {context} />
      </li>
    {/each}
  </ul>
{/if}

<style>
  .cpg {
    grid-template-columns: repeat(24, minmax(0, 1fr));
    grid-auto-rows: 40px;
    grid-auto-flow: row dense;
    list-style: none;
    margin: 0;
    padding: 0;
  }
  /* A narrow page: two columns of whole panels. */
  @container tele (max-width: 859.98px) {
    .cpg {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
    .cpg > li {
      grid-column: span 1 !important;
    }
  }
</style>
