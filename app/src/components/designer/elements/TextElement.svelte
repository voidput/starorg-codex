<script lang="ts">
  /** `text`: fixed words, plain text only (never markup). */
  import type { TextEl } from '@/lib/designer/panel';

  let { el }: { el: TextEl } = $props();
</script>

<p class="cp-text" data-role={el.role ?? 'label'} data-align={el.align ?? 'start'}>{el.text}</p>
