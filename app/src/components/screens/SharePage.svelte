<script lang="ts">
  /**
   * One way of sharing alone (Live > Sharing > it; docs/plans/specs/cockpit-group.md):
   * - Programs on this PC: the telemetry bridge's settings (BridgeSection), a plugin.
   * - Team relay: the relay's own component (RelayPanel), a plugin; it says itself when it is off.
   * - Phone or tablet: LAN view (LanSection), with "Pair a device" and its drawer.
   * - Stream overlay: OverlaySection.
   *   A build without it (every shipped one since 2.3) has no such page: an old link to it lands on
   *   the Sharing overview.
   * A plugin that is off is one line with the way to turn it on (PluginOff); LAN view and the
   * overlay show their switch and one line. The same components, over the same stores, as in
   * Settings: nothing is copied, a change here is the change there.
   */
  import ArrowRight from '@lucide/svelte/icons/arrow-right';
  import * as Card from '@/components/ui/card';
  import { Button } from '@/components/ui/button';
  import PluginOff from '@/components/common/PluginOff.svelte';
  import BridgeSection from '@/components/settings/BridgeSection.svelte';
  import LanSection from '@/components/settings/LanSection.svelte';
  import OverlaySection from '@/components/settings/OverlaySection.svelte';
  import RelayPanel from '@/components/telemetry/RelayPanel.svelte';
  import PairButton from '@/components/telemetry/PairButton.svelte';
  import PairDrawer from '@/components/telemetry/PairDrawer.svelte';
  import type { ShareScreenId } from '@/lib/nav';
  import { BRIDGE_PLUGIN, RELAY_PLUGIN, pluginAbsent, pluginAnchor } from '@/lib/plugins';
  import { shareLine } from '@/lib/share';
  import { app } from '@/lib/stores/app.svelte';
  import { lan } from '@/lib/stores/lan.svelte';
  import { plugins } from '@/lib/stores/plugins.svelte';
  import { relay } from '@/lib/stores/relay.svelte';

  let { screen }: { screen: ShareScreenId } = $props();

  void plugins.ensure();
  lan.ensure();
  $effect(() => {
    if (screen === 'share-relay' && !relay.status) void relay.load(true);
  });

  $effect(() => {
    if (screen === 'share-relay' && pluginAbsent(plugins.list, RELAY_PLUGIN)) app.go('tele-sharing');
  });

  const uid = $props.id();
  const pairId = `${uid}-pair`;
  const pairBtnId = `${uid}-pair-btn`;
  /** Room the docked pairing drawer needs on the right (px). */
  let reserve = $state(0);

  const plugin = $derived(screen === 'share-bridge' ? { id: BRIDGE_PLUGIN, name: 'Telemetry bridge' } : screen === 'share-relay' ? { id: RELAY_PLUGIN, name: 'Telemetry relay' } : null);
  const phase = $derived(plugin ? plugins.phase(plugin.id) : 'on');

  function openSwitch() {
    if (!plugin) return;
    app.settingsSection = pluginAnchor(plugin.id);
    app.go('settings');
  }
</script>

<div style:padding-right={reserve ? `${reserve}px` : undefined}>
  <div class="grid max-w-[1100px] gap-4">
    {#if screen === 'share-relay' && phase !== 'unavailable'}
      {#if relay.on}
        <Card.Root><Card.Content><RelayPanel /></Card.Content></Card.Root>
      {:else if relay.available}
        <RelayPanel />
      {/if}
    {:else if plugin && (phase === 'off' || phase === 'unavailable')}
      <PluginOff plugin={plugin.id} name={plugin.name} text={shareLine(screen)} />
    {:else if phase !== 'loading'}
      {#if screen === 'share-bridge'}
        <BridgeSection />
      {:else if screen === 'share-lan'}
        {#if lan.available}
          {#if lan.status?.settings.enabled}<div><PairButton id={pairBtnId} controls={pairId} /></div>{/if}
          <LanSection drawer />
        {/if}
      {:else}
        <OverlaySection page />
      {/if}
    {/if}
    {#if plugin && phase === 'on'}<p class="text-muted-foreground text-[12.5px]">{plugin.name} is a plugin. <Button size="xs" variant="link" class="h-auto p-0 align-baseline pointer-coarse:min-h-11" onclick={openSwitch}>Its switch is in Settings <ArrowRight aria-hidden="true" /></Button></p>{/if}
  </div>
</div>
{#if lan.available && screen === 'share-lan'}
  <PairDrawer id={pairId} returnTo={pairBtnId} bind:reserve />
{/if}
