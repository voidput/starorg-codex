<script lang="ts">
  /**
   * LAN view card (docs/plans/specs/telemetry-lan-view.md), a titled card like Connection: on
   * Settings > LAN view (rail child `lan`, anchor `lan-view`) and on Live > Sharing, the
   * same component in both. Every shipped build has it (the
   * app's `lan` cargo feature, in `default`); it renders nothing when `lan_status` says it is
   * not `available` (a build without the feature). What it is, off until the user turns it on,
   * who can reach it and the firewall question; the switch, the address (automatic: the app
   * finds this PC's; or a typed one, cleared by "Use automatic") and port, "Pair a device" with
   * its pairing window and a device's Accept / Decline (PairingPanel.svelte), and the paired
   * devices (LanDeviceList.svelte: Rename, Remove, Remove all, "Allow actions").
   *
   * State: the one shared LAN state (`lan`, kept fresh while this card shows); only the typed
   * address and port are this card's own, until saved.
   * `drawer`: the page has the "Pair a device" drawer (PairDrawer.svelte; Live > Sharing).
   * "Pair a device" then opens it, and the pairing (and the shared error line) shows there, not
   * twice on the page. That page has the title, so the card has none there.
   *
   * While it is off the card is its switch and one line; everything else shows once it is on.
   */
  import { onMount } from 'svelte';
  import * as Card from '@/components/ui/card';
  import { Input } from '@/components/ui/input';
  import SwitchRow from '@/components/common/SwitchRow.svelte';
  import SetupLink from '@/components/common/SetupLink.svelte';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import LanDeviceList from '@/components/settings/LanDeviceList.svelte';
  import PairingPanel from '@/components/settings/PairingPanel.svelte';
  import { lan } from '@/lib/stores/lan.svelte';
  import { telePanels } from '@/lib/stores/telePanels.svelte';
  import { LAN_ABOUT, LAN_REACH, lanAddressLabel, lanAddressText } from '@/lib/lanAddress';
  import { lanStatusLine } from '@/lib/lanView';

  let { drawer = false }: { drawer?: boolean } = $props();

  let bind = $state('');
  let port = $state('');
  let filled = false;

  onMount(() => lan.watch());
  // The form starts from the saved settings, once.
  $effect(() => {
    const s = lan.status;
    if (!s || filled) return;
    filled = true;
    bind = s.settings.bind ?? '';
    port = String(s.settings.port);
  });

  const save = (enabled: boolean) => lan.configure({ enabled, bind: bind.trim() || null, port: Number(port) });
  function useAutomatic(enabled: boolean) {
    bind = '';
    void save(enabled);
  }
  function pair() {
    if (drawer) telePanels.pairOpen = true;
    void lan.beginPairing();
  }
  const pairingHere = $derived(!(drawer && telePanels.pairOpen));
  /** The title takes focus when Settings jumps here (as every Settings card's title). */
  const titleCls = 'focus-visible:ring-ring/60 rounded-sm outline-none focus-visible:ring-2';
</script>

{#if lan.status?.available}
  {@const s = lan.status}
  {@const tone = lanStatusLine(s).tone}
  <Card.Root id="lan-view" aria-labelledby={drawer ? 'page-title' : 'lan-view-title'}>
    {#if !drawer}
      <Card.Header>
        <div class="flex flex-wrap items-center gap-2">
          <Card.Title id="lan-view-title" tabindex={-1} class={titleCls}>LAN view</Card.Title>
          {#if s.settings.enabled}<ToneBadge {tone} label={s.state.replaceAll('_', ' ')} />{/if}
        </div>
      </Card.Header>
    {/if}
    <Card.Content class="grid gap-2">
      <!-- On its own page the page's title is the title. -->
      {#if drawer && s.settings.enabled}<div><ToneBadge {tone} label={s.state.replaceAll('_', ' ')} /></div>{/if}
      <SwitchRow id="lan-on" label="LAN view" hint="Shows the live data on your own phone or tablet on this network." checked={s.settings.enabled} onchange={(v) => void save(v)} />
      {#if drawer}<SetupLink only="phone" />{/if}
      {#if s.settings.enabled}
      <p class="text-muted-foreground text-[12px]">{LAN_ABOUT}</p>
      <div class="flex flex-wrap items-end gap-2">
        <label class="grid gap-1 text-[12px]">Address <Input class="h-8 w-40" bind:value={bind} placeholder="Automatic" /></label>
        <label class="grid gap-1 text-[12px]">Port <Input class="h-8 w-24" bind:value={port} inputmode="numeric" /></label>
        <button type="button" class="h-8 rounded-md border px-3 text-[13px]" onclick={() => void save(true)}>Save address</button>
        {#if s.settings.bind}<button type="button" class="h-8 rounded-md border px-3 text-[13px]" onclick={() => useAutomatic(s.settings.enabled)}>Use automatic</button>{/if}
        {#if s.state === 'listening'}<button type="button" class="h-8 rounded-md border px-3 text-[13px]" onclick={pair}>Pair a device</button>{/if}
      </div>
      <p class="text-muted-foreground text-[12px]">{lanAddressLabel(s)}: <span class="mono">{lanAddressText(s)}</span></p>
      {#if s.address}<p class="text-muted-foreground text-[12px]">{LAN_REACH}</p>{/if}
      {/if}
      {#if s.error}<p class="text-warning text-[12px]">{s.error}</p>{/if}
      <!-- With the drawer open the drawer shows the one shared error: announced once, not twice. -->
      {#if lan.error && pairingHere}<p class="text-destructive text-[12px]" role="alert">{lan.error}</p>{/if}
      {#if s.settings.enabled && pairingHere}<PairingPanel />{/if}
      <!-- A refused Remove (or one kept only in memory) beside the list, in every layout and with no device left. -->
      {#if lan.removeError}<p class="text-destructive text-[12px]" role="alert" data-lan-remove-error>{lan.removeError}</p>{/if}
      {#if s.settings.enabled && s.devices.length}<LanDeviceList devices={s.devices} />{/if}
    </Card.Content>
  </Card.Root>
{/if}
