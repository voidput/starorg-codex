<script lang="ts">
  /** `frame`: a border (`box`) or a divider on one edge; decoration only. */
  import type { FrameEl } from '@/lib/designer/panel';

  let { el }: { el: FrameEl } = $props();
</script>

<div class="cp-frame-el" data-edge={el.edge ?? 'box'} aria-hidden="true"></div>
