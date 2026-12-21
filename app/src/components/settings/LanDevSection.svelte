<script lang="ts">
  /**
   * LAN view, developer card (docs/plans/specs/telemetry-lan-view.md). Renders nothing unless
   * `lan_status` says `available`, which no shipped build does (the app's `lan` cargo feature):
   * users never see it. For a build with the feature: the switch, the address (automatic: the
   * app finds this PC's; or a typed one, cleared by "Use automatic") and port, a pairing
   * window (its QR code, drawn in Rust and shown as an `<img>` data URL, black on white in
   * either theme; the address with its secret and the typed code as text), the Accept /
   * Decline of a device asking to pair, and the paired devices.
   */
  import { Input } from '@/components/ui/input';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import { api, toContractError } from '@/lib/contract/client';
  import { lanApi, type LanStatus } from '@/lib/contract/lan';
  import { lanQrSrc } from '@/lib/lanQr';
  import { lanAddressLabel, lanAddressText } from '@/lib/lanAddress';

  let st = $state<LanStatus | null>(null);
  let error = $state<string | null>(null);
  let bind = $state('');
  let port = $state('');

  async function run(p: Promise<LanStatus>) {
    error = null;
    try {
      st = await p;
    } catch (e) {
      error = toContractError(e).message;
    }
  }

  $effect(() => {
    let stale = false;
    const read = () =>
      lanApi
        .status()
        .then((s) => {
          if (stale) return;
          // A build without LAN view (every shipped one) answers the same forever: stop asking.
          if (!s.available) clearInterval(id);
          if (!st) {
            bind = s.settings.bind ?? '';
            port = String(s.settings.port);
          }
          st = s;
        })
        .catch(() => {});
    void read();
    const id = setInterval(() => void read(), 2000);
    const off = api.onLan(() => void read());
    return () => {
      stale = true;
      clearInterval(id);
      void off.then((f) => f());
    };
  });

  // The open window's QR code, asked for once per window (a new window: a new secret, a new
  // code). Kept with the URL it was drawn for, so a closed or replaced window never shows an
  // old one.
  const pairUrl = $derived(st?.pairing?.url ?? null);
  let qr = $state<{ url: string; src: string } | null>(null);
  $effect(() => {
    const url = pairUrl;
    qr = null;
    if (!url) return;
    let stale = false;
    lanApi
      .pairQr()
      .then((q) => {
        if (!stale && q) qr = { url, src: lanQrSrc(q) };
      })
      .catch(() => {});
    return () => {
      stale = true;
    };
  });

  const save = (enabled: boolean) => run(lanApi.configure({ enabled, bind: bind.trim() || null, port: Number(port) }));
  function useAutomatic(enabled: boolean) {
    bind = '';
    void save(enabled);
  }
</script>

{#if st?.available}
  {@const s = st}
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
      {#if s.state === 'listening'}<button type="button" class="h-8 rounded-md border px-3 text-[13px]" onclick={() => void run(lanApi.pairBegin())}>Pair a device</button>{/if}
    </div>
    <p class="text-muted-foreground text-[12px]">{lanAddressLabel(s)}: <span class="mono">{lanAddressText(s)}</span></p>
    {#if s.error}<p class="text-warning text-[12px]">{s.error}</p>{/if}
    {#if error}<p class="text-destructive text-[12px]" role="alert">{error}</p>{/if}
    {#if s.pairing}
      <div class="bg-muted/40 grid gap-1 rounded-md p-2 text-[13px]">
        {#if qr && qr.url === s.pairing.url}
          <div class="w-fit rounded-md bg-white p-2">
            <img src={qr.src} width="200" height="200" class="block size-[200px]" alt="QR code for pairing; scan with the device camera" aria-label="QR code for pairing; scan with the device camera" />
          </div>
          <p>Scan it with the device's camera, or open on the device: <span class="mono break-all select-all">{s.pairing.url}</span></p>
        {:else}
          <p>Open on the device: <span class="mono break-all select-all">{s.pairing.url}</span></p>
        {/if}
        <p>Or open <span class="mono">{s.pairing.plain_url}</span> and type <span class="mono font-semibold">{s.pairing.code}</span></p>
        <button type="button" class="h-8 w-fit rounded-md border px-3" onclick={() => void run(lanApi.pairCancel())}>Cancel</button>
      </div>
    {/if}
    {#if s.request}
      {@const r = s.request}
      <div class="border-primary/50 grid gap-1 rounded-md border p-2 text-[13px]" role="alertdialog" aria-label="A device asks to pair">
        <p><strong>{r.name}</strong> asks to pair. Check number <span class="mono text-[16px] font-semibold">{r.check}</span>: accept only when the device shows the same.</p>
        <div class="flex gap-2">
          <button type="button" class="h-8 rounded-md border px-3" onclick={() => void run(lanApi.decide(r.request, true))}>Accept</button>
          <button type="button" class="h-8 rounded-md border px-3" onclick={() => void run(lanApi.decide(r.request, false))}>Decline</button>
        </div>
      </div>
    {/if}
    {#if s.devices.length}
      <ul class="grid gap-1 text-[13px]">
        {#each s.devices as d (d.id)}
          <li class="flex items-center gap-2">
            <span>{d.name}</span>{#if d.connected}<ToneBadge tone="success" label="connected" />{/if}
            <button type="button" class="ml-auto h-8 rounded-md border px-3" onclick={() => void run(lanApi.remove(d.id))}>Remove</button>
          </li>
        {/each}
      </ul>
      <button type="button" class="h-8 w-fit rounded-md border px-3 text-[13px]" onclick={() => void run(lanApi.clear())}>Remove all</button>
    {/if}
  </section>
{/if}
