<script lang="ts">
  /** Live telemetry's own settings: Connection, Data and recording, Display window (TelemetrySection.svelte), Alerts and sounds. */
  import PluginSection from './PluginSection.svelte';
  import TelemetrySection from '@/components/settings/TelemetrySection.svelte';
  import TelemetryAlertsSection from '@/components/settings/TelemetryAlertsSection.svelte';
  import type { PluginInfo } from '@/lib/contract/plugins';
  import { alertsSummary } from '@/lib/telemetryAlerts';
  import { telemetry } from '@/lib/stores/telemetry.svelte';
  import { telemetryAlerts } from '@/lib/stores/telemetryAlerts.svelte';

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
