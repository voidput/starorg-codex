<script lang="ts">
  /**
   * A page of the live data while Live telemetry is off: one line on what the page needs it for, and the way
   * to turn it on (PluginOff.svelte), in place of empty frames. The Designer works without it (its
   * panels are drawn with sample data), so it is offered here.
   */
  import ArrowRight from '@lucide/svelte/icons/arrow-right';
  import { Button } from '@/components/ui/button';
  import PluginOff from '@/components/common/PluginOff.svelte';
  import SetupLink from '@/components/common/SetupLink.svelte';
  import type { CockpitScreenId } from '@/lib/nav';
  import { TELEMETRY_PLUGIN } from '@/lib/plugins';
  import { telemetryOffText } from '@/lib/cockpitOff';
  import { app } from '@/lib/stores/app.svelte';
  import { plugins } from '@/lib/stores/plugins.svelte';

  let { screen }: { screen: CockpitScreenId } = $props();
</script>

<div class="grid max-w-[900px] gap-2">
  <PluginOff plugin={TELEMETRY_PLUGIN} name="Live telemetry" text={telemetryOffText(screen)} />
  {#if plugins.phase(TELEMETRY_PLUGIN) !== 'unavailable'}<div class="px-3"><SetupLink only="telemetry" label="Set it up step by step" /></div>{/if}
  <p class="text-muted-foreground px-3 text-[12.5px]">
    You can still make panels and screens with sample data.
    <Button size="xs" variant="link" class="h-auto p-0 align-baseline pointer-coarse:min-h-11" onclick={() => app.go('tele-designer')}>Open the Designer <ArrowRight aria-hidden="true" /></Button>
  </p>
</div>
