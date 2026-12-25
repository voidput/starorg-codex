<script lang="ts">
  /**
   * LAN view's pairing, shown wherever a device is paired (docs/plans/specs/telemetry-lan-view.md):
   * the LAN view card (LanSection) and the "Pair a device" drawer (PairDrawer). Reads the one
   * shared LAN state (`lan`, lib/stores/lan.svelte.ts); the view that mounts it keeps that state
   * fresh (`lan.watch()`).
   * - The open window: its QR code (drawn in Rust, shown as an `<img>` data URL, black on white
   *   in either theme), the address with its secret and the 8-character code as text, the time
   *   left, New code (a fresh window in one step: new code and QR, the countdown again; the old
   *   code stops working) and Cancel. New code waits while a device asks to pair.
   * - The window ran out (its time; the panel's own countdown or the PC's `pair_ended`) or too
   *   many wrong codes closed it: says so ("Code expired", "Closed after too many wrong codes")
   *   with New code and Cancel (with no window open, Cancel only stops showing it), never a dead
   *   QR. The sentence is a status (read out when it appears); when it replaces the button that
   *   had focus, focus moves to its New code.
   * - New code while a device waits: not pressable (`aria-disabled`, still focusable) and the
   *   visible reason next to it (`aria-describedby`), in both states.
   * - A device asking to pair: its name and the 4-digit check, "Show screens on this device" (on;
   *   the device list has the same switch), Accept and Decline.
   * Renders nothing while there is neither.
   */
  import { tick } from 'svelte';
  import { Button } from '@/components/ui/button';
  import { lan } from '@/lib/stores/lan.svelte';
  import { newCodeBlocked, pairEndedShown, pairEndedText, pairTimeLeft } from '@/lib/lanView';

  /** `qrSize`: the QR code's side in px. */
  let { qrSize = 200 }: { qrSize?: number } = $props();
  const uid = $props.id();
  const hintId = `${uid}-new-code-wait`;

  const pairing = $derived(lan.status?.pairing ?? null);
  const request = $derived(lan.status?.request ?? null);
  // Ticked for every new request: an answer to one is not kept for the next.
  let without = $state<string | null>(null);
  const screens = $derived(request !== null && without !== request.request);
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
  // Ran out on screen before the next status read: no QR that no longer works.
  const ranOut = $derived(expires !== null && left === null);
  const ended = $derived(pairEndedShown(lan.status, ranOut));
  const blocked = $derived(newCodeBlocked(lan.status));

  function renew() {
    if (!newCodeBlocked(lan.status)) void lan.renewPairing();
  }

  // The control focused in the panel. When the ended block replaced it (it left the page and
  // focus fell to the body), focus goes to the block's New code.
  let root = $state<HTMLElement | null>(null);
  let focused: Element | null = null;
  function onFocusIn(e: FocusEvent) {
    focused = e.target as Element | null;
  }
  function onFocusOut(e: FocusEvent) {
    // Moved elsewhere on the page: forget it. No new target (the element went, the window lost
    // focus): keep it.
    const to = e.relatedTarget as Node | null;
    if (to && !root?.contains(to)) focused = null;
  }
  $effect(() => {
    if (!ended) return;
    void tick().then(() => {
      const lost = !document.activeElement || document.activeElement === document.body;
      if (focused && !focused.isConnected && lost) root?.querySelector<HTMLElement>('[data-new-code]')?.focus();
    });
  });
</script>

<div class="contents" bind:this={root} onfocusin={onFocusIn} onfocusout={onFocusOut}>
{#snippet newCode(variant: 'default' | 'outline')}
  <Button size="sm" {variant} data-new-code onclick={renew} aria-disabled={blocked} aria-describedby={blocked ? hintId : undefined} class={blocked ? 'cursor-not-allowed opacity-50' : ''}>New code</Button>
{/snippet}
{#snippet waitHint()}
  {#if blocked}<span id={hintId} class="text-muted-foreground text-[12px]">New code: answer the device first.</span>{/if}
{/snippet}
{#if ended}
  <div class="bg-muted/40 grid min-w-0 grid-cols-[minmax(0,1fr)] gap-1.5 rounded-md p-2 text-[13px]" data-pairing-expired={ended}>
    <p role="status">{pairEndedText(ended)}</p>
    <div class="flex flex-wrap items-center gap-2">
      {@render newCode('default')}
      <Button size="sm" variant="outline" onclick={() => void lan.cancelPairing()}>{pairing ? 'Cancel' : 'Close'}</Button>
      {@render waitHint()}
    </div>
  </div>
{:else if pairing}
  <div class="bg-muted/40 grid min-w-0 grid-cols-[minmax(0,1fr)] gap-1.5 rounded-md p-2 text-[13px]" data-pairing>
    {#if qr}
      <div class="w-fit rounded-md bg-white p-2">
        <img src={qr.src} width={qrSize} height={qrSize} class="block" style="width: {qrSize}px; height: {qrSize}px" alt="QR code for pairing; scan with the device camera" />
      </div>
      <p class="min-w-0">Scan it with the device's camera, or open on the device: <span class="mono break-all select-all">{pairing.url}</span></p>
    {:else}
      <p>Open on the device: <span class="mono break-all select-all">{pairing.url}</span></p>
    {/if}
    <p>Or open <span class="mono">{pairing.plain_url}</span> and type <span class="mono font-semibold">{pairing.code}</span></p>
    <div class="flex flex-wrap items-center gap-2">
      {@render newCode('outline')}
      <Button size="sm" variant="outline" onclick={() => void lan.cancelPairing()}>Cancel</Button>
      {@render waitHint()}
      {#if left}<span class="text-muted-foreground text-[12px]">Closes in <span class="mono tabular-nums">{left}</span></span>{/if}
    </div>
  </div>
{/if}
{#if request}
  {@const r = request}
  <div class="border-primary/50 grid gap-1.5 rounded-md border p-2 text-[13px]" role="alertdialog" aria-label="A device asks to pair">
    <p><strong>{r.name}</strong> asks to pair. Check number <span class="mono text-[16px] font-semibold">{r.check}</span>: accept only when the device shows the same.</p>
    <label class="flex items-start gap-2">
      <input type="checkbox" class="accent-primary mt-0.5 size-4 shrink-0" checked={screens} onchange={(e) => (without = e.currentTarget.checked ? null : r.request)} />
      <span>Show screens on this device: the ready-made ones and yours. It can then read these screens and their live values. You can change it in the device list.</span>
    </label>
    <div class="flex gap-2">
      <Button size="sm" variant="outline" onclick={() => void lan.decide(r.request, true, screens)}>Accept</Button>
      <Button size="sm" variant="outline" onclick={() => void lan.decide(r.request, false)}>Decline</Button>
    </div>
  </div>
{/if}
</div>
