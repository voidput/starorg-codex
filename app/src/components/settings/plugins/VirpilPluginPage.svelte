<script lang="ts">
  /** Virpil LEDs has no settings of its own: its devices and their lights are on the Devices page. */
  import ArrowRight from '@lucide/svelte/icons/arrow-right';
  import { Button } from '@/components/ui/button';
  import { app } from '@/lib/stores/app.svelte';
</script>

<p class="text-muted-foreground px-1 text-[12.5px]">
  Your devices and their lights are on their own page.
  <Button size="xs" variant="link" class="h-auto p-0 align-baseline" onclick={() => app.go('devices')}>Open Devices <ArrowRight aria-hidden="true" /></Button>
</p>
