<script lang="ts">
  /**
   * The Live telemetry status strip's "Telemetry settings" button: opens and closes the page's
   * quick settings drawer (`telePanels.quickOpen`, QuickSettingsDrawer.svelte).
   */
  import SlidersHorizontal from '@lucide/svelte/icons/sliders-horizontal';
  import { Button } from '@/components/ui/button';
  import { telePanels } from '@/lib/stores/telePanels.svelte';
  import { cn } from '@/lib/utils';

  /** `id`: the button's (the drawer returns focus to it); `controls`: the drawer's id. */
  let { id, controls }: { id: string; controls: string } = $props();
</script>

<Button
  {id}
  size="sm"
  variant="outline"
  class={cn(telePanels.quickOpen && 'border-primary/60 bg-primary/10 text-primary hover:bg-primary/15')}
  aria-expanded={telePanels.quickOpen}
  aria-controls={controls}
  onclick={() => (telePanels.quickOpen = !telePanels.quickOpen)}
>
  <SlidersHorizontal aria-hidden="true" />
  Telemetry settings
</Button>
