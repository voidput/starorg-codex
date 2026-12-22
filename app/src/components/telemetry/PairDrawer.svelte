<script lang="ts">
  /**
   * "Pair a device" as a side drawer (SideDrawer.svelte) of the Live telemetry page and of
   * Cockpit > Sharing (docs/plans/specs/telemetry-lan-view.md). Open while `telePanels.pairOpen`
   * (PairButton.svelte; on Sharing also the LAN view card's own "Pair a device"). Only in a build
   * with LAN view: the page mounts it when `lan.available`.
   * - LAN view off: what it does and "Turn on LAN view" (the saved address, automatic unless one
   *   was typed in Settings); once it listens a pairing window opens.
   * - On but not listening: why (`lanStateText`) and the error.
   * - Listening: the pairing window and a device's request (PairingPanel.svelte, the same panel
   *   as the LAN view card), or "Show a pairing code" when none is open.
   * - Always: how many devices are paired, and a link to the LAN view settings.
   * Closing the drawer (button, Esc, another drawer opening) closes an open pairing window: no
   * secret stays open with nobody looking. Leaving the page with the drawer open (it unmounts)
   * closes the drawer and the window the same way, so it never reopens by itself. Reads the one shared LAN state (`lan`), kept fresh
   * while the drawer is mounted.
   */
  import { onDestroy, onMount, untrack } from 'svelte';
  import ArrowRight from '@lucide/svelte/icons/arrow-right';
  import Smartphone from '@lucide/svelte/icons/smartphone';
  import { Button } from '@/components/ui/button';
  import PairingPanel from '@/components/settings/PairingPanel.svelte';
  import SideDrawer from '@/components/telemetry/SideDrawer.svelte';
  import { lan } from '@/lib/stores/lan.svelte';
  import { telePanels } from '@/lib/stores/telePanels.svelte';
  import { app } from '@/lib/stores/app.svelte';
  import { lanStateText, pairedText } from '@/lib/lanView';

  let { id, returnTo, reserve = $bindable(0) }: { id: string; returnTo: string; reserve?: number } = $props();

  onMount(() => lan.watch());

  const s = $derived(lan.status);
  const open = $derived(telePanels.pairOpen);

  /** "Turn on LAN view" was pressed: open a pairing window as soon as it listens. */
  let wantPair = $state(false);

  // Closing closes the pairing window this drawer showed.
  let wasOpen = false;
  $effect(() => {
    const o = open;
    if (!o && wasOpen) {
      untrack(() => {
        wantPair = false;
        const st = lan.status;
        if (st?.pairing || st?.request || st?.pair_ended) void lan.cancelPairing();
      });
    }
    wasOpen = o;
  });
  // Leaving the page (Sidebar, a link) unmounts the drawer with no open -> closed change: close
  // it here, and the pairing window with it.
  onDestroy(() => {
    if (!telePanels.pairOpen) return;
    telePanels.pairOpen = false;
    const st = lan.status;
    if (st?.pairing || st?.request || st?.pair_ended) void lan.cancelPairing();
  });
  const listening = $derived(s?.state === 'listening');
  $effect(() => {
    if (wantPair && listening && open) {
      wantPair = false;
      void lan.beginPairing();
    }
  });

  async function turnOn() {
    if (!s) return;
    if (await lan.configure({ ...s.settings, enabled: true })) wantPair = true;
  }

  function openSettings() {
    telePanels.pairOpen = false;
    app.settingsSection = 'lan-view';
    app.go('settings');
  }

  const LINK = 'text-primary focus-visible:ring-ring/60 inline-flex w-fit items-center gap-1 rounded-sm text-left text-[12px] outline-none hover:underline focus-visible:ring-2 pointer-coarse:min-h-11';
</script>

<SideDrawer {id} title="Pair a device" icon={Smartphone} {open} onclose={() => (telePanels.pairOpen = false)} {returnTo} bind:reserve>
  <div class="min-h-0 flex-1 overflow-y-auto px-4 pb-4 text-[13px]" data-pair-drawer>
    <div class="grid gap-3 border-t py-3.5">
      {#if !s}
        <p class="text-muted-foreground">Reading LAN view…</p>
      {:else if !s.settings.enabled}
        <p>Show the live data on your own phone or tablet on this network. LAN view serves it from this PC to the devices you pair, and to nothing else.</p>
        <p class="text-muted-foreground text-[12px]">
          {#if s.settings.bind}Address {s.settings.bind}, port {s.settings.port} (set in LAN view settings).{:else}The address is found automatically; port {s.settings.port}.{/if}
        </p>
        <Button class="w-fit" onclick={() => void turnOn()}>Turn on LAN view</Button>
      {:else if s.state !== 'listening'}
        <p>{lanStateText(s)}</p>
        {#if s.error}<p class="text-warning text-[12px]">{s.error}</p>{/if}
      {:else}
        <PairingPanel />
        {#if !s.pairing && !s.request && !s.pair_ended}
          <p>Open a pairing window: scan its QR code with the device's camera, or type its code on the device, then accept it here.</p>
          <Button class="w-fit" onclick={() => void lan.beginPairing()}>Show a pairing code</Button>
        {/if}
      {/if}
      {#if lan.error}<p class="text-destructive text-[12px]" role="alert">{lan.error}</p>{/if}
    </div>
    <div class="grid gap-1 border-t pt-3 text-[12px]">
      <span>{pairedText(s?.devices)}{s?.max_devices ? ` of ${s.max_devices} at most` : ''}</span>
      <button type="button" class={LINK} onclick={openSettings}>LAN view settings: address, port and paired devices <ArrowRight class="size-3" aria-hidden="true" /></button>
    </div>
  </div>
</SideDrawer>
