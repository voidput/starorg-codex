<script lang="ts">
  /**
   * "Pair a device" (Live telemetry's status strip, Cockpit > Sharing): opens and closes the
   * page's pairing drawer (`telePanels.pairOpen`, PairDrawer.svelte). Opening it also opens a
   * pairing window when LAN view listens and none is open. Shown in every shipped build; hidden
   * in a build without LAN view (`lan.available`; the page decides).
   */
  import Smartphone from '@lucide/svelte/icons/smartphone';
  import { Button } from '@/components/ui/button';
  import { lan } from '@/lib/stores/lan.svelte';
  import { telePanels } from '@/lib/stores/telePanels.svelte';
  import { cn } from '@/lib/utils';

  /** `id`: the button's (the drawer returns focus to it); `controls`: the drawer's id. */
  let { id, controls }: { id: string; controls: string } = $props();

  function toggle() {
    telePanels.pairOpen = !telePanels.pairOpen;
    if (telePanels.pairOpen) void lan.beginPairing();
  }
</script>

<Button
  {id}
  size="sm"
  variant="outline"
  class={cn(telePanels.pairOpen && 'border-primary/60 bg-primary/10 text-primary hover:bg-primary/15')}
  aria-expanded={telePanels.pairOpen}
  aria-controls={controls}
  onclick={toggle}
>
  <Smartphone aria-hidden="true" />
  Pair a device
</Button>
