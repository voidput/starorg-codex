<script lang="ts">
  /** Where a plugin's settings used to be: one line and the way to its own page. */
  import ArrowRight from '@lucide/svelte/icons/arrow-right';
  import { Button } from '@/components/ui/button';
  import { settingsNav } from '@/lib/settingsNav.svelte';

  let { plugin, name }: { plugin: string; name: string } = $props();
</script>

<p class="text-muted-foreground px-1 text-[12.5px]">
  {name} is a plugin: its settings are under Add-ons.
  <Button size="xs" variant="link" class="h-auto p-0 align-baseline pointer-coarse:min-h-11" onclick={() => settingsNav.openPlugin(plugin)}>Open {name} <ArrowRight aria-hidden="true" /></Button>
</p>
