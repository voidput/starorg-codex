<script lang="ts">
  /** The game log watches a design uses that are not set up on this PC, with the way to set them up. */
  import ArrowRight from '@lucide/svelte/icons/arrow-right';
  import { onMount } from 'svelte';
  import { Button } from '@/components/ui/button';
  import { telemetryApi, type TelemetryLogWatch } from '@/lib/contract/telemetry';
  import { WATCH_ANCHOR, missingWatches, watchList } from '@/lib/logWatches';
  import { app } from '@/lib/stores/app.svelte';

  let { ids }: { ids: readonly string[] } = $props();
  let have = $state.raw<TelemetryLogWatch[] | null>(null);
  onMount(() => {
    let gone = false;
    telemetryApi.logWatches().then(
      (v) => !gone && (have = v.watches),
      () => {},
    );
    return () => (gone = true);
  });
  const missing = $derived(have ? missingWatches(ids, have) : []);
  function open() {
    app.settingsSection = WATCH_ANCHOR;
    app.go('settings');
  }
</script>

{#if missing.length}
  <div class="bg-card flex flex-wrap items-center gap-x-3 gap-y-1 rounded-lg border px-3 py-2 text-[13px]" data-log-watch-notice>
    <p class="min-w-0 flex-1 basis-60">This design needs a log watch: {watchList(missing)} {missing.length === 1 ? 'is' : 'are'} not set up on this PC.</p>
    <Button variant="link" size="sm" class="px-0 pointer-coarse:min-h-11" onclick={open}>Set up log watches <ArrowRight aria-hidden="true" /></Button>
  </div>
{/if}
