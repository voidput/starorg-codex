<script lang="ts">
  /** Settings, wide windows: "Online right now" (each download switch, on or off, with its host) and the Live telemetry state. */
  import { onMount } from 'svelte';
  import { downloadRows, telemetrySummary } from '@/lib/settings';
  import { relaySendsTo } from '@/lib/relay';
  import { relay } from '@/lib/stores/relay.svelte';
  import { lan } from '@/lib/stores/lan.svelte';
  import { TELEMETRY_PLUGIN, pluginAnchor } from '@/lib/plugins';
  import { revealSetting } from '@/lib/settingsNav.svelte';
  import { app } from '@/lib/stores/app.svelte';
  import { telemetry } from '@/lib/stores/telemetry.svelte';
  import { updates } from '@/lib/stores/update.svelte';
  import { storeManaged } from '@/lib/update';
  import { cn } from '@/lib/utils';

  const rows = $derived(app.settings ? downloadRows(app.settings, { storeManaged: storeManaged(updates.status) }) : []);
  const tele = $derived.by(() => {
    const s = telemetry.status?.settings;
    if (!s?.enabled) return 'Off. Nothing is read from the game service.';
    return telemetrySummary(true, s.triggers, relaySendsTo(relay.status), lan.sharing);
  });
  onMount(() => {
    if (!relay.status) void relay.load(true);
    return lan.watch();
  });
</script>

<aside class="grid content-start gap-3" aria-label="Online right now">
  <section class="bg-card grid gap-2.5 rounded-xl border px-4 py-3.5">
    <h2 class="eyebrow text-muted-foreground">Online right now</h2>
    <ul class="grid gap-2">
      {#each rows as r (r.id)}
        <li class="grid grid-cols-[0.5rem_minmax(0,1fr)] gap-x-2.5 text-[12.5px]">
          <span class={cn('mt-1.5 size-2 rounded-full', r.on ? 'bg-success shadow-[0_0_6px] shadow-success/60' : 'bg-muted-foreground/40')} aria-hidden="true"></span>
          <span class={r.on ? '' : 'text-muted-foreground'}>{r.label}<span class="sr-only">{r.on ? ': on' : ': off'}</span></span>
          <span class="text-muted-foreground col-start-2 font-mono text-[11px]">{r.host}</span>
        </li>
      {/each}
    </ul>
    <button type="button" class="text-primary focus-visible:ring-ring/60 w-fit rounded-sm text-left text-xs outline-none hover:underline focus-visible:ring-2" onclick={() => void revealSetting('online', 'network')}>Change in Online and privacy</button>
  </section>
  <section class="bg-card grid gap-1.5 rounded-xl border px-4 py-3.5">
    <h2 class="eyebrow text-muted-foreground">Live telemetry</h2>
    <p class="text-muted-foreground text-xs">{tele}</p>
    <button type="button" class="text-primary focus-visible:ring-ring/60 w-fit rounded-sm text-left text-xs outline-none hover:underline focus-visible:ring-2" onclick={() => void revealSetting('addons', pluginAnchor(TELEMETRY_PLUGIN))}>Change in Live telemetry</button>
  </section>
</aside>
