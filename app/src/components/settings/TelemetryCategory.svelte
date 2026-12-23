<script lang="ts">
  /**
   * Settings > Live telemetry (experimental; docs/plans/specs/settings-tree.md): its own branch of
   * the rail, shown whether Live telemetry is on or off, with its on switch first.
   * - Connection (card `telemetry`): TelemetrySection: Off / Metrics / Metrics + actions, the
   *   channels, channel and port, the USER.cfg lines, and below them "More from Live telemetry"
   *   (`tele-more`: Data and recording), the relay entry (`tele-relay`) and "Fix the port"
   *   (`tele-fix-port`).
   * - Alerts and sounds (card `telemetry-alerts`): TelemetryAlertsSection, while a channel is
   *   offered.
   * - Bridge: BridgeSection (its own heading, section `telemetry-bridge`).
   * - LAN view (card `lan-view`): LanSection, in every shipped build (hidden in a build without
   *   LAN view: `lan_status` not available).
   * - Stream overlay (card `stream-overlay`): OverlaySection, in every shipped build ("Not part
   *   of this build" in one without it, as on Sharing).
   * LAN view and the overlay are the same components as on Cockpit > Sharing (one card each, no
   * copies), so Settings search and the rail reach them; Sharing stays the page for sharing.
   * The sections keep their own insides; this file only places them.
   */
  import * as Card from '@/components/ui/card';
  import TelemetrySection from '@/components/settings/TelemetrySection.svelte';
  import TelemetryAlertsSection from '@/components/settings/TelemetryAlertsSection.svelte';
  import BridgeSection from '@/components/settings/BridgeSection.svelte';
  import LanSection from '@/components/settings/LanSection.svelte';
  import OverlaySection from '@/components/settings/OverlaySection.svelte';
  import { telemetry } from '@/lib/stores/telemetry.svelte';
  import { lan } from '@/lib/stores/lan.svelte';

  lan.ensure();

  const titleCls = 'focus-visible:ring-ring/60 rounded-sm outline-none focus-visible:ring-2';
  const offered = $derived(telemetry.status?.channels.some((c) => c.offered) ?? false);
  const enabled = $derived(!!telemetry.status?.settings.enabled);
</script>

<Card.Root id="telemetry">
  <Card.Header>
    <Card.Title tabindex={-1} class={titleCls}>Connection</Card.Title>
    <Card.Description>What is read from the game on this PC, and which channel's USER.cfg gets the lines.</Card.Description>
  </Card.Header>
  <Card.Content class="grid gap-3">
    <TelemetrySection />
  </Card.Content>
</Card.Root>

{#if offered}
  <Card.Root id="telemetry-alerts">
    <Card.Header>
      <Card.Title tabindex={-1} class={titleCls}>Alerts and sounds</Card.Title>
      <Card.Description>Toasts, the Alerts panel and sounds while Live telemetry is open.</Card.Description>
    </Card.Header>
    <Card.Content class="grid gap-3">
      <TelemetryAlertsSection {enabled} />
    </Card.Content>
  </Card.Root>
{/if}

<Card.Root>
  <Card.Content class="grid gap-3">
    <BridgeSection />
  </Card.Content>
</Card.Root>

{#if lan.available}
  <LanSection />
{/if}

<OverlaySection />
