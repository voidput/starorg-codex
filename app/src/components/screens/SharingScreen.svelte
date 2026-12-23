<script lang="ts">
  /**
   * Cockpit > Sharing (docs/plans/specs/cockpit-group.md): every way Live telemetry leaves the
   * game's own window, on one page.
   * - Bridge: BridgeSection, programs on this PC (Stream Deck keys, dashboards).
   * - Relay: RelaySection, your team's relay (a build with the relay only; `relay.available`).
   * - LAN view: LanDevSection, a phone or tablet on your network, pairing with its QR code
   *   (every shipped build; hidden in a build without LAN view, `lan.available`).
   * - Stream overlay (OBS): OverlaySection (every shipped build; "Not part of this build" in a
   *   build without the `overlay` feature).
   * "Pair a device" (hidden in a build without LAN view) opens the pairing drawer (PairDrawer.svelte,
   * `telePanels.pairOpen`), the same drawer as on the Live telemetry page; the LAN view card's
   * own "Pair a device" opens it too, and its pairing then shows there, not twice.
   * Ownership: these are the SAME components as Settings > Live telemetry (Bridge, LAN view) and
   * the Live telemetry page's Relay settings drawer, over the same stores (bridge, relay, lan):
   * nothing is copied, a change here is the change there. Settings keeps its sections and stays
   * where search and deep links (`settingsSection`) land; the relay join dialog still opens the
   * drawer on the Live telemetry page.
   */
  import ArrowRight from '@lucide/svelte/icons/arrow-right';
  import * as Card from '@/components/ui/card';
  import { Button } from '@/components/ui/button';
  import BridgeSection from '@/components/settings/BridgeSection.svelte';
  import LanDevSection from '@/components/settings/LanDevSection.svelte';
  import OverlaySection from '@/components/settings/OverlaySection.svelte';
  import RelaySection from '@/components/settings/RelaySection.svelte';
  import PairButton from '@/components/telemetry/PairButton.svelte';
  import PairDrawer from '@/components/telemetry/PairDrawer.svelte';
  import { app } from '@/lib/stores/app.svelte';
  import { lan } from '@/lib/stores/lan.svelte';
  import { relay } from '@/lib/stores/relay.svelte';

  lan.ensure();
  $effect(() => {
    if (!relay.status) void relay.load(true);
  });

  const uid = $props.id();
  const pairId = `${uid}-pair`;
  const pairBtnId = `${uid}-pair-btn`;
  /** Room the docked pairing drawer needs on the right (px). */
  let reserve = $state(0);

  const openSettings = () => ((app.settingsSection = 'telemetry-bridge'), app.go('settings'));
</script>

<div style:padding-right={reserve ? `${reserve}px` : undefined}>
<div class="grid max-w-[1100px] gap-4">
  {#if lan.available}
    <div class="flex flex-wrap items-center gap-2">
      <PairButton id={pairBtnId} controls={pairId} />
      <span class="text-muted-foreground text-[12px]">Show the live data on your own phone or tablet on this network (LAN view).</span>
    </div>
  {/if}
  <p class="text-muted-foreground max-w-[90ch] text-[13px]">
    Each way of sharing is off until you turn it on, and each says what it sends. These are the same settings as Settings → Live telemetry: a change here is a change there.
    <Button size="xs" variant="link" class="h-auto p-0 align-baseline text-[13px]" onclick={openSettings}>Open in Settings <ArrowRight aria-hidden="true" /></Button>
  </p>

  <Card.Root>
    <Card.Content class="grid gap-3">
      <BridgeSection />
    </Card.Content>
  </Card.Root>

  {#if relay.available}
    <Card.Root aria-labelledby="sharing-relay-title">
      <Card.Header>
        <Card.Title id="sharing-relay-title">Relay</Card.Title>
        <Card.Description>Your team's relay: what you choose is sent to the room while sharing runs. Also behind Relay settings on the Live telemetry page.</Card.Description>
      </Card.Header>
      <Card.Content class="grid gap-3 text-[12.5px]">
        <RelaySection />
      </Card.Content>
    </Card.Root>
  {/if}

  {#if lan.available}
    <Card.Root>
      <Card.Content class="grid gap-3">
        <LanDevSection drawer />
      </Card.Content>
    </Card.Root>
  {/if}

  <OverlaySection />
</div>
</div>
{#if lan.available}
  <PairDrawer id={pairId} returnTo={pairBtnId} bind:reserve />
{/if}
