<script lang="ts">
  /**
   * LAN view's pairing, shown wherever a device is paired (docs/plans/specs/telemetry-lan-view.md):
   * the developer card (LanDevSection) and the "Pair a device" drawer (PairDrawer). Reads the one
   * shared LAN state (`lan`, lib/stores/lan.svelte.ts); the view that mounts it keeps that state
   * fresh (`lan.watch()`).
   * - The open window: its QR code (drawn in Rust, shown as an `<img>` data URL, black on white
   *   in either theme), the address with its secret and the 8-character code as text, the time
   *   left, and Cancel.
   * - A device asking to pair: its name and the 4-digit check, Accept and Decline.
   * Renders nothing while there is neither.
   */
  import { Button } from '@/components/ui/button';
  import { lan } from '@/lib/stores/lan.svelte';
  import { pairTimeLeft } from '@/lib/lanView';

  /** `qrSize`: the QR code's side in px. */
  let { qrSize = 200 }: { qrSize?: number } = $props();

  const pairing = $derived(lan.status?.pairing ?? null);
  const request = $derived(lan.status?.request ?? null);
  const qr = $derived(pairing && lan.qr && lan.qr.url === pairing.url ? lan.qr : null);

  // The countdown ticks once a second while a window is open.
  const expires = $derived(pairing?.expires_ms ?? null);
  let now = $state(Date.now());
  $effect(() => {
    if (expires === null) return;
    now = Date.now();
    const id = setInterval(() => (now = Date.now()), 1000);
    return () => clearInterval(id);
  });
  const left = $derived(expires === null ? null : pairTimeLeft(expires, now));
</script>

{#if pairing}
  <div class="bg-muted/40 grid gap-1.5 rounded-md p-2 text-[13px]" data-pairing>
    {#if qr}
      <div class="w-fit rounded-md bg-white p-2">
        <img src={qr.src} width={qrSize} height={qrSize} class="block" style="width: {qrSize}px; height: {qrSize}px" alt="QR code for pairing; scan with the device camera" />
      </div>
      <p>Scan it with the device's camera, or open on the device: <span class="mono break-all select-all">{pairing.url}</span></p>
    {:else}
      <p>Open on the device: <span class="mono break-all select-all">{pairing.url}</span></p>
    {/if}
    <p>Or open <span class="mono">{pairing.plain_url}</span> and type <span class="mono font-semibold">{pairing.code}</span></p>
    <div class="flex flex-wrap items-center gap-2">
      <Button size="sm" variant="outline" onclick={() => void lan.cancelPairing()}>Cancel</Button>
      {#if left}<span class="text-muted-foreground text-[12px]">Closes in <span class="mono tabular-nums">{left}</span></span>{/if}
    </div>
  </div>
{/if}
{#if request}
  {@const r = request}
  <div class="border-primary/50 grid gap-1.5 rounded-md border p-2 text-[13px]" role="alertdialog" aria-label="A device asks to pair">
    <p><strong>{r.name}</strong> asks to pair. Check number <span class="mono text-[16px] font-semibold">{r.check}</span>: accept only when the device shows the same.</p>
    <div class="flex gap-2">
      <Button size="sm" variant="outline" onclick={() => void lan.decide(r.request, true)}>Accept</Button>
      <Button size="sm" variant="outline" onclick={() => void lan.decide(r.request, false)}>Decline</Button>
    </div>
  </div>
{/if}
