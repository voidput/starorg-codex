<script lang="ts">
  /** The state of a teammate or of the link, as a shape first: disc, ring, dashed ring, cross, triangle, skull. */
  import Skull from '@lucide/svelte/icons/skull';
  import type { LampShape } from '@/lib/designer/team';

  let { shape }: { shape: LampShape } = $props();
</script>

<span class="cp-tm-lamp" data-shape={shape} aria-hidden="true">
  {#if shape === 'dead'}
    <Skull />
  {:else}
    <svg viewBox="0 0 16 16">
      {#if shape === 'live'}<rect class="cp-tm-disc" x="2.5" y="2.5" width="11" height="11" rx="5.5" />
      {:else if shape === 'stale'}<circle cx="8" cy="8" r="5" />
      {:else if shape === 'dashed'}<circle cx="8" cy="8" r="5" stroke-dasharray="2.6 2.6" />
      {:else if shape === 'left'}<path d="M3.5 3.5 12.5 12.5M12.5 3.5 3.5 12.5" />
      {:else}<path class="cp-tm-warn" d="M8 1.5 15.2 14.5H.8Z" /><path class="cp-tm-bang" d="M8 6v4M8 12v.6" />{/if}
    </svg>
  {/if}
</span>
