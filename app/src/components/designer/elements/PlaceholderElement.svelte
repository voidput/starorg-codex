<script lang="ts">
  /** An element kind this version does not know: its place, and why it is empty. */
  import type { PlaceholderEl } from '@/lib/designer/panel';

  let { el }: { el: PlaceholderEl } = $props();
</script>

<div class="cp-placeholder" title="“{el.wanted}” needs a newer version of the app"><span class="cp-missing" data-missing="unknown_kind">Needs a newer version</span></div>
