<script lang="ts">
  /** An element kind this version does not know: its place, and why it is empty. */
  import { NOT_IN_VERSION } from '@/lib/designer/appSwitch';
  import type { PlaceholderEl } from '@/lib/designer/panel';

  let { el }: { el: PlaceholderEl } = $props();

  /** A switch this version has not may be one it no longer has. */
  const known = $derived(el.wanted === 'app_switch');
</script>

<div class="cp-placeholder" title={known ? 'This version of the app does not have this switch' : `“${el.wanted}” needs a newer version of the app`}><span class="cp-missing" data-missing="unknown_kind">{known ? NOT_IN_VERSION : 'Needs a newer version'}</span></div>
