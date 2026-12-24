<script lang="ts">
  /** Live telemetry's own settings: Connection, Data and recording, Display window (TelemetrySection.svelte), Alerts and sounds, Game log watches. */
  import { onMount } from 'svelte';
  import LogWatchesSection from '@/components/settings/LogWatchesSection.svelte';
  import { telemetryApi, type TelemetryLogWatches } from '@/lib/contract/telemetry';
  import { WATCH_ANCHOR, summaryText } from '@/lib/logWatches';
  import PluginSection from './PluginSection.svelte';
  import TelemetrySection from '@/components/settings/TelemetrySection.svelte';
  import TelemetryAlertsSection from '@/components/settings/TelemetryAlertsSection.svelte';
  import type { PluginInfo } from '@/lib/contract/plugins';
  import { alertsSummary } from '@/lib/telemetryAlerts';
  import { telemetry } from '@/lib/stores/telemetry.svelte';
  import { telemetryAlerts } from '@/lib/stores/telemetryAlerts.svelte';

  let watches = $state.raw<TelemetryLogWatches | null>(null);
  onMount(() => {
    let gone = false;
    telemetryApi.logWatches().then(
      (v) => !gone && (watches = v),
      () => {},
    );
    return () => (gone = true);
  });

  let { p, settingUp }: { p: PluginInfo; settingUp: boolean } = $props();

  const attention = $derived(settingUp || (p.enabled && p.state.state === 'waiting' && p.state.cause.kind === 'own'));
  const enabled = $derived(!!telemetry.status?.settings.enabled);
  const offered = $derived(telemetry.status?.channels.some((c) => c.offered) ?? false);
  const sounds = $derived(telemetryAlerts.view?.settings ?? null);
</script>

<TelemetrySection {attention} />
{#if enabled && offered}
  <PluginSection id="telemetry-alerts" title="Alerts and sounds" summary={sounds ? alertsSummary(sounds.notifications) : ''}>
    <TelemetryAlertsSection {enabled} />
  </PluginSection>
{/if}
<PluginSection id={WATCH_ANCHOR} title="Game log watches" summary={summaryText(watches)}>
  <LogWatchesSection view={watches} reading={enabled && !!telemetry.status?.settings.gamelog} onchange={(v) => (watches = v)} />
</PluginSection>
