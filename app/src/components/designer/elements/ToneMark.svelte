<script lang="ts">
  /**
   * "!" beside a value in caution or warning: beside levels in colours of their own (a palette's
   * `parts`) a tone's colour alone would read as one more of them. Outlined for caution, filled for
   * a warning. Its words are in the element's screen reader text.
   */
  import type { Tone } from '@/lib/designer/panel';

  let { tone }: { tone: Tone | null | undefined } = $props();
</script>

{#if tone === 'warn' || tone === 'danger'}<span class="cp-mark" data-mark={tone} aria-hidden="true">!</span>{/if}
