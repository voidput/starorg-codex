<script lang="ts">
  /**
   * LAN view, developer card (docs/plans/specs/telemetry-lan-view.md). Renders nothing unless
   * `lan_status` says `available`, which no shipped build does (the app's `lan` cargo feature):
   * users never see it. For a build with the feature: the switch, the address (automatic: the
   * app finds this PC's; or a typed one, cleared by "Use automatic") and port, "Pair a device"
   * with its pairing window and a device's Accept / Decline (PairingPanel.svelte), and the
   * paired devices.
   *
   * State: the one shared LAN state (`lan`, kept fresh while this card shows); only the typed
   * address and port are this card's own, until saved.
   * `drawer`: the page has the "Pair a device" drawer (PairDrawer.svelte; Cockpit > Sharing).
   * "Pair a device" then opens it, and the pairing (and the shared error line) shows there, not
   * twice on the page.
   */
  import { onMount } from 'svelte';
  import { Input } from '@/components/ui/input';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import PairingPanel from '@/components/settings/PairingPanel.svelte';
  import { lan } from '@/lib/stores/lan.svelte';
  import { telePanels } from '@/lib/stores/telePanels.svelte';
  import { lanAddressLabel, lanAddressText } from '@/lib/lanAddress';
  import { deviceState } from '@/lib/lanView';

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
</script>

{#if lan.status?.available}
  {@const s = lan.status}
  <section class="grid gap-2" id="lan-view" aria-label="LAN view (developer)">
    <div class="flex flex-wrap items-center gap-2">
      <h3 class="text-[14px] font-semibold">LAN view</h3>
      <ToneBadge tone={s.state === 'listening' ? 'success' : s.error ? 'warning' : 'muted'} label={s.state.replaceAll('_', ' ')} />
      <span class="text-muted-foreground text-[12px]">Developer build only.</span>
    </div>
    <div class="flex flex-wrap items-end gap-2">
      <label class="grid gap-1 text-[12px]">Address <Input class="h-8 w-40" bind:value={bind} placeholder="Automatic" /></label>
      <label class="grid gap-1 text-[12px]">Port <Input class="h-8 w-24" bind:value={port} inputmode="numeric" /></label>
      <button type="button" class="h-8 rounded-md border px-3 text-[13px]" onclick={() => void save(!s.settings.enabled)}>{s.settings.enabled ? 'Turn off' : 'Turn on'}</button>
      {#if s.settings.bind}<button type="button" class="h-8 rounded-md border px-3 text-[13px]" onclick={() => useAutomatic(s.settings.enabled)}>Use automatic</button>{/if}
      {#if s.state === 'listening'}<button type="button" class="h-8 rounded-md border px-3 text-[13px]" onclick={pair}>Pair a device</button>{/if}
    </div>
    <p class="text-muted-foreground text-[12px]">{lanAddressLabel(s)}: <span class="mono">{lanAddressText(s)}</span></p>
    {#if s.error}<p class="text-warning text-[12px]">{s.error}</p>{/if}
    <!-- With the drawer open the drawer shows the one shared error: announced once, not twice. -->
    {#if lan.error && pairingHere}<p class="text-destructive text-[12px]" role="alert">{lan.error}</p>{/if}
    {#if pairingHere}<PairingPanel />{/if}
    {#if s.devices.length}
      <ul class="grid gap-1 text-[13px]">
        {#each s.devices as d (d.id)}
          {@const dState = deviceState(d)}
          <li class="flex items-center gap-2">
            <span>{d.name}</span>{#if dState === 'connected'}<ToneBadge tone="success" label="connected" />{:else if dState === 'never'}<span class="text-muted-foreground text-[12px]">never connected</span>{/if}
            <button type="button" class="ml-auto h-8 rounded-md border px-3" onclick={() => void lan.remove(d.id)}>Remove</button>
          </li>
        {/each}
      </ul>
      <button type="button" class="h-8 w-fit rounded-md border px-3 text-[13px]" onclick={() => void lan.clear()}>Remove all</button>
    {/if}
  </section>
{/if}
